//! VODKA `bindings.ini` discovery and lossless patching/restoration.
//!
//! Ensures VODKA's built-in keyboard/mouse emulation is disabled (`Enabled = 0`)
//! and controller prompt icons are set to Xbox (`Prompts = xbox`) so TrueKeys
//! can own native input and prompt rendering without conflicts.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub const BINDINGS_FILE: &str = "bindings.ini";
const TRUEKEYS_NOTE: &str = "# truekeys; before: ";
const PAVLEC_NOTE: &str = "# pavlec-controls; before: ";
const UNSET: &str = "not set";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VodkaFileStatus {
    pub path: String,
    pub exists: bool,
    pub enabled_off: bool,
    pub prompts_xbox: bool,
    pub needs_fix: bool,
}

fn parse_flag(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn split_bom_eol(text: &str) -> (&str, &str, &str) {
    let bom = if text.starts_with('\u{FEFF}') {
        "\u{FEFF}"
    } else {
        ""
    };
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    (bom, eol, &text[bom.len()..])
}

/// Returns the index and value of the last occurrence of `key = value` (VODKA uses last-wins).
fn last_kv_line(lines: &[&str], key: &str) -> Option<(usize, String)> {
    lines.iter().enumerate().rev().find_map(|(i, line)| {
        let code = line.split('#').next().unwrap_or("").trim();
        let (k, v) = code.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case(key)
            .then(|| (i, v.trim().to_string()))
    })
}

pub fn is_enabled_off(text: &str) -> bool {
    let lines: Vec<&str> = text.trim_start_matches('\u{FEFF}').lines().collect();
    last_kv_line(&lines, "Enabled").is_some_and(|(_, v)| parse_flag(&v) == Some(false))
}

pub fn is_prompts_xbox(text: &str) -> bool {
    let lines: Vec<&str> = text.trim_start_matches('\u{FEFF}').lines().collect();
    last_kv_line(&lines, "Prompts").is_some_and(|(_, v)| v.eq_ignore_ascii_case("xbox"))
}

/// Patches `bindings.ini` text so `Enabled = 0` and `Prompts = xbox`.
/// Returns `None` if both settings are already in the desired state.
pub fn switch_off(text: &str) -> Option<String> {
    let need_enabled = !is_enabled_off(text);
    let need_prompts = !is_prompts_xbox(text);
    if !need_enabled && !need_prompts {
        return None;
    }

    let (bom, eol, body) = split_bom_eol(text);
    let mut lines: Vec<String> = body.lines().map(String::from).collect();

    if need_enabled {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        match last_kv_line(&refs, "Enabled") {
            Some((i, _)) => {
                lines[i] = format!("Enabled = 0  {TRUEKEYS_NOTE}{}", lines[i].trim_end());
            }
            None => {
                lines.insert(0, format!("Enabled = 0  {TRUEKEYS_NOTE}{UNSET}"));
            }
        }
    }

    if need_prompts {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        match last_kv_line(&refs, "Prompts") {
            Some((i, _)) => {
                lines[i] = format!("Prompts = xbox  {PAVLEC_NOTE}{}", lines[i].trim_end());
            }
            None => {
                let insert_at = if lines
                    .first()
                    .is_some_and(|l| l.starts_with("Enabled = 0"))
                {
                    1
                } else {
                    0
                };
                lines.insert(insert_at, format!("Prompts = xbox  {PAVLEC_NOTE}{UNSET}"));
            }
        }
    }

    Some(
        lines
            .into_iter()
            .fold(bom.to_string(), |acc, l| acc + &l + eol),
    )
}

/// Restores lines patched by `switch_off` (both `# truekeys; before:` and `# pavlec-controls; before:`).
/// Returns `None` if the text contains none of our markers.
pub fn switch_back(text: &str) -> Option<String> {
    if !text.contains(TRUEKEYS_NOTE) && !text.contains(PAVLEC_NOTE) {
        return None;
    }

    let (bom, eol, body) = split_bom_eol(text);
    let mut out = bom.to_string();
    for line in body.lines() {
        let restored = line
            .split_once(TRUEKEYS_NOTE)
            .or_else(|| line.split_once(PAVLEC_NOTE));
        match restored {
            Some((_, before)) if before.trim() == UNSET => {}
            Some((_, before)) => {
                out.push_str(before);
                out.push_str(eol);
            }
            None => {
                out.push_str(line);
                out.push_str(eol);
            }
        }
    }
    Some(out)
}

/// Whether `truekeys.ini` has `vodka = on` under `[options]`.
pub fn ini_vodka_on(ini: &str) -> bool {
    let mut in_options = false;
    for line in ini.lines() {
        let code = line.split('#').next().unwrap_or("").trim();
        if code.starts_with('[') {
            in_options = code
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("options");
        } else if in_options {
            if let Some((k, v)) = code.split_once('=') {
                if k.trim().eq_ignore_ascii_case("vodka") {
                    return v.trim().eq_ignore_ascii_case("on");
                }
            }
        }
    }
    false
}

/// Returns `truekeys.ini` with `vodka = on` or `vodka = off` under `[options]`.
pub fn set_ini_vodka(ini: &str, on: bool) -> String {
    let want = format!("vodka = {}", if on { "on" } else { "off" });
    let (bom, eol, body) = split_bom_eol(ini);
    let mut lines: Vec<String> = body.lines().map(String::from).collect();
    let mut in_options = false;
    let mut header = None;
    let mut at = None;

    for (i, line) in lines.iter().enumerate() {
        let code = line.split('#').next().unwrap_or("").trim();
        if code.starts_with('[') {
            in_options = code
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("options");
            if in_options && header.is_none() {
                header = Some(i);
            }
        } else if in_options
            && code
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("vodka"))
        {
            at = Some(i);
        }
    }

    match (at, header) {
        (Some(i), _) => lines[i] = want,
        (None, Some(h)) => lines.insert(h + 1, want),
        (None, None) => {
            lines.insert(0, want);
            lines.insert(0, "[options]".into());
        }
    }

    lines
        .into_iter()
        .fold(bom.to_string(), |acc, l| acc + &l + eol)
}

