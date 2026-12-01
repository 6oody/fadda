# خطة استكمال Fadda — حالة 1 ديسمبر 2026

## الحالة المؤكدة

- المستودع: `https://github.com/6oody/fadda`
- الفرع: `agent-handoff/2026-11-29`
- آخر التزام كود مؤكد: `5493794` (ثم يُضاف التزام توثيق التسليم على هذا الفرع).
- Windows CI Run [`46623187150`](https://github.com/6oody/fadda/actions/runs/46623187150) نجح على `e27304a`:
  - `cargo fmt --check` — PASS.
  - `cargo clippy --workspace --all-targets -- -D warnings` — PASS.
  - `cargo test --workspace` — PASS، 58/58.
  - `cargo build --release --bin fadda` — PASS.
  - تجميع `fadda-v1.8-src.zip` ورفع Artifact `fadda-v1.8-windows-x86_64` — PASS، ID `15473138158`.
- الملف الناتج: `fadda.exe`، حجم `4,667,904` بايت، SHA-256:
  `F079BB798B863DE4C297E9E0AB8E9E379D8CCCF6720AB3B17804F02F8851B675`.
- جرى التحقق من ترويسة الملف كـ PE32+ لـ x86_64 (`MZ`, `PE\0\0`, machine `0x8664`, optional-header magic `0x020b`).
- Linux: `cargo fmt --check` و`cargo clippy` اجتازا. إعادة تشغيل `cargo test --workspace` تجاوزت مهلة التنفيذ المحلية البالغة 300 ثانية أثناء التجميع؛ لا تُسجّل كنجاح Linux. اختبار Windows CI الكامل هو دليل اجتياز workspace.
- كانت نتيجة CI السابقة مضللة لأن PowerShell جمع الأوامر في خطوة واحدة ولم يُظهر فشل Clippy بوضوح. أُصلح ذلك بفصل خطوات التحقق؛ الفشل الذي كشفته المراجعة عولج ثم نجح التشغيل أعلاه.
- جرى تأكيد وجود `fadda-v1.8-src.zip` في Artifact Windows مع الملف التنفيذي وملف SHA-256؛ الحزمة تضم ملفات `AGENT_HANDOFF_PROMPT.md` و`NEXT_STEPS.md` وقائمة تحقق الجهاز.

## ما أُنجز في الكود

- إصلاح أخطاء البناء السابقة في `fadda-server` وإضافة اختبارات انحدار.
- إكمال AppMove: منع مسارات ومكونات Windows الحساسة، برامج الحماية وUWP والتعريفات والخدمات الحرجة والبرامج قيد التشغيل؛ تحقق من الملفات التنفيذية والاختصارات `.lnk` وإدخالات Uninstall بعد النقل؛ Rollback تلقائي عند فشل التحقق.
- بناء Undelete: Quick Scan لـ NTFS `$MFT`، Deep Carving للكلاسترات غير المخصصة، قراءة فقط للمصدر، رفض الاستعادة على نفس القرص، وتصنيف fail-closed عند تعذر `$Bitmap`.
- إضافة واجهة سطح مكتب أصلية Rust `egui/eframe` وربطها بتطبيق `fadda.exe`.
- إصلاح تحذيرات Clippy التي ظهر بعضها فقط على Windows Rust stable/Clippy: `chunks_exact`، مقارنات الأحرف، `io::Error::other`، `unnecessary_sort_by`، وأسماء Win32 FFI. تُراجع تفاصيل التعديلات في Git history و`CHANGES.md`.
- الحفاظ على الحاجز الممنوع: لا تُخزن بيانات عمل Fadda على `C:`؛ لا تضع ملفات مؤقتة أو ملفات استعادة أو build artifacts هناك على الجهاز المستهدف.

## الخطوات التالية بالترتيب

1. اسحب آخر تحديث للفرع وتحقق من `git status` وHEAD. لا تُعد إنشاء إصلاحات سبق دمجها؛ راجع `git log` و`CHANGES.md`.
2. افتح Windows CI Run الأحدث بعد التزام تحديث الوثائق، وتأكد من نجاح كل خطوة منفصلة. عند ظهور فشل جديد، اقرأ سجل الخطوة كاملة، أصلح السبب، شغّل الاختبارات المتاحة، ثم ادفع إصلاحاً جديداً وانتظر CI.
3. نفّذ التحقق الحي على `DESKTOP-SHT4V9P` باتباع `DESKTOP-SHT4V9P-CHECKLIST.md` فقط بعد موافقة المستخدم على أي عملية تؤثر في الملفات أو إعدادات النظام. ابدأ بالتحقق غير الهدام (`--selftest`, `--drives`, `--dry`) وتأكد أن التطبيق وكل بياناته تحت `G:\Fadda\` وليس `C:`.
4. اختبر GUI على Windows 10 Home فعلياً: فتح النافذة، عرض العربية واتجاه RTL، Analyze/Delete Safe/Undo، وAppMove/Restore، وUndelete على وسيط تجريبي ومجلد استعادة على قرص مختلف. لا تختبر الاستعادة على بيانات المستخدم الحقيقية.
5. سجّل النتائج الفعلية (نجاح/فشل/غير مختبر) في `gate_report.json` و`CONTINUATION.md` و`DESKTOP-SHT4V9P-CHECKLIST.md`. لا تحول اختباراً غير منفذ إلى PASS، ولا تدّعِ قياس مساحة مستعادة من دون قياس حي.
6. حدّث حزمة المصدر من الفرع النهائي، وقدم `fadda.exe` وحزمة المصدر والتقرير وسجل التغييرات وقائمة الفحص. استخدم SHA-256 المحسوب من الملف النهائي نفسه، لا تنسخ بصمة بناء قديم.

## ملفات التسليم

- `AGENT_HANDOFF_PROMPT.md` — نص جاهز لإرساله للوكيل التالي.
- `gate_report.json` — نتائج بوابات CI والتحقق المحلي مع حدود واضحة لما لم يُختبر.
- `CHANGES.md` — سجل التغييرات.
- `windows-fadda/CONTINUATION.md` — ملخص الاستكمال التقني.
- `DESKTOP-SHT4V9P-CHECKLIST.md` — خطوات الاختبار على الجهاز الفعلي.
- `fadda-v1.8-src.zip` — أنشئه مجدداً عند تعديل الشيفرة أو الوثائق.
- `fadda.exe` — أحدث نسخة من Artifact في GitHub Actions.
