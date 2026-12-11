//! End-of-level intermission (port of LevelCompleted / Write / BJ_Breathe from WL_INTER.C).
use crate::gfx::Gfx;
use crate::render::{SCREEN_W, VIEW_H};

const PAR_AMOUNT: i32 = 500;
const PERCENT100AMT: i32 = 10000;

/// (par time in minutes, label) for episode one; other episodes are not in the shareware data.
const PAR: [(f32, &str); 10] = [
    (1.5, "01:30"), (2.0, "02:00"), (2.0, "02:00"), (3.5, "03:30"), (3.0, "03:00"),
    (3.0, "03:00"), (2.5, "02:30"), (2.5, "02:30"), (0.0, "??:??"), (0.0, "??:??"),
];

pub struct Inter {
    mapon: usize,
    secret: bool,
    kr: i32, sr: i32, tr: i32,
    min: i32, sec: i32, timeleft: i32,
    par: &'static str,
    pub sounds: Vec<usize>,
    stage: u8,      // 0 time bonus, 1 kills, 2 secrets, 3 treasure, 4 finished
    count: i32,
    wait: i32,
    bonus: i32,
    shown_bonus: i32,
    pub finished: bool,
    pub award: i32,  // points to give when the screen is finished
    breathe: i32,
    shown: [i32; 3],
}

impl Inter {
    pub fn new(mapon: usize, time_count: i32, kills: (i32, i32), secrets: (i32, i32), treasure: (i32, i32)) -> Self {
        let (partime, par) = PAR[mapon.min(9)];
        let mut sec = time_count / 70;
        if sec > 99 * 60 { sec = 99 * 60; }
        let mut timeleft = 0;
        if (time_count as f32) < partime * 4200.0 { timeleft = (partime * 4200.0) as i32 / 70 - sec; }
        let ratio = |c: i32, t: i32| if t != 0 { c * 100 / t } else { 0 };
        let secret = mapon >= 8;
        let mut it = Inter {
            mapon, secret, kr: ratio(kills.0, kills.1), sr: ratio(secrets.0, secrets.1), tr: ratio(treasure.0, treasure.1),
            min: sec / 60, sec: sec % 60, timeleft, par,
            sounds: Vec::new(),
            stage: if timeleft > 0 { 0 } else { 1 }, count: 0, wait: 0,
            bonus: timeleft * PAR_AMOUNT, shown_bonus: 0, finished: false, award: 0, breathe: 0, shown: [0; 3],
        };
        if secret { it.award = 15000; it.stage = 4; it.finish(); }
        it
    }

    /// (seconds, kill %, secret %, treasure %) for the end-game averages.
    pub fn ratios(&self) -> (i32, i32, i32, i32) { (self.min * 60 + self.sec, self.kr, self.sr, self.tr) }

    fn finish(&mut self) {
        if !self.secret {
            self.shown = [self.kr, self.sr, self.tr];
            self.award = self.timeleft * PAR_AMOUNT
                + PERCENT100AMT * (self.kr == 100) as i32 + PERCENT100AMT * (self.sr == 100) as i32 + PERCENT100AMT * (self.tr == 100) as i32;
            self.shown_bonus = self.award;
        }
        self.stage = 4;
    }

    /// Advance by `tics`; `ack` is true when a key was pressed.
    pub fn update(&mut self, tics: i32, ack: bool) {
        self.breathe += tics;
        if self.stage == 4 {
            if ack && self.wait > 5 { self.finished = true; }
            self.wait += tics;
            return;
        }
        if ack { self.finish(); self.wait = 0; return; }
        for _ in 0..tics {
            if self.wait > 0 { self.wait -= 1; continue; }
            match self.stage {
                0 => {
                    self.shown_bonus = self.count * PAR_AMOUNT;
                    if self.count % 10 == 0 { self.sounds.push(crate::sounds::snd::ENDBONUS1SND); }
                    if self.count >= self.timeleft { self.stage = 1; self.count = 0; self.wait = 20; } else { self.count += 1; }
                }
                s @ 1..=3 => {
                    let ratio = [self.kr, self.sr, self.tr][s as usize - 1];
                    self.shown[s as usize - 1] = self.count;
                    if self.count % 10 == 0 && self.count < ratio { self.sounds.push(crate::sounds::snd::ENDBONUS1SND); }
                    if self.count >= ratio {
                        self.sounds.push(if ratio == 100 { crate::sounds::snd::PERCENT100SND } else { crate::sounds::snd::NOBONUSSND });
                        if ratio == 100 { self.bonus += PERCENT100AMT; self.shown_bonus = self.bonus; }
                        self.count = 0;
                        self.wait = 20;
                        if s == 3 { self.finish(); self.wait = 0; } else { self.stage += 1; }
                    } else { self.count += 1; }
                }
                _ => {}
            }
        }
    }

