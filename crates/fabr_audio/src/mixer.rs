//! Software audio mixer: voices, resampling, looping, per-owner stop.

use std::sync::Arc;

use crate::wav::AudioClip;

struct Voice {
    owner: Option<u64>,
    clip: Arc<AudioClip>,
    pos: f64,
    volume: f32,
    looping: bool,
    active: bool,
}

pub struct Mixer {
    pub sample_rate: u32,
    pub master_volume: f32,
    voices: Vec<Voice>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new(44100)
    }
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            master_volume: 1.0,
            voices: Vec::new(),
        }
    }

    pub fn play(
        &mut self,
        owner: Option<u64>,
        clip: Arc<AudioClip>,
        volume: f32,
        looping: bool,
    ) -> usize {
        let voice = Voice {
            owner,
            clip,
            pos: 0.0,
            volume: volume.clamp(0.0, 4.0),
            looping,
            active: true,
        };
        if let Some((index, slot)) = self.voices.iter_mut().enumerate().find(|(_, v)| !v.active) {
            *slot = voice;
            return index;
        }
        self.voices.push(voice);
        self.voices.len() - 1
    }

    pub fn stop_owner(&mut self, owner: u64) {
        for voice in &mut self.voices {
            if voice.owner == Some(owner) {
                voice.active = false;
            }
        }
    }

    pub fn stop_all(&mut self) {
        for voice in &mut self.voices {
            voice.active = false;
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Renders into `out` (zeroed first) as interleaved frames of `channels` samples.
    pub fn mix_into(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.0);
        if channels == 0 {
            return;
        }
        let frames = out.len() / channels;
        let master = self.master_volume;
        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let clip = &voice.clip;
            if clip.channels == 0 || clip.sample_rate == 0 {
                voice.active = false;
                continue;
            }
            let clip_frames = clip.frames();
            if clip_frames == 0 {
                voice.active = false;
                continue;
            }
            let step = f64::from(clip.sample_rate) / f64::from(self.sample_rate);
            let gain = voice.volume * master;
            for frame in 0..frames {
                if !voice.active {
                    break;
                }
                let idx = voice.pos.floor() as usize;
                if idx >= clip_frames {
                    if voice.looping {
                        voice.pos %= f64::from(clip_frames as u32);
                    } else {
                        voice.active = false;
                        break;
                    }
                }
                let idx = voice.pos.floor() as usize;
                let next = if idx + 1 < clip_frames {
                    idx + 1
                } else if voice.looping {
                    0
                } else {
                    idx
                };
                let frac = (voice.pos - idx as f64) as f32;
                let (l, r) = if clip.channels == 1 {
                    let a = clip.samples[idx];
                    let b = clip.samples[next];
                    let s = a + (b - a) * frac;
                    (s, s)
                } else {
                    let ch = usize::from(clip.channels);
                    let a_l = clip.samples[idx * ch];
                    let a_r = clip.samples[idx * ch + 1];
                    let b_l = clip.samples[next * ch];
                    let b_r = clip.samples[next * ch + 1];
                    (a_l + (b_l - a_l) * frac, a_r + (b_r - a_r) * frac)
                };
                let base = frame * channels;
                out[base] += l * gain;
                if channels > 1 {
                    out[base + 1] += r * gain;
                }
                voice.pos += step;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(sample_rate: u32, channels: u16, samples: Vec<f32>) -> Arc<AudioClip> {
        Arc::new(AudioClip {
            sample_rate,
            channels,
            samples,
        })
    }

    #[test]
    fn mixes_voice_at_volume_into_stereo() {
        let mut mixer = Mixer::new(44100);
        let c = clip(44100, 1, vec![0.5; 8]);
        mixer.play(None, c, 0.5, false);
        assert_eq!(mixer.active_voices(), 1);
        let mut out = vec![0.0f32; 8 * 2];
        mixer.mix_into(&mut out, 2);
        for frame in 0..8 {
            assert!(
                (out[frame * 2] - 0.25).abs() < 1e-6,
                "left at {frame}: {}",
                out[frame * 2]
            );
            assert!((out[frame * 2 + 1] - 0.25).abs() < 1e-6);
        }
        // Clip is 8 frames long: the next mix has nothing left.
        mixer.mix_into(&mut out, 2);
        assert_eq!(mixer.active_voices(), 0);
        assert!(out.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn looping_voice_keeps_playing_and_stop_owner_silences_it() {
        let mut mixer = Mixer::new(44100);
        let c = clip(44100, 2, vec![1.0, 0.0, 0.5, 0.0]);
        mixer.play(Some(7), c.clone(), 1.0, true);
        mixer.play(Some(9), c, 1.0, true);
        assert_eq!(mixer.active_voices(), 2);
        let mut out = vec![0.0f32; 4 * 2];
        mixer.mix_into(&mut out, 2);
        assert!((out[0] - 2.0).abs() < 1e-5, "two voices sum: {out:?}");
        assert_eq!(mixer.active_voices(), 2);

        mixer.stop_owner(7);
        mixer.mix_into(&mut out, 2);
        assert!((out[0] - 1.0).abs() < 1e-5, "one voice left: {out:?}");
        assert_eq!(mixer.active_voices(), 1);
        mixer.stop_all();
        mixer.mix_into(&mut out, 2);
        assert!(out.iter().all(|&v| v == 0.0));
        assert_eq!(mixer.active_voices(), 0);
    }

    #[test]
    fn resamples_clip_at_different_rate() {
        let mut mixer = Mixer::new(8000);
        let c = clip(16000, 1, vec![1.0; 10]);
        mixer.play(None, c, 1.0, false);
        let mut out = vec![0.0f32; 5 * 2];
        mixer.mix_into(&mut out, 2);
        assert_eq!(
            mixer.active_voices(),
            1,
            "half the samples consumed, still active"
        );
        for frame in 0..5 {
            assert!((out[frame * 2] - 1.0).abs() < 1e-6);
        }
        let mut rest = vec![0.0f32; 10 * 2];
        mixer.mix_into(&mut rest, 2);
        assert_eq!(mixer.active_voices(), 0);
        assert!(rest.iter().all(|&v| v == 0.0));
    }
}
