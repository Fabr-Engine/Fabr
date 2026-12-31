//! WAV (PCM 16-bit) decoding into interleaved f32 samples.

use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl AudioClip {
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / usize::from(self.channels)
        }
    }

    pub fn duration(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames() as f32 / self.sample_rate as f32
        }
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub fn decode_wav(bytes: &[u8]) -> Result<AudioClip, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".to_owned());
    }
    let mut at = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(bytes, at + 4).ok_or("truncated chunk size")? as usize;
        let body_start = at + 8;
        let body_end = body_start.checked_add(size).ok_or("chunk overflow")?;
        let body = bytes
            .get(body_start..body_end)
            .ok_or_else(|| "truncated chunk".to_owned())?;
        if id == b"fmt " {
            if body.len() < 16 {
                return Err("fmt chunk too short".to_owned());
            }
            let audio_format = u16_at(body, 0).ok_or("fmt")?;
            let channels = u16_at(body, 2).ok_or("fmt")?;
            let sample_rate = u32_at(body, 4).ok_or("fmt")?;
            let bits = u16_at(body, 14).ok_or("fmt")?;
            format = Some((audio_format, channels, sample_rate, bits));
        } else if id == b"data" {
            data = Some(body);
        }
        at = body_end + (size & 1);
    }
    let (audio_format, channels, sample_rate, bits) = format.ok_or("missing fmt chunk")?;
    if audio_format != 1 {
        return Err(format!("unsupported WAV format {audio_format} (PCM only)"));
    }
    if bits != 16 {
        return Err(format!("unsupported WAV bit depth {bits} (16-bit only)"));
    }
    if channels == 0 || channels > 2 {
        return Err(format!("unsupported channel count {channels}"));
    }
    let data = data.ok_or("missing data chunk")?;
    let samples: Vec<f32> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect();
    let sample_count = samples.len() - samples.len() % usize::from(channels);
    Ok(AudioClip {
        sample_rate,
        channels,
        samples: samples[..sample_count].to_vec(),
    })
}

pub fn load_wav(path: &Path) -> Result<AudioClip, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    decode_wav(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn test_wav(sample_rate: u32, channels: u16, frames: usize, amp: f32) -> Vec<u8> {
        let mut data = Vec::new();
        for i in 0..frames {
            let value = ((i as f32 / 20.0).sin() * amp * 32767.0) as i16;
            for _ in 0..channels {
                data.extend_from_slice(&value.to_le_bytes());
            }
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * u32::from(channels) * 2).to_le_bytes());
        out.extend_from_slice(&(channels * 2).to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn decodes_pcm16_mono_and_stereo() {
        let bytes = test_wav(48000, 2, 4800, 0.5);
        let clip = decode_wav(&bytes).unwrap();
        assert_eq!(clip.sample_rate, 48000);
        assert_eq!(clip.channels, 2);
        assert_eq!(clip.frames(), 4800);
        assert_eq!(clip.samples.len(), 9600);
        assert!((clip.duration() - 0.1).abs() < 1e-6);
        let peak = clip.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.01, "peak {peak}");

        let mono = decode_wav(&test_wav(22050, 1, 100, 0.25)).unwrap();
        assert_eq!(mono.channels, 1);
        assert_eq!(mono.frames(), 100);
    }

    #[test]
    fn rejects_non_wav_and_truncated_data() {
        assert!(decode_wav(b"not a wav").is_err());
        let mut bytes = test_wav(44100, 1, 10, 0.1);
        bytes.truncate(bytes.len() - 4);
        assert!(decode_wav(&bytes).is_err());
    }
}
