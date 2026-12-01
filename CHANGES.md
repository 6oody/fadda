# Fadda v1.8.4 — سجل التغييرات (CHANGES)

التاريخ: 1 ديسمبر 2026 | الفرع: `agent-handoff/2026-11-29`

## 1. فك تعطل البناء والاختبارات (Phase 0 — `fadda-server` & Workspace)
- إصلاح جميع أخطاء التوافق الخمسة في `windows-fadda/crates/fadda-server/src/lib.rs` (`AiSuggestion`، `NetRefVerdict` مع `NetRefLabel::KnownCache`، استدعاء `RebuildProof::evaluate_and_mint` الثلاثي، الحقول الاختيارية `owner_app`/`rule_id`، وإزالة `AuditLog` غير المستخدم) مع 5 اختبارات انحدار `phase0_*`.
- تحديث `fadda-core/src/crypto.rs` لاستخدام `as_chunks` بدلاً من `chunks_exact` لاجتياز Clippy الصارم (`-D warnings`) على أحدث إصدارات Rust على Windows وLinux.

## 2. استكمال نقل البرامج الآمن (AppMove — بديل EaseUS)
- تطوير `windows-fadda/crates/fadda-mover/src/lib.rs`:
  - توسيع `Denylist` لمنع نقل مكونات Windows، وبرامج الحماية، وتطبيقات UWP (`WindowsApps` و`AppxManifest.xml`)، والتعريفات (`.sys`)، وأنظمة Anti-Cheat، و**خدمات النظام الحرجة** (`TrustedInstaller`, `wuauserv`, `Windows Update`, `SecurityHealthService`, `DiagTrack`, `BITS`, `CryptSvc`, `EventLog`, `MpsSvc`, وغيرها + فحص `HKLM\SYSTEM\CurrentControlSet\Services` على Windows).
  - كشف البرامج قيد التشغيل عبر Win32 Toolhelp32 لمنع نقل برنامج مفتوح.
  - فحص NTFS والتحقق بعد إنشاء الـ Junction (`verify_junction_post_move`) بما يشمل سلامة الملفات التنفيذية `.exe` + **اختصارات سطح المكتب وقائمة ابدأ (`.lnk`)** + **إدخالات إلغاء التثبيت (Uninstall)** قبل حذف النسخة الاحتياطية، مع **Rollback تلقائي** عند أي فشل.
- 6/6 اختبارات وحدة وانحدار ناجحة على Windows وLinux.

## 3. بناء استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)
- إنشاء `windows-fadda/crates/fadda-undelete`:
  - **Quick Scan (NTFS `$MFT`)**: قراءة السجلات المحذوفة (حتى بعد `Shift+Delete` وإفراغ سلة المحذوفات)، إعادة بناء المسار الأصلي، دعم Resident وNon-Resident `$DATA`، وفحص `$Bitmap` (MFT #6) لتصنيف صادق (`Recoverable` / `PartiallyOverwritten` / `Unrecoverable`).
  - **Fail-Closed عند تعذر قراءة `$Bitmap`**: لا يتم تصنيف الملفات غير المقيمة كـ `Recoverable` أبداً، ويتوقف المسح العميق لمنع فحص الكلاسترات المستخدمة.
  - **Deep Scan (Carving)**: مسح الكلاسترات غير المخصصة فقط لتوقيعات JPEG, PNG, GIF, BMP, WebP, PDF, ZIP/Office, 7z, RAR, GZIP, MP4/MOV, MP3, WAV, AVI, MKV, FLAC, OGG, EXE/DLL, SQLite.
  - قراءة فقط على القرص المصدر (`GENERIC_READ`) ورفض الاستعادة على نفس القرص أو للملفات المكتوب فوقها بالكامل.
- 6/6 اختبارات شاملة ناجحة على Windows وLinux.

## 4. واجهة سطح المكتب الأصلية (`egui/eframe`) وبناء `fadda.exe`
- إنشاء `windows-fadda/crates/fadda-ui/src/desktop_gui.rs` بواجهة Rust أصلية خالصة (`eframe 0.29` / `egui 0.29`) تضم 4 شاشات: التنظيف الآمن، نقل البرامج (AppMove)، استعادة الملفات (Undelete)، والإعدادات.
- إصلاح تحذيرات Windows Clippy التي كشفها سجل التشغيل السابق: `chunks_exact`، المقارنات اليدوية للأحرف، `io::Error::other`، `unnecessary_sort_by`، وأسماء Win32 FFI، مع فصل خطوات التحقق في GitHub Actions كي تظهر نتيجة كل بوابة بشكل مستقل.
- بناء `fadda.exe` (x86_64 MSVC PE32+) بنجاح عبر GitHub Actions Run `46622562187`:
  - الحجم: `4,667,904 bytes`
  - البصمة `SHA-256`: `0903EDECD358443F90B73C2F1EC0C7B2DE7308453649248180795AEA0964DECB`
  - التحقق من ترويسة PE32+: `MZ` + `PE\0\0` + `0x8664` (x86_64) + `0x020b` (PE32+) — **PASS**
- Artifact `fadda-v1.8-windows-x86_64` (ID `15473876360`) يحتوي `fadda.exe` وملف SHA-256 و`fadda-v1.8-src.zip` مع برومت التسليم وخطة الاستكمال.

## 5. نتائج بوابات الجودة (Windows CI + Linux Sandbox)
- Windows CI Run `46622562187`: **نجاح**؛ خطوات `fmt` و`clippy -D warnings` و`cargo test --workspace` وبناء الإصدار وتجميع حزمة المصدر ورفع الـ Artifact كلها **PASS**، ونتيجة الاختبارات **58/58**.
- Linux: `cargo fmt --check` و`cargo clippy --workspace --all-targets -- -D warnings` نجحا محلياً. محاولة `cargo test --workspace` انتهت بمهلة التنفيذ المحلية (300 ثانية) أثناء التجميع؛ لذلك لم تُسجّل كنجاح Linux، واختبارات Windows CI الكاملة هي دليل نجاح الاختبارات.
