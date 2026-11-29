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
pnpm --filter @workspace/api-server run dev
pnpm --filter @workspace/fadda run dev
```

## حالة تسليم Windows

هذا الرفع يحفظ الحالة الحالية للمصدر، وليس إصدارًا جاهزًا للاستخدام. **لم ينجح `cargo test --workspace` بعد، ولا يوجد `fadda.exe` مبني ضمن هذا الرفع.** توجد أخطاء توافق في `fadda-server` تمنع التحقق من مساحة العمل والبناء التنفيذي.

ابدأ من [`windows-fadda/CONTINUATION.md`](windows-fadda/CONTINUATION.md)؛ يحتوي على نتيجة آخر اختبار، الأخطاء المعروفة، وخطوات الاستكمال والتحقق على Windows.
