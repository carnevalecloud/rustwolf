//! On-screen touch controls: a floating move stick, drag-to-turn, action buttons in play, and a
//! d-pad with OK / Back for the menus. In portrait the border between the picture and the control
//! area is a handle that can be dragged to resize the picture. Drawn over the finished frame;
//! produces the same inputs as keys.
//!
//! Feel (see the tests): the stick is analog with a rescaled dead zone (anything up to the ring walks, pushing
//! past the ring runs) and its anchor follows a drifting thumb; look drags are normalised to the screen size and accelerate with
//! flick speed; a thumb on Fire can also turn; buttons accept slightly off-centre taps.
use sdl2::event::Event;
use sdl2::keyboard::Scancode;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Btn { Fire, Use, Weapon, Menu, Up, Down, Left, Right, Ok, Back }

#[derive(Clone, Copy)]
enum Role {
    Stick { ox: f32, oy: f32, x: f32, y: f32 },
    Look { x: f32 },
    Button(Btn),
    /// The fire button: held = firing, and dragging it also turns.
    Fire { x: f32 },
    Handle,
}

struct Finger { id: i64, role: Role }

/// One tic's worth of touch input.
#[derive(Default)]
pub struct Frame {
    /// -1..1, positive = forward / right.
    pub forward: f32,
    pub side: f32,
    /// Horizontal look drag since the last frame, in screen units (1.0 = one screen height), with acceleration applied.
    pub look: f32,
    pub fire: bool,
    pub use_: bool,
    pub weapon_next: bool,
    pub menu: bool,
    /// Menu navigation presses (taps on the d-pad / OK / Back).
    pub keys: Vec<Scancode>,
}

#[derive(Clone, Copy)]
struct Circle { x: f32, y: f32, r: f32 }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind { Button(Btn), StickBase, StickKnob }

struct Sprite { size: i32, px: Vec<u32> }

pub struct Touch {
    fingers: Vec<Finger>,
    look_dx: f32,
    weapon_next: bool,
    menu: bool,
    keys: Vec<Scancode>,
    pub active: bool,
    /// Safe-area insets (left, top, right, bottom) in pixels.
    pub safe: (i32, i32, i32, i32),
    /// Bottom edge of the picture (portrait layouts place the control area below it).
    pic_bottom: f32,
    /// Where the resize handle is (portrait, picture not filling the screen).
    handle_y: Option<f32>,
    /// Latest y the handle was dragged to.
    pub drag_to: Option<i32>,
    /// True once for the frame in which a handle drag ended.
    pub drag_ended: bool,
    cache: HashMap<(Kind, i32, bool), Sprite>,
}

/// Taps up to 20% outside a button still count.
fn hit(c: Circle, x: f32, y: f32) -> bool { let r = c.r * 1.2; (x - c.x).powi(2) + (y - c.y).powi(2) <= r * r }

const STICK_DEAD: f32 = 0.12;
/// Finger distance (in stick radii) at which the anchor starts following; running tops out here.
const STICK_RUN: f32 = 1.3;

/// Analog stick mapping: `(dx, dy)` is the finger offset in stick radii. The result has length 0..1 where 0.5 is
/// the original walking speed and 1.0 the running speed: the dead zone is removed, the ring edge is a full walk,
/// and only a push past the ring ramps up to a run.
fn stick_axes(dx: f32, dy: f32) -> (f32, f32) {
    let mag = dx.hypot(dy);
    if mag <= STICK_DEAD { return (0.0, 0.0); }
    let f = if mag <= 1.0 { 0.5 * (mag - STICK_DEAD) / (1.0 - STICK_DEAD) } else { 0.5 + 0.5 * ((mag - 1.0) / (STICK_RUN - 1.0)).min(1.0) };
    (dx / mag * f, dy / mag * f)
}

/// Look gain for a drag speed `v` (screen heights per tic): slow drags aim precisely, flicks turn up to 2.6x faster.
fn look_gain(v: f32) -> f32 {
    let t = ((v - 0.004) / 0.026).clamp(0.0, 1.0);
    1.0 + 1.6 * t * t * (3.0 - 2.0 * t)
}

