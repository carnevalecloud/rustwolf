//! Procedural levels for the Infinite mod. `generate(seed, floor)` builds one level of an episode: floors 0-7 are
//! regular levels, 8 is the boss floor (Hans drops the gold key to the victory door) and 9 is the secret floor
//! (entered through the secret elevator behind a pushwall on floor 0), the same structure as the original episodes.
//!
//! Levels grow from connected hall and room motifs into solid stone, retaining large uncarved wall masses.
//! A spanning tree and optional loops determine doors, open junctions, and progression. The way from the start to the elevator is locked with the gold
//! key, a side room with loot with the silver key, and secret rooms behind pushwalls hold treasure. Every candidate is
//! validated (everything reachable, keys not behind their own doors) and regenerated if it fails.
//! The result is deterministic in (seed, floor), so saved games and respawns rebuild the same map.
use crate::assets::MapData;
use std::collections::BTreeMap;

const N: usize = 64;
const MAX_ROOMS: usize = 34;
const AREA0: u16 = 107;

fn ix(x: i32, y: i32) -> usize { y as usize * N + x as usize }
fn inside(x: i32, y: i32) -> bool { x >= 1 && y >= 1 && x <= 62 && y <= 62 }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
    fn range(&mut self, lo: i32, hi: i32) -> i32 { lo + self.below((hi - lo + 1).max(1) as usize) as i32 }
    fn chance(&mut self, pct: u32) -> bool { self.next() % 100 < pct as u64 }
    fn shuffle<T>(&mut self, v: &mut [T]) { for i in (1..v.len()).rev() { let j = self.below(i + 1); v.swap(i, j); } }
}

#[derive(Clone, Copy)]
struct Rect { x0: i32, y0: i32, x1: i32, y1: i32 }
impl Rect {
    fn w(&self) -> i32 { self.x1 - self.x0 + 1 }
    fn h(&self) -> i32 { self.y1 - self.y0 + 1 }
    fn cells(&self) -> Vec<(i32, i32)> { let mut v = Vec::new(); for y in self.y0..=self.y1 { for x in self.x0..=self.x1 { v.push((x, y)); } } v }
    fn edge(&self, x: i32, y: i32) -> bool { x == self.x0 || x == self.x1 || y == self.y0 || y == self.y1 }
}

struct Room { r: Rect, secret: bool, tile: u16, wall: u8 }

struct Theme { base: &'static [u8], decor: &'static [u8] }
// wall texture numbers: tile n uses VSWAP pages 2(n-1) and 2(n-1)+1 (valid in the shareware data: 1-28)
const THEMES: [Theme; 7] = [
    Theme { base: &[1, 2, 27], decor: &[3, 4, 6, 28] },
    Theme { base: &[8, 9], decor: &[5, 7, 10] },
    Theme { base: &[12, 1], decor: &[11, 4] },
    Theme { base: &[17], decor: &[18, 3] },
    Theme { base: &[19, 25], decor: &[20] },
    Theme { base: &[24, 26], decor: &[23, 2] },
    Theme { base: &[15], decor: &[14] },
];

/// Architectural profiles inspired by authored Wolf3D maps, not subdivisions
/// of the entire interior. The uncarved remainder stays solid stone.
#[derive(Clone, Copy, Debug)]
enum Layout { Fortress, Compound, Labyrinth, Barracks }

fn is_hall(r: Rect) -> bool { r.w().min(r.h()) <= 4 && r.w().max(r.h()) >= 9 }

fn separated(a: Rect,b: Rect) -> bool {
    a.x1+1 < b.x0 || b.x1+1 < a.x0 || a.y1+1 < b.y0 || b.y1+1 < a.y0
}

/// Shared wall frontage, used to favor meaningful loops and cell clusters.
fn frontage(a: Rect,b: Rect) -> i32 {
    if a.x1+2==b.x0 || b.x1+2==a.x0 {
        (a.y1.min(b.y1)-a.y0.max(b.y0)+1).max(0)
    } else if a.y1+2==b.y0 || b.y1+2==a.y0 {
        (a.x1.min(b.x1)-a.x0.max(b.x0)+1).max(0)
    } else { 0 }
}

/// Grow a connected compound into a solid 64x64 map. Each new footprint
/// attaches to a room or hall through a one-tile wall; unused land is never
/// automatically filled. Different attachment motifs produce chains of halls,
/// rows of cells, offset chambers, courtyard-like hubs and loops around stone.
fn partition(rng: &mut Rng, floor: usize) -> Vec<Rect> {
    let style = match rng.below(4) {
        0=>Layout::Fortress,1=>Layout::Compound,2=>Layout::Labyrinth,_=>Layout::Barracks
    };
    let (target, budget, hall_chance) = if floor==9 {
        (rng.range(15,21), rng.range(1150,1550), 48)
    } else { match style {
        Layout::Fortress => (rng.range(21,27),rng.range(1550,2050),40),
        Layout::Compound => (rng.range(25,32),rng.range(1900,2450),32),
        Layout::Labyrinth => (rng.range(24,32),rng.range(1450,1950),62),
        Layout::Barracks => (rng.range(26,34),rng.range(1750,2300),38),
    }};
    let (w,h) = if rng.chance(50) { (rng.range(10,17),3) } else { (3,rng.range(10,17)) };
    let x0=rng.range(16,46-w); let y0=rng.range(16,46-h);
    let mut rooms=vec![Rect{x0,y0,x1:x0+w-1,y1:y0+h-1}];
    let mut area=w*h;
    while rooms.len() < target as usize {
        let mut best: Option<(Rect,i32)> = None;
        for _ in 0..220 {
            let parent=rooms[rng.below(rooms.len())];
            let dir=rng.below(4);
            let hall=is_hall(parent);
            let make_hall=rng.chance(if hall {hall_chance/2} else {(hall_chance+18).min(90)});
            let (w,h)=if make_hall {
                let width=rng.range(2,4);
                let length=rng.range(9,23);
                if rng.chance(50) {(width,length)} else {(length,width)}
            } else if hall && matches!(style,Layout::Barracks) && rng.chance(70) {
                (rng.range(4,7),rng.range(4,8))
            } else if rng.chance(18) {
                (rng.range(10,16),rng.range(9,14))
            } else {
                (rng.range(4,10),rng.range(4,10))
            };
            // Slide the attachment along the parent's edge instead of lining
            // everything up on a regular grid. At least two shared floor tiles.
            let (x,y)=match dir {
                0 => (parent.x1+2,rng.range(parent.y0-h+2,parent.y1-1)),
                1 => (rng.range(parent.x0-w+2,parent.x1-1),parent.y0-h-1),
                2 => (parent.x0-w-1,rng.range(parent.y0-h+2,parent.y1-1)),
                _ => (rng.range(parent.x0-w+2,parent.x1-1),parent.y1+2),
            };
            let r=Rect{x0:x,y0:y,x1:x+w-1,y1:y+h-1};
            if !inside(r.x0,r.y0) || !inside(r.x1,r.y1) ||
                rooms.iter().any(|&q| !separated(q,r)) || area+w*h>budget { continue; }
            let joins=rooms.iter().filter(|&&q| frontage(q,r)>=2).count() as i32;
            if joins==0 {continue;}
            let mut score=rng.range(0,95)+joins.min(3)*9;
            // Mix hubs, straight hall runs, and small rooms off halls; avoid
            // uniformly filling the whole map or making every room a giant box.
            if hall != make_hall {score+=12;}
            if make_hall && w.max(h)>=14 {score+=8;}
            if matches!(style,Layout::Labyrinth) && make_hall {score+=9;}
            if matches!(style,Layout::Barracks) && hall && !make_hall {score+=12;}
            if area < budget*2/3 {score+=(w*h/16).min(9);}
            if best.is_none_or(|(_,v)|score>v) {best=Some((r,score));}
        }
        let Some((r,_))=best else {break};
        area+=r.w()*r.h();rooms.push(r);
    }
    rooms
}

