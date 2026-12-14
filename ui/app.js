const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const I18N = {
  ar: {
    subtitle: "نظام تبديل لغة الكيبورد الذكي",
    waitingWindow: "في انتظار التنقل بين التطبيقات...",
    statusActive: "مفعّل",
    statusPaused: "متوقف مؤقتاً",
    statTotal: "إجمالي التطبيقات",
    statConfigured: "تطبيقات مضبوطة",
    statRunning: "تعمل الآن",
    statLayouts: "لغات الكيبورد المثبّتة",
    searchPlaceholder: "ابحث عن تطبيق... (مثال: Visual Studio, Photoshop, AutoCAD)",
    filterAll: "الكل",
    filterConfigured: "المضبوطة",
    filterRunning: "الجارية الآن",
    addCustom: "إضافة تطبيق (.exe)",
    refresh: "تحديث",
    loading: "جاري فحص التطبيقات المثبّتة...",
    empty: "لا توجد تطبيقات مطابقة للبحث.",
    footerHint: "عند إغلاق النافذة (×)، يستمر KeySwitch بالعمل في الخلفية من شريط المهام (System Tray).",
    settingsTitle: "إعدادات KeySwitch",
    settingStartup: "التشغيل التلقائي مع ويندوز",
    settingStartupDesc: "تشغيل التطبيق تلقائياً عند تسجيل الدخول إلى Windows",
    settingMinimized: "البدء مصغّراً في الخلفية",
    settingMinimizedDesc: "إخفاء لوحة التحكم عند التشغيل والبقاء في شريط المهام",
    settingDefaultLang: "التطبيقات غير المضبوطة",
    settingDefaultLangDesc: "ماذا يحدث عند الانتقال لتطبيق ليس له قاعدة محددة",
    keepCurrent: "الإبقاء على آخر لغة (بدون تغيير)",
    adminNoteTitle: "صلاحيات المدير (Administrator):",
    adminNoteDesc: "يعمل KeySwitch تلقائياً بصلاحيات المسؤول عند فتحه ليدعم جميع البرامج (بما فيها تطبيقات الأدمن مثل Visual Studio و AutoCAD) وليكتشف كافة التطبيقات المثبّتة.",
    adminBadge: "مسؤول",
    save: "حفظ الإعدادات",
    defaultOption: "افتراضي",
    aiOption: "✨ ذكاء اصطناعي",
    smartAlertTitle: "وضع التنبيه الذكي",
    smartAlertBadge: "الأهم · يطبّق على كل البرامج",
    smartAlertOn: "مفعّل الآن على كل البرامج",
    smartAlertOff: "غير مفعّل",
    smartAlertDesc:
      "يكتشف لحظياً الكتابة غير المفهومة بالكيبورد الخطأ ويعرض تنبيهاً زجاجياً: اضغط Enter ↵ للتحويل، أو Space للإلغاء، أو انقر Shift ⇧ لحفظ الكلمة في الذاكرة الذكية نهائياً.",
    smartAlertEnabledToast:
      "🔔 تم تفعيل وضع التنبيه الذكي على جميع برامج النظام!",
    smartAlertDisabledToast: "تم إيقاف وضع التنبيه الذكي",
    smartMemoryActivePill: "🧠 الذاكرة الذكية نشطة",
    smartMemoryCountPill: (n) => `🧠 الذاكرة الذكية: ${n} محفوظة`,
    settingSmartMemory: "الذاكرة الذكية المتعلّمة (Smart Memory)",
    settingSmartMemoryStatus: (n) =>
      n > 0
        ? `تعلّمت ${n} كلمة مخصّصة من أسلوب كتابتك ونقرات Shift`
        : "تتأقلم تلقائياً مع أسلوبك عند إلغاء التصحيح أو نقر Shift",
    clearMemoryBtn: "مسح الكل",
    manageMemoryBtn: "إدارة الكلمات",
    memoryModalTitle: "🧠 إدارة الذاكرة الذكية",
    memoryAddPlaceholder: "أضف كلمة جديدة لن يصحّحها النظام أبداً...",
    memorySearchPlaceholder: "ابحث داخل الكلمات المحفوظة...",
    memoryScriptAuto: "تلقائي",
    memoryAddBtn: "إضافة",
    doneBtn: "تم",
    memoryEmpty: "لا توجد كلمات محفوظة في الذاكرة الذكية بعد.",
    memoryNoMatches: "لا توجد كلمات مطابقة للبحث.",
    memoryWordAdded: (w) => `تمت إضافة "${w}" إلى الذاكرة الذكية ✓`,
    memoryWordUpdated: (w) => `تم تعديل الكلمة إلى "${w}" ✓`,
    memoryWordDeleted: (w) => `تم حذف "${w}" من الذاكرة`,
    memoryStatusLocked: "مثبّتة 🔒",
    memoryStatusLearning: "قيد التعلّم",
    memoryClearedToast: "تم مسح الكلمات المحفوظة في الذاكرة الذكية",
    settingUpdates: "التحديثات التلقائية",
    settingUpdatesDesc: "يفحص إصدارات GitHub تلقائياً فور الاتصال بالإنترنت",
    checkUpdateBtn: "فحص التحديثات",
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
    globalAiBtn: "✨ ذكاء اصطناعي شامل (أوفلاين)",
    globalAiEnabledToast: "تم تفعيل الذكاء الاصطناعي الشامل لكل البرامج (يعمل 100% أوفلاين)",
    globalAiDisabledToast: "تم إيقاف الذكاء الاصطناعي الشامل والاعتماد على قواعد التطبيقات",
    aiTooltip: "يتعرف تلقائياً على النص المكتوب بالخطأ ويعدّله للغة الأخرى ويقلب الكيبورد فوراً",
    aiDefaultGlobal: "✨ الذكاء الاصطناعي التلقائي (تصحيح وتبديل ذكي)",
    runningBadge: "يعمل الآن",
    ruleSaved: (name, lang) => `تم ضبط ${name} ← ${lang}`,
    ruleCleared: (name) => `تمت إعادة ${name} للوضع الافتراضي`,
    settingsSaved: "تم حفظ الإعدادات بنجاح",
    refreshed: "تم تحديث قائمة التطبيقات",
    addedCustom: (name) => `تمت إضافة ${name} بنجاح`,
    activePrefix: "النشط:",
  },
  en: {
    subtitle: "Smart Keyboard Language Switching System",
    waitingWindow: "Waiting for window switch...",
    statusActive: "Active",
    statusPaused: "Paused",
    statTotal: "Total Apps",
    statConfigured: "Configured",
    statRunning: "Running Now",
    statLayouts: "Installed Keyboard Layouts",
    searchPlaceholder: "Search apps... (e.g. Visual Studio, Photoshop, AutoCAD)",
    filterAll: "All",
    filterConfigured: "Configured",
    filterRunning: "Running",
    addCustom: "Add App (.exe)",
    refresh: "Refresh",
    loading: "Scanning installed applications...",
    empty: "No matching applications found.",
    footerHint: "Closing this window minimizes KeySwitch to the System Tray so it keeps running in the background.",
    settingsTitle: "KeySwitch Settings",
    settingStartup: "Start with Windows",
    settingStartupDesc: "Launch KeySwitch automatically when you sign in",
    settingMinimized: "Start minimized to Tray",
    settingMinimizedDesc: "Hide the dashboard on launch and run quietly in the background",
    settingDefaultLang: "Unconfigured Apps",
    settingDefaultLangDesc: "Behavior when switching to an app without a rule",
    keepCurrent: "Keep current language (no change)",
    adminNoteTitle: "Administrator Mode:",
    adminNoteDesc: "KeySwitch automatically runs with Administrator privileges on launch so it can detect and switch keyboard layouts across all apps, including elevated tools.",
    adminBadge: "Admin",
    save: "Save Settings",
    defaultOption: "Default",
    aiOption: "✨ Smart AI",
    smartAlertTitle: "Smart Alert Mode",
    smartAlertBadge: "Flagship · Applies to All Apps",
    smartAlertOn: "Active Across All Apps",
    smartAlertOff: "Off",
    smartAlertDesc:
      "Detects wrong-keyboard typing in real time and shows a frosted-glass prompt: press Enter ↵ to convert, Space to dismiss, or tap Shift ⇧ to save the word to Smart Memory forever.",
    smartAlertEnabledToast:
      "🔔 Smart Alert Mode enabled globally across all apps!",
    smartAlertDisabledToast: "Smart Alert Mode disabled",
    smartMemoryActivePill: "🧠 Smart Memory Active",
    smartMemoryCountPill: (n) => `🧠 Smart Memory: ${n} learned`,
    settingSmartMemory: "Adaptive Smart Memory",
    settingSmartMemoryStatus: (n) =>
      n > 0
        ? `Learned ${n} custom words from your style & Shift pins`
        : "Adapts automatically when you dismiss alerts or tap Shift",
    clearMemoryBtn: "Clear All",
    manageMemoryBtn: "Manage Words",
    memoryModalTitle: "🧠 Manage Smart Memory",
    memoryAddPlaceholder: "Add a new word KeySwitch will never auto-correct...",
    memorySearchPlaceholder: "Search saved words...",
    memoryScriptAuto: "Auto",
    memoryAddBtn: "Add",
    doneBtn: "Done",
    memoryEmpty: "No saved words in Smart Memory yet.",
    memoryNoMatches: "No matching words found.",
    memoryWordAdded: (w) => `Added "${w}" to Smart Memory ✓`,
    memoryWordUpdated: (w) => `Updated word to "${w}" ✓`,
    memoryWordDeleted: (w) => `Deleted "${w}" from Smart Memory`,
    memoryStatusLocked: "Pinned 🔒",
    memoryStatusLearning: "Learning",
    memoryClearedToast: "Cleared learned words from Smart Memory",
    settingUpdates: "Automatic Updates",
    settingUpdatesDesc: "Automatically checks GitHub Releases when internet is available",
    checkUpdateBtn: "Check for Updates",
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
    globalAiBtn: "✨ Global AI (100% Offline)",
    globalAiEnabledToast: "Enabled Global Offline AI across all apps",
    globalAiDisabledToast: "Switched back to per-app rules",
    aiTooltip: "Automatically detects mistyped text, corrects it into the intended language, and flips the keyboard layout",
    aiDefaultGlobal: "✨ Smart AI Auto-Correct & Switch",
    runningBadge: "Running",
    ruleSaved: (name, lang) => `Set ${name} → ${lang}`,
    ruleCleared: (name) => `Reset ${name} to default`,
    settingsSaved: "Settings saved successfully",
    refreshed: "Application list refreshed",
    addedCustom: (name) => `Added ${name}`,
    activePrefix: "Active:",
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
  appVersion: "1.1.3",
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

function applyLanguage() {
  const isEn = state.settings.ui_lang === "en";
  document.documentElement.lang = isEn ? "en" : "ar";
  document.documentElement.dir = isEn ? "ltr" : "rtl";
  document.getElementById("uiLangBtn").textContent = isEn ? "عربي" : "EN";

  document.querySelectorAll("[data-i18n]").forEach((el) => {
    const key = el.getAttribute("data-i18n");
    if (typeof t(key) === "string") {
      el.textContent = t(key);
    }
  });

  document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => {
    const key = el.getAttribute("data-i18n-placeholder");
    el.placeholder = t(key);
  });

  updateMasterToggleUI();
  renderActiveWindow();
  renderApps();
  if (state.availableUpdate) {
    renderUpdateUI(false);
  }
}

function updateMasterToggleUI() {
  const enabled = state.settings.enabled;
  const toggle = document.getElementById("masterToggle");
  const label = document.getElementById("masterLabel");
  const dot = document.getElementById("liveDot");
  const globalAiBtn = document.getElementById("globalAiBtn");
  const smartBanner = document.getElementById("smartAlertBanner");
  const smartToggle = document.getElementById("smartAlertToggle");
  const smartStatePill = document.getElementById("smartAlertStatePill");

  toggle.checked = enabled;
  label.textContent = enabled ? t("statusActive") : t("statusPaused");
  dot.classList.toggle("paused", !enabled);

  const isSmartAlert = Boolean(state.settings.smart_alert_mode) && enabled;
  smartToggle.checked = Boolean(state.settings.smart_alert_mode);
  smartBanner.classList.toggle("active", isSmartAlert);
  smartStatePill.textContent = isSmartAlert
    ? t("smartAlertOn")
    : t("smartAlertOff");

  const isGlobalAi =
    Boolean(state.settings.default_hkl) &&
    state.settings.default_hkl.toUpperCase() === "AI";
  globalAiBtn.classList.toggle("active", isGlobalAi);

  renderSmartMemoryUI();
}

function renderSmartMemoryUI() {
  const pill = document.getElementById("smartMemoryPill");
  const count = state.smartMemoryCount || 0;
  if (pill) {
    pill.textContent =
      count > 0 ? t("smartMemoryCountPill")(count) : t("smartMemoryActivePill");
  }
  const descEl = document.getElementById("settingSmartMemoryDesc");
  if (descEl && typeof t("settingSmartMemoryStatus") === "function") {
    descEl.textContent = t("settingSmartMemoryStatus")(count);
  }
}

function renderActiveWindow() {
  const textEl = document.getElementById("liveText");
  if (!state.activeWindow) {
    textEl.textContent = t("waitingWindow");
    return;
  }
  const { exe_name, switched_to_label } = state.activeWindow;
  if (switched_to_label) {
    textEl.textContent = `${t("activePrefix")} ${exe_name} → ${switched_to_label}`;
  } else {
    textEl.textContent = `${t("activePrefix")} ${exe_name}`;
  }
}

function renderStats() {
  const total = state.apps.length;
  const configured = state.apps.filter((a) => a.target_hkl).length;
  const running = state.apps.filter((a) => a.is_running).length;

  document.getElementById("statTotal").textContent = total;
  document.getElementById("statConfigured").textContent = configured;
  document.getElementById("statRunning").textContent = running;

  const badges = document.getElementById("installedLayoutsBadges");
  badges.innerHTML = "";
  state.layouts.forEach((l) => {
    const chip = document.createElement("span");
    chip.className = "layout-chip";
    chip.textContent = `${l.short_code} · ${l.friendly_name}`;
    chip.title = `${l.display_name} (${l.hkl})`;
    badges.appendChild(chip);
  });
}

function getLayoutButtonClass(layout, isActive) {
  if (!isActive) return "lang-btn";
  if (layout.short_code === "EN") return "lang-btn active-en";
  if (layout.short_code === "AR") return "lang-btn active-ar";
  return "lang-btn active-other";
}

function renderApps() {
  const container = document.getElementById("appsList");
  const q = state.search.trim().toLowerCase();

  const filtered = state.apps.filter((app) => {
    if (state.filter === "configured" && !app.target_hkl) return false;
    if (state.filter === "running" && !app.is_running) return false;
    if (q) {
      return (
        app.name.toLowerCase().includes(q) ||
        app.exe_name.toLowerCase().includes(q)
      );
    }
    return true;
  });

  if (filtered.length === 0) {
    container.innerHTML = `<div class="empty-state">${t("empty")}</div>`;
    return;
  }

  const fragment = document.createDocumentFragment();

  filtered.forEach((app) => {
    const isAiRule =
      Boolean(app.target_hkl) && app.target_hkl.toUpperCase() === "AI";
    const row = document.createElement("div");
    row.className = `app-row${
      isAiRule ? " configured configured-ai" : app.target_hkl ? " configured" : ""
    }`;

    // Left/Right App Meta
    const meta = document.createElement("div");
    meta.className = "app-meta";

    const iconWrap = document.createElement("div");
    iconWrap.className = "app-icon";
    if (app.icon_base64) {
      const img = document.createElement("img");
      img.src = app.icon_base64;
      img.alt = "";
      iconWrap.appendChild(img);
    } else {
      iconWrap.textContent = (app.name[0] || "?").toUpperCase();
    }

    const info = document.createElement("div");
    info.className = "app-info";

    const nameLine = document.createElement("div");
    nameLine.className = "app-name-line";

    const nameEl = document.createElement("span");
    nameEl.className = "app-name";
    nameEl.textContent = app.name;
    nameLine.appendChild(nameEl);

    if (app.is_running) {
      const badge = document.createElement("span");
      badge.className = "running-badge";
      badge.textContent = t("runningBadge");
      nameLine.appendChild(badge);
    }

    const exeEl = document.createElement("div");
    exeEl.className = "app-exe";
    exeEl.textContent = app.exe_name;
    exeEl.title = app.exe_path;

    info.appendChild(nameLine);
    info.appendChild(exeEl);
    meta.appendChild(iconWrap);
    meta.appendChild(info);

    // Language Segmented Control
    const seg = document.createElement("div");
    seg.className = "lang-segment";

    // Default (no override) button
    const defBtn = document.createElement("button");
    defBtn.className = `lang-btn${!app.target_hkl ? " active-default" : ""}`;
    defBtn.textContent = t("defaultOption");
    defBtn.addEventListener("click", () => handleSetRule(app, null));
    seg.appendChild(defBtn);

    // One button per installed Windows keyboard layout (deduplicated by language)
    state.layouts.forEach((layout) => {
      const rulePrimary =
        app.target_hkl && !isAiRule ? parseInt(app.target_hkl, 16) & 0x03ff : 0;
      const isSelected = Boolean(
        app.target_hkl &&
          !isAiRule &&
          (app.target_hkl.toLowerCase() === layout.hkl.toLowerCase() ||
            (rulePrimary !== 0 && rulePrimary === layout.primary_lang_id))
      );
      const btn = document.createElement("button");
      btn.className = getLayoutButtonClass(layout, isSelected);
      btn.textContent = layout.friendly_name;
      btn.title = layout.display_name;
      btn.addEventListener("click", () => handleSetRule(app, layout));
      seg.appendChild(btn);
    });

    // Smart AI Auto-Switch & Auto-Correct button
    const aiBtn = document.createElement("button");
    aiBtn.className = `lang-btn${isAiRule ? " active-ai" : ""}`;
    aiBtn.textContent = t("aiOption");
    aiBtn.title = t("aiTooltip");
    aiBtn.addEventListener("click", () =>
      handleSetRule(app, { hkl: "AI", friendly_name: t("aiOption") })
    );
    seg.appendChild(aiBtn);

    row.appendChild(meta);
    row.appendChild(seg);
    fragment.appendChild(row);
  });

  container.innerHTML = "";
  container.appendChild(fragment);
}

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

    // Default to English if installed, otherwise first layout
    const enLayout =
      state.layouts.find((l) => l.short_code === "EN") || state.layouts[0];
    const entry = await invoke("add_custom_app", {
      exePath,
      targetHkl: enLayout ? enLayout.hkl : null,
    });

    // Replace or prepend in list
    const idx = state.apps.findIndex((a) => a.exe_name === entry.exe_name);
    if (idx >= 0) {
      state.apps[idx] = entry;
    } else {
      state.apps.unshift(entry);
    }
    renderStats();
    renderApps();
    showToast(t("addedCustom")(entry.name));
  } catch (err) {
    showToast(`Error: ${err}`);
  }
}

