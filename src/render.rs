//! Ray-casting renderer (port of WL_DRAW.C; the DDA replaces WL_DR_A.ASM).
use crate::assets::Vswap;
use crate::fixed::*;
use crate::game::*;

pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 200;
/// Rows of the 320x200 UI layer taken by the 3D view in the original layout.
pub const VIEW_H: usize = 160;
const DOORWALL_BACK: usize = 8; // DOORWALL = PMSpriteStart - 8

pub struct Renderer {
    /// The 3D view, `vw` x `vh` palette indices.
    /// The 3D view as 0xAARRGGBB pixels.
    pub screen: Vec<u32>,
    /// 64 brightness levels x 256 palette entries, rebuilt when the palette changes.
    lut: Vec<u32>,
    lut_pal: [u32; 256],
    pub light_mode: u8,
    pub classic: bool,
    pub vw: usize,
    pub vh: usize,
    pub tables: Tables,
    wallheight: Vec<i32>,
}

struct Hit {
    page: usize,
    texture: usize, // column index 0..63
    height: i32,
    /// Open tile on the viewer's side of the surface (for lighting).
    wx: f32,
    wy: f32,
}

const NSHADE: usize = 64;

impl Renderer {
    /// `classic`: the original's non-square pixels (1.2x taller than wide); otherwise square pixels.
    pub fn new(vw: usize, vh: usize, classic: bool) -> Self {
        let tables = if classic { Tables::classic(vw, vh) } else { Tables::new(vw, vh) };
        Renderer { screen: vec![0; vw * vh], lut: vec![0; NSHADE * 256], lut_pal: [0; 256], light_mode: crate::light::MODE_OFF, classic, vw, vh, tables, wallheight: vec![0; vw] }
    }

    /// Changes the 3D view size (rebuilds the projection tables).
    pub fn resize(&mut self, vw: usize, vh: usize, classic: bool) {
        if (vw, vh, classic) == (self.vw, self.vh, self.classic) { return; }
        let mode = self.light_mode;
        *self = Renderer::new(vw, vh, classic);
        self.light_mode = mode;
    }

    fn calc_height(&self, vx: i32, vy: i32, vsin: i32, vcos: i32, xint: i32, yint: i32) -> i32 {
        let gxt = fixed_by_frac(xint.wrapping_sub(vx), vcos);
        let gyt = fixed_by_frac(yint.wrapping_sub(vy), vsin);
        let mut nx = gxt - gyt;
        if nx < MINDIST { nx = MINDIST; }
        self.tables.heightnumerator / (nx >> 8).max(1)
    }

    fn rebuild_lut(&mut self, pal: &[u32; 256]) {
        if *pal == self.lut_pal && self.lut[NSHADE * 256 - 1] != 0 { return; }
        for l in 0..NSHADE {
            let f = l as u32;
            for (i, &c) in pal.iter().enumerate() {
                let ch = |sh: u32| (((c >> sh) & 0xff) * f / (NSHADE as u32 - 1)) << sh;
                self.lut[l * 256 + i] = 0xff00_0000 | ch(16) | ch(8) | ch(0);
            }
        }
        self.lut_pal = *pal;
    }

    /// Shade level (0..NSHADE) for a surface in tile (tx,ty) at distance `d` tiles.
    fn level_for(&self, lv: &Level, wx: f32, wy: f32, d: f32) -> usize {
        let b = crate::light::brightness(self.light_mode, &lv.lightmap, &lv.dyn_lights, wx, wy, d);
        ((b * (NSHADE - 1) as f32 + 0.5) as usize).min(NSHADE - 1)
    }

