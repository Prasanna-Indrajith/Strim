use crate::command::build_cli_args;
use crate::model::{DownloadConfig, FetchedMediaInfo, TaskStatus};
use regex::Regex;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum ManagerCommand {
    Enqueue {
        id: Uuid,
        binary_path: PathBuf,
        config: DownloadConfig,
    },
    Cancel {
        id: Uuid,
    },
    SetMaxConcurrent(usize),
    FetchInfo {
        ytdlp_path: PathBuf,
        config: DownloadConfig,
    },
}

#[derive(Debug, Clone)]
pub enum TaskEvent {
    StatusChanged {
        id: Uuid,
        status: TaskStatus,
    },
    ProgressUpdated {
        id: Uuid,
        progress: Option<f32>,
        segment_info: Option<String>,
        speed: Option<String>,
        eta: Option<String>,
    },
    LogLine {
        id: Uuid,
        line: String,
    },
    MediaInfoResult(Result<FetchedMediaInfo, String>),
}

#[derive(Debug, Default, PartialEq)]
pub struct ParsedProgressLine {
    pub progress: Option<f32>,
    pub segment_info: Option<String>,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub is_merging: bool,
}

/// Parses a single stdout/stderr line from `N_m3u8DL-RE` or `yt-dlp` for progress percentage, segments/fragments, speed, and ETA.
pub fn parse_progress_line(line: &str) -> ParsedProgressLine {
    static RE_PERCENT: OnceLock<Regex> = OnceLock::new();
    static RE_SEGMENTS: OnceLock<Regex> = OnceLock::new();
    static RE_YTDLP_FRAG: OnceLock<Regex> = OnceLock::new();
    static RE_SPEED: OnceLock<Regex> = OnceLock::new();
    static RE_ETA: OnceLock<Regex> = OnceLock::new();
    static RE_YTDLP_ETA: OnceLock<Regex> = OnceLock::new();

    let re_percent = RE_PERCENT
        .get_or_init(|| Regex::new(r"(\d{1,3}(?:\.\d+)?)%").expect("valid percent regex"));
    let re_segments =
        RE_SEGMENTS.get_or_init(|| Regex::new(r"\b(\d+)/(\d+)\b").expect("valid segments regex"));
    let re_ytdlp_frag = RE_YTDLP_FRAG
        .get_or_init(|| Regex::new(r"\(frag\s+(\d+)/(\d+)\)").expect("valid ytdlp frag regex"));
    let re_speed = RE_SPEED
        .get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?\s*[KMGT]?i?B/s)").expect("valid speed regex"));
    let re_eta = RE_ETA.get_or_init(|| {
        Regex::new(r"\b(\d{2}:\d{2}(?::\d{2})?/\d{2}:\d{2}(?::\d{2})?)\b")
            .expect("valid eta regex")
    });
    let re_ytdlp_eta = RE_YTDLP_ETA
        .get_or_init(|| Regex::new(r"ETA\s+(\d{2}:\d{2}(?::\d{2})?)").expect("valid ytdlp eta"));

    let mut out = ParsedProgressLine::default();

    let lower = line.to_lowercase();
    if lower.contains("binary merging")
        || lower.contains("ffmpeg merging")
        || lower.contains("muxing to")
        || lower.contains("merging...")
        || lower.contains("[merger]")
        || lower.contains("merging formats into")
    {
        out.is_merging = true;
    }

    if let Some(cap) = re_percent.captures(line) {
        if let Ok(val) = cap[1].parse::<f32>() {
            out.progress = Some((val / 100.0).clamp(0.0, 1.0));
        }
    }

    if let Some(cap) = re_ytdlp_frag.captures(line) {
        out.segment_info = Some(format!("{}/{}", &cap[1], &cap[2]));
    } else if let Some(cap) = re_segments.captures(line) {
        // Avoid matching dates like 2026/11
        let num1: u32 = cap[1].parse().unwrap_or(0);
        let num2: u32 = cap[2].parse().unwrap_or(0);
        if num2 > 0 && num1 <= num2 && num2 < 100_000 {
            out.segment_info = Some(format!("{}/{}", num1, num2));
            if out.progress.is_none() {
                out.progress = Some((num1 as f32 / num2 as f32).clamp(0.0, 1.0));
            }
        }
    }

    if let Some(cap) = re_speed.captures(line) {
        out.speed = Some(cap[1].trim().to_string());
    }

    if let Some(cap) = re_eta.captures(line) {
        out.eta = Some(cap[1].to_string());
    } else if let Some(cap) = re_ytdlp_eta.captures(line) {
        out.eta = Some(format!("ETA {}", &cap[1]));
    }

    out
}

