//! Enemy actors, AI and combat (ports of WL_STATE.C, parts of WL_ACT2.C and WL_AGENT.C).
use crate::fixed::*;
use crate::game::*;
use crate::sounds::snd;
use crate::rndtable::RNDTABLE;
use crate::states::{st, Fn as F, STATES};

pub const EAST: u8 = 0;
pub const NORTHEAST: u8 = 1;
pub const NORTH: u8 = 2;
pub const NORTHWEST: u8 = 3;
pub const WEST: u8 = 4;
pub const SOUTHWEST: u8 = 5;
pub const SOUTH: u8 = 6;
pub const SOUTHEAST: u8 = 7;
pub const NODIR: u8 = 8;

pub const FL_SHOOTABLE: u8 = 1;
pub const FL_VISIBLE: u8 = 8;
pub const FL_ATTACKMODE: u8 = 16;
pub const FL_FIRSTATTACK: u8 = 32;
pub const FL_AMBUSH: u8 = 64;
pub const FL_NONMARK: u8 = 128;
/// Fall of the Reich: marks a guard-class actor that is a Gefreiter (own sprites, tougher, 150 points).
pub const FL_GEFREITER: u8 = 2;
/// First shape and last shape of a guard's sprites; a Gefreiter uses the same frames from the end of the sprite pages.
pub const GRD_FIRST: usize = 50;
pub const GRD_LAST: usize = 98;

pub const SPDPATROL: i32 = 512;
pub const SPDDOG: i32 = 1500;
pub const MINACTORDIST: i32 = 0x10000;
pub const RUNSPEED: i32 = 6000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class { Inert, Guard, Officer, Ss, Dog, Boss, Schabbs, Fake, MechaHitler, Mutant, Other }

#[derive(Clone)]
pub struct Actor {
    pub class: Class,
    pub state: i32,
    pub ticcount: i32,
    pub x: i32,
    pub y: i32,
    pub tilex: i32,
    pub tiley: i32,
    pub dir: u8,
    pub distance: i32,
    pub speed: i32,
    pub hitpoints: i32,
    pub flags: u8,
    pub area: i32,
    pub active: bool,
    pub temp2: i32,
    pub removed: bool,
    // set by the renderer
    pub viewx: i32,
    pub viewheight: i32,
    pub transx: i32,
}

const OPPOSITE: [u8; 9] = [WEST, SOUTHWEST, SOUTH, SOUTHEAST, EAST, NORTHEAST, NORTH, NORTHWEST, NODIR];
const DIRANGLE: [i32; 9] = [0, 45, 90, 135, 180, 225, 270, 315, 0];

fn diagonal(a: u8, b: u8) -> u8 {
    match (a, b) {
        (EAST, NORTH) | (NORTH, EAST) => NORTHEAST,
        (EAST, SOUTH) | (SOUTH, EAST) => SOUTHEAST,
        (NORTH, WEST) | (WEST, NORTH) => NORTHWEST,
        (WEST, SOUTH) | (SOUTH, WEST) => SOUTHWEST,
        _ => NODIR,
    }
}

