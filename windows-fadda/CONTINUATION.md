# تسليم الاستكمال — فضّي (Fadda v1.8)

آخر تحديث: 1 ديسمبر 2026 — فرع `agent-handoff/2026-11-29`

## الهدف

تطبيق سطح مكتب Windows أصلي خالص بـ Rust (`fadda.exe`) بواجهة رسومية `egui/eframe` بأزرار واضحة (بدون موقع ويب وبدون سطر أوامر للمستخدم العادي)، يجمع بين:
1. **التنظيف الآمن (Cleaner)** — مع الحفاظ الكامل على الأهداف السبعة الأصلية و`HardGuard` و`RebuildProof` المزدوج وحجر 30 يوم (Undo) ومنع تخزين أي بيانات عمل لـ Fadda على `C:`.
2. **نقل البرامج الآمن (AppMove — بديل EaseUS)** — عبر `NTFS Directory Junctions` مع `Denylist` شاملة (نظام Windows، برامج الحماية، التعريفات `.sys`، تطبيقات UWP، أنظمة Anti-Cheat، وخدمات النظام الحرجة وخدمات Registry المسجّلة، وكشف البرامج قيد التشغيل)، وفحص NTFS والمساحة، والتحقق بعد النقل (الملفات التنفيذية + اختصارات `.lnk` + إدخالات `Uninstall`) قبل حذف النسخة الاحتياطية مع **Rollback تلقائي** عند أي فشل.
3. **استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)** — محرك `fadda-undelete` يعمل للقراءة فقط (`GENERIC_READ`) لجميع أنواع الملفات حتى بعد إفراغ سلة المحذوفات: Quick Scan (`$MFT` + `$Bitmap` مع fail-closed إذا تعذرت قراءة `$Bitmap`) وDeep Scan (Carving للكلاسترات غير المخصصة فقط)، مع رفض الاستعادة على نفس القرص ورفض استعادة الملفات المكتوب فوقها بالكامل.

## الحالة المُقاسة والمُتحقق منها (Windows CI `x86_64-pc-windows-msvc` + Linux Sandbox)

- **GitHub Actions Run**: `46562030693` (`https://github.com/6oody/fadda/actions/runs/46562030693`) — **SUCCESS**
- **`cargo fmt --check`**: **PASS** (Windows + Linux)
- **`cargo clippy --workspace --all-targets -- -D warnings`**: **PASS** — 0 تحذيرات (Windows + Linux)
- **`cargo test --workspace`**: **PASS — 58/58 اختبار ناجح** (Windows + Linux: `fadda` 4، `fadda-ai` 1، `fadda-core` 4، `fadda-exec` 2، `fadda-guard` 3، `fadda-index` 13، `fadda-mover` 6، `fadda-netref` 2، `fadda-proof` 7، `fadda-server` 5، `fadda-ui` 2، `fadda-undelete` 6، `fadda-usn` 3)
- **ملف `fadda.exe` (x86_64 Windows PE32+)**:
  - تم بناؤه والتحقق منه: `MZ` + `PE\0\0` + `machine=0x8664` + `opt_magic=0x020b` (PE32+)
  - الحجم: **`4,667,904 bytes`** (~4.45 MB)
  - `SHA-256`: **`CDFAD7F0B2FE032F922B960975F40CA34585257B891E6B71B09651DE1B923193`**
  - GitHub Actions Artifact: `fadda-v1.8-windows-x86_64` (ID `15445699453`)

## ما يتطلب التحقق الحي على جهاز المستخدم (DESKTOP-SHT4V9P)

راجع `DESKTOP-SHT4V9P-CHECKLIST.md` لخطوات التحقق الحية على Windows 10 Home (`C:` 128 GB SSD ~9 MB متاح، `G:` 1 TB HDD): تشغيل `fadda.exe` من `G:\Fadda\` بصلاحية Administrator، اختبار `--selftest` و`--drives` و`--dry C:\`، فتح الواجهة الرسومية الأصلية واختبار Cleaner + Undo، اختبار AppMove + `<JUNCTION>` + الاختصارات + Restore، واختبار Undelete على ملف تجريبي محذوف مع مقارنة `SHA-256`.