/// Moves a stick anchor so the finger is never further than `reach` from it.
fn follow(anchor: (f32, f32), finger: (f32, f32), reach: f32) -> (f32, f32) {
    let (dx, dy) = (finger.0 - anchor.0, finger.1 - anchor.1);
    let d = dx.hypot(dy);
    if d <= reach { return anchor; }
    let k = (d - reach) / d;
    (anchor.0 + dx * k, anchor.1 + dy * k)
}

/// The usable rectangle `(x0, y0, width, height)` inside the safe area.
fn usable(w: f32, h: f32, safe: (i32, i32, i32, i32)) -> (f32, f32, f32, f32) {
    let (l, t, r, b) = (safe.0 as f32, safe.1 as f32, safe.2 as f32, safe.3 as f32);
    (l, t, (w - l - r).max(1.0), (h - t - b).max(1.0))
}

/// Size unit used to scale the controls.
fn unit(uw: f32, uh: f32) -> f32 { if uh > uw { uw * 0.8 } else { uh.min(uw * 0.6) } }

/// Top of the control area in portrait layouts and its height.
fn zone(y0: f32, uh: f32, pic_bottom: f32) -> (f32, f32) {
    let y1 = y0 + uh;
    let zy = if pic_bottom + uh * 0.3 > y1 { y1 - uh * 0.4 } else { pic_bottom };
    (zy, y1 - zy)
}

fn buttons(w: f32, h: f32, in_menu: bool, safe: (i32, i32, i32, i32), pic_bottom: f32) -> Vec<(Btn, Circle)> {
    let (x0, y0, uw, uh) = usable(w, h, safe);
    let u = unit(uw, uh);
    let portrait = uh > uw;
    let (px, py) = (|f: f32| x0 + uw * f, |f: f32| y0 + uh * f);
    if in_menu {
        if portrait {
            let r = uw * 0.085;
            let (cx, cy) = (px(0.27), py(0.80));
            return vec![
                (Btn::Up, Circle { x: cx, y: cy - r * 2.1, r }),
                (Btn::Down, Circle { x: cx, y: cy + r * 2.1, r }),
                (Btn::Left, Circle { x: cx - r * 2.1, y: cy, r }),
                (Btn::Right, Circle { x: cx + r * 2.1, y: cy, r }),
                (Btn::Ok, Circle { x: px(0.78), y: py(0.78), r: uw * 0.13 }),
                (Btn::Back, Circle { x: px(0.62), y: py(0.90), r: uw * 0.09 }),
            ];
        }
        let r = u * 0.075;
        let (cx, cy) = (px(0.14), py(0.62));
        return vec![
            (Btn::Up, Circle { x: cx, y: cy - r * 2.1, r }),
            (Btn::Down, Circle { x: cx, y: cy + r * 2.1, r }),
            (Btn::Left, Circle { x: cx - r * 2.1, y: cy, r }),
            (Btn::Right, Circle { x: cx + r * 2.1, y: cy, r }),
            (Btn::Ok, Circle { x: px(0.88), y: py(0.74), r: u * 0.15 }),
            (Btn::Back, Circle { x: px(0.88) - u * 0.36, y: py(0.86), r: u * 0.11 }),
        ];
    }
    if portrait {
        let (zy, zh) = zone(y0, uh, pic_bottom);
        let rf = (u * 0.20).min(zh * 0.26);
        vec![
            (Btn::Fire, Circle { x: px(0.80), y: zy + zh * 0.50, r: rf }),
            (Btn::Use, Circle { x: px(0.60), y: zy + zh * 0.14, r: rf * 0.6 }),
            (Btn::Weapon, Circle { x: px(0.88), y: zy + zh * 0.12, r: rf * 0.5 }),
            (Btn::Menu, Circle { x: x0 + uw - u * 0.11, y: y0 + u * 0.11, r: u * 0.07 }),
        ]
    } else {
        vec![
            // one column on the right, top to bottom: Use (open), weapon switch, Fire
            (Btn::Fire, Circle { x: px(0.88), y: py(0.75), r: u * 0.17 }),
            (Btn::Use, Circle { x: px(0.88), y: py(0.27), r: u * 0.11 }),
            (Btn::Weapon, Circle { x: px(0.88), y: py(0.47), r: u * 0.09 }),
            (Btn::Menu, Circle { x: x0 + uw - u * 0.11, y: y0 + u * 0.11, r: u * 0.07 }),
        ]
    }
}