fn legacy_partition(rng: &mut Rng) -> Vec<Rect> {
    let mut open = vec![Rect { x0: 1, y0: 1, x1: 62, y1: 62 }];
    let mut done: Vec<Rect> = Vec::new();
    let target = rng.range(22, MAX_ROOMS as i32) as usize;
    while !open.is_empty() {
        let i = (0..open.len()).max_by_key(|&i| open[i].w() * open[i].h()).unwrap();
        let r = open.swap_remove(i);
        let (w, h) = (r.w(), r.h());
        let (can_v, can_h) = (w >= 9, h >= 9);
        if (!can_v && !can_h) || open.len() + done.len() + 1 >= target || (w * h <= 120 && rng.chance(35)) { done.push(r); continue; }
        let vertical = if can_v && can_h { if w > h + 3 { true } else if h > w + 3 { false } else { rng.chance(50) } } else { can_v };
        if vertical {
            // now and then a narrow hall (3 wide) along one side
            let s = if w >= 14 && rng.chance(12) { if rng.chance(50) { r.x0 + 3 } else { r.x1 - 3 } } else { rng.range(r.x0 + 4, r.x1 - 4) };
            open.push(Rect { x1: s - 1, ..r });
            open.push(Rect { x0: s + 1, ..r });
        } else {
            let s = if h >= 14 && rng.chance(12) { if rng.chance(50) { r.y0 + 3 } else { r.y1 - 3 } } else { rng.range(r.y0 + 4, r.y1 - 4) };
            open.push(Rect { y1: s - 1, ..r });
            open.push(Rect { y0: s + 1, ..r });
        }
    }
    done
}

const DIRS: [(i32, i32); 4] = [(1, 0), (0, -1), (-1, 0), (0, 1)]; // east, north, west, south (the game's direction order)

struct Door { x: i32, y: i32, vertical: bool, lock: u8 }

struct Gen<'a> {
    rng: &'a mut Rng,
    floor: usize,
    rooms: Vec<Room>,
    owner: Vec<i16>,
    p0: Vec<u16>,
    p1: Vec<u16>,
    floorcell: Vec<bool>,
    block: Vec<bool>,
    resv: Vec<bool>,
    used: Vec<bool>,
    special: Vec<bool>,
    doors: Vec<Door>,
    pushes: Vec<(i32, i32)>,
    /// cells that must be reachable: (x, y, locks that may not be crossed, bit 1 = gold, bit 2 = silver)
    must: Vec<(i32, i32, u8)>,
    start: (i32, i32),
}

/// Edges between normal rooms: pair -> possible door spots (x, y, vertical).
type Edges = BTreeMap<(usize, usize), Vec<(i32, i32, bool)>>;

struct SecretOpt { px: i32, py: i32, d: usize, n: usize }

impl<'a> Gen<'a> {
    fn o(&self, x: i32, y: i32) -> i16 { if inside(x, y) { self.owner[ix(x, y)] } else { -1 } }

    fn scan_edges(&self) -> Edges {
        let mut e: Edges = BTreeMap::new();
        for y in 1..63 { for x in 1..63 {
            if self.o(x, y) >= 0 { continue; }
            let (l, r, u, d) = (self.o(x - 1, y), self.o(x + 1, y), self.o(x, y - 1), self.o(x, y + 1));
            if l >= 0 && r >= 0 && l != r && u < 0 && d < 0 {
                e.entry((l.min(r) as usize, l.max(r) as usize)).or_default().push((x, y, true));
            } else if u >= 0 && d >= 0 && u != d && l < 0 && r < 0 {
                e.entry((u.min(d) as usize, u.max(d) as usize)).or_default().push((x, y, false));
            }
        } }
        e
    }

    /// Pushwall options that lead into room `l`: the wall tile, the push direction and the room on the near side.
    fn secret_options(&self, l: usize) -> Vec<SecretOpt> {
        let mut v = Vec::new();
        for y in 1..63 { for x in 1..63 {
            if self.o(x, y) >= 0 { continue; }
            for (d, &(dx, dy)) in DIRS.iter().enumerate() {
                let n = self.o(x - dx, y - dy);
                if n < 0 || n as usize == l || self.rooms[n as usize].secret { continue; }
                if self.o(x + dx, y + dy) != l as i16 || self.o(x + 2 * dx, y + 2 * dy) != l as i16 { continue; }
                if self.o(x + dy, y + dx) >= 0 || self.o(x - dy, y - dx) >= 0 { continue; }
                v.push(SecretOpt { px: x, py: y, d, n: n as usize });
            }
        } }
        v
    }

    fn near_special(&self, x: i32, y: i32) -> bool {
        for dy in -1..=1 { for dx in -1..=1 { if inside(x + dx, y + dy) && self.special[ix(x + dx, y + dy)] { return true; } } }
        false
    }

    fn pick_door(&mut self, cands: &[(i32, i32, bool)]) -> Option<(i32, i32, bool)> {
        let mut c = cands.to_vec();
        self.rng.shuffle(&mut c);
        c.into_iter().find(|&(x, y, _)| !self.near_special(x, y))
    }

    fn free_cells(&self, room: usize) -> Vec<(i32, i32)> {
        self.rooms[room].r.cells().into_iter().filter(|&(x, y)| !self.used[ix(x, y)] && !self.resv[ix(x, y)] && !self.block[ix(x, y)]).collect()
    }

    fn take_cell(&mut self, room: usize) -> Option<(i32, i32)> {
        let c = self.free_cells(room);
        if c.is_empty() { return None; }
        Some(c[self.rng.below(c.len())])
    }

    fn put(&mut self, x: i32, y: i32, code: u16) { self.p1[ix(x, y)] = code; self.used[ix(x, y)] = true; }

    /// Puts a pickup in `room`, remembering that it has to be reachable.
    fn item(&mut self, room: usize, code: u16, locks: u8) -> Option<(i32, i32)> {
        let (x, y) = self.take_cell(room)?;
        self.put(x, y, code);
        self.must.push((x, y, locks));
        Some((x, y))
    }

    fn comp_of(&self, a: usize, tree: &[(usize, usize)], locked: &[bool]) -> Vec<usize> {
        // component id per room over the unlocked tree edges
        let n = self.rooms.len();
        let mut comp = vec![usize::MAX; n];
        let mut next = 0;
        for s in 0..n {
            if comp[s] != usize::MAX || self.rooms[s].secret { continue; }
            let mut stack = vec![s];
            comp[s] = next;
            while let Some(r) = stack.pop() {
                for (i, &(p, q)) in tree.iter().enumerate() {
                    if locked[i] { continue; }
                    let o = if p == r { q } else if q == r { p } else { continue };
                    if comp[o] == usize::MAX { comp[o] = next; stack.push(o); }
                }
            }
            next += 1;
        }
        let _ = a;
        comp
    }
}

