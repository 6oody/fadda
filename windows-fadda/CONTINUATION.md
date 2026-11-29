# تسليم الاستكمال — فضّي (Fadda)

آخر تحديث: 29 نوفمبر 2026

## الهدف

تطبيق تنظيف أقراص Windows خفيف، عربي أولًا، مبني بـRust. يحتوي المستودع كذلك على واجهة React/Vite للتطوير، ومحلل متعدد الأقراص، ومستكشف ملفات مرئي، وتنظيف آمن، ونقل برامج باستخدام NTFS directory junctions.

## الحالة الحالية (متحقق منه في هذه الجلسة)

- `cargo test --workspace --no-fail-fast` ينجح: 43 اختبارًا، 0 فشل. راجع «سجل التحقق» أدناه للأوامر.
- `fadda-server` صار متوافقًا مع الأنواع الحالية. أُزيلت قيم AI/NetRef الوهمية، ويستخدم الخادم الآن `AiJudge` الحقيقي (بعد تحقق G5 من النموذج) و`ReferenceStore` المحلي عبر `RebuildProof::evaluate_and_mint_fast`. العناصر التي يعيدها HardGuard أو فيتو الذكاء/الإنترنت لا تظهر كقابلة للتنظيف.
- الحقول الاختيارية `owner_app` و`rule_id` في عناصر مراجعة النظام تُعالَج دون قيم وهمية.
- أُصلح خللان في `fadda-mover`: اسم المجلد ومسار الوجهة يُشتقان الآن من مسار Windows المطبَّع بدل `Path::file_name()` (كان `C:\Program Files\Windows Defender` يمر عبر HardGuard، وكان اسم الوجهة يخرج `Dsrc` بدل `src`).
- CLI: أُضيف `--help`، ورفض الوسائط غير المعروفة، وأكواد خروج (0 نجاح، 1 فشل تنفيذ، 2 خطأ وسائط)، والتحقق من منفذ `--serve`، وطباعة `app_id` بعد `--move` لتسهيل `--restore-app`. اسم الحزمة `fadda` (لا `fadda-cli`)؛ ابنِها بـ`cargo build --bin fadda`.
- `/api/windows-build` يعرض الحجم وSHA-256 الفعليين للملف التنفيذي، و`/api/windows-build/download` يرسل البايتات نفسها. إن ضُبط `FADDA_EXE_PATH` فهو مرجع نهائي ولا رجوع لمسارات أخرى.
- الواجهة تعمل مع الـAPI محليًا: كل مسارات `/api` المستخدمة ترجع 200 بعد تهيئة قاعدة Postgres (`pnpm --filter @workspace/db push`). فحص المتصفح على 390 و768 و1440 للشاشات الخمس بلا أخطاء صفحة أو console، ولا تجاوز أفقي، ولا نص منخفض التباين (أُصلحت ألوان شرائح الأقراص وشارات التصنيف وحجم خط الشرائح).
- `fadda.exe` مبني ومتحقق كـPE32+ (Windows GUI، x86-64): 2,901,504 بايت، SHA-256 `424F1531ECFF9DA94B9FD824D196CEC8289A401E74F7AF60AF2E4F5B2F78B520`. الملف غير مرفوع للمستودع (مستثنى).
- الخادمان (Rust والـNode) يبحثان عن `fadda.exe` في مخرجات البناء الحديثة أولًا ثم `dist/`، فنسخة `dist` القديمة لا تحجب بناءً أحدث. اختبار `release_build_is_preferred_over_dist_copy` يثبّت هذا الترتيب.
- **لم يُتحقق منه بعد: تشغيل `fadda.exe` على Windows حقيقي أو NTFS.** لا يوجد Windows أو Wine في بيئة العمل، فمسار Junction الحقيقي وقراءة `$MFT` وحذف NTFS الفعلي تحتاج جهاز Windows.

## سجل التحقق (أوامر فعلية)

