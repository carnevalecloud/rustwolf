//! Floor and ceiling textures for the Textured floors mod. The original data has none, so they are generated here,
//! as 64x64 pages of palette indices (one page is one map tile), column-major like the wall pages.
use crate::assets::PALETTE_6BIT;

pub const SIZE: usize = 64;
pub type Flat = [u8; SIZE * SIZE];

/// The floor colour of the original game.
pub const FLOOR_COLOR: u8 = 0x19;

/// Nearest entry of the game palette (6 bits per channel). Index 255 is the transparency key, so it is left out.
fn nearest(rgb: [i32; 3]) -> u8 {
    (0..255usize).min_by_key(|&i| (0..3).map(|j| { let d = PALETTE_6BIT[i * 3 + j] as i32 - rgb[j]; d * d }).sum::<i32>()).unwrap() as u8
}

/// Deterministic noise in 0..=255.
fn noise(x: usize, y: usize, salt: u32) -> i32 {
    let mut z = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0xc2b2_ae3d);
    z = (z ^ (z >> 15)).wrapping_mul(0x2c1b_3c6d);
    ((z ^ (z >> 13)) & 0xff) as i32
}

/// Builds a page from a brightness function (percent of `base`).
fn page(base: u8, shade: impl Fn(usize, usize) -> i32) -> Box<Flat> {
    let rgb: [i32; 3] = std::array::from_fn(|j| PALETTE_6BIT[base as usize * 3 + j] as i32);
    let mut cache = std::collections::HashMap::new();
    let mut out = Box::new([0u8; SIZE * SIZE]);
    for x in 0..SIZE {
        for y in 0..SIZE {
            let s = shade(x, y);
            out[x * SIZE + y] = *cache.entry(s).or_insert_with(|| nearest(rgb.map(|c| (c * s / 100).clamp(0, 63))));
        }
    }
    out
}

/// Rough grass with a few bare patches.
pub fn grass() -> Box<Flat> {
    let green = nearest([10, 30, 6]);
    let soil = nearest([26, 18, 8]);
    let blades = page(green, |x, y| 100 + (noise(x, y / 2, 5) % 7 - 3) * 9 + (noise(x / 8, y / 8, 6) % 5 - 2) * 6);
    let bare = page(soil, |x, y| 100 + (noise(x, y, 7) % 5 - 2) * 7);
    let mut out = blades;
    for x in 0..SIZE {
        for y in 0..SIZE {
            if noise(x / 4, y / 4, 8) + noise(x / 2, y / 2, 9) / 4 > 265 { out[x * SIZE + y] = bare[x * SIZE + y]; }
        }
    }
    out
}

/// Trodden earth with pebbles.
pub fn dirt() -> Box<Flat> {
    page(nearest([24, 17, 9]), |x, y| {
        let pebble = if noise(x / 3, y / 3, 14) > 232 { 40 } else { 0 };
        100 + pebble + (noise(x / 2, y / 2, 15) % 5 - 2) * 8 + (noise(x / 16, y / 16, 16) % 3 - 1) * 10
    })
}

/// A rough rock roof.
pub fn rock() -> Box<Flat> {
    page(nearest([17, 14, 13]), |x, y| 100 + (noise(x / 8, y / 8, 17) % 7 - 3) * 10 + (noise(x / 3, y / 3, 18) % 5 - 2) * 7)
}

/// Floor boards, four to a tile, with staggered ends.
pub fn planks() -> Box<Flat> {
    page(nearest([30, 18, 7]), |x, y| {
        let board = x / 16;
        if x % 16 == 0 || (y + board * 23) % 64 == 0 { return 50; }
        100 + (noise(board, 0, 19) % 3 - 1) * 9 + (noise(x, y / 8, 20) % 5 - 2) * 5
    })
}

