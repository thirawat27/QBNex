//! `qb-audio` — the QBNex audio runtime.
//!
//! - [`synth`] / [`mml`]: SOUND, BEEP, PLAY, `_VOICE`, `_ADSR`, `_WAVE`,
//!   device independent and rendered offline in tests.
//! - [`queue`]: the raw sample-frame queue behind `_SNDRAW` and the synth voices.
//! - [`engine`]: sound handles and the mixer; one mutex guards all state that
//!   the audio callback reads.
//! - [`file`]: where the files of sounds come from (a browser has no file system).
//! - [`decode`]: file decoding (symphonia, xmrsplayer).
//! - [`stream`]: sounds decoded while they play ("STREAM", `_SNDPLAYFILE`).
//! - [`device`]: cpal output on its own thread.
//! - [`ffi`]: the `qb_snd_*` entry points the runner calls.

#![cfg_attr(not(test), deny(clippy::unwrap_used))]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod mml;
pub mod synth;
pub mod decode;
pub mod device;
pub mod engine;
pub mod ffi;
pub mod file;
pub mod queue;
pub mod stream;
