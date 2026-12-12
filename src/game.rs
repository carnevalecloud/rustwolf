//! Level state, player, doors and static objects (ports of WL_GAME/WL_ACT1/WL_AGENT subsets).
use crate::assets::MapData;
use crate::fixed::*;
use crate::grid::Grid;
use crate::sounds::snd;
use std::sync::atomic::{AtomicU32, Ordering};

/// Skill level chosen in the menu (0..3); read when a level is created.
pub static DIFFICULTY: AtomicU32 = AtomicU32::new(2);
static SERIAL: AtomicU32 = AtomicU32::new(1);

pub struct SoundEvent { pub id: usize, pub pos: Option<(i32, i32)>, pub if_idle: bool }

pub const MAPSIZE: usize = 64;
pub const AREATILE: u16 = 107;
pub const AMBUSHTILE: u16 = 106;
pub const OPENTICS: i32 = 300;
/// Sound areas in one original map (a stitched world has that many for every map in it).
pub const NUMAREAS: usize = 37;
/// Tilemap bits above the wall or door number.
pub const DOOR: u16 = 0x8000;
/// A wall beside a door, which shows the door frame texture.
pub const DOORSIDE: u16 = 0x4000;
/// A moving push wall has both.
pub const PUSHWALL: u16 = DOOR | DOORSIDE;
pub const TILENUM: u16 = !PUSHWALL;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DoorAction { Open, Closed, Opening, Closing }

