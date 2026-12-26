//! Save the app's current render using the same draw path as WM_PAINT.
use super::*;
use windows_sys::{core::GUID, Win32::Graphics::GdiPlus::*};
pub fn directory() -> std::io::Result<std::path::PathBuf> {
    Result::Ok(
        std::path::PathBuf::from(
            std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?,
        )
        .join("StillMeter")
        .join("Screenshots"),
    )
}
pub fn save(a: &App) -> std::io::Result<()> {
    let dir = directory()?;
    std::fs::create_dir_all(&dir)?;
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let filename = dir.join(format!("StillMeter-{ms}.png"));
    unsafe {
        let (w, h) = a.size();
        let dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp);
        {
            let c = canvas::Canvas::layout(mem, a);
            a.draw(&c);
        }
        SelectObject(mem, old);
        let mut img = null_mut();
        let encoder = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let ok = GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut img) == 0
            && GdipSaveImageToFile(
                img.cast(),
                wide(&filename.to_string_lossy()).as_ptr(),
                &encoder,
                null(),
            ) == 0;
        if !img.is_null() {
            GdipDisposeImage(img.cast());
        }
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
        if !ok {
            return Err(std::io::Error::other("PNG 编码失败"));
        }
    }
    Result::Ok(())
}
