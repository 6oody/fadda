//! Test-only offscreen visual proposal. Fabricated records, static controls,
//! no AppState, report generation, input hits, or runtime inspector.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InspectorMockState {
    Normal,
    Loading,
    Empty,
}

#[derive(Clone, Copy)]
struct MockRecord {
    ordinal: usize,
    name: &'static str,
    recorded_path: Option<&'static str>,
    declared_size: &'static str,
    status: &'static str,
}

fn fabricated_records() -> [MockRecord; 50] {
    std::array::from_fn(|index| {
        let (name, recorded_path, declared_size, status) = match index % 6 {
            0 | 1 => (
                "Invoice_2026.pdf",
                Some(r"C:\Docs\Invoice_2026.pdf"),
                "24 KB",
                if index % 6 == 0 {
                    "محتمل"
                } else {
                    "غير مؤكد"
                },
            ),
            2 => (
                "صورة-العائلة.jpg",
                Some(r"C:\صور\صورة-العائلة.jpg"),
                "1.8 MB",
                "محتمل",
            ),
            3 => ("ملاحظات.txt", None, "7.4 KB", "غير مؤكد"),
            4 => (
                "Archive.zip",
                Some(r"C:\نسخ\Archive.zip"),
                "2.5 MB",
                "غير مؤكد",
            ),
            _ => (
                "Project.docx",
                Some(r"C:\Docs\Project.docx"),
                "16 KB",
                "محتمل",
            ),
        };
        MockRecord {
            ordinal: 251 + index * 17,
            name,
            recorded_path,
            declared_size,
            status,
        }
    })
}

// Draw only. Deliberately do not call Builder::button or push a hit for
// these mock controls: this artifact cannot dispatch even local actions.
fn mock_control(b: &mut Builder<'_>, rect: Rect, label: &str, emphasis: bool) {
    let p = b.p;
    let fill = if emphasis { p.accent_soft } else { p.ghost_bg };
    let ink = if emphasis { p.accent_ink } else { p.ink };
    b.fill_rounded(rect, 9.0, fill);
    b.stroke_rounded(rect, 9.0, 1.0, p.border);
    b.text(
        label,
        Rect::new(rect.x + 6.0, rect.y, rect.w - 12.0, rect.h),
        12.5,
        TextWeight::SemiBold,
        ink,
        true,
        TextAlign::Center,
        VAlign::Center,
        false,
    );
}

macro_rules! mock_text {
    ($b:expr, $text:expr, $rect:expr, $size:expr, $weight:expr, $color:expr, $rtl:expr, $align:expr $(,)?) => {
        ($b).text(
            $text,
            $rect,
            $size,
            $weight,
            $color,
            $rtl,
            $align,
            VAlign::Center,
            false,
        )
    };
}