    pub fn draw_frame(&mut self, lv: &mut Level, vs: &Vswap, pal: &[u32; 256]) {
        self.rebuild_lut(pal);
        let doorwall = vs.sprite_start - DOORWALL_BACK;
        let p = &lv.player;
        let ang = p.angle as usize;
        let vsin = self.tables.sin(ang);
        let vcos = self.tables.cos(ang);
        let viewx = p.x - fixed_by_frac(FOCALLENGTH, vcos);
        let viewy = p.y + fixed_by_frac(FOCALLENGTH, vsin);
        let midangle = p.angle * (FINEANGLES / ANGLES) as i32;

        // ceiling and floor
        let ceil = lv.ceiling_color();
        let (vw, vh) = (self.vw, self.vh);
        let (ptx, pty) = (p.x as f32 / TILEGLOBAL as f32, p.y as f32 / TILEGLOBAL as f32);
        let (fx, fy) = (vcos as f32 / TILEGLOBAL as f32, -(vsin as f32) / TILEGLOBAL as f32);
        for y in 0..vh {
            let c = if y < vh / 2 { ceil } else { 0x19 };
            // distance along the view direction at which this row meets the wall base
            let r = ((y as f32 + 0.5) - vh as f32 / 2.0).abs().max(0.5);
            let d = (self.tables.heightnumerator as f32 / (8.0 * r)) / 256.0;
            let (wx, wy) = (ptx + fx * d, pty + fy * d);
            let lvl = self.level_for(lv, wx, wy, d);
            let px = self.lut[lvl * 256 + c as usize];
            self.screen[y * vw..(y + 1) * vw].fill(px);
        }
        lv.spotvis = [[false; MAPSIZE]; MAPSIZE];

        for pixx in 0..vw {
            let mut a = midangle + self.tables.pixelangle[pixx];
            if a < 0 { a += FINEANGLES as i32; }
            if a >= FINEANGLES as i32 { a -= FINEANGLES as i32; }
            let hit = self.cast(lv, doorwall, viewx, viewy, vsin, vcos, a);
            self.wallheight[pixx] = hit.height;
            let lvl = if hit.height > 0 {
                let d = (self.tables.heightnumerator / hit.height.max(1)) as f32 / 256.0;
                self.level_for(lv, hit.wx, hit.wy, d)
            } else { NSHADE - 1 };
            self.draw_wall_column(vs, pixx, &hit, lvl);
        }
        let grabbed = self.draw_sprites(lv, vs, viewx, viewy, vsin, vcos);
        for i in grabbed { lv.get_bonus(i); }
        // player weapon (SimpleScaleShape: full view height, no wall occlusion)
        const WEAPONSCALE: [i32; 4] = [crate::states::spr::KNIFEREADY, crate::states::spr::PISTOLREADY, crate::states::spr::MACHINEGUNREADY, crate::states::spr::CHAINREADY];
        let shape = (WEAPONSCALE[lv.stats.weapon as usize] + lv.weapon_frame) as usize;
        let wlvl = {
            let b = crate::light::brightness(self.light_mode, &lv.lightmap, &lv.dyn_lights, ptx, pty, 0.0).max(0.6);
            ((b * (NSHADE - 1) as f32) as usize).min(NSHADE - 1)
        };
        self.scale_shape_px(vs, vw as i32 / 2, shape, vh as i32 + 1, None, if self.light_mode == crate::light::MODE_OFF { NSHADE - 1 } else { wlvl });
    }