fn find(u: &mut [usize], a: usize) -> usize { let mut a = a; while u[a] != a { u[a] = u[u[a]]; a = u[a]; } a }

pub fn generate(seed: u64, floor: usize) -> Option<MapData> {
    if floor >= 10 { return None; }
    for attempt in 0..112u64 {
        let mut rng = Rng(seed ^ (floor as u64 + 1).wrapping_mul(0xa24b_aed4_963e_e407) ^ attempt.wrapping_mul(0x9fb2_1c65_1e98_df25));
        rng.next();
        if let Some(m) = build(&mut rng, seed, floor, attempt >= 96) { return Some(m); }
    }
    Some(fallback(floor))
}

/// A single room with the exit: only used if 112 attempts in a row fail, which should never happen.
fn fallback(floor: usize) -> MapData {
    let mut p0 = vec![1u16; N * N];
    let mut p1 = vec![0u16; N * N];
    for y in 20..30 { for x in 20..30 { p0[ix(x, y)] = AREA0 + 1; } }
    p0[ix(30, 25)] = 21;
    p1[ix(22, 25)] = 20;
    if floor == 8 { p1[ix(28, 25)] = 99; }
    MapData { name: format!("Infinite {} (plain)", floor + 1), width: N, height: N, planes: [p0, p1, vec![0; N * N]], zones: Vec::new(), floors: Vec::new() }
}