/// Collects candidate `bindings.ini` paths:
/// - `game_dir/bindings.ini` (included if it exists or `include_missing_game_file` is true)
/// - `vodka_dir/bindings.ini` (if `vodka_dir` is explicitly provided)
/// - `game_dir.parent()/bindings.ini` (only if it already exists on disk)
pub fn candidate_paths(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    include_missing_game_file: bool,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push_unique = |p: PathBuf| {
        let norm = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        let already = out
            .iter()
            .any(|existing| fs::canonicalize(existing).unwrap_or_else(|_| existing.clone()) == norm);
        if !already {
            out.push(p);
        }
    };

    let game_file = game_dir.join(BINDINGS_FILE);
    if include_missing_game_file || game_file.is_file() {
        push_unique(game_file);
    }

    if let Some(vdir) = vodka_dir {
        if !vdir.as_os_str().is_empty() {
            push_unique(vdir.join(BINDINGS_FILE));
        }
    }

    if let Some(parent) = game_dir.parent() {
        let parent_file = parent.join(BINDINGS_FILE);
        if parent_file.is_file() {
            push_unique(parent_file);
        }
    }

    out
}

pub fn inspect_vodka(game_dir: &Path, vodka_dir: Option<&Path>) -> Vec<VodkaFileStatus> {
    candidate_paths(game_dir, vodka_dir, false)
        .into_iter()
        .map(|path| {
            let exists = path.is_file();
            let text = if exists {
                fs::read_to_string(&path).unwrap_or_default()
            } else {
                String::new()
            };
            let enabled_off = exists && is_enabled_off(&text);
            let prompts_xbox = exists && is_prompts_xbox(&text);
            let needs_fix = !enabled_off || !prompts_xbox;
            VodkaFileStatus {
                path: path.display().to_string(),
                exists,
                enabled_off,
                prompts_xbox,
                needs_fix,
            }
        })
        .collect()
}

fn read_or_empty(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("Ошибка чтения {}: {e}", path.display())),
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("truekeys-tmp");
    fs::write(&tmp, bytes)?;
    replace_file(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Replaces `dest` with `src` safely on both Windows and Unix.
pub(crate) fn replace_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    if !dest.exists() {
        return fs::rename(src, dest);
    }
    let prev = dest.with_extension("truekeys-prev");
    if prev.exists() {
        let _ = fs::remove_file(&prev);
    }
    fs::rename(dest, &prev)?;
    match fs::rename(src, dest) {
        Ok(()) => {
            let _ = fs::remove_file(&prev);
            Ok(())
        }
        Err(e) => {
            let _ = fs::rename(&prev, dest);
            Err(e)
        }
    }
}

