//! VGAGRAPH loader: Huffman-compressed pictures (port of the graphics half of ID_CA.C).
use crate::gfxids::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>, // linear, row-major, w*h
}

pub struct Font { pub height: usize, loc: [usize; 256], pub width: [usize; 256], data: Vec<u8> }

impl Font {
    pub fn measure(&self, s: &str) -> usize { s.bytes().map(|c| self.width[c as usize]).sum() }

    /// VW_DrawPropString: 1 byte per pixel glyphs, nonzero pixels drawn in `color`.
    pub fn draw(&self, screen: &mut [u8], x: i32, y: i32, s: &str, color: u8) -> i32 { self.draw_bytes(screen, x, y, s.as_bytes(), color) }

    pub fn measure_bytes(&self, s: &[u8]) -> usize { s.iter().map(|&c| self.width[c as usize]).sum() }

    pub fn draw_bytes(&self, screen: &mut [u8], x: i32, y: i32, s: &[u8], color: u8) -> i32 {
        let mut px = x;
        for &c in s {
            let (w, loc) = (self.width[c as usize], self.loc[c as usize]);
            for col in 0..w {
                for row in 0..self.height {
                    let (sx, sy) = (px + col as i32, y + row as i32);
                    if sx < 0 || sy < 0 || sx >= 320 || sy >= 200 { continue; }
                    if self.data.get(loc + row * w + col).copied().unwrap_or(0) != 0 { screen[sy as usize * 320 + sx as usize] = color; }
                }
            }
            px += w as i32;
        }
        px
    }
}

pub struct Gfx {
    fonts: Vec<Option<std::rc::Rc<Font>>>,
    info: GfxInfo,
    names: HashMap<&'static str, usize>,
    nodes: Vec<(u16, u16)>,
    starts: Vec<i64>,
    data: Vec<u8>,
    pictable: Vec<(usize, usize)>,
    cache: HashMap<usize, Pic>,
}

fn find(dir: &Path, stem: &str) -> Option<std::path::PathBuf> { crate::modcfg::find_data_file(dir, stem) }

