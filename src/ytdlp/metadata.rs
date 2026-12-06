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
    pub direct_audio_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    url: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawYtDlpJson {
    title: Option<String>,
    duration: Option<f64>,
    uploader: Option<String>,
    webpage_url: Option<String>,
    url: Option<String>,
    #[serde(default)]
    requested_formats: Vec<RawFormat>,
}

pub fn parse_metadata_json(bytes: &[u8], fallback_url: &str) -> Result<MediaMetadata> {
    let raw: RawYtDlpJson =
        serde_json::from_slice(bytes).context("yt-dlp JSON çıktısı ayrıştırılamadı")?;

    let direct_audio_url = raw.url.or_else(|| {
        raw.requested_formats
            .iter()
            .find(|f| {
                f.acodec.as_deref() != Some("none")
                    && (f.vcodec.as_deref() == Some("none") || f.vcodec.is_none())
            })
            .or_else(|| raw.requested_formats.first())
            .and_then(|f| f.url.clone())
    });

    Ok(MediaMetadata {
        title: raw.title.unwrap_or_else(|| fallback_url.to_string()),
        duration_secs: raw.duration,
        uploader: raw.uploader,
        webpage_url: raw
            .webpage_url
            .unwrap_or_else(|| fallback_url.to_string()),
        direct_audio_url,
    })
}

pub fn fetch_metadata(url: &str, cookies_browser: Option<&str>) -> Result<MediaMetadata> {
    let ytdlp = resolve_ytdlp().context(
        "yt-dlp bulunamadı. Lütfen 'Sorun Giderici' sekmesinden otomatik kurun.",
    )?;

    let mut cmd = Command::new(ytdlp);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-f",
        "ba/b",
        "--dump-json",
        "--no-playlist",
        "--no-warnings",
    ]);
    if let Some(browser) = cookies_browser.filter(|s| !s.trim().is_empty()) {
        cmd.args(["--cookies-from-browser", browser.trim()]);
    }
    cmd.arg(url);

    let output = cmd.output().context("yt-dlp çalıştırılamadı")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("yt-dlp metadata hatası: {}", stderr.trim());
    }

    parse_metadata_json(&output.stdout, url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_direct_url_and_requested_formats() {
        let json1 = br#"{"title":"Test Clip","duration":12.5,"url":"https://cdn.example/audio.webm","webpage_url":"https://youtu.be/abc"}"#;
        let m1 = parse_metadata_json(json1, "https://youtu.be/abc").expect("parse json1");
        assert_eq!(m1.title, "Test Clip");
        assert_eq!(m1.duration_secs, Some(12.5));
        assert_eq!(m1.direct_audio_url.as_deref(), Some("https://cdn.example/audio.webm"));

        let json2 = br#"{"title":"Split Formats","requested_formats":[{"url":"https://cdn.example/v.mp4","vcodec":"avc1","acodec":"none"},{"url":"https://cdn.example/a.m4a","vcodec":"none","acodec":"mp4a"}]}"#;
        let m2 = parse_metadata_json(json2, "https://youtu.be/xyz").expect("parse json2");
        assert_eq!(m2.direct_audio_url.as_deref(), Some("https://cdn.example/a.m4a"));
    }
}
