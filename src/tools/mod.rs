pub mod archive;
pub mod deps;
pub mod paths;
pub mod resolver;
pub mod updater;

pub use deps::{
    check_download_prerequisites, ffmpeg_install_instructions, infer_error_hint, run_checks,
    BlockingIssue, DepState, DoctorReport, FixAction,
};
pub use paths::{release_spec, Arch, Tool};
pub use resolver::{resolve_tool_path, ytdlp_explicit_js_runtime_arg, ResolvedBinary};
pub use updater::{
    is_newer_version, now_unix_secs, spawn_check_update, spawn_install_tool, ReleaseInfo,
    UpdateEvent,
};
