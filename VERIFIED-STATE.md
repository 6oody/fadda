# أحدث حالة مرصودة — Fadda

آخر تحديث توثيقي: 2 ديسمبر 2026. هذه الصفحة تسجل ما تحقق بعد إعادة بناء الواجهة بالكامل بـ **Rust الأصلي + Win32 + Direct2D + DirectWrite + WIC** (بدون `egui/eframe` وبدون `WebView/Tauri`).

## البناء والرفع (الإصدار الجديد `d32d560`)

- المستودع `6oody/fadda`، الفرع `agent-handoff/2026-11-29`، commit الكود المبني والموثّق: `d32d56074c18005498061699a8f818c7898b7b64`.
- [GitHub Actions run 46808955340](https://github.com/6oody/fadda/actions/runs/46808955340): **PASS** في جميع البوابات:
  - `cargo fmt --check`: **PASS**
  - `cargo clippy --workspace --all-targets -- -D warnings`: **PASS**
  - `cargo test --workspace` (64 اختباراً على 13 crate): **PASS**
  - `cargo build --release --bin fadda`: **PASS**
  - Smoke test للمحرك (`--serve`): **PASS**
  - تصيير لقطات Direct2D + DirectWrite الفعلية (`--render-preview --demo`، 9 صور PNG): **PASS**
- [Artifact 15570337540](https://github.com/6oody/fadda/actions/runs/46808955340/artifacts/15570337540) باسم `fadda-v1.8-windows-x86_64`.
- **`fadda.exe` الجديد (x86_64 Windows MSVC)**:
  - الحجم: **1,209,856 بايت (1.15 MB)** — أصغر بنسبة **74.6%** من نسخة `egui` السابقة `bdd9faa` (`4,770,816` بايت / 4.55 MB)، ومع حذف ~150 crate من `Cargo.lock`.
  - البصمة `SHA-256`: `C9B0A7C6C05F08C53808025075B5286C4832EFE0A206BF502031C21EE28ACF27`.

## ما أُنجز في إعادة بناء الواجهة وإصلاح الخلفية

1. **إزالة `egui/eframe` بالكامل** واستبدالها بواجهة ويندوز أصلية خالصة بـ Rust (`windows 0.58`):
   - **Win32 + Direct2D + DirectWrite (`Segoe UI`) + WIC + DWM + Shell `IFileOpenDialog`**.
   - تشكيل عربي حقيقي وRTL أصلي من نظام ويندوز مباشرة (لا تشكيل يدوي ولا أحرف مقطوعة).
   - تصميم Fluent نظيف بشريط تنقّل جانبي أيمن للتبويبات الأربعة (تنظيف القرص، نقل البرامج، استعادة المحذوف، الإعدادات)، ووضع فاتح + وضع داكن متزامن مع شريط عنوان ويندوز (`DWMWA_USE_IMMERSIVE_DARK_MODE`)، ودعم Per-Monitor-V2 DPI.
   - حلقة رسائل Win32 تعتمد على الأحداث (0% استهلاك معالج في وضع السكون، مع مؤقت حركة يعمل فقط أثناء الفحص/العمليات الجارية).
2. **إصلاحات جوهرية في الواجهة والمحرك**:
   - نقل تهيئة الأقراص وحالة الحجر المؤقت إلى `WorkerCmd::Init` في الخلفية لعدم تعليق الواجهة عند التشغيل أبداً.
   - استبدال استدعاءات `reg.exe` الفرعية في `fadda-mover` باستعلامات Win32 `advapi32` FFI المباشرة (`RegOpenKeyExW` / `RegEnumKeyExW` / `RegQueryValueExW` / `RegCloseKey`).
   - تفعيل زر «استرجاع آخر تنظيف» فقط عند وجود ملفات فعلية في الحجر المؤقت (`SafeExecutor::has_quarantine_slots()`).
   - إرجاع نتائج منظّمة (`ActionResult::Ok | Info | Err`) من التنظيف والاسترجاع مع تمييز الفشل عن النجاح، وعرض السبب الفعلي لأول خطأ في استعادة الملفات (`first_error`).
   - إظهار تنبيهات `UiSummary` (التغطية، الفحص الاحتياطي، انخفاض المساحة) داخل واجهة التنظيف.
   - إضافة منتقي مجلدات ويندوز الأصلي (`IFileOpenDialog` / `FOS_PICKFOLDERS`) في تبويب استعادة المحذوفات مع منع الاستعادة على نفس القرص.

## حالة التحقق المرصودة وحدودها

- **المراجعة البصرية لصور `d32d560`**: **PASS** — تم تنزيل الـ Artifact `15570337540` وفحص جميع لقطات Direct2D + DirectWrite الفعلية (`native-{cleaner,appmove,undelete,settings}.png`, `demo-{cleaner,appmove,undelete,settings}-light.png`, `demo-cleaner-dark.png`): العربية المتصلة وRTL والتباين في الوضعين الفاتح والداكن كلها واضحة وبلا تداخل أو قصّ.
- **اختبارات وحدة Workspace (64/64)**: **PASS** على Linux وعلى Windows CI (`run 46808955340`).
- **النشر والتحقق من سلامة الملف على `DESKTOP-SHT4V9P` (`G:\FaddaTask\fadda.exe`)**: **PASS**:
  - حُفظت النسخة السابقة احتياطياً في `G:\FaddaTask\backups\fadda-pre-d32d560-20261202.exe` (`SHA-256`: `2E2F559DB7F96DE1CCF68E84AC8B7E0FCC31C5AA1C78E9213BAD3F3A7983EE1C`).
  - نُشر `fadda.exe` الجديد على `G:\FaddaTask\fadda.exe` وتُحقّق منه بعد الكتابة: الحجم `1,209,856` بايت (1.15 MB)، ترويسة `PE` / `0x8664` (x86_64)، و`SHA-256` مطابق تماماً للـ Artifact: `C9B0A7C6C05F08C53808025075B5286C4832EFE0A206BF502031C21EE28ACF27`.
  - عند تشغيل عملية الخلفية لحظة الفحص سُجّل استهلاك ذاكرة Working Set قدره **6.45 MB** (`PID 16096`).
- **الاختبارات الحية المتبقية على `DESKTOP-SHT4V9P` للنسخة `d32d560` (`--selftest` + `--render-preview` المحلي + Cleaner المعزول)**: **BLOCKED (انقطاع اتصال Desktop)** — انقطع اتصال `DESKTOP-SHT4V9P` (`offline`) فور بدء أمر الفحص الحي بعد اكتمال النشر والتحقق من SHA-256. لم تُسجَّل هذه الاختبارات الحية كـ PASS بعد.

## القيود الدائمة

- لا عمليات على ملفات المستخدم أو التطبيقات المثبتة الحقيقية، ولا تغيير Registry/إعدادات نظام.
- لا تخزين build/cache/tmp/fixtures/recovery على `C:`.
- AppMove يتطلب fixture مملوكًا للاختبار وقرصًا هدفًا مصرحًا به؛ Undelete يتطلب وسيط اختبار مخصصًا وصلاحية raw ووجهة منفصلة.
- لا تُنسب أدلة أو اختبارات بين ملفات `fadda.exe` ذات بصمات SHA-256 مختلفة.
