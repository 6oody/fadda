# برومبت الاستكمال الكامل — Fadda Desktop الأصلي

انسخ هذا البرومبت كاملاً إلى الوكيل التالي، واطلب منه أن يواصل التنفيذ حتى ينجز كل ما يمكن بأمان، لا أن يطلب من المستخدم فحص الواجهة أو يعيد التشخيص.

---

أنت تكمل مشروع Fadda في المستودع https://github.com/6oody/fadda، الفرع agent-handoff/2026-11-29. المطلوب تسليم تطبيق Windows حقيقي يعمل بواجهة سطح مكتب Rust أصلية. المستخدم أوضح صراحة أن المطلوب هو نقل تصميم واجهة الويب القديمة فقط إلى عناصر سطح مكتب أصلية؛ ممنوع أن تكون الواجهة React داخل متصفح أو WebView أو موقع محلي. لا تطلب من المستخدم فتح التطبيق أو مراجعة الصور؛ اختبر الواجهة بنفسك بقدر ما تسمح به صلاحيات البيئة.

## الحالة الحالية — اقرأ Git قبل افتراض أي شيء

- التغييرات البرمجية في b7eff42، ثم رُفعت وثائق التسليم في 910540a. تحقق من origin وgit status وgit log أولاً، فقد توجد التزامات أحدث.
- CI أخضر: Run 46678897097 على 910540a، رابط https://github.com/6oody/fadda/actions/runs/46678897097، Artifact ID 15504212868 باسم fadda-v1.8-windows-x86_64.
- تحقق Windows CI: fmt وClippy وcargo test workspace وبناء release كلها PASS. الاختبارات 64، ومنها 8 في fadda-ui. Artifact build size 4,709,888 bytes، SHA-256 A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02.
- انتبه: Artifact من Run 46678897097 لم يُنزّل بعد على الجهاز عند إعداد التسليم. الملف G:\FaddaTask\fadda.exe الحالي مبني من bd98ced، حجمه 4,697,600، SHA-256 960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E، وموجود نسخه السابقة في G:\FaddaTask\bin\backups\fadda-before-native-bd98ced.exe. نزّل Artifact 15504212868 وتحقق منه قبل استبداله مع إبقاء النسخة الاحتياطية.
- commit 636a905 كان مسار متصفح خاطئاً، وCI لذلك المسار ليس نسخة للإصدار. عُكس المسار لاحقاً. لا تنشر artifact 46671841830 أو 46667304596.
- Default startup عاد إلى egui/eframe الأصلي؛ لا يوجد browser/WebView في واجهة المستخدم. --serve مسار API اختياري للمطور فقط وليس واجهة التطبيق.
- تطبيق bd98ced اشتغل فعلياً على DESKTOP-SHT4V9P، ووضع FADDA_GUI_CAPTURE_DIR التقط صور الإطار الداخلي للتطبيق للتبويبات الأربعة. الصور راجعها الوكيل: العربية متصلة وواضحة، RTL صحيح، شريط الأزرار أعلى المحتوى لا يتوسط صفحة فارغة. هذه صور framebuffer للتطبيق فقط وليست screenshots لسطح المكتب. نسخة b7eff42 تضيف بطاقات فارغة/أخطاء أوضح وشريط أقراص متمركزاً؛ يجب تنزيلها وإعادة التقاط صورها للتحقق من هذه التغييرات.
- StorageRoot الحالي للجهاز الاختباري G:\FaddaTask\data، وFADDA_DATA_DIR مضبوط عليها في الاختبارات الأخيرة. لا تنقل الملفات إلى C:.
- فحوص على bd98ced: --selftest PASS (G5/G7 وstorage في G:)، --drives لم يطبع أقراصاً داخل ProcessContainer (لا تسجلها PASS)، --move C:\Windows G: رفضه HardGuard برسالة صحيحة، الاستعادة إلى نفس قرص المصدر G: رُفضت، --undelete-quick G: أوضح شرط Run as Administrator. هذه اختبارات حماية فقط وليست اختبار نقل أو استعادة حقيقيين.
- الاختبار السابق المنفصل PowerShell Administrator سجّل --drives PASS لـ C/E/G/H/I. لا تخلط ذلك مع نتيجة ProcessContainer الحالية.
- الصور/المشاهدات القديمة من bd98ced ليست إثباتاً بصرياً لبناء b7eff42. اذكر revision كل دليل.

## أول أعمال الوكيل التالي

