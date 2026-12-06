pub mod decoder;
pub mod devices;
pub mod mixer;

use crate::config::{AudioSettings, PlaybackSettings};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use mixer::{compute_rms, soft_clip, ActiveTrack, NoiseGate};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct AudioMeters {
    pub monitor_rms: f32,
    pub virtual_mic_rms: f32,
    pub mic_rms: f32,
    pub active_tracks: usize,
    pub underruns: u64,
    pub is_paused: bool,
    pub now_playing: Option<String>,
    pub vmic_connected: bool,
    pub mic_connected: bool,
    pub last_error: Option<String>,
}

pub struct AtomicAudioState {
    pub monitor_rms_bits: AtomicU32,
    pub virtual_mic_rms_bits: AtomicU32,
    pub mic_rms_bits: AtomicU32,
    pub active_tracks: AtomicU32,
    pub underruns: AtomicU64,
    pub is_paused: AtomicBool,
    pub vmic_connected: AtomicBool,
    pub mic_connected: AtomicBool,
    pub now_playing: Mutex<Option<String>>,
    pub last_error: Mutex<Option<String>>,
    pub audio_settings: Mutex<AudioSettings>,
    pub playback_settings: Mutex<PlaybackSettings>,
}

impl AtomicAudioState {
    pub fn new(audio: AudioSettings, playback: PlaybackSettings) -> Self {
        Self {
            monitor_rms_bits: AtomicU32::new(0),
            virtual_mic_rms_bits: AtomicU32::new(0),
            mic_rms_bits: AtomicU32::new(0),
            active_tracks: AtomicU32::new(0),
            underruns: AtomicU64::new(0),
            is_paused: AtomicBool::new(false),
            vmic_connected: AtomicBool::new(false),
            mic_connected: AtomicBool::new(false),
            now_playing: Mutex::new(None),
            last_error: Mutex::new(None),
            audio_settings: Mutex::new(audio),
            playback_settings: Mutex::new(playback),
        }
    }

    pub fn meters(&self) -> AudioMeters {
        AudioMeters {
            monitor_rms: f32::from_bits(self.monitor_rms_bits.load(Ordering::Relaxed)),
            virtual_mic_rms: f32::from_bits(self.virtual_mic_rms_bits.load(Ordering::Relaxed)),
            mic_rms: f32::from_bits(self.mic_rms_bits.load(Ordering::Relaxed)),
            active_tracks: self.active_tracks.load(Ordering::Relaxed) as usize,
            underruns: self.underruns.load(Ordering::Relaxed),
            is_paused: self.is_paused.load(Ordering::Relaxed),
            now_playing: self.now_playing.lock().ok().and_then(|g| g.clone()),
            vmic_connected: self.vmic_connected.load(Ordering::Relaxed),
            mic_connected: self.mic_connected.load(Ordering::Relaxed),
            last_error: self.last_error.lock().ok().and_then(|g| g.clone()),
        }
    }
}

pub enum AudioCommand {
    PlayMemory {
        sound_id: String,
        title: String,
        samples: Arc<Vec<f32>>,
        volume: f32,
        loop_enabled: bool,
        trim_start_secs: f64,
        trim_end_secs: Option<f64>,
    },
    PlayLiveStream {
        sound_id: String,
        title: String,
        consumer: HeapCons<f32>,
        finished: Arc<AtomicBool>,
        volume: f32,
        prebuffer_ms: u32,
    },
    StopAll,
    TogglePause,
    UpdateDevices(AudioSettings),
    UpdatePlayback(PlaybackSettings),
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::Sender<AudioCommand>,
    pub shared: Arc<AtomicAudioState>,
}

impl AudioEngine {
    pub fn start(audio: AudioSettings, playback: PlaybackSettings) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let shared = Arc::new(AtomicAudioState::new(audio.clone(), playback.clone()));
        let shared_clone = Arc::clone(&shared);

