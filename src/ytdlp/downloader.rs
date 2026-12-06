use super::{configure_hidden_command, resolve_ffmpeg, resolve_ytdlp};
use crate::config::AudioFormat;
use anyhow::{bail, Context, Result};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn download_audio<F>(
    url: &str,
    out_dir: &Path,
    format: AudioFormat,
    quality: &str,
    cookies_browser: Option<&str>,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(f32, String),
{
    let ytdlp_bin = resolve_ytdlp()
        .context("yt-dlp bulunamadı. 'Sorun Giderici' sekmesinden otomatik indirebilirsiniz.")?;
    let ffmpeg_bin = resolve_ffmpeg();

    fs::create_dir_all(out_dir).context("İndirme klasörü oluşturulamadı")?;
    let template = out_dir.join("%(title).80s [%(id)s].%(ext)s");

    let mut cmd = Command::new(ytdlp_bin);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-x",
        "--audio-format",
        format.as_str(),
        "--audio-quality",
        quality,
        "--no-playlist",
        "--newline",
        "--no-warnings",
        "--print",
        "after_move:filepath",
        "-o",
        &template.to_string_lossy(),
    ]);

    if let Some(ffmpeg) = ffmpeg_bin.as_ref().and_then(|p| p.parent()) {
        cmd.args(["--ffmpeg-location", &ffmpeg.to_string_lossy()]);
    }
    if let Some(browser) = cookies_browser.filter(|s| !s.trim().is_empty()) {
        cmd.args(["--cookies-from-browser", browser.trim()]);
    }
    cmd.arg(url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().context("yt-dlp indirme süreci başlatılamadı")?;
    let stdout = child.stdout.take().context("stdout alınamadı")?;
    let reader = BufReader::new(stdout);

    let mut final_path: Option<PathBuf> = None;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if let Some(pct) = parse_download_percent(trimmed) {
            on_progress(pct, format!("İndiriliyor %{pct:.0}"));
        } else if !trimmed.is_empty() && !trimmed.starts_with('[') {
            let candidate = PathBuf::from(trimmed);
            if candidate.exists() {
                final_path = Some(candidate);
            }
        }
    }

    let status = child.wait().context("yt-dlp süreci beklenirken hata oluştu")?;
    if !status.success() {
        bail!("yt-dlp indirme başarısız oldu (çıkış kodu: {:?})", status.code());
    }

    final_path.context("İndirilen dosya yolu belirlenemedi")
}

pub fn parse_download_percent(line: &str) -> Option<f32> {
    if !line.contains("[download]") {
        return None;
    }
    let pct_idx = line.find('%')?;
    let before = &line[..pct_idx];
    let token = before.split_whitespace().last()?;
    token.parse::<f32>().ok().map(|v| v.clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_progress_lines() {
        assert_eq!(
            parse_download_percent("[download]  45.2% of   3.45MiB at  1.20MiB/s ETA 00:01"),
            Some(45.2)
        );
        assert_eq!(parse_download_percent("[ExtractAudio] Destination: a.opus"), None);
    }
}
