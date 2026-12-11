//! A compact OPL2 (YM3812) software synthesizer: 9 two-operator melodic channels.
//! Not cycle-exact, but follows the chip's register layout, envelope and waveform behaviour.
use std::f32::consts::PI;

const OPL_RATE: f32 = 49716.0;
const MULT: [f32; 16] = [0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 10.0, 12.0, 12.0, 15.0, 15.0];

#[derive(Clone, Copy, PartialEq)]
enum Stage { Off, Attack, Decay, Sustain, Release }

#[derive(Clone)]
struct Op {
    am: bool, vib: bool, egt: bool, ksr: bool, mult: u8,
    tl: u8, ksl: u8, ar: u8, dr: u8, sl: u8, rr: u8, ws: u8,
    phase: f32,
    stage: Stage,
    att: f32, // attenuation in dB (0 loud .. 96 silent)
    out: f32,
    prev: [f32; 2],
}

impl Op {
    fn new() -> Self {
        Op { am: false, vib: false, egt: false, ksr: false, mult: 0, tl: 0, ksl: 0, ar: 0, dr: 0, sl: 0, rr: 0, ws: 0,
             phase: 0.0, stage: Stage::Off, att: 96.0, out: 0.0, prev: [0.0; 2] }
    }
}

#[derive(Clone, Default)]
struct Chan { fnum: u16, block: u8, key: bool, fb: u8, conn: bool }

pub struct Opl2 {
    ops: Vec<Op>,
    ch: [Chan; 9],
    regs: [u8; 256],
    rate: f32,
    wave_select: bool,
    deep_am: bool,
    deep_vib: bool,
    lfo_t: f32,
}

fn wave(ws: u8, ph: f32) -> f32 {
    let p = ph - ph.floor();
    let s = (p * 2.0 * PI).sin();
    match ws & 3 {
        0 => s,
        1 => if p < 0.5 { s } else { 0.0 },
        2 => s.abs(),
        _ => if (p % 0.5) < 0.25 { s.abs() } else { 0.0 },
    }
}

impl Opl2 {
    pub fn new(rate: u32) -> Self {
        Opl2 { ops: vec![Op::new(); 18], ch: Default::default(), regs: [0; 256], rate: rate as f32,
               wave_select: false, deep_am: false, deep_vib: false, lfo_t: 0.0 }
    }

    pub fn reset(&mut self) { *self = Opl2::new(self.rate as u32); }

    fn op_index(reg: usize) -> Option<usize> {
        // operator register offsets come in groups of 8: 3 modulators then 3 carriers
        let off = reg & 0x1f;
        let (group, idx) = (off / 8, off % 8);
        if idx > 5 || group > 2 { return None; }
        let (ch, op) = if idx < 3 { (group * 3 + idx, 0) } else { (group * 3 + idx - 3, 1) };
        Some(ch * 2 + op)
    }

    pub fn write(&mut self, reg: u8, val: u8) {
        let r = reg as usize;
        self.regs[r] = val;
        match r {
            0x01 => self.wave_select = val & 0x20 != 0,
            0xbd => { self.deep_am = val & 0x80 != 0; self.deep_vib = val & 0x40 != 0; }
            0x20..=0x35 | 0x40..=0x55 | 0x60..=0x75 | 0x80..=0x95 | 0xe0..=0xf5 => {
                if let Some(i) = Self::op_index(r) {
                    let o = &mut self.ops[i];
                    match r & 0xe0 {
                        0x20 => { o.am = val & 0x80 != 0; o.vib = val & 0x40 != 0; o.egt = val & 0x20 != 0; o.ksr = val & 0x10 != 0; o.mult = val & 15; }
                        0x40 => { o.tl = val & 0x3f; o.ksl = val >> 6; }
                        0x60 => { o.ar = val >> 4; o.dr = val & 15; }
                        0x80 => { o.sl = val >> 4; o.rr = val & 15; }
                        0xe0 => o.ws = if self.wave_select { val & 3 } else { 0 },
                        _ => {}
                    }
                }
            }
            0xa0..=0xa8 => { let c = r - 0xa0; self.ch[c].fnum = (self.ch[c].fnum & 0x300) | val as u16; }
            0xb0..=0xb8 => {
                let c = r - 0xb0;
                self.ch[c].fnum = (self.ch[c].fnum & 0xff) | ((val as u16 & 3) << 8);
                self.ch[c].block = (val >> 2) & 7;
                let key = val & 0x20 != 0;
                if key != self.ch[c].key {
                    self.ch[c].key = key;
                    for k in 0..2 {
                        let o = &mut self.ops[c * 2 + k];
                        if key { o.stage = Stage::Attack; o.phase = 0.0; } else if o.stage != Stage::Off { o.stage = Stage::Release; }
                    }
                }
            }
            0xc0..=0xc8 => { let c = r - 0xc0; self.ch[c].fb = (val >> 1) & 7; self.ch[c].conn = val & 1 != 0; }
            _ => {}
        }
    }

    fn rate_eff(&self, rate: u8, c: usize, ksr: bool) -> f32 {
        if rate == 0 { return 0.0; }
        let kc = (self.ch[c].block * 2 + (self.ch[c].fnum >> 9) as u8) as f32;
        4.0 * rate as f32 + if ksr { kc } else { kc / 4.0 }
    }

