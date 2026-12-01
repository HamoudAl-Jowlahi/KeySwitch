import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const DATA_DIR = path.join("scripts", "data");
const OUT_PATH = path.join("assets", "ai_model.gz");

const AR_RE = /^[\u0621-\u064A]{2,24}$/;
const EN_RE = /^[a-z]{2,24}$/;

const EXTRA_AR_TOP = [
  "من", "في", "على", "الى", "عن", "مع", "هل", "ما", "لا", "نعم", "يا", "او", "ان", "ثم",
  "بل", "كل", "قد", "لم", "لن", "لو", "هو", "هي", "هم", "انا", "انت", "نحن", "هذا", "هذه",
  "الذي", "التي", "كيف", "متى", "اين", "ايش", "ليش", "وين", "كيفك", "وش", "عشان", "علشان",
  "يعني", "طيب", "تمام", "خلاص", "حلو", "جدا", "مرحبا", "اهلا", "هلا", "السلام", "عليكم",
  "ورحمة", "الله", "وبركاته", "الحمد", "لله", "ماشاء", "انشاء", "شكرا", "عفوا", "ممكن",
  "اكيد", "والله", "دحين", "الحين", "بكره", "اشتي", "نشتي", "تشتي", "يشتي", "ابغى", "اريد",
  "سوي", "اسوي", "نسوي", "صلح", "شغال", "شغالة", "شغاله", "مافيش", "فكرة", "فكره", "الفكرة",
  "الفكره", "تطبيق", "برنامج", "مشروع", "مشكلة", "مشكله", "كيبورد", "الكيبورد", "ويندوز",
  "ادمن", "مسؤول", "ذكاء", "اصطناعي", "داتاست", "نموذج", "النموذج", "تتبع", "لحظي", "ضغطة",
  "كلام", "تعديل", "اضافة", "حذف", "حفظ", "تحديث", "تشغيل", "ايقاف", "بحث", "اعدادات",
  "حمود", "صنعاء", "اليمن", "عدن", "السعودية", "الرياض", "بس", "صح", "غلط", "اهل", "اهلين",
];

const EXTRA_EN_TOP = [
  "hi", "ok", "no", "so", "go", "do", "to", "my", "me", "we", "he", "it", "is", "in", "on",
  "at", "by", "up", "if", "or", "as", "be", "am", "an", "us", "of", "ai", "ui", "the", "and",
  "for", "you", "are", "not", "yes", "hello", "world", "welcome", "thanks", "thank", "please",
  "sorry", "good", "great", "keyswitch", "tauri", "vscode", "visual", "studio", "photoshop",
  "autocad", "chrome", "whatsapp", "telegram", "discord", "github", "google", "youtube",
  "instagram", "facebook", "tiktok", "snapchat", "twitter", "linkedin", "reddit", "netflix",
  "spotify", "microsoft", "android", "iphone", "antigravity", "powershell", "terminal",
  "javascript", "typescript", "application", "development", "download", "upload", "browser",
  "chatgpt", "gemini", "claude", "openai", "python", "rust", "cargo", "nodejs", "react",
  "flutter", "laravel", "docker", "linux", "windows", "admin", "login", "password", "email",
  "dashboard", "refactor", "endpoint", "localhost", "dataset", "model", "config", "settings",
  "function", "return", "const", "struct", "async", "await", "import", "export", "console",
];

const AR_BLOCK_2 = new Set([
  "اه", "خن", "ىخ", "ةغ", "ةث", "سخ", "لخ", "يخ", "فخ", "صث", "اث", "هف", "هس", "هى",
  "خى", "عح", "خق", "شس", "شة", "شى", "عس", "خب", "شه", "عه",
]);
const EN_BLOCK_2 = new Set([
  "lk", "td", "lu", "ig", "lh", "gh", "dh", "il", "gl", "gk", "hk", "el", "fg", "fs", "wp", "hd", "uk",
]);

function normalizeAr(word) {
  let w = word.replace(/[أإآٱ]/g, "ا");
  if (w.length >= 3 && w.endsWith("ة")) {
    w = w.slice(0, -1) + "ه";
  }
  return w;
}

