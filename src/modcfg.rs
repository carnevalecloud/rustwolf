//! Mod support: `--mod <name>` (or `$WOLF_MOD`) selects a folder `mods/<name>/` containing an optional
//! `mod.toml` (gameplay values) and optional replacement data files (VSWAP, GAMEMAPS, MAPHEAD, VGA*, AUDIO*)
//! that are used instead of the base game's files. Saves and high scores are kept per mod.
//! With no mod selected every value is the original game's.
//!
//! Several mods can be on at once; their values are merged (percentages multiply, lives and starting ammo take the
//! lowest value, on/off options are on if any mod turns them on, anything else takes the last mod's value).
//! The mods that ship with the game (Hardcore, Minimap, Randomizer and others) are built into the program, so they work
//! everywhere, including Android. A folder in `mods/` with the same name replaces a built-in mod. The Mods screen
//! in the title menu switches mods at runtime and remembers the choice (`mod.txt`); `--mod` overrides it.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

/// Mods that are part of the program: (name, mod.toml).
const BUILTIN: [(&str, &str); 7] = [
    ("hardcore", include_str!("../mods/hardcore/mod.toml")),
    ("minimap", include_str!("../mods/minimap/mod.toml")),
    ("randomizer", include_str!("../mods/randomizer/mod.toml")),
    ("infinite", include_str!("../mods/infinite/mod.toml")),
    ("autofire", include_str!("../mods/autofire/mod.toml")),
    ("textures", include_str!("../mods/textures/mod.toml")),
    ("episode1", include_str!("../mods/episode1/mod.toml")),
];

/// Data files a mod folder can replace.
const DATA_STEMS: [&str; 8] = ["VSWAP", "GAMEMAPS", "MAPHEAD", "VGAGRAPH", "VGAHEAD", "VGADICT", "AUDIOT", "AUDIOHED"];

#[derive(Debug, Clone)]
pub struct Mod {
    /// Names of the enabled mods in list order (empty = the original game).
    pub names: Vec<String>,
    /// `names` joined with '+': the key for saved games and high scores ("" for the original game).
    pub name: String,
    pub title: String,
    pub description: String,
    /// Enemy starting hit points, percent of the original.
    pub enemy_health_pct: i32,
    /// Damage dealt to the player, percent of the original.
    pub enemy_damage_pct: i32,
    /// Health restored by food, medkits etc., percent of the original.
    pub health_pickup_pct: i32,
    /// Ammo from clips and weapons, percent of the original.
    pub ammo_pickup_pct: i32,
    /// Lives at the start of a game (the original starts with 3).
    pub lives: i32,
    /// Most lives the player can hold (the original allows 9).
    pub max_lives: i32,
    /// Ammo at the start of a game (the original starts with 8).
    pub start_ammo: i32,
    /// Draw a minimap over the 3D view (Tab toggles it).
    pub minimap: bool,
    /// Minimap window width in tiles (odd, 9-41).
    pub minimap_tiles: i32,
    /// Minimap shows enemies on explored tiles.
    pub minimap_enemies: bool,
    /// Minimap shows the whole level instead of only what the player has seen.
    pub minimap_reveal_all: bool,
    /// Replace every enemy from the map with a random type.
    pub randomizer: bool,
    /// Fixed shuffle (same enemies every game); 0 picks a new one for each new game.
    pub randomizer_seed: u64,
    /// Randomized enemies may be dogs (patrols only; there are no standing dogs).
    pub randomizer_dogs: bool,
    /// Randomized enemies may be mutants.
    pub randomizer_mutants: bool,
    /// Generate every level of the episode instead of loading the original maps.
    pub infinite: bool,
    /// Fixed episode (same levels every game); 0 builds a new one for each new game.
    pub infinite_seed: u64,
    /// Automatically fire when an enemy is centered and unobstructed.
    pub autofire: bool,
    /// Texture the floor and ceiling instead of filling them with one colour each.
    pub textured_floors: bool,
    /// Play episode 1 with the additions in `episode1.rs`.
    pub episode1: bool,
}

impl Default for Mod {
    fn default() -> Self {
        Mod { names: Vec::new(), name: String::new(), title: String::new(), description: String::new(), enemy_health_pct: 100, enemy_damage_pct: 100,
              health_pickup_pct: 100, ammo_pickup_pct: 100, lives: 3, max_lives: 9, start_ammo: 8,
              minimap: false, minimap_tiles: 21, minimap_enemies: false, minimap_reveal_all: false,
              randomizer: false, randomizer_seed: 0, randomizer_dogs: true, randomizer_mutants: true, infinite: false, infinite_seed: 0, autofire: false, textured_floors: false, episode1: false }
    }
}

