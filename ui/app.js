const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const I18N = {
  ar: {
    statusActive: "مفعّل",
    statusPaused: "متوقف مؤقتاً",
    filterAll: "الكل",
    empty: "لا توجد تطبيقات مطابقة للبحث.",
    footerHint: "عند إغلاق النافذة (×)، يستمر KeySwitch بالعمل في الخلفية من شريط المهام (System Tray).",
    settingStartup: "التشغيل التلقائي مع ويندوز",
    settingMinimized: "البدء مصغّراً في الخلفية",
    defaultOption: "افتراضي",
    clearMemoryBtn: "مسح الكل",
    memoryEmpty: "لا توجد كلمات محفوظة في الذاكرة الذكية بعد.",
    memoryNoMatches: "لا توجد كلمات مطابقة للبحث.",
    memoryWordAdded: (w) => `تمت إضافة "${w}" إلى الذاكرة الذكية ✓`,
    memoryWordUpdated: (w) => `تم تعديل الكلمة إلى "${w}" ✓`,
    memoryWordDeleted: (w) => `تم حذف "${w}" من الذاكرة`,
    memoryStatusLocked: "مثبّتة 🔒",
    memoryStatusLearning: "قيد التعلّم",
    memoryClearedToast: "تم مسح الكلمات المحفوظة في الذاكرة الذكية",
    confirmClearMemory: "هل تريد حذف كل الكلمات المحفوظة في الذاكرة الذكية؟",
    confirmDelete: "حذف",
    cancelAction: "إلغاء",
    checkingUpdates: "جاري التحقق من وجود تحديثات...",
    upToDateToast: (v) => `أنت على أحدث إصدار بالفعل (v${v}) ✓`,
    justUpdatedToast: (v) => `🎉 تم تحديث KeySwitch بنجاح إلى الإصدار v${v}!`,
    topUpdateLabel: (v) => `تحديث متوفر v${v}`,
    updateCardHeading: (v) => `تحديث جديد متوفر — v${v}`,
    updateVerCompare: (cur, next) => `الإصدار الحالي v${cur} ← الجديد v${next}`,
    whatsNewLabel: "ما الجديد في هذا الإصدار:",
    updateAndRestartBtn: "التحديث وإعادة التشغيل الآن",
    updateLaterBtn: "لاحقاً",
    downloadingUpdate: "جاري تحميل التحديث من GitHub...",
    installingUpdate: "اكتمل التحميل! جاري التثبيت وإعادة التشغيل...",
    ruleSaved: (name, lang) => `تم ضبط ${name} ← ${lang}`,
    ruleCleared: (name) => `تمت إعادة ${name} للوضع الافتراضي`,
    refreshed: "تم تحديث قائمة التطبيقات",
    addedCustom: (name) => `تمت إضافة ${name} بنجاح`,
  },
  en: {
    statusActive: "Active",
    statusPaused: "Paused",
    filterAll: "All",
    empty: "No matching applications found.",
    footerHint: "Closing this window minimizes KeySwitch to the System Tray so it keeps running in the background.",
    settingStartup: "Start with Windows",
    settingMinimized: "Start minimized to Tray",
    defaultOption: "Default",
    clearMemoryBtn: "Clear All",
    memoryEmpty: "No saved words in Smart Memory yet.",
    memoryNoMatches: "No matching words found.",
    memoryWordAdded: (w) => `Added "${w}" to Smart Memory ✓`,
    memoryWordUpdated: (w) => `Updated word to "${w}" ✓`,
    memoryWordDeleted: (w) => `Deleted "${w}" from Smart Memory`,
    memoryStatusLocked: "Pinned 🔒",
    memoryStatusLearning: "Learning",
    memoryClearedToast: "Cleared learned words from Smart Memory",
    confirmClearMemory: "Delete all words saved in Smart Memory?",
    confirmDelete: "Delete",
    cancelAction: "Cancel",
    checkingUpdates: "Checking GitHub for updates...",
    upToDateToast: (v) => `You are already on the latest version (v${v}) ✓`,
    justUpdatedToast: (v) => `🎉 Successfully updated KeySwitch to v${v}!`,
    topUpdateLabel: (v) => `Update v${v}`,
    updateCardHeading: (v) => `New Update Available — v${v}`,
    updateVerCompare: (cur, next) => `Current v${cur} → Latest v${next}`,
    whatsNewLabel: "What's New in This Release:",
    updateAndRestartBtn: "Update & Restart Now",
    updateLaterBtn: "Later",
    downloadingUpdate: "Downloading update from GitHub...",
    installingUpdate: "Download complete! Installing & restarting...",
    ruleSaved: (name, lang) => `Set ${name} → ${lang}`,
    ruleCleared: (name) => `Reset ${name} to default`,
    refreshed: "Application list refreshed",
    addedCustom: (name) => `Added ${name}`,
  },
};

