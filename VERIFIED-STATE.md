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

- **اختبارات وحدة Workspace (64/64)**: **PASS** على Linux وعلى Windows CI (`run 46808955340`).
- **المراجعة البصرية لصور CI (`d32d560`, Artifact `15570337540`)**: **PASS** (9 لقطات Direct2D + DirectWrite في الوضعين الفاتح والداكن).
- **النشر والتحقق الحي على `DESKTOP-SHT4V9P` (Windows 10 22H2) على نفس `G:\FaddaTask\fadda.exe`**:
  - **النسخة الاحتياطية**: `G:\FaddaTask\backups\fadda-pre-d32d560-20261202.exe` (`SHA-256`: `2E2F559DB7F96DE1CCF68E84AC8B7E0FCC31C5AA1C78E9213BAD3F3A7983EE1C`).
  - **التحقق من الملف المنشور**: **PASS** — الحجم `1,209,856` بايت (1.15 MB)، ترويسة `PE` / `0x8664` (x86_64)، و`SHA-256` مطابق تماماً للـ Artifact: `C9B0A7C6C05F08C53808025075B5286C4832EFE0A206BF502031C21EE28ACF27`.
  - **`--selftest`** (مع `FADDA_DATA_DIR=G:\FaddaTask\tmp\verify-d32d560-data`): **PASS** (`exit=0` في `1,072 ms` — `G5 model verified, G7 refpack verified, StorageRoot` خارج `C:`).
  - **`--render-preview`** الحي على Windows 10 22H2 + المراجعة البصرية: **PASS** (`exit=0` في `1,019 ms`، التقط 4 لقطات في `G:\FaddaTask\evidence\native-d32d560\` وأُرفقت في المستودع تحت `evidence/native-d32d560/`، وفُحصت كلها بصرياً: عربية RTL طبيعية بـ `Segoe UI` ورسالة غياب الأقراص وتعطيل زر الفحص داخل ProcessContainer واضحان وسليمان).
  - **`--serve 18766` وقياس الذاكرة**: **PASS** (`GET /api/healthz` استجاب `ok` في `550 ms`، استهلاك الذاكرة Working Set = **`6.43 MB`**).
  - **اختبار Cleaner المعزول الكامل (`--dry` -> `--delete` -> الحجر المؤقت -> `POST /api/quarantine/restore-last`)**: **PASS** — ملف عشوائي 4,096 بايت داخل `G:\FaddaTask\fixtures\verify-d32d560\AppData\Local\Temp\fadda_test_payload.tmp` (`SHA-256`: `ABA13E2FBB489B4C0C78B012F00A5536D3478095279DCE29776E994AC8196A01`): `--dry` أبقاه، `--delete` نقله للحجر (`1 entry / 4151 bytes`)، `restore-last` أعاده بنفس `SHA-256` حرفياً، وأصبح الحجر `0` ثم حُذفت بيانات الاختبار المؤقتة.
  - **AppMove الحي / Undelete الخام الحي**: **BLOCKED** (تتطلب AppMove مجلد اختبار مصرحاً به على قرص ثانٍ مختلف عن `G:`؛ وتتطلب Undelete وسيط اختبار خام مخصصاً ووجهة منفصلة — لم تُمس أي تطبيقات أو بيانات مستخدم).

## القيود الدائمة

- لا عمليات على ملفات المستخدم أو التطبيقات المثبتة الحقيقية، ولا تغيير Registry/إعدادات نظام.
- لا تخزين build/cache/tmp/fixtures/recovery على `C:`.
- AppMove يتطلب fixture مملوكًا للاختبار وقرصًا هدفًا مصرحًا به؛ Undelete يتطلب وسيط اختبار مخصصًا وصلاحية raw ووجهة منفصلة.
- لا تُنسب أدلة أو اختبارات بين ملفات `fadda.exe` ذات بصمات SHA-256 مختلفة.
