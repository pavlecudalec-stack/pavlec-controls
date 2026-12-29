//! Conflict detector for `truekeys.ini` encoding RAGE / TrueKeys invariants.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::truekeys_ini::TrueKeysState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictWarning {
    pub code: String,
    pub severity: ConflictSeverity,
    pub key: String,
    pub message: String,
}

fn keys_for_native_action(state: &TrueKeysState, action: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for entry in &state.native {
        if entry.actions.iter().any(|a| a.eq_ignore_ascii_case(action)) {
            if !keys.iter().any(|k: &String| k.eq_ignore_ascii_case(&entry.key)) {
                keys.push(entry.key.clone());
            }
        }
    }
    keys
}

fn section_key_contains_token(state: &TrueKeysState, section: &str, key: &str, token: &str) -> bool {
    let Some(sec) = state.sections.get(section) else {
        return false;
    };
    sec.iter().any(|(k, rhs)| {
        k.eq_ignore_ascii_case(key)
            && rhs
                .split_whitespace()
                .any(|part| part.eq_ignore_ascii_case(token) || part.to_ascii_lowercase().contains(&token.to_ascii_lowercase()))
    })
}

fn keys_in_sections_containing(state: &TrueKeysState, sections: &[&str], token: &str) -> Vec<String> {
    let mut out = Vec::new();
    for &sec_name in sections {
        if let Some(sec) = state.sections.get(sec_name) {
            for (k, rhs) in sec {
                if rhs
                    .split_whitespace()
                    .any(|part| part.eq_ignore_ascii_case(token) || part.to_ascii_lowercase().ends_with(&format!(":{}", token.to_ascii_lowercase())))
                {
                    if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(k)) {
                        out.push(k.clone());
                    }
                }
            }
        }
    }
    out
}