        thread::Builder::new()
            .name("soundlink-audio-mixer".into())
            .spawn(move || {
                run_audio_thread(rx, shared_clone, audio, playback);
            })
            .expect("Ses motoru thread başlatılamadı");

        Self { tx, shared }
    }

    pub fn play_memory(
        &self,
        sound_id: String,
        title: String,
        samples: Arc<Vec<f32>>,
        volume: f32,
        loop_enabled: bool,
        trim_start_secs: f64,
        trim_end_secs: Option<f64>,
    ) {
        let _ = self.tx.send(AudioCommand::PlayMemory {
            sound_id,
            title,
            samples,
            volume,
            loop_enabled,
            trim_start_secs,
            trim_end_secs,
        });
    }

    pub fn play_live_stream(
        &self,
        sound_id: String,
        title: String,
        consumer: HeapCons<f32>,
        finished: Arc<AtomicBool>,
        volume: f32,
        prebuffer_ms: u32,
    ) {
        let _ = self.tx.send(AudioCommand::PlayLiveStream {
            sound_id,
            title,
            consumer,
            finished,
            volume,
            prebuffer_ms,
        });
    }

    pub fn stop_all(&self) {
        let _ = self.tx.send(AudioCommand::StopAll);
    }

    pub fn toggle_pause(&self) {
        let _ = self.tx.send(AudioCommand::TogglePause);
    }

    pub fn update_devices(&self, settings: AudioSettings) {
        if let Ok(mut guard) = self.shared.audio_settings.lock() {
            *guard = settings.clone();
        }
        let _ = self.tx.send(AudioCommand::UpdateDevices(settings));
    }

    pub fn update_playback(&self, settings: PlaybackSettings) {
        if let Ok(mut guard) = self.shared.playback_settings.lock() {
            *guard = settings.clone();
        }
        let _ = self.tx.send(AudioCommand::UpdatePlayback(settings));
    }

    pub fn meters(&self) -> AudioMeters {
        self.shared.meters()
    }
}

struct ActiveStreams {
    _monitor: Option<Stream>,
    _virtual_mic: Option<Stream>,
    _real_mic: Option<Stream>,
}

