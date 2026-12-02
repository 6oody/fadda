# Fadda v2.0 — سجل التغييرات (CHANGES)

التاريخ: 2 ديسمبر 2026 | الفرع: `agent-handoff/2026-11-29`

## 0.1 إعادة بناء الواجهة بالكامل بـ Rust أصلي (Win32 + Direct2D + DirectWrite + WIC) — `d32d560` (2 ديسمبر 2026)
- **إزالة `egui/eframe` بالكامل** وحذف `desktop_gui.rs` و`arabic_rtl.rs` وإسقاط ~150 crate من `Cargo.lock` (تقليص 2,695 سطراً من lockfile).
- **واجهة سطح مكتب ويندوز أصلية خالصة بـ Rust (`windows 0.58`)**:
  - `fadda-ui/src/state.rs`: حالة تطبيق موحّدة + نتائج عمليات مصنّفة (`ActionResult::Ok | Info | Err`) + تهيئة غير حاجبة (`WorkerCmd::Init`) للأقراص والحجر المؤقت + حفظ `first_error` في نتائج استعادة المحذوفات.
  - `fadda-ui/src/layout.rs`: محرك تخطيط Fluent عربي RTL أصلي بشريط تنقل جانبي أيمن وأيقونات متجهية ووضعين فاتح/داكن بتباين WCAG AA، مع شريط تمرير RTL وعرض تنبيهات `UiSummary` وتأكيدات مضمّنة.
  - `fadda-ui/src/win_d2d.rs`: مُصيّر Win32 + Direct2D + DirectWrite (`Segoe UI`) + WIC PNG (`--render-preview <DIR> [--demo]`) + مزامنة شريط عنوان ويندوز (`DWMWA_USE_IMMERSIVE_DARK_MODE`) + دعم Per-Monitor-V2 DPI + منتقي مجلدات ويندوز الأصلي (`IFileOpenDialog` / `FOS_PICKFOLDERS`).
- **إصلاحات المحرك والخلفية**:
  - استبدال استدعاءات `reg.exe` الفرعية في `fadda-mover` باستعلامات Win32 `advapi32` FFI المباشرة.
  - إضافة `SafeExecutor::has_quarantine_slots()` في `fadda-exec` حتى لا يُفعَّل زر الاسترجاع عند فراغ الحجر.
