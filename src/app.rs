use crate::command::{format_shell_preview, parse_smart_input};
use crate::config::AppSettings;
use crate::engine::{spawn_queue_engine, ManagerCommand, TaskEvent};
use crate::icons::{icon_button, inline_icon, paint_svg_icon, SvgIcon};
use crate::model::{
    DownloadConfig, DownloadTask, DownloaderEngine, FetchedMediaInfo, HeaderEntry, MuxFormat,
    ProxyMode, TaskStatus, VideoQuality,
};
use crate::tools::{
    check_download_prerequisites, ffmpeg_install_instructions, is_newer_version, now_unix_secs,
    release_spec, run_checks, spawn_check_update, spawn_install_tool,
    ytdlp_explicit_js_runtime_arg, Arch, BlockingIssue, DepState, DoctorReport, FixAction,
    ReleaseInfo, ResolvedBinary, Tool, UpdateEvent,
};
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc as std_mpsc;
use tokio::sync::mpsc;
use uuid::Uuid;

// ============================================================================
// Apple Human Interface Guidelines (HIG) — Dark Mode Semantic Color System
// https://developer.apple.com/design/human-interface-guidelines/color
// https://developer.apple.com/design/human-interface-guidelines/dark-mode
// ============================================================================
// Semantic Backgrounds (Elevation by luminance: Base -> Grouped Card -> Elevated Control)
const HIG_BG_PRIMARY: egui::Color32 = egui::Color32::from_rgb(15, 16, 20); // Base window background
const HIG_BG_SECONDARY: egui::Color32 = egui::Color32::from_rgb(28, 28, 30); // systemSecondaryBackground (#1C1C1E)
const HIG_BG_TERTIARY: egui::Color32 = egui::Color32::from_rgb(44, 44, 46); // systemTertiaryBackground (#2C2C2E)
const HIG_BG_ELEVATED_HOVER: egui::Color32 = egui::Color32::from_rgb(58, 58, 60); // systemQuaternary (#3A3A3C)
const HIG_BG_INPUT_WELL: egui::Color32 = egui::Color32::from_rgb(18, 19, 24); // Deep inset text field well

// Semantic Separators & Hairline Borders
const HIG_SEPARATOR: egui::Color32 = egui::Color32::from_rgb(56, 56, 58); // Apple dark separator (#38383A)
const HIG_BORDER_INPUT: egui::Color32 = egui::Color32::from_rgb(66, 66, 70);

// Apple Dark Mode Dynamic System Tint Colors
const HIG_SYSTEM_BLUE: egui::Color32 = egui::Color32::from_rgb(10, 132, 255); // #0A84FF
const HIG_SYSTEM_BLUE_HOVER: egui::Color32 = egui::Color32::from_rgb(38, 148, 255);
const HIG_SYSTEM_GREEN: egui::Color32 = egui::Color32::from_rgb(48, 209, 88); // #30D158
const HIG_SYSTEM_RED: egui::Color32 = egui::Color32::from_rgb(255, 69, 58); // #FF453A
const HIG_SYSTEM_YELLOW: egui::Color32 = egui::Color32::from_rgb(255, 214, 10); // #FFD60A

// Semantic Translucent Pill Fills
const HIG_PILL_BLUE_BG: egui::Color32 = egui::Color32::from_rgb(16, 42, 76);
const HIG_PILL_BLUE_FG: egui::Color32 = egui::Color32::from_rgb(100, 181, 255);
const HIG_PILL_GREEN_BG: egui::Color32 = egui::Color32::from_rgb(16, 52, 32);
const HIG_PILL_GREEN_FG: egui::Color32 = egui::Color32::from_rgb(74, 222, 128);

// Semantic Labels
const HIG_LABEL_PRIMARY: egui::Color32 = egui::Color32::from_rgb(245, 245, 247); // Primary label
const HIG_LABEL_SECONDARY: egui::Color32 = egui::Color32::from_rgb(152, 152, 157); // #98989D

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    Downloads,
    SettingsTools,
}

#[derive(Debug, Clone)]
pub struct ToolInstallProgress {
    pub stage: String,
    pub fraction: f32,
}

pub struct StrimApp {
    pub settings: AppSettings,
    pub draft: DownloadConfig,
    pub status_banner: Option<(String, bool)>,
    pub advanced_open: bool,
    pub active_view: ActiveView,

    // Fetched Video Info preview state
    pub is_fetching_info: bool,
    pub fetched_info: Option<FetchedMediaInfo>,

    // Unified Queue state
    pub tasks: Vec<DownloadTask>,

    // Phase 2: Tools, Doctor, Updater & First-Run Setup state
    pub doctor_report: Option<DoctorReport>,
    pub is_running_doctor: bool,
    pub available_updates: HashMap<Tool, ReleaseInfo>,
    pub tool_progress: HashMap<Tool, ToolInstallProgress>,
    pub pending_consent_tool: Option<Tool>,
    pub first_run_install_deno: bool,
    pub first_run_error: Option<String>,
    pub update_checks_started: bool,

    // Brand texture loaded once from the embedded Strim App Icon PNG
    brand_icon_tex: Option<egui::TextureHandle>,

    // Async communication channels
    cmd_tx: mpsc::UnboundedSender<ManagerCommand>,
    evt_rx: mpsc::UnboundedReceiver<TaskEvent>,
    doctor_tx: std_mpsc::Sender<DoctorReport>,
    doctor_rx: std_mpsc::Receiver<DoctorReport>,
    update_tx: std_mpsc::Sender<UpdateEvent>,
    update_rx: std_mpsc::Receiver<UpdateEvent>,
}

