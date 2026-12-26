# Fadda: طريق النسخة الاحترافية

## Destination

برنامج Windows أصلي بـRust يفحص الأقراص المحلية، ويشرح للمستخدم إيه اللي ممكن يتنضّف وليه من غير مخاطرة بملفاته. هدف السرعة ثانية إلى ثانيتين **لاكتمال الجرد والترشيحات** على حالات نحددها ونقيسها، مش وعد حالي لكل جهاز أو نظام ملفات.

## Notes

الخريطة دي مستوحاة من [Wayfinder الأصلي](https://github.com/mattpocock/skills/blob/main/skills/engineering/wayfinder/SKILL.md) وبتستخدم Markdown جوّه فرع التطوير كمتعقّب قرارات. التنفيذ بيتقسّم بعد حسم القرارات، مش قبلها. [مكتبة مهارات المشروع](../../.agents/skills/) مرجع كل مسار. اتعامل مع الأرقام والأمان على قد الدليل؛ حافظ على Rust والواجهة الأصلية والعربية، وسياسة الكتابة المقيدة والمسح للقراءة فقط كافتراضي. لا تنشر Issues عامة لمجرد وجود الخريطة.

## Decisions so far

- [القياس المتحقق لحد دلوقتي](tickets/00-current-baseline.md): نسخة QA مثبتة على بيئة ويندوز تجريبية؛ مش منتجًا جاهزًا للبيع.
- [قرار قبول Stage27 والأهداف المفتوحة](acceptance-stage27.md): 37/37 اختبارًا محددًا و52 بصمة، Epic/Archive/Data Rescue/Recovery؛ بوابة الحزمة موقوفة. [Stage24 السابق](https://github.com/6oody/fadda/blob/f66aae5c44087c2175816d0b021e249598061e55/docs/wayfinder/acceptance-stage24.md) و[قائمة preflight](https://github.com/6oody/fadda/blob/a0c3b607051c3d9c14c8bd16051e2c5e6cc9bdfe/docs/wayfinder/preflight-checklist.md).

## Decision frontier

- [نقل البيانات والبرامج بين أجهزة ويندوز](tickets/10-windows-pc-migration.md): منافسة EaseUS Todo PCTrans، منفصل عن النقل بين أقسام نفس الجهاز.
- [استرجاع الملفات المحذوفة من ويندوز](tickets/09-deleted-file-recovery.md): منفصل عن التراجع عن التنظيف؛ أول بوابة استرجاع ملف معروف على ويندوز.
- [إثبات التكرار قبل عرض الملفات كنسخ متطابقة](tickets/08-duplicate-identity.md)
- [تعريف هدف الثانية أو الثانيتين](tickets/01-performance-contract.md)
- [تغطية كل الدرايفات والفحص القابل للإلغاء](tickets/02-volume-coverage.md)
- [إثبات إن ترشيحات التنضيف جديرة بالثقة](tickets/03-recommendation-proof.md)
- [حساب المساحة اللي ممكن ترجع](tickets/04-space-accounting.md)
- [خطوات الواجهة العربية](tickets/05-ux-flow.md)
- [بوابات اختبارات ويندوز](tickets/06-windows-validation.md)
- [شروط الإصدار التجاري](tickets/07-release-gates.md)

## Not yet specified

تجربة معلوماتية أسرع على أجهزة بطيئة، أثر تعدد الدرايفات على نفس القرص، تغطية الأشكال المتقدمة من أنظمة الملفات، أفضل تفسير للترشيح عند عدم كفاية الدليل، تجربة بدون G: وبغير صلاحيات مرتفعة، وأدلة حاجة العملاء قبل التسعير.

## Out of scope

نسخ كود برنامج مملوك، مسح تلقائي من غير موافقة، نقل بيانات المستخدم للسحابة كافتراضي، تخفيف حماية أقراص النظام، النشر أو البيع من غير إذن مستقل، والادعاء إن نتيجة fixture صغيرة تثبت الأداء على كل جهاز.
