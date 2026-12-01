//! Pure-Rust Native Windows Desktop GUI (`egui` / `eframe`) for Fadda v1.8.
//!
//! Zero browser, zero website, zero CLI required for the end user:
//! - Tab 1: **التنظيف الآمن (Cleaner)** — Big Analyze + Delete Safe + Undo buttons + SAFE/REVIEW/AI list
//! - Tab 2: **نقل البرامج (AppMove — EaseUS replacement)** — Safe NTFS Junction moving with Denylist,
//!   honest space-freed preview, confirmation, and one-click Restore
//! - Tab 3: **استعادة الملفات (Undelete — Disk Drill replacement)** — Read-only NTFS Quick Scan (MFT)
//!   & Deep Scan (Carving), honest `$Bitmap` recoverability verdicts, and safe recovery to a different drive
//! - Tab 4: **الإعدادات والحماية (Settings)** — NetRef / Live Query toggles, HardGuard status, storage root (never C:)

use crate::arabic_rtl::shape_arabic_rtl as ar;
use crate::UiSummary;
use eframe::egui::{self, Color32, RichText, Rounding, Vec2};
use fadda_core::{drives::NativeDriveInfo, AnalyzedItem, FaddaSettings, VerdictTier};
use fadda_mover::{DetectedApp, MoveOutcome};
use fadda_undelete::{
    validate_recovery_destination, DeletedFileEntry, Recoverability, RecoveryOutcome,
    UndeleteScanReport,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const SURFACE: Color32 = Color32::from_rgb(245, 245, 247);
const INK: Color32 = Color32::from_rgb(24, 24, 27);
const BLUE: Color32 = Color32::from_rgb(0, 122, 255);

fn card() -> egui::Frame {
    egui::Frame::none()
        .fill(Color32::WHITE)
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(225, 225, 230)))
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(18.0))
}

/// A horizontal row must allocate its content height, not the whole remaining
/// viewport. The latter put the old toolbar in the middle of an empty window.
fn rtl_row<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
        content,
    )
    .inner
}

fn centered_rtl_row<R>(
    ui: &mut egui::Ui,
    width: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        let width = width.min(ui.available_width());
        ui.add_space(((ui.available_width() - width) * 0.5).max(0.0));
        ui.allocate_ui(Vec2::new(width, ui.spacing().interact_size.y), |ui| {
            rtl_row(ui, content)
        })
        .inner
    })
    .inner
}

fn content_card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.scope_builder(
                egui::UiBuilder::new().layout(egui::Layout::top_down(egui::Align::Max)),
                content,
            )
            .inner
        })
        .inner
}

// Diagnostic captures come from this application's own rendered framebuffer,
// never the user's screen. BMP avoids adding any image encoder/runtime.
fn save_framebuffer(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    let width = image.size[0] as u32;
    let height = image.size[1] as u32;
    let size = width * height * 4;
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"BM")?;
    file.write_all(&(54 + size).to_le_bytes())?;
    file.write_all(&[0; 4])?;
    file.write_all(&54u32.to_le_bytes())?;
    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&width.to_le_bytes())?;
    file.write_all(&height.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(&[0; 24])?;
    for row in image.pixels.chunks_exact(width as usize).rev() {
        for pixel in row {
            file.write_all(&[pixel.b(), pixel.g(), pixel.r(), 255])?;
        }
    }
    Ok(())
}

/// Backend interface connecting the native `egui/eframe` GUI to the real Rust engines.
pub trait DesktopGuiBackend {
    fn list_drives(&mut self) -> Vec<NativeDriveInfo>;
    fn storage_root_display(&self) -> String;
    fn on_analyze(&mut self, drive_letter: &str) -> (UiSummary, Vec<AnalyzedItem>);
    fn on_delete_safe(&mut self) -> String;
    fn on_undo(&mut self) -> String;
    fn settings(&mut self) -> &mut FaddaSettings;
    fn discover_apps(&mut self, drive_filter: Option<&str>) -> Vec<DetectedApp>;
    fn move_app(
        &mut self,
        source_path: &Path,
        app_name: &str,
        target_drive: &str,
    ) -> Result<MoveOutcome, String>;
    fn restore_app(&mut self, app_id: &str) -> Result<MoveOutcome, String>;
    fn undelete_quick_scan(&mut self, drive_letter: &str) -> Result<UndeleteScanReport, String>;
    fn undelete_deep_scan(&mut self, drive_letter: &str) -> Result<UndeleteScanReport, String>;
    fn undelete_recover(
        &mut self,
        entry: &DeletedFileEntry,
        dest_dir: &Path,
    ) -> Result<RecoveryOutcome, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Cleaner,
    AppMove,
    Undelete,
    Settings,
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn default_non_c_drive(drives: &[NativeDriveInfo], exclude: &str) -> String {
    for d in drives {
        if !d.letter.eq_ignore_ascii_case(exclude) && !d.letter.eq_ignore_ascii_case("C") {
            return d.letter.clone();
        }
    }
    for d in drives {
        if !d.letter.eq_ignore_ascii_case(exclude) {
            return d.letter.clone();
        }
    }
    if exclude.eq_ignore_ascii_case("G") {
        "D".into()
    } else {
        "G".into()
    }
}

struct FaddaDesktopApp {
    backend: Box<dyn DesktopGuiBackend>,
    tab: ActiveTab,
    drives: Vec<NativeDriveInfo>,

