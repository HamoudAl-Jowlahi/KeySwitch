<div dir="rtl" align="right">

# ⌨️ KeySwitch — نظام تبديل لغة الكيبورد الذكي

**تطبيق سطح مكتب فائق الخفة والسرعة لنظام Windows 10/11** مبني بلغة **Rust + Tauri**، يجمع بين **التنبيه الزجاجي الذكي**، **التصحيح السياقي بالذكاء الاصطناعي (100% أوفلاين بدون إنترنت)**، و**التبديل اللحظي للغة الكيبورد حسب كل برنامج**.

---

## 📥 التحميل المباشر والتشغيل الفوري (بدون تثبيت)

يمكنك تحميل النسخة الجاهزة للعمل مباشرة (ملف واحد مستقل بحجم **~7.7 ميجابايت** فقط ولا يحتاج إنترنت):

- **[⬇️ تحميل KeySwitch.exe مباشرة من صفحة الإصدارات (Releases)](../../releases/latest)**  
  *(أو تحميل ملف `KeySwitch.exe` الموجود مباشرة في المجلد الرئيسي للمشروع)*

> **ملاحظة:** يعمل التطبيق بصلاحيات المسؤول (Administrator) تلقائياً ليتمكن من تبديل لغة الكيبورد ورصد الكتابة بسلاسة داخل جميع البرامج بما فيها محررات الأكواد وتطبيقات النظام.

---

## ✨ أبرز المميزات

### 1. 🔔 وضع التنبيه الذكي الشامل (Smart Alert Mode)
- ميزة رئيسية بارزة أعلى الواجهة، وعند تفعيلها **تُطبَّق على جميع برامج النظام**.
- يرصد لحظياً الكتابة غير المفهومة عند نسيان لغة الكيبورد، فيُظهر **وميضاً محيطياً سريعاً** متبوعاً **ببطاقة تنبيه عائمة بخلفية زجاجية (Frosted Glass HUD)** دون سحب التركيز من نافذتك النشطة:
  - يعرض اللغة الحالية ومعاينة حية لتحويل النص (مثلاً: `هنسفلقشة ⟵ instagram` أو `اثممخ صخقمي ⟵ hello world`).
  - **اضغط `Enter ↵`**: يبتلع ضغطة `Enter` (فلا تُرسل الرسالة بالخطأ في برامج المحادثة)، ويحوّل النص فوراً للغة الصحيحة ويقلب لغة الكيبورد.
  - **اضغط `المسافة Space`** (أو `Esc`): يختفي التنبيه فوراً وتُكمل الكتابة بلغتك الحالية دون أي تعديل.

### 2. 🧠 ذكاء اصطناعي محلي يفهم الجمل والسياق (100% Offline AI)
- نموذج لغوي إحصائي مدمج ومدرّب على أكثر من **85,000 مفردة عربية وإنجليزية** و **16,000+ مقطع حرفي (Trigrams)** يعمل بالكامل بدون إنترنت مع خصوصية تامة.
- **التصحيح التراجعي للجمل ثنائية المعنى:**
  - إذا أردت كتابة `"اهلا كيفك"` والكيبورد إنجليزي فكتبت `"high ;dt;"`، يدرك المحرك أن `"high"` تحمل معنى مزدوجاً (`اهلا`) فيرجع ويصحّح **الجملة كاملة** إلى **`"اهلا كيفك"`**.
  - وبالعكس عند كتابة `"اه صاخ"` والكيبورد عربي، يصحّح الكلمتين معاً إلى **`"hi who"`**.
- يحمي الأخطاء الإملائية البسيطة داخل الفقرات فلا يقلب اللغة بالخطأ، ويحترم التبديل اليدوي (`Alt+Shift` / `Win+Space`).

### 3. ⚡ تبديل تلقائي لحظي حسب كل برنامج (`0ms`)
- يكتشف تلقائياً جميع التطبيقات المثبّتة في ويندوز مع أيقوناتها.
- خصّص لكل برنامج وضعه المفضل بضغطة واحدة: **`English`** | **`العربية`** | **`افتراضي`** | **`✨ ذكاء اصطناعي`**.
- يعمل بهدوء في شريط المهام المصغّر (**System Tray**) مع خيار التشغيل التلقائي المصغّر عند بدء تشغيل Windows.

---

## 🛠️ البناء من المصدر (للمطورين)

المتطلبات: **Rust (stable)** + **Visual Studio C++ Build Tools** على نظام Windows.

```powershell
# تشغيل الاختبارات (أوفلاين)
cargo test --offline

# بناء النسخة النهائية المضغوطة
cargo build --release
```

سينتج الملف التنفيذي المستقل في المسار `target\release\keyswitch.exe`.

</div>

---

<div dir="ltr" align="left">

## 🌐 English Summary

**KeySwitch** is an ultra-lightweight (~7.7 MB), zero-latency Windows 10/11 smart keyboard layout manager built with **Rust + Tauri v2** and a **100% offline statistical AI engine** (85,000+ Arabic/English words & character n-grams):

- **🔔 Global Smart Alert Mode:** Detects wrong-layout typing in real time across all apps, triggers a quick peripheral flash + non-activating frosted-glass HUD (`Enter ↵` to convert text & flip keyboard layout, `Space` to dismiss).
- **🧠 Contextual & Retroactive Phrase AI:** Understands bilingual homographs in context (e.g., `high ;dt;` → `اهلا كيفك`, `اه صاخ` → `hi who`) completely offline with zero network calls.
- **⚡ Instant Per-App Layout Switching:** Assign `English`, `العربية`, `Default`, or `✨ Smart AI` per application with instant Win32 event-hook switching and System Tray integration.

</div>
