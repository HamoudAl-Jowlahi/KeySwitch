const {invoke} = window.__TAURI__.core;
const {listen} = window.__TAURI__.event;
const $ = id => document.getElementById(id);
const dark = matchMedia("(prefers-color-scheme: dark)");
let en = false, flash = true;
async function preferences() {
  const p = await invoke("overlay_preferences");
  en = p.lang === "en";
  flash = p.flash;
  const root = document.documentElement;
  root.lang = p.lang;
  root.dir = en ? "ltr" : "rtl";
  root.dataset.theme = p.theme === "system" ? (dark.matches ? "dark" : "light") : p.theme;
  if ($("undo")) {
    $("undo").textContent = en ? "↶ Undo correction" : "↶ تراجع عن التصحيح";
  } else {
    document.body.className = p.position + " " + p.size;
    $("convert").textContent = en ? "Convert" : "تحويل";
    $("dismiss").textContent = en ? "Dismiss" : "تجاهل";
    $("protect").textContent = en ? "Remember" : "حفظ";
  }
}
preferences();
dark.onchange = preferences;
listen("preferences-changed", preferences);
if ($("undo")) {
  const button = $("undo");
  let sequence;
  listen("undo-ready", e => {
    sequence = e.payload;
    button.disabled = false;
    button.classList.remove("ready");
    void button.offsetWidth;
    button.classList.add("ready");
  }, {target:"undo"});
  button.onclick = async () => {
    if (sequence == null) return;
    button.disabled = true;
    await invoke("undo_correction",{sequence});
  };
} else {
  const card = document.querySelector("section");
  const target = {target:"alert"};
  listen("smart-alert-show", ({payload:p}) => {
    const lang = p.target_lang_ar === "العربية" ? "Arabic" : "English";
    $("heading").textContent = en ? "Switch to "+lang+"?" : "تحويل الكتابة إلى "+p.target_lang_ar+"؟";
    $("words").hidden = $("keys").hidden = card.hidden = false;
    $("typed").textContent = p.typed_preview;
    $("converted").textContent = p.converted_preview;
    if (flash && p.play_flash && !matchMedia("(prefers-reduced-motion: reduce)").matches)
      $("flash").animate([{boxShadow:"inset 0 0 100px #6753ee88"},{boxShadow:"inset 0 0 0 transparent"}],380);
  }, target);
  listen("smart-memory-saved", ({payload:p}) => {
    $("words").hidden = $("keys").hidden = true;
    $("heading").textContent = (en ? (p.auto_learned ? "Learned " : "Saved ") : (p.auto_learned ? "تعلّمت " : "حُفظت "))+"«"+p.word+"»";
    card.hidden = false;
  }, target);
  listen("smart-alert-hide", () => {card.hidden = true;}, target);
}