    pub fn draw(&self, screen: &mut [u8], g: &mut Gfx) {
        for y in 0..VIEW_H { screen[y * SCREEN_W..(y + 1) * SCREEN_W].fill(127); }
        let guy = if (self.breathe / 35) % 2 == 0 { "L_GUYPIC" } else { "L_GUY2PIC" };
        let id = g.chunk_id(guy);
        blit(screen, g, id, 0, 16);
        if self.secret {
            write(screen, g, 14, 4, "secret floor\n completed!");
            write(screen, g, 10, 16, "15000 bonus!");
            return;
        }
        write(screen, g, 14, 2, "floor\ncompleted");
        write(screen, g, 14, 7, "bonus");
        let b = self.shown_bonus.to_string();
        write(screen, g, 36 - b.len() as i32 * 2, 7, &b);
        write(screen, g, 16, 10, "time");
        write(screen, g, 16, 12, " par");
        write(screen, g, 9, 14, "kill ratio    %");
        write(screen, g, 5, 16, "secret ratio    %");
        write(screen, g, 1, 18, "treasure ratio    %");
        write(screen, g, 26, 2, &(self.mapon + 1).to_string());
        write(screen, g, 26, 12, self.par);
        let n0 = g.chunk_id("L_NUM0PIC");
        let mut x = 26 * 8;
        for d in [self.min / 10, self.min % 10] { blit(screen, g, n0 + d as usize, x, 80); x += 16; }
        write(screen, g, x as i32 / 8, 10, ":");
        x += 8;
        for d in [self.sec / 10, self.sec % 10] { blit(screen, g, n0 + d as usize, x, 80); x += 16; }
        for (i, row) in [14, 16, 18].iter().enumerate() {
            let shown = self.shown[i];
            let started = self.stage == 4 || self.stage as usize > i + 1 || (self.stage as usize == i + 1);
            if started {
                let s = shown.to_string();
                write(screen, g, 37 - s.len() as i32 * 2, *row, &s);
            }
        }
    }
}

pub fn blit(screen: &mut [u8], g: &mut Gfx, id: usize, x: usize, y: usize) {
    let p = g.pic(id);
    for row in 0..p.h {
        if y + row >= VIEW_H { break; }
        let n = p.w.min(SCREEN_W.saturating_sub(x));
        screen[(y + row) * SCREEN_W + x..(y + row) * SCREEN_W + x + n].copy_from_slice(&p.data[row * p.w..row * p.w + n]);
    }
}

/// Port of Write(): text drawn with the big L_* letter pictures; x and y are in 8-pixel units.
pub fn write(screen: &mut [u8], g: &mut Gfx, x: i32, y: i32, s: &str) {
    let (ox, mut nx, mut ny) = (x * 8, x * 8, y * 8);
    for c in s.chars() {
        let c = c.to_ascii_uppercase();
        match c {
            '\n' => { nx = ox; ny += 16; continue; }
            '!' => { let id = g.chunk_id("L_EXPOINTPIC"); blit(screen, g, id, nx as usize, ny as usize); nx += 8; continue; }
            '\'' => { let id = g.chunk_id("L_APOSTROPHEPIC"); blit(screen, g, id, nx as usize, ny as usize); nx += 8; continue; }
            ':' => { let id = g.chunk_id("L_COLONPIC"); blit(screen, g, id, nx as usize, ny as usize); nx += 8; continue; }
            '%' => { let id = g.chunk_id("L_PERCENTPIC"); blit(screen, g, id, nx as usize, ny as usize); }
            '0'..='9' => { let id = g.chunk_id("L_NUM0PIC") + (c as u8 - b'0') as usize; blit(screen, g, id, nx as usize, ny as usize); }
            'A'..='Z' => { let id = g.chunk_id("L_APIC") + (c as u8 - b'A') as usize; blit(screen, g, id, nx as usize, ny as usize); }
            _ => {}
        }
        nx += 16;
    }
}

/// Victory(): the "you win" screen with the averages over the first eight floors.
pub fn draw_victory(screen: &mut [u8], g: &mut Gfx, ratios: &[(i32, i32, i32, i32); 8], difficulty: usize) {
    screen[..VIEW_H * SCREEN_W].fill(127);
    screen[VIEW_H * SCREEN_W..].fill(0);
    write(screen, g, 18, 2, "you win!");
    write(screen, g, 14, 6, "total time");
    write(screen, g, 12, 12, "averages");
    write(screen, g, 14, 14, "kill    %");
    write(screen, g, 10, 16, "secret    %");
    write(screen, g, 6, 18, "treasure    %");
    let id = g.chunk_id("L_BJWINSPIC");
    blit(screen, g, id, 8, 4);
    let (mut sec, mut kr, mut sr, mut tr) = (0, 0, 0, 0);
    for r in ratios { sec += r.0; kr += r.1; sr += r.2; tr += r.3; }
    let (kr, sr, tr) = (kr / 8, sr / 8, tr / 8);
    let mut min = sec / 60;
    sec %= 60;
    if min > 99 { min = 99; sec = 99; }
    let num0 = g.chunk_id("L_NUM0PIC");
    let mut x = 14 * 8 + 1;
    blit(screen, g, num0 + (min / 10) as usize, x, 8 * 8); x += 16;
    blit(screen, g, num0 + (min % 10) as usize, x, 8 * 8); x += 16;
    write(screen, g, x as i32 / 8, 8, ":"); x += 8;
    blit(screen, g, num0 + (sec / 10) as usize, x, 8 * 8); x += 16;
    blit(screen, g, num0 + (sec % 10) as usize, x, 8 * 8);
    for (row, v) in [kr, sr, tr].iter().enumerate() {
        let t = v.to_string();
        write(screen, g, 6 + 24 - t.len() as i32 * 2, 14 + row as i32 * 2, &t);
    }
    if difficulty >= 2 {
        let id = g.chunk_id("C_TIMECODEPIC");
        blit(screen, g, id, 30 * 8, 8 * 8);
        let a = (((min / 10) ^ (min % 10)) ^ 0xa) as u8 + b'A';
        let b = (((sec / 10) ^ (sec % 10)) ^ 0xa) as u8 + b'A';
        let c = (a ^ b) + b'A';
        let f = g.font(0);
        let code = String::from_utf8_lossy(&[a, b, c]).into_owned();
        f.draw(screen, 30 * 8 + 1, 8 * 8 + 8, &code, 0x47);
    }
}
