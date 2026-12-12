//! Minimap overlay for the `minimap` mod option: a north-up window around the player drawn over the
//! 3D view. Tiles appear once the player has seen them (unless `minimap_reveal_all`).
use crate::actors::FL_SHOOTABLE;
use crate::fixed::TILESHIFT;
use crate::game::{Level, DOOR as DOOR_BIT, PUSHWALL, TILENUM};

pub struct Minimap {
    serial: u32,
    explored: Vec<bool>,
    pub visible: bool,
}

fn blend(dst: u32, src: u32, a: u32) -> u32 {
    let mix = |s: u32, d: u32| (s * a + d * (255 - a)) / 255;
    0xff00_0000 | mix((src >> 16) & 255, (dst >> 16) & 255) << 16 | mix((src >> 8) & 255, (dst >> 8) & 255) << 8 | mix(src & 255, dst & 255)
}

const WALL: u32 = 0xff7f93d6;
const FLOOR: u32 = 0xff3c3c46;
const ELEVATOR: u32 = 0xff40d060;
const DOOR: u32 = 0xffc88c3c;
const GOLD_DOOR: u32 = 0xffffd23c;
const SILVER_DOOR: u32 = 0xffe6e6f0;
const ENEMY: u32 = 0xffe03232;
const PLAYER: u32 = 0xffffffff;

impl Minimap {
    pub fn new() -> Self { Minimap { serial: u32::MAX, explored: Vec::new(), visible: true } }

    /// Remembers the tiles the renderer saw this frame (call after drawing the 3D view).
    pub fn update(&mut self, lv: &Level) {
        let (w, h) = (lv.width(), lv.height());
        if self.serial != lv.serial {
            self.serial = lv.serial;
            self.explored = vec![false; w * h];
        }
        for x in 0..w { for y in 0..h { if lv.spotvis[x][y] { self.explored[y * w + x] = true; } } }
        let (px, py) = (lv.player.tilex, lv.player.tiley);
        for dx in -1..=1 { for dy in -1..=1 {
            let (x, y) = (px + dx, py + dy);
            if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) { self.explored[y as usize * w + x as usize] = true; }
        } }
    }

    pub fn draw(&self, screen: &mut [u32], vw: usize, vh: usize, lv: &Level) {
        let cfg = crate::modcfg::get();
        let (w, h) = (lv.width(), lv.height());
        let reveal = cfg.minimap_reveal_all || lv.cheat_map;
        let n = (cfg.minimap_tiles | 1).clamp(9, 41) as i32;
        let cell = ((vh as i32 * 38 / 100) / n).min((vw as i32 / 3) / n).max(2);
        let size = cell * n;
        let (ox, oy) = (vw as i32 - size - 4, 4);
        if ox < 0 || oy + size > vh as i32 { return; }
        let (cx, cy) = (lv.player.tilex, lv.player.tiley);
        let half = n / 2;
        let put = |screen: &mut [u32], x: i32, y: i32, c: u32, a: u32| {
            if x >= ox && x < ox + size && y >= oy && y < oy + size {
                let i = y as usize * vw + x as usize;
                screen[i] = blend(screen[i], c, a);
            }
        };
        // background
        for y in oy..oy + size { for x in ox..ox + size { put(screen, x, y, 0xff000000, 130); } }
        for j in 0..n {
            for i in 0..n {
                let (tx, ty) = (cx + i - half, cy + j - half);
                if !(0..w as i32).contains(&tx) || !(0..h as i32).contains(&ty) { continue; }
                let (ux, uy) = (tx as usize, ty as usize);
                if !reveal && !self.explored[uy * w + ux] { continue; }
                let t = lv.tilemap[ux][uy];
                let is_wall = |x: i32, y: i32| (0..w as i32).contains(&x) && (0..h as i32).contains(&y)
                    && { let v = lv.tilemap[x as usize][y as usize]; v != 0 && v & PUSHWALL != DOOR_BIT };
                // solid wall interiors stay empty so the outline of the rooms reads clearly
                if t != 0 && t & PUSHWALL != DOOR_BIT && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dy)| is_wall(tx + dx, ty + dy)) { continue; }
                let col = if t & PUSHWALL == DOOR_BIT {
                    match lv.doors.get((t & TILENUM) as usize).map_or(0, |d| d.lock) { 1 => GOLD_DOOR, 2 => SILVER_DOOR, _ => DOOR }
                } else if t != 0 { if t & TILENUM == 21 { ELEVATOR } else { WALL } } else { FLOOR };
                for y in 0..cell { for x in 0..cell { put(screen, ox + i * cell + x, oy + j * cell + y, col, 235); } }
            }
        }
        if cfg.minimap_enemies || lv.cheat_map {
            for a in lv.actors.iter().filter(|a| !a.removed && a.flags & FL_SHOOTABLE != 0) {
                let (i, j) = (a.tilex - cx + half, a.tiley - cy + half);
                if !(0..n).contains(&i) || !(0..n).contains(&j) { continue; }
                if !reveal && !self.explored[a.tiley as usize * w + a.tilex as usize] { continue; }
                let d = (cell / 2).max(1);
                for y in 0..cell - d + 1 { for x in 0..cell - d + 1 { put(screen, ox + i * cell + d / 2 + x, oy + j * cell + d / 2 + y, ENEMY, 255); } }
            }
        }
        // player: position within the tile plus a facing line
        let frac = |v: i32| ((v & ((1 << TILESHIFT) - 1)) as f32) / (1 << TILESHIFT) as f32;
        let px = ox as f32 + (half as f32 + frac(lv.player.x)) * cell as f32;
        let py = oy as f32 + (half as f32 + frac(lv.player.y)) * cell as f32;
        let ang = (lv.player.angle as f32).to_radians();
        let (dx, dy) = (ang.cos(), -ang.sin());
        let len = cell as f32 * 2.5;
        let steps = (len * 2.0) as i32;
        for s in 0..=steps {
            let f = s as f32 / 2.0;
            put(screen, (px + dx * f) as i32, (py + dy * f) as i32, PLAYER, 255);
        }
        let r = (cell / 3).max(1);
        for y in -r..=r { for x in -r..=r { put(screen, px as i32 + x, py as i32 + y, 0xffffe040, 255); } }
    }
}