    // Cleaner state
    cleaner_drive: String,
    summary: Option<UiSummary>,
    analyzed_items: Vec<AnalyzedItem>,
    confirm_delete_open: bool,
    cleaner_status: String,
    cleaner_filter: u8,

    // AppMove state
    appmove_filter_drive: String,
    appmove_target_drive: String,
    apps: Vec<DetectedApp>,
    apps_loaded: bool,
    pending_move_idx: Option<usize>,
    appmove_status: String,
    appmove_last_outcome: Option<MoveOutcome>,

    // Undelete state
    undelete_source_drive: String,
    undelete_dest_dir: String,
    undelete_category_filter: String,
    undelete_report: Option<UndeleteScanReport>,
    selected_undelete_ids: HashSet<String>,
    undelete_status: String,
    undelete_outcomes: Vec<RecoveryOutcome>,
    capture_dir: Option<PathBuf>,
    capture_index: usize,
    capture_frames: u32,
    capture_requested: bool,
}

impl FaddaDesktopApp {
    fn new(cc: &eframe::CreationContext<'_>, mut backend: Box<dyn DesktopGuiBackend>) -> Self {
        configure_fonts_and_style(&cc.egui_ctx);
        let drives = backend.list_drives();
        let default_target = default_non_c_drive(&drives, "C");
        let default_recover_dir = format!("{default_target}:\\FaddaRecovered");

        Self {
            backend,
            tab: ActiveTab::Cleaner,
            drives,
            cleaner_drive: "C".into(),
            summary: None,
            analyzed_items: Vec::new(),
            confirm_delete_open: false,
            cleaner_status: "اضغط «حلّل» لفحص القرص بأمان (HardGuard + Rebuild Proof x2).".into(),
            cleaner_filter: 0,
            appmove_filter_drive: "ALL".into(),
            appmove_target_drive: default_target,
            apps: Vec::new(),
            apps_loaded: false,
            pending_move_idx: None,
            appmove_status:
                "اضغط «تحديث قائمة البرامج» لعرض البرامج المثبتة ونقلها عبر NTFS Junctions.".into(),
            appmove_last_outcome: None,
            undelete_source_drive: "C".into(),
            undelete_dest_dir: default_recover_dir,
            undelete_category_filter: "all".into(),
            undelete_report: None,
            selected_undelete_ids: HashSet::new(),
            undelete_status:
                "اختر القرص المصدر ومجلد الاستعادة على قرص آخر، ثم اضغط «مسح سريع (MFT)» أو «مسح عميق»."
                    .into(),
            undelete_outcomes: Vec::new(),
            capture_dir: std::env::var_os("FADDA_GUI_CAPTURE_DIR")
                .map(PathBuf::from)
                .filter(|p| !fadda_core::StorageRootResolver::is_c_drive(p)),
            capture_index: 0,
            capture_frames: 0,
            capture_requested: false,
        }
    }

    fn render_top_nav(&mut self, ui: &mut egui::Ui) {
        rtl_row(ui, |ui| {
            ui.label(
                RichText::new(ar("فضّي"))
                    .size(18.0)
                    .strong()
                    .color(Color32::from_rgb(15, 23, 42)),
            );
            ui.add_space(16.0);

            let tabs = [
                (ActiveTab::Cleaner, "تنظيف"),
                (ActiveTab::AppMove, "نقل البرامج"),
                (ActiveTab::Undelete, "استعادة الملفات"),
                (ActiveTab::Settings, "الإعدادات والحماية"),
            ];
            for (t, label) in tabs {
                let selected = self.tab == t;
                let btn =
                    egui::Button::new(RichText::new(ar(label)).size(14.0).color(if selected {
                        INK
                    } else {
                        Color32::from_rgb(30, 41, 59)
                    }))
                    .fill(if selected { Color32::WHITE } else { SURFACE })
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(105.0, 30.0));
                if ui.add(btn).clicked() {
                    self.tab = t;
                    if t == ActiveTab::AppMove && !self.apps_loaded {
                        self.apps = self.backend.discover_apps(None);
                        self.apps_loaded = true;
                    }
                }
            }
        });
    }

