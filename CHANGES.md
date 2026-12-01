# Fadda v1.8 — سجل التغييرات (CHANGES)

التاريخ: 1 ديسمبر 2026 | الفرع: `agent-handoff/2026-11-29`

## 1. فك تعطل البناء والاختبارات (Phase 0 — `fadda-server` & Workspace)
- إصلاح جميع أخطاء التوافق الخمسة في `windows-fadda/crates/fadda-server/src/lib.rs`:
  - تحديث `AiSuggestion` و`NetRefVerdict` (`NetRefLabel::KnownCache`) لتطابق مخطط `fadda-core` الحالي.
  - تحديث استدعاءات `RebuildProof::evaluate_and_mint` للتوقيع الثلاثي الجديد وإرجاع 3 عناصر.
  - معالجة الحقول الاختيارية `Option<String>` في `owner_app` و`rule_id`.
  - إزالة الاستيراد غير المستخدم لـ `AuditLog` وإصلاح تحذيرات Clippy.
- إضافة 5 اختبارات انحدار (`phase0_*`) في `fadda-server`.
- إصلاح خطأ فاصل المسار (`rsplit('\\')`) في `fadda-mover` لضمان دقة الاختبارات على Linux وWindows.

## 2. استكمال نقل البرامج الآمن (AppMove — بديل EaseUS)
- تطوير `windows-fadda/crates/fadda-mover/src/lib.rs`:
  - توسيع `Denylist` لمنع نقل مكونات Windows، وبرامج الحماية (Defender, Kaspersky, Bitdefender, Avast, Malwarebytes, ESET, Norton, McAfee, CrowdStrike, SentinelOne)، وتطبيقات UWP (`WindowsApps` ووجود `AppxManifest.xml`)، والتعريفات (`.sys`)، وأنظمة Anti-Cheat (Vanguard, EasyAntiCheat, BattlEye).
  - إضافة فحص العمليات قيد التشغيل (`find_running_process_in_dir` عبر Win32 Toolhelp32) لمنع نقل برنامج مفتوح.
  - إضافة فحص NTFS (`is_ntfs_volume`) والتحقق بعد إنشاء الـ Junction (`verify_junction_post_move`: التحقق من Reparse Point + تطابق عدد وحجم الملفات + سلامة ملفات `.exe`) **قبل** حذف النسخة الاحتياطية، مع **Rollback تلقائي كامل** عند أي فشل.
- إضافة 4 اختبارات وحدة وانحدار في `fadda-mover`.

## 3. بناء استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)
- إنشاء crate جديد `windows-fadda/crates/fadda-undelete` وإضافته إلى `Cargo.toml`.
- تطبيق **Quick Scan (NTFS `$MFT`)**: قراءة السجلات المحذوفة (حتى بعد `Shift+Delete` وإفراغ سلة المحذوفات)، إعادة بناء المسار الأصلي، دعم Resident وNon-Resident `$DATA`، وقراءة `$Bitmap` (سجل MFT #6) لتحديد حالة الاستعادة بصدق (`Recoverable` / `PartiallyOverwritten` / `Unrecoverable`).
- تطبيق **Deep Scan (Carving)**: مسح الكلاسترات غير المخصصة فقط (`$Bitmap == 0`) لتوقيعات JPEG, PNG, GIF, BMP, WebP, PDF, ZIP/Office, 7z, RAR, GZIP, MP4/MOV, MP3, WAV, AVI, MKV, FLAC, OGG, EXE/DLL, SQLite.
- فرض القراءة فقط على القرص المصدر (`GENERIC_READ` مع رسالة واضحة لطلب صلاحية Administrator)، ورفض الاستعادة على نفس القرص المصدر، ورفض استعادة الملفات المصنفة `Unrecoverable`.
- إضافة 5 اختبارات شاملة على صورة NTFS اصطناعية (تطابق SHA-256 بايت-بالبايت، رفض المكتوب فوقه، تصنيف الجزئي، Deep Carving للكلاسترات الفارغة فقط، ورفض نفس القرص).

## 4. بناء واجهة سطح المكتب الأصلية (`egui/eframe`) داخل `fadda.exe`
- إنشاء `windows-fadda/crates/fadda-ui/src/desktop_gui.rs` بواجهة Rust أصلية خالصة (`eframe 0.29` / `egui 0.29`) بأربع شاشات وأزرار واضحة:
  1. **التنظيف الآمن (Cleaner)**: زر «حلّل الآن»، زر «امسح الآمن» مع تأكيد، وزر «تراجع / Undo».
  2. **نقل البرامج (AppMove)**: قائمة البرامج مع الحجم الحقيقي وسبب الحظر، وتأكيد مسبق يعرض المساحة التي سيوفرها القرص المصدر، وزر الاستعادة `Restore`.
  3. **استعادة الملفات (Undelete)**: اختيار القرص المصدر ومجلد الاستعادة على قرص آخر، أزرار «مسح سريع (MFT)» و«مسح عميق (Carving)»، تصفية حسب النوع، تعطيل الصفوف غير القابلة للاستعادة، وعرض `SHA-256` للملفات المستعادة.
  4. **الإعدادات والحماية**: تفعيل حزمة المرجع الموقعة والاستعلام السحابي المجهول، وعرض مسار تخزين Fadda (دائماً خارج `C:`).
- ربط الإطلاق الافتراضي لـ `fadda.exe` (بدون معاملات) بالواجهة الرسومية الأصلية، مع إضافة أوامر `--undelete-quick` و`--undelete-deep` و`--undelete-recover`.
- إضافة `.github/workflows/build-windows.yml` لبناء `fadda.exe` تلقائياً على `windows-latest`.

## 5. نتائج بوابات الجودة (1 ديسمبر 2026)
- `cargo fmt --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 تحذيرات)
- `cargo test --workspace`: **55/55 PASS** (0 فشل، 0 متجاهل)
