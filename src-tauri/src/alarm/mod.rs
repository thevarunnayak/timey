use std::f32::consts::PI;
use std::fs::{self, File};
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::CustomSound;

const SAMPLE_RATE: u32 = 44_100;
const MAX_CUSTOM_SOUND_BYTES: u64 = 25 * 1024 * 1024; // 25 MB
const ALLOWED_EXTENSIONS: &[&str] = &["wav", "mp3", "ogg", "flac"];
const PREVIEW_DURATION_SECS: u32 = 4;

#[derive(Debug)]
enum AudioCommand {
    Play {
        sound_id: String,
        custom_path: Option<PathBuf>,
        volume: u8,
        duration_secs: u32,
        loop_playback: bool,
    },
    StopAll,
    Shutdown,
}

#[derive(Debug)]
pub struct AudioEngine {
    tx: Sender<AudioCommand>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCommand>();

        thread::Builder::new()
            .name("timey-audio".to_string())
            .spawn(move || {
                audio_worker_loop(rx);
            })
            .expect("failed to spawn audio worker thread");

        Self { tx }
    }

    pub fn play_alarm(
        &self,
        sound_id: &str,
        custom_path: Option<PathBuf>,
        volume: u8,
        duration_secs: u32,
    ) {
        if sound_id == "silent" || volume == 0 {
            self.stop();
            return;
        }
        let _ = self.tx.send(AudioCommand::Play {
            sound_id: sound_id.to_string(),
            custom_path,
            volume: volume.min(100),
            duration_secs: duration_secs.max(1),
            loop_playback: true,
        });
    }

    pub fn preview_sound(&self, sound_id: &str, custom_path: Option<PathBuf>, volume: u8) {
        if sound_id == "silent" || volume == 0 {
            self.stop();
            return;
        }
        let _ = self.tx.send(AudioCommand::Play {
            sound_id: sound_id.to_string(),
            custom_path,
            volume: volume.min(100),
            duration_secs: PREVIEW_DURATION_SECS,
            loop_playback: false,
        });
    }

    pub fn stop(&self) {
        let _ = self.tx.send(AudioCommand::StopAll);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(AudioCommand::Shutdown);
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn stop_and_release_audio(
    active_sink: &mut Option<Sink>,
    active_stream: &mut Option<(OutputStream, OutputStreamHandle)>,
    stop_at: &mut Option<Instant>,
) {
    if let Some(sink) = active_sink.take() {
        sink.stop();
    }
    drop(active_stream.take());
    *stop_at = None;
}

fn ensure_audio_stream(
    active_stream: &mut Option<(OutputStream, OutputStreamHandle)>,
) -> Option<OutputStreamHandle> {
    if let Some((_, handle)) = active_stream.as_ref() {
        return Some(handle.clone());
    }
    match OutputStream::try_default() {
        Ok((stream, handle)) => {
            *active_stream = Some((stream, handle.clone()));
            Some(handle)
        }
        Err(err) => {
            log::warn!("Audio output device unavailable: {}", err);
            None
        }
    }
}

fn create_sink_with_recovery(
    active_stream: &mut Option<(OutputStream, OutputStreamHandle)>,
) -> Option<Sink> {
    let handle = ensure_audio_stream(active_stream)?;
    if let Ok(sink) = Sink::try_new(&handle) {
        return Some(sink);
    }

    // Re-open default output device once if the cached stream became stale (e.g. sleep/wake or device switch).
    drop(active_stream.take());
    let fresh_handle = ensure_audio_stream(active_stream)?;
    match Sink::try_new(&fresh_handle) {
        Ok(sink) => Some(sink),
        Err(err) => {
            log::warn!("Failed creating audio sink: {}", err);
            drop(active_stream.take());
            None
        }
    }
}

fn audio_worker_loop(rx: mpsc::Receiver<AudioCommand>) {
    let mut active_stream: Option<(OutputStream, OutputStreamHandle)> = None;
    let mut active_sink: Option<Sink> = None;
    let mut stop_at: Option<Instant> = None;

    loop {
        let timeout = match stop_at {
            Some(deadline) => {
                let now = Instant::now();
                if now >= deadline {
                    stop_and_release_audio(&mut active_sink, &mut active_stream, &mut stop_at);
                    Duration::from_secs(3600)
                } else {
                    deadline.saturating_duration_since(now)
                }
            }
            None => Duration::from_secs(3600),
        };

        let cmd = if stop_at.is_some() {
            match rx.recv_timeout(timeout) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    stop_and_release_audio(&mut active_sink, &mut active_stream, &mut stop_at);
                    None
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };

        if let Some(command) = cmd {
            match command {
                AudioCommand::Play {
                    sound_id,
                    custom_path,
                    volume,
                    duration_secs,
                    loop_playback,
                } => {
                    if let Some(sink) = active_sink.take() {
                        sink.stop();
                    }
                    stop_at = None;

                    if let Some(sink) = create_sink_with_recovery(&mut active_stream) {
                        sink.set_volume(f32::from(volume) / 100.0);
                        if append_audio_source(
                            &sink,
                            &sound_id,
                            custom_path.as_deref(),
                            loop_playback,
                        ) {
                            sink.play();
                            active_sink = Some(sink);
                            stop_at = Some(
                                Instant::now() + Duration::from_secs(u64::from(duration_secs)),
                            );
                        } else {
                            stop_and_release_audio(
                                &mut active_sink,
                                &mut active_stream,
                                &mut stop_at,
                            );
                        }
                    }
                }
                AudioCommand::StopAll => {
                    stop_and_release_audio(&mut active_sink, &mut active_stream, &mut stop_at);
                }
                AudioCommand::Shutdown => {
                    stop_and_release_audio(&mut active_sink, &mut active_stream, &mut stop_at);
                    break;
                }
            }
        }
    }
}

fn append_audio_source(
    sink: &Sink,
    sound_id: &str,
    custom_path: Option<&Path>,
    loop_playback: bool,
) -> bool {
    if let Some(path) = custom_path {
        if path.is_file() {
            if let Ok(file) = File::open(path) {
                if let Ok(decoder) = Decoder::new(BufReader::new(file)) {
                    if loop_playback {
                        sink.append(decoder.repeat_infinite());
                    } else {
                        sink.append(decoder);
                    }
                    return true;
                }
            }
            log::warn!(
                "Failed decoding custom sound {:?}; falling back to built-in gentle chime",
                path
            );
        } else {
            log::warn!(
                "Custom sound missing at {:?}; falling back to built-in gentle chime",
                path
            );
        }
    }

    let wav_bytes = synthesize_builtin_wav(sound_id);
    match Decoder::new(Cursor::new(wav_bytes)) {
        Ok(decoder) => {
            if loop_playback {
                sink.append(decoder.repeat_infinite());
            } else {
                sink.append(decoder);
            }
            true
        }
        Err(err) => {
            log::error!("Failed decoding built-in WAV: {}", err);
            false
        }
    }
}

pub fn validate_and_import_audio(source_path: &Path, sounds_dir: &Path) -> AppResult<CustomSound> {
    if !source_path.is_file() {
        return Err(AppError::Audio("Selected audio file does not exist".into()));
    }

    let metadata = fs::metadata(source_path)?;
    if metadata.len() == 0 {
        return Err(AppError::Audio("Selected audio file is empty".into()));
    }
    if metadata.len() > MAX_CUSTOM_SOUND_BYTES {
        return Err(AppError::Audio(
            "Audio file exceeds the 25 MB maximum size limit".into(),
        ));
    }

    let ext = source_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| AppError::Audio("Audio file must have a valid extension".into()))?;

    if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(AppError::Audio(format!(
            "Unsupported audio format '.{}'. Supported: wav, mp3, ogg, flac",
            ext
        )));
    }

    // Verify file is genuinely decodable before copying
    {
        let file = File::open(source_path)?;
        Decoder::new(BufReader::new(file))
            .map_err(|e| AppError::Audio(format!("Unable to decode audio file: {}", e)))?;
    }

    fs::create_dir_all(sounds_dir)?;
    let uuid = Uuid::new_v4().to_string();
    let stored_file_name = format!("{}.{}", uuid, ext);
    let dest_path = sounds_dir.join(&stored_file_name);
    fs::copy(source_path, &dest_path)?;

    let display_name = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Custom Sound")
        .to_string();

    Ok(CustomSound {
        id: format!("custom:{}", uuid),
        name: display_name,
        file_name: stored_file_name,
        file_path: dest_path.to_string_lossy().to_string(),
        missing: false,
    })
}