    fn render_drive_strip(&mut self, ui: &mut egui::Ui) {
        if self.drives.is_empty() {
            content_card(ui, |ui| {
                ui.colored_label(
                    Color32::from_rgb(170, 98, 0),
                    ar("تعذر قراءة الأقراص ضمن صلاحيات التشغيل الحالية."),
                );
                ui.label(
                    RichText::new(ar("لا توجد إحصاءات متاحة؛ لم يُنفّذ أي فحص أو تغيير للملفات."))
                        .size(12.0)
                        .weak(),
                );
                if ui.button(ar("إعادة قراءة الأقراص")).clicked() {
                    self.drives = self.backend.list_drives();
                }
            });
            return;
        }
        centered_rtl_row(ui, self.drives.len() as f32 * 122.0, |ui| {
            for drive in &self.drives {
                let active = self.cleaner_drive == drive.letter;
                let response = egui::Frame::none()
                    .fill(if active { Color32::WHITE } else { SURFACE })
                    .rounding(Rounding::same(9.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(88.0);
                        let selected = ui.selectable_label(active, format!("{}:", drive.letter));
                        ui.label(
                            RichText::new(format_bytes_human(drive.free_bytes))
                                .size(11.0)
                                .weak(),
                        );
                        let fraction = if drive.total_bytes == 0 {
                            0.0
                        } else {
                            drive.used_bytes as f32 / drive.total_bytes as f32
                        };
                        ui.add(
                            egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                                .desired_height(3.0)
                                .fill(if fraction > 0.88 {
                                    Color32::from_rgb(255, 59, 48)
                                } else {
                                    BLUE
                                }),
                        );
                        selected
                    });
                if response.inner.clicked() {
                    self.cleaner_drive = drive.letter.clone();
                    self.summary = None;
                    self.analyzed_items.clear();
                    self.confirm_delete_open = false;
                    self.cleaner_status = "اضغط «حلّل» لفحص القرص المختار.".into();
                }
            }
        });
    }

