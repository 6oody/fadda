//! Test-only native bridge from the held measured Transfer flow to DirectWrite.
//!
//! Uses the existing D2dResources font cache and format key. It does NOT
//! change the default renderer, native window, app settings, or Text Size
//! provider. All callers here use synthetic text and in-memory WIC bitmaps.

use super::transfer_text_native::*;
use super::*;
use crate::transfer_text_flow::{
    measure_safety_flow, FlowError, MeasureRequest, MeasuredSafetyFlow, SafetyAction, SafetyText,
    TextScale, TransferTextRole, TransferTextStyle,
};

fn draw_run(
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    run: &PreparedRun,
    rect: Rect,
) {
    draw_colored_run(target, brush, run, rect, Color::rgb(20, 25, 35));
}

struct ComOwned;

impl Drop for ComOwned {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn headless() -> (ComOwned, D2dResources, IWICImagingFactory) {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .expect("initialize test COM");
        let com = ComOwned;
        let resources = D2dResources::new().expect("native DirectWrite resources");
        let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .expect("headless WIC");
        (com, resources, wic)
    }
}

fn build_measured<'a>(
    d2d: &mut D2dResources,
    rows: &[SafetyText<'a>],
    action: SafetyAction<'a>,
    percent: f32,
    width: f32,
) -> (MeasuredSafetyFlow<'a>, Vec<PreparedRun>) {
    let mut runs = Vec::new();
    let mut failed = None;
    let flow = measure_safety_flow(
        rows,
        Some(action),
        TextScale::from_percent(percent).unwrap(),
        width,
        |request| match prepare_native_run(d2d, request) {
            Ok(run) => {
                let measurement = run.measurement();
                runs.push(run);
                Some(measurement)
            }
            Err(error) => {
                failed = Some((request.role, error));
                None
            }
        },
    )
    .unwrap_or_else(|error| panic!("native measure {percent}% {width} DIP: {error:?}, {failed:?}"));
    assert_eq!(runs.len(), rows.len() + 1);
    for (run, placed) in runs.iter().zip(&flow.text) {
        assert_eq!(
            (run.role, run.text.as_str(), run.style),
            (placed.role, placed.text, placed.style)
        );
        assert_eq!(run.utf16_count, placed.text.encode_utf16().count());
        assert_eq!((run.outer_w, run.outer_h), (placed.rect.w, placed.rect.h));
        assert!(run.line_count > 0);
    }
    let placed = flow.action.as_ref().unwrap();
    let action_run = runs.last().unwrap();
    assert_eq!(action_run.role, TransferTextRole::ActionLabel);
    assert_eq!(action_run.text, placed.label.text);
    assert_eq!(action_run.style, placed.label.style);
    assert_eq!(
        action_run.utf16_count,
        placed.label.text.encode_utf16().count()
    );
    assert_eq!(
        (action_run.outer_w, action_run.outer_h),
        (placed.label.rect.w, placed.label.rect.h)
    );
    (flow, runs)
}

/// Render the test-only candidate to an in-memory 96 DPI WIC bitmap. No
/// HWND, file, clipboard, OS setting, or production scene is changed.
fn render_candidate(
    d2d: &D2dResources,
    wic: &IWICImagingFactory,
    flow: &MeasuredSafetyFlow<'_>,
    runs: &[PreparedRun],
    height: u32,
    offset: f32,
) -> Vec<u8> {
    let width = flow.card.w as u32;
    let view = flow.view(height as f32, offset).unwrap();
    unsafe {
        let bitmap = wic
            .CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )
            .expect("synthetic WIC bitmap");
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let target = d2d
            .d2d_factory
            .CreateWicBitmapRenderTarget(&bitmap, &props)
            .expect("synthetic WIC render target");
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
            .expect("synthetic brush");
        target.BeginDraw();
        target.FillRectangle(&to_d2d_rect(view.viewport), &brush);
        target.PushAxisAlignedClip(
            &to_d2d_rect(view.viewport),
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
        for (index, placed) in flow.text.iter().enumerate() {
            if view.visible_text(index).is_some() {
                let rect = Rect::new(
                    placed.rect.x,
                    placed.rect.y - view.scroll,
                    placed.rect.w,
                    placed.rect.h,
                );
                draw_run(&target, &brush, &runs[index], rect);
            }
        }
        let action = flow.action.as_ref().unwrap();
        let label = action.label.rect;
        let rect = Rect::new(label.x, label.y - view.scroll, label.w, label.h);
        if view.viewport.intersect(rect).is_some() {
            draw_run(&target, &brush, runs.last().unwrap(), rect);
        }
        target.PopAxisAlignedClip();
        target
            .EndDraw(None, None)
            .expect("draw synthetic candidate");
        let stride = width * 4;
        let mut pixels = vec![0u8; (stride * height) as usize];
        bitmap
            .CopyPixels(core::ptr::null(), stride, &mut pixels)
            .expect("read synthetic pixels");
        pixels
    }
}

// This is a minimal rendered-ink sanity check, not glyph-by-glyph proof.
fn has_dark_ink(pixels: &[u8], width: u32, height: u32, rect: Rect) -> bool {
    let x0 = (rect.x.ceil().max(0.0) as u32).min(width);
    let x1 = (rect.right().floor().max(0.0) as u32).min(width);
    let y0 = (rect.y.ceil().max(0.0) as u32).min(height);
    let y1 = (rect.bottom().floor().max(0.0) as u32).min(height);
    (y0..y1).any(|y| {
        (x0..x1).any(|x| {
            let i = ((y * width + x) * 4) as usize;
            pixels[i + 3] == 255 && pixels[i..i + 3].iter().any(|c| *c < 160)
        })
    })
}

fn verify_readout_and_hits(
    d2d: &D2dResources,
    wic: &IWICImagingFactory,
    flow: &MeasuredSafetyFlow<'_>,
    runs: &[PreparedRun],
    viewport: u32,
    identity: &UiAction,
    enabled: bool,
) {
    let max = flow.view(viewport as f32, 0.0).unwrap().max_scroll;
    let mut covered: Vec<_> = flow.text.iter().map(|row| row.rect.y).collect();
    let mut ink_seen = vec![false; flow.text.len()];
    let mut offset = 0.0;
    loop {
        let view = flow.view(viewport as f32, offset).unwrap();
        let pixels = render_candidate(d2d, wic, flow, runs, viewport, offset);
        assert_eq!(&pixels[..4], &[255, 255, 255, 255]);
        for (i, end) in covered.iter_mut().enumerate() {
            if let Some(visible) = view.visible_text(i) {
                assert!(visible.y + view.scroll <= *end + EPS);
                *end = end.max(visible.bottom() + view.scroll);
                assert_eq!(
                    view.hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                    None
                );
                ink_seen[i] |= has_dark_ink(&pixels, flow.card.w as u32, viewport, visible);
            }
        }
        if let Some((rect, actual)) = view.pointer_target() {
            assert!(enabled);
            assert_eq!(actual, identity);
            assert_eq!(
                view.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                Some(identity)
            );
        }
        if offset == max {
            break;
        }
        offset = (offset + viewport as f32 * 0.5).min(max);
    }
    for (row, end) in flow.text.iter().zip(covered) {
        assert!((row.rect.bottom() - end).abs() <= EPS);
    }
    assert!(ink_seen.into_iter().all(|seen| seen));

    let start = flow.view(viewport as f32, 0.0).unwrap();
    if enabled {
        let reveal = start.scroll_to_action().unwrap();
        let view = flow.view(viewport as f32, reveal).unwrap();
        let (rect, actual) = view.pointer_target().unwrap();
        assert_eq!(actual, identity);
        assert_eq!(
            view.hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
            Some(identity)
        );
        let action = flow.action.as_ref().unwrap();
        let partial = action.rect.y + action.rect.h / 2.0 - viewport as f32;
        if partial >= 0.0 && partial <= max {
            let view = flow.view(viewport as f32, partial).unwrap();
            assert!(view.pointer_target().is_none());
            assert_eq!(
                view.hit_test(action.rect.x + 1.0, viewport as f32 - 1.0),
                None
            );
        }
    } else {
        assert!(start.scroll_to_action().is_none());
        assert!(flow
            .view(viewport as f32, max)
            .unwrap()
            .pointer_target()
            .is_none());
    }
}

fn row(role: TransferTextRole, text: &str) -> SafetyText<'_> {
    SafetyText { role, text }
}

#[test]
fn archive_native_measured_warnings_path_100_150_225_100() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let path = format!(
        r"H:\FaddaData\backups\مَلَفّات مشروع عربي😀\{}",
        "LongSyntheticComponent".repeat(10)
    );
    let rows = [
        row(CardTitle, "اعمل نسخة من ملفاتك"),
        row(Body, "بيجمع الملفات اللي يقدر يقراها من المستندات وسطح المكتب والصور. انقل ملف النسخة بنفسك."),
        row(ArchiveFidelityNote, "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية."),
        row(ArchivePrivacyWarning, "ملف النسخة غير مشفّر. احفظه في مكان خاص."),
        row(ArchivePathLabel, "مكان حفظ النسخة الجاية"),
        row(ArchivePath, &path),
    ];
    let create = UiAction::CreatePersonalBackup("H".into());
    let confirm = UiAction::ConfirmArchiveTarget("H".into());
    for (width, viewport) in [(532.0, 560), (352.0, 460)] {
        for (identity, label) in [
            (&create, "إنشاء نسخة ملفات"),
            (&confirm, "اعتمد قرص الأرشيف"),
        ] {
            let action = SafetyAction {
                label,
                action: identity,
                enabled: true,
            };
            let mut layouts = Vec::new();
            for percent in [100.0, 150.0, 225.0, 100.0] {
                let (flow, runs) = build_measured(&mut native, &rows, action, percent, width);
                assert!(runs[5].line_count > 1, "long unbroken path really wraps");
                assert_eq!(flow.text[5].text, path);
                verify_readout_and_hits(&native, &wic, &flow, &runs, viewport, identity, true);
                println!(
                    "NATIVE_ARCHIVE_REFLOW {width} DIP {percent}% height={} path_lines={}",
                    flow.card.h, runs[5].line_count
                );
                layouts.push(flow);
            }
            assert!(layouts[0].card.h < layouts[1].card.h);
            assert!(layouts[1].card.h < layouts[2].card.h);
            assert_eq!(layouts[0], layouts[3]);
        }
    }
}

#[test]
fn rescue_native_measured_source_and_target_100_150_225_100() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let source = format!(
        r"E:\Users\أحمد\Documents\{}",
        "SyntheticSourceFolder".repeat(8)
    );
    let target = format!(
        r"G:\FaddaRescue\أحمد\مُجَلَّد محلي\{}",
        "SyntheticDestinationFolder".repeat(10)
    );
    let rows = [
        row(RescueDestinationWarning, "الحفظ في مجلد جديد:"),
        row(RescueDestinationRoot, r"G:\FaddaRescue"),
        row(Body, "أحمد / المستندات"),
        row(RescueSourcePath, &source),
        row(RescuePathLabel, "مسار الحفظ المقصود:"),
        row(RescueTargetPath, &target),
    ];
    let copy = UiAction::RescueOfflineProfile(3);
    let action = SafetyAction {
        label: "نسخ إلى G:",
        action: &copy,
        enabled: true,
    };
    for (width, viewport) in [(532.0, 560), (352.0, 460)] {
        let mut layouts = Vec::new();
        for percent in [100.0, 150.0, 225.0, 100.0] {
            let (flow, runs) = build_measured(&mut native, &rows, action, percent, width);
            assert!(runs[3].line_count > 1 && runs[5].line_count > 1);
            assert_eq!(flow.text[3].text, source);
            assert_eq!(flow.text[5].text, target);
            verify_readout_and_hits(&native, &wic, &flow, &runs, viewport, &copy, true);
            println!("NATIVE_RESCUE_REFLOW {width} DIP {percent}% height={} source_lines={} target_lines={}", flow.card.h, runs[3].line_count, runs[5].line_count);
            layouts.push(flow);
        }
        assert!(layouts[0].card.h < layouts[1].card.h);
        assert!(layouts[1].card.h < layouts[2].card.h);
        assert_eq!(layouts[0], layouts[3]);
    }
}

#[test]
fn native_measure_refuses_unavailable_inputs_and_disabled_rescue_hits() {
    use TransferTextRole::*;
    let (_com, mut native, wic) = headless();
    let copy = UiAction::RescueOfflineProfile(3);
    let disabled = SafetyAction {
        label: "نسخ إلى G:",
        action: &copy,
        enabled: false,
    };
    for warning in ["قرص الحفظ G: غير متاح.", "اختار مصدر غير G: للحفظ."]
    {
        let rows = [
            row(RescueDestinationWarning, warning),
            row(RescueDestinationRoot, r"G:\FaddaRescue"),
            row(RescueSourcePath, r"E:\Users\أحمد\Documents\ملفات"),
        ];
        for percent in [100.0, 150.0, 225.0, 100.0] {
            let (flow, runs) = build_measured(&mut native, &rows, disabled, percent, 352.0);
            verify_readout_and_hits(&native, &wic, &flow, &runs, 460, &copy, false);
            assert_eq!(
                measure_safety_flow(
                    &rows,
                    Some(SafetyAction {
                        enabled: true,
                        ..disabled
                    }),
                    TextScale::from_percent(percent).unwrap(),
                    352.0,
                    |_| panic!("missing required safety readout must refuse before measurement")
                ),
                Err(FlowError::MissingRequiredReadout)
            );
        }
    }

    let style = ArchivePath.style(TextScale::from_percent(225.0).unwrap());
    let request = MeasureRequest {
        role: ArchivePath,
        text: r"H:\ملفات",
        style,
        width: 320.0,
    };
    let oversized = "x".repeat(MAX_TEXT_UTF16 + 1);
    for invalid in [
        MeasureRequest {
            width: 10.0,
            ..request
        },
        MeasureRequest {
            width: f32::NAN,
            ..request
        },
        MeasureRequest {
            text: "",
            ..request
        },
        MeasureRequest {
            text: &oversized,
            ..request
        },
        MeasureRequest {
            style: TransferTextStyle {
                full_wrap: false,
                ..style
            },
            ..request
        },
    ] {
        assert!(prepare_native_run(&mut native, invalid).is_err());
    }
    println!("NATIVE_TRANSFER_BLOCKED_INPUTS_AND_DISABLED_ACTIONS_PASS");
}

// Actual AppState -> Scene construction using the existing builder, plus the
// exact prepared layout sidecar for its measured commands. The native HWND
// host still uses the default 100% path; this explicit snapshot is headless.
fn prepared_app_scene(
    d2d: &mut D2dResources,
    state: &AppState,
    w: f32,
    h: f32,
    percent: f32,
    reject_role: Option<TransferTextRole>,
) -> (Scene, Vec<PreparedRun>) {
    let mut runs = Vec::new();
    let scene = crate::layout::build_transfer_scene_with_measurement(
        state,
        w,
        h,
        None,
        None,
        TextScale::from_percent(percent).unwrap(),
        &mut |request| {
            if reject_role == Some(request.role) {
                return None;
            }
            match prepare_native_run(d2d, request) {
                Ok(run) => {
                    let result = run.measurement();
                    runs.push(run);
                    Some(result)
                }
                Err(error) => {
                    println!(
                        "NATIVE_SCENE_MEASURE_REFUSED role={:?} {error}",
                        request.role
                    );
                    None
                }
            }
        },
    );
    (scene, runs)
}

fn render_prepared_app_scene(
    d2d: &mut D2dResources,
    wic: &IWICImagingFactory,
    scene: &Scene,
    runs: &[PreparedRun],
) -> Result<(), String> {
    // Fail before creating/drawing a render target if even one measured
    // command has no exact checked layout. A caller must not publish the
    // scene's hits alongside a failed render.
    let prepared = scene
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::MeasuredTransferText {
                text, rect, style, ..
            } => Some(
                matching_run(runs, text, *rect, *style)
                    .ok_or_else(|| "Missing prepared layout".to_owned()),
            ),
            _ => None,
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut checked = prepared.into_iter();
    let mut draw = |rt: &ID2D1RenderTarget,
                    brush: &ID2D1SolidColorBrush,
                    text: &str,
                    rect: Rect,
                    style: TransferTextStyle,
                    color: Color| {
        let run = checked
            .next()
            .expect("preflight prepared every measured command");
        assert_eq!(run.text, text);
        assert_eq!(run.style, style);
        draw_colored_run(rt, brush, run, rect, color);
    };
    unsafe {
        let bitmap = wic
            .CreateBitmap(
                scene.width as u32,
                scene.height as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )
            .map_err(|e| e.to_string())?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let target = d2d
            .d2d_factory
            .CreateWicBitmapRenderTarget(&bitmap, &props)
            .map_err(|e| e.to_string())?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None)
            .map_err(|e| e.to_string())?;
        target.BeginDraw();
        let rendered = d2d.render_scene_with_measured(&target, &brush, scene, Some(&mut draw));
        target.EndDraw(None, None).map_err(|e| e.to_string())?;
        if !rendered {
            return Err("Prepared scene refused".into());
        }
        assert!(checked.next().is_none());
        // A nonempty opaque pixel establishes an actual bitmap was drawn;
        // exact glyph measurements are validated by the matched prepared runs.
        let stride = scene.width as u32 * 4;
        let mut pixels = vec![0u8; (stride * scene.height as u32) as usize];
        bitmap
            .CopyPixels(core::ptr::null(), stride, &mut pixels)
            .map_err(|e| e.to_string())?;
        assert_eq!(pixels[3], 255);
    }
    Ok(())
}

fn assert_default_scene_exact(d2d: &mut D2dResources, state: &AppState, w: f32, h: f32) {
    let baseline = build_scene(state, w, h, None, None);
    let (snapshot, runs) = prepared_app_scene(d2d, state, w, h, 100.0, None);
    assert!(runs.is_empty());
    assert_eq!(snapshot.cmds, baseline.cmds);
    assert_eq!(snapshot.content_viewport, baseline.content_viewport);
    assert_eq!(
        (
            snapshot.content_height,
            snapshot.max_scroll,
            snapshot.scroll_offset
        ),
        (
            baseline.content_height,
            baseline.max_scroll,
            baseline.scroll_offset
        )
    );
    assert_eq!(
        snapshot
            .hits
            .iter()
            .map(|hit| (&hit.action, hit.rect))
            .collect::<Vec<_>>(),
        baseline
            .hits
            .iter()
            .map(|hit| (&hit.action, hit.rect))
            .collect::<Vec<_>>()
    );
}

fn measured_text_rect(scene: &Scene, expected: &str) -> Option<Rect> {
    scene.cmds.iter().find_map(|cmd| match cmd {
        DrawCmd::MeasuredTransferText { text, rect, .. } if text == expected => Some(*rect),
        _ => None,
    })
}

fn check_real_scene_scroll(
    d2d: &mut D2dResources,
    wic: &IWICImagingFactory,
    state: &mut AppState,
    w: f32,
    h: f32,
    percent: f32,
    expected: &[&str],
    action: &UiAction,
    blocked: &[UiAction],
) -> f32 {
    state.set_current_scroll(0.0);
    let (initial, _) = prepared_app_scene(d2d, state, w, h, percent, None);
    let max = initial.max_scroll;
    let mut covered: Vec<_> = expected
        .iter()
        .map(|text| {
            measured_text_rect(&initial, text)
                .unwrap_or_else(|| panic!("Missing scene readout: {text}"))
                .y
        })
        .collect();
    let mut previous_bottom = f32::MIN;
    for text in expected {
        let rect = measured_text_rect(&initial, text).unwrap();
        assert!(
            rect.y >= previous_bottom,
            "ordered measured safety readouts"
        );
        previous_bottom = rect.bottom();
    }
    let mut offset = 0.0;
    let mut saw_action = false;
    loop {
        state.set_current_scroll(offset);
        let (scene, runs) = prepared_app_scene(d2d, state, w, h, percent, None);
        assert!((scene.max_scroll - max).abs() <= EPS);
        assert!((scene.scroll_offset - offset).abs() <= EPS);
        render_prepared_app_scene(d2d, wic, &scene, &runs).expect("actual Scene rendered");
        for (i, text) in expected.iter().enumerate() {
            let rect = measured_text_rect(&scene, text).unwrap();
            if let Some(visible) = scene.content_viewport.intersect(rect) {
                assert!(visible.y + offset <= covered[i] + EPS);
                covered[i] = covered[i].max(visible.bottom() + offset);
                assert_eq!(
                    scene.hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                    None
                );
            }
        }
        assert!(scene.hits.iter().all(|hit| !blocked.contains(&hit.action)));
        for hit in scene.hits.iter().filter(|hit| &hit.action == action) {
            assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
            assert!(hit.rect.y + offset >= previous_bottom);
            assert_eq!(
                scene.hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                Some(action)
            );
            saw_action = true;
        }
        if offset == max {
            break;
        }
        offset = (offset + h * 0.4).min(max);
    }
    for (text, end) in expected.iter().zip(covered) {
        assert!((measured_text_rect(&initial, text).unwrap().bottom() - end).abs() <= EPS);
    }
    assert!(saw_action, "eligible action can be reached by scroll");
    // Fresh construction clamps a prior enlarged scroll, including after
    // a resize that reduces content. It is not publishing old hit bounds.
    state.set_current_scroll(max + 1000.0);
    let (clamped, _) = prepared_app_scene(d2d, state, w, h, percent, None);
    assert_eq!(clamped.scroll_offset, max);
    initial.content_height
}

#[test]
fn actual_archive_scene_reflows_readouts_and_create_hit_150_225() {
    use crate::state::archive_test_drive;
    use crate::state::TransferSubTab;
    let (_com, mut native, wic) = headless();
    let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
    state.tab = ActiveTab::Transfer;
    state.transfer_subtab = TransferSubTab::BackupRestore;
    state.transfer_loaded = true;
    state.appmove_target_drive = "H".into();
    state.apply_drives(
        vec![archive_test_drive("C"), archive_test_drive("H")],
        false,
    );
    let archive = PathBuf::from(r"H:\FaddaData\backups\fixture.faddabak");
    state.backups.push(fadda_mover::BackupArchiveSummary {
        archive_path: archive.clone(),
        label: "نسخة صناعية".into(),
        created_unix: 1,
        entry_count: 1,
        archive_bytes: 29,
    });
    let restore = UiAction::RestoreBackup(archive, "H".into());
    let expected = [
        "المحتوى الأساسي للملفات العادية بس. من غير تدفقات بيانات NTFS إضافية، أو تواريخ تعديل، أو مجلدات فاضية.",
        "ملف النسخة غير مشفّر. احفظه في مكان خاص.",
        r"H:\FaddaData\backups",
    ];
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
        let confirm = UiAction::ConfirmArchiveTarget("H".into());
        for percent in [150.0, 225.0] {
            check_real_scene_scroll(
                &mut native,
                &wic,
                &mut state,
                w,
                h,
                percent,
                &expected,
                &confirm,
                &[restore.clone(), UiAction::CreatePersonalBackup("H".into())],
            );
        }
    }
    state.confirm_archive_destination("H");
    let create = UiAction::CreatePersonalBackup("H".into());
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
        let small = check_real_scene_scroll(
            &mut native,
            &wic,
            &mut state,
            w,
            h,
            150.0,
            &expected,
            &create,
            &[UiAction::ConfirmArchiveTarget("H".into())],
        );
        let large = check_real_scene_scroll(
            &mut native,
            &wic,
            &mut state,
            w,
            h,
            225.0,
            &expected,
            &create,
            &[UiAction::ConfirmArchiveTarget("H".into())],
        );
        assert!(large > small);
        println!("ACTUAL_ARCHIVE_SCENE_REVIEW_PASS width={w} height150={small} height225={large}");
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
    }
}

