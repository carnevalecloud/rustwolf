mod actors;
mod assets;
mod audio;
mod cheats;
mod input;
mod light;
mod menu;
mod minimap;
mod modcfg;
mod procgen;
mod platform;
mod touch;
mod save;
mod text;
mod video;
mod world;
mod scores;
mod opl;
mod sounds;
mod rndtable;
mod states;
mod fixed;
mod episode1;
mod flats;
mod par;
mod game;
mod grid;
mod gfx;
mod gfxids;
mod hud;
mod inter;
mod render;
mod multiplayer;

use sdl2::event::Event;
use sdl2::mouse::MouseButton;
use sdl2::keyboard::Scancode;
use sdl2::pixels::PixelFormatEnum;
use std::path::PathBuf;
use std::time::Instant;

pub fn find_data_dir() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(a) = modcfg::positional(1) { cands.push(a.into()); }
    if let Ok(d) = std::env::var("WOLF3D_DATA") { cands.push(d.into()); }
    cands.push("data".into());
    cands.extend(platform::data_dirs());
    cands.into_iter().find(|p| assets::detect_extension(p).is_some())
}

/// Palette with the original red (damage) / white (pickup) shifts applied.
fn make_palette(red: i32, white: i32) -> [u32; 256] {
    let p = assets::PALETTE_6BIT;
    let mut out = [0u32; 256];
    for i in 0..256 {
        let mut c = [p[i * 3] as i32, p[i * 3 + 1] as i32, p[i * 3 + 2] as i32];
        if red > 0 {
            let target = [64, 0, 0];
            for j in 0..3 { c[j] += (target[j] - c[j]) * red / 8; }
        } else if white > 0 {
            let target = [64, 62, 0];
            for j in 0..3 { c[j] += (target[j] - c[j]) * white / 20; }
        }
        let e = |v: i32| ((v.clamp(0, 63) as u32 * 255 + 31) / 63) as u32;
        out[i] = 0xff00_0000 | e(c[0]) << 16 | e(c[1]) << 8 | e(c[2]);
    }
    out
}

/// Dying in a world of several floors goes back to the checkpoint, with the usual losses.
fn revive(maps: &assets::Maps, dead: &game::Level, checkpoint: &[u8]) -> Result<game::Level, String> {
    let mut lv = save::decode(maps, checkpoint)?;
    lv.stats.lives = dead.stats.lives - 1;
    lv.stats.health = 100;
    lv.stats.ammo = modcfg::get().start_ammo;
    lv.stats.weapon = 1;
    lv.stats.best_weapon = 1;
    lv.chosen_weapon = 1;
    lv.damage_flash = 0;
    Ok(lv)
}

/// Restart after dying: same map, original post-death inventory, score back to the level start.
/// Returns the new level and its map number (game over restarts from the first map).
fn respawn(maps: &assets::Maps, old: &game::Level, mapnum: usize) -> Result<(game::Level, usize), String> {
    let lives = old.stats.lives - 1;
    let game_over = lives < 0;
    let mapnum = if game_over { 0 } else { mapnum };
    let map = if game_over {
        maps.load_map(mapnum).ok_or("no such map")?
    } else {
        old.restart_map.clone()
    };
    Ok((restart_level(map, old, mapnum, game_over, lives)?, mapnum))
}

fn restart_level(map: assets::MapData, old: &game::Level, mapnum: usize, game_over: bool, lives: i32) -> Result<game::Level, String> {
    let mut lv = game::Level::new(map, mapnum)?;
    lv.difficulty = old.difficulty;
    lv.stats.lives = if game_over { modcfg::get().lives } else { lives };
    lv.stats.score = if game_over { 0 } else { old.old_score };
    lv.old_score = lv.stats.score;
    Ok(lv)
}

// Campaign preview uses the original article renderer and stock art.
fn fotr_article(level: &game::Level, mapnum: usize, ending: bool) -> Option<text::Article> {
    if !modcfg::get().names.iter().any(|n| n == "fotr") { return None; }
    let story = match (mapnum, level.map.name.as_str(), ending) {
        (0, "Breakout", false) => "^P\nFALL OF THE REICH\n\nEPISODE ONE\nESCAPE FROM EISENBURG\n\n1944. Captured behind enemy lines, you awaken in a prison cell. Intelligence reports point to a network of secret installations.\n\nFind a way out.\n\nENTER to begin.\n^E\n",
        (1, "Lockdown", false) => "^P\nLOCKDOWN\n\nThe alarm echoes through the castle. You have escaped the cells, but the detention offices stand between you and the inner fortress.\n\nFind the keys and reach the next elevator.\n\nENTER to continue.\n^E\n",
        (2, "The Barracks", false) => "^P\nTHE BARRACKS\n\nThe security wing is behind you. Boots echo through the soldiers quarters. Somewhere beyond the command wing, an old passage descends beneath the castle.\n\nFind the keys and reach the lower floors.\n\nENTER to continue.\n^E\n",
        (2, "The Barracks", true) => "^P\nEND OF PREVIEW\n\nThe barracks are behind you. A cold draft rises from the elevator shaft. The tunnels below Eisenburg may hold the first clues to the secret operation.\n\nThe story continues beneath the castle.\n\nENTER to finish.\n^E\n",
        _ => return None,
    };
    Some(text::Article::new(story.as_bytes().to_vec()))
}

enum OverlayKind { Victory, Scores { edit: Option<(usize, String)> }, Text { art: text::Article, page: usize, end: bool } }
/// Full-screen screens shown over the game: the victory screen and the high-score table.
struct Overlay { kind: OverlayKind, tics: i32, post_game: bool }

