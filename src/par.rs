//! Splits an image into bands of rows and fills them on several threads.
use std::sync::Mutex;

/// Images smaller than this are filled on the calling thread: starting threads would cost more than it saves.
const MIN_PIXELS: usize = 100_000;
/// More bands than threads, so that fast cores take over work from slow ones.
const BANDS_PER_THREAD: usize = 4;

fn threads() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

/// Calls `fill(first_row, band)` until every row of `image` (rows of `width` pixels) has been handed out once.
pub fn rows(image: &mut [u32], width: usize, fill: impl Fn(usize, &mut [u32]) + Sync) {
    let n = threads();
    if n < 2 || width == 0 || image.len() < MIN_PIXELS { return fill(0, image); }
    let band = (image.len() / width).div_ceil(n * BANDS_PER_THREAD).max(1);
    let queue = Mutex::new(image.chunks_mut(band * width).enumerate());
    let work = || loop {
        let next = queue.lock().unwrap().next();
        let Some((i, rows)) = next else { break };
        fill(i * band, rows);
    };
    std::thread::scope(|s| {
        for _ in 1..n { s.spawn(work); }
        work();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_row_is_filled_once() {
        for (w, h) in [(7, 3), (640, 401), (1920, 1199)] {
            let mut image = vec![0u32; w * h];
            super::rows(&mut image, w, |first, band| {
                for (i, row) in band.chunks_mut(w).enumerate() { for p in row { *p += (first + i) as u32 + 1; } }
            });
            assert!(image.iter().enumerate().all(|(i, &p)| p == (i / w) as u32 + 1), "{w}x{h}");
        }
    }
}
