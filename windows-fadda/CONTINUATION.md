# تسليم الاستكمال — فضّي (Fadda)

آخر تحديث: 29 نوفمبر 2026

## الهدف

تطبيق تنظيف أقراص Windows خفيف، عربي أولًا، مبني بـRust. يحتوي المستودع كذلك على واجهة React/Vite للتطوير، ومحلل متعدد الأقراص، ومستكشف ملفات مرئي، وتنظيف آمن، ونقل برامج باستخدام NTFS directory junctions.

## الحالة الحالية (متحقق منه في هذه الجلسة)

- `cargo test --workspace --no-fail-fast --lib --bins --tests` ينجح: 43 اختبارًا في 13 مجموعة، 0 فشل. ملاحظة مهمة: التشغيل بدون `--lib --bins --tests` قد ينتهي بسطور `Doc-tests … running 0 tests`، وهي اختبارات توثيق فارغة، فلا تُقرأ كأنها صفر اختبارات. راجع «سجل التحقق» أدناه.
- `fadda-server` صار متوافقًا مع الأنواع الحالية. أُزيلت قيم AI/NetRef الوهمية، ويستخدم الخادم الآن `AiJudge` الحقيقي (بعد تحقق G5 من النموذج) و`ReferenceStore` المحلي عبر `RebuildProof::evaluate_and_mint_fast`. العناصر التي يعيدها HardGuard أو فيتو الذكاء/الإنترنت لا تظهر كقابلة للتنظيف.
- الحقول الاختيارية `owner_app` و`rule_id` في عناصر مراجعة النظام تُعالَج دون قيم وهمية.
- أُصلح خللان في `fadda-mover`: اسم المجلد ومسار الوجهة يُشتقان الآن من مسار Windows المطبَّع بدل `Path::file_name()` (كان `C:\Program Files\Windows Defender` يمر عبر HardGuard، وكان اسم الوجهة يخرج `Dsrc` بدل `src`).
- CLI: أُضيف `--help`، ورفض الوسائط غير المعروفة، وأكواد خروج (0 نجاح، 1 فشل تنفيذ، 2 خطأ وسائط)، والتحقق من منفذ `--serve`، وطباعة `app_id` بعد `--move` لتسهيل `--restore-app`. اسم الحزمة `fadda` (لا `fadda-cli`)؛ ابنِها بـ`cargo build --bin fadda`.
- `/api/windows-build` يعرض الحجم وSHA-256 الفعليين للملف التنفيذي، و`/api/windows-build/download` يرسل البايتات نفسها. إن ضُبط `FADDA_EXE_PATH` فهو مرجع نهائي ولا رجوع لمسارات أخرى.
- الواجهة تعمل مع الـAPI محليًا: كل مسارات `/api` المستخدمة ترجع 200 بعد تهيئة قاعدة Postgres (`pnpm --filter @workspace/db push`). فحص المتصفح على 390 و768 و1440 للشاشات الخمس بلا أخطاء صفحة أو console، ولا تجاوز أفقي، ولا نص مقصوص أو متراكب، ولا نص منخفض التباين. آخر تحسينات: هيكل تحميل (skeleton) بارتفاع صفوف القوائم نفسه لتقليل القفز، وحد أدنى 12px لكل نص ثانوي، ووصف `<meta>` حقيقي بدل نص Replit المؤقت.
- ملاحظتان متبقيتان من فحص المتصفح (إرشاديتان): مربّع صغير داخل خريطة المساحة (`$Recycle.Bin` بارتفاع 22px) لأن الحجم يتبع مساحة المجلد، ودرجة انتقال تخطيط 0.41 على سطح المكتب بعد التحميل (أغلب الظن بسبب استبدال خط الويب العربي بعد الرسم الأول؛ لم يُثبت ذلك).
- `fadda.exe` مبني ومتحقق كـPE32+ (Windows GUI، x86-64): 2,865,664 بايت، SHA-256 `B137977DC1CDE2922BDC35DC50E155FA63A8E2FBF10B09B3F78A8C26F1A1C6F9`. الملف غير مرفوع للمستودع (مستثنى). نقطتا النهاية في الخادمين (`/api/windows-build` و`/download`) تعيدان هذه البايتات نفسها (`cmp` متطابق مع ملف البناء). الاستيرادات كلها من DLLs نظامية (KERNEL32/USER32/GDI32/WS2_32/ntdll + api-ms-win-crt) فلا يحتاج `libgcc` أو `libwinpthread` ولا متصفحًا ولا WebView2.
- **نافذة نتيف بدل المتصفح:** تشغيل `fadda.exe` بدون وسائط يفتح نافذة Win32 حقيقية (`crates/fadda-server/src/native_window.rs`) بأزرار GDI ونصوص عربية يرسمها ويندوز نفسه: قائمة أقراص، «فحص»، «تنظيف الآمن»، وقائمة نتائج. النافذة تنادي `route_api` مباشرة داخل نفس العملية (نفس المحرّك ونفس فحوص الأمان)، والفحص يعمل على خيط منفصل ثم يعيد النتيجة بـ`PostMessage`. مساعدات تحليل تقارير JSON في `report_text.rs` مغطاة باختبارات تعمل على كل الأنظمة. المتصفح بقي متاحًا فقط عبر `--serve <port>` كخيار احتياطي.
- **إصلاح نافذة فارغة:** كان `run_desktop_app` يشغّل نافذة Edge (`--app`) ثم يعود بمجرد خروج عملية التشغيل، فينتهي البرنامج ويُغلق الخادم المحلي الذي تقرأ منه النافذة → صفحة فارغة وعنوانها `127.0.0.1 /`. الآن عملية الخادم مستقلة عن المتصفح: `launch_native_app_window` لا ينتظر العملية الابتدائية، و`wait_for_desktop_session` تُبقي الخادم حيًّا حتى تُرسل الصفحة `POST /api/session/bye` (نبضة `pagehide`) أو تنتهي مهلة 120 ثانية دون أي تحميل للصفحة، مع حاجز خمول 6 ساعات. لكل تشغيل مجلد تعريف جديد `%TEMP%\fadda-desktop-<pid>` لتفادي أقفال Edge القديمة. القواعد مغطاة باختبارات `desktop_session_*`.
- البناء الأخير جرى **بعد** `pnpm --filter @workspace/fadda run build`، فنسخة الواجهة المضمّنة داخل `fadda.exe` هي آخر نسخة (تشمل التفاف أسماء العناصر الطويلة على سطرين في شاشة التنظيف). أي تعديل لاحق في الواجهة يحتاج إعادة بناء الواجهة ثم الـexe بهذا الترتيب.
- `windows-fadda/dist/fadda.exe` باقٍ على نسخة قديمة (1,815,040 بايت) ولم يُستبدل في هذه الجلسة (نسخ الملف التنفيذي إلى `dist/` لم يُسمح به تلقائيًا)؛ هذا غير مؤثر لأن الخادمين يفضلان بناء `target/` الأحدث.
- الخادمان (Rust والـNode) يبحثان عن `fadda.exe` في مخرجات البناء الحديثة أولًا ثم `dist/`، فنسخة `dist` القديمة لا تحجب بناءً أحدث. اختبار `release_build_is_preferred_over_dist_copy` يثبّت هذا الترتيب.
- **لم يُتحقق منه بعد: تشغيل `fadda.exe` على Windows حقيقي أو NTFS.** لا يوجد Windows أو Wine في بيئة العمل، فمسار Junction الحقيقي وقراءة `$MFT` وحذف NTFS الفعلي تحتاج جهاز Windows.

