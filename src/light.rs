//! Lighting: a static light map flooded from lamp sprites, short-lived dynamic lights, and the
//! brightness function used by the renderer.
use crate::game::{Static, DOOR};
use crate::grid::Grid;

/// 0 = original flat lighting, 1 = distance fog only, 2 = fog + lamps + dynamic lights.
pub const MODE_OFF: u8 = 0;
pub const MODE_FOG: u8 = 1;
pub const MODE_FULL: u8 = 2;

/// Darkest unlit room brightness.
const AMBIENT: f32 = 0.5;
const LAMP_RADIUS: f32 = 7.5;

#[derive(Clone, Copy)]
pub struct DynLight {
    /// Position in tiles.
    pub x: f32,
    pub y: f32,
    pub power: f32,
    pub radius: f32,
    pub life: i32,
    pub total: i32,
}

/// Sprites that give off light (indices from SPR_STAT_0): floor lamp, chandelier, green ceiling lamp.
pub fn is_lamp(stat_index: usize) -> bool { matches!(stat_index, 3 | 4 | 14) }

/// Builds the static light map: ambient everywhere, brighter around lamps, flooding through open
/// tiles and doors but not through walls.
pub fn build_lightmap(tilemap: &Grid<u16>, statics: &[Static], stat0: usize) -> Vec<f32> {
    let (w, h) = (tilemap.width(), tilemap.height());
    let mut map = vec![AMBIENT; w * h];
    let open = |x: i32, y: i32| -> bool {
        x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && {
            let t = tilemap[x as usize][y as usize];
            t == 0 || t & DOOR != 0
        }
    };
    // distances are kept only for the square a lamp can reach
    const REACH: i32 = LAMP_RADIUS as i32 + 1;
    const SIDE: usize = 2 * REACH as usize + 1;
    for s in statics {
        if s.shapenum < stat0 || !is_lamp(s.shapenum - stat0) { continue; }
        // Dijkstra-ish flood with a small frontier list
        let (sx, sy) = (s.tilex as i32, s.tiley as i32);
        let local = |x: i32, y: i32| (y - sy + REACH) as usize * SIDE + (x - sx + REACH) as usize;
        let mut dist = [f32::MAX; SIDE * SIDE];
        let mut frontier = vec![(sx, sy)];
        dist[local(sx, sy)] = 0.0;
        let mut head = 0;
        while head < frontier.len() {
            let (x, y) = frontier[head];
            head += 1;
            let d0 = dist[local(x, y)];
            for (dx, dy, cost) in [(1, 0, 1.0f32), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 1.41), (1, -1, 1.41), (-1, 1, 1.41), (-1, -1, 1.41)] {
                let (nx, ny) = (x + dx, y + dy);
                if !open(nx, ny) { continue; }
                // no squeezing diagonally between two walls
                if dx != 0 && dy != 0 && !(open(x + dx, y) && open(x, y + dy)) { continue; }
                let nd = d0 + cost;
                if nd > LAMP_RADIUS { continue; }
                if nd < dist[local(nx, ny)] { dist[local(nx, ny)] = nd; frontier.push((nx, ny)); }
            }
        }
        for (i, &d) in dist.iter().enumerate() {
            if d > LAMP_RADIUS { continue; }
            let (x, y) = (sx - REACH + (i % SIDE) as i32, sy - REACH + (i / SIDE) as i32);
            let k = (1.0 - d / LAMP_RADIUS).powf(1.4);
            let m = &mut map[y as usize * w + x as usize];
            *m = (*m + (1.0 - AMBIENT) * k).min(1.0);
        }
    }
    // wall tiles carry no light of their own; interpolation skips them
    for y in 0..h { for x in 0..w { if !open(x as i32, y as i32) { map[y * w + x] = f32::NAN; } } }
    map
}

/// Bilinear sample of the light map at a world point (in tiles), ignoring wall tiles.
pub fn sample(lightmap: &[f32], width: usize, wx: f32, wy: f32) -> f32 {
    let (fx, fy) = (wx - 0.5, wy - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (mut sum, mut wsum) = (0.0f32, 0.0f32);
    for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
        let (x, y) = (x0 as i32 + dx, y0 as i32 + dy);
        if x < 0 || y < 0 || x >= width as i32 || y >= (lightmap.len() / width) as i32 { continue; }
        let v = lightmap[y as usize * width + x as usize];
        if v.is_nan() { continue; }
        sum += v * w;
        wsum += w;
    }
    if wsum > 0.0001 { sum / wsum } else { AMBIENT }
}

/// Distance fog: 1.0 up close, fading to about 0.3 far away.
#[inline]
pub fn fog(d_tiles: f32) -> f32 {
    let r = d_tiles / 12.0;
    0.35 + 0.65 / (1.0 + r * r)
}

/// Brightness (0..=1) of the world point (`wx`,`wy`) (in tiles), `d` tiles from the viewer.
pub fn brightness(mode: u8, lightmap: &[f32], width: usize, dyn_lights: &[DynLight], wx: f32, wy: f32, d: f32) -> f32 {
    match mode {
        MODE_OFF => 1.0,
        MODE_FOG => fog(d),
        _ => {
            let base = sample(lightmap, width, wx, wy);
            let mut b = base * fog(d);
            for l in dyn_lights {
                let (dx, dy) = (wx - l.x, wy - l.y);
                let r = (dx * dx + dy * dy).sqrt() / l.radius;
                let fade = l.life as f32 / l.total as f32;
                b += l.power * fade / (1.0 + r * r * 2.0) * if r < 1.5 { 1.0 } else { 0.0 };
            }
            b.min(1.0)
        }
    }
}
