fn main() {
    if let Err(e) = wolf3d::run() {
        eprintln!("{}", e);
        std::process::exit(1);
    }
}
