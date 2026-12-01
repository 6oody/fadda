# خطة الاستكمال — Fadda Desktop الأصلي

آخر تحديث: 1 ديسمبر 2026. الفرع agent-handoff/2026-11-29. راجع HEAD الحالي دائماً.

## الحالة المؤكدة الآن

- الكود عند b7eff42، ووثائق التسليم في commit 910540a؛ GitHub Actions Run 46678897097 أخضر: https://github.com/6oody/fadda/actions/runs/46678897097. Artifact ID 15504212868.
- fmt وClippy وcargo test workspace وبناء release نجحت. مجموع الاختبارات 64، منها 8 لاختبارات fadda-ui تشمل منع toolbar من استهلاك طول الشاشة والتحقق من BMP framebuffer.
- Artifact b7eff42: 4,709,888 بايت، SHA-256 A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02.
- الملف على الجهاز G:\FaddaTask\fadda.exe ليس أحدث artifact؛ هو نسخة bd98ced بحجم 4,697,600 وبصمة 960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E. نسخة ما قبل النشر محفوظة في G:\FaddaTask\bin\backups\fadda-before-native-bd98ced.exe. يجب تنزيل b7eff42 والتحقق ثم نشره مع backup جديد.
- النسخة bd98ced فتحت كتطبيق Rust أصلي بلا browser أو WebView والتقطت التبويبات الأربعة من framebuffer الخاص بالتطبيق. فحص الصور أكد العربية المتصلة وRTL واختفاء تمركز toolbar. النسخة الأحدث b7eff42 لم تلتقط بعد.
- --selftest من bd98ced: PASS مع StorageRoot = G:\FaddaTask\data. --drives أعاد مخرجات فارغة داخل ProcessContainer، لذلك نتيجته داخل العزل NOT VERIFIED؛ اختبار Administrator سابق منفصل كان PASS على C/E/G/H/I.
- حواجز CLI على bd98ced: HardGuard رفض C:\Windows، undelete رفض وجهة على نفس قرص المصدر، وQuick Scan أوضح حاجته لمسؤول. هذه لا تثبت نقل junction أو recovery فعلياً.

## التغييرات المنجزة

- أعيد default desktop إلى egui/eframe؛ الويب مجرد مرجع تصميم وليس التطبيق. لا browser ولا WebView. --serve developer API اختياري فقط.
- نُفذ شكل أقرب لتصميم الويب: شريط علوي RTL، خلفية رمادي فاتح، بطاقات بيضاء، رقم المساحة، أزرار زرقاء، drive strip وفلاتر وحالات فارغة. b7eff42 يضيف توسيط الصفوف ورسائل واضحة عند حجب الأقراص وحالة فارغة للتبويبات، مع scroll.
- Startup/storage guard يمنع إنشاء بيانات على C: تلقائياً ويعطي خطأ مرئياً في build بدون console.
- التقاط التشخيص FADDA_GUI_CAPTURE_DIR يحفظ أربع صور BMP من framebuffer التطبيق نفسه ويغلقه تلقائياً؛ لا ينفذ Analyze أو Delete أو Move أو Recover.
- قرأ المستخدم صورة واجهة المتصفح الخاطئة وأكد أن المطلوب Native UI. مسار المتصفح أُلغي ولا يستخدم artifact 46671841830 أو 46667304596.

## الترتيب التنفيذي التالي

1. اقرأ AGENT_HANDOFF_PROMPT.md كاملاً، ثم راجع git وActions وgate_report. لا تعتمد snapshot قديم.
2. نزّل artifact 15504212868 من run 46678897097 إلى G:\FaddaTask\tmp، تحقق من ملف SHA والـ PE، احفظ backup فريد، ثم استبدل G:\FaddaTask\fadda.exe.
3. شغّل النسخة مع TEMP وTMP وFADDA_DATA_DIR على G:. استخدم FADDA_GUI_CAPTURE_DIR منفصل. تحقق من capture-complete.txt والصور الأربعة، وتأكد بصرياً أن ب7 رسالة غياب الأقراص ظاهرة وأن layout لا يترك مساحة بيضاء كاذبة.
4. شغّل --selftest. سجّل --drives كغير متاح في ProcessContainer ما لم يظهر فعلًا؛ لا تحول الخرج الفارغ إلى نجاح. اختبر رسالة خطأ التشغيل العادي واستقرار نافذة التطبيق.
5. راجع كود CLI وAPI لحماية الاستخدام واختبر Cleaner Delete/Undo على fixture مملوك للاختبار فقط مع SHA. تحقق من تخزين بياناته خارج C: وإزالته بعد الاختبار.
6. اختبر AppMove على dummy app-folder أنشأه الاختبار فقط. لا تمس أي برنامج مثبت. أثبت junction ووجود target ثم Restore وhash. إذا لم يتوفر target drive غير C: ضمن الحدود، سجل BLOCKED.
7. Undelete يتطلب صلاحية Administrator وsource/target drives مختلفين غير C:. اصنع ملفاً تجريبياً فقط على test media، احسب SHA قبل الحذف وبعد الاستعادة. لا تمس بيانات واقعية. إن منع ProcessContainer الوصول، سجل BLOCKED وأكمل المستقل.
8. حدّث التقرير وقائمة التحقق وCONTINUATION وCHANGES والخطة والبرومت؛ ارفع التغييرات كلها للفرع. تحقق من CI أخضر ونظافة git وsource archive من آخر commit.

## حدود ثابتة

- ممنوع C: لكل بيانات/بناء/cache/test/recovery الخاصة بـ Fadda.
- لا حذف/نقل/تعديل user data أو system settings. اختبارات فقط على data يولدها الاختبار بنفسه داخل G:\FaddaTask\fixtures.
- لا تستخدم scheduled task أو host terminal أو browser لتجاوز ProcessContainer. عند الحجب سجّل الدليل BLOCKED.
- لا تطلب من المستخدم فحص GUI أو تشغيل الاختبارات يدوياً؛ المستخدم يريد أن ينفذ الوكيل كل ما يستطيع بنفسه.
- لا تدّعِ أن CI يثبت التشغيل البصري أو أن رسالة HardGuard تثبت عملية move ناجحة.

## التسليم النهائي

ارفع آخر source zip وfadda.exe (إن تم نشره) وسجّل hash، CI run/artifact، نتائج كل gate وحواجز البيئة في gate_report.json. سلّم الملفات والروابط، ولا تترك خطة قديمة تشير إلى commits أو أرقام CI سابقة كأنها الأحدث.