    fn render_cleaner_tab(&mut self, ui: &mut egui::Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(ar("قابل للتحرير")).size(12.0).weak());
                let total = self
                    .summary
                    .as_ref()
                    .map(|s| format_bytes_human(s.safe_bytes))
                    .unwrap_or_else(|| "—".into());
                ui.label(RichText::new(total).size(46.0).strong().color(INK));
                ui.label(
                    RichText::new(ar(&format!("القرص {}:", self.cleaner_drive)))
                        .size(12.0)
                        .weak(),
                );
                ui.add_space(12.0);
            });
            centered_rtl_row(ui, 350.0, |ui| {
                let analyze_btn = egui::Button::new(RichText::new(ar("حلّل")).size(14.0).color(INK))
                    .fill(SURFACE)
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(100.0, 34.0));
                if ui
                    .add_enabled(!self.drives.is_empty(), analyze_btn)
                    .clicked()
                {
                    let (sum, items) = self.backend.on_analyze(&self.cleaner_drive);
                    self.cleaner_status = sum.headline_ar();
                    self.summary = Some(sum);
                    self.analyzed_items = items;
                    self.confirm_delete_open = false;
                }

                let safe_count = self.summary.as_ref().map(|s| s.safe_count).unwrap_or(0);
                let delete_btn = egui::Button::new(
                    RichText::new(ar("امسح الآمن"))
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if safe_count > 0 {
                    BLUE
                } else {
                    Color32::from_rgb(148, 163, 184)
                })
                .rounding(Rounding::same(8.0))
                .min_size(Vec2::new(130.0, 34.0));
                if ui.add_enabled(safe_count > 0, delete_btn).clicked() {
                    self.confirm_delete_open = true;
                }

                let undo_btn = egui::Button::new(RichText::new(ar("تراجع")).size(14.0))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(85.0, 34.0));
                if ui.add(undo_btn).clicked() {
                    self.cleaner_status = self.backend.on_undo();
                    self.drives = self.backend.list_drives();
                }
            });
            ui.add_space(12.0);
        });

        ui.add_space(8.0);
        content_card(ui, |ui| {
            ui.label(RichText::new(ar(&self.cleaner_status)).size(15.0).strong());
            if let Some(ref s) = self.summary {
                ui.horizontal_wrapped(|ui| {
                    ui.label(ar(&format!(
                        "آمن (SAFE): {} ({} عنصر)",
                        format_bytes_human(s.safe_bytes),
                        s.safe_count
                    )));
                    ui.separator();
                    ui.label(ar(&format!(
                        "للمراجعة (REVIEW): {} ({} عنصر)",
                        format_bytes_human(s.review_bytes),
                        s.review_count
                    )));
                    ui.separator();
                    ui.label(ar(&format!(
                        "بالذكاء الاصطناعي (AI): {} ({} عنصر)",
                        format_bytes_human(s.ai_bytes),
                        s.ai_count
                    )));
                    ui.separator();
                    ui.label(ar(&format!(
                        "الزمن: {} ms ({})",
                        s.elapsed_ms,
                        if s.warm_path { "Warm USN" } else { "Cold Scan" }
                    )));
                });
                if let Some(ref n) = s.low_disk_notice_ar {
                    ui.colored_label(Color32::from_rgb(180, 83, 9), ar(n));
                }
                if let Some(ref n) = s.completeness_notice_ar {
                    ui.colored_label(Color32::from_rgb(30, 64, 175), ar(n));
                }
                if let Some(ref n) = s.fallback_notice_ar {
                    ui.colored_label(Color32::from_rgb(100, 116, 139), ar(n));
                }
            }
        });

        if self.confirm_delete_open {
            if let Some(ref s) = self.summary {
                ui.add_space(6.0);
                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgb(254, 242, 242))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(ar(&format!(
                                "تأكيد الحذف الآمن: سيتم نقل {} عنصر ({}) إلى حجر 30 يوم (يمكن التراجع بضغطة Undo). هل تريد المتابعة؟",
                                s.safe_count,
                                format_bytes_human(s.safe_bytes)
                            )))
                            .strong()
                            .color(Color32::from_rgb(153, 27, 27)),
                        );
                        rtl_row(ui, |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(ar("نعم، امسح الآمن الآن"))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(220, 38, 38)),
                                )
                                .clicked()
                            {
                                self.cleaner_status = self.backend.on_delete_safe();
                                self.confirm_delete_open = false;
                                self.drives = self.backend.list_drives();
                            }
                            if ui.button(ar("إلغاء")).clicked() {
                                self.confirm_delete_open = false;
                            }
                        });
                    });
            }
        }

        ui.add_space(8.0);
        centered_rtl_row(ui, 300.0, |ui| {
            for (filter, label) in [(0, "الكل"), (1, "آمن"), (2, "مراجعة"), (3, "محمي")]
            {
                ui.selectable_value(&mut self.cleaner_filter, filter, ar(label));
            }
        });
        ui.add_space(8.0);
        if self.analyzed_items.is_empty() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    ui.label(
                        RichText::new(ar(if self.summary.is_some() {
                            "لا توجد عناصر في نتيجة الفحص"
                        } else {
                            "لم يُحلَّل بعد"
                        }))
                        .size(18.0)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(ar("الفحص لا يحذف أي ملف. ستراجع النتائج قبل تأكيد المسح."))
                            .weak(),
                    );
                    ui.add_space(30.0);
                });
            });
        }
        egui::ScrollArea::vertical()
            .id_salt("cleaner_items_scroll")
            .show(ui, |ui| {
                for item in &self.analyzed_items {
                    let show = match self.cleaner_filter {
                        1 => matches!(item.tier, VerdictTier::Safe),
                        2 => matches!(item.tier, VerdictTier::Review | VerdictTier::FoundByAi),
                        3 => matches!(item.tier, VerdictTier::ProtectedOrUnknown),
                        _ => true,
                    };
                    if !show {
                        continue;
                    }
                    let (badge, color) = match item.tier {
                        VerdictTier::Safe => ("SAFE", Color32::from_rgb(22, 163, 74)),
                        VerdictTier::Review => ("REVIEW", Color32::from_rgb(217, 119, 6)),
                        VerdictTier::FoundByAi => ("AI-REVIEW", Color32::from_rgb(37, 99, 235)),
                        VerdictTier::ProtectedOrUnknown => {
                            ("PROTECTED", Color32::from_rgb(100, 116, 139))
                        }
                    };
                    card().show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(color, RichText::new(format!("[{badge}]")).strong());
                            ui.label(RichText::new(format_bytes_human(item.size_bytes)).strong());
                            ui.label(item.path.to_string_lossy().as_ref());
                        });
                        ui.label(
                            RichText::new(ar(&item.reason_ar))
                                .size(12.5)
                                .color(Color32::from_rgb(71, 85, 105)),
                        );
                    });
                }
            });
    }

    fn render_appmove_tab(&mut self, ui: &mut egui::Ui) {
        rtl_row(ui, |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(ar("تحديث قائمة البرامج"))
                            .size(14.0)
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(37, 99, 235))
                    .min_size(Vec2::new(150.0, 34.0)),
                )
                .clicked()
            {
                let filter = if self.appmove_filter_drive == "ALL" {
                    None
                } else {
                    Some(self.appmove_filter_drive.as_str())
                };
                self.apps = self.backend.discover_apps(filter);
                self.apps_loaded = true;
                self.pending_move_idx = None;
                self.appmove_status = format!("تم العثور على {} برنامج/مجلد.", self.apps.len());
            }

            ui.add_space(8.0);
            ui.label(ar("القرص الهدف للنقل:"));
            egui::ComboBox::from_id_salt("appmove_target_combo")
                .selected_text(format!("{}:", self.appmove_target_drive))
                .show_ui(ui, |ui| {
                    for d in &self.drives {
                        ui.selectable_value(
                            &mut self.appmove_target_drive,
                            d.letter.clone(),
                            ar(&format!(
                                "{}: ({} متاح)",
                                d.letter,
                                format_bytes_human(d.free_bytes)
                            )),
                        );
                    }
                });
        });

        ui.add_space(6.0);
        content_card(ui, |ui| {
            ui.label(RichText::new(ar(&self.appmove_status)).strong());
            if let Some(ref out) = self.appmove_last_outcome {
                ui.label(ar(&format!(
                    "المساحة المحررة: {} | المسار الجديد: {}",
                    format_bytes_human(out.moved_bytes),
                    out.destination_path
                )));
                for st in &out.steps {
                    ui.label(ar(&format!(
                        "  - [{}] {} ({} ms)",
                        st.status, st.label_ar, st.duration_ms
                    )));
                }
            }
        });
        if self.apps.is_empty() {
            ui.add_space(12.0);
            content_card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new(ar(if self.apps_loaded {
                            "لا توجد برامج متاحة ضمن صلاحيات التشغيل الحالية"
                        } else {
                            "لم تُحمّل قائمة البرامج بعد"
                        }))
                        .size(18.0)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(ar(
                            "تحديث القائمة للقراءة فقط؛ النقل لا يبدأ دون تأكيد صريح.",
                        ))
                        .weak(),
                    );
                    ui.add_space(28.0);
                });
            });
        }

        // Pre-move confirmation panel with honest size & source -> destination preview
        if let Some(idx) = self.pending_move_idx {
            if let Some(app) = self.apps.get(idx).cloned() {
                ui.add_space(6.0);
                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgb(239, 246, 255))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(ar(&format!(
                                "تأكيد النقل الآمن (NTFS Junction): «{}» | الحجم الحقيقي: {} | من {}: إلى {}: | المساحة التي سيستفيد بها {}:: {}",
                                app.name,
                                format_bytes_human(app.size_bytes),
                                app.drive_letter,
                                self.appmove_target_drive,
                                app.drive_letter,
                                format_bytes_human(app.size_bytes)
                            )))
                            .strong()
                            .color(Color32::from_rgb(30, 58, 138)),
                        );
                        rtl_row(ui, |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(ar("تأكيد النقل الآن")).color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(22, 163, 74)),
                                )
                                .clicked()
                            {
                                match self.backend.move_app(
                                    &app.install_path,
                                    &app.name,
                                    &self.appmove_target_drive,
                                ) {
                                    Ok(out) => {
                                        self.appmove_status = out.message_ar.clone();
                                        self.appmove_last_outcome = Some(out);
                                        self.apps = self.backend.discover_apps(None);
                                        self.drives = self.backend.list_drives();
                                    }
                                    Err(e) => {
                                        self.appmove_status = format!("تعذر النقل: {e}");
                                    }
                                }
                                self.pending_move_idx = None;
                            }
                            if ui.button(ar("إلغاء")).clicked() {
                                self.pending_move_idx = None;
                            }
                        });
                    });
            }
        }

        ui.add_space(6.0);
        let mut restore_id: Option<String> = None;
        let mut request_move_idx: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("appmove_list_scroll")
            .show(ui, |ui| {
                for (i, app) in self.apps.iter().enumerate() {
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(ar(&app.name)).size(15.0).strong());
                            ui.label(ar(&format!(
                                "({}) | القرص {}: | {}",
                                format_bytes_human(app.size_bytes),
                                app.drive_letter,
                                app.install_path.display()
                            )));
                        });
                        ui.horizontal_wrapped(|ui| {
                            if app.is_moved {
                                ui.colored_label(
                                    Color32::from_rgb(22, 163, 74),
                                    ar(&format!(
                                        "منقول بـ NTFS Junction {}",
                                        if app.junction_active {
                                            "(نشط)"
                                        } else {
                                            "(غير نشط)"
                                        }
                                    )),
                                );
                                if ui.button(ar("إرجاع للقرص الأصلي (Restore)")).clicked()
                                {
                                    restore_id = Some(app.id.clone());
                                }
                            } else if !app.is_movable {
                                ui.colored_label(
                                    Color32::from_rgb(185, 28, 28),
                                    ar(app
                                        .block_reason_ar
                                        .as_deref()
                                        .unwrap_or("ممنوع نقله حسب قائمة الحماية (Denylist)")),
                                );
                            } else if app
                                .drive_letter
                                .eq_ignore_ascii_case(&self.appmove_target_drive)
                            {
                                ui.colored_label(
                                    Color32::from_rgb(100, 116, 139),
                                    ar("موجود بالفعل على القرص الهدف — اختر قرصاً آخر"),
                                );
                            } else if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(ar(&format!(
                                            "نقل إلى {}: (يوفر {})",
                                            self.appmove_target_drive,
                                            format_bytes_human(app.size_bytes)
                                        )))
                                        .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(37, 99, 235)),
                                )
                                .clicked()
                            {
                                request_move_idx = Some(i);
                            }
                        });
                    });
                }
            });

        if let Some(idx) = request_move_idx {
            self.pending_move_idx = Some(idx);
        }
        if let Some(id) = restore_id {
            match self.backend.restore_app(&id) {
                Ok(out) => {
                    self.appmove_status = out.message_ar.clone();
                    self.appmove_last_outcome = Some(out);
                    self.apps = self.backend.discover_apps(None);
                    self.drives = self.backend.list_drives();
                }
                Err(e) => {
                    self.appmove_status = format!("فشل الاستعادة: {e}");
                }
            }
        }
    }

    fn render_undelete_tab(&mut self, ui: &mut egui::Ui) {
        rtl_row(ui, |ui| {
            ui.label(RichText::new(ar("القرص المصدر (قراءة فقط):")).strong());
            egui::ComboBox::from_id_salt("undelete_src_combo")
                .selected_text(format!("{}:", self.undelete_source_drive))
                .show_ui(ui, |ui| {
                    for d in &self.drives {
                        ui.selectable_value(
                            &mut self.undelete_source_drive,
                            d.letter.clone(),
                            format!("{}: ({})", d.letter, format_bytes_human(d.total_bytes)),
                        );
                    }
                });

            ui.add_space(8.0);
            ui.label(RichText::new(ar("مجلد الاستعادة (قرص مختلف):")).strong());
            ui.add(egui::TextEdit::singleline(&mut self.undelete_dest_dir).desired_width(220.0));
        });

        let dest_check = validate_recovery_destination(
            &self.undelete_source_drive,
            Path::new(&self.undelete_dest_dir),
        );
        if let Err(ref msg) = dest_check {
            ui.colored_label(Color32::from_rgb(185, 28, 28), ar(msg));
        }

        ui.add_space(6.0);
        rtl_row(ui, |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(ar("مسح سريع (NTFS MFT)"))
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(37, 99, 235))
                    .min_size(Vec2::new(180.0, 36.0)),
                )
                .clicked()
            {
                match self
                    .backend
                    .undelete_quick_scan(&self.undelete_source_drive)
                {
                    Ok(rep) => {
                        self.undelete_status = format!(
                            "مسح MFT السريع: {} قابل للاستعادة | {} جزئي | {} غير قابل للاستعادة ({} ms)",
                            rep.recoverable_count,
                            rep.partial_count,
                            rep.unrecoverable_count,
                            rep.elapsed_ms
                        );
                        self.selected_undelete_ids.clear();
                        self.undelete_report = Some(rep);
                    }
                    Err(e) => {
                        self.undelete_status = e;
                    }
                }
            }

            if ui
                .add(
                    egui::Button::new(
                        RichText::new(ar("مسح عميق (Deep Carving)"))
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(124, 58, 237))
                    .min_size(Vec2::new(190.0, 36.0)),
                )
                .clicked()
            {
                match self.backend.undelete_deep_scan(&self.undelete_source_drive) {
                    Ok(rep) => {
                        self.undelete_status = format!(
                            "المسح العميق: تم العثور على {} ملف في الكلاسترات الفارغة ({} ms)",
                            rep.recoverable_count, rep.elapsed_ms
                        );
                        self.selected_undelete_ids.clear();
                        self.undelete_report = Some(rep);
                    }
                    Err(e) => {
                        self.undelete_status = e;
                    }
                }
            }

            let can_recover = dest_check.is_ok() && !self.selected_undelete_ids.is_empty();
            if ui
                .add_enabled(
                    can_recover,
                    egui::Button::new(
                        RichText::new(ar(&format!(
                            "استعادة المحدد ({})",
                            self.selected_undelete_ids.len()
                        )))
                        .size(15.0)
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(if can_recover {
                        Color32::from_rgb(22, 163, 74)
                    } else {
                        Color32::from_rgb(148, 163, 184)
                    })
                    .min_size(Vec2::new(165.0, 36.0)),
                )
                .clicked()
            {
                let dest = PathBuf::from(&self.undelete_dest_dir);
                let to_recover: Vec<DeletedFileEntry> = self
                    .undelete_report
                    .as_ref()
                    .map(|r| {
                        r.files
                            .iter()
                            .filter(|f| self.selected_undelete_ids.contains(&f.id))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                let mut ok_cnt = 0usize;
                let mut fail_msgs = Vec::new();
                self.undelete_outcomes.clear();
                for entry in &to_recover {
                    match self.backend.undelete_recover(entry, &dest) {
                        Ok(out) => {
                            ok_cnt += 1;
                            self.undelete_outcomes.push(out);
                        }
                        Err(e) => fail_msgs.push(e),
                    }
                }
                if fail_msgs.is_empty() {
                    self.undelete_status =
                        format!("تمت استعادة {} ملف بنجاح إلى {}!", ok_cnt, dest.display());
                } else {
                    self.undelete_status = format!(
                        "تمت استعادة {} ملف، وفشل {}: {}",
                        ok_cnt,
                        fail_msgs.len(),
                        fail_msgs.join(" | ")
                    );
                }
            }
        });

        ui.add_space(6.0);
        content_card(ui, |ui| {
            ui.label(RichText::new(ar(&self.undelete_status)).strong());
            if let Some(ref rep) = self.undelete_report {
                ui.label(
                    RichText::new(ar(&rep.scope_note_ar))
                        .size(12.0)
                        .color(Color32::from_rgb(71, 85, 105)),
                );
            }
            for out in &self.undelete_outcomes {
                ui.colored_label(
                    Color32::from_rgb(22, 163, 74),
                    ar(&format!(
                        "✔ {} | SHA-256: {}...",
                        out.message_ar,
                        &out.sha256[..out.sha256.len().min(16)]
                    )),
                );
            }
        });
        if self.undelete_report.is_none() {
            ui.add_space(12.0);
            content_card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new(ar("لم يبدأ فحص الملفات المحذوفة"))
                            .size(18.0)
                            .strong(),
                    );
                    ui.label(
                        RichText::new(ar(
                            "اختر قرص المصدر ونوع الفحص. قراءة NTFS الخام تحتاج صلاحية المسؤول.",
                        ))
                        .weak(),
                    );
                    ui.add_space(28.0);
                });
            });
        }

        if let Some(ref rep) = self.undelete_report {
            rtl_row(ui, |ui| {
                ui.label(ar("تصفية النوع:"));
                for (val, label) in [
                    ("all", "الكل"),
                    ("image", "صور"),
                    ("document", "مستندات"),
                    ("video", "فيديو"),
                    ("archive", "أرشيف"),
                    ("program", "برامج"),
                ] {
                    ui.selectable_value(&mut self.undelete_category_filter, val.into(), ar(label));
                }
            });

            egui::ScrollArea::vertical()
                .id_salt("undelete_list_scroll")
                .show(ui, |ui| {
                    for f in &rep.files {
                        if self.undelete_category_filter != "all"
                            && f.category != self.undelete_category_filter
                        {
                            continue;
                        }
                        let selectable = f.recoverability != Recoverability::Unrecoverable;
                        let mut checked = self.selected_undelete_ids.contains(&f.id);
                        let badge_color = match f.recoverability {
                            Recoverability::Recoverable => Color32::from_rgb(22, 163, 74),
                            Recoverability::PartiallyOverwritten => Color32::from_rgb(217, 119, 6),
                            Recoverability::Unrecoverable => Color32::from_rgb(185, 28, 28),
                        };
                        ui.group(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(selectable, egui::Checkbox::new(&mut checked, ""))
                                    .changed()
                                {
                                    if checked {
                                        self.selected_undelete_ids.insert(f.id.clone());
                                    } else {
                                        self.selected_undelete_ids.remove(&f.id);
                                    }
                                }
                                ui.label(RichText::new(ar(&f.name)).strong());
                                ui.label(format_bytes_human(f.size_bytes));
                                ui.colored_label(
                                    badge_color,
                                    RichText::new(ar(f.recoverability.label_ar())).strong(),
                                );
                            });
                            if let Some(ref p) = f.original_path {
                                ui.label(
                                    RichText::new(p)
                                        .size(12.0)
                                        .color(Color32::from_rgb(51, 65, 85)),
                                );
                            }
                            ui.label(
                                RichText::new(ar(&f.note_ar))
                                    .size(11.5)
                                    .color(Color32::from_rgb(100, 116, 139)),
                            );
                        });
                    }
                });
        }
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        let storage_disp = self.backend.storage_root_display();
        let settings = self.backend.settings();
        content_card(ui, |ui| {
            ui.label(
                RichText::new(ar("إعدادات Fadda v1.8 والحماية"))
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(ar(&format!(
                "مجلد بيانات Fadda (ممنوع على C:): {storage_disp}"
            )));
            ui.checkbox(
                &mut settings.refpack_enabled,
                ar("تفعيل حزمة المرجع الموقّعة (Ed25519 Signed Reference Pack)"),
            );
            ui.checkbox(
                &mut settings.live_query_opt_in,
                ar("السماح بالاستعلام السحابي المجهول (بدون إرسال أي مسار أو اسم مستخدم)"),
            );
            ui.add_space(6.0);
            ui.label(ar("• HardGuard + Rebuild Proof x2 (عند التحليل وعند الحذف) مفعّلة دائماً ولا يمكن تعطيلها."));
            ui.label(ar("• استعادة الملفات المحذوفة تعمل للقراءة فقط على القرص المصدر وترفض الاستعادة على نفس القرص."));
            ui.label(ar("• نقل البرامج يستخدم NTFS Directory Junctions مع تحقق بعد النقل وتراجع تلقائي عند أي فشل."));
        });
    }

    fn render_content(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.set_max_width(1000.0);
            ui.scope_builder(
                egui::UiBuilder::new().layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    if self.tab == ActiveTab::Cleaner {
                        self.render_drive_strip(ui);
                        ui.add_space(18.0);
                    }
                    match self.tab {
                        ActiveTab::Cleaner => self.render_cleaner_tab(ui),
                        ActiveTab::AppMove => self.render_appmove_tab(ui),
                        ActiveTab::Undelete => self.render_undelete_tab(ui),
                        ActiveTab::Settings => self.render_settings_tab(ui),
                    }
                },
            );
        });
    }
}

