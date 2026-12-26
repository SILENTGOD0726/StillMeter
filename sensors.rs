//! Optional loopback HTTP sensor source. StillMeter does not load a hardware driver.
use serde_json::Value;
use std::{
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
pub struct Sensors {
    pub cpu_temp: f64,
    pub cpu_core_max_c: f64,
    pub cpu_core_max_mhz: f64,
    pub cpu_volts: f64,
    pub gpu_volts: f64,
    pub ram_read_bps: f64,
    pub ram_write_bps: f64,
}
impl Default for Sensors {
    fn default() -> Self {
        Self {
            cpu_temp: f64::NAN,
            cpu_core_max_c: f64::NAN,
            cpu_core_max_mhz: f64::NAN,
            cpu_volts: f64::NAN,
            gpu_volts: f64::NAN,
            ram_read_bps: f64::NAN,
            ram_write_bps: f64::NAN,
        }
    }
}

fn get_tree(port: u16) -> Result<Value, String> {
    crate::http::Endpoint::Loopback(port).get()
}

fn measure(node: &Value, kind: &str) -> Option<f64> {
    let value = node.get("RawValue").and_then(Value::as_f64);
    if value.is_some() {
        return value;
    }
    let raw = node
        .get("RawValue")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| node.get("Value").and_then(Value::as_str))?;
    let mut parts = raw.split_whitespace();
    let v = parts.next()?.replace(',', ".").parse::<f64>().ok()?;
    let unit = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    let scale = match kind {
        "Throughput" => match unit {
            "" | "B/s" => 1.,
            "KB/s" | "KiB/s" => 1024.,
            "MB/s" | "MiB/s" => 1048576.,
            "GB/s" | "GiB/s" => 1073741824.,
            _ => return None,
        },
        "Temperature" if unit == "°F" => return Some((v - 32.) * 5. / 9.),
        "Temperature" if !matches!(unit, "" | "°C" | "C") => return None,
        "Clock" => match unit {
            "" | "MHz" => 1.,
            "GHz" => 1000.,
            _ => return None,
        },
        "Voltage" if unit == "mV" => 0.001,
        _ => 1.,
    };
    Some(v * scale)
}

fn identify(root: &Value) -> Sensors {
    let mut sensors = Sensors::default();
    let mut voltage_priority = 0;
    let mut pending = vec![root];
    while let Some(row) = pending.pop() {
        if let Some(children) = row.get("Children").and_then(Value::as_array) {
            pending.extend(children.iter().rev());
        }
        let (Some(id), Some(name), Some(kind)) = (
            row.get("SensorId").and_then(Value::as_str),
            row.get("Text").and_then(Value::as_str),
            row.get("Type").and_then(Value::as_str),
        ) else {
            continue;
        };
        let Some(value) = measure(row, kind).filter(|x| x.is_finite()) else {
            continue;
        };
        let cpu = id.starts_with("/intelcpu/") || id.starts_with("/amdcpu/");
        let gpu = id.starts_with("/gpu-nvidia/0/");
        let memory = id.starts_with("/ram/") || id.starts_with("/memory/");
        let sensor = name.to_ascii_lowercase();
        let numbered_core = sensor
            .strip_prefix("cpu core #")
            .or_else(|| sensor.strip_prefix("core #"))
            .is_some_and(|id| id.parse::<u16>().is_ok_and(|i| i > 0));
        if cpu
            && numbered_core
            && kind == "Temperature"
            && id.contains("/temperature/")
            && (-50.0..=150.0).contains(&value)
        {
            sensors.cpu_core_max_c = sensors.cpu_core_max_c.max(value);
        } else if cpu
            && numbered_core
            && kind == "Clock"
            && id.contains("/clock/")
            && (1.0..=15000.0).contains(&value)
        {
            sensors.cpu_core_max_mhz = sensors.cpu_core_max_mhz.max(value);
        } else if cpu
            && (-50.0..=150.0).contains(&value)
            && kind == "Temperature"
            && matches!(
                sensor.as_str(),
                "cpu package" | "core (tctl/tdie)" | "core (tdie)"
            )
        {
            sensors.cpu_temp = sensors.cpu_temp.max(value);
        } else if kind == "Voltage" && value > 0. && value <= 3. {
            let priority = match sensor.as_str() {
                "cpu core (svi2 tfn)" | "cpu core (svi3 tfn)" | "cpu core" => 2,
                "core vid" | "cpu vid" => 0, // VID is the requested voltage, not a measurement.
                "vcore" => 1,
                _ => 0,
            };
            if cpu && priority > voltage_priority {
                sensors.cpu_volts = value;
                voltage_priority = priority;
            } else if gpu && matches!(sensor.as_str(), "gpu core" | "gpu core voltage") {
                sensors.gpu_volts = value;
            }
        } else if memory && kind == "Throughput" && value >= 0. {
            // LibreHardwareMonitor's Throughput sensor unit is bytes per second.
            match sensor.as_str() {
                "memory read" | "memory read bandwidth" => sensors.ram_read_bps = value,
                "memory write" | "memory write bandwidth" => sensors.ram_write_bps = value,
                _ => (),
            }
        }
    }
    sensors
}

