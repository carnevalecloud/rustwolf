//! Text-page layout (port of WL_TEXT.C): the help screens and the end-of-episode story.
use crate::gfx::Gfx;

const BACKCOLOR: u8 = 0x11;
const FONTHEIGHT: i32 = 10;
const TOPMARGIN: i32 = 16;
const LEFTMARGIN: i32 = 16;
const RIGHTMARGIN: i32 = 16;
const PICMARGIN: i32 = 8;
const TEXTROWS: usize = ((200 - TOPMARGIN - 32) / FONTHEIGHT) as usize;
const SPACEWIDTH: i32 = 7;

pub struct Article { text: Vec<u8>, pages: Vec<usize> }

fn up(c: u8) -> u8 { c.to_ascii_uppercase() }

impl Article {
    pub fn new(text: Vec<u8>) -> Self {
        // page starts: every ^P
        let mut pages = Vec::new();
        let mut i = 0;
        while i + 1 < text.len() {
            if text[i] == b'^' {
                match up(text[i + 1]) { b'P' => pages.push(i), b'E' => break, _ => {} }
            }
            i += 1;
        }
        Article { text, pages }
    }

    pub fn num_pages(&self) -> usize { self.pages.len() }

    fn rip_to_eol(&self, p: &mut usize) { while *p < self.text.len() && self.text[*p] != b'\n' { *p += 1; } *p += 1; }

    fn number(&self, p: &mut usize) -> i32 {
        while *p < self.text.len() && !self.text[*p].is_ascii_digit() { *p += 1; }
        let mut n = 0i32;
        while *p < self.text.len() && self.text[*p].is_ascii_digit() { n = n * 10 + (self.text[*p] - b'0') as i32; *p += 1; }
        n
    }

    /// Draws page `page` (0-based), including the window frame and the "pg x of y" footer.
    pub fn draw_page(&self, page: usize, screen: &mut [u8], g: &mut Gfx) {
        let font = g.font(0);
        screen.fill(BACKCOLOR);
        let blit = |screen: &mut [u8], g: &mut Gfx, id: usize, x: i32, y: i32| {
            let p = g.pic(id);
            for row in 0..p.h as i32 { for col in 0..p.w as i32 {
                let (sx, sy) = (x + col, y + row);
                if (0..320).contains(&sx) && (0..200).contains(&sy) { screen[sy as usize * 320 + sx as usize] = p.data[row as usize * p.w + col as usize]; }
            } }
        };
        for (name, x, y) in [("H_TOPWINDOWPIC", 0, 0), ("H_LEFTWINDOWPIC", 0, 8), ("H_RIGHTWINDOWPIC", 312, 8), ("H_BOTTOMINFOPIC", 8, 176)] {
            let id = g.chunk_id(name);
            blit(screen, g, id, x, y);
        }
        let mut left = [LEFTMARGIN; TEXTROWS];
        let mut right = [320 - RIGHTMARGIN; TEXTROWS];
        let (mut px, mut py, mut rowon) = (LEFTMARGIN, TOPMARGIN, 0usize);
        let mut color = 0u8;
        let t = &self.text;
        let mut p = self.pages[page];
        // skip "^P...\n"
        while p < t.len() && t[p] != b'\n' { p += 1; }
        p += 1;
        let mut done = false;
        // NewLine: returns false when the page overflowed
        macro_rules! newline { () => {{
            rowon += 1;
            if rowon == TEXTROWS { done = true; } else { px = left[rowon]; py += FONTHEIGHT; }
        }}; }
        while !done && p < t.len() {
            let ch = t[p];
            if ch == b'^' {
                p += 1;
                match up(*t.get(p).unwrap_or(&b'E')) {
                    b'B' => {
                        let (y, x, w, h) = (self.number(&mut p), self.number(&mut p), self.number(&mut p), self.number(&mut p));
                        for yy in y.max(0)..(y + h).min(200) { for xx in x.max(0)..(x + w).min(320) { screen[yy as usize * 320 + xx as usize] = BACKCOLOR; } }
                        self.rip_to_eol(&mut p);
                    }
                    b';' => self.rip_to_eol(&mut p),
                    b'P' | b'E' => { done = true; }
                    b'C' => {
                        let hex = |c: u8| match up(c) { c @ b'0'..=b'9' => c - b'0', c @ b'A'..=b'F' => c - b'A' + 10, _ => 0 };
                        p += 1; let hi = hex(t[p]); p += 1; let lo = hex(t[p]); p += 1;
                        color = hi * 16 + lo;
                    }
                    b'>' => { px = 160; p += 1; }
                    b'L' => {
                        py = self.number(&mut p);
                        rowon = (((py - TOPMARGIN) / FONTHEIGHT).max(0) as usize).min(TEXTROWS - 1);
                        py = TOPMARGIN + rowon as i32 * FONTHEIGHT;
                        px = self.number(&mut p);
                        self.rip_to_eol(&mut p);
                    }
                    b'T' => {
                        // timed pictures: draw immediately (no delay in a static page)
                        let (y, x, pic) = (self.number(&mut p), self.number(&mut p), self.number(&mut p));
                        let _delay = self.number(&mut p);
                        self.rip_to_eol(&mut p);
                        blit(screen, g, pic as usize, x & !7, y);
                    }
                    b'G' => {
                        let (y, x, pic) = (self.number(&mut p), self.number(&mut p), self.number(&mut p));
                        self.rip_to_eol(&mut p);
                        blit(screen, g, pic as usize, x & !7, y);
                        let (pw, ph) = { let pc = g.pic(pic as usize); (pc.w as i32, pc.h as i32) };
                        let picmid = x + pw / 2;
                        let margin = if picmid > 160 { x - PICMARGIN } else { x + pw + PICMARGIN };
                        let top = ((y - TOPMARGIN) / FONTHEIGHT).max(0) as usize;
                        let bottom = (((y + ph - TOPMARGIN) / FONTHEIGHT).max(0) as usize).min(TEXTROWS - 1);
                        for i in top..=bottom { if picmid > 160 { right[i] = margin; } else { left[i] = margin; } }
                        if px < left[rowon] { px = left[rowon]; }
                    }
                    _ => { p += 1; }
                }
            } else if ch == 9 {
                px = (px + 8) & !7;
                p += 1;
            } else if ch <= 32 {
                p += 1;
                if ch == b'\n' { newline!(); }
            } else {
                // a word
                let start = p;
                while p < t.len() && t[p] > 32 { p += 1; }
                let word = &t[start..p];
                let w = font.measure_bytes(word) as i32;
                while px + w > right[rowon] { newline!(); if done { break; } }
                if done { break; }
                px = font.draw_bytes(screen, px, py, word, color);
                while p < t.len() && t[p] == b' ' { px += SPACEWIDTH; p += 1; }
            }
        }
        let footer = format!("pg {} of {}", page + 1, self.pages.len());
        font.draw(screen, 213, 183, &footer, 0x4f);
    }
}
