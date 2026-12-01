use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(mobile)]
use tauri::{Manager, plugin::PluginHandle};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitPlayerArgs {
    pub cache_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadArgs {
    pub url: String,
    pub headers: HashMap<String, String>,
    pub start_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PausedArgs {
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeekArgs {
    pub position_sec: f64,
    pub relative: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedArgs {
    pub speed: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeArgs {
    pub volume: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagArgs {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrightnessArgs {
    pub value: f32,
}

#[cfg(mobile)]
pub struct HikariPlayer<R: Runtime>(PluginHandle<R>);

#[cfg(mobile)]
impl<R: Runtime> HikariPlayer<R> {
    pub fn init_player(&self, args: InitPlayerArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("initPlayer", args)
            .map_err(|e| e.to_string())
    }

    pub fn load(&self, args: LoadArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("load", args)
            .map_err(|e| e.to_string())
    }

    pub fn set_paused(&self, args: PausedArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("setPaused", args)
            .map_err(|e| e.to_string())
    }

    pub fn seek(&self, args: SeekArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("seek", args)
            .map_err(|e| e.to_string())
    }

    pub fn set_speed(&self, args: SpeedArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("setSpeed", args)
            .map_err(|e| e.to_string())
    }

    pub fn set_volume(&self, args: VolumeArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("setVolume", args)
            .map_err(|e| e.to_string())
    }

    pub fn enter_pip(&self, args: FlagArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("enterPip", args)
            .map_err(|e| e.to_string())
    }

    pub fn set_landscape(&self, args: FlagArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("setLandscape", args)
            .map_err(|e| e.to_string())
    }

    pub fn set_brightness(&self, args: BrightnessArgs) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("setBrightness", args)
            .map_err(|e| e.to_string())
    }

    pub fn destroy_player(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<()>("destroyPlayer", ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(mobile)]
#[tauri::command]
async fn init_player<R: Runtime>(
    app: tauri::AppHandle<R>,
    args: InitPlayerArgs,
) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().init_player(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn load<R: Runtime>(app: tauri::AppHandle<R>, args: LoadArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().load(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn set_paused<R: Runtime>(app: tauri::AppHandle<R>, args: PausedArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().set_paused(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn seek<R: Runtime>(app: tauri::AppHandle<R>, args: SeekArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().seek(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn set_speed<R: Runtime>(app: tauri::AppHandle<R>, args: SpeedArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().set_speed(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn set_volume<R: Runtime>(app: tauri::AppHandle<R>, args: VolumeArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().set_volume(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn enter_pip<R: Runtime>(app: tauri::AppHandle<R>, args: FlagArgs) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().enter_pip(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn set_landscape<R: Runtime>(
    app: tauri::AppHandle<R>,
    args: FlagArgs,
) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().set_landscape(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn set_brightness<R: Runtime>(
    app: tauri::AppHandle<R>,
    args: BrightnessArgs,
) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().set_brightness(args)
}

#[cfg(mobile)]
#[tauri::command]
async fn destroy_player<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    app.state::<HikariPlayer<R>>().destroy_player()
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("hikari-player");

    #[cfg(mobile)]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            init_player,
            load,
            set_paused,
            seek,
            set_speed,
            set_volume,
            enter_pip,
            set_landscape,
            set_brightness,
            destroy_player,
        ])
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            let handle = api.register_android_plugin("com.hikari.player", "HikariPlayerPlugin")?;
            #[cfg(target_os = "ios")]
            let handle = return Ok(());
            app.manage(HikariPlayer(handle));
            Ok(())
        });

    builder.build()
}
