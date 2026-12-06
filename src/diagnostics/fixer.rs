use super::checker::DiagnosticFixAction;
use crate::config::{bin_dir, AppConfig};
use crate::ytdlp::configure_hidden_command;
use anyhow::{bail, Context, Result};
use std::fs;
use std::io::Write;
use std::process::Command;

pub fn execute_fix(action: &DiagnosticFixAction, cfg: &AppConfig) -> Result<String> {
    match action {
        DiagnosticFixAction::InstallYtDlp => {
            let dir = bin_dir();
            fs::create_dir_all(&dir).context("bin klasörü oluşturulamadı")?;
            let dest = dir.join("yt-dlp.exe");
            let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

            let resp = reqwest::blocking::get(url).context("yt-dlp indirilemedi")?;
            if !resp.status().is_success() {
                bail!("yt-dlp indirme HTTP hatası: {}", resp.status());
            }
            let bytes = resp.bytes().context("yt-dlp verisi okunamadı")?;
            let mut file = fs::File::create(&dest).context("yt-dlp.exe yazılamadı")?;
            file.write_all(&bytes)?;
            Ok(format!("yt-dlp.exe kuruldu: {}", dest.display()))
        }
        DiagnosticFixAction::InstallFfmpeg => {
            let mut cmd = Command::new("winget");
            configure_hidden_command(&mut cmd);
            cmd.args([
                "install",
                "--id",
                "Gyan.FFmpeg",
                "-e",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ]);
            let out = cmd
                .output()
                .context("winget çalıştırılamadı. FFmpeg'i manuel kurmanız gerekebilir.")?;
            if out.status.success() {
                Ok("FFmpeg winget ile kuruldu. Uygulamayı veya PATH'i yenileyin.".to_string())
            } else {
                let err = String::from_utf8_lossy(&out.stderr);
                bail!("winget FFmpeg kurulumu başarısız: {}", err.trim());
            }
        }
        DiagnosticFixAction::OpenVbCableDownload => {
            open::that("https://vb-audio.com/Cable/").context("Tarayıcı açılamadı")?;
            Ok("VB-CABLE indirme sayfası tarayıcıda açıldı.".to_string())
        }
        DiagnosticFixAction::CreateDownloadDir => {
            fs::create_dir_all(&cfg.ytdlp.download_dir)
                .context("İndirme klasörü oluşturulamadı")?;
            Ok(format!(
                "İndirme klasörü oluşturuldu: {}",
                cfg.ytdlp.download_dir.display()
            ))
        }
        DiagnosticFixAction::AutoSelectVirtualCable(name) => {
            Ok(format!("Sanal mikrofon seçildi: {name}"))
        }
        DiagnosticFixAction::RestartAudioEngine => {
            Ok("Ses motoru yeniden başlatıldı.".to_string())
        }
    }
}