#[test]
fn actual_rescue_scene_reflows_source_target_and_preserves_copy_gate() {
    use crate::state::archive_test_drive;
    use crate::state::TransferSubTab;
    let (_com, mut native, wic) = headless();
    let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
    state.tab = ActiveTab::Transfer;
    state.transfer_subtab = TransferSubTab::DataRescue;
    state.rescue_source_drive = "E".into();
    state.apply_drives(
        vec![
            archive_test_drive("E"),
            archive_test_drive("F"),
            archive_test_drive("G"),
        ],
        false,
    );
    let username = format!("أحمد{}", "SyntheticName".repeat(8));
    let folder = format!("ملفات{}", "LongFolder".repeat(15));
    let source = Path::new(r"E:\Users").join(&username).join(&folder);
    let profile = fadda_mover::OfflineProfileEntry {
        id: "synthetic".into(),
        drive_letter: "E".into(),
        username,
        folder_label_ar: "أحمد / المستندات".into(),
        source_path: source.clone(),
        size_bytes: 17,
        file_count: 1,
    };
    let target = fadda_mover::preview_rescue_destination(&profile).unwrap();
    let mut stale = profile.clone();
    stale.drive_letter = "F".into();
    stale.id = "stale".into();
    stale.source_path = PathBuf::from(r"F:\Users\Old\Documents");
    state.offline_profiles = vec![profile, stale];
    assert_eq!(
        state.rescue_copy_target(&state.offline_profiles[0]),
        Some("G")
    );
    assert_eq!(state.rescue_copy_target(&state.offline_profiles[1]), None);
    let source_text = source.to_string_lossy();
    let target_text = target.to_string_lossy();
    let expected = [
        source_text.as_ref(),
        "مسار الحفظ المقصود:",
        target_text.as_ref(),
    ];
    let copy = UiAction::RescueOfflineProfile(0);
    let blocked = [UiAction::RescueOfflineProfile(1)];
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
        let small = check_real_scene_scroll(
            &mut native,
            &wic,
            &mut state,
            w,
            h,
            150.0,
            &expected,
            &copy,
            &blocked,
        );
        let large = check_real_scene_scroll(
            &mut native,
            &wic,
            &mut state,
            w,
            h,
            225.0,
            &expected,
            &copy,
            &blocked,
        );
        assert!(large > small);
        println!("ACTUAL_RESCUE_SCENE_REVIEW_PASS width={w} height150={small} height225={large}");
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
    }
    state.rescue_source_drive = "G".into();
    let (scene, runs) = prepared_app_scene(&mut native, &state, 640.0, 460.0, 225.0, None);
    assert!(scene
        .hits
        .iter()
        .all(|h| !matches!(h.action, UiAction::RescueOfflineProfile(_))));
    render_prepared_app_scene(&mut native, &wic, &scene, &runs).unwrap();
}

#[test]
fn actual_scaled_scene_withholds_hits_if_measure_or_paired_layout_missing() {
    use crate::state::archive_test_drive;
    use crate::state::TransferSubTab;
    let (_com, mut native, wic) = headless();
    let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
    state.tab = ActiveTab::Transfer;
    state.transfer_subtab = TransferSubTab::BackupRestore;
    state.transfer_loaded = true;
    state.appmove_target_drive = "H".into();
    state.apply_drives(
        vec![archive_test_drive("C"), archive_test_drive("H")],
        false,
    );
    state.confirm_archive_destination("H");
    for percent in [150.0, 225.0] {
        let (blocked, runs) = prepared_app_scene(
            &mut native,
            &state,
            640.0,
            460.0,
            percent,
            Some(TransferTextRole::ArchivePrivacyWarning),
        );
        assert!(blocked.hits.iter().all(|h| !matches!(
            h.action,
            UiAction::CreatePersonalBackup(_) | UiAction::ConfirmArchiveTarget(_)
        )));
        assert!(blocked
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. }
            if text == "تعذّر عرض تفاصيل العملية. العملية غير متاحة.")));
        render_prepared_app_scene(&mut native, &wic, &blocked, &runs).unwrap();
        let (scene, complete) =
            prepared_app_scene(&mut native, &state, 640.0, 460.0, percent, None);
        assert!(!complete.is_empty());
        assert!(render_prepared_app_scene(&mut native, &wic, &scene, &[]).is_err());
        unsafe {
            assert!(render_scene_to_bitmap(&mut native, &wic, &scene, 640, 460).is_err());
        }
    }
    println!("ACTUAL_TRANSFER_SCENE_MISSING_EVIDENCE_REFUSED");
}

fn restore_readout_rects(scene: &Scene, source: &str, target: &str) -> Vec<Rect> {
    let texts: Vec<_> = scene
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::MeasuredTransferText { text, rect, .. } => Some((text.as_str(), *rect)),
            _ => None,
        })
        .collect();
    let index = texts
        .iter()
        .position(|(text, _)| *text == source)
        .expect("exact archive source readout");
    assert!(index >= 6 && index + 3 < texts.len());
    assert!(texts[index - 5].0.starts_with("حجم ملف النسخة:"));
    assert!(texts[index - 4].0.ends_with("ملف مُسجّل"));
    assert_eq!(texts[index - 3].0, "لو ملف موجود في الوجهة، مش هيتستبدل.");
    assert_eq!(texts[index - 2].0, "المساحة المطلوبة للاستعادة مش مقاسة");
    assert_eq!(texts[index - 1].0, "ملف النسخة اللي هنستعيد منه:");
    assert_eq!(texts[index + 1].0, "وجهة الاستعادة المعتمدة:");
    assert_eq!(texts[index + 2].0, target);
    assert_eq!(texts[index + 3].0, "استعادة النسخة");
    let rects: Vec<_> = texts[index - 5..=index + 2]
        .iter()
        .map(|(_, rect)| *rect)
        .collect();
    assert!(rects.windows(2).all(|pair| pair[0].bottom() < pair[1].y));
    rects
}

fn check_restore_card_scroll(
    native: &mut D2dResources,
    wic: &IWICImagingFactory,
    state: &mut AppState,
    w: f32,
    h: f32,
    percent: f32,
    source: &str,
    restore: &UiAction,
) -> f32 {
    let target = r"H:\FaddaRestored";
    state.set_current_scroll(0.0);
    let (initial, initial_runs) = prepared_app_scene(native, state, w, h, percent, None);
    let initial_rects = restore_readout_rects(&initial, source, target);
    let source_run = initial_runs
        .iter()
        .find(|run| run.text == source)
        .expect("source shaped");
    assert!(source_run.line_count > 1);
    assert_eq!(source_run.utf16_count, source.encode_utf16().count());
    let last_bottom = initial_rects.last().unwrap().bottom();
    let mut covered: Vec<_> = initial_rects.iter().map(|rect| rect.y).collect();
    let max = initial.max_scroll;
    let mut seen = false;
    let mut offset = 0.0;
    loop {
        state.set_current_scroll(offset);
        let (scene, runs) = prepared_app_scene(native, state, w, h, percent, None);
        assert!((scene.max_scroll - max).abs() <= EPS);
        render_prepared_app_scene(native, wic, &scene, &runs).unwrap();
        let rects = restore_readout_rects(&scene, source, target);
        for (i, rect) in rects.into_iter().enumerate() {
            if let Some(visible) = scene.content_viewport.intersect(rect) {
                assert!(visible.y + offset <= covered[i] + EPS);
                covered[i] = covered[i].max(visible.bottom() + offset);
                assert_eq!(
                    scene.hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                    None
                );
            }
        }
        for hit in scene.hits.iter().filter(|hit| &hit.action == restore) {
            assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
            assert!(hit.rect.y + offset >= last_bottom);
            assert_eq!(
                scene.hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                Some(restore)
            );
            seen = true;
        }
        assert!(scene.keyboard_target(restore).is_none());
        if offset == max {
            break;
        }
        offset = (offset + h * 0.4).min(max);
    }
    assert!(seen, "exact reviewed listed candidate reached by scroll");
    for (rect, end) in initial_rects.iter().zip(covered) {
        assert!((rect.bottom() - end).abs() <= EPS);
    }
    initial.content_height
}

fn assert_no_restore_hits_across_scroll(
    native: &mut D2dResources,
    state: &mut AppState,
    w: f32,
    h: f32,
    percent: f32,
    reject: Option<TransferTextRole>,
) {
    state.set_current_scroll(0.0);
    let (top, _) = prepared_app_scene(native, state, w, h, percent, reject);
    let max = top.max_scroll;
    let mut offset = 0.0;
    loop {
        state.set_current_scroll(offset);
        let (scene, _) = prepared_app_scene(native, state, w, h, percent, reject);
        assert!(scene
            .hits
            .iter()
            .all(|hit| !matches!(hit.action, UiAction::RestoreBackup(_, _))));
        if offset == max {
            break;
        }
        offset = (offset + h * 0.4).min(max);
    }
}

fn synthetic_restore_state() -> (AppState, PathBuf, PathBuf) {
    use crate::state::archive_test_drive;
    use crate::state::TransferSubTab;
    let mut state = AppState::new(r"G:\Fixture".into(), false, false, false);
    state.tab = ActiveTab::Transfer;
    state.transfer_subtab = TransferSubTab::BackupRestore;
    state.transfer_loaded = true;
    state.appmove_target_drive = "H".into();
    state.apply_drives(
        vec![archive_test_drive("C"), archive_test_drive("H")],
        false,
    );
    let first = PathBuf::from(format!(
        r"G:\Fixture\backups\مَلَفّات عربية\{}-A.faddabak",
        "LongSyntheticArchive".repeat(10)
    ));
    let second = PathBuf::from(format!(
        r"G:\Fixture\backups\أرشيف آخر\{}-B.faddabak",
        "LongSyntheticArchive".repeat(10)
    ));
    state.backups = vec![
        fadda_mover::BackupArchiveSummary {
            archive_path: first.clone(),
            label: "نسخة ألف".into(),
            created_unix: 1,
            entry_count: 2,
            archive_bytes: 1234,
        },
        fadda_mover::BackupArchiveSummary {
            archive_path: second.clone(),
            label: "نسخة باء".into(),
            created_unix: 2,
            entry_count: 3,
            archive_bytes: 2345,
        },
    ];
    (state, first, second)
}

#[test]
fn actual_restore_cards_keep_exact_listed_candidate_and_reviewed_target_150_225() {
    let (_com, mut native, wic) = headless();
    let (mut state, first, second) = synthetic_restore_state();
    for percent in [150.0, 225.0] {
        assert_no_restore_hits_across_scroll(&mut native, &mut state, 640.0, 460.0, percent, None);
    }
    state.confirm_archive_destination("H");
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
        let mut heights = Vec::new();
        for percent in [150.0, 225.0] {
            for candidate in [&first, &second] {
                let identity = UiAction::RestoreBackup(candidate.clone(), "H".into());
                let height = check_restore_card_scroll(
                    &mut native,
                    &wic,
                    &mut state,
                    w,
                    h,
                    percent,
                    candidate.to_string_lossy().as_ref(),
                    &identity,
                );
                println!(
                    "ACTUAL_RESTORE_CARD_PASS width={w} scale={percent} content_height={height}"
                );
                if candidate == &first {
                    heights.push(height);
                }
            }
        }
        assert!(heights[1] > heights[0]);
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
    }
    state.transfer_busy = true;
    assert_no_restore_hits_across_scroll(&mut native, &mut state, 640.0, 460.0, 225.0, None);
    state.transfer_busy = false;
    for failed in [
        TransferTextRole::RestoreSourcePath,
        TransferTextRole::RestoreTargetPath,
        TransferTextRole::RestoreNoReplacementWarning,
        TransferTextRole::RestoreListPath,
    ] {
        assert_no_restore_hits_across_scroll(
            &mut native,
            &mut state,
            640.0,
            460.0,
            225.0,
            Some(failed),
        );
        state.set_current_scroll(0.0);
        let (blocked, runs) =
            prepared_app_scene(&mut native, &state, 640.0, 460.0, 225.0, Some(failed));
        render_prepared_app_scene(&mut native, &wic, &blocked, &runs).unwrap();
    }
    println!("ACTUAL_RESTORE_UNREVIEWED_BUSY_AND_MEASURE_FAILURE_PASS");
}

fn verify_receipt_scroll(
    native: &mut D2dResources,
    wic: &IWICImagingFactory,
    state: &mut AppState,
    w: f32,
    h: f32,
    percent: f32,
    expected: &[&str],
) {
    state.set_current_scroll(0.0);
    let (initial, _) = prepared_app_scene(native, state, w, h, percent, None);
    let rects: Vec<_> = expected
        .iter()
        .map(|text| {
            measured_text_rect(&initial, text)
                .unwrap_or_else(|| panic!("missing receipt readout {text}"))
        })
        .collect();
    assert!(rects.windows(2).all(|pair| pair[0].bottom() < pair[1].y));
    let mut covered: Vec<_> = rects.iter().map(|rect| rect.y).collect();
    let max = initial.max_scroll;
    let mut offset = 0.0;
    loop {
        state.set_current_scroll(offset);
        let (scene, runs) = prepared_app_scene(native, state, w, h, percent, None);
        render_prepared_app_scene(native, wic, &scene, &runs).unwrap();
        for (index, text) in expected.iter().enumerate() {
            let rect = measured_text_rect(&scene, text).unwrap();
            if let Some(visible) = scene.content_viewport.intersect(rect) {
                assert!(visible.y + offset <= covered[index] + EPS);
                covered[index] = covered[index].max(visible.bottom() + offset);
                assert_eq!(
                    scene.hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                    None
                );
            }
        }
        if offset == max {
            break;
        }
        offset = (offset + h * 0.4).min(max);
    }
    for (rect, end) in rects.iter().zip(covered) {
        assert!((rect.bottom() - end).abs() <= EPS);
    }
}

#[test]
fn actual_restore_receipts_preserve_actual_destination_unread_caveat_and_stop_prefix() {
    let (_com, mut native, wic) = headless();
    let (mut state, _, _) = synthetic_restore_state();
    state.confirm_archive_destination("H");
    let backups = state.backups.clone();
    let actual = PathBuf::from(format!(
        r"H:\FaddaRestored\مشروع محلي\{}",
        "SyntheticOutput".repeat(12)
    ));
    state.apply_event(WorkerEvent::BackupRestored {
        outcome: fadda_mover::BackupOutcome {
            archive_path: actual.clone(),
            files_processed: 2,
            total_bytes: 17,
            message_ar: "synthetic receipt; not a real write".into(),
        },
        backups: backups.clone(),
    });
    let actual_text = actual.to_string_lossy();
    let expected = [
        "اتحفظ 2 ملف.",
        "بيانات الملفات طابقت بصماتها في الأرشيف قبل الحفظ.",
        "الناتج ما اتقراش تاني.",
        "مجلد الحفظ",
        actual_text.as_ref(),
    ];
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
        for percent in [150.0, 225.0] {
            verify_receipt_scroll(&mut native, &wic, &mut state, w, h, percent, &expected);
        }
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, w, h);
    }
    // A failed receipt measurement must not leave a following restore armed.
    assert_no_restore_hits_across_scroll(
        &mut native,
        &mut state,
        640.0,
        460.0,
        225.0,
        Some(TransferTextRole::RestoreReceiptUnread),
    );
    state.transfer_busy = true;
    let (busy, _) = prepared_app_scene(&mut native, &state, 640.0, 460.0, 225.0, None);
    assert!(measured_text_rect(&busy, actual_text.as_ref()).is_none());

    state.apply_event(WorkerEvent::BackupRestored {
        outcome: fadda_mover::BackupOutcome {
            archive_path: actual.clone(),
            files_processed: 0,
            total_bytes: 0,
            message_ar: "synthetic empty".into(),
        },
        backups: backups.clone(),
    });
    for percent in [150.0, 225.0] {
        state.set_current_scroll(0.0);
        let (empty, runs) = prepared_app_scene(&mut native, &state, 640.0, 460.0, percent, None);
        assert!(measured_text_rect(&empty, "مفيش ملفات مسجّلة للاستعادة.").is_some());
        for previous in expected {
            assert!(measured_text_rect(&empty, previous).is_none());
        }
        render_prepared_app_scene(&mut native, &wic, &empty, &runs).unwrap();
    }
    state.apply_event_with_archive_prefix(
        WorkerEvent::BackupRestoreFailed {
            error: fadda_mover::ArchiveRestoreError::DestinationOccupied(
                "synthetic conflict".into(),
            ),
            backups,
        },
        Some(fadda_mover::ArchiveRestoreWritePrefix {
            files_written: 2,
            logical_bytes: 17,
        }),
    );
    let prefix = [
        "الاستعادة وقفت: ملف موجود ما اتبدّلش.",
        "ملفات اتكتبت قبل التوقف: 2",
        "حجمها المنطقي: 17 B",
        "الناتج ما اتقراش تاني.",
    ];
    verify_receipt_scroll(&mut native, &wic, &mut state, 640.0, 460.0, 225.0, &prefix);
    let (stopped, _) = prepared_app_scene(&mut native, &state, 640.0, 460.0, 225.0, None);
    assert!(measured_text_rect(&stopped, "اتحفظ 2 ملف.").is_none());
    assert!(measured_text_rect(&stopped, actual_text.as_ref()).is_none());
    println!("ACTUAL_RESTORE_RECEIPT_AND_TYPED_STOP_PREFIX_PASS");
}