#[derive(Clone)]
pub struct Door {
    pub tilex: usize,
    pub tiley: usize,
    pub vertical: bool,
    pub lock: u8,
    pub action: DoorAction,
    pub ticcount: i32,
    pub position: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Blocker { None, Wall, Door(usize), Static, Actor(usize) }

#[derive(Clone)]
pub struct Static {
    pub shapenum: usize,
    pub tilex: usize,
    pub tiley: usize,
    pub bonus: Option<Bonus>,
    pub removed: bool,
}

pub struct Stats {
    pub health: i32,
    pub ammo: i32,
    pub score: i32,
    pub lives: i32,
    pub keys: u8,
    pub weapon: u8,
    pub best_weapon: u8,
    pub treasure_count: i32,
    pub treasure_total: i32,
    pub secret_count: i32,
    pub kill_count: i32,
    pub kill_total: i32,
    pub secret_total: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit { Completed, Secret, Victory }

pub struct PushWall { pub state: i32, pub pos: i32, pub x: usize, pub y: usize, pub dir: u8 }

pub struct Player {
    pub area: i32,
    pub x: i32,
    pub y: i32,
    pub angle: i32,
    pub tilex: i32,
    pub tiley: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bonus { Alpo, Key1, Key2, Food, FirstAid, Clip, MachineGun, ChainGun, Cross, Chalice, Bible, Crown, FullHeal, Gibs, Clip2 }

/// (blocks movement, bonus kind) indexed by map tile - 23; sprite = SPR_STAT_0 + index
pub fn bonus_pic(b: Bonus) -> usize {
    use Bonus::*;
    match b {
        Alpo => 6, Key1 => 20, Key2 => 21, Food => 24, FirstAid => 25, Clip => 26, Clip2 => 26, MachineGun => 27,
        ChainGun => 28, Cross => 29, Chalice => 30, Bible => 31, Crown => 32, FullHeal => 33, Gibs => 34,
    }
}

fn statinfo(i: usize) -> (bool, Option<Bonus>) {
    use Bonus::*;
    match i {
        1 | 2 | 3 | 5 | 7 | 8 | 10 | 11 | 12 | 13 | 16 | 17 | 18 | 22 | 35 | 36 | 37 | 39 | 40 | 45 | 46 => (true, None),
        6 => (false, Some(Alpo)), 20 => (false, Some(Key1)), 21 => (false, Some(Key2)),
        24 => (false, Some(Food)), 25 => (false, Some(FirstAid)), 26 => (false, Some(Clip)),
        27 => (false, Some(MachineGun)), 28 => (false, Some(ChainGun)), 29 => (false, Some(Cross)),
        30 => (false, Some(Chalice)), 31 => (false, Some(Bible)), 32 => (false, Some(Crown)),
        33 => (false, Some(FullHeal)), 34 | 38 => (false, Some(Gibs)),
        _ => (false, None),
    }
}
pub const SPR_STAT_0: usize = 2;

/// True if the object-plane value is scenery that cannot be walked through.
pub fn blocks(object: u16) -> bool { (23..=70).contains(&object) && statinfo((object - 23) as usize).0 }

pub struct Level {
    pub map: MapData,
    /// Immutable source layout; setup and pushwalls mutate the live map.
    pub restart_map: MapData,
    pub tilemap: Grid<u16>,
    pub actorat: Grid<Blocker>,
    pub spotvis: Grid<bool>,
    pub doors: Vec<Door>,
    pub statics: Vec<Static>,
    pub player: Player,
    pub stats: Stats,
    pub sounds: Vec<SoundEvent>,
    /// Static brightness per tile (ambient + lamps), 64x64.
    pub lightmap: Vec<f32>,
    pub dyn_lights: Vec<crate::light::DynLight>,
    pub serial: u32,
    pub actors: Vec<crate::actors::Actor>,
    pub rndindex: usize,
    pub areaconnect: Grid<i32>,
    pub areabyplayer: Vec<bool>,
    pub madenoise: bool,
    pub thrustspeed: i32,
    pub difficulty: usize,
    pub godmode: bool,
    pub dead: bool,
    pub damage_flash: i32,
    pub bonus_flash: i32,
    pub attacking: bool,
    pub attack_frame: i32,
    pub attack_count: i32,
    pub weapon_frame: i32,
    pub fire_held: bool,
    pub chosen_weapon: u8,
    pub exit: Option<Exit>,
    pub time_count: i32,
    pub old_score: i32,
    pub face_frame: i32,
    pub face_count: i32,
    pub pwall: PushWall,
    pub tics: i32,
    pub use_held: bool,
    pub anglefrac: i32,
    pub mapnum: usize,
    /// The floor of the episode the player is on: `mapnum`, except in a world of several floors.
    pub floor: usize,
    /// Keys held for each floor (`stats.keys` is the current floor's).
    pub keyring: [u8; crate::world::FLOORS],
    /// Floors the player has been on, one bit each.
    pub visited: u16,
    /// Set on first reaching a floor: the game takes a checkpoint.
    pub reached_floor: bool,
    /// Cheats that are not saved with the game: walking through walls, and the whole map on screen.
    pub noclip: bool,
    pub cheat_map: bool,
    /// Something to tell the player, waiting to be put on screen.
    pub message: Option<&'static str>,
}

impl Level {
    pub fn new(map: MapData, mapnum: usize) -> Result<Self, String> {
        let (w, h) = (map.width, map.height);
        if w < MAPSIZE || h < MAPSIZE || map.planes[0].len() != w * h { return Err("Bad map size!".into()); }
        let areas = map.planes[0].iter().map(|&t| (t + 1).saturating_sub(AREATILE) as usize).max().unwrap_or(0).max(NUMAREAS);
        let mut lv = Level {
            tilemap: Grid::new(w, h, 0),
            actorat: Grid::new(w, h, Blocker::None),
            spotvis: Grid::new(w, h, false),
            doors: Vec::new(),
            statics: Vec::new(),
            player: Player { area: 0, x: 0, y: 0, angle: 0, tilex: 0, tiley: 0 },
            sounds: Vec::new(),
            lightmap: Vec::new(),
            dyn_lights: Vec::new(),
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
            actors: Vec::new(),
            rndindex: 0,
            areaconnect: Grid::new(areas, areas, 0),
            areabyplayer: vec![false; areas],
            madenoise: false,
            thrustspeed: 0,
            difficulty: DIFFICULTY.load(Ordering::Relaxed) as usize,
            godmode: false,
            dead: false,
            damage_flash: 0,
            bonus_flash: 0,
            attacking: false,
            attack_frame: 0,
            attack_count: 0,
            weapon_frame: 0,
            fire_held: false,
            chosen_weapon: 1,
            exit: None,
            time_count: 0,
            old_score: 0,
            face_frame: 0,
            face_count: 0,
            stats: Stats { health: 100, ammo: crate::modcfg::get().start_ammo, score: 0, lives: crate::modcfg::get().lives, keys: 0, weapon: 1, best_weapon: 1, treasure_count: 0, treasure_total: 0, secret_count: 0, kill_count: 0, kill_total: 0, secret_total: 0 },
            pwall: PushWall { state: 0, pos: 0, x: 0, y: 0, dir: 0 },
            tics: 1,
            use_held: false,
            anglefrac: 0,
            mapnum,
            floor: mapnum,
            keyring: [0; crate::world::FLOORS],
            visited: 0,
            reached_floor: false,
            noclip: false,
            cheat_map: false,
            message: None,
            restart_map: map.clone(),
            map,
        };
        lv.setup();
        if !lv.map.floors.is_empty() {
            lv.floor = lv.map.floors[lv.idx(lv.player.tilex as usize, lv.player.tiley as usize)] as usize;
            lv.visited = 1 << lv.floor;
        }
        lv.rebuild_lightmap();
        Ok(lv)
    }

    pub fn rebuild_lightmap(&mut self) {
        self.lightmap = crate::light::build_lightmap(&self.tilemap, &self.statics, SPR_STAT_0);
        // daylight
        for i in 0..self.restart_map.zones.len() {
            if crate::world::zone::open_sky(self.restart_map.zones[i]) && !self.lightmap[i].is_nan() { self.lightmap[i] = 1.0; }
        }
    }

    /// What tile (x, y) has for floor and ceiling (`world::zone`).
    pub fn zone(&self, x: usize, y: usize) -> u8 {
        if x >= self.width() || y >= self.height() { return 0; }
        self.restart_map.zones.get(self.idx(x, y)).copied().unwrap_or(0)
    }

