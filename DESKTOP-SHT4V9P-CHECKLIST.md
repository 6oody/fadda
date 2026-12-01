# قائمة التحقق — DESKTOP-SHT4V9P

آخر تحقق 1 ديسمبر 2026، ProcessContainer، غير Administrator. كل ملفات Windows الجديدة تحت `G:\FaddaTask`، لا C:.

## الحالة الحالية

أحدث بناء منشور ومختبَر: CI `46692669876` على `cc781aa` **PASS**، Artifact `15513860230`، exe بحجم `4709888` وبصمة `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`. أُعيد فحص الصور وselftest وCleaner Delete/Undo بنجاح على النسخة نفسها. SHA payload الجديد `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`. راجع [الحالة النهائية](VERIFIED-STATE.md) و[الأدلة الأحدث](evidence/native-cc781aa/README.md).

AppMove **BLOCKED**: طلب مشاركة المجلد المحدد رُفض لأنه غير موجود؛ يلزم أن ينشئه المستخدم ويشاركه. Undelete **BLOCKED** بلا Administrator أو test media ووجهة منفصلة. لم تتغير هذه الحدود.

## سجل البناء الأول قبل الاستبدال (تاريخي)

- المصدر `910540a`، كود التطبيق `b7eff42`، [CI 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، Artifact `15504212868`، CI **PASS** (64 اختبارًا).
- `G:\FaddaTask\fadda.exe`: الحجم `4709888`، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`، **PASS** مع ملف SHA المرفق وترويسة x64.
- ZIP SHA-256 الرسمي **PASS**: `DD1028CEC433BF85E59621B2257F11B261546BD423E4CACF0F90260FAA309AF9`.
- backup موثّق: `G:\FaddaTask\bin\backups\fadda-before-ci46678897097-20261201-182343.exe`؛ بصمة النسخة السابقة `960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E`.

## البوابات الحية

| البوابة | الحالة | الدليل والنطاق |
| --- | --- | --- |
| Native GUI والعربية وRTL | PASS | أربع صور framebuffer للبناء المنشور؛ لا Browser/WebView؛ رسالة غياب الأقراص واضحة وAnalyze معطل بلا أقراص |
| selftest | PASS | G5/G7 وStorageRoot تحت G: |
| Cleaner dry-run/حجر/Undo | PASS | ملف `.tmp` عشوائي واحد 4096 بايت؛ SAFE و`user_temp`؛ slot واحد؛ تطابق SHA ثلاث مرات؛ API Undo دون متصفح |
| تنظيف fixture | PASS | تحقق hash بعد Undo؛ الحجر فارغ؛ أزيلت بيانات الاختبار المملوكة للوكيل؛ لا عمليات Fadda باقية عند نهاية الفحص |
| `--drives` داخل العزل | BLOCKED | stdout صفر بايت؛ API آخر للنظام عدّد C/E/G/H/I/J؛ السبب التفصيلي غير مؤكد |
| AppMove junction/restore | BLOCKED | لا مجلد هدف اختبار مشترك على قرص ثانٍ؛ لم يُنقل أي برنامج |
| Undelete Quick/Deep/SHA | BLOCKED | لا Administrator ولا وسيط اختبار خام مخصص ووجهة منفصلة؛ لم يُحذف payload ولم يُفحص raw volume |
| تفاعل أزرار GUI لتنفيذ العمليات | NOT RUN | الاختبار البصري للصور؛ Cleaner التشغيلي عبر CLI وAPI للمحرك |

SHA payload قبل الحذف وفي الحجر وبعد Undo:
`0D14D4CDC125E9F4A26E2C28C1E5C15833CE72ADBA732876B741959F7378D200`.

## الدليل والخطوة المصرح بها التالية

الأدلة في `evidence/native-b7eff42/`. صور `evidence/native-bd98ced/` تاريخية ولا تُنسب للبناء الجديد.
مجلد هدف AppMove المقترح للمشاركة عبر Desktop: `E:\FaddaApps\FaddaFixture-20261201`، لا القرص كاملًا. لا تعني مشاركة مجلد إتاحة raw volume أو Administrator لـ Undelete.

لا تفحص أو تقِس مساحة C:، ولا تدّعِ مساحة محررة. لا تمس بيانات المستخدم ولا تغيّر Registry أو النظام. لا scheduled tasks أو host terminal أو browser لتجاوز العزل. أي إصدار جديد ببصمة مختلفة يحتاج تحققًا والتقاطًا خاصًا به.
