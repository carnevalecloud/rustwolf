//! Title screen and control-panel menus (port of the main parts of WL_MENU.C).
use crate::gfx::Gfx;
use crate::sounds::snd;
use sdl2::keyboard::Scancode;

const BORDCOLOR: u8 = 0x29;
const BORD2COLOR: u8 = 0x23;
const DEACTIVE: u8 = 0x2b;
const BKGDCOLOR: u8 = 0x2d;
const STRIPE: u8 = 0x2c;
const TEXTCOLOR: u8 = 0x17;
const HIGHLIGHT: u8 = 0x13;
const READHCOLOR: u8 = 0x47;

const MENU_X: i32 = 76;
const MENU_Y: i32 = 42;
const MENU_W: i32 = 178;
const MENU_H: i32 = 13 * 11 + 6;
const NM_X: i32 = 50;
const NM_Y: i32 = 100;
const NM_W: i32 = 225;
const NM_H: i32 = 13 * 4 + 15;
/// Rows the Mods list shows at once.
const MOD_ROWS: usize = 7;
/// The view-size slider on the Change View screen: left, top, width.
const SLIDER: (i32, i32, i32) = (136, 64, 120);
/// The clickable Yes / No words of the quit question: (left, top).
const YES: (i32, i32) = (120, 115);
const NO: (i32, i32) = (180, 115);