    #[allow(clippy::too_many_arguments)]
    fn cast(&self, lv: &mut Level, doorwall: usize, viewx: i32, viewy: i32, vsin: i32, vcos: i32, angle: i32) -> Hit {
        let ft = &self.tables.finetangent;
        let (xtilestep, ytilestep): (i32, i32);
        let (xstep, ystep): (i32, i32);
        let focaltx = viewx >> TILESHIFT;
        let focalty = viewy >> TILESHIFT;
        let xpd = viewx & (TILEGLOBAL - 1);
        let xpu = TILEGLOBAL - xpd;
        let ypd = viewy & (TILEGLOBAL - 1);
        let ypu = TILEGLOBAL - ypd;
        let (xpartial, ypartial): (i32, i32);
        const D90: i32 = 900;
        const D180: i32 = 1800;
        const D270: i32 = 2700;
        if angle < D90 {
            xtilestep = 1; ytilestep = -1;
            xstep = ft[(D90 - 1 - angle) as usize]; ystep = -ft[angle as usize];
            xpartial = xpu; ypartial = ypd;
        } else if angle < D180 {
            xtilestep = -1; ytilestep = -1;
            xstep = -ft[(angle - D90) as usize]; ystep = -ft[(D180 - 1 - angle) as usize];
            xpartial = xpd; ypartial = ypd;
        } else if angle < D270 {
            xtilestep = -1; ytilestep = 1;
            xstep = -ft[(D270 - 1 - angle) as usize]; ystep = ft[(angle - D180) as usize];
            xpartial = xpd; ypartial = ypu;
        } else {
            xtilestep = 1; ytilestep = 1;
            xstep = ft[(angle - D270) as usize]; ystep = ft[(FINEANGLES as i32 - 1 - angle) as usize];
            xpartial = xpu; ypartial = ypu;
        }
        let mulf = |a: i32, b: i32| -> i32 { ((a as i64 * b as i64) >> 16) as i32 };
        let mut yintercept = viewy.wrapping_add(if ystep >= 0 { mulf(ystep, xpartial) } else { -mulf(-ystep, xpartial) });
        let mut xtile = focaltx + xtilestep;
        let mut xintercept = viewx.wrapping_add(if xstep >= 0 { mulf(xstep, ypartial) } else { -mulf(-xstep, ypartial) });
        let mut ytile = focalty + ytilestep;

        loop {
            let yinttile = yintercept >> TILESHIFT;
            let xinttile = xintercept >> TILESHIFT;
            let vertical_first = if ytilestep == -1 { yinttile > ytile } else { yinttile < ytile };
            if vertical_first {
                if xtile < 0 || xtile >= 64 || yinttile < 0 || yinttile >= 64 { return Hit { page: 0, texture: 0, height: 0, wx: 0.0, wy: 0.0 }; }
                let (tx, ty) = (xtile as usize, yinttile as usize);
                lv.spotvis[tx][ty] = true;
                let tile = lv.tilemap[tx][ty];
                if tile != 0 {
                    if tile & 0xc0 == 0xc0 {
                        let ysl = yintercept.wrapping_add(((ystep as i64 * lv.pwall.pos as i64) >> 6) as i32);
                        if (ysl >> TILESHIFT) == yinttile {
                            let offset = lv.pwall.pos << 10;
                            let mut texture = (ysl >> 4) & 0xfc0;
                            let xi = if xtilestep == -1 { texture = 0xfc0 - texture; (xtile << TILESHIFT) + TILEGLOBAL - offset } else { (xtile << TILESHIFT) + offset };
                            let h = self.calc_height(viewx, viewy, vsin, vcos, xi, ysl);
                            return Hit { page: ((tile & 63) as usize - 1) * 2 + 1, texture: texture as usize / 64, height: h, wx: xtile as f32 + if xtilestep > 0 { -0.3 } else { 1.3 }, wy: yintercept as f32 / TILEGLOBAL as f32 };
                        }
                    } else if tile & 0x80 != 0 {
                        // door: crossing at tile centre line
                        let d = &lv.doors[(tile & 0x7f) as usize];
                        if d.vertical {
                            let ymid = yintercept.wrapping_add(ystep / 2);
                            if (ymid >> TILESHIFT) == yinttile && (ymid & 0xffff) >= d.position {
                                let xi = (xtile << TILESHIFT) + 0x8000;
                                let h = self.calc_height(viewx, viewy, vsin, vcos, xi, ymid);
                                let tex = (((ymid - d.position) >> 4) & 0xfc0) as usize / 64;
                                return Hit { page: doorpage(d.lock, doorwall) + 1, texture: tex, height: h, wx: xtile as f32 + if xtilestep > 0 { -0.3 } else { 1.3 }, wy: yintercept as f32 / TILEGLOBAL as f32 };
                            }
                        }
                    } else {
                        let mut texture = ((yintercept >> 4) & 0xfc0) as i32;
                        if xtilestep == -1 { texture = 0xfc0 - texture; }
                        let xi = if xtilestep == -1 { (xtile + 1) << TILESHIFT } else { xtile << TILESHIFT };
                        let h = self.calc_height(viewx, viewy, vsin, vcos, xi, yintercept);
                        let page = if tile & 0x40 != 0 {
                            let nx = (xtile - xtilestep) as usize;
                            if lv.tilemap[nx][ty] & 0x80 != 0 { doorwall + 3 } else { ((tile & !0x40) as usize - 1) * 2 + 1 }
                        } else { (tile as usize - 1) * 2 + 1 };
                        return Hit { page, texture: texture as usize / 64, height: h, wx: xtile as f32 + if xtilestep > 0 { -0.3 } else { 1.3 }, wy: yintercept as f32 / TILEGLOBAL as f32 };
                    }
                }
                xtile += xtilestep;
                yintercept = yintercept.wrapping_add(ystep);
            } else {
                if ytile < 0 || ytile >= 64 || xinttile < 0 || xinttile >= 64 { return Hit { page: 0, texture: 0, height: 0, wx: 0.0, wy: 0.0 }; }
                let (tx, ty) = (xinttile as usize, ytile as usize);
                lv.spotvis[tx][ty] = true;
                let tile = lv.tilemap[tx][ty];
                if tile != 0 {
                    if tile & 0xc0 == 0xc0 {
                        let xsl = xintercept.wrapping_add(((xstep as i64 * lv.pwall.pos as i64) >> 6) as i32);
                        if (xsl >> TILESHIFT) == xinttile {
                            let offset = lv.pwall.pos << 10;
                            let mut texture = (xsl >> 4) & 0xfc0;
                            let yi = if ytilestep == -1 { (ytile << TILESHIFT) + TILEGLOBAL - offset } else { texture = 0xfc0 - texture; (ytile << TILESHIFT) + offset };
                            let h = self.calc_height(viewx, viewy, vsin, vcos, xsl, yi);
                            return Hit { page: ((tile & 63) as usize - 1) * 2, texture: texture as usize / 64, height: h, wx: xintercept as f32 / TILEGLOBAL as f32, wy: ytile as f32 + if ytilestep > 0 { -0.3 } else { 1.3 } };
                        }
                    } else if tile & 0x80 != 0 {
                        let d = &lv.doors[(tile & 0x7f) as usize];
                        if !d.vertical {
                            let xmid = xintercept.wrapping_add(xstep / 2);
                            if (xmid >> TILESHIFT) == xinttile && (xmid & 0xffff) >= d.position {
                                let yi = (ytile << TILESHIFT) + 0x8000;
                                let h = self.calc_height(viewx, viewy, vsin, vcos, xmid, yi);
                                let tex = (((xmid - d.position) >> 4) & 0xfc0) as usize / 64;
                                return Hit { page: doorpage(d.lock, doorwall), texture: tex, height: h, wx: xintercept as f32 / TILEGLOBAL as f32, wy: ytile as f32 + if ytilestep > 0 { -0.3 } else { 1.3 } };
                            }
                        }
                    } else {
                        let mut texture = ((xintercept >> 4) & 0xfc0) as i32;
                        let yi = if ytilestep == -1 { (ytile + 1) << TILESHIFT } else { texture = 0xfc0 - texture; ytile << TILESHIFT };
                        let h = self.calc_height(viewx, viewy, vsin, vcos, xintercept, yi);
                        let page = if tile & 0x40 != 0 {
                            let ny = (ytile - ytilestep) as usize;
                            if lv.tilemap[tx][ny] & 0x80 != 0 { doorwall + 2 } else { (tile & !0x40) as usize * 2 - 2 }
                        } else { (tile as usize - 1) * 2 };
                        return Hit { page, texture: texture as usize / 64, height: h, wx: xintercept as f32 / TILEGLOBAL as f32, wy: ytile as f32 + if ytilestep > 0 { -0.3 } else { 1.3 } };
                    }
                }
                ytile += ytilestep;
                xintercept = xintercept.wrapping_add(xstep);
            }
        }
    }