    /// Stands the player in the middle of a tile.
    pub fn place(&mut self, x: usize, y: usize, angle: i32) {
        let p = &mut self.player;
        p.x = ((x as i32) << TILESHIFT) + TILEGLOBAL / 2;
        p.y = ((y as i32) << TILESHIFT) + TILEGLOBAL / 2;
        p.angle = angle;
        p.tilex = x as i32;
        p.tiley = y as i32;
        self.entered_tile();
    }

    /// The switch of a lift in a world of several floors: down into the route that leads on from it.
    fn ride_lift(&mut self, x: usize, y: usize) -> bool {
        use crate::world::{LIFT_ARRIVAL, LIFT_SWITCH};
        if self.map.floors.is_empty() { return false; }
        let mark = self.restart_map.planes[2][self.idx(x, y)];
        if mark < LIFT_SWITCH { return false; }
        let Some(to) = self.restart_map.planes[2].iter().position(|&m| m == mark - LIFT_SWITCH + LIFT_ARRIVAL) else { return false };
        let (tx, ty) = (to % self.width(), to / self.width());
        // face away from the door the route starts with
        let door = |x: usize, y: usize| self.tilemap[x][y] & DOOR != 0;
        let angle = if door(tx - 1, ty) { 0 } else if door(tx, ty + 1) { 90 } else if door(tx + 1, ty) { 180 } else { 270 };
        self.place(tx, ty, angle);
        self.snd(snd::LEVELDONESND);
        self.message = Some("The lift takes you to the way out");
        true
    }

    /// Brings everything that depends on where the player stands up to date.
    pub fn entered_tile(&mut self) {
        self.change_floor();
        self.player.area = self.player_area() as i32 - AREATILE as i32;
        self.connect_areas();
    }

    /// Moves keys, music and the floor number along as the player walks from one floor to the next.
    fn change_floor(&mut self) {
        if self.map.floors.is_empty() { return; }
        let floor = self.map.floors[self.idx(self.player.tilex as usize, self.player.tiley as usize)] as usize;
        if floor == self.floor { return; }
        self.keyring[self.floor] = self.stats.keys;
        self.stats.keys = self.keyring[floor];
        self.floor = floor;
        if self.visited & (1 << floor) == 0 {
            self.visited |= 1 << floor;
            self.reached_floor = true;
        }
    }

    /// Adds a short-lived dynamic light (position in 16.16 world units).
    pub fn flash(&mut self, x: i32, y: i32, power: f32, radius: f32, life: i32) {
        let f = |v: i32| v as f32 / TILEGLOBAL as f32;
        self.dyn_lights.push(crate::light::DynLight { x: f(x), y: f(y), power, radius, life, total: life });
        if self.dyn_lights.len() > 16 { self.dyn_lights.remove(0); }
    }

    pub fn update_lights(&mut self, tics: i32) {
        for l in self.dyn_lights.iter_mut() { l.life -= tics; }
        self.dyn_lights.retain(|l| l.life > 0);
    }

    pub fn snd(&mut self, id: usize) { self.sounds.push(SoundEvent { id, pos: None, if_idle: false }); }
    pub fn snd_at(&mut self, id: usize, gx: i32, gy: i32) { self.sounds.push(SoundEvent { id, pos: Some((gx, gy)), if_idle: false }); }
    pub fn snd_tile(&mut self, id: usize, tx: usize, ty: usize) { self.snd_at(id, ((tx as i32) << TILESHIFT) + 0x8000, ((ty as i32) << TILESHIFT) + 0x8000); }

    /// SetSoundLoc: stereo attenuation (0 = loud .. 15) for a global position.
    pub fn sound_loc(&self, t: &Tables, gx: i32, gy: i32) -> (i32, i32) {
        let ang = self.player.angle as usize;
        let (vs, vc) = (t.sin(ang), t.cos(ang));
        let viewx = self.player.x - fixed_by_frac(FOCALLENGTH, vc);
        let viewy = self.player.y + fixed_by_frac(FOCALLENGTH, vs);
        let (gx, gy) = (gx - viewx, gy - viewy);
        let x = (fixed_by_frac(gx, vc) - fixed_by_frac(gy, vs)) >> TILESHIFT;
        let mut y = (fixed_by_frac(gy, vc) + fixed_by_frac(gx, vs)) >> TILESHIFT;
        const MAXT: i32 = 15;
        if y >= MAXT { y = MAXT - 1; } else if y <= -MAXT { y = -MAXT; }
        let x = x.abs().min(MAXT - 1);
        let i = (x * 30 + y + MAXT) as usize;
        (crate::sounds::LEFTTABLE[i] as i32, crate::sounds::RIGHTTABLE[i] as i32)
    }

    pub fn width(&self) -> usize { self.tilemap.width() }
    pub fn height(&self) -> usize { self.tilemap.height() }
    /// Position of tile (x, y) in a map plane or other row-by-row array.
    pub fn idx(&self, x: usize, y: usize) -> usize { y * self.width() + x }

