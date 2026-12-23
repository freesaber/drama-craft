use crate::{
    ffmpeg,
    storage::{self, AppError, Result},
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const LIPSYNC_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LipSyncFrame {
    /// 1-based local frame index relative to line start
    pub frame: u32,
    /// Normalized mouth opening ratio in [0.0, 1.0]
    pub open: f64,
    /// Raw RMS energy in [0.0, 1.0]
    pub energy: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LipSyncData {
    pub schema_version: u32,
    pub fps: u32,
    pub duration_sec: f64,
    pub source_file: String,
    pub frames: Vec<LipSyncFrame>,
    /// Reserved for optional future phoneme viseme providers (e.g. Rhubarb).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visemes: Option<Vec<serde_json::Value>>,
}

/// Compute a smoothed RMS amplitude lip-sync envelope from mono PCM i16 samples.
pub fn compute_envelope(
    samples: &[i16],
    sample_rate: u32,
    fps: u32,
    source_file: &str,
) -> LipSyncData {
    let fps = fps.max(1);
    let sample_rate = sample_rate.max(1);
    let duration_sec = if samples.is_empty() {
        0.0
    } else {
        samples.len() as f64 / sample_rate as f64
    };
    let frame_count = (duration_sec * fps as f64).ceil().max(1.0) as u32;
    let samples_per_frame = (sample_rate as f64 / fps as f64).max(1.0);

    let mut raw_rms = Vec::with_capacity(frame_count as usize);
    let mut peak = 0.0_f64;

    for idx in 0..frame_count {
        let start = (idx as f64 * samples_per_frame).floor() as usize;
        let end = (((idx + 1) as f64 * samples_per_frame).ceil() as usize).min(samples.len());
        if start >= end {
            raw_rms.push(0.0);
            continue;
        }
        let mut sum_sq = 0.0_f64;
        for &sample in &samples[start..end] {
            let norm = sample as f64 / 32768.0;
            sum_sq += norm * norm;
        }
        let rms = (sum_sq / (end - start) as f64).sqrt();
        if rms > peak {
            peak = rms;
        }
        raw_rms.push(rms);
    }

    let floor = 0.015_f64;
    let denom = (peak - floor).max(0.08);
    let mut smooth = 0.0_f64;
    let mut frames = Vec::with_capacity(frame_count as usize);

    for (i, &rms) in raw_rms.iter().enumerate() {
        let normalized = ((rms - floor) / denom).clamp(0.0, 1.0);
        // Gentle attack / slightly slower release so mouth animation reads smoothly.
        let alpha = if normalized > smooth { 0.72 } else { 0.42 };
        smooth = smooth + alpha * (normalized - smooth);
        let open = if smooth < 0.03 {
            0.0
        } else {
            (smooth * 1000.0).round() / 1000.0
        };
        let energy = (rms.clamp(0.0, 1.0) * 10000.0).round() / 10000.0;
        frames.push(LipSyncFrame {
            frame: i as u32 + 1,
            open,
            energy,
        });
    }

    LipSyncData {
        schema_version: 1,
        fps,
        duration_sec: (duration_sec * 1000.0).round() / 1000.0,
        source_file: source_file.replace('\\', "/"),
        frames,
        visemes: None,
    }
}

/// Generate a lip-sync JSON sidecar next to the audio file inside an episode directory.
pub fn generate_sidecar(
    root: &Path,
    episode_dir: &Path,
    audio_rel: &str,
    fps: u32,
) -> Result<String> {
    let audio_path = episode_dir.join(audio_rel);
    if !audio_path.is_file() {
        return Err(AppError::new(
            "lipsync",
            format!("音频文件不存在：{audio_rel}"),
        ));
    }
    let samples = ffmpeg::decode_audio_pcm_s16le(&audio_path, LIPSYNC_SAMPLE_RATE)?;
    let data = compute_envelope(&samples, LIPSYNC_SAMPLE_RATE, fps, audio_rel);
    let stem = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("line");
    let rel_parent = Path::new(audio_rel)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let json_rel = if rel_parent.is_empty() {
        format!("{stem}_lipsync.json")
    } else {
        format!("{rel_parent}/{stem}_lipsync.json")
    };
    let json_path = episode_dir.join(&json_rel);
    if let Some(parent) = json_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let full = json_path
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| json_rel.clone());
    let _ = storage::safe_relative_path(root, &full, false, false)?;
    storage::atomic_write(&json_path, &serde_json::to_vec_pretty(&data)?, false)?;
    Ok(json_rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_normalized_envelope_with_silence_gate() {
        let mut samples = vec![0_i16; 16_000]; // 1s silence
        for (i, s) in samples.iter_mut().enumerate().take(8_000).skip(2_000) {
            let t = i as f64 / 16_000.0;
            *s = ((t * 440.0 * std::f64::consts::TAU).sin() * 16_000.0) as i16;
        }
        let data = compute_envelope(&samples, 16_000, 24, "配音/S0001_L01.wav");
        assert_eq!(data.fps, 24);
        assert_eq!(data.frames.len(), 24);
        assert_eq!(data.frames[0].open, 0.0);
        assert!(data.frames[6].open > 0.5);
        assert!(data.frames[23].open < 0.05);
    }
}