let state = {
  settings: {
    enabled: true,
    smart_alert_mode: false,
    start_with_windows: false,
    start_minimized: false,
    default_hkl: null,
    ui_lang: "ar",
  },
  layouts: [],
  apps: [],
  filter: "all",
  search: "",
  activeWindow: null,
  smartMemoryCount: 0,
  smartMemoryEntries: [],
  memorySearch: "",
  memoryFilter: "all",
  memoryEditingKey: null,
  appVersion: "1.2.0",
  availableUpdate: null,
  isUpdating: false,
};

function t(key) {
  const lang = state.settings.ui_lang === "en" ? "en" : "ar";
  return I18N[lang][key] ?? key;
}

function showToast(msg) {
  const container = document.getElementById("toastContainer");
  const el = document.createElement("div");
  el.className = "toast";
  el.textContent = msg;
  container.appendChild(el);
  setTimeout(() => el.remove(), 2600);
}

const $ = id => document.getElementById(id);
const each = (selector, fn) => document.querySelectorAll(selector).forEach(fn);
const tr = text => text.split("|")[state.settings.ui_lang === "en" ? 1 : 0];
const paths = {
  apps:"M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  book:"M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14",
  stats:"M4 20V10h3v10zM11 20V4h3v16zM18 20v-7h3v7z",
  settings:"M3 6h4m4 0h10M3 12h11m4 0h3M3 18h4m4 0h10M7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0M14 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0M7 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
  world:"M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0h20M12 2q-8 10 0 20 8-10 0-20",
  refresh:"M20 10A8 8 0 1 0 19 16M20 4v6h-6",
  plus:"M12 4v16M4 12h16",switch:"M3 8h17l-5-5M21 16H4l5 5",
  bell:"M5 10a7 7 0 0 1 14 0q0 5 2 7H3q2-2 2-7M10 20q2 3 4 0",
  stars:"M10 4Q9 12 2 13q7 1 8 9 1-8 8-9-7-1-8-9M19 2v6m-3-3h6",
  undo:"M8 4 3 9l5 5M3 9h11q7 0 7 6t-7 6",
  clock:"M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M12 6v6l4 2"
};
each("[data-icon]", i => {
  i.setAttribute("aria-hidden","true");
  i.innerHTML = '<svg viewBox="0 0 24 24"><path d="'+paths[i.dataset.icon]+'"/></svg>';
});