    fn at(&self, plane: usize, x: usize, y: usize) -> u16 { self.map.planes[plane][self.idx(x, y)] }

    fn setup(&mut self) {
        for y in 0..self.height() {
            for x in 0..self.width() {
                let t = self.at(0, x, y);
                if t < AREATILE {
                    self.tilemap[x][y] = t;
                    self.actorat[x][y] = Blocker::Wall;
                }
            }
        }
        // doors
        for y in 0..self.height() {
            for x in 0..self.width() {
                let t = self.at(0, x, y);
                if (90..=101).contains(&t) {
                    let vertical = t % 2 == 0;
                    let lock = ((t - 90) / 2) as u8;
                    self.spawn_door(x, y, vertical, lock);
                }
            }
        }
        // player first (areas are needed by everything else)
        for y in 0..self.height() {
            for x in 0..self.width() {
                let tile = self.at(1, x, y);
                if (19..=22).contains(&tile) { self.spawn_player(x, y, (tile - 19) as i32); }
            }
        }
        // info plane
        for y in 0..self.height() {
            for x in 0..self.width() {
                let tile = self.at(1, x, y);
                match tile {
                    23..=70 => self.spawn_static(x, y, (tile - 23) as usize),
                    98 => self.stats.secret_total += 1,
                    108..=259 => self.spawn_enemy_tile(x, y, tile as i32),
                    _ => {}
                }
            }
        }
        self.connect_areas();
        // ambush markers
        for y in 0..self.height() {
            for x in 0..self.width() {
                if self.at(0, x, y) == AMBUSHTILE {
                    self.tilemap[x][y] = 0;
                    if self.actorat[x][y] == Blocker::Wall { self.actorat[x][y] = Blocker::None; }
                    let mut tile = AMBUSHTILE;
                    let idx = self.idx(x, y);
                    let w = self.width() as isize;
                    for off in [1, -w, w, -1] {
                        let i = idx as isize + off;
                        if i >= 0 && (i as usize) < self.map.planes[0].len() && self.map.planes[0][i as usize] >= AREATILE {
                            tile = self.map.planes[0][i as usize];
                        }
                    }
                    self.map.planes[0][idx] = tile;
                }
            }
        }
    }

    fn spawn_door(&mut self, x: usize, y: usize, vertical: bool, lock: u8) {
        let n = self.doors.len();
        self.doors.push(Door { tilex: x, tiley: y, vertical, lock, action: DoorAction::Closed, ticcount: 0, position: 0 });
        self.actorat[x][y] = Blocker::Door(n);
        self.tilemap[x][y] = n as u16 | DOOR;
        let idx = self.idx(x, y);
        if vertical {
            self.map.planes[0][idx] = self.map.planes[0][idx - 1];
            self.tilemap[x][y - 1] |= DOORSIDE;
            self.tilemap[x][y + 1] |= DOORSIDE;
        } else {
            self.map.planes[0][idx] = self.map.planes[0][idx - self.width()];
            self.tilemap[x - 1][y] |= DOORSIDE;
            self.tilemap[x + 1][y] |= DOORSIDE;
        }
    }

    fn spawn_static(&mut self, x: usize, y: usize, ty: usize) {
        let (block, bonus) = statinfo(ty);
        let pic = ty;
        if block { self.actorat[x][y] = Blocker::Static; }
        if matches!(bonus, Some(Bonus::Cross | Bonus::Chalice | Bonus::Bible | Bonus::Crown | Bonus::FullHeal)) { self.stats.treasure_total += 1; }
        self.statics.push(Static { shapenum: SPR_STAT_0 + pic, tilex: x, tiley: y, bonus, removed: false });
    }

    fn spawn_player(&mut self, x: usize, y: usize, dir: i32) {
        let p = &mut self.player;
        p.tilex = x as i32;
        p.tiley = y as i32;
        p.x = ((x as i32) << TILESHIFT) + TILEGLOBAL / 2;
        p.y = ((y as i32) << TILESHIFT) + TILEGLOBAL / 2;
        p.angle = (1 - dir) * 90;
        if p.angle < 0 { p.angle += ANGLES as i32; }
        let idx = self.idx(x, y);
        self.player.area = self.map.planes[0][idx] as i32 - AREATILE as i32;
    }

    // ---------------------------------------------------------------- movement