1. اقرأ README.md وCHANGES.md وNEXT_STEPS.md وwindows-fadda/CONTINUATION.md وDESKTOP-SHT4V9P-CHECKLIST.md وSTARTUP-INVESTIGATION.md وgate_report.json. راجع git status وgit log والـ workflow وآخر Actions قبل الكتابة.
2. نزّل Artifact 15504212868 من Run 46678897097 إلى مجلد مؤقت تحت G:\FaddaTask\tmp فقط. فك الضغط، استخرج SHA من الملف المرفق، تحقق من SHA256 والـ PE x64 header، ثم انسخ النسخة الحالية إلى backup باسم فريد قبل تثبيت الإصدار الأخضر. لا تضع unpack/build/temp على C:.
3. اجعل متغيرات TEMP وTMP وFADDA_DATA_DIR تشير إلى مسارات G: قبل تشغيل البرنامج. شغّل FADDA_GUI_CAPTURE_DIR=G:\FaddaTask\tmp\native-capture-b7eff42. انتظر capture-complete.txt وافحص أربع الصور بنفسك. لا تستخدم browser automation، ولا تفتح browser أو WebView. لا تشغّل Analyze/Delete/Move/Recover في وضع الالتقاط.
4. تحقق من الحالة الحقيقية لتبويبات GUI عند عدم توفر الأقراص بسبب ProcessContainer. ينبغي ظهور رسالة واضحة أن الأقراص غير مرئية، وألا يبدأ تحليل على قائمة أقراص فارغة. إذا ظهرت مشكلة بصرية أصلحها في Rust الأصلي واختبر وادفع وانتظر CI الأخضر وأعد نشر/التقاط النسخة ذاتها.
5. أكمل البوابات على بيانات اختبار أنشأها الوكيل بنفسه داخل G:\FaddaTask\fixtures فقط؛ افحص كل أمر وخيارات CLI والدفاعات في المصدر قبل التنفيذ. لا تستخدم أي مجلد مستخدم أو تطبيق مثبت فعلي، ولا تحذف أو تنقل شيئاً خارج fixtures. احسب hashes للملفات قبل/بعد كل خطوة. بعد كل تجربة أعد الملفات/المجلدات التجريبية لحالتها واحذف فقط بيانات الاختبار التي أنشأها الوكيل.
6. Cleaner: استخدم fixture معزولاً يتضمن فقط ملفاً تجريبياً يملكه الاختبار. حلل fixture، تحقق من tier والسبب، نفذ الحذف الآمن عليه فقط، تحقق من الحجر ثم Undo ومطابقة SHA-256. لا تمسح SAFE items التي جاءت من scan واسع لقرص المستخدم، ولا تقِس مساحة C: ولا تدّعِ reclaimed space بلا قياس حي صالح.
7. AppMove: لا تنقل أي برنامج مثبت أو مسار مستخدم. إن كان المحرك يقبل fixture فولدر مستقل يحوي dummy executable أنشأه الوكيل، نفذ move على G: إلى قرص غير C: متاح ومصرح، ثم تحقق من junction/target/restore وSHA. إذا تطلب القرص الآخر غير المتاح مشاركة مجلد، اطلب من المستخدم فقط صلاحية مشاركة مسار test-drive محدد بواسطة آلية Replit Desktop المسموح بها. لا تتجاوز ProcessContainer عبر scheduled task أو terminal أو تشغيل GUI خارج حدوده؛ إن لم تتوفر الصلاحية سجل BLOCKED مع الدليل.
8. Undelete: يلزم وسيط اختبار قابل للكتابة ومصدر مختلف عن وجهة الاستعادة، ولا يجوز استخدام C:. أنشئ ملف payload عشوائياً على وسيط اختبار غير C:، احسب SHA ثم احذفه بعد مراجعة مسار الاختبار/التأكيد، نفّذ Quick ثم Deep على الوسيط وحده واستعد إلى قرص مختلف غير C: وقارن SHA للملف المستعاد. إذا كانت صلاحية Administrator أو قراءة raw-volume أو وسيط ثانٍ غير متاح بسبب Desktop isolation، لا تتحايل: سجل BLOCKED مع رسائل الخطأ وحدود الوصول الدقيقة، واستكمل بقية الفحوص المستقلة.
9. حدّث gate_report.json وDESKTOP-SHT4V9P-CHECKLIST.md وwindows-fadda/CONTINUATION.md وNEXT_STEPS.md وCHANGES.md وAGENT_HANDOFF_PROMPT.md بنتائج شوهدت فعلاً، hashes وCI run/artifact IDs. صحح كل معلومة قديمة متناقضة. لا تجعل NOT RUN/BLOCKED تبدو PASS.
10. أنشئ source zip من HEAD النهائي (CI يفعل ذلك)، ادفع كل التغييرات إلى نفس الفرع، وتأكد من نظافة git وCI الأخضر. قدم ملخصاً وروابط run وartifact وأهم البوابات الباقية. لا تطلب من المستخدم أن يراجع الواجهة بنفسه.

## حدود السلامة والبيئة

- لا بيانات تطبيق أو build أو cache أو test أو recovered output على C: إطلاقاً. المسار الأساسي على الجهاز G:\FaddaTask، وStorageRoot يجب ألا يختار C: تلقائياً.
- لا تحذف أو تعدل بيانات المستخدم، لا تنقل تطبيقاً مثبتاً، ولا تغير إعدادات النظام أو Registry. الاختبارات العملياتية محصورة في ملفات/folders أنشأها الوكيل بنفسه داخل fixtures، وبنسخ احتياطية وhashes.
- استخدم صراحة PASS وFAIL وNOT RUN وBLOCKED. عملية CLI التي تطبع ERR لكن تنتهي exit code 0 هي رفض حماية ناجح في ذلك الاختبار المحدد، لا نجاح العملية التي رفضها.
- Desktop ProcessContainer قد لا يرى أقراص host، وقد يكون غير مرتفع الصلاحية. لا تستخدم scheduled tasks أو Terminal أو browser كممر لتجاوز ذلك. اعمل ما تسمح به الأدوات، واكتب blocker دقيقاً فقط للباقي.
- حافظ على تصميم الويب كمرجع بصري، وليس كتقنية الواجهة. UI native Rust controls حصراً.
- لا تحفظ أسراراً أو توكنات في الملفات أو اللوجات.

## تعريف الاكتمال

المهمة تكتمل عندما يكون آخر CI أخضر، أحدث fadda.exe مطابقاً لـ SHA المخزن على G:، واجهة سطح المكتب الأصلية تفتح وتعرض RTL والتبويبات ورسائل صلاحيات صادقة، تجارب Cleaner/AppMove/Undelete على fixtures أكملت المقارنات أو سُجلت BLOCKED بأدلة بيئية واضحة، وجميع وثائق الاستمرار متسقة مع النتائج ومرتفعة إلى GitHub.

---

المستندات المصدر للحالة التفصيلية: NEXT_STEPS.md وSTARTUP-INVESTIGATION.md وgate_report.json وDESKTOP-SHT4V9P-CHECKLIST.md.