const STARTHP: [[i32; 9]; 4] = [
    [25, 50, 100, 1, 850, 850, 200, 800, 45],
    [25, 50, 100, 1, 950, 950, 300, 950, 55],
    [25, 50, 100, 1, 1050, 1550, 400, 1050, 55],
    [25, 50, 100, 1, 1200, 2400, 500, 1200, 65],
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Enemy { Guard = 0, Officer = 1, Ss = 2, Dog = 3, Mutant = 8 }

fn class_of(e: Enemy) -> Class {
    match e { Enemy::Guard => Class::Guard, Enemy::Officer => Class::Officer, Enemy::Ss => Class::Ss, Enemy::Dog => Class::Dog, Enemy::Mutant => Class::Mutant }
}

// attack info: (tics, attack kind, frame)
const ATTACKINFO: [[(i32, i32, i32); 4]; 4] = [
    [(6, 0, 1), (6, 2, 2), (6, 0, 3), (6, -1, 4)],
    [(6, 0, 1), (6, 1, 2), (6, 0, 3), (6, -1, 4)],
    [(6, 0, 1), (6, 1, 2), (6, 3, 3), (6, -1, 4)],
    [(6, 0, 1), (6, 1, 2), (6, 4, 3), (6, -1, 4)],
];

impl Level {
    pub fn rnd(&mut self) -> i32 {
        self.rndindex = (self.rndindex + 1) & 0xff;
        RNDTABLE[self.rndindex] as i32
    }

    // ----------------------------------------------------------------- spawning

    fn spawn_new_obj(&mut self, tx: usize, ty: usize, state: usize) -> usize {
        let tics = STATES[state].tics;
        let ticcount = if tics != 0 { self.rnd() % tics } else { 0 };
        let area = self.map.planes[0][ty * MAPSIZE + tx] as i32 - AREATILE as i32;
        let i = self.actors.len();
        self.actors.push(Actor {
            class: Class::Other, state: state as i32, ticcount,
            x: ((tx as i32) << TILESHIFT) + TILEGLOBAL / 2, y: ((ty as i32) << TILESHIFT) + TILEGLOBAL / 2,
            tilex: tx as i32, tiley: ty as i32, dir: NODIR, distance: 0, speed: 0, hitpoints: 0, flags: 0,
            area, active: false, temp2: 0, removed: false, viewx: 0, viewheight: 0, transx: 0,
        });
        self.actorat[tx][ty] = Blocker::Actor(i);
        i
    }

    /// Enemy randomizer mod: the enemy type to spawn instead of `orig` on this tile.
    fn randomize(&self, orig: Enemy, tx: usize, ty: usize, standing: bool) -> Enemy {
        let m = crate::modcfg::get();
        if !m.randomizer || (standing && orig == Enemy::Dog) { return orig; }
        let mut pool = vec![Enemy::Guard, Enemy::Officer, Enemy::Ss];
        if m.randomizer_mutants { pool.push(Enemy::Mutant); }
        if m.randomizer_dogs && !standing { pool.push(Enemy::Dog); }
        pool[crate::modcfg::pick_index(crate::modcfg::randomizer_seed(), self.mapnum, tx, ty, pool.len())]
    }

    pub fn spawn_stand(&mut self, which: Enemy, tx: usize, ty: usize, dir: i32) {
        let which = self.randomize(which, tx, ty, true);
        let state = match which {
            Enemy::Guard => st::GRDSTAND, Enemy::Officer => st::OFCSTAND, Enemy::Mutant => st::MUTSTAND,
            Enemy::Ss => st::SSSTAND, Enemy::Dog => return,
        };
        let i = self.spawn_new_obj(tx, ty, state);
        self.actors[i].speed = SPDPATROL;
        self.stats.kill_total += 1;
        let idx = ty * MAPSIZE + tx;
        if self.map.planes[0][idx] == AMBUSHTILE {
            self.tilemap[tx][ty] = 0;
            let mut tile = 0;
            for off in [1isize, -(MAPSIZE as isize), MAPSIZE as isize, -1] {
                let v = self.map.planes[0][(idx as isize + off) as usize];
                if v >= AREATILE { tile = v; }
            }
            self.map.planes[0][idx] = tile;
            self.actors[i].area = tile as i32 - AREATILE as i32;
            self.actors[i].flags |= FL_AMBUSH;
        }
        let diff = self.difficulty;
        let a = &mut self.actors[i];
        a.class = class_of(which);
        a.hitpoints = crate::modcfg::scale(STARTHP[diff][which as usize], crate::modcfg::get().enemy_health_pct);
        a.dir = (dir * 2) as u8;
        a.flags |= FL_SHOOTABLE;
    }

    /// Turns the guard just spawned into a Gefreiter: veteran, 60% more hit points.
    fn make_gefreiter(&mut self) {
        if let Some(a) = self.actors.last_mut() {
            if a.class == Class::Guard {
                a.flags |= FL_GEFREITER;
                a.hitpoints = (a.hitpoints * 8 + 4) / 5;
            }
        }
    }

    pub fn spawn_boss(&mut self, tx: usize, ty: usize) {
        let i = self.spawn_new_obj(tx, ty, st::BOSSSTAND);
        let hp = crate::modcfg::scale(STARTHP[self.difficulty][4], crate::modcfg::get().enemy_health_pct);
        let a = &mut self.actors[i];
        a.speed = SPDPATROL;
        a.class = Class::Boss;
        a.hitpoints = hp;
        a.dir = SOUTH;
        a.flags |= FL_SHOOTABLE | FL_AMBUSH;
        self.stats.kill_total += 1;
    }

    pub fn spawn_dead_guard(&mut self, tx: usize, ty: usize) {
        let i = self.spawn_new_obj(tx, ty, st::GRDDIE4);
        self.actors[i].class = Class::Inert;
    }

    pub fn spawn_patrol(&mut self, which: Enemy, tx: usize, ty: usize, dir: i32) {
        let which = self.randomize(which, tx, ty, false);
        let (state, speed) = match which {
            Enemy::Guard => (st::GRDPATH1, SPDPATROL), Enemy::Officer => (st::OFCPATH1, SPDPATROL),
            Enemy::Ss => (st::SSPATH1, SPDPATROL), Enemy::Mutant => (st::MUTPATH1, SPDPATROL),
            Enemy::Dog => (st::DOGPATH1, SPDDOG),
        };
        let i = self.spawn_new_obj(tx, ty, state);
        self.stats.kill_total += 1;
        let hp = crate::modcfg::scale(STARTHP[self.difficulty][which as usize], crate::modcfg::get().enemy_health_pct);
        {
            let a = &mut self.actors[i];
            a.speed = speed;
            a.class = class_of(which);
            a.dir = (dir * 2) as u8;
            a.hitpoints = hp;
            a.distance = TILEGLOBAL;
            a.flags |= FL_SHOOTABLE;
            a.active = true;
        }
        self.actorat[tx][ty] = Blocker::None;
        let a = &mut self.actors[i];
        match dir { 0 => a.tilex += 1, 1 => a.tiley -= 1, 2 => a.tilex -= 1, _ => a.tiley += 1 }
        let (nx, ny) = (a.tilex as usize, a.tiley as usize);
        self.actorat[nx][ny] = Blocker::Actor(i);
    }

    /// Info-plane enemy spawning (ScanInfoPlane). `tile` is the info plane value.
    pub fn spawn_enemy_tile(&mut self, x: usize, y: usize, mut tile: i32) {
        let d = self.difficulty as i32;
        // difficulty tiers: base, +36 (medium), +72 (hard); mutants use 18 spacing
        let mut tier = |t: &mut i32, step: i32, base_lo: i32, base_hi: i32| -> bool {
            // returns false if tile should not spawn at this difficulty
            let mut level = 0;
            if *t >= base_lo + 2 * step && *t <= base_hi + 2 * step { level = 2; }
            else if *t >= base_lo + step && *t <= base_hi + step { level = 1; }
            if level > d { return false; }
            *t -= level * step;
            true
        };
        match tile {
            108..=111 | 144..=147 | 180..=183 => { if tier(&mut tile, 36, 108, 111) { self.spawn_stand(Enemy::Guard, x, y, tile - 108); } }
            112..=115 | 148..=151 | 184..=187 => { if tier(&mut tile, 36, 112, 115) { self.spawn_patrol(Enemy::Guard, x, y, tile - 112); } }
            124 => self.spawn_dead_guard(x, y),
            116..=119 | 152..=155 | 188..=191 => { if tier(&mut tile, 36, 116, 119) { self.spawn_stand(Enemy::Officer, x, y, tile - 116); } }
            120..=123 | 156..=159 | 192..=195 => { if tier(&mut tile, 36, 120, 123) { self.spawn_patrol(Enemy::Officer, x, y, tile - 120); } }
            126..=129 | 162..=165 | 198..=201 => { if tier(&mut tile, 36, 126, 129) { self.spawn_stand(Enemy::Ss, x, y, tile - 126); } }
            130..=133 | 166..=169 | 202..=205 => { if tier(&mut tile, 36, 130, 133) { self.spawn_patrol(Enemy::Ss, x, y, tile - 130); } }
            134..=137 | 170..=173 | 206..=209 => { if tier(&mut tile, 36, 134, 137) { self.spawn_stand(Enemy::Dog, x, y, tile - 134); } }
            138..=141 | 174..=177 | 210..=213 => { if tier(&mut tile, 36, 138, 141) { self.spawn_patrol(Enemy::Dog, x, y, tile - 138); } }
            270..=273 => { self.spawn_stand(Enemy::Guard, x, y, tile - 270); self.make_gefreiter(); }
            274..=277 => { self.spawn_patrol(Enemy::Guard, x, y, tile - 274); self.make_gefreiter(); }
            214 => self.spawn_boss(x, y),
            216..=219 | 234..=237 | 252..=255 => { if tier(&mut tile, 18, 216, 219) { self.spawn_stand(Enemy::Mutant, x, y, tile - 216); } }
            220..=223 | 238..=241 | 256..=259 => { if tier(&mut tile, 18, 220, 223) { self.spawn_patrol(Enemy::Mutant, x, y, tile - 220); } }
            _ => {} // other bosses and ghosts are not ported yet
        }
    }

    // ------------------------------------------------------------- state engine

    fn new_state(&mut self, i: usize, state: i32) {
        let a = &mut self.actors[i];
        a.state = state;
        if state >= 0 { a.ticcount = STATES[state as usize].tics; }
    }

    fn remove_obj(&mut self, i: usize) {
        self.actors[i].removed = true;
        let (tx, ty) = (self.actors[i].tilex as usize, self.actors[i].tiley as usize);
        if self.actorat[tx][ty] == Blocker::Actor(i) { self.actorat[tx][ty] = Blocker::None; }
    }

    fn run_think(&mut self, i: usize, f: F) {
        match f {
            F::None => {}
            F::T_Stand => { self.sight_player(i); }
            F::T_Path => self.t_path(i),
            F::T_Chase => self.t_chase(i),
            F::T_DogChase => self.t_dog_chase(i),
            F::T_Ghosts => self.t_ghosts(i),
            F::T_Shoot => self.t_shoot(i),
            F::T_Bite => self.t_bite(i),
            F::A_DeathScream => self.death_scream(i),
            _ => {} // not yet ported (boss-specific behaviours, projectiles, sounds)
        }
    }

    pub fn do_actor(&mut self, i: usize) {
        if self.actors[i].removed { return; }
        if !self.actors[i].active && !self.area_by_player(self.actors[i].area) { return; }
        let (tx, ty) = (self.actors[i].tilex as usize, self.actors[i].tiley as usize);
        let flags = self.actors[i].flags;
        if flags & FL_NONMARK == 0 && self.actorat[tx][ty] == Blocker::Actor(i) { self.actorat[tx][ty] = Blocker::None; }

        if self.actors[i].ticcount == 0 {
            let think = STATES[self.actors[i].state as usize].think;
            if think != F::None {
                self.run_think(i, think);
                if self.actors[i].state < 0 { self.remove_obj(i); return; }
            }
            self.mark_actor(i);
            return;
        }
        self.actors[i].ticcount -= self.tics;
        while self.actors[i].ticcount <= 0 {
            let action = STATES[self.actors[i].state as usize].action;
            if action != F::None {
                self.run_think(i, action);
                if self.actors[i].state < 0 { self.remove_obj(i); return; }
            }
            let next = STATES[self.actors[i].state as usize].next;
            self.actors[i].state = next;
            if next < 0 { self.remove_obj(i); return; }
            let t = STATES[next as usize].tics;
            if t == 0 { self.actors[i].ticcount = 0; break; }
            self.actors[i].ticcount += t;
        }
        let think = STATES[self.actors[i].state as usize].think;
        if think != F::None {
            self.run_think(i, think);
            if self.actors[i].state < 0 { self.remove_obj(i); return; }
        }
        self.mark_actor(i);
    }

    fn mark_actor(&mut self, i: usize) {
        let (tx, ty) = (self.actors[i].tilex as usize, self.actors[i].tiley as usize);
        if self.actors[i].flags & FL_NONMARK != 0 && self.actorat[tx][ty] != Blocker::None { return; }
        self.actorat[tx][ty] = Blocker::Actor(i);
    }

    pub fn run_actors(&mut self) {
        for i in 0..self.actors.len() { self.do_actor(i); }
    }

    // -------------------------------------------------------------- movement AI

    fn try_walk(&mut self, i: usize) -> bool {
        let (tx, ty, dir, class) = { let a = &self.actors[i]; (a.tilex, a.tiley, a.dir, a.class) };
        let mut doornum: i32 = -1;
        let dogish = class == Class::Dog;
        let (mut ntx, mut nty) = (tx, ty);
        let actors = &self.actors;
        let blk = |x: i32, y: i32| self.actorat[x as usize][y as usize];
        // returns false if blocked (diag rules)
        let check_diag = |x: i32, y: i32| -> bool {
            match blk(x, y) {
                Blocker::None => true,
                Blocker::Actor(k) => actors[k].flags & FL_SHOOTABLE == 0,
                _ => false,
            }
        };
        let mut check_side = |x: i32, y: i32| -> bool {
            match blk(x, y) {
                Blocker::None => true,
                Blocker::Door(d) => { doornum = d as i32; true }
                Blocker::Actor(k) => actors[k].flags & FL_SHOOTABLE == 0,
                _ => false,
            }
        };
        let ok = match dir {
            NORTH => { let r = if dogish { check_diag(tx, ty - 1) } else { check_side(tx, ty - 1) }; nty -= 1; r }
            EAST => { let r = if dogish { check_diag(tx + 1, ty) } else { check_side(tx + 1, ty) }; ntx += 1; r }
            SOUTH => { let r = if dogish { check_diag(tx, ty + 1) } else { check_side(tx, ty + 1) }; nty += 1; r }
            WEST => { let r = if dogish { check_diag(tx - 1, ty) } else { check_side(tx - 1, ty) }; ntx -= 1; r }
            NORTHEAST => { let r = check_diag(tx + 1, ty - 1) && check_diag(tx + 1, ty) && check_diag(tx, ty - 1); ntx += 1; nty -= 1; r }
            SOUTHEAST => { let r = check_diag(tx + 1, ty + 1) && check_diag(tx + 1, ty) && check_diag(tx, ty + 1); ntx += 1; nty += 1; r }
            SOUTHWEST => { let r = check_diag(tx - 1, ty + 1) && check_diag(tx - 1, ty) && check_diag(tx, ty + 1); ntx -= 1; nty += 1; r }
            NORTHWEST => { let r = check_diag(tx - 1, ty - 1) && check_diag(tx - 1, ty) && check_diag(tx, ty - 1); ntx -= 1; nty -= 1; r }
            _ => return false,
        };
        if !ok { return false; }
        if doornum != -1 {
            self.open_door(doornum as usize);
            self.actors[i].tilex = ntx;
            self.actors[i].tiley = nty;
            self.actors[i].distance = -doornum - 1;
            return true;
        }
        let area = self.map.planes[0][nty as usize * MAPSIZE + ntx as usize] as i32 - AREATILE as i32;
        let a = &mut self.actors[i];
        a.tilex = ntx;
        a.tiley = nty;
        a.area = area;
        a.distance = TILEGLOBAL;
        true
    }

    fn select_dodge_dir(&mut self, i: usize) {
        let turnaround;
        if self.actors[i].flags & FL_FIRSTATTACK != 0 {
            turnaround = NODIR;
            self.actors[i].flags &= !FL_FIRSTATTACK;
        } else {
            turnaround = OPPOSITE[self.actors[i].dir as usize];
        }
        let dx = self.player.tilex - self.actors[i].tilex;
        let dy = self.player.tiley - self.actors[i].tiley;
        let mut d = [NODIR; 5];
        if dx > 0 { d[1] = EAST; d[3] = WEST; } else { d[1] = WEST; d[3] = EAST; }
        if dy > 0 { d[2] = SOUTH; d[4] = NORTH; } else { d[2] = NORTH; d[4] = SOUTH; }
        if dx.abs() > dy.abs() { d.swap(1, 2); d.swap(3, 4); }
        if self.rnd() < 128 { d.swap(1, 2); d.swap(3, 4); }
        d[0] = diagonal(d[1], d[2]);
        for k in 0..5 {
            if d[k] == NODIR || d[k] == turnaround { continue; }
            self.actors[i].dir = d[k];
            if self.try_walk(i) { return; }
        }
        if turnaround != NODIR {
            self.actors[i].dir = turnaround;
            if self.try_walk(i) { return; }
        }
        self.actors[i].dir = NODIR;
    }

    fn select_chase_dir(&mut self, i: usize) {
        let olddir = self.actors[i].dir;
        let turnaround = OPPOSITE[olddir as usize];
        let dx = self.player.tilex - self.actors[i].tilex;
        let dy = self.player.tiley - self.actors[i].tiley;
        let mut d = [NODIR; 3];
        if dx > 0 { d[1] = EAST } else if dx < 0 { d[1] = WEST }
        if dy > 0 { d[2] = SOUTH } else if dy < 0 { d[2] = NORTH }
        if dy.abs() > dx.abs() { d.swap(1, 2); }
        if d[1] == turnaround { d[1] = NODIR; }
        if d[2] == turnaround { d[2] = NODIR; }
        if d[1] != NODIR { self.actors[i].dir = d[1]; if self.try_walk(i) { return; } }
        if d[2] != NODIR { self.actors[i].dir = d[2]; if self.try_walk(i) { return; } }
        if olddir != NODIR { self.actors[i].dir = olddir; if self.try_walk(i) { return; } }
        if self.rnd() > 128 {
            // original iterates enum values north(2)..west(4)
            for t in NORTH..=WEST {
                if t != turnaround { self.actors[i].dir = t; if self.try_walk(i) { return; } }
            }
        } else {
            for t in (NORTH..=WEST).rev() {
                if t != turnaround { self.actors[i].dir = t; if self.try_walk(i) { return; } }
            }
        }
        if turnaround != NODIR {
            self.actors[i].dir = turnaround;
            if self.try_walk(i) { return; }
        }
        self.actors[i].dir = NODIR;
    }

    fn move_obj(&mut self, i: usize, mv: i32) {
        let a = &mut self.actors[i];
        match a.dir {
            NORTH => a.y -= mv,
            NORTHEAST => { a.x += mv; a.y -= mv; }
            EAST => a.x += mv,
            SOUTHEAST => { a.x += mv; a.y += mv; }
            SOUTH => a.y += mv,
            SOUTHWEST => { a.x -= mv; a.y += mv; }
            WEST => a.x -= mv,
            NORTHWEST => { a.x -= mv; a.y -= mv; }
            _ => return,
        }
        if self.area_by_player(self.actors[i].area) {
            let a = &mut self.actors[i];
            let dx = a.x - self.player.x;
            let dy = a.y - self.player.y;
            if dx >= -MINACTORDIST && dx <= MINACTORDIST && dy >= -MINACTORDIST && dy <= MINACTORDIST {
                // back up: it is on top of the player
                match a.dir {
                    NORTH => a.y += mv,
                    NORTHEAST => { a.x -= mv; a.y += mv; }
                    EAST => a.x -= mv,
                    SOUTHEAST => { a.x -= mv; a.y -= mv; }
                    SOUTH => a.y -= mv,
                    SOUTHWEST => { a.x += mv; a.y -= mv; }
                    WEST => a.x += mv,
                    NORTHWEST => { a.x += mv; a.y += mv; }
                    _ => {}
                }
                return;
            }
        }
        self.actors[i].distance -= mv;
    }

    fn snap_to_tile(&mut self, i: usize) {
        let a = &mut self.actors[i];
        a.x = (a.tilex << TILESHIFT) + TILEGLOBAL / 2;
        a.y = (a.tiley << TILESHIFT) + TILEGLOBAL / 2;
    }

    /// Waits for the door in the way. Returns false if still blocked.
    fn wait_door(&mut self, i: usize) -> bool {
        let d = (-self.actors[i].distance - 1) as usize;
        self.open_door(d);
        if self.doors[d].action != DoorAction::Open { return false; }
        self.actors[i].distance = TILEGLOBAL;
        true
    }

    fn t_chase(&mut self, i: usize) {
        let mut dodge = false;
        if self.check_line(i) {
            let a = &self.actors[i];
            let dx = (a.tilex - self.player.tilex).abs();
            let dy = (a.tiley - self.player.tiley).abs();
            let dist = dx.max(dy);
            let chance = if dist == 0 || (dist == 1 && a.distance < 0x4000) { 300 } else { (self.tics << 4) / dist };
            if self.rnd() < chance {
                let s = match self.actors[i].class {
                    Class::Guard => st::GRDSHOOT1, Class::Officer => st::OFCSHOOT1, Class::Mutant => st::MUTSHOOT1,
                    Class::Ss => st::SSSHOOT1, Class::Boss => st::BOSSSHOOT1, _ => return,
                };
                self.new_state(i, s as i32);
                return;
            }
            dodge = true;
        }
        if self.actors[i].dir == NODIR {
            if dodge { self.select_dodge_dir(i) } else { self.select_chase_dir(i) }
            if self.actors[i].dir == NODIR { return; }
        }
        let mut mv = self.actors[i].speed * self.tics;
        while mv != 0 {
            if self.actors[i].distance < 0 && !self.wait_door(i) { return; }
            if mv < self.actors[i].distance { self.move_obj(i, mv); break; }
            self.snap_to_tile(i);
            mv -= self.actors[i].distance;
            if dodge { self.select_dodge_dir(i) } else { self.select_chase_dir(i) }
            if self.actors[i].dir == NODIR { return; }
        }
    }

    fn t_ghosts(&mut self, i: usize) {
        if self.actors[i].dir == NODIR {
            self.select_chase_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
        let mut mv = self.actors[i].speed * self.tics;
        while mv != 0 {
            if mv < self.actors[i].distance { self.move_obj(i, mv); break; }
            self.snap_to_tile(i);
            mv -= self.actors[i].distance;
            self.select_chase_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
    }

    fn t_dog_chase(&mut self, i: usize) {
        if self.actors[i].dir == NODIR {
            self.select_dodge_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
        let mut mv = self.actors[i].speed * self.tics;
        while mv != 0 {
            let a = &self.actors[i];
            let dx = (self.player.x - a.x).abs() - mv;
            if dx <= MINACTORDIST {
                let dy = (self.player.y - a.y).abs() - mv;
                if dy <= MINACTORDIST { self.new_state(i, st::DOGJUMP1 as i32); return; }
            }
            if mv < self.actors[i].distance { self.move_obj(i, mv); break; }
            self.snap_to_tile(i);
            mv -= self.actors[i].distance;
            self.select_dodge_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
    }

    fn select_path_dir(&mut self, i: usize) {
        let a = &self.actors[i];
        let spot = self.map.planes[1][a.tiley as usize * MAPSIZE + a.tilex as usize] as i32 - 90; // ICONARROWS
        if (0..8).contains(&spot) { self.actors[i].dir = spot as u8; }
        self.actors[i].distance = TILEGLOBAL;
        if !self.try_walk(i) { self.actors[i].dir = NODIR; }
    }

    fn t_path(&mut self, i: usize) {
        if self.sight_player(i) { return; }
        if self.actors[i].dir == NODIR {
            self.select_path_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
        let mut mv = self.actors[i].speed * self.tics;
        while mv != 0 {
            if self.actors[i].distance < 0 && !self.wait_door(i) { return; }
            if mv < self.actors[i].distance { self.move_obj(i, mv); break; }
            self.snap_to_tile(i);
            mv -= self.actors[i].distance;
            self.select_path_dir(i);
            if self.actors[i].dir == NODIR { return; }
        }
    }

    // ------------------------------------------------------------------ combat

    fn death_scream(&mut self, i: usize) {
        let (ax, ay, class) = (self.actors[i].x, self.actors[i].y, self.actors[i].class);
        if self.mapnum % 10 == 9 && self.rnd() == 0 {
            if matches!(class, Class::Mutant | Class::Guard | Class::Officer | Class::Ss | Class::Dog) {
                self.snd_at(snd::DEATHSCREAM6SND, ax, ay);
                return;
            }
        }
        match class {
            Class::Mutant => self.snd_at(snd::AHHHGSND, ax, ay),
            Class::Guard => {
                const S: [usize; 8] = [snd::DEATHSCREAM1SND, snd::DEATHSCREAM2SND, snd::DEATHSCREAM3SND, snd::DEATHSCREAM4SND,
                    snd::DEATHSCREAM5SND, snd::DEATHSCREAM7SND, snd::DEATHSCREAM8SND, snd::DEATHSCREAM9SND];
                let k = self.rnd() as usize % 8;
                self.snd_at(S[k], ax, ay);
            }
            Class::Officer => self.snd_at(snd::NEINSOVASSND, ax, ay),
            Class::Ss => self.snd_at(snd::LEBENSND, ax, ay),
            Class::Dog => self.snd_at(snd::DOGDEATHSND, ax, ay),
            Class::Boss => self.snd(snd::MUTTISND),
            _ => {}
        }
    }

    fn t_shoot(&mut self, i: usize) {
        if !self.area_by_player(self.actors[i].area) { return; }
        if !self.check_line(i) { return; }
        let a = &self.actors[i];
        let dx = (a.tilex - self.player.tilex).abs();
        let dy = (a.tiley - self.player.tiley).abs();
        let mut dist = dx.max(dy);
        if a.class == Class::Ss || a.class == Class::Boss { dist = dist * 2 / 3; }
        let visible = a.flags & FL_VISIBLE != 0;
        let hitchance = if self.thrustspeed >= RUNSPEED {
            if visible { 160 - dist * 16 } else { 160 - dist * 8 }
        } else if visible { 256 - dist * 16 } else { 256 - dist * 8 };
        let (ax, ay, class) = (a.x, a.y, a.class);
        self.flash(ax, ay, 0.7, 5.0, 6);
        let sid = match class { Class::Ss => snd::SSFIRESND, Class::Boss => snd::BOSSFIRESND, _ => snd::NAZIFIRESND };
        self.snd_at(sid, ax, ay);
        if self.rnd() < hitchance {
            let damage = if dist < 2 { self.rnd() >> 2 } else if dist < 4 { self.rnd() >> 3 } else { self.rnd() >> 4 };
            self.take_damage(damage);
        }
    }

    fn t_bite(&mut self, i: usize) {
        let (ax, ay) = (self.actors[i].x, self.actors[i].y);
        self.snd_at(snd::DOGATTACKSND, ax, ay);
        let a = &self.actors[i];
        let dx = (self.player.x - a.x).abs() - TILEGLOBAL;
        if dx <= MINACTORDIST {
            let dy = (self.player.y - a.y).abs() - TILEGLOBAL;
            if dy <= MINACTORDIST && self.rnd() < 180 {
                let d = self.rnd() >> 4;
                self.take_damage(d);
            }
        }
    }

    pub fn take_damage(&mut self, mut points: i32) {
        if self.dead { return; }
        if self.difficulty == 0 { points >>= 2; }
        points = crate::modcfg::scale(points, crate::modcfg::get().enemy_damage_pct);
        if !self.godmode { self.stats.health -= points; }
        self.damage_flash += points;
        if self.stats.health <= 0 {
            self.stats.health = 0;
            self.dead = true;
            self.snd(snd::PLAYERDEATHSND);
        }
    }

    fn give_points_kill(&mut self, n: i32) { self.give_points_pub(n); }

    fn kill_actor(&mut self, i: usize) {
        let (tx, ty) = ((self.actors[i].x >> TILESHIFT) as usize, (self.actors[i].y >> TILESHIFT) as usize);
        self.actors[i].tilex = tx as i32;
        self.actors[i].tiley = ty as i32;
        match self.actors[i].class {
            Class::Guard => { let pts = if self.actors[i].flags & FL_GEFREITER != 0 { 150 } else { 100 }; self.give_points_kill(pts); self.new_state(i, st::GRDDIE1 as i32); self.place_item(Bonus::Clip2, tx, ty); }
            Class::Officer => { self.give_points_kill(400); self.new_state(i, st::OFCDIE1 as i32); self.place_item(Bonus::Clip2, tx, ty); }
            Class::Mutant => { self.give_points_kill(700); self.new_state(i, st::MUTDIE1 as i32); self.place_item(Bonus::Clip2, tx, ty); }
            Class::Ss => {
                self.give_points_kill(500);
                self.new_state(i, st::SSDIE1 as i32);
                if self.stats.best_weapon < 2 { self.place_item(Bonus::MachineGun, tx, ty); } else { self.place_item(Bonus::Clip2, tx, ty); }
            }
            Class::Dog => { self.give_points_kill(200); self.new_state(i, st::DOGDIE1 as i32); }
            Class::Boss => { self.give_points_kill(5000); self.new_state(i, st::BOSSDIE1 as i32); self.place_item(Bonus::Key1, tx, ty); }
            _ => {}
        }
        self.stats.kill_count += 1;
        let a = &mut self.actors[i];
        a.flags &= !FL_SHOOTABLE;
        a.flags |= FL_NONMARK;
        if self.actorat[tx][ty] == Blocker::Actor(i) { self.actorat[tx][ty] = Blocker::None; }
    }

    fn damage_actor(&mut self, i: usize, mut damage: i32) {
        self.madenoise = true;
        if self.actors[i].flags & FL_ATTACKMODE == 0 { damage <<= 1; }
        self.actors[i].hitpoints -= damage;
        if self.actors[i].hitpoints <= 0 { self.kill_actor(i); return; }
        if self.actors[i].flags & FL_ATTACKMODE == 0 { self.first_sighting(i); }
        let odd = self.actors[i].hitpoints & 1 != 0;
        let s = match self.actors[i].class {
            Class::Guard => if odd { st::GRDPAIN } else { st::GRDPAIN1 },
            Class::Officer => if odd { st::OFCPAIN } else { st::OFCPAIN1 },
            Class::Mutant => if odd { st::MUTPAIN } else { st::MUTPAIN1 },
            Class::Ss => if odd { st::SSPAIN } else { st::SSPAIN1 },
            _ => return,
        };
        self.new_state(i, s as i32);
    }

    // ------------------------------------------------------------------- sight

    fn check_line(&self, i: usize) -> bool {
        let a = &self.actors[i];
        self.check_line_from(a.x, a.y)
    }

    pub fn check_line_from(&self, ax: i32, ay: i32) -> bool {
        let (x1, y1) = ((ax >> 8) as i64, (ay >> 8) as i64);
        let (xt1, yt1) = (x1 >> 8, y1 >> 8);
        let (x2, y2) = ((self.player.x >> 8) as i64, (self.player.y >> 8) as i64);
        let (mut xt2, mut yt2) = (self.player.tilex as i64, self.player.tiley as i64);
        let xdist = (xt2 - xt1).abs();
        if xdist > 0 {
            let (partial, xstep) = if xt2 > xt1 { (256 - (x1 & 0xff), 1) } else { (x1 & 0xff, -1) };
            let deltafrac = (x2 - x1).abs().max(1);
            let delta = y2 - y1;
            let ystep = ((delta << 8) / deltafrac).clamp(-0x7fff, 0x7fff);
            let mut yfrac = y1 + ((ystep * partial) >> 8);
            let mut x = xt1 + xstep;
            xt2 += xstep;
            loop {
                let y = yfrac >> 8;
                yfrac += ystep;
                if !(0..64).contains(&x) || !(0..64).contains(&y) { return false; }
                let value = self.tilemap[x as usize][y as usize];
                x += xstep;
                if value != 0 {
                    if value < 128 || value & 0xc0 == 0xc0 { return false; }
                    let door = (value & 0x7f) as usize;
                    let intercept = ((yfrac - ystep / 2) & 0xffff) as i32;
                    if intercept > self.doors[door].position { return false; }
                }
                if x == xt2 { break; }
            }
        }
        let ydist = (yt2 - yt1).abs();
        if ydist > 0 {
            let (partial, ystep) = if yt2 > yt1 { (256 - (y1 & 0xff), 1) } else { (y1 & 0xff, -1) };
            let deltafrac = (y2 - y1).abs().max(1);
            let delta = x2 - x1;
            let xstep = ((delta << 8) / deltafrac).clamp(-0x7fff, 0x7fff);
            let mut xfrac = x1 + ((xstep * partial) >> 8);
            let mut y = yt1 + ystep;
            yt2 += ystep;
            loop {
                let x = xfrac >> 8;
                xfrac += xstep;
                if !(0..64).contains(&x) || !(0..64).contains(&y) { return false; }
                let value = self.tilemap[x as usize][y as usize];
                y += ystep;
                if value != 0 {
                    if value < 128 || value & 0xc0 == 0xc0 { return false; }
                    let door = (value & 0x7f) as usize;
                    let intercept = ((xfrac - xstep / 2) & 0xffff) as i32;
                    if intercept > self.doors[door].position { return false; }
                }
                if y == yt2 { break; }
            }
        }
        true
    }

    fn check_sight(&self, i: usize) -> bool {
        let a = &self.actors[i];
        if !self.area_by_player(a.area) { return false; }
        const MINSIGHT: i32 = 0x18000;
        let dx = self.player.x - a.x;
        let dy = self.player.y - a.y;
        if dx > -MINSIGHT && dx < MINSIGHT && dy > -MINSIGHT && dy < MINSIGHT { return true; }
        match a.dir {
            NORTH if dy > 0 => return false,
            EAST if dx < 0 => return false,
            SOUTH if dy < 0 => return false,
            WEST if dx > 0 => return false,
            _ => {}
        }
        self.check_line(i)
    }

    fn first_sighting(&mut self, i: usize) {
        let (s, mul) = match self.actors[i].class {
            Class::Guard => (st::GRDCHASE1, 3),
            Class::Officer => (st::OFCCHASE1, 5),
            Class::Mutant => (st::MUTCHASE1, 3),
            Class::Ss => (st::SSCHASE1, 4),
            Class::Dog => (st::DOGCHASE1, 2),
            Class::Boss => (st::BOSSCHASE1, 0),
            _ => return,
        };
        let (ax, ay) = (self.actors[i].x, self.actors[i].y);
        match self.actors[i].class {
            Class::Guard => self.snd_at(snd::HALTSND, ax, ay),
            Class::Officer => self.snd_at(snd::SPIONSND, ax, ay),
            Class::Ss => self.snd_at(snd::SCHUTZADSND, ax, ay),
            Class::Dog => self.snd_at(snd::DOGBARKSND, ax, ay),
            Class::Boss => self.snd(snd::GUTENTAGSND),
            _ => {}
        }
        self.new_state(i, s as i32);
        if mul == 0 { self.actors[i].speed = SPDPATROL * 3; } else { self.actors[i].speed *= mul; }
        if self.actors[i].distance < 0 { self.actors[i].distance = 0; }
        self.actors[i].flags |= FL_ATTACKMODE | FL_FIRSTATTACK;
    }

    fn sight_player(&mut self, i: usize) -> bool {
        if self.actors[i].temp2 != 0 {
            self.actors[i].temp2 -= self.tics;
            if self.actors[i].temp2 > 0 { return false; }
            self.actors[i].temp2 = 0;
        } else {
            if !self.area_by_player(self.actors[i].area) { return false; }
            if self.actors[i].flags & FL_AMBUSH != 0 {
                if !self.check_sight(i) { return false; }
                self.actors[i].flags &= !FL_AMBUSH;
            } else if !self.madenoise && !self.check_sight(i) {
                return false;
            }
            let r = self.rnd();
            self.actors[i].temp2 = match self.actors[i].class {
                Class::Guard => 1 + r / 4,
                Class::Officer => 2,
                Class::Mutant | Class::Ss => 1 + r / 6,
                Class::Dog => 1 + r / 8,
                _ => 1,
            };
            return false;
        }
        self.first_sighting(i);
        true
    }

    // ------------------------------------------------------------------- areas

    pub fn area_by_player(&self, area: i32) -> bool {
        area >= 0 && (area as usize) < NUMAREAS && self.areabyplayer[area as usize]
    }

    pub fn connect_areas(&mut self) {
        self.areabyplayer = [false; NUMAREAS];
        let pa = self.player.area;
        if pa < 0 || pa as usize >= NUMAREAS { return; }
        self.areabyplayer[pa as usize] = true;
        let mut stack = vec![pa as usize];
        while let Some(a) = stack.pop() {
            for j in 0..NUMAREAS {
                if self.areaconnect[a][j] > 0 && !self.areabyplayer[j] {
                    self.areabyplayer[j] = true;
                    stack.push(j);
                }
            }
        }
    }

    // ------------------------------------------------------------ player weapon

    fn cmd_fire(&mut self) {
        self.fire_held = true;
        self.attack_frame = 0;
        self.attacking = true;
        self.attack_count = ATTACKINFO[self.stats.weapon as usize][0].0;
        self.weapon_frame = ATTACKINFO[self.stats.weapon as usize][0].2;
    }

    /// UpdateFace: random BJ face animation (consumes RNG like the original).
    fn update_face(&mut self) {
        self.time_count += self.tics;
        self.face_count += self.tics;
        if self.face_count > self.rnd() {
            self.face_frame = self.rnd() >> 6;
            if self.face_frame == 3 { self.face_frame = 1; }
            self.face_count = 0;
        }
    }

    pub fn player_weapon_tick(&mut self, attack_down: bool, weapon_keys: [bool; 4]) {
        self.player_weapon_tick_with_aim(attack_down, weapon_keys, false);
    }

    /// Uses the live view instead of the preceding rendered frame for touch assist/autofire.
    pub fn player_weapon_tick_with_aim(&mut self, attack_down: bool, weapon_keys: [bool; 4], live_aim: bool) {
        self.update_face();
        if !attack_down { self.fire_held = false; }
        if !self.attacking {
            if self.stats.ammo != 0 {
                for w in 0..=self.stats.best_weapon as usize {
                    if weapon_keys[w] { self.stats.weapon = w as u8; self.chosen_weapon = w as u8; break; }
                }
            }
            if attack_down && !self.fire_held { self.cmd_fire(); }
            return;
        }
        self.attack_count -= self.tics;
        while self.attack_count <= 0 {
            let w = self.stats.weapon as usize;
            let (tics, kind, _) = ATTACKINFO[w][self.attack_frame as usize];
            match kind {
                -1 => {
                    self.attacking = false;
                    if self.stats.ammo == 0 { self.stats.weapon = 0; }
                    else if self.stats.weapon != self.chosen_weapon { self.stats.weapon = self.chosen_weapon; }
                    self.attack_frame = 0;
                    self.weapon_frame = 0;
                    return;
                }
                4 | 1 => {
                    if kind == 4 {
                        if self.stats.ammo != 0 && attack_down && self.fire_held { self.attack_frame -= 2; }
                    }
                    if self.stats.ammo == 0 { self.attack_frame += 1; }
                    else { self.gun_attack(live_aim); self.stats.ammo -= 1; }
                }
                2 => self.knife_attack(live_aim),
                3 => { if self.stats.ammo != 0 && attack_down { self.attack_frame -= 2; } }
                _ => {}
            }
            self.attack_count += tics;
            self.attack_frame += 1;
            self.weapon_frame = ATTACKINFO[self.stats.weapon as usize][self.attack_frame as usize].2;
        }
    }

    /// A signed bearing relative to the live player angle (east=0, north=90).
    fn bearing_error(&self, x: i32, y: i32) -> (f64, f64) {
        let dx = (x-self.player.x) as f64;
        let dy = (self.player.y-y) as f64;
        let bearing = dy.atan2(dx).to_degrees();
        let error = (bearing-self.player.angle as f64+180.0).rem_euclid(360.0)-180.0;
        (error,dx.hypot(dy)/TILEGLOBAL as f64)
    }

    fn live_target(&self, cone: f64, range: f64) -> Option<(usize,f64,f64)> {
        let mut best: Option<(usize,f64,f64)> = None;
        for (i,a) in self.actors.iter().enumerate() {
            if a.removed || a.flags & FL_SHOOTABLE == 0 { continue; }
            let (error,dist)=self.bearing_error(a.x,a.y);
            if dist <= 0.0 || dist > range || error.abs() > cone || !self.check_line(i) { continue; }
            if best.is_none_or(|(_,_,d)| dist < d) { best=Some((i,error,dist)); }
        }
        best
    }

    /// Small correction per tic, with a narrow acquisition cone. No tracking
    /// behind the player, through walls, or across the entire screen.
    pub fn touch_aim_assist(&mut self) {
        let range=if self.stats.weapon==0 {1.5} else {12.0};
        let Some((_,error,_))=self.live_target(12.0,range) else {return;};
        let limit=(self.tics.max(0) as f64 * 0.65).min(5.0);
        let step=(error*0.35).clamp(-limit,limit).round() as i32;
        self.player.angle=(self.player.angle+step).rem_euclid(ANGLES as i32);
    }

    pub fn autofire_target(&self) -> bool {
        let range=if self.stats.weapon==0 {1.5} else {18.0};
        self.live_target(5.0,range).is_some()
    }

    fn closest_target(&self) -> Option<(usize, i32)> {
        let centerx = VIEW_W_C / 2 - 1;
        let shootdelta = VIEW_W_C / 10;
        let mut best: Option<(usize, i32)> = None;
        for (k, a) in self.actors.iter().enumerate() {
            if a.removed { continue; }
            if a.flags & FL_SHOOTABLE != 0 && a.flags & FL_VISIBLE != 0 && (a.viewx - centerx).abs() < shootdelta
                && best.map_or(true, |(_, d)| a.transx < d) {
                best = Some((k, a.transx));
            }
        }
        best
    }

    fn knife_attack(&mut self, live_aim: bool) {
        self.snd(snd::ATKKNIFESND);
        let target = if live_aim { self.live_target(7.0, 1.5).map(|(k,_,d)| (k,(d*TILEGLOBAL as f64) as i32)) } else { self.closest_target() };
        if let Some((k, dist)) = target {
            if dist <= 0x18000 { let d = self.rnd() >> 4; self.damage_actor(k, d); }
        }
    }

    fn gun_attack(&mut self, live_aim: bool) {
        let (px, py) = (self.player.x, self.player.y);
        self.flash(px, py, 0.8, 7.0, 6);
        self.snd(match self.stats.weapon { 1 => snd::ATKPISTOLSND, 2 => snd::ATKMACHINEGUNSND, _ => snd::ATKGATLINGSND });
        self.madenoise = true;
        let k = if live_aim {
            let Some((k,_,_)) = self.live_target(7.0, 90.0) else { return; }; k
        } else {
        let mut viewdist = i32::MAX;
        let mut closest: Option<usize> = None;
        let centerx = VIEW_W_C / 2 - 1;
        let shootdelta = VIEW_W_C / 10;
        loop {
            let old = closest;
            for (k, a) in self.actors.iter().enumerate() {
                if a.removed { continue; }
                if a.flags & FL_SHOOTABLE != 0 && a.flags & FL_VISIBLE != 0 && (a.viewx - centerx).abs() < shootdelta && a.transx < viewdist {
                    viewdist = a.transx;
                    closest = Some(k);
                }
            }
            if closest == old { return; }
            if self.check_line(closest.unwrap()) { break; }
        }
        closest.unwrap()
        };
        let a = &self.actors[k];
        let dx = (a.tilex - self.player.tilex).abs();
        let dy = (a.tiley - self.player.tiley).abs();
        let dist = dx.max(dy);
        let damage;
        if dist < 2 { damage = self.rnd() / 4; }
        else if dist < 4 { damage = self.rnd() / 6; }
        else {
            if self.rnd() / 12 < dist { return; }
            damage = self.rnd() / 6;
        }
        self.damage_actor(k, damage);
    }

    // ------------------------------------------------------------------- items

    pub fn place_item(&mut self, b: Bonus, tx: usize, ty: usize) {
        let shapenum = SPR_STAT_0 + crate::game::bonus_pic(b);
        let s = Static { shapenum, tilex: tx, tiley: ty, bonus: Some(b), removed: false };
        if let Some(slot) = self.statics.iter_mut().find(|s| s.removed) { *slot = s; } else { self.statics.push(s); }
    }
}

pub const VIEW_W_C: i32 = 320;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::*;
    use std::path::Path;

    #[test]
    fn touch_assist_and_autofire_respect_bearing_and_walls() {
        let mut p0=vec![1u16;64*64];
        let mut p1=vec![0u16;64*64];
        for y in 10..20 { for x in 10..20 { p0[y*64+x]=108; } }
        p1[14*64+12]=20;
        p1[14*64+16]=108;
        let map=MapData {name:"aim test".into(),width:64,height:64,planes:[p0,p1,vec![0;64*64]]};
        let mut lv=Level::new(map,0).unwrap();
        lv.stats.weapon=1;
        lv.player.angle=10;
        lv.tics=4;
        assert!(!lv.autofire_target());
        lv.touch_aim_assist();
        assert!(lv.player.angle<10 && lv.player.angle>0);
        lv.player.angle=0;
        assert!(lv.autofire_target());
        lv.tilemap[14][14]=1;
        assert!(!lv.autofire_target());
        lv.tilemap[14][14]=0;
        lv.player.angle=180;
        assert!(!lv.autofire_target());
        lv.touch_aim_assist();
        assert_eq!(lv.player.angle,180);
    }

    #[test]
    fn guard_fights_back_and_dies() {
        // game data is not part of the repository: set WOLF3D_DATA to run these tests
        let Some(dir) = crate::find_data_dir() else { return };
        let dir = dir.as_path();
        let maps = Maps::load(dir, "WL1").unwrap();
        let mut lv = Level::new(maps.load_map(0).unwrap(), 0).unwrap();
        lv.actors.clear();
        lv.actorat = lv.actorat.map(|c| c.map(|b| if let Blocker::Actor(_) = b { Blocker::None } else { b }));
        // find a free floor tile 3 tiles east of the player in the same row
        let (px, py) = (lv.player.tilex as usize, lv.player.tiley as usize);
        let spot = (1..8).map(|d| (px + d, py)).find(|&(x, y)| lv.actorat[x][y] == Blocker::None && lv.tilemap[x][y] == 0).unwrap_or((px, py + 3));
        lv.spawn_stand(Enemy::Guard, spot.0, spot.1, 0);
        lv.tics = 2;
        lv.connect_areas();
        let hp0 = lv.actors[0].hitpoints;
        lv.damage_actor(0, 1); // wake it up
        assert!(lv.actors[0].flags & FL_ATTACKMODE != 0);
        assert_eq!(lv.actors[0].hitpoints, hp0 - 2);
        let mut hurt = false;
        for _ in 0..600 {
            lv.run_actors();
            if lv.stats.health < 100 { hurt = true; break; }
        }
        assert!(hurt, "guard never hurt the player (state {})", lv.actors[0].state);
        // now kill it
        lv.damage_actor(0, 500);
        assert_eq!(lv.stats.kill_count, 1);
        assert_eq!(lv.stats.score, 100);
        assert!(lv.statics.iter().any(|s| s.bonus == Some(Bonus::Clip2)));
    }

    #[test]
    fn dog_dies_with_the_dog_death_sound() {
        let Some(dir) = crate::find_data_dir() else { return };
        let ext = crate::assets::detect_extension(&dir).unwrap();
        let maps = Maps::load(&dir, &ext).unwrap();
        let mut lv = Level::new(maps.load_map(0).unwrap(), 0).unwrap();
        let d = lv.actors.iter().position(|a| a.class == Class::Dog).expect("E1M1 has dogs");
        lv.damage_actor(d, 500);
        lv.sounds.clear();
        for _ in 0..60 { lv.tics = 1; lv.do_actor(d); }
        let ids: Vec<usize> = lv.sounds.iter().map(|e| e.id).collect();
        assert!(ids.contains(&snd::DOGDEATHSND), "dog death played {:?}", ids);
    }
}
