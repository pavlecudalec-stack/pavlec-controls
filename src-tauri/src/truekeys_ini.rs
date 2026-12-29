//! Lossless parser and atomic editor for `truekeys.ini`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::conflicts::{self, ConflictWarning};
use crate::install::{INI, LIBRARY, LOADER, STATUS_FILE, next_backup_path};
use crate::vodka;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrueKeysStatus {
    pub version: Option<String>,
    pub loads: Option<u32>,
    pub problems: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeBindEntry {
    pub key: String,
    pub actions: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrueKeysState {
    pub game_dir: String,
    pub ini_path: String,
    pub installed: bool,
    pub dll_present: bool,
    pub icons_present: bool,
    pub ini_present: bool,
    pub backup_present: bool,
    pub status: Option<TrueKeysStatus>,
    /// Key -> raw RHS value for non-`[native]` sections (`foot`, `aim`, `vehicle`, `menu`, `map`, ...).
    pub sections: BTreeMap<String, BTreeMap<String, String>>,
    /// Every line inside `[native]` preserved in file order so multiple lines per key never clobber.
    pub native: Vec<NativeBindEntry>,
    /// Key -> raw value inside `[options]`.
    pub options: BTreeMap<String, String>,
    /// Key -> raw value inside `[mouse]`.
    pub mouse: BTreeMap<String, String>,
    /// Detected binding conflicts in the current `truekeys.ini`.
    pub conflicts: Vec<ConflictWarning>,
    pub error: Option<String>,
}

const SESSION_BACKUP_NAME: &str = "truekeys.ini.pavlec-backup";

fn parse_status(path: &Path) -> Option<TrueKeysStatus> {
    let text = fs::read_to_string(path).ok()?;
    let mut status = TrueKeysStatus::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(k), Some(v)) = (parts.next(), parts.next()) else {
            continue;
        };
        match k {
            "version" => status.version = Some(v.to_owned()),
            "loads" => status.loads = v.parse().ok(),
            "problems" => status.problems = v.parse().ok(),
            _ => {}
        }
    }
    Some(status)
}

fn strip_inline_comment(line: &str) -> &str {
    match line.find('#') {
        Some(idx) => line[..idx].trim_end(),
        None => line,
    }
}

fn section_header_name(trimmed: &str) -> Option<String> {
    if !trimmed.starts_with('[') {
        return None;
    }
    let end = trimmed.find(']')?;
    let inner = trimmed[1..end].trim();
    let name = inner.split(':').next()?.trim().to_ascii_lowercase();
    if name.is_empty() { None } else { Some(name) }
}

pub fn parse_ini_into(text: &str, state: &mut TrueKeysState) {
    let mut current = String::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some(name) = section_header_name(trimmed) {
            current = name;
            continue;
        }
        let code = strip_inline_comment(trimmed);
        let Some((lhs, rhs)) = code.split_once('=') else {
            continue;
        };
        let key = lhs.trim();
        let val = rhs.trim();
        if key.is_empty() {
            continue;
        }
        match current.as_str() {
            "options" => {
                state.options.insert(key.to_owned(), val.to_owned());
            }
            "mouse" => {
                state.mouse.insert(key.to_owned(), val.to_owned());
            }
            "native" => {
                let actions: Vec<String> = val.split_whitespace().map(str::to_owned).collect();
                if !actions.is_empty() {
                    state.native.push(NativeBindEntry {
                        key: key.to_owned(),
                        actions,
                    });
                }
            }
            "groups" | "" => {}
            sec => {
                state
                    .sections
                    .entry(sec.to_owned())
                    .or_default()
                    .insert(key.to_owned(), val.to_owned());
            }
        }
    }
}

/// Helper to parse raw `truekeys.ini` text into a `TrueKeysState` (useful for conflict checks & tests).
pub fn parse_ini_text(text: &str) -> TrueKeysState {
    let mut state = TrueKeysState {
        game_dir: String::new(),
        ini_path: String::new(),
        installed: false,
        dll_present: false,
        icons_present: false,
        ini_present: true,
        backup_present: false,
        status: None,
        sections: BTreeMap::new(),
        native: Vec::new(),
        options: BTreeMap::new(),
        mouse: BTreeMap::new(),
        conflicts: Vec::new(),
        error: None,
    };
    parse_ini_into(text, &mut state);
    state.conflicts = conflicts::detect_conflicts(&state);
    state
}

fn has_any_backup(game_dir: &Path) -> bool {
    if game_dir.join(SESSION_BACKUP_NAME).is_file() {
        return true;
    }
    fs::read_dir(game_dir).ok().is_some_and(|entries| {
        entries.filter_map(|e| e.ok()).any(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("truekeys.ini.before-")
        })
    })
}

