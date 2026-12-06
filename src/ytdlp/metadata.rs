use super::{configure_hidden_command, resolve_ytdlp};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct MediaMetadata {
    pub title: String,
    pub duration_secs: Option<f64>,
    pub uploader: Option<String>,
    pub webpage_url: String,
}

#[derive(Debug, Deserialize)]
struct RawYtDlpJson {
    title: Option<String>,
    duration: Option<f64>,
    uploader: Option<String>,
    webpage_url: Option<String>,
}

pub fn fetch_metadata(url: &str, cookies_browser: Option<&str>) -> Result<MediaMetadata> {
    let ytdlp = resolve_ytdlp().context(
        "yt-dlp bulunamadı. Lütfen 'Sorun Giderici' sekmesinden otomatik kurun.",
    )?;

    let mut cmd = Command::new(ytdlp);
    configure_hidden_command(&mut cmd);
    cmd.args(["--dump-json", "--no-playlist", "--no-warnings"]);
    if let Some(browser) = cookies_browser.filter(|s| !s.trim().is_empty()) {
        cmd.args(["--cookies-from-browser", browser.trim()]);
    }
    cmd.arg(url);

    let output = cmd.output().context("yt-dlp çalıştırılamadı")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("yt-dlp metadata hatası: {}", stderr.trim());
    }

    let raw: RawYtDlpJson =
        serde_json::from_slice(&output.stdout).context("yt-dlp JSON çıktısı ayrıştırılamadı")?;

    Ok(MediaMetadata {
        title: raw.title.unwrap_or_else(|| url.to_string()),
        duration_secs: raw.duration,
        uploader: raw.uploader,
        webpage_url: raw.webpage_url.unwrap_or_else(|| url.to_string()),
    })
}
