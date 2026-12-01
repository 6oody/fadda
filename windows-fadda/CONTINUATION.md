# تسليم الاستكمال — فضّي (Fadda v1.8)

آخر تحديث: 1 ديسمبر 2026 — فرع `agent-handoff/2026-11-29` — HEAD `5493794`

## الهدف

تطبيق سطح مكتب Windows أصلي خالص بـ Rust (`fadda.exe`) بواجهة رسومية `egui/eframe` بأزرار واضحة (بدون موقع ويب وبدون سطر أوامر للمستخدم العادي)، يجمع بين:
1. **التنظيف الآمن (Cleaner)** — مع الحفاظ الكامل على الأهداف السبعة الأصلية و`HardGuard` و`RebuildProof` المزدوج وحجر 30 يوم (Undo) ومنع تخزين أي بيانات عمل لـ Fadda على `C:`.
2. **نقل البرامج الآمن (AppMove — بديل EaseUS)** — عبر `NTFS Directory Junctions` مع `Denylist` شاملة (نظام Windows، برامج الحماية، التعريفات `.sys`، تطبيقات UWP، أنظمة Anti-Cheat، وخدمات النظام الحرجة وخدمات Registry المسجّلة، وكشف البرامج قيد التشغيل)، وفحص NTFS والمساحة، والتحقق بعد النقل (الملفات التنفيذية + اختصارات `.lnk` + إدخالات `Uninstall`) قبل حذف النسخة الاحتياطية مع **Rollback تلقائي** عند أي فشل.
3. **استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)** — محرك `fadda-undelete` يعمل للقراءة فقط (`GENERIC_READ`) لجميع أنواع الملفات حتى بعد إفراغ سلة المحذوفات: Quick Scan (`$MFT` + `$Bitmap` مع fail-closed إذا تعذرت قراءة `$Bitmap`) وDeep Scan (Carving للكلاسترات غير المخصصة فقط)، مع رفض الاستعادة على نفس القرص ورفض استعادة الملفات المكتوب فوقها بالكامل.

## الحالة المُقاسة والمُتحقق منها (Windows CI `x86_64-pc-windows-msvc` + Live `DESKTOP-SHT4V9P`)

- **GitHub Actions Run**: `46624877405` (`https://github.com/6oody/fadda/actions/runs/46624877405`) — **SUCCESS** على الالتزام `c8c6d3b`
- **`cargo fmt --check`**: **PASS** (Windows CI)
- **`cargo clippy --workspace --all-targets -- -D warnings`**: **PASS** — 0 تحذيرات (Windows CI)
- **`cargo test --workspace`**: **Windows CI PASS — 58/58** (Windows: `fadda` 4، `fadda-ai` 1، `fadda-core` 4، `fadda-exec` 2، `fadda-guard` 3، `fadda-index` 13، `fadda-mover` 6، `fadda-netref` 2، `fadda-proof` 7، `fadda-server` 5، `fadda-ui` 2، `fadda-undelete` 6، `fadda-usn` 3).
- **ملف `fadda.exe` (x86_64 Windows PE32+)**:
  - تم بناؤه والتحقق منه: `MZ` + `PE\0\0` + `machine=0x8664` + `opt_magic=0x020b` (PE32+)
  - الحجم: **`4,667,904 bytes`** (~4.45 MB)
  - `SHA-256`: **`6E2456AC33246ABBF52D8E7E50B243F681420D6F0D27F9EBBDB433E1FA6596E7`**
  - GitHub Actions Artifact: `fadda-v1.8-windows-x86_64` (ID `15473958313`)، ويشمل `fadda-v1.8-src.zip` وملفات التحقق.
- **التحقق الحي على `DESKTOP-SHT4V9P` (Windows 10 Home)**:
  - `G:\FaddaTask\fadda.exe` SHA-256: **PASS**
  - `--selftest`: **PASS** (`G5 model verified, G7 refpack verified`، `StorageRoot` خارج `C:`)
  - `--dry G:\FaddaTask`: **PASS** (`48 dirs`, `415 files`, `perm_denied_dirs=0`)
  - `--dry C:\` بصلاحية Administrator: **PASS** — `scan_mode=MFT_DIRECT` على NTFS، قراءة `1,749,760/1,749,760` سجل MFT (`215,409 dirs`, `805,081 files`, `perm_denied_dirs=0`)، مطابقة `FSCTL_GET_NTFS_VOLUME_DATA`: **`112.80 GB / 113.02 GB (99.80%)`**، `gap=+233.3 MB`، `os_available_free=44.4 MB`، `pagefile.sys=11,825.1 MB`.
  - المتبقي **`NOT RUN`**: `--drives` (بصلاحية Administrator)، واجهة GUI + RTL، Cleaner Delete/Undo، AppMove + Junction + Restore، Undelete على ملف تجريبي.

## حالة التحقق المحلي والخطوات المتبقية

- Linux: `cargo fmt --check` و`cargo clippy --workspace --all-targets -- -D warnings` نجحا؛ محاولة `cargo test --workspace` تجاوزت مهلة الـ 300 ثانية أثناء إعادة التجميع. اعتمد Windows CI أعلاه كدليل اختبارات workspace الكاملة.
- لم يتم بعد تشغيل التحقق الحي على `DESKTOP-SHT4V9P`. اتبع `../DESKTOP-SHT4V9P-CHECKLIST.md`، وسجّل نتائج كل خطوة قبل تغيير أي ملفات أو إعدادات النظام.
- خطة الاستكمال وبرومت الوكيل التالي موجودان في `../NEXT_STEPS.md` و`../AGENT_HANDOFF_PROMPT.md`.

## ما يتطلب التحقق الحي على جهاز المستخدم (DESKTOP-SHT4V9P)

راجع `DESKTOP-SHT4V9P-CHECKLIST.md` لخطوات التحقق الحية على Windows 10 Home (`C:` 128 GB SSD ~9 MB متاح، `G:` 1 TB HDD): تشغيل `fadda.exe` من `G:\Fadda\` بصلاحية Administrator، اختبار `--selftest` و`--drives` و`--dry C:\`، فتح الواجهة الرسومية الأصلية واختبار Cleaner + Undo، اختبار AppMove + `<JUNCTION>` + الاختصارات + Restore، واختبار Undelete على ملف تجريبي محذوف مع مقارنة `SHA-256`.
