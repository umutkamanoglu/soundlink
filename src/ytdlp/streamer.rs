use super::{configure_hidden_command, resolve_ffmpeg, resolve_ytdlp};
use anyhow::{Context, Result};
use ringbuf::traits::{Observer, Producer, Split};
use ringbuf::{HeapCons, HeapRb};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub struct LiveStreamHandle {
    pub consumer: HeapCons<f32>,
    pub finished: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
}

/// Fast-path: streams directly from a resolved CDN audio URL using low-latency `ffmpeg`,
/// avoiding a second `yt-dlp` process startup and extraction.
pub fn start_direct_ffmpeg_stream(direct_url: &str, sample_rate: u32) -> Result<LiveStreamHandle> {
    let ffmpeg_bin = resolve_ffmpeg()
        .context("ffmpeg bulunamadı. 'Sorun Giderici' sekmesinden otomatik indirebilirsiniz.")?;

    let mut ffmpeg_cmd = Command::new(ffmpeg_bin);
    configure_hidden_command(&mut ffmpeg_cmd);
    ffmpeg_cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-fflags",
        "nobuffer",
        "-flags",
        "low_delay",
        "-probesize",
        "32768",
        "-analyzeduration",
        "0",
        "-reconnect",
        "1",
        "-reconnect_streamed",
        "1",
        "-reconnect_delay_max",
        "2",
        "-i",
        direct_url,
        "-vn",
        "-f",
        "f32le",
        "-acodec",
        "pcm_f32le",
        "-ar",
        &sample_rate.to_string(),
        "-ac",
        "2",
        "pipe:1",
    ]);
    ffmpeg_cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut ffmpeg_child = ffmpeg_cmd
        .spawn()
        .context("ffmpeg doğrudan akışı başlatılamadı")?;
    let ffmpeg_stdout = ffmpeg_child
        .stdout
        .take()
        .context("ffmpeg stdout alınamadı")?;

    spawn_pcm_reader(sample_rate, None, ffmpeg_child, ffmpeg_stdout)
}

/// Fallback pipe: `yt-dlp -o - | ffmpeg -i pipe:0`.
pub fn start_live_stream(
    url: &str,
    sample_rate: u32,
    cookies_browser: Option<&str>,
) -> Result<LiveStreamHandle> {
    let ytdlp_bin = resolve_ytdlp()
        .context("yt-dlp bulunamadı. 'Sorun Giderici' sekmesinden otomatik indirebilirsiniz.")?;
    let ffmpeg_bin = resolve_ffmpeg()
        .context("ffmpeg bulunamadı. 'Sorun Giderici' sekmesinden otomatik indirebilirsiniz.")?;

    let mut ytdlp_cmd = Command::new(ytdlp_bin);
    configure_hidden_command(&mut ytdlp_cmd);
    ytdlp_cmd.args(["-f", "ba/b", "--no-playlist", "--no-warnings", "-o", "-"]);
    if let Some(browser) = cookies_browser.filter(|s| !s.trim().is_empty()) {
        ytdlp_cmd.args(["--cookies-from-browser", browser.trim()]);
    }
    ytdlp_cmd.arg(url);
    ytdlp_cmd.stdout(Stdio::piped()).stderr(Stdio::null());

    let mut ytdlp_child = ytdlp_cmd.spawn().context("yt-dlp akışı başlatılamadı")?;
    let ytdlp_stdout = ytdlp_child
        .stdout
        .take()
        .context("yt-dlp stdout alınamadı")?;

    let mut ffmpeg_cmd = Command::new(ffmpeg_bin);
    configure_hidden_command(&mut ffmpeg_cmd);
    ffmpeg_cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-fflags",
        "nobuffer",
        "-flags",
        "low_delay",
        "-probesize",
        "32768",
        "-analyzeduration",
        "0",
        "-i",
        "pipe:0",
        "-vn",
        "-f",
        "f32le",
        "-acodec",
        "pcm_f32le",
        "-ar",
        &sample_rate.to_string(),
        "-ac",
        "2",
        "pipe:1",
    ]);
    ffmpeg_cmd
        .stdin(ytdlp_stdout)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut ffmpeg_child = ffmpeg_cmd
        .spawn()
        .context("ffmpeg ses çözücüsü başlatılamadı")?;
    let ffmpeg_stdout = ffmpeg_child
        .stdout
        .take()
        .context("ffmpeg stdout alınamadı")?;

    spawn_pcm_reader(sample_rate, Some(ytdlp_child), ffmpeg_child, ffmpeg_stdout)
}

fn spawn_pcm_reader(
    sample_rate: u32,
    mut ytdlp_child: Option<Child>,
    mut ffmpeg_child: Child,
    mut ffmpeg_stdout: impl Read + Send + 'static,
) -> Result<LiveStreamHandle> {
    let rb = HeapRb::<f32>::new((sample_rate as usize) * 2 * 6);
    let (mut prod, cons) = rb.split();
    let finished = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));

    let finished_clone = Arc::clone(&finished);
    let cancel_clone = Arc::clone(&cancel);

    thread::Builder::new()
        .name("soundlink-pcm-stream".into())
        .spawn(move || {
            let mut byte_buf = [0_u8; 4096];
            let mut leftover: Vec<u8> = Vec::with_capacity(4);

            loop {
                if cancel_clone.load(Ordering::Acquire) {
                    break;
                }
                match ffmpeg_stdout.read(&mut byte_buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        leftover.extend_from_slice(&byte_buf[..n]);
                        let usable = (leftover.len() / 4) * 4;
                        let mut idx = 0;
                        while idx < usable {
                            if cancel_clone.load(Ordering::Acquire) {
                                break;
                            }
                            let sample = f32::from_le_bytes([
                                leftover[idx],
                                leftover[idx + 1],
                                leftover[idx + 2],
                                leftover[idx + 3],
                            ]);
                            while prod.vacant_len() == 0 {
                                if cancel_clone.load(Ordering::Acquire) {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(5));
                            }
                            let _ = prod.try_push(sample);
                            idx += 4;
                        }
                        leftover.drain(..usable);
                    }
                    Err(_) => break,
                }
            }

            if let Some(mut ytdlp) = ytdlp_child.take() {
                let _ = ytdlp.kill();
                let _ = ytdlp.wait();
            }
            let _ = ffmpeg_child.kill();
            let _ = ffmpeg_child.wait();
            finished_clone.store(true, Ordering::Release);
        })
        .context("Streaming thread başlatılamadı")?;

    Ok(LiveStreamHandle {
        consumer: cons,
        finished,
        cancel,
    })
}
