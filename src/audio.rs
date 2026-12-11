//! Sound and music (port of the playback parts of ID_SD.C): digitized effects from VSWAP,
//! AdLib effects and IMF music from AUDIOT, mixed through SDL audio.
use crate::opl::Opl2;
use crate::sounds::*;
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

const RATE: u32 = 44100;
const DIGI_RATE: f32 = 7000.0;

struct Digi { data: Arc<Vec<u8>>, pos: f32, left: f32, right: f32, priority: i32, number: usize }

struct AlFx { data: Arc<AlSound>, idx: usize, timer: f32, priority: i32, number: usize }

pub struct AlSound { priority: i32, inst: [u8; 16], block: u8, data: Vec<u8> }

struct Music { events: Arc<Vec<(u8, u8, u16)>>, idx: usize, delay: f32 }

struct Mixer {
    opl: Opl2,
    digi: Option<Digi>,
    fx: Option<AlFx>,
    music: Option<Music>,
    music_volume: f32,
}

impl Mixer {
    fn service_fx(&mut self) {
        // one AdLib sound-effect tick (140 Hz): channel 0 is reserved for effects
        let mut done = false;
        if let Some(fx) = self.fx.as_mut() {
            if fx.idx < fx.data.data.len() {
                let s = fx.data.data[fx.idx];
                fx.idx += 1;
                if s == 0 { self.opl.write(0xb0, 0); } else {
                    self.opl.write(0xa0, s);
                    self.opl.write(0xb0, fx.data.block);
                }
            } else { done = true; }
        }
        if done { self.opl.write(0xb0, 0); self.fx = None; }
    }
}

struct Callback { mixer: Arc<Mutex<Mixer>> }

impl AudioCallback for Callback {
    type Channel = f32;
    fn callback(&mut self, out: &mut [f32]) {
        let mut m = self.mixer.lock().unwrap();
        for frame in out.chunks_mut(2) {
            // music: IMF events at 700 Hz
            if let Some(mu) = m.music.as_mut() {
                mu.delay -= 700.0 / RATE as f32;
                let mut writes: Vec<(u8, u8)> = Vec::new();
                while mu.delay <= 0.0 {
                    if mu.idx >= mu.events.len() { mu.idx = 0; mu.delay = 1.0; break; }
                    let (r, v, d) = mu.events[mu.idx];
                    mu.idx += 1;
                    writes.push((r, v));
                    mu.delay += d as f32;
                    if writes.len() > 256 { break; }
                }
                for (r, v) in writes { m.opl.write(r, v); }
            }
            // effects service at 140 Hz
            if m.fx.is_some() {
                let step = 140.0 / RATE as f32;
                let fire = { let fx = m.fx.as_mut().unwrap(); fx.timer += step; if fx.timer >= 1.0 { fx.timer -= 1.0; true } else { false } };
                if fire { m.service_fx(); }
            }
            let mut l = m.opl.sample() * m.music_volume;
            let mut r = l;
            if let Some(d) = m.digi.as_mut() {
                let i = d.pos as usize;
                if i >= d.data.len() { m.digi = None; } else {
                    let s = (d.data[i] as f32 - 128.0) / 128.0 * 0.7;
                    l += s * d.left;
                    r += s * d.right;
                    d.pos += DIGI_RATE / RATE as f32;
                }
            }
            frame[0] = l.clamp(-1.0, 1.0);
            if frame.len() > 1 { frame[1] = r.clamp(-1.0, 1.0); }
        }
    }
}

pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    _device: AudioDevice<Callback>,
    digi: Vec<Arc<Vec<u8>>>,
    priority: Vec<i32>,
    adlib: Vec<Option<Arc<AlSound>>>,
    music: Vec<Option<Arc<Vec<(u8, u8, u16)>>>>,
    digimap: [i32; NUMSOUNDS],
    pub music_on: bool,
    pub sound_on: bool,
}

fn rd16(b: &[u8], o: usize) -> usize { u16::from_le_bytes([b[o], b[o + 1]]) as usize }
fn rd32(b: &[u8], o: usize) -> usize { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize }

impl Audio {
    pub fn new(sdl: &sdl2::Sdl, dir: &Path, vswap: &crate::assets::Vswap) -> Result<Self, String> {
        // --- digitized sounds from the VSWAP sound pages
        let info = vswap.chunks.last().ok_or("no sound info page")?;
        let mut digi = Vec::new();
        let mut page = vswap.sound_start;
        let last = vswap.chunks.len() - 1;
        let mut i = 0;
        while (i + 1) * 4 <= info.len() && page < last {
            let (start, len) = (rd16(info, i * 4), rd16(info, i * 4 + 2));
            let mut data = Vec::with_capacity(len);
            let mut p = vswap.sound_start + start;
            while data.len() < len && p < last {
                let take = (len - data.len()).min(vswap.chunks[p].len());
                data.extend_from_slice(&vswap.chunks[p][..take]);
                p += 1;
            }
            digi.push(Arc::new(data));
            page = vswap.sound_start + start + (len + 4095) / 4096;
            i += 1;
        }
        // --- AUDIOT chunks
        let find = |stem: &str| -> Option<std::path::PathBuf> {
            fs::read_dir(dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_uppercase().starts_with(&format!("{}.", stem))).map(|e| e.path())
        };
        let head = fs::read(find("AUDIOHED").ok_or("AUDIOHED not found")?).map_err(|e| e.to_string())?;
        let data = fs::read(find("AUDIOT").ok_or("AUDIOT not found")?).map_err(|e| e.to_string())?;
        let starts: Vec<usize> = (0..head.len() / 4).map(|i| rd32(&head, i * 4)).collect();
        let chunk = |c: usize| -> Option<&[u8]> { if c + 1 < starts.len() && starts[c + 1] > starts[c] { Some(&data[starts[c]..starts[c + 1]]) } else { None } };
        let mut priority = vec![0; NUMSOUNDS];
        let mut adlib = Vec::new();
        for s in 0..NUMSOUNDS {
            if let Some(c) = chunk(s) { if c.len() >= 6 { priority[s] = rd16(c, 4) as i32; } }
            adlib.push(chunk(87 + s).and_then(|c| {
                if c.len() < 6 + 16 + 1 { return None; }
                let len = rd32(c, 0);
                let mut inst = [0u8; 16];
                inst.copy_from_slice(&c[6..22]);
                let block = c[22];
                let end = (23 + len).min(c.len());
                Some(Arc::new(AlSound { priority: rd16(c, 4) as i32, inst, block: ((block & 7) << 2) | 0x20, data: c[23..end].to_vec() }))
            }));
        }
        let mut music = Vec::new();
        for m in 0..27 {
            music.push(chunk(261 + m).map(|c| {
                let len = rd16(c, 0).min(c.len() - 2);
                let body = &c[2..2 + len];
                Arc::new(body.chunks_exact(4).map(|e| (e[0], e[1], u16::from_le_bytes([e[2], e[3]]))).collect::<Vec<_>>())
            }));
        }
        let mut digimap = [-1i32; NUMSOUNDS];
        for &(s, d) in DIGIMAP.iter() { digimap[s] = d as i32; }

        let mixer = Arc::new(Mutex::new(Mixer { opl: Opl2::new(RATE), digi: None, fx: None, music: None, music_volume: 1.0 }));
        let audio = sdl.audio()?;
        let spec = AudioSpecDesired { freq: Some(RATE as i32), channels: Some(2), samples: Some(1024) };
        let device = audio.open_playback(None, &spec, |_| Callback { mixer: mixer.clone() })?;
        device.resume();
        Ok(Audio { mixer, _device: device, digi, priority, adlib, music, digimap, music_on: true, sound_on: true })
    }

    pub fn is_playing(&self) -> bool {
        let m = self.mixer.lock().unwrap();
        m.digi.is_some() || m.fx.is_some()
    }

