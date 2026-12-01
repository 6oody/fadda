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
        }
    }

    fn render_top_nav(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(ar("فضّي — Fadda v1.8"))
                    .size(20.0)
                    .strong()
                    .color(Color32::from_rgb(15, 23, 42)),
            );
            ui.add_space(16.0);

            let tabs = [
                (ActiveTab::Cleaner, "1. التنظيف الآمن (Cleaner)"),
                (ActiveTab::AppMove, "2. نقل البرامج (AppMove)"),
                (ActiveTab::Undelete, "3. استعادة الملفات (Undelete)"),
                (ActiveTab::Settings, "4. الإعدادات والحماية"),
            ];
            for (t, label) in tabs {
                let selected = self.tab == t;
                let btn =
                    egui::Button::new(RichText::new(ar(label)).size(14.0).color(if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(30, 41, 59)
                    }))
                    .fill(if selected {
                        Color32::from_rgb(37, 99, 235)
                    } else {
                        Color32::from_rgb(226, 232, 240)
                    })
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(150.0, 34.0));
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

    fn render_cleaner_tab(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(ar("القرص:")).strong());
            egui::ComboBox::from_id_salt("cleaner_drive_combo")
                .selected_text(format!("{}:", self.cleaner_drive))
                .show_ui(ui, |ui| {
                    for d in &self.drives {
                        let label = ar(&format!(
                            "{}: ({} متاح / {} إجمالي)",
                            d.letter,
                            format_bytes_human(d.free_bytes),
                            format_bytes_human(d.total_bytes)
                        ));
                        ui.selectable_value(&mut self.cleaner_drive, d.letter.clone(), label);
                    }
                });

            ui.add_space(12.0);
            let analyze_btn = egui::Button::new(
                RichText::new(ar("حلّل الآن (Analyze)"))
                    .size(16.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(37, 99, 235))
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(170.0, 40.0));
            if ui.add(analyze_btn).clicked() {
                let (sum, items) = self.backend.on_analyze(&self.cleaner_drive);
                self.cleaner_status = sum.headline_ar();
                self.summary = Some(sum);
                self.analyzed_items = items;
                self.confirm_delete_open = false;
            }

            let safe_count = self.summary.as_ref().map(|s| s.safe_count).unwrap_or(0);
            let delete_btn = egui::Button::new(
                RichText::new(ar("امسح الآمن (Delete Safe)"))
                    .size(16.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(if safe_count > 0 {
                Color32::from_rgb(220, 38, 38)
            } else {
                Color32::from_rgb(148, 163, 184)
            })
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(190.0, 40.0));
            if ui.add_enabled(safe_count > 0, delete_btn).clicked() {
                self.confirm_delete_open = true;
            }

            let undo_btn = egui::Button::new(RichText::new(ar("تراجع / Undo")).size(14.0))
                .rounding(Rounding::same(8.0))
                .min_size(Vec2::new(110.0, 40.0));
            if ui.add(undo_btn).clicked() {
                self.cleaner_status = self.backend.on_undo();
                self.drives = self.backend.list_drives();
            }
        });

        ui.add_space(8.0);
        ui.group(|ui| {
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
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        egui::ScrollArea::vertical()
            .id_salt("cleaner_items_scroll")
            .show(ui, |ui| {
                for item in &self.analyzed_items {
                    let (badge, color) = match item.tier {
                        VerdictTier::Safe => ("SAFE", Color32::from_rgb(22, 163, 74)),
                        VerdictTier::Review => ("REVIEW", Color32::from_rgb(217, 119, 6)),
                        VerdictTier::FoundByAi => ("AI-REVIEW", Color32::from_rgb(37, 99, 235)),
                        VerdictTier::ProtectedOrUnknown => {
                            ("PROTECTED", Color32::from_rgb(100, 116, 139))
                        }
                    };
                    ui.group(|ui| {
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        ui.group(|ui| {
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
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                match self.backend.undelete_quick_scan(&self.undelete_source_drive) {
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
                    self.undelete_status = format!(
                        "تمت استعادة {} ملف بنجاح إلى {}!",
                        ok_cnt,
                        dest.display()
                    );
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
        ui.group(|ui| {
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

        if let Some(ref rep) = self.undelete_report {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        ui.group(|ui| {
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
}

impl eframe::App for FaddaDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("fadda_top_nav")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(248, 250, 252))
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                self.render_top_nav(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    match self.tab {
                        ActiveTab::Cleaner => self.render_cleaner_tab(ui),
                        ActiveTab::AppMove => self.render_appmove_tab(ui),
                        ActiveTab::Undelete => self.render_undelete_tab(ui),
                        ActiveTab::Settings => self.render_settings_tab(ui),
                    }
                });
            });
    }
}

fn configure_fonts_and_style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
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
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("فضّي — Fadda v1.8 (Cleaner • AppMove • Undelete)"),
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
