use std::path::Path;
use std::process::{Command, Stdio};

pub const DEFAULT_WAVEFORM_BUCKETS: usize = 160;
const PCM_SAMPLE_RATE: &str = "8000";

/// Convert signed 16-bit little-endian mono PCM bytes into normalized peak amplitudes.
pub fn bucket_pcm_peaks(pcm_bytes: &[u8], buckets: usize) -> Vec<f32> {
    let target = buckets.max(1);
    let sample_count = pcm_bytes.len() / 2;
    if sample_count == 0 {
        return vec![0.08; target];
    }

    let mut peaks = Vec::with_capacity(target);
    let mut global_max = 0.0_f32;
    for idx in 0..target {
        let start = (idx * sample_count) / target;
        let end = (((idx + 1) * sample_count) / target)
            .max(start + 1)
            .min(sample_count);
        let mut peak = 0.0_f32;
        for s_idx in start..end {
            let lo = pcm_bytes[s_idx * 2];
            let hi = pcm_bytes[s_idx * 2 + 1];
            let sample = i16::from_le_bytes([lo, hi]);
            let amp = (sample as f32).abs() / i16::MAX as f32;
            if amp > peak {
                peak = amp;
            }
        }
        if peak > global_max {
            global_max = peak;
        }
        peaks.push(peak);
    }

    let scale = if global_max > 0.01 { global_max } else { 1.0 };
    for val in &mut peaks {
        *val = (*val / scale).clamp(0.06, 1.0);
    }
    peaks
}

/// Extract compact waveform peaks (`buckets` floats, <1 KB for 160 bars) via ffmpeg stdout.
/// Returns a flat fallback waveform if ffmpeg is unavailable or decoding fails.
pub fn compute_waveform_peaks(
    source_path: &Path,
    start_ms: u64,
    end_ms: u64,
    buckets: usize,
) -> Vec<f32> {
    let fallback = || vec![0.12; buckets.max(1)];
    if !source_path.is_file() || end_ms <= start_ms {
        return fallback();
    }
    let start_sec = start_ms as f64 / 1000.0;
    let duration_sec = (end_ms.saturating_sub(start_ms)) as f64 / 1000.0;
    let Ok(output) = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &format!("{start_sec:.3}"),
            "-i",
            &source_path.to_string_lossy(),
            "-t",
            &format!("{duration_sec:.3}"),
            "-vn",
            "-ac",
            "1",
            "-ar",
            PCM_SAMPLE_RATE,
            "-f",
            "s16le",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return fallback();
    };
    if !output.status.success() || output.stdout.is_empty() {
        return fallback();
    }
    bucket_pcm_peaks(&output.stdout, buckets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_pcm_peaks_normalizes_and_handles_empty() {
        assert_eq!(bucket_pcm_peaks(&[], 8).len(), 8);
        let samples: Vec<i16> = vec![0, 4000, 16000, 8000, 0, -16000, 4000, 0];
        let bytes: Vec<u8> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
        let peaks = bucket_pcm_peaks(&bytes, 4);
        assert_eq!(peaks.len(), 4);
        assert!((peaks[1] - 1.0).abs() < 0.01);
        assert!((peaks[2] - 1.0).abs() < 0.01);
        assert!(peaks[0] < peaks[1]);
    }
}