/// A dark boarded ceiling crossed by a heavy beam.
pub fn beams() -> Box<Flat> {
    page(nearest([20, 12, 5]), |x, y| {
        if y < 12 { return 150 + (noise(x / 8, y, 21) % 3 - 1) * 8 - if y == 0 || y == 11 { 60 } else { 0 }; }
        if x % 16 == 0 { return 55; }
        90 + (noise(x, y / 8, 22) % 5 - 2) * 5
    })
}

/// Width and height of the sky panorama; the width wraps.
pub const SKY_W: usize = 1024;
pub const SKY_H: usize = 128;

/// Blue sky with clouds, paler at the horizon. Row-major, row 0 at the top.
pub fn sky() -> Vec<u8> {
    // smoothly interpolated noise on a grid of `cell` pixels that repeats across the width
    let soft = |x: usize, y: usize, cell: usize, salt: u32| -> f32 {
        let across = SKY_W / cell;
        let corner = |i: usize, j: usize| noise(i % across, j, salt) as f32 / 255.0;
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (i, j) = (x / cell, y / cell);
        let (tx, ty) = (ease((x % cell) as f32 / cell as f32), ease((y % cell) as f32 / cell as f32));
        let top = corner(i, j) * (1.0 - tx) + corner(i + 1, j) * tx;
        let bottom = corner(i, j + 1) * (1.0 - tx) + corner(i + 1, j + 1) * tx;
        top * (1.0 - ty) + bottom * ty
    };
    let mut cache = std::collections::HashMap::new();
    let mut out = vec![0u8; SKY_W * SKY_H];
    for y in 0..SKY_H {
        let down = y as f32 / SKY_H as f32;
        let blue = [14.0 + 30.0 * down, 28.0 + 24.0 * down, 52.0 + 8.0 * down];
        for x in 0..SKY_W {
            // clouds are wider than they are tall
            let n = soft(x, y * 3, 128, 11) * 0.55 + soft(x, y * 3, 64, 12) * 0.3 + soft(x, y * 3, 16, 13) * 0.15;
            let cloud = ((n - 0.5) * 3.5).clamp(0.0, 1.0);
            // the palette has few blues: an ordered dither hides the steps between them
            const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
            let dither = BAYER[(y % 4) * 4 + x % 4] - 8;
            let rgb: [i32; 3] = std::array::from_fn(|j| ((blue[j] + ([60.0, 60.0, 62.0][j] - blue[j]) * cloud) as i32 + dither).clamp(0, 63));
            out[y * SKY_W + x] = *cache.entry(rgb).or_insert_with(|| nearest(rgb));
        }
    }
    out
}

/// Flagstones: four to a tile, with dark mortar, a lit top-left edge and a speckled face.
pub fn floor() -> Box<Flat> {
    page(FLOOR_COLOR, |x, y| {
        let (u, v) = (x % 32, y % 32);
        if u == 0 || v == 0 { return 55; }
        let slab = noise(x / 32, y / 32, 1) % 3 * 8 - 8;
        let bevel = if u == 1 || v == 1 { 18 } else if u == 31 || v == 31 { -16 } else { 0 };
        100 + slab + bevel + (noise(x / 2, y / 2, 2) % 5 - 2) * 4 + (noise(x, y, 3) % 3 - 1) * 4
    })
}

/// A recessed panel per tile in a frame, tinted with the level's ceiling colour.
pub fn ceiling(color: u8) -> Box<Flat> {
    page(color, |x, y| {
        let edge = x.min(y).min(SIZE - 1 - x).min(SIZE - 1 - y);
        let grain = (noise(x / 2, y / 2, 4) % 3 - 1) * 5;
        grain + match edge {
            0 => 60,
            1..=4 => 120,
            5 | 6 => 70,
            _ => 100,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_textured_and_never_use_the_transparency_key() {
        for p in [floor(), ceiling(0x1d), ceiling(0xbf)] {
            assert!(p.iter().all(|&c| c != 255));
            assert!(p.iter().any(|&c| c != p[0]));
        }
    }
}
