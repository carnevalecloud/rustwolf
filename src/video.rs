//! Presentation: window layout, view-size settings and compositing of the 3D view and the
//! 320x200 UI layer into an output buffer of any resolution.
use crate::render::{SCREEN_H, SCREEN_W};

pub const MIN_SIZE: i32 = 4;
pub const MAX_SIZE: i32 = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// Original "view size" 4..=19 (19 = full width above the status bar), 20 = full screen without status bar.
    pub view_size: i32,
    /// 0 = classic (the original's 320x200 pixels), 1 = native resolution, 2..6 = chunky pixels of that size.
    pub pixel_size: i32,
    /// Use the whole window width (native/chunky pixels only); otherwise the picture is limited to 4:3.
    pub widescreen: bool,
    pub fullscreen: bool,
    /// 0 = original flat lighting, 1 = distance fog, 2 = fog + lamps + dynamic lights.
    pub lighting: u8,
    /// Portrait screens: percent of the usable height used by the picture (0 = automatic 4:3).
    pub portrait_split: i32,
    /// Portrait screens: the picture fills the whole screen height, controls are drawn over it.
    pub portrait_fill: bool,
    /// Render the 3D view at twice the resolution each way and average it down.
    pub antialias: bool,
}

impl Default for Settings {
    fn default() -> Self { Settings { view_size: 15, pixel_size: 0, widescreen: false, fullscreen: false, lighting: 0, portrait_split: 0, portrait_fill: false, antialias: false } }
}

fn path() -> std::path::PathBuf { crate::save::dir().join("settings.txt") }

impl Settings {
    pub fn settings_size(&self) -> i32 { self.view_size }

    pub fn load() -> Self {
        let mut s = Settings::default();
        if let Ok(t) = std::fs::read_to_string(path()) {
            for line in t.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                match k.trim() {
                    "view_size" => if let Ok(n) = v.trim().parse::<i32>() { s.view_size = n.clamp(MIN_SIZE, MAX_SIZE); },
                    "pixel_size" => if let Ok(n) = v.trim().parse::<i32>() { s.pixel_size = n.clamp(0, 6); },
                    "widescreen" => s.widescreen = v.trim() == "1",
                    "fullscreen" => s.fullscreen = v.trim() == "1",
                    "portrait_split" => if let Ok(n) = v.trim().parse::<i32>() { s.portrait_split = if n <= 0 { 0 } else { n.clamp(30, 100) }; },
                    "portrait_fill" => s.portrait_fill = v.trim() == "1",
                    "antialias" => s.antialias = v.trim() == "1",
                    "lighting" => if let Ok(n) = v.trim().parse::<u8>() { s.lighting = n.min(2); },
                    _ => {}
                }
            }
        }
        s
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::save::dir());
        let _ = std::fs::write(path(), format!("view_size={}\npixel_size={}\nwidescreen={}\nfullscreen={}\nlighting={}\nportrait_split={}\nportrait_fill={}\nantialias={}\n",
            self.view_size, self.pixel_size, self.widescreen as i32, self.fullscreen as i32, self.lighting, self.portrait_split, self.portrait_fill as i32, self.antialias as i32));
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

/// Where everything goes in an output of `out_w` x `out_h` pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub out_w: i32,
    pub out_h: i32,
    /// The picture area (the whole window, or its centered 4:3 part).
    pub area: Rect,
    /// Where the 3D view is drawn.
    pub view: Rect,
    /// Status bar (None when the view is full screen).
    pub bar: Option<Rect>,
    /// Full-screen 320x200 UI (menus, tally, ...), always 4:3.
    pub ui: Rect,
    /// Internal 3D render resolution.
    pub render_w: usize,
    pub render_h: usize,
    /// Render with the original's non-square pixels.
    pub classic: bool,
}

/// Height of the picture area on a portrait screen of `w` x `h` usable pixels.
pub fn portrait_picture_height(w: i32, h: i32, s: &Settings) -> i32 {
    if s.portrait_fill { h } else if s.portrait_split > 0 { (h * s.portrait_split / 100).clamp(w / 2, h) } else { w * 3 / 4 }
}

