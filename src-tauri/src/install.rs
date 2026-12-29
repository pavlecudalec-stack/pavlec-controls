//! Safe 1-click installation, update, backup and full rollback of TrueKeys Custom.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::payload::{self, sha256_bytes, sha256_file};
use crate::vodka::{self, VodkaFileStatus};

/// Supported GTA VI PC build exe SHA-256.
pub const GAME_SHA256: &str = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";

/// FidelityFX stand-in slot and the game's original DLL backup name.
pub const LOADER: &str = "amd_fidelityfx_loader_xbox.dll";
pub const LOADER_ORIGINAL: &str = "amd_fidelityfx_loader_xbox_original.dll";
pub const LOADER_ORIGINAL_SHA256: &str =
    "431bdd2e26c0c8214fd7601140eb9fe6d8a249f5000539453a9a9b6a0b7c0ee8";
/// Safety ceiling for original game DLL (~13 KB); mod DLL is >200 KB (~2.7 MB).
pub const LOADER_ORIGINAL_MAX_BYTES: u64 = 100 * 1024;

pub const LIBRARY: &str = "input_icons_truekeys.gfx";
pub const INI: &str = "truekeys.ini";
pub const STATUS_FILE: &str = "truekeys-status.txt";

/// Export marker present only in TrueKeys runtime DLLs.
const TRUEKEYS_MARK: &[u8] = b"truekeys_dll_main";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoaderState {
    Missing,
    Original,
    TruekeysCurrent,
    TruekeysOutdated,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatusInfo {
    pub raw: String,
    pub version: Option<String>,
    pub loads: Option<u32>,
    pub problems: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStatus {
    pub game_dir: String,
    pub game_exe: Option<String>,
    pub game_supported: bool,
    pub loader: LoaderState,
    pub original_kept: bool,
    pub icons_present: bool,
    pub ini_present: bool,
    pub ini_backups: Vec<String>,
    pub vodka_ini_enabled: bool,
    pub vodka_files: Vec<VodkaFileStatus>,
    pub runtime_status: Option<RuntimeStatusInfo>,
    pub runtime_version: String,
    pub can_install: bool,
    pub can_rollback: bool,
    pub blocking_reason: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub status: InstallStatus,
    pub log: Vec<String>,
}

#[derive(Clone, Copy)]
struct ExpectedHashes<'a> {
    game_sha256: &'a str,
    original_loader_sha256: &'a str,
}

const DEFAULT_HASHES: ExpectedHashes<'static> = ExpectedHashes {
    game_sha256: GAME_SHA256,
    original_loader_sha256: LOADER_ORIGINAL_SHA256,
};

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_truekeys_artifact(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("truekeys")
        || n.starts_with("input_icons_truekeys")
        || n.ends_with(".truekeys-tmp")
        || n.ends_with(".truekeys-prev")
}

fn contains_truekeys_mark(bytes: &[u8]) -> bool {
    bytes
        .windows(TRUEKEYS_MARK.len())
        .any(|w| w == TRUEKEYS_MARK)
}

fn classify_loader(path: &Path, expected_original_sha256: &str) -> std::io::Result<LoaderState> {
    if !path.is_file() {
        return Ok(LoaderState::Missing);
    }
    let bytes = fs::read(path)?;
    if contains_truekeys_mark(&bytes) {
        let is_current = bytes.len() == payload::STANDIN_DLL.len()
            && sha256_bytes(&bytes) == payload::STANDIN_SHA256;
        return Ok(if is_current {
            LoaderState::TruekeysCurrent
        } else {
            LoaderState::TruekeysOutdated
        });
    }
    if (bytes.len() as u64) <= LOADER_ORIGINAL_MAX_BYTES
        && sha256_bytes(&bytes) == expected_original_sha256
    {
        return Ok(LoaderState::Original);
    }
    Ok(LoaderState::Unknown)
}

fn is_valid_original_dll(path: &Path, expected_original_sha256: &str) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() > LOADER_ORIGINAL_MAX_BYTES {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    !contains_truekeys_mark(&bytes) && sha256_bytes(&bytes) == expected_original_sha256
}

