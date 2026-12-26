//! Off-screen D3D11 software renderer for the opt-in Windows trace integration test.
use std::{ffi::c_void, ptr::null_mut, time::Duration};
type Ptr = *mut c_void;
#[repr(C)]
struct Desc {
    mode: [u32; 7],
    sample: [u32; 2],
    usage: u32,
    count: u32,
    window: Ptr,
    windowed: i32,
    swap: u32,
    flags: u32,
}
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExA(
        ex: u32,
        class: *const u8,
        title: *const u8,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Ptr,
        menu: Ptr,
        module: Ptr,
        param: Ptr,
    ) -> Ptr;
    fn ShowWindow(w: Ptr, cmd: i32) -> i32;
    fn DestroyWindow(w: Ptr) -> i32;
}
#[link(name = "d3d11", kind = "raw-dylib")]
extern "system" {
    fn D3D11CreateDeviceAndSwapChain(
        adapter: Ptr,
        driver: u32,
        module: Ptr,
        flags: u32,
        levels: Ptr,
        count: u32,
        version: u32,
        desc: *const Desc,
        chain: *mut Ptr,
        device: *mut Ptr,
        level: Ptr,
        ctx: *mut Ptr,
    ) -> i32;
}
unsafe fn method(obj: Ptr, slot: usize) -> Ptr {
    *(*(obj as *const *const Ptr)).add(slot)
}
fn main() {
    unsafe {
        let z = null_mut();
        let w = CreateWindowExA(
            0x08000080,
            b"STATIC\0".as_ptr(),
            b"StillMeter DXGI test\0".as_ptr(),
            0x80000000,
            -4000,
            -4000,
            160,
            96,
            z,
            z,
            z,
            z,
        );
        assert!(!w.is_null());
        ShowWindow(w, 4);
        let d = Desc {
            mode: [160, 96, 0, 0, 28, 0, 0],
            sample: [1, 0],
            usage: 32,
            count: 2,
            window: w,
            windowed: 1,
            swap: 0,
            flags: 0,
        };
        let (mut sc, mut dev, mut ctx) = (z, z, z);
        assert!(
            D3D11CreateDeviceAndSwapChain(z, 5, z, 0, z, 0, 7, &d, &mut sc, &mut dev, z, &mut ctx)
                >= 0
        );
        let present: unsafe extern "system" fn(Ptr, u32, u32) -> i32 =
            std::mem::transmute(method(sc, 8));
        for i in 0..330 {
            assert!(present(sc, 0, 0) >= 0);
            std::thread::sleep(Duration::from_millis(if i % 60 == 0 { 56 } else { 16 }));
        }
        for obj in [sc, ctx, dev] {
            let release: unsafe extern "system" fn(Ptr) -> u32 =
                std::mem::transmute(method(obj, 2));
            release(obj);
        }
        DestroyWindow(w);
    }
}
