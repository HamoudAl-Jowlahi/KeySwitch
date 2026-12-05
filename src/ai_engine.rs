use flate2::read::GzDecoder;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::OnceLock;

/// Embedded gzip-compressed statistical model trained on 40,112 Arabic words + 45,000 English words
/// + 16,000+ Character Bigram/Trigram log-probabilities (~395 KB).
static MODEL_GZ_BYTES: &[u8] = include_bytes!("../assets/ai_model.gz");

/// Represents a single physical keystroke mapped to both English (QWERTY) and Arabic (101) outputs.
#[derive(Debug, Clone)]
pub struct MappedKey {
    pub en: &'static str,
    pub ar: &'static str,
}

/// Maps a Windows Virtual-Key code (`vk`) + `shift` state to its exact output on US-English and Arabic-101 layouts.
pub fn map_vk_to_bilingual(vk: u32, shift: bool) -> Option<MappedKey> {
    if !shift {
        match vk {
            0x51 => Some(MappedKey { en: "q", ar: "ض" }),
            0x57 => Some(MappedKey { en: "w", ar: "ص" }),
            0x45 => Some(MappedKey { en: "e", ar: "ث" }),
            0x52 => Some(MappedKey { en: "r", ar: "ق" }),
            0x54 => Some(MappedKey { en: "t", ar: "ف" }),
            0x59 => Some(MappedKey { en: "y", ar: "غ" }),
            0x55 => Some(MappedKey { en: "u", ar: "ع" }),
            0x49 => Some(MappedKey { en: "i", ar: "ه" }),
            0x4F => Some(MappedKey { en: "o", ar: "خ" }),
            0x50 => Some(MappedKey { en: "p", ar: "ح" }),
            0xDB => Some(MappedKey { en: "[", ar: "ج" }),
            0xDD => Some(MappedKey { en: "]", ar: "د" }),

            0x41 => Some(MappedKey { en: "a", ar: "ش" }),
            0x53 => Some(MappedKey { en: "s", ar: "س" }),
            0x44 => Some(MappedKey { en: "d", ar: "ي" }),
            0x46 => Some(MappedKey { en: "f", ar: "ب" }),
            0x47 => Some(MappedKey { en: "g", ar: "ل" }),
            0x48 => Some(MappedKey { en: "h", ar: "ا" }),
            0x4A => Some(MappedKey { en: "j", ar: "ت" }),
            0x4B => Some(MappedKey { en: "k", ar: "ن" }),
            0x4C => Some(MappedKey { en: "l", ar: "م" }),
            0xBA => Some(MappedKey { en: ";", ar: "ك" }),
            0xDE => Some(MappedKey { en: "'", ar: "ط" }),

            0x5A => Some(MappedKey { en: "z", ar: "ئ" }),
            0x58 => Some(MappedKey { en: "x", ar: "ء" }),
            0x43 => Some(MappedKey { en: "c", ar: "ؤ" }),
            0x56 => Some(MappedKey { en: "v", ar: "ر" }),
            0x42 => Some(MappedKey { en: "b", ar: "لا" }),
            0x4E => Some(MappedKey { en: "n", ar: "ى" }),
            0x4D => Some(MappedKey { en: "m", ar: "ة" }),
            0xBC => Some(MappedKey { en: ",", ar: "و" }),
            0xBE => Some(MappedKey { en: ".", ar: "ز" }),
            0xBF => Some(MappedKey { en: "/", ar: "ظ" }),

            0xC0 => Some(MappedKey { en: "`", ar: "ذ" }),
            _ => None,
        }
    } else {
        match vk {
            0x48 => Some(MappedKey { en: "H", ar: "أ" }),
            0x59 => Some(MappedKey { en: "Y", ar: "إ" }),
            0x4E => Some(MappedKey { en: "N", ar: "آ" }),
            0x47 => Some(MappedKey { en: "G", ar: "لأ" }),
            0x54 => Some(MappedKey { en: "T", ar: "لإ" }),
            0x42 => Some(MappedKey { en: "B", ar: "لآ" }),
            0x41 => Some(MappedKey { en: "A", ar: "ِ" }),
            0x53 => Some(MappedKey { en: "S", ar: "ٍ" }),
            0x44 => Some(MappedKey { en: "D", ar: "]" }),
            0x46 => Some(MappedKey { en: "F", ar: "[" }),
            0x4A => Some(MappedKey { en: "J", ar: "ـ" }),
            0x4B => Some(MappedKey { en: "K", ar: "،" }),
            0x4C => Some(MappedKey { en: "L", ar: "/" }),
            0x51 => Some(MappedKey { en: "Q", ar: "َ" }),
            0x57 => Some(MappedKey { en: "W", ar: "ً" }),
            0x45 => Some(MappedKey { en: "E", ar: "ُ" }),
            0x52 => Some(MappedKey { en: "R", ar: "ٌ" }),
            0x55 => Some(MappedKey { en: "U", ar: "‘" }),
            0x49 => Some(MappedKey { en: "I", ar: "÷" }),
            0x4F => Some(MappedKey { en: "O", ar: "×" }),
            0x50 => Some(MappedKey { en: "P", ar: "؛" }),
            0x5A => Some(MappedKey { en: "Z", ar: "~" }),
            0x58 => Some(MappedKey { en: "X", ar: "ْ" }),
            0x43 => Some(MappedKey { en: "C", ar: "}" }),
            0x56 => Some(MappedKey { en: "V", ar: "{" }),
            0x4D => Some(MappedKey { en: "M", ar: "’" }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScript {
    English,
    Arabic,
}

#[derive(Debug, Clone)]
pub struct CorrectionDecision {
    pub typed_char_count: usize,
    pub corrected_word: String,
    pub target_script: ActiveScript,
}

struct TrainedModel {
    en_vocab: HashMap<String, u8>,
    ar_vocab: HashMap<String, u8>,
    en_prefixes: HashSet<String>,
    ar_prefixes: HashSet<String>,
    en_bg: HashMap<String, i16>,
    ar_bg: HashMap<String, i16>,
    en_tg: HashMap<String, i16>,
    ar_tg: HashMap<String, i16>,
}

fn load_trained_model() -> TrainedModel {
    let mut decoder = GzDecoder::new(MODEL_GZ_BYTES);
    let mut text = String::new();
    let _ = decoder.read_to_string(&mut text);

    let mut en_vocab = HashMap::with_capacity(46000);
    let mut ar_vocab = HashMap::with_capacity(42000);
    let mut en_prefixes = HashSet::with_capacity(45000);
    let mut ar_prefixes = HashSet::with_capacity(55000);
    let mut en_bg = HashMap::with_capacity(1024);
    let mut ar_bg = HashMap::with_capacity(1024);
    let mut en_tg = HashMap::with_capacity(8000);
    let mut ar_tg = HashMap::with_capacity(9000);

    let mut section = "";
    let mut en_rank = 0usize;
    let mut ar_rank = 0usize;

    for line in text.lines() {
        if line == "---SECTION---" {
            section = "";
            continue;
        }
        if section.is_empty() {
            section = line;
            continue;
        }
        match section {
            "EN_WORDS" => {
                let tier = if en_rank < 3500 {
                    3
                } else if en_rank < 15000 {
                    2
                } else {
                    1
                };
                if en_rank < 18000 {
                    let chars: Vec<char> = line.chars().collect();
                    for plen in 3..=chars.len().min(6) {
                        en_prefixes.insert(chars[..plen].iter().collect());
                    }
                }
                en_vocab.entry(line.to_string()).or_insert(tier);
                en_rank += 1;
            }
            "AR_WORDS" => {
                let tier = if ar_rank < 3500 {
                    3
                } else if ar_rank < 15000 {
                    2
                } else {
                    1
                };
                if ar_rank < 20000 {
                    let chars: Vec<char> = line.chars().collect();
                    for plen in 3..=chars.len().min(6) {
                        ar_prefixes.insert(chars[..plen].iter().collect());
                    }
                }
                ar_vocab.entry(line.to_string()).or_insert(tier);
                ar_rank += 1;
            }
            "EN_BG" => {
                if let Some((k, v)) = line.split_once('\t') {
                    if let Ok(score) = v.parse::<i16>() {
                        en_bg.insert(k.to_string(), score);
                    }
                }
            }
            "EN_TG" => {
                if let Some((k, v)) = line.split_once('\t') {
                    if let Ok(score) = v.parse::<i16>() {
                        en_tg.insert(k.to_string(), score);
                    }
                }
            }
            "AR_BG" => {
                if let Some((k, v)) = line.split_once('\t') {
                    if let Ok(score) = v.parse::<i16>() {
                        ar_bg.insert(k.to_string(), score);
                    }
                }
            }
            "AR_TG" => {
                if let Some((k, v)) = line.split_once('\t') {
                    if let Ok(score) = v.parse::<i16>() {
                        ar_tg.insert(k.to_string(), score);
                    }
                }
            }
            _ => {}
        }
    }

    TrainedModel {
        en_vocab,
        ar_vocab,
        en_prefixes,
        ar_prefixes,
        en_bg,
        ar_bg,
        en_tg,
        ar_tg,
    }
}

fn model() -> &'static TrainedModel {
    static INSTANCE: OnceLock<TrainedModel> = OnceLock::new();
    INSTANCE.get_or_init(load_trained_model)
}

pub fn warmup_model() {
    let _ = model();
}

pub(crate) fn normalize_ar(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    chars
        .into_iter()
        .enumerate()
        .map(|(i, c)| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' if i + 1 == len && len >= 3 => 'ه',
            _ => c,
        })
        .collect()
}

fn en_vocab_tier(lower: &str) -> u8 {
    let m = model();
    if let Some(&t) = m.en_vocab.get(lower) {
        return t;
    }
    for suffix in ["ing", "tion", "ed", "er", "es", "ly", "ment", "ness", "s"] {
        if lower.len() >= suffix.len() + 3 && lower.ends_with(suffix) {
            let stem = &lower[..lower.len() - suffix.len()];
            if let Some(&t) = m.en_vocab.get(stem) {
                return t.saturating_sub(1).max(1);
            }
        }
    }
    0
}

fn ar_vocab_tier(s: &str) -> u8 {
    let m = model();
    let norm = normalize_ar(s);
    if let Some(&t) = m.ar_vocab.get(&norm) {
        return t;
    }
    // Check common Arabic prefixes (including colloquial "ما", "مابي", "بي", "فما")
    for prefix in [
        "فمابي", "مابي", "وال", "بال", "فال", "كال", "ال", "لل", "فما", "ما", "بي", "و", "ف", "ب", "ل", "ك",
    ] {
        if let Some(rest) = norm.strip_prefix(prefix) {
            if rest.chars().count() >= 3 {
                if let Some(&t) = m.ar_vocab.get(rest) {
                    return t.saturating_sub(1).max(1);
                }
            }
        }
    }
    for suffix in ["ها", "هم", "كم", "نا", "ات", "ين", "ون", "ان", "يه", "ك", "ه", "ي"] {
        if let Some(stem) = norm.strip_suffix(suffix) {
            if stem.chars().count() >= 2 {
                if let Some(&t) = m.ar_vocab.get(stem) {
                    return t.saturating_sub(1).max(1);
                }
                if let Some(r) = stem.strip_prefix("ال") {
                    if let Some(&t) = m.ar_vocab.get(r) {
                        return t.saturating_sub(1).max(1);
                    }
                }
            }
        }
    }
    0
}

fn has_en_prefix(lower: &str) -> bool {
    let chars: Vec<char> = lower.chars().collect();
    if chars.len() < 3 {
        return true;
    }
    let check: String = chars[..chars.len().min(6)].iter().collect();
    model().en_prefixes.contains(&check)
}

fn has_ar_prefix(s: &str) -> bool {
    let norm = normalize_ar(s);
    let chars: Vec<char> = norm.chars().collect();
    if chars.len() < 3 {
        return true;
    }
    let check: String = chars[..chars.len().min(6)].iter().collect();
    if model().ar_prefixes.contains(&check) {
        return true;
    }
    for pref in ["وال", "بال", "فال", "كال", "ال", "لل", "و", "ف", "ب", "ل"] {
        if let Some(rest) = norm.strip_prefix(pref) {
            let rchars: Vec<char> = rest.chars().collect();
            if rchars.len() < 3 {
                return true;
            }
            let rcheck: String = rchars[..rchars.len().min(6)].iter().collect();
            if model().ar_prefixes.contains(&rcheck) {
                return true;
            }
        }
    }
    false
}

/// Fast 1-character substitution OR 1-missing-letter tolerance for 6..14 letter English words
/// (catches both `ikstagram` and phonetic `instgram` -> `instagram` in <5 microseconds).
fn fuzzy_en_tier(lower: &str) -> u8 {
    let bytes = lower.as_bytes();
    if bytes.len() < 6 || bytes.len() > 14 || !bytes.iter().all(|b| b.is_ascii_lowercase()) {
        return 0;
    }
    let mut buf = bytes.to_vec();
    let mut best = 0u8;
    for i in 0..buf.len() {
        let orig = buf[i];
        for rep in b'a'..=b'z' {
            if rep == orig {
                continue;
            }
            buf[i] = rep;
            if let Ok(cand) = std::str::from_utf8(&buf) {
                let t = en_vocab_tier(cand);
                if t > best {
                    best = t;
                    if best >= 3 {
                        return 3;
                    }
                }
            }
        }
        buf[i] = orig;
    }

    // Check 1 omitted letter (e.g. `instgram` -> `instagram`, `achievment` -> `achievement`)
    if bytes.len() <= 13 {
        let mut ins_buf = Vec::with_capacity(bytes.len() + 1);
        for pos in 0..=bytes.len() {
            ins_buf.clear();
            ins_buf.extend_from_slice(&bytes[..pos]);
            ins_buf.push(b'a');
            ins_buf.extend_from_slice(&bytes[pos..]);
            for ch in b'a'..=b'z' {
                ins_buf[pos] = ch;
                if let Ok(cand) = std::str::from_utf8(&ins_buf) {
                    let t = en_vocab_tier(cand);
                    if t > best {
                        best = t;
                        if best >= 3 {
                            return 3;
                        }
                    }
                }
            }
        }
    }

    best
}

const AR_ALPHABET: [char; 32] = [
    'ا', 'ب', 'ت', 'ث', 'ج', 'ح', 'خ', 'د', 'ذ', 'ر', 'ز', 'س', 'ش', 'ص', 'ض', 'ط', 'ظ', 'ع',
    'غ', 'ف', 'ق', 'ك', 'ل', 'م', 'ن', 'ه', 'و', 'ي', 'ى', 'ة', 'ء', 'ؤ',
];

/// Fast 1-character typo tolerance check for 4..14 letter Arabic words
/// (protects misspelled Arabic words like `الملمه` -> `الكلمه` or `فمابيتعؤف` -> `فمابيتعرف`!).
fn fuzzy_ar_tier(s: &str) -> u8 {
    let mut chars: Vec<char> = normalize_ar(s).chars().collect();
    let len = chars.len();
    if len < 5 || len > 14 || !chars.iter().all(|&c| is_arabic_letter(c)) {
        return 0;
    }
    let mut best = 0u8;
    for i in 0..len {
        let orig = chars[i];
        for &rep in &AR_ALPHABET {
            if rep == orig {
                continue;
            }
            chars[i] = rep;
            let cand: String = chars.iter().collect();
            let t = ar_vocab_tier(&cand);
            if t > best {
                best = t;
                if best >= 3 {
                    return 3;
                }
            }
        }
        chars[i] = orig;
    }
    best
}

/// Evaluates length-scaled Character Trigram/Bigram log-likelihood from the trained language model.
/// Longer words accumulate stronger positive or negative evidence across their trigram chain!
fn trained_ngram_score(
    word: &str,
    bg: &HashMap<String, i16>,
    tg: &HashMap<String, i16>,
) -> i32 {
    let mut padded: Vec<char> = Vec::with_capacity(word.len() + 2);
    padded.push('^');
    padded.extend(word.chars());
    padded.push('$');

    if padded.len() < 3 {
        return -80;
    }

    let mut total: i32 = 0;
    let mut steps: i32 = 0;
    let mut key_buf = String::with_capacity(12);

    key_buf.clear();
    key_buf.push(padded[0]);
    key_buf.push(padded[1]);
    total += bg.get(&key_buf).copied().unwrap_or(-265) as i32;
    steps += 1;

    for i in 0..(padded.len() - 2) {
        key_buf.clear();
        key_buf.push(padded[i]);
        key_buf.push(padded[i + 1]);
        key_buf.push(padded[i + 2]);
        if let Some(&tg_val) = tg.get(&key_buf) {
            total += tg_val as i32;
        } else {
            key_buf.clear();
            key_buf.push(padded[i + 1]);
            key_buf.push(padded[i + 2]);
            let bg_val = bg.get(&key_buf).copied().unwrap_or(-275) as i32;
            total += bg_val - 25;
        }
        steps += 1;
    }

    let avg = total / steps.max(1);
    let base = ((avg + 172) * 4) / 5;
    // Scale evidence with length for 5+ character words so 8-9 char words like `ikstagram` vs `هنسفشلقشة` stand out sharply
    let char_len = (padded.len() - 2) as i32;
    if char_len >= 5 {
        let scale_num = (char_len + 1).min(10); // 5->6/4=1.5x, 9->10/4=2.5x
        (base * scale_num) / 4
    } else {
        base
    }
}

fn is_en_vowel(c: char) -> bool {
    matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn is_arabic_letter(c: char) -> bool {
    ('\u{0621}'..='\u{064A}').contains(&c)
}

/// Scores how natural `s` is as an English word (exact vocab + 1-typo fuzzy vocab + length-scaled Trigram LM).
pub fn score_english(s: &str) -> i32 {
    if s.is_empty() {
        return -150;
    }
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let lower = s.to_ascii_lowercase();

    let mut score: i32 = 0;

    let mut non_alpha = 0;
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphabetic() {
            let is_contraction = c == '\''
                && i > 0
                && i + 1 < len
                && matches!(
                    chars[i + 1].to_ascii_lowercase(),
                    's' | 't' | 'm' | 'd' | 'v' | 'r' | 'l'
                );
            if !is_contraction {
                non_alpha += 1;
            }
        }
    }
    if non_alpha > 0 {
        score -= non_alpha * 65;
    }

    let tier = if non_alpha == 0 {
        en_vocab_tier(&lower)
    } else {
        0
    };
    let fuzzy = if non_alpha == 0 && tier == 0 {
        fuzzy_en_tier(&lower)
    } else {
        0
    };

    score += match tier {
        3 => 120,
        2 => 90,
        1 => 55,
        _ => match fuzzy {
            3 => 75,
            2 => 45,
            _ => 0,
        },
    };

    let alpha_only: String = lower.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if alpha_only.is_empty() {
        return score - 80;
    }
    let m = model();
    score += trained_ngram_score(&alpha_only, &m.en_bg, &m.en_tg);

    // Consonant-clump & vowel sanity checks (rejects Arabic words/typos like "hglgli", "tlhfdjuct", "djuct")
    let vowel_count = alpha_only.chars().filter(|&c| is_en_vowel(c)).count();
    if vowel_count == 0 && alpha_only.len() >= 3 && tier == 0 {
        score -= 55;
    }
    let mut max_cons = 0usize;
    let mut cur_cons = 0usize;
    for ch in alpha_only.chars() {
        if is_en_vowel(ch) {
            cur_cons = 0;
        } else {
            cur_cons += 1;
            if cur_cons > max_cons {
                max_cons = cur_cons;
            }
        }
    }
    if max_cons >= 4 && tier == 0 && fuzzy == 0 {
        let raw_pen = (max_cons as i32 - 3) * 30;
        score -= if vowel_count >= 2 && alpha_only.len() >= 6 {
            raw_pen.min(20)
        } else {
            raw_pen
        };
    }
    if (lower.starts_with("hg") || lower.starts_with("dj") || lower.starts_with("tl") || lower.starts_with("lj"))
        && alpha_only.len() >= 3
        && tier == 0
    {
        score -= 45;
    }

    score
}

/// Scores how natural `s` is as an Arabic word (exact vocab + 1-typo fuzzy vocab + length-scaled Trigram LM).
pub fn score_arabic(s: &str) -> i32 {
    if s.is_empty() {
        return -150;
    }
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut score: i32 = 0;

    let mut non_ar = 0;
    for &c in &chars {
        if !is_arabic_letter(c) {
            non_ar += 1;
            score -= 55;
        }
    }

    let tier = if non_ar == 0 { ar_vocab_tier(s) } else { 0 };
    let fuzzy = if non_ar == 0 && tier == 0 {
        fuzzy_ar_tier(s)
    } else {
        0
    };

    score += match tier {
        3 => 120,
        2 => 90,
        1 => 55,
        _ => match fuzzy {
            3 => 80, // Protects 1-typo Arabic words like "الملمه"->"الكلمه" and "فمابيتعؤف"->"فمابيتعرف"!
            2 => 50,
            _ => 0,
        },
    };

    let norm = normalize_ar(s);
    let m = model();
    score += trained_ngram_score(&norm, &m.ar_bg, &m.ar_tg);

    // Long unprefixed unknown Arabic strings (7+ letters not in vocab or fuzzy vocab, e.g. `هنسفشلقشة`)
    // violate Arabic 3-4 root morphology and are almost always English words typed on an Arabic layout!
    if len >= 7
        && tier == 0
        && fuzzy == 0
        && !norm.starts_with("ال")
        && !norm.starts_with("وال")
        && !norm.starts_with("بال")
        && !norm.starts_with("است")
        && !norm.starts_with("مست")
    {
        score -= 55;
    }

    // Orthography rules (only apply full penalty when NOT a recognized 1-edit Arabic typo!)
    let typo_shield = fuzzy >= 2;
    for (i, &c) in chars.iter().enumerate() {
        let is_last = i + 1 == len;
        if (c == 'ى' || c == 'ة') && !is_last && !typo_shield {
            score -= 80;
        }
        if (c == 'ؤ' || c == 'ئ') && i == 0 && !typo_shield {
            score -= 60;
        }
        if c == 'ء' && !is_last && !typo_shield {
            score -= 45;
        }
        if i > 0
            && c == chars[i - 1]
            && matches!(c, 'خ' | 'ث' | 'ش' | 'غ' | 'ه' | 'ع' | 'ؤ' | 'ئ' | 'ء' | 'ى' | 'ة' | 'ا')
            && !typo_shield
        {
            score -= 45;
        }
    }

    score
}

/// Checks if a completed word is strongly, unambiguously valid ONLY in `current_script`
/// AND NOT a valid/bilingual word in the opposite script!
/// (For example, `"high"` = `"اهلا"` and `"اه"` = `"hi"` are valid in BOTH scripts, so they MUST return `false`
/// and remain in `sentence_history` so the next word like `"كيفك"` or `"who"` retroactively converts the whole phrase!)
pub fn is_strongly_confirmed_in_script(strokes: &[MappedKey], current_script: ActiveScript) -> bool {
    if strokes.len() < 2 {
        return false;
    }
    let en_word: String = strokes.iter().map(|k| k.en).collect();
    let ar_word: String = strokes.iter().map(|k| k.ar).collect();
    let en_lower = en_word.to_ascii_lowercase();
    let en_score = score_english(&en_word);
    let ar_score = score_arabic(&ar_word);

    match current_script {
        ActiveScript::Arabic => {
            if en_vocab_tier(&en_lower) >= 1 || fuzzy_en_tier(&en_lower) >= 2 {
                return false;
            }
            ar_score >= 45 && (ar_score - en_score) >= 55
        }
        ActiveScript::English => {
            if ar_vocab_tier(&ar_word) >= 1 || fuzzy_ar_tier(&ar_word) >= 2 {
                return false;
            }
            en_score >= 45 && (en_score - ar_score) >= 55
        }
    }
}

/// Returns `true` if a previously typed ambiguous word in `sentence_history` makes sense in `target_script`.
pub fn is_plausible_in_script(strokes: &[MappedKey], target_script: ActiveScript) -> bool {
    if strokes.is_empty() {
        return false;
    }
    let en_word: String = strokes.iter().map(|k| k.en).collect();
    let ar_word: String = strokes.iter().map(|k| k.ar).collect();

    let en_score = score_english(&en_word);
    let ar_score = score_arabic(&ar_word);

    match target_script {
        ActiveScript::Arabic => {
            let ar_tier = ar_vocab_tier(&ar_word);
            ar_tier >= 1 || (ar_score >= 5 && ar_score >= en_score - 35)
        }
        ActiveScript::English => {
            let en_tier = en_vocab_tier(&en_word.to_ascii_lowercase());
            en_tier >= 1 || (en_score >= 5 && en_score >= ar_score - 35)
        }
    }
}

/// Evaluates a completed word buffer (on Space or idle pause), accounting for `confirmed_streak`
/// (how many confirmed words were already typed in `current_script` in the current paragraph).
pub fn evaluate_word_with_context(
    strokes: &[MappedKey],
    current_script: ActiveScript,
    confirmed_streak: usize,
) -> Option<CorrectionDecision> {
    let key_count = strokes.len();
    if key_count < 2 {
        return None;
    }

    let en_word: String = strokes.iter().map(|k| k.en).collect();
    let ar_word: String = strokes.iter().map(|k| k.ar).collect();
    let en_lower = en_word.to_ascii_lowercase();

    let en_tier = en_vocab_tier(&en_lower);
    let ar_tier = ar_vocab_tier(&ar_word);
    let en_fuzzy = if en_tier == 0 { fuzzy_en_tier(&en_lower) } else { en_tier };
    let ar_fuzzy = if ar_tier == 0 { fuzzy_ar_tier(&ar_word) } else { ar_tier };

    let en_score = score_english(&en_word);
    let ar_score = score_arabic(&ar_word);

    // PARAGRAPH CONTEXT PROTECTION:
    // Once the user has already written 2+ confirmed valid words in the current language,
    // NEVER flip short words or spelling mistakes! Only flip if they clearly typed a real word in the other language.
    if confirmed_streak >= 2 {
        if key_count < 3 {
            return None;
        }
        if key_count == 3 {
            return match current_script {
                ActiveScript::Arabic => {
                    if ar_fuzzy == 0 && en_tier == 3 && ar_score <= -20 && (en_score - ar_score) >= 105 {
                        Some(CorrectionDecision {
                            typed_char_count: ar_word.chars().count(),
                            corrected_word: en_word,
                            target_script: ActiveScript::English,
                        })
                    } else {
                        None
                    }
                }
                ActiveScript::English => {
                    if en_fuzzy == 0 && ar_tier >= 2 && en_score <= -20 && (ar_score - en_score) >= 105 {
                        Some(CorrectionDecision {
                            typed_char_count: en_word.chars().count(),
                            corrected_word: ar_word,
                            target_script: ActiveScript::Arabic,
                        })
                    } else {
                        None
                    }
                }
            };
        }
        return match current_script {
            ActiveScript::Arabic => {
                // Never flip if it's a known Arabic word OR a 1-letter Arabic typo!
                if ar_fuzzy >= 1 {
                    return None;
                }
                let pure_ascii_alpha = en_lower.bytes().all(|b| b.is_ascii_lowercase());
                let impossible_long_ar = key_count >= 7
                    && pure_ascii_alpha
                    && !has_ar_prefix(&ar_word)
                    && ar_score <= -25
                    && (en_score - ar_score) >= 25;
                if impossible_long_ar
                    || (((en_fuzzy >= 2 && en_score >= 30)
                        || (key_count >= 6 && en_score >= 30)
                        || (key_count >= 6 && en_score >= 0 && ar_score <= -60))
                        && (en_score - ar_score) >= 75)
                {
                    Some(CorrectionDecision {
                        typed_char_count: ar_word.chars().count(),
                        corrected_word: en_word,
                        target_script: ActiveScript::English,
                    })
                } else {
                    None
                }
            }
            ActiveScript::English => {
                if en_fuzzy >= 1 {
                    return None;
                }
                if (ar_fuzzy >= 2 || (key_count >= 5 && ar_score >= 30))
                    && ar_score >= 30
                    && (ar_score - en_score) >= 95
                {
                    Some(CorrectionDecision {
                        typed_char_count: en_word.chars().count(),
                        corrected_word: ar_word,
                        target_script: ActiveScript::Arabic,
                    })
                } else {
                    None
                }
            }
        };
    }

    if key_count == 2 {
        return match current_script {
            ActiveScript::English => {
                if en_tier < 2 && ar_tier >= 2 && (ar_score - en_score) >= 50 {
                    Some(CorrectionDecision {
                        typed_char_count: en_word.chars().count(),
                        corrected_word: ar_word,
                        target_script: ActiveScript::Arabic,
                    })
                } else {
                    None
                }
            }
            ActiveScript::Arabic => {
                if ar_tier < 2 && en_tier >= 2 && (en_score - ar_score) >= 50 {
                    Some(CorrectionDecision {
                        typed_char_count: ar_word.chars().count(),
                        corrected_word: en_word,
                        target_script: ActiveScript::English,
                    })
                } else {
                    None
                }
            }
        };
    }

    let min_diff = if key_count == 3 { 45 } else { 35 };

    match current_script {
        ActiveScript::English => {
            let direct_ar_word_win =
                en_tier == 0 && ar_tier >= 2 && (ar_score - en_score) >= 30;
            let statistical_ar_win = en_fuzzy < 2
                && (ar_fuzzy >= 1 || ar_score >= 15)
                && en_score < 60
                && (ar_score - en_score) >= min_diff;

            if direct_ar_word_win || statistical_ar_win {
                return Some(CorrectionDecision {
                    typed_char_count: en_word.chars().count(),
                    corrected_word: ar_word,
                    target_script: ActiveScript::Arabic,
                });
            }
        }
        ActiveScript::Arabic => {
            let direct_en_word_win = ar_tier == 0
                && !(ar_fuzzy >= 2 && en_tier < 3)
                && en_tier >= 2
                && (en_score - ar_score) >= 30;
            let pure_ascii_alpha = en_lower.bytes().all(|b| b.is_ascii_lowercase());
            let impossible_long_ar = key_count >= 7
                && pure_ascii_alpha
                && ar_fuzzy == 0
                && !has_ar_prefix(&ar_word)
                && ar_score <= -25
                && (en_score - ar_score) >= 25;
            let statistical_en_win = ar_tier < 2
                && !(ar_fuzzy >= 2 && en_tier < 2)
                && (impossible_long_ar
                    || ((en_fuzzy >= 1
                        || en_score >= 15
                        || (key_count >= 6 && en_score >= 0 && ar_score <= -60))
                        && (en_score - ar_score) >= min_diff))
                && ar_score < 60;

            if direct_en_word_win || statistical_en_win {
                return Some(CorrectionDecision {
                    typed_char_count: ar_word.chars().count(),
                    corrected_word: en_word,
                    target_script: ActiveScript::English,
                });
            }
        }
    }

    None
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn evaluate_word_strokes(
    strokes: &[MappedKey],
    current_script: ActiveScript,
) -> Option<CorrectionDecision> {
    evaluate_word_with_context(strokes, current_script, 0)
}

pub fn evaluate_idle_pause_with_context(
    strokes: &[MappedKey],
    current_script: ActiveScript,
    confirmed_streak: usize,
) -> Option<CorrectionDecision> {
    if strokes.len() == 2 && current_script == ActiveScript::English {
        let en_lower: String = strokes
            .iter()
            .map(|k| k.en)
            .collect::<String>()
            .to_ascii_lowercase();
        const EN_ONSETS: [&str; 28] = [
            "br", "cr", "dr", "fr", "gr", "pr", "tr", "bl", "cl", "fl", "gl", "pl", "sl", "sc",
            "sk", "sm", "sn", "sp", "st", "sw", "tw", "wh", "wr", "ch", "sh", "th", "ph", "qu",
        ];
        if EN_ONSETS.contains(&en_lower.as_str()) {
            return None;
        }
    }
    evaluate_word_with_context(strokes, current_script, confirmed_streak)
}

pub fn evaluate_realtime_with_context(
    strokes: &[MappedKey],
    current_script: ActiveScript,
    confirmed_streak: usize,
) -> Option<CorrectionDecision> {
    let key_count = strokes.len();
    if key_count < 2 {
        return None;
    }

    // Inside an already-confirmed paragraph, wait for word completion/pause unless 6+ chars unmistakable!
    if confirmed_streak >= 2 && key_count < 6 {
        return None;
    }

    let en_word: String = strokes.iter().map(|k| k.en).collect();
    let ar_word: String = strokes.iter().map(|k| k.ar).collect();
    let en_lower = en_word.to_ascii_lowercase();

    let en_tier = en_vocab_tier(&en_lower);
    let ar_tier = ar_vocab_tier(&ar_word);
    let en_fuzzy = if en_tier == 0 { fuzzy_en_tier(&en_lower) } else { en_tier };
    let ar_fuzzy = if ar_tier == 0 { fuzzy_ar_tier(&ar_word) } else { ar_tier };

    let en_score = score_english(&en_word);
    let ar_score = score_arabic(&ar_word);

    if confirmed_streak >= 2 {
        return match current_script {
            ActiveScript::Arabic => {
                if ar_fuzzy >= 1 {
                    return None;
                }
                if en_score >= 30 && ar_score <= -35 && (en_score - ar_score) >= 115 {
                    Some(CorrectionDecision {
                        typed_char_count: ar_word.chars().count(),
                        corrected_word: en_word,
                        target_script: ActiveScript::English,
                    })
                } else {
                    None
                }
            }
            ActiveScript::English => {
                if en_fuzzy >= 1 {
                    return None;
                }
                if ar_score >= 30 && en_score <= -35 && (ar_score - en_score) >= 115 {
                    Some(CorrectionDecision {
                        typed_char_count: en_word.chars().count(),
                        corrected_word: ar_word,
                        target_script: ActiveScript::Arabic,
                    })
                } else {
                    None
                }
            }
        };
    }

    if key_count == 2 {
        return match current_script {
            ActiveScript::English => {
                let has_ar_punct = en_word
                    .chars()
                    .any(|c| matches!(c, ';' | '[' | ']' | '`' | ',' | '/'));
                if has_ar_punct && ar_tier >= 2 && (ar_score - en_score) >= 80 {
                    Some(CorrectionDecision {
                        typed_char_count: en_word.chars().count(),
                        corrected_word: ar_word,
                        target_script: ActiveScript::Arabic,
                    })
                } else {
                    None
                }
            }
            ActiveScript::Arabic => {
                if ar_tier == 0 && en_tier >= 2 && ar_score <= -35 && (en_score - ar_score) >= 95 {
                    Some(CorrectionDecision {
                        typed_char_count: ar_word.chars().count(),
                        corrected_word: en_word,
                        target_script: ActiveScript::English,
                    })
                } else {
                    None
                }
            }
        };
    }

    match current_script {
        ActiveScript::English => {
            if en_fuzzy >= 2 {
                return None;
            }
            // Instant 0ms Prefix-Impossibility trigger:
            // If NO common English word starts with `en_lower` (e.g. `igh` starts 0 English words!),
            // while `ar_word` IS a real Arabic word or valid Arabic prefix (e.g. `هلا`, `غير`, `ليش`, `مرح`, `الس`), flip immediately!
            if key_count >= 3
                && en_tier == 0
                && !has_en_prefix(&en_lower)
                && (ar_tier >= 2 || (has_ar_prefix(&ar_word) && ar_score >= 10))
                && (ar_score - en_score) >= 35
            {
                return Some(CorrectionDecision {
                    typed_char_count: en_word.chars().count(),
                    corrected_word: ar_word,
                    target_script: ActiveScript::Arabic,
                });
            }
            let has_ar_punct = en_word
                .chars()
                .any(|c| matches!(c, ';' | '[' | ']' | '`' | ',' | '/'));
            if has_ar_punct && ar_score >= 0 && (ar_score - en_score) >= 65 {
                return Some(CorrectionDecision {
                    typed_char_count: en_word.chars().count(),
                    corrected_word: ar_word,
                    target_script: ActiveScript::Arabic,
                });
            }
            if key_count >= 4 && en_score <= -25 && ar_score >= 5 && (ar_score - en_score) >= 75 {
                return Some(CorrectionDecision {
                    typed_char_count: en_word.chars().count(),
                    corrected_word: ar_word,
                    target_script: ActiveScript::Arabic,
                });
            }
        }
        ActiveScript::Arabic => {
            if ar_fuzzy >= 2 {
                return None;
            }
            // Instant 0ms Prefix-Impossibility trigger for Arabic -> English:
            // If NO common Arabic word starts with `ar_word` (and it's not a 1-letter Arabic typo),
            // while `en_lower` IS a real English word or valid English prefix (e.g. `اثمم`->"hell", `هنسف`->"ikst"/"inst", `حغفا`->"pyth"), flip immediately!
            if key_count >= 4
                && ar_tier == 0
                && !has_ar_prefix(&ar_word)
                && (en_tier >= 2 || (has_en_prefix(&en_lower) && en_score >= 10))
                && (en_score - ar_score) >= 45
            {
                return Some(CorrectionDecision {
                    typed_char_count: ar_word.chars().count(),
                    corrected_word: en_word,
                    target_script: ActiveScript::English,
                });
            }
            if ar_score <= -45 && en_score >= 10 && (en_score - ar_score) >= 75 {
                return Some(CorrectionDecision {
                    typed_char_count: ar_word.chars().count(),
                    corrected_word: en_word,
                    target_script: ActiveScript::English,
                });
            }
            if key_count >= 4 && ar_score <= -20 && en_score >= 15 && (en_score - ar_score) >= 65 {
                return Some(CorrectionDecision {
                    typed_char_count: ar_word.chars().count(),
                    corrected_word: en_word,
                    target_script: ActiveScript::English,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate_en_keys(keys: &str) -> Vec<MappedKey> {
        keys.chars()
            .filter_map(|ch| {
                let (vk, shift) = match ch {
                    'a'..='z' => (ch.to_ascii_uppercase() as u32, false),
                    'A'..='Z' => (ch as u32, true),
                    ';' => (0xBA, false),
                    '\'' => (0xDE, false),
                    ',' => (0xBC, false),
                    '.' => (0xBE, false),
                    '/' => (0xBF, false),
                    '[' => (0xDB, false),
                    ']' => (0xDD, false),
                    '`' => (0xC0, false),
                    _ => return None,
                };
                map_vk_to_bilingual(vk, shift)
            })
            .collect()
    }

    #[test]
    fn test_instagram_and_ikstagram_screenshot_case() {
        // Exact screenshot cases: `instagram` (هىسفشلقشة), `ikstagram` (هنسفشلقشة), `instgram` (هىسفلقشة), and `istgram` (هسفلقشة) without Space!
        for en_intended in ["instagram", "ikstagram", "instgram", "istgram"] {
            let strokes = simulate_en_keys(en_intended);
            let on_pause = evaluate_idle_pause_with_context(&strokes, ActiveScript::Arabic, 0);
            assert!(
                on_pause.is_some(),
                "Expected '{}' (هنسفشلقشة/هىسفشلقشة) to auto-correct on idle pause!",
                en_intended
            );
            assert_eq!(on_pause.unwrap().corrected_word, en_intended);

            // Even mid-paragraph (after 5 confirmed Arabic words!), `instagram` / `ikstagram` STILL flips!
            let in_ar_para = evaluate_idle_pause_with_context(&strokes, ActiveScript::Arabic, 5);
            assert!(
                in_ar_para.is_some(),
                "Expected '{}' to still flip even inside an Arabic paragraph!",
                en_intended
            );
        }
    }

    #[test]
    fn test_arabic_typos_never_flip_to_english() {
        // Real Arabic typos from user's own message:
        // "الملمه" = `hglgli` (typo for "الكلمه")
        // "يتعؤف"  = `djuct`  (typo for "يتعرف", 'c' next to 'v')
        // "فمابيتعؤف" = `tlhfdjuct`
        // "الملمه" at start of text (streak=0) AND inside paragraph (streak=4) MUST stay Arabic!
        for ar_typo_keys in ["hglgli", "djuct", "tlhfdjuct", ";jfjih"] {
            let strokes = simulate_en_keys(ar_typo_keys);
            for streak in [0, 3] {
                assert!(
                    evaluate_word_with_context(&strokes, ActiveScript::Arabic, streak).is_none(),
                    "Arabic typo (keys '{}') at streak={} must NEVER flip to English!",
                    ar_typo_keys,
                    streak
                );
                assert!(
                    evaluate_realtime_with_context(&strokes, ActiveScript::Arabic, streak).is_none(),
                    "Arabic typo (keys '{}') at streak={} must NEVER flip mid-word!",
                    ar_typo_keys,
                    streak
                );
            }
        }
    }

    #[test]
    fn test_standard_bidirectional_and_short_words() {
        // Specifically verify user's exact "igh" -> "هلا" case BOTH at 0ms realtime AND on Space/pause!
        let hala_strokes = simulate_en_keys("igh");
        let rt_hala = evaluate_realtime_with_context(&hala_strokes, ActiveScript::English, 0);
        assert!(
            rt_hala.is_some(),
            "Expected 'igh' to immediately flip to 'هلا' at 0ms on the 3rd keystroke!"
        );
        assert_eq!(rt_hala.unwrap().corrected_word, "هلا");

        for (en_keys, expected_ar) in [
            ("igh", "هلا"),
            ("hgsghl", "السلام"),
            ("hgt;vi", "الفكره"),
            ("ydv", "غير"),
            ("ayhgi", "شغاله"),
            ("gda", "ليش"),
            ("dukd", "يعني"),
            ("lk", "من"),
            ("td", "في"),
        ] {
            let strokes = simulate_en_keys(en_keys);
            let dec = evaluate_word_strokes(&strokes, ActiveScript::English).unwrap();
            assert_eq!(dec.corrected_word, expected_ar);
        }

        for word in ["hi", "ok", "no", "hello", "python", "book", "keyswitch"] {
            let strokes = simulate_en_keys(word);
            let dec = evaluate_word_strokes(&strokes, ActiveScript::Arabic).unwrap();
            assert_eq!(dec.corrected_word, word);
        }

        // Video 1 & Video 2 bilingual homograph tests:
        // 1) "high" = "اهلا" MUST NOT be treated as English-only (`is_strongly_confirmed_in_script == false`)
        //    and MUST be plausible in Arabic so typing "high ;dt;" converts the ENTIRE phrase to "اهلا كيفك"!
        let ahlan_strokes = simulate_en_keys("high");
        assert!(
            !is_strongly_confirmed_in_script(&ahlan_strokes, ActiveScript::English),
            "'high' ('اهلا') is bilingual and must stay in sentence_history for retroactive phrase correction!"
        );
        assert!(is_plausible_in_script(&ahlan_strokes, ActiveScript::Arabic));

        // 2) "اه" = "hi" MUST NOT be treated as Arabic-only (`is_strongly_confirmed_in_script == false`)
        //    and MUST be plausible in English so typing "اه صاخ" converts the ENTIRE phrase to "hi who"!
        let hi_strokes = simulate_en_keys("hi");
        assert!(
            !is_strongly_confirmed_in_script(&hi_strokes, ActiveScript::Arabic),
            "'اه' ('hi') is bilingual and must stay in sentence_history for retroactive phrase correction!"
        );
        assert!(is_plausible_in_script(&hi_strokes, ActiveScript::English));

        // Verify second words ("who" / "صاخ" and ";dt;" / "كيفك") trigger immediate realtime conversion!
        let who_strokes = simulate_en_keys("who");
        assert!(evaluate_realtime_with_context(&who_strokes, ActiveScript::Arabic, 0).is_some()
            || evaluate_word_with_context(&who_strokes, ActiveScript::Arabic, 0).is_some());
        let kayfak_strokes = simulate_en_keys(";dt;");
        assert!(evaluate_realtime_with_context(&kayfak_strokes[..2], ActiveScript::English, 0).is_some());
    }
}