const isExcluded = exe => state.settings.excluded_apps.some(x => x.toLowerCase() === exe.toLowerCase());
const mode = () => state.settings.smart_alert_mode ? "alert" : state.settings.default_hkl === "AI" ? "auto" : "switch";
const fallback = () => state.settings.default_hkl === "AI" ? state.settings.fallback_layout : state.settings.default_hkl;
const aiLabel = () => tr("تصحيح تلقائي|Auto-correct");
function languageOptions(select, value, perApp) {
  select.replaceChildren(new Option(perApp ? t("defaultOption") : tr("إبقاء اللغة الحالية|Keep current language"), ""));
  if (perApp) select.add(new Option(aiLabel(),"AI"));
  for (const item of state.layouts) select.add(new Option(item.friendly_name,item.hkl));
  if (value && !Array.from(select.options).some(o => o.value === value))
    select.add(new Option(tr("لغة غير متاحة|Unavailable layout"),value));
  select.value = value || "";
}
function applyLanguage() {
  const en = state.settings.ui_lang === "en";
  document.documentElement.lang = en ? "en" : "ar";
  document.documentElement.dir = en ? "ltr" : "rtl";
  applyTheme();
  each("[data-t]", el => el.textContent = tr(el.dataset.t));
  each("[data-i18n]", el => el.textContent = t(el.dataset.i18n));
  each("[data-placeholder]", el => el.placeholder = tr(el.dataset.placeholder));
  each("[data-label],[data-placeholder]", el => {
    el.title = tr(el.dataset.label || el.dataset.placeholder);
    el.setAttribute("aria-label", el.title);
  });
  $("lang").lastElementChild.textContent = en ? "العربية" : "English";
  $("dismissUpdateCardBtn").title = t("updateLaterBtn");
  $("status").textContent = t(state.settings.enabled ? "statusActive" : "statusPaused");
  each("input[type=checkbox],#theme,#alert_position,#alert_size,#sensitivity", el => {
    el[el.type === "checkbox" ? "checked" : "value"] = state.settings[el.id];
  });
  $("sensitivityCopy").replaceChildren(...Array.from($("sensitivity").options,o => o.cloneNode(true)));
  $("sensitivityCopy").value = state.settings.sensitivity;
  $("sensitivityHint").textContent = $("sensitivity").title = tr({
    low:"انتظار أطول واقتراحات أقل للكلمات الملتبسة|Longer pauses and fewer ambiguous suggestions",
    balanced:"توازن بين سرعة الاستجابة وسياق الكتابة|Balances response speed with typing context",
    high:"استجابة أسرع قد تزيد التصحيحات الخاطئة|Faster detection may cause more false positives"
  }[state.settings.sensitivity]);
  languageOptions($("defaultLayout"),fallback(),false);
  $("preview").className = state.settings.alert_position+" "+state.settings.alert_size;
  each("[data-mode]", el => el.setAttribute("aria-pressed",el.dataset.mode === mode()));
  renderApps();
  renderStats();
  renderSmartMemoryUI();
  renderMemoryModalList();
  renderUpdateUI(false);
}
let pendingSave = Promise.resolve();
function changeSettings(makePatch) {
  pendingSave = pendingSave.then(async () => {
    const patch = makePatch();
    try {
      state.settings = await invoke("update_settings",{settings:{...state.settings,...patch}});
    } catch (err) { showToast(String(err)); }
    applyLanguage();
  });
  return pendingSave;
}
each("input[type=checkbox],#theme,#alert_position,#alert_size,#sensitivity,#sensitivityCopy,#defaultLayout", el => {
  el.onchange = () => {
    const value = el.type === "checkbox" ? el.checked : el.value || null;
    changeSettings(() => {
      if (el.id === "defaultLayout") return state.settings.default_hkl === "AI" ? {fallback_layout:value} : {default_hkl:value};
      return {[el.id === "sensitivityCopy" ? "sensitivity" : el.id]:value};
    });
  };
});
$("lang").onclick = () => changeSettings(() => ({ui_lang:state.settings.ui_lang === "en" ? "ar" : "en"}));
each("[data-mode]", btn => btn.onclick = () => changeSettings(() => ({
  smart_alert_mode:btn.dataset.mode === "alert",
  default_hkl:btn.dataset.mode === "auto" ? "AI" : fallback(),
  fallback_layout:btn.dataset.mode === "auto" ? fallback() : null
})));