/// Analyzes parsed `TrueKeysState` for duplicate `[native]` actions and known RAGE/TrueKeys conflicts.
pub fn detect_conflicts(state: &TrueKeysState) -> Vec<ConflictWarning> {
    let mut warnings = Vec::new();

    // 1. Duplicate actions across different keys in [native]
    // (Allow intentional dual-key SPECIAL_ABILITY on CapsLock + F14).
    let mut action_to_keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in &state.native {
        for act in &entry.actions {
            let list = action_to_keys.entry(act.to_ascii_uppercase()).or_default();
            if !list.iter().any(|k| k.eq_ignore_ascii_case(&entry.key)) {
                list.push(entry.key.clone());
            }
        }
    }
    for (act, keys) in &action_to_keys {
        if keys.len() <= 1 {
            continue;
        }
        if act == "SPECIAL_ABILITY"
            && keys.len() == 2
            && keys.iter().any(|k| k.eq_ignore_ascii_case("F14"))
        {
            continue;
        }
        warnings.push(ConflictWarning {
            code: "NATIVE_DUPLICATE_ACTION".into(),
            severity: ConflictSeverity::Warning,
            key: keys.join(", "),
            message: format!(
                "Действие {act} назначено сразу на несколько клавиш в [native]: {}",
                keys.join(", ")
            ),
        });
    }

    // 2. Physical E in [native] must NEVER contain MELEE_GRAPPLE* or MELEE_FIRE*
    for entry in &state.native {
        if entry.key.eq_ignore_ascii_case("E") {
            let bad: Vec<&String> = entry
                .actions
                .iter()
                .filter(|a| {
                    let u = a.to_ascii_uppercase();
                    u.starts_with("MELEE_GRAPPLE") || u.starts_with("MELEE_FIRE")
                })
                .collect();
            if !bad.is_empty() {
                warnings.push(ConflictWarning {
                    code: "E_GRAPPLE_SHOP_CONFLICT".into(),
                    severity: ConflictSeverity::Error,
                    key: "E".into(),
                    message: "На клавише E в [native] висит MELEE_GRAPPLE/MELEE_FIRE — персонаж будет хватать NPC в магазинах вместо взаимодействия.".into(),
                });
                break;
            }
        }
    }

    // Collect keys firing melee bash (`key:F23`) in [foot] / [melee]
    let f23_keys = keys_in_sections_containing(state, &["foot", "melee"], "key:F23");
    let f23_set: BTreeSet<String> = f23_keys.iter().map(|k| k.to_ascii_uppercase()).collect();

    // 3. ENTER / VEH_EXIT must not share a key with F23 (melee bash)
    for enter_key in keys_for_native_action(state, "ENTER") {
        if f23_set.contains(&enter_key.to_ascii_uppercase()) {
            warnings.push(ConflictWarning {
                code: "ENTER_MELEE_CONFLICT".into(),
                severity: ConflictSeverity::Error,
                key: enter_key.clone(),
                message: format!(
                    "Клавиша {enter_key} одновременно отвечает за посадку в транспорт (ENTER) и удар (key:F23)."
                ),
            });
        }
    }

    // 4. DETONATE must not share a key with F23 (melee bash)
    for det_key in keys_for_native_action(state, "DETONATE") {
        if f23_set.contains(&det_key.to_ascii_uppercase()) {
            warnings.push(ConflictWarning {
                code: "DETONATE_MELEE_CONFLICT".into(),
                severity: ConflictSeverity::Error,
                key: det_key.clone(),
                message: format!(
                    "Клавиша {det_key} одновременно подрывает C4 (DETONATE) и наносит удар (key:F23)."
                ),
            });
        }
    }

    // 5. MELEE_GRAPPLE must not share a key with F23 in [foot] (causes grab-release loop)
    for grp_key in keys_for_native_action(state, "MELEE_GRAPPLE") {
        if section_key_contains_token(state, "foot", &grp_key, "key:F23") {
            warnings.push(ConflictWarning {
                code: "GRAPPLE_F23_LOOP".into(),
                severity: ConflictSeverity::Error,
                key: grp_key.clone(),
                message: format!(
                    "Клавиша {grp_key} совмещает захват (MELEE_GRAPPLE) и удар (key:F23) — возникает цикл «схватил–отпустил»."
                ),
            });
        }
    }

    // 6. QUICK_THROW_AIM must not collide with NPC talk keys in [aim] / [foot]
    let npc_talk_keys: BTreeSet<String> = keys_in_sections_containing(
        state,
        &["aim", "foot"],
        "INTERACT_POS",
    )
    .into_iter()
    .chain(keys_in_sections_containing(state, &["aim", "foot"], "INTERACT_NEG"))
    .chain(keys_in_sections_containing(state, &["aim", "foot"], "INTERACT_LOCKON_POS"))
    .chain(keys_in_sections_containing(state, &["aim", "foot"], "INTERACT_LOCKON_NEG"))
    .map(|k| k.to_ascii_uppercase())
    .collect();

    for throw_key in keys_for_native_action(state, "QUICK_THROW_AIM") {
        if npc_talk_keys.contains(&throw_key.to_ascii_uppercase()) {
            warnings.push(ConflictWarning {
                code: "THROW_NPC_TALK_CONFLICT".into(),
                severity: ConflictSeverity::Error,
                key: throw_key.clone(),
                message: format!(
                    "Клавиша {throw_key} совмещает бросок гранаты в прицеле (QUICK_THROW_AIM) и диалог с NPC."
                ),
            });
        }
    }

    // 7. Photo mode should not use VODKA overlay hotkeys (F7, F9, F10, F11)
    for photo_key in keys_for_native_action(state, "OPEN_PHOTO_MODE") {
        let u = photo_key.to_ascii_uppercase();
        if matches!(u.as_str(), "F7" | "F9" | "F10" | "F11") {
            warnings.push(ConflictWarning {
                code: "PHOTO_VODKA_HOTKEY".into(),
                severity: ConflictSeverity::Warning,
                key: photo_key.clone(),
                message: format!(
                    "Фоторежим на {photo_key} пересекается со служебной клавишей эмулятора VODKA (рекомендуется F6)."
                ),
            });
        }
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload;
    use crate::truekeys_ini::{parse_ini_text, update_bind_text};

    #[test]
    fn reference_preset_has_zero_conflicts() {
        let state = parse_ini_text(payload::DEFAULT_INI);
        let conflicts = detect_conflicts(&state);
        assert!(
            conflicts.is_empty(),
            "Reference preset should have 0 conflicts, found: {conflicts:#?}"
        );
    }

    #[test]
    fn detects_e_grapple_conflict() {
        let broken = update_bind_text(payload::DEFAULT_INI, "native", "R", "E", "MELEE_GRAPPLE").unwrap();
        let conflicts = detect_conflicts(&parse_ini_text(&broken));
        assert!(conflicts.iter().any(|c| c.code == "E_GRAPPLE_SHOP_CONFLICT"));
    }

    #[test]
    fn detects_detonate_on_melee_t() {
        let broken = update_bind_text(payload::DEFAULT_INI, "native", "G", "T", "DETONATE").unwrap();
        let conflicts = detect_conflicts(&parse_ini_text(&broken));
        assert!(conflicts.iter().any(|c| c.code == "DETONATE_MELEE_CONFLICT"));
    }

    #[test]
    fn detects_throw_on_npc_talk_y() {
        let broken = update_bind_text(payload::DEFAULT_INI, "native", "G", "Y", "QUICK_THROW_AIM").unwrap();
        let conflicts = detect_conflicts(&parse_ini_text(&broken));
        assert!(conflicts.iter().any(|c| c.code == "THROW_NPC_TALK_CONFLICT"));
    }

    #[test]
    fn detects_photo_mode_on_vodka_f9() {
        let broken = update_bind_text(payload::DEFAULT_INI, "native", "F6", "F9", "OPEN_PHOTO_MODE").unwrap();
        let conflicts = detect_conflicts(&parse_ini_text(&broken));
        assert!(conflicts.iter().any(|c| c.code == "PHOTO_VODKA_HOTKEY"));
    }
}
