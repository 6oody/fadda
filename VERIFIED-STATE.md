# الحالة النهائية المرصودة — Fadda Native

1 ديسمبر 2026. هذه الصفحة و`gate_report.json` هما مرجع أحدث حالة، بدل لقطات التسليم السابقة.

## أحدث بناء منشور ومختبَر

- الفرع `agent-handoff/2026-11-29`؛ كود Rust ما زال `b7eff42`. مصدر البناء `cc781aab38f22ec0ed612cb26d1f64be77ef767b`.
- [Windows CI 46692669876](https://github.com/6oody/fadda/actions/runs/46692669876) **PASS**: fmt وClippy واختبارات workspace **64/64** وبناء release وsmoke API وتغليف المصدر ورفع الحزمة. عُدّت نتائج الاختبارات من سجل job `142804040932` في `evidence/native-cc781aa/ci-test-summary.txt`.
- [Artifact 15513860230](https://github.com/6oody/fadda/actions/runs/46692669876/artifacts/15513860230)، ZIP SHA-256 `EC9095BC5A9FF3669EAF9BDAC3C6EBAF194C96821FA34C5BC3C50424A984A6E5`.
- المنشور `G:\FaddaTask\fadda.exe`: **4709888 بايت**، SHA-256 `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`. قورنت ببصمة exe المرفقة وتحققت ترويسة PE32+ x64.
- backup قبل النشر `G:\FaddaTask\bin\backups\fadda-before-ci46692669876-20261201-184148.exe`، SHA-256 `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`.

## نتائج النسخة الأحدث نفسها

| الفحص | النتيجة | النطاق |
| --- | --- | --- |
| selftest | PASS | G5/G7 وStorageRoot على `G:\FaddaTask\data` |
| GUI Native وRTL | PASS | أربع صور framebuffer جديدة راجعها الوكيل؛ العربية متصلة، رسالة الأقراص واضحة وAnalyze معطل بلا أقراص؛ لا Browser/WebView |
| Cleaner | PASS | dry-run SAFE/`user_temp` لملف `.tmp` عشوائي واحد 4096 بايت، ثم Delete إلى الحجر وUndo عبر developer API داخل العزل |
| تطابق SHA في Cleaner | PASS | قبل الحذف وفي الحجر وبعد Undo: `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809` |
| cleanup | PASS | الحجر فارغ وfixture المملوك للاختبار أزيل بعد تحقق SHA؛ لا عمليات Fadda باقية |
| `--drives` | BLOCKED | stdout صفر بايت؛ اختلاف عن API آخر عدّد أحرف الأقراص؛ لا ادعاء بتحديد السبب التفصيلي |
| AppMove junction/restore | BLOCKED | مجلد الهدف غير مشترك؛ طلب Desktop لـ `E:\FaddaApps\FaddaFixture-20261201` رُفض لأن المجلد غير موجود |
| Undelete Quick/Deep/SHA | BLOCKED | لا Administrator ولا وسيط اختبار raw مخصص ووجهة منفصلة؛ لم يُحذف payload ولم يُفحص قرص مستخدم |
| نقرات أزرار العمليات في GUI | NOT RUN | الصور فحص بصري؛ Cleaner تشغيلي عبر CLI وAPI، لا نقرة واجهة |

أدلة هذه النسخة في `evidence/native-cc781aa/`. أدلة `native-b7eff42` تخص البناء السابق من `910540a` ولا تنسب للنسخة الجديدة. نُشرت النسخة الجديدة وأعيدت الاختبارات لأن بصمتها مختلفة رغم تطابق المصدر البرمجي.

## المتبقي الذي يحتاج صلاحية المستخدم

لاستكمال AppMove: ينشئ المستخدم المجلد الفارغ `E:\FaddaApps\FaddaFixture-20261201` ثم يشاركه عبر **Files → My Computer → Add folders** في Replit Desktop، أو يخبر الوكيل بوجوده ليعيد طلب مشاركة المسار نفسه. لا نحتاج مشاركة drive root. لا تنشئه من خارج حدود العزل.

بعد المشاركة يفحص الوكيل صلاحياتها ثم ينشئ dummy fixture على G: بالاسم الموافق، ويتحقق من النقل وjunction والهدف وrestore وSHA، وينظف ما أنشأه فقط. هذه المشاركة لا تمنح صلاحية raw أو Administrator لـ Undelete.

## التوثيق وأرشيف المصدر

آخر CI ناجح يبني commit `cc781aa` وحزمته تتضمن source ZIP لذلك الالتزام. مزامنة نتائج الاختبار اللاحقة توثيق وأدلة فقط بـ`[skip ci]`، لا تعديل Rust ولا بناء جديد. أرشيف HEAD النهائي يُسلّم منفصلًا ليشمل هذه النتائج دون نسبة ملف exe مُعاد بناؤه إلى اختبار لم يُجرَ عليه.

لا بيانات Windows جديدة على C:، لا تعديل بيانات مستخدم أو تطبيق مثبت أو Registry أو إعدادات نظام، لا تجاوز ProcessContainer، ولا ادعاء مساحة محررة أو قياس C:.