fn build(rng: &mut Rng, seed: u64, floor: usize, recovery: bool) -> Option<MapData> {
    let boss = floor == 8;
    let secret_floor = floor == 9;
    let theme = &THEMES[((seed >> 7) as usize % 7 + floor) % 7];

    // ---- rooms
    let rects = if recovery { legacy_partition(rng) } else { partition(rng, floor) };
    if rects.len() < if recovery { 8 } else if secret_floor { 12 } else { 17 } { return None; }
    if !recovery && (rects.iter().filter(|&&r| is_hall(r)).count()<3 || rects.iter().map(|r| r.w()*r.h()).sum::<i32>() < if secret_floor { 850 } else { 1250 }) { return None; }
    let mut owner = vec![-1i16; N * N];
    let mut rooms = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        for (x, y) in r.cells() { owner[ix(x, y)] = i as i16; }
        rooms.push(Room { r: *r, secret: false, tile: 0, wall: theme.base[rng.below(theme.base.len())] });
    }
    let mut g = Gen {
        rng, floor, rooms, owner, p0: vec![0; N * N], p1: vec![0; N * N], floorcell: vec![false; N * N], block: vec![false; N * N],
        resv: vec![false; N * N], used: vec![false; N * N], special: vec![false; N * N], doors: Vec::new(), pushes: Vec::new(),
        must: Vec::new(), start: (0, 0),
    };
    let nrooms = g.rooms.len();

    // ---- secret rooms
    let edges_all = g.scan_edges();
    let mut want = if floor == 0 { 3 } else if boss { 1 } else { g.rng.range(2,4) as usize };
    if secret_floor { want = 0; }
    let mut order: Vec<usize> = (0..nrooms).collect();
    g.rng.shuffle(&mut order);
    order.sort_by_key(|&r| (edges_all.keys().filter(|&&(a,b)| a==r || b==r).count(), g.rooms[r].r.w()*g.rooms[r].r.h()));
    let mut secrets: Vec<(usize, SecretOpt)> = Vec::new(); // (room, pushwall)
    let mut pad: Option<(i32, i32, i32, i32)> = None;     // elevator pad cell and its switch wall
    for &l in &order {
        if secrets.len() >= want { break; }
        if is_hall(g.rooms[l].r) || g.rooms[l].r.w() * g.rooms[l].r.h() < 6 || secrets.iter().any(|(_, o)| o.n == l) { continue; }
        let opts = g.secret_options(l);
        if opts.is_empty() { continue; }
        // the remaining rooms must stay connected without this one
        let ok = {
            let mut uf: Vec<usize> = (0..nrooms).collect();
            for (&(a, b), c) in edges_all.iter() {
                if c.is_empty() || a == l || b == l || g.rooms[a].secret || g.rooms[b].secret { continue; }
                let (ra, rb) = (find(&mut uf, a), find(&mut uf, b));
                uf[ra] = rb;
            }
            let normals: Vec<usize> = (0..nrooms).filter(|&r| r != l && !g.rooms[r].secret).collect();
            let root = find(&mut uf, normals[0]);
            normals.iter().all(|&r| find(&mut uf, r) == root)
        };
        if !ok { continue; }
        let need_pad = floor == 0 && pad.is_none();
        let mut chosen = None;
        for o in opts {
            if g.rooms[o.n].secret { continue; }
            if need_pad {
                let (dx, dy) = DIRS[o.d];
                let (c1, c2) = ((o.px + dx, o.py + dy), (o.px + 2 * dx, o.py + 2 * dy));
                let mut cands = vec![c1, (c1.0 + dy, c1.1 + dx), (c1.0 - dy, c1.1 - dx), (c2.0 + dy, c2.1 + dx), (c2.0 - dy, c2.1 - dx)];
                g.rng.shuffle(&mut cands);
                let mut found = None;
                for q in cands {
                    // The moving pushwall rewrites c1 and occupies c2; neither can hold the elevator pad.
                    if g.o(q.0, q.1) != l as i16 || q == c1 || q == c2 { continue; }
                    for sx in [1, -1] {
                        let (wx, wy) = (q.0 + sx, q.1);
                        if g.o(wx, wy) >= 0 || g.o(wx+sx,wy)>=0 || !inside(wx, wy) || (wx, wy) == (o.px, o.py) { continue; }
                        if g.o(wx, wy - 1) >= 0 || g.o(wx, wy + 1) >= 0 { continue; }
                        found = Some((q.0, q.1, wx, wy));
                        break;
                    }
                    if found.is_some() { break; }
                }
                if let Some(f) = found { pad = Some(f); chosen = Some(o); break; }
            } else { chosen = Some(o); break; }
        }
        if let Some(o) = chosen { g.rooms[l].secret = true; secrets.push((l, o)); }
    }
    if floor == 0 && pad.is_none() { return None; }

    // ---- areas (one per normal room) and the door graph
    let normals: Vec<usize> = (0..nrooms).filter(|&r| !g.rooms[r].secret).collect();
    if normals.len() < 6 || normals.len() > 34 { return None; }
    for (i, &r) in normals.iter().enumerate() { g.rooms[r].tile = AREA0 + 1 + i as u16; }
    for (l, o) in &secrets { g.rooms[*l].tile = g.rooms[o.n].tile; }

    let mut edges: Edges = BTreeMap::new();
    for (&(a, b), c) in edges_all.iter() { if !g.rooms[a].secret && !g.rooms[b].secret { edges.insert((a, b), c.clone()); } }
    // pushwalls are placed first so doors keep away from them
    for (_, o) in &secrets { g.special[ix(o.px, o.py)] = true; g.pushes.push((o.px, o.py)); }

    let mut pairs: Vec<(usize, usize)> = edges.keys().cloned().collect();
    g.rng.shuffle(&mut pairs);
    if !recovery { pairs.sort_by_key(|&(a,b)| 2 - is_hall(g.rooms[a].r) as u8 - is_hall(g.rooms[b].r) as u8); }
    let mut uf: Vec<usize> = (0..nrooms).collect();
    let mut tree: Vec<(usize, usize)> = Vec::new();
    let mut spots: BTreeMap<(usize, usize), (i32, i32, bool)> = BTreeMap::new();
    for &(a, b) in &pairs {
        let (ra, rb) = (find(&mut uf, a), find(&mut uf, b));
        if ra == rb { continue; }
        let cands = edges[&(a, b)].clone();
        let Some(spot) = g.pick_door(&cands) else { continue };
        g.special[ix(spot.0, spot.1)] = true;
        uf[ra] = rb;
        tree.push((a, b));
        spots.insert((a, b), spot);
    }
    let root = find(&mut uf, normals[0]);
    if !normals.iter().all(|&r| find(&mut uf, r) == root) { return None; }

    // ---- start and exit
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nrooms];
    for &(a, b) in &tree { adj[a].push(b); adj[b].push(a); }
    let corner = [(1, 1), (62, 1), (1, 62), (62, 62)][g.rng.below(4)];
    let mut by_corner: Vec<usize> = normals.iter().cloned().filter(|&r| !is_hall(g.rooms[r].r) && g.rooms[r].r.w() * g.rooms[r].r.h() >= 12).collect();
    if by_corner.is_empty() { return None; }
    by_corner.sort_by_key(|&r| { let c = &g.rooms[r].r; (c.x0 - corner.0).abs() + (c.y0 - corner.1).abs() });
    let start_room = by_corner[0];
    // distances and parents over the tree
    let mut dist = vec![-1i32; nrooms];
    let mut parent = vec![usize::MAX; nrooms];
    dist[start_room] = 0;
    let mut queue = vec![start_room];
    let mut qi = 0;
    while qi < queue.len() {
        let r = queue[qi]; qi += 1;
        for &o in &adj[r] { if dist[o] < 0 { dist[o] = dist[r] + 1; parent[o] = r; queue.push(o); } }
    }
    let exit_room = *normals.iter().filter(|&&r| r != start_room && !is_hall(g.rooms[r].r))
        .max_by_key(|&&r| (dist[r], g.rooms[r].r.w() * g.rooms[r].r.h()))?;
    if dist[exit_room] < 3 { return None; }
    let mut path = vec![exit_room];
    while *path.last().unwrap() != start_room { let p = parent[*path.last().unwrap()]; path.push(p); }
    path.reverse();

    // ---- locks: gold on the way to the exit, silver on a side room
    let edge_idx = |tree: &[(usize, usize)], a: usize, b: usize| tree.iter().position(|&(p, q)| (p == a && q == b) || (p == b && q == a)).unwrap();
    let mut locked = vec![0u8; tree.len()];
    if !secret_floor {
        let k = path.len();
        locked[edge_idx(&tree, path[k - 2], path[k - 1])] = 1;
    }
    let comp1 = { let l: Vec<bool> = locked.iter().map(|&v| v != 0).collect(); g.comp_of(0, &tree, &l) };
    let start_comp = comp1[start_room];
    let mut silver_room = None;
    if !secret_floor && !boss && floor >= 1 && comp1.iter().filter(|&&c| c == start_comp).count() >= 5 {
        let mut leaves: Vec<usize> = normals.iter().cloned().filter(|&r| adj[r].len() == 1 && r != start_room && comp1[r] == start_comp && !path.contains(&r) && !is_hall(g.rooms[r].r)).collect();
        g.rng.shuffle(&mut leaves);
        if let Some(&r) = leaves.first() {
            locked[edge_idx(&tree, r, adj[r][0])] = 2;
            silver_room = Some(r);
        }
    }
    // rooms reachable without crossing any lock, and the extra loop doors (only inside one such region)
    let lockb: Vec<bool> = locked.iter().map(|&v| v != 0).collect();
    let comp = g.comp_of(0, &tree, &lockb);
    let mut extra: Vec<((usize, usize), (i32, i32, bool))> = Vec::new();
    for &(a, b) in &pairs {
        if spots.contains_key(&(a, b)) || comp[a] != comp[b] || !g.rng.chance(if recovery { 35 } else { 72 }) { continue; }
        let cands = edges[&(a, b)].clone();
        if let Some(spot) = g.pick_door(&cands) { g.special[ix(spot.0, spot.1)] = true; extra.push(((a, b), spot)); }
    }

    // Open corridor junctions share an engine area, preserving sound propagation.
    let mut area_union: Vec<usize> = (0..nrooms).collect();
    let mut arches = Vec::new();
    if !recovery {
        for (pair, spot, lock) in tree.iter().enumerate().map(|(i, &p)| (p, spots[&p], locked[i]))
            .chain(extra.iter().map(|&(p,s)| (p,s,0))) {
            let (a,b) = pair;
            if lock == 0 && ((is_hall(g.rooms[a].r) && is_hall(g.rooms[b].r))
                || ((is_hall(g.rooms[a].r) || is_hall(g.rooms[b].r)) && g.rng.chance(45))) {
                let (ra,rb) = (find(&mut area_union,a),find(&mut area_union,b));
                area_union[ra]=rb;
                arches.push((pair,spot));
            }
        }
        for &r in &normals {
            let root=find(&mut area_union,r);
            g.rooms[r].tile=AREA0+1+normals.iter().position(|&n| n==root)? as u16;
        }
        for (l,o) in &secrets { g.rooms[*l].tile=g.rooms[o.n].tile; }
    }

    // ---- carve: walls, floors, doors, pushwalls
    for y in 0..N as i32 { for x in 0..N as i32 {
        let mut best: Option<usize> = None;
        for (dx, dy) in DIRS { let r = g.o(x + dx, y + dy); if r >= 0 { best = Some(best.map_or(r as usize, |b| b.min(r as usize))); } }
        g.p0[ix(x, y)] = best.map_or(theme.base[0], |r| g.rooms[r].wall) as u16;
    } }
    for r in 0..nrooms {
        let (tile, cells) = (g.rooms[r].tile, g.rooms[r].r.cells());
        for (x, y) in cells { g.p0[ix(x, y)] = tile; g.floorcell[ix(x, y)] = true; }
    }
    let mut door_list: Vec<(i32, i32, bool, u8)> = Vec::new();
    for (i, &(a, b)) in tree.iter().enumerate() {
        let s = spots[&(a, b)];
        if !arches.iter().any(|&(p,_)| p==(a,b)) { door_list.push((s.0,s.1,s.2,locked[i])); }
    }
    for &(p,s) in &extra { if !arches.iter().any(|&(a,_)| a==p) { door_list.push((s.0,s.1,s.2,0)); } }
    for &((a,b),(x,y,vertical)) in &arches {
        g.p0[ix(x,y)]=g.rooms[a].tile;
        g.floorcell[ix(x,y)]=true;
        let sides=if vertical { [(x-1,y),(x+1,y)] } else { [(x,y-1),(x,y+1)] };
        for (sx,sy) in sides { g.resv[ix(sx,sy)]=true; }
        // Widen open corridor intersections to two or three tiles where possible.
        for offset in [-1,1] {
            let (nx,ny)=if vertical {(x,y+offset)} else {(x+offset,y)};
            let (l,r)=if vertical {(g.o(nx-1,ny),g.o(nx+1,ny))} else {(g.o(nx,ny-1),g.o(nx,ny+1))};
            if inside(nx,ny) && g.o(nx,ny)<0 && l>=0 && r>=0 &&
                ((l as usize==a && r as usize==b) || (l as usize==b && r as usize==a)) &&
                !g.rooms[l as usize].secret && !g.rooms[r as usize].secret && !g.special[ix(nx,ny)] &&
                !(-1..=1).any(|dy| (-1..=1).any(|dx| inside(nx+dx,ny+dy) && (nx+dx,ny+dy)!=(x,y) && g.special[ix(nx+dx,ny+dy)])) {
                g.p0[ix(nx,ny)]=g.rooms[a].tile; g.floorcell[ix(nx,ny)]=true;
                let ss=if vertical {[(nx-1,ny),(nx+1,ny)]} else {[(nx,ny-1),(nx,ny+1)]};
                for (sx,sy) in ss { g.resv[ix(sx,sy)]=true; }
            }
        }
    }
    if door_list.len()>63 { return None; }
    for &(x, y, vertical, lock) in &door_list {
        g.p0[ix(x, y)] = 90 + 2 * lock as u16 + if vertical { 0 } else { 1 };
        g.floorcell[ix(x, y)] = true;
        g.doors.push(Door { x, y, vertical, lock });
        let sides = if vertical { [(x - 1, y), (x + 1, y)] } else { [(x, y - 1), (x, y + 1)] };
        for (sx, sy) in sides { g.resv[ix(sx, sy)] = true; }
    }
    for &(l, ref o) in &secrets {
        g.p1[ix(o.px, o.py)] = 98;
        g.p0[ix(o.px, o.py)] = g.rooms[o.n].wall as u16;
        let (dx, dy) = DIRS[o.d];
        let (c1, c2) = ((o.px + dx, o.py + dy), (o.px + 2 * dx, o.py + 2 * dy));
        // the cell in front of the wall must stay free, and the wall has to be able to slide into c1 and c2
        g.resv[ix(o.px - dx, o.py - dy)] = true;
        for c in [c1, c2] { g.resv[ix(c.0, c.1)] = true; g.used[ix(c.0, c.1)] = true; }
        let _ = l;
    }
    // elevator pad of the secret elevator (floor 0)
    if let Some((qx, qy, wx, wy)) = pad {
        g.p0[ix(qx, qy)] = AREA0;
        g.p0[ix(wx, wy)] = 21;
        g.special[ix(wx, wy)] = true;
        g.resv[ix(qx, qy)] = true;
        g.used[ix(qx, qy)] = true;
    }

    // ---- start
    let sr = g.rooms[start_room].r;
    let (cx, cy) = ((sr.x0 + sr.x1) / 2, (sr.y0 + sr.y1) / 2);
    // face the direction with the most open floor ahead
    let mut sdir = g.rng.below(4) as u16;
    let mut best = -1;
    for (d, &(dx, dy)) in DIRS.iter().enumerate() {
        let mut n = 0;
        while inside(cx + dx * (n + 1), cy + dy * (n + 1)) && g.o(cx + dx * (n + 1), cy + dy * (n + 1)) == start_room as i16 { n += 1; }
        if n > best || (n == best && g.rng.chance(50)) { best = n; sdir = d as u16; }
    }
    g.start = (cx, cy);
    g.put(cx, cy, 19 + sdir);
    g.resv[ix(cx, cy)] = true;

    // ---- exit
    let exit_stand;
    if boss {
        // the final room behind the gold door holds the victory trigger
        let er = g.rooms[exit_room].r;
        let (ex, ey) = ((er.x0 + er.x1) / 2, (er.y0 + er.y1) / 2);
        g.put(ex, ey, 99);
        g.resv[ix(ex, ey)] = true;
        exit_stand = (ex, ey);
    } else {
        let er = g.rooms[exit_room].r;
        let mut spots: Vec<(i32, i32, i32, i32)> = Vec::new(); // stand x, y, switch x, y
        for (x, y) in er.cells() {
            for sx in [1, -1] {
                let (wx, wy) = (x + sx, y);
                if g.o(wx, wy) >= 0 || g.o(wx+sx,wy)>=0 || !inside(wx, wy) || g.o(wx, wy - 1) >= 0 || g.o(wx, wy + 1) >= 0 { continue; }
                if g.floorcell[ix(wx,wy)] || g.near_special(wx, wy) || g.resv[ix(x, y)] || g.used[ix(x, y)] { continue; }
                spots.push((x, y, wx, wy));
            }
        }
        if spots.is_empty() { return None; }
        let (x, y, wx, wy) = spots[g.rng.below(spots.len())];
        g.p0[ix(wx, wy)] = 21;
        g.special[ix(wx, wy)] = true;
        g.resv[ix(x, y)] = true;
        exit_stand = (x, y);
    }
    g.must.push((exit_stand.0, exit_stand.1, 0));

    // ---- decorations on the walls
    for y in 1..63 { for x in 1..63 {
        let t = g.p0[ix(x, y)];
        if g.o(x, y) >= 0 || g.floorcell[ix(x,y)] || t >= 90 || t == 21 || g.near_special(x, y) || !g.rng.chance(6) { continue; }
        let floors = DIRS.iter().filter(|&&(dx, dy)| g.o(x + dx, y + dy) >= 0).count();
        if floors == 1 { g.p0[ix(x, y)] = theme.decor[g.rng.below(theme.decor.len())] as u16; }
    } }

    // ---- keys
    let all_normal = normals.clone();
    let gold_side: Vec<usize> = all_normal.iter().cloned().filter(|&r| comp[r] == comp[start_room] && Some(r) != silver_room && r != start_room).collect();
    if !boss && !secret_floor {
        let mut cands = gold_side.clone();
        cands.sort_by_key(|&r| -dist[r]);
        let take = cands.len().min(4);
        let pick = if take > 0 { cands[g.rng.below(take)] } else { return None };
        g.item(pick, 43, 3)?;
        if let Some(sr_) = silver_room {
            let mut c2: Vec<usize> = gold_side.iter().cloned().filter(|&r| r != pick).collect();
            g.rng.shuffle(&mut c2);
            let pick2 = *c2.first()?;
            g.item(pick2, 44, 3)?;
            // the silver room: loot
            let _ = sr_;
        }
    }

    // ---- patrol routes, items, enemies
    let fl = floor as i32;
    let mut have_mg = false;
    let mut have_cg = false;
    let mut patrol_rooms: Vec<(usize, i32, i32, u16)> = Vec::new(); // room, spawn x, y, direction offset
    for &r in &normals {
        if r == start_room { continue; }
        let rc = g.rooms[r].r;
        let (w, h) = (rc.w(), rc.h());
        if w >= 7 && h >= 7 && g.rng.chance(40) {
            let (ax0, ay0, ax1, ay1) = (rc.x0 + 1, rc.y0 + 1, rc.x1 - 1, rc.y1 - 1);
            let corners = [((ax0, ay0), 90u16), ((ax1, ay0), 96), ((ax1, ay1), 94), ((ax0, ay1), 92)];
            if corners.iter().all(|&((x, y), _)| !g.used[ix(x, y)]) {
                for ((x, y), code) in corners { g.put(x, y, code); }
                for x in ax0..=ax1 { for y in [ay0, ay1] { g.resv[ix(x, y)] = true; } }
                for y in ay0..=ay1 { for x in [ax0, ax1] { g.resv[ix(x, y)] = true; } }
                patrol_rooms.push((r, ax0 + 2, ay0, 0));
            }
        } else if (w == 3 && h >= 8) || (h == 3 && w >= 8) {
            if g.rng.chance(60) {
                let ok;
                if w >= h {
                    let ym = (rc.y0 + rc.y1) / 2;
                    ok = !g.used[ix(rc.x0, ym)] && !g.used[ix(rc.x1, ym)];
                    if ok { g.put(rc.x0, ym, 90); g.put(rc.x1, ym, 94); patrol_rooms.push((r, rc.x0 + 2, ym, 0)); }
                } else {
                    let xm = (rc.x0 + rc.x1) / 2;
                    ok = !g.used[ix(xm, rc.y0)] && !g.used[ix(xm, rc.y1)];
                    if ok { g.put(xm, rc.y0, 96); g.put(xm, rc.y1, 92); patrol_rooms.push((r, xm, rc.y0 + 2, 3)); }
                }
                let _ = ok;
            }
        }
    }
    // Carve architectural negative space inside chambers: solid piers,
    // thick inset corners, and short dividing walls. Keep the door approach,
    // patrol paths, keys, and special cells clear. This creates actual changes
    // in the raycast geometry, rather than merely placing decorative sprites.
    if !recovery {
        for &r in &normals {
            let rc=g.rooms[r].r;
            if r==start_room || r==exit_room || is_hall(rc) || rc.w().min(rc.h())<7 {continue;}
            let cx=(rc.x0+rc.x1)/2;let cy=(rc.y0+rc.y1)/2;
            let pattern=g.rng.below(6);
            let shape=match pattern {
                0=>continue,
                1=>Rect{x0:cx-1,y0:cy-1,x1:cx+1,y1:cy+1},
                2=>Rect{x0:rc.x0,y0:rc.y0,x1:rc.x0+2,y1:rc.y0+2},
                3=>Rect{x0:rc.x1-2,y0:rc.y1-2,x1:rc.x1,y1:rc.y1},
                4=>Rect{x0:cx,y0:rc.y0,x1:cx,y1:cy},
                _=>Rect{x0:rc.x0,y0:cy,x1:cx,y1:cy},
            };
            let cells=shape.cells();
            if cells.iter().any(|&(x,y)| (-1..=1).any(|dy| (-1..=1).any(|dx|
                inside(x+dx,y+dy) && (g.resv[ix(x+dx,y+dy)] || g.used[ix(x+dx,y+dy)] || g.special[ix(x+dx,y+dy)])))) {continue;}
            for (x,y) in cells {let i=ix(x,y);g.p0[i]=g.rooms[r].wall as u16;g.floorcell[i]=false;g.block[i]=true;}
        }
    }
    // Interior columns and short wall-like rows create cover and break up large
    // chambers. Only blocking static codes are used, and final flood-fill checks
    // reject any layout that isolates a walkable cell.
    for &r in &normals {
        let rc = g.rooms[r].r;
        if r == start_room || r == exit_room || is_hall(rc) || rc.w().min(rc.h()) < 7 { continue; }
        let pattern = g.rng.below(4);
        if pattern == 0 { continue; }
        let cx=(rc.x0+rc.x1)/2; let cy=(rc.y0+rc.y1)/2;
        let cells = match pattern {
            1 => vec![(cx-2,cy-2),(cx+2,cy-2),(cx-2,cy+2),(cx+2,cy+2)],
            2 => vec![(cx-1,cy),(cx,cy),(cx+1,cy)],
            _ => vec![(cx,cy-1),(cx,cy),(cx,cy+1)],
        };
        for (x,y) in cells {
            let i=ix(x,y);
            if !g.used[i] && !g.resv[i] && !g.block[i] { g.put(x,y,35); g.block[i]=true; }
        }
    }
    // blocking decorations along the walls of the bigger rooms
    for &r in &normals {
        let rc = g.rooms[r].r;
        if rc.w().min(rc.h()) < 5 { continue; }
        let n = (rc.w() * rc.h() / 22).min(5);
        for _ in 0..n {
            let cells: Vec<(i32, i32)> = rc.cells().into_iter().filter(|&(x, y)| rc.edge(x, y) && !g.used[ix(x, y)] && !g.resv[ix(x, y)] && !g.block[ix(x, y)]
                && !(-1..=1).any(|dy| (-1..=1).any(|dx| inside(x + dx, y + dy) && g.resv[ix(x + dx, y + dy)]))).collect();
            if cells.is_empty() { break; }
            let (x, y) = cells[g.rng.below(cells.len())];
            // barrel, table, floor lamp, column, plant, urn: all block
            let code = [24u16, 25, 26, 30, 31, 35][g.rng.below(6)];
            g.put(x, y, code);
            g.block[ix(x, y)] = true;
        }
    }
    // non-blocking decorations
    for &r in &normals {
        let rc = g.rooms[r].r;
        for _ in 0..((rc.w() * rc.h() / 30).min(3)) {
            if let Some((x, y)) = g.take_cell(r) {
                let code = [23u16, 27, 27, 37, 42, 46][g.rng.below(6)];
                g.put(x, y, code);
            }
        }
    }
    // enemies and supplies
    let pool: &[(u32, u8)] = match floor { // (weight, kind): 0 guard, 1 officer, 2 ss, 3 mutant, 4 dog
        0 | 1 => &[(70, 0), (5, 1), (25, 4)],
        2 | 3 => &[(45, 0), (25, 1), (10, 2), (20, 4)],
        4 | 5 => &[(25, 0), (25, 1), (30, 2), (5, 3), (15, 4)],
        6 | 7 => &[(15, 0), (20, 1), (35, 2), (20, 3), (10, 4)],
        8 => &[(10, 0), (30, 1), (40, 2), (20, 3)],
        _ => &[(60, 0), (40, 4)],
    };
    let total_w: u32 = pool.iter().map(|p| p.0).sum();
    let mut patrols_used = std::collections::BTreeSet::new();
    for &r in &normals {
        let rc = g.rooms[r].r;
        let area = rc.w() * rc.h();
        let treasure_room = Some(r) == silver_room;
        if r != start_room {
            let mut n = (area as f32 / 55.0 * (0.8 + 0.08 * fl as f32)) as i32 + g.rng.range(0, 1);
            if secret_floor { n = (n * 2 / 3).max(1); }
            if treasure_room { n = n.max(2); }
            if is_hall(rc) { n = (n / 2).max(1); }
            else if area >= 65 && g.rng.chance(30) { n += 2; }
            else if g.rng.chance(18) { n = 0; }
            for _ in 0..n {
                let mut roll = g.rng.below(total_w as usize) as u32;
                let mut kind = 0;
                for &(wt, k) in pool { if roll < wt { kind = k; break; } roll -= wt; }
                let tier = { let t = g.rng.below(100); if t < 50 { 0 } else if t < 80 { 1 } else { 2 } };
                let dir = g.rng.below(4) as u16;
                let patrol_here = patrol_rooms.iter().find(|p| p.0 == r && !patrols_used.contains(&r));
                if let Some(&(pr, px, py, pd)) = patrol_here.filter(|_| g.rng.chance(55) || kind == 4) {
                    if !g.used[ix(px, py)] {
                        let base: u16 = match kind { 0 => 112, 1 => 120, 2 => 130, 3 => 220, _ => 138 };
                        let step: u16 = if kind == 3 { 18 } else { 36 };
                        g.put(px, py, base + pd + step * tier as u16);
                        patrols_used.insert(pr);
                        continue;
                    }
                }
                if kind == 4 { kind = 0; }
                let Some((x, y)) = g.take_cell(r) else { break };
                let base: u16 = match kind { 0 => 108, 1 => 116, 2 => 126, _ => 216 };
                let step: u16 = if kind == 3 { 18 } else { 36 };
                g.put(x, y, base + dir + step * tier as u16);
                if (kind == 0 || kind == 1) && g.rng.chance(20) { g.p0[ix(x, y)] = 106; }
            }
        }
        // supplies
        if g.rng.chance(45) { g.item(r, 49, 0); }
        if g.rng.chance(30 + fl as u32) { let c = if g.rng.chance(60) { 47 } else { 48 }; g.item(r, c, 0); }
        if g.rng.chance(35) || secret_floor || treasure_room {
            let roll = g.rng.below(100);
            g.item(r, if roll < 60 { 52 } else if roll < 85 { 53 } else if roll < 95 { 54 } else { 55 }, 0);
            if treasure_room { for _ in 0..3 { let c = 53 + g.rng.below(3) as u16; g.item(r, c, 0); } }
            if secret_floor { for _ in 0..3 { let c = 52 + g.rng.below(4) as u16; g.item(r, c, 0); } }
        }
        if g.rng.chance(8) { g.item(r, 29, 0); }
    }
    // weapons: a machine gun early, a chain gun from the middle of the episode
    let mut weapon_rooms: Vec<usize> = normals.iter().cloned().filter(|&r| r != start_room).collect();
    g.rng.shuffle(&mut weapon_rooms);
    if floor >= 1 && !have_mg { if let Some(&r) = weapon_rooms.first() { g.item(r, 50, 0); have_mg = true; } }
    if (floor >= 3 || (floor >= 2 && g.rng.chance(40))) && !boss && !have_cg { if let Some(&r) = weapon_rooms.get(1) { g.item(r, 51, 0); have_cg = true; } }
    let _ = (have_mg, have_cg);
    if boss {
        // Hans waits in the room in front of the gold door; guards around him
        let pre = path[path.len() - 2];
        let rc = g.rooms[pre].r;
        let (bx, by) = ((rc.x0 + rc.x1) / 2, (rc.y0 + rc.y1) / 2);
        let (bx, by) = if g.used[ix(bx, by)] || g.resv[ix(bx, by)] || g.block[ix(bx, by)] { g.take_cell(pre)? } else { (bx,by) };
        g.put(bx, by, 214);
        g.must.push((bx, by, 1));
        for _ in 0..4 { if let Some((x, y)) = g.take_cell(pre) { let d = g.rng.below(4) as u16; g.put(x, y, 126 + d); } }
    }
    // loot and rewards inside the secret rooms
    for (i, (l, o)) in secrets.iter().enumerate() {
        let (dx, dy) = DIRS[o.d];
        let c1 = (o.px + dx, o.py + dy);
        let c2 = (o.px + 2 * dx, o.py + 2 * dy);
        let cells: Vec<(i32, i32)> = g.rooms[*l].r.cells().into_iter().filter(|&(x, y)| (x, y) != c1 && (x, y) != c2 && !g.used[ix(x, y)]).collect();
        let is_pad_room = pad.map_or(false, |p| g.o(p.0, p.1) == *l as i16);
        if is_pad_room { continue; }
        let mut cells = cells;
        g.rng.shuffle(&mut cells);
        let reward: &[u16] = if i == 0 && floor >= 2 { &[56, 52, 53, 54] } else { &[52, 53, 54, 55, 49, 48] };
        for (k, &(x, y)) in cells.iter().take(5).enumerate() {
            let code = if k == 0 && g.rng.chance(40) { 56 } else { reward[g.rng.below(reward.len())] };
            g.put(x, y, code);
        }
    }
    // pad room: a little something next to the elevator is not needed; keep it clean
    for (_x, _y, _locks) in g.must.clone() { }

    // ---- validate
    if !g.valid(&door_list) { return None; }
    // The gold door must actually gate the exit, not merely exist on the map.
    if !secret_floor && g.reach(1)[ix(exit_stand.0,exit_stand.1)] {return None;}
    // Pushwall geometry must allow access to every reward and the secret
    // elevator after the wall moves two tiles. The stopped wall remains solid.
    for (l,o) in &secrets {
        let (dx,dy)=DIRS[o.d];
        let first=(o.px+dx,o.py+dy);
        let stop=(o.px+2*dx,o.py+2*dy);
        let mut seen=vec![false;N*N];
        let mut todo=vec![first];seen[ix(first.0,first.1)]=true;
        while let Some((x,y))=todo.pop() {
            for (vx,vy) in DIRS {
                let q=(x+vx,y+vy);
                if q==stop || g.o(q.0,q.1)!=*l as i16 {continue;}
                let i=ix(q.0,q.1);
                if !seen[i] && !g.block[i] {seen[i]=true;todo.push(q);}
            }
        }
        for (x,y) in g.rooms[*l].r.cells() {
            let i=ix(x,y);
            if (g.p1[i]!=0 || g.p0[i]==AREA0) && !seen[i] {return None;}
        }
    }
    let name = if recovery { format!("Infinite {} (recovery)", floor+1) } else { format!("Infinite {}", floor + 1) };
    let (p0, p1) = (g.p0, g.p1);
    Some(MapData { name, width: N, height: N, planes: [p0, p1, vec![0; N * N]], zones: Vec::new(), floors: Vec::new() })
}

