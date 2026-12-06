use anyhow::{Context, Result};
use rubato::{FftFixedIn, Resampler};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    /// Interleaved stereo f32 samples at `sample_rate`.
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub duration_secs: f64,
}

pub fn decode_file_to_stereo_f32(path: &Path, target_sample_rate: u32) -> Result<DecodedAudio> {
    let file = File::open(path).with_context(|| format!("Ses dosyası açılamadı: {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .context("Ses formatı çözümlenemedi")?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .context("Ses dosyasında geçerli bir ses kanalı bulunamadı")?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let src_sample_rate = codec_params.sample_rate.unwrap_or(target_sample_rate);
    let src_channels = codec_params.channels.map(|c| c.count()).unwrap_or(2).max(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .context("Ses codec başlatılamadı")?;

    let mut stereo_samples: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };

        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };

        let spec = *decoded.spec();
        let buf = sample_buf.get_or_insert_with(|| {
            SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
        });
        buf.copy_interleaved_ref(decoded);

        let data = buf.samples();
        let ch = spec.channels.count().max(1);
        if ch == 1 {
            for &s in data {
                stereo_samples.push(s);
                stereo_samples.push(s);
            }
        } else if ch == 2 {
            stereo_samples.extend_from_slice(data);
        } else {
            for frame in data.chunks_exact(ch) {
                stereo_samples.push(frame[0]);
                stereo_samples.push(frame[1]);
            }
        }
    }

    let final_samples = if src_sample_rate != target_sample_rate && !stereo_samples.is_empty() {
        resample_stereo(&stereo_samples, src_sample_rate, target_sample_rate)
            .unwrap_or(stereo_samples)
    } else {
        stereo_samples
    };

    let total_frames = final_samples.len() / 2;
    let duration_secs = total_frames as f64 / target_sample_rate as f64;
    let _ = src_channels;

    Ok(DecodedAudio {
        samples: final_samples,
        sample_rate: target_sample_rate,
        duration_secs,
    })
}

pub fn resample_stereo(input: &[f32], from_rate: u32, to_rate: u32) -> Result<Vec<f32>> {
    if from_rate == to_rate || input.is_empty() {
        return Ok(input.to_vec());
    }

    let frames = input.len() / 2;
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    for pair in input.chunks_exact(2) {
        left.push(pair[0]);
        right.push(pair[1]);
    }

    let chunk_size = 1024;
    let mut resampler = FftFixedIn::<f32>::new(
        from_rate as usize,
        to_rate as usize,
        chunk_size,
        2,
        2,
    )?;

    let mut out_interleaved = Vec::with_capacity((frames as f64 * (to_rate as f64 / from_rate as f64)) as usize * 2 + 2048);
    let mut pos = 0;

    while pos < frames {
        let end = (pos + chunk_size).min(frames);
        let mut l_chunk = left[pos..end].to_vec();
        let mut r_chunk = right[pos..end].to_vec();
        if l_chunk.len() < chunk_size {
            l_chunk.resize(chunk_size, 0.0);
            r_chunk.resize(chunk_size, 0.0);
        }

        let waves_in = vec![l_chunk, r_chunk];
        let waves_out = resampler.process(&waves_in, None)?;
        let out_frames = waves_out[0].len();
        for i in 0..out_frames {
            out_interleaved.push(waves_out[0][i]);
            out_interleaved.push(waves_out[1][i]);
        }
        pos += chunk_size;
    }

    Ok(out_interleaved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_preserves_approximate_duration() {
        let from_rate = 44_100;
        let to_rate = 48_000;
        let frames = from_rate as usize; // 1 second
        let mut input = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = ((i as f32) * 440.0 * std::f32::consts::TAU / from_rate as f32).sin() * 0.5;
            input.push(s);
            input.push(s);
        }
        let out = resample_stereo(&input, from_rate, to_rate).expect("resample failed");
        let out_frames = out.len() / 2;
        assert!(out_frames >= 47_000 && out_frames <= 50_000);
    }

    #[test]
    fn decodes_real_mono_wav_and_resamples_to_stereo_48k() {
        let path = std::env::temp_dir().join("soundlink_test_44k_mono.wav");
        let sr: u32 = 44_100;
        let num_samples: u32 = 4_410; // 0.1s
        let data_bytes: u32 = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 2).to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let s = ((i as f32) * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 10_000.0;
            wav.extend_from_slice(&(s as i16).to_le_bytes());
        }
        std::fs::write(&path, &wav).expect("write wav");

        let decoded = decode_file_to_stereo_f32(&path, 48_000).expect("decode wav");
        let _ = std::fs::remove_file(&path);

        assert_eq!(decoded.sample_rate, 48_000);
        assert!(decoded.samples.len() >= 8_000);
        assert!(decoded.samples.iter().any(|&s| s.abs() > 0.05));
    }

    #[test]
    fn decode_missing_file_returns_error() {
        let missing = std::env::temp_dir().join("soundlink_nonexistent_audio_12345.wav");
        assert!(decode_file_to_stereo_f32(&missing, 48_000).is_err());
    }
}
