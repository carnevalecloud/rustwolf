//! Loaders for VSWAP, MAPHEAD and GAMEMAPS (port of ID_PM.C / ID_CA.C).
use std::fs;
use std::path::{Path, PathBuf};

pub const MAPPLANES: usize = 3;
pub const PALETTE_6BIT: &[u8; 768] = include_bytes!("gamepal.bin");

fn rd16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

fn find_file(dir: &Path, stem: &str) -> Option<PathBuf> { crate::modcfg::find_data_file(dir, stem) }

pub fn detect_extension(dir: &Path) -> Option<String> {
    let p = find_file(dir, "VSWAP")?;
    Some(p.extension()?.to_string_lossy().to_uppercase())
}

pub struct Vswap {
    pub chunks: Vec<Vec<u8>>,
    pub sprite_start: usize,
    pub sound_start: usize,
}

impl Vswap {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = find_file(dir, "VSWAP").ok_or("VSWAP.* not found")?;
        let d = fs::read(&path).map_err(|e| e.to_string())?;
        let n = rd16(&d, 0) as usize;
        let sprite_start = rd16(&d, 2) as usize;
        let sound_start = rd16(&d, 4) as usize;
        let mut chunks = Vec::with_capacity(n);
        for i in 0..n {
            let off = rd32(&d, 6 + i * 4) as usize;
            let len = rd16(&d, 6 + n * 4 + i * 2) as usize;
            if off == 0 || len == 0 { chunks.push(Vec::new()); } else { chunks.push(d[off..off + len].to_vec()); }
        }
        Ok(Vswap { chunks, sprite_start, sound_start })
    }
    /// 64x64 wall page, column-major.
    pub fn wall(&self, page: usize) -> &[u8] { &self.chunks[page] }
    pub fn sprite(&self, n: usize) -> &[u8] { &self.chunks[self.sprite_start + n] }
}

#[derive(Clone)]
pub struct MapData {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub planes: [Vec<u16>; MAPPLANES],
    /// What each tile's floor and ceiling are made of (`world::zone`); empty means all indoors.
    pub zones: Vec<u8>,
    /// Which floor of the episode each tile belongs to; empty when the map is a single floor.
    pub floors: Vec<u8>,
}

pub struct Maps {
    rlewtag: u16,
    offsets: Vec<i32>,
    data: Vec<u8>,
}

fn carmack_expand(src: &[u8], length_bytes: usize) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(length_bytes / 2);
    let mut pos = 0usize;
    let mut length = length_bytes / 2;
    while length > 0 {
        let ch = rd16(src, pos);
        pos += 2;
        let chhigh = ch >> 8;
        if chhigh == 0xa7 || chhigh == 0xa8 {
            let count = (ch & 0xff) as usize;
            if count == 0 {
                out.push(ch | src[pos] as u16);
                pos += 1;
                length -= 1;
            } else if chhigh == 0xa7 {
                let offset = src[pos] as usize;
                pos += 1;
                let start = out.len() - offset;
                for i in 0..count { let v = out[start + i]; out.push(v); }
                length -= count;
            } else {
                let offset = rd16(src, pos) as usize;
                pos += 2;
                for i in 0..count { let v = out[offset + i]; out.push(v); }
                length -= count;
            }
        } else {
            out.push(ch);
            length -= 1;
        }
    }
    out
}

fn rlew_expand(src: &[u16], tag: u16, words: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(words);
    let mut i = 0;
    while out.len() < words && i < src.len() {
        let v = src[i];
        i += 1;
        if v != tag {
            out.push(v);
        } else {
            let count = src[i] as usize;
            let val = src[i + 1];
            i += 2;
            for _ in 0..count { out.push(val); }
        }
    }
    out.truncate(words);
    out
}

impl Maps {
    pub fn load(dir: &Path, ext: &str) -> Result<Self, String> {
        let head = fs::read(find_file(dir, "MAPHEAD").ok_or("MAPHEAD.* not found")?).map_err(|e| e.to_string())?;
        let data = fs::read(find_file(dir, "GAMEMAPS").ok_or("GAMEMAPS.* not found")?).map_err(|e| e.to_string())?;
        let _ = ext;
        let rlewtag = rd16(&head, 0);
        let offsets = (0..100).map(|i| if 2 + i * 4 + 4 <= head.len() { rd32(&head, 2 + i * 4) as i32 } else { -1 }).collect();
        Ok(Maps { rlewtag, offsets, data })
    }

    pub fn count(&self) -> usize { self.offsets.iter().filter(|&&o| o > 0).count() }

    pub fn load_map(&self, n: usize) -> Option<MapData> {
        if crate::modcfg::get().infinite {
            return crate::procgen::generate(crate::modcfg::randomizer_seed(), n);
        }
        // Episode 1 Revisited: the first map is the whole episode
        if n == 0 && crate::modcfg::get().episode1 && self.count() >= crate::world::FLOORS {
            return crate::world::build(self);
        }
        self.load_original(n)
    }

    /// A map as it is in the data files.
    pub fn load_original(&self, n: usize) -> Option<MapData> {
        let pos = *self.offsets.get(n)?;
        if pos <= 0 { return None; }
        let h = &self.data[pos as usize..];
        let planestart: Vec<usize> = (0..3).map(|i| rd32(h, i * 4) as usize).collect();
        let planelen: Vec<usize> = (0..3).map(|i| rd16(h, 12 + i * 2) as usize).collect();
        let width = rd16(h, 18) as usize;
        let height = rd16(h, 20) as usize;
        let name = String::from_utf8_lossy(&h[22..38]).trim_end_matches('\0').to_string();
        let mut planes: [Vec<u16>; 3] = Default::default();
        for p in 0..3 {
            let src = &self.data[planestart[p]..planestart[p] + planelen[p]];
            let expanded = rd16(src, 0) as usize;
            let rlew = carmack_expand(&src[2..], expanded);
            planes[p] = rlew_expand(&rlew[1..], self.rlewtag, width * height);
        }
        Some(MapData { name, width, height, planes, zones: Vec::new(), floors: Vec::new() })
    }
}
