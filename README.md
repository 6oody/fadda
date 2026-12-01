# فضّي — Fadda v1.8.4

تطبيق سطح مكتب أصلي لنظام Windows مكتوب بـ **Rust** بواجهة رسومية أصلية (`egui/eframe`) — بدون متصفح، بدون موقع ويب، وبدون الحاجة لسطر الأوامر للمستخدم العادي — يجمع ثلاث وظائف رئيسية بأمان صارم:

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

**التحديث النهائي:** نُشر واختُبر أيضًا بناء [CI 46692669876](https://github.com/6oody/fadda/actions/runs/46692669876) من `cc781aa`، Artifact `15513860230`، SHA-256 `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`. نجحت صور الواجهة وselftest وCleaner Delete/Undo مجددًا. مرجع الحالة الحالية [VERIFIED-STATE.md](VERIFIED-STATE.md) و[أدلة النسخة الأحدث](evidence/native-cc781aa/README.md). AppMove وUndelete باقيان BLOCKED.

### التحقق الأول قبل إعادة البناء (تاريخي)

- البناء الذي اختُبر حيًا في 1 ديسمبر 2026: [Windows CI 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، commit `910540a`، كود التطبيق `b7eff42`، Artifact `15504212868`. نجحت fmt وClippy والاختبارات **64/64** وبناء الإصدار. تغييرات التسليم اللاحقة توثيق وأدلة فقط؛ راجع Actions لمعرفة أحدث تشغيل.
- نُشر هذا البناء أولًا على `G:\FaddaTask\fadda.exe`: **4,709,888 بايت**، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. ثم استُبدل بالبناء الأحدث الموضح أعلاه مع إبقائه في backup.
- **PASS**: `--selftest`، وتشغيل الواجهة الأصلية وفحص صور تبويباتها الأربعة والعربية وRTL ورسالة تعذر رؤية الأقراص. الصور من framebuffer التطبيق نفسه وليست تصويرًا لسطح المكتب.
- **PASS**: Cleaner dry-run → Delete إلى الحجر → Undo على ملف عشوائي واحد حجمه 4096 بايت داخل fixture معزول على G:. تطابقت SHA-256 قبل الحذف وفي الحجر وبعد الاستعادة؛ نُظفت بيانات الاختبار. استُخدم API التطويري لـ Undo فقط دون متصفح.
- **BLOCKED**: تعداد الأقراص في التطبيق أعاد صفر أسطر رغم أن API آخر للنظام عدّد أحرف الأقراص. AppMove يحتاج مجلد هدف مشتركًا على قرص ثانٍ غير C:. Undelete يحتاج Administrator ووسيط اختبار مخصصًا ووجهة على قرص مختلف؛ لم تُفحص بيانات المستخدم الخام.
- لا ادعاء بمساحة محررة ولا بقياس مساحة C:. راجع [أدلة البناء المختبَر](evidence/native-b7eff42/README.md)، و[قائمة التحقق](DESKTOP-SHT4V9P-CHECKLIST.md)، و[التقرير](gate_report.json).