impl StrimApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);
        Self::configure_theme(&cc.egui_ctx);

        let mut draft = DownloadConfig::default();
        draft.engine = settings.preferred_engine;
        draft.save_dir = settings.default_save_dir.clone();

        let (cmd_tx, evt_rx) = spawn_queue_engine(cc.egui_ctx.clone());
        let _ = cmd_tx.send(ManagerCommand::SetMaxConcurrent(settings.max_concurrent));

        let (doctor_tx, doctor_rx) = std_mpsc::channel();
        let (update_tx, update_rx) = std_mpsc::channel();

        let brand_icon_tex = eframe::icon_data::from_png_bytes(crate::STRIM_APP_ICON_PNG)
            .ok()
            .map(|icon| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                );
                cc.egui_ctx.load_texture(
                    "strim_brand_icon",
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });

        let mut app = Self {
            settings,
            draft,
            status_banner: None,
            advanced_open: false,
            active_view: ActiveView::Downloads,
            is_fetching_info: false,
            fetched_info: None,
            tasks: Vec::new(),
            doctor_report: None,
            is_running_doctor: false,
            available_updates: HashMap::new(),
            tool_progress: HashMap::new(),
            pending_consent_tool: None,
            first_run_install_deno: true,
            first_run_error: None,
            update_checks_started: false,
            brand_icon_tex,
            cmd_tx,
            evt_rx,
            doctor_tx,
            doctor_rx,
            update_tx,
            update_rx,
        };

        app.trigger_doctor_check(&cc.egui_ctx);
        app
    }

    fn trigger_doctor_check(&mut self, ctx: &egui::Context) {
        self.is_running_doctor = true;
        let settings = self.settings.clone();
        let tx = self.doctor_tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let report = run_checks(&settings);
            let _ = tx.send(report);
            ctx_clone.request_repaint();
        });
    }

    fn trigger_auto_update_checks(&mut self, ctx: &egui::Context) {
        let now = now_unix_secs();
        const ONE_DAY_SECS: i64 = 24 * 60 * 60;

        for tool in [Tool::YtDlp, Tool::M3u8Dl, Tool::JsRuntime] {
            let ts = self.settings.tool_settings(tool);
            if !ts.auto_check_updates {
                continue;
            }
            if let Some(last) = ts.last_update_check {
                if now.saturating_sub(last) < ONE_DAY_SECS {
                    continue;
                }
            }
            // Only auto-check tools that are currently installed
            let installed = self
                .doctor_report
                .as_ref()
                .and_then(|r| resolved_for_tool(r, tool))
                .is_some_and(|b| b.runnable);
            if installed {
                self.settings.tool_settings_mut(tool).last_update_check = Some(now);
                let _ = self.settings.save();
                spawn_check_update(tool, self.update_tx.clone(), ctx.clone());
            }
        }
    }

    fn start_tool_install(&mut self, ctx: &egui::Context, tool: Tool) {
        if self.tool_progress.contains_key(&tool) {
            return;
        }
        // Check if checksum is published; if not, require explicit consent first unless already consented
        let has_checksum = Arch::current()
            .and_then(|a| release_spec(tool, std::env::consts::OS, a))
            .and_then(|s| s.checksum_asset)
            .is_some();

        if !has_checksum && self.pending_consent_tool != Some(tool) {
            self.pending_consent_tool = Some(tool);
            return;
        }
        self.pending_consent_tool = None;
        self.first_run_error = None;
        self.tool_progress.insert(
            tool,
            ToolInstallProgress {
                stage: "Starting...".to_string(),
                fraction: 0.02,
            },
        );
        spawn_install_tool(tool, self.update_tx.clone(), ctx.clone());
    }

    fn force_start_tool_install(&mut self, ctx: &egui::Context, tool: Tool) {
        if self.tool_progress.contains_key(&tool) {
            return;
        }
        self.pending_consent_tool = None;
        self.first_run_error = None;
        self.tool_progress.insert(
            tool,
            ToolInstallProgress {
                stage: "Starting...".to_string(),
                fraction: 0.02,
            },
        );
        spawn_install_tool(tool, self.update_tx.clone(), ctx.clone());
    }

    fn process_tool_events(&mut self, ctx: &egui::Context) {
        while let Ok(report) = self.doctor_rx.try_recv() {
            self.is_running_doctor = false;
            self.doctor_report = Some(report);
            if !self.update_checks_started {
                self.update_checks_started = true;
                self.trigger_auto_update_checks(ctx);
            }
        }

        while let Ok(evt) = self.update_rx.try_recv() {
            match evt {
                UpdateEvent::CheckComplete { tool, result } => match result {
                    Ok(info) => {
                        let installed_ver = self
                            .doctor_report
                            .as_ref()
                            .and_then(|r| resolved_for_tool(r, tool))
                            .and_then(|b| b.version.clone());

                        let is_newer = match installed_ver.as_deref() {
                            Some(cur) => is_newer_version(cur, &info.version),
                            None => true,
                        };

                        let dismissed = self
                            .settings
                            .tool_settings(tool)
                            .dismissed_version
                            .as_deref()
                            == Some(info.version.as_str());

                        if is_newer && !dismissed {
                            self.available_updates.insert(tool, info);
                        } else {
                            self.available_updates.remove(&tool);
                        }
                    }
                    Err(e) => {
                        // Offline / rate-limit errors must not break downloads; surface quietly if in Settings
                        if self.active_view == ActiveView::SettingsTools {
                            self.status_banner =
                                Some((format!("Update check failed: {}", e), true));
                        }
                    }
                },
                UpdateEvent::Progress {
                    tool,
                    stage,
                    fraction,
                } => {
                    self.tool_progress
                        .insert(tool, ToolInstallProgress { stage, fraction });
                }
                UpdateEvent::InstallComplete { tool, result } => {
                    self.tool_progress.remove(&tool);
                    match result {
                        Ok(version) => {
                            self.available_updates.remove(&tool);
                            self.status_banner = Some((
                                format!("Installed {} {}", tool.display_name(), version),
                                false,
                            ));
                            self.trigger_doctor_check(ctx);
                        }
                        Err(err) => {
                            self.first_run_error = Some(err.clone());
                            self.status_banner = Some((
                                format!("Failed to install {}: {}", tool.display_name(), err),
                                true,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn apply_fix_action(&mut self, ctx: &egui::Context, ui: &egui::Ui, action: FixAction) {
        match action {
            FixAction::Install(tool) => {
                self.start_tool_install(ctx, tool);
            }
            FixAction::Browse(tool) => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(&format!("Select {} executable", tool.display_name()))
                    .pick_file()
                {
                    self.settings.tool_settings_mut(tool).custom_path = Some(path);
                    let _ = self.settings.save();
                    self.trigger_doctor_check(ctx);
                }
            }
            FixAction::CopyFfmpegInstall => {
                ui.output_mut(|o| o.copied_text = ffmpeg_install_instructions().to_string());
                self.status_banner = Some((
                    "Copied ffmpeg install commands to clipboard.".to_string(),
                    false,
                ));
            }
            FixAction::OpenDocs(url) => {
                open_external(std::ffi::OsStr::new(url));
            }
        }
    }

    fn current_blocking_issue(&self) -> Option<BlockingIssue> {
        let report = self.doctor_report.as_ref()?;
        check_download_prerequisites(report, self.draft.engine, &self.draft.url)
    }

    fn should_show_first_run_setup(&self) -> bool {
        if self.settings.first_run_skipped {
            return false;
        }
        let Some(report) = &self.doctor_report else {
            return false;
        };
        let ytdlp_ok = report.ytdlp.as_ref().is_some_and(|r| r.runnable);
        let m3u8_ok = report.m3u8dl.as_ref().is_some_and(|r| r.runnable);
        !ytdlp_ok || !m3u8_ok
    }

    fn configure_theme(ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.window_margin = egui::Margin::same(16.0);
        style.spacing.interact_size = egui::vec2(38.0, 30.0);
        style.spacing.combo_width = 140.0;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_width_inner = 10.0;

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = HIG_BG_PRIMARY;
        visuals.window_fill = HIG_BG_SECONDARY;
        visuals.extreme_bg_color = HIG_BG_INPUT_WELL;
        visuals.faint_bg_color = HIG_BG_TERTIARY;
        visuals.override_text_color = Some(HIG_LABEL_PRIMARY);

        visuals.selection.bg_fill = HIG_SYSTEM_BLUE;
        visuals.selection.stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.hyperlink_color = HIG_SYSTEM_BLUE;

        visuals.window_rounding = egui::Rounding::same(12.0);
        visuals.menu_rounding = egui::Rounding::same(8.0);

        visuals.widgets.noninteractive.bg_fill = HIG_BG_SECONDARY;
        visuals.widgets.noninteractive.weak_bg_fill = HIG_BG_SECONDARY;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, HIG_SEPARATOR);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, HIG_LABEL_SECONDARY);
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(7.0);

        visuals.widgets.inactive.bg_fill = HIG_BG_TERTIARY;
        visuals.widgets.inactive.weak_bg_fill = HIG_BG_TERTIARY;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.2_f32, HIG_LABEL_PRIMARY);
        visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);

        visuals.widgets.hovered.bg_fill = HIG_BG_ELEVATED_HOVER;
        visuals.widgets.hovered.weak_bg_fill = HIG_BG_ELEVATED_HOVER;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, HIG_SYSTEM_BLUE);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);

        visuals.widgets.active.bg_fill = HIG_SYSTEM_BLUE;
        visuals.widgets.active.weak_bg_fill = HIG_SYSTEM_BLUE;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, egui::Color32::WHITE);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.widgets.active.rounding = egui::Rounding::same(6.0);

        visuals.widgets.open.bg_fill = HIG_BG_TERTIARY;
        visuals.widgets.open.weak_bg_fill = HIG_BG_TERTIARY;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.2_f32, HIG_SYSTEM_BLUE);
        visuals.widgets.open.rounding = egui::Rounding::same(6.0);

        // --- scroll bars: slim, no grow-on-hover, softer handle ---
        let sc = &mut style.spacing.scroll;
        sc.floating = true;
        sc.bar_width = 6.0;
        sc.floating_width = 6.0;
        sc.floating_allocated_width = 12.0;
        sc.bar_inner_margin = 2.0;
        sc.bar_outer_margin = 0.0;

        // visible again, but quiet
        sc.dormant_handle_opacity = 0.0;
        sc.active_handle_opacity = 0.30;
        sc.interact_handle_opacity = 0.50;

        style.visuals = visuals;
        ctx.set_style(style);
    }

    /// Apple HIG `secondarySystemBackground` (#1C1C1E) card with 12px corner radius & hairline separator
    fn card_frame() -> egui::Frame {
        egui::Frame::none()
            .fill(HIG_BG_SECONDARY)
            .stroke(egui::Stroke::new(1.0_f32, HIG_SEPARATOR))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(18.0, 16.0))
    }

    /// Rounded input field container with clean border
    fn rounded_input(
        ui: &mut egui::Ui,
        width: f32,
        height: f32,
        text: &mut String,
        hint: &str,
    ) -> egui::Response {
        egui::Frame::none()
            .fill(HIG_BG_INPUT_WELL)
            .stroke(egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT))
            .rounding(egui::Rounding::same(7.0))
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .show(ui, |ui| {
                ui.add_sized(
                    [(width - 22.0).max(20.0), (height - 10.0).max(16.0)],
                    egui::TextEdit::singleline(text)
                        .hint_text(hint)
                        .frame(false),
                )
            })
            .inner
    }

    /// Custom crisp square checkbox with 3.5px rounded corners and vector SVG checkmark
    fn square_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> egui::Response {
        let spacing = 7.0;
        let box_size = 16.0;
        let galley = if label.is_empty() {
            None
        } else {
            Some(ui.painter().layout_no_wrap(
                label.to_string(),
                egui::FontId::proportional(13.0),
                HIG_LABEL_PRIMARY,
            ))
        };

        let text_w = galley.as_ref().map(|g| g.size().x + spacing).unwrap_or(0.0);
        let total_size = egui::vec2(box_size + text_w, box_size.max(20.0));
        let (rect, response) = ui.allocate_exact_size(total_size, egui::Sense::click());

        if response.clicked() {
            *checked = !*checked;
        }

        if ui.is_rect_visible(rect) {
            let box_rect = egui::Rect::from_min_size(
                egui::pos2(rect.min.x, rect.center().y - box_size * 0.5),
                egui::vec2(box_size, box_size),
            );

            let (bg, border) = if *checked {
                (HIG_SYSTEM_BLUE, HIG_SYSTEM_BLUE)
            } else if response.hovered() {
                (HIG_BG_ELEVATED_HOVER, HIG_SYSTEM_BLUE)
            } else {
                (HIG_BG_INPUT_WELL, HIG_BORDER_INPUT)
            };

            ui.painter()
                .rect_filled(box_rect, egui::Rounding::same(3.5), bg);
            ui.painter().rect_stroke(
                box_rect,
                egui::Rounding::same(3.5),
                egui::Stroke::new(1.2_f32, border),
            );

            if *checked {
                paint_svg_icon(
                    ui.painter(),
                    box_rect.shrink(1.5),
                    SvgIcon::Check,
                    egui::Color32::WHITE,
                );
            }

            if let Some(g) = galley {
                let text_pos = egui::pos2(
                    box_rect.max.x + spacing,
                    rect.center().y - g.size().y * 0.5,
                );
                ui.painter().galley(text_pos, g, HIG_LABEL_PRIMARY);
            }
        }

        response
    }

    fn pill_badge(
        ui: &mut egui::Ui,
        text: &str,
        bg: egui::Color32,
        fg: egui::Color32,
    ) -> egui::Response {
        egui::Frame::none()
            .fill(bg)
            .stroke(egui::Stroke::new(1.0_f32, bg.gamma_multiply(1.3)))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(9.0, 3.0))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(text).size(11.5).color(fg).strong());
            })
            .response
    }

    fn set_ui_scale(&mut self, ctx: &egui::Context, new_scale: f32) {
        let clamped = (new_scale * 20.0).round() / 20.0;
        let clamped = clamped.clamp(0.75, 2.25);
        self.settings.ui_scale = clamped;
        ctx.set_zoom_factor(clamped);
        let _ = self.settings.save();
    }

    fn handle_keyboard_zoom(&mut self, ctx: &egui::Context) {
        let mut delta = 0.0_f32;
        let mut reset = false;
        ctx.input(|i| {
            if i.modifiers.ctrl || i.modifiers.command {
                if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                    delta += 0.10;
                }
                if i.key_pressed(egui::Key::Minus) {
                    delta -= 0.10;
                }
                if i.key_pressed(egui::Key::Num0) {
                    reset = true;
                }
            }
        });
        if reset {
            self.set_ui_scale(ctx, 1.0);
        } else if delta.abs() > f32::EPSILON {
            self.set_ui_scale(ctx, self.settings.ui_scale + delta);
        }
    }

    fn process_engine_events(&mut self) {
        while let Ok(evt) = self.evt_rx.try_recv() {
            match evt {
                TaskEvent::StatusChanged { id, status } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.status = status;
                    }
                }
                TaskEvent::ProgressUpdated {
                    id,
                    progress,
                    segment_info,
                    speed,
                    eta,
                } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        if let Some(p) = progress {
                            task.progress = p;
                        }
                        if let Some(seg) = segment_info {
                            task.segment_info = seg;
                        }
                        if let Some(spd) = speed {
                            task.speed = spd;
                        }
                        if let Some(e) = eta {
                            task.eta = e;
                        }
                    }
                }
                TaskEvent::LogLine { id, line } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        if task.logs.len() >= 2000 {
                            task.logs.remove(0);
                        }
                        task.logs.push(line);
                    }
                }
                TaskEvent::MediaInfoResult(res) => {
                    self.is_fetching_info = false;
                    match res {
                        Ok(info) => {
                            let clean_title = sanitize_filename(&info.title);
                            if !clean_title.is_empty() {
                                self.draft.save_name = clean_title;
                                self.draft.use_auto_title = false;
                            }
                            self.fetched_info = Some(info);
                        }
                        Err(err) => {
                            self.status_banner =
                                Some((format!("Fetch Info failed: {}", err), true));
                        }
                    }
                }
            }
        }
    }

    fn trigger_fetch_info(&mut self) {
        let trimmed_url = self.draft.url.trim().to_string();
        if trimmed_url.is_empty() {
            return;
        }

        if trimmed_url.contains(" -H ")
            || trimmed_url.contains(" --add-header ")
            || trimmed_url.starts_with("curl ")
            || trimmed_url.contains('\n')
        {
            self.apply_smart_paste(&trimmed_url);
        }

        self.is_fetching_info = true;
        self.fetched_info = None;

        let mut cfg = self.draft.clone();
        cfg.explicit_js_runtime = self
            .doctor_report
            .as_ref()
            .and_then(|r| r.js_runtime.as_ref())
            .and_then(ytdlp_explicit_js_runtime_arg);

        let _ = self.cmd_tx.send(ManagerCommand::FetchInfo {
            ytdlp_path: self.settings.active_binary_for(DownloaderEngine::YtDlp),
            config: cfg,
        });
    }

    fn enqueue_current_draft(&mut self) {
        if let Some(issue) = self.current_blocking_issue() {
            self.status_banner = Some((issue.message, true));
            return;
        }

        let trimmed_url = self.draft.url.trim().to_string();
        if trimmed_url.is_empty() {
            self.status_banner =
                Some(("Please paste a video URL or .m3u8 link.".to_string(), true));
            return;
        }

        if trimmed_url.contains(" -H ")
            || trimmed_url.contains(" --add-header ")
            || trimmed_url.starts_with("curl ")
            || trimmed_url.contains('\n')
        {
            self.apply_smart_paste(&trimmed_url);
        }

        let clean_name = self
            .draft
            .save_name
            .trim()
            .trim_end_matches(".mp4")
            .trim_end_matches(".mkv")
            .trim_end_matches(".ts")
            .trim_end_matches(".mp3")
            .trim_end_matches(".m4a")
            .trim()
            .to_string();

        self.draft.save_name = clean_name;

        let mut task_config = self.draft.clone();
        task_config.url = task_config.url.trim().to_string();
        task_config.explicit_js_runtime = self
            .doctor_report
            .as_ref()
            .and_then(|r| r.js_runtime.as_ref())
            .and_then(ytdlp_explicit_js_runtime_arg);

        let binary_path = self.settings.active_binary_for(task_config.engine);

        let task = DownloadTask::new(task_config.clone());
        let id = task.id;
        self.tasks.push(task);

        let _ = self.cmd_tx.send(ManagerCommand::Enqueue {
            id,
            binary_path,
            config: task_config,
        });

        self.draft.url.clear();
        self.draft.save_name.clear();
        self.fetched_info = None;
        self.status_banner = None;
    }

    fn apply_smart_paste(&mut self, raw: &str) {
        let parsed = parse_smart_input(raw);
        if let Some(url) = parsed.url {
            self.draft.url = url;
        }
        if let Some(name) = parsed.save_name {
            self.draft.save_name = name;
        }
        for new_h in parsed.headers {
            if let Some(existing) = self
                .draft
                .headers
                .iter_mut()
                .find(|h| h.key.eq_ignore_ascii_case(&new_h.key))
            {
                existing.value = new_h.value;
                existing.enabled = true;
            } else {
                self.draft.headers.push(new_h);
            }
        }
    }

    fn available_quality_options(&self) -> Vec<VideoQuality> {
        let mut heights: Vec<VideoQuality> = match &self.fetched_info {
            Some(info) if !info.resolutions.is_empty() => {
                let mut v = Vec::new();
                for &h in &info.resolutions {
                    let q = VideoQuality::from_height(h);
                    if !v.contains(&q) {
                        v.push(q);
                    }
                }
                v
            }
        
            _ => {

                let mut v = vec![
                    VideoQuality::Best,
                    VideoQuality::Q2160p,
                    VideoQuality::Q1440p,
                    VideoQuality::Q1080p,
                    VideoQuality::Q720p,
                    VideoQuality::Q480p,
                    VideoQuality::Q360p,
                    VideoQuality::Q240p,
                    VideoQuality::Q144p,
                ];

                if let VideoQuality::CustomHeight(_) = self.draft.quality {
                    if !v.contains(&self.draft.quality) {
                        v.push(self.draft.quality);
                    }
                }
                v
            }
        };

        heights.retain(|q| q.height().is_some());
        heights.sort_by(|a, b| b.height().cmp(&a.height()));

        let mut final_list = vec![VideoQuality::Best];
        final_list.extend(heights);
        final_list.push(VideoQuality::AudioMp3);
        final_list.push(VideoQuality::AudioM4a);
        final_list
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Embedded Strim Brand Icon + Brand Title
            if let Some(tex) = &self.brand_icon_tex {
                ui.add(
                    egui::Image::new((tex.id(), egui::vec2(22.0, 22.0)))
                        .rounding(egui::Rounding::same(5.0)),
                )
                .on_hover_text("Strim — STREAM. CAPTURE. MANAGE");
            } else {
                inline_icon(ui, SvgIcon::Download, 16.0, HIG_SYSTEM_BLUE);
            }
            ui.label(
                egui::RichText::new(env!("CARGO_PKG_NAME"))
                    .strong()
                    .size(16.0)
                    .color(HIG_LABEL_PRIMARY),
            )
            .on_hover_text("Strim — STREAM. CAPTURE. MANAGE");
            ui.add_space(8.0);

            // Engine Switcher: Apple systemBlue active pill vs secondary button
            for eng in [DownloaderEngine::YtDlp, DownloaderEngine::Nm3u8dlRe] {
                let selected =
                    self.active_view == ActiveView::Downloads && self.draft.engine == eng;
                let btn = egui::Button::new(
                    egui::RichText::new(eng.short_label())
                        .size(13.0)
                        .strong()
                        .color(if selected {
                            egui::Color32::WHITE
                        } else {
                            HIG_LABEL_SECONDARY
                        }),
                )
                .fill(if selected {
                    HIG_SYSTEM_BLUE
                } else {
                    egui::Color32::TRANSPARENT
                })
                .stroke(if selected {
                    egui::Stroke::NONE
                } else {
                    egui::Stroke::new(1.0_f32, HIG_SEPARATOR)
                })
                .rounding(egui::Rounding::same(7.0));

                if ui.add(btn).on_hover_text(eng.label()).clicked() {
                    self.active_view = ActiveView::Downloads;
                    self.draft.engine = eng;
                    self.settings.preferred_engine = eng;
                    let _ = self.settings.save();
                }
            }

            // Settings / Tools tab button with subtle status dot
            let tools_selected = self.active_view == ActiveView::SettingsTools;
            let has_missing_core = self.doctor_report.as_ref().is_some_and(|r| {
                r.ffmpeg.as_ref().is_none_or(|b| !b.runnable)
                    || r.ytdlp.as_ref().is_none_or(|b| !b.runnable)
                    || r.m3u8dl.as_ref().is_none_or(|b| !b.runnable)
            });
            let has_updates = !self.available_updates.is_empty();
            let tools_label = if has_updates {
                format!("Tools ({})", self.available_updates.len())
            } else {
                "Tools".to_string()
            };
            let tools_btn = egui::Button::new(
                egui::RichText::new(tools_label)
                    .size(13.0)
                    .strong()
                    .color(if tools_selected {
                        egui::Color32::WHITE
                    } else if has_missing_core {
                        HIG_SYSTEM_RED
                    } else if has_updates {
                        HIG_SYSTEM_YELLOW
                    } else {
                        HIG_LABEL_SECONDARY
                    }),
            )
            .fill(if tools_selected {
                HIG_SYSTEM_BLUE
            } else {
                egui::Color32::TRANSPARENT
            })
            .stroke(if tools_selected {
                egui::Stroke::NONE
            } else {
                egui::Stroke::new(1.0_f32, HIG_SEPARATOR)
            })
            .rounding(egui::Rounding::same(7.0));

            if ui
                .add(tools_btn)
                .on_hover_text("Manage binaries, dependencies, and updates")
                .clicked()
            {
                self.active_view = if tools_selected {
                    ActiveView::Downloads
                } else {
                    ActiveView::SettingsTools
                };
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Vector Plus / Percentage / Vector Minus Zoom Controls
                let border = egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT);
                if icon_button(
                    ui,
                    egui::vec2(28.0, 26.0),
                    Some(SvgIcon::Plus),
                    HIG_LABEL_PRIMARY,
                    "",
                    HIG_LABEL_PRIMARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    border,
                    6.0,
                )
                .on_hover_text("Zoom In (Ctrl + +)")
                .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale + 0.10);
                }

                let pct = (self.settings.ui_scale * 100.0).round() as i32;
                if icon_button(
                    ui,
                    egui::vec2(52.0, 26.0),
                    None,
                    HIG_LABEL_PRIMARY,
                    &format!("{}%", pct),
                    HIG_LABEL_PRIMARY,
                    HIG_BG_INPUT_WELL,
                    HIG_BG_TERTIARY,
                    border,
                    6.0,
                )
                .on_hover_text("Click to reset zoom to 115%")
                .clicked()
                {
                    self.set_ui_scale(ctx, 1.15);
                }

                if icon_button(
                    ui,
                    egui::vec2(28.0, 26.0),
                    Some(SvgIcon::Minus),
                    HIG_LABEL_PRIMARY,
                    "",
                    HIG_LABEL_PRIMARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    border,
                    6.0,
                )
                .on_hover_text("Zoom Out (Ctrl + -)")
                .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale - 0.10);
                }

                ui.label(
                    egui::RichText::new("Zoom")
                        .size(12.5)
                        .color(HIG_LABEL_SECONDARY),
                );

                ui.add_space(12.0);

                // Parallel downloads numeric input box
                let mut max_c = self.settings.max_concurrent;
                if ui
                    .add_sized(
                        [34.0, 26.0],
                        egui::DragValue::new(&mut max_c).range(1..=8),
                    )
                    .changed()
                {
                    self.settings.max_concurrent = max_c;
                    let _ = self.cmd_tx.send(ManagerCommand::SetMaxConcurrent(max_c));
                    let _ = self.settings.save();
                }
                ui.label(
                    egui::RichText::new("Parallel downloads")
                        .size(12.5)
                        .color(HIG_LABEL_SECONDARY),
                );
            });
        });
    }

    fn render_new_task_panel(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let blocking_issue = self.current_blocking_issue();

        Self::card_frame().show(ui, |ui| {
            let avail_w = ui.available_width();

            // Row 1: URL Input + Vector Search/Fetch Button + Blue Vector Download Button
            ui.horizontal(|ui| {
                let download_btn_w = 122.0;
                let fetch_btn_w = 36.0;
                let url_w = (avail_w - download_btn_w - fetch_btn_w - 20.0).max(160.0);

                let url_res = Self::rounded_input(
                    ui,
                    url_w,
                    34.0,
                    &mut self.draft.url,
                    "Paste a video URL or .m3u8 link...",
                );

                // Auto-fetch info when a new URL is pasted
                if url_res.changed()
                    && (self.draft.url.starts_with("http://")
                        || self.draft.url.starts_with("https://"))
                    && !self.is_fetching_info
                    && self.draft.save_name.trim().is_empty()
                {
                    self.trigger_fetch_info();
                }

                if url_res.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && blocking_issue.is_none()
                {
                    self.enqueue_current_draft();
                }

                ui.add_enabled_ui(!self.is_fetching_info, |ui| {
                    let fetch_icon = if self.is_fetching_info {
                        SvgIcon::Clock
                    } else {
                        SvgIcon::Search
                    };
                    if icon_button(
                        ui,
                        egui::vec2(fetch_btn_w, 34.0),
                        Some(fetch_icon),
                        HIG_LABEL_PRIMARY,
                        "",
                        HIG_LABEL_PRIMARY,
                        HIG_BG_TERTIARY,
                        HIG_BG_ELEVATED_HOVER,
                        egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                        7.0,
                    )
                    .on_hover_text("Fetch video title & available resolutions")
                    .clicked()
                    {
                        self.trigger_fetch_info();
                    }
                });

                let dl_enabled = blocking_issue.is_none();
                ui.add_enabled_ui(dl_enabled, |ui| {
                    let (bg, hover) = if dl_enabled {
                        (HIG_SYSTEM_BLUE, HIG_SYSTEM_BLUE_HOVER)
                    } else {
                        (HIG_BG_TERTIARY, HIG_BG_TERTIARY)
                    };
                    let fg = if dl_enabled {
                        egui::Color32::WHITE
                    } else {
                        HIG_LABEL_SECONDARY
                    };
                    if icon_button(
                        ui,
                        egui::vec2(download_btn_w, 34.0),
                        Some(SvgIcon::Download),
                        fg,
                        "Download",
                        fg,
                        bg,
                        hover,
                        egui::Stroke::NONE,
                        8.0,
                    )
                    .clicked()
                    {
                        self.enqueue_current_draft();
                    }
                });
            });

            // Pre-download dependency warning + inline fix button
            if let Some(issue) = blocking_issue {
                ui.add_space(6.0);
                let fix_action = issue.fix.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(HIG_SYSTEM_RED, issue.message);
                    let btn_label = match &fix_action {
                        FixAction::Install(Tool::JsRuntime) => "Install Deno",
                        FixAction::Install(Tool::YtDlp) => "Install yt-dlp",
                        FixAction::Install(Tool::M3u8Dl) => "Install N_m3u8DL-RE",
                        FixAction::Install(_) => "Install",
                        FixAction::CopyFfmpegInstall => "Copy install command",
                        FixAction::Browse(_) => "Browse…",
                        FixAction::OpenDocs(_) => "Docs",
                    };
                    if icon_button(
                        ui,
                        egui::vec2(142.0, 26.0),
                        None,
                        HIG_LABEL_PRIMARY,
                        btn_label,
                        egui::Color32::WHITE,
                        HIG_SYSTEM_BLUE,
                        HIG_SYSTEM_BLUE_HOVER,
                        egui::Stroke::NONE,
                        6.0,
                    )
                    .clicked()
                    {
                        self.apply_fix_action(ctx, ui, fix_action);
                    }
                });
            }

            // Optional Fetched Resolutions quick-bar
            if let Some(info) = self.fetched_info.clone() {
                ui.add_space(4.0);

                // Row 1: ✓ title · uploader · duration   (truncates cleanly)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    inline_icon(ui, SvgIcon::Check, 13.0, HIG_SYSTEM_GREEN);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "{}  ·  {}  ·  {}",
                                info.title, info.uploader, info.duration_str
                            ))
                            .size(12.0)
                            .color(HIG_PILL_BLUE_FG),
                        )
                        .truncate(),
                    );
                });

                ui.add_space(2.0);

                // Row 2: quality chips
                // ui.horizontal_wrapped(|ui| {
                //     ui.spacing_mut().item_spacing.x = 6.0;
                //     ui.label(
                //         egui::RichText::new("Available resolutions:")
                //             .size(12.0)
                //             .color(HIG_LABEL_SECONDARY),
                //     );

                //     for &res_h in &info.resolutions {
                //         let target_q = VideoQuality::from_height(res_h);
                //         let is_sel = self.draft.quality == target_q;
                //         let res_btn = egui::Button::new(
                //             egui::RichText::new(format!("{}p", res_h))
                //                 .size(11.5)
                //                 .color(if is_sel {
                //                     egui::Color32::WHITE
                //                 } else {
                //                     HIG_LABEL_PRIMARY
                //                 }),
                //         )
                //         .fill(if is_sel {
                //             HIG_SYSTEM_BLUE
                //         } else {
                //             HIG_BG_TERTIARY
                //         })
                //         .rounding(egui::Rounding::same(6.0))
                //         .min_size(egui::vec2(0.0, 22.0));

                //         if ui.add(res_btn).clicked() {
                //             self.draft.quality = target_q;
                //         }
                //     }
                // });
            }

            ui.add_space(8.0);

            // Row 2: 4-Column Grid -> File name | Quality | Container | Threads
            let quality_options = self.available_quality_options();
            let col_spacing = 12.0;
            let col_w = ((avail_w - col_spacing * 3.0) / 4.0).max(110.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = col_spacing;

                // Col 1: File name
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("File name")
                            .size(12.0)
                            .color(HIG_LABEL_SECONDARY),
                    );
                    Self::rounded_input(
                        ui,
                        col_w,
                        32.0,
                        &mut self.draft.save_name,
                        "Auto from page title",
                    );
                });

                // Col 2: Quality
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Quality")
                            .size(12.0)
                            .color(HIG_LABEL_SECONDARY),
                    );
                    egui::ComboBox::from_id_salt("quality_combo")
                        .width(col_w)
                        .selected_text(self.draft.quality.label())
                        .show_ui(ui, |ui| {
                            for q in quality_options {
                                let label = q.label();
                                ui.selectable_value(&mut self.draft.quality, q, label);
                            }
                        });
                });

                // Col 3: Container
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Container")
                            .size(12.0)
                            .color(HIG_LABEL_SECONDARY),
                    );
                    egui::ComboBox::from_id_salt("container_combo")
                        .width(col_w)
                        .selected_text(match self.draft.mux_format {
                            MuxFormat::Mp4 => "MP4",
                            MuxFormat::Mkv => "MKV",
                            MuxFormat::Ts => "TS",
                            MuxFormat::None => "Raw",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.draft.mux_format, MuxFormat::Mp4, "MP4");
                            ui.selectable_value(&mut self.draft.mux_format, MuxFormat::Mkv, "MKV");
                            ui.selectable_value(&mut self.draft.mux_format, MuxFormat::Ts, "TS");
                        });
                });
            });

            ui.add_space(8.0);

            // Row 3: Save to (Directory path + Vector Folder Browse... button)
            ui.label(
                egui::RichText::new("Save to")
                    .size(12.0)
                    .color(HIG_LABEL_SECONDARY),
            );
            ui.horizontal(|ui| {
                let browse_w = 108.0;
                let dir_w = (avail_w - browse_w - 10.0).max(160.0);
                let mut dir_str = self.draft.save_dir.to_string_lossy().to_string();
                if Self::rounded_input(ui, dir_w, 32.0, &mut dir_str, "/path/to/downloads")
                    .changed()
                {
                    self.draft.save_dir = std::path::PathBuf::from(dir_str);
                    self.settings.default_save_dir = self.draft.save_dir.clone();
                    let _ = self.settings.save();
                }

                if icon_button(
                    ui,
                    egui::vec2(browse_w, 32.0),
                    Some(SvgIcon::Folder),
                    HIG_SYSTEM_YELLOW,
                    "Browse...",
                    HIG_LABEL_PRIMARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                    7.0,
                )
                .clicked()
                {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select Output Download Directory")
                        .pick_folder()
                    {
                        self.draft.save_dir = folder.clone();
                        self.settings.default_save_dir = folder;
                        let _ = self.settings.save();
                    }
                }
            });

            ui.add_space(8.0);

            // Row 4: 3 Crisp Square Checkboxes -> Download subtitles | Auto-select best streams | Skip if file exists
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                Self::square_checkbox(ui, &mut self.draft.download_subtitles, "Download subtitles");
                Self::square_checkbox(
                    ui,
                    &mut self.draft.auto_select,
                    "Auto-select best streams",
                );
                Self::square_checkbox(ui, &mut self.draft.skip_if_exists, "Skip if file exists");
            });

            ui.add_space(4.0);

            // Row 5: Collapsible Advanced Section with Vector Chevron + Live Summary Header + Threads + Trim Start/End + Proxy Mode + Copy CLI button 
            let active_headers = self.draft.headers.iter().filter(|h| h.enabled).count();
            let mut summary_parts = vec![format!("{} header(s)", active_headers)];
            if let Some(range) = self.draft.effective_trim_range() {
                summary_parts.push(format!("trim {}", range));
            }
            let adv_label = format!("Advanced  ·  {}", summary_parts.join("  ·  "));

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let chev = if self.advanced_open {
                    SvgIcon::ChevronDown
                } else {
                    SvgIcon::ChevronRight
                };
                inline_icon(ui, chev, 12.0, HIG_LABEL_SECONDARY);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(adv_label)
                                .size(12.5)
                                .color(HIG_LABEL_SECONDARY),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.advanced_open = !self.advanced_open;
                }
            });

            if self.advanced_open {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);

                // Trim Start -> End + Proxy Dropdown
                ui.horizontal_wrapped(|ui| {
                    Self::square_checkbox(ui, &mut self.draft.trim_enabled, "Trim");
                    Self::rounded_input(ui, 76.0, 28.0, &mut self.draft.trim_start, "00:00");
                    inline_icon(ui, SvgIcon::ChevronRight, 12.0, HIG_LABEL_SECONDARY);
                    Self::rounded_input(ui, 76.0, 28.0, &mut self.draft.trim_end, "20:00");

                    ui.add_space(18.0);
                    ui.label(
                        egui::RichText::new("Proxy")
                            .size(12.5)
                            .color(HIG_LABEL_SECONDARY),
                    );
                    egui::ComboBox::from_id_salt("proxy_mode_combo")
                        .width(105.0)
                        .selected_text(self.draft.proxy_mode.label())
                        .show_ui(ui, |ui| {
                            for mode in [ProxyMode::None, ProxyMode::System, ProxyMode::Custom] {
                                ui.selectable_value(&mut self.draft.proxy_mode, mode, mode.label());
                            }
                        });

                    if self.draft.proxy_mode == ProxyMode::Custom {
                        Self::rounded_input(
                            ui,
                            185.0,
                            28.0,
                            &mut self.draft.custom_proxy_url,
                            "http://127.0.0.1:8080",
                        );
                    }

                    // Thread Count
                    if self.draft.engine == DownloaderEngine::Nm3u8dlRe {
                        ui.add_space(18.0);
                        ui.label(egui::RichText::new("Threads").size(12.5).color(HIG_LABEL_SECONDARY));
                        ui.add(egui::DragValue::new(&mut self.draft.thread_count).range(1..=64));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            egui::vec2(88.0, 26.0),
                            Some(SvgIcon::Copy),
                            HIG_LABEL_SECONDARY,
                            "Copy CLI",
                            HIG_LABEL_PRIMARY,
                            HIG_BG_TERTIARY,
                            HIG_BG_ELEVATED_HOVER,
                            egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                            6.0,
                        )
                        .on_hover_text("Copy generated command line")
                        .clicked()
                        {
                            let bin = self.settings.active_binary_for(self.draft.engine);
                            let preview = format_shell_preview(&bin, &self.draft);
                            ui.output_mut(|o| o.copied_text = preview);
                        }
                    });
                });
                
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Custom request headers")
                        .size(12.0)
                        .color(HIG_LABEL_SECONDARY),
                );
                ui.add_space(2.0);

                let mut remove_idx: Option<usize> = None;

                let row_w = ui.available_width();
                let spacing = ui.spacing().item_spacing.x;
                let cb_w  = 22.0;   // square_checkbox width, adjust to match your widget
                let key_w = (row_w * 0.22).clamp(125.0, 195.0);
                let btn_w = 26.0;   // close button
                let val_w = (row_w - cb_w - key_w - btn_w - spacing * 3.0).max(140.0);

                for (idx, header) in self.draft.headers.iter_mut().enumerate() {

                    ui.horizontal(|ui| {
                        ui.set_width(row_w);

                        Self::square_checkbox(ui, &mut header.enabled, "");
                        Self::rounded_input(ui, key_w, 30.0, &mut header.key, "Header");
                        Self::rounded_input(ui, val_w, 30.0, &mut header.value, "Value");
                        if icon_button(
                            ui,
                            egui::vec2(26.0, 26.0),
                            Some(SvgIcon::Close),
                            HIG_SYSTEM_RED,
                            "",
                            HIG_SYSTEM_RED,
                            egui::Color32::TRANSPARENT,
                            HIG_BG_TERTIARY,
                            egui::Stroke::NONE,
                            6.0,
                        )
                        .on_hover_text("Remove header")
                        .clicked()
                        {
                            remove_idx = Some(idx);
                        }
                    });
                }

                if let Some(idx) = remove_idx {
                    self.draft.headers.remove(idx);
                }

                ui.add_space(4.0);
                if icon_button(
                    ui,
                    egui::vec2(114.0, 28.0),
                    Some(SvgIcon::Plus),
                    HIG_LABEL_PRIMARY,
                    "Add header",
                    HIG_LABEL_PRIMARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                    7.0,
                )
                .clicked()
                {
                    self.draft.headers.push(HeaderEntry::new("", "", true));
                }
            }
        });
    }

    fn render_queue_panel(&mut self, ui: &mut egui::Ui) {
        let active_count = self.tasks.iter().filter(|t| t.status.is_active()).count();
        let completed_count = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();

        // Queue Header with Pill Badges + Clear finished button
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Queue")
                    .strong()
                    .size(16.0)
                    .color(HIG_LABEL_PRIMARY),
            );
            ui.add_space(4.0);
            Self::pill_badge(
                ui,
                &format!("{} active", active_count),
                HIG_PILL_BLUE_BG,
                HIG_PILL_BLUE_FG,
            );
            Self::pill_badge(
                ui,
                &format!("{} done", completed_count),
                HIG_PILL_GREEN_BG,
                HIG_PILL_GREEN_FG,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    egui::vec2(115.0, 28.0),
                    Some(SvgIcon::Trash),
                    HIG_LABEL_SECONDARY,
                    "Clear finished",
                    HIG_LABEL_SECONDARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                    7.0,
                )
                .clicked()
                {
                    self.tasks.retain(|t| !t.status.is_finished());
                }
            });
        });

        ui.add_space(6.0);

        if self.tasks.is_empty() {
            Self::card_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(14.0);
                    ui.label(
                        egui::RichText::new("No active or queued downloads.")
                            .color(HIG_LABEL_SECONDARY),
                    );
                    ui.add_space(14.0);
                });
            });
            return;
        }

        let mut cancel_id: Option<Uuid> = None;
        let mut retry_id: Option<Uuid> = None;
        let mut remove_id: Option<Uuid> = None;

        for task in &mut self.tasks {
            let ext = match task.config.quality {
                VideoQuality::AudioMp3 => ".mp3",
                VideoQuality::AudioM4a => ".m4a",
                _ => match task.config.mux_format {
                    MuxFormat::Mp4 => ".mp4",
                    MuxFormat::Mkv => ".mkv",
                    MuxFormat::Ts => ".ts",
                    MuxFormat::None => "",
                },
            };

            let final_filename = format!("{}{}", task.config.display_save_name(), ext);

            let ghost = |ui: &mut egui::Ui, icon: SvgIcon, tip: &str, active: bool| -> egui::Response {
                icon_button(
                    ui, egui::vec2(30.0, 30.0), Some(icon),
                    if active { HIG_LABEL_PRIMARY } else { HIG_LABEL_SECONDARY }, "", HIG_LABEL_PRIMARY,
                    if active { HIG_BG_TERTIARY } else { egui::Color32::TRANSPARENT },
                    HIG_BG_ELEVATED_HOVER, egui::Stroke::NONE, 7.0,
                )
                .on_hover_text(tip)
            };

            let running = matches!(
                task.status,
                TaskStatus::Starting | TaskStatus::Downloading | TaskStatus::Merging
            );
            let failed = matches!(task.status, TaskStatus::Failed(_));
            let pct = task.progress.clamp(0.0, 1.0);

            let frame_resp = Self::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;

                    // column widths: right = 3 ghost buttons (30) + primary (36) + 3 gaps (4)
                    let right_w = 30.0 * 3.0 + 36.0 + 4.0 * 3.0;
                    let left_w = (ui.available_width() - right_w - 12.0).max(120.0);

                    // ================= COLUMN 1: two rows (title / status line) =================
                    let left_h = ui
                        .vertical(|ui| {
                            ui.set_width(left_w);
                            ui.spacing_mut().item_spacing.y = 3.0;

                            // row 1: title (truncated; egui shows the full name on hover by itself)
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&final_filename)
                                        .strong().size(15.0).color(HIG_LABEL_PRIMARY),
                                )
                                .truncate(),
                            );

                            // row 2: status line
                            let sec = HIG_LABEL_SECONDARY;
                            let mono = |t: String, c: egui::Color32| {
                                egui::RichText::new(t).monospace().size(12.0).color(c)
                            };
                            let status: Option<(String, egui::Color32)> = match &task.status {
                                TaskStatus::Downloading => None,
                                TaskStatus::Queued => Some(("Queued".into(), sec)),
                                TaskStatus::Starting => Some(("Starting".into(), sec)),
                                TaskStatus::Merging => Some(("Merging".into(), HIG_PILL_BLUE_FG)),
                                TaskStatus::Completed => Some(("Completed".into(), HIG_SYSTEM_GREEN)),
                                TaskStatus::Failed(e) => Some((format!("Failed: {e}"), HIG_SYSTEM_RED)),
                                TaskStatus::Cancelled => Some(("Paused".into(), HIG_SYSTEM_YELLOW)),
                            };

                            let line = ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if let Some((s, c)) = &status {
                                    if failed {
                                        ui.add(egui::Label::new(mono(s.clone(), *c)).truncate());
                                    } else {
                                        ui.label(mono(s.clone(), *c));
                                    }
                                }
                                if !failed {
                                    if status.is_some() {
                                        ui.label(mono("·".into(), sec));
                                    }
                                    let detail = if running {
                                        format!("{:.1}% · {} · ETA {}", pct * 100.0, task.speed, task.eta)
                                    } else {
                                        format!("{:.1}%", pct * 100.0)
                                    };
                                    ui.label(mono(detail, sec));
                                }
                            });
                            // details tooltip lives on the status line, so it never doubles with the title's
                            if !failed {
                                line.response.on_hover_text(format!(
                                    "{} · {}\n{}",
                                    task.config.engine.short_label(),
                                    task.config.quality.label(),
                                    task.config.url
                                ));
                            }
                        })
                        .response
                        .rect
                        .height();

                    // ============ COLUMN 2: one row, centered vertically against column 1 ============
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_w, left_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            if ghost(ui, SvgIcon::Terminal, "Show log", task.show_raw_logs).clicked() {
                                task.show_raw_logs = !task.show_raw_logs;
                            }
                            if ghost(ui, SvgIcon::Folder, "Open output folder", false).clicked() {
                                open_external(task.config.save_dir.as_os_str());
                            }
                            if ghost(
                                ui,
                                SvgIcon::Close,
                                if task.status.is_terminal() { "Remove from queue" } else { "Cancel & remove" },
                                false,
                            )
                            .clicked()
                            {
                                if !task.status.is_terminal() {
                                    cancel_id = Some(task.id);
                                }
                                remove_id = Some(task.id);
                            }

                            // primary slot (always 36 wide so the column never shifts)
                            if task.status == TaskStatus::Completed {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(36.0, 32.0),
                                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                    |ui| inline_icon(ui, SvgIcon::Check, 18.0, HIG_SYSTEM_GREEN),
                                );
                            } else if running || task.status == TaskStatus::Queued {
                                if icon_button(
                                    ui, egui::vec2(36.0, 32.0), Some(SvgIcon::Pause),
                                    HIG_LABEL_PRIMARY, "", HIG_LABEL_PRIMARY,
                                    HIG_BG_TERTIARY, HIG_BG_ELEVATED_HOVER,
                                    egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT), 7.0,
                                )
                                .on_hover_text("Pause")
                                .clicked()
                                {
                                    cancel_id = Some(task.id);
                                }
                            } else if icon_button(
                                ui, egui::vec2(36.0, 32.0), Some(SvgIcon::Play),
                                HIG_SYSTEM_GREEN, "", HIG_LABEL_PRIMARY,
                                HIG_BG_TERTIARY, HIG_BG_ELEVATED_HOVER,
                                egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT), 7.0,
                            )
                            .on_hover_text(if failed { "Retry" } else { "Resume" })
                            .clicked()
                            {
                                retry_id = Some(task.id);
                            }
                        },
                    );
                });

                // ================= log panel (opens under the header) =================
                if task.show_raw_logs {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("task_raw_logs", task.id))
                        .max_height(150.0)
                        .auto_shrink([false, true])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            if task.logs.is_empty() {
                                ui.weak("Waiting for output...");
                            } else {
                                for line in &task.logs {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(line)
                                                .monospace().size(12.0).color(HIG_LABEL_SECONDARY),
                                        )
                                        .wrap(),
                                    );
                                }
                            }
                        });
                }

                ui.add_space(4.0); // keeps content off the progress strip
            });

            // ---- progress strip along the bottom edge (unchanged from before) ----
            {
                let inner = frame_resp.response.rect.shrink(1.0);
                let rr = egui::Rounding::same(11.0);
                let strip = egui::Rect::from_min_max(
                    egui::pos2(inner.left(), inner.bottom() - 3.0),
                    inner.right_bottom(),
                );
                let color = if task.status == TaskStatus::Completed { HIG_SYSTEM_GREEN }
                            else if failed { HIG_SYSTEM_RED }
                            else if task.status == TaskStatus::Cancelled { HIG_SYSTEM_YELLOW }
                            else { HIG_SYSTEM_BLUE };
                let painter = ui.painter();
                painter.with_clip_rect(strip).rect_filled(inner, rr, HIG_BG_INPUT_WELL);
                let fill_clip = egui::Rect::from_min_max(
                    strip.min,
                    egui::pos2(inner.left() + inner.width() * pct, strip.max.y),
                );
                painter.with_clip_rect(fill_clip).rect_filled(inner, rr, color);
            }

            ui.add_space(8.0);
        }

        if let Some(id) = cancel_id {
            let _ = self.cmd_tx.send(ManagerCommand::Cancel { id });
        }

        if let Some(id) = retry_id {
            if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                task.status = TaskStatus::Queued;
                task.progress = 0.0;
                task.segment_info = "-".to_string();
                task.speed = "-".to_string();
                task.eta = "-".to_string();
                task.logs.push("[Resume] Re-queueing task...".to_string());
                let binary_path = self.settings.active_binary_for(task.config.engine);
                let _ = self.cmd_tx.send(ManagerCommand::Enqueue {
                    id: task.id,
                    binary_path,
                    config: task.config.clone(),
                });
            }
        }

        if let Some(id) = remove_id {
            self.tasks.retain(|t| t.id != id);
        }
    }

    fn render_update_and_consent_banners(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        // Explicit consent banner when a tool release has no published SHA-256 checksum
        if let Some(tool) = self.pending_consent_tool {
            Self::card_frame()
                .stroke(egui::Stroke::new(1.0_f32, HIG_SYSTEM_YELLOW))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            HIG_SYSTEM_YELLOW,
                            format!(
                                "{} does not publish a SHA-256 checksum file on GitHub. Continue downloading over HTTPS?",
                                tool.display_name()
                            ),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                egui::vec2(76.0, 26.0),
                                None,
                                HIG_LABEL_PRIMARY,
                                "Cancel",
                                HIG_LABEL_PRIMARY,
                                HIG_BG_TERTIARY,
                                HIG_BG_ELEVATED_HOVER,
                                egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                                6.0,
                            )
                            .clicked()
                            {
                                self.pending_consent_tool = None;
                            }
                            if icon_button(
                                ui,
                                egui::vec2(124.0, 26.0),
                                None,
                                egui::Color32::WHITE,
                                "Download anyway",
                                egui::Color32::WHITE,
                                HIG_SYSTEM_BLUE,
                                HIG_SYSTEM_BLUE_HOVER,
                                egui::Stroke::NONE,
                                6.0,
                            )
                            .clicked()
                            {
                                self.force_start_tool_install(ctx, tool);
                            }
                        });
                    });
                });
            ui.add_space(10.0);
        }

        // Inline progress bar for any active tool installation
        let active_progress: Vec<(Tool, ToolInstallProgress)> = self
            .tool_progress
            .iter()
            .map(|(&t, p)| (t, p.clone()))
            .collect();
        for (tool, prog) in active_progress {
            Self::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}: {}", tool.display_name(), prog.stage))
                            .size(12.5)
                            .color(HIG_LABEL_PRIMARY),
                    );
                });
                ui.add_space(4.0);
                ui.add(
                    egui::ProgressBar::new(prog.fraction)
                        .desired_height(6.0)
                        .rounding(egui::Rounding::same(3.0))
                        .fill(HIG_SYSTEM_BLUE),
                );
            });
            ui.add_space(10.0);
        }

        // Non-modal update banner (top of main panel)
        let updates: Vec<(Tool, ReleaseInfo)> = self
            .available_updates
            .iter()
            .filter(|(t, _)| !self.tool_progress.contains_key(t))
            .map(|(&t, r)| (t, r.clone()))
            .collect();

        for (tool, info) in updates {
            Self::card_frame()
                .stroke(egui::Stroke::new(1.0_f32, HIG_SYSTEM_BLUE))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {} is available",
                                tool.display_name(),
                                info.version
                            ))
                            .strong()
                            .color(HIG_LABEL_PRIMARY),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                egui::vec2(64.0, 26.0),
                                None,
                                HIG_LABEL_SECONDARY,
                                "Later",
                                HIG_LABEL_SECONDARY,
                                HIG_BG_TERTIARY,
                                HIG_BG_ELEVATED_HOVER,
                                egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                                6.0,
                            )
                            .on_hover_text("Suppress this update notice for 24h")
                            .clicked()
                            {
                                let ts = self.settings.tool_settings_mut(tool);
                                ts.dismissed_version = Some(info.version.clone());
                                ts.last_update_check = Some(now_unix_secs());
                                let _ = self.settings.save();
                                self.available_updates.remove(&tool);
                            }

                            if icon_button(
                                ui,
                                egui::vec2(76.0, 26.0),
                                Some(SvgIcon::Download),
                                egui::Color32::WHITE,
                                "Update",
                                egui::Color32::WHITE,
                                HIG_SYSTEM_BLUE,
                                HIG_SYSTEM_BLUE_HOVER,
                                egui::Stroke::NONE,
                                6.0,
                            )
                            .clicked()
                            {
                                self.start_tool_install(ctx, tool);
                            }
                        });
                    });
                });
            ui.add_space(10.0);
        }
    }

    fn render_first_run_setup_panel(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let Some(report) = self.doctor_report.clone() else {
            return;
        };

        let ytdlp_missing = report.ytdlp.as_ref().is_none_or(|r| !r.runnable);
        let m3u8_missing = report.m3u8dl.as_ref().is_none_or(|r| !r.runnable);
        let deno_missing = report.js_runtime.as_ref().is_none_or(|r| !r.runnable);
        let ffmpeg_missing = report.ffmpeg.as_ref().is_none_or(|r| !r.runnable);
        let arch = Arch::current();

        Self::card_frame()
            .stroke(egui::Stroke::new(1.0_f32, HIG_SYSTEM_BLUE))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("First-Run Tool Setup")
                        .strong()
                        .size(16.0)
                        .color(HIG_LABEL_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "No tool binaries are bundled with this app. Download the missing tools below into your app data folder, or skip to configure paths manually.",
                    )
                    .size(12.5)
                    .color(HIG_LABEL_SECONDARY),
                );
                ui.add_space(8.0);

                let describe = |tool: Tool| -> String {
                    arch.and_then(|a| release_spec(tool, std::env::consts::OS, a))
                        .map(|s| {
                            format!(
                                "{}  ({}  ·  github.com/{}/{})",
                                tool.display_name(),
                                s.approx_size,
                                s.repo_owner,
                                s.repo_name
                            )
                        })
                        .unwrap_or_else(|| tool.display_name().to_string())
                };

                if ytdlp_missing {
                    ui.horizontal(|ui| {
                        inline_icon(ui, SvgIcon::Download, 13.0, HIG_SYSTEM_BLUE);
                        ui.label(describe(Tool::YtDlp));
                    });
                }
                if m3u8_missing {
                    ui.horizontal(|ui| {
                        inline_icon(ui, SvgIcon::Download, 13.0, HIG_SYSTEM_BLUE);
                        ui.label(describe(Tool::M3u8Dl));
                    });
                }
                if deno_missing {
                    ui.add_space(2.0);
                    Self::square_checkbox(
                        ui,
                        &mut self.first_run_install_deno,
                        &format!("{} — optional, needed for YouTube", describe(Tool::JsRuntime)),
                    );
                }

                if ffmpeg_missing {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            HIG_SYSTEM_YELLOW,
                            "ffmpeg is missing (detect-only, never downloaded):",
                        );
                        if ui.small_button("Copy install command").clicked() {
                            ui.output_mut(|o| {
                                o.copied_text = ffmpeg_install_instructions().to_string()
                            });
                        }
                    });
                    ui.label(
                        egui::RichText::new(ffmpeg_install_instructions())
                            .monospace()
                            .size(11.5)
                            .color(HIG_LABEL_SECONDARY),
                    );
                }

                if let Some(ref err) = self.first_run_error {
                    ui.add_space(6.0);
                    ui.colored_label(
                        HIG_SYSTEM_RED,
                        format!("Setup error (check internet connection): {}", err),
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let busy = !self.tool_progress.is_empty();
                    ui.add_enabled_ui(!busy, |ui| {
                        let dl_label = if self.first_run_error.is_some() {
                            "Retry"
                        } else {
                            "Download"
                        };
                        if icon_button(
                            ui,
                            egui::vec2(118.0, 32.0),
                            Some(SvgIcon::Download),
                            egui::Color32::WHITE,
                            dl_label,
                            egui::Color32::WHITE,
                            HIG_SYSTEM_BLUE,
                            HIG_SYSTEM_BLUE_HOVER,
                            egui::Stroke::NONE,
                            7.0,
                        )
                        .clicked()
                        {
                            if ytdlp_missing {
                                self.force_start_tool_install(ctx, Tool::YtDlp);
                            }
                            if m3u8_missing {
                                self.force_start_tool_install(ctx, Tool::M3u8Dl);
                            }
                            if deno_missing && self.first_run_install_deno {
                                self.force_start_tool_install(ctx, Tool::JsRuntime);
                            }
                        }
                    });

                    if icon_button(
                        ui,
                        egui::vec2(210.0, 32.0),
                        None,
                        HIG_LABEL_SECONDARY,
                        "Skip (I'll set paths manually)",
                        HIG_LABEL_SECONDARY,
                        HIG_BG_TERTIARY,
                        HIG_BG_ELEVATED_HOVER,
                        egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                        7.0,
                    )
                    .clicked()
                    {
                        self.settings.first_run_skipped = true;
                        let _ = self.settings.save();
                        self.active_view = ActiveView::SettingsTools;
                    }
                });
            });
        ui.add_space(12.0);
    }

    fn render_settings_tools_panel(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Settings  ·  Tools & Dependencies")
                    .strong()
                    .size(16.0)
                    .color(HIG_LABEL_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let recheck_label = if self.is_running_doctor {
                    "Checking..."
                } else {
                    "Re-run doctor"
                };
                if icon_button(
                    ui,
                    egui::vec2(112.0, 28.0),
                    Some(SvgIcon::Search),
                    HIG_LABEL_PRIMARY,
                    recheck_label,
                    HIG_LABEL_PRIMARY,
                    HIG_BG_TERTIARY,
                    HIG_BG_ELEVATED_HOVER,
                    egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT),
                    7.0,
                )
                .clicked()
                {
                    self.trigger_doctor_check(ctx);
                }
            });
        });

        ui.add_space(8.0);

        let report = self.doctor_report.clone();

        // Tool cards: yt-dlp, N_m3u8DL-RE, Deno (JS Runtime), ffmpeg
        for tool in [Tool::YtDlp, Tool::M3u8Dl, Tool::JsRuntime, Tool::Ffmpeg] {
            let resolved = report.as_ref().and_then(|r| resolved_for_tool(r, tool));
            let update_avail = self.available_updates.get(&tool).cloned();
            let installing = self.tool_progress.get(&tool).cloned();

            let (dot_color, version_str, source_label, path_str) = match &resolved {
                Some(r) if r.runnable => {
                    let dot = if update_avail.is_some() {
                        HIG_SYSTEM_YELLOW
                    } else {
                        HIG_SYSTEM_GREEN
                    };
                    (
                        dot,
                        r.version
                            .clone()
                            .unwrap_or_else(|| "installed".to_string()),
                        Some(r.source.label()),
                        r.path.to_string_lossy().to_string(),
                    )
                }
                Some(r) => (
                    HIG_SYSTEM_RED,
                    "Broken (--version failed)".to_string(),
                    Some(r.source.label()),
                    r.path.to_string_lossy().to_string(),
                ),
                None => (
                    HIG_SYSTEM_RED,
                    "Not found".to_string(),
                    None,
                    "—".to_string(),
                ),
            };

            Self::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Status dot
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.5, dot_color);

                    ui.label(
                        egui::RichText::new(tool.display_name())
                            .strong()
                            .size(14.5)
                            .color(HIG_LABEL_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(&version_str)
                            .monospace()
                            .size(12.0)
                            .color(HIG_LABEL_SECONDARY),
                    );
                    if let Some(src) = source_label {
                        Self::pill_badge(ui, src, HIG_BG_TERTIARY, HIG_LABEL_SECONDARY);
                    }
                    if let Some(ref upd) = update_avail {
                        Self::pill_badge(
                            ui,
                            &format!("Update: {}", upd.version),
                            HIG_PILL_BLUE_BG,
                            HIG_PILL_BLUE_FG,
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let border = egui::Stroke::new(1.0_f32, HIG_BORDER_INPUT);
                        let has_custom = self.settings.tool_settings(tool).custom_path.is_some();

                        if has_custom
                            && icon_button(
                                ui,
                                egui::vec2(114.0, 26.0),
                                None,
                                HIG_LABEL_SECONDARY,
                                "Reset to default",
                                HIG_LABEL_SECONDARY,
                                HIG_BG_TERTIARY,
                                HIG_BG_ELEVATED_HOVER,
                                border,
                                6.0,
                            )
                            .clicked()
                        {
                            self.settings.tool_settings_mut(tool).custom_path = None;
                            let _ = self.settings.save();
                            self.trigger_doctor_check(ctx);
                        }

                        if tool.is_downloadable() && installing.is_none() {
                            if update_avail.is_some() || resolved.is_none() {
                                let label = if resolved.is_none() {
                                    "Install"
                                } else {
                                    "Update"
                                };
                                if icon_button(
                                    ui,
                                    egui::vec2(76.0, 26.0),
                                    Some(SvgIcon::Download),
                                    egui::Color32::WHITE,
                                    label,
                                    egui::Color32::WHITE,
                                    HIG_SYSTEM_BLUE,
                                    HIG_SYSTEM_BLUE_HOVER,
                                    egui::Stroke::NONE,
                                    6.0,
                                )
                                .clicked()
                                {
                                    self.start_tool_install(ctx, tool);
                                }
                            } else if icon_button(
                                ui,
                                egui::vec2(124.0, 26.0),
                                None,
                                HIG_LABEL_PRIMARY,
                                "Check for updates",
                                HIG_LABEL_PRIMARY,
                                HIG_BG_TERTIARY,
                                HIG_BG_ELEVATED_HOVER,
                                border,
                                6.0,
                            )
                            .clicked()
                            {
                                self.settings.tool_settings_mut(tool).last_update_check =
                                    Some(now_unix_secs());
                                self.settings.tool_settings_mut(tool).dismissed_version = None;
                                let _ = self.settings.save();
                                spawn_check_update(tool, self.update_tx.clone(), ctx.clone());
                            }
                        }

                        if icon_button(
                            ui,
                            egui::vec2(82.0, 26.0),
                            Some(SvgIcon::Folder),
                            HIG_SYSTEM_YELLOW,
                            "Browse…",
                            HIG_LABEL_PRIMARY,
                            HIG_BG_TERTIARY,
                            HIG_BG_ELEVATED_HOVER,
                            border,
                            6.0,
                        )
                        .clicked()
                        {
                            self.apply_fix_action(ctx, ui, FixAction::Browse(tool));
                        }
                    });
                });

                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&path_str)
                            .monospace()
                            .size(11.5)
                            .color(HIG_LABEL_SECONDARY),
                    )
                    .truncate(),
                )
                .on_hover_text(&path_str);

                if let Some(prog) = installing {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&prog.stage)
                            .size(11.5)
                            .color(HIG_PILL_BLUE_FG),
                    );
                    ui.add(
                        egui::ProgressBar::new(prog.fraction)
                            .desired_height(5.0)
                            .rounding(egui::Rounding::same(2.5))
                            .fill(HIG_SYSTEM_BLUE),
                    );
                }
            });
            ui.add_space(8.0);
        }

        // Dependency Doctor Summary list
        if let Some(report) = report {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Dependency Doctor")
                    .strong()
                    .size(14.5)
                    .color(HIG_LABEL_PRIMARY),
            );
            ui.add_space(6.0);

            Self::card_frame().show(ui, |ui| {
                for (i, dep) in report.deps.iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        let (color, state_text) = match &dep.state {
                            DepState::Ok { version, source } => (
                                HIG_SYSTEM_GREEN,
                                format!("OK ({} · {})", version, source.label()),
                            ),
                            DepState::Missing => (HIG_SYSTEM_RED, "Missing".to_string()),
                            DepState::Broken(msg) => (HIG_SYSTEM_YELLOW, msg.clone()),
                        };

                        ui.label(
                            egui::RichText::new(dep.name)
                                .strong()
                                .size(13.0)
                                .color(HIG_LABEL_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(dep.required_for)
                                .size(11.5)
                                .color(HIG_LABEL_SECONDARY),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(fix) = dep.fix.clone() {
                                let label = match &fix {
                                    FixAction::Install(_) => "Install",
                                    FixAction::Browse(_) => "Browse…",
                                    FixAction::CopyFfmpegInstall => "Copy install cmd",
                                    FixAction::OpenDocs(_) => "Docs",
                                };
                                if ui.small_button(label).clicked() {
                                    self.apply_fix_action(ctx, ui, fix);
                                }
                            }
                            ui.colored_label(color, state_text);
                        });
                    });
                }
            });
        }
    }
}

