# تسليم الاستكمال — Fadda Native Desktop

آخر تحقق حي 1 ديسمبر 2026؛ الفرع `agent-handoff/2026-11-29`. اقرأ `gate_report.json` و`NEXT_STEPS.md` وأحدث Git/Actions قبل التنفيذ.

## الحالة الأحدث

راجع `VERIFIED-STATE.md` و`evidence/native-cc781aa/`: آخر CI `46692669876` **PASS** على `cc781aa`، Artifact `15513860230`. نُشر exe الجديد، الحجم `4709888`، SHA-256 `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`، مع backup جديد؛ أعيدت صور GUI وselftest وCleaner ونجحت على هذا الملف نفسه. SHA payload الجديد `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`. نُظف fixture بعد Undo.

طلب Desktop لمجلد AppMove `E:\FaddaApps\FaddaFixture-20261201` فشل لأن المجلد غير موجود. يحتاج إنشاء المستخدم للمجلد ثم مشاركته. Undelete باقٍ BLOCKED للحدود المذكورة. مزامنة النتائج توثيق وأدلة فقط `[skip ci]`، لا تغيير Rust.

## مصدر أدلة التحقق الأول (تاريخي، حلّ محله ما سبق)

كود التطبيق `b7eff42`، binary من commit `910540a` وRun `46678897097`، Artifact `15504212868`. fmt وClippy و64 اختبارًا وrelease build نجحت. التوثيق والأدلة اللاحقة لا تغير كود Rust ولا تثبت تشغيل binary أُعيد بناؤه ببصمة مختلفة.

الملف المنشور أولًا قبل استبداله بالأحدث: `4709888` بايت، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. تحققت بصمة ZIP الرسمية وبصمة exe المرفقة وPE32+ x64. backup الأول:
`G:\FaddaTask\bin\backups\fadda-before-ci46678897097-20261201-182343.exe`.

## PASS حي على هذا الملف

- `--selftest`: G5/G7 وStorageRoot على `G:\FaddaTask\data`.
- Native Rust egui/eframe، بلا متصفح/WebView؛ أربع صور framebuffer راجعها الوكيل، عربية متصلة وRTL وحالات فارغة ورسالة تعذر قراءة الأقراص. Analyze معطل بلا أقراص. الصور في `evidence/native-b7eff42/` وليست صور سطح المكتب.
- Cleaner: ملف عشوائي `.tmp` حجمه 4096 بايت داخل fixture معزول على G:، تخزين مستقل، dry-run SAFE وسبب `user_temp`، حذف إلى slot حجر واحد، ثم Undo عبر API التطويري داخل ProcessContainer؛ SHA قبل/في الحجر/بعد الاستعادة:
`0D14D4CDC125E9F4A26E2C28C1E5C15833CE72ADBA732876B741959F7378D200`.
- الحجر فارغ بعد Undo؛ نُظفت بيانات fixture بعد التحقق؛ لم تُمس بيانات مستخدم ولم يُدّعَ freed space أو قياس C:. هذا اختبار للمحرك وUndo وليس لتفاعل زر GUI.

## BLOCKED

- `--drives`: صفر أسطر، مع أن Environment.GetLogicalDrives عدّد C/E/G/H/I/J. لا تستنتج السبب التفصيلي أو غياب الأقراص من ذلك.
- AppMove: المصدر التجريبي على G: لا يملك هدفًا مشتركًا على قرص ثانٍ. اطلب فقط مجلد اختبار محددًا عبر Desktop؛ المقترح `E:\FaddaApps\FaddaFixture-20261201` لأن CLI يستخدم `<drive>:\FaddaApps\<leaf>`. تحقق من المشاركة قبل أي نقل.
- Undelete: Administrator=false، لا وسيط اختبار خام مخصص ووجهة مختلفة مصرح بها. Quick/Deep واستعادة SHA لم تُنفذ؛ لم يُحذف payload. لا تفحص قرص المستخدم كبديل، ولا ترفع الصلاحيات أو تتجاوز العزل.

كل التفاصيل والأدلة في `evidence/native-b7eff42/README.md`. لا تطلب من المستخدم فتح التطبيق أو فحص الصور. لا تُعد الاختبارات الناجحة بلا تغيير في مدخلاتها.