/// Resting centre of the move stick.
fn stick_home(w: f32, h: f32, safe: (i32, i32, i32, i32), pic_bottom: f32) -> (f32, f32) {
    let (x0, y0, uw, uh) = usable(w, h, safe);
    if uh > uw { let (zy, zh) = zone(y0, uh, pic_bottom); (x0 + uw * 0.27, zy + zh * 0.5) } else { (x0 + uw * 0.14, y0 + uh * 0.72) }
}

impl Touch {
    pub fn new(active: bool) -> Self {
        Touch { fingers: Vec::new(), look_dx: 0.0, weapon_next: false, menu: false, keys: Vec::new(), active,
                safe: (0, 0, 0, 0), pic_bottom: 0.0, handle_y: None, drag_to: None, drag_ended: false, cache: HashMap::new() }
    }

    /// Tells the controls where the picture ends and whether it can be resized by dragging.
    pub fn set_picture(&mut self, bottom: i32, resizable: bool) {
        self.pic_bottom = bottom as f32;
        self.handle_y = if resizable { Some(bottom as f32 + 10.0) } else { None };
    }

    /// Feed SDL finger events (coordinates are 0..1 of the window).
    pub fn event(&mut self, e: &Event, w: i32, h: i32, in_menu: bool) {
        let (wf, hf) = (w as f32, h as f32);
        match *e {
            Event::FingerDown { finger_id, x, y, .. } => {
                self.active = true;
                let (px, py) = (x * wf, y * hf);
                let (x0, _, uw, uh) = usable(wf, hf, self.safe);
                let u = unit(uw, uh);
                let on_handle = !in_menu && self.handle_y.map_or(false, |hy| (py - hy).abs() < u * 0.11 && (px - (x0 + uw * 0.5)).abs() < uw * 0.3);
                let role = if on_handle {
                    self.drag_to = Some(py as i32);
                    Role::Handle
                } else if let Some((b, _)) = buttons(wf, hf, in_menu, self.safe, self.pic_bottom).into_iter().find(|(_, c)| hit(*c, px, py)) {
                    match b {
                        Btn::Weapon => self.weapon_next = true,
                        Btn::Menu => self.menu = true,
                        Btn::Up => self.keys.push(Scancode::Up),
                        Btn::Down => self.keys.push(Scancode::Down),
                        Btn::Left => self.keys.push(Scancode::Left),
                        Btn::Right => self.keys.push(Scancode::Right),
                        Btn::Ok => self.keys.push(Scancode::Return),
                        Btn::Back => self.keys.push(Scancode::Escape),
                        _ => {}
                    }
                    if b == Btn::Fire { Role::Fire { x: px } } else { Role::Button(b) }
                } else if in_menu {
                    // any other tap in a menu acts as OK (title screen "press any key", text pages)
                    self.keys.push(Scancode::Return);
                    Role::Look { x: px }
                } else if px < x0 + uw * 0.42 && !self.fingers.iter().any(|f| matches!(f.role, Role::Stick { .. })) {
                    Role::Stick { ox: px, oy: py, x: px, y: py }
                } else {
                    Role::Look { x: px }
                };
                self.fingers.push(Finger { id: finger_id, role });
            }
            Event::FingerMotion { finger_id, x, y, .. } => {
                let (px, py) = (x * wf, y * hf);
                let (_, _, uw, uh) = usable(wf, hf, self.safe);
                let reach = unit(uw, uh) * 0.2;
                if let Some(f) = self.fingers.iter_mut().find(|f| f.id == finger_id) {
                    match &mut f.role {
                        Role::Stick { ox, oy, x, y } => {
                            *x = px; *y = py;
                            (*ox, *oy) = follow((*ox, *oy), (px, py), reach * STICK_RUN);
                        }
                        Role::Look { x } | Role::Fire { x } => { self.look_dx += px - *x; *x = px; }
                        Role::Handle => self.drag_to = Some(py as i32),
                        Role::Button(_) => {}
                    }
                }
            }
            Event::FingerUp { finger_id, .. } => {
                if self.fingers.iter().any(|f| f.id == finger_id && matches!(f.role, Role::Handle)) { self.drag_ended = true; }
                self.fingers.retain(|f| f.id != finger_id);
            }
            _ => {}
        }
    }