fn huff_expand(src: &[u8], len: usize, nodes: &[(u16, u16)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(len.min(1 << 20));
    let mut node = 254usize;
    'outer: for &byte in src {
        for bit in 0..8 {
            let Some(&n) = nodes.get(node) else { return out; };
            let next = if (byte >> bit) & 1 == 0 { n.0 } else { n.1 };
            if next < 256 {
                out.push(next as u8);
                if out.len() == len { break 'outer; }
                node = 254;
            } else {
                node = (next - 256) as usize;
            }
        }
    }
    out
}

impl Gfx {
    pub fn load(dir: &Path, ext: &str) -> Result<Self, String> {
        // The shareware data (v1.4) numbers its pictures like the retail WL6 list, shifted by 12
        // (it has extra help-screen pictures and a menu backdrop before C_OPTIONSPIC).
        let (info, shift) = match ext { "WL1" => (INFO_WL6, 12), "WL6" => (INFO_WL6, 0), _ => return Err(format!("graphics for .{} not supported", ext)) };
        let dict = fs::read(find(dir, "VGADICT").ok_or("VGADICT not found")?).map_err(|e| e.to_string())?;
        let head = fs::read(find(dir, "VGAHEAD").ok_or("VGAHEAD not found")?).map_err(|e| e.to_string())?;
        let data = fs::read(find(dir, "VGAGRAPH").ok_or("VGAGRAPH not found")?).map_err(|e| e.to_string())?;
        let nodes: Vec<(u16, u16)> = (0..255).map(|i| (u16::from_le_bytes([dict[i * 4], dict[i * 4 + 1]]), u16::from_le_bytes([dict[i * 4 + 2], dict[i * 4 + 3]]))).collect();
        let starts: Vec<i64> = (0..head.len() / 3).map(|i| {
            let v = head[i * 3] as i64 | (head[i * 3 + 1] as i64) << 8 | (head[i * 3 + 2] as i64) << 16;
            if v == 0xffffff { -1 } else { v }
        }).collect();
        let mut g = Gfx { fonts: vec![None, None], info, names: { let mut m: HashMap<&'static str, usize> = info.names.iter().map(|&(n, v)| (n, if v >= 10 { v + shift } else { v })).collect(); if ext == "WL1" { for &(n, v) in INFO_WL1.names.iter() { if n.starts_with("H_") { m.insert(n, v); } } } m }, nodes, starts, data, pictable: Vec::new(), cache: HashMap::new() };
        // chunk 0: picture size table (no length prefix)
        let comp = g.chunk_bytes(0).ok_or("no STRUCTPIC")?.to_vec();
        let t = huff_expand(&comp, usize::MAX, &g.nodes);
        // the table may be preceded by a few header bytes: find the offset at which sizes
        // agree with the expanded lengths of the first pictures
        let entry = |off: usize, i: usize| (u16::from_le_bytes([t[off + i * 4], t[off + i * 4 + 1]]) as usize, u16::from_le_bytes([t[off + i * 4 + 2], t[off + i * 4 + 3]]) as usize);
        let off = (0..40).find(|&off| {
            (0..8).all(|i| {
                let raw = match g.chunk_bytes(info.startpics + i) { Some(r) if r.len() >= 4 => r, _ => return false };
                let n = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
                let (w, h) = entry(off, i);
                w * h == n
            })
        }).ok_or("cannot locate picture size table")?;
        let count = (t.len() - off) / 4;
        g.pictable = (0..count).map(|i| entry(off, i)).collect();
        Ok(g)
    }

    fn chunk_bytes(&self, chunk: usize) -> Option<&[u8]> {
        let start = *self.starts.get(chunk)?;
        if start < 0 { return None; }
        let mut next = chunk + 1;
        while next < self.starts.len() && self.starts[next] < 0 { next += 1; }
        let end = self.starts.get(next).copied().unwrap_or(self.data.len() as i64);
        if end < start { return None; }
        self.data.get(start as usize..end as usize)
    }

    pub fn chunk_id(&self, name: &str) -> usize { *self.names.get(name).unwrap_or_else(|| panic!("unknown graphic {}", name)) }

    /// Returns the picture for a chunk number, decoding it on first use.
    pub fn pic(&mut self, chunk: usize) -> &Pic {
        self.try_pic(chunk).expect("missing picture")
    }

    /// Optional UI assets (including the death portrait) may be absent in
    /// different data releases. A missing or malformed picture is not fatal.
    pub fn try_pic(&mut self, chunk: usize) -> Option<&Pic> {
        if !self.cache.contains_key(&chunk) {
            let raw = self.chunk_bytes(chunk)?;
            let expanded = u32::from_le_bytes(raw.get(..4)?.try_into().ok()?) as usize;
            let (w,h) = *self.pictable.get(chunk.checked_sub(self.info.startpics)?)?;
            if w == 0 || h == 0 || w % 4 != 0 || w.checked_mul(h)? != expanded || expanded > 1024*1024 { return None; }
            let planar = huff_expand(&raw[4..], expanded, &self.nodes);
            if planar.len()!=expanded {return None;}
            // planar (4 planes of w/4 x h) to linear
            let pw = w / 4;
            let mut data = vec![0u8; w * h];
            let mut src = 0;
            for plane in 0..4 {
                for y in 0..h {
                    for x in 0..pw {
                        if src < planar.len() { data[y * w + x * 4 + plane] = planar[src]; }
                        src += 1;
                    }
                }
            }
            self.cache.insert(chunk, Pic { w, h, data });
        }
        self.cache.get(&chunk)
    }

    /// Expanded bytes of a non-picture chunk (text articles).
    pub fn chunk_data(&self, chunk: usize) -> Option<Vec<u8>> {
        let raw = self.chunk_bytes(chunk)?;
        let expanded = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        Some(huff_expand(&raw[4..], expanded, &self.nodes))
    }

    /// Font `n` (STARTFONT + n).
    pub fn font(&mut self, n: usize) -> std::rc::Rc<Font> {
        if let Some(f) = &self.fonts[n] { return f.clone(); }
        let raw = self.chunk_bytes(1 + n).expect("missing font");
        let expanded = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        let d = huff_expand(&raw[4..], expanded, &self.nodes);
        let u16at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
        let mut loc = [0usize; 256];
        let mut width = [0usize; 256];
        for i in 0..256 { loc[i] = u16at(2 + i * 2); width[i] = d[514 + i] as usize; }
        let f = std::rc::Rc::new(Font { height: u16at(0), loc, width, data: d });
        self.fonts[n] = Some(f.clone());
        f
    }

    pub fn pic_named(&mut self, name: &str) -> &Pic { let id = self.chunk_id(name); self.pic(id) }
}
