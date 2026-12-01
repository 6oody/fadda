# تسليم الاستكمال — فضّي (Fadda v1.8)

آخر تحديث: 1 ديسمبر 2026 — فرع `agent-handoff/2026-11-29` — HEAD `5493794`

## الهدف

تطبيق سطح مكتب Windows أصلي خالص بـ Rust (`fadda.exe`) بواجهة رسومية `egui/eframe` بأزرار واضحة (بدون موقع ويب وبدون سطر أوامر للمستخدم العادي)، يجمع بين:
1. **التنظيف الآمن (Cleaner)** — مع الحفاظ الكامل على الأهداف السبعة الأصلية و`HardGuard` و`RebuildProof` المزدوج وحجر 30 يوم (Undo) ومنع تخزين أي بيانات عمل لـ Fadda على `C:`.
2. **نقل البرامج الآمن (AppMove — بديل EaseUS)** — عبر `NTFS Directory Junctions` مع `Denylist` شاملة (نظام Windows، برامج الحماية، التعريفات `.sys`، تطبيقات UWP، أنظمة Anti-Cheat، وخدمات النظام الحرجة وخدمات Registry المسجّلة، وكشف البرامج قيد التشغيل)، وفحص NTFS والمساحة، والتحقق بعد النقل (الملفات التنفيذية + اختصارات `.lnk` + إدخالات `Uninstall`) قبل حذف النسخة الاحتياطية مع **Rollback تلقائي** عند أي فشل.
3. **استعادة الملفات المحذوفة (Undelete — بديل Disk Drill)** — محرك `fadda-undelete` يعمل للقراءة فقط (`GENERIC_READ`) لجميع أنواع الملفات حتى بعد إفراغ سلة المحذوفات: Quick Scan (`$MFT` + `$Bitmap` مع fail-closed إذا تعذرت قراءة `$Bitmap`) وDeep Scan (Carving للكلاسترات غير المخصصة فقط)، مع رفض الاستعادة على نفس القرص ورفض استعادة الملفات المكتوب فوقها بالكامل.

## الحالة المُقاسة والمُتحقق منها (Windows CI `x86_64-pc-windows-msvc` + Linux Sandbox)

- **GitHub Actions Run**: `46622562187` (`https://github.com/6oody/fadda/actions/runs/46622562187`) — **SUCCESS** على الالتزام `7503a1b`
- **`cargo fmt --check`**: **PASS** (Windows + Linux)
- **`cargo clippy --workspace --all-targets -- -D warnings`**: **PASS** — 0 تحذيرات (Windows + Linux)
- **`cargo test --workspace`**: **Windows CI PASS — 58/58** (Windows: `fadda` 4، `fadda-ai` 1، `fadda-core` 4، `fadda-exec` 2، `fadda-guard` 3، `fadda-index` 13، `fadda-mover` 6، `fadda-netref` 2، `fadda-proof` 7، `fadda-server` 5، `fadda-ui` 2، `fadda-undelete` 6، `fadda-usn` 3). محاولة Linux انتهت بمهلة محلية أثناء التجميع ولم تُسجّل كنجاح.
- خطوات Windows CI المنفصلة (`fmt`، `clippy -D warnings`، `cargo test --workspace`، release build، حساب SHA-256، تجميع المصدر، ورفع Artifact): **كلها PASS**؛ الاختبارات **58/58**.
- **ملف `fadda.exe` (x86_64 Windows PE32+)**:
  - تم بناؤه والتحقق منه: `MZ` + `PE\0\0` + `machine=0x8664` + `opt_magic=0x020b` (PE32+)
  - الحجم: **`4,667,904 bytes`** (~4.45 MB)
  - `SHA-256`: **`0903EDECD358443F90B73C2F1EC0C7B2DE7308453649248180795AEA0964DECB`**
  - GitHub Actions Artifact: `fadda-v1.8-windows-x86_64` (ID `15473876360`)، ويشمل `fadda-v1.8-src.zip` وملفات التحقق.

## حالة التحقق المحلي والخطوات المتبقية

- Linux: `cargo fmt --check` و`cargo clippy --workspace --all-targets -- -D warnings` نجحا؛ محاولة `cargo test --workspace` تجاوزت مهلة الـ 300 ثانية أثناء إعادة التجميع. اعتمد Windows CI أعلاه كدليل اختبارات workspace الكاملة.
- لم يتم بعد تشغيل التحقق الحي على `DESKTOP-SHT4V9P`. اتبع `../DESKTOP-SHT4V9P-CHECKLIST.md`، وسجّل نتائج كل خطوة قبل تغيير أي ملفات أو إعدادات النظام.
- خطة الاستكمال وبرومت الوكيل التالي موجودان في `../NEXT_STEPS.md` و`../AGENT_HANDOFF_PROMPT.md`.

## ما يتطلب التحقق الحي على جهاز المستخدم (DESKTOP-SHT4V9P)

راجع `DESKTOP-SHT4V9P-CHECKLIST.md` لخطوات التحقق الحية على Windows 10 Home (`C:` 128 GB SSD ~9 MB متاح، `G:` 1 TB HDD): تشغيل `fadda.exe` من `G:\Fadda\` بصلاحية Administrator، اختبار `--selftest` و`--drives` و`--dry C:\`، فتح الواجهة الرسومية الأصلية واختبار Cleaner + Undo، اختبار AppMove + `<JUNCTION>` + الاختصارات + Restore، واختبار Undelete على ملف تجريبي محذوف مع مقارنة `SHA-256`.