    pub fn take_frame(&mut self, w: i32, h: i32, tics: i32) -> Frame {
        let (_, _, uw, uh) = usable(w as f32, h as f32, self.safe);
        let (u, reach) = (unit(uw, uh), unit(uw, uh) * 0.2);
        let drag = std::mem::take(&mut self.look_dx) / u;
        let look = drag * look_gain(drag.abs() / tics.max(1) as f32);
        let mut fr = Frame { look, weapon_next: std::mem::take(&mut self.weapon_next),
            menu: std::mem::take(&mut self.menu), keys: std::mem::take(&mut self.keys), ..Default::default() };
        for f in &self.fingers {
            match f.role {
                Role::Stick { ox, oy, x, y } => {
                    let (sx, sy) = stick_axes((x - ox) / reach, (y - oy) / reach);
                    fr.side += sx;
                    fr.forward -= sy;
                }
                Role::Fire { .. } => fr.fire = true,
                Role::Button(Btn::Use) => fr.use_ = true,
                _ => {}
            }
        }
        fr.forward = fr.forward.clamp(-1.0, 1.0);
        fr.side = fr.side.clamp(-1.0, 1.0);
        fr
    }

    /// Draws the controls over the finished frame.
    pub fn draw(&mut self, out: &mut [u32], w: i32, h: i32, in_menu: bool) {
        let (wf, hf) = (w as f32, h as f32);
        let held = |fs: &[Finger], b: Btn| fs.iter().any(|f| matches!(f.role, Role::Button(x) if x == b) || (b == Btn::Fire && matches!(f.role, Role::Fire { .. })));
        for (b, c) in buttons(wf, hf, in_menu, self.safe, self.pic_bottom) {
            let down = held(&self.fingers, b);
            // a held button shrinks a little
            let r = if down { c.r * 0.93 } else { c.r };
            self.blit(out, w, h, Kind::Button(b), r, down, c.x, c.y);
        }
        if in_menu { return; }
        let (x0, _, uw, uh) = usable(wf, hf, self.safe);
        let ring = unit(uw, uh) * 0.2;
        let live = self.fingers.iter().find_map(|f| match f.role {
            Role::Stick { ox, oy, x, y } => {
                let (dx, dy) = (x - ox, y - oy);
                let m = (dx * dx + dy * dy).sqrt().max(0.001);
                let k = if m > ring { ring / m } else { 1.0 };
                Some((ox, oy, ox + dx * k, oy + dy * k))
            }
            _ => None,
        });
        let (bx, by, kx, ky) = live.unwrap_or_else(|| { let (x, y) = stick_home(wf, hf, self.safe, self.pic_bottom); (x, y, x, y) });
        self.blit(out, w, h, Kind::StickBase, ring, live.is_some(), bx, by);
        self.blit(out, w, h, Kind::StickKnob, ring * 0.45, live.is_some(), kx, ky);
        // resize handle
        if let Some(hy) = self.handle_y {
            let dragging = self.fingers.iter().any(|f| matches!(f.role, Role::Handle));
            let (cx, half, th) = (x0 + uw * 0.5, unit(uw, uh) * 0.16, (unit(uw, uh) * 0.022).max(4.0));
            let a = if dragging { 0.95 } else { 0.55 };
            for (dy, aa) in [(th * 0.5, 0.25), (0.0, a)] {
                let y = hy - th * 0.5 + dy;
                for yy in (y as i32)..((y + th) as i32) {
                    for xx in ((cx - half) as i32)..((cx + half) as i32) {
                        let (ex, ey) = ((xx as f32 - (cx - half)).min((cx + half) - xx as f32), (yy as f32 - y).min(y + th - yy as f32));
                        if ex < th * 0.5 && ey < th * 0.5 && (th * 0.5 - ex).hypot(th * 0.5 - ey) > th * 0.5 { continue; }
                        over(out, w, h, xx, yy, if dy == 0.0 { 0xffffff } else { 0x000000 }, aa);
                    }
                }
            }
        }
    }

