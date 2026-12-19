# Prototype Arabic-first inventory and review

- Type: prototype / owner feedback later
- Depends on: All-volume coverage; recommendation proof
- State: open

## Question and evidence required

Compare a focused flow (choose drives → see live analysis → review recommendations) with the existing navigation. Preserve deep inventory access without making a beginner sort the entire disk. Define per-drive completion, exclusions, first result versus final result, visible keyboard focus, reason and side-effect messaging, and full LTR paths in RTL reading order. Verify the workflow using 100/150/200% scaling and keyboard-only interaction. Do not require the owner to install the current QA build just to make this decision.

A cancel command queued behind the scan is not cancellation: use an out-of-band token and epoch-scoped delivery. Completed volumes can remain browsable after cancellation; incomplete or stale results cannot authorize cleanup. Only ask the owner questions after showing a prototype with concrete tradeoffs.

Cancellation leaves completed volume results available for read-only browsing. Mutation stays disabled for the canceled epoch; a new verified complete scope is required.

## معيار سهولة الاستخدام لكل الواجهة

العبرة بإن المستخدم يعرف هو فين، ويبدأ من هدفه، ويشوف إيه اللي حصل من غير ما يقرأ مصطلحات تقنية. نتعلم من [دليل EaseUS Todo PCTrans](https://www.easeus.com/tutorial/pctrans-free-user-guide.html) وضوح اختيار المسار والخطوة التالية؛ لا ننسخ التصميم ولا نعرض ميزة غير موجودة.

| الهدف | الخطوات اللي يتوقعها المستخدم | إيه لازم يكون واضح |
| --- | --- | --- |
| أفهم المساحة | اختيار الأقراص ← متابعة الفحص ← استعراض النتائج | المستخدم والمتاح على القرص غير تقدّم الفحص؛ نتيجة جزئية أو سعة مجهولة ما تبانش كصفر. |
| أفضّي مساحة | مراجعة السبب ← اختيار العناصر ← تأكيد ← نتيجة | الملاحظات غير القابلة للتنفيذ ما تعرضش أزرار الحجر؛ إيصال النتيجة يفرّق بين المطلوب والمنقول فعلًا. |
| أرجّع ملفات | اختيار المصدر ← معاينة واختيار ← حفظ إلى وجهة واضحة | ما فيش ضمان استرجاع كامل، ولا إجراء يشمل عناصر مخفية عن المراجعة. |
| أنقل أو أنسخ ملفات | اختيار نوع النقل ← مراجعة المصدر والوجهة ← تأكيد ← تحقق | نقل ملفات من أرشيف غير نقل جهاز كامل، وتحقيق بصمة الأرشيف غير مقارنة الملف المحفوظ بالأصل. |
| استعرض التفاصيل أو غيّر الإعدادات | مسار ثانوي سهل الرجوع منه للرئيسية | أسماء متّسقة، وصف مختصر، قوائم تفصيلية لا تزاحم المهمة الأساسية. |

قاعدة مشتركة: إجراء رئيسي واضح في كل خطوة، وحدود وأثر أي كتابة قبل التأكيد، وما فيش اختيار مسبق لإجراء يغيّر الملفات. نراجع تناسق النصوص والأزرار والمسافات وحالات الانتظار والفراغ والخطأ والنجاح الجزئي، مع العربية من اليمين لليسار ومسارات الملفات باتجاهها المقروء. بوابة الدمج لكل دفعة: اختبارات مشهد ونطاق الإجراء، ثم تجربة ويندوز من نقطة دخول المستخدم على دقات مختلفة وبالكيبورد. اختبارات المشهد مش بديل للتجربة الحية، والدفعة الأولى مش اعتماد لباقي الشاشات.

## المرجع البصري اللي اتحدد

المرجع رقم ٣ هو [شاشة اختيار البيانات في Apple Migration Assistant](https://support.apple.com/en-eg/102565). ناخد منها ترتيب المهمة والإحساس بالهدوء: عنوان واضح، شرح قصير، قائمة قابلة للتوسيع، ومعلومات كفاية قبل الاستمرار. ما ننسخش النصوص أو الأيقونات أو إطار نافذة ماك. فضّي يحتفظ بهويته وأزرار نافذة ويندوز، ونقلل الألوان والزخرفة وندّي كل شاشة إجراء رئيسي واحد واضح.

- **الرئيسية:** أظهر أهم أهداف فضّي (تحليل الأقراص، التنظيف، استرجاع المحذوفات، النقل والنسخ)، وباقي المهام في تجميع مسمّى يمكن فتحه بالماوس والكيبورد. فتح مسار من الرئيسية لا يبدأ عملية كتابة أو فحص تلقائي من الرئيسية.
- **داخل المهام:** كرر نفس الترتيب من اختيار النطاق أو المصدر إلى المراجعة ثم التأكيد. في النقل اعرض المصدر والوجهة، وما تقدّمش نقل جهاز بالكامل على إنه متاح. في الاسترجاع اعرض حالة الفحص وتحديد الملفات ومكان الحفظ منفصلين.
- **الدليل المرئي:** نشارك لقطات من المُصيّر الأصلي على ويندوز للنتيجة، لا صور تصور بوصفها من التطبيق. نتحقق من عنوان ومهام الرئيسية عند عرض صغير، الوصول للخيارات بالكيبورد، وعدم بدء تعديل ملفات مع التنقل. قبل إعلان اكتمال الواجهة كلها نحتاج مرورًا حيًا على كل المسارات الأساسية وحالات الانتظار والخطأ.
