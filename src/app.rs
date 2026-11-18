use crate::command::{format_shell_preview, parse_smart_input};
use crate::config::AppSettings;
use crate::engine::{spawn_queue_engine, ManagerCommand, TaskEvent};
use crate::model::{
    is_binary_available, DownloadConfig, DownloadTask, DownloaderEngine, FetchedMediaInfo,
    HeaderEntry, MuxFormat, TaskStatus, VideoQuality,
};
use eframe::egui;
use tokio::sync::mpsc;
use uuid::Uuid;

pub struct M3u8FrontendApp {
    pub settings: AppSettings,
    pub draft: DownloadConfig,
    pub status_banner: Option<(String, bool)>, // (message, is_error)
    pub next_auto_index: u64,

    // Fetched Video Info preview state
    pub is_fetching_info: bool,
    pub fetched_info: Option<FetchedMediaInfo>,

    // Unified Queue & Live Status state
    pub tasks: Vec<DownloadTask>,

    // Async communication channels
    cmd_tx: mpsc::UnboundedSender<ManagerCommand>,
    evt_rx: mpsc::UnboundedReceiver<TaskEvent>,
}

impl M3u8FrontendApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);
        Self::configure_visuals(&cc.egui_ctx);

        let mut draft = DownloadConfig::default();
        draft.engine = settings.preferred_engine;
        draft.save_dir = settings.default_save_dir.clone();

        let (cmd_tx, evt_rx) = spawn_queue_engine(cc.egui_ctx.clone());
        let _ = cmd_tx.send(ManagerCommand::SetMaxConcurrent(settings.max_concurrent));

        Self {
            settings,
            draft,
            status_banner: None,
            next_auto_index: 2,
            is_fetching_info: false,
            fetched_info: None,
            tasks: Vec::new(),
            cmd_tx,
            evt_rx,
        }
    }

    fn configure_visuals(ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.window_margin = egui::Margin::same(10.0);
        style.visuals.widgets.noninteractive.rounding = egui::Rounding::same(6.0);
        style.visuals.widgets.inactive.rounding = egui::Rounding::same(5.0);
        style.visuals.widgets.hovered.rounding = egui::Rounding::same(5.0);
        style.visuals.widgets.active.rounding = egui::Rounding::same(5.0);
        ctx.set_style(style);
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
                            self.status_banner = Some((
                                format!("✔ Auto-filled: '{}'", self.draft.save_name),
                                false,
                            ));
                            self.fetched_info = Some(info);
                        }
                        Err(err) => {
                            self.status_banner =
                                Some((format!("✖ Fetch Info failed: {}", err), true));
                        }
                    }
                }
            }
        }
    }

    fn trigger_fetch_info(&mut self) {
        let trimmed_url = self.draft.url.trim().to_string();
        if trimmed_url.is_empty() {
            self.status_banner = Some(("Please enter a video URL first.".to_string(), true));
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
            self.status_banner = Some(("Please enter a valid video or M3U8 URL.".to_string(), true));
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

        let base_name = if clean_name.is_empty() {
            format!("video_{}", self.tasks.len() + 1)
        } else {
            clean_name
        };
        self.draft.save_name = base_name.clone();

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

        if self.settings.auto_increment_name {
            self.draft.save_name = increment_save_name(&base_name, &mut self.next_auto_index);
        }

        self.draft.url.clear();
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

    /// Builds the list of selectable quality options, dynamically merging any extra resolutions
    /// (such as `240p`, `144p`, `540p`, etc.) discovered by `Fetch Info`.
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

        // Also ensure currently selected custom height is present
        if let VideoQuality::CustomHeight(_) = self.draft.quality {
            if !list.contains(&self.draft.quality) {
                list.push(self.draft.quality);
            }
        }

        // Sort resolution options descending while keeping Best first and Audio last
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
        ui.horizontal_wrapped(|ui| {
            ui.heading("🎬");
            ui.separator();

            // Clean Engine Switcher in Top Bar
            for eng in [DownloaderEngine::YtDlp, DownloaderEngine::Nm3u8dlRe] {
                let selected = self.draft.engine == eng;
                if ui
                    .selectable_label(selected, eng.short_label())
                    .on_hover_text(eng.label())
                    .clicked()
                {
                    self.draft.engine = eng;
                    self.settings.preferred_engine = eng;
                    let _ = self.settings.save();
                }
            }

            let active_bin = self.settings.active_binary_for(self.draft.engine);
            let bin_ok = is_binary_available(&active_bin);
            if bin_ok {
                ui.colored_label(egui::Color32::from_rgb(80, 210, 125), "●")
                    .on_hover_text(format!("Ready: {}", active_bin.to_string_lossy()));
            } else {
                ui.colored_label(egui::Color32::from_rgb(245, 95, 95), "✖")
                    .on_hover_text("Binary not found");
                if ui
                    .small_button("📂")
                    .on_hover_text("Locate executable")
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(&format!(
                            "Select {} Executable",
                            self.draft.engine.short_label()
                        ))
                        .pick_file()
                    {
                        match self.draft.engine {
                            DownloaderEngine::YtDlp => self.settings.ytdlp_binary_path = path,
                            DownloaderEngine::Nm3u8dlRe => self.settings.binary_path = path,
                        }
                        let _ = self.settings.save();
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Icon-driven UI Scale / Zoom Controls
                if ui
                    .button(egui::RichText::new("➕").strong())
                    .on_hover_text("Zoom In (Ctrl + +)")
                    .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale + 0.10);
                }

                let pct = (self.settings.ui_scale * 100.0).round() as i32;
                if ui
                    .button(egui::RichText::new(format!("🔍 {}%", pct)).monospace())
                    .on_hover_text("Click to reset UI scale to 115%")
                    .clicked()
                {
                    self.set_ui_scale(ctx, 1.15);
                }

                if ui
                    .button(egui::RichText::new("➖").strong())
                    .on_hover_text("Zoom Out (Ctrl + -)")
                    .clicked()
                {
                    self.set_ui_scale(ctx, self.settings.ui_scale - 0.10);
                }

                ui.separator();

                let mut max_c = self.settings.max_concurrent;
                if ui
                    .add(egui::DragValue::new(&mut max_c).range(1..=8))
                    .on_hover_text("Max concurrent downloads")
                    .changed()
                {
                    self.settings.max_concurrent = max_c;
                    let _ = self.cmd_tx.send(ManagerCommand::SetMaxConcurrent(max_c));
                    let _ = self.settings.save();
                }
                ui.label("⚡").on_hover_text("Max concurrent downloads");
            });
        });
    }

    fn render_new_task_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(12.0))
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let icon_col_w = 28.0;
                let fetch_btn_w = 42.0;
                let add_btn_w = 115.0;

                // Row 1: 🔗 Video / Stream URL + 🔍 Fetch Info + ⬇ Download
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [icon_col_w, 24.0],
                        egui::Label::new(egui::RichText::new("🔗").size(16.0)),
                    )
                    .on_hover_text("Video webpage URL or M3U8/MPD manifest link");

                    let hint = match self.draft.engine {
                        DownloaderEngine::YtDlp => {
                            "Paste video URL (YouTube, Pornhub, etc.) or .m3u8 link..."
                        }
                        DownloaderEngine::Nm3u8dlRe => {
                            "Paste .m3u8 / .mpd URL (or full cURL command)..."
                        }
                    };

                    let url_w =
                        (avail_w - icon_col_w - fetch_btn_w - add_btn_w - 28.0).max(140.0);
                    let url_res = ui.add_sized(
                        [url_w, 27.0],
                        egui::TextEdit::singleline(&mut self.draft.url).hint_text(hint),
                    );
                    if url_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.enqueue_current_draft();
                    }

                    ui.add_enabled_ui(!self.is_fetching_info, |ui| {
                        let fetch_icon = if self.is_fetching_info { "⏳" } else { "🔍" };
                        if ui
                            .add_sized(
                                [fetch_btn_w, 27.0],
                                egui::Button::new(egui::RichText::new(fetch_icon).size(15.0)),
                            )
                            .on_hover_text(
                                "Fetch Info: Auto-fill video title & detect available resolutions",
                            )
                            .clicked()
                        {
                            self.trigger_fetch_info();
                        }
                    });

                    let add_btn = egui::Button::new(
                        egui::RichText::new("⬇ Download")
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(45, 130, 220));

                    if ui
                        .add_sized([add_btn_w, 27.0], add_btn)
                        .on_hover_text("Add to download queue (Enter)")
                        .clicked()
                    {
                        self.enqueue_current_draft();
                    }
                });

                // Fetched Media Info Preview Card (if available)
                if let Some(info) = self.fetched_info.clone() {
                    ui.add_space(4.0);
                    egui::Frame::canvas(ui.style())
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(80, 175, 255),
                        ))
                        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(
                                    egui::Color32::from_rgb(110, 200, 255),
                                    egui::RichText::new(format!("🎬 {}", info.title)).strong(),
                                );
                                ui.separator();
                                ui.label(format!("⏱ {}", info.duration_str));
                                ui.separator();
                                ui.label(format!("👤 {}", info.uploader));

                                if !info.resolutions.is_empty() {
                                    ui.separator();
                                    for &res_h in &info.resolutions {
                                        let target_q = VideoQuality::from_height(res_h);
                                        let is_sel = self.draft.quality == target_q;
                                        if ui
                                            .selectable_label(is_sel, format!("{}p", res_h))
                                            .on_hover_text("Click to select this resolution")
                                            .clicked()
                                        {
                                            self.draft.quality = target_q;
                                        }
                                    }
                                }

                                if ui
                                    .small_button("✖")
                                    .on_hover_text("Dismiss info card")
                                    .clicked()
                                {
                                    self.fetched_info = None;
                                }
                            });
                        });
                }

                ui.add_space(4.0);

                // Row 2: 🏷 Output File Name + Live Suffix Preview + 🔢 Auto +1 + 🎞 Quality + 📦 Format
                let quality_options = self.available_quality_options();
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [icon_col_w, 24.0],
                        egui::Label::new(egui::RichText::new("🏷").size(16.0)),
                    )
                    .on_hover_text("Output filename (quality suffix is appended automatically)");

                    let name_w = ((avail_w - icon_col_w) * 0.34).clamp(140.0, 320.0);
                    let name_res = ui.add_sized(
                        [name_w, 26.0],
                        egui::TextEdit::singleline(&mut self.draft.save_name)
                            .hint_text("Output name (auto-filled by 🔍)"),
                    );
                    if name_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.enqueue_current_draft();
                    }

                    let ext = match self.draft.quality {
                        VideoQuality::AudioMp3 => ".mp3",
                        VideoQuality::AudioM4a => ".m4a",
                        _ => match self.draft.mux_format {
                            MuxFormat::Mp4 => ".mp4",
                            MuxFormat::Mkv => ".mkv",
                            MuxFormat::Ts => ".ts",
                            MuxFormat::None => "",
                        },
                    };
                    let suffix_preview = format!("{}{}", self.draft.quality.filename_suffix(), ext);
                    ui.label(
                        egui::RichText::new(suffix_preview)
                            .monospace()
                            .color(egui::Color32::from_rgb(130, 200, 255)),
                    )
                    .on_hover_text(format!(
                        "Final file will be saved as: {}{}",
                        self.draft.effective_save_name(),
                        ext
                    ));

                    if ui
                        .checkbox(&mut self.settings.auto_increment_name, "🔢 +1")
                        .on_hover_text("Auto-increment filename number after each download")
                        .changed()
                    {
                        let _ = self.settings.save();
                    }

                    ui.separator();

                    ui.label("🎞").on_hover_text("Video resolution or Audio extraction");
                    egui::ComboBox::from_id_salt("quality_combo")
                        .selected_text(self.draft.quality.label())
                        .show_ui(ui, |ui| {
                            for q in quality_options {
                                ui.selectable_value(&mut self.draft.quality, q, q.label());
                            }
                        });

                    if !self.draft.quality.is_audio_only() {
                        ui.label("📦").on_hover_text("Output container format");
                        egui::ComboBox::from_id_salt("mux_format_combo")
                            .selected_text(match self.draft.mux_format {
                                MuxFormat::Mp4 => "MP4",
                                MuxFormat::Mkv => "MKV",
                                MuxFormat::Ts => "TS",
                                MuxFormat::None => "Raw",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.draft.mux_format,
                                    MuxFormat::Mp4,
                                    "MP4",
                                );
                                ui.selectable_value(
                                    &mut self.draft.mux_format,
                                    MuxFormat::Mkv,
                                    "MKV",
                                );
                                ui.selectable_value(
                                    &mut self.draft.mux_format,
                                    MuxFormat::Ts,
                                    "TS",
                                );
                            });
                    }
                });

                ui.add_space(2.0);

                // Row 3: 📁 Save Folder + 🧵 Threads + 💬 Subtitles + ⏭ SponsorBlock
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [icon_col_w, 24.0],
                        egui::Label::new(egui::RichText::new("📁").size(16.0)),
                    )
                    .on_hover_text("Output download directory");

                    let mut dir_str = self.draft.save_dir.to_string_lossy().to_string();
                    let dir_w = ((avail_w - icon_col_w) * 0.40).clamp(160.0, 380.0);
                    if ui
                        .add_sized([dir_w, 26.0], egui::TextEdit::singleline(&mut dir_str))
                        .changed()
                    {
                        self.draft.save_dir = std::path::PathBuf::from(dir_str);
                        self.settings.default_save_dir = self.draft.save_dir.clone();
                        let _ = self.settings.save();
                    }
                    if ui
                        .button("📂")
                        .on_hover_text("Browse output folder")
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

                    ui.separator();
                    ui.label("🧵").on_hover_text("Concurrent download threads / fragments (-N)");
                    ui.add(
                        egui::DragValue::new(&mut self.draft.thread_count).range(1..=32),
                    )
                    .on_hover_text("Concurrent download threads / fragments");

                    ui.checkbox(&mut self.draft.download_subtitles, "💬")
                        .on_hover_text("Download & embed subtitles");
                    if self.draft.engine == DownloaderEngine::YtDlp {
                        ui.checkbox(&mut self.draft.sponsorblock_remove, "⏭")
                            .on_hover_text("SponsorBlock: Remove sponsor/intro/outro segments");
                    }
                });

                ui.add_space(4.0);

                // Row 4: Single Clean Collapsible Advanced Section (closed by default)
                let active_headers = self.draft.headers.iter().filter(|h| h.enabled).count();
                egui::CollapsingHeader::new(format!(
                    "⚙ Advanced  (🌐 {}  •  🍪  •  ✂  •  💻)",
                    active_headers
                ))
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("✂").on_hover_text("Clip time range (start-end)");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.draft.custom_range)
                                .hint_text("05:00-20:00")
                                .desired_width(105.0),
                        );

                        if self.draft.engine == DownloaderEngine::YtDlp {
                            ui.separator();
                            ui.label("🍪").on_hover_text("Load cookies from browser");
                            egui::ComboBox::from_id_salt("cookies_browser_combo")
                                .selected_text(if self.draft.cookies_from_browser.is_empty() {
                                    "None"
                                } else {
                                    &self.draft.cookies_from_browser
                                })
                                .show_ui(ui, |ui| {
                                    for (val, label) in [
                                        ("", "None"),
                                        ("firefox", "Firefox"),
                                        ("chrome", "Chrome"),
                                        ("chromium", "Chromium"),
                                        ("brave", "Brave"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.draft.cookies_from_browser == val,
                                                label,
                                            )
                                            .clicked()
                                        {
                                            self.draft.cookies_from_browser = val.to_string();
                                        }
                                    }
                                });
                        }

                        ui.separator();
                        if ui
                            .small_button("➕🌐")
                            .on_hover_text("Add HTTP header row")
                            .clicked()
                        {
                            self.draft.headers.push(HeaderEntry::new("", "", true));
                        }
                        if ui
                            .small_button("☑")
                            .on_hover_text("Enable all headers")
                            .clicked()
                        {
                            for h in &mut self.draft.headers {
                                h.enabled = true;
                            }
                        }
                        if ui
                            .small_button("☐")
                            .on_hover_text("Disable all headers")
                            .clicked()
                        {
                            for h in &mut self.draft.headers {
                                h.enabled = false;
                            }
                        }

                        let bin = self.settings.active_binary_for(self.draft.engine);
                        let preview = format_shell_preview(&bin, &self.draft);
                        if ui
                            .small_button("📋💻")
                            .on_hover_text("Copy generated CLI command to clipboard")
                            .clicked()
                        {
                            ui.output_mut(|o| o.copied_text = preview);
                            self.status_banner =
                                Some(("✔ CLI command copied.".to_string(), false));
                        }
                    });

                    ui.add_space(4.0);

                    // Responsive HTTP Headers list
                    let mut remove_idx: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .id_salt("headers_scroll_area")
                        .max_height(135.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (idx, header) in self.draft.headers.iter_mut().enumerate() {
                                let row_width = ui.available_width();
                                let key_w = (row_width * 0.24).clamp(110.0, 210.0);
                                let val_w = (row_width - key_w - 80.0).max(120.0);

                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut header.enabled, "");
                                    ui.add_sized(
                                        [key_w, 23.0],
                                        egui::TextEdit::singleline(&mut header.key)
                                            .hint_text("Header"),
                                    );
                                    ui.add_sized(
                                        [val_w, 23.0],
                                        egui::TextEdit::singleline(&mut header.value)
                                            .hint_text("Value"),
                                    );
                                    if ui
                                        .small_button("✖")
                                        .on_hover_text("Remove header")
                                        .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            }
                        });

                    if let Some(idx) = remove_idx {
                        self.draft.headers.remove(idx);
                    }
                });
            });
    }

    fn render_queue_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let active_count = self.tasks.iter().filter(|t| t.status.is_active()).count();
            let completed_count = self
                .tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count();

            ui.strong(
                egui::RichText::new(format!(
                    "📥 Queue  (⚡ {}  •  ✔ {})",
                    active_count, completed_count
                ))
                .size(15.0),
            );

            if completed_count > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("🧹")
                        .on_hover_text("Clear completed downloads")
                        .clicked()
                    {
                        self.tasks
                            .retain(|t| !matches!(t.status, TaskStatus::Completed));
                    }
                });
            }
        });

        ui.separator();

        if self.tasks.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.weak("No downloads yet. Paste a URL above and click '⬇ Download'.");
                ui.add_space(24.0);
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

            let (status_color, status_icon, status_text) = match &task.status {
                TaskStatus::Queued => (
                    egui::Color32::from_rgb(180, 180, 180),
                    "⏳",
                    "Queued".to_string(),
                ),
                TaskStatus::Starting => (
                    egui::Color32::from_rgb(100, 180, 255),
                    "🚀",
                    "Starting".to_string(),
                ),
                TaskStatus::Downloading => (
                    egui::Color32::from_rgb(70, 190, 255),
                    "⬇",
                    "Downloading".to_string(),
                ),
                TaskStatus::Merging => (
                    egui::Color32::from_rgb(245, 185, 70),
                    "⚙",
                    "Merging".to_string(),
                ),
                TaskStatus::Completed => (
                    egui::Color32::from_rgb(80, 215, 125),
                    "✔",
                    "Done".to_string(),
                ),
                TaskStatus::Failed(err) => (
                    egui::Color32::from_rgb(245, 95, 95),
                    "✖",
                    err.clone(),
                ),
                TaskStatus::Cancelled => (
                    egui::Color32::from_rgb(215, 140, 80),
                    "⏹",
                    "Cancelled".to_string(),
                ),
            };

            let border_color = if task.status.is_active() {
                egui::Color32::from_rgb(70, 160, 240)
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            };

            let final_filename = format!("{}{}", task.config.effective_save_name(), ext);

            egui::Frame::group(ui.style())
                .stroke(egui::Stroke::new(1.2_f32, border_color))
                .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("📄 {}", final_filename))
                                .strong()
                                .size(14.5),
                        );

                        ui.label(
                            egui::RichText::new(format!(
                                "[{} • {}]",
                                task.config.engine.short_label(),
                                task.config.quality.label()
                            ))
                            .color(egui::Color32::from_rgb(140, 185, 230)),
                        );

                        ui.separator();

                        ui.colored_label(
                            status_color,
                            egui::RichText::new(format!("{} {}", status_icon, status_text))
                                .strong(),
                        );

                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("⚡ {}", task.speed))
                                .monospace()
                                .strong(),
                        )
                        .on_hover_text("Download speed");
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("📦 {}", task.segment_info)).monospace(),
                        )
                        .on_hover_text("Segments / fragments completed");
                        ui.separator();
                        ui.label(egui::RichText::new(format!("⏱ {}", task.eta)).monospace())
                            .on_hover_text("Estimated time remaining");

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if task.status.is_terminal() {
                                if ui
                                    .small_button("🗑")
                                    .on_hover_text("Remove from list")
                                    .clicked()
                                {
                                    remove_id = Some(task.id);
                                }
                                if ui
                                    .small_button("🔄")
                                    .on_hover_text("Retry download")
                                    .clicked()
                                {
                                    retry_id = Some(task.id);
                                }
                            } else if ui
                                .small_button("⏹")
                                .on_hover_text("Cancel download")
                                .clicked()
                            {
                                cancel_id = Some(task.id);
                            }

                            if ui
                                .selectable_label(task.show_raw_logs, "📜")
                                .on_hover_text("Toggle raw console logs")
                                .clicked()
                            {
                                task.show_raw_logs = !task.show_raw_logs;
                            }
                        });
                    });

                    ui.add_space(5.0);

                    let pct = task.progress * 100.0;
                    let bar_label = format!("{:.1}%  —  {}", pct, task.config.url);
                    ui.add(
                        egui::ProgressBar::new(task.progress)
                            .desired_height(21.0)
                            .text(egui::RichText::new(bar_label).strong())
                            .animate(task.status.is_active()),
                    );

                    if let Some(last_line) = task.logs.last() {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.weak("▸");
                            ui.label(
                                egui::RichText::new(last_line)
                                    .monospace()
                                    .size(11.5)
                                    .color(egui::Color32::from_rgb(175, 190, 205)),
                            );
                        });
                    }

                    if task.show_raw_logs {
                        ui.add_space(5.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.weak(format!("📜 {} lines", task.logs.len()));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("📋")
                                        .on_hover_text("Copy raw logs to clipboard")
                                        .clicked()
                                    {
                                        ui.output_mut(|o| o.copied_text = task.logs.join("\n"));
                                    }
                                },
                            );
                        });

                        egui::Frame::canvas(ui.style())
                            .inner_margin(egui::Margin::same(6.0))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt(("task_raw_logs", task.id))
                                    .max_height(150.0)
                                    .auto_shrink([false, true])
                                    .stick_to_bottom(true)
                                    .show(ui, |ui| {
                                        if task.logs.is_empty() {
                                            ui.weak("Waiting for process output...");
                                        } else {
                                            for line in &task.logs {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(line)
                                                            .monospace()
                                                            .size(11.5),
                                                    )
                                                    .wrap(),
                                                );
                                            }
                                        }
                                    });
                            });
                    }
                });

            ui.add_space(4.0);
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
                task.logs.push("[Retry] Re-queueing task...".to_string());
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