/// Synthesizes a clean, pleasant, locally packaged 16-bit PCM WAV buffer for built-in sounds.
pub fn synthesize_builtin_wav(sound_id: &str) -> Vec<u8> {
    let samples = match sound_id {
        "classic" => render_notes(&[(880.0, 0.0, 0.28, 0.45), (880.0, 0.36, 0.28, 0.45)], 1.15),
        "digital" => render_notes(
            &[
                (1046.5, 0.0, 0.14, 0.35),
                (1318.5, 0.20, 0.14, 0.35),
                (1046.5, 0.45, 0.14, 0.35),
            ],
            1.05,
        ),
        "softBell" => render_notes(&[(587.33, 0.0, 1.35, 0.48), (880.0, 0.02, 1.10, 0.20)], 1.6),
        // "gentle" and fallback
        _ => render_notes(
            &[
                (523.25, 0.0, 0.85, 0.35),
                (659.25, 0.28, 0.95, 0.32),
                (783.99, 0.56, 1.15, 0.28),
            ],
            2.0,
        ),
    };

    encode_pcm_wav(&samples, SAMPLE_RATE)
}

fn render_notes(notes: &[(f32, f32, f32, f32)], total_secs: f32) -> Vec<i16> {
    let total_samples = (total_secs * SAMPLE_RATE as f32) as usize;
    let mut mix = vec![0.0_f32; total_samples];

    for &(freq, start_s, dur_s, amp) in notes {
        let start_idx = (start_s * SAMPLE_RATE as f32) as usize;
        let len_samples = (dur_s * SAMPLE_RATE as f32) as usize;
        for i in 0..len_samples {
            let idx = start_idx + i;
            if idx >= total_samples {
                break;
            }
            let t = i as f32 / SAMPLE_RATE as f32;
            let attack = (t / 0.015).min(1.0);
            let decay = (-3.8 * (t / dur_s)).exp();
            let fundamental = (2.0 * PI * freq * t).sin();
            let overtone = 0.25 * (2.0 * PI * (freq * 2.0) * t).sin();
            mix[idx] += amp * attack * decay * (fundamental + overtone);
        }
    }

    mix.into_iter()
        .map(|s| (s.clamp(-0.95, 0.95) * i16::MAX as f32) as i16)
        .collect()
}

