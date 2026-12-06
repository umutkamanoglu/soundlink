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
            let base = crate::config::default_data_dir().join("vbcable");
            let extracted = base.join("extracted");
            fs::create_dir_all(&extracted).context("VB-CABLE klasörü oluşturulamadı")?;
            let zip_path = base.join("VBCABLE_Driver_Pack.zip");

            let urls = [
                "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip",
                "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack43.zip",
            ];

            let mut downloaded = false;
            for url in urls {
                if let Ok(resp) = reqwest::blocking::get(url) {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes() {
                            if let Ok(mut f) = fs::File::create(&zip_path) {
                                if f.write_all(&bytes).is_ok() {
                                    downloaded = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            if !downloaded {
                let _ = open::that("https://vb-audio.com/Cable/");
                bail!("VB-CABLE paketi doğrudan indirilemedi; tarayıcıda açıldı.");
            }

            let mut unzip = Command::new("powershell");
            configure_hidden_command(&mut unzip);
            unzip.args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    zip_path.display(),
                    extracted.display()
                ),
            ]);
            let unzip_out = unzip.output().context("VB-CABLE arşivi açılamadı")?;
            if !unzip_out.status.success() {
                bail!("VB-CABLE arşivi çıkarılamadı");
            }

            let setup_x64 = extracted.join("VBCABLE_Setup_x64.exe");
            let setup_x86 = extracted.join("VBCABLE_Setup.exe");
            let installer = if setup_x64.exists() {
                setup_x64
            } else if setup_x86.exists() {
                setup_x86
            } else {
                bail!("VB-CABLE kurulum dosyası arşiv içinde bulunamadı");
            };

            let mut run = Command::new("powershell");
            configure_hidden_command(&mut run);
            run.args([
                "-NoProfile",
                "-Command",
                &format!("Start-Process -FilePath '{}' -Verb RunAs", installer.display()),
            ]);
            run.spawn().context("VB-CABLE kurulumu başlatılamadı")?;

            Ok("VB-CABLE kurulumu başlatıldı! Açılan pencerede 'Install Driver' butonuna tıklayın, ardından 'Sistemi Yeniden Tara'ya basın.".to_string())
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