fn resolved_for_tool(report: &DoctorReport, tool: Tool) -> Option<ResolvedBinary> {
    match tool {
        Tool::YtDlp => report.ytdlp.clone(),
        Tool::M3u8Dl => report.m3u8dl.clone(),
        Tool::Ffmpeg => report.ffmpeg.clone(),
        Tool::JsRuntime => report.js_runtime.clone(),
    }
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

impl eframe::App for StrimApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_keyboard_zoom(ctx);
        self.process_engine_events();
        self.process_tool_events(ctx);

        egui::TopBottomPanel::top("top_header_bar")
            .frame(
                egui::Frame::none()
                    .fill(HIG_BG_PRIMARY)
                    .stroke(egui::Stroke::new(1.0_f32, HIG_SEPARATOR))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                self.render_top_bar(ctx, ui);
                if let Some((msg, is_err)) = &self.status_banner.clone() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let color = if *is_err {
                            HIG_SYSTEM_RED
                        } else {
                            HIG_SYSTEM_GREEN
                        };
                        ui.colored_label(color, msg);
                        if icon_button(
                            ui,
                            egui::vec2(22.0, 22.0),
                            Some(SvgIcon::Close),
                            HIG_LABEL_SECONDARY,
                            "",
                            HIG_LABEL_SECONDARY,
                            egui::Color32::TRANSPARENT,
                            HIG_BG_TERTIARY,
                            egui::Stroke::NONE,
                            4.0,
                        )
                        .clicked()
                        {
                            self.status_banner = None;
                        }
                    });
                }
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(HIG_BG_PRIMARY)
                    .inner_margin(egui::Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("main_central_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_update_and_consent_banners(ctx, ui);

                        if self.should_show_first_run_setup()
                            && self.active_view == ActiveView::Downloads
                        {
                            self.render_first_run_setup_panel(ctx, ui);
                        }

                        match self.active_view {
                            ActiveView::Downloads => {
                                self.render_new_task_panel(ctx, ui);
                                ui.add_space(14.0);
                                self.render_queue_panel(ui);
                            }
                            ActiveView::SettingsTools => {
                                self.render_settings_tools_panel(ctx, ui);
                            }
                        }
                    });
            });
    }
}

fn open_external(target: &std::ffi::OsStr) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(target)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(target).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(
            sanitize_filename("Sample: Video/Test?"),
            "Sample_ Video_Test_"
        );
    }
}
