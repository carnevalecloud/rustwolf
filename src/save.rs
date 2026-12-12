//! Saved games: a compact binary snapshot of the dynamic level state.
//! The level is rebuilt from the original map and the saved state is laid over it.
use crate::actors::Class;
use crate::assets::Maps;
use crate::game::*;
use std::path::PathBuf;

const MAGIC: &[u8; 4] = b"W3S2";
/// The first format: 64x64 maps only, with the tilemap's flags in the low byte.
const MAGIC1: &[u8; 4] = b"W3S1";
const NSLOTS: usize = 10;
const CLASSES: [Class; 11] = [Class::Inert, Class::Guard, Class::Officer, Class::Ss, Class::Dog, Class::Boss, Class::Schabbs, Class::Fake, Class::MechaHitler, Class::Mutant, Class::Other];
const ACTIONS: [DoorAction; 4] = [DoorAction::Open, DoorAction::Closed, DoorAction::Opening, DoorAction::Closing];
const BONUSES: [Bonus; 15] = [Bonus::Alpo, Bonus::Key1, Bonus::Key2, Bonus::Food, Bonus::FirstAid, Bonus::Clip, Bonus::MachineGun, Bonus::ChainGun,
    Bonus::Cross, Bonus::Chalice, Bonus::Bible, Bonus::Crown, Bonus::FullHeal, Bonus::Gibs, Bonus::Clip2];

struct W(Vec<u8>);
impl W {
    fn i(&mut self, v: i32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn b(&mut self, v: bool) { self.i(v as i32); }
}
struct R<'a>(&'a [u8], usize);
impl R<'_> {
    fn i(&mut self) -> Result<i32, String> {
        let s = self.0.get(self.1..self.1 + 4).ok_or("save file truncated")?;
        self.1 += 4;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn u(&mut self) -> Result<usize, String> { Ok(self.i()?.max(0) as usize) }
    fn b(&mut self) -> Result<bool, String> { Ok(self.i()? != 0) }
}

fn enc_blocker(b: Blocker) -> i32 {
    match b { Blocker::None => 0, Blocker::Wall => 1, Blocker::Static => 2, Blocker::Door(i) => 0x1000 + i as i32, Blocker::Actor(i) => 0x100000 + i as i32 }
}
fn dec_blocker(v: i32) -> Blocker {
    match v { 0 => Blocker::None, 1 => Blocker::Wall, 2 => Blocker::Static, v if v >= 0x100000 => Blocker::Actor((v - 0x100000) as usize), v => Blocker::Door((v - 0x1000) as usize) }
}

pub fn encode(l: &Level) -> Vec<u8> {
    let mut w = W(MAGIC.to_vec());
    w.i(l.mapnum as i32); w.i(l.difficulty as i32);
    for p in 0..2 { for &v in &l.map.planes[p] { w.i(v as i32); } }
    w.i(l.width() as i32); w.i(l.height() as i32);
    for x in 0..l.width() { for y in 0..l.height() { w.i(l.tilemap[x][y] as i32); w.i(enc_blocker(l.actorat[x][y])); } }
    w.i(l.doors.len() as i32);
    for d in &l.doors {
        w.i(d.tilex as i32); w.i(d.tiley as i32); w.b(d.vertical); w.i(d.lock as i32);
        w.i(ACTIONS.iter().position(|&a| a == d.action).unwrap() as i32); w.i(d.ticcount); w.i(d.position);
    }
    w.i(l.statics.len() as i32);
    for s in &l.statics {
        w.i(s.shapenum as i32); w.i(s.tilex as i32); w.i(s.tiley as i32); w.b(s.removed);
        w.i(s.bonus.map_or(-1, |b| BONUSES.iter().position(|&x| x == b).unwrap() as i32));
    }
    w.i(l.actors.len() as i32);
    for a in &l.actors {
        w.i(CLASSES.iter().position(|&c| c == a.class).unwrap() as i32);
        for v in [a.state, a.ticcount, a.x, a.y, a.tilex, a.tiley, a.dir as i32, a.distance, a.speed, a.hitpoints, a.flags as i32, a.area, a.temp2] { w.i(v); }
        w.b(a.active); w.b(a.removed);
    }
    let s = &l.stats;
    for v in [s.health, s.ammo, s.score, s.lives, s.keys as i32, s.weapon as i32, s.best_weapon as i32, s.treasure_count, s.treasure_total,
              s.secret_count, s.kill_count, s.kill_total, s.secret_total] { w.i(v); }
    let p = &l.player;
    for v in [p.area, p.x, p.y, p.angle, p.tilex, p.tiley] { w.i(v); }
    for v in [l.rndindex as i32, l.thrustspeed, l.damage_flash, l.bonus_flash, l.attack_frame, l.attack_count, l.weapon_frame,
              l.chosen_weapon as i32, l.time_count, l.old_score, l.face_frame, l.face_count, l.anglefrac,
              l.pwall.state, l.pwall.pos, l.pwall.x as i32, l.pwall.y as i32, l.pwall.dir as i32] { w.i(v); }
    for b in [l.madenoise, l.godmode, l.dead, l.attacking, l.fire_held, l.use_held] { w.b(b); }
    let areas = l.areabyplayer.len();
    for a in 0..areas { for &v in &l.areaconnect[a] { w.i(v); } }
    for &b in &l.areabyplayer { w.b(b); }
    w.i(l.floor as i32); w.i(l.visited as i32);
    for &k in &l.keyring { w.i(k as i32); }
    if crate::modcfg::get().infinite {
        w.0.extend_from_slice(&crate::modcfg::randomizer_seed().to_le_bytes());
        w.0.extend_from_slice(b"SEED");
    }
    w.0
}

