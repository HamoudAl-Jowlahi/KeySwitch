use crate::ai_engine::{self, ActiveScript};
use crate::models::{PersistedConfig, SmartMemoryEntry, SmartMemoryItemPayload};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryProtection {
    /// Word has no learned resistance yet
    None,
    /// User cancelled once (`confidence` 40..89): raise threshold so borderline suggestions back off
    SoftBoost(u8),
    /// User pinned via `Shift` OR cancelled 2+ times: permanently learned, never suggest/correct again!
    Locked,
}

fn script_code(script: ActiveScript) -> &'static str {
    match script {
        ActiveScript::Arabic => "ar",
        ActiveScript::English => "en",
    }
}

pub fn normalize_word_for_script(script: ActiveScript, raw: &str) -> String {
    let trimmed = raw.trim();
    match script {
        ActiveScript::Arabic => ai_engine::normalize_ar(trimmed),
        ActiveScript::English => trimmed.to_ascii_lowercase(),
    }
}

pub fn make_memory_key(script: ActiveScript, raw: &str) -> Option<String> {
    let norm = normalize_word_for_script(script, raw);
    if norm.chars().count() < 2 {
        return None;
    }
    Some(format!("{}:{}", script_code(script), norm))
}

/// Checks how strongly Smart Memory protects `raw_word` when typed in `script`.
pub fn check_protection(
    cfg: &PersistedConfig,
    script: ActiveScript,
    raw_word: &str,
) -> MemoryProtection {
    let Some(key) = make_memory_key(script, raw_word) else {
        return MemoryProtection::None;
    };
    let Some(entry) = cfg.smart_memory.get(&key) else {
        return MemoryProtection::None;
    };
    if entry.locked || entry.dismiss_count >= 2 || entry.confidence >= 90 {
        MemoryProtection::Locked
    } else if entry.confidence >= 40 {
        MemoryProtection::SoftBoost(entry.confidence)
    } else {
        MemoryProtection::None
    }
}

/// Checks if `raw_prefix` (typed mid-word before Space) is either protected itself OR is the prefix
/// of a learned word in `SmartMemory`, preventing premature mid-word flashes while typing a learned word!
pub fn is_prefix_protected(
    cfg: &PersistedConfig,
    script: ActiveScript,
    raw_prefix: &str,
) -> bool {
    let Some(prefix_key) = make_memory_key(script, raw_prefix) else {
        return false;
    };
    if let Some(exact) = cfg.smart_memory.get(&prefix_key) {
        if exact.locked || exact.dismiss_count >= 2 || exact.confidence >= 50 {
            return true;
        }
    }
    cfg.smart_memory.iter().any(|(k, entry)| {
        (entry.locked || entry.dismiss_count >= 2 || entry.confidence >= 55)
            && k.starts_with(&prefix_key)
    })
}

/// Manual instant save via `Shift` tap: immediately locks the word(s) at 100% confidence forever.
/// Returns the primary display word saved.
pub fn record_shift_pin(
    cfg: &mut PersistedConfig,
    script: ActiveScript,
    words: &[String],
) -> Option<String> {
    let mut primary_saved: Option<String> = None;
    let sc = script_code(script).to_string();

    for raw in words {
        let trimmed = raw.trim();
        let Some(key) = make_memory_key(script, trimmed) else {
            continue;
        };
        let entry = cfg.smart_memory.entry(key).or_insert_with(|| SmartMemoryEntry {
            word: trimmed.to_string(),
            script: sc.clone(),
            dismiss_count: 0,
            accept_count: 0,
            confidence: 0,
            locked: false,
        });
        entry.word = trimmed.to_string();
        entry.dismiss_count = entry.dismiss_count.max(1);
        entry.confidence = 100;
        entry.locked = true;
        primary_saved = Some(trimmed.to_string());
    }

    primary_saved
}

/// Behavioral learning on cancellation (`Space` / `Esc` on Smart Alert, or immediate Undo after Auto-Replace):
/// - 1st cancellation: `confidence` rises to 55% (`SoftBoost`).
/// - 2nd+ cancellation: `confidence` reaches 100% and `locked = true` permanently!
/// Returns `Some(word)` if this cancellation caused the word to cross into permanent `locked` state.
pub fn record_dismissal(
    cfg: &mut PersistedConfig,
    script: ActiveScript,
    words: &[String],
) -> Option<String> {
    let mut newly_locked_word: Option<String> = None;
    let sc = script_code(script).to_string();

    for raw in words {
        let trimmed = raw.trim();
        let Some(key) = make_memory_key(script, trimmed) else {
            continue;
        };
        let entry = cfg.smart_memory.entry(key).or_insert_with(|| SmartMemoryEntry {
            word: trimmed.to_string(),
            script: sc.clone(),
            dismiss_count: 0,
            accept_count: 0,
            confidence: 0,
            locked: false,
        });
        let was_locked = entry.locked;
        entry.word = trimmed.to_string();
        entry.dismiss_count = entry.dismiss_count.saturating_add(1);
        entry.confidence = (entry.confidence as u32 + 55).min(100) as u8;

        if entry.dismiss_count >= 2 || entry.confidence >= 90 {
            entry.locked = true;
            entry.confidence = 100;
            if !was_locked {
                newly_locked_word = Some(trimmed.to_string());
            }
        }
    }

    newly_locked_word
}

