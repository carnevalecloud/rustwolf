//! Key bindings and mouse settings (the Control menu), stored in controls.txt.
use sdl2::keyboard::{KeyboardState, Scancode};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act { Forward, Back, TurnLeft, TurnRight, StrafeLeft, StrafeRight, StrafeMod, Run, Fire, Use }

pub const ACTS: [(Act, &str, &str); 10] = [
    (Act::Forward, "forward", "Move forward"),
    (Act::Back, "back", "Move back"),
    (Act::TurnLeft, "turn_left", "Turn left"),
    (Act::TurnRight, "turn_right", "Turn right"),
    (Act::StrafeLeft, "strafe_left", "Strafe left"),
    (Act::StrafeRight, "strafe_right", "Strafe right"),
    (Act::StrafeMod, "strafe_mod", "Strafe modifier"),
    (Act::Run, "run", "Run"),
    (Act::Fire, "fire", "Fire"),
    (Act::Use, "use", "Use / open"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Controls {
    /// Two keys per action: the first is what the menu rebinds, the second is a fixed alternate.
    pub keys: [[Option<Scancode>; 2]; 10],
    pub mouse: bool,
    /// Gentle horizontal correction for touch firing (not keyboard or mouse).
    pub aim_assist: bool,
    /// 0..=12, like the original's mouse adjustment.
    pub sensitivity: i32,
}

impl Default for Controls {
    /// The original's keys: arrows, Alt to strafe, Shift to run, Ctrl to fire, Space to use.
    fn default() -> Self {
        use Scancode::*;
        let k = |a: Scancode| [Some(a), None];
        let none = [None, None];
        Controls {
            keys: [k(Up), k(Down), k(Left), k(Right), none, none, k(LAlt), k(LShift), k(LCtrl), k(Space)],
            mouse: true,
            aim_assist: false,
            sensitivity: 5,
        }
    }
}

impl Controls {
    /// Optional modern layout: WASD to move and strafe, arrows to turn, mouse to turn, E to use.
    pub fn wasd() -> Self {
        use Scancode::*;
        let mut c = Controls::default();
        c.keys[0] = [Some(W), Some(Up)];
        c.keys[1] = [Some(S), Some(Down)];
        c.keys[4] = [Some(A), None];
        c.keys[5] = [Some(D), None];
        c.keys[9] = [Some(E), Some(Space)];
        c
    }
}

fn path() -> std::path::PathBuf { crate::save::dir().join("controls.txt") }

impl Controls {
    pub fn load() -> Self {
        let mut c = Controls::default();
        let Ok(t) = std::fs::read_to_string(path()) else { return c };
        for line in t.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k == "aim_assist" { c.aim_assist = v == "1"; continue; }
            if k == "mouse" { c.mouse = v == "1"; continue; }
            if k == "sensitivity" { if let Ok(n) = v.parse::<i32>() { c.sensitivity = n.clamp(0, 12); } continue; }
            if let Some(i) = ACTS.iter().position(|a| a.1 == k) {
                let mut parts = v.split(',');
                for slot in 0..2 {
                    c.keys[i][slot] = parts.next().and_then(|n| Scancode::from_name(n.trim()));
                }
            }
        }
        c
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::save::dir());
        let mut s = format!("mouse={}\nsensitivity={}\naim_assist={}\n", self.mouse as i32, self.sensitivity, self.aim_assist as i32);
        for (i, a) in ACTS.iter().enumerate() {
            let n = |o: Option<Scancode>| o.map_or(String::new(), |k| k.name().to_string());
            s += &format!("{}={},{}\\n", a.1, n(self.keys[i][0]), n(self.keys[i][1])).replace("\\n", "\n");
        }
        let _ = std::fs::write(path(), s);
    }

    fn idx(a: Act) -> usize { ACTS.iter().position(|x| x.0 == a).unwrap() }

    pub fn down(&self, kb: &KeyboardState, a: Act) -> bool {
        self.keys[Self::idx(a)].iter().flatten().any(|&k| kb.is_scancode_pressed(k))
    }

    /// Binds `key` to the action, taking it away from any other action first.
    pub fn bind(&mut self, a: Act, key: Scancode) {
        for slots in self.keys.iter_mut() { for s in slots.iter_mut() { if *s == Some(key) { *s = None; } } }
        self.keys[Self::idx(a)][0] = Some(key);
    }

    pub fn label(&self, i: usize) -> String {
        self.keys[i][0].map_or("(none)".to_string(), |k| k.name().to_string())
    }
}