// Whole Transfer content between its viewport push/pop; the shared RTL rail
// precedes this clip and remains a separate app-wide accessibility scope.
fn transfer_content_commands(scene: &Scene) -> &[DrawCmd] {
    let start = scene
        .cmds
        .iter()
        .position(|cmd| {
            matches!(cmd, DrawCmd::PushClip(rect)
        if *rect == scene.content_viewport)
        })
        .expect("Transfer content viewport");
    let mut depth = 1usize;
    for (i, cmd) in scene.cmds.iter().enumerate().skip(start + 1) {
        match cmd {
            DrawCmd::PushClip(_) => depth += 1,
            DrawCmd::PopClip => {
                depth -= 1;
                if depth == 0 {
                    return &scene.cmds[start + 1..i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced Transfer viewport");
}

fn check_whole_transfer_route(
    native: &mut D2dResources,
    wic: &IWICImagingFactory,
    state: &mut AppState,
    width: f32,
    height: f32,
    percent: f32,
    expected: &[UiAction],
    forbidden_text: &[&str],
    expected_text: &[&str],
) {
    state.set_current_scroll(0.0);
    let (initial, _) = prepared_app_scene(native, state, width, height, percent, None);
    let max = initial.max_scroll;
    let mut offset = 0.0;
    let mut seen = Vec::new();
    let mut text_seen = vec![false; expected_text.len()];
    loop {
        state.set_current_scroll(offset);
        let (scene, runs) = prepared_app_scene(native, state, width, height, percent, None);
        render_prepared_app_scene(native, wic, &scene, &runs).unwrap();
        let content = transfer_content_commands(&scene);
        // A successful full-coverage content route cannot contain ordinary
        // fixed-font text. Failures have an explicit disabled fallback and
        // are tested separately.
        assert!(
            content
                .iter()
                .all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
            "unmeasured content text {:?} {percent}% {width}",
            state.transfer_subtab
        );
        for (i, wanted) in expected_text.iter().enumerate() {
            if content.iter().any(|cmd| {
                matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,..}
                if text.as_str() == *wanted && scene.content_viewport.intersect(*rect).is_some())
            }) {
                text_seen[i] = true;
            }
        }
        for cmd in content {
            if let DrawCmd::MeasuredTransferText {
                text, rect, style, ..
            } = cmd
            {
                assert!(forbidden_text.iter().all(|secret| !text.contains(*secret)));
                if style.align != TextAlign::Center {
                    if let Some(visible) = scene.content_viewport.intersect(*rect) {
                        assert_eq!(
                            scene
                                .hit_test(visible.x + visible.w / 2.0, visible.y + visible.h / 2.0),
                            None
                        );
                    }
                }
            }
        }
        for hit in scene
            .hits
            .iter()
            .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
        {
            assert!(
                expected.contains(&hit.action),
                "unexpected content action {:?}",
                hit.action
            );
            assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
            assert!(
                content.iter().any(
                    |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{rect,style,..}
                if style.align==TextAlign::Center && hit.rect.intersect(*rect)==Some(*rect))
                ),
                "content hit lacks measured action label"
            );
            assert_eq!(
                scene.hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                Some(&hit.action)
            );
            if !seen.contains(&hit.action) {
                seen.push(hit.action.clone());
            }
        }
        for act in expected {
            let permitted = crate::layout::first_screen_read_only_key(state, act);
            assert_eq!(
                scene.keyboard_target(act).is_some(),
                permitted,
                "keyboard eligibility changed for {act:?}"
            );
            if !permitted {
                assert!(scene.keyboard_activation(act, false).is_none());
            }
        }
        if offset == max {
            break;
        }
        offset = (offset + height * 0.4).min(max);
    }
    assert!(
        expected.iter().all(|action| seen.contains(action)),
        "eligible measured content actions must be reachable"
    );
    assert!(
        text_seen.into_iter().all(|value| value),
        "required readout not reachable"
    );
    println!(
        "TRANSFER_CONTENT_MEASURED_PASS {:?} width={} percent={} actions={} scroll_max={}",
        state.transfer_subtab,
        width,
        percent,
        seen.len(),
        max
    );
}

#[test]
fn entire_transfer_content_measured_at_150_225_except_explicit_sensitive_hold() {
    use crate::state::{archive_test_drive, TransferSubTab, LAN_RECEIVE_PAUSED_AR};
    let (_com, mut native, wic) = headless();
    let (mut archive, first, second) = synthetic_restore_state();
    archive.confirm_archive_destination("H");
    archive.global_banner = Some(StatusBanner {
        tone: StatusTone::Info,
        text: "تنبيه اختبار صناعي".into(),
    });
    let mut rescue = AppState::new(r"G:\Fixture".into(), false, false, false);
    rescue.tab = ActiveTab::Transfer;
    rescue.transfer_subtab = TransferSubTab::DataRescue;
    rescue.transfer_loaded = true;
    rescue.apply_drives(
        vec![
            archive_test_drive("E"),
            archive_test_drive("F"),
            archive_test_drive("G"),
        ],
        false,
    );
    rescue.rescue_source_drive = "E".into();
    let source = PathBuf::from(r"E:\Users\أحمد\Documents\ملفات صناعية");
    rescue
        .offline_profiles
        .push(fadda_mover::OfflineProfileEntry {
            id: "synthetic".into(),
            drive_letter: "E".into(),
            username: "أحمد".into(),
            folder_label_ar: "أحمد / المستندات".into(),
            source_path: source,
            size_bytes: 17,
            file_count: 1,
        });
    let actual = PathBuf::from(r"G:\FaddaRescue\أحمد\مجلد النسخة الأخيرة الطويل");
    rescue.apply_event(WorkerEvent::RescueDone(Ok(fadda_mover::RescueOutcome {
        copied_files: 1,
        copied_bytes: 17,
        dest_path: actual.clone(),
        message_ar: "synthetic".into(),
    })));
    let mut lan = AppState::new("synthetic".into(), false, false, false);
    lan.tab = ActiveTab::Transfer;
    lan.transfer_subtab = TransferSubTab::LanTransfer;
    lan.transfer_loaded = true;
    lan.apply_event(WorkerEvent::LanReceiveDone(Err(
        "حالة استقبال صناعية".into()
    )));
    let mut keys = AppState::new("synthetic".into(), false, false, false);
    keys.tab = ActiveTab::Transfer;
    keys.transfer_subtab = TransferSubTab::ProductKeys;
    keys.transfer_loaded = true;
    keys.apply_event(WorkerEvent::ProductKeysLoaded(vec![
        fadda_mover::DiscoveredProductKey {
            id: "synthetic-key".into(),
            product_name: "Synthetic Product".into(),
            source_ar: "مصدر صناعي".into(),
            key_value: "SYNTHETIC_FULL_SECRET_NOT_A_REAL_KEY".into(),
            masked_key: "SYNTHETIC_MASKED_KEY_SENTINEL".into(),
        },
    ]));
    keys.revealed_key_ids.insert("synthetic-key".into());
    let mut archive_actions = vec![
        UiAction::RefreshTransferHub,
        UiAction::CreatePersonalBackup("H".into()),
        UiAction::RestoreBackup(first, "H".into()),
        UiAction::RestoreBackup(second, "H".into()),
    ];
    let mut rescue_actions = vec![
        UiAction::RefreshTransferHub,
        UiAction::ScanOfflineDrive,
        UiAction::RescueOfflineProfile(0),
        UiAction::SelectRescueSourceDrive("E".into()),
        UiAction::SelectRescueSourceDrive("F".into()),
        UiAction::SelectRescueSourceDrive("G".into()),
    ];
    let mut lan_actions = vec![UiAction::RefreshTransferHub];
    let mut key_actions = vec![UiAction::RefreshTransferHub];
    for action in TransferSubTab::ALL
        .into_iter()
        .map(UiAction::SetTransferSubTab)
    {
        archive_actions.push(action.clone());
        rescue_actions.push(action.clone());
        lan_actions.push(action.clone());
        key_actions.push(action);
    }
    let actual_text = actual.to_string_lossy();
    for (w, h) in [(820.0, 560.0), (640.0, 460.0)] {
        for percent in [150.0, 225.0] {
            for (state,actions,forbidden,expected) in [
                (&mut archive,archive_actions.as_slice(),&[][..],&["تنبيه اختبار صناعي","مش لنقل ويندوز أو البرامج أو الإعدادات.","مجلد قائمة النسخ"][..]),
                (&mut rescue,rescue_actions.as_slice(),&[][..],&["اختار قرص موصّل وافحصه","مجلد النسخة الأخيرة:",actual_text.as_ref(),"مسار الحفظ المقصود:"][..]),
                (&mut lan,lan_actions.as_slice(),&[][..],&[LAN_RECEIVE_PAUSED_AR,"حالة استقبال صناعية"][..]),
                (&mut keys,key_actions.as_slice(),&["SYNTHETIC_FULL_SECRET_NOT_A_REAL_KEY","SYNTHETIC_MASKED_KEY_SENTINEL"][..],
                    &["إظهار أو تصدير المفاتيح غير متاح في عرض النص المكبّر حاليًا. قيم المفاتيح مخفية.","Synthetic Product"][..]),
            ] {
                state.set_current_scroll(0.0);
                assert_default_scene_exact(&mut native,state,w,h);
                check_whole_transfer_route(&mut native,&wic,state,w,h,percent,actions,forbidden,expected);
                state.set_current_scroll(0.0);
                assert_default_scene_exact(&mut native,state,w,h);
            }
        }
    }
}

#[test]
fn transfer_scope_failure_withholds_writes_and_scan_without_silent_fallback() {
    use crate::state::{archive_test_drive, TransferSubTab};
    let (_com, mut native, wic) = headless();
    let (mut archive, _, _) = synthetic_restore_state();
    archive.confirm_archive_destination("H");
    archive.global_banner = Some(StatusBanner {
        tone: StatusTone::Warning,
        text: "تنبيه صناعي".into(),
    });
    for role in [
        TransferTextRole::TransferScopeNotice,
        TransferTextRole::TransferStatusNotice,
    ] {
        archive.set_current_scroll(0.0);
        let (top, _) = prepared_app_scene(&mut native, &archive, 640.0, 460.0, 225.0, Some(role));
        let mut offset = 0.0;
        loop {
            archive.set_current_scroll(offset);
            let (scene, runs) =
                prepared_app_scene(&mut native, &archive, 640.0, 460.0, 225.0, Some(role));
            assert!(scene
                .hits
                .iter()
                .all(|hit| !is_transfer_safety_action(&hit.action)));
            render_prepared_app_scene(&mut native, &wic, &scene, &runs).unwrap();
            assert!(transfer_content_commands(&scene)
                .iter()
                .any(|cmd| matches!(cmd,DrawCmd::Text{text,..}
                if text.contains("تعذّر عرض"))));
            if offset == top.max_scroll {
                break;
            }
            offset = (offset + 184.0).min(top.max_scroll);
        }
    }
    let mut rescue = AppState::new("synthetic".into(), false, false, false);
    rescue.tab = ActiveTab::Transfer;
    rescue.transfer_subtab = TransferSubTab::DataRescue;
    rescue.transfer_loaded = true;
    rescue.rescue_source_drive = "E".into();
    rescue.apply_drives(
        vec![archive_test_drive("E"), archive_test_drive("G")],
        false,
    );
    rescue
        .offline_profiles
        .push(fadda_mover::OfflineProfileEntry {
            id: "synthetic".into(),
            drive_letter: "E".into(),
            username: "أحمد".into(),
            folder_label_ar: "ملفات".into(),
            source_path: PathBuf::from(r"E:\Users\أحمد\Documents"),
            size_bytes: 1,
            file_count: 1,
        });
    let (top, _) = prepared_app_scene(
        &mut native,
        &rescue,
        640.0,
        460.0,
        225.0,
        Some(TransferTextRole::RescueScanSource),
    );
    let mut offset = 0.0;
    loop {
        rescue.set_current_scroll(offset);
        let (scene, runs) = prepared_app_scene(
            &mut native,
            &rescue,
            640.0,
            460.0,
            225.0,
            Some(TransferTextRole::RescueScanSource),
        );
        assert!(scene.hits.iter().all(|hit| !matches!(
            hit.action,
            UiAction::ScanOfflineDrive | UiAction::RescueOfflineProfile(_)
        )));
        render_prepared_app_scene(&mut native, &wic, &scene, &runs).unwrap();
        if offset == top.max_scroll {
            break;
        }
        offset = (offset + 184.0).min(top.max_scroll);
    }
    println!("TRANSFER_SCOPE_OR_SCAN_MEASURE_FAILURE_WITHHELD");
}

#[test]
fn empty_rescue_and_key_routes_keep_measured_guidance_without_unearned_actions() {
    use crate::state::TransferSubTab;
    let (_com, mut native, wic) = headless();
    let mut rescue = AppState::new("synthetic".into(), false, false, false);
    rescue.tab = ActiveTab::Transfer;
    rescue.transfer_subtab = TransferSubTab::DataRescue;
    rescue.transfer_loaded = true;
    rescue.rescue_source_drive = "E".into();
    rescue.apply_drives(vec![], false);
    let mut keys = AppState::new("synthetic".into(), false, false, false);
    keys.tab = ActiveTab::Transfer;
    keys.transfer_subtab = TransferSubTab::ProductKeys;
    keys.transfer_loaded = true;
    let mut expected = vec![UiAction::RefreshTransferHub];
    expected.extend(
        TransferSubTab::ALL
            .into_iter()
            .map(UiAction::SetTransferSubTab),
    );
    for percent in [150.0, 225.0] {
        check_whole_transfer_route(
            &mut native,
            &wic,
            &mut rescue,
            640.0,
            460.0,
            percent,
            &expected,
            &[],
            &[
                "اختار قرص مصدر موجود قبل الفحص.",
                "وصّل قرص الجهاز المعطّل عبر SATA أو USB ثم اختر حرفه واضغط «فحص القرص»",
            ],
        );
        check_whole_transfer_route(
            &mut native,
            &wic,
            &mut keys,
            640.0,
            460.0,
            percent,
            &expected,
            &[],
            &["لم يُعثر على مفاتيح مخزّنة في السجل أو BIOS على هذا النظام"],
        );
    }
}

fn rail_commands(scene: &Scene) -> &[DrawCmd] {
    let viewport = scene
        .sidebar
        .as_ref()
        .expect("enlarged measured rail")
        .viewport;
    let start = scene
        .cmds
        .iter()
        .position(|cmd| matches!(cmd, DrawCmd::PushClip(rect) if *rect==viewport))
        .expect("rail clip");
    let end = scene
        .cmds
        .iter()
        .enumerate()
        .skip(start + 1)
        .find_map(|(i, cmd)| matches!(cmd, DrawCmd::PopClip).then_some(i))
        .expect("balanced rail clip");
    &scene.cmds[start + 1..end]
}

fn content_keyboard_order(scene: &Scene) -> Vec<UiAction> {
    let mut result = Vec::new();
    while let Some(target) = scene.next_keyboard_target(result.last(), false) {
        if result.contains(&target.action) {
            break;
        }
        result.push(target.action.clone());
        assert!(result.len() < 200);
    }
    result
}

#[test]
fn shared_sidebar_measured_and_scroll_reachable_for_home_and_all_transfer_routes() {
    use crate::state::{ThemeMode, TransferSubTab};
    let (_com, mut native, wic) = headless();
    let routes = [
        (ActiveTab::Home, TransferSubTab::BackupRestore),
        (ActiveTab::Transfer, TransferSubTab::BackupRestore),
        (ActiveTab::Transfer, TransferSubTab::DataRescue),
        (ActiveTab::Transfer, TransferSubTab::LanTransfer),
        (ActiveTab::Transfer, TransferSubTab::ProductKeys),
    ];
    for (tab, route) in routes {
        let mut state = AppState::new("synthetic".into(), false, false, false);
        state.tab = tab;
        state.transfer_subtab = route;
        state.transfer_loaded = true;
        for (width, height, theme, elevated) in [
            (820.0, 560.0, ThemeMode::Light, false),
            (640.0, 460.0, ThemeMode::Dark, true),
        ] {
            state.theme = theme;
            state.is_elevated = elevated;
            state.set_current_scroll(0.0);
            let baseline = build_scene(&state, width, height, None, None);
            assert_default_scene_exact(&mut native, &state, width, height);
            let mut expected = ActiveTab::ALL
                .into_iter()
                .map(UiAction::SwitchTab)
                .collect::<Vec<_>>();
            if tab == ActiveTab::Transfer && !elevated {
                expected.push(UiAction::ElevateAdmin);
            }
            expected.push(UiAction::ToggleTheme);
            let theme_label = if theme.is_dark() {
                "الوضع الفاتح"
            } else {
                "الوضع الداكن"
            };
            let admin_label = if tab == ActiveTab::Home {
                "اختار المهمة الأول"
            } else if elevated {
                "وضع المسؤول مفعّل"
            } else {
                "تشغيل كمسؤول"
            };
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                let mut offset = 0.0f32;
                let mut seen = Vec::<(UiAction, f32)>::new();
                let mut seen_status = false;
                let mut seen_version = false;
                let mut seen_brand = false;
                let mut seen_active = false;
                let maximum;
                loop {
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        offset,
                        None,
                    );
                    let scene = &frame.scene;
                    let rail = scene.sidebar.as_ref().expect("separate measured rail");
                    assert_eq!(rail.viewport.x, scene.content_viewport.right());
                    assert_eq!(rail.viewport.right(), scene.width);
                    assert_eq!(rail.scroll_offset, offset);
                    assert_eq!(scene.scroll_offset, 0.0);
                    assert_eq!(
                        content_keyboard_order(scene),
                        content_keyboard_order(&baseline),
                        "existing content focus order must not be changed by rail"
                    );
                    render_prepared_app_scene(&mut native, &wic, scene, &frame.runs).unwrap();
                    let commands = rail_commands(scene);
                    assert!(
                        commands
                            .iter()
                            .all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "ordinary unmeasured rail text"
                    );
                    for cmd in commands {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("exact checked rail text");
                            assert!(
                                run.utf16_count == text.encode_utf16().count()
                                    && run.line_count > 0
                                    && style.full_wrap
                            );
                            let version = text.starts_with('v');
                            assert_eq!(style.rtl, !version);
                            assert_eq!(
                                rect.x >= rail.viewport.x && rect.right() <= rail.viewport.right(),
                                true
                            );
                            if rail.viewport.intersect(*rect) == Some(*rect) {
                                seen_status |= text == admin_label;
                                seen_version |= version;
                                seen_brand |= text == "فضّي";
                                seen_active |= text == "التبويب الحالي";
                            }
                        }
                    }
                    let hits = scene
                        .hits
                        .iter()
                        .filter(|hit| rail.viewport.intersect(hit.rect).is_some())
                        .collect::<Vec<_>>();
                    for (i, hit) in hits.iter().enumerate() {
                        assert!(expected.contains(&hit.action));
                        assert_eq!(rail.viewport.intersect(hit.rect), Some(hit.rect));
                        assert!(hits
                            .iter()
                            .skip(i + 1)
                            .all(|other| other.rect.intersect(hit.rect).is_none()));
                        let label = match hit.action {
                            UiAction::SwitchTab(tab) => tab.label_ar(),
                            UiAction::ElevateAdmin => "تشغيل كمسؤول",
                            UiAction::ToggleTheme => theme_label,
                            _ => unreachable!(),
                        };
                        let label_rect = commands
                            .iter()
                            .find_map(|cmd| match cmd {
                                DrawCmd::MeasuredTransferText {
                                    text, rect, style, ..
                                } if text == label
                                    && style.rtl
                                    && style.align == TextAlign::Right
                                    && hit.rect.intersect(*rect) == Some(*rect) =>
                                {
                                    Some(*rect)
                                }
                                _ => None,
                            })
                            .expect("whole checked RTL label must pair exactly with the rail hit");
                        assert!(commands.iter().any(|cmd|matches!(cmd,DrawCmd::Icon{rect,..}
                            if hit.rect.intersect(*rect)==Some(*rect) && rect.x>=label_rect.right())));
                        assert_eq!(
                            scene.hit_test(
                                hit.rect.x + hit.rect.w / 2.0,
                                hit.rect.y + hit.rect.h / 2.0
                            ),
                            Some(&hit.action)
                        );
                        assert!(
                            scene.keyboard_target(&hit.action).is_none()
                                && scene.keyboard_activation(&hit.action, false).is_none()
                        );
                        if !seen.iter().any(|(existing, _)| *existing == hit.action) {
                            seen.push((hit.action.clone(), hit.rect.y + offset));
                        }
                    }
                    if offset == rail.max_scroll {
                        maximum = rail.max_scroll;
                        break;
                    }
                    offset = (offset + height * 0.35).min(rail.max_scroll);
                }
                seen.sort_by(|(_, a), (_, b)| a.total_cmp(b));
                assert_eq!(
                    seen.into_iter().map(|(act, _)| act).collect::<Vec<_>>(),
                    expected,
                    "RTL rail route order and all permitted actions reachable"
                );
                assert!(seen_status && seen_version && seen_brand && seen_active);
                let clamped = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    maximum + 10_000.0,
                    None,
                );
                assert!(
                    (clamped.scene.sidebar.as_ref().unwrap().scroll_offset - maximum).abs() < 0.1
                );
                assert_eq!(clamped.scene.scroll_offset, 0.0);
                println!("MEASURED_SHARED_RAIL_PASS {tab:?}/{route:?} {width} {percent}% actions={} rail_max={maximum}",expected.len());
            }
        }
    }
}

#[test]
fn measured_sidebar_scope_failure_and_stale_snapshot_withhold_only_existing_rail_actions() {
    use crate::state::TransferSubTab;
    let (_com, mut native, wic) = headless();
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Transfer;
    state.transfer_subtab = TransferSubTab::LanTransfer;
    state.transfer_loaded = true;
    let scale = TextScale::from_percent(225.0).unwrap();
    for (rejected, forbidden) in [
        (Some(TransferTextRole::SidebarNav), None),
        (
            Some(TransferTextRole::SidebarActiveMarker),
            Some(UiAction::SwitchTab(ActiveTab::Transfer)),
        ),
        (
            Some(TransferTextRole::SidebarUtility),
            Some(UiAction::ToggleTheme),
        ),
        (None, None),
    ] {
        let stale = rejected.is_none();
        let mut offset = 0.0;
        let mut fallback_seen = false;
        loop {
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                offset,
                rejected,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let rail = frame.scene.sidebar.as_ref().unwrap();
            let commands = rail_commands(&frame.scene);
            fallback_seen |= commands.iter().any(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } => {
                    text.contains("غير متاح") && rail.viewport.intersect(*rect).is_some()
                }
                DrawCmd::MeasuredTransferText { text, rect, .. } => {
                    stale
                        && text.contains("التحكم في الشريط غير متاح")
                        && rail.viewport.intersect(*rect).is_some()
                }
                _ => false,
            });
            for hit in frame
                .scene
                .hits
                .iter()
                .filter(|hit| rail.viewport.intersect(hit.rect).is_some())
            {
                assert!(!stale, "stale rail must expose no pointer targets");
                assert_ne!(Some(&hit.action), forbidden.as_ref());
                if rejected == Some(TransferTextRole::SidebarNav) {
                    assert!(
                        !matches!(hit.action,UiAction::SwitchTab(tab) if tab!=ActiveTab::Transfer)
                    );
                }
                if rejected == Some(TransferTextRole::SidebarUtility) {
                    assert_ne!(hit.action, UiAction::ElevateAdmin);
                }
            }
            assert!(frame
                .scene
                .hits
                .iter()
                .all(|hit| hit.action != UiAction::StartLanReceive));
            if offset == rail.max_scroll {
                break;
            }
            offset = (offset + 150.0).min(rail.max_scroll);
        }
        assert!(
            fallback_seen,
            "failed or stale rail explains withheld authority"
        );
    }
    println!("MEASURED_SHARED_RAIL_FAILURE_AND_STALE_HOLD_PASS");
}

fn home_fixture_goals(expanded: bool) -> Vec<(UiAction, &'static str, &'static str)> {
    use crate::state::HomeGoal::*;
    let mut goals = vec![
        (
            UiAction::OpenHomeGoal(Clean),
            "فضّي مساحة",
            "ترشيحات للقرص اللي تختاره.",
        ),
        (
            UiAction::OpenHomeGoal(InspectDrives),
            "استعرض الأقراص",
            "حصر الأسماء عبر أقراص NTFS الثابتة.",
        ),
        (
            UiAction::OpenHomeGoal(RecoverDeleted),
            "دوّر على ملفات اتحذفت",
            "فحص للمحذوف في ويندوز حتى لو برّه فضّي.",
        ),
        (
            UiAction::OpenHomeGoal(ArchiveFiles),
            "اعمل نسخة أو استعد منها",
            "أرشيف محلي لملفاتك، مش للبرامج.",
        ),
        (
            UiAction::OpenHomeGoal(MoveApps),
            "انقل برنامج لقرص تاني",
            "برامج ينفع تتنقل جوّه نفس الجهاز.",
        ),
        (
            UiAction::ToggleHomeTasks,
            "مهام تانية",
            "الملفات المتكررة، حالة الأقراص، والإعدادات.",
        ),
    ];
    if expanded {
        goals.extend([
            (
                UiAction::OpenHomeGoal(BrowseIndexedFiles),
                "افتح شجرة الملفات",
                "شوف أحجام الملفات المفهرسة.",
            ),
            (
                UiAction::OpenHomeGoal(VerifyDuplicates),
                "تحقّق من الملفات المتكررة",
                "قارن ملفات تختارها بنفسك.",
            ),
            (
                UiAction::OpenHomeGoal(MoveFolders),
                "انقل مجلد شخصي",
                "زي مجلد التنزيلات أو المستندات.",
            ),
            (
                UiAction::OpenHomeGoal(InspectDiskHealth),
                "راجع صحة الأقراص",
                "افتح معلومات حالة الأقراص.",
            ),
            (
                UiAction::OpenHomeGoal(ProtectFiles),
                "افتح أدوات الحماية",
                "خيارات خزنة الملفات وصورة القرص.",
            ),
            (
                UiAction::OpenHomeGoal(CopyFromOfflineDisk),
                "انسخ ملفات من قرص موصّل",
                "راجع ملفات الجهاز التاني.",
            ),
            (
                UiAction::OpenHomeGoal(ProductKeys),
                "افتح صفحة مفاتيح المنتجات",
                "راجع أسماء المنتجات. إظهار أو تصدير المفاتيح غير متاح في عرض النص المكبّر.",
            ),
            (
                UiAction::OpenHomeGoal(Settings),
                "افتح الإعدادات",
                "اضبط المظهر وخيارات فضّي.",
            ),
        ]);
    }
    goals
}

#[test]
fn measured_home_primary_and_optional_rows_are_navigation_only_and_fully_reachable() {
    use crate::state::ThemeMode;
    let (_com, mut native, wic) = headless();
    for (width, height, theme) in [
        (820.0, 560.0, ThemeMode::Light),
        (640.0, 460.0, ThemeMode::Dark),
    ] {
        for expanded in [false, true] {
            let mut state = AppState::new("synthetic".into(), false, false, false);
            state.tab = ActiveTab::Home;
            state.home_more = expanded;
            state.theme = theme;
            state.global_banner = Some(StatusBanner {
                tone: StatusTone::Info,
                text: "رسالة حالة صناعية لم تُنفّذ أي مهمة.".into(),
            });
            let goals = home_fixture_goals(expanded);
            assert_default_scene_exact(&mut native, &state, width, height);
            let order = goals.iter().map(|g| g.0.clone()).collect::<Vec<_>>();
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                state.set_current_scroll(0.0);
                let initial = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    0.0,
                    None,
                );
                let max = initial.scene.max_scroll;
                let rail_max = initial.scene.sidebar.as_ref().unwrap().max_scroll;
                let rail_offset = rail_max.min(73.0);
                let mut offset = 0.0;
                let mut seen = Vec::<(UiAction, f32)>::new();
                let mut seen_page = [false; 5];
                let page_text = [
                    "اختار مهمة",
                    "افتح صفحة المهمة من غير ما تبدأها.",
                    "المساحة والتنظيف",
                    "استعادة ونقل الملفات",
                    "رسالة حالة صناعية لم تُنفّذ أي مهمة.",
                ];
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_offset,
                        None,
                    );
                    let scene = &frame.scene;
                    render_prepared_app_scene(&mut native, &wic, scene, &frame.runs).unwrap();
                    let cmds = transfer_content_commands(scene);
                    assert!(cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })));
                    assert_eq!(
                        scene.content_viewport.right(),
                        scene.sidebar.as_ref().unwrap().viewport.x
                    );
                    assert_eq!(scene.sidebar.as_ref().unwrap().scroll_offset, rail_offset);
                    assert_eq!(scene.scroll_offset, offset);
                    assert_eq!(content_keyboard_order(scene), order);
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("exact complete Home text");
                            assert!(
                                run.utf16_count == text.encode_utf16().count()
                                    && style.rtl
                                    && style.full_wrap
                                    && run.line_count > 0
                            );
                            if scene.content_viewport.intersect(*rect) == Some(*rect) {
                                for (i, wanted) in page_text.iter().enumerate() {
                                    if text == wanted {
                                        seen_page[i] = true;
                                    }
                                }
                            }
                        }
                    }
                    let hits = scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                        .collect::<Vec<_>>();
                    for (i, hit) in hits.iter().enumerate() {
                        assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
                        assert!(hits
                            .iter()
                            .skip(i + 1)
                            .all(|other| other.rect.intersect(hit.rect).is_none()));
                        let (_, title, detail) = goals
                            .iter()
                            .find(|(a, _, _)| *a == hit.action)
                            .expect("only intended Home navigation controls");
                        let rect_for = |want: &str| {
                            cmds.iter()
                                .find_map(|cmd| match cmd {
                                    DrawCmd::MeasuredTransferText {
                                        text, rect, style, ..
                                    } if text == want
                                        && style.rtl
                                        && hit.rect.intersect(*rect) == Some(*rect) =>
                                    {
                                        Some(*rect)
                                    }
                                    _ => None,
                                })
                                .expect("full corresponding checked row readout")
                        };
                        let title_rect = rect_for(title);
                        let detail_rect = rect_for(detail);
                        assert!(title_rect.bottom() <= detail_rect.y);
                        if hit.action == UiAction::ToggleHomeTasks {
                            let _ = rect_for(if expanded {
                                "المهام الإضافية مفتوحة"
                            } else {
                                "المهام الإضافية مخفية"
                            });
                        } else {
                            assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::Icon{rect,..}
                                if hit.rect.intersect(*rect)==Some(*rect)&&rect.x>=title_rect.right())));
                            assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::Icon{kind:IconKind::ChevronLeft,rect,..}
                                if hit.rect.intersect(*rect)==Some(*rect)&&rect.right()<=title_rect.x)));
                        }
                        assert_eq!(
                            scene.hit_test(
                                hit.rect.x + hit.rect.w / 2.0,
                                hit.rect.y + hit.rect.h / 2.0
                            ),
                            Some(&hit.action)
                        );
                        assert_eq!(scene.keyboard_target(&hit.action).unwrap().rect, hit.rect);
                        assert_eq!(
                            scene.keyboard_activation(&hit.action, false),
                            Some(hit.action.clone())
                        );
                        assert_eq!(scene.keyboard_activation(&hit.action, true), None);
                        if !seen.iter().any(|(act, _)| *act == hit.action) {
                            seen.push((hit.action.clone(), hit.rect.y + offset));
                        }
                    }
                    if offset == max {
                        break;
                    }
                    offset = (offset + height * 0.35).min(max);
                }
                seen.sort_by(|(_, a), (_, b)| a.total_cmp(b));
                assert_eq!(seen.into_iter().map(|(a, _)| a).collect::<Vec<_>>(), order);
                assert!(seen_page.into_iter().all(|v| v));
                // A separate reveal uses each complete keyboard row's measured rect.
                for action in &order {
                    state.set_current_scroll(0.0);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_offset,
                        None,
                    );
                    let scroll = frame.scene.reveal_keyboard_target(action).unwrap();
                    state.set_current_scroll(scroll);
                    let revealed = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_offset,
                        None,
                    );
                    assert_eq!(
                        revealed.scene.keyboard_activation(action, false),
                        Some(action.clone())
                    );
                    assert!(revealed.scene.hits.iter().any(|h| h.action == *action));
                    assert_eq!(
                        revealed.scene.sidebar.as_ref().unwrap().scroll_offset,
                        rail_offset
                    );
                    assert!(revealed
                        .scene
                        .keyboard_focus_overlay(action, theme)
                        .is_some());
                }
                println!("MEASURED_HOME_CONTENT_PASS width={width} percent={percent} expanded={expanded} navigation_targets={} content_max={max}",order.len());
            }
        }
    }
}

