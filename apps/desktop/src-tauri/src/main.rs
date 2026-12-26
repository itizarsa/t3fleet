// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = t3fleet_lib::cli::main(&args) {
        std::process::exit(code);
    }
    t3fleet_lib::run()
}