pub fn is_portrait(w: i32, h: i32) -> bool { h * 4 > w * 5 }

/// Layout inside the safe area `(left, top, right, bottom)` insets (status bar, notch, gesture bar).
pub fn layout_safe(out_w: i32, out_h: i32, s: &Settings, safe: (i32, i32, i32, i32)) -> Layout {
    let (l, t, r, b) = safe;
    let (iw, ih) = ((out_w - l - r).max(64), (out_h - t - b).max(48));
    let mut lay = layout(iw, ih, s);
    let sh = |r: &mut Rect| { r.x += l; r.y += t; };
    sh(&mut lay.area); sh(&mut lay.view); sh(&mut lay.ui);
    if let Some(b) = lay.bar.as_mut() { sh(b); }
    // the border colour fills the unsafe margins too
    if t > 0 { lay.area.y = 0; lay.area.h += t; }
    lay.out_w = out_w; lay.out_h = out_h;
    lay
}

pub fn layout(out_w: i32, out_h: i32, s: &Settings) -> Layout {
    let (out_w, out_h) = (out_w.max(64), out_h.max(48));
    if is_portrait(out_w, out_h) {
        // portrait: the picture sits at the top, the rest of the screen is left for touch controls
        let ph = portrait_picture_height(out_w, out_h, s);
        let mut inner = layout_box(out_w, ph, s);
        inner.out_h = out_h;
        return inner;
    }
    layout_box(out_w, out_h, s)
}

fn layout_box(out_w: i32, out_h: i32, s: &Settings) -> Layout {
    let (out_w, out_h) = (out_w.max(64), out_h.max(48));
    let tall_custom = out_h * 4 > out_w * 3; // taller than 4:3: square-pixel rendering
    let classic = s.pixel_size == 0 && !tall_custom;
    let aw = if s.widescreen && !classic { out_w } else { out_w.min(out_h * 4 / 3) };
    let area = Rect { x: (out_w - aw) / 2, y: 0, w: aw, h: out_h };
    // 4:3 fit for the UI layer
    let uw = out_w.min(out_h * 4 / 3);
    let ui = Rect { x: (out_w - uw) / 2, y: (out_h - uw * 3 / 4) / 2, w: uw, h: uw * 3 / 4 };
    let bar_h = if s.view_size >= MAX_SIZE { 0 } else { ((out_h * 40 + 100) / 200).min(area.w / 8) };
    let bar_w = (bar_h * 320 / 40).min(area.w);
    let bar = if bar_h > 0 { Some(Rect { x: area.x + (area.w - bar_w) / 2, y: out_h - bar_h, w: bar_w, h: bar_h }) } else { None };
    let avail_h = out_h - bar_h;
    let (vw, vh) = if s.view_size >= MAX_SIZE { (area.w, avail_h) } else {
        // the original's window is size*16 of 320 columns wide
        let f = s.view_size.clamp(MIN_SIZE, 19) as f32 / 20.0;
        (((area.w as f32 * f) as i32).max(16) & !1, ((avail_h as f32 * f) as i32).max(10) & !1)
    };
    let view = Rect { x: area.x + (area.w - vw) / 2, y: (avail_h - vh) / 2, w: vw, h: vh };
    let d = s.pixel_size.max(1);
    let (render_w, render_h) = if classic {
        if s.view_size >= MAX_SIZE { (320, 200) } else { ((s.view_size.clamp(MIN_SIZE, 19) * 16) as usize, (s.view_size.clamp(MIN_SIZE, 19) * 8) as usize) }
    } else if s.pixel_size == 0 {
        // a tall custom picture with classic pixel size: keep the chunky 320-wide look with square pixels
        (320, (320 * view.h.max(1) / view.w.max(1)).max(10) as usize)
    } else { ((view.w / d).max(16) as usize, (view.h / d).max(10) as usize) };
    Layout { out_w, out_h, area, view, bar, ui, render_w, render_h, classic }
}

