use ringbuf::traits::{Consumer, Observer};
use ringbuf::HeapCons;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub enum TrackSource {
    Memory {
        samples: Arc<Vec<f32>>,
        cursor: usize,
        start_sample: usize,
        end_sample: usize,
        loop_enabled: bool,
    },
    LiveRing {
        consumer: HeapCons<f32>,
        finished: Arc<AtomicBool>,
        prebuffered: bool,
        prebuffer_samples: usize,
    },
}

pub struct ActiveTrack {
    pub sound_id: String,
    pub title: String,
    pub source: TrackSource,
    pub volume: f32,
    pub fade_in_samples: usize,
    pub fade_out_samples: usize,
    pub played_samples: usize,
    pub stopping: bool,
    pub stop_fade_pos: usize,
    pub paused: bool,
}

impl ActiveTrack {
    pub fn new_memory(
        sound_id: String,
        title: String,
        samples: Arc<Vec<f32>>,
        volume: f32,
        loop_enabled: bool,
        start_sample: usize,
        end_sample: Option<usize>,
        fade_in_samples: usize,
        fade_out_samples: usize,
    ) -> Self {
        let len = samples.len();
        let start = start_sample.min(len);
        let end = end_sample.unwrap_or(len).clamp(start, len);
        Self {
            sound_id,
            title,
            source: TrackSource::Memory {
                samples,
                cursor: start,
                start_sample: start,
                end_sample: end,
                loop_enabled,
            },
            volume,
            fade_in_samples,
            fade_out_samples,
            played_samples: 0,
            stopping: false,
            stop_fade_pos: 0,
            paused: false,
        }
    }

    pub fn new_live(
        sound_id: String,
        title: String,
        consumer: HeapCons<f32>,
        finished: Arc<AtomicBool>,
        volume: f32,
        prebuffer_samples: usize,
        fade_in_samples: usize,
        fade_out_samples: usize,
    ) -> Self {
        Self {
            sound_id,
            title,
            source: TrackSource::LiveRing {
                consumer,
                finished,
                prebuffered: prebuffer_samples == 0,
                prebuffer_samples,
            },
            volume,
            fade_in_samples,
            fade_out_samples,
            played_samples: 0,
            stopping: false,
            stop_fade_pos: 0,
            paused: false,
        }
    }

    /// Reads up to `out.len()` interleaved stereo samples, adding them into `out`.
    /// Returns `true` if the track is still alive, `false` if it finished.
    pub fn mix_into(&mut self, out: &mut [f32]) -> bool {
        if self.paused {
            return true;
        }

        match &mut self.source {
            TrackSource::Memory {
                samples,
                cursor,
                start_sample,
                end_sample,
                loop_enabled,
            } => {
                let mut i = 0;
                while i < out.len() {
                    if *cursor >= *end_sample {
                        if *loop_enabled && *end_sample > *start_sample {
                            *cursor = *start_sample;
                        } else {
                            return false;
                        }
                    }

                    let mut gain = self.volume;
                    if self.fade_in_samples > 0 && self.played_samples < self.fade_in_samples {
                        gain *= self.played_samples as f32 / self.fade_in_samples as f32;
                    }
                    if self.stopping {
                        if self.fade_out_samples == 0 || self.stop_fade_pos >= self.fade_out_samples {
                            return false;
                        }
                        gain *= 1.0 - (self.stop_fade_pos as f32 / self.fade_out_samples as f32);
                        self.stop_fade_pos += 1;
                    }

                    out[i] += samples[*cursor] * gain;
                    *cursor += 1;
                    self.played_samples += 1;
                    i += 1;
                }
                true
            }
            TrackSource::LiveRing {
                consumer,
                finished,
                prebuffered,
                prebuffer_samples,
            } => {
                if !*prebuffered {
                    if consumer.occupied_len() >= *prebuffer_samples || finished.load(Ordering::Acquire) {
                        *prebuffered = true;
                    } else {
                        return true;
                    }
                }

                let mut i = 0;
                while i < out.len() {
                    if let Some(sample) = consumer.try_pop() {
                        let mut gain = self.volume;
                        if self.fade_in_samples > 0 && self.played_samples < self.fade_in_samples {
                            gain *= self.played_samples as f32 / self.fade_in_samples as f32;
                        }
                        if self.stopping {
                            if self.fade_out_samples == 0
                                || self.stop_fade_pos >= self.fade_out_samples
                            {
                                return false;
                            }
                            gain *=
                                1.0 - (self.stop_fade_pos as f32 / self.fade_out_samples as f32);
                            self.stop_fade_pos += 1;
                        }

                        out[i] += sample * gain;
                        self.played_samples += 1;
                        i += 1;
                    } else {
                        if finished.load(Ordering::Acquire) {
                            return false;
                        }
                        break;
                    }
                }
                true
            }
        }
    }
}

