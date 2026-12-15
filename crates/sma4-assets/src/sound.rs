//! Sound effects rendered by the ROM's own sound driver (`sma4-extract/src/sound.rs`).
//!
//! The driver mixes 8-bit PCM for Direct Sound A (left) and B (right) at timer 0 reload
//! 0xF9C4 (1596 cycles a sample, 10512 Hz, 176 samples a frame) and drives the four PSG
//! channels; the extractor synthesizes the PSG from its registers. A file holds the magic,
//! the driver slot the sound plays in (0x08308564[id] bits 16-23: a new sound in a slot
//! stops the one playing there), the entry's flags (bits 24-31: bit 24 = positioned), the
//! sample count, then per sample the PCM left / right and the PSG left / right as started
//! with no position (the middle, full volume), and the PCM left / right as started at pan
//! `SIDE_PAN` (`pcm_side`); i16 in the DAC's 10-bit units (a PCM sample of 127 at full
//! volume is 508); then the off-screen gains (`SoundAsset::gains`, u16 each).
//! `SoundAsset::mix` plays it at a pan and volume.

use std::io;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"SMA4SE04";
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

/// 0x08308564[id] bit 24 (as `SoundAsset::flags` bit 0): the start sets a pan and a volume
/// from the position (0x080E7C80 / 0x080E7CDC).
pub const FLAG_POSITIONED: u8 = 1;
/// The middle pan, full volume (no position).
pub const PAN_MIDDLE: u8 = 0x40;
pub const VOLUME_FULL: u8 = 0x80;

/// The pan of the second rendering (screen x 0, 0x080E7C80).
pub const SIDE_PAN: u8 = 0x2A;

/// The off-screen volumes measured (`SoundAsset::gains`): 0x10, 0x20 .. 0x70. Volume 0 is
/// silent and 0x80 (on the screen) plays as rendered.
pub const GAIN_KNOTS: usize = 7;
pub const GAIN_STEP: u8 = 0x10;
/// `SoundAsset::gains`' 1.0.
pub const GAIN_ONE: u16 = 0x4000;

/// The volume's linear scale, for a sound with no gains measured.
pub fn linear_gains() -> [[[u16; 2]; GAIN_KNOTS]; 2] {
    let k = |i: usize| (((i + 1) * GAIN_STEP as usize * GAIN_ONE as usize) / VOLUME_FULL as usize) as u16;
    [std::array::from_fn(|i| [k(i); 2]); 2]
}