    fn blit(&mut self, out: &mut [u32], w: i32, h: i32, kind: Kind, r: f32, down: bool, cx: f32, cy: f32) {
        let ri = r.round().max(4.0) as i32;
        let spr = self.cache.entry((kind, ri, down)).or_insert_with(|| render_sprite(kind, ri, down));
        let (x0, y0) = (cx.round() as i32 - spr.size / 2, cy.round() as i32 - spr.size / 2);
        for sy in 0..spr.size {
            let y = y0 + sy;
            if y < 0 || y >= h { continue; }
            for sx in 0..spr.size {
                let x = x0 + sx;
                if x < 0 || x >= w { continue; }
                let p = spr.px[(sy * spr.size + sx) as usize];
                let a = (p >> 24) as f32 / 255.0;
                if a > 0.0 { over(out, w, h, x, y, p & 0xffffff, a); }
            }
        }
    }
}

// ---------------------------------------------------------------- drawing

fn over(out: &mut [u32], w: i32, h: i32, x: i32, y: i32, rgb: u32, a: f32) {
    if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 { return; }
    let p = &mut out[(y * w + x) as usize];
    let da = (*p >> 24) as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    let mix = |s: u32, d: u32| ((s as f32 * a + d as f32 * da * (1.0 - a)) / oa).round().clamp(0.0, 255.0) as u32;
    let (r, g, b) = (mix((rgb >> 16) & 0xff, (*p >> 16) & 0xff), mix((rgb >> 8) & 0xff, (*p >> 8) & 0xff), mix(rgb & 0xff, *p & 0xff));
    *p = ((oa * 255.0).round() as u32) << 24 | r << 16 | g << 8 | b;
}

fn scale_rgb(c: u32, k: f32) -> u32 {
    let f = |v: u32| ((v as f32 * k).round().clamp(0.0, 255.0)) as u32;
    f((c >> 16) & 0xff) << 16 | f((c >> 8) & 0xff) << 8 | f(c & 0xff)
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32, d: u32| (s as f32 + (d as f32 - s as f32) * t).round() as u32;
    f((a >> 16) & 0xff, (b >> 16) & 0xff) << 16 | f((a >> 8) & 0xff, (b >> 8) & 0xff) << 8 | f(a & 0xff, b & 0xff)
}

// signed distance helpers in the button's unit-circle space
fn seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - ax - dx * t).hypot(py - ay - dy * t)
}
fn rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, rad: f32) -> f32 {
    let (qx, qy) = ((px - cx).abs() - hx + rad, (py - cy).abs() - hy + rad);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}
fn triangle(px: f32, py: f32) -> f32 {
    // apex up, softly rounded
    let (a, b, c) = ((0.0, -0.40), (-0.40, 0.30), (0.40, 0.30));
    let e = |p: (f32, f32), q: (f32, f32)| {
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let l = ex.hypot(ey);
        // signed distance to the edge line, positive outside (triangle is clockwise in screen space)
        ((px - p.0) * ey - (py - p.1) * ex) / l * -1.0
    };
    e(a, c).max(e(c, b)).max(e(b, a)) - 0.06
}

