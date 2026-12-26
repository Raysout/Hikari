const COMMANDS: &[&str] = &[
    "get_device_info",
    "start_voice_search",
    "init_player",
    "load",
    "set_paused",
    "seek",
    "set_speed",
    "set_volume",
    "enter_pip",
    "set_landscape",
    "set_brightness",
    "destroy_player",
    "register_listener",
    "remove_listener",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