pub fn run() -> Result<(), String> {
    platform::init_logging();
    platform::extract_bundled_data();
    let dir = find_data_dir().ok_or("Game data not found. Pass the directory containing VSWAP.* as argument or set WOLF3D_DATA")?;
    modcfg::init(&dir)?;
    let ext = assets::detect_extension(&dir).unwrap();
    println!("Using data in {} (.{})", dir.display(), ext);
    let vswap = assets::Vswap::load(&dir)?;
    let maps = assets::Maps::load(&dir, &ext)?;
    let mut gfx = match gfx::Gfx::load(&dir, &ext) { Ok(g) => Some(g), Err(e) => { eprintln!("no status bar: {}", e); None } };
    let mut mapnum: usize = modcfg::positional(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let load = |n: usize| -> Result<game::Level, String> {
        game::Level::new(maps.load_map(n).ok_or("no such map")?, n)
    };
    let mut level = load(mapnum)?;
    let mut network = multiplayer::Session::from_env()?;
    let network_client = network.as_ref().is_some_and(|n| n.is_client());
    if std::env::var("WOLF_EXIT").is_ok() { level.exit = Some(game::Exit::Completed); level.time_count = 70 * 45; level.stats.kill_count = level.stats.kill_total; level.stats.treasure_count = 3; }
    println!("Map {}: {}", mapnum, level.map.name);
    if std::env::var("WOLF_DEBUG").is_ok() {
        let mut counts = std::collections::BTreeMap::new();
        for a in level.actors.iter().filter(|a| a.flags & actors::FL_SHOOTABLE != 0) { *counts.entry(format!("{:?}", a.class)).or_insert(0) += 1; }
        println!("Enemies: {:?}", counts);
    }

    let mut palette = make_palette(0, 0);
    let (mut shift_red, mut shift_white) = (0, 0);
    let mut dead_tics = 0;
    // the world as it was on first reaching the latest floor, and the level it belongs to
    let mut checkpoint: Option<(u32, Vec<u8>)> = None;
    let mut inter: Option<inter::Inter> = None;

    #[cfg(target_os = "android")]
    {
        // we handle touch ourselves; don't let SDL fake mouse events from fingers
        sdl2::hint::set("SDL_TOUCH_MOUSE_EVENTS", "0");
        sdl2::hint::set("SDL_ORIENTATIONS", "LandscapeLeft LandscapeRight Portrait PortraitUpsideDown");
    }
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let mut ctl = input::Controls::load();
    let mut mouse_dx = 0i32;
    let mut touch = touch::Touch::new(platform::MOBILE || std::env::var("WOLF_TOUCH").is_ok());
    let mut rel_mouse = false;
    // where the 320x200 menu screen was last drawn, to map the mouse onto it
    let mut ui_rect = video::Rect::default();
    let mut pointers: Vec<menu::Pointer> = Vec::new();
    // the left button is still down from a click on a menu, so it must not fire the weapon
    let mut click_held = false;
    let mut vset = video::Settings::load();
    if let Some(n) = std::env::var("WOLF_VIEWSIZE").ok().and_then(|s| s.parse().ok()) { vset.view_size = n; }
    if let Some(n) = std::env::var("WOLF_PIXEL").ok().and_then(|s| s.parse().ok()) { vset.pixel_size = n; }
    if let Some(n) = std::env::var("WOLF_LIGHT").ok().and_then(|s| s.parse().ok()) { vset.lighting = n; }
    if std::env::var("WOLF_43").is_ok() { vset.widescreen = false; }
    if std::env::var("WOLF_WIDE").is_ok() { vset.widescreen = true; }
    let (win_w, win_h) = std::env::var("WOLF_RES").ok().and_then(|s| { let (a, b) = s.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((960u32, 720u32));
    let mut window = video.window("Wolfenstein 3D (Rust)", win_w, win_h).position_centered().resizable().build().map_err(|e| e.to_string())?;
    if vset.fullscreen { let _ = window.set_fullscreen(sdl2::video::FullscreenType::Desktop); }
    let mut canvas = window.into_canvas().present_vsync().build().map_err(|e| e.to_string())?;
    let tc = canvas.texture_creator();
    let mut tex_size = (0u32, 0u32);
    let mut tex = tc.create_texture_streaming(PixelFormatEnum::ARGB8888, 1, 1).map_err(|e| e.to_string())?;
    let mut ui = vec![0u8; render::SCREEN_W * render::SCREEN_H];
    let mut out_buf: Vec<u32> = Vec::new();
    let mut events = sdl.event_pump()?;
    let mut audio = if std::env::var("WOLF_NOSOUND").is_ok() { None } else {
        match audio::Audio::new(&sdl, &dir, &vswap) { Ok(a) => Some(a), Err(e) => { eprintln!("no audio: {}", e); None } }
    };
    // songs for episode one (WL_PLAY.C songs[])
    let song_for = |n: usize| -> usize {
        use sounds::mus::*;
        [GETTHEM_MUS, SEARCHN_MUS, POW_MUS, SUSPENSE_MUS, GETTHEM_MUS, SEARCHN_MUS, POW_MUS, SUSPENSE_MUS, WARMARCH_MUS, CORNER_MUS][n % 10]
    };
    let mut music_for: Option<(u32, usize)> = None;
    let force_menu = std::env::var("WOLF_KEYS").is_ok();
    let skip_menu = network.is_some() || !force_menu && std::env::var("WOLF_SHOT").is_ok() || std::env::var("WOLF_NOMENU").is_ok() || modcfg::positional(2).is_some();
    let mut menu: Option<menu::Menu> = if skip_menu || gfx.is_none() { None } else { Some(menu::Menu::new(false, true, true, save::slot_names(), vset, ctl)) };
    let mut in_game = skip_menu;
    let debug = std::env::var("WOLF_DEBUG").is_ok();
    let mut pressed: Vec<Scancode> = Vec::new();
    let mut overlay: Option<Overlay> = None;
    let mut hs = scores::HighScores::load();
    let mut ratios = [(0i32, 0i32, 0i32, 0i32); 8];
    match std::env::var("WOLF_OVERLAY").as_deref() {
        Ok("victory") => { ratios = [(200, 100, 50, 75); 8]; overlay = Some(Overlay { kind: OverlayKind::Victory, tics: 0, post_game: true }); }
        Ok("help") | Ok("end") => {
            let end = std::env::var("WOLF_OVERLAY").unwrap() == "end";
            if let Some(g) = gfx.as_ref() {
                let art = text::Article::new(g.chunk_data(g.chunk_id(if end { "T_ENDART1" } else { "T_HELPART" })).unwrap());
                let page = std::env::var("WOLF_PAGE").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
                overlay = Some(Overlay { kind: OverlayKind::Text { art, page, end }, tics: 0, post_game: false });
            }
        }
        Ok("scores") => { let r = hs.check(12345, 3); overlay = Some(Overlay { kind: OverlayKind::Scores { edit: r.map(|r| (r, "Bj".to_string())) }, tics: 0, post_game: false }); }
        _ => {}
    }
    let mut injected_at = u32::MAX;
    let mut typed = cheats::Typed::default();
    let mut cheat: Option<cheats::Cheat> = None;
    // the message a cheat shows, and how many more tics it stays
    let mut notice: (&str, i32) = ("", 0);
    let mut mli_held = false;
    let mut renderer = render::Renderer::new(320, 160, true);
    let mut minimap = minimap::Minimap::new();
    // the anti-aliased 3D view, scaled down from the renderer's
    let mut smooth: Vec<u32> = Vec::new();

    let start = Instant::now();
    let mut last_tick = 0i64;
    let mut frames = 0u32;
    let mut work_total = std::time::Duration::ZERO;
    // test hook: WOLF_KEYS="Return,Down" injects one key every 5 frames
    let script: Vec<Scancode> = std::env::var("WOLF_KEYS").unwrap_or_default().split(',').filter_map(Scancode::from_name).collect();
    let shot_frame: u32 = std::env::var("WOLF_SHOT_FRAME").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    'main: loop {
        let mut ack = false;
        for e in events.poll_iter() {
            if matches!(e, Event::KeyDown { .. } | Event::MouseButtonDown { .. } | Event::FingerDown { .. }) { ack = true; }
            if matches!(e, Event::FingerDown { .. } | Event::FingerMotion { .. } | Event::FingerUp { .. }) {
                let (tw, th) = canvas.output_size()?;
                touch.event(&e, tw as i32, th as i32, menu.is_some() || overlay.is_some() || inter.is_some() || !in_game);
            }
            // Android's back button acts as Escape
            let e = match e {
                Event::KeyDown { timestamp, window_id, scancode: Some(Scancode::AcBack), keycode, keymod, repeat } =>
                    Event::KeyDown { timestamp, window_id, scancode: Some(Scancode::Escape), keycode, keymod, repeat },
                e => e,
            };
            match e {
                Event::Quit { .. } => break 'main,
                Event::MouseMotion { which, x, y, xrel, mousestate, .. } => {
                    mouse_dx += xrel;
                    // `u32::MAX`: made up by SDL from a touch, which `touch` already handles
                    if which != u32::MAX && menu.is_some() {
                        let (x, y) = video::ui_point((x, y), canvas.window().size(), canvas.output_size()?, ui_rect);
                        pointers.push(menu::Pointer::Move { x, y, held: mousestate.left() });
                    }
                }
                Event::MouseButtonDown { which, mouse_btn, x, y, .. } if which != u32::MAX && (menu.is_some() || overlay.is_some() || inter.is_some()) => {
                    if mouse_btn == MouseButton::Left { click_held = true; }
                    let (x, y) = video::ui_point((x, y), canvas.window().size(), canvas.output_size()?, ui_rect);
                    // text screens and score tables take the buttons as Enter and Escape
                    match mouse_btn {
                        MouseButton::Left if overlay.is_some() => pressed.push(Scancode::Return),
                        MouseButton::Right if overlay.is_some() => pressed.push(Scancode::Escape),
                        MouseButton::Left => pointers.push(menu::Pointer::Click { x, y }),
                        MouseButton::Right => pointers.push(menu::Pointer::Back),
                        _ => {}
                    }
                }
                Event::MouseWheel { which, y, .. } if which != u32::MAX && y != 0 && (menu.is_some() || overlay.is_some()) => {
                    if overlay.is_some() { pressed.push(if y > 0 { Scancode::PageUp } else { Scancode::PageDown }); }
                    else { pointers.push(menu::Pointer::Wheel(y)); }
                }
                Event::KeyDown { scancode: Some(Scancode::F11), repeat: false, .. }
                | Event::KeyDown { scancode: Some(Scancode::Return), keymod: sdl2::keyboard::Mod::LALTMOD, repeat: false, .. } => {
                    vset.fullscreen = !vset.fullscreen;
                    let _ = canvas.window_mut().set_fullscreen(if vset.fullscreen { sdl2::video::FullscreenType::Desktop } else { sdl2::video::FullscreenType::Off });
                    vset.save();
                    if let Some(mn) = menu.as_mut() { mn.settings = vset; }
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. } if menu.is_some() || overlay.is_some() => pressed.push(sc),
                Event::KeyDown { scancode: Some(Scancode::Escape), .. } => {
                    if gfx.is_some() { menu = Some(menu::Menu::new(true, audio.as_ref().map_or(true, |a| a.sound_on), audio.as_ref().map_or(true, |a| a.music_on), save::slot_names(), vset, ctl)); } else { break 'main }
                }
                Event::KeyDown { scancode: Some(Scancode::Tab), repeat: false, .. } if modcfg::get().minimap => minimap.visible = !minimap.visible,
                Event::KeyDown { scancode: Some(Scancode::RightBracket), .. } if debug => {
                    if let Ok(l) = load(mapnum + 1) { mapnum += 1; level = l; }
                }
                Event::KeyDown { scancode: Some(Scancode::LeftBracket), .. } if debug && mapnum > 0 => {
                    if let Ok(l) = load(mapnum - 1) { mapnum -= 1; level = l; }
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. } if in_game => {
                    if let Some(c) = menu::key_char(sc) { cheat = typed.push(c).or(cheat); }
                }
                _ => {}
            }
        }
        if frames >= 2 && (frames - 2) % 5 == 0 && injected_at != frames {
            injected_at = frames; if std::env::var("WOLF_DEBUG").is_ok() { eprintln!("inject frame {} idx {}", frames, (frames - 2) / 5); }
            if let Some(&sc) = script.get(((frames - 2) / 5) as usize) { if sc == Scancode::Escape && menu.is_none() { menu = Some(menu::Menu::new(true, true, true, save::slot_names(), vset, ctl)); } else { pressed.push(sc); } } }
        // 70 Hz tic counter
        let now = (start.elapsed().as_micros() * 70 / 1_000_000) as i64;
        let mut tics = (now - last_tick) as i32;
        if tics < 1 { std::thread::sleep(std::time::Duration::from_millis(1)); continue; }
        last_tick = now;
        tics = tics.min(6);
        level.tics = tics;
        let mut net_buttons = 0u8;

        if let Some(mn) = menu.as_mut().filter(|_| overlay.is_none()) {
            let mut act = mn.update(tics, &pressed);
            pressed.clear();
            // one action a frame; any mouse input left over waits for the next
            while act == menu::Action::None && !pointers.is_empty() { act = mn.pointer(pointers.remove(0)); }
            use menu::Action as A;
            match act {
                A::Quit => break 'main,
                A::Resume => {
                    if let Some((slot, name)) = menu.as_mut().and_then(|m| m.save_request.take()) {
                        if let Err(e) = save::write_slot(slot, &name, &level) { eprintln!("save failed: {}", e); }
                    }
                    menu = None; music_for = None;
                }
                A::Load(slot) => match save::read_slot(&maps, slot) {
                    Ok(l) => { mapnum = l.mapnum; checkpoint = Some((l.serial, save::encode(&l))); level = l; inter = None; dead_tics = 0; in_game = true; menu = None; music_for = None; }
                    Err(e) => eprintln!("load failed: {}", e),
                },
                A::NewGame(d) => {
                    game::DIFFICULTY.store(d as u32, std::sync::atomic::Ordering::Relaxed);
                    if let Some(p) = modcfg::take_pending() { if let Err(e) = modcfg::activate(&p) { eprintln!("mod: {}", e); } }
                    modcfg::reroll_seed();
                    mapnum = 0;
                    level = load(0)?;
                    inter = None; dead_tics = 0; in_game = true;
                    menu = None; music_for = None;
                    if gfx.is_some() {
                        if let Some(art) = fotr_article(&level, mapnum, false) {
                            overlay = Some(Overlay { kind: OverlayKind::Text { art, page: 0, end: false }, tics: 0, post_game: false });
                        }
                    }
                }
                A::Fx(on) => { if let Some(a) = audio.as_mut() { a.sound_on = on; } }
                A::Enhanced(on) => { if let Some(a) = audio.as_ref() { a.set_enhanced(on); } audio::save_enhanced(on); }
                A::Music(on) => { if let Some(a) = audio.as_mut() { a.set_music(on); music_for = None; } }
                A::View(s) => {
                    let full_changed = s.fullscreen != vset.fullscreen;
                    vset = s;
                    if full_changed { let _ = canvas.window_mut().set_fullscreen(if vset.fullscreen { sdl2::video::FullscreenType::Desktop } else { sdl2::video::FullscreenType::Off }); }
                    vset.save();
                }
                A::Controls(c) => { ctl = c; ctl.save(); }
                A::ReadThis => {
                    if let Some(art) = gfx.as_ref().and_then(|g| g.chunk_data(g.chunk_id("T_HELPART"))).map(text::Article::new).filter(|a| a.num_pages() > 0) {
                        overlay = Some(Overlay { kind: OverlayKind::Text { art, page: 0, end: false }, tics: 0, post_game: false });
                    }
                }
                A::ModChosen => {
                    let pick = menu.as_mut().and_then(|m| m.mod_request.take());
                    if let Some(pick) = pick {
                        if menu.as_ref().map_or(false, |m| m.ingame) {
                            // mid-game: remember the choice for the next New Game
                            modcfg::set_pending(pick);
                        } else { match modcfg::activate(&pick) {
                            Ok(restart) => if let Some(mn) = menu.as_mut() {
                                mn.set_slots(save::slot_names());
                                if restart { mn.notice = Some("Restart the game to load this mod's replacement data files.".into()); }
                            },
                            Err(e) => { eprintln!("mod: {}", e); if let Some(mn) = menu.as_mut() { mn.notice = Some(e); } }
                        } }
                    }
                }
                A::Scores => { overlay = Some(Overlay { kind: OverlayKind::Scores { edit: None }, tics: 0, post_game: false }); }
                _ => {}
            }
            if let (Some(a), Some(mn)) = (audio.as_ref(), menu.as_mut()) {
                for s in mn.sfx.drain(..) { a.play(s, 0, 0); }
            }
        }
        let playing = menu.is_none() && overlay.is_none() && inter.is_none() && !level.dead && level.exit.is_none();
        let want_rel = ctl.mouse && playing;
        if want_rel != rel_mouse { sdl.mouse().set_relative_mouse_mode(want_rel); rel_mouse = want_rel; mouse_dx = 0; }
        let k = events.keyboard_state();
        use input::Act;
        let (tw, th) = canvas.output_size()?;
        let tf = touch.take_frame(tw as i32, th as i32, tics);
        if menu.is_some() || overlay.is_some() { pressed.extend(tf.keys.iter().copied()); }
        if tf.menu && playing && gfx.is_some() {
            menu = Some(menu::Menu::new(true, audio.as_ref().map_or(true, |a| a.sound_on), audio.as_ref().map_or(true, |a| a.music_on), save::slot_names(), vset, ctl));
        }
        let mli = [Scancode::M, Scancode::L, Scancode::I].iter().all(|&s| k.is_scancode_pressed(s));
        if mli && !mli_held && playing { cheat = Some(cheats::Cheat::Mli); }
        mli_held = mli;
        if let Some(c) = cheat.take() {
            if playing { notice = (cheats::apply(&mut level, c), 140); }
        }
        if let Some(m) = level.message.take() { notice = (m, 210); }
        notice.1 = (notice.1 - tics).max(0);
        let run = ctl.down(&k, Act::Run);
        let mv = if run { 70 } else { 35 } * tics;
        let (mut turn, mut side, mut cy) = (0, 0, 0);
        if ctl.down(&k, Act::Forward) { cy -= mv; }
        if ctl.down(&k, Act::Back) { cy += mv; }
        let modk = ctl.down(&k, Act::StrafeMod);
        if ctl.down(&k, Act::TurnRight) { if modk { side += mv; } else { turn += mv; } }
        if ctl.down(&k, Act::TurnLeft) { if modk { side -= mv; } else { turn -= mv; } }
        if ctl.down(&k, Act::StrafeRight) { side += mv; }
        if ctl.down(&k, Act::StrafeLeft) { side -= mv; }
        if want_rel { turn += mouse_dx * 10 / (13 - ctl.sensitivity); }
        if playing {
            // analog stick: up to the ring walks (35/tic), pushing past it runs (70/tic)
            cy -= (tf.forward * 70.0 * tics as f32) as i32;
            side += (tf.side * 70.0 * tics as f32) as i32;
            turn += (tf.look * 1700.0 * (ctl.sensitivity as f32 + 3.0) / 8.0) as i32;
        }
        mouse_dx = 0;
        if !events.mouse_state().left() { click_held = false; }
        if menu.is_none() { pointers.clear(); }
        if let Some(ov) = overlay.as_mut() {
            ov.tics += tics;
            let mut finish = false;
            let mut to_scores: Option<Option<usize>> = None;
            let mut to_text: Option<text::Article> = None;
            match &mut ov.kind {
                OverlayKind::Victory => {
                    if !pressed.is_empty() && ov.tics > 70 {
                        let story = gfx.as_ref().and_then(|g| g.chunk_data(g.chunk_id("T_ENDART1"))).map(text::Article::new).filter(|a| a.num_pages() > 0);
                        match story {
                            Some(art) => to_text = Some(art),
                            None => to_scores = Some(hs.check(level.stats.score, mapnum as i32 + 1)),
                        }
                    }
                }
                OverlayKind::Text { art, page, end } => {
                    for &k in &pressed {
                        match k {
                            Scancode::Up | Scancode::PageUp | Scancode::Left => { if *page > 0 { *page -= 1; } }
                            Scancode::Return | Scancode::KpEnter | Scancode::Down | Scancode::PageDown | Scancode::Right => {
                                if *page + 1 < art.num_pages() { *page += 1; }
                                else if matches!(k, Scancode::Return | Scancode::KpEnter) && fotr_article(&level, mapnum, *end).is_some() {
                                    if *end { to_scores = Some(hs.check(level.stats.score, mapnum as i32 + 1)); } else { finish = true; }
                                }
                            }
                            Scancode::Escape => { if *end { to_scores = Some(hs.check(level.stats.score, mapnum as i32 + 1)); } else { finish = true; } }
                            _ => {}
                        }
                    }
                }
                OverlayKind::Scores { edit } => {
                    if let Some((row, name)) = edit {
                        for &k in &pressed {
                            if matches!(k, Scancode::Return | Scancode::KpEnter) {
                                hs.list[*row].name = if name.trim().is_empty() { "?".into() } else { name.clone() };
                                hs.save();
                                *edit = None;
                                ov.tics = 0;
                                break;
                            } else if k == Scancode::Backspace { name.pop(); }
                            else if name.len() < 40 { if let Some(c) = menu::key_char(k) { name.push(c); } }
                        }
                    } else if (!pressed.is_empty() && ov.tics > 20) || (ov.post_game && ov.tics > 700) { finish = true; }
                }
            }
            pressed.clear();
            if let Some(art) = to_text {
                overlay = Some(Overlay { kind: OverlayKind::Text { art, page: 0, end: true }, tics: 0, post_game: true });
            } else if let Some(row) = to_scores {
                overlay = Some(Overlay { kind: OverlayKind::Scores { edit: row.map(|r| (r, String::new())) }, tics: 0, post_game: true });
                if row.is_none() { hs.save(); }
            } else if finish {
                let post = ov.post_game;
                overlay = None;
                music_for = None;
                if post {
                    menu = Some(menu::Menu::new(false, audio.as_ref().map_or(true, |a| a.sound_on), audio.as_ref().map_or(true, |a| a.music_on), save::slot_names(), vset, ctl));
                    in_game = false;
                }
            }
        } else if menu.is_some() {
        } else if let Some(it) = inter.as_mut() {
            it.update(tics, ack);
            if it.finished {
                let award = it.award;
                if mapnum < 8 { ratios[mapnum] = it.ratios(); }
                inter = None;
                level.give_points_pub(award);
                // next map: secret floor returns to the level after the one it was entered from
                let next = if mapnum == 9 { 1 } else if level.exit == Some(game::Exit::Secret) { 9 } else { mapnum + 1 };
                if let Some(art) = fotr_article(&level, mapnum, true) {
                    level.exit = None;
                    overlay = Some(Overlay { kind: OverlayKind::Text { art, page: 0, end: true }, tics: 0, post_game: true });
                } else { match maps.load_map(next) {
                    Some(_) => {
                        let mut nl = load(next)?;
                        nl.carry_over(&level);
                        level = nl;
                        mapnum = next;
                        if let Some(art) = fotr_article(&level, mapnum, false) {
                            overlay = Some(Overlay { kind: OverlayKind::Text { art, page: 0, end: false }, tics: 0, post_game: false });
                        }
                    }
                    None => { let mut nl = load(0)?; nl.carry_over(&level); level = nl; mapnum = 0; }
                } }
            }
        } else if let Some(ex) = level.exit {
            if ex == game::Exit::Victory && gfx.is_some() {
                if !level.map.floors.is_empty() {
                    let (secs, k, sec, tr) = inter::Inter::new(0, level.time_count, (level.stats.kill_count, level.stats.kill_total),
                        (level.stats.secret_count, level.stats.secret_total), (level.stats.treasure_count, level.stats.treasure_total)).ratios();
                    ratios = [(0, k, sec, tr); 8];
                    ratios[0].0 = secs;
                }
                overlay = Some(Overlay { kind: OverlayKind::Victory, tics: 0, post_game: true });
                level.exit = None;
                level.dead = false;
            } else if ex == game::Exit::Victory || gfx.is_none() {
                let mut nl = load(0)?;
                nl.carry_over(&level);
                level = nl;
                mapnum = 0;
            } else {
                inter = Some(inter::Inter::new(mapnum % 10, level.time_count,
                    (level.stats.kill_count, level.stats.kill_total), (level.stats.secret_count, level.stats.secret_total),
                    (level.stats.treasure_count, level.stats.treasure_total)));
            }
        } else if level.dead {
            dead_tics += tics;
            if dead_tics > 140 {
                if level.stats.lives - 1 < 0 && gfx.is_some() {
                    // game over: high score check, then back to the title menu
                    let row = hs.check(level.stats.score, mapnum as i32 + 1);
                    if row.is_none() { hs.save(); }
                    overlay = Some(Overlay { kind: OverlayKind::Scores { edit: row.map(|r| (r, String::new())) }, tics: 0, post_game: true });
                    dead_tics = 0;
                } else {
                    let back = checkpoint.as_ref().filter(|c| c.0 == level.serial)
                        .and_then(|c| revive(&maps, &level, &c.1).map_err(|e| eprintln!("checkpoint: {e}")).ok());
                    if let Some(l) = back {
                        checkpoint = checkpoint.map(|c| (l.serial, c.1));
                        level = l; music_for = None;
                    } else { match respawn(&maps, &level, mapnum) {
                        Ok((l,n)) => { level=l; mapnum=n; music_for=None; }
                        Err(e) => {
                            eprintln!("respawn failed: {e}");
                            // Keep the application alive and recover to a fresh map
                            // instead of returning an error from SDL_main.
                            if let Ok(l)=restart_level(level.restart_map.clone(), &level, mapnum, true, 0) {
                                level=l; music_for=None;
                            } else if gfx.is_some() {
                                menu=Some(menu::Menu::new(false, audio.as_ref().map_or(true,|a|a.sound_on), audio.as_ref().map_or(true,|a|a.music_on), save::slot_names(),vset,ctl));
                                in_game=false;
                            } else { break 'main; }
                        }
                    }
                    }
                    dead_tics=0;
                }
            }
        } else {
            if !network_client { level.move_doors(); level.move_pwalls(); }
            level.control_movement(&renderer.tables, turn, side, cy);
            let use_down = ctl.down(&k, Act::Use) || tf.use_;
            if !network_client { level.cmd_use(use_down); }
            else if use_down { net_buttons |= 1; }
            let manual_attack = ctl.down(&k, Act::Fire) || (events.mouse_state().left() && !click_held) || tf.fire;
            let autofire = modcfg::get().autofire;
            let touch_assist = ctl.aim_assist && (platform::MOBILE || touch.active);
            // Respect deliberate look gestures; assist only while the touch fire
            // button is held or autofire has acquired a nearby centered target.
            if touch_assist && tf.look.abs() < 0.015 &&
                (tf.fire || (autofire && level.autofire_target())) {
                level.touch_aim_assist();
            }
            let auto_attack = autofire && level.autofire_target();
            // Pistol and knife require a new press after their animation.
            if auto_attack && !level.attacking && !manual_attack { level.fire_held = false; }
            let attack = manual_attack || auto_attack;
            if network_client && attack { net_buttons |= 2; }
            let mut wk = [Scancode::Num1, Scancode::Num2, Scancode::Num3, Scancode::Num4].map(|s| k.is_scancode_pressed(s));
            if tf.weapon_next {
                // cycle to the next owned weapon (knife, pistol, machine gun, chain gun)
                let best = level.stats.best_weapon as usize;
                wk[(level.chosen_weapon as usize + 1) % (best + 1)] = true;
            }
            if !network_client {
                level.player_weapon_tick_with_aim(attack, wk, touch_assist || autofire);
                level.run_actors();
            }
            if level.reached_floor && !level.dead {
                level.reached_floor = false;
                checkpoint = Some((level.serial, save::encode(&level)));
            }
            if level.dead { level.attacking=false; level.fire_held=false; level.weapon_frame=0; }
            level.update_lights(tics);
            if std::env::var("WOLF_FLASH").is_ok() { let (px, py) = (level.player.x, level.player.y); level.flash(px, py, 0.8, 7.0, 6); }
        }
        level.madenoise = false;
        // palette flashes (UpdatePaletteShifts)
        let mut red = 0;
        if level.damage_flash > 0 { red = (level.damage_flash / 10 + 1).min(6); level.damage_flash = (level.damage_flash - tics).max(0); }
        let mut white = 0;
        if level.bonus_flash > 0 { white = (level.bonus_flash / 6 + 1).min(3); level.bonus_flash = (level.bonus_flash - tics).max(0); }
        if level.dead { red = 6; }
        if red != shift_red || white != shift_white {
            palette = make_palette(red, white);
            shift_red = red;
            shift_white = white;
        }

        if let Some(a) = audio.as_ref() {
            if let Some(ov) = overlay.as_ref() {
                let victory = matches!(ov.kind, OverlayKind::Victory | OverlayKind::Text { end: true, .. });
                let key = (u32::MAX - 1, victory as usize);
                if music_for != Some(key) { a.play_music(if victory { sounds::mus::URAHERO_MUS } else { sounds::mus::ROSTER_MUS }); music_for = Some(key); }
            } else if let Some(mn) = menu.as_ref() {
                let key = (u32::MAX, if mn.on_title() { 1 } else { 2 });
                if music_for != Some(key) { a.play_music(if mn.on_title() { sounds::mus::NAZI_NOR_MUS } else { sounds::mus::WONDERIN_MUS }); music_for = Some(key); }
            } else if inter.is_none() && level.exit.is_none() {
                let key = (level.serial, level.floor);
                if music_for != Some(key) { a.play_music(song_for(level.floor)); music_for = Some(key); }
            } else if inter.is_some() && music_for.map(|k| k.1) != Some(usize::MAX) {
                a.play_music(sounds::mus::ENDLEVEL_MUS);
                music_for = Some((0, usize::MAX));
            }
            let evs: Vec<_> = level.sounds.drain(..).collect();
            for ev in evs {
                if ev.if_idle && a.is_playing() { continue; }
                match ev.pos {
                    Some((x, y)) => { let (l, r) = level.sound_loc(&renderer.tables, x, y); a.play(ev.id, l, r); }
                    None => a.play(ev.id, 0, 0),
                }
            }
            if let Some(it) = inter.as_mut() { for s in it.sounds.drain(..) { a.play(s, 0, 0); } }
        }
        // ---- presentation
        let work_start = Instant::now();
        let (ow, oh) = canvas.output_size()?;
        let safe = if platform::MOBILE || touch.active {
            std::env::var("WOLF_SAFE").ok().and_then(|s| { let v: Vec<i32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect(); (v.len() == 4).then(|| (v[0], v[1], v[2], v[3])) })
                .unwrap_or_else(platform::safe_insets)
        } else { (0, 0, 0, 0) };
        touch.safe = safe;
        // portrait: dragging the handle resizes the picture
        if let Some(y) = touch.drag_to.take() {
            let (iw, ih) = (oh as i32 - safe.1 - safe.3, 0);
            let _ = (iw, ih);
            let uw = ow as i32 - safe.0 - safe.2;
            let uh = oh as i32 - safe.1 - safe.3;
            if video::is_portrait(uw, uh) {
                let pct = ((y - safe.1) * 100 / uh.max(1)).clamp(30, 97);
                let auto = uw * 3 / 4 * 100 / uh.max(1);
                vset.portrait_split = if (pct - auto).abs() <= 2 { 0 } else { pct };
                if let Some(mn) = menu.as_mut() { mn.settings = vset; }
            }
        }
        if touch.drag_ended { touch.drag_ended = false; vset.save(); }
        let lay = video::layout_safe(ow as i32, oh as i32, &vset, safe);
        ui_rect = lay.ui;
        let game_view = menu.is_none() && overlay.is_none() && inter.is_none();
        if (ow, oh) != tex_size {
            tex = tc.create_texture_streaming(PixelFormatEnum::ARGB8888, ow, oh).map_err(|e| e.to_string())?;
            tex_size = (ow, oh);
            out_buf = vec![0u32; (ow * oh) as usize];
        }
        {
            let portrait = video::is_portrait(ow as i32 - safe.0 - safe.2, oh as i32 - safe.1 - safe.3);
            let bottom = if lay.bar.is_some() { lay.bar.map_or(0, |b| b.y + b.h) } else { lay.view.y + lay.view.h };
            touch.set_picture(bottom.max(lay.area.y + lay.area.h.min(oh as i32)), game_view && portrait && !vset.portrait_fill);
        }
        if game_view {
            let samples = if vset.antialias { 2 } else { 1 };
            renderer.resize(lay.render_w * samples, lay.render_h * samples, lay.classic);
            renderer.light_mode = vset.lighting;
            renderer.textured = modcfg::get().textured_floors;
            renderer.network_client = network_client;
            renderer.remote_players = network.as_mut().map(|net| net.tick(multiplayer::Pose {
                map: mapnum as u32, x: level.player.x, y: level.player.y,
                angle: level.player.angle.rem_euclid(360), alive: !level.dead,
            }, &mut level, net_buttons)).unwrap_or_default();
            renderer.draw_frame(&mut level, &vswap, &palette);
            if vset.antialias { video::downsample2(&renderer.screen, renderer.vw, renderer.vh, &mut smooth); }
            if modcfg::get().minimap || level.cheat_map {
                minimap.update(&level);
                let screen = if vset.antialias { &mut smooth } else { &mut renderer.screen };
                if minimap.visible || level.cheat_map { minimap.draw(screen, lay.render_w, lay.render_h, &level); }
            }
        }
        if let Some(g) = gfx.as_mut() {
            if let Some(it) = inter.as_ref() { it.draw(&mut ui, g); }
            if let Some(ov) = overlay.as_ref() {
                match &ov.kind {
                    OverlayKind::Victory => inter::draw_victory(&mut ui, g, &ratios, level.difficulty),
                    OverlayKind::Text { art, page, .. } => art.draw_page(*page, &mut ui, g),
                    OverlayKind::Scores { edit } => hs.draw(&mut ui, g, edit.as_ref().map(|(r, n)| (*r, n.as_str()))),
                }
            } else if let Some(mn) = menu.as_mut() { mn.draw(&mut ui, g); } else { hud::draw_status(&mut ui, g, &level); }
        }
        let frame: &[u32] = if vset.antialias { &smooth } else { &renderer.screen };
        if game_view && gfx.is_some() {
            video::compose_game(&mut out_buf, &lay, frame, lay.render_w, lay.render_h, &ui, &palette);
        } else if game_view {
            // no graphics: just the 3D view
            video::compose_game(&mut out_buf, &video::Layout { bar: None, ..lay }, frame, lay.render_w, lay.render_h, &ui, &palette);
        } else {
            video::compose_ui(&mut out_buf, &lay, &ui, &palette);
        }
        if game_view && notice.1 > 0 {
            if let Some(g) = gfx.as_mut() { video::draw_notice(&mut out_buf, &lay, &g.font(0), notice.0, &palette); }
        }
        if touch.active { touch.draw(&mut out_buf, ow as i32, oh as i32, !game_view); }
        {
            let bytes: &[u8] = unsafe { std::slice::from_raw_parts(out_buf.as_ptr() as *const u8, out_buf.len() * 4) };
            tex.update(None, bytes, ow as usize * 4).map_err(|e| e.to_string())?;
        }
        work_total += work_start.elapsed();
        canvas.copy(&tex, None, None)?;
        canvas.present();
        frames += 1;
        if debug && frames % 20 == 0 {
            let s = &level.stats;
            let _ = canvas.window_mut().set_title(&format!("Wolf3D (Rust) | Health {} Ammo {} Score {} Lives {} Keys {:02b} Treasure {}/{} Kills {}/{} Secrets {}",
                s.health, s.ammo, s.score, s.lives, s.keys, s.treasure_count, s.treasure_total, s.kill_count, s.kill_total, s.secret_count));
        }
        if let Ok(path) = std::env::var("WOLF_SHOT") {
            if frames == shot_frame {
                if std::env::var("WOLF_DEBUG").is_ok() { eprintln!("{}x{}: render+compose avg {:.2} ms/frame (3D {}x{})", ow, oh, work_total.as_secs_f64() * 1000.0 / frames as f64, renderer.vw, renderer.vh); }
                let mut ppm = format!("P6\n{} {}\n255\n", ow, oh).into_bytes();
                for px in &out_buf { ppm.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, *px as u8]); }
                std::fs::write(path, ppm).map_err(|e| e.to_string())?;
                break 'main;
            }
        }
    }
    Ok(())
}

/// Android entry point: SDL's Java activity loads this library and calls `SDL_main` on its own thread.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn SDL_main(_argc: std::os::raw::c_int, _argv: *mut *mut std::os::raw::c_char) -> std::os::raw::c_int {
    match run() {
        Ok(()) => 0,
        Err(e) => { platform::fatal(&e); 1 }
    }
}

#[cfg(test)]
mod death_tests {
    use super::*;
    #[test]
    fn death_restarts_original_map_and_clears_transient_state() {
        let mut p0=vec![1u16;64*64]; let mut p1=vec![0u16;64*64];
        for y in 10..18 { for x in 10..18 {p0[y*64+x]=108;} }
        p1[12*64+12]=20; p1[13*64+12]=48;
        let map=assets::MapData{name:"respawn test".into(),width:64,height:64,planes:[p0,p1,vec![0;64*64]],zones:Vec::new(),floors:Vec::new()};
        let mut old=game::Level::new(map,3).unwrap();
        old.difficulty=2;old.stats.lives=2;old.old_score=100;old.stats.score=900;
        old.stats.ammo=0;old.stats.keys=3;old.attacking=true;
        old.map.planes[0][12*64+13]=1;
        old.take_damage(10000);
        assert!(old.dead);
        assert!(!old.get_bonus(0));
        let fresh=restart_level(old.restart_map.clone(),&old,3,false,old.stats.lives-1).unwrap();
        assert!(!fresh.dead && !fresh.attacking && !fresh.fire_held);
        assert_eq!(fresh.stats.health,100);
        assert_eq!(fresh.stats.lives,1);
        assert_eq!(fresh.stats.keys,0);
        assert_eq!(fresh.stats.score,100);
        assert_eq!(fresh.map.planes[0][12*64+13],108);
        assert_eq!(fresh.difficulty,2);
    }
}
