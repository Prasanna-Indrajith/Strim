use crate::command::{format_shell_preview, parse_smart_input};
use crate::config::AppSettings;
use crate::engine::{spawn_queue_engine, ManagerCommand, TaskEvent};
use crate::model::{
    is_binary_available, DownloadConfig, DownloadTask, DownloaderEngine, FetchedMediaInfo,
    HeaderEntry, MuxFormat, ProxyMode, TaskStatus, VideoQuality,
};
use eframe::egui;
use tokio::sync::mpsc;
use uuid::Uuid;

// Dark Slate Color Palette
const BG_ROOT: egui::Color32 = egui::Color32::from_rgb(13, 15, 20);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(20, 23, 30);
const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(14, 16, 22);
const BG_BTN_SECONDARY: egui::Color32 = egui::Color32::from_rgb(35, 39, 51);
const BG_BTN_HOVER: egui::Color32 = egui::Color32::from_rgb(48, 53, 68);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(42, 47, 62);
const BORDER_INPUT: egui::Color32 = egui::Color32::from_rgb(48, 54, 70);

const ACCENT_BLUE: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);
const BADGE_BLUE_BG: egui::Color32 = egui::Color32::from_rgb(24, 43, 73);
const BADGE_BLUE_FG: egui::Color32 = egui::Color32::from_rgb(96, 165, 250);
const BADGE_GREEN_BG: egui::Color32 = egui::Color32::from_rgb(18, 49, 35);
const BADGE_GREEN_FG: egui::Color32 = egui::Color32::from_rgb(74, 222, 128);
const BADGE_GRAY_BG: egui::Color32 = egui::Color32::from_rgb(35, 39, 50);
const BADGE_GRAY_FG: egui::Color32 = egui::Color32::from_rgb(161, 168, 184);
const DANGER_RED: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);
const FOLDER_GOLD: egui::Color32 = egui::Color32::from_rgb(245, 194, 66);

const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(138, 148, 166);

pub struct M3u8FrontendApp {
    pub settings: AppSettings,
    pub draft: DownloadConfig,
    pub status_banner: Option<(String, bool)>,
    pub advanced_open: bool,

    // Fetched Video Info preview state
    pub is_fetching_info: bool,
    pub fetched_info: Option<FetchedMediaInfo>,

    // Unified Queue state
    pub tasks: Vec<DownloadTask>,

    // Async communication channels
    cmd_tx: mpsc::UnboundedSender<ManagerCommand>,
    evt_rx: mpsc::UnboundedReceiver<TaskEvent>,
}