pub fn load_state(game_dir: &Path) -> TrueKeysState {
    let ini_path = game_dir.join(INI);
    let dll_present = game_dir.join(LOADER).is_file();
    let icons_present = game_dir.join(LIBRARY).is_file();
    let ini_present = ini_path.is_file();
    let backup_present = has_any_backup(game_dir);
    let status = parse_status(&game_dir.join(STATUS_FILE));
    let mut state = TrueKeysState {
        game_dir: game_dir.to_string_lossy().into_owned(),
        ini_path: ini_path.to_string_lossy().into_owned(),
        installed: dll_present && icons_present && ini_present,
        dll_present,
        icons_present,
        ini_present,
        backup_present,
        status,
        sections: BTreeMap::new(),
        native: Vec::new(),
        options: BTreeMap::new(),
        mouse: BTreeMap::new(),
        conflicts: Vec::new(),
        error: None,
    };
    if ini_present {
        match fs::read_to_string(&ini_path) {
            Ok(text) => {
                parse_ini_into(&text, &mut state);
                state.conflicts = conflicts::detect_conflicts(&state);
            }
            Err(err) => state.error = Some(format!("Не удалось прочитать truekeys.ini: {err}")),
        }
    }
    state
}

fn detect_eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

pub fn ensure_session_backup(game_dir: &Path, ini_path: &Path) -> Result<()> {
    let backup = game_dir.join(SESSION_BACKUP_NAME);
    if !backup.exists() {
        fs::copy(ini_path, &backup)
            .with_context(|| format!("Создание бэкапа {}", backup.display()))?;
    }
    Ok(())
}

pub fn create_numbered_backup(ini_path: &Path) -> Result<std::path::PathBuf> {
    let backup = next_backup_path(ini_path);
    fs::copy(ini_path, &backup)
        .with_context(|| format!("Создание бэкапа {}", backup.display()))?;
    Ok(backup)
}

