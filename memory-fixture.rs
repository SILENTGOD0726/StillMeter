//! Disposable working-set fixture for the opt-in Windows test.
fn main() {
    let mut buffer = vec![0u8; 128 * 1024 * 1024];
    for (i, page) in buffer.chunks_mut(4096).enumerate() {
        page[0] = (i % 253 + 1) as u8;
    }
    std::hint::black_box(&buffer);
    if std::env::args().any(|s| s == "--retouch") {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for page in buffer.chunks_mut(4096) {
            page[0] = std::hint::black_box(page[0]).wrapping_add(1);
        }
    }
    std::thread::sleep(std::time::Duration::from_secs(12));
    std::hint::black_box(&buffer);
}