fn parse_runtime_status(dir: &Path) -> Option<RuntimeStatusInfo> {
    let raw = fs::read_to_string(dir.join(STATUS_FILE)).ok()?;
    let mut version = None;
    let mut loads = None;
    let mut problems = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed
            .split_once(':')
            .or_else(|| trimmed.split_once('='))
            .or_else(|| trimmed.split_once(' '))
        {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "version" => version = Some(val.to_string()),
                "loads" => loads = val.parse::<u32>().ok(),
                "problems" => problems = val.parse::<u32>().ok(),
                _ => {}
            }
        }
    }

    Some(RuntimeStatusInfo {
        raw,
        version,
        loads,
        problems,
    })
}

pub fn next_backup_path(path: &Path) -> PathBuf {
    (1u32..)
        .map(|n| PathBuf::from(format!("{}.before-{n}", path.display())))
        .find(|p| !p.exists())
        .expect("backup index available")
}

fn list_ini_backups(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut backups: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| file_name(&e.path()))
        .filter(|name| name.to_ascii_lowercase().starts_with("truekeys.ini.before-"))
        .collect();
    backups.sort();
    backups
}

pub fn inspect_dir(game_dir: &Path, vodka_dir: Option<&Path>) -> Result<InstallStatus, String> {
    inspect_with_hashes(game_dir, vodka_dir, DEFAULT_HASHES)
}

fn inspect_with_hashes(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    hashes: ExpectedHashes<'_>,
) -> Result<InstallStatus, String> {
    if !game_dir.is_dir() {
        return Err(format!("Папка не найдена: {}", game_dir.display()));
    }

    let mut exes: Vec<PathBuf> = fs::read_dir(game_dir)
        .map_err(|e| format!("Не удалось прочитать папку {}: {e}", game_dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                && !p
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().ends_with("_truekeys"))
        })
        .collect();
    exes.sort();

    // Prioritize known game exe names before hashing other exes in the folder.
    exes.sort_by_key(|p| {
        let lower = file_name(p).to_ascii_lowercase();
        if lower == "game_scarlett_master.exe" {
            0
        } else if lower == "game.exe" {
            1
        } else {
            2
        }
    });

    let mut matched_game: Option<PathBuf> = None;
    for exe in &exes {
        if sha256_file(exe).is_ok_and(|h| h == hashes.game_sha256) {
            matched_game = Some(exe.clone());
            break;
        }
    }

    let loader = classify_loader(&game_dir.join(LOADER), hashes.original_loader_sha256)
        .map_err(|e| format!("Ошибка проверки {LOADER}: {e}"))?;
    let original_kept = is_valid_original_dll(
        &game_dir.join(LOADER_ORIGINAL),
        hashes.original_loader_sha256,
    );
    let icons_present = game_dir.join(LIBRARY).is_file();
    let ini_path = game_dir.join(INI);
    let ini_present = ini_path.is_file();
    let vodka_ini_enabled = fs::read_to_string(&ini_path).is_ok_and(|t| vodka::ini_vodka_on(&t));
    let ini_backups = list_ini_backups(game_dir);
    let vodka_files = vodka::inspect_vodka(game_dir, vodka_dir);
    let runtime_status = parse_runtime_status(game_dir);

    let game_supported = matched_game.is_some();
    let blocking_reason = if !game_supported {
        Some(
            "В папке не найден поддерживаемый game_scarlett_master.exe / game.exe (не совпал SHA-256)."
                .to_string(),
        )
    } else {
        match loader {
            LoaderState::Original => None,
            LoaderState::TruekeysCurrent | LoaderState::TruekeysOutdated | LoaderState::Missing => {
                if original_kept {
                    None
                } else {
                    Some(format!(
                        "Отсутствует оригинальная {LOADER_ORIGINAL}. Восстановите исходную {LOADER} игры перед установкой."
                    ))
                }
            }
            LoaderState::Unknown => Some(format!(
                "{LOADER} не является ни оригиналом игры, ни TrueKeys (возможно, другой мод). Удалите сторонний файл и верните оригинал."
            )),
        }
    };

    let can_install = blocking_reason.is_none();
    let can_rollback = matches!(
        loader,
        LoaderState::TruekeysCurrent | LoaderState::TruekeysOutdated
    ) && original_kept
        || (loader == LoaderState::Missing && original_kept)
        || icons_present
        || ini_present
        || !ini_backups.is_empty();

    Ok(InstallStatus {
        game_dir: game_dir.display().to_string(),
        game_exe: matched_game.map(|p| file_name(&p)),
        game_supported,
        loader,
        original_kept,
        icons_present,
        ini_present,
        ini_backups,
        vodka_ini_enabled,
        vodka_files,
        runtime_status,
        runtime_version: payload::RUNTIME_VERSION.to_string(),
        can_install,
        can_rollback,
        blocking_reason,
    })
}

