pub mod diagnostics;
pub mod settings;
pub mod soundboard;

use crate::audio::decoder::decode_file_to_stereo_f32;
use crate::audio::devices::{enumerate_devices, DeviceInventory};
use crate::audio::{AudioEngine, AudioMeters};
use crate::config::{AppConfig, SoundItem, SoundSource};
use crate::diagnostics::checker::{
    run_system_diagnostics, DiagnosticFixAction, DiagnosticItem,
};
use crate::diagnostics::fixer::execute_fix;
use crate::hotkeys::{format_gpui_keystroke, HotkeyAction, HotkeyRegistry};
use crate::ytdlp::downloader::download_audio;
use crate::ytdlp::metadata::fetch_metadata;
use crate::ytdlp::streamer::{start_direct_ffmpeg_stream, start_live_stream};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, StyledExt as _, Theme, ThemeMode};
use gpui_kit::gpui::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Soundboard,
    Settings,
    Diagnostics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryFilter {
    All,
    Local,
    Streams,
    Favorites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    AudioMic,
    Playback,
    Hotkeys,
    YtDlp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyTarget {
    StopAll,
    TogglePause,
    ToggleMicMute,
    TogglePassthrough,
    Sound(String),
}

pub enum AppEvent {
    Status(String),
    UrlAdded {
        item: SoundItem,
        auto_download: bool,
        direct_audio_url: Option<String>,
    },
    StreamReady {
        sound_id: String,
        title: String,
        volume: f32,
        prebuffer_ms: u32,
        consumer: ringbuf::HeapCons<f32>,
        finished: Arc<std::sync::atomic::AtomicBool>,
        cancel: Arc<std::sync::atomic::AtomicBool>,
        resolved_direct: Option<(String, String)>,
    },
    DownloadProgress {
        sound_id: String,
        pct: f32,
        msg: String,
    },
    DownloadFinished {
        sound_id: String,
        path: PathBuf,
    },
    DownloadFailed {
        sound_id: String,
        error: String,
    },
    DiagnosticFixDone(String),
}

pub struct SoundLinkApp {
    pub config: AppConfig,
    pub audio: AudioEngine,
    pub devices: DeviceInventory,
    pub hotkeys: HotkeyRegistry,
    pub active_tab: NavTab,
    pub category_filter: CategoryFilter,
    pub settings_tab: SettingsTab,
    pub url_input: Entity<InputState>,
    pub search_input: Entity<InputState>,
    pub monitor_vol_slider: Entity<SliderState>,
    pub vmic_vol_slider: Entity<SliderState>,
    pub mic_gain_slider: Entity<SliderState>,
    pub noise_gate_slider: Entity<SliderState>,
    pub monitor_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub vmic_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub mic_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub sample_rate_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub format_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub meters: AudioMeters,
    pub status_message: Option<String>,
    pub download_progress: HashMap<String, (f32, String)>,
    pub decoded_cache: HashMap<PathBuf, Arc<Vec<f32>>>,
    pub stream_url_cache: HashMap<String, (String, Instant)>,
    pub active_streams: Vec<Arc<std::sync::atomic::AtomicBool>>,
    pub diagnostics: Vec<DiagnosticItem>,
    pub capturing_hotkey: Option<HotkeyTarget>,
    pub event_tx: mpsc::Sender<AppEvent>,
    pub event_rx: mpsc::Receiver<AppEvent>,
}

impl SoundLinkApp {
    pub fn new(mut config: AppConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let devices = enumerate_devices();
        if config.audio.virtual_mic_device.is_none() {
            if let Some(vmic) = devices.first_virtual_output() {
                config.audio.virtual_mic_device = Some(vmic.name.clone());
                let _ = config.save();
            }
        }
        let audio = AudioEngine::start(config.audio.clone(), config.playback.clone());
        let mut hotkeys = HotkeyRegistry::new();
        register_config_hotkeys(&mut hotkeys, &config);

        let url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("YouTube / SoundCloud / TikTok linki yapıştırın...")
        });
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Ses ara..."));

        let monitor_vol_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(config.audio.monitor_volume * 100.0)
        });
        let vmic_vol_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(config.audio.virtual_mic_volume * 100.0)
        });
        let mic_gain_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(200.0)
                .step(5.0)
                .default_value(config.audio.mic_gain * 100.0)
        });
        let noise_gate_slider = cx.new(|_| {
            SliderState::new()
                .min(-70.0)
                .max(-10.0)
                .step(1.0)
                .default_value(config.audio.noise_gate_db)
        });

        cx.subscribe(&monitor_vol_slider, |this: &mut Self, _, ev: &SliderEvent, cx| {
            if let SliderEvent::Change(val) = ev {
                this.config.audio.monitor_volume = val.start() / 100.0;
                this.sync_audio_shared(cx);
            }
        })
        .detach();

        cx.subscribe(&vmic_vol_slider, |this: &mut Self, _, ev: &SliderEvent, cx| {
            if let SliderEvent::Change(val) = ev {
                this.config.audio.virtual_mic_volume = val.start() / 100.0;
                this.sync_audio_shared(cx);
            }
        })
        .detach();

        cx.subscribe(&mic_gain_slider, |this: &mut Self, _, ev: &SliderEvent, cx| {
            if let SliderEvent::Change(val) = ev {
                this.config.audio.mic_gain = val.start() / 100.0;
                this.sync_audio_shared(cx);
            }
        })
        .detach();

        cx.subscribe(&noise_gate_slider, |this: &mut Self, _, ev: &SliderEvent, cx| {
            if let SliderEvent::Change(val) = ev {
                this.config.audio.noise_gate_db = val.start();
                this.sync_audio_shared(cx);
            }
        })
        .detach();

        let (mon_items, mon_idx) = build_device_items(
            "Varsayılan Sistem Çıkışı",
            &devices.outputs,
            config.audio.monitor_device.as_deref(),
        );
        let monitor_select = cx.new(|cx| SelectState::new(mon_items, Some(IndexPath::default().row(mon_idx)), window, cx));

        let (vmic_items, vmic_idx) = build_device_items(
            "Seçili Değil (VB-CABLE Önerilir)",
            &devices.outputs,
            config.audio.virtual_mic_device.as_deref(),
        );
        let vmic_select = cx.new(|cx| SelectState::new(vmic_items, Some(IndexPath::default().row(vmic_idx)), window, cx));

        let (mic_items, mic_idx) = build_device_items(
            "Varsayılan Mikrofon",
            &devices.inputs,
            config.audio.real_mic_device.as_deref(),
        );
        let mic_select = cx.new(|cx| SelectState::new(mic_items, Some(IndexPath::default().row(mic_idx)), window, cx));

        let sr_items = SearchableVec::new(vec![
            SharedString::from("44100 Hz"),
            SharedString::from("48000 Hz"),
        ]);
        let sr_idx = if config.audio.sample_rate == 44_100 { 0 } else { 1 };
        let sample_rate_select = cx.new(|cx| SelectState::new(sr_items, Some(IndexPath::default().row(sr_idx)), window, cx));

        let fmt_items = SearchableVec::new(vec![
            SharedString::from("OPUS"),
            SharedString::from("MP3"),
            SharedString::from("WAV"),
            SharedString::from("FLAC"),
        ]);
        let fmt_idx = match config.ytdlp.preferred_format {
            crate::config::AudioFormat::Opus => 0,
            crate::config::AudioFormat::Mp3 => 1,
            crate::config::AudioFormat::Wav => 2,
            crate::config::AudioFormat::Flac => 3,
        };
        let format_select = cx.new(|cx| SelectState::new(fmt_items, Some(IndexPath::default().row(fmt_idx)), window, cx));

        cx.subscribe(&monitor_select, |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                this.config.audio.monitor_device = if val.as_ref() == "Varsayılan Sistem Çıkışı" {
                    None
                } else {
                    Some(val.to_string())
                };
                this.apply_audio_settings(cx);
            }
        })
        .detach();

        cx.subscribe(&vmic_select, |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                this.config.audio.virtual_mic_device = if val.as_ref() == "Seçili Değil (VB-CABLE Önerilir)" {
                    None
                } else {
                    Some(val.to_string())
                };
                this.apply_audio_settings(cx);
            }
        })
        .detach();

        cx.subscribe(&mic_select, |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                this.config.audio.real_mic_device = if val.as_ref() == "Varsayılan Mikrofon" {
                    None
                } else {
                    Some(val.to_string())
                };
                this.apply_audio_settings(cx);
            }
        })
        .detach();

        cx.subscribe(&sample_rate_select, |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                this.config.audio.sample_rate = if val.as_ref().starts_with("44100") {
                    44_100
                } else {
                    48_000
                };
                this.apply_audio_settings(cx);
            }
        })
        .detach();

        cx.subscribe(&format_select, |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
            if let SelectEvent::Confirm(Some(val)) = ev {
                this.config.ytdlp.preferred_format = match val.as_ref() {
                    "MP3" => crate::config::AudioFormat::Mp3,
                    "WAV" => crate::config::AudioFormat::Wav,
                    "FLAC" => crate::config::AudioFormat::Flac,
                    _ => crate::config::AudioFormat::Opus,
                };
                let _ = this.config.save();
                cx.notify();
            }
        })
        .detach();

        let (event_tx, event_rx) = mpsc::channel();

        // Background ticker for VU meters, hotkeys, and async events
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(60)).await;
            let ok = this.update(cx, |app, cx| {
                app.tick(cx);
            });
            if ok.is_err() {
                break;
            }
        })
        .detach();

        let meters = audio.meters();
        let diagnostics = run_system_diagnostics(&config, &devices, &meters);

        Self {
            config,
            audio,
            devices,
            hotkeys,
            active_tab: NavTab::Soundboard,
            category_filter: CategoryFilter::All,
            settings_tab: SettingsTab::AudioMic,
            url_input,
            search_input,
            monitor_vol_slider,
            vmic_vol_slider,
            mic_gain_slider,
            noise_gate_slider,
            monitor_select,
            vmic_select,
            mic_select,
            sample_rate_select,
            format_select,
            meters,
            status_message: None,
            download_progress: HashMap::new(),
            decoded_cache: HashMap::new(),
            stream_url_cache: HashMap::new(),
            active_streams: Vec::new(),
            diagnostics,
            capturing_hotkey: None,
            event_tx,
            event_rx,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.meters = self.audio.meters();

        for action in self.hotkeys.poll_actions() {
            match action {
                HotkeyAction::StopAll => self.stop_all_sounds(cx),
                HotkeyAction::TogglePause => self.audio.toggle_pause(),
                HotkeyAction::ToggleMicMute => {
                    self.config.audio.mic_muted = !self.config.audio.mic_muted;
                    self.sync_audio_shared(cx);
                }
                HotkeyAction::TogglePassthrough => {
                    self.config.audio.mic_passthrough = !self.config.audio.mic_passthrough;
                    self.sync_audio_shared(cx);
                }
                HotkeyAction::PlaySound(id) => self.play_sound_by_id(&id, cx),
            }
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::Status(msg) => {
                    self.status_message = Some(msg);
                }
                AppEvent::UrlAdded {
                    item,
                    auto_download,
                    direct_audio_url,
                } => {
                    let id = item.id.clone();
                    if let (Some(direct), crate::config::SoundSource::Stream { url, .. }) =
                        (direct_audio_url, &item.source)
                    {
                        self.stream_url_cache
                            .insert(url.clone(), (direct, Instant::now()));
                    }
                    self.config.sounds.insert(0, item);
                    let _ = self.config.save();
                    if auto_download {
                        self.download_sound_by_id(&id, cx);
                    } else {
                        self.play_sound_by_id(&id, cx);
                    }
                }
                AppEvent::StreamReady {
                    sound_id,
                    title,
                    volume,
                    prebuffer_ms,
                    consumer,
                    finished,
                    cancel,
                    resolved_direct,
                } => {
                    if let Some((page_url, direct_url)) = resolved_direct {
                        self.stream_url_cache
                            .insert(page_url, (direct_url, Instant::now()));
                    }
                    self.active_streams.push(cancel);
                    self.audio.play_live_stream(
                        sound_id,
                        title,
                        consumer,
                        finished,
                        volume,
                        prebuffer_ms,
                    );
                    self.status_message = None;
                }
                AppEvent::DownloadProgress { sound_id, pct, msg } => {
                    self.download_progress.insert(sound_id, (pct, msg));
                }
                AppEvent::DownloadFinished { sound_id, path } => {
                    self.download_progress.remove(&sound_id);
                    if let Some(item) = self.config.sounds.iter_mut().find(|s| s.id == sound_id) {
                        if let SoundSource::Stream { downloaded_path, .. } = &mut item.source {
                            *downloaded_path = Some(path);
                        }
                        self.status_message = Some(format!("İndirildi: {}", item.title));
                    }
                    let _ = self.config.save();
                }
                AppEvent::DownloadFailed { sound_id, error } => {
                    self.download_progress.remove(&sound_id);
                    self.status_message = Some(format!("İndirme hatası: {error}"));
                }
                AppEvent::DiagnosticFixDone(msg) => {
                    self.status_message = Some(msg);
                    self.refresh_diagnostics(cx);
                }
            }
        }

        cx.notify();
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_mode = if cx.theme().mode.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(next_mode, Some(window), cx);
        self.config.ui.dark_mode = next_mode.is_dark();
        let _ = self.config.save();
        cx.notify();
    }

    pub fn pick_and_add_local_files(&mut self, cx: &mut Context<Self>) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Ses Dosyaları", &["mp3", "wav", "ogg", "flac", "m4a", "opus"])
            .pick_files()
        {
            for path in files {
                let title = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Ses")
                    .to_string();
                self.config.sounds.insert(0, SoundItem::new_local(title, path));
            }
            let _ = self.config.save();
            cx.notify();
        }
    }

    pub fn add_and_play_url(
        &mut self,
        auto_download: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = self.url_input.read(cx).value().trim().to_string();
        if url.is_empty() {
            self.status_message = Some("Lütfen geçerli bir link girin.".to_string());
            return;
        }
        self.url_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });

        self.status_message = Some("Link bilgileri alınıyor...".to_string());
        let tx = self.event_tx.clone();
        let cookies = self.config.ytdlp.cookies_from_browser.clone();

        thread::spawn(move || match fetch_metadata(&url, cookies.as_deref()) {
            Ok(meta) => {
                let item = SoundItem::new_stream(meta.title, meta.webpage_url, meta.duration_secs);
                let _ = tx.send(AppEvent::UrlAdded {
                    item,
                    auto_download,
                    direct_audio_url: meta.direct_audio_url,
                });
            }
            Err(err) => {
                let _ = tx.send(AppEvent::Status(format!("Hata: {err}")));
            }
        });
    }

    pub fn play_sound_by_id(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(item) = self.config.sounds.iter().find(|s| s.id == id).cloned() else {
            return;
        };

        if !self.config.playback.overlap_sounds {
            for cancel in &self.active_streams {
                cancel.store(true, Ordering::Release);
            }
            self.active_streams.clear();
        }

        if let Some(path) = item.local_path().cloned() {
            let sr = self.config.audio.sample_rate;
            let samples = if let Some(cached) = self.decoded_cache.get(&path) {
                Arc::clone(cached)
            } else {
                match decode_file_to_stereo_f32(&path, sr) {
                    Ok(decoded) => {
                        let arc = Arc::new(decoded.samples);
                        self.decoded_cache.insert(path, Arc::clone(&arc));
                        arc
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Ses çözülemedi: {err}"));
                        return;
                    }
                }
            };
            self.audio.play_memory(
                item.id,
                item.title,
                samples,
                item.volume,
                item.loop_enabled,
                item.trim_start_secs,
                item.trim_end_secs,
            );
            self.status_message = None;
        } else if let SoundSource::Stream { url, .. } = item.source {
            let sr = self.config.audio.sample_rate;
            let cookies = self.config.ytdlp.cookies_from_browser.clone();
            let prebuffer_ms = self.config.ytdlp.prebuffer_ms;
            let tx = self.event_tx.clone();
            let cached_direct = self
                .stream_url_cache
                .get(&url)
                .filter(|(_, ts)| ts.elapsed() < Duration::from_secs(900))
                .map(|(direct, _)| direct.clone());

            self.status_message = Some(if cached_direct.is_some() {
                format!("Hızlı akış başlatılıyor: {}", item.title)
            } else {
                format!("Akış çözümleniyor: {}", item.title)
            });

            thread::spawn(move || {
                let mut resolved_direct: Option<(String, String)> = None;
                let direct_to_use = if let Some(d) = cached_direct {
                    Some(d)
                } else if let Ok(meta) = fetch_metadata(&url, cookies.as_deref()) {
                    if let Some(ref d) = meta.direct_audio_url {
                        resolved_direct = Some((url.clone(), d.clone()));
                    }
                    meta.direct_audio_url
                } else {
                    None
                };

                let stream_res = match direct_to_use {
                    Some(ref direct) => start_direct_ffmpeg_stream(direct, sr)
                        .or_else(|_| start_live_stream(&url, sr, cookies.as_deref())),
                    None => start_live_stream(&url, sr, cookies.as_deref()),
                };

                match stream_res {
                    Ok(handle) => {
                        let _ = tx.send(AppEvent::StreamReady {
                            sound_id: item.id,
                            title: item.title,
                            volume: item.volume,
                            prebuffer_ms,
                            consumer: handle.consumer,
                            finished: handle.finished,
                            cancel: handle.cancel,
                            resolved_direct,
                        });
                    }
                    Err(err) => {
                        let _ = tx.send(AppEvent::Status(format!("Canlı akış hatası: {err}")));
                    }
                }
            });
        }
        cx.notify();
    }

    pub fn download_sound_by_id(&mut self, id: &str, _cx: &mut Context<Self>) {
        let Some(item) = self.config.sounds.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        let SoundSource::Stream { url, .. } = item.source else {
            return;
        };

        let tx = self.event_tx.clone();
        let sound_id = item.id.clone();
        let out_dir = self.config.ytdlp.download_dir.clone();
        let fmt = self.config.ytdlp.preferred_format;
        let quality = self.config.ytdlp.audio_quality.clone();
        let cookies = self.config.ytdlp.cookies_from_browser.clone();

        self.download_progress
            .insert(sound_id.clone(), (0.0, "Başlatılıyor".to_string()));

        thread::spawn(move || {
            let res = download_audio(
                &url,
                &out_dir,
                fmt,
                &quality,
                cookies.as_deref(),
                |pct, msg| {
                    let _ = tx.send(AppEvent::DownloadProgress {
                        sound_id: sound_id.clone(),
                        pct,
                        msg,
                    });
                },
            );
            match res {
                Ok(path) => {
                    let _ = tx.send(AppEvent::DownloadFinished { sound_id, path });
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::DownloadFailed {
                        sound_id,
                        error: err.to_string(),
                    });
                }
            }
        });
    }

    pub fn stop_all_sounds(&mut self, cx: &mut Context<Self>) {
        for cancel in &self.active_streams {
            cancel.store(true, Ordering::Release);
        }
        self.active_streams.clear();
        self.audio.stop_all();
        cx.notify();
    }

    pub fn refresh_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.devices = enumerate_devices();
        let (mon_items, mon_idx) = build_device_items(
            "Varsayılan Sistem Çıkışı",
            &self.devices.outputs,
            self.config.audio.monitor_device.as_deref(),
        );
        self.monitor_select.update(cx, |s, cx| {
            s.set_items(mon_items, window, cx);
            s.set_selected_index(Some(IndexPath::default().row(mon_idx)), window, cx);
        });

        let (vmic_items, vmic_idx) = build_device_items(
            "Seçili Değil (VB-CABLE Önerilir)",
            &self.devices.outputs,
            self.config.audio.virtual_mic_device.as_deref(),
        );
        self.vmic_select.update(cx, |s, cx| {
            s.set_items(vmic_items, window, cx);
            s.set_selected_index(Some(IndexPath::default().row(vmic_idx)), window, cx);
        });

        let (mic_items, mic_idx) = build_device_items(
            "Varsayılan Mikrofon",
            &self.devices.inputs,
            self.config.audio.real_mic_device.as_deref(),
        );
        self.mic_select.update(cx, |s, cx| {
            s.set_items(mic_items, window, cx);
            s.set_selected_index(Some(IndexPath::default().row(mic_idx)), window, cx);
        });
        cx.notify();
    }

    pub fn sync_audio_shared(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut g) = self.audio.shared.audio_settings.lock() {
            *g = self.config.audio.clone();
        }
        let _ = self.config.save();
        cx.notify();
    }

    pub fn apply_audio_settings(&mut self, cx: &mut Context<Self>) {
        self.audio.update_devices(self.config.audio.clone());
        let _ = self.config.save();
        cx.notify();
    }

    pub fn apply_playback_settings(&mut self, cx: &mut Context<Self>) {
        self.audio.update_playback(self.config.playback.clone());
        let _ = self.config.save();
        cx.notify();
    }

    pub fn rebind_hotkeys(&mut self) {
        register_config_hotkeys(&mut self.hotkeys, &self.config);
    }

    pub fn start_hotkey_capture(&mut self, target: HotkeyTarget, cx: &mut Context<Self>) {
        self.capturing_hotkey = Some(target);
        self.status_message = Some(
            "Kısayol bekleniyor... İstediğiniz tuşa basın (ör. F1, Ctrl+1, Alt+Q — İptal: Esc)"
                .to_string(),
        );
        cx.notify();
    }

    pub fn clear_hotkey(&mut self, target: HotkeyTarget, cx: &mut Context<Self>) {
        match target {
            HotkeyTarget::StopAll => self.config.hotkeys.stop_all = None,
            HotkeyTarget::TogglePause => self.config.hotkeys.pause_resume = None,
            HotkeyTarget::ToggleMicMute => self.config.hotkeys.toggle_mic_mute = None,
            HotkeyTarget::TogglePassthrough => self.config.hotkeys.toggle_passthrough = None,
            HotkeyTarget::Sound(id) => {
                if let Some(s) = self.config.sounds.iter_mut().find(|s| s.id == id) {
                    s.hotkey = None;
                }
            }
        }
        self.rebind_hotkeys();
        let _ = self.config.save();
        self.status_message = Some("Kısayol temizlendi.".to_string());
        cx.notify();
    }

    pub fn handle_capture_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(target) = self.capturing_hotkey.clone() else {
            return;
        };
        if ev.keystroke.key.eq_ignore_ascii_case("escape") {
            self.capturing_hotkey = None;
            self.status_message = Some("Kısayol ataması iptal edildi.".to_string());
            cx.notify();
            return;
        }
        if let Some(combo) = format_gpui_keystroke(&ev.keystroke) {
            match target {
                HotkeyTarget::StopAll => self.config.hotkeys.stop_all = Some(combo.clone()),
                HotkeyTarget::TogglePause => self.config.hotkeys.pause_resume = Some(combo.clone()),
                HotkeyTarget::ToggleMicMute => {
                    self.config.hotkeys.toggle_mic_mute = Some(combo.clone())
                }
                HotkeyTarget::TogglePassthrough => {
                    self.config.hotkeys.toggle_passthrough = Some(combo.clone())
                }
                HotkeyTarget::Sound(id) => {
                    if let Some(s) = self.config.sounds.iter_mut().find(|s| s.id == id) {
                        s.hotkey = Some(combo.clone());
                    }
                }
            }
            self.capturing_hotkey = None;
            self.rebind_hotkeys();
            let _ = self.config.save();
            self.status_message = Some(format!("Kısayol atandı: [{combo}]"));
            cx.notify();
        }
    }

    pub fn refresh_diagnostics(&mut self, cx: &mut Context<Self>) {
        self.devices = enumerate_devices();
        self.meters = self.audio.meters();
        self.diagnostics = run_system_diagnostics(&self.config, &self.devices, &self.meters);
        cx.notify();
    }

    pub fn run_diagnostic_fix(&mut self, action: DiagnosticFixAction, cx: &mut Context<Self>) {
        match action {
            DiagnosticFixAction::AutoSelectVirtualCable(name) => {
                self.config.audio.virtual_mic_device = Some(name.clone());
                self.apply_audio_settings(cx);
                self.status_message = Some(format!("Sanal mikrofon seçildi: {name}"));
                self.refresh_diagnostics(cx);
            }
            DiagnosticFixAction::RestartAudioEngine => {
                self.audio.update_devices(self.config.audio.clone());
                self.status_message = Some("Ses motoru yeniden başlatıldı.".to_string());
                self.refresh_diagnostics(cx);
            }
            other => {
                self.status_message = Some("Düzeltme uygulanıyor, lütfen bekleyin...".to_string());
                let cfg = self.config.clone();
                let tx = self.event_tx.clone();
                thread::spawn(move || {
                    let msg = match execute_fix(&other, &cfg) {
                        Ok(ok) => ok,
                        Err(err) => format!("Düzeltme hatası: {err}"),
                    };
                    let _ = tx.send(AppEvent::DiagnosticFixDone(msg));
                });
            }
        }
    }
}

