//! Fixed-point math and lookup tables (port of WL_MAIN.C BuildTables/CalcProjection).
use std::f64::consts::PI;

pub const GLOBAL1: i32 = 1 << 16;
pub const TILEGLOBAL: i32 = GLOBAL1;
pub const TILESHIFT: i32 = 16;
pub const ANGLES: usize = 360;
pub const ANGLEQUAD: usize = ANGLES / 4;
pub const FINEANGLES: usize = 3600;
pub const MINDIST: i32 = 0x5800;
pub const FOCALLENGTH: i32 = 0x5700;
pub const VIEWGLOBAL: i32 = 0x10000;

/// Multiply a 16.16 value by a signed 16.16 fraction (truncating toward zero, like FixedByFrac).
#[inline]
pub fn fixed_by_frac(a: i32, b: i32) -> i32 {
    let p = a as i64 * b as i64;
    if p >= 0 { (p >> 16) as i32 } else { -((-p) >> 16) as i32 }
}

pub struct Tables {
    pub finetangent: [i32; FINEANGLES / 4],
    pub sintable: [i32; ANGLES + ANGLES / 4],
    pub pixelangle: Vec<i32>,
    pub scale: i32,
    pub heightnumerator: i32,
    /// Horizontal / vertical pixels per original (320x160-view) pixel.
    pub hscale: f32,
    pub vscale: f32,
}

impl Tables {
    /// Tables for a view of `view_w` x `view_h` square pixels. The original 320x160 view is shown on a
    /// 4:3 screen with 1.2x tall pixels (192 units tall), so one original pixel is `view_h/192` pixels wide
    /// and `view_h/160` tall. Wider views see more to the sides (Hor+).
    pub fn new(view_w: usize, view_h: usize) -> Self {
        // views narrower than 4:3 keep the field of view of a 4:3 view and show more above and below
        let hs = (view_h as f32 / 192.0).min(view_w as f32 / 256.0);
        Self::with_scales(view_w, view_h, hs, hs * 1.2)
    }

    /// Tables for the original's non-square pixels: a view `view_w` wide shows the same picture as the
    /// original 320-wide view scaled by `view_w/320` in both directions.
    pub fn classic(view_w: usize, view_h: usize) -> Self {
        let s = view_w as f32 / 320.0;
        Self::with_scales(view_w, view_h, s, s)
    }

    pub fn with_scales(view_w: usize, view_h: usize, hscale: f32, vscale: f32) -> Self {
        let radtoint = FINEANGLES as f64 / 2.0 / PI;
        let mut finetangent = [0i32; FINEANGLES / 4];
        for i in 0..FINEANGLES / 8 {
            let tang = ((i as f64 + 0.5) / radtoint).tan();
            finetangent[i] = (tang * TILEGLOBAL as f64) as i32;
            finetangent[FINEANGLES / 4 - 1 - i] = (1.0 / tang * TILEGLOBAL as f64) as i32;
        }
        let mut sintable = [0i32; ANGLES + ANGLES / 4];
        for i in 0..sintable.len() {
            sintable[i] = (GLOBAL1 as f64 * (i as f64 * PI / 180.0).sin()).round() as i32;
        }
        // exact values at the quadrant boundaries
        let mut t = Tables { finetangent, sintable, pixelangle: vec![0; view_w], scale: 0, heightnumerator: 0, hscale, vscale };
        t.calc_projection(view_w);
        t
    }

    fn calc_projection(&mut self, view_w: usize) {
        let radtoint = FINEANGLES as f64 / 2.0 / PI;
        let facedist = (FOCALLENGTH + MINDIST) as f64;
        // projection constants of the original 320-wide view
        let scale_orig = (160.0 * facedist / (VIEWGLOBAL as f64 / 2.0)) as i64;
        self.scale = (scale_orig as f64 * self.hscale as f64) as i32;
        self.heightnumerator = (((TILEGLOBAL as i64 * scale_orig) >> 6) as f64 * self.vscale as f64) as i32;
        let proj_w = 320.0 * self.hscale as f64; // the original 320 columns, in our pixels
        let halfview = view_w / 2;
        for i in 0..view_w - halfview {
            let tang = (i as f64 * VIEWGLOBAL as f64 / proj_w) / facedist;
            let intang = (tang.atan() * radtoint) as i32;
            if halfview >= 1 + i { self.pixelangle[halfview - 1 - i] = intang; }
            self.pixelangle[halfview + i] = -intang;
        }
    }

    #[inline]
    pub fn sin(&self, a: usize) -> i32 { self.sintable[a] }
    #[inline]
    pub fn cos(&self, a: usize) -> i32 { self.sintable[a + ANGLES / 4] }
}