impl eframe::App for FaddaDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(dir) = self.capture_dir.clone() {
            let image = ctx.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = image {
                let names = ["cleaner", "appmove", "undelete", "settings"];
                let result = std::fs::create_dir_all(&dir).and_then(|()| {
                    save_framebuffer(
                        &dir.join(format!("native-{}.bmp", names[self.capture_index])),
                        &image,
                    )
                });
                if let Err(error) = result {
                    let _ = std::fs::write(dir.join("capture-error.txt"), error.to_string());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.capture_index += 1;
                self.capture_frames = 0;
                self.capture_requested = false;
                if self.capture_index == names.len() {
                    let _ = std::fs::write(dir.join("capture-complete.txt"), "Captured four native Rust tabs; no actions executed, no browser or HTTP UI used.");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.tab = [
                    ActiveTab::Cleaner,
                    ActiveTab::AppMove,
                    ActiveTab::Undelete,
                    ActiveTab::Settings,
                ][self.capture_index];
            }
        }
        egui::TopBottomPanel::top("fadda_top_nav")
            .frame(
                egui::Frame::none()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                self.render_top_nav(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("native_page_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.render_content(ui));
            });
        if self.capture_dir.is_some() {
            self.capture_frames += 1;
            if self.capture_frames >= 5 && !self.capture_requested {
                self.capture_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            ctx.request_repaint();
        }
    }
}

fn configure_fonts_and_style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|style| {
        style.visuals.panel_fill = SURFACE;
        style.visuals.window_fill = Color32::WHITE;
        style.visuals.override_text_color = Some(INK);
        style.visuals.selection.bg_fill = Color32::from_rgb(220, 237, 255);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, BLUE);
        style.visuals.widgets.inactive.rounding = Rounding::same(8.0);
        style.visuals.widgets.hovered.rounding = Rounding::same(8.0);
        style.visuals.widgets.active.rounding = Rounding::same(8.0);
        style.spacing.item_spacing = Vec2::new(8.0, 10.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
    });
    let mut fonts = egui::FontDefinitions::default();
    // On Windows, load a system font that supports Arabic glyphs crisply
    for candidate in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(candidate) {
            fonts
                .font_data
                .insert("windows_arabic".into(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "windows_arabic".into());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("windows_arabic".into());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// Launches the pure-Rust native desktop GUI window (`egui/eframe`).
pub fn run_desktop_gui(backend: Box<dyn DesktopGuiBackend>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1140.0, 760.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("فضّي — Fadda"),
        ..Default::default()
    };
    eframe::run_native(
        "Fadda v1.8",
        options,
        Box::new(move |cc| Ok(Box::new(FaddaDesktopApp::new(cc, backend)))),
    )
    .map_err(|e| format!("تعذر تشغيل واجهة سطح المكتب الأصلية (egui/eframe): {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_toolbar_uses_content_height_not_entire_viewport() {
        for (width, height) in [(820.0, 560.0), (1140.0, 760.0)] {
            let ctx = egui::Context::default();
            let mut bounds = egui::Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, height),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        bounds = rtl_row(ui, |ui| {
                            ui.button("Analyze").on_hover_text("Native Rust control");
                            ui.button("Delete Safe")
                                .on_hover_text("Native Rust control");
                            ui.min_rect()
                        });
                    });
                },
            );
            assert!(
                bounds.height() < 80.0,
                "toolbar consumed viewport: {bounds:?}"
            );
            assert!(
                bounds.top() < 40.0,
                "toolbar was vertically centered: {bounds:?}"
            );
        }
    }

    #[test]
    fn framebuffer_bmp_has_valid_header_and_pixel_order() {
        let image = egui::ColorImage::new([2, 1], Color32::from_rgb(12, 34, 56));
        let path =
            std::env::temp_dir().join(format!("fadda-framebuffer-{}.bmp", std::process::id()));
        save_framebuffer(&path, &image).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(bytes.len(), 54 + 2 * 4);
        assert_eq!(&bytes[54..58], &[56, 34, 12, 255]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn format_bytes_human_scales_cleanly() {
        assert_eq!(format_bytes_human(512), "512 B");
        assert_eq!(format_bytes_human(2048), "2.0 KB");
        assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes_human(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn default_non_c_drive_never_picks_c_when_another_drive_exists() {
        let drives = vec![
            NativeDriveInfo {
                letter: "C".into(),
                label: "Windows".into(),
                drive_type: "ssd".into(),
                filesystem: "NTFS".into(),
                total_bytes: 128_000_000_000,
                free_bytes: 9_000_000,
                used_bytes: 127_991_000_000,
                is_system_drive: true,
            },
            NativeDriveInfo {
                letter: "G".into(),
                label: "Data".into(),
                drive_type: "hdd".into(),
                filesystem: "NTFS".into(),
                total_bytes: 1_000_000_000_000,
                free_bytes: 600_000_000_000,
                used_bytes: 400_000_000_000,
                is_system_drive: false,
            },
        ];
        assert_eq!(default_non_c_drive(&drives, "C"), "G");
    }
}
