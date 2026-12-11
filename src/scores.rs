//! High-score table (CheckHighScore / DrawHighScores).
use crate::gfx::Gfx;

pub const MAX_SCORES: usize = 7;
pub const MAX_NAME: usize = 57;

#[derive(Clone)]
pub struct Score { pub name: String, pub score: i32, pub completed: i32 }

pub struct HighScores { pub list: Vec<Score> }

fn path() -> std::path::PathBuf { crate::save::game_dir().join("scores.dat") }

impl HighScores {
    pub fn load() -> Self {
        let defaults = ["id software-'92", "Adrian Carmack", "John Carmack", "Kevin Cloud", "Tom Hall", "John Romero", "Jay Wilbur"];
        let mut list: Vec<Score> = defaults.iter().map(|n| Score { name: n.to_string(), score: 10000, completed: 1 }).collect();
        if let Ok(text) = std::fs::read_to_string(path()) {
            let mut parsed = Vec::new();
            for line in text.lines() {
                let mut p = line.splitn(3, '\t');
                if let (Some(s), Some(c), Some(n)) = (p.next(), p.next(), p.next()) {
                    if let (Ok(score), Ok(completed)) = (s.parse(), c.parse()) { parsed.push(Score { name: n.to_string(), score, completed }); }
                }
            }
            if parsed.len() == MAX_SCORES { list = parsed; }
        }
        HighScores { list }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::save::game_dir());
        let text: String = self.list.iter().map(|s| format!("{}\t{}\t{}\n", s.score, s.completed, s.name.replace(['\t', '\n'], " "))).collect();
        let _ = std::fs::write(path(), text);
    }

    /// Inserts the score if it makes the table; returns its row.
    pub fn check(&mut self, score: i32, completed: i32) -> Option<usize> {
        for i in 0..MAX_SCORES {
            let s = &self.list[i];
            if score > s.score || (score == s.score && completed > s.completed) {
                self.list.insert(i, Score { name: String::new(), score, completed });
                self.list.truncate(MAX_SCORES);
                return Some(i);
            }
        }
        None
    }

    pub fn draw(&self, screen: &mut [u8], g: &mut Gfx, editing: Option<(usize, &str)>) {
        screen.fill(0x29);
        screen[10 * 320..34 * 320].fill(0);
        screen[32 * 320..33 * 320].fill(0x2c);
        let blit = |screen: &mut [u8], g: &mut Gfx, name: &str, x: usize, y: usize| {
            let id=g.chunk_id(name);
            let Some(p)=g.try_pic(id) else {return;};
            for row in 0..p.h { for col in 0..p.w {
                if x + col < 320 && y + row < 200 { screen[(y + row) * 320 + x + col] = p.data[row * p.w + col]; }
            } }
        };
        blit(screen, g, "HIGHSCORESPIC", 48, 0);
        blit(screen, g, "C_NAMEPIC", 32, 68);
        blit(screen, g, "C_LEVELPIC", 160, 68);
        blit(screen, g, "C_SCOREPIC", 224, 68);
        let f = g.font(0);
        let fixed = |n: i32| -> Vec<u8> { n.max(0).to_string().bytes().map(|c| c + (129 - b'0')).collect() };
        for (i, s) in self.list.iter().enumerate() {
            let y = 76 + 16 * i as i32;
            let name = match editing { Some((r, t)) if r == i => format!("{}_", t), _ => s.name.clone() };
            f.draw(screen, 32, y, &name, 15);
            let lvl = fixed(s.completed);
            let x = 22 * 8 - f.measure_bytes(&lvl) as i32 - 6;
            let x = f.draw(screen, x, y, "E1/L", 15);
            f.draw_bytes(screen, x, y, &lvl, 15);
            let sc = fixed(s.score);
            f.draw_bytes(screen, 34 * 8 - 8 - f.measure_bytes(&sc) as i32, y, &sc, 15);
        }
    }
}