/// Behavioral feedback when the user accepts a conversion (`Enter`):
/// If a word was only tentatively boosted (`!locked`), reduce its confidence so a single accidental Space
/// never blocks genuine mistakes. Returns `true` if `smart_memory` was modified.
pub fn record_acceptance(
    cfg: &mut PersistedConfig,
    script: ActiveScript,
    words: &[String],
) -> bool {
    let mut changed = false;
    for raw in words {
        let Some(key) = make_memory_key(script, raw) else {
            continue;
        };
        if let Some(entry) = cfg.smart_memory.get_mut(&key) {
            if !entry.locked {
                entry.accept_count = entry.accept_count.saturating_add(1);
                entry.confidence = entry.confidence.saturating_sub(35);
                if entry.confidence == 0 {
                    entry.dismiss_count = 0;
                }
                changed = true;
            }
        }
    }
    changed
}

/// Counts words that Smart Memory has permanently learned (`locked` or `dismiss_count >= 2`).
pub fn count_learned_words(cfg: &PersistedConfig) -> usize {
    cfg.smart_memory
        .values()
        .filter(|e| e.locked || e.dismiss_count >= 2 || e.confidence >= 90)
        .count()
}

/// Detects whether a manually entered word is Arabic or English (honoring explicit `"ar"` / `"en"` if given).
pub fn detect_script_for_word(word: &str, explicit: Option<&str>) -> ActiveScript {
    if let Some(sc) = explicit {
        if sc.eq_ignore_ascii_case("ar") {
            return ActiveScript::Arabic;
        }
        if sc.eq_ignore_ascii_case("en") {
            return ActiveScript::English;
        }
    }
    if word.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        ActiveScript::Arabic
    } else {
        ActiveScript::English
    }
}

/// Lists all Smart Memory entries sorted with permanently locked words first, then alphabetically.
pub fn list_entries(cfg: &PersistedConfig) -> Vec<SmartMemoryItemPayload> {
    let mut items: Vec<SmartMemoryItemPayload> = cfg
        .smart_memory
        .iter()
        .map(|(k, e)| SmartMemoryItemPayload {
            key: k.clone(),
            word: e.word.clone(),
            script: e.script.clone(),
            dismiss_count: e.dismiss_count,
            confidence: e.confidence,
            locked: e.locked || e.dismiss_count >= 2 || e.confidence >= 90,
        })
        .collect();

    items.sort_by(|a, b| {
        b.locked
            .cmp(&a.locked)
            .then_with(|| a.word.to_lowercase().cmp(&b.word.to_lowercase()))
    });
    items
}

fn manual_word<'a>(
    raw_word: &'a str,
    explicit_script: Option<&str>,
) -> Result<(&'a str, ActiveScript, String), String> {
    let trimmed = raw_word.trim();
    if !(2..=256).contains(&trimmed.chars().count()) || trimmed.chars().any(char::is_control) {
        return Err("أدخل كلمة أو عبارة بين حرفين و256 حرفًا دون محارف تحكم".to_string());
    }
    let script = detect_script_for_word(trimmed, explicit_script);
    let key = make_memory_key(script, trimmed)
        .ok_or_else(|| "الكلمة غير صالحة للحفظ".to_string())?;
    Ok((trimmed, script, key))
}

/// Adds or updates a word manually in Smart Memory (immediately locked at 100% confidence).
pub fn add_manual_word(
    cfg: &mut PersistedConfig,
    raw_word: &str,
    explicit_script: Option<&str>,
) -> Result<SmartMemoryItemPayload, String> {
    let (trimmed, script, key) = manual_word(raw_word, explicit_script)?;
    let sc = script_code(script).to_string();

    let entry = cfg
        .smart_memory
        .entry(key.clone())
        .or_insert_with(|| SmartMemoryEntry {
            word: trimmed.to_string(),
            script: sc.clone(),
            dismiss_count: 1,
            accept_count: 0,
            confidence: 100,
            locked: true,
        });
    entry.word = trimmed.to_string();
    entry.script = sc;
    entry.dismiss_count = entry.dismiss_count.max(1);
    entry.confidence = 100;
    entry.locked = true;

    Ok(SmartMemoryItemPayload {
        key,
        word: entry.word.clone(),
        script: entry.script.clone(),
        dismiss_count: entry.dismiss_count,
        confidence: entry.confidence,
        locked: entry.locked,
    })
}

