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

/// Length of the fades that remove clicks, in output frames (about 1.5 ms).
const FADE: u32 = 64;
/// Music cross-fade step per output frame (about 30 ms to fade out).
const MUSIC_RAMP: f32 = 1.0 / 1300.0;
/// Most sounds heard at once in Enhanced mode.
const MAX_VOICES: usize = 8;

struct Digi { data: Arc<Vec<u8>>, pos: f32, left: f32, right: f32, priority: i32, number: usize,
              /// frames played (fade-in)
              age: u32,
              /// frames of fade-out left once the voice has been replaced or stolen (0 = not releasing)
              release: u32 }

struct AlFx { data: Arc<AlSound>, idx: usize, timer: f32, priority: i32, number: usize }

pub struct AlSound { priority: i32, inst: [u8; 16], block: u8, data: Vec<u8> }

struct Music { events: Arc<Vec<(u8, u8, u16)>>, idx: usize, delay: f32 }

struct Mixer {
    opl: Opl2,
    /// Digitized sounds being played: at most one in Original mode (like the DOS game), several in Enhanced mode.
    voices: Vec<Digi>,
    fx: Option<AlFx>,
    music: Option<Music>,
    music_volume: f32,
    /// Fades the music out before it is swapped and back in afterwards, so changing songs does not click.
    music_gain: f32,
    ramp_down: bool,
    pending_music: Option<Option<Music>>,
    /// Enhanced sound: several voices, no priority dropouts, smoother resampling.
    enhanced: bool,
}

impl Mixer {
    /// Starts a digitized sound. Original mode has one voice, like the DOS game: a lower priority sound is dropped,
    /// otherwise it replaces the old one. Enhanced mode mixes up to `MAX_VOICES`. Whatever is replaced fades out.
    fn start_digi(&mut self, data: Arc<Vec<u8>>, left: i32, right: i32, prio: i32, number: usize) {
        let enhanced = self.enhanced;
        if !enhanced && self.voices.iter().any(|v| v.release == 0 && prio < v.priority) { return; }
        let keep = if enhanced { MAX_VOICES - 1 } else { 0 };
        let mut live = 0;
        for v in self.voices.iter_mut().rev() {
            if v.release != 0 { continue; }
            live += 1;
            if live > keep { v.release = FADE; }
        }
        let g = |v: i32| (15 - v.clamp(0, 15)) as f32 / 15.0;
        self.voices.push(Digi { data, pos: 0.0, left: g(left), right: g(right), priority: prio, number, age: 0, release: 0 });
    }
}

/// Gentle limiter: transparent below 0.8, then rounds off instead of hard-clipping into a crackle.
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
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
            // music fade around song changes
            if m.ramp_down {
                m.music_gain -= MUSIC_RAMP;
                if m.music_gain <= 0.0 {
                    m.music_gain = 0.0;
                    m.ramp_down = false;
                    m.opl.reset();
                    m.music = m.pending_music.take().flatten();
                }
            } else if m.music_gain < 1.0 {
                m.music_gain = (m.music_gain + MUSIC_RAMP).min(1.0);
            }
            let mut l = m.opl.sample() * m.music_volume * m.music_gain * 0.85;
            let mut r = l;
            let step = DIGI_RATE / RATE as f32;
            let enhanced = m.enhanced;
            for d in m.voices.iter_mut() {
                let i = d.pos as usize;
                if i + 1 >= d.data.len() { d.release = 1; d.age = u32::MAX; continue; }
                let s0 = (d.data[i] as f32 - 128.0) / 128.0;
                let s = if enhanced {
                    let s1 = (d.data[i + 1] as f32 - 128.0) / 128.0;
                    s0 + (s1 - s0) * d.pos.fract()
                } else { s0 };
                // fade in at the start, out at a release and over the last few samples
                let mut env = (d.age.min(FADE) as f32) / FADE as f32;
                if d.release > 0 { env *= d.release as f32 / FADE as f32; d.release -= 1; if d.release == 0 { d.age = u32::MAX; } }
                env *= (((d.data.len() - 1) as f32 - d.pos) / (FADE as f32 * step)).clamp(0.0, 1.0);
                let s = s * 0.7 * env;
                l += s * d.left;
                r += s * d.right;
                d.pos += step;
                d.age = d.age.saturating_add(1);
            }
            m.voices.retain(|d| d.age != u32::MAX);
            frame[0] = soft_clip(l);
            if frame.len() > 1 { frame[1] = soft_clip(r); }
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

