use crate::audio::devices::DeviceInventory;
use crate::audio::AudioMeters;
use crate::config::AppConfig;
use crate::ytdlp::{configure_hidden_command, resolve_ffmpeg, resolve_ytdlp};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticStatus {
    Ok,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticFixAction {
    InstallYtDlp,
    InstallFfmpeg,
    OpenVbCableDownload,
    AutoSelectVirtualCable(String),
    RestartAudioEngine,
    CreateDownloadDir,
}

#[derive(Debug, Clone)]
pub struct DiagnosticItem {
    pub id: &'static str,
    pub title: &'static str,
    pub status: DiagnosticStatus,
    pub summary: String,
    pub fix_action: Option<DiagnosticFixAction>,
    pub fix_label: Option<&'static str>,
}

pub fn run_system_diagnostics(
    cfg: &AppConfig,
    devices: &DeviceInventory,
    meters: &AudioMeters,
) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();

    // 1. yt-dlp check
    match resolve_ytdlp() {
        Some(path) => {
            let ver = get_binary_version(&path, "--version").unwrap_or_else(|| "bilinmiyor".into());
            items.push(DiagnosticItem {
                id: "ytdlp",
                title: "yt-dlp Motoru (Canlı Akış & İndirme)",
                status: DiagnosticStatus::Ok,
                summary: format!("Kurulu (v{ver}): {}", path.display()),
                fix_action: None,
                fix_label: None,
            });
        }
        None => {
            items.push(DiagnosticItem {
                id: "ytdlp",
                title: "yt-dlp Motoru (Canlı Akış & İndirme)",
                status: DiagnosticStatus::Critical,
                summary: "yt-dlp bulunamadı. Linkten çalma ve indirme çalışmaz.".to_string(),
                fix_action: Some(DiagnosticFixAction::InstallYtDlp),
                fix_label: Some("Otomatik İndir & Kur"),
            });
        }
    }

    // 2. ffmpeg check
    match resolve_ffmpeg() {
        Some(path) => {
            items.push(DiagnosticItem {
                id: "ffmpeg",
                title: "FFmpeg Ses Çözücü",
                status: DiagnosticStatus::Ok,
                summary: format!("Kurulu: {}", path.display()),
                fix_action: None,
                fix_label: None,
            });
        }
        None => {
            items.push(DiagnosticItem {
                id: "ffmpeg",
                title: "FFmpeg Ses Çözücü",
                status: DiagnosticStatus::Critical,
                summary: "ffmpeg bulunamadı. Canlı akış PCM dönüşümü için gereklidir.".to_string(),
                fix_action: Some(DiagnosticFixAction::InstallFfmpeg),
                fix_label: Some("Otomatik Kur (winget)"),
            });
        }
    }

    // 3. Virtual Audio Cable check
    if let Some(vmic_dev) = devices.first_virtual_output() {
        if cfg.audio.virtual_mic_device.is_none() {
            items.push(DiagnosticItem {
                id: "vmic",
                title: "Sanal Mikrofon Yönlendirmesi",
                status: DiagnosticStatus::Warning,
                summary: format!(
                    "Sanal ses kablosu tespit edildi ({}) ancak ayarlardan seçilmemiş.",
                    vmic_dev.name
                ),
                fix_action: Some(DiagnosticFixAction::AutoSelectVirtualCable(
                    vmic_dev.name.clone(),
                )),
                fix_label: Some("Otomatik Seç & Bağla"),
            });
        } else {
            items.push(DiagnosticItem {
                id: "vmic",
                title: "Sanal Mikrofon Yönlendirmesi",
                status: DiagnosticStatus::Ok,
                summary: format!(
                    "Aktif çıkış: {}",
                    cfg.audio.virtual_mic_device.as_deref().unwrap_or("")
                ),
                fix_action: None,
                fix_label: None,
            });
        }
    } else {
        items.push(DiagnosticItem {
            id: "vmic",
            title: "Sanal Mikrofon Sürücüsü (VB-CABLE)",
            status: DiagnosticStatus::Warning,
            summary: "Sanal ses kablosu bulunamadı. Tek tıkla VB-CABLE kurulumunu indirebilirsiniz."
                .to_string(),
            fix_action: Some(DiagnosticFixAction::OpenVbCableDownload),
            fix_label: Some("Tek Tıkla İndir & Kur"),
        });
    }

    // 4. Sample rate & underrun health
    if meters.underruns > 25 {
        items.push(DiagnosticItem {
            id: "stream_health",
            title: "Ses Akışı Kararlılığı (Buffer Underrun)",
            status: DiagnosticStatus::Warning,
            summary: format!(
                "{} adet tampon kesintisi tespit edildi. Ses motorunu yenilemeniz önerilir.",
                meters.underruns
            ),
            fix_action: Some(DiagnosticFixAction::RestartAudioEngine),
            fix_label: Some("Ses Motorunu Yenile"),
        });
    } else {
        items.push(DiagnosticItem {
            id: "stream_health",
            title: "Ses Akışı Kararlılığı",
            status: DiagnosticStatus::Ok,
            summary: format!(
                "Sorunsuz ({} Hz, {} aktif kanal, {} kesinti)",
                cfg.audio.sample_rate, meters.active_tracks, meters.underruns
            ),
            fix_action: None,
            fix_label: None,
        });
    }

    // 5. Download directory check
    if cfg.ytdlp.download_dir.exists() {
        items.push(DiagnosticItem {
            id: "dl_dir",
            title: "İndirme Klasörü",
            status: DiagnosticStatus::Ok,
            summary: format!("Hazır: {}", cfg.ytdlp.download_dir.display()),
            fix_action: None,
            fix_label: None,
        });
    } else {
        items.push(DiagnosticItem {
            id: "dl_dir",
            title: "İndirme Klasörü",
            status: DiagnosticStatus::Warning,
            summary: format!(
                "Klasör henüz oluşturulmamış: {}",
                cfg.ytdlp.download_dir.display()
            ),
            fix_action: Some(DiagnosticFixAction::CreateDownloadDir),
            fix_label: Some("Klasörü Oluştur"),
        });
    }

    items
}

