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

- Windows CI Run [`46624877405`](https://github.com/6oody/fadda/actions/runs/46624877405) على الالتزام `c8c6d3b`: `fmt` و`clippy -D warnings` و`cargo test --workspace` وبناء الإصدار وتجميع المصدر ورفع Artifact كلها **PASS**؛ 58/58 اختبار ناجح.
- حجم `fadda.exe`: `4,667,904` بايت؛ SHA-256: `6E2456AC33246ABBF52D8E7E50B243F681420D6F0D27F9EBBDB433E1FA6596E7` (Artifact `15473958313`).
- التحقق الحي على **DESKTOP-SHT4V9P** (`G:\FaddaTask\fadda.exe`): `--selftest` **PASS**، و`--dry C:\` بصلاحية Administrator **PASS** بوضع `MFT_DIRECT` (`1,749,760/1,749,760` سجل MFT، مطابقة مساحة **99.80%** عبر `FSCTL_GET_NTFS_VOLUME_DATA`).
- راجع [`DESKTOP-SHT4V9P-CHECKLIST.md`](DESKTOP-SHT4V9P-CHECKLIST.md) و[`gate_report.json`](gate_report.json) لبقية الخطوات (`NOT RUN`: `--drives`، GUI، Cleaner Delete/Undo، AppMove، Undelete).