pub fn install_or_update(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    overwrite_ini: bool,
    fix_vodka: bool,
) -> Result<ActionResult, String> {
    install_with_hashes(game_dir, vodka_dir, overwrite_ini, fix_vodka, DEFAULT_HASHES)
}

fn install_with_hashes(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    overwrite_ini: bool,
    fix_vodka: bool,
    hashes: ExpectedHashes<'_>,
) -> Result<ActionResult, String> {
    let mut log = Vec::new();
    let st = inspect_with_hashes(game_dir, vodka_dir, hashes)?;
    if let Some(reason) = st.blocking_reason {
        return Err(reason);
    }

    let game_name = st.game_exe.clone().unwrap_or_default();
    log.push(format!("Игра подтверждена: {game_name} (SHA-256 OK)"));

    let loader_path = game_dir.join(LOADER);
    let original_path = game_dir.join(LOADER_ORIGINAL);

    // Step 1: Critical DLL backup — never overwrite original, never save mod DLL as _original.dll.
    match st.loader {
        LoaderState::Original => {
            if st.original_kept {
                log.push(format!(
                    "Оригинальная {LOADER_ORIGINAL} уже сохранена и проверена"
                ));
            } else {
                if original_path.exists() {
                    return Err(format!(
                        "{LOADER_ORIGINAL} уже существует, но не совпадает с оригиналом игры. Проверьте папку вручную."
                    ));
                }
                fs::rename(&loader_path, &original_path)
                    .map_err(|e| format!("Не удалось переименовать {LOADER} в {LOADER_ORIGINAL}: {e}"))?;
                log.push(format!(
                    "Оригинал сохранён: {LOADER} → {LOADER_ORIGINAL}"
                ));
            }
        }
        LoaderState::TruekeysCurrent | LoaderState::TruekeysOutdated | LoaderState::Missing => {
            if !st.original_kept {
                return Err(format!(
                    "Не найдена проверенная {LOADER_ORIGINAL}. Установка остановлена ради безопасности."
                ));
            }
        }
        LoaderState::Unknown => {
            return Err(format!(
                "{LOADER} не распознана (не оригинал и не TrueKeys). Установка отменена."
            ));
        }
    }

    // Step 2: Write TrueKeys Custom stand-in DLL & icon library atomically.
    vodka::write_atomic(&loader_path, payload::STANDIN_DLL)
        .map_err(|e| format!("Не удалось записать {LOADER}: {e}"))?;
    log.push(match st.loader {
        LoaderState::TruekeysCurrent => format!("Переустановлена {LOADER} (v{})", payload::RUNTIME_VERSION),
        LoaderState::TruekeysOutdated => format!("Обновлена {LOADER} → v{}", payload::RUNTIME_VERSION),
        _ => format!("Установлена {LOADER} (v{})", payload::RUNTIME_VERSION),
    });

    vodka::write_atomic(&game_dir.join(LIBRARY), payload::ICONS_GFX)
        .map_err(|e| format!("Не удалось записать {LIBRARY}: {e}"))?;
    log.push(format!("Установлены иконки клавиш ({LIBRARY})"));

    // Step 3: truekeys.ini (always back up existing user config before overwriting).
    let ini_path = game_dir.join(INI);
    let mut ini_backed_up = false;
    if !ini_path.is_file() {
        vodka::write_atomic(&ini_path, payload::DEFAULT_INI.as_bytes())
            .map_err(|e| format!("Не удалось записать {INI}: {e}"))?;
        log.push(format!("Записан эталонный конфиг RDR2 + GTA VI ({INI})"));
    } else if overwrite_ini {
        let backup = next_backup_path(&ini_path);
        fs::copy(&ini_path, &backup)
            .map_err(|e| format!("Не удалось создать бэкап {INI}: {e}"))?;
        ini_backed_up = true;
        vodka::write_atomic(&ini_path, payload::DEFAULT_INI.as_bytes())
            .map_err(|e| format!("Не удалось обновить {INI}: {e}"))?;
        log.push(format!(
            "Создан бэкап {} и записан эталонный {INI}",
            file_name(&backup)
        ));
    } else {
        log.push(format!("Пользовательский {INI} сохранён без перезаписи"));
    }

    // Step 4: Auto host compatibility (VODKA / larp-based hosts vs universal port mode).
    let detected_host_files = vodka::candidate_paths(game_dir, vodka_dir, false);
    let enable_vodka_hook = fix_vodka && !detected_host_files.is_empty();

    let current_ini = fs::read_to_string(&ini_path)
        .map_err(|e| format!("Не удалось прочитать {INI}: {e}"))?;
    let patched_ini = vodka::set_ini_vodka(&current_ini, enable_vodka_hook);
    if patched_ini != current_ini {
        if !ini_backed_up && st.ini_present {
            let backup = next_backup_path(&ini_path);
            fs::copy(&ini_path, &backup)
                .map_err(|e| format!("Не удалось создать бэкап {INI}: {e}"))?;
            log.push(format!("Создан бэкап {}", file_name(&backup)));
        }
        vodka::write_atomic(&ini_path, patched_ini.as_bytes())
            .map_err(|e| format!("Не удалось обновить {INI}: {e}"))?;
        log.push(format!(
            "В {INI} выставлено vodka = {}",
            if enable_vodka_hook { "on" } else { "off" }
        ));
    }

    if fix_vodka {
        vodka::fix_vodka_in(game_dir, vodka_dir, false, &mut log)?;
    }

    let status = inspect_with_hashes(game_dir, vodka_dir, hashes)?;
    Ok(ActionResult { status, log })
}

