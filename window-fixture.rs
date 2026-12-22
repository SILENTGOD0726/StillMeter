//! Standalone, disposable test window. Build as build/window-fixture.exe.
#![windows_subsystem = "windows"]
type H = *mut std::ffi::c_void;
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        instance: H,
        param: H,
    ) -> H;
    fn IsWindow(h: H) -> i32;
    fn PeekMessageW(msg: *mut u64, h: H, min: u32, max: u32, remove: u32) -> i32;
    fn DispatchMessageW(msg: *const u64) -> isize;
}
fn main() {
    unsafe {
        let nil = std::ptr::null_mut();
        let title: Vec<u16> = "StillMeter test window\0".encode_utf16().collect();
        let cls: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let h = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            0x10c80000,
            20,
            20,
            220,
            64,
            nil,
            nil,
            nil,
            nil,
        );
        assert!(!h.is_null());
        let mut msg = [0u64; 16];
        for _ in 0..750 {
            while PeekMessageW(msg.as_mut_ptr(), nil, 0, 0, 1) != 0 {
                DispatchMessageW(msg.as_ptr());
            }
            if IsWindow(h) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::process::exit(2)
    }
}