static CURRENT: RwLock<Option<&'static Mod>> = RwLock::new(None);
static PLAIN: OnceLock<Mod> = OnceLock::new();
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
/// Folders whose replacement data files were loaded at startup (fixed for the run).
static DATA_OVERLAY: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// The active mod; the plain game until a mod is chosen.
pub fn get() -> &'static Mod {
    let cur = *CURRENT.read().unwrap();
    cur.unwrap_or_else(|| PLAIN.get_or_init(Mod::default))
}

fn set(m: Mod) {
    // a few hundred bytes per switch; mods are switched by hand, so leaking keeps `get()` a plain reference
    *CURRENT.write().unwrap() = Some(Box::leak(Box::new(m)));
}

/// `n`-th positional command-line argument (1-based), ignoring `--mod <name>`.
pub fn positional(n: usize) -> Option<String> {
    let mut args = std::env::args().skip(1);
    let mut i = 0;
    while let Some(a) = args.next() {
        if a == "--mod" { args.next(); continue; }
        if a.starts_with("--mod=") { continue; }
        i += 1;
        if i == n { return Some(a); }
    }
    None
}

fn requested() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--mod" { return args.next(); }
        if let Some(v) = a.strip_prefix("--mod=") { return Some(v.to_string()); }
    }
    std::env::var("WOLF_MOD").ok().filter(|s| !s.is_empty())
}

fn mod_roots(data_dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("mods"), data_dir.join("mods"), crate::platform::user_dir().join("mods")];
    roots.extend(crate::platform::data_dirs().into_iter().map(|d| d.join("mods")));
    roots
}

fn valid_name(name: &str) -> bool { !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.') }

fn find_mod_dir(name: &str, data_dir: &Path) -> Option<PathBuf> {
    if !valid_name(name) { return None; }
    mod_roots(data_dir).into_iter().map(|r| r.join(name)).find(|p| p.is_dir())
}

fn has_data_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(false, |rd| rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_uppercase();
        DATA_STEMS.iter().any(|s| n.starts_with(&format!("{}.", s)))
    }))
}

/// One mod as found on disk or built in, before merging.
struct Source { name: String, title: String, description: String, dir: Option<PathBuf>, pairs: Vec<(String, String)> }