    fn try_move(&self, x: i32, y: i32) -> bool {
        let xl = (x - MINDIST) >> TILESHIFT;
        let yl = (y - MINDIST) >> TILESHIFT;
        let xh = (x + MINDIST) >> TILESHIFT;
        let yh = (y + MINDIST) >> TILESHIFT;
        // walking through walls stops only short of the edge of the map
        if self.noclip { return xl >= 1 && yl >= 1 && xh < self.width() as i32 - 1 && yh < self.height() as i32 - 1; }
        // solid walls, doors and blocking statics
        for ty in yl..=yh {
            for tx in xl..=xh {
                if tx < 0 || ty < 0 || tx >= self.width() as i32 || ty >= self.height() as i32 { return false; }
                match self.actorat[tx as usize][ty as usize] {
                    Blocker::None | Blocker::Actor(_) => {}
                    _ => return false,
                }
            }
        }
        // live actors in the surrounding tiles
        let (xl, yl) = ((xl - 1).max(0), (yl - 1).max(0));
        let (xh, yh) = ((xh + 1).min(self.width() as i32 - 1), (yh + 1).min(self.height() as i32 - 1));
        for ty in yl..=yh {
            for tx in xl..=xh {
                if let Blocker::Actor(k) = self.actorat[tx as usize][ty as usize] {
                    let a = &self.actors[k];
                    if a.flags & crate::actors::FL_SHOOTABLE == 0 { continue; }
                    let m = crate::actors::MINACTORDIST;
                    if (x - a.x).abs() > m || (y - a.y).abs() > m { continue; }
                    return false;
                }
            }
        }
        true
    }

    fn clip_move(&mut self, xmove: i32, ymove: i32) {
        let (bx, by) = (self.player.x, self.player.y);
        if self.try_move(bx + xmove, by + ymove) { self.player.x = bx + xmove; self.player.y = by + ymove; return; }
        self.sounds.push(SoundEvent { id: snd::HITWALLSND, pos: None, if_idle: true });
        if self.try_move(bx + xmove, by) { self.player.x = bx + xmove; return; }
        if self.try_move(bx, by + ymove) { self.player.y = by + ymove; }
    }

    fn thrust(&mut self, t: &Tables, angle: i32, mut speed: i32) {
        self.thrustspeed += speed;
        if speed >= MINDIST * 2 { speed = MINDIST * 2 - 1; }
        let a = angle as usize;
        let xmove = fixed_by_frac(speed, t.cos(a));
        let ymove = -fixed_by_frac(speed, t.sin(a));
        self.clip_move(xmove, ymove);
        self.player.tilex = self.player.x >> TILESHIFT;
        self.player.tiley = self.player.y >> TILESHIFT;
        self.entered_tile();
        if self.at(1, self.player.tilex.clamp(0, self.width() as i32 - 1) as usize, self.player.tiley.clamp(0, self.height() as i32 - 1) as usize) == 99 { self.exit = Some(Exit::Victory); }
    }

    /// ControlMovement: controlx/controly in the same units as the original (BASEMOVE*tics).
    /// `turn`: turning amount (+ right), `side`: strafing amount (+ right), `controly`: forward (-) / back (+).
    pub fn control_movement(&mut self, t: &Tables, turn: i32, side: i32, controly: i32) {
        const MOVESCALE: i32 = 150;
        const BACKMOVESCALE: i32 = 100;
        const ANGLESCALE: i32 = 20;
        self.thrustspeed = 0;
        let n = ANGLES as i32;
        let ang = self.player.angle;
        if turn != 0 || self.anglefrac != 0 {
            self.anglefrac += turn;
            let units = self.anglefrac / ANGLESCALE;
            self.anglefrac -= units * ANGLESCALE;
            self.player.angle = (ang - units).rem_euclid(n);
        }
        let ang = self.player.angle;
        if side > 0 {
            self.thrust(t, (ang - n / 4).rem_euclid(n), side * MOVESCALE);
        } else if side < 0 {
            self.thrust(t, (ang + n / 4).rem_euclid(n), -side * MOVESCALE);
        }
        if controly < 0 {
            self.thrust(t, ang, -controly * MOVESCALE);
        } else if controly > 0 {
            self.thrust(t, (ang + n / 2).rem_euclid(n), controly * BACKMOVESCALE);
        }
    }

    // ------------------------------------------------------------------- doors

    pub fn cmd_use(&mut self, pressed: bool) {
        if !pressed { self.use_held = false; return; }
        let n = ANGLES as i32;
        let p = &self.player;
        let (cx, cy) = if p.angle < n / 8 || p.angle > 7 * n / 8 { (p.tilex + 1, p.tiley) }
            else if p.angle < 3 * n / 8 { (p.tilex, p.tiley - 1) }
            else if p.angle < 5 * n / 8 { (p.tilex - 1, p.tiley) }
            else { (p.tilex, p.tiley + 1) };
        if cx < 0 || cy < 0 || cx >= self.width() as i32 || cy >= self.height() as i32 { return; }
        let dir: u8 = if p.angle < n / 8 || p.angle > 7 * n / 8 { 1 } else if p.angle < 3 * n / 8 { 0 } else if p.angle < 5 * n / 8 { 3 } else { 2 };
        let t = self.tilemap[cx as usize][cy as usize];
        if self.at(1, cx as usize, cy as usize) == 98 {
            self.push_wall(cx as usize, cy as usize, dir);
            return;
        }
        let elevator_ok = dir == 1 || dir == 3;
        if !self.use_held && t == 21 && elevator_ok {
            self.use_held = true;
            if self.ride_lift(cx as usize, cy as usize) { return; }
            self.tilemap[cx as usize][cy as usize] += 1; // flip the switch
            let here = self.at(0, self.player.tilex as usize, self.player.tiley as usize);
            self.exit = Some(if here == 107 { Exit::Secret } else { Exit::Completed });
            self.snd(snd::LEVELDONESND);
            return;
        }
        if !self.use_held && t & DOOR != 0 && t & PUSHWALL != PUSHWALL && ((t & TILENUM) as usize) < self.doors.len() {
            self.use_held = true;
            self.operate_door((t & TILENUM) as usize);
        } else if !self.use_held {
            self.use_held = true;
            self.snd(snd::DONOTHINGSND);
        }
    }

