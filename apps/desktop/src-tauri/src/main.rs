#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|arg| arg == "--plugin-host") {
        std::process::exit(lightguard_lib::plugins::host::run());
    }
    lightguard_lib::run()
}