/// Loads a mod by name: a folder in `mods/` first, then a built-in one.
fn source(name: &str) -> Result<Source, String> {
    let data_dir = DATA_DIR.get().cloned().unwrap_or_default();
    let (dir, text) = if let Some(dir) = find_mod_dir(name, &data_dir) {
        let t = std::fs::read_to_string(dir.join("mod.toml")).unwrap_or_default();
        (Some(dir), t)
    } else if let Some((_, text)) = BUILTIN.iter().find(|(n, _)| *n == name) {
        (None, text.to_string())
    } else {
        return Err(format!("mod '{}' not found (built-in mods: {}; folders are searched in mods/ next to the game, the data folder and the user folder)",
            name, BUILTIN.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")));
    };
    let pairs = parse_pairs(&text)?;
    let get = |k: &str| pairs.iter().rev().find(|(pk, _)| pk == k).map(|(_, v)| v.clone());
    Ok(Source { name: name.to_string(), title: get("title").unwrap_or_else(|| name.to_string()), description: get("description").unwrap_or_default(), dir, pairs })
}

/// A mod offered on the Mods screen.
#[derive(Clone, Debug)]
pub struct ModInfo { pub name: String, pub title: String, pub description: String }

/// Built-in mods plus the mod folders found on disk (a folder replaces a built-in mod of the same name).
pub fn list() -> Vec<ModInfo> {
    let data_dir = DATA_DIR.get().cloned().unwrap_or_default();
    let mut names: Vec<String> = BUILTIN.iter().map(|b| b.0.to_string()).collect();
    for root in mod_roots(&data_dir) {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        let mut found: Vec<String> = rd.flatten().filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| valid_name(n) && (root.join(n).join("mod.toml").exists() || has_data_files(&root.join(n)))).collect();
        found.sort();
        for n in found { if !names.contains(&n) { names.push(n); } }
    }
    names.into_iter().filter_map(|n| source(&n).ok()).map(|m| ModInfo { name: m.name, title: m.title, description: m.description }).collect()
}

/// Names in list order, without duplicates, so the same combination always has the same name and save folder.
fn canonical(names: &[String]) -> Vec<String> {
    let order: Vec<String> = list().into_iter().map(|m| m.name).collect();
    let mut v: Vec<String> = names.iter().filter(|n| valid_name(n)).cloned().collect();
    v.sort_by_key(|n| order.iter().position(|o| o == n).unwrap_or(usize::MAX));
    v.dedup();
    v
}

/// Merges the named mods into one effective set of values (see the module docs for the rules).
fn build(names: &[String]) -> Result<(Mod, Vec<PathBuf>), String> {
    let names = canonical(names);
    let mut m = Mod::default();
    let mut seen = std::collections::HashSet::new();
    let mut dirs = Vec::new();
    let mut titles = Vec::new();
    let mut description = String::new();
    for n in &names {
        let src = source(n)?;
        for (k, v) in &src.pairs { apply(&mut m, &mut seen, k, v)?; }
        if let Some(d) = src.dir.filter(|d| has_data_files(d)) { dirs.push(d); }
        titles.push(src.title);
        description = src.description;
    }
    m.lives = m.lives.min(m.max_lives);
    m.name = names.join("+");
    m.title = titles.join(" + ");
    m.description = if names.len() == 1 { description } else { String::new() };
    m.names = names;
    Ok((m, dirs))
}

/// A choice made during a game: it takes effect at the next New Game, so a level never changes rules half way.
static PENDING: RwLock<Option<Vec<String>>> = RwLock::new(None);

pub fn set_pending(names: Vec<String>) { *PENDING.write().unwrap() = Some(names); }
pub fn take_pending() -> Option<Vec<String>> { PENDING.write().unwrap().take() }

/// What the Mods screen shows as on: the pending choice if there is one, else the mods in effect.
pub fn selected_names() -> Vec<String> { PENDING.read().unwrap().clone().unwrap_or_else(|| get().names.clone()) }

fn choice_path() -> PathBuf { crate::platform::user_dir().join("mod.txt") }

/// The saved choice: one mod name per line (a single name on one line in older versions).
fn saved_choice() -> Vec<String> {
    std::fs::read_to_string(choice_path()).map(|s| s.split(|c: char| c == '\n' || c == ',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()).unwrap_or_default()
}

fn save_choice(names: &[String]) {
    let _ = std::fs::create_dir_all(crate::platform::user_dir());
    let _ = std::fs::write(choice_path(), names.join("\n"));
}

/// Turns exactly `names` on (empty = the original game) and remembers the choice. Returns true when the selection
/// brings replacement data files that differ from the ones loaded at startup, so the game has to be restarted.
pub fn activate(names: &[String]) -> Result<bool, String> {
    let (m, dirs) = build(names)?;
    *PENDING.write().unwrap() = None;
    let restart = dirs != *DATA_OVERLAY.get().map(|v| v.as_slice()).unwrap_or(&[]);
    save_choice(&m.names);
    set(m);
    reroll_seed();
    Ok(restart)
}

static RUN_SEED: AtomicU64 = AtomicU64::new(1);

/// Seed of the current game's enemy shuffle: the mod's fixed seed, or a fresh one per game.
pub fn randomizer_seed() -> u64 { RUN_SEED.load(Ordering::Relaxed) }

/// Restores the seed of a loaded saved game.
pub fn set_seed(seed: u64) { RUN_SEED.store(seed, Ordering::Relaxed); }

/// Starts a new shuffle (call at the start of each new game).
pub fn reroll_seed() {
    let m = get();
    if !m.randomizer && !m.infinite { return; }
    let fixed = if m.infinite { m.infinite_seed } else { m.randomizer_seed };
    let seed = if fixed != 0 { fixed } else {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        (t % 999_999_999).max(1)
    };
    RUN_SEED.store(seed, Ordering::Relaxed);
    let key = if m.infinite { "infinite_seed" } else { "randomizer_seed" };
    println!("Game seed: {} (set {} = {} in mod.toml to replay it)", seed, key, seed);
}

/// Index into the enemy pool for one spawn tile: deterministic in (seed, map, tile), independent of the game's RNG.
pub fn pick_index(seed: u64, map: usize, x: usize, y: usize, pool: usize) -> usize {
    let mut z = seed ^ ((map as u64) << 48) ^ ((x as u64) << 40) ^ ((y as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z % pool.max(1) as u64) as usize
}

/// Picks the mods at startup: `--mod a,b` / `$WOLF_MOD` (`none` = the original game), else the choice saved from the
/// Mods screen. Call once, after the data directory is known.
pub fn init(data_dir: &Path) -> Result<(), String> {
    let _ = DATA_DIR.set(data_dir.to_path_buf());
    let (m, dirs) = match requested() {
        Some(r) => {
            let names: Vec<String> = r.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && n != "none" && n != "original").collect();
            build(&names)?
        }
        None => build(&saved_choice()).unwrap_or_else(|e| { eprintln!("saved mods ignored: {}", e); (Mod::default(), Vec::new()) }),
    };
    if !m.names.is_empty() { println!("Mods: {}", m.title); }
    let _ = DATA_OVERLAY.set(dirs);
    set(m);
    reroll_seed();
    Ok(())
}

/// Reads `key = value` lines (`#` starts a comment) without interpreting them.
fn parse_pairs(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        let (k, v) = line.split_once('=').ok_or_else(|| format!("mod.toml line {}: expected key = value", n + 1))?;
        out.push((k.trim().to_string(), v.trim().trim_matches('"').to_string()));
    }
    Ok(out)
}

/// Applies one setting. `seen` holds the keys earlier mods already set, which decides how values combine.
fn apply(m: &mut Mod, seen: &mut std::collections::HashSet<String>, k: &str, v: &str) -> Result<(), String> {
    let first = seen.insert(k.to_string());
    let num = || v.parse::<i32>().map_err(|_| format!("mod.toml: '{}' needs a whole number", k));
    let flag = || match v { "true" => Ok(true), "false" => Ok(false), _ => Err(format!("mod.toml: '{}' needs true or false", k)) };
    // percentages multiply; lives and ammo take the lowest value any mod asks for
    let mul = |cur: i32, new: i32| (cur * new / 100).clamp(0, 1000);
    let low = |cur: i32, new: i32| if first { new } else { cur.min(new) };
    match k {
        "title" | "description" => {}
        "enemy_health_pct" => m.enemy_health_pct = mul(m.enemy_health_pct, num()?.clamp(1, 1000)).max(1),
        "enemy_damage_pct" => m.enemy_damage_pct = mul(m.enemy_damage_pct, num()?.clamp(0, 1000)),
        "health_pickup_pct" => m.health_pickup_pct = mul(m.health_pickup_pct, num()?.clamp(0, 1000)),
        "ammo_pickup_pct" => m.ammo_pickup_pct = mul(m.ammo_pickup_pct, num()?.clamp(0, 1000)),
        "lives" => m.lives = low(m.lives, num()?.clamp(0, 9)),
        "max_lives" => m.max_lives = low(m.max_lives, num()?.clamp(0, 9)),
        "start_ammo" => m.start_ammo = low(m.start_ammo, num()?.clamp(0, 99)),
        "minimap" => m.minimap |= flag()?,
        "minimap_tiles" => m.minimap_tiles = num()?.clamp(9, 41),
        "minimap_enemies" => m.minimap_enemies |= flag()?,
        "minimap_reveal_all" => m.minimap_reveal_all |= flag()?,
        "randomizer" => m.randomizer |= flag()?,
        "randomizer_seed" => m.randomizer_seed = v.parse().map_err(|_| format!("mod.toml: '{}' needs a whole number", k))?,
        "infinite" => m.infinite |= flag()?,
        "autofire" => m.autofire |= flag()?,
        "textured_floors" => m.textured_floors |= flag()?,
        "episode1" => m.episode1 |= flag()?,
        "infinite_seed" => m.infinite_seed = v.parse().map_err(|_| format!("mod.toml: '{}' needs a whole number", k))?,
        "randomizer_dogs" => m.randomizer_dogs = flag()?,
        "randomizer_mutants" => m.randomizer_mutants = flag()?,
        _ => eprintln!("mod.toml: unknown key '{}'", k),
    }
    Ok(())
}

/// Parses one mod's text on its own (used by the tests).
#[cfg(test)]
fn parse(text: &str, m: &mut Mod) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for (k, v) in parse_pairs(text)? {
        if k == "title" { m.title = v.clone(); }
        apply(m, &mut seen, &k, &v)?;
    }
    m.lives = m.lives.min(m.max_lives);
    Ok(())
}

/// Scales `v` by `pct` percent; a positive value never drops to zero.
pub fn scale(v: i32, pct: i32) -> i32 {
    if pct == 100 || v <= 0 { return v; }
    ((v * pct + 50) / 100).max(if pct > 0 { 1 } else { 0 })
}

/// Finds `STEM.<ext>` case-insensitively, preferring the mod folders (the last enabled mod first) over `dir`.
pub fn find_data_file(dir: &Path, stem: &str) -> Option<PathBuf> {
    let look = |d: &Path| -> Option<PathBuf> {
        for e in std::fs::read_dir(d).ok()?.flatten() {
            if e.file_name().to_string_lossy().to_uppercase().starts_with(&format!("{}.", stem)) { return Some(e.path()); }
        }
        None
    };
    DATA_OVERLAY.get().and_then(|dirs| dirs.iter().rev().find_map(|d| look(d))).or_else(|| look(dir))
}

/// Folder for saved games and high scores: per mod, so a mod's saves never load against other maps.
pub fn game_dir() -> PathBuf {
    let base = crate::platform::user_dir();
    if get().name.is_empty() { base } else { base.join("mod-saves").join(&get().name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_keeps_positive_values_positive() {
        assert_eq!(scale(25, 100), 25);
        assert_eq!(scale(25, 50), 13);
        assert_eq!(scale(1, 10), 1);
        assert_eq!(scale(0, 150), 0);
        assert_eq!(scale(10, 0), 0);
    }

    #[test]
    fn pick_is_deterministic_and_spread() {
        assert_eq!(pick_index(7, 3, 10, 20, 5), pick_index(7, 3, 10, 20, 5));
        let mut seen = [0; 5];
        for x in 0..64 { for y in 0..64 { seen[pick_index(42, 0, x, y, 5)] += 1; } }
        assert!(seen.iter().all(|&n| n > 600), "{:?}", seen);
        assert!((0..100).any(|s| pick_index(s, 1, 5, 5, 4) != pick_index(s + 1, 1, 5, 5, 4)));
    }

    #[test]
    fn built_in_mods_parse_and_are_described() {
        for (name, text) in BUILTIN {
            let pairs = parse_pairs(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let has = |k: &str| pairs.iter().any(|(pk, v)| pk == k && !v.is_empty());
            assert!(has("title") && has("description"), "{name} needs a title and description");
            let mut m = Mod::default();
            let mut seen = std::collections::HashSet::new();
            for (k, v) in &pairs { apply(&mut m, &mut seen, k, v).unwrap_or_else(|e| panic!("{name}: {e}")); }
        }
        let mut m = Mod::default();
        parse(BUILTIN[0].1, &mut m).unwrap();
        assert_eq!((m.enemy_health_pct, m.lives), (150, 0));
        assert!(list().iter().any(|i| i.name == "minimap" && i.title == "Minimap"));
    }

    #[test]
    fn several_mods_merge() {
        let (m, _) = build(&["minimap".into(), "hardcore".into()]).unwrap();
        assert_eq!(m.names, ["hardcore", "minimap"], "list order, whatever order they were enabled in");
        assert_eq!(m.name, "hardcore+minimap");
        assert!(m.minimap && m.enemy_health_pct == 150 && m.lives == 0);
        // percentages multiply, lives take the lowest value
        let mut m = Mod::default();
        let mut seen = std::collections::HashSet::new();
        for (k, v) in [("enemy_damage_pct", "150"), ("enemy_damage_pct", "200"), ("lives", "2"), ("lives", "1"), ("lives", "5")] { apply(&mut m, &mut seen, k, v).unwrap(); }
        assert_eq!((m.enemy_damage_pct, m.lives), (300, 1));
        let (none, dirs) = build(&[]).unwrap();
        assert!(none.names.is_empty() && none.name.is_empty() && dirs.is_empty());
        assert!(build(&["nope".into()]).is_err());
    }

    #[test]
    fn parses_mod_toml() {
        let mut m = Mod::default();
        parse("title = \"X\" # c\nenemy_health_pct = 150\nlives = 0\nmax_lives = 0\n", &mut m).unwrap();
        assert_eq!((m.title.as_str(), m.enemy_health_pct, m.lives, m.max_lives), ("X", 150, 0, 0));
        assert!(parse("lives = many", &mut m).is_err());
        parse("minimap = true\nminimap_tiles = 31\n", &mut m).unwrap();
        assert!(m.minimap && m.minimap_tiles == 31);
        assert!(parse("minimap = yes", &mut m).is_err());
    }
}
