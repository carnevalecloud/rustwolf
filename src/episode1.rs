//! The Episode 1 Revisited mod: additions made to the original maps as they are loaded. Nothing from the original
//! maps is stored here, only what changes.
//!
//! Level 1 gains a courtyard, cut out of unused rock north of the base, with a door into the west rooms and another
//! into the east wing.
use crate::assets::MapData;
use crate::game::{AREATILE, MAPSIZE};
use crate::world::zone;

/// Area code of the courtyard's floor (level 1 does not use it).
pub const YARD: u16 = 130;
/// The two ways in: doors in the courtyard's south walls.
pub const DOORS: [(usize, usize); 2] = [(13, 13), (55, 28)];
/// A door that is passed north to south.
const DOOR: u16 = 91;

/// (left, top, right, bottom), all inclusive.
type Rect = (usize, usize, usize, usize);
/// Open ground: the west arm, the north walk, the east yard and the way down to the east door.
const GROUND: [Rect; 4] = [(12, 3, 16, 12), (12, 2, 60, 6), (47, 3, 60, 25), (53, 26, 57, 27)];
/// Rock left standing in the open: pillars along the north walk and a bunker in the east yard.
const BLOCKS: [Rect; 6] = [(20, 3, 21, 3), (30, 3, 31, 3), (40, 3, 41, 3), (49, 11, 51, 16), (58, 9, 58, 9), (58, 17, 58, 17)];
/// The stone path from door to door.
const PATH: [Rect; 3] = [(13, 5, 14, 12), (13, 5, 55, 6), (54, 5, 55, 27)];

/// (map value, x, y) for the object plane. Scenery is 23 + its sprite number.
const OBJECTS: &[(u16, usize, usize)] = &[
    // potted trees
    (31, 12, 3), (31, 16, 3), (31, 12, 8), (31, 16, 8), (31, 18, 2), (31, 26, 2), (31, 34, 2), (31, 44, 2),
    (31, 60, 2), (31, 60, 8), (31, 47, 8), (31, 60, 13), (31, 47, 19), (31, 60, 19), (31, 47, 25), (31, 60, 25),
    // green barrels
    (24, 23, 2), (24, 24, 2), (24, 47, 11), (24, 47, 12), (24, 52, 16),
    // columns and lamps by the doors
    (30, 12, 12), (30, 14, 12), (30, 54, 27), (30, 56, 27), (26, 15, 7), (26, 53, 7), (26, 57, 23),
    // puddles
    (23, 28, 4), (23, 45, 4), (23, 57, 12), (23, 50, 23),
    // food, first aid and ammunition
    (47, 47, 3), (48, 48, 14), (49, 36, 2), (49, 37, 2), (49, 59, 9),
    // standing guards (108 east, 109 north, 110 west, 111 south; 144 and up only on the harder skills)
    (110, 26, 5), (111, 36, 3), (110, 46, 5), (109, 59, 15), (108, 48, 9),
    (146, 34, 6), (145, 56, 22),
    // a dog walking a loop (138 = heading east) and the arrows that turn it (90 east, 92 north, 94 west, 96 south)
    (138, 50, 19), (96, 59, 19), (94, 59, 24), (92, 48, 24), (90, 48, 19),
];

fn tiles((left, top, right, bottom): Rect) -> impl Iterator<Item = (usize, usize)> {
    (top..=bottom).flat_map(move |y| (left..=right).map(move |x| (x, y)))
}

fn inside(rects: &[Rect], x: usize, y: usize) -> bool { rects.iter().any(|&(l, t, r, b)| (l..=r).contains(&x) && (t..=b).contains(&y)) }

fn yard() -> impl Iterator<Item = (usize, usize)> {
    GROUND.iter().flat_map(|&r| tiles(r)).filter(|&(x, y)| !inside(&BLOCKS, x, y))
}

/// Adds the courtyard to level 1. Returns false, leaving the map alone, if it is not the map this was drawn for.
pub fn apply(map: &mut MapData) -> bool {
    if map.width != MAPSIZE || map.height != MAPSIZE { return false; }
    let at = |x: usize, y: usize| y * MAPSIZE + x;
    let original = map.planes[0].clone();
    let secret = |i: usize| map.planes[1][i] == 98;
    let is_wall = |i: usize| original[i] < 90;
    // the ground must be solid rock that touches no room, door or push wall, and both doors must open into a room
    let sealed = yard().all(|(x, y)| {
        [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].into_iter().all(|(x, y)| is_wall(at(x, y)) && !secret(at(x, y)))
    });
    let doors_fit = DOORS.iter().all(|&(x, y)| is_wall(at(x, y)) && original[at(x, y + 1)] >= AREATILE && is_wall(at(x - 1, y)) && is_wall(at(x + 1, y)));
    if !sealed || !doors_fit { return false; }

    map.zones = vec![zone::INSIDE; MAPSIZE * MAPSIZE];
    for (x, y) in yard() {
        map.planes[0][at(x, y)] = YARD;
        map.planes[1][at(x, y)] = 0;
        map.zones[at(x, y)] = if inside(&PATH, x, y) { zone::PAVED } else { zone::GRASS };
    }
    for (x, y) in DOORS { map.planes[0][at(x, y)] = DOOR; }
    // stone walls with a few flags and eagles, leaving alone any wall that can also be seen from indoors
    for y in 1..MAPSIZE - 1 {
        for x in 1..MAPSIZE - 1 {
            let i = at(x, y);
            if !is_wall(i) || map.planes[0][i] == YARD || DOORS.contains(&(x, y)) { continue; }
            let by_yard = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].into_iter().any(|(x, y)| map.planes[0][at(x, y)] == YARD);
            let by_room = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].into_iter().any(|(x, y)| original[at(x, y)] >= 90);
            if by_yard && !by_room {
                map.planes[0][i] = match (x * 5 + y * 3) % 13 { 0 => 3, 7 => 6, 3 | 9 => 2, _ => 1 };
            }
        }
    }
    for &(value, x, y) in OBJECTS { map.planes[1][at(x, y)] = value; }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_stand_on_open_ground() {
        for &(value, x, y) in OBJECTS {
            assert!(yard().any(|t| t == (x, y)), "object {value} at {x},{y} is in a wall");
            assert_eq!(OBJECTS.iter().filter(|o| (o.1, o.2) == (x, y)).count(), 1, "two objects at {x},{y}");
        }
    }

    #[test]
    fn courtyard_fits_level_one_and_links_both_doors() {
        let Some(dir) = crate::find_data_dir().or_else(|| std::env::var_os("WOLF3D_DATA").map(Into::into)) else { return };
        let ext = crate::assets::detect_extension(&dir).unwrap();
        let mut map = crate::assets::Maps::load(&dir, &ext).unwrap().load_map(0).unwrap();
        assert!(apply(&mut map), "the courtyard does not fit this level 1");
        let lv = crate::game::Level::new(map, 0).unwrap();
        // walking from one door reaches the other without leaving the courtyard
        let open = |x: usize, y: usize| lv.restart_map.planes[0][y * MAPSIZE + x] == YARD && !matches!(lv.actorat[x][y], crate::game::Blocker::Static);
        let ((ax, ay), (bx, by)) = (DOORS[0], DOORS[1]);
        let mut seen = std::collections::HashSet::from([(ax, ay - 1)]);
        let mut todo = vec![(ax, ay - 1)];
        while let Some((x, y)) = todo.pop() {
            for (x, y) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if open(x, y) && seen.insert((x, y)) { todo.push((x, y)); }
            }
        }
        assert!(seen.contains(&(bx, by - 1)));
    }
}