#[test]
fn measured_home_stale_or_uncertain_readouts_withhold_implicated_rows_and_hidden_goals() {
    use crate::state::HomeGoal;
    let (_com, mut native, wic) = headless();
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Home;
    state.home_more = true;
    state.global_banner = Some(StatusBanner {
        tone: StatusTone::Warning,
        text: "رسالة حالة صناعية كاملة.".into(),
    });
    let scale = TextScale::from_percent(225.0).unwrap();
    for rejected in [
        Some(TransferTextRole::HomePageTitle),
        Some(TransferTextRole::HomeScopeNotice),
        Some(TransferTextRole::HomeStatusNotice),
        Some(TransferTextRole::HomeGroupHeading),
        Some(TransferTextRole::HomeTaskTitle),
        Some(TransferTextRole::HomeTaskDetail),
        Some(TransferTextRole::HomeDisclosureTitle),
        Some(TransferTextRole::HomeDisclosureDetail),
        Some(TransferTextRole::HomeDisclosureState),
        None,
    ] {
        let stale = rejected.is_none();
        let mut offset = 0.0;
        let mut reason_seen = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                rejected,
            );
            let scene = &frame.scene;
            render_prepared_app_scene(&mut native, &wic, scene, &frame.runs).unwrap();
            let cmds = transfer_content_commands(scene);
            reason_seen |= cmds.iter().any(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } => {
                    text.contains("الاختيار غير متاح")
                        && scene.content_viewport.intersect(*rect).is_some()
                }
                DrawCmd::MeasuredTransferText { text, rect, .. } => {
                    stale
                        && text.contains("اختيارات المهمة متوقفة")
                        && scene.content_viewport.intersect(*rect).is_some()
                }
                _ => false,
            });
            let order = content_keyboard_order(scene);
            let allowed = match rejected {
                Some(TransferTextRole::HomeGroupHeading) => home_fixture_goals(true)
                    .into_iter()
                    .skip(5)
                    .map(|g| g.0)
                    .collect::<Vec<_>>(),
                Some(TransferTextRole::HomeTaskTitle | TransferTextRole::HomeTaskDetail) => {
                    vec![UiAction::ToggleHomeTasks]
                }
                Some(
                    TransferTextRole::HomeDisclosureTitle
                    | TransferTextRole::HomeDisclosureDetail
                    | TransferTextRole::HomeDisclosureState,
                ) => home_fixture_goals(false)
                    .into_iter()
                    .take(5)
                    .map(|g| g.0)
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            };
            assert_eq!(
                order, allowed,
                "uncertain scoped readouts must retire pointer AND keyboard: {rejected:?}"
            );
            for hit in scene
                .hits
                .iter()
                .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
            {
                assert!(allowed.contains(&hit.action));
            }
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 150.0).min(scene.max_scroll);
        }
        assert!(reason_seen);
    }
    state.home_more = false;
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(frame.scene.scroll_offset <= frame.scene.max_scroll);
    for goal in [
        HomeGoal::BrowseIndexedFiles,
        HomeGoal::ProductKeys,
        HomeGoal::Settings,
    ] {
        let act = UiAction::OpenHomeGoal(goal);
        assert!(
            frame.scene.keyboard_target(&act).is_none()
                && frame.scene.keyboard_activation(&act, false).is_none()
        );
        assert!(frame.scene.hits.iter().all(|h| h.action != act));
    }
    println!("MEASURED_HOME_UNCERTAIN_STALE_AND_COLLAPSED_HOLD_PASS");
}

fn synthetic_multi_status_overview(terminal: bool) -> AppState {
    use crate::batch_scan::ScanEpoch;
    use crate::fast_overview::{
        OverviewEnd, OverviewEvent, OverviewUpdate as Update, UnavailableReason, VolumeResult,
    };
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Overview;
    state.fast_overview.begin().unwrap();
    let epoch = ScanEpoch(1);
    for update in [
        Update::DiscoveredWithUnclassified {
            fixed_letters: vec![b'C', b'D', b'E', b'F', b'G'],
            unclassified_letters: 1,
        },
        Update::Started(b'C'),
        Update::Named(b'C', "قرص نظام صناعي طويل".into()),
        Update::VolumeDone(
            b'C',
            VolumeResult::Complete {
                identity_name_rows: 1234,
                elapsed_ms: 18,
            },
        ),
        Update::Started(b'D'),
        Update::Named(b'D', "قرص بديل لنفس الوحدة".into()),
        Update::VolumeDone(b'D', VolumeResult::AlreadyReported),
        Update::Started(b'E'),
        Update::Named(b'E', "قرص مشروع صناعي".into()),
        Update::VolumeDone(
            b'E',
            VolumeResult::Unavailable {
                reason: UnavailableReason::Permission,
                elapsed_ms: 46,
            },
        ),
        Update::Started(b'F'),
        Update::Named(b'F', "قرص بدون نهاية مؤكدة".into()),
    ] {
        assert!(state.fast_overview.apply(OverviewEvent { epoch, update }));
    }
    if terminal {
        state.fast_overview.cancel();
        assert!(state.fast_overview.apply(OverviewEvent {
            epoch,
            update: Update::End(OverviewEnd::Cancelled)
        }));
    }
    state
}

fn overview_advisory_report() -> crate::profile_advisory::AdvisoryReport {
    use crate::profile_advisory::{AdvisoryReport, ObservationRule, ProfileObservation};
    AdvisoryReport {
        elapsed_ms: 11,
        omitted: 3,
        items: vec![
            ProfileObservation {
                relative: r"appdata\local\temp\مجلّد صناعي".into(),
                rule: ObservationRule::UserTemp,
                files: 2,
                logical_bytes: 36_864,
            },
            ProfileObservation {
                relative: r"appdata\local\mozilla\firefox\profiles\fixture.default\cache2".into(),
                rule: ObservationRule::FirefoxCache,
                files: 1,
                logical_bytes: 4096,
            },
        ],
    }
}

#[test]
fn measured_overview_census_and_profile_logical_results_keep_read_only_scope_and_scroll() {
    use crate::profile_advisory::AdvisoryCompletion;
    use crate::state::ThemeMode;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let mut ready = AppState::new("synthetic".into(), false, false, false);
    ready.tab = ActiveTab::Overview;
    let busy = synthetic_multi_status_overview(false);
    let terminal = synthetic_multi_status_overview(true);
    let mut selected = terminal.clone();
    assert!(selected
        .profile_advisory
        .select(PathBuf::from(r"X:\Users\حساب صناعي")));
    let mut report = selected.clone();
    let job = report.profile_advisory.begin().unwrap();
    assert!(report.profile_advisory.finish(AdvisoryCompletion {
        epoch: job.epoch,
        result: Ok(overview_advisory_report())
    }));
    let mut revising = selected.clone();
    revising.profile_advisory.begin().unwrap();
    let mut stopping = selected.clone();
    stopping.profile_advisory.begin().unwrap();
    stopping.profile_advisory.cancel();
    let mut failed = selected.clone();
    let failed_job = failed.profile_advisory.begin().unwrap();
    assert!(failed.profile_advisory.finish(AdvisoryCompletion {
        epoch: failed_job.epoch,
        result: Err(crate::profile_advisory::AdvisoryError::Unsupported)
    }));
    let cases = [
        (
            "ready",
            ready,
            vec![RunFastOverview, PickAdvisoryProfile],
            vec!["اختار حساب للمراجعة"],
        ),
        (
            "census_busy",
            busy,
            vec![CancelFastOverview, PickAdvisoryProfile],
            vec![
                "أقراص تأكد فحصها: 1",
                "قيد الفحص: 1",
                "في الانتظار: 1",
                "حروف مكررة: 1",
                "حروف لم يتحدد نوعها: 1",
                "1234 سجل اسم وهوية",
                "نفس وحدة تخزين قرص اكتمل عرضه بالفعل",
                "Windows لم يسمح بالقراءة بالحساب الحالي",
                "جارٍ التحقق من سجلات القرص",
                "في الانتظار",
            ],
        ),
        (
            "census_terminal",
            terminal,
            vec![RunFastOverview, PickAdvisoryProfile],
            vec![
                "توقف الفحص. تُعرض النتائج المؤكدة فقط.",
                "توقف قبل اكتمال الفحص",
                "لم يُفحص",
                "1234 سجل اسم وهوية",
            ],
        ),
        (
            "selected",
            selected,
            vec![RunFastOverview, PickAdvisoryProfile, RunProfileAdvisory],
            vec![r"X:\Users\حساب صناعي", "ابدأ مراجعة الحساب"],
        ),
        (
            "profile_busy",
            revising,
            vec![CancelProfileAdvisory],
            vec![
                r"X:\Users\حساب صناعي",
                "جارٍ رصد خصائص الملفات في المجلّد المختار فقط",
            ],
        ),
        (
            "profile_stopping",
            stopping,
            vec![],
            vec!["جارٍ إيقاف مراجعة الحساب"],
        ),
        (
            "profile_failed",
            failed,
            vec![RunFastOverview, PickAdvisoryProfile, RunProfileAdvisory],
            vec![
                "مراجعة الحساب لم تكتمل",
                "ملاحظات الحساب غير متاحة في الوضع ده",
            ],
        ),
        (
            "report",
            report,
            vec![RunFastOverview, PickAdvisoryProfile, RunProfileAdvisory],
            vec![
                "2 ملاحظة للعرض فقط",
                "3 موضع غير مُقيّم",
                "الأحجام منطقية مرصودة",
                "المساحة المخصّصة على القرص غير مقاسة",
                r"appdata\local\temp\مجلّد صناعي",
                "36.0 KB",
                "4.0 KB",
                "2 ملف • حجم منطقي مرصود:",
            ],
        ),
    ];
    for (name, mut state, actions, mut wanted) in cases {
        wanted.extend([
            "نظرة على الأقراص",
            "مساران منفصلان • للقراءة فقط",
            "الأحجام والمساحة الفعلية وترشيحات الحذف غير متاحة",
            "من غير قراءة المحتوى أو الحذف",
        ]);
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            let baseline = build_scene(&state, width, height, None, None);
            assert_eq!(content_keyboard_order(&baseline), actions);
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                state.set_current_scroll(0.0);
                let initial = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    0.0,
                    None,
                );
                let max = initial.scene.max_scroll;
                let rail_scroll = initial.scene.sidebar.as_ref().unwrap().max_scroll.min(51.0);
                let mut offset = 0.0;
                let mut seen = Vec::<UiAction>::new();
                let mut readouts = vec![false; wanted.len()];
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_scroll,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    let cmds = transfer_content_commands(scene);
                    assert!(
                        cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "unmeasured Overview {name} {width} {percent}"
                    );
                    assert_eq!(scene.scroll_offset, offset);
                    assert_eq!(scene.sidebar.as_ref().unwrap().scroll_offset, rail_scroll);
                    assert_eq!(content_keyboard_order(scene), actions);
                    assert!(scene.hits.iter().all(|h| !matches!(
                        h.action,
                        ElevateAdmin
                            | RunAnalyze
                            | ConfirmClean
                            | QuarantineSelectedSmart
                            | QuarantineTreePath(_)
                    )));
                    assert!(rail_commands(scene).iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="للقراءة فقط • بدون طلب صلاحيات")));
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("exact complete Overview layout");
                            assert_eq!(run.utf16_count, text.encode_utf16().count());
                            assert!(style.full_wrap && run.line_count > 0);
                            let ltr = matches!(
                                run.role,
                                TransferTextRole::OverviewPath
                                    | TransferTextRole::OverviewLetter
                                    | TransferTextRole::OverviewLogicalValue
                            );
                            assert_eq!(style.rtl, !ltr);
                            if scene.content_viewport.intersect(*rect) == Some(*rect) {
                                for (i, want) in wanted.iter().enumerate() {
                                    if text.contains(*want) {
                                        readouts[i] = true;
                                    }
                                }
                                if run.role != TransferTextRole::OverviewAction {
                                    assert_eq!(
                                        scene
                                            .hit_test(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                                        None,
                                        "readout must not be actionable"
                                    );
                                }
                            }
                        }
                    }
                    for hit in scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                    {
                        assert!(actions.contains(&hit.action));
                        assert_eq!(scene.content_viewport.intersect(hit.rect), Some(hit.rect));
                        assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{rect,style,..}
                            if style.align==TextAlign::Center && style.rtl && hit.rect.intersect(*rect)==Some(*rect))));
                        assert_eq!(
                            scene.keyboard_activation(&hit.action, false),
                            Some(hit.action.clone())
                        );
                        assert_eq!(scene.keyboard_activation(&hit.action, true), None);
                        assert_eq!(
                            scene.hit_test(
                                hit.rect.x + hit.rect.w / 2.0,
                                hit.rect.y + hit.rect.h / 2.0
                            ),
                            Some(&hit.action)
                        );
                        if !seen.contains(&hit.action) {
                            seen.push(hit.action.clone());
                        }
                    }
                    if offset == max {
                        break;
                    }
                    offset = (offset + height * 0.27).min(max);
                }
                assert_eq!(seen, actions);
                assert!(
                    readouts.iter().all(|x| *x),
                    "unreachable {name} {width} {percent} {:?}",
                    wanted
                        .iter()
                        .zip(&readouts)
                        .filter(|(_, seen)| !**seen)
                        .map(|(text, _)| text)
                        .collect::<Vec<_>>()
                );
                // Measured controls and status have an actual shared scroll
                // seam. If a first-row band is taller than the viewport,
                // reveal the status summary and keep all rows scrollable.
                if name == "selected" || name == "report" || name == "profile_busy" {
                    state.set_current_scroll(0.0);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_scroll,
                        None,
                    );
                    let scroll = frame.scene.reveal_advisory_controls().unwrap();
                    state.set_current_scroll(scroll);
                    let chosen = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail_scroll,
                        None,
                    );
                    for act in [
                        PickAdvisoryProfile,
                        RunProfileAdvisory,
                        CancelProfileAdvisory,
                    ] {
                        if actions.contains(&act) {
                            assert_eq!(chosen.scene.keyboard_activation(&act, false), Some(act));
                        }
                    }
                    if name != "selected" {
                        let status_scroll = chosen.scene.reveal_advisory_status().unwrap();
                        state.set_current_scroll(status_scroll);
                        let shown = NativeTransferFrame::build_with_sidebar_scroll(
                            &mut native,
                            &state,
                            width,
                            height,
                            None,
                            None,
                            Some(scale),
                            false,
                            rail_scroll,
                            None,
                        );
                        let needle = if name == "report" {
                            "المساحة المخصّصة على القرص غير مقاسة"
                        } else {
                            "جارٍ رصد خصائص الملفات"
                        };
                        assert!(transfer_content_commands(&shown.scene).iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,..}if text.contains(needle)&&shown.scene.content_viewport.intersect(*rect)==Some(*rect))));
                        assert!(shown.scene.follows_advisory_status());
                    }
                }
                println!("MEASURED_OVERVIEW_PASS {name} width={width} percent={percent} actions={} scroll_max={max}",actions.len());
            }
        }
    }
}

#[test]
fn measured_overview_uncertain_scope_and_stale_never_expose_unreviewed_actions() {
    use crate::profile_advisory::AdvisoryCompletion;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let mut state = synthetic_multi_status_overview(true);
    assert!(state
        .profile_advisory
        .select(PathBuf::from(r"X:\Users\صناعي")));
    let job = state.profile_advisory.begin().unwrap();
    assert!(state.profile_advisory.finish(AdvisoryCompletion {
        epoch: job.epoch,
        result: Ok(overview_advisory_report())
    }));
    let scale = TextScale::from_percent(225.0).unwrap();
    for (rejected, allowed) in [
        (Some(TransferTextRole::OverviewScope), vec![]),
        (Some(TransferTextRole::OverviewAction), vec![]),
        (
            Some(TransferTextRole::OverviewStatus),
            vec![PickAdvisoryProfile, RunProfileAdvisory],
        ),
        (
            Some(TransferTextRole::OverviewAdvisoryScope),
            vec![RunFastOverview],
        ),
        (Some(TransferTextRole::OverviewPath), vec![RunFastOverview]),
        (
            Some(TransferTextRole::OverviewLogicalValue),
            vec![RunFastOverview, PickAdvisoryProfile, RunProfileAdvisory],
        ),
        (
            Some(TransferTextRole::OverviewVolumeStatus),
            vec![RunFastOverview, PickAdvisoryProfile, RunProfileAdvisory],
        ),
        (None, vec![]),
    ] {
        let stale = rejected.is_none();
        let mut offset = 0.0;
        let mut reason = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                rejected,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            assert_eq!(content_keyboard_order(scene), allowed, "scope {rejected:?}");
            for hit in scene
                .hits
                .iter()
                .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
            {
                assert!(allowed.contains(&hit.action));
            }
            reason |= transfer_content_commands(scene)
                .iter()
                .any(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } => {
                        text.contains("غير متاح")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    DrawCmd::MeasuredTransferText { text, rect, .. } => {
                        stale
                            && text.contains("بدء الفحص والمراجعة غير متاح")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    _ => false,
                });
            if stale {
                assert!(scene.hits.is_empty());
            }
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 120.0).min(scene.max_scroll);
        }
        assert!(reason);
    }
    // Scope replacement shrinks an old report and clamps measured geometry
    // in the very next scene, with the new reviewed path only.
    state.set_current_scroll(99999.0);
    assert!(state
        .profile_advisory
        .select(PathBuf::from(r"Y:\Users\حساب آخر")));
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert_eq!(frame.scene.scroll_offset, frame.scene.max_scroll);
    assert!(transfer_content_commands(&frame.scene).iter().any(
        |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text==r"Y:\Users\حساب آخر")
    ));
    assert!(transfer_content_commands(&frame.scene).iter().all(|cmd|!matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains(r"X:\Users\صناعي"))));
    println!("MEASURED_OVERVIEW_STALE_SCOPE_AND_REPLACEMENT_PASS");
}