/// Applies `Enabled = 0` and `Prompts = xbox` to relevant `bindings.ini` files.
/// When `create_if_missing` is false (universal auto mode), only existing `bindings.ini`
/// files (or an explicitly selected `vodka_dir`) are modified so non-VODKA ports stay clean.
pub fn fix_vodka_in(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    create_if_missing: bool,
    log: &mut Vec<String>,
) -> Result<Vec<PathBuf>, String> {
    let paths = candidate_paths(game_dir, vodka_dir, create_if_missing);
    if paths.is_empty() {
        log.push(
            "Хост: bindings.ini не найден — универсальный режим для любого ПК-порта (лишние файлы не созданы)."
                .into(),
        );
        return Ok(Vec::new());
    }
    let mut updated = Vec::new();
    for path in paths {
        let old = read_or_empty(&path)?;
        match switch_off(&old) {
            None => {
                log.push(format!(
                    "Хост (VODKA/larp): {} уже настроен (Enabled = 0, Prompts = xbox)",
                    path.display()
                ));
            }
            Some(new_text) => {
                write_atomic(&path, new_text.as_bytes()).map_err(|e| {
                    format!(
                        "Не удалось записать {}: {e} (пропишите Enabled = 0 и Prompts = xbox вручную)",
                        path.display()
                    )
                })?;
                log.push(format!(
                    "Хост (VODKA/larp): обновлён {} (Enabled = 0, Prompts = xbox)",
                    path.display()
                ));
                updated.push(path);
            }
        }
    }
    Ok(updated)
}