/// Edits an existing saved word in Smart Memory (updating its canonical key if text/script changed).
pub fn update_word(
    cfg: &mut PersistedConfig,
    old_key: &str,
    new_word: &str,
    explicit_script: Option<&str>,
) -> Result<SmartMemoryItemPayload, String> {
    let (trimmed, script, new_key) = manual_word(new_word, explicit_script)?;

    if old_key != new_key {
        if cfg.smart_memory.contains_key(&new_key) {
            return Err("الكلمة موجودة بالفعل في الذاكرة الذكية".to_string());
        }
        let entry = cfg.smart_memory.remove(old_key)
            .ok_or_else(|| "الكلمة المراد تعديلها غير موجودة".to_string())?;
        cfg.smart_memory.insert(new_key, entry);
    } else if !cfg.smart_memory.contains_key(old_key) {
        return Err("الكلمة المراد تعديلها غير موجودة".to_string());
    }
    add_manual_word(cfg, trimmed, Some(script_code(script)))
}

/// Deletes a single word from Smart Memory by its canonical key.
pub fn delete_word(cfg: &mut PersistedConfig, key: &str) -> bool {
    cfg.smart_memory.remove(key).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adaptive_learning_from_repeated_dismissals() {
        let mut cfg = PersistedConfig::default();
        let words = vec!["igh".to_string()];

        assert_eq!(
            check_protection(&cfg, ActiveScript::English, "igh"),
            MemoryProtection::None
        );

        // 1st dismissal -> SoftBoost (55%), not permanently locked yet
        let locked_1 = record_dismissal(&mut cfg, ActiveScript::English, &words);
        assert!(locked_1.is_none());
        assert_eq!(
            check_protection(&cfg, ActiveScript::English, "IGH"),
            MemoryProtection::SoftBoost(55)
        );

        // 2nd dismissal -> Permanently locked (100%)!
        let locked_2 = record_dismissal(&mut cfg, ActiveScript::English, &words);
        assert_eq!(locked_2.as_deref(), Some("igh"));
        assert_eq!(
            check_protection(&cfg, ActiveScript::English, "igh"),
            MemoryProtection::Locked
        );
        assert_eq!(count_learned_words(&cfg), 1);
    }

    #[test]
    fn test_instant_shift_pin_and_prefix_protection() {
        let mut cfg = PersistedConfig::default();
        let saved = record_shift_pin(
            &mut cfg,
            ActiveScript::Arabic,
            &["هنسفلقشة".to_string()],
        );
        assert_eq!(saved.as_deref(), Some("هنسفلقشة"));

        // Exact match (including normalized ة/ه) is immediately Locked
        assert_eq!(
            check_protection(&cfg, ActiveScript::Arabic, "هنسفلقشه"),
            MemoryProtection::Locked
        );

        // Mid-word prefixes ("هنس", "هنسف", "هنسفل") are protected from premature realtime triggers!
        assert!(is_prefix_protected(&cfg, ActiveScript::Arabic, "هنس"));
        assert!(is_prefix_protected(&cfg, ActiveScript::Arabic, "هنسف"));
        assert!(!is_prefix_protected(&cfg, ActiveScript::Arabic, "اثم"));
    }

    #[test]
    fn test_acceptance_decays_tentative_single_dismissal() {
        let mut cfg = PersistedConfig::default();
        let words = vec!["اثممخ".to_string()];

        // Dismissed once by accident -> SoftBoost(55)
        record_dismissal(&mut cfg, ActiveScript::Arabic, &words);
        assert_eq!(
            check_protection(&cfg, ActiveScript::Arabic, "اثممخ"),
            MemoryProtection::SoftBoost(55)
        );

        // Next time user presses Enter (accepts conversion) -> decays back below SoftBoost!
        assert!(record_acceptance(&mut cfg, ActiveScript::Arabic, &words));
        assert_eq!(
            check_protection(&cfg, ActiveScript::Arabic, "اثممخ"),
            MemoryProtection::None
        );
    }

    #[test]
    fn test_manual_crud_add_update_delete() {
        let mut cfg = PersistedConfig::default();

        // Add Arabic & English words manually
        let ar = add_manual_word(&mut cfg, "ميكروسوفت", None).unwrap();
        assert_eq!(ar.script, "ar");
        assert!(ar.locked);
        assert_eq!(check_protection(&cfg, ActiveScript::Arabic, "ميكروسوفت"), MemoryProtection::Locked);

        let en = add_manual_word(&mut cfg, "KeySwitch", None).unwrap();
        assert_eq!(en.script, "en");
        assert_eq!(list_entries(&cfg).len(), 2);
        assert!(update_word(&mut cfg, &ar.key, "keyswitch", Some("en")).is_err());
        assert!(update_word(&mut cfg, "en:missing", "AnotherWord", None).is_err());
        assert_eq!(list_entries(&cfg).len(), 2);

        // Update Arabic word
        let updated = update_word(&mut cfg, &ar.key, "مايكروسوفت", Some("ar")).unwrap();
        assert_eq!(updated.word, "مايكروسوفت");
        assert_eq!(check_protection(&cfg, ActiveScript::Arabic, "ميكروسوفت"), MemoryProtection::None);
        assert_eq!(check_protection(&cfg, ActiveScript::Arabic, "مايكروسوفت"), MemoryProtection::Locked);

        // Delete English word
        assert!(delete_word(&mut cfg, &en.key));
        assert_eq!(list_entries(&cfg).len(), 1);
    }
}