## سجل التحقق (أوامر فعلية)

```bash
cd windows-fadda && cargo test --workspace --no-fail-fast --lib --bins --tests   # 43 passed, 0 failed (13 suites)
cd windows-fadda && cargo test -p fadda-server              # 2 passed (HTTP: health + windows-build + download, unit + tests/api_http.rs)
pnpm --filter @workspace/fadda run build                    # الواجهة إلى artifacts/fadda/dist/public
pnpm install --frozen-lockfile && pnpm --filter @workspace/db push
PORT=8080 pnpm --filter @workspace/api-server dev           # كل المسارات 200
PATH=/tmp/wbin:$PATH cargo build --release --target x86_64-pc-windows-gnu --bin fadda
./target/debug/fadda --serve 17899   # / 200، /assets/index-BKtPbnTf.js 200 (نسخة الواجهة الحالية)، /api/healthz 200،
                                     # /api/windows-build 200، والتنزيل مطابق بايتًا لبناء release (cmp)
```

بناء Windows: البيئة لا تحتوي mingw ولا تسمح بمستودعات apt، فاستُخدم `zig cc` (عبر `pip install ziglang`) كبديل لـ`x86_64-w64-mingw32-gcc`:

```bash
printf '#!/bin/bash\nargs=()\nfor a in "$@"; do\n  case "$a" in\n    -l:libpthread.a|-lmsvcrt|-lgcc|-lmingwex|-lmingw32|-Wl,--disable-auto-image-base|-fno-use-linker-plugin|-no-pie) ;;\n    -lgcc_eh) args+=("-lunwind") ;;\n    *) args+=("$a") ;;\n  esac\ndone\nexec python3 -m ziglang cc -target x86_64-windows-gnu "${args[@]}"\n' > /tmp/wbin/x86_64-w64-mingw32-gcc
chmod +x /tmp/wbin/x86_64-w64-mingw32-gcc
PATH=/tmp/wbin:$PATH cargo build --release --target x86_64-pc-windows-gnu --bin fadda
```

اختبارات النقل/الاستعادة على مجلدات مؤقتة قابلة للحذف (Linux، بمسارات نسبية بأسماء `D:\...` لأن HardGuard يرفض مسارات POSIX):

```
fadda --move 'D:\Apps\OldGame' E  → OK، نسخ إلى E:\FaddaApps\OldGame، ثم symlink بديل لـJunction على Linux
fadda --restore-app <app_id>      → OK، عاد D:\Apps\OldGame مجلدًا حقيقيًا
sha256(المصدر قبل النقل) == sha256(بعد الاستعادة)  → ROUNDTRIP_BYTE_IDENTICAL=YES
--move 'C:\Windows' E       → ERR HardGuard (exit 1)
--move 'D:\nope' E          → ERR المجلد غير موجود (exit 1)
--bogus                     → ERR وسيط غير معروف (exit 2)
--selftest                  → PASS (G5 + G7 + StorageRoot)، exit 0
--serve 17899               → /api/healthz=200، /api/windows-build يطابق ملف البناء، الواجهة المضمّنة على / = 200
```

تنبيه عند إعادة التجربة: `Path::new("D:\Apps\OldGame")` على Linux اسم ملف واحد بشرطة مائلة عكسية، لذلك تُنشأ المجلدات بأسماء تحتوي `\` فعليًا (مثلًا عبر `os.makedirs`)، لا بـ`mkdir -p` الذي ينشئ تداخلًا مختلفًا.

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
