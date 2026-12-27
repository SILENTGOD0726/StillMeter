use super::*;
use crate::monitor::Status;

fn paused_gpu(load: f64) -> App {
    let mut a = App::new();
    a.ephemeral = true;
    a.paused = true;
    a.monitor.simulate_missing_gpu();
    // The lightweight startup snapshot no longer primes the hardware counters.
    let baseline = a.monitor.sample_at(60_000);
    assert!(baseline.warming_up());
    let mut s = a.monitor.sample_at(60_000);
    assert!(!s.warming_up());
    s.tick -= Duration::from_secs(1);
    s.cpu = 75.;
    s.gpu_enabled = true;
    s.gpu_windows = true;
    s.gpu = load;
    s.windows_memory.dedicated = Some(512. * MIB);
    s.windows_memory.shared = Some(8. * MIB);
    a.data.clear();
    a.data.push_back(s);
    a
}

#[test]
fn paused_gpu_off_and_back_on_never_replays_the_previous_frame() {
    let mut a = paused_gpu(47.);
    assert_eq!(a.current_sample().value(4), 47.);
    assert!(a.monitor.set_gpu(false));
    let off = a.current_sample();
    assert_eq!(off.reading(4).status, Status::Disabled);
    assert!(off.gpu.is_nan());
    assert_eq!(off.windows_memory, windows_cpu::GpuMemory::default());
    assert_eq!(off.value(0), 75.);

    // Follow the UI path without sending any hardware request to the worker.
    a.monitor.background = Some(workers::Sampler::new().unwrap());
    assert!(a.monitor.set_gpu(true));
    for paused in [true, false] {
        a.paused = paused;
        let pending = a.current_sample();
        assert_eq!(pending.reading(4).status, Status::Loading);
        assert!(pending.gpu.is_nan());
        assert_eq!(pending.windows_memory, windows_cpu::GpuMemory::default());
    }
    let original = &a.data[0];
    assert_eq!(original.value(4), 47.);
    assert_eq!(original.windows_memory.dedicated, Some(512. * MIB));
    assert_eq!(original.windows_memory.shared, Some(8. * MIB));
}

#[test]
fn cpu_review_preserves_real_zero_and_controls_after_gpu_is_disabled() {
    let mut a = paused_gpu(0.);
    a.monitor.set_gpu(false);
    let mut off = a.monitor.sample();
    off.tick = a.data[0].tick + Duration::from_secs(1);
    off.cpu = 20.;
    a.data.push_back(off);
    a.selected = 0;
    a.peak();
    assert_eq!(a.review_sample().unwrap().tick, a.data[0].tick);
    let (sx, sy) = a.axes();
    let point = |x: f32, y: f32| ((x * sx) as isize) | (((y * sy) as isize) << 16);
    a.selected = a.target(point(100., 460.));
    assert_eq!(a.selected, 4);
    assert_eq!(a.review_sample().unwrap().reading(4).value, Some(0.));
    assert!(a.has_gpu_history());
    assert_eq!(a.target(point(678., 547.)), AT_TIME);
    assert_eq!(a.target(point(659., 119.)), LIVE);
    assert_ne!(a.target(point(510., 235.)), GPU);
    assert_ne!(a.target(point(400., 433.)), GPU);
    assert!(!a.inspect(review::LEFT + review::WIDTH));
    assert_eq!(a.review_sample().unwrap().reading(4).value, Some(0.));

    // The same time selected from CPU must report disabled, never 0% GPU.
    a.selected = 0;
    assert!(a.inspect(review::LEFT + review::WIDTH));
    a.selected = 4;
    let disabled = a.review_sample().unwrap().reading(4);
    assert_eq!(disabled.status, Status::Disabled);
    assert!(disabled.value.is_none());
    a.pin = None;
    assert_eq!(a.target(point(400., 433.)), GPU);
}

#[test]
fn changing_gpu_sources_keeps_other_counters_warm_at_long_intervals() {
    let mut m = Monitor::new();
    m.background = Some(workers::Sampler::new().unwrap());
    let next = |m: &mut Monitor| {
        let start = Instant::now();
        loop {
            m.request(null_mut(), 60_000);
            sleep(Duration::from_millis(25));
            if let Some(sample) = m.receive() {
                return sample;
            }
            assert!(start.elapsed().as_secs() < 15);
        }
    };
    let first = next(&mut m);
    assert_eq!(first.reading(0).status, Status::Loading);
    // A result already in flight must not leak into the new configuration.
    m.request(null_mut(), 250);
    m.set_gpu(true);
    m.set_gpu(false);
    let off = next(&mut m);
    assert_eq!(off.period_ms, 60_000);
    assert_eq!(off.reading(4).status, Status::Disabled);
    assert!(!off.gap);
    for i in [0, 2, 3] {
        assert_ne!(off.reading(i).status, Status::Loading);
    }
    m.reset();
    assert_eq!(next(&mut m).reading(0).status, Status::Loading);
}