fn run_audio_thread(
    rx: mpsc::Receiver<AudioCommand>,
    shared: Arc<AtomicAudioState>,
    mut audio_cfg: AudioSettings,
    mut playback_cfg: PlaybackSettings,
) {
    let ring_capacity = 48_000 * 2; // 1 second stereo buffer
    let mut tracks: Vec<ActiveTrack> = Vec::new();
    let mut noise_gate = NoiseGate::new();

    let (mut mon_prod, mut vmic_prod, mut mic_cons, mut _streams) =
        rebuild_streams(&audio_cfg, ring_capacity, &shared);

    const CHUNK_SAMPLES: usize = 512; // 256 stereo frames (~5.3ms @ 48kHz)
    let mut sb_buf = vec![0.0_f32; CHUNK_SAMPLES];
    let mut mic_buf = vec![0.0_f32; CHUNK_SAMPLES];
    let mut mon_out = vec![0.0_f32; CHUNK_SAMPLES];
    let mut vmic_out = vec![0.0_f32; CHUNK_SAMPLES];

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                AudioCommand::PlayMemory {
                    sound_id,
                    title,
                    samples,
                    volume,
                    loop_enabled,
                    trim_start_secs,
                    trim_end_secs,
                } => {
                    if !playback_cfg.overlap_sounds {
                        for t in &mut tracks {
                            t.stopping = true;
                        }
                    }
                    let sr = audio_cfg.sample_rate as f64;
                    let start_sample = ((trim_start_secs * sr) as usize) * 2;
                    let end_sample = trim_end_secs.map(|s| ((s * sr) as usize) * 2);
                    let fade_in = ((playback_cfg.fade_in_ms as f64 / 1000.0) * sr) as usize * 2;
                    let fade_out = ((playback_cfg.fade_out_ms as f64 / 1000.0) * sr) as usize * 2;
                    tracks.push(ActiveTrack::new_memory(
                        sound_id,
                        title,
                        samples,
                        volume,
                        loop_enabled,
                        start_sample,
                        end_sample,
                        fade_in,
                        fade_out,
                    ));
                    shared.is_paused.store(false, Ordering::Relaxed);
                }
                AudioCommand::PlayLiveStream {
                    sound_id,
                    title,
                    consumer,
                    finished,
                    volume,
                    prebuffer_ms,
                } => {
                    if !playback_cfg.overlap_sounds {
                        for t in &mut tracks {
                            t.stopping = true;
                        }
                    }
                    let sr = audio_cfg.sample_rate as f64;
                    let prebuf = ((prebuffer_ms as f64 / 1000.0) * sr) as usize * 2;
                    let fade_in = ((playback_cfg.fade_in_ms as f64 / 1000.0) * sr) as usize * 2;
                    let fade_out = ((playback_cfg.fade_out_ms as f64 / 1000.0) * sr) as usize * 2;
                    tracks.push(ActiveTrack::new_live(
                        sound_id,
                        title,
                        consumer,
                        finished,
                        volume,
                        prebuf,
                        fade_in,
                        fade_out,
                    ));
                    shared.is_paused.store(false, Ordering::Relaxed);
                }
                AudioCommand::StopAll => {
                    tracks.clear();
                    shared.is_paused.store(false, Ordering::Relaxed);
                }
                AudioCommand::TogglePause => {
                    let next = !shared.is_paused.load(Ordering::Relaxed);
                    shared.is_paused.store(next, Ordering::Relaxed);
                    for t in &mut tracks {
                        t.paused = next;
                    }
                }
                AudioCommand::UpdateDevices(new_cfg) => {
                    audio_cfg = new_cfg;
                    let rebuilt = rebuild_streams(&audio_cfg, ring_capacity, &shared);
                    mon_prod = rebuilt.0;
                    vmic_prod = rebuilt.1;
                    mic_cons = rebuilt.2;
                    _streams = rebuilt.3;
                }
                AudioCommand::UpdatePlayback(new_pb) => {
                    playback_cfg = new_pb;
                }
            }
        }

        if let Ok(latest) = shared.audio_settings.lock() {
            audio_cfg = latest.clone();
        }

        let mon_active = _streams._monitor.is_some();
        let vmic_active = vmic_prod.is_some();
        let need_mon = mon_active && mon_prod.vacant_len() >= CHUNK_SAMPLES;
        let need_vmic = vmic_active
            && vmic_prod
                .as_ref()
                .is_some_and(|p| p.vacant_len() >= CHUNK_SAMPLES);

        let should_mix = if mon_active { need_mon } else { need_vmic };

        if should_mix {
            sb_buf.fill(0.0);
            tracks.retain_mut(|t| t.mix_into(&mut sb_buf));

            let active_count = tracks.len() as u32;
            shared.active_tracks.store(active_count, Ordering::Relaxed);
            if let Ok(mut np) = shared.now_playing.lock() {
                *np = tracks.last().map(|t| t.title.clone());
            }

            // Read microphone passthrough
            mic_buf.fill(0.0);
            if let Some(cons) = mic_cons.as_mut() {
                for s in mic_buf.iter_mut() {
                    *s = cons.try_pop().unwrap_or(0.0);
                }
            }

            let mic_level = if audio_cfg.mic_passthrough && !audio_cfg.mic_muted {
                noise_gate.process(
                    &mut mic_buf,
                    audio_cfg.noise_gate_enabled,
                    audio_cfg.noise_gate_db,
                    audio_cfg.mic_gain,
                )
            } else {
                mic_buf.fill(0.0);
                0.0
            };
            shared
                .mic_rms_bits
                .store(mic_level.to_bits(), Ordering::Relaxed);

            // Auto-ducking when mic is active
            let duck = if playback_cfg.auto_ducking && mic_level > 0.02 {
                1.0 - playback_cfg.ducking_amount.clamp(0.0, 0.9)
            } else {
                1.0
            };

            let mon_gain = if audio_cfg.monitor_muted {
                0.0
            } else {
                audio_cfg.monitor_volume * duck
            };
            let vmic_gain = if audio_cfg.virtual_mic_muted {
                0.0
            } else {
                audio_cfg.virtual_mic_volume * duck
            };

            for i in 0..CHUNK_SAMPLES {
                let sb = sb_buf[i];
                mon_out[i] = soft_clip(sb * mon_gain);
                vmic_out[i] = soft_clip(sb * vmic_gain + mic_buf[i]);
            }

            shared
                .monitor_rms_bits
                .store(compute_rms(&mon_out).to_bits(), Ordering::Relaxed);
            shared
                .virtual_mic_rms_bits
                .store(compute_rms(&vmic_out).to_bits(), Ordering::Relaxed);

            if need_mon {
                let _ = mon_prod.push_slice(&mon_out);
            }
            if let Some(vp) = vmic_prod.as_mut() {
                if vp.vacant_len() >= CHUNK_SAMPLES {
                    let _ = vp.push_slice(&vmic_out);
                }
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

fn rebuild_streams(
    cfg: &AudioSettings,
    ring_capacity: usize,
    shared: &Arc<AtomicAudioState>,
) -> (
    HeapProd<f32>,
    Option<HeapProd<f32>>,
    Option<HeapCons<f32>>,
    ActiveStreams,
) {
    if let Ok(mut err) = shared.last_error.lock() {
        *err = None;
    }

    let mon_rb = HeapRb::<f32>::new(ring_capacity);
    let (mon_prod, mon_cons) = mon_rb.split();

    let mon_stream = devices::find_output_device(cfg.monitor_device.as_deref())
        .and_then(|dev| match build_output_stream(&dev, cfg.sample_rate, mon_cons, Arc::clone(shared)) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::error!("Monitor çıkışı açılamadı: {e}");
                if let Ok(mut err) = shared.last_error.lock() {
                    *err = Some(format!("Hoparlör hatası: {e}"));
                }
                None
            }
        });

    let (vmic_prod, vmic_stream) = if let Some(ref vmic_name) = cfg.virtual_mic_device {
        let rb = HeapRb::<f32>::new(ring_capacity);
        let (prod, cons) = rb.split();
        let stream = devices::find_output_device(Some(vmic_name))
            .and_then(|dev| match build_output_stream(&dev, cfg.sample_rate, cons, Arc::clone(shared)) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::error!("Sanal mikrofon çıkışı açılamadı ({vmic_name}): {e}");
                    if let Ok(mut err) = shared.last_error.lock() {
                        *err = Some(format!("Sanal mikrofon hatası: {e}"));
                    }
                    None
                }
            });
        if stream.is_some() {
            (Some(prod), stream)
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let (mic_cons, mic_stream) = if cfg.mic_passthrough {
        let rb = HeapRb::<f32>::new(ring_capacity);
        let (prod, cons) = rb.split();
        let stream = devices::find_input_device(cfg.real_mic_device.as_deref())
            .and_then(|dev| match build_input_stream(&dev, cfg.sample_rate, prod) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::error!("Gerçek mikrofon açılamadı: {e}");
                    if let Ok(mut err) = shared.last_error.lock() {
                        *err = Some(format!("Mikrofon hatası: {e}"));
                    }
                    None
                }
            });
        if stream.is_some() {
            (Some(cons), stream)
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    shared
        .vmic_connected
        .store(vmic_stream.is_some(), Ordering::Relaxed);
    shared
        .mic_connected
        .store(mic_stream.is_some(), Ordering::Relaxed);

    (
        mon_prod,
        vmic_prod,
        mic_cons,
        ActiveStreams {
            _monitor: mon_stream,
            _virtual_mic: vmic_stream,
            _real_mic: mic_stream,
        },
    )
}