- **نتائج التحقق (Windows CI Run `46808955340` على `d32d560` — PASS)**:
  - `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (64/64), release build, smoke test, وتصيير 9 لقطات Direct2D + DirectWrite: كلها **PASS**.
  - حجم `fadda.exe`: **1,209,856 بايت (1.15 MB)** بدلاً من `4,770,816` بايت (4.55 MB) — **انخفاض 74.6%**.
  - `SHA-256`: `C9B0A7C6C05F08C53808025075B5286C4832EFE0A206BF502031C21EE28ACF27`، Artifact `15570337540`.
  - المراجعة البصرية لجميع لقطات Direct2D + DirectWrite (CI + Windows 10 22H2 الحي تحت `evidence/native-d32d560/`): **PASS**.
  - النشر والفحص الحي الكامل على `DESKTOP-SHT4V9P` (`G:\FaddaTask\fadda.exe`): **PASS** (النسخة الاحتياطية `G:\FaddaTask\backups\fadda-pre-d32d560-20261202.exe`، مطابقة `SHA-256` و`PE x64`، `--selftest` `1072 ms`، `--render-preview` `1019 ms`، `--serve` `550 ms` بـ `6.43 MB` RAM، واختبار Cleaner كامل `--dry` -> `--delete` -> حجر -> `restore-last` مع مطابقة `SHA-256 = ABA13E2F...`). AppMove الحي وUndelete الخام الحي يبقيان **BLOCKED** لعدم وجود قرص اختبار ثانٍ مصرح به أو وسيط خام مخصص.

## 0. إصلاحات الأداء ثم قرار إعادة تصميم الواجهة — `bdd9faa` (2 ديسمبر 2026)
- أصلح commit `e534520` نوافذ CMD الظاهرة من استدعاءات `reg` عبر `CREATE_NO_WINDOW`، وخفّض استعلامات Windows services المتكررة، واستبعد المجلدات المحظورة قبل قياسها.
- نقل العمليات الثقيلة في واجهة egui إلى worker خلفي، أزال قائمة «مراجعة» اليدوية من Cleaner، وحسّن عرض البرامج والـtoolbar.
- GitHub Actions run `46707255392` على `bdd9faa` **PASS**؛ artifact `15520530724`. نُشر binary بحجم `4,770,816` بايت وSHA-256 `2E2F559DB7F96DE1CCF68E84AC8B7E0FCC31C5AA1C78E9213BAD3F3A7983EE1C` على `G:\FaddaTask\fadda.exe`.
- تم التقاط framebuffer للتبويبات الأربعة على جهاز المستخدم، لكن لم تُراجع الصور بصريًا أو تُنقل للمستودع بسبب انقطاع اتصال Desktop.
- **النتيجة غير مرضية للمستخدم** رغم نجاح البناء والنشر. طلب المستخدم واجهة جديدة ملائمة لهدف السرعة والخفة مع Rust. هذا يفتح القرار السابق عن egui؛ لا تستبدلها بـWebView/Tauri دون موافقة صريحة. راجع `AGENT_HANDOFF_PROMPT.md` قبل المتابعة.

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
- بناء `fadda.exe` (x86_64 MSVC PE32+) بنجاح عبر GitHub Actions Run `46624113388`:
  - الحجم: `4,667,904 bytes`
  - البصمة `SHA-256`: `4E5524F2F0F4D4E90AEA6A00A7A7A3796A80C5620070D425FE5F2C0CC58E7809`
  - التحقق من ترويسة PE32+: `MZ` + `PE\0\0` + `0x8664` (x86_64) + `0x020b` (PE32+) — **PASS**
- Artifact `fadda-v1.8-windows-x86_64` (ID `15473723044`) يحتوي `fadda.exe` وملف SHA-256 و`fadda-v1.8-src.zip` مع برومت التسليم وخطة الاستكمال.

## 5. نتائج بوابات الجودة (Windows CI + Linux Sandbox)
- Windows CI Run `46624113388`: **نجاح**؛ خطوات `fmt` و`clippy -D warnings` و`cargo test --workspace` وبناء الإصدار وتجميع حزمة المصدر ورفع الـ Artifact كلها **PASS**، ونتيجة الاختبارات **58/58**.
- Linux: `cargo fmt --check` و`cargo clippy --workspace --all-targets -- -D warnings` نجحا محلياً. محاولة `cargo test --workspace` انتهت بمهلة التنفيذ المحلية (300 ثانية) أثناء التجميع؛ لذلك لم تُسجّل كنجاح Linux، واختبارات Windows CI الكاملة هي دليل نجاح الاختبارات.

## 6. إعادة الواجهة إلى تصميم Native وتحديث التسليم — 1 ديسمبر 2026

- استُبعد تشغيل المتصفح/React من التطبيق النهائي بناءً على طلب المستخدم. واجهة Windows هي Rust `egui/eframe` فقط، بلا متصفح أو WebView.
- استعيد تصميم الواجهة القديمة كمرجع بصري، وأضيف compact RTL toolbar، البطاقات، الحالات الفارغة، شريط الأقراص ورسالة صريحة عند تعذّر اكتشاف الأقراص ضمن صلاحيات التشغيل. أضيف تمرير للصفحات.
- أضيف وضع FADDA_GUI_CAPTURE_DIR لالتقاط framebuffer التطبيق للتبويبات الأربعة، واختبارات layout/BMP. صور bd98ced محفوظة في evidence/native-bd98ced؛ وهي دليل للنسخة bd98ced تحديداً وليست لآخر نسخة.
- CI الأحدث: Run `46678897097` على commit التوثيق `910540a` (كود التطبيق من `b7eff42`)، Artifact ID `15504212868`، **PASS**؛ `cargo test --workspace` نجح بـ64 اختباراً، منها 8 لـfadda-ui. حجم exe `4,709,888` وSHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`.
- عند إعداد هذا التسليم الأول كانت النسخة المنشورة `bd98ced`. استُبدلت لاحقًا في الفحص الحي الموثق في القسم التالي؛ هذه المعلومة تاريخية وليست حالة النشر الحالية.