impl M3u8FrontendApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);
        Self::configure_theme(&cc.egui_ctx);

        let mut draft = DownloadConfig::default();
        draft.engine = settings.preferred_engine;
        draft.save_dir = settings.default_save_dir.clone();

        let (cmd_tx, evt_rx) = spawn_queue_engine(cc.egui_ctx.clone());
        let _ = cmd_tx.send(ManagerCommand::SetMaxConcurrent(settings.max_concurrent));

        Self {
            settings,
            draft,
            status_banner: None,
            advanced_open: true,
            is_fetching_info: false,
            fetched_info: None,
            tasks: Vec::new(),
            cmd_tx,
            evt_rx,
        }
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
        visuals.panel_fill = BG_ROOT;
        visuals.window_fill = BG_CARD;
        visuals.extreme_bg_color = BG_INPUT;
        visuals.faint_bg_color = BG_BTN_SECONDARY;
        visuals.override_text_color = Some(TEXT_PRIMARY);

        visuals.selection.bg_fill = ACCENT_BLUE;
        visuals.selection.stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.hyperlink_color = BADGE_BLUE_FG;

        // Note: egui uses widget rounding for both buttons and small check/radio boxes;
        // a 4px subtle rounding keeps checkboxes crisp and square-with-rounded-corners
        // while cards and inputs use explicit rounded frames.
        visuals.window_rounding = egui::Rounding::same(12.0);
        visuals.menu_rounding = egui::Rounding::same(8.0);

        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_MUTED);
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

        visuals.widgets.inactive.bg_fill = BG_BTN_SECONDARY;
        visuals.widgets.inactive.weak_bg_fill = BG_BTN_SECONDARY;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_INPUT);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.2_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.rounding = egui::Rounding::same(4.0);

        visuals.widgets.hovered.bg_fill = BG_BTN_HOVER;
        visuals.widgets.hovered.weak_bg_fill = BG_BTN_HOVER;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, ACCENT_BLUE);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.widgets.hovered.rounding = egui::Rounding::same(4.0);

        visuals.widgets.active.bg_fill = ACCENT_BLUE;
        visuals.widgets.active.weak_bg_fill = ACCENT_BLUE;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, egui::Color32::WHITE);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
        visuals.widgets.active.rounding = egui::Rounding::same(4.0);

        visuals.widgets.open.bg_fill = BG_BTN_SECONDARY;
        visuals.widgets.open.weak_bg_fill = BG_BTN_SECONDARY;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.2_f32, ACCENT_BLUE);
        visuals.widgets.open.rounding = egui::Rounding::same(4.0);

        style.visuals = visuals;
        ctx.set_style(style);
    }

    /// Rounded card container with visible border
    fn card_frame() -> egui::Frame {
        egui::Frame::none()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.2_f32, BORDER_SUBTLE))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::symmetric(18.0, 16.0))
    }

    /// Rounded input field container with clean border so single-line inputs always have rounded borders
    fn rounded_input(
        ui: &mut egui::Ui,
        width: f32,
        height: f32,
        text: &mut String,
        hint: &str,
    ) -> egui::Response {
        egui::Frame::none()
            .fill(BG_INPUT)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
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

    /// Custom crisp square checkbox with 3.5px rounded corners and vector checkmark
    fn square_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> egui::Response {
        let spacing = 7.0;
        let box_size = 16.0;
        let galley = if label.is_empty() {
            None
        } else {
            Some(ui.painter().layout_no_wrap(
                label.to_string(),
                egui::FontId::proportional(13.0),
                TEXT_PRIMARY,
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
                (ACCENT_BLUE, ACCENT_BLUE)
            } else if response.hovered() {
                (BG_BTN_HOVER, ACCENT_BLUE)
            } else {
                (BG_INPUT, BORDER_INPUT)
            };

            ui.painter()
                .rect_filled(box_rect, egui::Rounding::same(3.5), bg);
            ui.painter().rect_stroke(
                box_rect,
                egui::Rounding::same(3.5),
                egui::Stroke::new(1.2_f32, border),
            );

            // Vector checkmark inside the square box
            if *checked {
                let p1 = egui::pos2(box_rect.min.x + 3.8, box_rect.center().y + 0.3);
                let p2 = egui::pos2(box_rect.min.x + 6.8, box_rect.max.y - 4.0);
                let p3 = egui::pos2(box_rect.max.x - 3.5, box_rect.min.y + 4.2);
                let stroke = egui::Stroke::new(2.0_f32, egui::Color32::WHITE);
                ui.painter().line_segment([p1, p2], stroke);
                ui.painter().line_segment([p2, p3], stroke);
            }

            if let Some(g) = galley {
                let text_pos = egui::pos2(
                    box_rect.max.x + spacing,
                    rect.center().y - g.size().y * 0.5,
                );
                ui.painter().galley(text_pos, g, TEXT_PRIMARY);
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
                                Some((format!("x Fetch Info failed: {}", err), true));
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

        let _ = self.cmd_tx.send(ManagerCommand::FetchInfo {
            ytdlp_path: self.settings.active_binary_for(DownloaderEngine::YtDlp),
            config: self.draft.clone(),
        });
    }

    fn enqueue_current_draft(&mut self) {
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
        let mut list = vec![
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

        if let Some(info) = &self.fetched_info {
            for &h in &info.resolutions {
                let q = VideoQuality::from_height(h);
                if !list.contains(&q) {
                    list.push(q);
                }
            }
        }

        if let VideoQuality::CustomHeight(_) = self.draft.quality {
            if !list.contains(&self.draft.quality) {
                list.push(self.draft.quality);
            }
        }

        let mut heights: Vec<VideoQuality> = list
            .into_iter()
            .filter(|q| q.height().is_some())
            .collect();
        heights.sort_by(|a, b| b.height().cmp(&a.height()));

        let mut final_list = vec![VideoQuality::Best];
        final_list.extend(heights);
        final_list.push(VideoQuality::AudioMp3);
        final_list.push(VideoQuality::AudioM4a);
        final_list
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("↓ Downloader")
                    .strong()
                    .size(16.0)
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);

            // Engine Switcher: Blue active pill vs muted text button
            for eng in [DownloaderEngine::YtDlp, DownloaderEngine::Nm3u8dlRe] {
                let selected = self.draft.engine == eng;
                let btn = egui::Button::new(
                    egui::RichText::new(eng.short_label())
                        .size(13.0)
                        .strong()
                        .color(if selected {
                            egui::Color32::WHITE
                        } else {
                            TEXT_MUTED
                        }),
                )
                .fill(if selected {
                    ACCENT_BLUE
                } else {
                    egui::Color32::TRANSPARENT
                })
                .stroke(if selected {
                    egui::Stroke::NONE
                } else {
                    egui::Stroke::new(1.0_f32, BORDER_SUBTLE)
                })
                .rounding(egui::Rounding::same(7.0));

                if ui.add(btn).on_hover_text(eng.label()).clicked() {
                    self.draft.engine = eng;
                    self.settings.preferred_engine = eng;
                    let _ = self.settings.save();
                }
            }

            let active_bin = self.settings.active_binary_for(self.draft.engine);
            if !is_binary_available(&active_bin) {
                ui.colored_label(DANGER_RED, "x Binary missing");
                if ui.small_button("Locate...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        match self.draft.engine {
                            DownloaderEngine::YtDlp => self.settings.ytdlp_binary_path = path,
                            DownloaderEngine::Nm3u8dlRe => self.settings.binary_path = path,
                        }
                        let _ = self.settings.save();
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Standard Zoom [ - ] 115% [ + ] Buttons
                let plus_btn = egui::Button::new(
                    egui::RichText::new("+")
                        .strong()
                        .size(14.0)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_BTN_SECONDARY)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(6.0));

                if ui
                    .add_sized([28.0, 26.0], plus_btn)
                    .on_hover_text("Zoom In (Ctrl + +)")
                    .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale + 0.10);
                }

                let pct = (self.settings.ui_scale * 100.0).round() as i32;
                let pct_btn = egui::Button::new(
                    egui::RichText::new(format!("{}%", pct))
                        .monospace()
                        .size(12.5)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_INPUT)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(6.0));

                if ui
                    .add_sized([52.0, 26.0], pct_btn)
                    .on_hover_text("Click to reset zoom to 115%")
                    .clicked()
                {
                    self.set_ui_scale(ctx, 1.15);
                }

                let minus_btn = egui::Button::new(
                    egui::RichText::new("−")
                        .strong()
                        .size(14.0)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_BTN_SECONDARY)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(6.0));

                if ui
                    .add_sized([28.0, 26.0], minus_btn)
                    .on_hover_text("Zoom Out (Ctrl + -)")
                    .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale - 0.10);
                }

                ui.label(egui::RichText::new("Zoom").size(12.5).color(TEXT_MUTED));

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
                        .color(TEXT_MUTED),
                );
            });
        });
    }

    fn render_new_task_panel(&mut self, ui: &mut egui::Ui) {
        Self::card_frame().show(ui, |ui| {
            let avail_w = ui.available_width();

            // Row 1: URL Input + Fetch Button + Blue Download Button
            ui.horizontal(|ui| {
                let download_btn_w = 116.0;
                let fetch_btn_w = 64.0;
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

                if url_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.enqueue_current_draft();
                }

                ui.add_enabled_ui(!self.is_fetching_info, |ui| {
                    let label = if self.is_fetching_info {
                        "..."
                    } else {
                        "Fetch"
                    };
                    let fetch_btn = egui::Button::new(
                        egui::RichText::new(label).size(12.5).color(TEXT_PRIMARY),
                    )
                    .fill(BG_BTN_SECONDARY)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                    .rounding(egui::Rounding::same(7.0));

                    if ui
                        .add_sized([fetch_btn_w, 34.0], fetch_btn)
                        .on_hover_text("Fetch video title & available resolutions")
                        .clicked()
                    {
                        self.trigger_fetch_info();
                    }
                });

                let dl_btn = egui::Button::new(
                    egui::RichText::new("↓ Download")
                        .strong()
                        .size(13.5)
                        .color(egui::Color32::WHITE),
                )
                .fill(ACCENT_BLUE)
                .stroke(egui::Stroke::NONE)
                .rounding(egui::Rounding::same(8.0));

                if ui.add_sized([download_btn_w, 34.0], dl_btn).clicked() {
                    self.enqueue_current_draft();
                }
            });

            // Optional Fetched Resolutions quick-bar
            if let Some(info) = self.fetched_info.clone() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "• {}  ·  {}  ·  {}",
                            info.title, info.uploader, info.duration_str
                        ))
                        .size(12.0)
                        .color(BADGE_BLUE_FG),
                    );
                    for &res_h in &info.resolutions {
                        let target_q = VideoQuality::from_height(res_h);
                        let is_sel = self.draft.quality == target_q;
                        let res_btn = egui::Button::new(
                            egui::RichText::new(format!("{}p", res_h))
                                .size(11.5)
                                .color(if is_sel {
                                    egui::Color32::WHITE
                                } else {
                                    TEXT_PRIMARY
                                }),
                        )
                        .fill(if is_sel { ACCENT_BLUE } else { BG_BTN_SECONDARY })
                        .rounding(egui::Rounding::same(6.0));

                        if ui.add(res_btn).clicked() {
                            self.draft.quality = target_q;
                        }
                    }
                });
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
                    ui.label(egui::RichText::new("File name").size(12.0).color(TEXT_MUTED));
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
                    ui.label(egui::RichText::new("Quality").size(12.0).color(TEXT_MUTED));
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
                    ui.label(egui::RichText::new("Container").size(12.0).color(TEXT_MUTED));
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

                // Col 4: Threads
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Threads").size(12.0).color(TEXT_MUTED));
                    let mut threads_str = self.draft.thread_count.to_string();
                    if Self::rounded_input(ui, col_w, 32.0, &mut threads_str, "8").changed() {
                        if let Ok(val) = threads_str.trim().parse::<u32>() {
                            self.draft.thread_count = val.clamp(1, 64);
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Row 3: Save to (Directory path + Browse... button)
            ui.label(egui::RichText::new("Save to").size(12.0).color(TEXT_MUTED));
            ui.horizontal(|ui| {
                let browse_w = 104.0;
                let dir_w = (avail_w - browse_w - 10.0).max(160.0);
                let mut dir_str = self.draft.save_dir.to_string_lossy().to_string();
                if Self::rounded_input(ui, dir_w, 32.0, &mut dir_str, "/path/to/downloads").changed()
                {
                    self.draft.save_dir = std::path::PathBuf::from(dir_str);
                    self.settings.default_save_dir = self.draft.save_dir.clone();
                    let _ = self.settings.save();
                }

                let browse_btn = egui::Button::new(
                    egui::RichText::new("Browse...")
                        .size(13.0)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_BTN_SECONDARY)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(7.0));

                if ui.add_sized([browse_w, 32.0], browse_btn).clicked() {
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

            // Row 5: Collapsible Advanced Section with live summary header
            let active_headers = self.draft.headers.iter().filter(|h| h.enabled).count();
            let mut summary_parts = vec![format!("{} header(s)", active_headers)];
            if let Some(range) = self.draft.effective_trim_range() {
                summary_parts.push(format!("trim {}", range));
            }
            let adv_label = format!(
                "{} Advanced  ·  {}",
                if self.advanced_open { "▾" } else { "▸" },
                summary_parts.join("  ·  ")
            );

            if ui
                .add(
                    egui::Button::new(egui::RichText::new(adv_label).size(12.5).color(TEXT_MUTED))
                        .frame(false),
                )
                .clicked()
            {
                self.advanced_open = !self.advanced_open;
            }

            if self.advanced_open {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);

                // Trim Start -> End + Proxy Dropdown
                ui.horizontal_wrapped(|ui| {
                    Self::square_checkbox(ui, &mut self.draft.trim_enabled, "Trim");
                    Self::rounded_input(ui, 76.0, 28.0, &mut self.draft.trim_start, "00:00");
                    ui.label(egui::RichText::new("→").color(TEXT_MUTED));
                    Self::rounded_input(ui, 76.0, 28.0, &mut self.draft.trim_end, "20:00");

                    ui.add_space(18.0);
                    ui.label(egui::RichText::new("Proxy").size(12.5).color(TEXT_MUTED));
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

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let bin = self.settings.active_binary_for(self.draft.engine);
                        let preview = format_shell_preview(&bin, &self.draft);
                        if ui
                            .small_button("Copy CLI")
                            .on_hover_text("Copy generated command line")
                            .clicked()
                        {
                            ui.output_mut(|o| o.copied_text = preview);
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Custom request headers")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(2.0);

                let mut remove_idx: Option<usize> = None;
                for (idx, header) in self.draft.headers.iter_mut().enumerate() {
                    let row_w = ui.available_width();
                    let key_w = (row_w * 0.22).clamp(125.0, 195.0);
                    let val_w = (row_w - key_w - 64.0).max(140.0);

                    ui.horizontal(|ui| {
                        Self::square_checkbox(ui, &mut header.enabled, "");
                        Self::rounded_input(ui, key_w, 30.0, &mut header.key, "Header");
                        Self::rounded_input(ui, val_w, 30.0, &mut header.value, "Value");
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("×").color(DANGER_RED).size(16.0).strong(),
                                )
                                .frame(false),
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
                let add_hdr_btn = egui::Button::new(
                    egui::RichText::new("+ Add header")
                        .size(12.5)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_BTN_SECONDARY)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(7.0));

                if ui.add_sized([110.0, 28.0], add_hdr_btn).clicked() {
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
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            Self::pill_badge(
                ui,
                &format!("{} active", active_count),
                BADGE_BLUE_BG,
                BADGE_BLUE_FG,
            );
            Self::pill_badge(
                ui,
                &format!("{} done", completed_count),
                BADGE_GREEN_BG,
                BADGE_GREEN_FG,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clear_btn = egui::Button::new(
                    egui::RichText::new("Clear finished")
                        .size(12.5)
                        .color(TEXT_MUTED),
                )
                .fill(BG_BTN_SECONDARY)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                .rounding(egui::Rounding::same(7.0));

                if ui.add_sized([105.0, 28.0], clear_btn).clicked() {
                    self.tasks.retain(|t| !t.status.is_terminal());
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
                            .color(TEXT_MUTED),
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

            Self::card_frame().show(ui, |ui| {
                // Card Row 1: Bold Filename on left | Pause/Resume, Open Folder, Remove buttons on right
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&final_filename)
                            .strong()
                            .size(15.0)
                            .color(TEXT_PRIMARY),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // Red × Button (Cancel if active, Remove if terminal)
                        let x_btn = egui::Button::new(
                            egui::RichText::new("×")
                                .color(DANGER_RED)
                                .size(16.0)
                                .strong(),
                        )
                        .fill(BG_BTN_SECONDARY)
                        .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                        .rounding(egui::Rounding::same(7.0));

                        if ui
                            .add_sized([34.0, 28.0], x_btn)
                            .on_hover_text(if task.status.is_terminal() {
                                "Remove from queue"
                            } else {
                                "Cancel & remove"
                            })
                            .clicked()
                        {
                            if !task.status.is_terminal() {
                                cancel_id = Some(task.id);
                            }
                            remove_id = Some(task.id);
                        }

                        // Open Folder Button (Vector folder glyph / clean text)
                        let folder_btn = egui::Button::new(
                            egui::RichText::new("Folder")
                                .color(FOLDER_GOLD)
                                .size(12.0)
                                .strong(),
                        )
                        .fill(BG_BTN_SECONDARY)
                        .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                        .rounding(egui::Rounding::same(7.0));

                        if ui
                            .add_sized([56.0, 28.0], folder_btn)
                            .on_hover_text("Open output folder")
                            .clicked()
                        {
                            let _ = std::process::Command::new("xdg-open")
                                .arg(&task.config.save_dir)
                                .spawn();
                        }

                        // Pause / Resume Button
                        if task.status.is_active() || task.status == TaskStatus::Queued {
                            let pause_btn = egui::Button::new(
                                egui::RichText::new("|| Pause")
                                    .size(12.5)
                                    .color(TEXT_PRIMARY),
                            )
                            .fill(BG_BTN_SECONDARY)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                            .rounding(egui::Rounding::same(7.0));

                            if ui.add_sized([74.0, 28.0], pause_btn).clicked() {
                                cancel_id = Some(task.id);
                            }
                        } else if task.status != TaskStatus::Completed {
                            let resume_btn = egui::Button::new(
                                egui::RichText::new("▸ Resume")
                                    .size(12.5)
                                    .color(TEXT_PRIMARY),
                            )
                            .fill(BG_BTN_SECONDARY)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_INPUT))
                            .rounding(egui::Rounding::same(7.0));

                            if ui.add_sized([80.0, 28.0], resume_btn).clicked() {
                                retry_id = Some(task.id);
                            }
                        }
                    });
                });

                ui.add_space(4.0);

                // Card Row 2: Pill badges -> [yt-dlp] [240p] [Downloading]
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Self::pill_badge(
                        ui,
                        task.config.engine.short_label(),
                        BADGE_GRAY_BG,
                        BADGE_GRAY_FG,
                    );
                    Self::pill_badge(
                        ui,
                        &task.config.quality.label(),
                        BADGE_GRAY_BG,
                        BADGE_GRAY_FG,
                    );

                    let (st_bg, st_fg, st_label) = match &task.status {
                        TaskStatus::Queued => (BADGE_GRAY_BG, BADGE_GRAY_FG, "Queued".to_string()),
                        TaskStatus::Starting => {
                            (BADGE_BLUE_BG, BADGE_BLUE_FG, "Starting".to_string())
                        }
                        TaskStatus::Downloading => {
                            (BADGE_BLUE_BG, BADGE_BLUE_FG, "Downloading".to_string())
                        }
                        TaskStatus::Merging => {
                            (BADGE_BLUE_BG, BADGE_BLUE_FG, "Merging".to_string())
                        }
                        TaskStatus::Completed => {
                            (BADGE_GREEN_BG, BADGE_GREEN_FG, "Completed".to_string())
                        }
                        TaskStatus::Failed(err) => (
                            egui::Color32::from_rgb(60, 20, 24),
                            DANGER_RED,
                            format!("Failed: {}", err),
                        ),
                        TaskStatus::Cancelled => {
                            (BADGE_GRAY_BG, BADGE_GRAY_FG, "Paused".to_string())
                        }
                    };
                    Self::pill_badge(ui, &st_label, st_bg, st_fg);
                });

                ui.add_space(6.0);

                // Card Row 3: Slim rounded progress bar with centered percentage
                let pct_text = format!("{:.1}%", task.progress * 100.0);
                ui.add(
                    egui::ProgressBar::new(task.progress)
                        .desired_height(16.0)
                        .rounding(egui::Rounding::same(8.0))
                        .fill(if task.status == TaskStatus::Completed {
                            BADGE_GREEN_FG
                        } else {
                            ACCENT_BLUE
                        })
                        .text(egui::RichText::new(pct_text).size(11.0).strong()),
                );

                ui.add_space(5.0);

                // Card Row 4: Telemetry footer -> Speed | ETA | URL (using clean built-in font symbols)
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Speed: {}", task.speed))
                            .monospace()
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.label(egui::RichText::new("·").color(BORDER_SUBTLE));
                    ui.label(
                        egui::RichText::new(format!("Time: {}", task.eta))
                            .monospace()
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.label(egui::RichText::new("|").color(BORDER_SUBTLE));
                    ui.label(
                        egui::RichText::new(&task.config.url)
                            .monospace()
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                });

                ui.add_space(2.0);

                // Card Row 5: Minimalist `▸ Log` disclosure toggle
                let log_toggle_text = if task.show_raw_logs {
                    format!("▾ Log ({})", task.logs.len())
                } else {
                    "▸ Log".to_string()
                };
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(log_toggle_text)
                                .size(12.0)
                                .color(TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    task.show_raw_logs = !task.show_raw_logs;
                }

                if task.show_raw_logs {
                    ui.add_space(4.0);
                    egui::Frame::none()
                        .fill(BG_INPUT)
                        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("task_raw_logs", task.id))
                                .max_height(140.0)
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
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(TEXT_MUTED),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    }
                                });
                        });
                }
            });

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

impl eframe::App for M3u8FrontendApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_keyboard_zoom(ctx);
        self.process_engine_events();

        egui::TopBottomPanel::top("top_header_bar")
            .frame(
                egui::Frame::none()
                    .fill(BG_ROOT)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                self.render_top_bar(ctx, ui);
                if let Some((msg, is_err)) = &self.status_banner.clone() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let color = if *is_err { DANGER_RED } else { BADGE_GREEN_FG };
                        ui.colored_label(color, msg);
                        if ui.small_button("×").clicked() {
                            self.status_banner = None;
                        }
                    });
                }
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_ROOT)
                    .inner_margin(egui::Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("main_central_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_new_task_panel(ui);
                        ui.add_space(14.0);
                        self.render_queue_panel(ui);
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename("Sample: Video/Test?"), "Sample_ Video_Test_");
    }
}