    fn push_wall(&mut self, x: usize, y: usize, dir: u8) {
        if self.pwall.state != 0 { return; }
        let old = self.tilemap[x][y];
        if old == 0 { return; }
        let (nx, ny) = match dir { 0 => (x, y - 1), 1 => (x + 1, y), 2 => (x, y + 1), _ => (x - 1, y) };
        if self.actorat[nx][ny] != Blocker::None { self.snd(snd::NOWAYSND); return; }
        self.actorat[nx][ny] = Blocker::Wall;
        self.tilemap[nx][ny] = old;
        self.stats.secret_count += 1;
        self.pwall = PushWall { state: 1, pos: 0, x, y, dir };
        self.tilemap[x][y] |= PUSHWALL;
        let i = self.idx(x, y);
        self.map.planes[1][i] = 0;
        self.snd(snd::PUSHWALLSND);
    }

    pub fn move_pwalls(&mut self) {
        if self.pwall.state == 0 { return; }
        let oldblock = self.pwall.state / 128;
        self.pwall.state += self.tics;
        if self.pwall.state / 128 != oldblock {
            let (px, py) = (self.pwall.x, self.pwall.y);
            let oldtile = self.tilemap[px][py] & TILENUM;
            self.tilemap[px][py] = 0;
            self.actorat[px][py] = Blocker::None;
            let area = self.player_area();
            let i = self.idx(px, py);
            self.map.planes[0][i] = area;
            if self.pwall.state > 256 { self.pwall.state = 0; return; }
            let (mut x, mut y) = (px, py);
            let (ax, ay) = match self.pwall.dir {
                0 => { y -= 1; (x, y - 1) }
                1 => { x += 1; (x + 1, y) }
                2 => { y += 1; (x, y + 1) }
                _ => { x -= 1; (x - 1, y) }
            };
            self.pwall.x = x;
            self.pwall.y = y;
            if self.actorat[ax][ay] != Blocker::None { self.pwall.state = 0; return; }
            self.actorat[ax][ay] = Blocker::Wall;
            self.tilemap[ax][ay] = oldtile;
            self.tilemap[x][y] = oldtile | PUSHWALL;
        }
        self.pwall.pos = (self.pwall.state / 2) & 63;
    }

    fn player_area(&self) -> u16 {
        let (x, y) = (self.player.tilex.clamp(0, self.width() as i32 - 1) as usize, self.player.tiley.clamp(0, self.height() as i32 - 1) as usize);
        self.at(0, x, y)
    }

    // ------------------------------------------------------------------- items

    fn heal(&mut self, n: i32) { self.stats.health = (self.stats.health + crate::modcfg::scale(n, crate::modcfg::get().health_pickup_pct)).min(100); }
    fn add_life(&mut self) { self.stats.lives = (self.stats.lives + 1).min(crate::modcfg::get().max_lives); }
    pub fn give_points_pub(&mut self, n: i32) { self.give_points(n); }
    fn give_points(&mut self, n: i32) {
        let old = self.stats.score;
        self.stats.score += n;
        if old / 40000 != self.stats.score / 40000 { self.add_life(); self.stats.health = 100; }
    }
    fn give_ammo(&mut self, n: i32) { self.stats.ammo = (self.stats.ammo + crate::modcfg::scale(n, crate::modcfg::get().ammo_pickup_pct)).min(99); }
    fn give_weapon(&mut self, w: u8) {
        self.give_ammo(6);
        if self.stats.best_weapon < w { self.stats.best_weapon = w; self.stats.weapon = w; }
    }

