# فضّي — Fadda

فضّي مشروع عربي أولًا لتحليل مساحة الأقراص في Windows وتنظيف الملفات الآمنة ونقل البرامج بين الأقراص. يحتوي المستودع على واجهة الويب/API للتطوير، ومصدر تطبيق Windows المكتوب بـRust.

## أجزاء المشروع

- `artifacts/fadda/` — واجهة React/Vite: التنظيف، استكشاف المساحة، نقل البرامج، والحجر والاستعادة.
- `artifacts/api-server/` — API التطوير والتكامل مع الواجهة.
- `windows-fadda/` — مساحة عمل Rust لتطبيق Windows، بما فيها المحرك، الحماية، الفهرسة، الخادم المضمّن، ونقل البرامج عبر NTFS junctions.
- `lib/` — تعريفات API ومكتبات مشتركة.

## تشغيل نسخة الويب محليًا

```bash
pnpm install --frozen-lockfile
pnpm --filter @workspace/db push        # يحتاج DATABASE_URL إلى Postgres
DATABASE_URL=... pnpm --filter @workspace/api-server run dev   # المنفذ 8080
pnpm --filter @workspace/fadda run dev                        # يوجّه /api إلى 8080
```

## حالة Windows

مساحة عمل Rust تترجم وتنجح اختباراتها: `cargo test --workspace --no-fail-fast --lib --bins --tests` يمر بـ52 اختبارًا بلا فشل في 13 مجموعة، والواجهة مضمّنة في الخادم للاستخدام عبر المتصفح (`--serve`)، بينما `fadda.exe` نفسه يفتح نافذة Win32 نتيف بلا أي متصفح. `fadda.exe` يُبنى لهدف `x86_64-pc-windows-gnu` ويُتحقق منه كـPE32+ GUI (آخر بناء: 2,865,664 بايت، SHA-256 `B137977DC1CDE2922BDC35DC50E155FA63A8E2FBF10B09B3F78A8C26F1A1C6F9`) وليس مرفوعًا للمستودع لأنه مستثنى. آخر بناء للـexe جرى بعد آخر بناء للواجهة، فنسخة الواجهة المضمّنة فيه حديثة.

`/api/windows-build` يعرض الحجم وSHA-256 الفعليين، و`/api/windows-build/download` يرسل الملف نفسه بايتًا ببايت. يبحث الخادم عن الملف في مخرجات البناء الحديثة أولًا ثم `dist/`، فنسخة `dist` القديمة لا تحجب بناءً أحدث. حدّد `FADDA_EXE_PATH` لتوجيه الخادم إلى نسخة محددة.

نقاط API المنفذة في `artifacts/api-server`: `GET /api/healthz`، `GET /api/drives`، `POST /api/drives/:letter/scan`، `GET /api/drive-tree`، `POST /api/analyze`، `GET /api/analyze/latest`، `POST /api/clean/item`، `POST /api/clean/batch`، `GET /api/quarantine`، `POST /api/quarantine/:id/restore`، `POST /api/quarantine/restore-last`، `GET /api/apps`، `POST /api/apps/move`، `POST /api/apps/:id/restore`، `GET /api/activity`، `GET /api/windows-build`، `GET /api/windows-build/download`.

## التحقق من الواجهة

فُحصت الشاشات الخمس (التنظيف، الملفات، نقل البرامج، الحجر، التحميل) في متصفح فعلي عند عرض 390 و768 و1440: لا أخطاء صفحة أو console، لا تجاوز أفقي، ولا نص مقصوص أو متراكب، ولا نص منخفض التباين. هيكل التحميل يطابق ارتفاع صفوف القوائم، وأصغر نص ثانوي 12px، ووصف الصفحة `<meta>` مكتوب للمنتج بدل نص القالب.

ملاحظتان إرشاديتان متبقيتان: مربّع صغير (22px) داخل خريطة المساحة لأن حجمه يتبع حجم المجلد، ودرجة انتقال تخطيط 0.41 على سطح المكتب بعد تحميل البيانات (أغلب الظن من استبدال خط الويب العربي بعد الرسم الأول، ولم يُثبت السبب).

غير متحقق بعد: تشغيل الملف على Windows/NTFS حقيقي (قراءة `$MFT`، Junction فعلي، حذف NTFS، الحجر والـUndo على قرص Windows). التفاصيل وسجل الأوامر في [`windows-fadda/CONTINUATION.md`](windows-fadda/CONTINUATION.md).