fn increment_save_name(current: &str, fallback_counter: &mut u64) -> String {
    let trimmed = current.trim();
    if let Ok(num) = trimmed.parse::<u64>() {
        *fallback_counter = num + 1;
        return (num + 1).to_string();
    }

    let digit_start = trimmed
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(idx, _)| idx);

    if let Some(idx) = digit_start {
        let prefix = &trimmed[..idx];
        let digits = &trimmed[idx..];
        if let Ok(num) = digits.parse::<u64>() {
            let width = digits.len();
            return format!("{}{:0width$}", prefix, num + 1, width = width);
        }
    }

    let next = *fallback_counter;
    *fallback_counter += 1;
    format!("{}_{}", trimmed, next)
}

impl eframe::App for M3u8FrontendApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_keyboard_zoom(ctx);
        self.process_engine_events();

        egui::TopBottomPanel::top("top_header_bar").show(ctx, |ui| {
            self.render_top_bar(ctx, ui);
            if let Some((msg, is_err)) = &self.status_banner.clone() {
                ui.separator();
                ui.horizontal(|ui| {
                    let color = if *is_err {
                        egui::Color32::from_rgb(245, 100, 100)
                    } else {
                        egui::Color32::from_rgb(100, 215, 140)
                    };
                    ui.colored_label(color, msg);
                    if ui.small_button("✖").clicked() {
                        self.status_banner = None;
                    }
                });
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("main_central_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.render_new_task_panel(ui);
                    ui.add_space(10.0);
                    self.render_queue_panel(ui);
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_increment_save_name() {
        let mut counter = 2;
        assert_eq!(increment_save_name("1", &mut counter), "2");
        assert_eq!(increment_save_name("episode_01", &mut counter), "episode_02");
        assert_eq!(increment_save_name("my_movie", &mut counter), "my_movie_2");
    }
}
