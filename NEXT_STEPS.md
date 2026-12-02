# الخطوات التالية — Fadda (واجهة Win32 + Direct2D + DirectWrite بـ Rust)

المستودع: `6oody/fadda` — الفرع: `agent-handoff/2026-11-29`.
آخر commit كود مبني ومختبَر عبر CI: `d32d56074c18005498061699a8f818c7898b7b64` (Run `46808955340` — **PASS**، Artifact `15570337540`، حجم `fadda.exe`: `1,209,856` بايت / 1.15 MB، SHA-256: `C9B0A7C6C05F08C53808025075B5286C4832EFE0A206BF502031C21EE28ACF27`).

## ما تم إنجازه على جهاز المستخدم

- نُشر `fadda.exe` الجديد على `G:\FaddaTask\fadda.exe` وتحققت بصمته وحجمه وترويسة PE x64 (`1,209,856` بايت، `SHA-256 = C9B0A7C6...`).
- حُفظت النسخة السابقة احتياطياً في `G:\FaddaTask\backups\fadda-pre-d32d560-20261202.exe`.

## الخطوات التالية

1. **تجربة المستخدم المباشرة لـ `G:\FaddaTask\fadda.exe` على Windows 10 22H2** وجمع أي ملاحظات تصميمية أو وظيفية (الأداء، العربية وRTL، الوضع الداكن والفاتح، التبويبات الأربع).
2. **استكمال الفحص الحي المعزول عند عودة اتصال `DESKTOP-SHT4V9P`** (إن لزم):
   - تشغيل `Start-Process -Wait` على `G:\FaddaTask\fadda.exe --selftest` و`--render-preview G:\FaddaTask\evidence\native-d32d560` مع `FADDA_DATA_DIR=G:\FaddaTask\tmp\verify-d32d560-data` (مع ملاحظة أن `fadda.exe` يستخدم `windows_subsystem = "windows"` و`--serve [PORT]` بـ positional argument).
   - اختبار Cleaner معزول (`scan -> clean -> quarantine restore-last -> SHA-256 verify`) على ملف fixture مملوك للاختبار تحت `G:\FaddaTask\fixtures\`.
3. **فتح Pull Request أو دمج الفرع** إلى `main` بعد رضا المستخدم عن التجربة الحية.
