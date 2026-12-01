# تسليم الاستكمال — فضّي (Fadda v1.8)

آخر تحديث: 1 ديسمبر 2026 — فرع `agent-handoff/2026-11-29`

## الهدف

تطبيق سطح مكتب Windows أصلي خالص بـ Rust (`fadda.exe`) بواجهة رسومية `egui/eframe` بأزرار واضحة (بدون موقع ويب وبدون سطر أوامر للمستخدم العادي)، يجمع بين:
1. **التنظيف الآمن (Cleaner)** — مع الحفاظ الكامل على الأهداف السبعة الأصلية و`HardGuard` و`RebuildProof` المزدوج (عند التحليل وعند الحذف) وحجر 30 يوم (Undo) وتخزين بيانات Fadda دائماً خارج `C:`.
2. **نقل البرامج الآمن (AppMove — بديل EaseUS)** — عبر `NTFS Directory Junctions` مع Denylist شاملة (نظام ويندوز، برامج الحماية، التعريفات `.sys`، تطبيقات UWP `WindowsApps`/`AppxManifest.xml`، أنظمة Anti-Cheat، وكشف البرامج قيد التشغيل عبر Win32 Toolhelp32)، وفحص NTFS والمساحة، وتحقق بعد النقل قبل حذف النسخة الاحتياطية، وتراجع تلقائي (Rollback) عند أي فشل.
3. **استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)** — محرك `fadda-undelete` يعمل **للقراءة فقط** على القرص المصدر (`GENERIC_READ` على `\\.\<Drive>:`) لجميع أنواع الملفات حتى بعد إفراغ سلة المحذوفات:
   - **Quick Scan (NTFS `$MFT`)**: قراءة السجلات المحذوفة، إعادة بناء المسار الأصلي، دعم الملفات Resident وNon-Resident، وفحص `$Bitmap` (MFT #6) لتصنيف صادق (`قابل للاستعادة بالكامل` / `جزئي` / `غير قابل للاستعادة`).
   - **Deep Scan (Carving)**: مسح الكلاسترات غير المخصصة فقط (`$Bitmap == 0`) لتوقيعات الصور والمستندات والفيديو والصوت والأرشيف والبرامج وقواعد البيانات (JPEG, PNG, GIF, BMP, WebP, PDF, ZIP/Office, 7z, RAR, GZIP, MP4/MOV, MP3, WAV, AVI, MKV, FLAC, OGG, EXE/DLL, SQLite).
   - **حماية إلزامية**: رفض الاستعادة على نفس القرص المصدر، ورفض استعادة الملفات المصنّفة `Unrecoverable`. (نطاق v1.8: أقراص NTFS بعد Shift+Delete أو إفراغ سلة المحذوفات؛ استعادة الأقراص المفرمتة خارج نطاق v1.8).

## الحالة المُقاسة والمُتحقق منها (Linux Sandbox — 1 ديسمبر 2026)

- **البيئة**: Rust 1.88.0 (`x86_64-unknown-linux-gnu`), 13 crate في workspace `windows-fadda`.
- **Phase 0 (فك تعطل `fadda-server`)**: تم إصلاح جميع أخطاء التوافق الخمسة وإضافة 5 اختبارات انحدار (`phase0_*`).
- **`cargo fmt --check`**: **PASS** (0 فروقات).
- **`cargo clippy --workspace --all-targets -- -D warnings`**: **PASS** (0 تحذيرات، 0 أخطاء عبر جميع الـ 13 crate).
- **`cargo test --workspace`**: **PASS — 55/55 اختبار ناجح (0 فشل، 0 متجاهل)**:
  - `fadda` (CLI): 4/4
  - `fadda-ai`: 1/1
  - `fadda-core`: 4/4
  - `fadda-exec`: 2/2
  - `fadda-guard`: 3/3
  - `fadda-index`: 13/13
  - `fadda-mover`: 4/4 (بما فيها Denylist، UWP/drivers، نقل+Junction+استعادة، وRollback تلقائي عند فشل التحقق)
  - `fadda-netref`: 2/2
  - `fadda-proof`: 7/7
  - `fadda-server`: 5/5 (اختبارات انحدار Phase 0)
  - `fadda-ui`: 2/2 (`egui/eframe` desktop GUI helpers)
  - `fadda-undelete`: 5/5 (Resident/Non-Resident byte-identical + SHA-256، رفض المكتوب فوقه، تصنيف الجزئي بصدق، Deep Carving للكلاسترات الفارغة فقط، ورفض الاستعادة على نفس القرص)
  - `fadda-usn`: 3/3
- **بناء `fadda.exe` (x86_64 Windows PE32+)**:
  - تعذّر الـ cross-compile داخل Linux Sandbox لعدم توفر حزمة `pkgsCross.mingwW64.stdenv.cc` في فهرس Nix هنا، وتوقف `rustup` أثناء فك الضغط بحدود ذاكرة الحاوية.
  - **الحل الجاهز**:
    1. تم إضافة GitHub Actions workflow في `.github/workflows/build-windows.yml` يبني `fadda.exe` رسمياً على `windows-latest` تلقائياً ويرفعه كـ Artifact جاهز للتحميل المباشر مع `fadda.exe.sha256`.
    2. أو البناء المحلي مباشرة على Windows بأمر واحد داخل `windows-fadda`:
       ```powershell
       cargo build --release --bin fadda
       ```
       الناتج: `windows-fadda\target\release\fadda.exe`

## ما لم يُتحقق منه على Linux (يتطلب جهاز Windows حي)

لا يمكن على Linux اختبار المسارات التالية، لذلك لم تُسجَّل أي أرقام Windows وهمية:
- فتح القرص الخام `\\.\C:` بصلاحية Administrator لقراءة `$MFT` و`$Bitmap` الحيّين.
- إنشاء `FSCTL_SET_REPARSE_POINT` (NTFS Directory Junction) والتحقق من تشغيل البرنامج المنقول واختصارات سطح المكتب وقائمة Uninstall على Windows.
- فتح نافذة `egui/eframe` وخطوط العربية (`Segoe UI` / `Tahoma`) على Windows 10 Home.

## قائمة التحقق الحية على جهاز DESKTOP-SHT4V9P

الجهاز المستهدف: **DESKTOP-SHT4V9P** (Windows 10 Home، قرص `C:` SSD 128 GB متبقي ~9 MB، قرص `G:` HDD 1 TB).

1. **ممنوع وضع الكود أو ملفات البناء أو أي بيانات لـ Fadda على `C:`** — ضع `fadda.exe` ومجلد المشروع دائماً على `G:\Fadda\`.
2. شغّل PowerShell **بصلاحية Administrator** من `G:\Fadda\`:
   ```powershell
   .\fadda.exe --selftest
   .\fadda.exe --drives
   ```
   تحقق أن `StorageRoot` يشير إلى `G:` (وليس `C:` أبداً).
3. **اختبار التنظيف الآمن (بدون حذف أولاً)**:
   ```powershell
   .\fadda.exe --dry C:\
   ```
   ثم افتح التطبيق بالواجهة الرسومية الأصلية بنقرة مزدوجة على `fadda.exe` (بصلاحية Administrator)، اضغط **«حلّل الآن»**، راجع العناصر الـ SAFE، ثم اضغط **«امسح الآمن»** وتأكد من زيادة المساحة الحرة على `C:` ومن عمل **«تراجع / Undo»**.
4. **اختبار AppMove على برنامج اختبار غير حرج (مثلاً مجلد اختبار أو تطبيق محمول على `C:`)**:
   - في تبويب **نقل البرامج (AppMove)**، تحقق أن `Windows` و`Windows Defender` و`WindowsApps` محظورة برسالة عربية واضحة.
   - انقل برنامجاً غير حرج من `C:` إلى `G:\FaddaApps\...` وتأكد من:
     1. عمل `dir /AL` وإظهار `<JUNCTION>` في المسار الأصلي على `C:`.
     2. تشغيل البرنامج بنجاح من اختصاره الأصلي.
     3. تحرير المساحة الحقيقية على `C:`.
     4. نجاح زر **«إرجاع للقرص الأصلي (Restore)»**.
5. **اختبار Undelete (بديل Disk Drill) على ملف تجريبي محذوف**:
   - أنشئ ملفاً تجريبياً على `G:` (مثلاً `G:\test_undelete_sample.txt`) واحسب `Get-FileHash` له، ثم احذفه بـ `Shift+Delete`.
   - افتح تبويب **استعادة الملفات (Undelete)**، اختر المصدر `G:` (ووجّه الاستعادة إلى مجلد على قرص آخر مثل `D:\FaddaRecovered` أو فلاشة USB — وتأكد أنه **يرفض** الاستعادة على نفس القرص `G:`).
   - نفّذ **«مسح سريع (NTFS MFT)»** واستعد الملف، ثم قارن `SHA-256` للتأكد من التطابق البايت-بالبايت.
   - اختبر أيضاً **«مسح عميق (Deep Carving)»** وتأكد أن الملفات المصنفة «غير قابل للاستعادة» معطّلة ولا يُسمح باستعادتها بشكل وهمي.
