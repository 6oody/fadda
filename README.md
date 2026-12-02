# فضّي — Fadda v1.8.4

تطبيق سطح مكتب أصلي لنظام Windows مكتوب بـ **Rust** — الإصدار المنشور حاليًا يستخدم `egui/eframe` — بدون متصفح أو موقع ويب للمستخدم العادي، ويجمع ثلاث وظائف رئيسية بأمان صارم. **المستخدم طلب إعادة تصميم الواجهة بالكامل** لأن النتيجة الحالية غير مرضية؛ راجع قسم «آخر تحقق وتسليم» و`AGENT_HANDOFF_PROMPT.md` قبل اعتبار الواجهة الحالية نهائية.

1. **التنظيف الآمن (Cleaner)**: تحليل سريع عبر NTFS `$MFT` / USN Journal، وحماية `HardGuard` + `RebuildProof` مزدوج (عند التحليل وعند الحذف)، وحجر 30 يوم (`Undo`)، مع قاعدة صارمة تمنع تخزين أي بيانات لـ Fadda على قرص `C:`.
2. **نقل البرامج الآمن (AppMove — بديل EaseUS)**: نقل البرامج من `C:` إلى قرص آخر (مثل `G:`) عبر `NTFS Directory Junctions` مع قائمة حماية شاملة (`Denylist`: Windows، برامج الحماية، التعريفات `.sys`، تطبيقات UWP، أنظمة Anti-Cheat، وكشف البرامج قيد التشغيل)، وتحقق بعد النقل وتراجع تلقائي (`Rollback`) عند أي فشل.
3. **استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)**: محرك `fadda-undelete` يعمل للقراءة فقط على القرص المصدر لجميع أنواع الملفات حتى بعد إفراغ سلة المحذوفات:
   - مسح سريع لـ NTFS `$MFT` مع إعادة بناء المسار وفحص `$Bitmap` لتصنيف صادق (`Recoverable` / `PartiallyOverwritten` / `Unrecoverable`).
   - مسح عميق (`Deep Carving`) للكلاسترات غير المخصصة فقط (الصور، المستندات، الفيديو، الصوت، الأرشيف، البرامج، SQLite).
   - رفض تلقائي للاستعادة على نفس القرص المصدر، ورفض استعادة الملفات المكتوب فوقها بالكامل.

## أجزاء المستودع

- `windows-fadda/` — مساحة عمل Rust (13 crate): المحرك، `HardGuard`، `RebuildProof`، `fadda-index`، `fadda-usn`، `fadda-mover`، `fadda-undelete`، واجهة سطح المكتب الأصلية `fadda-ui` (`egui/eframe`)، وملف التطبيق `fadda-cli` (`fadda.exe`).
- `.github/workflows/build-windows.yml` — بناء تلقائي لملف `fadda.exe` (Windows x86_64) مع `SHA-256` على GitHub Actions.
- `artifacts/fadda/` و`artifacts/api-server/` — الواجهة التطويرية والـ API المرفقة بالمستودع.

## البناء والتشغيل على Windows

```powershell
cd windows-fadda
cargo test --workspace
cargo build --release --bin fadda
```

الناتج: `windows-fadda\target\release\fadda.exe` (نقرة مزدوجة تفتح واجهة سطح المكتب الأصلية مباشرة).

راجع [`windows-fadda/CONTINUATION.md`](windows-fadda/CONTINUATION.md) و[`CHANGES.md`](CHANGES.md) لتفاصيل نتائج الاختبارات وقائمة التحقق الحية على Windows.

## آخر تحقق وتسليم

**آخر بناء موثق:** نُشر `bdd9faa` على جهاز المستخدم بعد نجاح [CI 46707255392](https://github.com/6oody/fadda/actions/runs/46707255392)، Artifact `15520530724`. حجم `fadda.exe` هو 4,770,816 بايت، SHA-256 `2E2F559DB7F96DE1CCF68E84AC8B7E0FCC31C5AA1C78E9213BAD3F3A7983EE1C`. اكتمل التقاط framebuffer للتابات الأربع، لكن الصور لم تُراجع بصريًا أو تُنقل للمستودع بسبب انقطاع Desktop، كما لم تُختبر عمليات التنظيف/النقل/الاستعادة عمليًا على هذا البناء. المستخدم غير راضٍ عن الواجهة الحالية وطلب واجهة جديدة native مبنية بـRust، سريعة وخفيفة، مع عربية سليمة. لا تستخدم WebView/Tauri دون موافقته. مرجع التسليم الحالي [AGENT_HANDOFF_PROMPT.md](AGENT_HANDOFF_PROMPT.md) و[حالة التحقق](VERIFIED-STATE.md). ما يلي سجلات تحقق تاريخية تخص commits أقدم ولا تثبت حالة الواجهة الحالية.

### التحقق الأول قبل إعادة البناء (تاريخي)

- البناء الذي اختُبر حيًا في 1 ديسمبر 2026: [Windows CI 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، commit `910540a`، كود التطبيق `b7eff42`، Artifact `15504212868`. نجحت fmt وClippy والاختبارات **64/64** وبناء الإصدار. تغييرات التسليم اللاحقة توثيق وأدلة فقط؛ راجع Actions لمعرفة أحدث تشغيل.
- نُشر هذا البناء أولًا على `G:\FaddaTask\fadda.exe`: **4,709,888 بايت**، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. ثم استُبدل بالبناء الأحدث الموضح أعلاه مع إبقائه في backup.
- **PASS**: `--selftest`، وتشغيل الواجهة الأصلية وفحص صور تبويباتها الأربعة والعربية وRTL ورسالة تعذر رؤية الأقراص. الصور من framebuffer التطبيق نفسه وليست تصويرًا لسطح المكتب.
- **PASS**: Cleaner dry-run → Delete إلى الحجر → Undo على ملف عشوائي واحد حجمه 4096 بايت داخل fixture معزول على G:. تطابقت SHA-256 قبل الحذف وفي الحجر وبعد الاستعادة؛ نُظفت بيانات الاختبار. استُخدم API التطويري لـ Undo فقط دون متصفح.
- **BLOCKED**: تعداد الأقراص في التطبيق أعاد صفر أسطر رغم أن API آخر للنظام عدّد أحرف الأقراص. AppMove يحتاج مجلد هدف مشتركًا على قرص ثانٍ غير C:. Undelete يحتاج Administrator ووسيط اختبار مخصصًا ووجهة على قرص مختلف؛ لم تُفحص بيانات المستخدم الخام.
- لا ادعاء بمساحة محررة ولا بقياس مساحة C:. راجع [أدلة البناء المختبَر](evidence/native-b7eff42/README.md)، و[قائمة التحقق](DESKTOP-SHT4V9P-CHECKLIST.md)، و[التقرير](gate_report.json).