/// Restores all `bindings.ini` files modified by PAVLEC Controls / TrueKeys.
pub fn restore_vodka_in(
    game_dir: &Path,
    vodka_dir: Option<&Path>,
    log: &mut Vec<String>,
) -> Result<(), String> {
    for path in candidate_paths(game_dir, vodka_dir, false) {
        if !path.is_file() {
            continue;
        }
        let old = read_or_empty(&path)?;
        let Some(restored) = switch_back(&old) else {
            continue;
        };
        if restored.trim_start_matches('\u{FEFF}').trim().is_empty() {
            fs::remove_file(&path)
                .map_err(|e| format!("Не удалось удалить {}: {e}", path.display()))?;
            log.push(format!(
                "Хост: удалён созданный {} (исходного файла не было)",
                path.display()
            ));
        } else {
            write_atomic(&path, restored.as_bytes())
                .map_err(|e| format!("Не удалось восстановить {}: {e}", path.display()))?;
            log.push(format!(
                "Хост: восстановлены исходные строки в {}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn roundtrip(original: &str) -> String {
        let patched = switch_off(original).expect("expected patch");
        assert!(is_enabled_off(&patched), "Enabled not off:\n{patched}");
        assert!(is_prompts_xbox(&patched), "Prompts not xbox:\n{patched}");
        assert_eq!(switch_off(&patched), None, "second pass should be no-op");
        assert_eq!(
            switch_back(&patched).as_deref(),
            Some(original),
            "roundtrip mismatch"
        );
        patched
    }

    #[test]
    fn patch_and_restore_existing_values() {
        let input = "Sensitivity = 0.135\nEnabled = 1 # user comment\nPrompts = pc\n";
        let patched = roundtrip(input);
        assert!(patched.contains("Enabled = 0  # truekeys; before: Enabled = 1 # user comment"));
        assert!(patched.contains("Prompts = xbox  # pavlec-controls; before: Prompts = pc"));
        assert!(patched.contains("Sensitivity = 0.135"));
    }

    #[test]
    fn patch_and_restore_missing_keys_and_empty() {
        let patched = roundtrip("MoveUp = W\n");
        assert!(patched.starts_with("Enabled = 0  # truekeys; before: not set\nPrompts = xbox  # pavlec-controls; before: not set\n"));
        roundtrip("");
    }

    #[test]
    fn preserves_bom_and_crlf() {
        let input = "\u{FEFF}Enabled = on\r\nPrompts = keyboard\r\nA = Space\r\n";
        let patched = roundtrip(input);
        assert!(patched.starts_with('\u{FEFF}'));
        assert!(patched.contains("\r\n"));
    }

    #[test]
    fn already_configured_is_noop() {
        let input = "Enabled = 1\nenabled = no\nPrompts = XBOX\n";
        assert_eq!(switch_off(input), None);
        assert!(is_enabled_off(input));
        assert!(is_prompts_xbox(input));
    }

    #[test]
    fn partial_fix_only_touches_missing_setting() {
        let input = "Enabled = 0\nPrompts = pc\n";
        let patched = switch_off(input).expect("should fix prompts");
        assert!(patched.starts_with("Enabled = 0\n"));
        assert!(patched.contains("Prompts = xbox  # pavlec-controls; before: Prompts = pc\n"));
        assert_eq!(switch_back(&patched).as_deref(), Some(input));
    }

    #[test]
    fn truekeys_ini_vodka_option() {
        let ini = "[options]\naim_key = Mouse2\nvodka = off\n\n[foot]\nvodka = on\n";
        assert!(!ini_vodka_on(ini));
        let on = set_ini_vodka(ini, true);
        assert!(ini_vodka_on(&on));
        assert_eq!(set_ini_vodka(&on, false), ini);

        let inserted = set_ini_vodka("[options]\ntap_ms = 120\n", true);
        assert_eq!(inserted, "[options]\nvodka = on\ntap_ms = 120\n");

        let created = set_ini_vodka("[foot]\nW = MOVE_UD*-1\n", true);
        assert!(ini_vodka_on(&created));
    }

    #[test]
    fn fixes_and_restores_game_and_vodka_dirs() {
        let root = TempDir::new().unwrap();
        let game_dir = root.path().join("Game");
        let vodka_dir = root.path().join("VODKA");
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(&vodka_dir).unwrap();

        let vodka_bindings = vodka_dir.join(BINDINGS_FILE);
        fs::write(&vodka_bindings, "Enabled = 1\r\nPrompts = kbm\r\nMoveUp = W\r\n").unwrap();

        let mut log = Vec::new();
        let updated = fix_vodka_in(&game_dir, Some(&vodka_dir), true, &mut log).unwrap();
        assert_eq!(updated.len(), 2);

        let status = inspect_vodka(&game_dir, Some(&vodka_dir));
        assert_eq!(status.len(), 2);
        assert!(status.iter().all(|s| !s.needs_fix && s.enabled_off && s.prompts_xbox));

        restore_vodka_in(&game_dir, Some(&vodka_dir), &mut log).unwrap();
        assert!(!game_dir.join(BINDINGS_FILE).exists());
        assert_eq!(
            fs::read_to_string(&vodka_bindings).unwrap(),
            "Enabled = 1\r\nPrompts = kbm\r\nMoveUp = W\r\n"
        );
    }

    #[test]
    fn universal_mode_skips_missing_bindings_ini() {
        let root = TempDir::new().unwrap();
        let game_dir = root.path().join("Game");
        fs::create_dir_all(&game_dir).unwrap();

        let mut log = Vec::new();
        let updated = fix_vodka_in(&game_dir, None, false, &mut log).unwrap();
        assert!(updated.is_empty());
        assert!(!game_dir.join(BINDINGS_FILE).exists());
        assert!(inspect_vodka(&game_dir, None).is_empty());
    }

    #[test]
    fn detects_parent_dir_bindings_if_present() {
        let root = TempDir::new().unwrap();
        let game_dir = root.path().join("Game");
        fs::create_dir_all(&game_dir).unwrap();
        let parent_bindings = root.path().join(BINDINGS_FILE);
        fs::write(&parent_bindings, "Enabled = 1\n").unwrap();

        let mut log = Vec::new();
        fix_vodka_in(&game_dir, None, false, &mut log).unwrap();
        let patched_parent = fs::read_to_string(&parent_bindings).unwrap();
        assert!(is_enabled_off(&patched_parent));
        assert!(is_prompts_xbox(&patched_parent));

        restore_vodka_in(&game_dir, None, &mut log).unwrap();
        assert_eq!(fs::read_to_string(&parent_bindings).unwrap(), "Enabled = 1\n");
    }
}
