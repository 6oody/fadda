# قائمة التحقق — DESKTOP-SHT4V9P / Fadda Native

الجهاز Windows 10 Home. كل ملفات Fadda والاختبار على G:\FaddaTask، لا C:.

## الحالة الحالية

- الكود المرجعي b7eff42؛ commit التوثيق 910540a على الفرع نفسه. تحقق من HEAD الحالي.
- CI أخضر: [Run 46678897097](https://github.com/6oody/fadda/actions/runs/46678897097)، Artifact 15504212868.
- artifact: 4,709,888 bytes، SHA-256 A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02.
- هذا artifact لم ينشر بعد على الجهاز. الموجود حالياً build bd98ced، 4,697,600 bytes، SHA-256 960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E.
- آخر نسخة قبل استبدال binary محفوظة تحت G:\FaddaTask\bin\backups\fadda-before-native-bd98ced.exe.

## تشغيل وتصميم الواجهة

- bd98ced: **PASS** — شُغّل exe كنافذة Rust أصلية، بدون browser/WebView، والتقط framebuffer لأربع تبويبات. العربية المتصلة وRTL ظاهران، والـ toolbar أعلى الصفحة وليس منتصفها.
- آخر صور الالتقاط توضح أنه لا تظهر أقراص داخل ProcessContainer. b7eff42 أضاف رسالة تحذير/بطاقة غياب الأقراص وصفحات فارغة أوضح وتمركزاً؛ **أعد نشر b7eff42 والتقط وراجع الصور قبل PASS نهائي**.
- وضع الالتقاط: TEMP وTMP وFADDA_DATA_DIR وFADDA_GUI_CAPTURE_DIR تحت G:؛ يكتب native-cleaner.bmp وnative-appmove.bmp وnative-undelete.bmp وnative-settings.bmp ثم capture-complete.txt. لا ينفذ إجراءات تنظيف أو نقل أو استعادة.

## بوابات CLI المرصودة على bd98ced

- --selftest: **PASS**، G5/G7 verified، StorageRoot = G:\FaddaTask\data.
- --drives داخل ProcessContainer: **BLOCKED/NOT VISIBLE**، خرج بلا أقراص. اختبار منفصل سابق بصلاحية Administrator سجّل C: SYSTEM NTFS وE/G/H/I NTFS. لا تخلط الاختبارين.
- --move C:\Windows G:: **PASS للحماية فقط**؛ HardGuard رفض نقل مسار نظام Windows.
- --undelete-recover G: إلى مجلد على G:: **PASS للحماية فقط**؛ الاستعادة على نفس قرص المصدر رُفضت.
- --undelete-quick G:: **PASS للحماية فقط**؛ أظهر الحاجة إلى Run as Administrator، لا يوجد Quick Scan فعلي.

## غير منفذ — لا تسجله PASS

- ب7: نشر على الجهاز، selftest وصور framebuffer والتحقق من رسالة غياب الأقراص.
- Cleaner Analyze/Delete/Undo على fixture أنشأه الاختبار بنفسه ومقارنة SHA قبل وبعد Undo.
- AppMove/Restore على مجلد dummy أنشأه الاختبار، إثبات junction، عدم نقل برنامج مثبت قط. يتطلب target non-C: مرئياً.
- Undelete Quick/Deep على ملف اختبار بعد حذفه من test media، واستعادة إلى volume مختلف غير C: ومقارنة SHA. Raw NTFS يتطلب Admin.

## قواعد الاختبار

1. لا تختبر على user data أو البرامج المثبتة أو Windows. ضع fixtures فقط تحت G:\FaddaTask\fixtures مع أسماء فريدة.
2. احسب SHA للملفات التي أنشأها الاختبار قبل وبعد العمليات. أعدها/احذفها فقط بعد إثبات أنها fixtures من إنشائه.
3. لا تبنِ أو تفك zip أو تخزن recovered output على C:.
4. لا تتجاوز ProcessContainer باستخدام scheduled tasks أو host terminals أو browser. إذا تعذرت مشاركة test drive أو الصلاحيات، دوّن BLOCKED بدليل.
5. تحقق من latest CI وArtifact وhash قبل النشر. خذ backup فريداً من fadda.exe الموجود.
6. سجّل كل خطوة PASS أو FAIL أو NOT RUN أو BLOCKED في gate_report.json وNEXT_STEPS.md وCONTINUATION.md.