```bash
cd windows-fadda && cargo test --workspace --no-fail-fast   # 43 passed, 0 failed
cd windows-fadda && cargo test -p fadda-server              # 2 passed (HTTP: health + windows-build + download, unit + tests/api_http.rs)
pnpm --filter @workspace/fadda run build                    # الواجهة إلى artifacts/fadda/dist/public
pnpm install --frozen-lockfile && pnpm --filter @workspace/db push
PORT=8080 pnpm --filter @workspace/api-server dev           # كل المسارات 200
PATH=/tmp/wbin:$PATH cargo build --release --target x86_64-pc-windows-gnu --bin fadda
```

بناء Windows: البيئة لا تحتوي mingw ولا تسمح بمستودعات apt، فاستُخدم `zig cc` (عبر `pip install ziglang`) كبديل لـ`x86_64-w64-mingw32-gcc`:

```bash
printf '#!/bin/bash\nargs=()\nfor a in "$@"; do\n  case "$a" in\n    -l:libpthread.a|-lmsvcrt|-lgcc|-lmingwex|-lmingw32|-Wl,--disable-auto-image-base|-fno-use-linker-plugin|-no-pie) ;;\n    -lgcc_eh) args+=("-lunwind") ;;\n    *) args+=("$a") ;;\n  esac\ndone\nexec python3 -m ziglang cc -target x86_64-windows-gnu "${args[@]}"\n' > /tmp/wbin/x86_64-w64-mingw32-gcc
chmod +x /tmp/wbin/x86_64-w64-mingw32-gcc
PATH=/tmp/wbin:$PATH cargo build --release --target x86_64-pc-windows-gnu --bin fadda
```

اختبارات النقل/الاستعادة على مجلدات مؤقتة قابلة للحذف (Linux، بمسارات نسبية بأسماء `D:\...` لأن HardGuard يرفض مسارات POSIX):

```
fadda --move 'D:\src' E     → OK app_id=app-cbfd620c534556d9، ربط محلي (symlink بديل لـJunction على Linux)، البايتات متطابقة
fadda --restore-app app-…   → OK، D:\src عاد مجلدًا حقيقيًا بملفاته
--move 'C:\Windows' E       → ERR HardGuard (exit 1)
--move '…Windows Defender'  → ERR مكون نظام محمي (exit 1)
--move 'D:\nope' E          → ERR المجلد غير موجود (exit 1)، المصدر سليم
--move 'D:\src' D           → ERR نفس الدرايف (exit 1)
```

`quarantine` و`restore_latest_quarantine` مغطّيان باختبار وحدة قائم في `fadda-exec` (الحجر ثم Undo يعيد بايتات مطابقة).

## ما بقي على جهاز Windows

1. شغّل `fadda.exe` كمسؤول وتأكد من قراءة `$MFT` لكل قرص ومن إنشاء Junction حقيقي بعد `--move`، ثم `--restore-app`.
2. نفّذ حذفًا آمنًا لعنصر SAFE واحد على قرص تجريبي وتأكد من الحجر 30 يومًا ثم Undo.
3. اختبر حالة فشل أثناء النسخ (نقص مساحة/قفل ملف) للتأكد من التراجع الكامل؛ هذه الحالة لم تُثر على Linux.
4. أعد تشغيل خدمات Replit بعد رفع المصدر وتحقق من الشاشات الأربع هناك.

## ملاحظات تنفيذية

- `windows-fadda/target/` و`windows-fadda/dist/` مستثناة من Git؛ لا ترفع مجلدات البناء أو الملفات التنفيذية.
- ملفات النموذج ومرجع التصنيف داخل `windows-fadda/assets/` مطلوبة للبناء وموجودة بالمستودع.
- لا تجرّب حذف ملفات حقيقية أو نقل تثبيت برامج حقيقي قبل التحقق من الحماية والنسخ والاستعادة.
- لتشغيل الواجهة محليًا مع الـAPI أُضيف proxy تطويري لـ`/api` في `artifacts/fadda/vite.config.ts` (يوجَّه إلى `API_URL` أو `http://127.0.0.1:8080`).
