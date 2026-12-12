//! Episode 1 Revisited: every map of the first episode laid out in one world, with each elevator ride replaced by a
//! route on foot — across open ground, through caves or along wooden halls. The world is built from the player's own
//! maps when it is loaded; nothing from them is stored here.
use crate::assets::{MapData, Maps};
use crate::game::{blocks, AREATILE, MAPSIZE, NUMAREAS};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// What a tile's floor and ceiling are made of.
pub mod zone {
    pub const INSIDE: u8 = 0;
    pub const GRASS: u8 = 1;
    /// Paved path under the open sky.
    pub const PAVED: u8 = 2;
    pub const CAVE: u8 = 3;
    pub const HALL: u8 = 4;
    pub fn open_sky(z: u8) -> bool { z == GRASS || z == PAVED }
}

/// Maps in an episode: eight floors, the boss floor (8) and the secret floor (9).
pub const FLOORS: usize = 10;
/// Where each map's corner goes, in map-sized cells: the floors snake down the world so neighbours are adjacent.
const CELLS: [(usize, usize); FLOORS] = [(0, 1), (1, 1), (2, 1), (3, 1), (3, 2), (2, 2), (1, 2), (0, 2), (0, 3), (0, 0)];
/// Rock between and around the maps, for the routes to run through.
const GAP: usize = 16;
const PITCH: usize = MAPSIZE + GAP;
pub const SIZE: usize = 4 * PITCH + GAP;
const SECRET_PUSHWALL: u16 = 98;
const SWITCH: u16 = 21;
/// Third-plane marks of a lift: on its switch, and where it sets the player down (plus the link's number).
pub const LIFT_ARRIVAL: u16 = 1000;
pub const LIFT_SWITCH: u16 = 2000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme { Outside, Caves, Hall }

/// One route between two maps.
struct Link { from: usize, to: usize, theme: Theme, secret: bool }

const fn link(from: usize, to: usize, theme: Theme) -> Link { Link { from, to, theme, secret: false } }

const LINKS: [Link; 10] = {
    use Theme::*;
    [
        link(0, 1, Outside), Link { from: 0, to: 9, theme: Caves, secret: true }, link(9, 1, Outside),
        link(1, 2, Caves), link(2, 3, Hall), link(3, 4, Outside), link(4, 5, Caves), link(5, 6, Hall),
        link(6, 7, Outside), link(7, 8, Caves),
    ]
};

fn hash(a: usize, b: usize, salt: usize) -> usize {
    let mut z = (a as u64) << 32 ^ (b as u64) << 8 ^ salt as u64 ^ 0x9e37_79b9_7f4a_7c15;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as usize & 0x7fff_ffff
}

/// Steps in the order the game numbers directions: east, north, west, south.
const DIRS: [(isize, isize); 4] = [(1, 0), (0, -1), (-1, 0), (0, 1)];

struct World {
    map: MapData,
    /// Open tiles of the original maps: floors and doors.
    original: Vec<bool>,
    /// Open now: the original tiles and every route carved so far.
    open: Vec<bool>,
    /// Too close to a push wall to dig.
    push: Vec<bool>,
    /// Rock kept for the route out of an elevator (that link's number + 1; 0 is free to all).
    kept: Vec<u8>,
    /// The link being dug, numbered the same way.
    digging: u8,
}

fn step(i: usize, d: usize) -> usize { (i as isize + DIRS[d].0 + DIRS[d].1 * SIZE as isize) as usize }

fn around(i: usize, r: isize) -> impl Iterator<Item = usize> {
    let (x, y) = ((i % SIZE) as isize, (i / SIZE) as isize);
    (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)))
        .filter(|&(x, y)| x >= 0 && y >= 0 && x < SIZE as isize && y < SIZE as isize)
        .map(|(x, y)| y as usize * SIZE + x as usize)
}

impl World {
    fn inner(i: usize) -> bool { let (x, y) = (i % SIZE, i / SIZE); x > 2 && y > 2 && x < SIZE - 3 && y < SIZE - 3 }

