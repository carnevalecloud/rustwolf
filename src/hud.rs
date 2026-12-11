//! Status bar (port of DrawPlayScreen / LatchNumber / DrawFace etc. from WL_AGENT.C and WL_GAME.C).
use crate::game::Level;
use crate::gfx::Gfx;
use crate::render::{SCREEN_W, VIEW_H};

fn blit(screen: &mut [u8], g: &mut Gfx, id: usize, x: usize, y: usize) {
    let Some(p) = g.try_pic(id) else { return; };
    if x >= SCREEN_W { return; }
    for row in 0..p.h {
        if y + row >= 200 { break; }
        let n = p.w.min(SCREEN_W - x);
        screen[(y + row) * SCREEN_W + x..(y + row) * SCREEN_W + x + n].copy_from_slice(&p.data[row * p.w..row * p.w + n]);
    }
}

fn number(screen: &mut [u8], g: &mut Gfx, x: usize, y: usize, mut width: usize, n: i32) {
    let s = n.max(0).to_string();
    let len = s.len();
    let (mut x, y) = (x, VIEW_H + y);
    let blank = g.chunk_id("N_BLANKPIC");
    let zero = g.chunk_id("N_0PIC");
    while len < width {
        blank_blit(screen, g, blank, x * 8, y);
        x += 1;
        width -= 1;
    }
    let mut c = if len <= width { 0 } else { len - width };
    while c < len {
        blit(screen, g, zero + (s.as_bytes()[c] - b'0') as usize, x * 8, y);
        x += 1;
        c += 1;
    }
}

fn blank_blit(screen: &mut [u8], g: &mut Gfx, id: usize, x: usize, y: usize) { blit(screen, g, id, x, y); }

pub fn draw_status(screen: &mut [u8], g: &mut Gfx, lv: &Level) {
    let sb = g.chunk_id("STATUSBARPIC");
    blit(screen, g, sb, 0, VIEW_H);
    let s = &lv.stats;
    // face
    let face = if s.health > 0 {
        g.chunk_id("FACE1APIC") + 3 * ((100 - s.health) / 16) as usize + lv.face_frame as usize
    } else {
        g.chunk_id("FACE8APIC")
    };
    // Some data editions omit the death face; use the most injured face instead.
    let face = if g.try_pic(face).is_some() { face } else { g.chunk_id("FACE7APIC") };
    blit(screen, g, face, 17 * 8, VIEW_H + 4);
    number(screen, g, 21, 16, 3, s.health);
    number(screen, g, 27, 16, 2, s.ammo);
    number(screen, g, 14, 16, 1, s.lives);
    number(screen, g, 6, 16, 6, s.score);
    number(screen, g, 2, 16, 2, (lv.mapnum % 10) as i32 + 1);
    let nokey = g.chunk_id("NOKEYPIC");
    let gold = if s.keys & 1 != 0 { g.chunk_id("GOLDKEYPIC") } else { nokey };
    let silver = if s.keys & 2 != 0 { g.chunk_id("SILVERKEYPIC") } else { nokey };
    blit(screen, g, gold, 30 * 8, VIEW_H + 4);
    blit(screen, g, silver, 30 * 8, VIEW_H + 20);
    let knife = g.chunk_id("KNIFEPIC");
    blit(screen, g, knife + s.weapon as usize, 32 * 8, VIEW_H + 8);
}