fn pref_path() -> std::path::PathBuf { crate::save::dir().join("audio.txt") }

/// Whether Enhanced sound is switched on (a setting; the default is the original sound).
pub fn load_enhanced() -> bool {
    std::env::var("WOLF_ENHANCED").map(|v| v == "1").unwrap_or_else(|_| std::fs::read_to_string(pref_path()).map_or(false, |t| t.contains("enhanced=1")))
}

pub fn save_enhanced(on: bool) {
    let _ = std::fs::create_dir_all(crate::save::dir());
    let _ = std::fs::write(pref_path(), format!("enhanced={}\n", on as u8));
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
            crate::modcfg::find_data_file(dir, stem)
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
        // the shareware episode digitizes only a subset; the rest plays as AdLib effects (see sounds.rs)
        let shareware = crate::assets::detect_extension(dir).as_deref() == Some("WL1");
        let map: &[(usize, usize)] = if shareware { &UPLOAD_DIGIMAP } else { &DIGIMAP };
        for &(s, d) in map.iter() { digimap[s] = d as i32; }

        let mixer = Arc::new(Mutex::new(Mixer { opl: Opl2::new(RATE), voices: Vec::new(), fx: None, music: None, music_volume: 1.0,
            music_gain: 1.0, ramp_down: false, pending_music: None, enhanced: load_enhanced() }));
        let audio = sdl.audio()?;
        // phones need a bigger buffer than a desktop to avoid underruns (crackle)
        let spec = AudioSpecDesired { freq: Some(RATE as i32), channels: Some(2), samples: Some(if cfg!(target_os = "android") { 2048 } else { 1024 }) };
        let device = audio.open_playback(None, &spec, |_| Callback { mixer: mixer.clone() })?;
        device.resume();
        Ok(Audio { mixer, _device: device, digi, priority, adlib, music, digimap, music_on: true, sound_on: true })
    }

    pub fn is_playing(&self) -> bool {
        let m = self.mixer.lock().unwrap();
        !m.voices.is_empty() || m.fx.is_some()
    }

    /// Switches between Original (one digitized voice, like DOS) and Enhanced sound.
    pub fn set_enhanced(&self, on: bool) { self.mixer.lock().unwrap().enhanced = on; }

    /// SD_PlaySound with stereo gains (0..8 attenuation steps like the original position tables).
    pub fn play(&self, sound: usize, left: i32, right: i32) {
        if !self.sound_on || sound >= NUMSOUNDS { return; }
        let prio = self.priority[sound];
        let mut m = self.mixer.lock().unwrap();
        let d = self.digimap[sound];
        if d >= 0 && (d as usize) < self.digi.len() {
            m.start_digi(self.digi[d as usize].clone(), left, right, prio, sound);
            return;
        }
        if let Some(al) = &self.adlib[sound] {
            if !m.enhanced { if let Some(cur) = &m.fx { if al.priority < cur.priority { return; } } }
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
        m.voices.last().map(|d| d.number).or(m.fx.as_ref().map(|f| f.number))
    }

    pub fn play_music(&self, n: usize) {
        let mut m = self.mixer.lock().unwrap();
        let next = if !self.music_on { None } else {
            self.music.get(n).and_then(|e| e.as_ref()).map(|ev| Music { events: ev.clone(), idx: 0, delay: 0.0 })
        };
        if m.music.is_none() {
            m.opl.reset();
            m.music = next;
            m.music_gain = 0.0;
            m.ramp_down = false;
            m.pending_music = None;
        } else {
            // fade the old song out; the mixer swaps in the new one when it is silent
            m.pending_music = Some(next);
            m.ramp_down = true;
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
        // shareware has no digitized dog death, so the AdLib effect must exist for it
        for s in [snd::DOGDEATHSND, snd::NEINSOVASSND, snd::AHHHGSND] { assert!(ch[87 + s].len() > 23, "no adlib data for sound {s}"); }
        assert!(!UPLOAD_DIGIMAP.iter().any(|&(s, _)| s == snd::DOGDEATHSND));
    }

    fn test_mixer(enhanced: bool) -> Callback {
        let m = Mixer { opl: Opl2::new(RATE), voices: Vec::new(), fx: None, music: None, music_volume: 1.0, music_gain: 1.0,
                        ramp_down: false, pending_music: None, enhanced };
        Callback { mixer: Arc::new(Mutex::new(m)) }
    }
    fn render(cb: &mut Callback, frames: usize) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames * 2];
        cb.callback(&mut buf);
        buf.chunks(2).map(|f| f[0]).collect()
    }
    /// Largest jump between neighbouring samples: a click is a big one.
    fn max_step(x: &[f32]) -> f32 { x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max) }
    fn loud(n: usize) -> Arc<Vec<u8>> { Arc::new(vec![255u8; n]) }

    #[test]
    fn sounds_start_stop_and_replace_without_clicks() {
        for enhanced in [false, true] {
            let mut cb = test_mixer(enhanced);
            cb.mixer.lock().unwrap().start_digi(loud(4000), 0, 0, 5, 1);
            let mut out = render(&mut cb, 200);
            assert!(out[0].abs() < 0.02, "starts silent, got {}", out[0]);
            // a second sound replaces / joins the first in the middle of it
            cb.mixer.lock().unwrap().start_digi(loud(4000), 0, 0, 5, 2);
            out.extend(render(&mut cb, 400));
            assert!(max_step(&out) < 0.05, "enhanced={enhanced}: click of {}", max_step(&out));
            // a sound that runs out fades before the end
            let mut cb = test_mixer(enhanced);
            cb.mixer.lock().unwrap().start_digi(loud(300), 0, 0, 5, 1);
            let out = render(&mut cb, 3000);
            assert!(max_step(&out) < 0.05, "enhanced={enhanced}: end click of {}", max_step(&out));
            assert!(cb.mixer.lock().unwrap().voices.is_empty(), "finished voices are removed");
        }
    }

    #[test]
    fn original_has_one_voice_enhanced_has_many() {
        let mut cb = test_mixer(false);
        { let mut m = cb.mixer.lock().unwrap(); m.start_digi(loud(4000), 0, 0, 10, 1); m.start_digi(loud(4000), 0, 0, 5, 2); }
        render(&mut cb, 10);
        assert_eq!(cb.mixer.lock().unwrap().voices.iter().map(|v| v.number).collect::<Vec<_>>(), [1], "a lower priority sound is dropped");
        { let mut m = cb.mixer.lock().unwrap(); m.start_digi(loud(4000), 0, 0, 10, 3); }
        render(&mut cb, 200);
        assert_eq!(cb.mixer.lock().unwrap().voices.iter().map(|v| v.number).collect::<Vec<_>>(), [3], "an equal priority sound replaces it");

        let mut cb = test_mixer(true);
        { let mut m = cb.mixer.lock().unwrap(); m.start_digi(loud(4000), 0, 0, 10, 1); m.start_digi(loud(4000), 0, 0, 5, 2); }
        render(&mut cb, 200);
        assert_eq!(cb.mixer.lock().unwrap().voices.len(), 2, "both are heard");
        { let mut m = cb.mixer.lock().unwrap(); for n in 0..20 { m.start_digi(loud(4000), 0, 0, 1, n); } }
        render(&mut cb, 200);
        assert!(cb.mixer.lock().unwrap().voices.len() <= MAX_VOICES);
    }

    #[test]
    fn limiter_never_exceeds_full_scale() {
        for x in [0.0f32, 0.5, 0.8, 1.0, 3.0, -7.0] { assert!(soft_clip(x).abs() <= 1.0); }
        assert_eq!(soft_clip(0.5), 0.5);
        assert!(soft_clip(1.5) > soft_clip(1.0));
    }
}