fn icon_sd(kind: Kind, x: f32, y: f32) -> f32 {
    match kind {
        Kind::Button(Btn::Fire) => {
            let ring = ((x.hypot(y)) - 0.42).abs() - 0.06;
            let ticks = seg(x, y, 0.0, -0.66, 0.0, -0.26).min(seg(x, y, 0.0, 0.66, 0.0, 0.26))
                .min(seg(x, y, -0.66, 0.0, -0.26, 0.0)).min(seg(x, y, 0.66, 0.0, 0.26, 0.0)) - 0.055;
            ring.min(ticks).min(x.hypot(y) - 0.08)
        }
        Kind::Button(Btn::Use) => {
            // an open door with a handle
            let frame = rbox(x, y, -0.04, 0.0, 0.28, 0.42, 0.05).abs() - 0.05;
            let knob = (x - 0.12).hypot(y - 0.04) - 0.07;
            let swing = seg(x, y, 0.24, -0.34, 0.5, -0.2).min(seg(x, y, 0.24, 0.34, 0.5, 0.2)).min(seg(x, y, 0.5, -0.2, 0.5, 0.2)) - 0.035;
            frame.min(knob).min(swing * 1.0)
        }
        Kind::Button(Btn::Weapon) => {
            let slide = rbox(x, y, -0.02, -0.12, 0.46, 0.13, 0.05);
            let sx = x + 0.20 + (y - 0.2) * 0.35;
            let grip = rbox(sx, y, 0.0, 0.22, 0.11, 0.27, 0.04);
            let guard = seg(x, y, -0.02, 0.02, 0.12, 0.02) - 0.04;
            slide.min(grip).min(guard)
        }
        Kind::Button(Btn::Menu) => {
            rbox(x, y, 0.0, -0.3, 0.4, 0.065, 0.06).min(rbox(x, y, 0.0, 0.0, 0.4, 0.065, 0.06)).min(rbox(x, y, 0.0, 0.3, 0.4, 0.065, 0.06))
        }
        Kind::Button(Btn::Up) => triangle(x, y),
        Kind::Button(Btn::Down) => triangle(x, -y),
        Kind::Button(Btn::Left) => triangle(y, -x),
        Kind::Button(Btn::Right) => triangle(y, x),
        Kind::Button(Btn::Ok) => (seg(x, y, -0.38, 0.0, -0.12, 0.28).min(seg(x, y, -0.12, 0.28, 0.4, -0.3))) - 0.08,
        Kind::Button(Btn::Back) => {
            seg(x, y, -0.4, 0.0, 0.38, 0.0).min(seg(x, y, -0.4, 0.0, -0.1, -0.3)).min(seg(x, y, -0.4, 0.0, -0.1, 0.3)) - 0.07
        }
        _ => 9.0,
    }
}

fn base_color(b: Btn) -> u32 {
    match b {
        Btn::Fire => 0xd8312f,
        Btn::Use => 0xe0a21b,
        Btn::Weapon => 0x5b7aa8,
        Btn::Menu => 0x6a7280,
        Btn::Up | Btn::Down | Btn::Left | Btn::Right => 0x56617a,
        Btn::Ok => 0x2fa84f,
        Btn::Back => 0xc24444,
    }
}