function openSettingsModal() {
  document.getElementById("settingStartup").checked =
    state.settings.start_with_windows;
  document.getElementById("settingMinimized").checked =
    state.settings.start_minimized;

  const select = document.getElementById("settingDefaultHkl");
  select.innerHTML = "";
  const keepOpt = document.createElement("option");
  keepOpt.value = "";
  keepOpt.textContent = t("keepCurrent");
  select.appendChild(keepOpt);

  const aiGlobalOpt = document.createElement("option");
  aiGlobalOpt.value = "AI";
  aiGlobalOpt.textContent = t("aiDefaultGlobal");
  select.appendChild(aiGlobalOpt);

  state.layouts.forEach((l) => {
    const opt = document.createElement("option");
    opt.value = l.hkl;
    opt.textContent = `${l.friendly_name} (${l.display_name})`;
    select.appendChild(opt);
  });

  select.value = state.settings.default_hkl || "";
  renderSmartMemoryUI();
  document.getElementById("settingsModal").hidden = false;
}

async function saveSettings(newSettings, silent = false) {
  try {
    state.settings = await invoke("update_settings", { settings: newSettings });
    updateMasterToggleUI();
    if (!silent) showToast(t("settingsSaved"));
  } catch (err) {
    showToast(`Error: ${err}`);
  }
}