function appIcon(app) {
  const box = document.createElement("div");
  box.className = "icon";
  if (app?.icon_base64) {
    const img = new Image();
    img.src = app.icon_base64;
    img.alt = "";
    box.append(img);
  } else box.textContent = app?.name?.[0]?.toUpperCase() || "K";
  return box;
}
function renderActiveWindow() {
  const exe = state.activeWindow?.exe_name;
  const app = state.apps.find(a => a.exe_name === exe);
  $("liveIcon").replaceChildren(appIcon(app));
  $("liveApp").textContent = app?.name || exe || tr("افتح تطبيقًا للبدء|Open an app to start");
  const target = app?.target_hkl || state.settings.default_hkl;
  $("liveRule").textContent = !exe ? "—" : isExcluded(exe) ? tr("مستثنى|Excluded") :
    !state.settings.enabled ? t("statusPaused") : mode() === "alert" ? tr("تنبيه ذكي|Smart alert") :
    target === "AI" ? aiLabel() : state.layouts.find(l => l.hkl === target)?.friendly_name || tr("بدون تغيير|Unchanged");
  refreshLanguage();
}
async function refreshLanguage() {
  if (document.hidden || $("apps").hidden) return;
  const id = await invoke("current_layout").catch(() => null);
  $("liveLanguage").textContent = state.layouts.find(l => l.primary_lang_id === id)?.friendly_name || "—";
}

function renderApps() {
  renderActiveWindow();
  const apps = state.apps.slice();
  for (const name of state.settings.excluded_apps) {
    if (!apps.some(a => a.exe_name.toLowerCase() === name.toLowerCase()))
      apps.push({name,exe_name:name});
  }
  const groups = {
    all:apps, configured:apps.filter(a => a.target_hkl && !isExcluded(a.exe_name)),
    running:apps.filter(a => a.is_running), excluded:apps.filter(a => isExcluded(a.exe_name))
  };
  each("[data-filter]", b => {
    const key = b.dataset.filter;
    b.textContent = tr({all:"الكل|All",configured:"مضبوطة|Rules",running:"تعمل الآن|Running",excluded:"مستثناة|Excluded"}[key])+" "+groups[key].length;
    b.classList.toggle("active", key === state.filter);
    b.setAttribute("aria-pressed",key === state.filter);
  });
  const fragment = document.createDocumentFragment();
  for (const app of groups[state.filter]) {
    const exe = app.exe_name;
    if (!(app.name+" "+exe).toLowerCase().includes(state.search)) continue;
    const excluded = isExcluded(exe);
    const row = document.createElement("div");
    row.className = "row"+(excluded?" excluded":"");
    row.innerHTML = '<div class="grow"><strong dir="auto"></strong><small dir="ltr"></small></div><select></select><button></button>';
    row.prepend(appIcon(app));
    row.querySelector("strong").textContent = app.name;
    row.querySelector("small").textContent = exe;
    row.querySelector(".grow").title = app.exe_path || exe;
    if (app.is_running) row.querySelector(".icon").classList.add("running");
    const sel = row.querySelector("select");
    languageOptions(sel,app.target_hkl,true);
    sel.disabled = excluded;
    sel.setAttribute("aria-label",tr("قاعدة |Rule for ")+app.name);
    sel.onchange = () => handleSetRule(app,sel.value === "AI" ? {hkl:"AI",friendly_name:aiLabel()} : state.layouts.find(l => l.hkl === sel.value));
    const btn = row.querySelector("button");
    btn.textContent = excluded ? tr("استعادة|Restore") : tr("استثناء|Exclude");
    btn.title = (excluded ? tr("إعادة تفعيل |Restore ") : tr("إيقاف التبديل والتصحيح والتنبيهات لكل ملف باسم |Disable switching, alerts and correction for every file named "))+exe;
    btn.setAttribute("aria-label",btn.textContent+" "+exe);
    btn.onclick = () => changeSettings(() => ({
      excluded_apps:excluded ? state.settings.excluded_apps.filter(x => x.toLowerCase() !== exe.toLowerCase()) :
        [...new Set([...state.settings.excluded_apps,exe])]
    }));
    fragment.append(row);
  }
  if (!fragment.childElementCount) {
    const empty = document.createElement("p");
    empty.textContent = state.filter === "excluded" && !state.search ? tr("لا توجد استثناءات. اختر «استثناء» بجوار أي تطبيق.|Select Exclude next to an app to add it here.") : t("empty");
    fragment.append(empty);
  }
  $("appsList").replaceChildren(fragment);
}
$("search").oninput = e => {state.search=e.target.value.trim().toLowerCase();renderApps();};
each("[data-filter]",btn => btn.onclick = () => {state.filter=btn.dataset.filter;renderApps();$("appsList").scrollTop=0;});
$("refreshBtn").onclick = refreshApps;
$("addCustomBtn").onclick = addCustomApp;
function renderStats() {
  const usage = state.usage;
  const total = usage.automatic + usage.confirmed;
  $("total").textContent = total;
  for(const key of ["automatic","confirmed","undone"]) $(key).textContent = usage[key];
  $("autoBar").max = $("confirmBar").max = total || 1;
  $("autoBar").value = usage.automatic;
  $("confirmBar").value = usage.confirmed;
  const seconds = Math.round(usage.characters/4);
  $("saved").textContent = seconds < 60 ? seconds+tr(" ث| sec") : Math.round(seconds/60)+tr(" د| min");
}
function renderSmartMemoryUI() {
  $("count").textContent = state.smartMemoryCount;
  $("count").title = tr("الكلمات المثبّتة|Protected words");
}
async function loadWords() {
  try {syncSmartMemoryEntries(await invoke("get_smart_memory_entries"));}
  catch(err) {showToast(String(err));}
}
each("[data-page]",btn => btn.onclick = () => {
  each("[data-page]",item => item.classList.toggle("active",item === btn));
  each("main section",section => section.hidden = section.id !== btn.dataset.page);
  if (!$("memory").hidden) loadWords();
  if (!$("apps").hidden) refreshLanguage();
});

