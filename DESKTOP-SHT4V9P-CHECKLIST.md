# قائمة التحقق الحية — DESKTOP-SHT4V9P (Fadda v1.8.4)

الجهاز: **DESKTOP-SHT4V9P** | النظام: **Windows 10 Home** | `C:` 128 GB SSD (~9 MB متاح) | `G:` 1 TB HDD

> **قاعدة إلزامية**: لا تضع `fadda.exe` أو مجلد المشروع أو أي ملفات مستعادة على قرص `C:` أبداً. استخدم `G:\Fadda\` دائماً. لا تحذف ملفات المستخدم أو تنقل برنامجاً مثبتاً قبل أخذ موافقة صريحة وفحص نسخة احتياطية.

## 1. تنزيل والتحقق من `fadda.exe` — **PASS**

- أحدث بناء مؤكد: [GitHub Actions Run 46624877405](https://github.com/6oody/fadda/actions/runs/46624877405)، Artifact `fadda-v1.8-windows-x86_64` (ID `15473958313`)، ويضم أيضاً `fadda-v1.8-src.zip`.
- تم الحفظ والتحقق داخل `G:\FaddaTask\fadda.exe`:
  - الحجم: **`4,667,904 bytes`** — **PASS**
  - `SHA-256`: **`6E2456AC33246ABBF52D8E7E50B243F681420D6F0D27F9EBBDB433E1FA6596E7`** — **PASS**

## 2. فحوص غير هدامة (PowerShell بصلاحية Administrator)

- `.\fadda.exe --selftest`: **PASS** (`ExitCode=0`, `G5 model verified, G7 refpack verified`, `StorageRoot` خارج `C:`).
- `.\fadda.exe --dry G:\FaddaTask`: **PASS** (`ExitCode=0`, `dirs=48`, `files=415`, `perm_denied_dirs=0`).
- `.\fadda.exe --dry C:\` (بصلاحية Administrator): **PASS** — `scan_mode=MFT_DIRECT` على NTFS، قراءة `1,749,760/1,749,760` سجل MFT (`dirs=215409`, `files=805081`, `perm_denied_dirs=0`), مطابقة مساحة القرص عبر `FSCTL_GET_NTFS_VOLUME_DATA`: **`112.80 GB / 113.02 GB (99.80%)`**، `gap=+233.3 MB`، `os_available_free=44.4 MB`، `pagefile.sys=11825.1 MB`.
- `.\fadda.exe --drives` (بصلاحية Administrator): **PASS** — الأقراص المكتشفة: `C:` (SYSTEM, NTFS, `0.04 GB` متاح)، `E:` (NTFS)، `G:` (NTFS)، `H:` (NTFS)، `I:` (NTFS).

## 3. تحقق واجهة Cleaner بأمان — **PARTIAL (بانتظار إعادة التحقق البصري بعد إصلاح RTL)**

- تم تشغيل `G:\FaddaTask\fadda.exe` وظهرت النافذة الأصلية (`1076x759`, `HasExited=False`).
- كشف الفحص البرمجي أن `egui 0.29` لا يدعم تشكيل الحروف العربية المتصلة ولا ترتيب BiDi RTL تلقائياً، لذا تمت إضافة وحدة `arabic_rtl.rs` (تشكيل Unicode Presentation Forms-B + لام-ألف + ترتيب BiDi بصري + محاذاة RTL في `desktop_gui.rs`).
- بانتظار تنزيل البناء الجديد من CI وإعادة الفحص البصري، ثم اختبار `Analyze` / `Delete Safe` / `Undo` على ملفات تجريبية فقط بعد موافقة المستخدم.

## 4. تحقق AppMove بأمان — **PARTIAL (فحص الحماية فقط)**

- `--move C:\Windows G:` — **PASS** (محظور عبر HardGuard).
- النقل الفعلي بـ `<JUNCTION>` والاستعادة (`Restore`) على مجلد برنامج تجريبي عبر قرصين: **NOT RUN** (بيئة ProcessContainer غير مرفوعة الصلاحية ومقيّدة على `G:\FaddaTask`).

## 5. تحقق Undelete على بيانات اختبار — **PARTIAL (فحوص الأمان فقط)**

- `--undelete-recover G: 1 G:\FaddaTask\tmp\rec_out` — **PASS** (رفض الاستعادة على نفس القرص المصدر).
- `--undelete-quick G:` بدون صلاحية مسؤول — **PASS** (رسالة واضحة تطلب التشغيل كمسؤول).
- الفحص الفعلي (`Quick Scan` / `Deep Carving`) ومطابقة `SHA-256` على ملف اختبار محذوف: **NOT RUN** (يتطلب PowerShell بصلاحية Administrator).

## 6. توثيق النتيجة

سجّل لكل خطوة `PASS` أو `FAIL` أو `NOT RUN` مع وصف مختصر في `gate_report.json` و`windows-fadda/CONTINUATION.md`. لا تغيّر ملفات النظام أو إعداداته ولا تحذف بيانات عمل على `C:`. إذا احتاج التحقق عملاً مؤثراً، توقف واطلب إذناً واضحاً أولاً.