struct QueuedJob {
    id: Uuid,
    binary_path: PathBuf,
    config: DownloadConfig,
}

/// Spawns the background Tokio runtime and queue manager thread.
pub fn spawn_queue_engine(
    egui_ctx: egui::Context,
) -> (
    mpsc::UnboundedSender<ManagerCommand>,
    mpsc::UnboundedReceiver<TaskEvent>,
) {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<ManagerCommand>();
    let (evt_tx, evt_rx) = mpsc::unbounded_channel::<TaskEvent>();

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to initialize Tokio runtime");

        rt.block_on(async move {
            let mut max_concurrent: usize = 2;
            let mut queue: VecDeque<QueuedJob> = VecDeque::new();
            let active_cancels: Arc<Mutex<HashMap<Uuid, oneshot::Sender<()>>>> =
                Arc::new(Mutex::new(HashMap::new()));
            let (done_tx, mut done_rx) = mpsc::unbounded_channel::<Uuid>();

            loop {
                tokio::select! {
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            ManagerCommand::Enqueue { id, binary_path, config } => {
                                queue.push_back(QueuedJob { id, binary_path, config });
                            }
                            ManagerCommand::Cancel { id } => {
                                // Check if still in pending queue
                                let before_len = queue.len();
                                queue.retain(|job| job.id != id);
                                if queue.len() < before_len {
                                    let _ = evt_tx.send(TaskEvent::StatusChanged {
                                        id,
                                        status: TaskStatus::Cancelled,
                                    });
                                    egui_ctx.request_repaint();
                                } else {
                                    // Cancel active running task
                                    if let Some(cancel_tx) = active_cancels.lock().await.remove(&id) {
                                        let _ = cancel_tx.send(());
                                    }
                                }
                            }
                            ManagerCommand::SetMaxConcurrent(limit) => {
                                max_concurrent = limit.max(1);
                            }
                            ManagerCommand::FetchInfo { ytdlp_path, config } => {
                                let evt_tx_clone = evt_tx.clone();
                                let ctx_clone = egui_ctx.clone();
                                tokio::spawn(async move {
                                    let res = run_fetch_media_info(ytdlp_path, config).await;
                                    let _ = evt_tx_clone.send(TaskEvent::MediaInfoResult(res));
                                    ctx_clone.request_repaint();
                                });
                            }
                        }
                    }
                    Some(finished_id) = done_rx.recv() => {
                        active_cancels.lock().await.remove(&finished_id);
                    }
                    else => break,
                }

                // Schedule pending tasks while under concurrency limit (async-no-lock-await)
                loop {
                    let active_count = active_cancels.lock().await.len();
                    if active_count >= max_concurrent {
                        break;
                    }
                    let Some(job) = queue.pop_front() else {
                        break;
                    };
                    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
                    let job_id = job.id;
                    active_cancels.lock().await.insert(job_id, cancel_tx);

                    let evt_tx_clone = evt_tx.clone();
                    let done_tx_clone = done_tx.clone();
                    let ctx_clone = egui_ctx.clone();

                    tokio::spawn(async move {
                        run_download_job(job, cancel_rx, evt_tx_clone, ctx_clone).await;
                        let _ = done_tx_clone.send(job_id);
                    });
                }
            }
        });
    });

    (cmd_tx, evt_rx)
}