pub fn rollback(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    remove_ini_and_backups: bool,
) -> Result<ActionResult, String> {
    rollback_with_hashes(game_dir, vodka_dir, remove_ini_and_backups, DEFAULT_HASHES)
}

fn rollback_with_hashes(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    remove_ini_and_backups: bool,
    hashes: ExpectedHashes<'_>,
) -> Result<ActionResult, String> {
    let mut log = Vec::new();
    let st = inspect_with_hashes(game_dir, vodka_dir, hashes)?;
    let loader_path = game_dir.join(LOADER);
    let original_path = game_dir.join(LOADER_ORIGINAL);

    match st.loader {
        LoaderState::TruekeysCurrent | LoaderState::TruekeysOutdated => {
            if !st.original_kept {
                return Err(format!(
                    "Откат остановлен: оригинальная {LOADER_ORIGINAL} не найдена или повреждена. TrueKeys DLL оставлена, чтобы игра не сломалась."
                ));
            }
            vodka::replace_file(&original_path, &loader_path)
                .map_err(|e| format!("Не удалось вернуть {LOADER_ORIGINAL} → {LOADER}: {e}"))?;
            log.push(format!("Возвращена оригинальная {LOADER}"));
        }
        LoaderState::Missing if st.original_kept => {
            fs::rename(&original_path, &loader_path)
                .map_err(|e| format!("Не удалось вернуть {LOADER_ORIGINAL} → {LOADER}: {e}"))?;
            log.push(format!("Восстановлена оригинальная {LOADER}"));
        }
        _ => {
            log.push(format!(
                "TrueKeys DLL не установлена — {LOADER} оставлена без изменений"
            ));
        }
    }

    vodka::restore_vodka_in(game_dir, vodka_dir, &mut log)?;

    // Remove TrueKeys files (icons, logs, dumps, temp files, old *_truekeys.exe, and optionally ini/backups).
    let entries = fs::read_dir(game_dir)
        .map_err(|e| format!("Не удалось прочитать папку {}: {e}", game_dir.display()))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = file_name(&path);
        let lower = name.to_ascii_lowercase();

        let is_old_patched_exe = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && path
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().ends_with("_truekeys"));

        if !is_truekeys_artifact(&name) && !is_old_patched_exe {
            continue;
        }

        let is_ini_or_backup = lower == INI || lower.starts_with("truekeys.ini.before-");
        if is_ini_or_backup && !remove_ini_and_backups {
            log.push(format!("Сохранён файл конфига: {name}"));
            continue;
        }

        fs::remove_file(&path)
            .map_err(|e| format!("Не удалось удалить {name} (игра закрыта?): {e}"))?;
        log.push(format!("Удалён файл: {name}"));
    }

    let status = inspect_with_hashes(game_dir, vodka_dir, hashes)?;
    Ok(ActionResult { status, log })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const FAKE_GAME_BYTES: &[u8] = b"FAKE_GTA_VI_EXE_FOR_UNIT_TESTS";
    const FAKE_ORIGINAL_DLL: &[u8] = b"MZ_FAKE_ORIGINAL_FIDELITYFX_13KB";

    fn test_hashes() -> (String, String) {
        (
            sha256_bytes(FAKE_GAME_BYTES),
            sha256_bytes(FAKE_ORIGINAL_DLL),
        )
    }

    fn setup_clean_game_dir() -> (TempDir, String, String) {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("game_scarlett_master.exe"), FAKE_GAME_BYTES).unwrap();
        fs::write(dir.path().join(LOADER), FAKE_ORIGINAL_DLL).unwrap();
        let (gh, lh) = test_hashes();
        (dir, gh, lh)
    }

    #[test]
    fn refuses_folder_without_supported_game() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("other.exe"), b"not gta").unwrap();
        fs::write(dir.path().join(LOADER), FAKE_ORIGINAL_DLL).unwrap();
        let (gh, lh) = test_hashes();
        let h = ExpectedHashes {
            game_sha256: &gh,
            original_loader_sha256: &lh,
        };

        let err = install_with_hashes(dir.path(), None, false, true, h).unwrap_err();
        assert!(err.contains("SHA-256"));
        assert_eq!(fs::read(dir.path().join(LOADER)).unwrap(), FAKE_ORIGINAL_DLL);
    }

    #[test]
    fn full_install_update_and_rollback_lifecycle() {
        let (dir, gh, lh) = setup_clean_game_dir();
        let vodka_dir = TempDir::new().unwrap();
        fs::write(
            vodka_dir.path().join(vodka::BINDINGS_FILE),
            "Enabled = 1\nPrompts = pc\n",
        )
        .unwrap();

        let h = ExpectedHashes {
            game_sha256: &gh,
            original_loader_sha256: &lh,
        };

        // 1. Clean inspection
        let st = inspect_with_hashes(dir.path(), Some(vodka_dir.path()), h).unwrap();
        assert!(st.game_supported);
        assert_eq!(st.loader, LoaderState::Original);
        assert!(!st.original_kept);
        assert!(st.can_install);

        // 2. First install
        let res =
            install_with_hashes(dir.path(), Some(vodka_dir.path()), false, true, h).unwrap();
        assert_eq!(res.status.loader, LoaderState::TruekeysCurrent);
        assert!(res.status.original_kept);
        assert!(res.status.icons_present);
        assert!(res.status.ini_present);
        assert!(res.status.vodka_ini_enabled);
        assert!(res.status.vodka_files.iter().all(|f| !f.needs_fix));
        assert_eq!(
            fs::read(dir.path().join(LOADER_ORIGINAL)).unwrap(),
            FAKE_ORIGINAL_DLL
        );
        assert_eq!(
            fs::read(dir.path().join(LOADER)).unwrap(),
            payload::STANDIN_DLL
        );

        // 3. User customizes truekeys.ini, then updates with overwrite_ini = true -> backup created
        fs::write(dir.path().join(INI), "[options]\nvodka = on\n# user custom\n").unwrap();
        let res2 =
            install_with_hashes(dir.path(), Some(vodka_dir.path()), true, true, h).unwrap();
        assert_eq!(res2.status.ini_backups, vec!["truekeys.ini.before-1"]);
        assert!(fs::read_to_string(dir.path().join("truekeys.ini.before-1"))
            .unwrap()
            .contains("# user custom"));
        assert_eq!(
            fs::read(dir.path().join(LOADER_ORIGINAL)).unwrap(),
            FAKE_ORIGINAL_DLL,
            "original DLL must never be overwritten on update"
        );

        // 4. Full rollback
        let rb = rollback_with_hashes(dir.path(), Some(vodka_dir.path()), true, h).unwrap();
        assert_eq!(rb.status.loader, LoaderState::Original);
        assert!(!rb.status.original_kept);
        assert!(!rb.status.icons_present);
        assert!(!rb.status.ini_present);
        assert!(rb.status.ini_backups.is_empty());
        assert_eq!(
            fs::read(dir.path().join(LOADER)).unwrap(),
            FAKE_ORIGINAL_DLL
        );
        assert!(!dir.path().join(LOADER_ORIGINAL).exists());
        assert_eq!(
            fs::read_to_string(vodka_dir.path().join(vodka::BINDINGS_FILE)).unwrap(),
            "Enabled = 1\nPrompts = pc\n"
        );
    }

    #[test]
    fn refuses_unknown_third_party_loader_dll() {
        let (dir, gh, lh) = setup_clean_game_dir();
        fs::write(dir.path().join(LOADER), b"SOME_OTHER_MOD_DLL").unwrap();
        let h = ExpectedHashes {
            game_sha256: &gh,
            original_loader_sha256: &lh,
        };

        let st = inspect_with_hashes(dir.path(), None, h).unwrap();
        assert_eq!(st.loader, LoaderState::Unknown);
        assert!(!st.can_install);
        assert!(install_with_hashes(dir.path(), None, false, true, h).is_err());
        assert_eq!(
            fs::read(dir.path().join(LOADER)).unwrap(),
            b"SOME_OTHER_MOD_DLL"
        );
    }

    #[test]
    fn rollback_refuses_when_original_dll_is_missing_or_fake() {
        let (dir, gh, lh) = setup_clean_game_dir();
        fs::write(dir.path().join(LOADER), payload::STANDIN_DLL).unwrap();
        // Fake original (e.g. someone copied mod DLL over _original.dll)
        fs::write(dir.path().join(LOADER_ORIGINAL), payload::STANDIN_DLL).unwrap();
        let h = ExpectedHashes {
            game_sha256: &gh,
            original_loader_sha256: &lh,
        };

        let err = rollback_with_hashes(dir.path(), None, true, h).unwrap_err();
        assert!(err.contains("Откат остановлен"));
        assert!(dir.path().join(LOADER).exists());
    }

    #[test]
    fn universal_port_install_creates_no_stray_bindings_ini() {
        let (dir, gh, lh) = setup_clean_game_dir();
        let h = ExpectedHashes {
            game_sha256: &gh,
            original_loader_sha256: &lh,
        };

        let res = install_with_hashes(dir.path(), None, false, true, h).unwrap();
        assert_eq!(res.status.loader, LoaderState::TruekeysCurrent);
        assert!(!res.status.vodka_ini_enabled);
        assert!(res.status.vodka_files.is_empty());
        assert!(!dir.path().join(vodka::BINDINGS_FILE).exists());
    }

    #[test]
    fn parses_truekeys_status_file() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join(STATUS_FILE),
            "version 0.6.2\nloads 4\nproblems 0\n",
        )
        .unwrap();
        let info = parse_runtime_status(dir.path()).unwrap();
        assert_eq!(info.version.as_deref(), Some("0.6.2"));
        assert_eq!(info.loads, Some(4));
        assert_eq!(info.problems, Some(0));
    }
}