fn get_binary_version(path: &std::path::Path, flag: &str) -> Option<String> {
    let mut cmd = Command::new(path);
    configure_hidden_command(&mut cmd);
    cmd.arg(flag);
    let out = cmd.output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reports_five_checks() {
        let cfg = AppConfig::default();
        let inv = DeviceInventory::default();
        let meters = AudioMeters::default();
        let results = run_system_diagnostics(&cfg, &inv, &meters);
        assert_eq!(results.len(), 5);
    }

    #[test]
    fn diagnostics_detects_unselected_virtual_cable_and_high_underruns() {
        use crate::audio::devices::AudioDeviceInfo;

        let cfg = AppConfig::default();
        let inv = DeviceInventory {
            outputs: vec![AudioDeviceInfo {
                name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                is_default: false,
                is_virtual: true,
                default_sample_rate: 48_000,
                channels: 2,
            }],
            inputs: vec![],
        };
        let mut meters = AudioMeters::default();
        meters.underruns = 42;

        let results = run_system_diagnostics(&cfg, &inv, &meters);
        let vmic = results.iter().find(|r| r.id == "vmic").unwrap();
        assert_eq!(vmic.status, DiagnosticStatus::Warning);
        assert_eq!(
            vmic.fix_action,
            Some(DiagnosticFixAction::AutoSelectVirtualCable(
                "CABLE Input (VB-Audio Virtual Cable)".into()
            ))
        );

        let health = results.iter().find(|r| r.id == "stream_health").unwrap();
        assert_eq!(health.status, DiagnosticStatus::Warning);
        assert_eq!(health.fix_action, Some(DiagnosticFixAction::RestartAudioEngine));
    }
}