async fn run_download_job(
    job: QueuedJob,
    mut cancel_rx: oneshot::Receiver<()>,
    evt_tx: mpsc::UnboundedSender<TaskEvent>,
    egui_ctx: egui::Context,
) {
    let id = job.id;
    let send_evt = |evt: TaskEvent| {
        let _ = evt_tx.send(evt);
        egui_ctx.request_repaint();
    };

    send_evt(TaskEvent::StatusChanged {
        id,
        status: TaskStatus::Starting,
    });

    // Ensure target output directory exists
    if !job.config.save_dir.as_os_str().is_empty() {
        if let Err(e) = std::fs::create_dir_all(&job.config.save_dir) {
            send_evt(TaskEvent::LogLine {
                id,
                line: format!("[Error] Could not create output directory: {}", e),
            });
            send_evt(TaskEvent::StatusChanged {
                id,
                status: TaskStatus::Failed(format!("Output dir error: {}", e)),
            });
            return;
        }
    }

    let args = build_cli_args(&job.config);
    send_evt(TaskEvent::LogLine {
        id,
        line: format!(
            "[Command] {} {}",
            job.binary_path.to_string_lossy(),
            args.join(" ")
        ),
    });

    let mut cmd = Command::new(&job.binary_path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            send_evt(TaskEvent::LogLine {
                id,
                line: format!(
                    "[Error] Failed to spawn '{}': {}",
                    job.binary_path.to_string_lossy(),
                    e
                ),
            });
            send_evt(TaskEvent::StatusChanged {
                id,
                status: TaskStatus::Failed(format!("Spawn error: {}", e)),
            });
            return;
        }
    };

    send_evt(TaskEvent::StatusChanged {
        id,
        status: TaskStatus::Downloading,
    });

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (line_tx, mut line_rx) = mpsc::unbounded_channel::<String>();

    if let Some(out) = stdout {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            read_cr_lf_stream(out, tx).await;
        });
    }
    if let Some(err) = stderr {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            read_cr_lf_stream(err, tx).await;
        });
    }
    drop(line_tx);

    let mut collected_logs: Vec<String> = Vec::new();

    loop {
        tokio::select! {
            _ = &mut cancel_rx => {
                let _ = child.kill().await;
                send_evt(TaskEvent::LogLine {
                    id,
                    line: "[Cancelled] Process terminated by user.".to_string(),
                });
                send_evt(TaskEvent::StatusChanged {
                    id,
                    status: TaskStatus::Cancelled,
                });
                return;
            }
            maybe_line = line_rx.recv() => {
                match maybe_line {
                    Some(line) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }

                        let parsed = parse_progress_line(trimmed);
                        if parsed.is_merging {
                            send_evt(TaskEvent::StatusChanged {
                                id,
                                status: TaskStatus::Merging,
                            });
                        }
                        if parsed.progress.is_some()
                            || parsed.segment_info.is_some()
                            || parsed.speed.is_some()
                            || parsed.eta.is_some()
                        {
                            send_evt(TaskEvent::ProgressUpdated {
                                id,
                                progress: parsed.progress,
                                segment_info: parsed.segment_info,
                                speed: parsed.speed,
                                eta: parsed.eta,
                            });
                        }

                        // Skip spamming the log list with repetitive progress tick lines (Nala-style clean logs)
                        let is_pure_progress_tick = parsed.progress.is_some()
                            && (trimmed.starts_with("[download]")
                                || trimmed.starts_with("Vid ")
                                || trimmed.starts_with("Aud "));

                        if !is_pure_progress_tick {
                            if collected_logs.len() < 400 {
                                collected_logs.push(trimmed.to_string());
                            }
                            send_evt(TaskEvent::LogLine {
                                id,
                                line: trimmed.to_string(),
                            });
                        }
                    }
                    None => break,
                }
            }
        }
    }

    match child.wait().await {
        Ok(status) if status.success() => {
            send_evt(TaskEvent::ProgressUpdated {
                id,
                progress: Some(1.0),
                segment_info: None,
                speed: Some("Done".to_string()),
                eta: None,
            });
            send_evt(TaskEvent::StatusChanged {
                id,
                status: TaskStatus::Completed,
            });
        }
        Ok(status) => {
            let code = status.code().unwrap_or(-1);
            let fallback = format!("Exited with code {}", code);
            let hint = crate::tools::infer_error_hint(&collected_logs, &fallback);
            send_evt(TaskEvent::StatusChanged {
                id,
                status: TaskStatus::Failed(hint),
            });
        }
        Err(e) => {
            send_evt(TaskEvent::StatusChanged {
                id,
                status: TaskStatus::Failed(format!("Wait error: {}", e)),
            });
        }
    }
}

/// Reads an async stream splitting on BOTH `\r` and `\n` so `Spectre.Console` carriage-return progress bars stream live.
async fn read_cr_lf_stream<R: AsyncRead + Unpin>(mut reader: R, tx: mpsc::UnboundedSender<String>) {
    let mut buf = [0u8; 2048];
    let mut current = Vec::with_capacity(256);

    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !current.is_empty() {
                            let s = String::from_utf8_lossy(&current).into_owned();
                            let _ = tx.send(s);
                            current.clear();
                        }
                    } else {
                        current.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }

    if !current.is_empty() {
        let s = String::from_utf8_lossy(&current).into_owned();
        let _ = tx.send(s);
    }
}