    /// Port of GetBonus; returns true if the item was taken.
    pub fn get_bonus(&mut self, i: usize) -> bool {
        use Bonus::*;
        if self.dead || self.stats.health <= 0 { return false; }
        let Some(b) = self.statics[i].bonus else { return false };
        let s = &self.stats;
        match b {
            FirstAid => { if s.health == 100 { return false; } self.snd(snd::HEALTH2SND); self.heal(25); }
            Key1 => { self.snd(snd::GETKEYSND); self.stats.keys |= 1 }
            Key2 => { self.snd(snd::GETKEYSND); self.stats.keys |= 2 }
            Cross => { self.snd(snd::BONUS1SND); self.give_points(100); self.stats.treasure_count += 1; }
            Chalice => { self.snd(snd::BONUS2SND); self.give_points(500); self.stats.treasure_count += 1; }
            Bible => { self.snd(snd::BONUS3SND); self.give_points(1000); self.stats.treasure_count += 1; }
            Crown => { self.snd(snd::BONUS4SND); self.give_points(5000); self.stats.treasure_count += 1; }
            Clip => { if s.ammo == 99 { return false; } self.snd(snd::GETAMMOSND); self.give_ammo(8); }
            Clip2 => { if s.ammo == 99 { return false; } self.snd(snd::GETAMMOSND); self.give_ammo(4); }
            MachineGun => { self.snd(snd::GETMACHINESND); self.give_weapon(2) }
            ChainGun => { self.snd(snd::GETGATLINGSND); self.give_weapon(3) }
            FullHeal => { self.snd(snd::BONUS1UPSND); self.heal(99); self.give_ammo(25); self.add_life(); self.stats.treasure_count += 1; }
            Food => { if s.health == 100 { return false; } self.snd(snd::HEALTH1SND); self.heal(10); }
            Alpo => { if s.health == 100 { return false; } self.snd(snd::HEALTH1SND); self.heal(4); }
            Gibs => { if s.health > 10 { return false; } self.snd(snd::SLURPIESND); self.heal(1); }
        }
        self.statics[i].removed = true;
        self.bonus_flash = 18;
        true
    }

    fn operate_door(&mut self, d: usize) {
        let lock = self.doors[d].lock;
        if (1..=4).contains(&lock) && self.stats.keys & (1 << (lock - 1)) == 0 { self.snd(snd::NOWAYSND); return; }
        match self.doors[d].action {
            DoorAction::Closed | DoorAction::Closing => self.open_door(d),
            DoorAction::Open | DoorAction::Opening => self.close_door(d),
        }
    }

    pub fn open_door(&mut self, d: usize) {
        if self.doors[d].action == DoorAction::Open { self.doors[d].ticcount = 0; }
        else { self.doors[d].action = DoorAction::Opening; }
    }

    pub fn close_door(&mut self, d: usize) {
        let (tx, ty, vertical) = (self.doors[d].tilex, self.doors[d].tiley, self.doors[d].vertical);
        if self.actorat[tx][ty] != Blocker::None { return; }
        let p = &self.player;
        if p.tilex == tx as i32 && p.tiley == ty as i32 { return; }
        if vertical {
            if p.tiley == ty as i32 {
                if (p.x + MINDIST) >> TILESHIFT == tx as i32 { return; }
                if (p.x - MINDIST) >> TILESHIFT == tx as i32 { return; }
            }
        } else if p.tilex == tx as i32 {
            if (p.y + MINDIST) >> TILESHIFT == ty as i32 { return; }
            if (p.y - MINDIST) >> TILESHIFT == ty as i32 { return; }
        }
        self.door_sound(d, snd::CLOSEDOORSND);
        self.doors[d].action = DoorAction::Closing;
        self.actorat[tx][ty] = Blocker::Door(d);
    }

    fn door_sound(&mut self, d: usize, id: usize) {
        let (tx, ty) = (self.doors[d].tilex, self.doors[d].tiley);
        let area = self.map.planes[0][self.idx(tx, ty)] as i32 - AREATILE as i32;
        if self.area_by_player(area) { self.snd_tile(id, tx, ty); }
    }

    fn door_areas(&mut self, d: usize, delta: i32) {
        let door = &self.doors[d];
        let idx = self.idx(door.tilex, door.tiley);
        let (a1, a2) = if door.vertical {
            (self.map.planes[0][idx + 1], self.map.planes[0][idx - 1])
        } else {
            (self.map.planes[0][idx - self.width()], self.map.planes[0][idx + self.width()])
        };
        let (a1, a2) = (a1 as i32 - AREATILE as i32, a2 as i32 - AREATILE as i32);
        if a1 >= 0 && a2 >= 0 && (a1 as usize) < self.areabyplayer.len() && (a2 as usize) < self.areabyplayer.len() {
            self.areaconnect[a1 as usize][a2 as usize] += delta;
            self.areaconnect[a2 as usize][a1 as usize] += delta;
        }
        self.connect_areas();
    }

    /// Start a new level keeping the player's inventory (the original keeps gamestate across levels).
    pub fn carry_over(&mut self, old: &Level) {
        let (s, o) = (&mut self.stats, &old.stats);
        s.health = o.health; s.ammo = o.ammo; s.score = o.score; s.lives = o.lives;
        s.weapon = o.weapon; s.best_weapon = o.best_weapon;
        s.keys = 0;
        self.chosen_weapon = old.chosen_weapon;
        self.old_score = o.score;
    }

