use crate::command::{format_shell_preview, parse_smart_input};
use crate::config::AppSettings;
use crate::engine::{spawn_queue_engine, ManagerCommand, TaskEvent};
use crate::model::{
    default_example_headers, is_binary_available, DownloadConfig, DownloadTask, HeaderEntry,
    HeaderPreset, MuxFormat, TaskStatus,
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
        let mut draft = DownloadConfig::default();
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
            tasks: Vec::new(),
            selected_task_id: None,
            auto_scroll_logs: true,
            cmd_tx,
            evt_rx,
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
                "Please enter a valid M3U8/MPD stream URL (or paste a cURL command).".to_string(),
                true,
            ));
            return;
        }

        // If user pasted a full cURL or CLI command directly into the URL field, parse it first
        if trimmed_url.contains(" -H ") || trimmed_url.starts_with("curl ") || trimmed_url.contains('\n') {
            self.apply_smart_paste(&trimmed_url.clone());
        }

        let mut task_config = self.draft.clone();
        task_config.url = task_config.url.trim().to_string();

        let task = DownloadTask::new(task_config.clone());
        let id = task.id;
        self.tasks.push(task);
        self.selected_task_id = Some(id);

        let _ = self.cmd_tx.send(ManagerCommand::Enqueue {
            id,
            binary_path: self.settings.binary_path.clone(),
            config: task_config,
        });

        // Auto-increment numeric save_name (e.g. "1" -> "2") for rapid queuing
        if self.settings.auto_increment_name {
            if let Ok(num) = self.draft.save_name.trim().parse::<u64>() {
                self.draft.save_name = (num + 1).to_string();
            }
        }

        self.draft.url.clear();
        self.status_banner = Some(("Task added to download queue.".to_string(), false));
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

    fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("🎬 N_m3u8DL-RE Desktop");
            ui.separator();

            let bin_ok = is_binary_available(&self.settings.binary_path);
            let status_color = if bin_ok {
                egui::Color32::from_rgb(80, 200, 120)
            } else {
                egui::Color32::from_rgb(240, 90, 90)
            };

            ui.colored_label(
                status_color,
                if bin_ok {
                    format!("✔ Binary: {}", self.settings.binary_path.to_string_lossy())
                } else {
                    format!(
                        "✖ Binary Not Found: {}",
                        self.settings.binary_path.to_string_lossy()
                    )
                },
            );

            if ui.button("Locate Binary...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Select N_m3u8DL-RE Executable")
                    .pick_file()
                {
                    self.settings.binary_path = path;
                    let _ = self.settings.save();
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("💾 Save Settings").clicked() {
                    self.settings.default_save_dir = self.draft.save_dir.clone();
                    match self.settings.save() {
                        Ok(_) => {
                            self.status_banner =
                                Some(("Settings and presets saved.".to_string(), false));
                        }
                        Err(e) => {
                            self.status_banner =
                                Some((format!("Failed to save settings: {}", e), true));
                        }
                    }
                }

                ui.separator();
                ui.label("Max Concurrent:");
                let mut max_c = self.settings.max_concurrent;
                if ui
                    .add(egui::DragValue::new(&mut max_c).range(1..=8))
                    .changed()
                {
                    self.settings.max_concurrent = max_c;
                    let _ = self.cmd_tx.send(ManagerCommand::SetMaxConcurrent(max_c));
                }
            });
        });
    }

    fn render_new_task_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong("➕ New Download Task");
                ui.separator();

                // Preset selector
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

                if ui.button("Reset to example.md").clicked() {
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
                egui::Frame::canvas(ui.style()).show(ui, |ui| {
                    ui.label("Paste a browser 'Copy as cURL' command or N_m3u8DL-RE command snippet:");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.smart_paste_buffer)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .font(egui::TextStyle::Monospace),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Apply Extracted URL & Headers").clicked() {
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

            ui.add_space(4.0);

            // Row 1: Stream URL & Add to Queue button
            ui.horizontal(|ui| {
                ui.label("M3U8 / MPD URL:");
                let url_res = ui.add(
                    egui::TextEdit::singleline(&mut self.draft.url)
                        .hint_text("https://.../master.m3u8 (or paste full cURL command)")
                        .desired_width(ui.available_width() - 160.0),
                );
                if url_res.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.enqueue_current_draft();
                }

                let add_btn = egui::Button::new(
                    egui::RichText::new("⬇ Add to Queue").strong(),
                );
                if ui.add_sized([145.0, 26.0], add_btn).clicked() {
                    self.enqueue_current_draft();
                }
            });

            // Row 2: Save Name, Auto-increment, Output Folder, Format
            ui.horizontal(|ui| {
                ui.label("Save Name (--save-name):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.draft.save_name)
                        .desired_width(90.0),
                );
                ui.checkbox(&mut self.settings.auto_increment_name, "Auto +1");

                ui.separator();
                ui.label("Output Dir:");
                let mut dir_str = self.draft.save_dir.to_string_lossy().to_string();
                if ui
                    .add(egui::TextEdit::singleline(&mut dir_str).desired_width(220.0))
                    .changed()
                {
                    self.draft.save_dir = std::path::PathBuf::from(dir_str);
                }
                if ui.button("Browse...").clicked() {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select Output Download Directory")
                        .pick_folder()
                    {
                        self.draft.save_dir = folder;
                    }
                }

                ui.separator();
                ui.label("Mux (-M):");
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

            // Row 3: Flags & Thread Count
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.draft.auto_select, "--auto-select");
                ui.checkbox(&mut self.draft.binary_merge, "--binary-merge");
                ui.checkbox(&mut self.draft.no_log, "--no-log");
                ui.checkbox(&mut self.draft.concurrent_download, "-mt (Concurrent A/V)");
                ui.checkbox(&mut self.draft.del_after_done, "--del-after-done");

                ui.separator();
                ui.label("Threads:");
                ui.add(egui::DragValue::new(&mut self.draft.thread_count).range(1..=64));

                ui.label("Retries:");
                ui.add(egui::DragValue::new(&mut self.draft.retry_count).range(1..=30));

                ui.separator();
                ui.label("Range:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.draft.custom_range)
                        .hint_text("e.g. 05:00-20:00")
                        .desired_width(95.0),
                );
            });

            // Row 4: HTTP Headers Table (-H)
            egui::CollapsingHeader::new(format!(
                "🌐 HTTP Headers (-H) [{} active]",
                self.draft.headers.iter().filter(|h| h.enabled).count()
            ))
            .default_open(true)
            .show(ui, |ui| {
                let mut remove_idx: Option<usize> = None;
                egui::Grid::new("headers_grid")
                    .striped(true)
                    .num_columns(4)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        for (idx, header) in self.draft.headers.iter_mut().enumerate() {
                            ui.checkbox(&mut header.enabled, "");
                            ui.add(
                                egui::TextEdit::singleline(&mut header.key)
                                    .hint_text("Header Name (e.g. Referer)")
                                    .desired_width(130.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut header.value)
                                    .hint_text("Header Value")
                                    .desired_width(ui.available_width() - 45.0),
                            );
                            if ui.small_button("✖").clicked() {
                                remove_idx = Some(idx);
                            }
                            ui.end_row();
                        }
                    });

                if let Some(idx) = remove_idx {
                    self.draft.headers.remove(idx);
                }

                ui.horizontal(|ui| {
                    if ui.small_button("➕ Add Header").clicked() {
                        self.draft
                            .headers
                            .push(HeaderEntry::new("", "", true));
                    }
                    ui.separator();
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_preset_name)
                            .hint_text("New preset name...")
                            .desired_width(140.0),
                    );
                    if ui.small_button("Save as Preset").clicked()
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
                    }
                });
            });

            // Row 5: Live Command Preview (matching example.md)
            egui::CollapsingHeader::new("💻 CLI Command Preview (example.md format)")
                .default_open(false)
                .show(ui, |ui| {
                    let preview =
                        format_shell_preview(&self.settings.binary_path, &self.draft);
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

    fn render_queue_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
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

            ui.strong(format!(
                "📥 Download Queue ({} total | {} active | {} queued | {} done)",
                self.tasks.len(),
                active_count,
                queued_count,
                completed_count
            ));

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
                ui.add_space(20.0);
                ui.weak("No downloads in queue. Paste an M3U8 URL above and click 'Add to Queue'.");
                ui.add_space(20.0);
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
                        egui::Frame::group(ui.style())
                            .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(100, 160, 255)))
                    } else {
                        egui::Frame::group(ui.style())
                    };

                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(
                                    is_selected,
                                    egui::RichText::new(format!("📄 {}", task.config.save_name))
                                        .strong(),
                                )
                                .clicked()
                            {
                                self.selected_task_id = Some(task.id);
                            }

                            // Status badge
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
                                    "Segments: {}  |  Speed: {}  |  Time: {}",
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
                                    } else {
                                        if ui.small_button("⏹ Cancel").clicked() {
                                            cancel_id = Some(task.id);
                                        }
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
                let _ = self.cmd_tx.send(ManagerCommand::Enqueue {
                    id: task.id,
                    binary_path: self.settings.binary_path.clone(),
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
                    "📜 Live Output Logs — '{}' ({})",
                    task.config.save_name,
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
                    ui.weak("Click on any task in the Download Queue to inspect its real-time N_m3u8DL-RE output.");
                }
            });
    }
}

impl eframe::App for M3u8FrontendApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_engine_events();

        egui::TopBottomPanel::top("top_header_bar").show(ctx, |ui| {
            self.render_top_bar(ui);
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
            .default_height(175.0)
            .min_height(90.0)
            .show(ctx, |ui| {
                self.render_log_panel(ui);
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_new_task_panel(ui);
            ui.add_space(6.0);
            self.render_queue_panel(ui);
        });
    }
}