async function handleSetRule(app, layout) {
  const newHkl = layout ? layout.hkl : null;
  try {
    await invoke("set_app_rule", {
      name: app.name,
      exeName: app.exe_name,
      exePath: app.exe_path,
      targetHkl: newHkl,
      isCustom: app.is_custom,
    });
    app.target_hkl = newHkl;
    renderStats();
    renderApps();
    if (layout) {
      showToast(t("ruleSaved")(app.name, layout.friendly_name));
    } else {
      showToast(t("ruleCleared")(app.name));
    }
  } catch (err) {
    renderApps();
    showToast(`Error: ${err}`);
  }
}

async function refreshApps() {
  try {
    state.apps = await invoke("scan_apps");
    renderStats();
    renderApps();
    showToast(t("refreshed"));
  } catch (err) {
    showToast(`Error: ${err}`);
  }
}

async function addCustomApp() {
  try {
    const selected = await window.__TAURI__.dialog.open({
      multiple: false,
      filters: [{ name: "Windows Executables", extensions: ["exe"] }],
    });
    if (!selected) return;
    const exePath = typeof selected === "string" ? selected : selected.path;
    if (!exePath) return;

    const entry = await invoke("add_custom_app", {
      exePath,
      targetHkl: null,
    });

    // Replace or prepend in list
    const idx = state.apps.findIndex((a) => a.exe_name === entry.exe_name);
    if (idx >= 0) {
      entry.target_hkl = state.apps.splice(idx, 1)[0].target_hkl;
    }
    state.apps.unshift(entry);
    state.search = $('search').value = '';
    state.filter = 'all';
    $('appsList').scrollTop = 0;
    renderStats();
    renderApps();
    showToast(t("addedCustom")(entry.name));
  } catch (err) {
    showToast(`Error: ${err}`);
  }
}