async fn run_fetch_media_info(
    ytdlp_path: PathBuf,
    config: DownloadConfig,
) -> Result<FetchedMediaInfo, String> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
    ];

    for header in &config.headers {
        if header.enabled && !header.key.trim().is_empty() {
            args.push("--add-header".to_string());
            args.push(header.to_cli_header());
        }
    }

    if !config.cookies_from_browser.trim().is_empty() {
        args.push("--cookies-from-browser".to_string());
        args.push(config.cookies_from_browser.trim().to_string());
    }
    if let Some(ref js_rt) = config.explicit_js_runtime {
        if !js_rt.trim().is_empty() {
            args.push("--js-runtimes".to_string());
            args.push(js_rt.trim().to_string());
        }
    }

    args.push(config.url.trim().to_string());

    let output = Command::new(&ytdlp_path)
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("Failed to run yt-dlp: {}", e))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let first_line = err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Unknown yt-dlp error");
        return Err(first_line.to_string());
    }

    let json_str = String::from_utf8_lossy(&output.stdout);
    parse_ytdlp_info_json(&json_str)
}

pub fn parse_ytdlp_info_json(json_str: &str) -> Result<FetchedMediaInfo, String> {
    let v: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid JSON from yt-dlp: {}", e))?;

    let title = v
        .get("title")
        .and_then(|x| x.as_str())
        .unwrap_or("Untitled")
        .to_string();

    let uploader = v
        .get("uploader")
        .or_else(|| v.get("channel"))
        .and_then(|x| x.as_str())
        .unwrap_or("-")
        .to_string();

    let duration_secs = v
        .get("duration")
        .and_then(|x| x.as_f64())
        .map(|d| d.round() as u64);

    let duration_str = match duration_secs {
        Some(secs) => {
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            let s = secs % 60;
            if h > 0 {
                format!("{:02}:{:02}:{:02}", h, m, s)
            } else {
                format!("{:02}:{:02}", m, s)
            }
        }
        None => "Live / Unknown".to_string(),
    };

    let mut resolutions = Vec::new();
    if let Some(formats) = v.get("formats").and_then(|f| f.as_array()) {
        for fmt in formats {
            if let Some(h) = fmt.get("height").and_then(|h| h.as_u64()) {
                if h >= 64 && !resolutions.contains(&h) {
                    resolutions.push(h);
                }
            }
        }
    }
    resolutions.sort_unstable_by(|a, b| b.cmp(a));

    Ok(FetchedMediaInfo {
        title,
        uploader,
        duration_str,
        resolutions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_progress_line_spectre_console() {
        let sample = "Vid 1920x1080 | 5000 Kbps ------------------------------ 142/500 28.40% 12.45 MB/s 00:15/00:52";
        let parsed = parse_progress_line(sample);
        assert_eq!(parsed.progress, Some(0.284));
        assert_eq!(parsed.segment_info.as_deref(), Some("142/500"));
        assert_eq!(parsed.speed.as_deref(), Some("12.45 MB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("00:15/00:52"));
        assert!(!parsed.is_merging);
    }

    #[test]
    fn test_parse_merging_phase() {
        let sample = "01:25:10.123 INFO : Binary merging...";
        let parsed = parse_progress_line(sample);
        assert!(parsed.is_merging);

        let ytdlp_merge = "[Merger] Merging formats into \"downloads/1.mp4\"";
        assert!(parse_progress_line(ytdlp_merge).is_merging);
    }

    #[test]
    fn test_parse_ytdlp_progress_line() {
        let sample = "[download]  42.5% of ~ 120.00MiB at    8.50MiB/s ETA 00:08 (frag 17/40)";
        let parsed = parse_progress_line(sample);
        assert_eq!(parsed.progress, Some(0.425));
        assert_eq!(parsed.segment_info.as_deref(), Some("17/40"));
        assert_eq!(parsed.speed.as_deref(), Some("8.50MiB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("ETA 00:08"));
    }

    #[test]
    fn test_parse_ytdlp_info_json() {
        let sample = r#"{
            "title": "Sample Rust Video",
            "uploader": "RustChannel",
            "extractor_key": "Youtube",
            "duration": 185.0,
            "formats": [
                {"format_id": "1", "height": 720},
                {"format_id": "2", "height": 1080},
                {"format_id": "3", "height": 480}
            ]
        }"#;
        let info = parse_ytdlp_info_json(sample).unwrap();
        assert_eq!(info.title, "Sample Rust Video");
        assert_eq!(info.uploader, "RustChannel");
        assert_eq!(info.duration_str, "03:05");
        assert_eq!(info.resolutions, vec![1080, 720, 480]);
    }
}
