/// Alle eigen commando's van de app. Door deze lijst mag een venster een commando pas
/// aanroepen als een bestand in `capabilities/` dat toestaat (`allow-<naam>`); zonder
/// deze lijst mocht elk venster alles. `src/lib/permissions.test.ts` controleert dat de
/// lijst gelijk is aan `generate_handler!` in lib.rs en dat elk venster krijgt wat het gebruikt.
const COMMANDS: &[&str] = &[
    "current_state",
    "away_status",
    "toggle_away",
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
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri-build is mislukt");
}