fn encode_pcm_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1_u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes()); // block align
    out.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn builtin_wav_assets_decode_cleanly() {
        for sound_id in ["gentle", "classic", "digital", "softBell"] {
            let wav = synthesize_builtin_wav(sound_id);
            assert!(wav.starts_with(b"RIFF"));
            let decoder = Decoder::new(Cursor::new(wav));
            assert!(
                decoder.is_ok(),
                "Failed decoding built-in sound {}",
                sound_id
            );
        }
    }

    #[test]
    fn custom_audio_import_validates_and_copies_file() {
        let src_dir = tempdir().expect("src");
        let dst_dir = tempdir().expect("dst");

        let valid_wav = src_dir.path().join("my-chime.wav");
        fs::write(&valid_wav, synthesize_builtin_wav("gentle")).expect("write wav");

        let imported = validate_and_import_audio(&valid_wav, dst_dir.path()).expect("import");
        assert!(imported.id.starts_with("custom:"));
        assert_eq!(imported.name, "my-chime");
        assert!(Path::new(&imported.file_path).is_file());

        // Reject unsupported extension
        let bad_ext = src_dir.path().join("notes.txt");
        fs::write(&bad_ext, b"hello").expect("write txt");
        assert!(validate_and_import_audio(&bad_ext, dst_dir.path()).is_err());

        // Reject corrupt wav disguised with .wav extension
        let corrupt_wav = src_dir.path().join("broken.wav");
        fs::write(&corrupt_wav, b"not a real wav file").expect("write corrupt");
        assert!(validate_and_import_audio(&corrupt_wav, dst_dir.path()).is_err());
    }

    #[test]
    fn audio_engine_lifecycle_handles_preview_stop_and_missing_custom_file() {
        let engine = AudioEngine::new();
        engine.preview_sound("silent", None, 80);
        engine.preview_sound("gentle", None, 50);
        engine.play_alarm(
            "custom:missing",
            Some(PathBuf::from("/nonexistent/sound.wav")),
            75,
            2,
        );
        engine.stop();
        engine.shutdown();
    }
}
