//! Fabr's own audio: WAV decoding, software mixer, cpal output.

pub mod mixer;
pub mod output;
pub mod wav;

pub use mixer::Mixer;
pub use output::{AudioOutput, start as start_output};
pub use wav::{AudioClip, decode_wav, load_wav};
