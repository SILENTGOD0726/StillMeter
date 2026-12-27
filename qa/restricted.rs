//! Integration test only. Run another copy of this test binary with less
//! access. No account, policy, or permission changes persist beyond the child.
use super::*;
use windows_sys::Win32::{Security::*, System::Threading::*};

struct LocalHandle(HANDLE);
impl Drop for LocalHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn group(kind: WELL_KNOWN_SID_TYPE) -> [u32; 20] {
    let mut buf = [0u32; 20];
    let mut len = size_of::<[u32; 20]>() as u32;
    unsafe {
        assert_ne!(
            CreateWellKnownSid(kind, null_mut(), buf.as_mut_ptr().cast(), &mut len),
            0
        );
    }
    buf
}
fn groups() -> [[u32; 20]; 2] {
    [
        group(WinBuiltinAdministratorsSid),
        group(WinBuiltinPerfLoggingUsersSid),
    ]
}
#[test]
#[ignore = "explicit Windows integration test, restricted copy of this test process only"]
fn restricted_windows_monitor() {
    unsafe {
        let mut own = null_mut();
        assert_ne!(
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY,
                &mut own
            ),
            0
        );
        let own = LocalHandle(own);
        let mut ids = groups();
        let disabled = ids.each_mut().map(|g| SID_AND_ATTRIBUTES {
            Sid: g.as_mut_ptr().cast(),
            Attributes: 0,
        });
        let mut reduced = null_mut();
        assert_ne!(
            CreateRestrictedToken(
                own.0,
                DISABLE_MAX_PRIVILEGE,
                disabled.len() as u32,
                disabled.as_ptr(),
                0,
                null(),
                0,
                null(),
                &mut reduced
            ),
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        let reduced = LocalHandle(reduced);
        use std::os::windows::ffi::OsStrExt;
        let exe: Vec<u16> = std::env::current_exe()
            .unwrap()
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let mut cmd = wide(
            "StillMeterTest.exe --ignored --exact checks::restricted::limited_child --nocapture",
        );
        let mut startup: STARTUPINFOW = zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = zeroed();
        assert_ne!(
            CreateProcessAsUserW(
                reduced.0,
                exe.as_ptr(),
                cmd.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_NO_WINDOW,
                null(),
                null(),
                &startup,
                &mut pi
            ),
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        let process = LocalHandle(pi.hProcess);
        let _thread = LocalHandle(pi.hThread);
        assert_eq!(WaitForSingleObject(process.0, 30000), WAIT_OBJECT_0);
        let mut code = 0;
        assert_ne!(GetExitCodeProcess(process.0, &mut code), 0);
        assert_eq!(code, 42, "restricted user test failed");
    }
}
#[test]
#[ignore = "only run via restricted_windows_monitor"]
fn limited_child() {
    for mut sid in groups() {
        let mut member = 0;
        unsafe {
            assert_ne!(
                CheckTokenMembership(null_mut(), sid.as_mut_ptr().cast(), &mut member),
                0
            );
        }
        assert_eq!(
            member, 0,
            "test requires disabled administrator and trace groups"
        );
    }
    let panel = processes::Panel::new(0);
    let row = panel.find_pid(std::process::id()).unwrap();
    let mut a = App::new();
    a.ephemeral = true;
    a.data.clear();
    let mut worker = workers::Sampler::new().unwrap();
    for idx in 0..3 {
        if idx == 1 {
            a.frames.start(row);
            let start = Instant::now();
            while a.frames.active() && start.elapsed() < Duration::from_secs(5) {
                sleep(Duration::from_millis(50));
                a.frames.poll();
            }
            assert!(!a.frames.active() && a.frames.values.is_empty());
            assert_eq!(a.frames.status, frames::problem(ERROR_ACCESS_DENIED));
        }

        worker.request(null_mut(), 1000, false);
        let start = Instant::now();
        loop {
            if let Some(frame) = worker.take() {
                assert!(
                    !frame.measured_mhz().is_finite() && !frame.measured_core_temp().is_finite()
                );
                if let Some(prior) = a.data.back() {
                    assert!(frame.tick > prior.tick && !frame.gap);
                    assert!(frame.value(0).is_finite() && frame.value(1).is_finite());
                }
                push(&mut a.data, frame);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            sleep(Duration::from_millis(25));
        }
        sleep(Duration::from_secs(1));
    }
    a.selected = 0;
    a.peak();
    let frame = a.review_sample().unwrap();
    assert!(frame.value(0).is_finite() && frame.value(1).is_finite());
    assert!(!a.ranked().unwrap().groups[1].is_empty());
    assert!(a
        .data
        .iter()
        .filter_map(|s| s.top.as_ref())
        .any(|t| !t.groups[0].is_empty()));
    let dest = std::path::Path::new("build").join(format!(
        "restricted-{}-{}.csv",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    csv(&a.data, File::create_new(&dest).unwrap()).unwrap();
    let rows = std::fs::read_to_string(dest).unwrap();
    for (s, line) in a.data.iter().zip(rows.lines().skip(1)).skip(1) {
        let mut fields = line.split(',').skip(1);
        for col in 0..=1 {
            assert_eq!(fields.next().unwrap(), format!("{:.2}", s.value(col)));
        }
    }
    assert_eq!(rows.lines().count(), 4);
    assert!(!rows.to_ascii_lowercase().contains(".exe"));
    // A dedicated success status prevents a mistyped --exact filter from
    // accidentally passing this integration test without running anything.
    std::process::exit(42);
}