impl Gen<'_> {
    /// Flood fill from the start. `locks` is a bit set of the lock levels (1 = gold, 2 = silver) that may not be crossed.
    fn reach(&self, locks: u8) -> Vec<bool> {
        let mut seen = vec![false; N * N];
        let mut lock_at = vec![0u8; N * N];
        for d in &self.doors { lock_at[ix(d.x, d.y)] = d.lock; }
        let mut stack = vec![self.start];
        seen[ix(self.start.0, self.start.1)] = true;
        while let Some((x, y)) = stack.pop() {
            for (dx, dy) in DIRS {
                let (nx, ny) = (x + dx, y + dy);
                if !inside(nx, ny) { continue; }
                let i = ix(nx, ny);
                if seen[i] || !self.floorcell[i] || self.block[i] { continue; }
                let l = lock_at[i];
                if l != 0 && locks & l != 0 { continue; }
                seen[i] = true;
                stack.push((nx, ny));
            }
        }
        seen
    }

    fn valid(&self, doors: &[(i32, i32, bool, u8)]) -> bool {
        let _ = doors;
        let open = self.reach(0);
        // every cell of every normal room is reachable (blocking decorations hug the walls and never seal anything off)
        let mut total = 0;
        let mut reached = 0;
        for r in self.rooms.iter().filter(|r| !r.secret) {
            for (x, y) in r.r.cells() { if self.block[ix(x, y)] { continue; } total += 1; if open[ix(x, y)] { reached += 1; } }
        }
        if reached != total { return false; }
        for d in &self.doors { if !open[ix(d.x, d.y)] { return false; } }
        // the cell in front of every pushwall is reachable
        for (i, &(px, py)) in self.pushes.iter().enumerate() {
            let _ = i;
            let ok = DIRS.iter().any(|&(dx, dy)| inside(px - dx, py - dy) && open[ix(px - dx, py - dy)] && self.o(px + dx, py + dy) >= 0 && self.rooms[self.o(px + dx, py + dy) as usize].secret);
            if !ok { return false; }
        }
        for &(x, y, locks) in &self.must {
            let seen = if locks == 0 { &open } else { &self.reach(locks) };
            if !seen[ix(x, y)] { return false; }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(m: &MapData, plane: usize, f: impl Fn(u16) -> bool) -> usize { m.planes[plane].iter().filter(|&&v| f(v)).count() }

    #[test]
    fn every_floor_is_playable_for_many_seeds() {
        for seed in 1..=60u64 {
            for floor in 0..10 {
                let m = generate(seed, floor).unwrap();
                assert!(!m.name.contains("plain"), "seed {seed} floor {floor}: fell back");
                assert_eq!((m.width, m.height), (64, 64));
                assert_eq!(count(&m, 1, |v| (19..=22).contains(&v)), 1, "seed {seed} floor {floor}: one start");
                let areas: std::collections::BTreeSet<u16> = m.planes[0].iter().cloned().filter(|&v| v > 107 && v < 107 + 37).collect();
                assert!(areas.len() >= 6 && areas.len() <= 36, "seed {seed} floor {floor}: {} areas", areas.len());
                if floor == 8 {
                    assert_eq!(count(&m, 1, |v| v == 99), 1, "boss floor has the victory trigger");
                    assert_eq!(count(&m, 1, |v| v == 214), 1, "and Hans");
                } else {
                    assert!(count(&m, 0, |v| v == 21) >= 1, "seed {seed} floor {floor}: elevator");
                }
                if floor == 0 { assert!(count(&m, 0, |v| v == 107) == 1, "seed {seed}: secret elevator pad"); }
                if (1..8).contains(&floor) || floor == 0 { assert_eq!(count(&m, 1, |v| v == 43), 1, "seed {seed} floor {floor}: gold key"); }
                assert!(count(&m, 0, |v| (92..=93).contains(&v)) >= 1 || floor == 9, "seed {seed} floor {floor}: gold door");
                // every wall texture exists in the shareware data
                assert!(m.planes[0].iter().all(|&v| v >= 107 || (90..=101).contains(&v) || v == 106 || (1..=28).contains(&v)), "seed {seed} floor {floor}: odd tile");
                assert!(count(&m, 1, |v| (108..=259).contains(&v)) >= if floor == 9 { 3 } else { 10 }, "seed {seed} floor {floor}: enemies");
            }
        }
    }

    #[test]
    fn solid_first_layouts_leave_stone_and_connected_footprints() {
        for seed in 0..128 {
            let mut rng=Rng(seed);
            let rooms=partition(&mut rng,1);
            assert!(rooms.len()<=MAX_ROOMS);
            let area:i32=rooms.iter().map(|r|r.w()*r.h()).sum();
            assert!(area<=2450);
            for (i,&r) in rooms.iter().enumerate() {
                assert!(inside(r.x0,r.y0)&&inside(r.x1,r.y1));
                assert!(rooms[..i].iter().all(|&q|separated(q,r)));
                if i>0 {assert!(rooms[..i].iter().any(|&q|frontage(q,r)>=2));}
            }
        }
    }

    #[test]
    fn generated_maps_retain_large_solid_masses() {
        for seed in 1..=30u64 {
            let m=generate(seed,2).unwrap();
            assert!(!m.name.contains("recovery") && !m.name.contains("plain"),"seed {seed}: recovery");
            let solid=|x:usize,y:usize| (1..=28).contains(&m.planes[0][y*N+x]);
            let mass=(1..=56).any(|y| (1..=56).any(|x|
                (y..y+7).all(|yy|(x..x+7).all(|xx|solid(xx,yy)))));
            assert!(mass,"seed {seed}: missing solid mass");
            let walls=count(&m,0,|v|(1..=28).contains(&v));
            assert!(walls>=1500,"seed {seed}: too little solid stone");
        }
    }

    #[test]
    fn generation_is_deterministic_and_varies() {
        let a = generate(7, 3).unwrap();
        let b = generate(7, 3).unwrap();
        assert!(a.planes[0] == b.planes[0] && a.planes[1] == b.planes[1]);
        let c = generate(8, 3).unwrap();
        assert!(a.planes[0] != c.planes[0]);
        let d = generate(7, 4).unwrap();
        assert!(a.planes[0] != d.planes[0]);
        assert!(generate(7, 10).is_none());
    }

    #[test]
    fn levels_load_and_run_in_the_engine() {
        for seed in [3u64, 99, 12345] {
            for floor in 0..10 {
                let m = generate(seed, floor).unwrap();
                let mut lv = crate::game::Level::new(m, floor).unwrap();
                assert!(lv.stats.kill_total > 0 || floor == 9);
                for _ in 0..300 { lv.tics = 3; lv.run_actors(); }
            }
        }
    }

    #[test]
    #[ignore]
    fn dump_ascii() {
        let (seed, floor) = (std::env::var("S").ok().and_then(|v| v.parse().ok()).unwrap_or(5u64), std::env::var("F").ok().and_then(|v| v.parse().ok()).unwrap_or(1usize));
        let m = generate(seed, floor).unwrap();
        for y in 0..64 { let mut l = String::new(); for x in 0..64 {
            let (a, b) = (m.planes[0][y * 64 + x], m.planes[1][y * 64 + x]);
            l.push(match (a, b) {
                (_, 19..=22) => '@', (_, 98) => 'P', (_, 99) => 'V', (_, 214) => 'B', (_, 43) => 'K', (_, 44) => 'k',
                (_, 108..=259) => 'e', (_, 90..=101) => '^', (_, 52..=56) => '$', (21, _) => 'E', (107, _) => 'X',
                (90..=91, _) => '|', (92..=93, _) => 'G', (94..=95, _) => 'S', (1..=89, _) => '#', (_, _) => '.',
            }); } println!("{l}"); }
    }
}