async function bootstrap() {
  try {
    const payload = await invoke("get_initial_state");
    state.appVersion = payload.app_version || "1.1.0";
    state.settings = payload.settings;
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

    if (payload.just_updated_to) {
      showToast(t("justUpdatedToast")(payload.just_updated_to));
    }
    if (state.availableUpdate) {
      renderUpdateUI(true);
    }
  } catch (err) {
    document.getElementById("appsList").innerHTML = `<div class="empty-state">Error: ${err}</div>`;
  }

  // Listen to live active window updates from Rust Win32 hook
  await listen("active-window-changed", (event) => {
    state.activeWindow = event.payload;
    renderActiveWindow();
  });

  // Listen to Tray toggle updates
  await listen("settings-updated", (event) => {
    state.settings = event.payload;
    updateMasterToggleUI();
  });

  // Listen to Smart Memory learning updates
  await listen("smart-memory-updated", (event) => {
    state.smartMemoryCount = Number(event.payload) || 0;
    renderSmartMemoryUI();
  });

  // Listen to automatic GitHub Release update notifications
  await listen("update-available", (event) => {
    state.availableUpdate = event.payload;
    renderUpdateUI(true);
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

// Event Listeners
document.getElementById("masterToggle").addEventListener("change", (e) => {
  const updated = { ...state.settings, enabled: e.target.checked };
  saveSettings(updated, true);
});

async function setSmartAlertMode(nextVal) {
  const updated = {
    ...state.settings,
    enabled: nextVal ? true : state.settings.enabled,
    smart_alert_mode: nextVal,
  };
  await saveSettings(updated, true);
  showToast(
    nextVal ? t("smartAlertEnabledToast") : t("smartAlertDisabledToast")
  );
}

document.getElementById("smartAlertToggle").addEventListener("change", (e) => {
  setSmartAlertMode(e.target.checked);
});

document.getElementById("smartAlertBanner").addEventListener("click", (e) => {
  if (e.target.closest(".smart-alert-switch") || e.target.closest(".smart-memory-pill")) return;
  const toggle = document.getElementById("smartAlertToggle");
  toggle.checked = !toggle.checked;
  setSmartAlertMode(toggle.checked);
});

function syncSmartMemoryEntries(entries) {
  state.smartMemoryEntries = Array.isArray(entries) ? entries : [];
  state.smartMemoryCount = state.smartMemoryEntries.filter((e) => e.locked).length;
  renderSmartMemoryUI();
  renderMemoryModalList();
}

async function openSmartMemoryModal() {
  document.getElementById("settingsModal").hidden = true;
  document.getElementById("smartMemoryModal").hidden = false;
  state.memoryEditingKey = null;
  try {
    const entries = await invoke("get_smart_memory_entries");
    syncSmartMemoryEntries(entries);
  } catch (err) {
    showToast(`Error: ${err}`);
  }
  document.getElementById("memoryAddInput").focus();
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
      saveBtn.textContent = "✓";

      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "memory-action-btn";
      cancelBtn.textContent = "✕";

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
      editBtn.textContent = "✏️";
      editBtn.title = "تعديل";
      editBtn.addEventListener("click", () => {
        state.memoryEditingKey = item.key;
        renderMemoryModalList();
      });

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "memory-action-btn delete";
      delBtn.textContent = "🗑️";
      delBtn.title = "حذف";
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

document.getElementById("smartMemoryPill").addEventListener("click", (e) => {
  e.stopPropagation();
  openSmartMemoryModal();
});
document.getElementById("manageSmartMemoryBtn").addEventListener("click", openSmartMemoryModal);
document.getElementById("closeMemoryModalBtn").addEventListener("click", () => {
  document.getElementById("smartMemoryModal").hidden = true;
});
document.getElementById("memoryDoneBtn").addEventListener("click", () => {
  document.getElementById("smartMemoryModal").hidden = true;
});
document.getElementById("smartMemoryModal").addEventListener("click", (e) => {
  if (e.target.id === "smartMemoryModal") {
    document.getElementById("smartMemoryModal").hidden = true;
  }
});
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
document.getElementById("memoryClearAllBtn").addEventListener("click", async () => {
  try {
    await invoke("clear_smart_memory");
    syncSmartMemoryEntries([]);
    showToast(t("memoryClearedToast"));
  } catch (err) {
    showToast(`Error: ${err}`);
  }
});

document.getElementById("globalAiBtn").addEventListener("click", async () => {
  const isCurrentlyGlobalAi =
    Boolean(state.settings.default_hkl) &&
    state.settings.default_hkl.toUpperCase() === "AI";
  const updated = {
    ...state.settings,
    enabled: true,
    default_hkl: isCurrentlyGlobalAi ? null : "AI",
  };
  await saveSettings(updated, true);
  showToast(
    isCurrentlyGlobalAi ? t("globalAiDisabledToast") : t("globalAiEnabledToast")
  );
});

document.getElementById("uiLangBtn").addEventListener("click", () => {
  const nextLang = state.settings.ui_lang === "en" ? "ar" : "en";
  const updated = { ...state.settings, ui_lang: nextLang };
  state.settings = updated;
  applyLanguage();
  saveSettings(updated, true);
});

const searchInput = document.getElementById("searchInput");
const clearSearchBtn = document.getElementById("clearSearchBtn");
searchInput.addEventListener("input", (e) => {
  state.search = e.target.value;
  clearSearchBtn.hidden = !state.search;
  renderApps();
});
clearSearchBtn.addEventListener("click", () => {
  state.search = "";
  searchInput.value = "";
  clearSearchBtn.hidden = true;
  renderApps();
});

document.querySelectorAll(".filter-pills .pill").forEach((btn) => {
  btn.addEventListener("click", () => {
    document
      .querySelectorAll(".filter-pills .pill")
      .forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    state.filter = btn.getAttribute("data-filter");
    renderApps();
  });
});

document.getElementById("refreshBtn").addEventListener("click", refreshApps);
document.getElementById("addCustomBtn").addEventListener("click", addCustomApp);
document.getElementById("settingsBtn").addEventListener("click", openSettingsModal);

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
        document.getElementById("settingsModal").hidden = true;
        renderUpdateUI(true);
      } else {
        showToast(t("upToDateToast")(state.appVersion));
      }
    } catch (err) {
      showToast(`${err}`);
    }
  });
document
  .getElementById("clearSmartMemoryBtn")
  .addEventListener("click", async () => {
    try {
      state.smartMemoryCount = await invoke("clear_smart_memory");
      renderSmartMemoryUI();
      showToast(t("memoryClearedToast"));
    } catch (err) {
      showToast(`Error: ${err}`);
    }
  });
document.getElementById("closeSettingsBtn").addEventListener("click", () => {
  document.getElementById("settingsModal").hidden = true;
});
document.getElementById("settingsModal").addEventListener("click", (e) => {
  if (e.target.id === "settingsModal") {
    document.getElementById("settingsModal").hidden = true;
  }
});
document.getElementById("saveSettingsBtn").addEventListener("click", async () => {
  const defaultVal = document.getElementById("settingDefaultHkl").value;
  const updated = {
    ...state.settings,
    start_with_windows: document.getElementById("settingStartup").checked,
    start_minimized: document.getElementById("settingMinimized").checked,
    default_hkl: defaultVal ? defaultVal : null,
  };
  await saveSettings(updated);
  document.getElementById("settingsModal").hidden = true;
});

bootstrap();