#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[inline]
pub fn soft_clip(sample: f32) -> f32 {
    if sample > 1.0 || sample < -1.0 {
        sample.tanh()
    } else {
        sample
    }
}

pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt().min(1.0)
}

/// Simple smooth noise gate for stereo interleaved buffers.
pub struct NoiseGate {
    envelope: f32,
}

impl NoiseGate {
    pub fn new() -> Self {
        Self { envelope: 0.0 }
    }

    pub fn process(&mut self, samples: &mut [f32], enabled: bool, threshold_db: f32, gain: f32) -> f32 {
        let rms = compute_rms(samples);
        let threshold_lin = db_to_linear(threshold_db);

        let target = if !enabled || rms >= threshold_lin {
            1.0
        } else {
            0.0
        };

        // Smooth attack/release to avoid clicks
        let coeff = if target > self.envelope { 0.25 } else { 0.05 };
        self.envelope += (target - self.envelope) * coeff;

        let effective_gain = gain * self.envelope;
        for s in samples.iter_mut() {
            *s = soft_clip(*s * effective_gain);
        }
        rms * effective_gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_track_mixes_and_finishes() {
        let data = Arc::new(vec![0.5_f32; 8]);
        let mut track = ActiveTrack::new_memory(
            "1".into(),
            "test".into(),
            data,
            0.5,
            false,
            0,
            None,
            0,
            0,
        );
        let mut out = vec![0.0_f32; 8];
        assert!(track.mix_into(&mut out));
        assert!(out.iter().all(|&s| (s - 0.25).abs() < 1e-6));

        let mut out2 = vec![0.0_f32; 4];
        assert!(!track.mix_into(&mut out2));
    }

    #[test]
    fn noise_gate_attenuates_below_threshold() {
        let mut gate = NoiseGate::new();
        let mut quiet = vec![0.0001_f32; 64];
        for _ in 0..20 {
            gate.process(&mut quiet, true, -30.0, 1.0);
        }
        assert!(quiet.iter().all(|&s| s.abs() < 0.001));
    }

    #[test]
    fn noise_gate_opens_above_threshold_and_soft_clip_clamps() {
        let mut gate = NoiseGate::new();
        let mut loud = vec![0.5_f32; 64];
        for _ in 0..30 {
            loud.fill(0.5);
            gate.process(&mut loud, true, -30.0, 1.0);
        }
        assert!(loud.iter().all(|&s| s > 0.45));
        assert!(soft_clip(5.0) <= 1.0 && soft_clip(-5.0) >= -1.0);
        assert!((compute_rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn live_ring_track_prebuffers_and_finishes() {
        use ringbuf::traits::{Producer, Split};
        let rb = ringbuf::HeapRb::<f32>::new(64);
        let (mut prod, cons) = rb.split();
        let finished = Arc::new(AtomicBool::new(false));
        let mut track = ActiveTrack::new_live(
            "live-1".into(),
            "Stream".into(),
            cons,
            Arc::clone(&finished),
            1.0,
            8,
            0,
            0,
        );

        let _ = prod.push_slice(&[0.25_f32; 4]);
        let mut out = vec![0.0_f32; 8];
        // Still waiting for 8-sample prebuffer
        assert!(track.mix_into(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));

        // Push remaining 4 samples and mark finished
        let _ = prod.push_slice(&[0.25_f32; 4]);
        finished.store(true, Ordering::Release);
        assert!(track.mix_into(&mut out));
        assert!(out.iter().all(|&s| (s - 0.25).abs() < 1e-6));

        // Now drained and finished -> returns false
        let mut out2 = vec![0.0_f32; 4];
        assert!(!track.mix_into(&mut out2));
    }

    #[test]
    fn paused_track_outputs_silence_without_advancing() {
        let data = Arc::new(vec![0.8_f32; 8]);
        let mut track = ActiveTrack::new_memory("p".into(), "p".into(), data, 1.0, false, 0, None, 0, 0);
        track.paused = true;
        let mut out = vec![0.0_f32; 8];
        assert!(track.mix_into(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        track.paused = false;
        assert!(track.mix_into(&mut out));
        assert!(out.iter().all(|&s| (s - 0.8).abs() < 1e-6));
    }
}
