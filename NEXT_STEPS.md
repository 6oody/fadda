# خطة الاستكمال — Fadda Native Desktop

آخر تحقق حي: 1 ديسمبر 2026. المستودع https://github.com/6oody/fadda، الفرع `agent-handoff/2026-11-29`. اقرأ Git وActions قبل افتراض أن هذه آخر حالة.

## الحالة الأحدث الملزمة

راجع [VERIFIED-STATE.md](VERIFIED-STATE.md): CI `46692669876` أخضر على `cc781aa`، Artifact `15513860230`، exe المنشور `788BB813942D790BF5697506921F05D479A805A84CAB5DFAF35CC6BBBD9343E9`. أعيدت صور التبويبات وselftest وCleaner Delete/Undo على هذه النسخة نفسها ونجحت. SHA payload الجديد `74C4697933E78D1C9B75C7FB7CA937F983F5A50575807703E135C874D4EFB809`. الأدلة `evidence/native-cc781aa/`.

طلب مشاركة هدف AppMove رُفض لأن `E:\FaddaApps\FaddaFixture-20261201` غير موجود. المستخدم فقط يستطيع إنشاء المجلد ثم مشاركته عبر Desktop؛ لا تحاول إنشاءه خارج مجلد مشترك. Undelete باقٍ BLOCKED. توثيق ما بعد CI يُرفع بـ`[skip ci]`؛ لا تغييرات Rust.

## التحقق الأول المكتمل قبل إعادة البناء (تاريخي)

- كود التطبيق `b7eff42`؛ البناء المختبَر من commit `910540a`، [Run 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، Artifact `15504212868`، 64/64 اختبار CI.
- نُشر البناء الأول ثم استُبدل بالأحدث الموصوف أعلاه؛ حجمه `4709888` وبصمته `A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02`. تحققت البصمات والترويسة وحُفظ backup.
- **PASS**: selftest وStorageRoot على G:، التقاط framebuffer وفحص التبويبات الأربعة والعربية وRTL ورسالة تعذر رؤية الأقراص. زر Analyze معطل بلا أقراص. لا Browser أو WebView.
- **PASS**: Cleaner Analyze/dry-run → Delete → Quarantine → Undo على fixture منفصل بملف عشوائي `.tmp` واحد 4096 بايت. tier SAFE، rule `user_temp`. البصمة قبل/في الحجر/بعد Undo متطابقة. استخدم Undo API تطويريًا داخل العزل، وليس GUI. أزيلت بيانات fixture بعد التحقق والحجر فارغ.
- الأدلة `evidence/native-b7eff42/`؛ لا ادعاء بمساحة محررة أو بقياس C:.

## المتبقي وحدوده

1. **AppMove — BLOCKED**: لا يوجد مجلد هدف اختبار مشترك على قرص ثانٍ غير C:. المصدر سيكون dummy fixture ينشئه الوكيل تحت `G:\FaddaTask\fixtures`. CLI يبني الوجهة `<drive>:\FaddaApps\<source_leaf>`؛ المجلد المقترح للمشاركة عبر Replit Desktop هو `E:\FaddaApps\FaddaFixture-20261201`. تحقق من صلاحية المشاركة الفعلية قبل إنشاء dummy أو تشغيل Move. لا تطلب مشاركة القرص كاملًا ولا تتجاوز العزل. إذا أُتيح الهدف، افحص الكود أولًا ثم move/junction/target/restore وSHA مع cleanup لممتلكات الاختبار فقط. لا برنامج مثبت أو Registry أو إعدادات نظام.
2. **Undelete — BLOCKED**: رمز العملية ليس Administrator؛ لا وسيط اختبار خام مخصص ولا وجهة على قرص مختلف ضمن المشاركات الحالية. لم يُنفذ Quick أو Deep، ولم يُحذف payload. لا تستخدم G: المليء ببيانات المستخدم بدل وسيط اختبار. لا scheduled tasks أو terminal أو GUI كمسار تجاوز.
3. **Drive enumeration — BLOCKED**: `fadda --drives` صفر بايت؛ `[Environment]::GetLogicalDrives()` يعرض C/E/G/H/I/J. هذا اختلاف رؤية بين واجهتي النظام داخل العزل؛ السبب التفصيلي غير مثبت. لا تسجله PASS ولا تستنتج أن الجهاز بلا أقراص.
4. راجع أحدث CI بعد رفع الأدلة/الوثائق. أي binary جديد لا يرث دليل النشر أو الصور تلقائيًا: قارن SHA؛ إذا تغير، خذ backup ثم انشر والتقط النسخة نفسها. source ZIP الذي ينتجه CI يطابق HEAD لذلك التشغيل، لا التزامات توثيق لاحقة.

## قواعد ثابتة

- كل بيانات Windows/build/cache/tmp/test/recovery على غير C:؛ TEMP وTMP تحت `G:\FaddaTask\tmp`، والتشغيل العادي `FADDA_DATA_DIR=G:\FaddaTask\data`.
- واجهة Rust egui/eframe فقط؛ الويب مرجع بصري. `--serve` API اختياري لا واجهة التطبيق.
- PASS وFAIL وNOT RUN وBLOCKED بدقة. exit code 0 مع ERR ليس نجاح العملية.
- لا تطلب فحص GUI يدويًا من المستخدم. أوقف نفسك عند حدود Desktop ولا تتجاوزها.