fn cleaner_contains_exact(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

fn synthetic_cleaner_safe_state(count: usize) -> AppState {
    use crate::state::{archive_test_drive, CleanerSubTab};
    use fadda_core::{AnalyzedItem, VerdictTier};
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Cleaner;
    state.cleaner_subtab = CleanerSubTab::Safe;
    let mut known = archive_test_drive("C");
    known.label = "قرص نظام صناعي".into();
    known.total_bytes = 1_048_576;
    known.free_bytes = 524_288;
    known.used_bytes = 111_111_111;
    let mut unknown = archive_test_drive("D");
    unknown.label = "قرص صناعي بسعة غير مؤكدة".into();
    unknown.total_bytes = 0;
    unknown.free_bytes = 9_876_543;
    unknown.used_bytes = 22_222_222;
    state.apply_drives(vec![known, unknown], true);
    assert_eq!(state.cleaner_drive, "C");
    if count > 0 {
        state.analyzed_items = (0..count)
            .map(|i| AnalyzedItem {
                path: PathBuf::from(format!(r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-{i}")),
                size_bytes: 1024 + i as u64,
                file_count: 1,
                tier: if i == 2 {
                    VerdictTier::Review
                } else {
                    VerdictTier::Safe
                },
                rule_id: Some("synthetic_rule".into()),
                owner_app: Some("Synthetic App".into()),
                reason_ar: "ملفات كاش مرشحة للمراجعة في هذا المثال الصناعي".into(),
                reason_en: "synthetic".into(),
                ai: None,
                netref: Default::default(),
                selected: true,
            })
            .collect();
        state.summary = Some(crate::UiSummary::from_items(
            &state.analyzed_items,
            19,
            false,
            Some("استخدم الفحص مسارًا بديلًا في المثال الصناعي.".into()),
            Some("synthetic".into()),
            Some("الفحص جزئي في هذا المثال؛ بعض المسارات لم تُفحص.".into()),
        ));
        state.completed_clean_scan = Some(11);
        state.can_undo = true;
    }
    state
}

fn cleaner_common_fixture_actions() -> Vec<UiAction> {
    use crate::state::CleanerSubTab;
    vec![
        UiAction::SetCleanerSubTab(CleanerSubTab::Safe),
        UiAction::SetCleanerSubTab(CleanerSubTab::Smart),
        UiAction::SetCleanerSubTab(CleanerSubTab::Tree),
        UiAction::SetCleanerSubTab(CleanerSubTab::Duplicates),
    ]
}

#[test]
fn measured_cleaner_safe_rows_drive_scope_and_preview_hold_are_truthful_and_reachable() {
    use crate::state::{format_bytes_human, ThemeMode};
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let ready = synthetic_cleaner_safe_state(0);
    let mut partial = synthetic_cleaner_safe_state(3);
    partial.toggle_safe_item(0);
    partial.expanded_item_idx = Some(0);
    let mut preview = partial.clone();
    preview.toggle_safe_item(1);
    preview.begin_safe_preview();
    assert_eq!(
        preview.pending_clean.as_ref().unwrap().paths,
        [
            preview.analyzed_items[0].path.clone(),
            preview.analyzed_items[1].path.clone()
        ]
    );
    let mut busy = partial.clone();
    busy.cleaner_busy = true;
    let mut not_completed = partial.clone();
    not_completed.completed_clean_scan = None;
    not_completed.selected_safe_paths.clear();
    let mut missing = ready.clone();
    missing.cleaner_drive = "Z".into();
    let cases = [
        (
            "ready",
            ready,
            vec![
                RefreshDrives,
                SelectCleanerDrive("C".into()),
                SelectCleanerDrive("D".into()),
                RunAnalyze,
            ],
            vec!["لسه مفيش نتيجة فحص معروضة", "مافيش قائمة عناصر"],
        ),
        (
            "partial",
            partial,
            vec![
                RefreshDrives,
                SelectCleanerDrive("C".into()),
                SelectCleanerDrive("D".into()),
                RunAnalyze,
                RequestConfirmClean,
                ToggleExpandItem(0),
                ToggleSafeItem(0),
                ToggleExpandItem(1),
                ToggleSafeItem(1),
                ToggleExpandItem(2),
            ],
            vec![
                "الفحص جزئي في هذا المثال",
                "الحجم المنطقي المبلّغ عنه",
                "مش مساحة مضمونة للاسترجاع",
                "العنصر مختار للمراجعة",
                "غير متاح للاختيار في قائمة العناصر الآمنة",
                r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-0",
                "استرجاع آخر تنظيف غير متاح في عرض النص المكبّر",
            ],
        ),
        (
            "preview",
            preview,
            vec![CancelConfirmClean],
            vec![
                "معاينة 2 عنصر من C للحجر فقط",
                "تأكيد الحجر غير متاح في عرض النص المكبّر",
                "يشمل محتويات المجلد. مش مساحة مضمونة.",
                r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-0",
                r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-1",
            ],
        ),
        (
            "busy",
            busy,
            vec![RefreshDrives],
            vec!["عملية في الخلفية للقرص C", "مراجعة العناصر متوقفة مؤقتًا"],
        ),
        (
            "not_completed",
            not_completed,
            vec![
                RefreshDrives,
                SelectCleanerDrive("C".into()),
                SelectCleanerDrive("D".into()),
                RunAnalyze,
                ToggleExpandItem(0),
                ToggleExpandItem(1),
                ToggleExpandItem(2),
            ],
            vec!["النتيجة للعرض فقط"],
        ),
        (
            "missing_drive",
            missing,
            vec![
                RefreshDrives,
                SelectCleanerDrive("C".into()),
                SelectCleanerDrive("D".into()),
            ],
            vec!["القرص المختار مش مؤكّد"],
        ),
    ];
    for (name, mut state, mut allowed, mut wanted) in cases {
        if name != "preview" {
            allowed.extend(cleaner_common_fixture_actions());
        }
        wanted.extend([
            "تنظيف القرص",
            "مفيش حذف تلقائي",
            "الاستخدام غير مقاس",
            "السعة غير متاحة",
        ]);
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            let baseline = build_scene(&state, width, height, None, None);
            let expected_keyboard = content_keyboard_order(&baseline)
                .into_iter()
                .filter(|action| allowed.contains(action))
                .collect::<Vec<_>>();
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                state.set_current_scroll(0.0);
                let initial = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    0.0,
                    None,
                );
                let max = initial.scene.max_scroll;
                let rail = initial.scene.sidebar.as_ref().unwrap().max_scroll.min(63.0);
                let mut offset = 0.0;
                let mut seen = Vec::<UiAction>::new();
                let mut readouts = vec![false; wanted.len()];
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        rail,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    let cmds = transfer_content_commands(scene);
                    assert!(
                        cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "unmeasured Cleaner {name} {width} {percent}"
                    );
                    assert_eq!(scene.sidebar.as_ref().unwrap().scroll_offset, rail);
                    assert_eq!(scene.scroll_offset, offset);
                    assert_eq!(content_keyboard_order(scene), expected_keyboard);
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("exact complete Cleaner text");
                            assert!(
                                run.utf16_count == text.encode_utf16().count()
                                    && run.line_count > 0
                                    && style.full_wrap
                            );
                            let ltr = matches!(
                                run.role,
                                TransferTextRole::CleanerDriveLetter
                                    | TransferTextRole::CleanerDriveLabel
                                    | TransferTextRole::CleanerDriveType
                                    | TransferTextRole::CleanerLogicalValue
                                    | TransferTextRole::CleanerCapacityValue
                                    | TransferTextRole::CleanerPath
                            );
                            assert_eq!(style.rtl, !ltr);
                            assert_ne!(
                                text,
                                &format_bytes_human(9_876_543),
                                "unavailable capacity cannot show stale free bytes"
                            );
                            assert_ne!(
                                text,
                                &format_bytes_human(111_111_111),
                                "used bytes must not be fabricated or displayed"
                            );
                            if cleaner_contains_exact(scene.content_viewport, *rect) {
                                for (i, want) in wanted.iter().enumerate() {
                                    if text.contains(*want) {
                                        readouts[i] = true;
                                    }
                                }
                            }
                        }
                    }
                    for hit in scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                    {
                        assert!(
                            allowed.contains(&hit.action),
                            "unexpected {name} {:?}",
                            hit.action
                        );
                        assert!(
                            cleaner_contains_exact(scene.content_viewport, hit.rect),
                            "clipped hit {name} {width} {percent} {:?}",
                            hit.rect
                        );
                        assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{rect,..}if cleaner_contains_exact(hit.rect,*rect))));
                        if let SelectCleanerDrive(letter) = &hit.action {
                            let exact = format!("{letter}:");
                            let identity = cmds
                                .iter()
                                .find_map(|cmd| match cmd {
                                    DrawCmd::MeasuredTransferText {
                                        text, rect, style, ..
                                    } if text == &exact
                                        && !style.rtl
                                        && style.align == TextAlign::Center =>
                                    {
                                        Some(*rect)
                                    }
                                    _ => None,
                                })
                                .expect("separately measured exact LTR drive letter");
                            let caption = format!("اختيار القرص {letter}:");
                            let button = cmds
                                .iter()
                                .find_map(|cmd| match cmd {
                                    DrawCmd::MeasuredTransferText {
                                        text, rect, style, ..
                                    } if text == &caption
                                        && style.rtl
                                        && style.align == TextAlign::Center =>
                                    {
                                        Some(*rect)
                                    }
                                    _ => None,
                                })
                                .expect("separate measured exact drive selection caption");
                            assert!(
                                cleaner_contains_exact(hit.rect, button),
                                "exact drive button outside hit {name} {width} {percent}"
                            );
                            assert!(
                                hit.rect.intersect(identity).is_none(),
                                "drive readout cannot itself issue click"
                            );
                            if cleaner_contains_exact(scene.content_viewport, identity) {
                                assert_eq!(
                                    scene.hit_test(
                                        identity.x + identity.w / 2.0,
                                        identity.y + identity.h / 2.0
                                    ),
                                    None
                                );
                            }
                        }
                        assert_eq!(
                            scene.hit_test(
                                hit.rect.x + hit.rect.w / 2.0,
                                hit.rect.y + hit.rect.h / 2.0
                            ),
                            Some(&hit.action)
                        );
                        if seen.iter().all(|a| *a != hit.action) {
                            seen.push(hit.action.clone());
                        }
                    }
                    assert!(!scene.hits.iter().any(|hit| matches!(
                        hit.action,
                        ConfirmClean
                            | RunUndo
                            | QuarantineSelectedSmart
                            | QuarantineTreePath(_)
                            | PickDuplicateFiles
                            | VerifyDuplicateFiles
                    )));
                    for action in &content_keyboard_order(scene) {
                        assert!(allowed.contains(action));
                        assert!(scene.keyboard_activation(action, true).is_none());
                    }
                    if name == "preview" {
                        assert_eq!(content_keyboard_order(scene), [CancelConfirmClean]);
                    }
                    if offset == max {
                        break;
                    }
                    offset = (offset + height * 0.27).min(max);
                }
                assert!(
                    allowed.iter().all(|act| seen.contains(act)) && seen.len() == allowed.len(),
                    "missing {name} {width} {percent} {:?}",
                    allowed
                        .iter()
                        .filter(|act| !seen.contains(act))
                        .collect::<Vec<_>>()
                );
                assert!(
                    readouts.iter().all(|v| *v),
                    "unreachable {name} {width} {percent} {:?}",
                    wanted
                        .iter()
                        .zip(&readouts)
                        .filter(|(_, seen)| !**seen)
                        .map(|(text, _)| text)
                        .collect::<Vec<_>>()
                );
                println!("MEASURED_CLEANER_SAFE_PASS {name} width={width} percent={percent} actions={} scroll_max={max}",allowed.len());
            }
        }
    }
}

#[test]
fn measured_cleaner_safe_pagination_and_uncertain_readouts_never_publish_destructive_hits() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_cleaner_safe_state(42);
    state.toggle_safe_item(0);
    state.safe_page = 1;
    state.toggle_safe_item(41);
    let selected = state.selected_safe_paths.clone();
    // Page 2 reuses original indices; off-page selected identities remain
    // known in the count, never become current row targets.
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(frame.scene.keyboard_target(&ToggleSafeItem(41)).is_some());
    assert!(frame.scene.keyboard_target(&ToggleSafeItem(0)).is_none());
    assert!(frame.scene.keyboard_target(&SafePagePrevious).is_some());
    assert!(frame.scene.keyboard_target(&SafePageNext).is_none());
    state.begin_safe_preview();
    assert_eq!(
        state.pending_clean.as_ref().unwrap().paths,
        [
            state.analyzed_items[0].path.clone(),
            state.analyzed_items[41].path.clone()
        ]
    );
    assert_eq!(state.selected_safe_paths, selected);
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(frame.scene.keyboard_target(&ConfirmClean).is_none());
    assert_eq!(content_keyboard_order(&frame.scene), [CancelConfirmClean]);
    assert!(transfer_content_commands(&frame.scene).iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text==r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-41")));
    assert!(transfer_content_commands(&frame.scene).iter().all(|cmd|!matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text==r"C:\Users\حساب صناعي\AppData\Local\Cache\عنصر-40")));
    state.cancel_safe_preview();
    state.analyzed_items.truncate(3);
    let wanted = state.analyzed_items[0].path.clone();
    state.selected_safe_paths.retain(|path| path == &wanted);
    state.expanded_item_idx = Some(0);
    for rejected in [
        Some(TransferTextRole::CleanerScope),
        Some(TransferTextRole::CleanerDriveLabel),
        Some(TransferTextRole::CleanerAction),
        Some(TransferTextRole::CleanerItemReason),
        Some(TransferTextRole::CleanerPath),
        None,
    ] {
        let stale = rejected.is_none();
        let mut offset = 0.0;
        let mut reason = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                rejected,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            let cmds = transfer_content_commands(scene);
            reason |= cmds.iter().any(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. } => {
                    text.contains("غير متاح") && scene.content_viewport.intersect(*rect).is_some()
                }
                DrawCmd::MeasuredTransferText { text, rect, .. } => {
                    stale
                        && text.contains("إجراءات الفحص والاختيار غير متاحة")
                        && scene.content_viewport.intersect(*rect).is_some()
                }
                _ => false,
            });
            assert!(scene.hits.iter().all(|hit| !matches!(
                hit.action,
                ConfirmClean | RunUndo | QuarantineSelectedSmart | QuarantineTreePath(_)
            )));
            if stale || rejected == Some(TransferTextRole::CleanerScope) {
                assert!(scene
                    .hits
                    .iter()
                    .all(|h| scene.content_viewport.intersect(h.rect).is_none()));
                assert!(content_keyboard_order(scene).is_empty());
            }
            if rejected == Some(TransferTextRole::CleanerDriveLabel) {
                assert!(
                    scene.keyboard_target(&RunAnalyze).is_none()
                        && scene.keyboard_target(&RequestConfirmClean).is_none()
                );
                assert!(scene
                    .keyboard_target(&SelectCleanerDrive("C".into()))
                    .is_none());
            }
            if rejected == Some(TransferTextRole::CleanerItemReason)
                || rejected == Some(TransferTextRole::CleanerPath)
            {
                assert!(scene.keyboard_target(&ToggleSafeItem(0)).is_none());
                if rejected == Some(TransferTextRole::CleanerPath) {
                    assert!(scene.keyboard_target(&ToggleSafeItem(1)).is_some());
                }
            }
            if rejected == Some(TransferTextRole::CleanerAction) {
                assert!(
                    scene.keyboard_target(&RunAnalyze).is_none()
                        && scene.keyboard_target(&ToggleSafeItem(0)).is_none()
                );
            }
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 130.0).min(scene.max_scroll);
        }
        assert!(reason);
    }
    println!("MEASURED_CLEANER_SAFE_PAGES_STALE_AND_UNCERTAIN_HOLD_PASS");
}

pub(super) fn synthetic_smart_review_state() -> AppState {
    use crate::state::CleanerSubTab;
    use fadda_core::{
        DriveInventoryReport, DuplicateGroup, DuplicateScanCoverage, SmartFileCategory as C,
        SmartFinding,
    };
    let mut state = synthetic_cleaner_safe_state(3);
    state.cleaner_subtab = CleanerSubTab::Smart;
    let categories = [
        ("installer", C::OldInstaller),
        ("archive", C::ArchiveOrBackup),
        ("large", C::LargeForgotten),
        ("duplicate", C::DuplicateCopy),
        ("leftover", C::DeadLeftover),
        ("log", C::LogOrDump),
        ("system", C::SystemReview),
        ("cache", C::TempOrCache),
        ("observation", C::ObservationOnly),
    ];
    state.inventory = Some(DriveInventoryReport {
        drive_letter: "C".into(),
        smart_findings: categories
            .into_iter()
            .enumerate()
            .map(|(i, (id, category))| SmartFinding {
                id: id.into(),
                path: PathBuf::from(format!(r"C:\Users\ليلى\مريم\{id}")),
                name: format!("synthetic-{id}"),
                size_bytes: 1024 * (i as u64 + 1),
                file_count: 1,
                age_days: 1,
                category,
                reason_ar: format!("سبب مراجعة صناعي {id}"),
                is_dir: false,
                selected: true, // Never the person's actual selection.
            })
            .collect(),
        duplicate_groups: vec![DuplicateGroup {
            sha256_hex: "synthetic".into(),
            file_size: 1024,
            wasted_bytes: 2048,
            paths: vec![
                PathBuf::from(r"C:\Synthetic\duplicate1"),
                PathBuf::from(r"C:\Synthetic\duplicate2"),
            ],
        }],
        duplicate_coverage: Some(DuplicateScanCoverage {
            large_candidates_skipped: 2,
            unverified_candidates: 3,
            limit_reached: true,
        }),
        ..Default::default()
    });
    state
        .selected_smart_ids
        .extend(["installer".into(), "duplicate".into(), "observation".into()]);
    state
}

pub(super) fn synthetic_tree_review_state() -> AppState {
    use crate::state::CleanerSubTab;
    use fadda_core::{DriveInventoryReport, TreeNodeSummary};
    let mut state = synthetic_cleaner_safe_state(3);
    state.cleaner_subtab = CleanerSubTab::Tree;
    let mib = 1u64 << 20;
    let tib = 1u64 << 40;
    state.inventory = Some(DriveInventoryReport {
        drive_letter: "C".into(),
        total_files: 123,
        total_dirs: 7,
        total_bytes: tib,
        elapsed_ms: 11,
        ..Default::default()
    });
    state.tree_stack = vec![(10, "ليلى".into()), (11, "مريم".into())];
    // Arithmetic edge fixtures are independent displayed shares, not a
    // claim that this synthetic set sums to a real volume's total.
    state.tree_nodes = [
        ("tiny", mib, Some(0.0), true),
        ("near-full", tib - mib, Some(100.0), true),
        ("unknown", 5, None, false),
        ("zero", 0, Some(0.0), false),
        ("full", tib, Some(100.0), false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, bytes, pct, is_dir))| TreeNodeSummary {
        frn: 20 + i as u64,
        parent_frn: 11,
        name: name.into(),
        full_path: PathBuf::from(format!(r"C:\ليلى\مريم\{name}")),
        size_bytes: bytes,
        pct_of_drive: pct,
        file_count: 1,
        is_dir,
        mtime_secs: 0,
    })
    .collect();
    state.tree_tracked_count = Some(128);
    state
}

#[test]
fn measured_smart_review_categories_reasons_paths_and_local_selection_only() {
    use crate::state::ThemeMode;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let mut state = synthetic_smart_review_state();
    let findings = state.inventory.as_ref().unwrap().smart_findings.clone();
    let eligible = findings
        .iter()
        .filter(|f| f.offers_manual_quarantine())
        .map(|f| ToggleSmartFinding(f.id.clone()))
        .collect::<Vec<_>>();
    assert_eq!(eligible.len(), 7);
    let expected = cleaner_common_fixture_actions()
        .into_iter()
        .chain(eligible.iter().cloned())
        .chain([ToggleSmartSelectAll])
        .collect::<Vec<_>>();
    for (width, height, theme) in [
        (820.0, 560.0, ThemeMode::Light),
        (640.0, 460.0, ThemeMode::Dark),
    ] {
        state.theme = theme;
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, width, height);
        for percent in [150.0, 225.0] {
            let scale = TextScale::from_percent(percent).unwrap();
            state.set_current_scroll(0.0);
            let first = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                width,
                height,
                None,
                None,
                Some(scale),
                false,
                0.0,
                None,
            );
            let max = first.scene.max_scroll;
            let rail = first.scene.sidebar.as_ref().unwrap().max_scroll.min(55.0);
            let mut offset = 0.0;
            let mut seen = Vec::<UiAction>::new();
            let mut names = vec![false; findings.len()];
            let mut categories = names.clone();
            let mut reasons = names.clone();
            let mut paths = names.clone();
            let mut values = names.clone();
            let evidence = [
                "المراجعة الذكية — للعرض والاختيار فقط",
                "التخصيص على القرص والمساحة القابلة للاسترجاع غير مقاسين",
                "7 مرشح للاختيار والمراجعة فقط",
                "المختار للمراجعة: 1",
                "في اختيارات قديمة أو هويات",
                "حجم منطقي مرصود للتكرار: 2.0 KB",
                "فوق الحد: 2",
                "لم تُفحص كل المجموعات بسبب حدود الفحص",
                "تعذّر التحقق: 3",
                "حجر المختار غير متاح",
                "ملاحظة للعرض فقط",
            ];
            let mut evidence_seen = vec![false; evidence.len()];
            loop {
                state.set_current_scroll(offset);
                let frame = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    rail,
                    None,
                );
                render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
                let scene = &frame.scene;
                let cmds = transfer_content_commands(scene);
                assert_eq!(scene.sidebar.as_ref().unwrap().scroll_offset, rail);
                assert!(cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })));
                assert_eq!(
                    content_keyboard_order(scene),
                    vec![
                        SetCleanerSubTab(crate::state::CleanerSubTab::Safe),
                        SetCleanerSubTab(crate::state::CleanerSubTab::Duplicates)
                    ]
                );
                for cmd in cmds {
                    if let DrawCmd::MeasuredTransferText {
                        text, rect, style, ..
                    } = cmd
                    {
                        let run = matching_run(&frame.runs, text, *rect, *style)
                            .expect("exact checked Smart text");
                        assert!(style.full_wrap && run.utf16_count == text.encode_utf16().count());
                        if cleaner_contains_exact(scene.content_viewport, *rect) {
                            for (i, f) in findings.iter().enumerate() {
                                names[i] |= run.role == TransferTextRole::SmartReviewName
                                    && text == &f.name;
                                categories[i] |= run.role == TransferTextRole::SmartCategoryLabel
                                    && text == f.category.label_ar();
                                reasons[i] |= run.role == TransferTextRole::SmartReviewReason
                                    && text == &f.reason_ar;
                                paths[i] |= run.role == TransferTextRole::SmartReviewPath
                                    && text == f.path.to_string_lossy().as_ref();
                                values[i] |= run.role == TransferTextRole::CleanerLogicalValue
                                    && text == &crate::state::format_bytes_human(f.size_bytes);
                            }
                            for (i, want) in evidence.iter().enumerate() {
                                if text.contains(*want) {
                                    evidence_seen[i] = true;
                                }
                            }
                            if run.role == TransferTextRole::TreeOrderedPath {
                                assert!(
                                    !style.rtl && run.line_count >= text.lines().count() as u32
                                );
                            }
                        }
                    }
                }
                for hit in scene
                    .hits
                    .iter()
                    .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                {
                    assert!(
                        expected.contains(&hit.action),
                        "unexpected Smart action {:?}",
                        hit.action
                    );
                    assert!(cleaner_contains_exact(scene.content_viewport, hit.rect));
                    if let ToggleSmartFinding(id) = &hit.action {
                        let finding = findings.iter().find(|f| &f.id == id).unwrap();
                        assert!(finding.offers_manual_quarantine());
                        let name = finding.name.as_str();
                        let path = finding.path.to_string_lossy();
                        assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,style,..}
                            if text.contains(name)&&text.contains(path.as_ref())&&style.align==TextAlign::Center&&cleaner_contains_exact(hit.rect,*rect))));
                        assert!(
                            scene.keyboard_target(&hit.action).is_none(),
                            "no new Smart keyboard authority"
                        );
                    }
                    assert_eq!(
                        scene
                            .hit_test(hit.rect.x + hit.rect.w / 2.0, hit.rect.y + hit.rect.h / 2.0),
                        Some(&hit.action)
                    );
                    if !seen.contains(&hit.action) {
                        seen.push(hit.action.clone());
                    }
                }
                if offset == max {
                    break;
                }
                offset = (offset + height * 0.27).min(max);
            }
            for set in [&names, &categories, &reasons, &paths, &values] {
                assert!(
                    set.iter().all(|v| *v),
                    "Smart unreadable {width} {percent} {set:?}"
                );
            }
            assert!(
                evidence_seen.iter().all(|v| *v),
                "Smart evidence missing {:?}",
                evidence
                    .iter()
                    .zip(&evidence_seen)
                    .filter(|(_, seen)| !**seen)
                    .map(|(text, _)| text)
                    .collect::<Vec<_>>()
            );
            assert!(
                expected.iter().all(|act| seen.contains(act)) && expected.len() == seen.len(),
                "Smart action identities not reachable"
            );
            println!("MEASURED_SMART_REVIEW_PASS width={width} percent={percent} actions={} logical_scroll={max}",seen.len());
        }
    }
}

#[test]
fn measured_smart_cap_ambiguous_identity_and_failed_measurement_hold_bulk_or_row_actions() {
    use crate::state::CleanerSubTab;
    use fadda_core::SmartFileCategory;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_smart_review_state();
    // An observation-only or duplicate-category id never gets a selection
    // target; failed role or stale snapshot exposes no new one.
    for rejected in [
        Some(TransferTextRole::SmartReviewReason),
        Some(TransferTextRole::SmartReviewPath),
        None,
    ] {
        let stale = rejected.is_none();
        let mut offset = 0.0;
        let mut fallback = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                rejected,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            assert!(scene.hits.iter().all(|h| !matches!(
                h.action,
                ToggleSmartFinding(_) | ToggleSmartSelectAll | QuarantineSelectedSmart
            )));
            fallback |= transfer_content_commands(scene)
                .iter()
                .any(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. } => {
                        text.contains("غير متاح")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    DrawCmd::MeasuredTransferText { text, rect, .. } => {
                        stale
                            && text.contains("إجراءات الفحص والاختيار غير متاحة")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    _ => false,
                });
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 120.0).min(scene.max_scroll);
        }
        assert!(fallback);
    }
    let finding = state.inventory.as_ref().unwrap().smart_findings[0].clone();
    state.inventory.as_mut().unwrap().smart_findings = vec![finding.clone(), finding];
    state.set_current_scroll(0.0);
    let duplicate_id = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(duplicate_id.scene.hits.iter().all(|h| !matches!(
        h.action,
        ToggleSmartFinding(_) | ToggleSmartSelectAll | QuarantineSelectedSmart
    )));
    assert!(transfer_content_commands(&duplicate_id.scene).iter().any(
        |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("هوية غير مؤكدة"))
    ));
    // 151 synthetic eligible ids; display cap explicitly discloses that 1
    // is unshown. Bulk selection is held independent of scroll position.
    let template = state.inventory.as_ref().unwrap().smart_findings[0].clone();
    state.inventory.as_mut().unwrap().smart_findings = (0..151)
        .map(|i| fadda_core::SmartFinding {
            id: format!("id-{i}"),
            name: format!("fixture-{i}"),
            path: PathBuf::from(format!(r"C:\fixture-{i}")),
            category: SmartFileCategory::OldInstaller,
            ..template.clone()
        })
        .collect();
    state.selected_smart_ids.insert("id-150".into());
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
    let cmds = transfer_content_commands(&frame.scene);
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="المعروض 150 من 151 نتيجة مرصودة، مش كل الملفات.")));
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("منها 1 خارج العرض الحالي"))));
    assert!(cmds
        .iter()
        .all(|cmd| !matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="fixture-150")));
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("اختيار الكل غير متاح"))));
    assert!(frame
        .scene
        .hits
        .iter()
        .all(|h| !matches!(h.action, ToggleSmartSelectAll | QuarantineSelectedSmart)));
    // Wrong volume's inventory is never presented as current Smart results.
    state.inventory.as_mut().unwrap().drive_letter = "D".into();
    state.cleaner_subtab = CleanerSubTab::Smart;
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(transfer_content_commands(&frame.scene).iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="نتائج المراجعة مش متاحة للقرص المختار.")));
    assert!(transfer_content_commands(&frame.scene).iter().all(
        |cmd| !matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.starts_with("fixture-"))
    ));
    println!("MEASURED_SMART_CAP_IDENTITY_STALE_AND_SCOPE_HOLD_PASS");
}

