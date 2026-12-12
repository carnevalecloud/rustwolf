//! Cheat codes: words typed during play, and the original's M+L+I.
use crate::game::{Blocker, Exit, Level};
use crate::sounds::snd;

/// What each word does. All start with "bj", which no key layout types by accident while moving.
const WORDS: [(&str, Cheat); 5] = [("bjgod", Cheat::God), ("bjall", Cheat::All), ("bjclip", Cheat::Clip), ("bjmap", Cheat::Map), ("bjwarp", Cheat::Warp)];
const LONGEST: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cheat { God, All, Clip, Map, Warp, Mli }

/// The letters typed lately.
#[derive(Default)]
pub struct Typed(String);

impl Typed {
    /// Adds a key press; returns the cheat it completes, if any.
    pub fn push(&mut self, c: char) -> Option<Cheat> {
        self.0.push(c.to_ascii_lowercase());
        while self.0.len() > LONGEST { self.0.remove(0); }
        let found = WORDS.iter().find(|w| self.0.ends_with(w.0)).map(|w| w.1);
        if found.is_some() { self.0.clear(); }
        found
    }
}

/// Carries out a cheat and returns the message to show.
pub fn apply(lv: &mut Level, cheat: Cheat) -> &'static str {
    let on_off = |on: bool, yes, no| if on { yes } else { no };
    let message = match cheat {
        Cheat::God => { lv.godmode = !lv.godmode; on_off(lv.godmode, "God mode on", "God mode off") }
        Cheat::All => { arm(lv); "All weapons, keys, ammo and health" }
        Cheat::Clip => {
            if lv.noclip && !matches!(lv.actorat[lv.player.tilex as usize][lv.player.tiley as usize], Blocker::None | Blocker::Actor(_)) {
                return "Step out of the wall first";
            }
            lv.noclip = !lv.noclip;
            on_off(lv.noclip, "Walking through walls", "Walls are solid again")
        }
        Cheat::Map => { lv.cheat_map = !lv.cheat_map; on_off(lv.cheat_map, "Full map on", "Full map off") }
        Cheat::Warp => if warp(lv) { "Warped to the next floor" } else { "There is no next floor" },
        // the original's price for it: the score
        Cheat::Mli => { arm(lv); lv.stats.score = 0; lv.time_count += 42000; "You now have the MLI cheat" }
    };
    lv.snd(snd::BONUS1UPSND);
    message
}

fn arm(lv: &mut Level) {
    let s = &mut lv.stats;
    s.health = 100;
    s.ammo = 99;
    s.keys = 3;
    s.best_weapon = 3;
    s.weapon = 3;
    lv.chosen_weapon = 3;
    lv.keyring = [3; crate::world::FLOORS];
}

/// Goes on to the next floor: by elevator on a normal level, straight to its start in a world of several floors.
fn warp(lv: &mut Level) -> bool {
    if lv.map.floors.is_empty() {
        lv.exit = Some(if lv.mapnum % 10 == 8 { Exit::Victory } else if lv.mapnum % 10 == 9 { Exit::Secret } else { Exit::Completed });
        return true;
    }
    // the secret floor leads back to floor 2; the boss floor (8) is the last
    let next = match lv.floor { 9 => 1, 8 => return false, f => f + 1 };
    let Some((i, mark)) = lv.restart_map.planes[2].iter().enumerate().find(|&(_, &m)| m != 0 && m < crate::world::LIFT_ARRIVAL && (m as usize - 1) / 4 == next).map(|(i, &m)| (i, m)) else { return false };
    let (x, y) = (i % lv.width(), i / lv.width());
    lv.place(x, y, (1 - (mark as i32 - 1) % 4).rem_euclid(4) * 90);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::MapData;

    fn level() -> Level {
        let mut floor = vec![1u16; 64 * 64];
        let mut info = vec![0u16; 64 * 64];
        for y in 10..20 { for x in 10..20 { floor[y * 64 + x] = 108; } }
        info[14 * 64 + 12] = 20;
        Level::new(MapData { name: "cheat test".into(), width: 64, height: 64, planes: [floor, info, vec![0; 64 * 64]], zones: Vec::new(), floors: Vec::new() }, 0).unwrap()
    }

    #[test]
    fn words_are_recognised_as_they_are_typed() {
        let mut t = Typed::default();
        let got: Vec<_> = "wasdBJGODxxbjwarp".chars().filter_map(|c| t.push(c)).collect();
        assert_eq!(got, [Cheat::God, Cheat::Warp]);
    }

    #[test]
    fn cheats_change_the_level() {
        let mut lv = level();
        apply(&mut lv, Cheat::God);
        lv.take_damage(500);
        assert!(lv.godmode && !lv.dead && lv.stats.health == 100);
        apply(&mut lv, Cheat::All);
        assert_eq!((lv.stats.ammo, lv.stats.keys, lv.stats.best_weapon), (99, 3, 3));
        apply(&mut lv, Cheat::Clip);
        let t = crate::fixed::Tables::classic(320, 160);
        lv.tics = 1;
        for _ in 0..200 { lv.control_movement(&t, 0, 0, -35); }
        assert!(lv.player.tilex >= 20, "stopped at {}", lv.player.tilex);
        assert_eq!(apply(&mut lv, Cheat::Clip), "Step out of the wall first");
        apply(&mut lv, Cheat::Warp);
        assert_eq!(lv.exit, Some(Exit::Completed));
    }
}
