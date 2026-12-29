pub mod conflicts;
pub mod install;
pub mod payload;
pub mod presets;
pub mod truekeys_ini;
pub mod vodka;

use std::path::PathBuf;
use std::process::Command;

const TELEGRAM_CHANNEL_URL: &str = "https://t.me/Pc_Port_Gta6";

use install::{ActionResult, InstallStatus};
use presets::PresetInfo;
use truekeys_ini::TrueKeysState;

#[tauri::command]
fn inspect_game_dir(game_dir: String, vodka_dir: Option<String>) -> Result<InstallStatus, String> {
    let g = PathBuf::from(game_dir);
    let v = vodka_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    install::inspect_dir(&g, v.as_deref())
}

#[tauri::command]
fn install_truekeys(
    game_dir: String,
    vodka_dir: Option<String>,
    overwrite_ini: bool,
    fix_vodka: bool,
) -> Result<ActionResult, String> {
    let g = PathBuf::from(game_dir);
    let v = vodka_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    install::install_or_update(&g, v.as_deref(), overwrite_ini, fix_vodka)
}

#[tauri::command]
fn rollback_truekeys(
    game_dir: String,
    vodka_dir: Option<String>,
    remove_ini_and_backups: bool,
) -> Result<ActionResult, String> {
    let g = PathBuf::from(game_dir);
    let v = vodka_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    install::rollback(&g, v.as_deref(), remove_ini_and_backups)
}

#[tauri::command]
fn fix_vodka_only(game_dir: String, vodka_dir: Option<String>) -> Result<ActionResult, String> {
    let g = PathBuf::from(game_dir);
    let v = vodka_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let mut log = Vec::new();
    vodka::fix_vodka_in(&g, v.as_deref(), true, &mut log)?;
    let status = install::inspect_dir(&g, v.as_deref())?;
    Ok(ActionResult { status, log })
}

#[tauri::command]
fn load_truekeys(game_dir: String) -> TrueKeysState {
    truekeys_ini::load_state(&PathBuf::from(game_dir))
}

#[tauri::command]
fn save_truekeys_bind(
    game_dir: String,
    section: String,
    old_key: String,
    new_key: String,
    action_rhs: String,
) -> Result<TrueKeysState, String> {
    truekeys_ini::save_bind(&PathBuf::from(game_dir), &section, &old_key, &new_key, &action_rhs)
}

#[tauri::command]
fn save_truekeys_option(
    game_dir: String,
    section: String,
    key: String,
    value: String,
) -> Result<TrueKeysState, String> {
    truekeys_ini::save_option(&PathBuf::from(game_dir), &section, &key, &value)
}

#[tauri::command]
fn list_presets() -> Vec<PresetInfo> {
    presets::list_presets()
}

#[tauri::command]
fn apply_preset(game_dir: String, preset_id: String) -> Result<TrueKeysState, String> {
    presets::apply_preset(&PathBuf::from(game_dir), &preset_id)
}

#[tauri::command]
fn restore_latest_backup(game_dir: String) -> Result<(TrueKeysState, String), String> {
    presets::restore_latest_backup(&PathBuf::from(game_dir))
}

#[tauri::command]
fn export_truekeys_ini(game_dir: String, dest_path: String) -> Result<(), String> {
    presets::export_ini(&PathBuf::from(game_dir), &PathBuf::from(dest_path))
}

#[tauri::command]
fn import_truekeys_ini(game_dir: String, src_path: String) -> Result<TrueKeysState, String> {
    presets::import_ini(&PathBuf::from(game_dir), &PathBuf::from(src_path))
}

#[tauri::command]
fn open_telegram_channel() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", TELEGRAM_CHANNEL_URL])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(TELEGRAM_CHANNEL_URL)
            .spawn()
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))?;
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            inspect_game_dir,
            install_truekeys,
            rollback_truekeys,
            fix_vodka_only,
            load_truekeys,
            save_truekeys_bind,
            save_truekeys_option,
            list_presets,
            apply_preset,
            restore_latest_backup,
            export_truekeys_ini,
            import_truekeys_ini,
            open_telegram_channel,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PAVLEC Controls");
}