    fn step_env(&mut self, i: usize) {
        let c = i / 2;
        let (stage, ar, dr, rr, ksr, egt, sl) = { let o = &self.ops[i]; (o.stage, o.ar, o.dr, o.rr, o.ksr, o.egt, o.sl) };
        let sr = self.rate;
        match stage {
            Stage::Off => {}
            Stage::Attack => {
                if ar >= 15 { self.ops[i].att = 0.0; self.ops[i].stage = Stage::Decay; return; }
                let r = self.rate_eff(ar, c, ksr);
                if r <= 0.0 { return; }
                let ms = 5652.0 / 2f32.powf(r / 4.0);
                let tau = ms / 1000.0 / 6.9;
                let a = 1.0 - (-1.0 / (tau * sr)).exp();
                let o = &mut self.ops[i];
                o.att -= o.att * a + 0.0005;
                if o.att <= 0.2 { o.att = 0.0; o.stage = Stage::Decay; }
            }
            Stage::Decay => {
                let sl_db = if sl == 15 { 93.0 } else { sl as f32 * 3.0 };
                let r = self.rate_eff(dr, c, ksr);
                let inc = if r <= 0.0 { 0.0 } else { 96.0 / ((78560.0 / 2f32.powf(r / 4.0)) / 1000.0 * sr) };
                let o = &mut self.ops[i];
                o.att += inc;
                if o.att >= sl_db { o.att = sl_db.max(o.att.min(sl_db + inc)); o.stage = Stage::Sustain; }
            }
            Stage::Sustain => {
                if !egt {
                    let r = self.rate_eff(rr, c, ksr);
                    let inc = if r <= 0.0 { 0.0 } else { 96.0 / ((78560.0 / 2f32.powf(r / 4.0)) / 1000.0 * sr) };
                    let o = &mut self.ops[i];
                    o.att += inc;
                    if o.att >= 96.0 { o.att = 96.0; o.stage = Stage::Off; }
                }
            }
            Stage::Release => {
                let r = self.rate_eff(rr, c, ksr);
                let inc = if r <= 0.0 { 0.0 } else { 96.0 / ((78560.0 / 2f32.powf(r / 4.0)) / 1000.0 * sr) };
                let o = &mut self.ops[i];
                o.att += inc;
                if o.att >= 96.0 { o.att = 96.0; o.stage = Stage::Off; }
            }
        }
    }

    fn op_out(&mut self, i: usize, modulation: f32, tremolo_db: f32, vib: f32) -> f32 {
        let c = i / 2;
        self.step_env(i);
        let (fnum, block) = (self.ch[c].fnum as f32, self.ch[c].block as i32);
        let o = &mut self.ops[i];
        if o.stage == Stage::Off { o.out = 0.0; return 0.0; }
        let mut inc = fnum * 2f32.powi(block) * MULT[o.mult as usize] / 1_048_576.0 * (OPL_RATE / self.rate);
        if o.vib { inc *= 1.0 + vib; }
        o.phase = (o.phase + inc).fract();
        let w = wave(o.ws, o.phase + modulation);
        const KSL_ROM: [i32; 16] = [0, 32, 40, 45, 48, 51, 53, 55, 56, 58, 59, 60, 61, 62, 63, 64];
        let ksl = ((KSL_ROM[(fnum as usize >> 6) & 15] << 2) - ((8 - block) << 5)).max(0) >> [8, 1, 2, 0][o.ksl as usize];
        let att = o.att + o.tl as f32 * 0.75 + ksl as f32 * 0.1875 + if o.am { tremolo_db } else { 0.0 };
        let gain = if att >= 96.0 { 0.0 } else { 10f32.powf(-att / 20.0) };
        o.out = w * gain;
        o.out
    }

    /// Generates one mono sample in -1..1 range (sum of channels).
    pub fn sample(&mut self) -> f32 {
        self.lfo_t = (self.lfo_t + 1.0 / self.rate) % 1.0;
        let am_phase = (self.lfo_t * 3.7).fract();
        let tri = if am_phase < 0.5 { am_phase * 2.0 } else { 2.0 - am_phase * 2.0 };
        let trem = tri * if self.deep_am { 4.8 } else { 1.0 };
        let vphase = (self.lfo_t * 6.1).fract();
        let vib = (vphase * 2.0 * PI).sin() * if self.deep_vib { 0.0082 } else { 0.0041 };
        let mut mix = 0.0;
        for c in 0..9 {
            let (m, ca) = (c * 2, c * 2 + 1);
            if self.ops[m].stage == Stage::Off && self.ops[ca].stage == Stage::Off { continue; }
            let fb = self.ch[c].fb;
            let fbmod = if fb == 0 { 0.0 } else { (self.ops[m].prev[0] + self.ops[m].prev[1]) / 2f32.powi(7 - fb as i32) };
            let mo = self.op_out(m, fbmod, trem, vib);
            self.ops[m].prev = [mo, self.ops[m].prev[0]];
            let out = if self.ch[c].conn {
                mo + self.op_out(ca, 0.0, trem, vib)
            } else {
                self.op_out(ca, mo * 2.0, trem, vib)
            };
            mix += out;
        }
        mix * 0.45
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 440 Hz note (fnum 0x241, block 4, multiplier 1) must come out at 440 Hz.
    #[test]
    fn pitch_is_calibrated() {
        let mut o = Opl2::new(44100);
        o.write(0x01, 0x20);
        o.write(0x23, 0x21); // carrier: sustained, mult 1
        o.write(0x43, 0x00);
        o.write(0x63, 0xf0);
        o.write(0x83, 0x0f);
        o.write(0x40, 0x3f); // modulator silent
        o.write(0xc0, 0x01); // additive
        o.write(0xa0, 0x41);
        o.write(0xb0, 0x20 | (4 << 2) | 2);
        let n = 44100;
        let mut prev = 0.0f32;
        let mut crossings = 0;
        for i in 0..n {
            let s = o.sample();
            if i > 1000 && prev <= 0.0 && s > 0.0 { crossings += 1; }
            prev = s;
        }
        let hz = crossings as f32 * 44100.0 / (n - 1000) as f32;
        assert!((hz - 440.0).abs() < 6.0, "got {} Hz", hz);
    }
}