/// A line of text across the top of the picture, with a shadow so it reads on any background.
pub fn draw_notice(out: &mut [u32], lay: &Layout, font: &crate::gfx::Font, text: &str, pal: &[u32; 256]) {
    const CLEAR: u8 = 255;
    const ROWS: usize = 24;
    let mut line = vec![CLEAR; SCREEN_W * ROWS];
    let x = (SCREEN_W as i32 - font.measure(text) as i32) / 2;
    font.draw(&mut line, x + 1, 5, text, 0);
    font.draw(&mut line, x, 4, text, 0x0f);
    let u = lay.ui;
    for y in 0..u.h * ROWS as i32 / SCREEN_H as i32 {
        let sy = (y as i64 * SCREEN_H as i64 / u.h as i64) as usize;
        for x in 0..u.w {
            let c = line[sy * SCREEN_W + (x as i64 * SCREEN_W as i64 / u.w as i64) as usize];
            let (ox, oy) = (u.x + x, u.y + y);
            if c != CLEAR && ox >= 0 && ox < lay.out_w && oy >= 0 && oy < lay.out_h { out[(oy * lay.out_w + ox) as usize] = pal[c as usize]; }
        }
    }
}

/// Averages each 2x2 block of a `w` x `h` image (0xAARRGGBB) into one pixel of `dst`.
pub fn downsample2(src: &[u32], w: usize, h: usize, dst: &mut Vec<u32>) {
    let dw = w / 2;
    dst.resize(dw * (h / 2), 0);
    crate::par::rows(dst, dw, |first, band| for (i, out) in band.chunks_exact_mut(dw).enumerate() {
        let y = first + i;
        let (top, bottom) = src[y * 2 * w..(y * 2 + 2) * w].split_at(w);
        for ((o, a), b) in out.iter_mut().zip(top.chunks_exact(2)).zip(bottom.chunks_exact(2)) {
            let four = [a[0], a[1], b[0], b[1]];
            // red and blue are summed together: a byte of headroom each holds four values
            let rb = four.iter().map(|p| p & 0x00ff_00ff).sum::<u32>() + 0x0002_0002;
            let g = four.iter().map(|p| p & 0x0000_ff00).sum::<u32>() + 0x0000_0200;
            *o = 0xff00_0000 | ((rb >> 2) & 0x00ff_00ff) | ((g >> 2) & 0x0000_ff00);
        }
    });
}

/// Maps a mouse position in window coordinates to the 320x200 UI layer drawn at `ui` in the output
/// (which has more pixels than the window on high-DPI screens). Points beside the layer fall outside 0..320.
pub fn ui_point(mouse: (i32, i32), window: (u32, u32), output: (u32, u32), ui: Rect) -> (i32, i32) {
    let to_output = |v: i32, win: u32, out: u32| (v as i64 * out as i64 / win.max(1) as i64) as i32;
    let (x, y) = (to_output(mouse.0, window.0, output.0), to_output(mouse.1, window.1, output.1));
    ((x - ui.x) * SCREEN_W as i32 / ui.w.max(1), (y - ui.y) * SCREEN_H as i32 / ui.h.max(1))
}

/// Nearest-neighbour blit of an indexed image into the output.
fn blit_scaled(out: &mut [u32], out_w: i32, out_h: i32, src: &[u8], sw: usize, sh: usize, rect: Rect, pal: &[u32; 256]) {
    if rect.w <= 0 || rect.h <= 0 { return; }
    let xmap: Vec<usize> = (0..rect.w).map(|x| ((x as i64 * sw as i64 / rect.w as i64) as usize).min(sw - 1)).collect();
    for y in rect.y.max(0)..(rect.y + rect.h).min(out_h) {
        let sy = (((y - rect.y) as i64 * sh as i64 / rect.h as i64) as usize).min(sh - 1);
        let row = &src[sy * sw..(sy + 1) * sw];
        let dst = &mut out[y as usize * out_w as usize..(y as usize + 1) * out_w as usize];
        for x in rect.x.max(0)..(rect.x + rect.w).min(out_w) {
            dst[x as usize] = pal[row[xmap[(x - rect.x) as usize]] as usize];
        }
    }
}