/// A mouse action, at a position on the 320x200 menu screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pointer {
    /// The mouse moved; `held` while the left button is down.
    Move { x: i32, y: i32, held: bool },
    Click { x: i32, y: i32 },
    /// Right button.
    Back,
    /// Positive: away from the player (up).
    Wheel(i32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action { None, NewGame(usize), Resume, Quit, Music(bool), Fx(bool), Load(usize), Scores, ReadThis, View(crate::video::Settings), Controls(crate::input::Controls), ModChosen, Enhanced(bool) }

#[derive(Clone, Copy, PartialEq)]
enum Page { Title, Main, Skill, Sound, ConfirmQuit, Load, Save, SaveName(usize), View, Controls, Mods }

pub struct Menu {
    page: Page,
    cur: usize,
    skill_cur: usize,
    sound_cur: usize,
    pub ingame: bool,
    tics: i32,
    pub sound_on: bool,
    pub music_on: bool,
    pub enhanced_sound: bool,
    /// sound effects to play: (sound id)
    pub sfx: Vec<usize>,
    slots: Vec<Option<String>>,
    pub settings: crate::video::Settings,
    pub controls: crate::input::Controls,
    ctl_cur: usize,
    binding: bool,
    view_cur: usize,
    ls_cur: usize,
    name: String,
    /// set when the player confirmed a save: (slot, name)
    pub save_request: Option<(usize, String)>,
    mods: Vec<crate::modcfg::ModInfo>,
    mods_cur: usize,
    /// first mod row on screen
    mods_top: usize,
    /// names of the mods that are on (list order)
    active_mods: Vec<String>,
    /// set when the selection on the Mods screen changed: the mods that should be on (empty = the original game)
    pub mod_request: Option<Vec<String>>,
    /// message shown on the Mods screen (e.g. a restart is needed)
    pub notice: Option<String>,
}

const MAIN_ITEMS: [(&str, bool); 11] = [
    ("New Game", true), ("Sound", true), ("Control", true), ("Load Game", true), ("Save Game", false),
    ("Change View", true), ("Mods", true), ("Read This!", true), ("View Scores", true), ("Back to Demo", true), ("Quit", true),
];
const SKILLS: [&str; 4] = ["Can I play, Daddy?", "Don't hurt me.", "Bring 'em on!", "I am Death incarnate!"];

fn bar(s: &mut [u8], x: i32, y: i32, w: i32, h: i32, c: u8) {
    for yy in y.max(0)..(y + h).min(200) { for xx in x.max(0)..(x + w).min(320) { s[yy as usize * 320 + xx as usize] = c; } }
}
fn outline(s: &mut [u8], x: i32, y: i32, w: i32, h: i32, c1: u8, c2: u8) {
    bar(s, x, y, w + 1, 1, c2); bar(s, x, y, 1, h + 1, c2);
    bar(s, x, y + h, w + 1, 1, c1); bar(s, x + w, y, 1, h + 1, c1);
}
fn window(s: &mut [u8], x: i32, y: i32, w: i32, h: i32) { bar(s, x, y, w, h, BKGDCOLOR); outline(s, x, y, w, h, BORD2COLOR, DEACTIVE); }

fn blit(s: &mut [u8], g: &mut Gfx, name: &str, x: i32, y: i32) {
    let p = g.pic_named(name);
    for row in 0..p.h as i32 {
        for col in 0..p.w as i32 {
            let (sx, sy) = (x + col, y + row);
            if sx >= 0 && sy >= 0 && sx < 320 && sy < 200 { s[sy as usize * 320 + sx as usize] = p.data[row as usize * p.w + col as usize]; }
        }
    }
}

impl Menu {
    pub fn new(ingame: bool, sound_on: bool, music_on: bool, slots: Vec<Option<String>>, settings: crate::video::Settings, controls: crate::input::Controls) -> Self {
        Menu { slots, settings, controls, ctl_cur: 0, binding: false, view_cur: 0, ls_cur: 0, name: String::new(), save_request: None, mods: crate::modcfg::list(), mods_cur: 0, mods_top: 0, active_mods: crate::modcfg::selected_names(), mod_request: None, notice: None, page: if ingame { Page::Main } else { Page::Title }, cur: 0, skill_cur: 2, sound_cur: 0, ingame, tics: 0, sound_on, music_on, enhanced_sound: crate::audio::load_enhanced(), sfx: Vec::new() }
    }

    pub fn on_title(&self) -> bool { self.page == Page::Title }

    /// Refreshes the saved-game names (they are kept per mod).
    pub fn set_slots(&mut self, slots: Vec<Option<String>>) { self.slots = slots; }

    fn items(&self) -> Vec<(String, bool)> {
        MAIN_ITEMS.iter().enumerate().map(|(i, &(s, a))| {
            let a = if i == 4 { self.ingame } else { a };
            let s = if i == 9 && self.ingame { "Back to Game" } else { s };
            (s.to_string(), a)
        }).collect()
    }

    /// The row of the current list under (`x`, `y`).
    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        let (left, width, top, pitch, rows) = match self.page {
            Page::Main => (MENU_X - 8, MENU_W, MENU_Y, 13, MAIN_ITEMS.len()),
            Page::Skill => (NM_X - 5, NM_W, NM_Y + 7, 13, SKILLS.len()),
            Page::Sound => (48, 250, 66, 13, 3),
            Page::Load | Page::Save => (75, 175, 55, 13, 10),
            Page::Controls => (30, 260, 52, 9, 15),
            Page::View => (40, 240, 62, 13, 7),
            Page::Mods => (30, 260, 59, 13, MOD_ROWS.min(self.mods.len() + 1 - self.mods_top)),
            Page::Title | Page::ConfirmQuit | Page::SaveName(_) => return None,
        };
        if x < left || x >= left + width || y < top - 1 { return None; }
        let row = ((y - top + 1) / pitch) as usize;
        (row < rows).then_some(row)
    }

    fn cursor(&mut self) -> Option<&mut usize> {
        Some(match self.page {
            Page::Main => &mut self.cur,
            Page::Skill => &mut self.skill_cur,
            Page::Sound => &mut self.sound_cur,
            Page::Load | Page::Save => &mut self.ls_cur,
            Page::Controls => &mut self.ctl_cur,
            Page::View => &mut self.view_cur,
            Page::Mods => &mut self.mods_cur,
            Page::Title | Page::ConfirmQuit | Page::SaveName(_) => return None,
        })
    }

    /// Moves the cursor to the row under the mouse. False if there is no selectable row there.
    fn point_at(&mut self, x: i32, y: i32) -> bool {
        if self.binding { return false; }
        let Some(mut row) = self.row_at(x, y) else { return false };
        if self.page == Page::Mods { row += self.mods_top; }
        if self.page == Page::Main && !self.items()[row].1 { return false; }
        let Some(cur) = self.cursor() else { return false };
        if *cur != row { *cur = row; self.sfx.push(snd::MOVEGUN1SND); }
        true
    }

    fn on_slider(&self, x: i32, y: i32) -> bool {
        let (left, top, w) = SLIDER;
        self.page == Page::View && x >= left - 4 && x < left + w + 4 && y >= top - 2 && y < top + 10
    }

    fn set_slider(&mut self, x: i32) -> Action {
        use crate::video::{MAX_SIZE, MIN_SIZE};
        let (left, _, w) = SLIDER;
        self.view_cur = 0;
        let size = MIN_SIZE + ((x - left).clamp(0, w) * (MAX_SIZE - MIN_SIZE) + w / 2) / w;
        if size == self.settings.view_size { return Action::None; }
        self.settings.view_size = size;
        self.sfx.push(snd::MOVEGUN1SND);
        Action::View(self.settings)
    }

    /// Mouse control: pointing selects, the left button chooses, the right button goes back and the
    /// wheel moves the cursor (or changes the size and sensitivity values).
    pub fn pointer(&mut self, p: Pointer) -> Action {
        match p {
            Pointer::Move { x, y, held } => {
                if held && self.on_slider(x, y) { return self.set_slider(x); }
                self.point_at(x, y);
                Action::None
            }
            Pointer::Click { x, y } => match self.page {
                Page::Title => self.update(0, &[Scancode::Return]),
                Page::SaveName(_) => self.update(0, &[Scancode::Return]),
                Page::ConfirmQuit => {
                    let on = |(left, top): (i32, i32)| x >= left - 4 && x < left + 26 && y >= top - 2 && y < top + 12;
                    if on(YES) { self.update(0, &[Scancode::Y]) } else if on(NO) { self.update(0, &[Scancode::N]) } else { Action::None }
                }
                _ if self.on_slider(x, y) => self.set_slider(x),
                _ => {
                    if !self.point_at(x, y) { return Action::None; }
                    // a click only steps the sensitivity up, so wrap it round at the top
                    if self.page == Page::Controls && self.ctl_cur == 11 && self.controls.sensitivity >= 12 {
                        self.controls.sensitivity = -1;
                    }
                    self.update(0, &[Scancode::Return])
                }
            },
            Pointer::Back => self.update(0, &[Scancode::Escape]),
            Pointer::Wheel(d) => {
                if d == 0 || self.binding { return Action::None; }
                let value = (self.page == Page::View && self.view_cur == 0) || (self.page == Page::Controls && self.ctl_cur == 11);
                let k = match (value, d > 0) { (true, true) => Scancode::Right, (true, false) => Scancode::Left, (false, true) => Scancode::Up, (false, false) => Scancode::Down };
                self.update(0, &[k])
            }
        }
    }

    pub fn update(&mut self, tics: i32, keys: &[Scancode]) -> Action {
        self.tics += tics;
        for &k in keys {
            let up = matches!(k, Scancode::Up | Scancode::W);
            let down = matches!(k, Scancode::Down | Scancode::S);
            let ok = matches!(k, Scancode::Return | Scancode::KpEnter | Scancode::Space);
            let esc = k == Scancode::Escape;
            match self.page {
                Page::Title => { self.page = Page::Main; self.sfx.push(snd::SHOOTSND); }
                Page::Main => {
                    let items = self.items();
                    let n = items.len();
                    if up || down {
                        loop { self.cur = if up { (self.cur + n - 1) % n } else { (self.cur + 1) % n }; if items[self.cur].1 { break; } }
                        self.sfx.push(snd::MOVEGUN1SND);
                    } else if esc {
                        if self.ingame { return Action::Resume; }
                    } else if ok {
                        self.sfx.push(snd::SHOOTSND);
                        match self.cur {
                            0 => self.page = Page::Skill,
                            1 => self.page = Page::Sound,
                            2 => { self.page = Page::Controls; self.ctl_cur = 0; self.binding = false; }
                            5 => { self.page = Page::View; self.view_cur = 0; }
                            6 => {
                                self.page = Page::Mods;
                                self.mods = crate::modcfg::list();
                                self.active_mods = crate::modcfg::selected_names();
                                self.notice = if self.ingame { Some("Changes apply when you start a New Game.".to_string()) } else { None };
                                self.mods_cur = self.mods.iter().position(|m| self.active_mods.contains(&m.name)).map_or(0, |p| p + 1);
                                self.mods_top = 0;
                                self.scroll_mods();
                            }
                            7 => return Action::ReadThis,
                            8 => return Action::Scores,
                            3 => { self.page = Page::Load; self.ls_cur = 0; }
                            4 => { self.page = Page::Save; self.ls_cur = 0; }
                            9 => if self.ingame { return Action::Resume } else { self.page = Page::Title },
                            10 => self.page = Page::ConfirmQuit,
                            _ => {}
                        }
                    }
                }
                Page::Mods => {
                    let n = self.mods.len() + 1; // "Original game" + the mods
                    if up { self.mods_cur = (self.mods_cur + n - 1) % n; self.sfx.push(snd::MOVEGUN1SND); }
                    else if down { self.mods_cur = (self.mods_cur + 1) % n; self.sfx.push(snd::MOVEGUN1SND); }
                    else if esc { self.page = Page::Main; }
                    self.scroll_mods();
                    if ok {
                        self.sfx.push(snd::SHOOTSND);
                        // row 0 turns everything off; the other rows switch one mod on or off (mods combine)
                        if self.mods_cur == 0 { self.active_mods.clear(); }
                        else {
                            let name = self.mods[self.mods_cur - 1].name.clone();
                            if let Some(p) = self.active_mods.iter().position(|n| *n == name) { self.active_mods.remove(p); } else { self.active_mods.push(name); }
                        }
                        self.notice = if self.ingame { Some("Changes apply when you start a New Game.".to_string()) } else { None };
                        self.mod_request = Some(self.active_mods.clone());
                        return Action::ModChosen;
                    }
                }
                Page::Skill => {
                    if up { self.skill_cur = (self.skill_cur + 3) % 4; self.sfx.push(snd::MOVEGUN1SND); }
                    else if down { self.skill_cur = (self.skill_cur + 1) % 4; self.sfx.push(snd::MOVEGUN1SND); }
                    else if esc { self.page = Page::Main; }
                    else if ok { self.sfx.push(snd::SHOOTSND); return Action::NewGame(self.skill_cur); }
                }
                Page::Sound => {
                    if up { self.sound_cur = (self.sound_cur + 2) % 3; self.sfx.push(snd::MOVEGUN1SND); }
                    else if down { self.sound_cur = (self.sound_cur + 1) % 3; self.sfx.push(snd::MOVEGUN1SND); }
                    else if esc { self.page = Page::Main; }
                    else if ok || matches!(k, Scancode::Left | Scancode::Right) {
                        match self.sound_cur {
                            0 => { self.sound_on = !self.sound_on; self.sfx.push(snd::SHOOTSND); return Action::Fx(self.sound_on); }
                            1 => { self.music_on = !self.music_on; return Action::Music(self.music_on); }
                            _ => { self.enhanced_sound = !self.enhanced_sound; self.sfx.push(snd::SHOOTSND); return Action::Enhanced(self.enhanced_sound); }
                        }
                    }
                }
                Page::Controls => {
                    const ROWS: usize = 15;
                    if self.binding {
                        self.binding = false;
                        if !esc {
                            self.controls.bind(crate::input::ACTS[self.ctl_cur].0, k);
                            self.sfx.push(snd::SHOOTSND);
                            return Action::Controls(self.controls);
                        }
                    } else {
                        let left = matches!(k, Scancode::Left | Scancode::A);
                        let right = matches!(k, Scancode::Right | Scancode::D);
                        if up { self.ctl_cur = (self.ctl_cur + ROWS - 1) % ROWS; self.sfx.push(snd::MOVEGUN1SND); }
                        else if down { self.ctl_cur = (self.ctl_cur + 1) % ROWS; self.sfx.push(snd::MOVEGUN1SND); }
                        else if esc { self.page = Page::Main; }
                        else if ok || left || right {
                            let dir = if left { -1 } else { 1 };
                            match self.ctl_cur {
                                0..=9 => if ok { self.binding = true; self.sfx.push(snd::SHOOTSND); },
                                10 => { self.controls.mouse = !self.controls.mouse; self.sfx.push(snd::MOVEGUN1SND); return Action::Controls(self.controls); }
                                11 => { self.controls.sensitivity = (self.controls.sensitivity + dir).clamp(0, 12); self.sfx.push(snd::MOVEGUN1SND); return Action::Controls(self.controls); }
                                12 => { self.controls.aim_assist = !self.controls.aim_assist; self.sfx.push(snd::MOVEGUN1SND); return Action::Controls(self.controls); }
                                13 => if ok { self.controls = crate::input::Controls::default(); self.sfx.push(snd::SHOOTSND); return Action::Controls(self.controls); },
                                _ => if ok { self.controls = crate::input::Controls::wasd(); self.sfx.push(snd::SHOOTSND); return Action::Controls(self.controls); },
                            }
                        }
                    }
                }
                Page::View => {
                    let left = matches!(k, Scancode::Left | Scancode::A);
                    let right = matches!(k, Scancode::Right | Scancode::D);
                    if up { self.view_cur = (self.view_cur + 6) % 7; self.sfx.push(snd::MOVEGUN1SND); }
                    else if down { self.view_cur = (self.view_cur + 1) % 7; self.sfx.push(snd::MOVEGUN1SND); }
                    else if esc { self.page = Page::Main; }
                    else if left || right || ok {
                        let dir = if left { -1 } else { 1 };
                        let s = &mut self.settings;
                        match self.view_cur {
                            0 => s.view_size = (s.view_size + dir).clamp(crate::video::MIN_SIZE, crate::video::MAX_SIZE),
                            1 => s.pixel_size = (s.pixel_size + dir).rem_euclid(7),
                            2 => s.widescreen = !s.widescreen,
                            3 => s.fullscreen = !s.fullscreen,
                            5 => s.portrait_fill = !s.portrait_fill,
                            6 => s.antialias = !s.antialias,
                            _ => s.lighting = (s.lighting as i32 + dir).rem_euclid(3) as u8,
                        }
                        self.sfx.push(snd::MOVEGUN1SND);
                        return Action::View(*s);
                    }
                }
                Page::Load | Page::Save => {
                    if up { self.ls_cur = (self.ls_cur + 9) % 10; self.sfx.push(snd::MOVEGUN1SND); }
                    else if down { self.ls_cur = (self.ls_cur + 1) % 10; self.sfx.push(snd::MOVEGUN1SND); }
                    else if esc { self.page = Page::Main; }
                    else if ok {
                        if self.page == Page::Load {
                            if self.slots[self.ls_cur].is_some() { self.sfx.push(snd::SHOOTSND); return Action::Load(self.ls_cur); }
                            self.sfx.push(snd::NOWAYSND);
                        } else {
                            self.sfx.push(snd::SHOOTSND);
                            self.name = self.slots[self.ls_cur].clone().unwrap_or_default();
                            self.page = Page::SaveName(self.ls_cur);
                        }
                    }
                }
                Page::SaveName(slot) => {
                    if esc { self.page = Page::Save; }
                    else if matches!(k, Scancode::Return | Scancode::KpEnter) {
                        let n = if self.name.trim().is_empty() { format!("Savegame {}", slot + 1) } else { self.name.clone() };
                        self.save_request = Some((slot, n.clone()));
                        self.slots[slot] = Some(n);
                        self.page = Page::Main;
                        return Action::Resume;
                    }
                    else if k == Scancode::Backspace { self.name.pop(); }
                    else if self.name.len() < 28 {
                        if let Some(c) = key_char(k) { self.name.push(c); }
                    }
                }
                Page::ConfirmQuit => {
                    if k == Scancode::Y { return Action::Quit; }
                    if k == Scancode::N || esc { self.page = Page::Main; }
                }
            }
        }
        Action::None
    }

    fn scroll_mods(&mut self) {
        self.mods_top = self.mods_top.clamp(self.mods_cur.saturating_sub(MOD_ROWS - 1), self.mods_cur);
    }

    fn print_items(&self, s: &mut [u8], g: &mut Gfx, x: i32, y: i32, items: &[(String, bool)], cur: usize) {
        let f = g.font(1);
        for (i, (text, active)) in items.iter().enumerate() {
            let color = if !*active { DEACTIVE } else if i == cur { HIGHLIGHT } else { TEXTCOLOR };
            f.draw(s, x, y + i as i32 * 13, text, color);
        }
        let name = if (self.tics / 8) % 2 == 0 { "C_CURSOR1PIC" } else { "C_CURSOR2PIC" };
        blit(s, g, name, x - 24, y + cur as i32 * 13 - 2);
    }

    pub fn draw(&self, s: &mut [u8], g: &mut Gfx) {
        if self.page == Page::Title { blit(s, g, "TITLEPIC", 0, 0); return; }
        bar(s, 0, 0, 320, 200, BORDCOLOR);
        blit(s, g, "C_MOUSELBACKPIC", 112, 184);
        bar(s, 0, 10, 320, 24, 0);
        bar(s, 0, 10 + 22, 320, 1, STRIPE);
        let f = g.font(1);
        match self.page {
            Page::Main | Page::ConfirmQuit => {
                blit(s, g, "C_OPTIONSPIC", 84, 0);
                window(s, MENU_X - 8, MENU_Y - 3, MENU_W, MENU_H);
                self.print_items(s, g, MENU_X + 24, MENU_Y, &self.items(), self.cur);
                if self.page == Page::ConfirmQuit {
                    window(s, 60, 80, 200, 53);
                    f.draw(s, 76, 88, "Are you sure you want", TEXTCOLOR);
                    f.draw(s, 76, 101, "to quit? (Y/N)", TEXTCOLOR);
                    f.draw(s, YES.0, YES.1, "Yes", HIGHLIGHT);
                    f.draw(s, NO.0, NO.1, "No", HIGHLIGHT);
                }
            }
            Page::Skill => {
                f.draw(s, NM_X + 20, NM_Y - 32, "How tough are you?", READHCOLOR);
                window(s, NM_X - 5, NM_Y - 10, NM_W, NM_H);
                let items: Vec<_> = SKILLS.iter().map(|t| (t.to_string(), true)).collect();
                self.print_items(s, g, NM_X + 24, NM_Y + 7, &items, self.skill_cur);
                let name = ["C_BABYMODEPIC", "C_EASYPIC", "C_NORMALPIC", "C_HARDPIC"][self.skill_cur];
                blit(s, g, name, NM_X + 185, NM_Y + 7);
            }
            Page::Sound => {
                f.draw(s, 100, 40, "Sound Options", READHCOLOR);
                window(s, 48, 60, 250, 5 * 13 - 7);
                let items = vec![
                    (format!("Sound Effects: {}", if self.sound_on { "On" } else { "Off" }), true),
                    (format!("Music: {}", if self.music_on { "On" } else { "Off" }), true),
                    (format!("Sound quality: {}", if self.enhanced_sound { "Enhanced" } else { "Original" }), true),
                ];
                self.print_items(s, g, 48 + 36, 66, &items, self.sound_cur);
            }
            Page::Load | Page::Save | Page::SaveName(_) => {
                let saving = self.page != Page::Load;
                blit(s, g, if saving { "C_SAVEGAMEPIC" } else { "C_LOADGAMEPIC" }, 60, 0);
                window(s, 75, 50, 175, 140);
                for i in 0..10 {
                    let editing = matches!(self.page, Page::SaveName(sl) if sl == i);
                    let text = if editing { format!("{}_", self.name) } else { self.slots[i].clone().unwrap_or_else(|| "      - empty -".into()) };
                    let color = if i == self.ls_cur { HIGHLIGHT } else if self.slots[i].is_some() { TEXTCOLOR } else { DEACTIVE };
                    f.draw(s, 85, 55 + i as i32 * 13, &text, color);
                }
                let name = if (self.tics / 8) % 2 == 0 { "C_CURSOR1PIC" } else { "C_CURSOR2PIC" };
                blit(s, g, name, 61, 55 + self.ls_cur as i32 * 13 - 2);
            }
            Page::Controls => {
                let small = g.font(0);
                f.draw(s, 100, 34, "Controls", READHCOLOR);
                window(s, 30, 48, 260, 15 * 9 + 8);
                let c = &self.controls;
                for (i, a) in crate::input::ACTS.iter().enumerate() {
                    let y = 52 + i as i32 * 9;
                    let sel = i == self.ctl_cur;
                    let col = if sel { HIGHLIGHT } else { TEXTCOLOR };
                    small.draw(s, 52, y, a.2, col);
                    let v = if sel && self.binding { "press a key...".to_string() } else { c.label(i) };
                    small.draw(s, 180, y, &v, if sel && self.binding { READHCOLOR } else { col });
                }
                let rows = [
                    format!("Mouse turning: {}", if c.mouse { "On" } else { "Off" }),
                    format!("Mouse sensitivity: {}", c.sensitivity),
                    format!("Touch aim assist: {}", if c.aim_assist { "On" } else { "Off" }),
                    "Reset to original keys".to_string(),
                    "Use WASD preset".to_string(),
                ];
                for (j, t) in rows.iter().enumerate() {
                    let i = 10 + j;
                    small.draw(s, 52, 52 + i as i32 * 9, t, if i == self.ctl_cur { HIGHLIGHT } else { TEXTCOLOR });
                }
                let name = if (self.tics / 8) % 2 == 0 { "C_CURSOR1PIC" } else { "C_CURSOR2PIC" };
                blit(s, g, name, 6, 52 + self.ctl_cur as i32 * 9 - 4);
            }
            Page::View => {
                f.draw(s, 90, 40, "Change View", READHCOLOR);
                window(s, 40, 55, 240, 7 * 13 + 10);
                let st = &self.settings;
                let px = match st.pixel_size { 0 => "Classic 320x200".to_string(), 1 => "Native".to_string(), n => format!("{}x chunky", n) };
                let items = vec![
                    ("Size".to_string(), true),
                    (format!("Pixel size: {}", px), true),
                    (format!("Screen: {}", if st.pixel_size == 0 { "4:3 (classic)" } else if st.widescreen { "Widescreen" } else { "4:3" }), true),
                    (format!("Fullscreen: {}", if st.fullscreen { "Yes" } else { "No" }), true),
                    (format!("Lighting: {}", ["Original", "Fog", "Full"][st.lighting as usize % 3]), true),
                    (format!("Portrait: {}", if st.portrait_fill { "Fill height" } else if st.portrait_split > 0 { "Custom (drag)" } else { "4:3 (drag bar)" }), true),
                    (format!("Anti-aliasing: {}", if st.antialias { "On" } else { "Off" }), true),
                ];
                self.print_items(s, g, 76, 62, &items, self.view_cur);
                // slider for the size
                let (bx, by, bw) = SLIDER;
                bar(s, bx, by, bw, 8, 0);
                let filled = bw * (st.settings_size() - crate::video::MIN_SIZE) / (crate::video::MAX_SIZE - crate::video::MIN_SIZE);
                bar(s, bx, by, filled.max(2), 8, TEXTCOLOR);
                outline(s, bx - 1, by - 1, bw + 1, 9, BORD2COLOR, DEACTIVE);
                f.draw(s, 76, 162, "Left/Right changes", TEXTCOLOR);
            }
            Page::Mods => {
                let small = g.font(0);
                f.draw(s, 130, 36, "Mods", READHCOLOR);
                window(s, 30, 52, 260, MOD_ROWS as i32 * 13 + 10);
                let n = self.mods.len() + 1;
                let top = self.mods_top;
                let items: Vec<(String, bool)> = (top..n.min(top + MOD_ROWS)).map(|i| {
                    let (name, title) = if i == 0 { (String::new(), "Original game".to_string()) } else { (self.mods[i - 1].name.clone(), self.mods[i - 1].title.clone()) };
                    let on = if i == 0 { self.active_mods.is_empty() } else { self.active_mods.contains(&name) };
                    (if on { format!("{}  (on)", title) } else { title }, true)
                }).collect();
                self.print_items(s, g, 70, 59, &items, self.mods_cur - top);
                if top > 0 { f.draw(s, 270, 55, "^", TEXTCOLOR); }
                if top + MOD_ROWS < n { f.draw(s, 270, 130, "v", TEXTCOLOR); }
                // description of the highlighted mod, or the notice
                let text = match &self.notice {
                    Some(t) => t.clone(),
                    None if self.mods_cur == 0 => "Turns every mod off: the game exactly as id Software made it. Enter on a mod switches it on or off, and mods can be combined.".to_string(),
                    None => self.mods[self.mods_cur - 1].description.clone(),
                };
                let col = if self.notice.is_some() { READHCOLOR } else { TEXTCOLOR };
                let mut line = String::new();
                let mut y = 158;
                for word in text.split_whitespace() {
                    let next = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
                    if small.measure(&next) > 250 && !line.is_empty() {
                        small.draw(s, 34, y, &line, col); y += 9; line = word.to_string();
                    } else { line = next; }
                }
                if !line.is_empty() { small.draw(s, 34, y, &line, col); }
            }
            Page::Title => {}
        }
    }
}

