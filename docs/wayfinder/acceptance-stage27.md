# فضّي | بوابات القبول Stage27 — 26 ديسمبر 2026

**آخر كود متكامل متحقق على فرع اختبار مستقل: [Stage27 `dc3c91f6fde3ec42f1c3404c1003f42bc7f760f7`](https://github.com/6oody/fadda/commit/dc3c91f6fde3ec42f1c3404c1003f42bc7f760f7)**. [37/37 اختبارًا محددًا، 52 بصمة مصدر](https://github.com/6oody/fadda/actions/runs/52000392768) على Windows Server 2025 x64 مستضاف: fmt وnative workspace compile وClippy الصارم للـUI/mover/proof نجحوا. **لا تشغيل التطبيق أو إنشاء installer حالي أو إصدار للبيع**. الأعداد متداخلة مع الاختبارات السابقة فلا نجمعها باعتبارها حالات مستقلة.

المرجع: [Stage24](https://github.com/6oody/fadda/blob/f66aae5c44087c2175816d0b021e249598061e55/docs/wayfinder/acceptance-stage24.md) و[Stage22](https://github.com/6oody/fadda/blob/ffdba32eb9749c7af35c2ecb999595db8ff007ab/docs/wayfinder/acceptance-stage22.md)، [قائمة preflight](https://github.com/6oody/fadda/blob/a0c3b607051c3d9c14c8bd16051e2c5e6cc9bdfe/docs/wayfinder/preflight-checklist.md). سجلات فروع مستقلة وليست دمجًا على الفرع الأصلي.

## ما تم دمجه واختباره

- [Stage25](https://github.com/6oody/fadda/actions/runs/51998398614): 19/19، 49 بصمة. عرض Undo الضيق ورفض نص اسم عضو Archive غير صالح UTF-8 قبل تحويله لوجهة أو قراءة payload؛ لا إعادة تسمية ضمنية، ولا استعادة حقيقية.
- [Stage26 `ec5866f9`](https://github.com/6oody/fadda/actions/runs/51999149367): 42/42، 49 بصمة. قراءة محلية في Tree وRecovery وترحيل التركيز/رفض التركيز القديم بين المسارات دون أمر worker إضافي؛ تفسير أسماء Archive وفق قواعد Windows النصية قبل البدء، بلا ادعاء هوية المسار أو سلامة كل نظام ملفات؛ تحسين عرض أعداد Overview مع الفصل بين المعلوم وغير المتاح. لا فتح ملفات مستخدم.
- **Stage27 — Epic:** [التحقق المستقل](https://github.com/6oody/fadda/actions/runs/51999247847) يقارن [الـbaseline المجمد](https://github.com/6oody/fadda/actions/runs/51998331896): 48 وصف metadata اصطناعيًا × 6 سياقات (288)، 36 حالة Safe من المجموعة المعنية أصبحت 0، و72 حالة متقاعدة Protected/Unknown؛ 216 بصمة غير متقاعدة متطابقة حرفيًا، ومجموعة ضابطة ذات 9 Safe بلا تغيير. مجموعة metadata سابقة 48 لم تتراجع، وفُحص رفض الدليل القديم. إزالة ترشيحات غير مثبتة **ليست** إثباتًا أن باقي Safe صحيحة أو أن تنظيف Epic يستعيد مساحة. ملكية المحتوى، توقف المنتج، إعادة البناء، واسترداد المساحة الفعلي تظل غير مقاسة؛ معرّف القاعدة باقٍ كسجل تقاعد/first-match، وليس إثبات تنظيف.
- **Stage27 — Archive:** [12 تحققًا مستقلًا](https://github.com/6oody/fadda/actions/runs/51999944953)، تحذير إجمالي على نفس قائمة النسخ المستقرة إذا كان عرض اسم ترويسة قد احتاج بدائل بسبب UTF-8 غير صالح؛ يفصل U+FFFD الصحيحة الأصلية عن البديل. لا probe أو قراءة payload إضافية، لا إثبات سلامة ملف بعينه أو تغيير اسم أو فعل Restore. رفض نتائج قائمة غير متطابقة/قديمة.
- **Stage27 — Data Rescue:** [6 تحقق مستقل](https://github.com/6oody/fadda/actions/runs/51999913971)، هوية مجلد/مسار مصدر ووجهة مقترحة أكثر وضوحًا في العرض الضيق. لا تغيير في هوية الصف أو أهلية زر النسخ، ولا نسخ فعلي.
- **Stage27 — Recovery:** [13 تحققًا مستقلًا](https://github.com/6oody/fadda/actions/runs/51999695550)، إبقاء نطاق التقرير وعدد النتائج غير المتاحة بعد فشل Save مربوط بالتقرير الحالي؛ تُخفى أثناء عمل أو تقرير غير مربوط/متغير، بلا أمر حفظ أو قراءة جديدة. لا إثبات محتوى مسترد.

## بوابة الحزمة التجارية — مفتوحة وموقوفة عمدًا

المصدر الحالي [installer](../../windows-fadda/installer/fadda.iss) يدعم العربية والإنجليزية وx64os فقط؛ 25 مسار ترخيص أصليًا في [pins](../../windows-fadda/installer/registry-notice-pins.json) مطابقًا لقائمة Inno، مع EXE وفهرس notices (27 ملفًا للـpayload). [وصفة البناء/التحقق](../../windows-fadda/installer/RELEASE.md) تربط كل ذلك ببناء MSVC مجمد وإيصال وSHA-256. **الـworkflow القديم** [build-windows.yml](../../.github/workflows/build-windows.yml) لا يمرر تعريفات NoticeRoot/BuildReceipt/ReceiptSHA الإلزامية؛ الاستدعاء الحالي سيفشل عند preprocessor، ولا يُشغّل أو يُتجاوز. السكربت القديم للتوقيع ليس وصفة البناء الحالية.

**ما ثبت سابقًا فقط:**
- [اختبار حزمة Stage5](https://github.com/6oody/fadda/actions/runs/51849013161) لبناء `3700f276`: 12 حزمة registry و25 نص ترخيص، 27 ملفًا، Inno 6.7.1 unsigned خاص، 7 حالات رفض (نص ترخيص غائب/معدّل، native/index/receipt غير مطابق، ملف زائد، تعريفات غائبة). لا تشغيل installer في هذا الاختبار.
- [ترقية Stage3→Stage5](https://github.com/6oody/fadda/actions/runs/51850832012) على fixture مستضاف مملوك للاختبار: 27 hash لكل نسخة، استبدال EXE والفهرس، 6 سجلات اصطناعية محفوظة قبل وبعد الترقية والإزالة، إزالة 27 ملف payload وملفي uninstaller والاختصارات والتسجيل. Active-language log إنجليزي→عربي في نسخة اختبار بإضافة تسجيل اللغة فقط، وليس تجربة wizard RTL حية. لا تشغيل التطبيق أو توافق تشغيل سجلات المستخدم.
- [R39→candidate سابق](https://github.com/6oody/fadda/actions/runs/51840668146) فك settings وmoved-app TSV باختبار نقي. تطابق كتل المصدر ذات الصلة في Stage27 يدعم الاستمرارية النصية فقط؛ ليس إثبات ترقية runtime. تحقق PE السابق رصد dynamic CRT، فلا ادعاء «بدون اعتماديات». التحقق من إشعارات registry لا يساوي اكتمال التراخيص القانونية أو مكونات Microsoft/Inno/runtime.

**الخطوة التالية معلّقة لمراجعة وإذن مستقل:** Compile-only على checkout نظيف ومثبت لـStage27 في بيئة مستضافة منفصلة، بمخزون Cargo مقفل وموجود ومصرح به مسبقًا (لا تنزيل أو hydration)، Rust x64 MSVC 1.100.1/أدلة MSVC/SDK/linker وInno 6.7.1 موثقة وموجودة مطابقًا؛ وقف لو أي شرط غير متاح. Build ثم Verify بالوصفة الحالية، تحقق 27 ملفًا وإيصالات المصدر/lock/compiler SHA، compile unsigned QA فقط إلى مجلد جديد مملوك، سجل hash/size/manifest لا حزمة للتوزيع. لا تشغيل setup أو app أو uninstaller ولا upload/sign/release. تظل ترقية/rollback وإزالة وحفظ بيانات حقيقية مختارة واختبار عميل Windows 10/11/Arm وoffline وتوقيع صاحب النشر بوابات منفصلة.

## الأهداف المفتوحة

- **WizTree / الجرد والترشيحات:** [1,048,576 ملفًا على مصدر NTFS واحد](https://github.com/6oody/fadda/actions/runs/51831025286)، Analyze ‏4.843 s وكاش النظام غير محكوم؛ لم يتحقق هدف كل الدرايفات 1–2 s. [31 زوجًا post-acquisition](https://github.com/6oody/fadda/actions/runs/51991896762)، p95 ‏52.76→57.34 ms وأول تقرير مفيد ‏37.80→57.34 ms؛ مرفوض، ليس زمن اقتناء الملفات.
- **تنظيف ذكي موثوق:** ground truth مستقل لكل فئة (false-Safe=0 وrecall معلوم، ملكية/إعادة بناء/مساحة فعلية)؛ تقاعد Epic خطوة سلبية فقط.
- **Disk Drill:** استرجاع واسع معروف المحتوى، مع تجزئة وأنظمة ملفات وحالات overwritten وحماية المصدر ووجهة منفصلة؛ نتائج العرض لا تكفي، ولا ضمان استرجاع أي ملف.
- **EaseUS PCTrans:** بين جهازين فعليين مع التحقق من التطبيق/الإعدادات/التثبيت والترخيص؛ Archive محلي غير مشفر وAppMove على نفس الجهاز ليسا بديلًا كاملًا.
- **تجربة وإصدار:** واجهة عربية RTL حية سهلة الوصول، تشغيل وتثبيت وترقية وإزالة على عميل فعلي، offline، دعم وتراخيص وتوقيع وموافقة صاحب المشروع على النشر. لا استخدام جهاز المستخدم أو تخفيف صلاحيات الحماية أو تسعير قبل الإثبات.

القياس والتغييرات الجديدة ببوابات قبول محددة، لا تكرار كامل للاختبارات لمجرد العدد ولا إعلان جاهزية غير مثبتة.