#[test]
fn measured_tree_read_only_paths_share_arithmetic_and_scroll_are_exact() {
    use crate::layout::Palette;
    use crate::state::ThemeMode;
    let (_com, mut native, wic) = headless();
    let mut state = synthetic_tree_review_state();
    let expected = ["<0.1%", ">99.9%", "غير متاح", "0.0%", "100.0%"];
    for (width, height, theme) in [
        (820.0, 560.0, ThemeMode::Light),
        (640.0, 460.0, ThemeMode::Dark),
    ] {
        state.theme = theme;
        state.set_current_scroll(0.0);
        assert_default_scene_exact(&mut native, &state, width, height);
        for percent in [150.0, 225.0] {
            let scale = TextScale::from_percent(percent).unwrap();
            let initial = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                width,
                height,
                None,
                None,
                Some(scale),
                false,
                0.0,
                None,
            );
            let max = initial.scene.max_scroll;
            let mut offset = 0.0;
            let mut labels = [false; 5];
            let mut paths = [false; 5];
            let mut order = [false; 5];
            let mut scope = false;
            let mut count = false;
            let mut held = false;
            let mut crumb = false;
            let mut crumb_order = false;
            let rail = initial.scene.sidebar.as_ref().unwrap().max_scroll.min(57.0);
            loop {
                state.set_current_scroll(offset);
                let frame = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    width,
                    height,
                    None,
                    None,
                    Some(scale),
                    false,
                    rail,
                    None,
                );
                render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
                let scene = &frame.scene;
                let cmds = transfer_content_commands(scene);
                assert_eq!(scene.sidebar.as_ref().unwrap().scroll_offset, rail);
                assert!(cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })));
                assert!(scene
                    .hits
                    .iter()
                    .filter(|hit| scene.content_viewport.intersect(hit.rect).is_some())
                    .all(|hit| matches!(hit.action, UiAction::SetCleanerSubTab(_))));
                assert_eq!(
                    content_keyboard_order(scene),
                    vec![
                        UiAction::SetCleanerSubTab(crate::state::CleanerSubTab::Safe),
                        UiAction::SetCleanerSubTab(crate::state::CleanerSubTab::Duplicates)
                    ]
                );
                for cmd in cmds {
                    if let DrawCmd::MeasuredTransferText {
                        text, rect, style, ..
                    } = cmd
                    {
                        let run = matching_run(&frame.runs, text, *rect, *style)
                            .expect("exact checked Tree text");
                        assert!(style.full_wrap && run.utf16_count == text.encode_utf16().count());
                        if cleaner_contains_exact(scene.content_viewport, *rect) {
                            scope |=
                                text.contains("مش استخدام القرص") && text.contains("غير مقاسين");
                            count |= text == "المعروض: 5 من 128 عنصر مسجّل هنا";
                            held |= text.contains("فتح مجلدات جديدة والرجوع للأعلى");
                            crumb |= run.role == TransferTextRole::TreeReviewPath
                                && text == r"C:\ليلى\مريم\";
                            crumb_order |= run.role == TransferTextRole::TreeOrderedPath
                                && text == "C:\\\nليلى\\\nمريم\\";
                            for (i, node) in state.tree_nodes.iter().enumerate() {
                                labels[i] |= text == expected[i]
                                    && matches!(
                                        run.role,
                                        TransferTextRole::TreeShareKnown
                                            | TransferTextRole::TreeShareUnknown
                                    );
                                paths[i] |= run.role == TransferTextRole::TreeReviewPath
                                    && text == node.full_path.to_string_lossy().as_ref();
                                let ordered = crate::transfer_text_flow::ordered_path_display(
                                    &node.full_path.to_string_lossy(),
                                )
                                .unwrap();
                                order[i] |= run.role == TransferTextRole::TreeOrderedPath
                                    && text == &ordered;
                            }
                            if run.role == TransferTextRole::TreeOrderedPath {
                                assert!(
                                    !style.rtl && run.line_count >= text.lines().count() as u32
                                );
                            }
                            if run.role == TransferTextRole::TreeShareKnown {
                                assert!(!style.rtl && style.align == TextAlign::Left);
                            }
                        }
                    }
                }
                // Four known shares, no unknown track; tiny share gets its
                // true proportional width, not the former 4 DIP floor.
                let p = Palette::for_theme(theme);
                let tracks = cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect { rect, color, .. }
                            if rect.h == 7.0 && *color == p.track =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let fills = cmds
                    .iter()
                    .filter_map(|cmd| match cmd {
                        DrawCmd::FillRoundedRect { rect, color, .. }
                            if rect.h == 7.0 && (*color == p.accent || *color == p.warning_fg) =>
                        {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(tracks.len(), 4);
                assert_eq!(fills.len(), 3);
                assert_eq!(fills[0].w, (f64::from(tracks[0].w) / 1_048_576.0) as f32);
                assert!(fills[0].w < 0.001);
                assert_eq!(
                    fills[1].w,
                    (f64::from(tracks[1].w) * (1.0 - 1.0 / 1_048_576.0)) as f32
                );
                assert_eq!(fills[2].w, tracks[3].w);
                if offset == max {
                    break;
                }
                offset = (offset + height * 0.27).min(max);
            }
            assert!(
                labels.into_iter().all(|v| v)
                    && paths.into_iter().all(|v| v)
                    && order.into_iter().all(|v| v)
            );
            assert!(scope && count && held && crumb && crumb_order);
            println!("MEASURED_TREE_READONLY_PASS width={width} percent={percent} exact_shares=5 scroll_max={max}");
        }
    }
}

#[test]
fn measured_tree_unknown_cap_loading_and_stale_preserve_read_only_boundary() {
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_tree_review_state();
    state.inventory.as_mut().unwrap().drive_letter = "D".into();
    let unknown = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    let cmds = transfer_content_commands(&unknown.scene);
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("فهرس القرص المختار مش متاح"))));
    assert!(cmds
        .iter()
        .all(|cmd| !matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="<0.1%")));
    state.inventory.as_mut().unwrap().drive_letter = "C".into();
    state.inventory.as_mut().unwrap().total_bytes = 0;
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(transfer_content_commands(&frame.scene)
        .iter()
        .any(|cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="غير متاح")));
    assert!(transfer_content_commands(&frame.scene).iter().all(|cmd|!matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if matches!(text.as_str(),"<0.1%"|">99.9%"|"100.0%"|"0.0%"))));
    assert!(transfer_content_commands(&frame.scene)
        .iter()
        .all(|cmd| !matches!(cmd,DrawCmd::FillRoundedRect{rect,..}if rect.h==7.0)));
    state.tree_loading = true;
    let loading = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    assert!(transfer_content_commands(&loading.scene).iter().any(
        |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="جارٍ تحميل عناصر المجلد…")
    ));
    assert!(transfer_content_commands(&loading.scene)
        .iter()
        .all(|cmd| !matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="tiny")));
    state.tree_loading = false;
    let sample = state.tree_nodes[0].clone();
    state.tree_nodes = (0..121)
        .map(|i| fadda_core::TreeNodeSummary {
            name: format!("node-{i}"),
            full_path: PathBuf::from(format!(r"C:\node-{i}")),
            frn: i as u64 + 1,
            ..sample.clone()
        })
        .collect();
    state.tree_tracked_count = Some(130);
    let capped = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &capped.scene, &capped.runs).unwrap();
    let cmds = transfer_content_commands(&capped.scene);
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="المعروض: 120 من 130 عنصر مسجّل هنا")));
    assert!(cmds
        .iter()
        .all(|cmd| !matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text=="node-120")));
    state.tree_nodes.truncate(2);
    state.tree_tracked_count = None;
    let stale = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        true,
        0.0,
        None,
    );
    assert!(stale.scene.hits.is_empty() && content_keyboard_order(&stale.scene).is_empty());
    let rejected = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        640.0,
        460.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        Some(TransferTextRole::TreeOrderedPath),
    );
    assert!(rejected.scene.hits.iter().all(|h| !matches!(
        h.action,
        UiAction::TreeGoUp | UiAction::DrillTreeNode(_, _) | UiAction::QuarantineTreePath(_)
    )));
    assert!(transfer_content_commands(&rejected.scene)
        .iter()
        .any(|cmd| matches!(cmd,DrawCmd::Text{text,..}if text.contains("غير متاح"))));
    println!("MEASURED_TREE_CAP_UNKNOWN_LOADING_AND_HELD_ACTION_PASS");
}

pub(super) fn synthetic_duplicate_paths() -> Vec<PathBuf> {
    [
        r"C:\Synthetic\ليلى\مريم\first.bin",
        r"D:\Synthetic\images\other.bin",
        r"C:\Synthetic\أحمد\same.bin",
        r"D:\Synthetic\small.bin",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}
pub(super) fn synthetic_duplicate_result() -> crate::duplicate_review::DuplicateReview {
    use crate::duplicate_review::{DuplicateReview, MatchGroup, RejectedInput};
    DuplicateReview {
        accepted_inputs: 3,
        below_minimum: 1,
        groups: vec![MatchGroup {
            input_numbers: vec![1, 3],
            logical_bytes_per_file: 1_234_567,
        }],
        rejected: vec![RejectedInput {
            input_number: 2,
            reason: "synthetic-only".into(),
        }],
        ..DuplicateReview::default()
    }
}
pub(super) fn synthetic_duplicate_state() -> AppState {
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Cleaner;
    state.cleaner_subtab = crate::state::CleanerSubTab::Duplicates;
    state
}

#[test]
fn measured_duplicates_scope_exact_input_group_paths_logical_bytes_and_actions_are_reachable() {
    use crate::state::ThemeMode;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let empty = synthetic_duplicate_state();
    let mut selected = empty.clone();
    assert!(selected
        .duplicate_review
        .select(synthetic_duplicate_paths()));
    let mut busy = selected.clone();
    busy.cleaner_busy = true;
    let mut pending = selected.clone();
    let request = pending.duplicate_review.begin().unwrap();
    assert_eq!(request.paths, synthetic_duplicate_paths());
    let mut complete = pending.clone();
    assert!(complete
        .duplicate_review
        .finish(request.id, Ok(synthetic_duplicate_result())));
    let mut malformed = pending.clone();
    let mut wrong = synthetic_duplicate_result();
    wrong.groups[0].input_numbers[1] = 5;
    assert!(malformed.duplicate_review.finish(request.id, Ok(wrong)));
    let mut error = pending.clone();
    assert!(error
        .duplicate_review
        .finish(request.id, Err("توقف الاختبار الصناعي".into())));
    let mut limited = pending.clone();
    let partial = crate::duplicate_review::DuplicateReview {
        accepted_inputs: 4,
        unverified: 2,
        limit_reached: true,
        ..Default::default()
    };
    assert!(limited.duplicate_review.finish(request.id, Ok(partial)));
    for (name, mut state, pick, verify, expected) in [
        ("empty", empty, true, false, "لسه ما اخترتش ملفين"),
        ("selected", selected, true, true, "لم تظهر نتيجة تحقق"),
        ("busy", busy, true, false, "في عملية أخرى جارية"),
        (
            "pending",
            pending,
            false,
            false,
            "جارٍ التحقق من البيانات الأساسية",
        ),
        ("complete", complete, true, true, "1234567 B"),
        ("malformed", malformed, true, true, "نتيجة التحقق لا تطابق"),
        ("error", error, true, true, "توقف الاختبار الصناعي"),
        ("limited", limited, true, true, "الفحص غير مكتمل"),
    ] {
        let mut allowed = cleaner_common_fixture_actions();
        if pick {
            allowed.push(PickDuplicateFiles);
        }
        if verify {
            allowed.push(VerifyDuplicateFiles);
        }
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            let baseline = build_scene(&state, width, height, None, None);
            let keyboard = content_keyboard_order(&baseline)
                .into_iter()
                .filter(|a| allowed.contains(a))
                .collect::<Vec<_>>();
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                let mut offset = 0.0;
                let mut seen = Vec::new();
                let mut words = [false; 5];
                let paths = state.duplicate_review.paths().to_vec();
                let mut seen_paths = vec![false; paths.len()];
                let mut seen_order = vec![false; paths.len()];
                let mut group_paths = Vec::new();
                let mut rail = None;
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        53.0,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    let current_rail = scene.sidebar.as_ref().unwrap().scroll_offset;
                    assert_eq!(*rail.get_or_insert(current_rail), current_rail);
                    assert_eq!(
                        content_keyboard_order(scene),
                        keyboard,
                        "{name} {width} {percent}"
                    );
                    let commands = transfer_content_commands(scene);
                    assert!(
                        commands
                            .iter()
                            .all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "{name} {width} {percent}"
                    );
                    // Display-list order independently binds group report to
                    // exact original ordinal/path rows, not just text presence.
                    if name == "complete" && offset == 0.0 {
                        let mut in_group = false;
                        for cmd in commands {
                            if let DrawCmd::MeasuredTransferText { text, .. } = cmd {
                                if text.starts_with("مجموعة 1 •") {
                                    in_group = true;
                                }
                                if text.starts_with("لم يُفحص الملف رقم") {
                                    in_group = false;
                                }
                                if in_group
                                    && paths.iter().any(|p| p.to_str() == Some(text.as_str()))
                                {
                                    group_paths.push(text.clone());
                                }
                            }
                        }
                        assert_eq!(
                            group_paths,
                            vec![
                                paths[0].to_str().unwrap().to_owned(),
                                paths[2].to_str().unwrap().to_owned()
                            ]
                        );
                    }
                    for cmd in commands {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("complete checked Duplicate text");
                            assert!(
                                style.full_wrap && run.utf16_count == text.encode_utf16().count()
                            );
                            if matches!(
                                run.role,
                                TransferTextRole::DuplicateInputOrdinal
                                    | TransferTextRole::DuplicatePath
                                    | TransferTextRole::DuplicateOrderedPath
                                    | TransferTextRole::DuplicateLogicalBytes
                            ) {
                                assert!(!style.rtl);
                            }
                            if run.role == TransferTextRole::DuplicateOrderedPath {
                                assert!(run.line_count >= text.lines().count() as u32);
                            }
                            if name != "complete" {
                                assert!(
                                    !text.starts_with("مجموعة 1 •") && !text.contains("1234567 B")
                                );
                            }
                            if cleaner_contains_exact(scene.content_viewport, *rect) {
                                words[0] |= text.contains("مفيش حذف أو حجر");
                                words[1] |= text.contains("التخصيص غير مقاس")
                                    && text.contains("لا نحدد ملفًا");
                                words[2] |= text.contains(expected);
                                words[3] |= text.contains("التحقق من التكرار مستقل");
                                words[4] |= text.contains("الملفات رقم 1، 3");
                                for (i, path) in paths.iter().enumerate() {
                                    let raw = path.to_str().unwrap();
                                    seen_paths[i] |=
                                        run.role == TransferTextRole::DuplicatePath && text == raw;
                                    seen_order[i] |= run.role
                                        == TransferTextRole::DuplicateOrderedPath
                                        && text
                                            == &crate::transfer_text_flow::ordered_path_display(
                                                raw,
                                            )
                                            .unwrap();
                                }
                            }
                        }
                    }
                    for hit in scene
                        .hits
                        .iter()
                        .filter(|hit| scene.content_viewport.intersect(hit.rect).is_some())
                    {
                        assert!(allowed.contains(&hit.action), "{name}: {:?}", hit.action);
                        assert!(cleaner_contains_exact(scene.content_viewport, hit.rect));
                        if !seen.contains(&hit.action) {
                            seen.push(hit.action.clone());
                        }
                    }
                    if offset == scene.max_scroll {
                        break;
                    }
                    offset = (offset + 100.0).min(scene.max_scroll);
                }
                assert!(
                    words[..4].iter().all(|v| *v),
                    "{name} {width} {percent} {words:?}"
                );
                assert_eq!(words[4], name == "complete");
                assert!(seen_paths.iter().chain(&seen_order).all(|v| *v));
                assert!(
                    allowed.iter().all(|a| seen.contains(a)),
                    "{name} {width} {percent} {seen:?}"
                );
                if pick {
                    let scene = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        0.0,
                        None,
                    )
                    .scene;
                    state.set_current_scroll(
                        scene.reveal_duplicate_entry().expect("measured entry"),
                    );
                    let reveal = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        0.0,
                        None,
                    );
                    assert_eq!(
                        reveal.scene.keyboard_activation(&PickDuplicateFiles, false),
                        Some(PickDuplicateFiles)
                    );
                }
            }
        }
    }
}

#[test]
fn measured_duplicates_failed_scope_path_action_and_stale_receipt_withhold_actions() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_duplicate_state();
    assert!(state.duplicate_review.select(synthetic_duplicate_paths()));
    let request = state.duplicate_review.begin().unwrap();
    assert!(state
        .duplicate_review
        .finish(request.id, Ok(synthetic_duplicate_result())));
    for (role, stale, allow_pick) in [
        (Some(TransferTextRole::DuplicateScope), false, false),
        (Some(TransferTextRole::DuplicatePath), false, true),
        (Some(TransferTextRole::DuplicateOrderedPath), false, true),
        (Some(TransferTextRole::DuplicateAction), false, false),
        (None, true, false),
    ] {
        let mut offset = 0.0;
        let mut saw_pick = false;
        let mut fallback = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                role,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            assert!(scene.keyboard_target(&VerifyDuplicateFiles).is_none());
            assert!(!scene
                .hits
                .iter()
                .any(|hit| hit.action == VerifyDuplicateFiles));
            saw_pick |= scene.hits.iter().any(|h| h.action == PickDuplicateFiles);
            assert_eq!(
                scene.keyboard_target(&PickDuplicateFiles).is_some(),
                allow_pick
            );
            let cmds = transfer_content_commands(scene);
            if matches!(
                role,
                Some(TransferTextRole::DuplicatePath | TransferTextRole::DuplicateOrderedPath)
            ) {
                assert!(!cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("1234567 B"))));
            }
            fallback |= cmds.iter().any(|cmd| match cmd {
                DrawCmd::Text { text, rect, .. }
                | DrawCmd::MeasuredTransferText { text, rect, .. } => {
                    text.contains("غير متاح") && scene.content_viewport.intersect(*rect).is_some()
                }
                _ => false,
            });
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 100.0).min(scene.max_scroll);
        }
        assert_eq!(saw_pick, allow_pick);
        assert!(fallback, "{role:?} {stale}");
    }
}

pub(super) fn synthetic_recovery_state(deep: bool) -> AppState {
    use crate::state::{archive_test_drive, UndeleteSubTab};
    use fadda_undelete::{
        DeletedFileEntry, PayloadLocation, Recoverability, ScanSource, UndeleteScanReport,
    };
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::Undelete;
    state.undelete_subtab = UndeleteSubTab::Recovery;
    state.apply_drives(vec![archive_test_drive("C"), archive_test_drive("D")], true);
    state.undelete_source_drive = "C".into();
    state.undelete_dest_dir = r"D:\Synthetic\وجهة\مجلد".into();
    let scan_source = if deep {
        ScanSource::DeepCarve
    } else {
        ScanSource::QuickMft
    };
    let entry = |id: &str,
                 name: &str,
                 category: &str,
                 size: u64,
                 path: Option<&str>,
                 payload: PayloadLocation,
                 recoverability| DeletedFileEntry {
        id: id.into(),
        source_drive: "C".into(),
        mft_record: if deep { None } else { Some(48) },
        name: name.into(),
        original_path: path.map(str::to_owned),
        extension: "bin".into(),
        category: category.into(),
        size_bytes: size,
        modified_unix_secs: 0,
        scan_source,
        recoverability,
        total_clusters: 0,
        overwritten_clusters: 0,
        note_ar: "دليل صناعي محدود، لا يوجد تحقق من الأصل.".into(),
        payload,
    };
    let mut files = if deep {
        vec![
            entry(
                "carved",
                "carved_fixture.pdf",
                "document",
                765432,
                None,
                PayloadLocation::CarvedSpan {
                    cluster_offset: 20,
                    byte_length: 765432,
                },
                Recoverability::Recoverable,
            ),
            entry(
                "deep-uncertain",
                "carved_uncertain.jpg",
                "image",
                42,
                None,
                PayloadLocation::Missing,
                Recoverability::PartiallyOverwritten,
            ),
        ]
    } else {
        vec![
            entry(
                "resident",
                "ليلى-مريم.pdf",
                "document",
                321,
                Some(r"C:\Synthetic\ليلى\مريم\ملف.pdf"),
                PayloadLocation::Resident((0..200).map(|i| i as u8).collect()),
                Recoverability::Recoverable,
            ),
            entry(
                "uncertain",
                "unknown.jpg",
                "image",
                98765,
                None,
                PayloadLocation::Missing,
                Recoverability::PartiallyOverwritten,
            ),
            entry(
                "runs",
                "مستند.docx",
                "Documents",
                12345678,
                Some(r"C:\Synthetic\أحمد\مستند.docx"),
                PayloadLocation::DataRuns(vec![(20, 9)]),
                Recoverability::Recoverable,
            ),
        ]
    };
    let mut foreign = files[0].clone();
    foreign.id = "foreign".into();
    foreign.name = "FOREIGN_SENTINEL.bin".into();
    foreign.source_drive = "D".into();
    files.push(foreign);
    let mut excluded = files[0].clone();
    excluded.id = "unrecoverable".into();
    excluded.name = "UNRECOVERABLE_SENTINEL.bin".into();
    excluded.recoverability = Recoverability::Unrecoverable;
    files.push(excluded);
    state.undelete_report = Some(UndeleteScanReport {
        drive_letter: "C".into(),
        scan_source,
        elapsed_ms: 12,
        records_or_clusters_scanned: 99,
        recoverable_count: 3,
        partial_count: 1,
        unrecoverable_count: 1,
        files,
        scope_note_ar: "نطاق صناعي محدود؛ لم يُقرأ أي قرص في هذا الاختبار.".into(),
    });
    state
}

