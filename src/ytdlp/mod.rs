pub mod downloader;
pub mod metadata;
pub mod streamer;

use crate::config::bin_dir;
use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

pub fn resolve_binary(name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };

    let local = bin_dir().join(&exe_name);
    if local.is_file() {
        return Some(local);
    }

    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn resolve_ytdlp() -> Option<PathBuf> {
    resolve_binary("yt-dlp")
}

pub fn resolve_ffmpeg() -> Option<PathBuf> {
    resolve_binary("ffmpeg")
}