async function bootstrap() {
  try {
    const payload = await invoke("get_initial_state");
    state.appVersion = payload.app_version || "1.1.0";
    state.settings = payload.settings;
    state.usage = payload.usage;
    $("aboutVersion").textContent = "v"+state.appVersion;
    $("publisher").textContent = payload.store_build ? "HamoudKJ.Dev" : "Hamoud Al-Jowlahi";
    $("checkUpdateManualBtn").hidden = payload.store_build;
    $("storeUpdates").hidden = !payload.store_build;
    state.layouts = payload.layouts;
    state.apps = payload.apps;
    state.activeWindow = payload.active_window;
    state.isAdmin = Boolean(payload.is_admin);
    state.smartMemoryCount = payload.smart_memory_count || 0;
    state.availableUpdate = payload.available_update || null;

    document.getElementById("versionBadge").textContent = `v${state.appVersion}`;
    document.getElementById("adminBadge").hidden = !state.isAdmin;

    renderStats();
    applyLanguage();
    await invoke("dashboard_ready");
    setInterval(refreshLanguage,1000);

    if (payload.just_updated_to) {
      showToast(t("justUpdatedToast")(payload.just_updated_to));
    }
    if (state.availableUpdate) {
      renderUpdateUI(true);
    }
  } catch (err) {
    const message = document.createElement("div");
    message.className = "empty-state";
    message.textContent = `Error: ${err}`;
    document.getElementById("appsList").replaceChildren(message);
  }

  // Listen to live active window updates from Rust Win32 hook
  await listen("active-window-changed", (event) => {
    state.activeWindow = event.payload;
    renderActiveWindow();
  });

  await listen('usage-updated', e => {state.usage=e.payload;renderStats();}, {target:'main'});
  // Listen to Tray toggle updates
  await listen("settings-updated", (event) => {
    state.settings = event.payload;
    applyLanguage();
  });

  // Listen to Smart Memory learning updates
  await listen("smart-memory-updated", (event) => {
    state.smartMemoryCount = Number(event.payload) || 0;
    renderSmartMemoryUI();
    if (!$('memory').hidden && !state.memoryEditingKey) loadWords();
  });

  // Listen to automatic GitHub Release update notifications
  await listen("update-available", (event) => {
    state.availableUpdate = event.payload;
    renderUpdateUI(true);
  });
  await listen("update-unavailable", () => {
    state.availableUpdate = null;
    renderUpdateUI(false);
  });

  // Listen to live self-update download progress
  await listen("update-download-progress", (event) => {
    const p = event.payload;
    const progWrap = document.getElementById("updateProgressWrap");
    const actionsRow = document.getElementById("updateActionsRow");
    const fillEl = document.getElementById("updateProgressFill");
    const pctEl = document.getElementById("updateProgressPct");
    const statusEl = document.getElementById("updateProgressStatus");

    progWrap.hidden = false;
    actionsRow.hidden = true;
    fillEl.style.width = `${p.percent}%`;
    pctEl.textContent = `${p.percent}%`;
    statusEl.textContent =
      p.status === "installing" ? t("installingUpdate") : t("downloadingUpdate");
  });
}