fn is_valid_key_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 32
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_valid_section(section: &str) -> bool {
    !section.is_empty()
        && section
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn split_code_and_comment(line: &str) -> (&str, &str) {
    match line.find('#') {
        Some(idx) => {
            let before = &line[..idx];
            let trimmed = before.trim_end();
            (&line[..trimmed.len()], &line[trimmed.len()..])
        }
        None => (line, ""),
    }
}

pub fn update_bind_text(
    text: &str,
    section: &str,
    old_key: &str,
    new_key: &str,
    action_rhs: &str,
) -> Result<String> {
    let target_section = section.trim().to_ascii_lowercase();
    ensure!(is_valid_section(&target_section), "Некорректная секция: {section}");
    ensure!(is_valid_key_token(new_key), "Некорректная клавиша: {new_key}");
    if !old_key.is_empty() {
        ensure!(is_valid_key_token(old_key), "Некорректная старая клавиша: {old_key}");
    }
    ensure!(
        !action_rhs.contains('\n') && !action_rhs.contains('\r'),
        "Значение действия не может содержать перенос строки"
    );

    let eol = detect_eol(text);
    let ends_with_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();

    let mut current = String::new();
    let mut section_end: Option<usize> = None;
    let mut found_section = false;
    let mut updated = false;

    let requested_actions: Vec<&str> = action_rhs.split_whitespace().collect();

    for idx in 0..lines.len() {
        let trimmed = lines[idx].trim();
        if let Some(name) = section_header_name(trimmed) {
            if current == target_section {
                section_end = Some(idx);
            }
            current = name;
            if current == target_section {
                found_section = true;
            }
            continue;
        }
        if current != target_section {
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let (code, comment) = split_code_and_comment(&lines[idx]);
        let Some((lhs, rhs)) = code.split_once('=') else {
            continue;
        };
        let key = lhs.trim();
        let val = rhs.trim();

        if target_section == "native" && !requested_actions.is_empty() {
            let tokens: Vec<&str> = val.split_whitespace().collect();
            let has_match = requested_actions.iter().any(|a| tokens.contains(a));
            if has_match && (old_key.is_empty() || key.eq_ignore_ascii_case(old_key)) {
                let remaining: Vec<&str> = tokens
                    .into_iter()
                    .filter(|t| !requested_actions.contains(t))
                    .collect();
                let moved: Vec<&str> = val
                    .split_whitespace()
                    .filter(|t| requested_actions.contains(t))
                    .collect();
                if remaining.is_empty() {
                    let moved_str = moved.join(" ");
                    lines[idx] = format!("{new_key} = {moved_str}{comment}");
                } else {
                    let next_line = format!("{new_key} = {}", moved.join(" "));
                    lines[idx] = format!("{key} = {}{comment}", remaining.join(" "));
                    lines.insert(idx + 1, next_line);
                }
                updated = true;
                break;
            }
        } else if !old_key.is_empty() && key.eq_ignore_ascii_case(old_key) {
            let rhs_out = if action_rhs.trim().is_empty() {
                val.to_owned()
            } else {
                action_rhs.trim().to_owned()
            };
            lines[idx] = format!("{new_key} = {rhs_out}{comment}");
            updated = true;
            break;
        }
    }

    ensure!(
        found_section,
        "Секция [{target_section}] не найдена в truekeys.ini"
    );

    if !updated {
        let insert_at = section_end.unwrap_or(lines.len());
        let new_line = format!("{new_key} = {}", action_rhs.trim());
        let mut pos = insert_at;
        while pos > 0 && lines[pos - 1].trim().is_empty() {
            pos -= 1;
        }
        lines.insert(pos, new_line);
    }

    let mut out = lines.join(eol);
    if ends_with_newline {
        out.push_str(eol);
    }
    Ok(out)
}

pub fn update_option_text(text: &str, section: &str, key: &str, value: &str) -> Result<String> {
    let target_section = section.trim().to_ascii_lowercase();
    ensure!(
        target_section == "options" || target_section == "mouse",
        "Поддерживаются только секции [options] и [mouse]"
    );
    ensure!(is_valid_key_token(key), "Некорректное имя опции: {key}");
    ensure!(
        !value.contains('\n') && !value.contains('\r'),
        "Значение опции не может содержать перенос строки"
    );

    let eol = detect_eol(text);
    let ends_with_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();

    let mut current = String::new();
    let mut section_end: Option<usize> = None;
    let mut found_section = false;
    let mut updated = false;

    for idx in 0..lines.len() {
        let trimmed = lines[idx].trim();
        if let Some(name) = section_header_name(trimmed) {
            if current == target_section {
                section_end = Some(idx);
            }
            current = name;
            if current == target_section {
                found_section = true;
            }
            continue;
        }
        if current != target_section {
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let (code, comment) = split_code_and_comment(&lines[idx]);
        let Some((lhs, _)) = code.split_once('=') else {
            continue;
        };
        if lhs.trim().eq_ignore_ascii_case(key) {
            lines[idx] = format!("{} = {}{comment}", lhs.trim(), value.trim());
            updated = true;
            break;
        }
    }

    ensure!(
        found_section,
        "Секция [{target_section}] не найдена в truekeys.ini"
    );

    if !updated {
        let insert_at = section_end.unwrap_or(lines.len());
        let mut pos = insert_at;
        while pos > 0 && lines[pos - 1].trim().is_empty() {
            pos -= 1;
        }
        lines.insert(pos, format!("{key} = {}", value.trim()));
    }

    let mut out = lines.join(eol);
    if ends_with_newline {
        out.push_str(eol);
    }
    Ok(out)
}

pub fn save_bind(
    game_dir: &Path,
    section: &str,
    old_key: &str,
    new_key: &str,
    action_rhs: &str,
) -> Result<TrueKeysState, String> {
    let ini_path = game_dir.join(INI);
    if !ini_path.is_file() {
        return Err(format!("truekeys.ini не найден: {}", ini_path.display()));
    }
    ensure_session_backup(game_dir, &ini_path).map_err(|e| e.to_string())?;
    let current = fs::read_to_string(&ini_path)
        .map_err(|e| format!("Ошибка чтения {}: {e}", ini_path.display()))?;
    let next =
        update_bind_text(&current, section, old_key, new_key, action_rhs).map_err(|e| e.to_string())?;
    vodka::write_atomic(&ini_path, next.as_bytes())
        .map_err(|e| format!("Ошибка записи {}: {e}", ini_path.display()))?;
    Ok(load_state(game_dir))
}

pub fn save_option(
    game_dir: &Path,
    section: &str,
    key: &str,
    value: &str,
) -> Result<TrueKeysState, String> {
    let ini_path = game_dir.join(INI);
    if !ini_path.is_file() {
        return Err(format!("truekeys.ini не найден: {}", ini_path.display()));
    }
    ensure_session_backup(game_dir, &ini_path).map_err(|e| e.to_string())?;
    let current = fs::read_to_string(&ini_path)
        .map_err(|e| format!("Ошибка чтения {}: {e}", ini_path.display()))?;
    let next = update_option_text(&current, section, key, value).map_err(|e| e.to_string())?;
    vodka::write_atomic(&ini_path, next.as_bytes())
        .map_err(|e| format!("Ошибка записи {}: {e}", ini_path.display()))?;
    Ok(load_state(game_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# Header comment
[options]
aim_key = Mouse2
pressure_key = Mouse5

[native]
Space = JUMP
Q = COVER   # take cover
Mouse1 = ATTACK DRAW_WEAPON
R = RELOAD MELEE_FIRE

[mouse]
sensitivity = 1.0
aim_sensitivity = 0.7
fly_mouse = true

[foot]
W = @LS_UP
X = tap:key:Tab   # holster
";

    #[test]
    fn splits_native_action_without_clobbering_sibling_and_keeps_comment() {
        let out = update_bind_text(SAMPLE, "native", "R", "V", "RELOAD").unwrap();
        assert!(out.contains("R = MELEE_FIRE\nV = RELOAD"));
        assert!(out.contains("Q = COVER   # take cover"));
    }

    #[test]
    fn updates_option_and_creates_backup_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join(INI);
        fs::write(&ini, SAMPLE).unwrap();
        fs::write(dir.path().join(LOADER), b"x").unwrap();
        fs::write(dir.path().join(LIBRARY), b"x").unwrap();

        let st = save_option(dir.path(), "mouse", "sensitivity", "1.35").unwrap();
        assert!(st.backup_present);
        assert_eq!(st.mouse.get("sensitivity").map(String::as_str), Some("1.35"));
        assert!(dir.path().join(SESSION_BACKUP_NAME).is_file());
    }
}
