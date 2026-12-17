mod commands;
mod desktop;
mod library;
mod models;
mod package;
mod process_windows;
mod runner;
mod runtimes;
mod storage;
mod webdav;

pub fn run() {
    commands::launch();
}