    fn draw_wall_column(&mut self, vs: &Vswap, x: usize, hit: &Hit, level: usize) {
        if hit.height <= 0 { return; }
        // wall heights are quantized to 8 units in the original; keep that only at the original scale
        let h = if self.tables.vscale > 1.01 { hit.height } else { hit.height & !7 };
        let ph = ((h >> 2) as i32).min(self.vh as i32 * 8); // pixel height
        if ph <= 0 { return; }
        let page = vs.wall(hit.page);
        if page.is_empty() { return; }
        let col = &page[hit.texture.min(63) * 64..hit.texture.min(63) * 64 + 64];
        let top = self.vh as i32 / 2 - ph / 2;
        let y0 = top.max(0);
        let y1 = (top + ph).min(self.vh as i32);
        let vw = self.vw;
        // 16.16 stepping through the 64-texel column
        let step = (64i64 << 16) / ph as i64;
        let mut pos = (y0 - top) as i64 * step;
        let lut = &self.lut[level * 256..level * 256 + 256];
        for y in y0..y1 {
            self.screen[y as usize * vw + x] = lut[col[((pos >> 16) as usize).min(63)] as usize];
            pos += step;
        }
    }

    // ---------------------------------------------------------------- sprites

    fn draw_sprites(&mut self, lv: &mut Level, vs: &Vswap, viewx: i32, viewy: i32, vsin: i32, vcos: i32) -> Vec<usize> {
        let mut grabbed = Vec::new();
        struct Vis { viewx: i32, height: i32, shape: usize, wx: f32, wy: f32 }
        let mut vis: Vec<Vis> = Vec::new();
        let centerx = self.vw as i32 / 2 - 1;
        for (si, s) in lv.statics.iter().enumerate() {
            if s.removed { continue; }
            if !lv.spotvis[s.tilex][s.tiley] { continue; }
            let gx = ((s.tilex as i32) << TILESHIFT) + 0x8000 - viewx;
            let gy = ((s.tiley as i32) << TILESHIFT) + 0x8000 - viewy;
            let nx = fixed_by_frac(gx, vcos) - fixed_by_frac(gy, vsin) - 0x2000;
            let ny = fixed_by_frac(gy, vcos) + fixed_by_frac(gx, vsin);
            if nx < TILEGLOBAL && ny > -TILEGLOBAL / 2 && ny < TILEGLOBAL / 2 && s.bonus.is_some() { grabbed.push(si); continue; }
            if nx < MINDIST { continue; }
            let vx = centerx + (ny as i64 * self.tables.scale as i64 / nx as i64) as i32;
            let height = self.tables.heightnumerator / (nx >> 8).max(1);
            if height == 0 { continue; }
            vis.push(Vis { viewx: vx, height, shape: s.shapenum, wx: s.tilex as f32 + 0.5, wy: s.tiley as f32 + 0.5 });
        }
        // active objects
        let tm = &lv.tilemap;
        let sv = &lv.spotvis;
        let mut visible_flags = Vec::new();
        for (k, a) in lv.actors.iter().enumerate() {
            if a.removed { continue; }
            let st = &crate::states::STATES[a.state as usize];
            if st.shape == 0 { continue; }
            let (tx, ty) = (a.tilex as i32, a.tiley as i32);
            let seen = |dx: i32, dy: i32, own: bool| -> bool {
                let (x, y) = (tx + dx, ty + dy);
                if x < 0 || y < 0 || x >= 64 || y >= 64 { return false; }
                sv[x as usize][y as usize] && (own || tm[x as usize][y as usize] == 0)
            };
            let vis_here = seen(0, 0, true)
                || seen(-1, 0, false) || seen(1, 0, false) || seen(-1, -1, false) || seen(0, -1, false)
                || seen(1, -1, false) || seen(-1, 1, false) || seen(0, 1, false) || seen(1, 1, false);
            if !vis_here { visible_flags.push((k, false, 0, 0, 0)); continue; }
            // TransformActor
            let gx = a.x - viewx;
            let gy = a.y - viewy;
            let nx = fixed_by_frac(gx, vcos) - fixed_by_frac(gy, vsin) - 0x4000;
            let ny = fixed_by_frac(gy, vcos) + fixed_by_frac(gx, vsin);
            if nx < MINDIST { visible_flags.push((k, true, nx, 0, 0)); continue; }
            let vx = centerx + (ny as i64 * self.tables.scale as i64 / nx as i64) as i32;
            let height = self.tables.heightnumerator / (nx >> 8).max(1);
            visible_flags.push((k, true, nx, vx, height));
            if height == 0 { continue; }
            let mut shape = st.shape;
            if st.rotate != 0 {
                let viewangle = lv.player.angle + (((centerx - vx) as f32 / self.tables.hscale) as i32) / 8;
                let mut angle = (viewangle - 180) - DIRANGLE[a.dir as usize] + (ANGLES as i32) / 16;
                while angle >= ANGLES as i32 { angle -= ANGLES as i32; }
                while angle < 0 { angle += ANGLES as i32; }
                shape += if st.rotate == 2 { 4 * (angle / (ANGLES as i32 / 2)) } else { angle / (ANGLES as i32 / 8) };
            }
            let mut shape = shape as usize;
            if a.flags & crate::actors::FL_GEFREITER != 0 && (crate::actors::GRD_FIRST..=crate::actors::GRD_LAST).contains(&shape) {
                // Gefreiter frames are the last 49 sprite pages of the mod's VSWAP
                let n = vs.sound_start - vs.sprite_start;
                if n >= 436 + 49 { shape = n - 49 + (shape - crate::actors::GRD_FIRST); }
            }
            vis.push(Vis { viewx: vx, height, shape, wx: a.x as f32 / TILEGLOBAL as f32, wy: a.y as f32 / TILEGLOBAL as f32 });
        }
        for (k, v, nx, vx, h) in visible_flags {
            let a = &mut lv.actors[k];
            if v {
                // store in the original 320-wide view's units so the shooting logic is unchanged
                let ovx = 159 + ((vx - centerx) as f32 / self.tables.hscale).round() as i32;
                a.active = true; a.flags |= crate::actors::FL_VISIBLE; a.transx = nx; a.viewx = ovx; a.viewheight = (h as f32 / self.tables.vscale) as i32;
            }
            else { a.flags &= !crate::actors::FL_VISIBLE; }
        }
        vis.sort_by_key(|v| v.height);
        for v in &vis {
            let d = (self.tables.heightnumerator / v.height.max(1)) as f32 / 256.0;
            let lvl = self.level_for(lv, v.wx, v.wy, d);
            self.scale_shape(vs, v.viewx, v.shape, v.height, lvl);
        }
        grabbed
    }