pub fn decode(maps: &Maps, bytes: &[u8]) -> Result<Level, String> {
    if bytes.len() < 4 || (&bytes[..4] != MAGIC && &bytes[..4] != MAGIC1) { return Err("not a saved game".into()); }
    let old = &bytes[..4] == MAGIC1;
    let mut r = R(bytes, 4);
    // generated episodes keep their seed at the end of the file
    if bytes.len() >= 12 && &bytes[bytes.len() - 4..] == b"SEED" {
        let mut b = [0u8; 8];
        b.copy_from_slice(&bytes[bytes.len() - 12..bytes.len() - 4]);
        crate::modcfg::set_seed(u64::from_le_bytes(b));
    }
    let mapnum = r.u()?;
    let diff = r.u()?;
    DIFFICULTY.store(diff as u32, std::sync::atomic::Ordering::Relaxed);
    let mut l = Level::new(maps.load_map(mapnum).ok_or("saved map missing")?, mapnum)?;
    for p in 0..2 { for i in 0..l.map.planes[p].len() { l.map.planes[p][i] = r.i()? as u16; } }
    let (w, h) = if old { (MAPSIZE, MAPSIZE) } else { (r.u()?, r.u()?) };
    if (w, h) != (l.width(), l.height()) { return Err("the save is for a different version of this map".into()); }
    for x in 0..w { for y in 0..h {
        let mut v = r.i()? as u16;
        if old { v = (v & 0x3f) | ((v & 0xc0) << 8); }
        l.tilemap[x][y] = v;
        l.actorat[x][y] = dec_blocker(r.i()?);
    } }
    let n = r.u()?;
    l.doors.clear();
    for _ in 0..n {
        let (tilex, tiley, vertical, lock) = (r.u()?, r.u()?, r.b()?, r.i()? as u8);
        let action = *ACTIONS.get(r.u()?).ok_or("bad door")?;
        let (ticcount, position) = (r.i()?, r.i()?);
        l.doors.push(Door { tilex, tiley, vertical, lock, action, ticcount, position });
    }
    let n = r.u()?;
    l.statics.clear();
    for _ in 0..n {
        let (shapenum, tilex, tiley, removed) = (r.u()?, r.u()?, r.u()?, r.b()?);
        let bi = r.i()?;
        l.statics.push(Static { shapenum, tilex, tiley, removed, bonus: if bi < 0 { None } else { Some(*BONUSES.get(bi as usize).ok_or("bad bonus")?) } });
    }
    let n = r.u()?;
    let template = l.actors.first().cloned();
    l.actors.clear();
    for _ in 0..n {
        let class = *CLASSES.get(r.u()?).ok_or("bad class")?;
        let mut v = [0i32; 13];
        for x in v.iter_mut() { *x = r.i()?; }
        let (active, removed) = (r.b()?, r.b()?);
        let mut a = template.clone().ok_or("level has no actors to clone")?;
        a.class = class; a.state = v[0]; a.ticcount = v[1]; a.x = v[2]; a.y = v[3]; a.tilex = v[4]; a.tiley = v[5];
        a.dir = v[6] as u8; a.distance = v[7]; a.speed = v[8]; a.hitpoints = v[9]; a.flags = v[10] as u8; a.area = v[11]; a.temp2 = v[12];
        a.active = active; a.removed = removed;
        l.actors.push(a);
    }
    let s = &mut l.stats;
    s.health = r.i()?; s.ammo = r.i()?; s.score = r.i()?; s.lives = r.i()?; s.keys = r.i()? as u8; s.weapon = r.i()? as u8; s.best_weapon = r.i()? as u8;
    s.treasure_count = r.i()?; s.treasure_total = r.i()?; s.secret_count = r.i()?; s.kill_count = r.i()?; s.kill_total = r.i()?; s.secret_total = r.i()?;
    let p = &mut l.player;
    p.area = r.i()?; p.x = r.i()?; p.y = r.i()?; p.angle = r.i()?; p.tilex = r.i()?; p.tiley = r.i()?;
    l.rndindex = r.u()?; l.thrustspeed = r.i()?; l.damage_flash = r.i()?; l.bonus_flash = r.i()?; l.attack_frame = r.i()?; l.attack_count = r.i()?;
    l.weapon_frame = r.i()?; l.chosen_weapon = r.i()? as u8; l.time_count = r.i()?; l.old_score = r.i()?; l.face_frame = r.i()?; l.face_count = r.i()?;
    l.anglefrac = r.i()?;
    l.pwall.state = r.i()?; l.pwall.pos = r.i()?; l.pwall.x = r.u()?; l.pwall.y = r.u()?; l.pwall.dir = r.i()? as u8;
    l.madenoise = r.b()?; l.godmode = r.b()?; l.dead = r.b()?; l.attacking = r.b()?; l.fire_held = r.b()?; l.use_held = r.b()?;
    let areas = l.areabyplayer.len();
    for a in 0..areas { for v in l.areaconnect[a].iter_mut() { *v = r.i()?; } }
    for v in l.areabyplayer.iter_mut() { *v = r.b()?; }
    if !old {
        l.floor = r.u()?;
        l.visited = r.i()? as u16;
        for k in l.keyring.iter_mut() { *k = r.i()? as u8; }
    }
    Ok(l)
}

