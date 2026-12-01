# استكمال Fadda Native — الحالة بعد النشر والاختبار الحي

أكمل المستودع https://github.com/6oody/fadda على الفرع `agent-handoff/2026-11-29`. اقرأ Git/Actions والحالة الحالية أولًا؛ قد يوجد عمل أحدث. لا تعِد تشخيص البداية أو تطلب من المستخدم فحص GUI.

## المطلوب الثابت

تطبيق Windows بواجهة Rust egui/eframe أصلية، لا React في Browser أو WebView. الويب مرجع بصري فقط. `--serve` API اختياري للمطور وليس واجهة المستخدم.

## الحالة الأحدث أولًا

اقرأ `VERIFIED-STATE.md` و`gate_report.json`. البناء الحالي المنشور من `cc781aa`، CI `46692669876` **PASS**، Artifact `15513860230`. الحجم `4709888`، SHA-256 `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`. نُشر مع backup، وأعيدت صور GUI وselftest وCleaner dry-run/Delete/حجر/Undo ونجحت كلها على نفس الملف. SHA payload الجديد `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`. fixture أزيل بعد استعادة byte-identical. الأدلة `evidence/native-cc781aa/`.

طلب مشاركة `E:\FaddaApps\FaddaFixture-20261201` رُفض من Desktop لأن المجلد غير موجود. لا تعِد نفس الطلب بلا تغير؛ يحتاج المستخدم إنشاء المجلد ومشاركته قبل AppMove. لا raw test media أو Administrator لـ Undelete؛ يبقى BLOCKED. كل كود Rust لم يتغير؛ آخر مزامنة نتائج توثيقية `[skip ci]`. source ZIP الخاص بـCI يطابق `cc781aa`، وأرشيف HEAD النهائي المستقل يتضمن المزامنة اللاحقة.

## ما شوهد في التحقق الأول (تاريخي، استُبدل البناء بعده)

- كود التطبيق `b7eff42`؛ binary من source `910540a`، [CI 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، Artifact `15504212868`. نجحت fmt وClippy و64 اختبارًا والبناء.
- نُشر هذا artifact على `G:\FaddaTask\fadda.exe`؛ الحجم `4709888`، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. تحققت بصمة ZIP الرسمية والملف المرفق وPE x64. backup فريد `G:\FaddaTask\bin\backups\fadda-before-ci46678897097-20261201-182343.exe`.
- **PASS**: selftest، صور framebuffer أربع راجعها الوكيل من النسخة نفسها؛ عربية متصلة وRTL ورسالة تعذر قراءة الأقراص وزر Analyze معطل بلا أقراص. الصور `evidence/native-b7eff42/` وليست desktop screenshots.
- **PASS**: Cleaner fixture معزول بملف عشوائي `.tmp` واحد 4096 بايت، SAFE و`user_temp`، dry-run ثم Delete إلى slot حجر واحد ثم Undo عبر API التطويري داخل العزل دون متصفح. SHA قبل/في الحجر/بعد الاستعادة: `0D14D4CDC125E9F4A26E2C28C1E5C15833CE72ADBA732876B741959F7378D200`. الحجر فارغ، fixture أزيل بعد التحقق؛ لا بيانات مستخدم تأثرت. لم تختبر نقرات GUI للعمليات.
- **BLOCKED**: `--drives` صفر بايت، لكن Environment.GetLogicalDrives عدّد C/E/G/H/I/J. السبب التفصيلي غير مؤكد.
- **BLOCKED**: AppMove بلا هدف مشترك على قرص آخر. **BLOCKED**: Undelete بلا Administrator أو وسيط اختبار خام مخصص ووجهة منفصلة. لم تُنفذ العمليات ولم يُحذف payload للاستعادة.

## الخطوة التالية فقط

راجع طلب مشاركة مجلد AppMove المحدد عبر آلية Desktop؛ المقترح `E:\FaddaApps\FaddaFixture-20261201` لأن CLI يختار `<drive>:\FaddaApps\<source_leaf>`. إن أتيح الهدف، أنشئ المصدر بالاسم الموافق داخل `G:\FaddaTask\fixtures`، وافحص كود المحرك أولًا، ثم اختبر move/junction/target/restore مع hashes وcleanup. لا تطلب مشاركة drive root. مشاركة مجلد لا تمنح قراءة raw volume أو Administrator.

Undelete يبقى BLOCKED ما لم يتوفر وسيط اختبار مخصص وصلاحيات raw ووجهة مختلفة غير C: ضمن الحدود المسموح بها. لا تفحص G: ببيانات المستخدم كبديل، ولا تتجاوز العزل للحصول على الصلاحيات.

## قبل التسليم

اقرأ `README.md` و`CHANGES.md` و`NEXT_STEPS.md` و`windows-fadda/CONTINUATION.md` و`DESKTOP-SHT4V9P-CHECKLIST.md` و`STARTUP-INVESTIGATION.md` و`gate_report.json` و`evidence/native-b7eff42/README.md`.
حدّثها بنتائج شوهدت فقط، وارفع التوثيق والأدلة للفرع نفسه، وتحقق من آخر CI. أرشيف CI يطابق HEAD لذلك التشغيل. أي binary جديد ببصمة مختلفة يحتاج backup ونشرًا والتقاطًا خاصًا به؛ لا تنسب صور هذا البناء إليه تلقائيًا.

## السلامة

- لا بيانات تطبيق أو build/cache/tmp/fixtures/recovery على C:. TEMP وTMP تحت `G:\FaddaTask\tmp`، والتخزين العادي `G:\FaddaTask\data`، وتخزين اختبار Cleaner مستقل داخل fixture.
- لا بيانات مستخدم أو تطبيقات مثبتة أو Registry أو إعدادات نظام؛ العمليات فقط على ما ينشئه الاختبار. لا claimed reclaimed space أو قياس C:.
- لا scheduled task أو host terminal أو browser أو GUI خارج ProcessContainer للتحايل. استخدم PASS/FAIL/NOT RUN/BLOCKED بدقة؛ ERR مع exit 0 رفض وليس نجاح العملية.
- لا أسرار في الملفات أو الرسائل. لا حاجة لإعادة اختبارات ناجحة دون تغيير مدخلاتها.
