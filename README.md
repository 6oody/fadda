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

مساحة عمل Rust تترجم وتنجح اختباراتها: `cargo test --workspace` يمر بـ41 اختبارًا بلا فشل، والواجهة مضمّنة في الخادم. `fadda.exe` يُبنى لهدف `x86_64-pc-windows-gnu` ويُتحقق منه كـPE32+ GUI (مقاسه في آخر بناء 1,841,152 بايت) وليس مرفوعًا للمستودع لأنه مستثنى.

`/api/windows-build` يعرض الحجم وSHA-256 الفعليين، و`/api/windows-build/download` يرسل الملف نفسه. حدّد `FADDA_EXE_PATH` لتوجيه الخادم إلى نسخة محددة.

غير متحقق بعد: تشغيل الملف على Windows/NTFS حقيقي (قراءة `$MFT`، Junction فعلي، حذف NTFS، الحجر والـUndo على قرص Windows). التفاصيل وسجل الأوامر في [`windows-fadda/CONTINUATION.md`](windows-fadda/CONTINUATION.md).