#[test]
fn measured_recovery_source_scope_candidates_and_in_memory_preview_are_reachable() {
    use crate::state::{ThemeMode, UndeleteActivity, UndeleteCategoryFilter, UndeleteSubTab};
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let mut quick = synthetic_recovery_state(false);
    quick.selected_undelete_ids.insert("resident".into());
    quick.undelete_preview_id = Some("resident".into());
    let mut deep = synthetic_recovery_state(true);
    deep.undelete_preview_id = Some("carved".into());
    let mut deep_empty = deep.clone();
    {
        let report = deep_empty.undelete_report.as_mut().unwrap();
        report.files.clear();
        report.records_or_clusters_scanned = 0;
        report.recoverable_count = 0;
        report.partial_count = 0;
        report.unrecoverable_count = 0;
    }
    deep_empty.undelete_preview_id = None;
    let mut receipt = quick.clone();
    receipt.undelete_activity = Some(UndeleteActivity::Save {
        destination: PathBuf::from(r"E:\Synthetic\وجهة الطلب السابق"),
    });
    receipt.apply_event(WorkerEvent::UndeleteRecovered {
        ok_cnt: 1,
        uncertain_cnt: 1,
        fail_cnt: 1,
        first_error: Some("تفاصيل توقف صناعية".into()),
        single_saved_name: Some("نسخة صناعية.pdf".into()),
    });
    let mut empty = quick.clone();
    empty.undelete_report = None;
    empty.selected_undelete_ids.clear();
    empty.undelete_preview_id = None;
    let mut pending_scan = quick.clone();
    pending_scan.undelete_activity = Some(UndeleteActivity::Scan {
        source_drive: "D".into(),
    });
    let mut pending_save = quick.clone();
    pending_save.undelete_activity = Some(UndeleteActivity::Save {
        destination: PathBuf::from(r"E:\Synthetic\وجهة ثابتة\نسخ"),
    });
    let mut other = quick.clone();
    other.undelete_report.as_mut().unwrap().drive_letter = "Z".into();
    let mut filtered = quick.clone();
    filtered.undelete_filter = UndeleteCategoryFilter::Audio;
    let mut missing = empty.clone();
    missing.drives.clear();
    missing.drives_loaded = false;
    missing.drives_busy = true;
    let mut held = quick.clone();
    held.undelete_subtab = UndeleteSubTab::DiskHealth;
    for (name, mut state, wanted) in [
        (
            "quick",
            quick,
            vec![
                "نوع النتيجة: فحص سريع",
                "نطاق صناعي محدود",
                "للمراجعة: 3 مرشّح",
                "321 B",
                "98765 B",
                "12345678 B",
                "المسار الأصلي غير معروف",
                "جزئي أو غير مؤكّد؛ لا نثبت مقدار التلف",
                "مختار للمراجعة فقط",
                "عيّنة ضمن النتيجة: 160 من 200 بايت",
                "مجلد الحفظ المقترح حاليًا",
            ],
        ),
        (
            "deep",
            deep,
            vec![
                "نوع النتيجة: فحص أعمق",
                "نطاق صناعي محدود",
                "للمراجعة: 2 مرشّح",
                "765432 B",
                "42 B",
                "اسم تحليلي للمقطع؛ الاسم الأصلي غير معروف",
                "طول المقطع المبلّغ عنه",
                "دليل توقيع محتمل",
                "المسار الأصلي غير معروف",
            ],
        ),
        (
            "deep_empty",
            deep_empty,
            vec![
                "للمراجعة: 0 مرشّح",
                "مفيش نتائج معروضة. اكتمال الفحص مش مؤكّد.",
            ],
        ),
        (
            "receipt",
            receipt,
            vec![
                "ما اتقارنتش بالأصل",
                "تفاصيل توقف صناعية",
                "نسخة صناعية.pdf",
                r"E:\Synthetic\وجهة الطلب السابق",
                "المجلد الذي اخترته للطلب السابق",
            ],
        ),
        ("empty", empty, vec!["لسه مفيش نتيجة فحص"]),
        (
            "pending_scan",
            pending_scan,
            vec![
                "طلب فحص القرص للقراءة فقط قيد المعالجة",
                "النطاق الثابت للطلب الجاري",
                "D:",
                "النتائج السابقة والاختيارات مخفية",
            ],
        ),
        (
            "pending_save",
            pending_save,
            vec![
                "طلب حفظ الملفات المختارة قيد المعالجة",
                "النطاق الثابت للطلب الجاري",
                r"E:\Synthetic\وجهة ثابتة\نسخ",
                "النتائج السابقة والاختيارات مخفية",
            ],
        ),
        ("mismatched", other, vec!["نتيجة متاحة لحرف مصدر مختلف"]),
        (
            "filter_empty",
            filtered,
            vec!["للمراجعة: 0 مرشّح", "مفيش نتائج للتصنيف ده"],
        ),
        (
            "missing_census",
            missing,
            vec![
                "قائمة حروف الأقراص الحالية غير مؤكدة",
                "لا تختار من قائمة افتراضية",
            ],
        ),
        (
            "health_unread",
            held,
            vec!["لسه مفيش قراءة أقراص مؤكدة وصلت للعرض"],
        ),
    ] {
        let mut allowed = UndeleteSubTab::ALL
            .iter()
            .copied()
            .map(SetUndeleteSubTab)
            .collect::<Vec<_>>();
        let recovery = state.undelete_subtab == UndeleteSubTab::Recovery;
        if recovery && !state.undelete_busy() && state.drives_loaded && !state.drives_busy {
            allowed.extend([
                SelectUndeleteSource("C".into()),
                SelectUndeleteSource("D".into()),
            ]);
        }
        let current =
            recovery && !state.undelete_busy() && state.scoped_undelete_report().is_some();
        if current {
            allowed.extend(
                UndeleteCategoryFilter::ALL
                    .into_iter()
                    .map(SetUndeleteFilter),
            );
            let files = state.visible_undelete_entries().collect::<Vec<_>>();
            if !files.is_empty() {
                allowed.push(ToggleUndeleteSelectAll);
            }
            for file in files {
                allowed.push(ToggleUndeleteSelect(file.id.clone()));
                allowed.push(ToggleUndeletePreview(file.id.clone()));
            }
        }
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            let baseline = build_scene(&state, width, height, None, None);
            let keyboard = content_keyboard_order(&baseline)
                .into_iter()
                .filter(|a| allowed.contains(a))
                .collect::<Vec<_>>();
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                let mut offset = 0.0;
                let mut seen = Vec::new();
                let mut words = vec![false; wanted.len()];
                let mut scope = [false; 3];
                let mut rail = None;
                let expected_hex = if name == "quick" {
                    Some(
                        fadda_undelete::format_hex_preview(
                            &(0..200).map(|i| i as u8).collect::<Vec<_>>(),
                            160,
                        )
                        .lines()
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                    )
                } else {
                    None
                };
                let mut hex_seen = vec![false; expected_hex.as_ref().map_or(0, Vec::len)];
                let mut ordered = false;
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        47.0,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    assert_eq!(
                        *rail.get_or_insert(scene.sidebar.as_ref().unwrap().scroll_offset),
                        scene.sidebar.as_ref().unwrap().scroll_offset
                    );
                    assert_eq!(
                        content_keyboard_order(scene),
                        keyboard,
                        "{name} {width} {percent}"
                    );
                    let cmds = transfer_content_commands(scene);
                    assert!(
                        cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "unmeasured {name} {width} {percent}"
                    );
                    assert!(!scene.hits.iter().any(|h| matches!(
                        h.action,
                        RunUndeleteQuick
                            | RunUndeleteDeep
                            | RunUndeleteRecover
                            | PickUndeleteFolder
                            | QuickSetUndeleteDestDrive(_)
                            | ElevateAdmin
                            | RefreshDiskHealth
                            | RunVaultSnapshot
                            | RunByteBackup
                    )));
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("complete recovery text");
                            assert!(
                                style.full_wrap && run.utf16_count == text.encode_utf16().count()
                            );
                            if matches!(
                                run.role,
                                TransferTextRole::RecoverySourceLetter
                                    | TransferTextRole::RecoveryName
                                    | TransferTextRole::RecoveryPath
                                    | TransferTextRole::RecoveryOrderedPath
                                    | TransferTextRole::RecoveryExactBytes
                                    | TransferTextRole::RecoverySampleLine
                            ) {
                                assert!(!style.rtl);
                            }
                            assert!(
                                !text.contains("FOREIGN_SENTINEL")
                                    && !text.contains("UNRECOVERABLE_SENTINEL")
                            );
                            if !current {
                                assert!(
                                    !text.contains("للمراجعة:")
                                        && !text.contains("321 B")
                                        && !text.contains("765432 B")
                                        && !text.contains("عيّنة ضمن النتيجة:")
                                );
                            }
                            if cleaner_contains_exact(scene.content_viewport, *rect) {
                                for (i, want) in wanted.iter().enumerate() {
                                    words[i] |= text.contains(*want);
                                }
                                scope[0] |= text.contains("لا يبدأ فحص ولا حفظ");
                                scope[1] |= text.contains("فحص سريع: يبحث");
                                scope[2] |= text.contains("استعادة بعد الفورمات غير مدعومة");
                                if let Some(expected) = &expected_hex {
                                    for (i, line) in expected.iter().enumerate() {
                                        hex_seen[i] |= run.role
                                            == TransferTextRole::RecoverySampleLine
                                            && text == line;
                                    }
                                }
                                if name == "quick" {
                                    let path = r"C:\Synthetic\ليلى\مريم\ملف.pdf";
                                    ordered |= run.role == TransferTextRole::RecoveryOrderedPath
                                        && text
                                            == &crate::transfer_text_flow::ordered_path_display(
                                                path,
                                            )
                                            .unwrap();
                                }
                            }
                            if run.role == TransferTextRole::RecoveryOrderedPath {
                                assert!(run.line_count >= text.lines().count() as u32);
                            }
                        }
                    }
                    for hit in scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                    {
                        assert!(allowed.contains(&hit.action), "{name} {:?}", hit.action);
                        assert!(cleaner_contains_exact(scene.content_viewport, hit.rect));
                        if !seen.contains(&hit.action) {
                            seen.push(hit.action.clone());
                        }
                    }
                    if offset == scene.max_scroll {
                        break;
                    }
                    offset = (offset + 100.0).min(scene.max_scroll);
                }
                assert!(
                    words.iter().all(|v| *v),
                    "{name} {width} {percent} {words:?}"
                );
                assert!(scope[0] && (!recovery || scope[1] && scope[2]));
                assert!(hex_seen.iter().all(|v| *v));
                if name == "quick" {
                    assert!(ordered);
                }
                assert!(
                    allowed.iter().all(|a| seen.contains(a)),
                    "{name} {width} {percent} {seen:?}"
                );
            }
        }
    }
}

#[test]
fn measured_recovery_refuses_failed_identity_scope_stale_and_mismatched_rows() {
    use crate::state::UndeleteCategoryFilter;
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_recovery_state(false);
    for (role, stale) in [
        (Some(TransferTextRole::RecoveryScope), false),
        (Some(TransferTextRole::RecoveryPath), false),
        (Some(TransferTextRole::RecoveryName), false),
        (Some(TransferTextRole::RecoveryAction), false),
        (None, true),
    ] {
        let mut offset = 0.0;
        let mut fallback = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                role,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            assert!(!scene.hits.iter().any(|h|matches!(&h.action,ToggleUndeleteSelect(id)|ToggleUndeletePreview(id) if id=="resident"||id=="runs")));
            assert!(!scene
                .hits
                .iter()
                .any(|h| h.action == ToggleUndeleteSelectAll));
            if role != Some(TransferTextRole::RecoveryPath) {
                assert!(!scene.hits.iter().any(|h| matches!(
                    h.action,
                    ToggleUndeleteSelect(_) | ToggleUndeletePreview(_)
                )));
            }
            if stale || role == Some(TransferTextRole::RecoveryScope) {
                assert!(!scene
                    .hits
                    .iter()
                    .any(|h| matches!(h.action, SelectUndeleteSource(_) | SetUndeleteFilter(_))));
            }
            fallback |= transfer_content_commands(scene)
                .iter()
                .any(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                    | DrawCmd::MeasuredTransferText { text, rect, .. } => {
                        text.contains("غير متاح")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    _ => false,
                });
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 120.0).min(scene.max_scroll);
        }
        assert!(fallback, "{role:?} {stale}");
    }
    let report = state.undelete_report.as_mut().unwrap();
    report.files.push(report.files[0].clone()); // ambiguous current id
    report.files[2].scan_source = fadda_undelete::ScanSource::DeepCarve; // mismatched kind
    state.set_current_scroll(0.0);
    state.undelete_filter = UndeleteCategoryFilter::All;
    let mut offset = 0.0;
    let mut ambiguous = false;
    let mut mismatch = false;
    loop {
        state.set_current_scroll(offset);
        let frame = NativeTransferFrame::build_with_sidebar_scroll(
            &mut native,
            &state,
            640.0,
            460.0,
            None,
            None,
            Some(scale),
            false,
            0.0,
            None,
        );
        render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
        let scene = &frame.scene;
        assert!(!scene.hits.iter().any(|h|matches!(&h.action,ToggleUndeleteSelect(id)|ToggleUndeletePreview(id) if id=="resident"||id=="runs")));
        assert!(!scene
            .hits
            .iter()
            .any(|h| h.action == ToggleUndeleteSelectAll));
        for cmd in transfer_content_commands(scene) {
            if let DrawCmd::MeasuredTransferText { text, rect, .. } = cmd {
                if cleaner_contains_exact(scene.content_viewport, *rect) {
                    ambiguous |= text.contains("هوية المرشّح أو مساره غير متّسقين");
                    mismatch |= text.contains("مرشّح من نوع فحص مختلف");
                }
            }
        }
        if offset == scene.max_scroll {
            break;
        }
        offset = (offset + 120.0).min(scene.max_scroll);
    }
    assert!(ambiguous && mismatch);
}

#[test]
fn measured_recovery_cap_is_scope_limited_and_keeps_original_ids() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(150.0).unwrap();
    let mut state = synthetic_recovery_state(false);
    let template = state.undelete_report.as_ref().unwrap().files[1].clone();
    let cap = crate::state::UNDELETE_VISIBLE_CAP;
    state.undelete_report.as_mut().unwrap().files = (0..=cap)
        .map(|i| fadda_undelete::DeletedFileEntry {
            id: format!("fixture-{i}"),
            name: format!("fixture-{i}.jpg"),
            ..template.clone()
        })
        .collect();
    let first = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        820.0,
        560.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &first.scene, &first.runs).unwrap();
    let cmds = transfer_content_commands(&first.scene);
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("للمراجعة: 250 مرشّح (حد العرض)"))));
    assert!(!cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("fixture-250.jpg"))));
    state.set_current_scroll(first.scene.max_scroll);
    let final_frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        820.0,
        560.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &final_frame.scene, &final_frame.runs).unwrap();
    assert!(final_frame
        .scene
        .hits
        .iter()
        .any(|hit| hit.action == ToggleUndeleteSelectAll));
    assert!(!final_frame
        .scene
        .hits
        .iter()
        .any(|hit| hit.action == ToggleUndeleteSelect("fixture-250".into())));
    state.toggle_visible_undelete_entries();
    assert_eq!(state.selected_undelete_ids.len(), cap);
    assert!(state.selected_undelete_ids.contains("fixture-249"));
    assert!(!state.selected_undelete_ids.contains("fixture-250"));
}

pub(super) fn synthetic_appmove_state() -> AppState {
    use crate::state::{archive_test_drive, AppSubTab};
    use fadda_mover::{AppSizeOrigin, AppUsageStatus, DetectedApp, PersonalFolderInfo};
    let mut state = AppState::new("synthetic".into(), false, false, false);
    state.tab = ActiveTab::AppMove;
    state.app_subtab = AppSubTab::Move;
    state.apps_loaded = true;
    let mut g = archive_test_drive("G");
    g.total_bytes = 2_000_000_000;
    g.free_bytes = 7654321;
    state.apply_drives(
        vec![archive_test_drive("C"), archive_test_drive("D"), g],
        true,
    );
    state.appmove_target_drive = "G".into();
    let make = |id: &str, name: &str, path: &str, drive: &str, size, origin| DetectedApp {
        id: id.into(),
        name: name.into(),
        publisher: "Synthetic Publisher".into(),
        version: "1.2".into(),
        category: "Synthetic Category".into(),
        drive_letter: drive.into(),
        original_drive_letter: drive.into(),
        install_path: PathBuf::from(path),
        size_bytes: size,
        size_origin: origin,
        file_count: 14,
        is_movable: true,
        block_reason_ar: None,
        is_moved: false,
        moved_to_path: None,
        moved_at: None,
        junction_active: false,
        is_running: false,
        last_used_days: Some(45),
        usage_status: AppUsageStatus::RarelyUsed,
        usage_source: "Synthetic Usage".into(),
        uninstall_cmd: Some("COMMAND_SECRET_SENTINEL_UNINSTALL".into()),
        repair_cmd: Some("COMMAND_SECRET_SENTINEL_REPAIR".into()),
    };
    let mut moved = make(
        "moved",
        "Recorded Studio",
        r"C:\Synthetic\Old Studio",
        "G",
        456789,
        AppSizeOrigin::MoveRecord,
    );
    moved.original_drive_letter = "C".into();
    moved.is_moved = true;
    moved.moved_to_path = Some(PathBuf::from(r"G:\FaddaApps\Recorded Studio"));
    moved.junction_active = true;
    moved.usage_status = AppUsageStatus::UnusedRecommendRemove;
    moved.last_used_days = Some(135);
    let mut broken = moved.clone();
    broken.id = "broken".into();
    broken.name = "Missing Link".into();
    broken.install_path = PathBuf::from(r"C:\Synthetic\Missing Link");
    broken.moved_to_path = None;
    broken.junction_active = false;
    let mut unknown = make(
        "unknown",
        "Unknown Size",
        r"C:\Synthetic\Unknown Size",
        "C",
        987654321,
        AppSizeOrigin::Unavailable,
    );
    unknown.usage_status = AppUsageStatus::Unknown;
    unknown.last_used_days = None;
    unknown.usage_source.clear();
    state.apps = vec![
        make(
            "studio",
            "Studio",
            r"C:\Synthetic\ليلى\مريم\Studio",
            "C",
            1234567,
            AppSizeOrigin::ObservedFolder,
        ),
        make(
            "studio-pro",
            "Studio Pro",
            r"D:\Synthetic\مشروع\Studio Pro",
            "D",
            0,
            AppSizeOrigin::InstallerEstimate,
        ),
        unknown,
        moved,
        broken,
        make(
            "same",
            "Same Drive",
            r"G:\Synthetic\Same Drive",
            "G",
            420,
            AppSizeOrigin::ObservedFolder,
        ),
        make(
            "unsafe-name",
            "Studio: Variant",
            r"C:\Synthetic\Variant",
            "C",
            321,
            AppSizeOrigin::ObservedFolder,
        ),
    ];
    state.all_apps = state.apps.clone();
    state.personal_folders = vec![
        PersonalFolderInfo {
            id: "docs".into(),
            name_ar: "مستندات صناعية".into(),
            reg_value_name: "REG_KEY_SENTINEL".into(),
            current_path: PathBuf::from(r"C:\Synthetic\ليلى\Documents"),
            drive_letter: "C".into(),
            size_bytes: 1234,
            file_count: 2,
            is_moved: false,
        },
        PersonalFolderInfo {
            id: "other".into(),
            name_ar: "مجلد مرصود خارج النظام".into(),
            reg_value_name: "REG_KEY_SENTINEL".into(),
            current_path: PathBuf::from(r"D:\Synthetic\Other"),
            drive_letter: "D".into(),
            size_bytes: 0,
            file_count: 0,
            is_moved: true,
        },
    ];
    state
}

#[test]
fn measured_appmove_original_target_size_provenance_and_readonly_subtabs_are_reachable() {
    use crate::state::{AppSubTab, ThemeMode};
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let mut ready = synthetic_appmove_state();
    ready.pending_move_idx = Some(1);
    ready.appmove_status = Some(StatusBanner {
        tone: StatusTone::Info,
        text: "آخر رسالة صناعية من المحرك".into(),
    });
    let mut unknown = ready.clone();
    let g = unknown.drives.iter_mut().find(|d| d.letter == "G").unwrap();
    g.total_bytes = 0;
    g.free_bytes = 999999999;
    unknown.pending_move_idx = None;
    unknown.appmove_status = None;
    let mut wrong = ready.clone();
    wrong.appmove_target_drive = "D".into();
    let mut missing = ready.clone();
    missing.drives.clear();
    missing.drives_loaded = false;
    missing.drives_busy = true;
    let mut busy = ready.clone();
    busy.apps_busy = true;
    let mut unloaded = ready.clone();
    unloaded.apps_loaded = false;
    let mut usage = ready.clone();
    usage.app_subtab = AppSubTab::UnusedAndManage;
    usage.pending_move_idx = None;
    let mut folders = ready.clone();
    folders.app_subtab = AppSubTab::PersonalFolders;
    folders.pending_move_idx = None;
    let mut empty = ready.clone();
    empty.apps.clear();
    empty.pending_move_idx = None;
    for (name, mut state, review, wanted) in [
        (
            "ready",
            ready,
            true,
            vec![
                "بين أقراص الكمبيوتر ده، مش ترحيل برامج لجهاز تاني",
                "NTFS Directory Junction",
                "لا يثبت حفظ بيانات NTFS الإضافية والصلاحيات",
                "7654321 B",
                "1234567 B",
                "0 B",
                "حجم منطقي حسب تقدير المُثبّت",
                "الحجم غير متاح (مش صفرًا معروفًا)",
                "حجم منطقي من سجل النقل",
                "لوحظ Reparse Point",
                "لم تُرصد علامة إعادة توجيه",
                "البرنامج على نفس الحرف المختار؛ ليس سجل نقل",
                "الاسم النهائي لمجلد الوجهة غير متاح",
                "آخر رسالة صناعية من المحرك",
                r"C:\Synthetic\ليلى\مريم\Studio",
                r"D:\Synthetic\مشروع\Studio Pro",
                r"G:\FaddaApps\Recorded Studio",
                r"G:\FaddaApps\Studio Pro",
                "٣. مراجعة البرنامج والوجهة — قراءة فقط",
                "تنفيذ النقل غير متاح",
            ],
        ),
        (
            "unknown_capacity",
            unknown,
            true,
            vec![
                "المساحة المتاحة على الوجهة غير معروفة",
                "الحجم غير متاح (مش صفرًا معروفًا)",
            ],
        ),
        (
            "wrong_target",
            wrong,
            false,
            vec![
                "الحرف المختار مش وجهة مسموحة للنقل",
                "المراجعة السابقة خارج نطاق القائمة",
            ],
        ),
        (
            "missing_census",
            missing,
            false,
            vec![
                "قائمة الأقراص الحالية غير مؤكّدة",
                "المراجعة السابقة خارج نطاق القائمة",
            ],
        ),
        (
            "busy",
            busy,
            false,
            vec![
                "القائمة والمراجعة السابقة مخفية",
                "إلغاء المراجعة المحلية لا يوقف طلبًا جاريًا",
            ],
        ),
        (
            "unloaded",
            unloaded,
            false,
            vec!["قائمة البرامج والمجلدات لسه ما وصلتش"],
        ),
        (
            "usage",
            usage,
            false,
            vec![
                "مراجعة مؤشرات الاستخدام",
                "غياب السجل ليس دليلًا",
                "آخر استخدام مرصود قديم",
                "الاستخدام غير محدد",
                "حجم منطقي حسب تقدير المُثبّت",
            ],
        ),
        (
            "folders",
            folders,
            false,
            vec![
                "المجلدات الشخصية ومواقعها الحالية",
                r"C:\Synthetic\ليلى\Documents",
                r"G:\FaddaUserFolders\Documents",
                "ورد صفر في الجرد؛ لا يثبت أن المجلد فارغ",
                "ليس سجل نقل مؤكدًا",
            ],
        ),
        (
            "empty",
            empty,
            false,
            vec!["مفيش برامج متاحة للنقل في القائمة دي"],
        ),
    ] {
        let mut allowed = AppSubTab::ALL
            .into_iter()
            .map(SetAppSubTab)
            .collect::<Vec<_>>();
        if !state.apps_busy && state.drives_loaded && !state.drives_busy {
            allowed.extend(
                ["C", "D", "G"]
                    .into_iter()
                    .map(|d| SelectAppMoveTarget(d.into())),
            );
        }
        if review {
            allowed.extend([RequestMoveApp(0), RequestMoveApp(1), RequestMoveApp(2)]);
        }
        if state.pending_move_idx.is_some() && state.app_subtab == AppSubTab::Move {
            allowed.push(CancelMoveApp);
        }
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                let mut offset = 0.0;
                let mut words = vec![false; wanted.len()];
                let mut seen = Vec::new();
                let mut rail = None;
                let mut ordered = false;
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        51.0,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    assert_eq!(
                        *rail.get_or_insert(scene.sidebar.as_ref().unwrap().scroll_offset),
                        scene.sidebar.as_ref().unwrap().scroll_offset
                    );
                    assert!(content_keyboard_order(scene).is_empty()); // original AppMove has no scoped keyboard controls.
                    let cmds = transfer_content_commands(scene);
                    assert!(
                        cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "unmeasured {name} {percent} {width}"
                    );
                    assert!(!scene.hits.iter().any(|hit| matches!(
                        hit.action,
                        ConfirmMoveApp(_)
                            | RestoreApp(_)
                            | MovePersonalFolder(_)
                            | UninstallApp(_)
                            | RepairApp(_)
                            | RefreshApps
                            | ElevateAdmin
                    )));
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("complete AppMove text");
                            assert!(
                                style.full_wrap && run.utf16_count == text.encode_utf16().count()
                            );
                            assert!(
                                !text.contains("COMMAND_SECRET_SENTINEL")
                                    && !text.contains("REG_KEY_SENTINEL")
                                    && !text.contains("987654321")
                                    && !text.contains("999999999")
                            );
                            if matches!(
                                run.role,
                                TransferTextRole::AppMoveName
                                    | TransferTextRole::AppMovePath
                                    | TransferTextRole::AppMoveOrderedPath
                                    | TransferTextRole::AppMoveDrive
                                    | TransferTextRole::AppMoveExactBytes
                            ) {
                                assert!(!style.rtl);
                            }
                            if run.role == TransferTextRole::AppMoveOrderedPath {
                                assert!(run.line_count >= text.lines().count() as u32);
                            }
                            if name == "busy" || name == "unloaded" {
                                assert!(
                                    !text.contains("Studio Pro") && !text.contains("1234567 B")
                                );
                            }
                            if name == "ready" {
                                assert!(
                                    !text.contains(r"G:\FaddaApps\Studio: Variant")
                                        && text != r"G:\FaddaApps\Studio"
                                );
                            }
                            if cleaner_contains_exact(scene.content_viewport, *rect) {
                                for (i, want) in wanted.iter().enumerate() {
                                    words[i] |= text.contains(*want);
                                }
                                if name == "ready" {
                                    ordered |= run.role == TransferTextRole::AppMoveOrderedPath
                                        && text
                                            == &crate::transfer_text_flow::ordered_path_display(
                                                r"C:\Synthetic\ليلى\مريم\Studio",
                                            )
                                            .unwrap();
                                }
                            }
                        }
                    }
                    for hit in scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                    {
                        assert!(allowed.contains(&hit.action), "{name} {:?}", hit.action);
                        assert!(cleaner_contains_exact(scene.content_viewport, hit.rect));
                        if let RequestMoveApp(index) = &hit.action {
                            assert!(scene.appmove_review_matches(&state, *index));
                        }
                        if !seen.contains(&hit.action) {
                            seen.push(hit.action.clone());
                        }
                    }
                    if offset == scene.max_scroll {
                        break;
                    }
                    offset = (offset + 115.0).min(scene.max_scroll);
                }
                assert!(
                    words.iter().all(|v| *v),
                    "{name} {width} {percent} {words:?}"
                );
                if name == "ready" {
                    assert!(ordered);
                }
                assert!(
                    allowed.iter().all(|a| seen.contains(a)),
                    "{name} {width} {percent} {seen:?}"
                );
            }
        }
    }
}