## 7. نشر البناء الأخضر وإكمال اختبار Cleaner حيًا — 1 ديسمبر 2026

- نُشر Artifact `15504212868` من Run `46678897097` على الجهاز. تحققت بصمة ZIP الرسمية `DD1028CEC433BF85E59621B2257F11B261546BD423E4CACF0F90260FAA309AF9`، وبصمة exe المرفقة وحجمه وترويسة x64. نُزّل ZIP على Windows عبر nightly.link وقورنت بايتاته ببصمة GitHub الرسمية؛ لم تُستخدم أي بيانات اعتماد محلية.
- النسخة الاحتياطية: `G:\FaddaTask\bin\backups\fadda-before-ci46678897097-20261201-182343.exe`، SHA-256 `960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E`.
- **PASS**: selftest، وcapture-complete، وفحص صور التبويبات الأربع من البناء المنشور نفسه؛ RTL والعربية متصلان، ورسالة غياب الأقراص واضحة وزر التحليل معطل حين تكون القائمة فارغة.
- **PASS**: اختبار Cleaner لملف `.tmp` عشوائي 4096 بايت داخل `G:\FaddaTask\fixtures` بتخزين مستقل. dry-run سجّل SAFE و`user_temp` للمجلد التجريبي وحده. الحذف أنشأ slot واحدًا بالحجر، ثم `POST /api/quarantine/restore-last` أعاد الملف دون تغيير SHA-256. الحجر أصبح فارغًا، وحُذفت بيانات fixture المملوكة للاختبار بعد التحقق. لم يُستخدم المتصفح؛ هذا اختبار لمحرك Undo وليس نقرة GUI.
- **BLOCKED**: AppMove بلا هدف اختبار مشترك على قرص آخر؛ Undelete بلا Administrator أو وسيط اختبار خام مخصص ووجهة منفصلة. لم يُنقل برنامج مثبت، ولم يُحذف payload للاستعادة، ولم يُنفذ raw scan على قرص المستخدم.
- أدلة `evidence/native-b7eff42/` تربط النتائج بالبناء المختبَر. لا تعديل لكود Rust في هذا الاستكمال؛ تشغيل CI لاحق لتغليف الوثائق لا يجعل اختبار binary آخر مثبتًا تلقائيًا.

## 8. إعادة التحقق على أحدث artifact وتثبيت حدود الوصول

- CI `46692669876` على `cc781aa` نجح بكامل خطوات fmt/Clippy/tests/build/smoke/package، Artifact `15513860230`.
- اختلفت بصمة exe المعاد بناؤه؛ لذلك نُشر الأحدث بعد backup والتحقق من ZIP وSHA وPE x64، وأعيدت أربع صور الواجهة وselftest وCleaner كاملًا على **الملف الجديد نفسه**. exe SHA-256 `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`؛ الحجم `4709888`.
- Cleaner: ملف عشوائي جديد 4096 بايت، SHA قبل/في الحجر/بعد Undo `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`، ثم cleanup ناجح. الأدلة `evidence/native-cc781aa/`.
- Desktop رفض مشاركة هدف AppMove لأن المجلد غير موجود. لم يحاول الوكيل إنشاءه خارج المشاركات. AppMove وUndelete باقيان **BLOCKED** بأدلة محددة، لا PASS.
- `VERIFIED-STATE.md` والتقرير هما مرجع الحالة الحالية؛ بقيت أدلة البناء السابق كسجل تاريخي. مزامنة النتائج النهائية توثيق وأدلة فقط `[skip ci]`، دون تغيير كود Rust أو إعادة بناء غير مختبَرة.