/// Static native-renderer scene only. Fabricated page descriptors, not
/// selected entries or proof of available/recoverable files.
pub(crate) fn build_recovery_inspector_mockup(
    width: f32,
    height: f32,
    theme: ThemeMode,
    mode: InspectorMockState,
) -> Scene {
    let p = Palette::for_theme(theme);
    let mut b = Builder::new(p, None, None);
    let viewport = Rect::new(0.0, 0.0, width, height);
    b.cmds.push(DrawCmd::FillRect {
        rect: viewport,
        color: p.canvas,
    });

    let panel = Rect::new(16.0, 12.0, width - 32.0, height - 24.0);
    b.card(panel);
    let x = panel.x + 14.0;
    let right = panel.right() - 14.0;
    let inner_w = right - x;
    let mock_label = Rect::new(x, 22.0, 158.0, 24.0);
    b.fill_rounded(mock_label, 12.0, p.card_alt);
    mock_text!(
        &mut b,
        "نموذج بصري تجريبي",
        mock_label,
        11.5,
        TextWeight::SemiBold,
        p.muted,
        true,
        TextAlign::Center,
    );
    mock_text!(
        &mut b,
        "استعراض التقرير",
        Rect::new(x + 172.0, 22.0, inner_w - 172.0, 30.0),
        22.0,
        TextWeight::SemiBold,
        p.ink,
        true,
        TextAlign::Right,
    );
    mock_control(
        &mut b,
        Rect::new(x, 54.0, 140.0, 32.0),
        "رجوع للمراجعة",
        false,
    );
    mock_text!(
        &mut b,
        "C:",
        Rect::new(x + 150.0, 57.0, 32.0, 23.0),
        12.5,
        TextWeight::SemiBold,
        p.accent_ink,
        false,
        TextAlign::Center,
    );
    mock_text!(
        &mut b,
        "قراءة فقط من التقرير الحالي",
        Rect::new(x + 190.0, 57.0, inner_w - 190.0, 23.0),
        12.5,
        TextWeight::Regular,
        p.muted,
        true,
        TextAlign::Right,
    );

    let notice = Rect::new(x, 94.0, inner_w, 34.0);
    b.fill_rounded(notice, 8.0, p.accent_soft);
    mock_text!(
        &mut b,
        "تسجيلات من التقرير، مش ملفات فريدة. العرض لا يغيّر التحديد.",
        Rect::new(notice.x + 10.0, notice.y, notice.w - 20.0, notice.h),
        12.0,
        TextWeight::Regular,
        p.ink,
        true,
        TextAlign::Right,
    );

    let footer_y = panel.bottom() - 46.0;
    let body = Rect::new(x, 138.0, inner_w, footer_y - 148.0);
    b.card(body);

    match mode {
        InspectorMockState::Normal => {
            let records = fabricated_records();
            // The page descriptor has exactly 50 fabricated raw records;
            // only whole visible rows are drawn in this static viewport.
            const HEADER_H: f32 = 28.0;
            const ROW_H: f32 = 48.0;
            let left = body.x + 13.0;
            let data_right = body.right() - 9.0;
            let status_w = 110.0;
            let size_w = 82.0;
            let ordinal_w = 88.0;
            let name_w = data_right - left - status_w - size_w - ordinal_w;
            let status_x = left;
            let size_x = status_x + status_w;
            let name_x = size_x + size_w;
            let ordinal_x = name_x + name_w;

            for (label, cx, cw, align) in [
                ("حالة مسجّلة", status_x, status_w, TextAlign::Center),
                ("حجم معلن", size_x, size_w, TextAlign::Center),
                ("الاسم والمسار المسجّل", name_x, name_w, TextAlign::Right),
                ("رقم التسجيل", ordinal_x, ordinal_w, TextAlign::Center),
            ] {
                mock_text!(
                    &mut b,
                    label,
                    Rect::new(cx + 4.0, body.y + 2.0, cw - 8.0, HEADER_H - 4.0),
                    11.5,
                    TextWeight::SemiBold,
                    p.muted,
                    true,
                    align,
                );
            }
            b.hairline(body.x + 10.0, body.right() - 10.0, body.y + HEADER_H);
            let visible = ((body.h - HEADER_H - 4.0) / ROW_H).floor() as usize;
            assert!((1..=records.len()).contains(&visible));
            for (index, record) in records.iter().take(visible).enumerate() {
                let y = body.y + HEADER_H + index as f32 * ROW_H;
                if index > 0 {
                    b.hairline(body.x + 10.0, body.right() - 10.0, y);
                }
                mock_text!(
                    &mut b,
                    record.ordinal.to_string(),
                    Rect::new(ordinal_x + 4.0, y, ordinal_w - 8.0, ROW_H),
                    12.5,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Center,
                );
                mock_text!(
                    &mut b,
                    record.name,
                    Rect::new(name_x + 4.0, y + 3.0, name_w - 8.0, 21.0),
                    13.0,
                    TextWeight::SemiBold,
                    p.ink,
                    false,
                    TextAlign::Left,
                );
                let (path, rtl, align) = if let Some(raw) = record.recorded_path {
                    (recorded_path_summary(raw), false, TextAlign::Left)
                } else {
                    ("المسار غير معروف".into(), true, TextAlign::Right)
                };
                mock_text!(
                    &mut b,
                    path,
                    Rect::new(name_x + 4.0, y + 25.0, name_w - 8.0, 19.0),
                    11.0,
                    TextWeight::Regular,
                    p.muted,
                    rtl,
                    align,
                );
                mock_text!(
                    &mut b,
                    record.declared_size,
                    Rect::new(size_x + 4.0, y, size_w - 8.0, ROW_H),
                    11.5,
                    TextWeight::Regular,
                    p.ink,
                    false,
                    TextAlign::Center,
                );
                let status_rect = Rect::new(status_x + 6.0, y + 12.0, status_w - 12.0, 24.0);
                let (fill, fg) = if record.status == "غير مؤكد" {
                    (p.warning_bg, p.warning_fg)
                } else {
                    (p.card_alt, p.muted)
                };
                b.fill_rounded(status_rect, 12.0, fill);
                mock_text!(
                    &mut b,
                    record.status,
                    status_rect,
                    11.5,
                    TextWeight::SemiBold,
                    fg,
                    true,
                    TextAlign::Center,
                );
            }
            // Decorative mock scrollbar only. No scroll geometry or hit.
            let track = Rect::new(
                body.x + 4.0,
                body.y + HEADER_H + 4.0,
                4.0,
                body.h - HEADER_H - 8.0,
            );
            b.fill_rounded(track, 2.0, p.track);
            let thumb_h = (track.h * visible as f32 / records.len() as f32).max(24.0);
            b.fill_rounded(
                Rect::new(track.x, track.y, track.w, thumb_h.min(track.h)),
                2.0,
                p.scrollbar,
            );

            for (index, label) in ["آخر", "التالي", "السابق", "أول"].into_iter().enumerate()
            {
                mock_control(
                    &mut b,
                    Rect::new(x + index as f32 * 77.0, footer_y, 71.0, 32.0),
                    label,
                    label == "التالي",
                );
            }
            mock_text!(
                &mut b,
                format!("{} تسجيلًا في هذه النافذة", records.len()),
                Rect::new(x + 314.0, footer_y, inner_w - 314.0, 32.0),
                12.5,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Right,
            );
        }
        InspectorMockState::Loading => {
            let center = body.y + body.h / 2.0;
            mock_text!(
                &mut b,
                "جارٍ تجهيز الصفحة من التقرير الموجود",
                Rect::new(body.x + 16.0, center - 36.0, body.w - 32.0, 32.0),
                17.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Center,
            );
            mock_text!(
                &mut b,
                "لسه مفيش صفحة مكتملة للعرض.",
                Rect::new(body.x + 16.0, center + 2.0, body.w - 32.0, 25.0),
                12.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Center,
            );
            mock_control(
                &mut b,
                Rect::new(x, footer_y, 132.0, 32.0),
                "إلغاء التحضير",
                false,
            );
        }
        InspectorMockState::Empty => {
            let center = body.y + body.h / 2.0;
            mock_text!(
                &mut b,
                "مفيش تسجيلات مطابقة في التقرير الحالي",
                Rect::new(body.x + 16.0, center - 36.0, body.w - 32.0, 32.0),
                17.0,
                TextWeight::SemiBold,
                p.ink,
                true,
                TextAlign::Center,
            );
            mock_text!(
                &mut b,
                "ده مش معناه عدم وجود ملفات محذوفة.",
                Rect::new(body.x + 16.0, center + 2.0, body.w - 32.0, 25.0),
                12.5,
                TextWeight::Regular,
                p.muted,
                true,
                TextAlign::Center,
            );
        }
    }

    assert!(b.hits.is_empty() && b.keyboard_targets.is_empty());
    assert!(
        b.smart_evidence_rows.is_empty()
            && b.tree_evidence_rows.is_empty()
            && b.rescue_evidence_rows.is_empty()
            && b.appmove_evidence_rows.is_empty()
            && b.recovery_preview_targets.is_empty()
            && b.recovery_preview_openers.is_empty()
            && b.archive_path_reader_openers.is_empty()
    );
    assert!(b.recovery_preview_card.is_none() && b.archive_path_reader_card.is_none());
    Scene {
        width,
        height,
        content_viewport: viewport,
        advisory_controls: None,
        advisory_status_bottom: None,
        content_height: height,
        max_scroll: 0.0,
        scroll_offset: 0.0,
        scrollbar: None,
        cmds: b.cmds,
        hits: Vec::new(),
        keyboard_targets: Vec::new(),
        smart_evidence_rows: Vec::new(),
        tree_evidence_rows: Vec::new(),
        rescue_evidence_rows: Vec::new(),
        appmove_evidence_rows: Vec::new(),
        duplicate_entry: None,
        retention_focus_rows: Vec::new(),
        appmove_confirmation_card: None,
        recovery_preview_card: None,
        recovery_preview_openers: Vec::new(),
        recovery_preview_targets: Vec::new(),
        archive_path_reader_card: None,
        archive_path_reader_openers: Vec::new(),
        selected_recovery_source: None,
    }
}