pub fn dir() -> PathBuf { crate::platform::user_dir() }
/// Saved games and high scores live in a per-mod folder.
pub fn game_dir() -> PathBuf { crate::modcfg::game_dir() }
fn path(slot: usize) -> PathBuf { game_dir().join(format!("save{}.sav", slot)) }

/// File layout: 32-byte NUL-padded name, then the encoded level.
pub fn write_slot(slot: usize, name: &str, l: &Level) -> Result<(), String> {
    std::fs::create_dir_all(game_dir()).map_err(|e| e.to_string())?;
    let mut out = vec![0u8; 32];
    for (i, b) in name.bytes().take(31).enumerate() { out[i] = b; }
    out.extend(encode(l));
    std::fs::write(path(slot), out).map_err(|e| e.to_string())
}

pub fn read_slot(maps: &Maps, slot: usize) -> Result<Level, String> {
    let b = std::fs::read(path(slot)).map_err(|e| e.to_string())?;
    decode(maps, b.get(32..).ok_or("save file truncated")?)
}

pub fn slot_names() -> Vec<Option<String>> {
    (0..NSLOTS).map(|i| {
        let b = std::fs::read(path(i)).ok()?;
        let n = b.get(..32)?;
        Some(String::from_utf8_lossy(&n[..n.iter().position(|&c| c == 0).unwrap_or(32)]).into_owned())
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let Some(dir) = crate::find_data_dir() else { return };
        let ext = crate::assets::detect_extension(&dir).unwrap();
        let maps = Maps::load(&dir, &ext).unwrap();
        let mut l = Level::new(maps.load_map(1).unwrap(), 1).unwrap();
        for _ in 0..500 { l.tics = 3; l.run_actors(); }
        l.stats.score = 1234;
        let bytes = encode(&l);
        let l2 = decode(&maps, &bytes).unwrap();
        assert_eq!(encode(&l2), bytes);
        assert_eq!(l2.stats.score, 1234);
        assert_eq!(l2.actors.len(), l.actors.len());
    }
}
