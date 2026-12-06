use anyhow::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SoundSource {
    Local {
        path: PathBuf,
    },
    Stream {
        url: String,
        downloaded_path: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SoundItem {
    pub id: String,
    pub title: String,
    pub source: SoundSource,
    pub category: String,
    pub volume: f32,
    pub hotkey: Option<String>,
    pub favorite: bool,
    pub duration_secs: Option<f64>,
    pub trim_start_secs: f64,
    pub trim_end_secs: Option<f64>,
    pub loop_enabled: bool,
}

impl SoundItem {
    pub fn new_local(title: impl Into<String>, path: PathBuf) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            source: SoundSource::Local { path },
            category: "Yerel Sesler".to_string(),
            volume: 1.0,
            hotkey: None,
            favorite: false,
            duration_secs: None,
            trim_start_secs: 0.0,
            trim_end_secs: None,
            loop_enabled: false,
        }
    }

    pub fn new_stream(title: impl Into<String>, url: impl Into<String>, duration_secs: Option<f64>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            source: SoundSource::Stream {
                url: url.into(),
                downloaded_path: None,
            },
            category: "Canlı Linkler".to_string(),
            volume: 1.0,
            hotkey: None,
            favorite: false,
            duration_secs,
            trim_start_secs: 0.0,
            trim_end_secs: None,
            loop_enabled: false,
        }
    }

    pub fn is_downloaded(&self) -> bool {
        match &self.source {
            SoundSource::Local { path } => path.exists(),
            SoundSource::Stream {
                downloaded_path: Some(path),
                ..
            } => path.exists(),
            SoundSource::Stream {
                downloaded_path: None,
                ..
            } => false,
        }
    }

    pub fn local_path(&self) -> Option<&PathBuf> {
        match &self.source {
            SoundSource::Local { path } => Some(path),
            SoundSource::Stream {
                downloaded_path: Some(path),
                ..
            } => Some(path),
            SoundSource::Stream {
                downloaded_path: None,
                ..
            } => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioSettings {
    pub monitor_device: Option<String>,
    pub virtual_mic_device: Option<String>,
    pub real_mic_device: Option<String>,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub monitor_volume: f32,
    pub virtual_mic_volume: f32,
    pub monitor_muted: bool,
    pub virtual_mic_muted: bool,
    pub mic_passthrough: bool,
    pub mic_gain: f32,
    pub mic_muted: bool,
    pub noise_gate_enabled: bool,
    pub noise_gate_db: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            monitor_device: None,
            virtual_mic_device: None,
            real_mic_device: None,
            sample_rate: 48_000,
            buffer_size: 512,
            monitor_volume: 0.85,
            virtual_mic_volume: 1.0,
            monitor_muted: false,
            virtual_mic_muted: false,
            mic_passthrough: true,
            mic_gain: 1.0,
            mic_muted: false,
            noise_gate_enabled: true,
            noise_gate_db: -50.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlaybackSettings {
    pub overlap_sounds: bool,
    pub normalize_enabled: bool,
    pub normalize_target_db: f32,
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
    pub auto_ducking: bool,
    pub ducking_amount: f32,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            overlap_sounds: true,
            normalize_enabled: true,
            normalize_target_db: -3.0,
            fade_in_ms: 15,
            fade_out_ms: 40,
            auto_ducking: false,
            ducking_amount: 0.4,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Opus,
    Mp3,
    Wav,
    Flac,
}

impl AudioFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioFormat::Opus => "opus",
            AudioFormat::Mp3 => "mp3",
            AudioFormat::Wav => "wav",
            AudioFormat::Flac => "flac",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YtDlpSettings {
    pub download_dir: PathBuf,
    pub preferred_format: AudioFormat,
    pub audio_quality: String,
    pub cookies_from_browser: Option<String>,
    pub prebuffer_ms: u32,
}

impl Default for YtDlpSettings {
    fn default() -> Self {
        let download_dir = default_data_dir().join("downloads");
        Self {
            download_dir,
            preferred_format: AudioFormat::Opus,
            audio_quality: "0".to_string(),
            cookies_from_browser: None,
            prebuffer_ms: 120,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HotkeySettings {
    pub stop_all: Option<String>,
    pub pause_resume: Option<String>,
    pub toggle_mic_mute: Option<String>,
    pub toggle_passthrough: Option<String>,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            stop_all: Some("Ctrl+Shift+S".to_string()),
            pause_resume: Some("Ctrl+Shift+P".to_string()),
            toggle_mic_mute: Some("Ctrl+Shift+M".to_string()),
            toggle_passthrough: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiSettings {
    pub dark_mode: bool,
    pub compact_view: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            compact_view: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AppConfig {
    pub audio: AudioSettings,
    pub playback: PlaybackSettings,
    pub ytdlp: YtDlpSettings,
    pub hotkeys: HotkeySettings,
    pub ui: UiSettings,
    pub sounds: Vec<SoundItem>,
}

pub fn default_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "umutkamanoglu", "soundlink") {
        proj.data_local_dir().to_path_buf()
    } else {
        PathBuf::from(".").join("soundlink_data")
    }
}

pub fn bin_dir() -> PathBuf {
    default_data_dir().join("bin")
}

pub fn config_file_path() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "umutkamanoglu", "soundlink") {
        proj.config_dir().join("config.json")
    } else {
        PathBuf::from(".").join("config.json")
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_file_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<()> {
        let path = config_file_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if !self.ytdlp.download_dir.exists() {
            let _ = fs::create_dir_all(&self.ytdlp.download_dir);
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_serialization() {
        let mut cfg = AppConfig::default();
        cfg.sounds.push(SoundItem::new_stream(
            "Test Stream",
            "https://youtube.com/watch?v=dQw4w9WgXcQ",
            Some(212.0),
        ));
        cfg.sounds
            .push(SoundItem::new_local("Airhorn", PathBuf::from("airhorn.wav")));

        let json = serde_json::to_string_pretty(&cfg).expect("serialize config");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize config");
        assert_eq!(cfg, parsed);
        assert_eq!(parsed.sounds.len(), 2);
        assert!(!parsed.sounds[0].is_downloaded());
        assert_eq!(AudioFormat::Opus.as_str(), "opus");
        assert_eq!(AudioFormat::Mp3.as_str(), "mp3");
        assert_eq!(AudioFormat::Wav.as_str(), "wav");
        assert_eq!(AudioFormat::Flac.as_str(), "flac");
    }

    #[test]
    fn sound_item_local_file_existence_check() {
        let tmp = std::env::temp_dir().join("soundlink_test_dummy.wav");
        std::fs::write(&tmp, b"RIFF").expect("write temp file");
        let item = SoundItem::new_local("Dummy", tmp.clone());
        assert!(item.is_downloaded());
        assert_eq!(item.local_path(), Some(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert!(!item.is_downloaded());
    }
}