pub fn key_char(k: Scancode) -> Option<char> {
    let n = k.name();
    if n.len() == 1 {
        let c = n.chars().next().unwrap();
        if c.is_ascii_alphanumeric() { return Some(c); }
    }
    if k == Scancode::Space { return Some(' '); }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(ingame: bool) -> Menu {
        Menu::new(ingame, true, true, vec![None; 10], Default::default(), Default::default())
    }

    fn click(m: &mut Menu, x: i32, y: i32) -> Action { m.pointer(Pointer::Click { x, y }) }

    #[test]
    fn mouse_starts_a_game_and_goes_back() {
        let mut m = menu(false);
        click(&mut m, 5, 5); // leave the title picture
        assert!(m.page == Page::Main);
        click(&mut m, 120, MENU_Y + 3); // New Game
        assert!(m.page == Page::Skill);
        m.pointer(Pointer::Back);
        assert!(m.page == Page::Main);
        click(&mut m, 120, MENU_Y + 3);
        assert_eq!(click(&mut m, 100, NM_Y + 7 + 3 * 13), Action::NewGame(3));
    }

    #[test]
    fn mouse_ignores_disabled_rows_and_empty_space() {
        let mut m = menu(false);
        click(&mut m, 5, 5);
        assert_eq!(click(&mut m, 120, MENU_Y + 4 * 13), Action::None); // Save Game is off outside a game
        assert_eq!(click(&mut m, 2, 2), Action::None);
        assert!(m.page == Page::Main && m.cur == 0);
    }

    #[test]
    fn mouse_answers_the_quit_question() {
        let mut m = menu(false);
        click(&mut m, 5, 5);
        click(&mut m, 120, MENU_Y + 10 * 13);
        assert_eq!(click(&mut m, NO.0 + 2, NO.1 + 2), Action::None);
        assert!(m.page == Page::Main);
        click(&mut m, 120, MENU_Y + 10 * 13);
        assert_eq!(click(&mut m, YES.0 + 2, YES.1 + 2), Action::Quit);
    }

    #[test]
    fn mouse_sets_the_view_size() {
        let mut m = menu(false);
        m.page = Page::View;
        assert!(matches!(click(&mut m, SLIDER.0 + SLIDER.2, SLIDER.1 + 3), Action::View(s) if s.view_size == crate::video::MAX_SIZE));
        assert!(matches!(m.pointer(Pointer::Move { x: SLIDER.0, y: SLIDER.1 + 3, held: true }), Action::View(s) if s.view_size == crate::video::MIN_SIZE));
    }

    #[test]
    fn pointing_at_the_mod_list_does_not_scroll_it() {
        let mut m = menu(false);
        m.page = Page::Mods;
        let n = m.mods.len() + 1;
        for _ in 1..n { m.pointer(Pointer::Wheel(-1)); }
        let top = m.mods_top;
        assert_eq!(top, n.saturating_sub(MOD_ROWS));
        m.pointer(Pointer::Move { x: 100, y: 59, held: false });
        assert_eq!((m.mods_cur, m.mods_top), (top, top));
    }
}
