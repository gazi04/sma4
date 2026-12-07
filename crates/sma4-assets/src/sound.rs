//! Sound effects rendered by the ROM's own sound driver (`sma4-extract/src/sound.rs`).
//!
//! The driver mixes 8-bit PCM for Direct Sound A (left) and B (right) at timer 0 reload
//! 0xF9C4 (1596 cycles a sample, 10512 Hz, 176 samples a frame) and drives the four PSG
//! channels; the extractor adds the PSG (synthesized from its registers) to the PCM. A file
//! holds the magic, the driver slot the sound plays in (0x08308564[id] bits 16-23: a new
//! sound in a slot stops the one playing there) and the interleaved left / right samples
//! (i16, the DAC's 10-bit units: a PCM sample of 127 at full volume is 508).

use std::io;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"SMA4SE02";
/// One full-scale unit of `SoundAsset::samples` (the 10-bit DAC's half range).
pub const SOUND_FULL: f32 = 512.0;
/// 16777216 / 1596.
pub const SOUND_RATE: u32 = 10512;

/// The effects (ids the game starts with 0x080E7D54, 0x0B-0x90; 0x80-0x86 are 0x7F plus a
/// chain). Ids below are music, but for the jingles the port plays: 9, a coin quota's
/// reward appearing on the map (0x08032CF4).
pub const SOUND_FIRST: u8 = 0x0B;
pub const SOUND_LAST: u8 = 0x90;
pub const JINGLES: [u8; 1] = [9];
pub fn sound_ids() -> impl Iterator<Item = u8> {
    JINGLES.into_iter().chain(SOUND_FIRST..=SOUND_LAST)
}

pub fn sound_path(dir: &Path, id: u8) -> PathBuf {
    dir.join("sounds").join(format!("se_{id:02x}.bin"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundAsset {
    pub slot: u8,
    /// Left, right, left, right ...
    pub samples: Vec<i16>,
}

impl SoundAsset {
    pub fn write(&self, dir: &Path, id: u8) -> io::Result<()> {
        let path = sound_path(dir, id);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let mut out = MAGIC.to_vec();
        out.push(self.slot);
        out.extend(self.samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(path, out)
    }

    pub fn read(dir: &Path, id: u8) -> io::Result<Self> {
        let d = std::fs::read(sound_path(dir, id))?;
        if d.len() < 9 || &d[..8] != MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("sound {id:#x}: bad file (re-run sma4-extract)")));
        }
        Ok(Self { slot: d[8], samples: d[9..].as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_round_trip() {
        let dir = std::env::temp_dir().join("sma4_sound_test");
        let s = SoundAsset { slot: 8, samples: vec![0, -1, 508, -900] };
        s.write(&dir, 0x8A).unwrap();
        assert_eq!(SoundAsset::read(&dir, 0x8A).unwrap(), s);
    }
}
