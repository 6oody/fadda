# تسليم الاستكمال التقني — Fadda Native Desktop

آخر تحديث 1 ديسمبر 2026. الفرع agent-handoff/2026-11-29. مرجع الحالة: gate_report.json، والخطة NEXT_STEPS.md، وSTARTUP-INVESTIGATION.md، والبرومت AGENT_HANDOFF_PROMPT.md.

## أحدث source وCI

- الكود المرجعي b7eff42، وcommit التوثيق 910540a. GitHub Actions Run 46678897097 SUCCESS: https://github.com/6oody/fadda/actions/runs/46678897097، Artifact 15504212868.
- fmt، Clippy، workspace tests، release build كلها PASS؛ عدد الاختبارات 64. واجهة fadda-ui فيها 8 اختبارات.
- artifact b7eff42: 4,709,888 bytes، SHA-256 A6779623E27ACCB736718BADFF95434FA548D24AAB317B8BD2C38E5CABD3CC02.
- لم يُنزّل Artifact b7eff42 إلى جهاز المستخدم بعد. G:\FaddaTask\fadda.exe هو build bd98ced: 4,697,600 bytes، SHA-256 960F7711AC8DC4C217CBEDBEE23A021DEF2127DA5FAC3DDCB27E8AE2C084809E. نسخة ما قبل الاستبدال محفوظة في bin\backups.

## قرار واجهة المستخدم

المستخدم طلب واجهة سطح مكتب أصلية بلا browser/WebView. واجهة الويب القديمة مرجع لتصميم macOS-style فقط. لا تستخدم React/WebView في default app. default main.rs يشغل run_desktop_gui؛ --serve API اختياري للمطور.

التغييرات: native RTL navbar/cards، ألوان ومسافات قريبة من الويب، بطاقة المساحة القابلة للتحرير، أزرار وفلاتر، بطاقات فاضية، drive strip ورسائل واضحة حين لا ترى البيئة الأقراص، وإصلاح toolbar الذي كان يتمدد عمودياً. توجد آلية FADDA_GUI_CAPTURE_DIR للتقاط framebuffer لأربع تبويبات؛ الالتقاط لا يشغّل أي actions.

## أدلة live

- نسخة bd98ced فتحت على DESKTOP-SHT4V9P وصوّرت Cleaner/AppMove/Undelete/Settings. مراجعة الصور أكدت ظهور العربية وRTL وعدم تمركز أزرار Cleaner في منتصف النافذة.
- النسخة b7eff42 لم تنشر أو تلتقط بعد. أعِد النشر والتصوير قبل اعتماد تغيير رسالة الأقراص والبطاقات الجديدة.
- --selftest على bd98ced PASS، storage تحت G:\FaddaTask\data.
- --drives في ProcessContainer لم يطبع أي قرص؛ هذا قيد رؤية العزل، وليس نتيجة host. تشغيل Admin منفصل سابقاً سجّل C/E/G/H/I.
- --move C:\Windows G: منعته HardGuard؛ لا يعني أن عملية junction حية نجحت.
- --undelete-recover G: إلى وجهة على G: رُفضت، و--undelete-quick G: طلب Admin. لم تنفذ استعادة حقيقية.
- لا يزال Cleaner Delete/Undo، AppMove على junction تجريبي، Undelete Quick/Deep مع SHA غير مختبرة حياً.

## الخطوة التالية

اقرأ AGENT_HANDOFF_PROMPT.md. باختصار: نزّل artifact الأخضر 15504212868، تحقق من SHA ثم انشره مع backup إلى G:\FaddaTask؛ أعد التقاط التبويبات الأربع وراجعها بنفسك؛ ثم نفّذ الاختبارات فقط على fixtures يولدها الوكيل خارج C:، وسجل BLOCKED عند صلاحيات/درايف غير متاحة. لا تطلب من المستخدم معاينة يدوية ولا تتجاوز عزل Desktop.