function loadFreqList(filePath, regex, isArabic, extraTop, block2) {
  const counts = new Map();
  const content = fs.readFileSync(filePath, "utf8");
  for (const line of content.split(/\r?\n/)) {
    const parts = line.trim().split(/\s+/);
    if (parts.length < 2) continue;
    const rawW = parts[0];
    const freq = Number.parseInt(parts[1], 10);
    if (!Number.isFinite(freq) || freq <= 0) continue;
    let w = isArabic ? rawW : rawW.toLowerCase();
    if (!regex.test(w)) continue;
    if (isArabic) w = normalizeAr(w);
    if (w.length === 2 && block2.has(w)) continue;
    counts.set(w, (counts.get(w) || 0) + freq);
  }

  let maxFreq = 1000000;
  for (const v of counts.values()) if (v > maxFreq) maxFreq = v;

  for (const raw of extraTop) {
    const w = isArabic ? normalizeAr(raw) : raw.toLowerCase();
    if (w.length === 2 && block2.has(w)) continue;
    const prev = counts.get(w) || 0;
    counts.set(w, Math.max(prev, Math.floor(maxFreq / 5)));
  }

  const sorted = [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 45000);
  return sorted;
}

function trainCharNgrams(sortedEntries, topTrigrams) {
  const unigrams = new Map();
  const bigrams = new Map();
  const trigrams = new Map();

  for (const [w, freq] of sortedEntries) {
    const weight = Math.log2(freq + 2.0);
    const chars = ["^", ...Array.from(w), "$"];
    for (const c of chars) {
      unigrams.set(c, (unigrams.get(c) || 0) + weight);
    }
    for (let i = 0; i < chars.length - 1; i++) {
      const bg = chars[i] + chars[i + 1];
      bigrams.set(bg, (bigrams.get(bg) || 0) + weight);
    }
    for (let i = 0; i < chars.length - 2; i++) {
      const tg = chars[i] + chars[i + 1] + chars[i + 2];
      trigrams.set(tg, (trigrams.get(tg) || 0) + weight);
    }
  }

  const bgScores = [];
  for (const [bg, cnt] of bigrams.entries()) {
    if (cnt < 2.0) continue;
    const firstChar = Array.from(bg)[0];
    const denom = (unigrams.get(firstChar) || 0) + 35.0;
    const score = Math.round(Math.log10((cnt + 0.5) / denom) * 100);
    bgScores.push([bg, score]);
  }

  const tgSorted = [...trigrams.entries()]
    .filter(([, cnt]) => cnt >= 3.0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, topTrigrams);

  const tgScores = [];
  for (const [tg, cnt] of tgSorted) {
    const chars = Array.from(tg);
    const prefix = chars[0] + chars[1];
    const denom = (bigrams.get(prefix) || 0) + 25.0;
    const score = Math.round(Math.log10((cnt + 0.25) / denom) * 100);
    tgScores.push([tg, score]);
  }

  return { bgScores, tgScores };
}

fs.mkdirSync("assets", { recursive: true });

const arSorted = loadFreqList(path.join(DATA_DIR, "ar_50k.txt"), AR_RE, true, EXTRA_AR_TOP, AR_BLOCK_2);
const enSorted = loadFreqList(path.join(DATA_DIR, "en_50k.txt"), EN_RE, false, EXTRA_EN_TOP, EN_BLOCK_2);

const arLm = trainCharNgrams(arSorted, 8500);
const enLm = trainCharNgrams(enSorted, 7500);

console.log(`Arabic:  ${arSorted.length} words, ${arLm.bgScores.length} bigrams, ${arLm.tgScores.length} trigrams`);
console.log(`English: ${enSorted.length} words, ${enLm.bgScores.length} bigrams, ${enLm.tgScores.length} trigrams`);

const lines = [
  "EN_WORDS",
  ...enSorted.map(([w]) => w),
  "---SECTION---",
  "AR_WORDS",
  ...arSorted.map(([w]) => w),
  "---SECTION---",
  "EN_BG",
  ...enLm.bgScores.map(([k, v]) => `${k}\t${v}`),
  "---SECTION---",
  "EN_TG",
  ...enLm.tgScores.map(([k, v]) => `${k}\t${v}`),
  "---SECTION---",
  "AR_BG",
  ...arLm.bgScores.map(([k, v]) => `${k}\t${v}`),
  "---SECTION---",
  "AR_TG",
  ...arLm.tgScores.map(([k, v]) => `${k}\t${v}`),
];

const rawBuf = Buffer.from(lines.join("\n"), "utf8");
const gzBuf = zlib.gzipSync(rawBuf, { level: 9 });
fs.writeFileSync(OUT_PATH, gzBuf);

console.log(`Saved ${OUT_PATH}: raw=${(rawBuf.length / 1024).toFixed(1)} KB -> compressed=${(gzBuf.length / 1024).toFixed(1)} KB`);