    fn scale_shape(&mut self, vs: &Vswap, xcenter: i32, shapenum: usize, height: i32, level: usize) {
        let scale = height >> 3;
        if scale == 0 || scale > (self.vh as i32 * 3 / 2) { return; }
        self.scale_shape_px(vs, xcenter, shapenum, scale * 2, Some(height), level);
    }

    /// Draws a sprite `ph` pixels tall (and 5/6 as wide: the original's pixels are 1.2x taller than
    /// wide); `occlude` is the wall-height test value.
    fn scale_shape_px(&mut self, vs: &Vswap, xcenter: i32, shapenum: usize, ph: i32, occlude: Option<i32>, level: usize) {
        let pw = ((ph as f32) * self.tables.hscale / self.tables.vscale).round() as i32;
        let pw = pw.max(1);
        let ph = ph.max(1);
        let (vw, vh) = (self.vw, self.vh);
        let shape = vs.sprite(shapenum);
        if shape.len() < 4 { return; }
        let height = occlude.unwrap_or(0);
        let left = u16::from_le_bytes([shape[0], shape[1]]) as i32;
        let right = u16::from_le_bytes([shape[2], shape[3]]) as i32;
        let x0 = xcenter - pw / 2;
        for sx in x0.max(0)..(x0 + pw).min(vw as i32) {
            if occlude.is_some() && self.wallheight[sx as usize] >= height { continue; }
            let col = ((sx - x0) as i64 * 64 / pw as i64) as i32;
            if col < left || col > right { continue; }
            let ofs = u16::from_le_bytes([shape[4 + (col - left) as usize * 2], shape[5 + (col - left) as usize * 2]]) as usize;
            let mut p = ofs;
            loop {
                let end = u16::from_le_bytes([shape[p], shape[p + 1]]) as i32;
                if end == 0 { break; }
                let corr = i16::from_le_bytes([shape[p + 2], shape[p + 3]]) as i32;
                let start = u16::from_le_bytes([shape[p + 4], shape[p + 5]]) as i32;
                p += 6;
                let (r0, r1) = (start / 2, end / 2);
                let top = vh as i32 / 2 - ph / 2;
                let sy0 = top + (r0 * ph) / 64;
                let sy1 = top + (r1 * ph + 63) / 64;
                for sy in sy0.max(0)..sy1.min(vh as i32) {
                    let ty = (((sy - top) * 64) / ph).clamp(r0, r1 - 1);
                    let idx = (corr + ty) as usize;
                    if idx < shape.len() { self.screen[sy as usize * vw + sx as usize] = self.lut[level * 256 + shape[idx] as usize]; }
                }
            }
        }
    }
}

const DIRANGLE: [i32; 9] = [0, 45, 90, 135, 180, 225, 270, 315, 0];

fn doorpage(lock: u8, doorwall: usize) -> usize {
    match lock {
        0 => doorwall,
        1..=4 => doorwall + 6,
        _ => doorwall + 4,
    }
}
