/// All of the app's own commands. Because of this list, a window may only call a command
/// if a file in `capabilities/` allows it (`allow-<name>`); without
/// this list every window could do anything. `src/lib/permissions.test.ts` checks that the
/// list equals `generate_handler!` in lib.rs and that every window gets what it uses.
const COMMANDS: &[&str] = &[
    "current_state",
    "away_status",
    "toggle_away",
    "look_for_update",
    "restart_app",
    "set_shortcuts",
    "set_menu_texts",
    "set_crash_display_seconds",
    "set_car_positions",
    "set_sync_config",
    "sync_status",
    "sync_now",
    "jump_to",
    "jump_back",
    "director_screens",
    "director_choose",
    "director_cut",
    "set_overlay_visible",
    "bring_window_here",
    "overlay_visibility",
    "window_bounds",
    "set_window_bounds",
    "grow_window",
    "set_placing",
    "placing_state",
    "on_top_state",
    "set_on_top",
    "show_window_menu",
    "setups_state",
    "save_setup",
    "delete_setup",
    "open_setup",
    "read_settings_files",
    "save_backup",
    "open_backup",
    "apply_backup",
    "set_lights_config",
    "lights_status",
    "lights_find",
    "lights_pair",
    "lights_forget",
    "lights_rooms",
    "lights_preview",
    "phone_status",
    "phone_enable",
    "phone_unpair",
    "problem_report_data",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("tauri-build failed");
}