    pub fn move_doors(&mut self) {
        let tics = self.tics;
        for d in 0..self.doors.len() {
            match self.doors[d].action {
                DoorAction::Open => {
                    self.doors[d].ticcount += tics;
                    if self.doors[d].ticcount >= OPENTICS { self.close_door(d); }
                }
                DoorAction::Opening => {
                    if self.doors[d].position == 0 { self.door_areas(d, 1); self.door_sound(d, snd::OPENDOORSND); }
                    let door = &mut self.doors[d];
                    door.position += tics << 10;
                    if door.position >= 0xffff {
                        door.position = 0xffff;
                        door.ticcount = 0;
                        door.action = DoorAction::Open;
                        let (tx, ty) = (door.tilex, door.tiley);
                        self.actorat[tx][ty] = Blocker::None;
                    }
                }
                DoorAction::Closing => {
                    let (tx, ty) = (self.doors[d].tilex, self.doors[d].tiley);
                    if self.actorat[tx][ty] != Blocker::Door(d)
                        || (self.player.tilex == tx as i32 && self.player.tiley == ty as i32) {
                        self.open_door(d);
                        continue;
                    }
                    let door = &mut self.doors[d];
                    door.position -= tics << 10;
                    if door.position <= 0 {
                        door.position = 0;
                        door.action = DoorAction::Closed;
                        self.door_areas(d, -1);
                    }
                }
                DoorAction::Closed => {}
            }
        }
    }

    pub fn ceiling_color(&self) -> u8 {
        const CEIL: [u8; 60] = [
            0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0xbf,
            0x4e, 0x4e, 0x4e, 0x1d, 0x8d, 0x4e, 0x1d, 0x2d, 0x1d, 0x8d,
            0x1d, 0x1d, 0x1d, 0x1d, 0x1d, 0x2d, 0xdd, 0x1d, 0x1d, 0x98,
            0x1d, 0x9d, 0x2d, 0xdd, 0xdd, 0x9d, 0x2d, 0x4d, 0x1d, 0xdd,
            0x7d, 0x1d, 0x2d, 0x2d, 0xdd, 0xd7, 0x1d, 0x1d, 0x1d, 0x2d,
            0x1d, 0x1d, 0x1d, 0x1d, 0xdd, 0xdd, 0x7d, 0xdd, 0xdd, 0xdd,
        ];
        CEIL[self.floor % 60]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::*;
    use std::path::Path;

    #[test]
    fn pushwall_and_pickup() {
        // game data is not part of the repository: set WOLF3D_DATA to run these tests
        let Some(dir) = crate::find_data_dir() else { return };
        let dir = dir.as_path();
        let maps = Maps::load(dir, "WL1").unwrap();
        let mut lv = Level::new(maps.load_map(0).unwrap(), 0).unwrap();
        // find the first pushwall marker
        let (x, y) = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).find(|&(x, y)| lv.map.planes[1][y * 64 + x] == 98).unwrap();
        let before = lv.tilemap[x][y];
        assert!(before != 0);
        // push in whichever direction is free
        let dir = (0..4u8).find(|&d| { let (nx, ny) = match d { 0 => (x, y - 1), 1 => (x + 1, y), 2 => (x, y + 1), _ => (x - 1, y) }; lv.actorat[nx][ny] == Blocker::None }).unwrap();
        lv.push_wall(x, y, dir);
        assert_eq!(lv.pwall.state, 1);
        lv.tics = 6;
        for _ in 0..200 { lv.move_pwalls(); }
        assert_eq!(lv.pwall.state, 0);
        assert_eq!(lv.tilemap[x][y], 0);
        assert_eq!(lv.stats.secret_count, 1);
        // pickups
        let i = lv.statics.iter().position(|s| s.bonus == Some(Bonus::Cross)).unwrap();
        assert!(lv.get_bonus(i));
        assert_eq!(lv.stats.score, 100);
    }
}

#[cfg(test)]
mod sim_tests {
    use super::*;
    use crate::assets::*;
    use crate::fixed::Tables;
    use std::path::Path;

    #[test]
    fn soak_all_levels() {
        // game data is not part of the repository: set WOLF3D_DATA to run these tests
        let Some(dir) = crate::find_data_dir() else { return };
        let dir = dir.as_path();
        let maps = Maps::load(dir, "WL1").unwrap();
        let t = Tables::new(320, 160);
        for n in 0..10 {
            let mut lv = Level::new(maps.load_map(n).unwrap(), n).unwrap();
            lv.godmode = true;
            let mut seed = n as u32 + 1;
            for tic in 0..20000 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                lv.tics = 1 + (seed >> 30) as i32;
                lv.move_doors();
                lv.move_pwalls();
                let cx = ((seed >> 8) % 3) as i32 * 35 - 35;
                lv.control_movement(&t, cx, 0, -35 * lv.tics);
                lv.cmd_use((seed >> 12) & 7 == 0);
                lv.player_weapon_tick((seed >> 16) & 3 == 0, [false; 4]);
                lv.run_actors();
                if tic % 500 == 0 { lv.stats.ammo = 50; }
            }
            let alive = lv.actors.iter().filter(|a| !a.removed).count();
            println!("map {n}: actors {} alive {} kills {}/{}", lv.actors.len(), alive, lv.stats.kill_count, lv.stats.kill_total);
        }
    }
}