/// Renders a control into an ARGB sprite (straight alpha) of `2r+6` pixels square.
fn render_sprite(kind: Kind, r: i32, down: bool) -> Sprite {
    let size = r * 2 + 8;
    let mut px = vec![0u32; (size * size) as usize];
    let c = size as f32 / 2.0;
    let rf = r as f32;
    let (idle, held) = (0.62, 0.9);
    let mut put = |f: &dyn Fn(f32, f32) -> (u32, f32), shape: &dyn Fn(f32, f32) -> f32| {
        for y in 0..size {
            for x in 0..size {
                let (nx, ny) = ((x as f32 + 0.5 - c) / rf, (y as f32 + 0.5 - c) / rf);
                let cov = (0.5 - shape(nx, ny) * rf).clamp(0.0, 1.0);
                if cov <= 0.0 { continue; }
                let (rgb, a) = f(nx, ny);
                over(&mut px, size, size, x, y, rgb, a * cov);
            }
        }
    };
    match kind {
        Kind::Button(b) => {
            let col = base_color(b);
            let alpha = if down { held } else { idle };
            // soft shadow
            put(&|_, _| (0x000000, 0.35), &|x, y| (x - 0.02).hypot(y - 0.06) - 0.97);
            // body: lighter at the top, darker at the bottom
            put(&|_, y| (lerp_rgb(scale_rgb(col, 1.35), scale_rgb(col, 0.65), ((y + 1.0) / 2.0).clamp(0.0, 1.0)), alpha), &|x, y| x.hypot(y) - 0.94);
            // rim
            put(&|_, y| (0xffffff, if y < 0.0 { 0.65 } else { 0.28 }), &|x, y| (x.hypot(y) - 0.92).abs() - 0.035);
            // glare on the upper half
            put(&|_, y| (0xffffff, 0.22 * (1.0 - (y + 0.9) / 0.8).clamp(0.0, 1.0)), &|x, y| ((x / 0.75).hypot((y + 0.45) / 0.42)) - 1.0);
            // icon with a faint shadow underneath
            let k = if matches!(b, Btn::Fire) { 1.0 } else { 1.0 };
            put(&|_, _| (0x000000, 0.35), &|x, y| icon_sd(kind, (x - 0.02) / k, (y - 0.04) / k));
            put(&|_, _| (0xffffff, 0.96), &|x, y| icon_sd(kind, x / k, y / k));
        }
        Kind::StickBase => {
            let a = if down { 0.30 } else { 0.18 };
            put(&|_, y| (lerp_rgb(0x2a2f3a, 0x0e1016, ((y + 1.0) / 2.0).clamp(0.0, 1.0)), a + 0.1), &|x, y| x.hypot(y) - 0.96);
            put(&|_, _| (0xffffff, if down { 0.55 } else { 0.35 }), &|x, y| (x.hypot(y) - 0.94).abs() - 0.025);
            // faint direction marks
            put(&|_, _| (0xffffff, 0.30), &|x, y| {
                let t = seg(x, y, 0.0, -0.80, 0.0, -0.66).min(seg(x, y, 0.0, 0.80, 0.0, 0.66))
                    .min(seg(x, y, -0.80, 0.0, -0.66, 0.0)).min(seg(x, y, 0.80, 0.0, 0.66, 0.0));
                t - 0.03
            });
        }
        Kind::StickKnob => {
            let a = if down { 0.92 } else { 0.55 };
            put(&|_, _| (0x000000, 0.35), &|x, y| (x - 0.03).hypot(y - 0.08) - 0.96);
            put(&|_, y| (lerp_rgb(0xf2f4f8, 0x8d95a6, ((y + 1.0) / 2.0).clamp(0.0, 1.0)), a), &|x, y| x.hypot(y) - 0.94);
            put(&|_, _| (0xffffff, 0.5), &|x, y| (x.hypot(y) - 0.92).abs() - 0.03);
        }
    }
    Sprite { size, px }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_has_smooth_dead_zone() {
        assert_eq!(stick_axes(0.1, 0.0), (0.0, 0.0));
        let (x, _) = stick_axes(0.2, 0.0);
        assert!(x > 0.0 && x < 0.15, "starts gently, got {}", x);
        let (x, y) = stick_axes(0.0, 0.5);
        assert!(x == 0.0 && (y - 0.216).abs() < 0.01, "half way to the ring is a slow walk, got {}", y);
        let (_, y) = stick_axes(0.0, 1.0);
        assert!((y - 0.5).abs() < 1e-4, "the ring edge is exactly walking speed, got {}", y);
        let (_, y) = stick_axes(0.0, 1.15);
        assert!(y > 0.5 && y < 1.0, "past the ring speeds up, got {}", y);
        let (x, y) = stick_axes(2.0, 2.0);
        assert!((x.hypot(y) - 1.0).abs() < 1e-4, "saturates at running speed");
        let (x, y) = stick_axes(0.6, 0.6);
        assert!((x - y).abs() < 1e-6, "diagonals keep their direction");
    }

    #[test]
    fn look_accelerates_with_flick_speed() {
        assert_eq!(look_gain(0.0), 1.0);
        assert!(look_gain(0.01) > 1.0 && look_gain(0.01) < look_gain(0.02));
        assert!((look_gain(1.0) - 2.6).abs() < 1e-5);
    }

    #[test]
    fn stick_anchor_follows_a_drifting_thumb() {
        assert_eq!(follow((0.0, 0.0), (30.0, 0.0), 50.0), (0.0, 0.0));
        let (ax, ay) = follow((0.0, 0.0), (80.0, 0.0), 50.0);
        assert!((ax - 30.0).abs() < 1e-4 && ay == 0.0);
    }

    #[test]
    fn buttons_accept_slightly_off_centre_taps() {
        let c = Circle { x: 100.0, y: 100.0, r: 50.0 };
        assert!(hit(c, 100.0, 155.0) && !hit(c, 100.0, 165.0));
    }
}
