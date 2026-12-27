//! Thread-owned native handles. Workers send data only, never references to App.
use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender};
pub const SAMPLE: u32 = WM_APP + 96;
pub const PROCESSES: u32 = WM_APP + 97;
pub const HARDWARE: u32 = WM_APP + 98;

pub struct Job<T>(Receiver<T>);
impl<T: Send + 'static> Job<T> {
    pub fn start(hwnd: HWND, msg: u32, task: impl FnOnce() -> T + Send + 'static) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let window = hwnd as usize;
        std::thread::Builder::new()
            .name("snapshot".into())
            .spawn(move || {
                if tx.send(task()).is_ok() {
                    unsafe {
                        PostMessageW(window as HWND, msg, 0, 0);
                    }
                }
            })
            .ok()?;
        Some(Self(rx))
    }
    pub fn take(job: &mut Option<Self>) -> Option<T> {
        let value = match job.as_ref()?.0.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        *job = None;
        value
    }
}
pub type Inventory = (ram_specs::RamSpecs, Vec<(String, String)>);
#[derive(Clone, Copy)]
struct Request {
    window: usize,
    period: u32,
    gpu: bool,
    epoch: u64,
    display_epoch: u64,
}
pub struct Sampler {
    tx: SyncSender<Request>,
    rx: Receiver<(u64, u64, Sample)>,
    busy: bool,
    epoch: u64,
    display_epoch: u64,
}
impl Sampler {
    pub fn new() -> Option<Self> {
        let (tx, requests) = mpsc::sync_channel::<Request>(1);
        let (results, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("sampling".into())
            .spawn(move || {
                let mut m = Monitor::new();
                let mut epoch = None;
                let mut display_epoch = 0;
                let mut ranking = processes::Tracker::default();
                while let Ok(r) = requests.recv() {
                    if epoch != Some(r.epoch) {
                        m.reset();
                        ranking = Default::default();
                        epoch = Some(r.epoch);
                    }
                    if r.gpu != m.enabled() || display_epoch != r.display_epoch {
                        display_epoch = r.display_epoch;
                        m.set_gpu(r.gpu);
                    }
                    let mut frame = m.sample_at(r.period);
                    ranking.sample(&mut frame);
                    if results.send((r.epoch, r.display_epoch, frame)).is_err() {
                        break;
                    }
                    unsafe {
                        PostMessageW(r.window as HWND, SAMPLE, 0, 0);
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx,
            rx,
            busy: false,
            epoch: 0,
            display_epoch: 0,
        })
    }
    pub fn devices_changed(&mut self) {
        // Discard in-flight frames without resetting CPU, disk, network or process baselines.
        self.display_epoch = self.display_epoch.wrapping_add(1);
    }
    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    // Never queue redundant ticks behind a slow driver call.
    pub fn request(&mut self, hwnd: HWND, period: u32, gpu: bool) {
        if !self.busy {
            self.busy = self
                .tx
                .try_send(Request {
                    window: hwnd as usize,
                    period,
                    gpu,
                    epoch: self.epoch,
                    display_epoch: self.display_epoch,
                })
                .is_ok();
        }
    }
    pub fn take(&mut self) -> Option<Sample> {
        let (epoch, display_epoch, frame) = match self.rx.try_recv() {
            Ok(pair) => pair,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.busy = false;
                if let Some(next) = Self::new() {
                    *self = next;
                }
                return None;
            }
        };
        self.busy = false;
        (epoch == self.epoch && display_epoch == self.display_epoch).then_some(frame)
    }
}

#[test]
fn slow_poll_cannot_queue_or_commit_a_prior_epoch() {
    let mut worker = Sampler::new().unwrap();
    let before = Instant::now();
    worker.request(std::ptr::null_mut(), 250, false);
    worker.reset();
    worker.request(std::ptr::null_mut(), 500, false);
    while worker.busy {
        assert!(worker.take().is_none());
        assert!(before.elapsed().as_secs() < 15);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    worker.request(std::ptr::null_mut(), 1000, false);
    loop {
        if let Some(sample) = worker.take() {
            assert_eq!(sample.period_ms, 1000);
            break;
        }
        assert!(before.elapsed().as_secs() < 15);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn failed_job_releases_slot_without_blocking() {
    let (tx, rx) = mpsc::sync_channel::<u8>(1);
    let mut job = Some(Job(rx));
    assert!(Job::take(&mut job).is_none() && job.is_some());
    drop(tx);
    assert!(Job::take(&mut job).is_none() && job.is_none());
}