type Reading = Result<Sensors, String>;
pub struct Source {
    request: SyncSender<()>,
    answer: Receiver<Reading>,
    next: Instant,
    waiting: bool,
    pub status: String,
    readings: Sensors,
    started: Option<Instant>,
    observed: Option<Instant>,
}
impl Source {
    pub fn new() -> std::io::Result<Self> {
        let (request, inbox) = mpsc::sync_channel(1);
        let (outbox, answer) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("hardware-sensors".into())
            .spawn(move || {
                while inbox.recv().is_ok() {
                    let result = get_tree(8085).map(|root| identify(&root));
                    if outbox.send(result).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            request,
            answer,
            next: Instant::now(),
            waiting: false,
            status: "正在连接本机传感器…".into(),
            readings: Default::default(),
            started: None,
            observed: None,
        })
    }

    pub fn invalidate(&mut self) {
        self.observed = None;
        self.started = None;
        self.readings = Sensors::default();
        self.status = "等待传感器刷新".into();
    }
    pub fn fresh(&self) -> bool {
        self.observed
            .is_some_and(|t| t.elapsed() <= Duration::from_secs(5))
    }
    pub fn snapshot(&self) -> Sensors {
        if self.fresh() {
            self.readings
        } else {
            Sensors::default()
        }
    }
    pub fn poll(&mut self) {
        let now = Instant::now();
        match self.answer.try_recv() {
            Ok(Ok(readings)) => {
                if !self
                    .started
                    .is_some_and(|t| now.saturating_duration_since(t) <= Duration::from_secs(5))
                {
                    self.invalidate();
                    self.waiting = false;
                    self.next = now;
                    return;
                }
                self.observed = self.started.take();
                self.status = if [
                    readings.cpu_temp,
                    readings.cpu_core_max_c,
                    readings.cpu_core_max_mhz,
                    readings.cpu_volts,
                    readings.gpu_volts,
                    readings.ram_read_bps,
                    readings.ram_write_bps,
                ]
                .iter()
                .any(|x| x.is_finite())
                {
                    "传感器已连接 · LibreHardwareMonitor".into()
                } else {
                    "已连接，但硬件未发布相应传感器".into()
                };
                self.readings = readings;
                self.next = now + Duration::from_secs(2);
                self.waiting = false;
            }
            Ok(Err(error)) => {
                self.status = format!("本机 127.0.0.1:8085 未提供数据 · {error}");
                self.readings = Sensors::default();
                self.next = now + Duration::from_secs(12);
                self.waiting = false;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.readings = Sensors::default();
                self.status = "传感器连接中断 · 重新开启可重试".into();
                return;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if self.waiting && now >= self.next {
            self.readings = Sensors::default();
            self.status = "传感器响应超时 · 等待本机传感器".into();
        }
        if !self.waiting && now >= self.next && self.request.try_send(()).is_ok() {
            self.started = Some(now);
            self.next = now + Duration::from_secs(5);
            self.waiting = true;
        }
    }
}

#[test]
fn sensor_identity_rejects_vid_and_gpu_hotspot() {
    let tree = serde_json::json!({"Children":[
        {"SensorId":"/intelcpu/0/temperature/0","Text":"CPU Package","Type":"Temperature","RawValue":"57.0 °C"},
        {"SensorId":"/intelcpu/0/voltage/0","Text":"Core VID","Type":"Voltage","RawValue":1.2},
        {"SensorId":"/gpu-nvidia/0/temperature/0","Text":"CPU Package","Type":"Temperature","RawValue":91.0},
        {"SensorId":"/gpu-nvidia/0/voltage/0","Text":"GPU Core","Type":"Voltage","RawValue":1.0},
        {"SensorId":"/ram/0/throughput/0","Text":"Memory Read","Type":"Throughput","RawValue":"1.50 MB/s"},
        {"SensorId":"/nvme/0/throughput/0","Text":"Memory Write","Type":"Throughput","RawValue":"9 KB/s"}
    ]});
    let s = identify(&tree);
    assert_eq!(s.cpu_temp, 57.);
    assert!(s.cpu_volts.is_nan());
    assert_eq!(s.gpu_volts, 1.);
    assert_eq!(s.ram_read_bps, 1.5 * 1048576.);
    assert!(s.ram_write_bps.is_nan());
}

#[test]
fn reads_loopback_http_sensor_data() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let fixture = std::thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut req = Vec::new();
        while !req.ends_with(b"\r\n\r\n") && req.len() < 4096 {
            let mut byte = [0u8];
            tcp.read_exact(&mut byte).unwrap();
            req.push(byte[0]);
        }
        assert!(req.starts_with(b"GET /data.json HTTP/"));
        let body = r#"{"Children":[{"SensorId":"/intelcpu/0/temperature/0","Text":"CPU Package","Type":"Temperature","RawValue":"63.9 °C"}]}"#;
        write!(tcp, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
    });
    let tree = get_tree(port).unwrap();
    fixture.join().unwrap();
    assert_eq!(identify(&tree).cpu_temp, 63.9);
}

#[test]
fn late_local_source_cannot_repopulate_after_resume() {
    let (tx, rx) = mpsc::sync_channel(1);
    let (request, _) = mpsc::sync_channel(1);
    let old = Instant::now() - Duration::from_secs(6);
    let data = Sensors {
        cpu_temp: 49.,
        ..Sensors::default()
    };
    let mut source = Source {
        request,
        answer: rx,
        next: old,
        waiting: true,
        status: String::new(),
        readings: data,
        started: Some(old),
        observed: Some(old),
    };
    assert!(source.snapshot().cpu_temp.is_nan());
    source.invalidate();
    tx.send(Ok(data)).unwrap();
    source.poll();
    assert!(source.snapshot().cpu_temp.is_nan());
}

#[test]
fn optional_cpu_sources_never_synthesize_missing_metrics() {
    let s = identify(&serde_json::json!({"Children":[
        {"SensorId":"/intelcpu/0/temperature/1","Text":"CPU Core #2","Type":"Temperature","Value":"140 °F"},
        {"SensorId":"/intelcpu/0/temperature/2","Text":"CPU Core #1 Distance to TjMax","Type":"Temperature","RawValue":88.0},
        {"SensorId":"/intelcpu/0/temperature/3","Text":"CPU Package","Type":"Temperature","RawValue":73.0},
        {"SensorId":"/intelcpu/0/clock/2","Text":"CPU Core #2","Type":"Clock","RawValue":"3,75 GHz"},
        {"SensorId":"/intelcpu/0/clock/1","Text":"CPU Core #1","Type":"Clock","RawValue":"4600 Hz"},
        {"SensorId":"/intelcpu/0/clock/3","Text":"CPU Core #3","Type":"Clock","RawValue":999999},
        {"SensorId":"/gpu-nvidia/0/temperature/1","Text":"CPU Core #2","Type":"Temperature","RawValue":88.0}
    ]}));
    assert_eq!(
        (s.cpu_core_max_c, s.cpu_core_max_mhz, s.cpu_temp),
        (60., 3750., 73.)
    );
    let a = identify(&serde_json::json!({"Children":[
        {"SensorId":"/amdcpu/0/clock/0","Text":"Core #1","Type":"Clock","RawValue":4800},
        {"SensorId":"/amdcpu/0/temperature/1","Text":"Core (Tctl/Tdie)","Type":"Temperature","RawValue":72.0},
        {"SensorId":"/amdcpu/0/temperature/2","Text":"CPU Core #3","Type":"Temperature","Value":"98 K"}
    ]}));
    assert_eq!(a.cpu_core_max_mhz, 4800.);
    assert!(a.cpu_core_max_c.is_nan());
    assert_eq!(a.cpu_temp, 72.);
    let empty = identify(&serde_json::json!({}));
    assert!(empty.cpu_core_max_c.is_nan() && empty.cpu_core_max_mhz.is_nan());
}