function formatCleanReleaseNotes(md) {
  return (md || "")
    .replace(/^#{1,4}\s*/gm, "✦ ")
    .replace(/\*\*(.*?)\*\*/g, "$1")
    .trim();
}

function renderUpdateUI(openCard = true) {
  const info = state.availableUpdate;
  const topBtn = document.getElementById("topUpdateBtn");
  const card = document.getElementById("vscodeUpdateCard");
  if (!info) {
    topBtn.hidden = true;
    card.hidden = true;
    return;
  }

  topBtn.hidden = false;
  document.getElementById("topUpdateText").textContent = t("topUpdateLabel")(
    info.latest_version
  );
  document.getElementById("updateCardTitle").textContent = t(
    "updateCardHeading"
  )(info.latest_version);
  document.getElementById("updateCardVerSub").textContent = t(
    "updateVerCompare"
  )(info.current_version, info.latest_version);
  document.getElementById("updateNotesBox").textContent =
    formatCleanReleaseNotes(info.release_notes);

  if (openCard) {
    card.hidden = false;
  }
}
function syncSmartMemoryEntries(entries) {
  state.smartMemoryEntries = Array.isArray(entries) ? entries : [];
  state.smartMemoryCount = state.smartMemoryEntries.filter((e) => e.locked).length;
  renderSmartMemoryUI();
  renderMemoryModalList();
}

function renderMemoryModalList() {
  const listEl = document.getElementById("memoryWordsList");
  const countEl = document.getElementById("memoryModalCount");
  if (!listEl) return;

  const all = state.smartMemoryEntries || [];
  if (countEl) countEl.textContent = all.length;

  const q = (state.memorySearch || "").trim().toLowerCase();
  const filtered = all.filter((item) => {
    if (state.memoryFilter !== "all" && item.script !== state.memoryFilter) return false;
    if (q && !item.word.toLowerCase().includes(q)) return false;
    return true;
  });

  listEl.innerHTML = "";
  if (all.length === 0) {
    const empty = document.createElement("div");
    empty.className = "memory-empty";
    empty.textContent = t("memoryEmpty");
    listEl.appendChild(empty);
    return;
  }
  if (filtered.length === 0) {
    const empty = document.createElement("div");
    empty.className = "memory-empty";
    empty.textContent = t("memoryNoMatches");
    listEl.appendChild(empty);
    return;
  }

  const frag = document.createDocumentFragment();
  filtered.forEach((item) => {
    const row = document.createElement("div");
    row.className = "memory-item-row";

    if (state.memoryEditingKey === item.key) {
      const editInput = document.createElement("input");
      editInput.type = "text";
      editInput.className = "memory-edit-input";
      editInput.value = item.word;

      const saveBtn = document.createElement("button");
      saveBtn.type = "button";
      saveBtn.className = "memory-action-btn save";
      saveBtn.textContent = tr("حفظ|Save");

      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "memory-action-btn";
      cancelBtn.textContent = t("cancelAction");

      const commitEdit = async () => {
        const nextWord = editInput.value.trim();
        if (!nextWord) return;
        try {
          const entries = await invoke("update_smart_memory_word", {
            oldKey: item.key,
            newWord: nextWord,
            script: null,
          });
          state.memoryEditingKey = null;
          syncSmartMemoryEntries(entries);
          showToast(t("memoryWordUpdated")(nextWord));
        } catch (err) {
          showToast(`${err}`);
        }
      };

      saveBtn.addEventListener("click", commitEdit);
      cancelBtn.addEventListener("click", () => {
        state.memoryEditingKey = null;
        renderMemoryModalList();
      });
      editInput.addEventListener("keydown", (ev) => {
        if (ev.key === "Enter") commitEdit();
        if (ev.key === "Escape") {
          state.memoryEditingKey = null;
          renderMemoryModalList();
        }
      });

      const actions = document.createElement("div");
      actions.className = "memory-item-actions";
      actions.appendChild(saveBtn);
      actions.appendChild(cancelBtn);

      row.appendChild(editInput);
      row.appendChild(actions);
      setTimeout(() => editInput.focus(), 0);
    } else {
      const main = document.createElement("div");
      main.className = "memory-item-main";

      const wordEl = document.createElement("span");
      wordEl.className = "memory-word-text";
      wordEl.textContent = item.word;

      const langEl = document.createElement("span");
      langEl.className = `memory-lang-tag ${item.script === "ar" ? "ar" : "en"}`;
      langEl.textContent = item.script === "ar" ? "عربي" : "EN";

      const statusEl = document.createElement("span");
      statusEl.className = "memory-status-tag";
      statusEl.textContent = item.locked
        ? t("memoryStatusLocked")
        : `${t("memoryStatusLearning")} (${item.confidence}%)`;

      main.appendChild(wordEl);
      main.appendChild(langEl);
      main.appendChild(statusEl);

      const editBtn = document.createElement("button");
      editBtn.type = "button";
      editBtn.className = "memory-action-btn";
      editBtn.textContent = tr("تعديل|Edit");
      editBtn.addEventListener("click", () => {
        state.memoryEditingKey = item.key;
        renderMemoryModalList();
      });

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "memory-action-btn delete";
      delBtn.textContent = tr("حذف|Delete");
      delBtn.addEventListener("click", async () => {
        try {
          const entries = await invoke("delete_smart_memory_word", {
            key: item.key,
          });
          syncSmartMemoryEntries(entries);
          showToast(t("memoryWordDeleted")(item.word));
        } catch (err) {
          showToast(`Error: ${err}`);
        }
      });

      const actions = document.createElement("div");
      actions.className = "memory-item-actions";
      actions.appendChild(editBtn);
      actions.appendChild(delBtn);

      row.appendChild(main);
      row.appendChild(actions);
    }

    frag.appendChild(row);
  });
  listEl.appendChild(frag);
}

async function handleAddMemoryWord() {
  const input = document.getElementById("memoryAddInput");
  const scriptSel = document.getElementById("memoryAddScript");
  const raw = input.value.trim();
  if (!raw) return;
  const scriptVal = scriptSel.value === "auto" ? null : scriptSel.value;
  try {
    const entries = await invoke("add_smart_memory_word", {
      word: raw,
      script: scriptVal,
    });
    input.value = "";
    syncSmartMemoryEntries(entries);
    showToast(t("memoryWordAdded")(raw));
  } catch (err) {
    showToast(`${err}`);
  }
}

document.getElementById("memoryAddBtn").addEventListener("click", handleAddMemoryWord);
document.getElementById("memoryAddInput").addEventListener("keydown", (e) => {
  if (e.key === "Enter") handleAddMemoryWord();
});
document.getElementById("memorySearchInput").addEventListener("input", (e) => {
  state.memorySearch = e.target.value;
  renderMemoryModalList();
});
document.querySelectorAll("[data-mem-filter]").forEach((btn) => {
  btn.addEventListener("click", () => {
    document
      .querySelectorAll("[data-mem-filter]")
      .forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    state.memoryFilter = btn.getAttribute("data-mem-filter");
    renderMemoryModalList();
  });
});
async function clearSmartMemory(event) {
  const button = event.currentTarget;
  button.disabled = true;
  try {
    const confirmed = await window.__TAURI__.dialog.ask(t("confirmClearMemory"), {
      title: "KeySwitch",
      kind: "warning",
      okLabel: t("confirmDelete"),
      cancelLabel: t("cancelAction"),
    });
    if (!confirmed) return;
    await invoke("clear_smart_memory");
    syncSmartMemoryEntries([]);
    showToast(t("memoryClearedToast"));
  } catch (err) {
    showToast(`Error: ${err}`);
  } finally {
    button.disabled = false;
  }
}
document.getElementById("memoryClearAllBtn").addEventListener("click", clearSmartMemory);
document.getElementById("topUpdateBtn").addEventListener("click", () => {
  renderUpdateUI(true);
});

document.getElementById("dismissUpdateCardBtn").addEventListener("click", () => {
  if (!state.isUpdating) {
    document.getElementById("vscodeUpdateCard").hidden = true;
  }
});

document.getElementById("updateLaterBtn").addEventListener("click", () => {
  if (!state.isUpdating) {
    document.getElementById("vscodeUpdateCard").hidden = true;
  }
});

document
  .getElementById("installUpdateNowBtn")
  .addEventListener("click", async () => {
    if (state.isUpdating) return;
    state.isUpdating = true;
    document.getElementById("updateProgressWrap").hidden = false;
    document.getElementById("updateActionsRow").hidden = true;
    try {
      await invoke("install_update");
    } catch (err) {
      state.isUpdating = false;
      document.getElementById("updateProgressWrap").hidden = true;
      document.getElementById("updateActionsRow").hidden = false;
      showToast(`Error: ${err}`);
    }
  });

document
  .getElementById("checkUpdateManualBtn")
  .addEventListener("click", async () => {
    showToast(t("checkingUpdates"));
    try {
      const info = await invoke("check_for_updates");
      if (info) {
        state.availableUpdate = info;

        renderUpdateUI(true);
      } else {
        state.availableUpdate = null;
        renderUpdateUI(false);
        showToast(t("upToDateToast")(state.appVersion));
      }
    } catch (err) {
      showToast(`${err}`);
    }
  });

const systemDark = matchMedia("(prefers-color-scheme: dark)");
function applyTheme() {
  const theme = state.settings.theme;
  document.documentElement.dataset.theme = theme === "system" ? (systemDark.matches ? "dark" : "light") : theme;
}
systemDark.onchange = applyTheme;
bootstrap();