    /// Solid rock that can be dug without breaking into anything but `room`.
    fn diggable(&self, i: usize, room: &HashSet<usize>) -> bool {
        Self::inner(i) && !self.open[i] && !self.push[i] && (self.kept[i] == 0 || self.kept[i] == self.digging) && around(i, 1).all(|n| !self.open[n] || room.contains(&n))
    }

    /// The floor that can be walked to from `start`, with what each tile costs to reach: the walk, and a lot more
    /// for going through a locked door.
    fn walk(&self, start: usize, locked: u32) -> HashMap<usize, u32> {
        let mut cost = HashMap::from([(start, 0u32)]);
        let mut queue = BinaryHeap::from([Reverse((0u32, start))]);
        while let Some(Reverse((c, i))) = queue.pop() {
            if c > cost[&i] { continue; }
            for d in 0..4 {
                let n = step(i, d);
                if !self.original[n] || blocks(self.map.planes[1][n]) { continue; }
                let nc = c + 1 + if (92..=99).contains(&self.map.planes[0][n]) { locked } else { 0 };
                if cost.get(&n).is_none_or(|&old| nc < old) {
                    cost.insert(n, nc);
                    queue.push(Reverse((nc, n)));
                }
            }
        }
        cost
    }

    /// Places a door can go to lead off a floor: (door tile, direction leading away, cost of walking to it).
    fn ways_out(&self, floor: &HashMap<usize, u32>) -> Vec<(usize, usize, u32)> {
        let none = HashSet::new();
        let mut out: Vec<(usize, usize, u32)> = floor.iter().filter(|&(&r, _)| !(90..=101).contains(&self.map.planes[0][r]))
            .flat_map(|(&r, &cost)| (0..4).map(move |d| (step(r, d), d, cost)))
            .filter(|&(door, d, _)| {
                let jambs = [step(door, (d + 1) % 4), step(door, (d + 3) % 4)];
                Self::inner(door) && !self.open[door] && !self.push[door] && (self.kept[door] == 0 || self.kept[door] == self.digging) && jambs.iter().all(|&j| !self.open[j]) && self.diggable(step(door, d), &none)
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// The cheapest tunnel from one floor to another: its tiles, door to door. It starts and ends as near as it can
    /// to the tiles the walks were measured from, and turns as little as it can.
    fn route(&self, from: &HashMap<usize, u32>, to: &HashMap<usize, u32>) -> Option<Vec<usize>> {
        const TURN: u32 = 6;
        /// How much a step saved indoors is worth in tunnel. A route must leave from the elevator itself if it
        /// possibly can: anywhere else leaves the player facing a dead end.
        const OUT: u32 = 100_000;
        const NEAR: u32 = 4;
        const DONE: usize = SIZE * SIZE * 4;
        let none = HashSet::new();
        // the far door, by the direction a tunnel arrives in
        let goals: HashMap<(usize, usize), u32> = self.ways_out(to).into_iter().map(|(door, d, c)| ((door, (d + 2) % 4), c)).collect();
        let mut cost = vec![u32::MAX; DONE + 1];
        let mut came = vec![usize::MAX; DONE + 1];
        let mut queue = BinaryHeap::new();
        for (door, d, c) in self.ways_out(from) {
            let next = step(door, d) * 4 + d;
            if c * OUT < cost[next] {
                cost[next] = c * OUT;
                came[next] = door * 4 + d + DONE + 1;
                queue.push(Reverse((c * OUT, next)));
            }
        }
        let mut last = usize::MAX;
        while let Some(Reverse((c, state))) = queue.pop() {
            if c > cost[state] { continue; }
            if state == DONE { break; }
            let (i, d) = (state / 4, state % 4);
            // straight on through the far door
            if let Some(&walk) = goals.get(&(step(i, d), d)) {
                if c + walk * NEAR < cost[DONE] {
                    cost[DONE] = c + walk * NEAR;
                    last = state;
                    queue.push(Reverse((cost[DONE], DONE)));
                }
            }
            for turn in [0, 1, 3] {
                let nd = (d + turn) % 4;
                let n = step(i, nd);
                if !self.diggable(n, &none) { continue; }
                let next = n * 4 + nd;
                let nc = c + 1 + if turn == 0 { 0 } else { TURN };
                if nc < cost[next] {
                    cost[next] = nc;
                    came[next] = state;
                    queue.push(Reverse((nc, next)));
                }
            }
        }
        if last == usize::MAX { return None; }
        let mut path = vec![step(last / 4, last % 4), last / 4];
        let mut s = last;
        while came[s] <= DONE { s = came[s]; path.push(s / 4); }
        path.push((came[s] - DONE - 1) / 4);
        path.reverse();
        // a tunnel that crosses itself would leave dead loops
        let unique: HashSet<usize> = path.iter().copied().collect();
        (unique.len() == path.len()).then_some(path)
    }

    /// Digs the narrow way of one route, with a door at each end. `car` is the elevator it leaves from.
    fn tunnel(&mut self, n: usize, link: &Link, car: usize, arrive: usize) -> Option<Vec<usize>> {
        // an elevator may be behind a locked door (the player has its key by then); the way in must not be
        let path = self.route(&self.walk(car, 0), &self.walk(arrive, 200))?;
        let len = path.len();
        let area = AREATILE + (FLOORS * NUMAREAS + n) as u16;
        let ground = match link.theme { Theme::Outside => zone::PAVED, Theme::Caves => zone::CAVE, Theme::Hall => zone::HALL };
        let mut dug: Vec<usize> = path.clone();
        for &i in &path {
            self.open[i] = true;
            self.map.planes[0][i] = area;
            self.map.planes[1][i] = 0;
            self.map.zones[i] = ground;
        }
        // the doors at each end
        for (door, next) in [(path[0], path[1]), (path[len - 1], path[len - 2])] {
            self.map.planes[0][door] = if door.abs_diff(next) == 1 { 90 } else { 91 };
            self.map.zones[door] = zone::INSIDE;
        }
        Some(path)
    }

    /// Widens a dug route into its yards, caverns or halls, dresses its walls and fills it. Every route is dug
    /// before any is widened, so that no yard can wall in an elevator another route still has to leave.
    fn open_up(&mut self, n: usize, link: &Link, path: &[usize], floors: &mut [u8]) {
        let len = path.len();
        let area = AREATILE + (FLOORS * NUMAREAS + n) as u16;
        let ground = match link.theme { Theme::Outside => zone::PAVED, Theme::Caves => zone::CAVE, Theme::Hall => zone::HALL };
        let mut dug: Vec<usize> = path.to_vec();
        // widen: yards outdoors, rough caverns below ground, broad halls
        let mine: HashSet<usize> = path.iter().copied().collect();
        let mut wide = mine.clone();
        for (k, &p) in path.iter().enumerate().take(len.saturating_sub(3)).skip(3) {
            let r = match link.theme { Theme::Outside => if (k / 12) % 2 == 0 { 5 } else { 2 }, Theme::Caves => 1 + (hash(n, k / 5, 1) % 3 == 0) as isize, Theme::Hall => if (k / 10) % 3 == 1 { 3 } else { 1 } };
            for i in around(p, r) {
                if wide.contains(&i) || !self.diggable(i, &wide) { continue; }
                if around(i, 1).any(|a| a == path[0] || a == path[len - 1]) { continue; }
                if link.theme == Theme::Caves && r > 1 && hash(i, n, 2) % 4 == 0 { continue; }
                wide.insert(i);
                dug.push(i);
                self.open[i] = true;
                self.map.planes[0][i] = area;
                self.map.planes[1][i] = 0;
                self.map.zones[i] = if link.theme == Theme::Outside { zone::GRASS } else { ground };
            }
        }
        // the map each part belongs to (for keys, music and the floor number)
        let nearest = |i: usize| path.iter().enumerate().min_by_key(|&(_, &p)| (p % SIZE).abs_diff(i % SIZE) + (p / SIZE).abs_diff(i / SIZE)).map_or(0, |(k, _)| k);
        for &i in &dug { floors[i] = if nearest(i) * 2 < len { link.from as u8 } else { link.to as u8 }; }
        self.dress(link.theme, &dug);
        self.furnish(n, link.theme, path, &dug);
    }

    /// Gives the walls of a route their own look, leaving any wall an original room can see.
    fn dress(&mut self, theme: Theme, dug: &[usize]) {
        for &d in dug {
            for i in around(d, 1) {
                if self.open[i] || self.push[i] || around(i, 1).any(|a| self.original[a]) { continue; }
                let r = hash(i, 0, 3) % 20;
                self.map.planes[0][i] = match theme {
                    Theme::Outside => match r { 0 => 3, 1 => 6, 2..=7 => 2, _ => 1 },
                    Theme::Caves => match r { 0 => 25, 1..=3 => 24, 4 => 26, _ => 19 },
                    Theme::Hall => match r { 0 => 10, 1 => 11, 2 => 23, _ => 12 },
                };
            }
        }
    }

    /// Lamps, scenery, supplies and guards.
    fn furnish(&mut self, n: usize, theme: Theme, path: &[usize], dug: &[usize]) {
        let len = path.len();
        let ends = [path[0], path[len - 1]];
        let far = |i: usize| ends.iter().all(|&e| (e % SIZE).abs_diff(i % SIZE) + (e / SIZE).abs_diff(i / SIZE) > 6);
        let route: HashSet<usize> = path.iter().copied().collect();
        for &i in dug {
            if route.contains(&i) || !far(i) || self.map.planes[1][i] != 0 { continue; }
            // blocking scenery only where there is room to walk all round it
            let roomy = around(i, 1).all(|a| self.open[a] && self.map.planes[1][a] == 0);
            let r = hash(i, n, 4) % 100;
            self.map.planes[1][i] = match theme {
                Theme::Outside if roomy => match r { 0..=5 => 31, 6 => 24, 7 => 23, _ => 0 },
                Theme::Outside => match r { 0 => 23, _ => 0 },
                // puddles and bones
                Theme::Caves => match r { 0..=4 => 23, 5..=7 => 32, _ => 0 },
                Theme::Hall if roomy => match r { 0..=4 => 30, 5..=6 => 25, _ => 0 },
                Theme::Hall => 0,
            };
        }
        for (k, &i) in path.iter().enumerate() {
            if !far(i) { continue; }
            // face back the way the player comes
            let back = DIRS.iter().position(|&(dx, dy)| (i as isize + dx + dy * SIZE as isize) as usize == path[k - 1]).unwrap_or(0) as u16;
            if theme != Theme::Outside && k % 6 == 3 { self.map.planes[1][i] = if theme == Theme::Caves { 37 } else { 27 }; }
            else if k % 23 == 11 { self.map.planes[1][i] = [49, 47, 49, 48][(k / 23) % 4]; }
            else if k % 17 == 8 { self.map.planes[1][i] = 108 + back; }
            else if k % 41 == 20 { self.map.planes[1][i] = 144 + back; }
        }
    }
}

/// Builds the whole episode as one map. `maps` is read for the ten original floors.
pub fn build(maps: &Maps) -> Option<MapData> {
    let n = SIZE * SIZE;
    let mut w = World {
        map: MapData { name: "Episode 1".into(), width: SIZE, height: SIZE, planes: [vec![1; n], vec![0; n], vec![0; n]], zones: vec![zone::INSIDE; n], floors: vec![0; n] },
        original: vec![false; n], open: vec![false; n], push: vec![false; n], kept: vec![0; n], digging: 0,
    };
    let mut floors = vec![0u8; n];
    let mut starts = [0usize; FLOORS];
    // elevator cars, by floor: (tile, true for the one to the secret floor)
    let mut cars: [Vec<(usize, bool)>; FLOORS] = Default::default();
    let mut switches = Vec::new();
    for (k, &(cx, cy)) in CELLS.iter().enumerate() {
        let mut m = maps.load_original(k)?;
        if k == 0 { crate::episode1::apply(&mut m); }
        let (ox, oy) = (GAP + cx * PITCH, GAP + cy * PITCH);
        let at = |x: usize, y: usize| (oy + y) * SIZE + ox + x;
        for y in 0..PITCH { for x in 0..PITCH { floors[(oy + y - GAP / 2) * SIZE + ox + x - GAP / 2] = k as u8; } }
        for y in 0..MAPSIZE {
            for x in 0..MAPSIZE {
                let (mut tile, mut object) = (m.planes[0][y * MAPSIZE + x], m.planes[1][y * MAPSIZE + x]);
                if tile == SWITCH && k != 8 {
                    switches.push(at(x, y));
                    for nx in [x - 1, x + 1] {
                        let beside = m.planes[0][y * MAPSIZE + nx];
                        if beside >= AREATILE && !cars[k].iter().any(|c| c.0 == at(nx, y)) { cars[k].push((at(nx, y), beside == AREATILE)); }
                    }
                }
                if (19..=22).contains(&object) {
                    starts[k] = at(x, y);
                    // noted in the unused third plane for the warp cheat: floor and direction
                    w.map.planes[2][at(x, y)] = 1 + k as u16 * 4 + (object - 19);
                    if k != 0 { object = 0; }
                }
                let floor = tile >= crate::game::AMBUSHTILE || (90..=101).contains(&tile);
                if tile >= AREATILE { tile += (k * NUMAREAS) as u16; }
                let i = at(x, y);
                w.map.planes[0][i] = tile;
                w.map.planes[1][i] = object;
                w.map.zones[i] = m.zones.get(y * MAPSIZE + x).copied().unwrap_or(zone::INSIDE);
                w.original[i] = floor;
                w.open[i] = floor;
                if object == SECRET_PUSHWALL { for a in around(i, 1) { w.push[a] = true; } }
            }
        }
    }
    let car_of = |link: &Link| cars[link.from].iter().find(|c| c.1 == link.secret).map(|c| c.0);
    // no route's yards or caverns may use up the rock behind another route's elevator
    for (k, link) in LINKS.iter().enumerate() {
        if let Some(car) = car_of(link) {
            for i in around(car, 4) { w.kept[i] = k as u8 + 1; }
        }
    }
    let mut paths = Vec::new();
    // the elevators with the least rock around them go first, while there is still room
    let mut order: Vec<(usize, &Link)> = LINKS.iter().enumerate().collect();
    order.sort_by_key(|(_, l)| !matches!(l.from, 2 | 9));
    for (k, link) in order {
        w.digging = k as u8 + 1;
        // floors without their own elevator of that kind (other data sets) are left unlinked
        match car_of(link).and_then(|car| w.tunnel(k, link, car, starts[link.to])) {
            Some(path) => paths.push((k, path)),
            None => eprintln!("Episode 1 Revisited: no route from floor {} to floor {}", link.from + 1, link.to + 1),
        }
    }
    for (k, path) in &paths {
        w.digging = *k as u8 + 1;
        w.open_up(*k, &LINKS[*k], path, &mut floors);
    }
    // An elevator the route could not be dug from stays in working order, as a lift to where its route begins.
    // The switch tiles of all the others become plain wall.
    let mut lift_walls = HashSet::new();
    for (floor, list) in cars.iter().enumerate() {
        for &(car, secret) in list {
            let link = paths.iter().find(|&&(k, _)| LINKS[k].from == floor && LINKS[k].secret == secret);
            let lift = link.filter(|(_, path)| !(0..4).any(|d| step(car, d) == path[0]));
            let Some((k, path)) = lift else { continue };
            lift_walls.extend([car - 1, car + 1, car - SIZE, car + SIZE]);
            for switch in [car - 1, car + 1] {
                if w.map.planes[0][switch] != SWITCH { continue; }
                w.map.planes[2][switch] = LIFT_SWITCH + *k as u16;
                w.map.planes[2][path[1]] = LIFT_ARRIVAL + *k as u16;
            }
        }
    }
    for i in switches {
        if w.map.planes[0][i] == SWITCH && !lift_walls.contains(&i) { w.map.planes[0][i] = 2; }
    }
    w.map.floors = floors;
    Some(w.map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_floor_can_be_walked_to_from_the_start() {
        let Some(dir) = crate::find_data_dir().or_else(|| std::env::var_os("WOLF3D_DATA").map(Into::into)) else { return };
        let ext = crate::assets::detect_extension(&dir).unwrap();
        let maps = Maps::load(&dir, &ext).unwrap();
        if maps.count() < FLOORS { return; }
        let map = build(&maps).unwrap();
        let start = map.planes[1].iter().position(|o| (19..=22).contains(o)).unwrap();
        // every elevator that used to leave a floor now has a door out of the back of it
        for (k, &(cx, cy)) in CELLS.iter().enumerate() {
            if k == 8 { continue; }
            let m = maps.load_original(k).unwrap();
            for y in 0..MAPSIZE {
                for x in 1..MAPSIZE - 1 {
                    let car = m.planes[0][y * MAPSIZE + x] >= AREATILE && [x - 1, x + 1].iter().any(|&nx| m.planes[0][y * MAPSIZE + nx] == SWITCH);
                    if !car { continue; }
                    let i = (GAP + cy * PITCH + y) * SIZE + GAP + cx * PITCH + x;
                    let door = (0..4).any(|d| (90..=91).contains(&map.planes[0][step(i, d)]));
                    let lift = [i - 1, i + 1].iter().any(|&s| map.planes[0][s] == SWITCH && map.planes[2][s] >= LIFT_SWITCH && map.planes[2].contains(&(map.planes[2][s] - LIFT_SWITCH + LIFT_ARRIVAL)));
                    assert!(door || lift, "floor {}: the elevator at {x},{y} is a dead end", k + 1);
                    if lift { println!("floor {}: the elevator at {x},{y} is a lift", k + 1); }
                }
            }
        }
        // riding each lift puts the player down inside the route, without ending the level
        let mut rider = crate::game::Level::new(build(&maps).unwrap(), 0).unwrap();
        let switches: Vec<usize> = (0..SIZE * SIZE).filter(|&i| map.planes[0][i] == SWITCH && map.planes[2][i] >= LIFT_SWITCH).collect();
        for i in switches {
            let (x, y) = (i % SIZE, i / SIZE);
            let (beside, angle) = if map.planes[0][i - 1] >= AREATILE { (x - 1, 0) } else { (x + 1, 180) };
            rider.place(beside, y, angle);
            rider.cmd_use(false);
            rider.cmd_use(true);
            let at = rider.player.tiley as usize * SIZE + rider.player.tilex as usize;
            assert!(rider.exit.is_none() && map.planes[2][at] == map.planes[2][i] - LIFT_SWITCH + LIFT_ARRIVAL, "the lift at {x},{y} did not move the player");
        }
        // walk as the player can: round the scenery, and through a locked door only with that floor's key
        let mut keys = [0u8; FLOORS];
        let mut seen = HashSet::from([start]);
        loop {
            let mut todo: Vec<usize> = seen.iter().copied().collect();
            let before = (seen.len(), keys);
            while let Some(i) = todo.pop() {
                let floor = map.floors[i] as usize;
                if (43..=44).contains(&map.planes[1][i]) { keys[floor] |= 1 << (map.planes[1][i] - 43); }
                for d in 0..4 {
                    let n = step(i, d);
                    let t = map.planes[0][n];
                    let open = t >= crate::game::AMBUSHTILE || (90..=101).contains(&t);
                    let locked = (92..=99).contains(&t) && keys[map.floors[n] as usize] & (1 << ((t - 92) / 2)) == 0;
                    if open && !locked && !blocks(map.planes[1][n]) && seen.insert(n) { todo.push(n); }
                }
            }
            if before == (seen.len(), keys) { break; }
        }
        let reached: std::collections::BTreeSet<u8> = seen.iter().map(|&i| map.floors[i]).collect();
        assert_eq!(reached.len(), FLOORS, "floors reached: {reached:?}");
        // the warp cheat has a way to every floor
        let marked: std::collections::BTreeSet<u16> = map.planes[2].iter().filter(|&&m| m != 0 && m < LIFT_ARRIVAL).map(|&m| (m - 1) / 4).collect();
        assert_eq!(marked.len(), FLOORS);
        let lv = crate::game::Level::new(map, 0).unwrap();
        println!("doors {}, enemies {}, areas {}", lv.doors.len(), lv.stats.kill_total, lv.areabyplayer.len());
    }
}
