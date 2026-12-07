//! Amagi Sync 桌面視窗進入點。
// release 版不另開主控台視窗
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    amagi_sync_desktop::run()
}