#[test]
fn measured_appmove_failed_roles_stale_and_ambiguous_identity_withhold_review() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    let mut state = synthetic_appmove_state();
    for (role, stale) in [
        (Some(TransferTextRole::AppMoveScope), false),
        (Some(TransferTextRole::AppMovePath), false),
        (Some(TransferTextRole::AppMoveName), false),
        (Some(TransferTextRole::AppMoveStatus), false),
        (Some(TransferTextRole::AppMoveAction), false),
        (None, true),
    ] {
        let mut offset = 0.0;
        let mut fallback = false;
        loop {
            state.set_current_scroll(offset);
            let frame = NativeTransferFrame::build_with_sidebar_scroll(
                &mut native,
                &state,
                640.0,
                460.0,
                None,
                None,
                Some(scale),
                stale,
                0.0,
                role,
            );
            render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
            let scene = &frame.scene;
            assert!(!scene.hits.iter().any(|h| matches!(
                h.action,
                RequestMoveApp(_) | ConfirmMoveApp(_) | RestoreApp(_)
            )));
            if stale
                || role == Some(TransferTextRole::AppMoveScope)
                || role == Some(TransferTextRole::AppMoveStatus)
            {
                assert!(!scene
                    .hits
                    .iter()
                    .any(|h| matches!(h.action, SelectAppMoveTarget(_))));
            }
            fallback |= transfer_content_commands(scene)
                .iter()
                .any(|cmd| match cmd {
                    DrawCmd::Text { text, rect, .. }
                    | DrawCmd::MeasuredTransferText { text, rect, .. } => {
                        text.contains("غير متاح")
                            && scene.content_viewport.intersect(*rect).is_some()
                    }
                    _ => false,
                });
            if offset == scene.max_scroll {
                break;
            }
            offset = (offset + 125.0).min(scene.max_scroll);
        }
        assert!(fallback, "{role:?} {stale}");
    }
    // Duplicate ID or same case-insensitive path, inconsistent original
    // drive and running status never get review authority.
    let mut same_id = state.apps[0].clone();
    same_id.install_path = PathBuf::from(r"C:\Synthetic\Different");
    state.apps.push(same_id);
    let mut same_path = state.apps[1].clone();
    same_path.id = "duplicate-path".into();
    same_path.install_path = PathBuf::from(r"d:\synthetic\مشروع\studio pro");
    state.apps.push(same_path);
    state.apps[2].original_drive_letter = "D".into();
    let mut offset = 0.0;
    let mut seen = false;
    loop {
        state.set_current_scroll(offset);
        let frame = NativeTransferFrame::build_with_sidebar_scroll(
            &mut native,
            &state,
            640.0,
            460.0,
            None,
            None,
            Some(scale),
            false,
            0.0,
            None,
        );
        render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
        let scene = &frame.scene;
        assert!(!scene
            .hits
            .iter()
            .any(|h| matches!(h.action, RequestMoveApp(_))));
        seen|=transfer_content_commands(scene).iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,rect,..}if text.contains("هوية البرنامج أو مسار المصدر غير مؤكّدين")&&scene.content_viewport.intersect(*rect).is_some()));
        if offset == scene.max_scroll {
            break;
        }
        offset = (offset + 125.0).min(scene.max_scroll);
    }
    assert!(seen);
}

#[test]
fn measured_appmove_display_cap_and_current_index_identity_are_exact() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(150.0).unwrap();
    let mut state = synthetic_appmove_state();
    let template = state.apps[0].clone();
    state.apps = (0..201)
        .map(|i| fadda_mover::DetectedApp {
            id: format!("fixture-{i}"),
            name: format!("fixture-{i}"),
            install_path: PathBuf::from(format!(r"C:\Synthetic\fixture-{i}")),
            ..template.clone()
        })
        .collect();
    let frame = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        820.0,
        560.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
    let cmds = transfer_content_commands(&frame.scene);
    assert!(cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("المعروض: 200 من 201 عنصر")&&text.contains("حد العرض"))));
    assert!(!cmds.iter().any(
        |cmd| matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("fixture-200"))
    ));
    let rect = cmds
        .iter()
        .find_map(|cmd| match cmd {
            DrawCmd::MeasuredTransferText { text, rect, .. }
                if text == "راجع النقل: fixture-199" =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .unwrap();
    state.set_current_scroll(
        (frame.scene.scroll_offset + rect.y - 24.0).clamp(0.0, frame.scene.max_scroll),
    );
    let last = NativeTransferFrame::build_with_sidebar_scroll(
        &mut native,
        &state,
        820.0,
        560.0,
        None,
        None,
        Some(scale),
        false,
        0.0,
        None,
    );
    render_prepared_app_scene(&mut native, &wic, &last.scene, &last.runs).unwrap();
    assert!(last.scene.appmove_review_matches(&state, 199));
    assert!(!last.scene.appmove_review_matches(&state, 200));
    state.apps[199].size_bytes += 1;
    assert!(!last.scene.appmove_review_matches(&state, 199));
    assert!(!last
        .scene
        .hits
        .iter()
        .any(|h| matches!(h.action, RequestMoveApp(200) | ConfirmMoveApp(_))));
}

pub(super) fn synthetic_settings_readout() -> AppState {
    let mut state = AppState::new(
        r"G:\Synthetic\ليلى\مريم\FaddaData".into(),
        true,
        true,
        false,
    );
    state.tab = ActiveTab::Settings;
    state.quarantine_days = 7;
    state
}
pub(super) fn synthetic_protection_readout() -> AppState {
    use crate::state::UndeleteSubTab;
    let mut state = synthetic_settings_readout();
    state.tab = ActiveTab::Undelete;
    state.undelete_subtab = UndeleteSubTab::Protection;
    state.undelete_source_drive = "C".into();
    state.appmove_target_drive = "G".into();
    state
}
pub(super) fn synthetic_disk_health_readout() -> AppState {
    use crate::state::UndeleteSubTab;
    use fadda_undelete::{DiskHealthInfo, DiskHealthStatus};
    let mut state = synthetic_protection_readout();
    state.undelete_subtab = UndeleteSubTab::DiskHealth;
    state.apply_event(WorkerEvent::DiskHealthLoaded(vec![
        DiskHealthInfo {
            index: 0,
            device_path: r"\\.\SyntheticDrive0".into(),
            model: "Synthetic Unknown".into(),
            size_bytes: 0,
            status: DiskHealthStatus::Unavailable,
        },
        DiskHealthInfo {
            index: 1,
            device_path: r"\\.\SyntheticDrive1".into(),
            model: "Synthetic No Warning".into(),
            size_bytes: 1234567,
            status: DiskHealthStatus::NoWarning,
        },
        DiskHealthInfo {
            index: 2,
            device_path: r"\\.\SyntheticDrive2".into(),
            model: "وحدة صناعية تحذير".into(),
            size_bytes: 7654321,
            status: DiskHealthStatus::Warning,
        },
    ]));
    state
}

#[test]
fn measured_settings_protection_and_disk_health_readouts_are_truthful_reachable_and_have_no_write_hits(
) {
    use crate::state::{ThemeMode, UndeleteActivity, UndeleteSubTab};
    use fadda_undelete::{ByteBackupOutcome, VaultSnapshotSummary};
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let settings = synthetic_settings_readout();
    let mut elevated = settings.clone();
    elevated.is_elevated = true;
    elevated.refpack_enabled = false;
    elevated.live_query_opt_in = false;
    elevated.quarantine_days = 60;
    elevated.storage_root_display = r"C:\Synthetic\NotAllowed".into();
    let mut invalid = settings.clone();
    invalid.quarantine_days = 999;
    invalid.storage_root_display = String::new();
    let protection = synthetic_protection_readout();
    let mut vault = protection.clone();
    vault.undelete_activity = Some(UndeleteActivity::VaultSnapshot);
    vault.apply_event(WorkerEvent::VaultSnapshotDone(Ok(VaultSnapshotSummary {
        copied_files: 1,
        copied_bytes: 8,
        same_length_unverified_entries: 2,
        vault_dir: PathBuf::from(r"G:\Synthetic\PREVIOUS_VAULT_DIR_NOT_RETAINED"),
        message_ar: "اتنسخ 1 ملف للخزنة. اتخطّينا 2 عنصر موجود بنفس الحجم من غير مقارنة المحتوى."
            .into(),
    })));
    let mut image = protection.clone();
    image.undelete_activity = Some(UndeleteActivity::ByteBackup {
        source_drive: "D".into(),
    });
    image.apply_event(WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
        output_path: PathBuf::from(r"G:\Synthetic\صور خام\old-image.img"),
        bytes_imaged: 12345,
        sha256: "synthetic".into(),
        message_ar: "synthetic".into(),
    })));
    image.undelete_source_drive = "C".into();
    image.appmove_target_drive = "F".into();
    let mut zero = protection.clone();
    zero.undelete_activity = Some(UndeleteActivity::ByteBackup {
        source_drive: "D".into(),
    });
    zero.apply_event(WorkerEvent::ByteBackupDone(Ok(ByteBackupOutcome {
        output_path: PathBuf::from(r"G:\Synthetic\zero-image.img"),
        bytes_imaged: 0,
        sha256: "synthetic".into(),
        message_ar: "synthetic".into(),
    })));
    let mut error = image.clone();
    error.undelete_activity = Some(UndeleteActivity::ByteBackup {
        source_drive: "C".into(),
    });
    error.apply_event(WorkerEvent::ByteBackupDone(Err(
        "تفاصيل فشل صورة خام صناعية".into(),
    )));
    let mut pending_image = image.clone();
    pending_image.undelete_activity = Some(UndeleteActivity::ByteBackup {
        source_drive: "X".into(),
    });
    let mut pending_vault = vault.clone();
    pending_vault.undelete_activity = Some(UndeleteActivity::VaultSnapshot);
    let mut other = image.clone();
    other.undelete_activity = Some(UndeleteActivity::Scan {
        source_drive: "C".into(),
    });
    let health = synthetic_disk_health_readout();
    let mut missing_health = health.clone();
    missing_health.disk_health_loaded = false;
    let mut empty_health = health.clone();
    empty_health.apply_event(WorkerEvent::DiskHealthLoaded(vec![]));
    let mut pending_health = health.clone();
    pending_health.undelete_activity = Some(UndeleteActivity::DiskHealth);
    let mut other_health = health.clone();
    other_health.undelete_activity = Some(UndeleteActivity::VaultSnapshot);
    for (name, mut state, wanted, forbidden) in [
        (
            "settings",
            settings,
            vec![
                "مراجعة القيم الحالية فقط",
                "لا يثبت دعم حجم النص على مستوى ويندوز",
                "المرجع المحلي: مفعّل",
                "غير متاح في النسخة الحالية",
                "قيمة الإذن القديمة المعروضة: مفعّلة؛ ليست إثباتًا",
                "7 يوم",
                r"G:\Synthetic\ليلى\مريم\FaddaData",
                "حالة الصلاحيات: مستخدم قياسي",
                "Rust • Win32 + Direct2D + DirectWrite",
            ],
            vec!["التحقق من اسم المجلد فقط دون إرسال"],
        ),
        (
            "settings_elevated",
            elevated,
            vec![
                "المرجع المحلي: غير مفعّل",
                "قيمة الإذن القديمة المعروضة: غير مفعّلة",
                "60 يوم",
                r"C:\Synthetic\NotAllowed",
                "مسؤول النظام",
                "سياسة التخزين الحالية G: فقط",
            ],
            vec![],
        ),
        (
            "settings_invalid",
            invalid,
            vec![
                "999 يوم",
                "القيمة الحالية ليست من خيارات المدة المعتادة",
                "المسار غير متاح للعرض بدقة",
            ],
            vec![],
        ),
        (
            "protection",
            protection,
            vec![
                "الخزنة: نسخة محدودة",
                "16 MiB / file",
                "المستندات وسطح المكتب والصور",
                "بنفس الحجم من غير مقارنة المحتوى",
                "512 MiB (536870912 B)",
                "لا نعتبرها صورة كاملة",
                "حرف المصدر المختار حاليًا",
                "حرف الوجهة المقترح حاليًا",
                r"G:\Synthetic\ليلى\مريم\FaddaData\recovery_vault",
            ],
            vec!["مسار ملف الصورة الذي أبلغه المحرك"],
        ),
        (
            "vault",
            vault,
            vec![
                "اتنسخ 1 ملف للخزنة",
                "اتخطّينا 2 عنصر موجود بنفس الحجم من غير مقارنة المحتوى",
                "ليس إثباتًا لمكان نسخة سابقة",
            ],
            vec!["PREVIOUS_VAULT_DIR_NOT_RETAINED"],
        ),
        (
            "image",
            image,
            vec![
                "صورة خام جزئية من وحدة D: (12345 بايت)",
                "اكتمال المصدر مش متحقق منه",
                r"G:\Synthetic\صور خام\old-image.img",
                "مسار ملف الصورة الذي أبلغه المحرك",
                "ليس دليلًا على اكتمال الصورة",
                "حرف الوجهة المقترح حاليًا (ليس وجهة طلب سابق)",
            ],
            vec![],
        ),
        (
            "zero",
            zero,
            vec![
                "ما اتكتبش أي بايت من وحدة D: (0 بايت)",
                r"G:\Synthetic\zero-image.img",
                "ليس دليلًا على اكتمال الصورة",
            ],
            vec![],
        ),
        (
            "image_error",
            error,
            vec![
                "سبب تعذّر إنشاء الصورة كما وصل",
                "تفاصيل فشل صورة خام صناعية",
            ],
            vec!["old-image.img"],
        ),
        (
            "pending_image",
            pending_image,
            vec![
                "طلب إنشاء صورة خام جزئية قيد المعالجة",
                "حرف المصدر الثابت للطلب الجاري",
                "X:",
                "حرف الوجهة المرسَل مع الطلب غير محفوظ هنا",
                "الرسائل والاختيارات السابقة للحماية مخفية",
            ],
            vec!["old-image.img", "حرف الوجهة المقترح حاليًا", "12345 بايت"],
        ),
        (
            "pending_vault",
            pending_vault,
            vec![
                "طلب نسخ للخزنة قيد المعالجة",
                "مسارات المجلدات التي اختارها المحرك فعليًا مش محفوظة",
            ],
            vec!["اتنسخ 1 ملف للخزنة", "512 MiB"],
        ),
        (
            "other_protection",
            other,
            vec!["طلب آخر قيد المعالجة؛ لا نعتبره نسخًا للخزنة أو إنشاء صورة خام"],
            vec!["old-image.img", "طلب إنشاء صورة خام جزئية قيد المعالجة"],
        ),
        (
            "health",
            health,
            vec![
                "ظهر تحذير S.M.A.R.T. في 1 من 2 قراءة متاحة",
                "قراءات مش متاحة: 1",
                "Synthetic Unknown",
                "سعة الوحدة غير متاحة (مش صفرًا معروفًا)",
                "Synthetic No Warning",
                "1234567 B",
                "وحدة صناعية تحذير",
                "7654321 B",
                "مش ضمان للسلامة",
                "احفظ نسخة من بياناتك المهمة",
                r"\\.\SyntheticDrive2",
            ],
            vec![],
        ),
        (
            "missing_health",
            missing_health,
            vec!["لسه مفيش قراءة أقراص مؤكدة وصلت للعرض"],
            vec!["Synthetic No Warning"],
        ),
        (
            "empty_health",
            empty_health,
            vec!["مفيش قراءات أقراص للعرض؛ صحة الأقراص مش مؤكّدة"],
            vec!["Synthetic No Warning"],
        ),
        (
            "pending_health",
            pending_health,
            vec!["طلب قراءة مؤشرات الأقراص قيد المعالجة؛ القراءات القديمة مخفية"],
            vec!["Synthetic No Warning"],
        ),
        (
            "other_health",
            other_health,
            vec!["طلب آخر قيد المعالجة؛ لا نعتبره قراءة جديدة لصحة الأقراص"],
            vec!["Synthetic No Warning"],
        ),
    ] {
        let settings = state.tab == ActiveTab::Settings;
        let allowed = if settings {
            vec![]
        } else {
            UndeleteSubTab::ALL
                .into_iter()
                .map(SetUndeleteSubTab)
                .collect::<Vec<_>>()
        };
        for (width, height, theme) in [
            (820.0, 560.0, ThemeMode::Light),
            (640.0, 460.0, ThemeMode::Dark),
        ] {
            state.theme = theme;
            state.set_current_scroll(0.0);
            assert_default_scene_exact(&mut native, &state, width, height);
            let baseline = build_scene(&state, width, height, None, None);
            let keyboard = content_keyboard_order(&baseline)
                .into_iter()
                .filter(|a| allowed.contains(a))
                .collect::<Vec<_>>();
            for percent in [150.0, 225.0] {
                let scale = TextScale::from_percent(percent).unwrap();
                let mut offset = 0.0;
                let mut words = vec![false; wanted.len()];
                let mut seen = Vec::new();
                let mut rail = None;
                let mut theme_seen = false;
                let mut ordered = false;
                loop {
                    state.set_current_scroll(offset);
                    let frame = NativeTransferFrame::build_with_sidebar_scroll(
                        &mut native,
                        &state,
                        width,
                        height,
                        None,
                        None,
                        Some(scale),
                        false,
                        49.0,
                        None,
                    );
                    render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs)
                        .unwrap();
                    let scene = &frame.scene;
                    assert_eq!(
                        *rail.get_or_insert(scene.sidebar.as_ref().unwrap().scroll_offset),
                        scene.sidebar.as_ref().unwrap().scroll_offset
                    );
                    assert_eq!(content_keyboard_order(scene), keyboard);
                    assert!(!scene.hits.iter().any(|h| matches!(
                        h.action,
                        ToggleTheme
                            | ToggleRefpack
                            | ToggleLiveQuery
                            | SetQuarantineDays(_)
                            | ElevateAdmin
                            | RefreshDiskHealth
                            | RunVaultSnapshot
                            | RunByteBackup
                            | RunUndeleteRecover
                            | RunUndeleteQuick
                            | RunUndeleteDeep
                            | PickUndeleteFolder
                    )));
                    assert!(scene.cmds.iter().any(|cmd|matches!(cmd,DrawCmd::MeasuredTransferText{text,..}if text.contains("المظهر الحالي:")&&text.contains("(للقراءة فقط)"))));
                    let cmds = transfer_content_commands(scene);
                    assert!(
                        cmds.iter().all(|cmd| !matches!(cmd, DrawCmd::Text { .. })),
                        "unmeasured {name} {width} {percent}"
                    );
                    for cmd in cmds {
                        if let DrawCmd::MeasuredTransferText {
                            text, rect, style, ..
                        } = cmd
                        {
                            let run = matching_run(&frame.runs, text, *rect, *style)
                                .expect("complete readout native run");
                            assert!(
                                style.full_wrap && run.utf16_count == text.encode_utf16().count()
                            );
                            assert!(
                                !forbidden.iter().any(|needle| text.contains(*needle)),
                                "{name}: {text}"
                            );
                            if matches!(
                                run.role,
                                TransferTextRole::ReadoutPath
                                    | TransferTextRole::ReadoutOrderedPath
                                    | TransferTextRole::ReadoutValue
                                    | TransferTextRole::ReadoutDrive
                            ) {
                                assert!(!style.rtl);
                            }
                            if cleaner_contains_exact(scene.content_viewport, *rect) {
                                for (i, want) in wanted.iter().enumerate() {
                                    words[i] |= text.contains(*want);
                                }
                                if settings {
                                    theme_seen |= text
                                        == if theme.is_dark() {
                                            "المظهر الحالي: داكن"
                                        } else {
                                            "المظهر الحالي: فاتح"
                                        };
                                }
                                if name == "settings" {
                                    ordered |= run.role == TransferTextRole::ReadoutOrderedPath
                                        && text
                                            == &crate::transfer_text_flow::ordered_path_display(
                                                r"G:\Synthetic\ليلى\مريم\FaddaData",
                                            )
                                            .unwrap();
                                }
                            }
                            if run.role == TransferTextRole::ReadoutOrderedPath {
                                assert!(run.line_count >= text.lines().count() as u32);
                            }
                        }
                    }
                    for h in scene
                        .hits
                        .iter()
                        .filter(|h| scene.content_viewport.intersect(h.rect).is_some())
                    {
                        assert!(allowed.contains(&h.action), "{name} {:?}", h.action);
                        assert!(cleaner_contains_exact(scene.content_viewport, h.rect));
                        if !seen.contains(&h.action) {
                            seen.push(h.action.clone());
                        }
                    }
                    if offset == scene.max_scroll {
                        break;
                    }
                    offset = (offset + 100.0).min(scene.max_scroll);
                }
                assert!(
                    words.iter().all(|v| *v),
                    "{name} {width} {percent} {words:?}"
                );
                assert!(!settings || theme_seen);
                assert!(name != "settings" || ordered);
                assert!(allowed.iter().all(|a| seen.contains(a)), "{name} {seen:?}");
            }
        }
    }
}

#[test]
fn measured_settings_and_protection_failed_readout_or_stale_scale_never_gain_actions() {
    use UiAction::*;
    let (_com, mut native, wic) = headless();
    let scale = TextScale::from_percent(225.0).unwrap();
    for mut state in [
        synthetic_settings_readout(),
        synthetic_protection_readout(),
        synthetic_disk_health_readout(),
    ] {
        for (role, stale) in [
            (Some(TransferTextRole::ReadoutPath), false),
            (Some(TransferTextRole::ReadoutStatus), false),
            (None, true),
        ] {
            let mut offset = 0.0;
            let mut visible_warning = false;
            loop {
                state.set_current_scroll(offset);
                let frame = NativeTransferFrame::build_with_sidebar_scroll(
                    &mut native,
                    &state,
                    640.0,
                    460.0,
                    None,
                    None,
                    Some(scale),
                    stale,
                    0.0,
                    role,
                );
                render_prepared_app_scene(&mut native, &wic, &frame.scene, &frame.runs).unwrap();
                let scene = &frame.scene;
                assert!(!scene.hits.iter().any(|h| matches!(
                    h.action,
                    ToggleTheme
                        | ToggleRefpack
                        | ToggleLiveQuery
                        | SetQuarantineDays(_)
                        | ElevateAdmin
                        | RefreshDiskHealth
                        | RunVaultSnapshot
                        | RunByteBackup
                )));
                if stale {
                    assert!(scene.hits.is_empty());
                }
                for cmd in transfer_content_commands(scene) {
                    if let DrawCmd::Text { text, rect, .. }
                    | DrawCmd::MeasuredTransferText { text, rect, .. } = cmd
                    {
                        if scene.content_viewport.intersect(*rect).is_some() {
                            visible_warning |= text.contains("تعذّر عرض التفاصيل")
                                || text.contains("حجم النص غير مؤكّد");
                        }
                    }
                }
                if offset == scene.max_scroll {
                    break;
                }
                offset = (offset + 100.0).min(scene.max_scroll);
            }
            assert!(visible_warning, "{:?} {role:?} {stale}", state.tab);
        }
    }
}