fn build_output_stream(
    device: &cpal::Device,
    target_rate: u32,
    mut cons: HeapCons<f32>,
    shared: Arc<AtomicAudioState>,
) -> Result<Stream> {
    let default_cfg = device.default_output_config().context("Çıkış yapılandırması alınamadı")?;
    let channels = default_cfg.channels() as usize;
    let final_cfg: StreamConfig = if default_cfg.sample_rate().0 == target_rate {
        default_cfg.clone().into()
    } else if device
        .supported_output_configs()
        .map(|mut cfgs| {
            cfgs.any(|c| {
                c.min_sample_rate().0 <= target_rate
                    && c.max_sample_rate().0 >= target_rate
                    && c.channels() == default_cfg.channels()
            })
        })
        .unwrap_or(false)
    {
        StreamConfig {
            channels: default_cfg.channels(),
            sample_rate: cpal::SampleRate(target_rate),
            buffer_size: cpal::BufferSize::Default,
        }
    } else {
        default_cfg.clone().into()
    };

    let err_fn = |err| tracing::warn!("Ses çıkış akışı hatası: {}", err);

    let stream = match default_cfg.sample_format() {
        SampleFormat::F32 => device.build_output_stream(
            &final_cfg,
            move |data: &mut [f32], _| {
                fill_output_buffer(data, channels, &mut cons, &shared);
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_output_stream(
            &final_cfg,
            move |data: &mut [i16], _| {
                for frame in data.chunks_mut(channels) {
                    let l = cons.try_pop().unwrap_or(0.0);
                    let r = cons.try_pop().unwrap_or(l);
                    for (idx, s) in frame.iter_mut().enumerate() {
                        let v = if idx % 2 == 0 { l } else { r };
                        *s = (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                }
            },
            err_fn,
            None,
        )?,
        _ => anyhow::bail!("Desteklenmeyen ses örneklem formatı"),
    };

    stream.play()?;
    Ok(stream)
}

fn fill_output_buffer(
    data: &mut [f32],
    channels: usize,
    cons: &mut HeapCons<f32>,
    shared: &AtomicAudioState,
) {
    let mut had_underrun = false;
    for frame in data.chunks_mut(channels) {
        let l = match cons.try_pop() {
            Some(v) => v,
            None => {
                had_underrun = true;
                0.0
            }
        };
        let r = cons.try_pop().unwrap_or(l);
        for (idx, s) in frame.iter_mut().enumerate() {
            *s = if idx % 2 == 0 { l } else { r };
        }
    }
    if had_underrun && shared.active_tracks.load(Ordering::Relaxed) > 0 {
        shared.underruns.fetch_add(1, Ordering::Relaxed);
    }
}

fn build_input_stream(
    device: &cpal::Device,
    _target_rate: u32,
    mut prod: HeapProd<f32>,
) -> Result<Stream> {
    let default_cfg = device.default_input_config().context("Mikrofon yapılandırması alınamadı")?;
    let channels = default_cfg.channels() as usize;
    let config: StreamConfig = default_cfg.clone().into();
    let err_fn = |err| tracing::warn!("Mikrofon akışı hatası: {}", err);

    let stream = match default_cfg.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| {
                for frame in data.chunks_exact(channels) {
                    let l = frame[0];
                    let r = if channels > 1 { frame[1] } else { l };
                    let _ = prod.try_push(l);
                    let _ = prod.try_push(r);
                }
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| {
                for frame in data.chunks_exact(channels) {
                    let l = frame[0] as f32 / i16::MAX as f32;
                    let r = if channels > 1 {
                        frame[1] as f32 / i16::MAX as f32
                    } else {
                        l
                    };
                    let _ = prod.try_push(l);
                    let _ = prod.try_push(r);
                }
            },
            err_fn,
            None,
        )?,
        _ => anyhow::bail!("Desteklenmeyen mikrofon formatı"),
    };

    stream.play()?;
    Ok(stream)
}
