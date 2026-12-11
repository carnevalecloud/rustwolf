//! Platform specifics: where user data and game data live (desktop vs Android).
use std::path::PathBuf;

/// True when built for a touch device.
pub const MOBILE: bool = cfg!(target_os = "android");

#[cfg(target_os = "android")]
unsafe extern "C" {
    fn SDL_AndroidGetInternalStoragePath() -> *const std::os::raw::c_char;
    fn SDL_AndroidGetExternalStoragePath() -> *const std::os::raw::c_char;
}

#[cfg(target_os = "android")]
fn sdl_path(f: unsafe extern "C" fn() -> *const std::os::raw::c_char) -> Option<PathBuf> {
    let p = unsafe { f() };
    if p.is_null() { return None; }
    Some(PathBuf::from(unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()))
}

/// App-private storage on Android (always writable).
#[cfg(target_os = "android")]
pub fn internal_dir() -> Option<PathBuf> { sdl_path(SDL_AndroidGetInternalStoragePath) }

/// App-specific external storage (`Android/data/<package>/files`): reachable from a file manager or adb.
#[cfg(target_os = "android")]
pub fn external_dir() -> Option<PathBuf> { sdl_path(SDL_AndroidGetExternalStoragePath) }

/// Directory for settings, saved games and high scores.
pub fn user_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    { if let Some(d) = internal_dir() { return d.join("user"); } }
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("wolf3d-rs")
}

/// Extra places to look for the game data files.
pub fn data_dirs() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut v: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "android")]
    {
        if let Some(d) = external_dir() { v.push(d.join("data")); v.push(d); }
        if let Some(d) = internal_dir() { v.push(d.join("data")); }
    }
    v
}

/// On Android, copies the game data bundled in the APK (listed in `assets/files.txt`) to internal
/// storage the first time, so the rest of the game can use plain files.
#[cfg(target_os = "android")]
pub fn extract_bundled_data() {
    use std::io::Read;
    let Some(dest) = internal_dir().map(|d| d.join("data")) else { return };
    let Ok(mut list) = sdl2::rwops::RWops::from_file("files.txt", "rb") else { return };
    let mut text = String::new();
    if list.read_to_string(&mut text).is_err() { return; }
    let _ = std::fs::create_dir_all(&dest);
    for name in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let out = dest.join(name);
        if out.exists() { continue; }
        if let Ok(mut f) = sdl2::rwops::RWops::from_file(name, "rb") {
            let mut buf = Vec::new();
            if f.read_to_end(&mut buf).is_ok() { let _ = std::fs::write(&out, buf); }
        }
    }
}

#[cfg(not(target_os = "android"))]
pub fn extract_bundled_data() {}

#[cfg(target_os = "android")]
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: i32, tag: *const std::os::raw::c_char, text: *const std::os::raw::c_char) -> i32;
}

/// Writes a line to logcat (tag `wolf3d`) on Android; to stderr elsewhere.
pub fn log(msg: &str) {
    #[cfg(target_os = "android")]
    {
        let t = std::ffi::CString::new(msg.replace('\0', " ")).unwrap_or_default();
        unsafe { __android_log_write(6, c"wolf3d".as_ptr(), t.as_ptr()); }
    }
    #[cfg(not(target_os = "android"))]
    eprintln!("{}", msg);
}

/// Sends panics to the log too (Android discards stderr).
pub fn init_logging() {
    #[cfg(target_os = "android")]
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("panic: {}", info);
        log(&msg);
        if let Some(d) = user_dir_opt() { let _ = std::fs::create_dir_all(&d); let _ = std::fs::write(d.join("last_error.txt"), &msg); }
        show_message(&msg);
    }));
}

#[cfg(target_os = "android")]
fn user_dir_opt() -> Option<PathBuf> { Some(user_dir()) }

fn show_message(msg: &str) {
    #[cfg(target_os = "android")]
    {
        let _ = sdl2::messagebox::show_simple_message_box(sdl2::messagebox::MessageBoxFlag::ERROR, "Wolfenstein 3D", msg, None);
    }
    let _ = msg;
}

/// Reports a startup failure so it is visible on a phone (log, file and message box).
pub fn fatal(msg: &str) {
    log(&format!("wolf3d: {}", msg));
    #[cfg(target_os = "android")]
    {
        let d = user_dir();
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("last_error.txt"), msg);
        let hint = format!("{}\n\nPut the game data (VSWAP.*, MAPHEAD.*, GAMEMAPS.* ...) in {}", msg,
            external_dir().map(|d| d.join("data").display().to_string()).unwrap_or_default());
        show_message(&hint);
    }
}

use std::sync::atomic::{AtomicI32, Ordering};

static INSETS: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];

/// Safe-area insets in pixels `(left, top, right, bottom)`: status bar, display cutout, gesture bar.
pub fn safe_insets() -> (i32, i32, i32, i32) {
    let g = |i: usize| INSETS[i].load(Ordering::Relaxed).max(0);
    (g(0), g(1), g(2), g(3))
}

/// Called from `WolfActivity.java` whenever the system bars or cutout change.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_wolf3d_rs_WolfActivity_nativeInsets(_env: *mut std::ffi::c_void, _class: *mut std::ffi::c_void, l: i32, t: i32, r: i32, b: i32) {
    for (i, v) in [l, t, r, b].into_iter().enumerate() { INSETS[i].store(v, Ordering::Relaxed); }
}