    /// SD_PlaySound with stereo gains (0..8 attenuation steps like the original position tables).
    pub fn play(&self, sound: usize, left: i32, right: i32) {
        if !self.sound_on || sound >= NUMSOUNDS { return; }
        let prio = self.priority[sound];
        let mut m = self.mixer.lock().unwrap();
        let d = self.digimap[sound];
        if d >= 0 && (d as usize) < self.digi.len() {
            if let Some(cur) = &m.digi { if prio < cur.priority { return; } }
            let g = |v: i32| (15 - v.clamp(0, 15)) as f32 / 15.0;
            m.digi = Some(Digi { data: self.digi[d as usize].clone(), pos: 0.0, left: g(left), right: g(right), priority: prio, number: sound });
            return;
        }
        if let Some(al) = &self.adlib[sound] {
            if let Some(cur) = &m.fx { if al.priority < cur.priority { return; } }
            // load the instrument into channel 0
            let i = &al.inst;
            m.opl.write(0x20, i[0]); m.opl.write(0x23, i[1]);
            m.opl.write(0x40, i[2]); m.opl.write(0x43, i[3]);
            m.opl.write(0x60, i[4]); m.opl.write(0x63, i[5]);
            m.opl.write(0x80, i[6]); m.opl.write(0x83, i[7]);
            m.opl.write(0xe0, i[8]); m.opl.write(0xe3, i[9]);
            m.opl.write(0xc0, i[10]);
            m.fx = Some(AlFx { data: al.clone(), idx: 0, timer: 0.0, priority: al.priority, number: sound });
        }
    }

    pub fn playing_sound(&self) -> Option<usize> {
        let m = self.mixer.lock().unwrap();
        m.digi.as_ref().map(|d| d.number).or(m.fx.as_ref().map(|f| f.number))
    }

    pub fn play_music(&self, n: usize) {
        let mut m = self.mixer.lock().unwrap();
        m.opl.reset();
        m.music = None;
        if !self.music_on { return; }
        if let Some(Some(ev)) = self.music.get(n) {
            m.music = Some(Music { events: ev.clone(), idx: 0, delay: 0.0 });
        }
    }

    pub fn set_music(&mut self, on: bool) { self.music_on = on; if !on { self.stop_music(); } }

    pub fn stop_music(&self) {
        let mut m = self.mixer.lock().unwrap();
        m.music = None;
        m.opl.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_chunks() -> Option<Vec<Vec<u8>>> {
        let dir = crate::find_data_dir()?;
        let rd = |stem: &str| fs::read_dir(&dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_uppercase().starts_with(stem)).map(|e| fs::read(e.path()).unwrap());
        let head = rd("AUDIOHED.")?; let data = rd("AUDIOT.")?;
        let s: Vec<usize> = (0..head.len() / 4).map(|i| rd32(&head, i * 4)).collect();
        Some((0..s.len() - 1).map(|c| data[s[c]..s[c + 1]].to_vec()).collect())
    }

    #[test]
    fn music_renders_audible_and_finite() {
        let Some(ch) = load_chunks() else { return };
        for m in [0usize, 2, 3, 9] {
            let c = &ch[261 + m];
            if c.len() < 6 { continue; }
            let len = rd16(c, 0).min(c.len() - 2);
            let ev: Vec<(u8, u8, u16)> = c[2..2 + len].chunks_exact(4).map(|e| (e[0], e[1], u16::from_le_bytes([e[2], e[3]]))).collect();
            let mut opl = Opl2::new(RATE);
            let (mut peak, mut sumsq, mut n, mut delay) = (0f32, 0f64, 0u64, 0f32);
            let mut idx = 0;
            for _ in 0..RATE * 20 {
                delay -= 700.0 / RATE as f32;
                while delay <= 0.0 && idx < ev.len() { opl.write(ev[idx].0, ev[idx].1); delay += ev[idx].2 as f32; idx += 1; }
                let s = opl.sample();
                assert!(s.is_finite());
                peak = peak.max(s.abs()); sumsq += (s * s) as f64; n += 1;
            }
            let rms = (sumsq / n as f64).sqrt();
            eprintln!("song {m}: events {} peak {peak:.3} rms {rms:.4}", ev.len());
            assert!(peak > 0.02, "song {m} silent");
            assert!(peak <= 1.0, "song {m} clips");
        }
    }

    #[test]
    fn adlib_effects_have_data() {
        let Some(ch) = load_chunks() else { return };
        let n = (0..NUMSOUNDS).filter(|&s| ch[87 + s].len() > 23).count();
        eprintln!("{n} adlib effects present");
        assert!(n > 40);
    }
}