fn build_device_items(
    default_label: &str,
    devices: &[crate::audio::devices::AudioDeviceInfo],
    current: Option<&str>,
) -> (SearchableVec<SharedString>, usize) {
    let mut list = vec![SharedString::from(default_label.to_string())];
    for dev in devices {
        list.push(SharedString::from(dev.name.clone()));
    }
    let idx = current
        .and_then(|name| list.iter().position(|item| item.as_ref() == name))
        .unwrap_or(0);
    (SearchableVec::new(list), idx)
}

fn register_config_hotkeys(reg: &mut HotkeyRegistry, cfg: &AppConfig) {
    let mut bindings = Vec::new();
    if let Some(ref k) = cfg.hotkeys.stop_all {
        bindings.push((k.clone(), HotkeyAction::StopAll));
    }
    if let Some(ref k) = cfg.hotkeys.pause_resume {
        bindings.push((k.clone(), HotkeyAction::TogglePause));
    }
    if let Some(ref k) = cfg.hotkeys.toggle_mic_mute {
        bindings.push((k.clone(), HotkeyAction::ToggleMicMute));
    }
    if let Some(ref k) = cfg.hotkeys.toggle_passthrough {
        bindings.push((k.clone(), HotkeyAction::TogglePassthrough));
    }
    for s in &cfg.sounds {
        if let Some(ref k) = s.hotkey {
            bindings.push((k.clone(), HotkeyAction::PlaySound(s.id.clone())));
        }
    }
    reg.clear_and_register(bindings);
}

