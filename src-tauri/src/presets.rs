//! Built-in presets, backup restore, and import/export of `truekeys.ini`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::install::INI;
use crate::payload;
use crate::truekeys_ini::{self, TrueKeysState};
use crate::vodka;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

pub fn list_presets() -> Vec<PresetInfo> {
    vec![PresetInfo {
        id: "rdr2_gta6_tkl".into(),
        name: "RDR2 + GTA VI + 80% TKL (от Паши)".into(),
        description: "Основной бесконфликтный эталон: F — транспорт, T — удар/приклад, G — граната/C4, Y/H — диалог NPC, R — перезарядка/захват, авиа-штурвал и гидравлика мышью без Numpad.".into(),
    }]
}

pub fn apply_preset(game_dir: &Path, preset_id: &str) -> Result<TrueKeysState, String> {
    let text = match preset_id {
        "rdr2_gta6_tkl" => payload::DEFAULT_INI,
        other => return Err(format!("Неизвестный пресет: {other}")),
    };
    let ini_path = game_dir.join(INI);
    if ini_path.is_file() {
        truekeys_ini::create_numbered_backup(&ini_path).map_err(|e| e.to_string())?;
    }
    vodka::write_atomic(&ini_path, text.as_bytes())
        .map_err(|e| format!("Не удалось записать {}: {e}", ini_path.display()))?;
    Ok(truekeys_ini::load_state(game_dir))
}

fn find_latest_backup(game_dir: &Path) -> Option<PathBuf> {
    let mut numbered: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(game_dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(suffix) = name
                .to_ascii_lowercase()
                .strip_prefix("truekeys.ini.before-")
            {
                if let Ok(n) = suffix.parse::<u32>() {
                    numbered.push((n, entry.path()));
                }
            }
        }
    }
    numbered.sort_by_key(|(n, _)| *n);
    if let Some((_, path)) = numbered.pop() {
        return Some(path);
    }
    let session_backup = game_dir.join("truekeys.ini.pavlec-backup");
    session_backup.is_file().then_some(session_backup)
}

pub fn restore_latest_backup(game_dir: &Path) -> Result<(TrueKeysState, String), String> {
    let Some(backup_path) = find_latest_backup(game_dir) else {
        return Err("Бэкапы truekeys.ini в папке Game не найдены.".into());
    };
    let bytes = fs::read(&backup_path)
        .map_err(|e| format!("Не удалось прочитать бэкап {}: {e}", backup_path.display()))?;
    let ini_path = game_dir.join(INI);
    vodka::write_atomic(&ini_path, &bytes)
        .map_err(|e| format!("Не удалось восстановить {}: {e}", ini_path.display()))?;
    let name = backup_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((truekeys_ini::load_state(game_dir), name))
}

pub fn export_ini(game_dir: &Path, dest_path: &Path) -> Result<(), String> {
    let ini_path = game_dir.join(INI);
    if !ini_path.is_file() {
        return Err(format!("truekeys.ini не найден: {}", ini_path.display()));
    }
    let bytes = fs::read(&ini_path)
        .map_err(|e| format!("Ошибка чтения {}: {e}", ini_path.display()))?;
    vodka::write_atomic(dest_path, &bytes)
        .map_err(|e| format!("Ошибка экспорта в {}: {e}", dest_path.display()))
}

pub fn import_ini(game_dir: &Path, src_path: &Path) -> Result<TrueKeysState, String> {
    let text = fs::read_to_string(src_path)
        .map_err(|e| format!("Не удалось прочитать {}: {e}", src_path.display()))?;
    if !text.contains("[native]") || !text.contains("[options]") {
        return Err("Выбранный файл не похож на корректный truekeys.ini (отсутствуют секции [options] / [native]).".into());
    }
    let ini_path = game_dir.join(INI);
    if ini_path.is_file() {
        truekeys_ini::create_numbered_backup(&ini_path).map_err(|e| e.to_string())?;
    }
    vodka::write_atomic(&ini_path, text.as_bytes())
        .map_err(|e| format!("Ошибка импорта в {}: {e}", ini_path.display()))?;
    Ok(truekeys_ini::load_state(game_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn apply_preset_backs_up_and_restores_latest() {
        let dir = TempDir::new().unwrap();
        let ini = dir.path().join(INI);
        fs::write(&ini, "[options]\nvodka = on\n[native]\nSpace = JUMP\n# mine\n").unwrap();

        let st = apply_preset(dir.path(), "rdr2_gta6_tkl").unwrap();
        assert!(st.ini_present);
        assert!(st.conflicts.is_empty());
        assert!(dir.path().join("truekeys.ini.before-1").is_file());

        let (restored, backup_name) = restore_latest_backup(dir.path()).unwrap();
        assert_eq!(backup_name, "truekeys.ini.before-1");
        assert!(restored.ini_present);
        assert!(fs::read_to_string(&ini).unwrap().contains("# mine"));
    }

    #[test]
    fn export_and_import_roundtrip() {
        let dir = TempDir::new().unwrap();
        let out_dir = TempDir::new().unwrap();
        apply_preset(dir.path(), "rdr2_gta6_tkl").unwrap();

        let exported = out_dir.path().join("shared_truekeys.ini");
        export_ini(dir.path(), &exported).unwrap();
        assert!(exported.is_file());

        let bad = out_dir.path().join("not_ini.txt");
        fs::write(&bad, "hello world").unwrap();
        assert!(import_ini(dir.path(), &bad).is_err());

        let st = import_ini(dir.path(), &exported).unwrap();
        assert!(st.conflicts.is_empty());
    }
}
