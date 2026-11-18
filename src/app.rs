use crate::command::{format_shell_preview, parse_smart_input};
use crate::config::AppSettings;
use crate::engine::{spawn_queue_engine, ManagerCommand, TaskEvent};
use crate::model::{
    default_example_headers, is_binary_available, DownloadConfig, DownloadTask, DownloaderEngine,
    HeaderEntry, HeaderPreset, MuxFormat, TaskStatus,
};
use eframe::egui;
use tokio::sync::mpsc;
use uuid::Uuid;

pub struct M3u8FrontendApp {
    pub settings: AppSettings,
    pub draft: DownloadConfig,
    pub smart_paste_buffer: String,
    pub show_smart_paste_modal: bool,
    pub new_preset_name: String,
    pub selected_preset_idx: usize,
    pub status_banner: Option<(String, bool)>, // (message, is_error)
    pub next_auto_index: u64,

    // Queue & logs state
    pub tasks: Vec<DownloadTask>,
    pub selected_task_id: Option<Uuid>,
    pub auto_scroll_logs: bool,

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
            smart_paste_buffer: String::new(),
            show_smart_paste_modal: false,
            new_preset_name: String::new(),
            selected_preset_idx: 0,
            status_banner: None,
            next_auto_index: 2,
            tasks: Vec::new(),
            selected_task_id: None,
            auto_scroll_logs: true,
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
        let clamped = (new_scale * 20.0).round() / 20.0; // snap to 5% increments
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
            }
        }
    }

    fn enqueue_current_draft(&mut self) {
        let trimmed_url = self.draft.url.trim().to_string();
        if trimmed_url.is_empty() {
            self.status_banner = Some((
                "Please enter a valid video page or M3U8/MPD stream URL.".to_string(),
                true,
            ));
            return;
        }

        if trimmed_url.contains(" -H ")
            || trimmed_url.contains(" --add-header ")
            || trimmed_url.starts_with("curl ")
            || trimmed_url.contains('\n')
        {
            self.apply_smart_paste(&trimmed_url);
        }

        // Strip trailing file extension if user accidentally typed "my_video.mp4"
        let clean_name = self
            .draft
            .save_name
            .trim()
            .trim_end_matches(".mp4")
            .trim_end_matches(".mkv")
            .trim_end_matches(".ts")
            .trim()
            .to_string();

        let final_name = if self.draft.engine == DownloaderEngine::YtDlp
            && self.draft.use_auto_title
        {
            "%(title)s".to_string()
        } else if clean_name.is_empty() {
            format!("video_{}", self.tasks.len() + 1)
        } else {
            clean_name
        };

        if !self.draft.use_auto_title {
            self.draft.save_name = final_name.clone();
        }

        let mut task_config = self.draft.clone();
        task_config.url = task_config.url.trim().to_string();
        if self.draft.use_auto_title {
            task_config.save_name = "Auto Title".to_string();
        }

        let binary_path = self.settings.active_binary_for(task_config.engine);

        let task = DownloadTask::new(task_config.clone());
        let id = task.id;
        self.tasks.push(task);
        self.selected_task_id = Some(id);

        let _ = self.cmd_tx.send(ManagerCommand::Enqueue {
            id,
            binary_path,
            config: task_config,
        });

        // Increment output name for the next download if Auto +1 is checked
        if self.settings.auto_increment_name && !self.draft.use_auto_title {
            self.draft.save_name = increment_save_name(&final_name, &mut self.next_auto_index);
        }

        self.draft.url.clear();
        self.status_banner = Some((
            format!(
                "Queued '{}' via {}.",
                final_name,
                self.draft.engine.short_label()
            ),
            false,
        ));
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

    fn render_top_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("🎬 Video & M3U8 Downloader");
            ui.separator();

            // Active Engine Binary status badge
            let active_bin = self.settings.active_binary_for(self.draft.engine);
            let bin_ok = is_binary_available(&active_bin);
            let status_color = if bin_ok {
                egui::Color32::from_rgb(80, 210, 125)
            } else {
                egui::Color32::from_rgb(245, 95, 95)
            };

            ui.colored_label(
                status_color,
                if bin_ok {
                    format!(
                        "✔ {}: {}",
                        self.draft.engine.short_label(),
                        active_bin.to_string_lossy()
                    )
                } else {
                    format!(
                        "✖ Missing {}: {}",
                        self.draft.engine.short_label(),
                        active_bin.to_string_lossy()
                    )
                },
            );

            if ui.small_button("Locate Binary...").clicked() {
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

            ui.separator();

            // UI Scale / Zoom Controls
            ui.label("🔍 UI Scale:");
            if ui
                .button(egui::RichText::new(" − ").strong())
                .on_hover_text("Zoom Out (Ctrl + -)")
                .clicked()
            {
                self.set_ui_scale(ctx, self.settings.ui_scale - 0.10);
            }

            let pct = (self.settings.ui_scale * 100.0).round() as i32;
            if ui
                .button(egui::RichText::new(format!("{}%", pct)).monospace())
                .on_hover_text("Click to reset to 115% default (or press Ctrl + 0 for 100%)")
                .clicked()
            {
                self.set_ui_scale(ctx, 1.15);
            }

            if ui
                .button(egui::RichText::new(" + ").strong())
                .on_hover_text("Zoom In (Ctrl + +)")
                .clicked()
            {
                self.set_ui_scale(ctx, self.settings.ui_scale + 0.10);
            }

            ui.separator();

            // Max concurrent jobs
            ui.label("Concurrent:");
            let mut max_c = self.settings.max_concurrent;
            if ui
                .add(egui::DragValue::new(&mut max_c).range(1..=8))
                .changed()
            {
                self.settings.max_concurrent = max_c;
                let _ = self.cmd_tx.send(ManagerCommand::SetMaxConcurrent(max_c));
            }

            ui.separator();

            if ui.button("💾 Save Settings").clicked() {
                self.settings.default_save_dir = self.draft.save_dir.clone();
                self.settings.preferred_engine = self.draft.engine;
                match self.settings.save() {
                    Ok(_) => {
                        self.status_banner =
                            Some(("Settings, engine, and presets saved.".to_string(), false));
                    }
                    Err(e) => {
                        self.status_banner =
                            Some((format!("Failed to save settings: {}", e), true));
                    }
                }
            }
        });
    }

    fn render_new_task_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                // Header toolbar: Engine Selector, Preset Selector, Smart Paste
                ui.horizontal_wrapped(|ui| {
                    ui.strong(egui::RichText::new("➕ New Download Task").size(15.0));
                    ui.separator();

                    ui.label("Engine:");
                    for eng in [DownloaderEngine::YtDlp, DownloaderEngine::Nm3u8dlRe] {
                        let selected = self.draft.engine == eng;
                        if ui.selectable_label(selected, eng.label()).clicked() {
                            self.draft.engine = eng;
                            self.settings.preferred_engine = eng;
                        }
                    }

                    ui.separator();
                    ui.label("Preset:");
                    let current_preset_name = self
                        .settings
                        .presets
                        .get(self.selected_preset_idx)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "Custom".to_string());

                    egui::ComboBox::from_id_salt("preset_combo")
                        .selected_text(current_preset_name)
                        .show_ui(ui, |ui| {
                            for idx in 0..self.settings.presets.len() {
                                let name = self.settings.presets[idx].name.clone();
                                if ui
                                    .selectable_label(self.selected_preset_idx == idx, name)
                                    .clicked()
                                {
                                    self.selected_preset_idx = idx;
                                    let p = &self.settings.presets[idx];
                                    self.draft.headers = p.headers.clone();
                                    self.draft.binary_merge = p.binary_merge;
                                    self.draft.auto_select = p.auto_select;
                                    self.draft.no_log = p.no_log;
                                    self.draft.mux_format = p.mux_format;
                                }
                            }
                        });

                    if ui.button("↺ Reset to example.md").clicked() {
                        self.draft.headers = default_example_headers();
                        self.draft.auto_select = true;
                        self.draft.no_log = true;
                        self.draft.binary_merge = true;
                        self.draft.mux_format = MuxFormat::Mp4;
                    }

                    if ui.button("📋 Smart Paste (cURL / CLI)").clicked() {
                        self.show_smart_paste_modal = !self.show_smart_paste_modal;
                    }
                });

                if self.show_smart_paste_modal {
                    ui.add_space(4.0);
                    egui::Frame::canvas(ui.style())
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.label(
                                "Paste a browser 'Copy as cURL' command, N_m3u8DL-RE, or yt-dlp snippet:",
                            );
                            ui.add(
                                egui::TextEdit::multiline(&mut self.smart_paste_buffer)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .font(egui::TextStyle::Monospace),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("✔ Apply Extracted URL & Headers").clicked() {
                                    let buf = self.smart_paste_buffer.clone();
                                    self.apply_smart_paste(&buf);
                                    self.smart_paste_buffer.clear();
                                    self.show_smart_paste_modal = false;
                                }
                                if ui.button("Close").clicked() {
                                    self.show_smart_paste_modal = false;
                                }
                            });
                        });
                }

                ui.add_space(6.0);

                let avail_w = ui.available_width();
                let label_w = 115.0;
                let right_controls_w = 175.0;

                // Row 1: Video / Stream URL
                ui.horizontal(|ui| {
                    let url_label = match self.draft.engine {
                        DownloaderEngine::YtDlp => "Video / M3U8 URL:",
                        DownloaderEngine::Nm3u8dlRe => "Stream URL:",
                    };
                    ui.add_sized(
                        [label_w, 24.0],
                        egui::Label::new(egui::RichText::new(url_label).strong()),
                    );

                    let hint = match self.draft.engine {
                        DownloaderEngine::YtDlp => {
                            "Paste webpage URL (e.g. https://www.pornhub.com/view_video.php?viewkey=...) or .m3u8 URL"
                        }
                        DownloaderEngine::Nm3u8dlRe => {
                            "https://.../master.m3u8 (or paste full cURL command here)"
                        }
                    };

                    let url_w = (avail_w - label_w - right_controls_w - 24.0).max(160.0);
                    let url_res = ui.add_sized(
                        [url_w, 26.0],
                        egui::TextEdit::singleline(&mut self.draft.url).hint_text(hint),
                    );
                    if url_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.enqueue_current_draft();
                    }

                    let add_btn = egui::Button::new(
                        egui::RichText::new("⬇ Add to Queue")
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(45, 130, 220));

                    if ui.add_sized([right_controls_w, 28.0], add_btn).clicked() {
                        self.enqueue_current_draft();
                    }
                });

                // Row 2: Output File Name + Format + Auto-increment
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [label_w, 24.0],
                        egui::Label::new(egui::RichText::new("Output Name:").strong()),
                    );

                    let name_w = ((avail_w - label_w) * 0.34).clamp(145.0, 320.0);
                    ui.add_enabled_ui(!self.draft.use_auto_title, |ui| {
                        let name_res = ui.add_sized(
                            [name_w, 26.0],
                            egui::TextEdit::singleline(&mut self.draft.save_name)
                                .hint_text("Enter output filename (e.g. episode_01 or 1)"),
                        );
                        if name_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.enqueue_current_draft();
                        }
                    });

                    let ext = match self.draft.mux_format {
                        MuxFormat::Mp4 => ".mp4",
                        MuxFormat::Mkv => ".mkv",
                        MuxFormat::Ts => ".ts",
                        MuxFormat::None => "",
                    };
                    if !ext.is_empty() {
                        ui.label(
                            egui::RichText::new(ext)
                                .monospace()
                                .color(egui::Color32::from_rgb(130, 200, 255)),
                        );
                    }

                    if self.draft.engine == DownloaderEngine::YtDlp {
                        ui.checkbox(&mut self.draft.use_auto_title, "Auto Page Title")
                            .on_hover_text("Use yt-dlp %(title)s.%(ext)s from the webpage instead of a custom name");
                    }

                    ui.add_enabled_ui(!self.draft.use_auto_title, |ui| {
                        ui.checkbox(&mut self.settings.auto_increment_name, "Auto +1")
                            .on_hover_text(
                                "Automatically increments output names (e.g. 1 -> 2, video_1 -> video_2) after queuing",
                            );

                        if ui
                            .small_button("Timestamp")
                            .on_hover_text("Generate a unique timestamp output name")
                            .clicked()
                        {
                            let secs = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            self.draft.save_name = format!("video_{}", secs);
                        }
                    });

                    ui.separator();
                    ui.label("Format:");
                    egui::ComboBox::from_id_salt("mux_format_combo")
                        .selected_text(self.draft.mux_format.label())
                        .show_ui(ui, |ui| {
                            for fmt in [
                                MuxFormat::Mp4,
                                MuxFormat::Mkv,
                                MuxFormat::Ts,
                                MuxFormat::None,
                            ] {
                                ui.selectable_value(&mut self.draft.mux_format, fmt, fmt.label());
                            }
                        });
                });

                // Row 3: Output Folder
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [label_w, 24.0],
                        egui::Label::new(egui::RichText::new("Output Folder:").strong()),
                    );

                    let mut dir_str = self.draft.save_dir.to_string_lossy().to_string();
                    let dir_w = (avail_w - label_w - 110.0).max(160.0);
                    if ui
                        .add_sized([dir_w, 26.0], egui::TextEdit::singleline(&mut dir_str))
                        .changed()
                    {
                        self.draft.save_dir = std::path::PathBuf::from(dir_str);
                    }
                    if ui
                        .add_sized([95.0, 26.0], egui::Button::new("📁 Browse..."))
                        .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Select Output Download Directory")
                            .pick_folder()
                        {
                            self.draft.save_dir = folder;
                        }
                    }
                });

                ui.add_space(2.0);

                // Row 4: Engine-specific Options & Performance Controls
                ui.horizontal_wrapped(|ui| {
                    match self.draft.engine {
                        DownloaderEngine::YtDlp => {
                            ui.label("Concurrent Fragments (-N):");
                            ui.add(
                                egui::DragValue::new(&mut self.draft.thread_count).range(1..=32),
                            );

                            ui.label("Retries (-R):");
                            ui.add(egui::DragValue::new(&mut self.draft.retry_count).range(1..=30));

                            ui.separator();
                            ui.label("Browser Cookies:");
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
                        DownloaderEngine::Nm3u8dlRe => {
                            ui.checkbox(&mut self.draft.auto_select, "--auto-select");
                            ui.checkbox(&mut self.draft.binary_merge, "--binary-merge");
                            ui.checkbox(&mut self.draft.no_log, "--no-log");
                            ui.checkbox(
                                &mut self.draft.concurrent_download,
                                "-mt (Concurrent A/V)",
                            );
                            ui.checkbox(&mut self.draft.del_after_done, "--del-after-done");

                            ui.separator();
                            ui.label("Threads:");
                            ui.add(
                                egui::DragValue::new(&mut self.draft.thread_count).range(1..=64),
                            );

                            ui.label("Retries:");
                            ui.add(egui::DragValue::new(&mut self.draft.retry_count).range(1..=30));
                        }
                    }

                    ui.separator();
                    ui.label("Range:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.draft.custom_range)
                            .hint_text("e.g. 05:00-20:00")
                            .desired_width(105.0),
                    );
                });

                ui.add_space(4.0);

                // Row 5: Responsive HTTP Headers Section
                self.render_headers_section(ui);

                // Row 6: Live Command Preview
                egui::CollapsingHeader::new(format!(
                    "💻 CLI Command Preview ({})",
                    self.draft.engine.short_label()
                ))
                .default_open(false)
                .show(ui, |ui| {
                    let bin = self.settings.active_binary_for(self.draft.engine);
                    let preview = format_shell_preview(&bin, &self.draft);
                    ui.horizontal(|ui| {
                        if ui.small_button("📋 Copy Command").clicked() {
                            ui.output_mut(|o| o.copied_text = preview.clone());
                            self.status_banner =
                                Some(("CLI command copied to clipboard.".to_string(), false));
                        }
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut preview.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
    }

    fn render_headers_section(&mut self, ui: &mut egui::Ui) {
        let active_headers = self.draft.headers.iter().filter(|h| h.enabled).count();
        let header_flag = match self.draft.engine {
            DownloaderEngine::YtDlp => "--add-header",
            DownloaderEngine::Nm3u8dlRe => "-H",
        };
        egui::CollapsingHeader::new(
            egui::RichText::new(format!(
                "🌐 HTTP Headers ({})  [{}/{} active]",
                header_flag,
                active_headers,
                self.draft.headers.len()
            ))
            .strong(),
        )
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("➕ Add Empty Header").clicked() {
                    self.draft.headers.push(HeaderEntry::new("", "", true));
                }

                if ui.small_button("Disable All").clicked() {
                    for h in &mut self.draft.headers {
                        h.enabled = false;
                    }
                }
                if ui.small_button("Enable All").clicked() {
                    for h in &mut self.draft.headers {
                        h.enabled = true;
                    }
                }

                ui.label("Quick add:");
                for (quick_key, default_val) in [
                    ("Referer", "https://"),
                    ("Origin", "https://"),
                    (
                        "User-Agent",
                        "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0",
                    ),
                    ("Cookie", ""),
                    ("Authorization", "Bearer "),
                ] {
                    if ui.small_button(quick_key).clicked() {
                        if let Some(existing) = self
                            .draft
                            .headers
                            .iter_mut()
                            .find(|h| h.key.eq_ignore_ascii_case(quick_key))
                        {
                            existing.enabled = true;
                        } else {
                            self.draft.headers.push(HeaderEntry::new(
                                quick_key,
                                default_val,
                                true,
                            ));
                        }
                    }
                }

                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_preset_name)
                        .hint_text("Preset name...")
                        .desired_width(130.0),
                );
                if ui.small_button("💾 Save Preset").clicked()
                    && !self.new_preset_name.trim().is_empty()
                {
                    self.settings.presets.push(HeaderPreset {
                        name: self.new_preset_name.trim().to_string(),
                        headers: self.draft.headers.clone(),
                        binary_merge: self.draft.binary_merge,
                        auto_select: self.draft.auto_select,
                        no_log: self.draft.no_log,
                        mux_format: self.draft.mux_format,
                    });
                    self.selected_preset_idx = self.settings.presets.len() - 1;
                    self.new_preset_name.clear();
                    let _ = self.settings.save();
                    self.status_banner = Some(("Saved new header preset.".to_string(), false));
                }
            });

            ui.add_space(4.0);

            let mut remove_idx: Option<usize> = None;

            egui::ScrollArea::vertical()
                .id_salt("headers_scroll_area")
                .max_height(155.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (idx, header) in self.draft.headers.iter_mut().enumerate() {
                        let row_bg = if idx % 2 == 0 {
                            ui.visuals().faint_bg_color
                        } else {
                            egui::Color32::TRANSPARENT
                        };

                        egui::Frame::none()
                            .fill(row_bg)
                            .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                            .rounding(egui::Rounding::same(4.0))
                            .show(ui, |ui| {
                                let row_width = ui.available_width();
                                let checkbox_w = 24.0;
                                let delete_w = 28.0;
                                let key_w = (row_width * 0.24).clamp(115.0, 220.0);
                                let val_w =
                                    (row_width - checkbox_w - key_w - delete_w - 28.0).max(120.0);

                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut header.enabled, "")
                                        .on_hover_text("Enable / disable this header");

                                    ui.add_sized(
                                        [key_w, 24.0],
                                        egui::TextEdit::singleline(&mut header.key)
                                            .hint_text("Header (e.g. Referer)"),
                                    );

                                    ui.add_sized(
                                        [val_w, 24.0],
                                        egui::TextEdit::singleline(&mut header.value)
                                            .hint_text("Header value..."),
                                    );

                                    if ui
                                        .add_sized([delete_w, 24.0], egui::Button::new("✖"))
                                        .on_hover_text("Remove header")
                                        .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            });
                    }
                });

            if let Some(idx) = remove_idx {
                self.draft.headers.remove(idx);
            }
        });
    }

    fn render_queue_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let active_count = self.tasks.iter().filter(|t| t.status.is_active()).count();
            let queued_count = self
                .tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Queued)
                .count();
            let completed_count = self
                .tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count();

            ui.strong(
                egui::RichText::new(format!(
                    "📥 Download Queue ({} total | {} active | {} queued | {} done)",
                    self.tasks.len(),
                    active_count,
                    queued_count,
                    completed_count
                ))
                .size(15.0),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("🧹 Clear Completed").clicked() {
                    self.tasks
                        .retain(|t| !matches!(t.status, TaskStatus::Completed));
                }
            });
        });

        ui.separator();

        if self.tasks.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(16.0);
                ui.weak(
                    "No downloads in queue. Paste a video page or M3U8 URL above, then click 'Add to Queue'.",
                );
                ui.add_space(16.0);
            });
            return;
        }

        let mut cancel_id: Option<Uuid> = None;
        let mut retry_id: Option<Uuid> = None;
        let mut remove_id: Option<Uuid> = None;

        egui::ScrollArea::vertical()
            .id_salt("queue_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for task in &self.tasks {
                    let is_selected = self.selected_task_id == Some(task.id);
                    let frame = if is_selected {
                        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(
                            1.5_f32,
                            egui::Color32::from_rgb(100, 160, 255),
                        ))
                    } else {
                        egui::Frame::group(ui.style())
                    };

                    frame.show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let ext = match task.config.mux_format {
                                MuxFormat::Mp4 => ".mp4",
                                MuxFormat::Mkv => ".mkv",
                                MuxFormat::Ts => ".ts",
                                MuxFormat::None => "",
                            };
                            if ui
                                .selectable_label(
                                    is_selected,
                                    egui::RichText::new(format!(
                                        "📄 {}{}  [{}]",
                                        task.config.save_name,
                                        ext,
                                        task.config.engine.short_label()
                                    ))
                                    .strong(),
                                )
                                .clicked()
                            {
                                self.selected_task_id = Some(task.id);
                            }

                            let (badge_color, badge_text) = match &task.status {
                                TaskStatus::Queued => {
                                    (egui::Color32::from_rgb(180, 180, 180), "Queued".to_string())
                                }
                                TaskStatus::Starting => (
                                    egui::Color32::from_rgb(100, 180, 255),
                                    "Starting...".to_string(),
                                ),
                                TaskStatus::Downloading => (
                                    egui::Color32::from_rgb(70, 170, 255),
                                    "Downloading".to_string(),
                                ),
                                TaskStatus::Merging => (
                                    egui::Color32::from_rgb(240, 180, 70),
                                    "Merging / Muxing".to_string(),
                                ),
                                TaskStatus::Completed => (
                                    egui::Color32::from_rgb(80, 205, 120),
                                    "✔ Completed".to_string(),
                                ),
                                TaskStatus::Failed(err) => (
                                    egui::Color32::from_rgb(245, 95, 95),
                                    format!("✖ Failed ({})", err),
                                ),
                                TaskStatus::Cancelled => (
                                    egui::Color32::from_rgb(210, 140, 80),
                                    "⏹ Cancelled".to_string(),
                                ),
                            };
                            ui.colored_label(badge_color, badge_text);

                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "Segments/Frags: {}  |  Speed: {}  |  Time: {}",
                                    task.segment_info, task.speed, task.eta
                                ))
                                .small(),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if task.status.is_terminal() {
                                        if ui.small_button("🗑 Remove").clicked() {
                                            remove_id = Some(task.id);
                                        }
                                        if ui.small_button("🔄 Retry").clicked() {
                                            retry_id = Some(task.id);
                                        }
                                    } else if ui.small_button("⏹ Cancel").clicked() {
                                        cancel_id = Some(task.id);
                                    }

                                    if ui.small_button("📜 Logs").clicked() {
                                        self.selected_task_id = Some(task.id);
                                    }
                                },
                            );
                        });

                        ui.horizontal(|ui| {
                            let bar_text = format!(
                                "{:.1}%  —  {}",
                                task.progress * 100.0,
                                task.config.url
                            );
                            ui.add(
                                egui::ProgressBar::new(task.progress)
                                    .text(bar_text)
                                    .animate(task.status.is_active()),
                            );
                        });
                    });
                }
            });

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
            if self.selected_task_id == Some(id) {
                self.selected_task_id = self.tasks.first().map(|t| t.id);
            }
        }
    }

    fn render_log_panel(&mut self, ui: &mut egui::Ui) {
        let selected_task = self
            .selected_task_id
            .and_then(|id| self.tasks.iter().find(|t| t.id == id));

        ui.horizontal(|ui| {
            if let Some(task) = selected_task {
                ui.strong(format!(
                    "📜 Live Output Logs — '{}' [{}] ({})",
                    task.config.save_name,
                    task.config.engine.short_label(),
                    task.status.label()
                ));
            } else {
                ui.strong("📜 Live Output Logs (Select a task above)");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.auto_scroll_logs, "Auto-scroll");
                if let Some(task) = selected_task {
                    if ui.small_button("📋 Copy Logs").clicked() {
                        ui.output_mut(|o| o.copied_text = task.logs.join("\n"));
                    }
                }
            });
        });

        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt("live_logs_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(self.auto_scroll_logs)
            .show(ui, |ui| {
                if let Some(task) = selected_task {
                    if task.logs.is_empty() {
                        ui.weak("Waiting for process output...");
                    } else {
                        for line in &task.logs {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(line).monospace().size(12.0),
                                )
                                .wrap(),
                            );
                        }
                    }
                } else {
                    ui.weak("Click on any task in the Download Queue to inspect its real-time output.");
                }
            });
    }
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

        egui::TopBottomPanel::bottom("bottom_log_drawer")
            .resizable(true)
            .default_height(165.0)
            .min_height(80.0)
            .show(ctx, |ui| {
                self.render_log_panel(ui);
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("main_central_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.render_new_task_panel(ui);
                    ui.add_space(8.0);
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