impl Render for SoundLinkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().mode.is_dark();
        let bg = cx.theme().background;
        let sidebar_bg = cx.theme().secondary;
        let border = cx.theme().border;
        let fg = cx.theme().foreground;
        let muted_fg = cx.theme().muted_foreground;
        let accent = cx.theme().primary;

        div()
            .v_flex()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_capture_key_down(ev, cx);
            }))
            .child(
                // Top Body (Sidebar + Main)
                div()
                    .h_flex()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        // Sidebar
                        div()
                            .v_flex()
                            .w(px(230.))
                            .h_full()
                            .bg(sidebar_bg)
                            .border_r_1()
                            .border_color(border)
                            .p_4()
                            .justify_between()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_bold()
                                            .mb_3()
                                            .child("SoundLink"),
                                    )
                                    .child(
                                        Button::new("nav-sb")
                                            .label("Ses Tahtası")
                                            .when(self.active_tab == NavTab::Soundboard, |b| {
                                                b.primary()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.active_tab = NavTab::Soundboard;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("nav-cfg")
                                            .label("Ayarlar")
                                            .when(self.active_tab == NavTab::Settings, |b| {
                                                b.primary()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.active_tab = NavTab::Settings;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("nav-diag")
                                            .label("Sorun Giderici")
                                            .when(self.active_tab == NavTab::Diagnostics, |b| {
                                                b.primary()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.active_tab = NavTab::Diagnostics;
                                                cx.notify();
                                            })),
                                    )
                                    .when(self.active_tab == NavTab::Soundboard, |el| {
                                        el.child(
                                            div()
                                                .v_flex()
                                                .gap_1()
                                                .mt_4()
                                                .pt_4()
                                                .border_t_1()
                                                .border_color(border)
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(muted_fg)
                                                        .mb_1()
                                                        .child("KATEGORİLER"),
                                                )
                                                .child(cat_btn(
                                                    "cat-all",
                                                    "Tümü",
                                                    self.category_filter == CategoryFilter::All,
                                                    CategoryFilter::All,
                                                    cx,
                                                ))
                                                .child(cat_btn(
                                                    "cat-local",
                                                    "Yerel / İndirilenler",
                                                    self.category_filter == CategoryFilter::Local,
                                                    CategoryFilter::Local,
                                                    cx,
                                                ))
                                                .child(cat_btn(
                                                    "cat-stream",
                                                    "Canlı Linkler",
                                                    self.category_filter == CategoryFilter::Streams,
                                                    CategoryFilter::Streams,
                                                    cx,
                                                ))
                                                .child(cat_btn(
                                                    "cat-fav",
                                                    "Favoriler",
                                                    self.category_filter
                                                        == CategoryFilter::Favorites,
                                                    CategoryFilter::Favorites,
                                                    cx,
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("theme-toggle")
                                    .label(if is_dark {
                                        "☀ Aydınlık Tema"
                                    } else {
                                        "🌙 Karanlık Tema"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_theme(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        // Main View
                        div()
                            .v_flex()
                            .flex_1()
                            .h_full()
                            .p_5()
                            .overflow_hidden()
                            .child(match self.active_tab {
                                NavTab::Soundboard => soundboard::render_soundboard(self, window, cx)
                                    .into_any_element(),
                                NavTab::Settings => settings::render_settings(self, window, cx)
                                    .into_any_element(),
                                NavTab::Diagnostics => diagnostics::render_diagnostics(self, window, cx)
                                    .into_any_element(),
                            }),
                    ),
            )
            .child(
                // Bottom Mixer & Player Bar
                div()
                    .h_flex()
                    .h(px(74.))
                    .w_full()
                    .bg(sidebar_bg)
                    .border_t_1()
                    .border_color(border)
                    .px_5()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .child(
                        div()
                            .v_flex()
                            .w(px(220.))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted_fg)
                                    .child("Şu An Çalan"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .child(
                                        self.meters
                                            .now_playing
                                            .clone()
                                            .unwrap_or_else(|| "Hazır".to_string()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .gap_6()
                            .items_center()
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(
                                        div()
                                            .h_flex()
                                            .justify_between()
                                            .text_xs()
                                            .child("Hoparlör")
                                            .child(vu_bar(self.meters.monitor_rms, accent)),
                                    )
                                    .child(Slider::new(&self.monitor_vol_slider)),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(
                                        div()
                                            .h_flex()
                                            .justify_between()
                                            .text_xs()
                                            .child(if self.meters.vmic_connected {
                                                "Sanal Mikrofon (Bağlı)"
                                            } else {
                                                "Sanal Mikrofon (Bağlı Değil)"
                                            })
                                            .child(vu_bar(self.meters.virtual_mic_rms, accent)),
                                    )
                                    .child(Slider::new(&self.vmic_vol_slider)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("bar-pause")
                                    .label(if self.meters.is_paused {
                                        "Devam"
                                    } else {
                                        "Duraklat"
                                    })
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.audio.toggle_pause();
                                    })),
                            )
                            .child(
                                Button::new("bar-mic-mute")
                                    .label(if self.config.audio.mic_muted {
                                        "Mikrofon Kapalı"
                                    } else {
                                        "Mikrofon Açık"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.audio.mic_muted =
                                            !this.config.audio.mic_muted;
                                        this.sync_audio_shared(cx);
                                    })),
                            ),
                    ),
            )
    }
}

fn cat_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    target: CategoryFilter,
    cx: &mut Context<SoundLinkApp>,
) -> Button {
    Button::new(id)
        .label(label)
        .when(active, |b| b.primary())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.category_filter = target;
            cx.notify();
        }))
}

fn vu_bar(level: f32, color: Hsla) -> impl IntoElement {
    let pct = (level * 3.0).clamp(0.0, 1.0);
    div()
        .w(px(70.))
        .h(px(6.))
        .rounded_full()
        .bg(color.alpha(0.18))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(pct))
                .bg(color),
        )
}