/// Fills the margins left of / right of `rect` (within the output) with the image's edge colours.
fn extend_edges(out: &mut [u32], out_w: i32, rect: Rect, out_h: i32, clip: (i32, i32)) {
    for y in rect.y.max(0)..(rect.y + rect.h).min(out_h) {
        let row = &mut out[y as usize * out_w as usize..(y as usize + 1) * out_w as usize];
        let (l, r) = (row[rect.x.max(0) as usize], row[((rect.x + rect.w - 1).min(out_w - 1)) as usize]);
        for x in clip.0.max(0)..rect.x.max(0) { row[x as usize] = l; }
        for x in (rect.x + rect.w).max(0)..clip.1.min(out_w) { row[x as usize] = r; }
    }
}

/// In-game picture: border colour, 3D view, status bar (rows 160..200 of the UI layer).
pub fn compose_game(out: &mut [u32], lay: &Layout, view: &[u32], rw: usize, rh: usize, ui: &[u8], pal: &[u32; 256]) {
    let a = lay.area;
    let (ow, v) = (lay.out_w as usize, lay.view);
    // each row is written once: black outside the picture area, the border colour around the view, then the view
    let xmap: Vec<usize> = (0..v.w.max(0)).map(|x| ((x as i64 * rw as i64 / v.w.max(1) as i64) as usize).min(rw - 1)).collect();
    let inside = |x: i32| x.clamp(0, lay.out_w) as usize;
    crate::par::rows(&mut out[..ow * lay.out_h as usize], ow, |first, band| {
        for (i, row) in band.chunks_mut(ow).enumerate() {
            let y = (first + i) as i32;
            let (left, right) = (inside(v.x), inside(v.x + v.w));
            let in_view = y >= v.y && y < v.y + v.h && left < right;
            let (skip_from, skip_to) = if in_view { (left, right) } else { (ow, ow) };
            for (x, p) in row.iter_mut().enumerate().filter(|(x, _)| *x < skip_from || *x >= skip_to) {
                *p = if (x as i32) >= a.x && (x as i32) < a.x + a.w { pal[0x7f] } else { pal[0] };
            }
            if !in_view { continue; }
            let sy = (((y - v.y) as i64 * rh as i64 / v.h as i64) as usize).min(rh - 1);
            let src = &view[sy * rw..(sy + 1) * rw];
            let first_x = (left as i32 - v.x) as usize;
            if v.w as usize == rw {
                row[left..right].copy_from_slice(&src[first_x..first_x + right - left]);
            } else {
                for (p, &sx) in row[left..right].iter_mut().zip(&xmap[first_x..]) { *p = src[sx]; }
            }
        }
    });
    if let Some(b) = lay.bar {
        let bar = &ui[(SCREEN_H - 40) * SCREEN_W..];
        blit_scaled(out, lay.out_w, lay.out_h, bar, SCREEN_W, 40, b, pal);
        extend_edges(out, lay.out_w, b, lay.out_h, (a.x, a.x + a.w));
    }
}

/// Full-screen 320x200 UI layer, centered at 4:3 with the edge colours extended into the side bars.
pub fn compose_ui(out: &mut [u32], lay: &Layout, ui: &[u8], pal: &[u32; 256]) {
    out.fill(pal[0]);
    blit_scaled(out, lay.out_w, lay.out_h, ui, SCREEN_W, SCREEN_H, lay.ui, pal);
    extend_edges(out, lay.out_w, lay.ui, lay.out_h, (0, lay.out_w));
}

#[cfg(test)]
mod tests {
    #[test]
    fn downsample_averages_each_channel() {
        let mut out = Vec::new();
        super::downsample2(&[0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0xffff_ffff], 2, 2, &mut out);
        assert_eq!(out, [0xff80_8080]);
        super::downsample2(&[0xffff_ffff; 16], 4, 4, &mut out);
        assert_eq!(out, [0xffff_ffff; 4]);
    }
}