/// One output sample's parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SoundSample {
    pub pcm: [i16; 2],
    pub psg: [i16; 2],
    /// The PCM at `SIDE_PAN`. A PCM channel's output is linear in the pan: the mixer
    /// 0x080E849C weighs left by 0x7F - pan and right by pan, or uses the channel's own pan
    /// (+0x1B set: +0x1C) whatever the start's; so this and `pcm` give it at any pan.
    pub pcm_side: [i16; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundAsset {
    pub slot: u8,
    /// 0x08308564[id] >> 24 (`FLAG_POSITIONED`).
    pub flags: u8,
    /// The driver's gain, in `GAIN_ONE` units, at volume `GAIN_STEP` * (knot + 1) off the
    /// screen's left (`[0]`: screen x volume - 0x80) and right (`[1]`: x 0x170 - volume),
    /// per output side: what the driver's output is, least squares, to the full-volume
    /// rendering at the same pan. Measured by the extractor: the volume (command 0x102)
    /// goes through 0x080E8B54's chain of truncating products (with the channel's own
    /// velocity and envelope) and the mixer's (g * (0x7F - pan) & 0xFFFF) >> 8, so a quiet
    /// start plays quieter than volume / 0x80 (0x40 at 0.41-0.49, 0x10 at 0.03-0.11).
    pub gains: [[[u16; 2]; GAIN_KNOTS]; 2],
    pub samples: Vec<SoundSample>,
}

impl SoundAsset {
    pub fn positioned(&self) -> bool {
        self.flags & FLAG_POSITIONED != 0
    }

    /// The gain (`GAIN_ONE` units) of output `side` at `pan` and `volume`: 1 at full
    /// volume, else `gains` of the screen side the pan is on, linear between the knots
    /// (volume 0 silent).
    pub fn gain(&self, pan: u8, volume: u8, side: usize) -> i32 {
        if volume >= VOLUME_FULL {
            return GAIN_ONE as i32;
        }
        let zone = &self.gains[(pan >= PAN_MIDDLE) as usize];
        let knot = |i: usize| match i {
            0 => 0,
            i if i > GAIN_KNOTS => GAIN_ONE as i32,
            i => zone[i - 1][side] as i32,
        };
        let (i, f) = ((volume / GAIN_STEP) as usize, (volume % GAIN_STEP) as i32);
        knot(i) + (knot(i + 1) - knot(i)) * f / GAIN_STEP as i32
    }

    /// Interleaved left / right at `pan` (0..0x7F) and `volume` (0..0x80), as the driver
    /// plays a start with those (commands 0x101 / 0x102): the PCM along the line through
    /// its two renderings, scaled by the measured `gain`. The PSG plays as rendered: no
    /// positioned effect uses it (0x080E9070 would play it on one side off the middle). A
    /// sound that is not positioned plays as rendered.
    pub fn mix(&self, pan: u8, volume: u8) -> Vec<i16> {
        let (pan, volume) = if self.positioned() { (pan.min(0x7F), volume.min(VOLUME_FULL)) } else { (PAN_MIDDLE, VOLUME_FULL) };
        let gain = [self.gain(pan, volume, 0), self.gain(pan, volume, 1)];
        let (off, span) = (PAN_MIDDLE as i32 - pan as i32, (PAN_MIDDLE - SIDE_PAN) as i32);
        let mut out = Vec::with_capacity(self.samples.len() * 2);
        for s in &self.samples {
            for side in 0..2 {
                let (c, d) = (s.pcm[side] as i32, s.pcm_side[side] as i32);
                let pcm = c + (d - c) * off / span;
                let v = (pcm + s.psg[side] as i32) * gain[side] / GAIN_ONE as i32;
                out.push(v.clamp(i16::MIN as i32, i16::MAX as i32) as i16);
            }
        }
        out
    }

    pub fn write(&self, dir: &Path, id: u8) -> io::Result<()> {
        let path = sound_path(dir, id);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let mut out = MAGIC.to_vec();
        out.extend([self.slot, self.flags]);
        out.extend((self.samples.len() as u32).to_le_bytes());
        out.extend(self.gains.iter().flatten().flatten().flat_map(|g| g.to_le_bytes()));
        for s in &self.samples {
            for v in [s.pcm[0], s.pcm[1], s.psg[0], s.psg[1], s.pcm_side[0], s.pcm_side[1]] {
                out.extend(v.to_le_bytes());
            }
        }
        std::fs::write(path, out)
    }

    pub fn read(dir: &Path, id: u8) -> io::Result<Self> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("sound {id:#x}: bad file (re-run sma4-extract)"));
        let d = std::fs::read(sound_path(dir, id))?;
        const GAINS: usize = 2 * GAIN_KNOTS * 2 * 2;
        if d.len() < 14 + GAINS || &d[..8] != MAGIC {
            return Err(bad());
        }
        let n = u32::from_le_bytes(d[10..14].try_into().unwrap()) as usize;
        let g: Vec<u16> = d[14..14 + GAINS].as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
        let gains = std::array::from_fn(|z| std::array::from_fn(|k| std::array::from_fn(|c| g[(z * GAIN_KNOTS + k) * 2 + c])));
        let body = &d[14 + GAINS..];
        if body.len() != n * 12 {
            return Err(bad());
        }
        let v: Vec<i16> = body.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect();
        let samples = v
            .as_chunks::<6>()
            .0
            .iter()
            .map(|c| SoundSample { pcm: [c[0], c[1]], psg: [c[2], c[3]], pcm_side: [c[4], c[5]] })
            .collect();
        Ok(Self { slot: d[8], flags: d[9], gains, samples })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(pcm: [i16; 2], psg: [i16; 2], pcm_side: [i16; 2]) -> SoundSample {
        SoundSample { pcm, psg, pcm_side }
    }

    #[test]
    fn sound_round_trip() {
        let dir = std::env::temp_dir().join("sma4_sound_test");
        let mut gains = linear_gains();
        gains[1][6] = [0x1234, 0x0567];
        let s = SoundAsset { slot: 8, flags: 1, gains, samples: vec![sample([0, -1], [508, -900], [7, 8]), sample([1, 2], [3, 4], [-5, 6])] };
        s.write(&dir, 0x8A).unwrap();
        assert_eq!(SoundAsset::read(&dir, 0x8A).unwrap(), s);
    }

    /// A channel following the start's pan: 63 / 64 in the middle, 85 / 42 at `SIDE_PAN`;
    /// one with its own pan: the same in both renderings.
    #[test]
    fn the_pcm_follows_the_line_through_its_two_renderings() {
        let follows = SoundAsset { slot: 3, flags: FLAG_POSITIONED, gains: linear_gains(), samples: vec![sample([63, 64], [0, 0], [85, 42])] };
        for pan in [0u8, 0x2A, 0x40, 0x56, 0x7F] {
            assert_eq!(follows.mix(pan, VOLUME_FULL), vec![0x7F - pan as i16, pan as i16], "pan {pan:#x}");
        }
        assert_eq!(follows.mix(PAN_MIDDLE, 0x40), vec![31, 32]);
        assert_eq!(follows.mix(PAN_MIDDLE, 0), vec![0, 0]);
        let own = SoundAsset { slot: 3, flags: FLAG_POSITIONED, gains: linear_gains(), samples: vec![sample([90, 30], [5, 5], [90, 30])] };
        assert_eq!(own.mix(0, VOLUME_FULL), vec![95, 35]);
        assert_eq!(own.mix(0x7F, VOLUME_FULL), vec![95, 35]);
        let fixed = SoundAsset { flags: 0, ..follows };
        assert_eq!(fixed.mix(0, 0), vec![63, 64], "not positioned: always as rendered");
    }

    /// Off the screen the measured gains of the pan's side, linear between the knots; full
    /// volume plays as rendered.
    #[test]
    fn off_the_screen_the_volume_follows_the_measured_gains() {
        let mut gains = linear_gains();
        gains[0][3] = [0x1800, 0x1000]; // volume 0x40, left of the screen
        gains[0][4] = [0x2000, 0x1800]; // 0x50
        gains[1][0] = [0x0100, 0x0200]; // 0x10, right of the screen
        let s = SoundAsset { slot: 3, flags: FLAG_POSITIONED, gains, samples: vec![sample([0x400, 0x400], [0, 0], [0x400, 0x400])] };
        assert_eq!(s.gain(0x20, 0x40, 0), 0x1800);
        assert_eq!(s.gain(0x20, 0x48, 1), 0x1400);
        assert_eq!(s.gain(0x60, 0x10, 1), 0x0200);
        assert_eq!(s.gain(0x60, 0x08, 0), 0x0080);
        assert_eq!(s.gain(0x60, 0, 0), 0);
        assert_eq!(s.gain(0x20, VOLUME_FULL, 0), GAIN_ONE as i32);
        assert_eq!(s.mix(0x20, 0x40), vec![0x180, 0x100]);
        assert_eq!(s.mix(0x60, 0x10), vec![0x10, 0x20]);
    }
}
