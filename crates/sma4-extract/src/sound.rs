//! Sound effects, rendered by the ROM's own sound driver (`sma4_assets::sound`).
//!
//! * Init 0x080E7908 (-> 0x080E8204 with 0x083084BC): SOUNDCNT 0xFF77 / 0x9A0D (Direct
//!   Sound A left, B right, both full volume), timer 0 reload 0xF9C4, PCM double buffers
//!   0x03000118 [A0, A1, B0, B1] (0xB0 bytes each, 176 samples a frame).
//! * Start 0x080E7D54(id, position): entry 0x08308564[id] (low 16 bits the data, bits 16-23
//!   the slot; with bit 24 a pan from the position's screen x, 0x080E7C80, and a volume,
//!   0x080E7CDC: no position (0) is the middle, full volume) queues commands at 0x03000398;
//!   0x080EA274 commits them (0x0300039C) for the next frame.
//! * Each effect is rendered twice: with no position (the middle) and from screen x 0 (pan
//!   0x2A, full volume): the PCM at any pan lies on the line through the two
//!   (`SoundSample::pcm_side`). A positioned one is rendered again off the screen at
//!   volumes 0x10 .. 0x70 on either side, and its gains there measured
//!   (`SoundAsset::gains`): the driver's integer products make it quieter than linear.
//! * Frame 0x080E82DC: the commands (0x080EA794), the sequencer (0x080E9F4C), the PSG
//!   channels (0x080E9070) and the PCM mix (0x080E8E5C) into the buffers of parity
//!   0x0300012A; the VBlank (0x080E82D0 -> 0x080E8394) points DMA 1 / 2 at them for FIFO A
//!   / B and flips the parity.
//!
//! The PSG channels are synthesized from the registers after each frame (`crate::psg`) and
//! mixed with the two PCM buffers as the GBA's DAC would (SOUNDCNT_H 0x9A0D: PCM at 100%,
//! PSG at 50%).

use sma4_assets::sound::{
    GAIN_KNOTS, GAIN_ONE, GAIN_STEP, SOUND_RATE, SoundAsset, SoundSample, VOLUME_FULL, linear_gains, sound_ids,
};
use sma4_rom::Rom;

use crate::emu::Machine;
use crate::psg::{self, Psg};
use crate::level::ExtractError;

const FN_SOUND_INIT: u32 = 0x080E_7908;
const FN_SOUND_START: u32 = 0x080E_7D54;
const FN_SOUND_FRAME: u32 = 0x080E_82DC;
const FN_SOUND_COMMIT: u32 = 0x080E_A274;
/// The pan / volume of a position (pointer to its s16 screen x).
const FN_SOUND_PAN: u32 = 0x080E_7C80;
const FN_SOUND_VOLUME: u32 = 0x080E_7CDC;
const PCM_PARITY: u32 = 0x0300_012A;
const PCM_BUFFERS: u32 = 0x0300_0118;
const FRAME_SAMPLES: usize = 0xB0;
const SOUND_TABLE: u32 = 0x0830_8564;
/// Long enough for any effect (a looping one is cut there); rendering stops after the
/// last loud frame, or two seconds of silence after it.
const MAX_FRAMES: usize = 600;
const SILENT_END: usize = 120;
/// Direct Sound at 100% (SOUNDCNT_H bits 2-3): a sample counts 4 in the 10-bit DAC.
const PCM_GAIN: i32 = 4;
/// The position the game passes (0x03002D7C: screen x, +4 the player's variant).
const POSITION: u32 = 0x0300_2D7C;
/// A screen x whose pan is `sma4_assets::sound::SIDE_PAN` at full volume.
const SIDE_X: u16 = 0;

pub fn extract_sounds(rom: &Rom, out_dir: &std::path::Path) -> Result<(), ExtractError> {
    // A positioned effect takes 16 renderings: one thread per effect group.
    let ids: Vec<u8> = sound_ids().collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        let jobs: Vec<_> = ids
            .chunks(ids.len().div_ceil(threads))
            .map(|chunk| {
                scope.spawn(move || {
                    for &id in chunk {
                        render(rom, id)?.write(out_dir, id).map_err(|e| ExtractError(e.to_string()))?;
                    }
                    Ok::<_, ExtractError>(())
                })
            })
            .collect();
        jobs.into_iter().try_for_each(|j| j.join().expect("sound thread"))
    })?;
    println!("  sound effects: {}", ids.len());
    Ok(())
}

fn render(rom: &Rom, id: u8) -> Result<SoundAsset, ExtractError> {
    let middle = render_at(rom, id, None)?;
    let side = render_at(rom, id, Some(SIDE_X))?;
    let samples = middle
        .iter()
        .enumerate()
        .map(|(i, m)| SoundSample { pcm_side: side.get(i).map_or([0, 0], |s| s.pcm), ..*m })
        .collect();
    let entry = rom.u32(SOUND_TABLE + id as u32 * 4)?;
    let mut sound = SoundAsset { slot: (entry >> 16) as u8, flags: (entry >> 24) as u8, gains: linear_gains(), samples };
    if sound.positioned() {
        for zone in 0..2 {
            for k in 0..GAIN_KNOTS {
                sound.gains[zone][k] = measure_gain(rom, id, &sound, zone, k)?;
            }
        }
    }
    Ok(sound)
}

/// The screen x off the screen's left (zone 0) or right (1) at knot `k`'s volume
/// (0x080E7CDC: x + 0x80 left of 0, 0x170 - x right of 0xF0).
fn knot_x(zone: usize, k: usize) -> i16 {
    let v = GAIN_STEP as i16 * (k as i16 + 1);
    if zone == 0 { v - 0x80 } else { 0x170 - v }
}

/// The ROM's pan and volume for screen x `x` (0x080E7C80 / 0x080E7CDC).
fn pan_volume(rom: &Rom, x: i16) -> Result<(u8, u8), ExtractError> {
    let mut m = Machine::new(rom.bytes()).map_err(|e| ExtractError(e.to_string()))?;
    m.w16(POSITION, x as u16)?;
    m.call(FN_SOUND_PAN, &[POSITION])?;
    let pan = m.r0()? as u8;
    m.call(FN_SOUND_VOLUME, &[POSITION])?;
    Ok((pan, m.r0()? as u8))
}

/// The gain per output side of `id` started at knot `k` of `zone`: the driver's PCM against
/// the full-volume rendering at the same pan, least squares (the volume's linear scale for
/// a silent side).
fn measure_gain(rom: &Rom, id: u8, sound: &SoundAsset, zone: usize, k: usize) -> Result<[u16; 2], ExtractError> {
    let x = knot_x(zone, k);
    let (pan, volume) = pan_volume(rom, x)?;
    assert_eq!(volume, GAIN_STEP * (k as u8 + 1), "sound {id:#x}: volume at x {x}");
    let full = sound.mix(pan, VOLUME_FULL);
    let driver = render_at(rom, id, Some(x as u16))?;
    let mut gains = sound.gains[zone][k];
    for (side, g) in gains.iter_mut().enumerate() {
        let (mut dp, mut pp) = (0i64, 0i64);
        for (i, p) in full.iter().skip(side).step_by(2).enumerate() {
            let d = driver.get(i).map_or(0, |s| s.pcm[side]) as i64;
            dp += d * *p as i64;
            pp += *p as i64 * *p as i64;
        }
        if pp > 0 {
            *g = (dp * GAIN_ONE as i64 / pp).clamp(0, GAIN_ONE as i64) as u16;
        }
    }
    Ok(gains)
}

/// One start of `id` from screen x `x` (none: a null position), PCM and PSG apart.
pub fn render_at(rom: &Rom, id: u8, x: Option<u16>) -> Result<Vec<SoundSample>, ExtractError> {
    let mut m = Machine::new(rom.bytes()).map_err(|e| ExtractError(e.to_string()))?;
    m.call(FN_SOUND_INIT, &[])?;
    let pos = match x {
        Some(x) => {
            m.w16(POSITION, x)?;
            m.w16(POSITION + 4, 0)?;
            POSITION
        }
        None => 0,
    };
    m.call(FN_SOUND_START, &[id as u32, pos])?;
    m.call(FN_SOUND_COMMIT, &[])?;
    let mut psg = Psg::default();
    let mut samples = Vec::new();
    let mut last = 0;
    for f in 0..MAX_FRAMES {
        m.call(FN_SOUND_FRAME, &[])?;
        let p = m.read(PCM_PARITY, 1)?[0] as u32;
        let a = m.read(m.r32(PCM_BUFFERS + p * 4)?, FRAME_SAMPLES)?;
        let b = m.read(m.r32(PCM_BUFFERS + 8 + p * 4)?, FRAME_SAMPLES)?;
        let regs = m.read(psg::REGS, psg::REGS_LEN)?;
        let synth = psg.frame(&regs, FRAME_SAMPLES, SOUND_RATE);
        // Triggers seen: clear them so the next write shows.
        for o in psg::TRIGGERS {
            m.w8(psg::REGS + o as u32 + 1, regs[o + 1] & 0x7F)?;
        }
        let mut loud = false;
        for (i, (l, r)) in a.iter().zip(&b).enumerate() {
            let s = |v: i32| v.clamp(-0x8000, 0x7FFF) as i16;
            let sample = SoundSample {
                pcm: [s(*l as i8 as i32 * PCM_GAIN), s(*r as i8 as i32 * PCM_GAIN)],
                psg: [s(synth[2 * i]), s(synth[2 * i + 1])],
                pcm_side: [0, 0],
            };
            loud |= sample != SoundSample::default();
            samples.push(sample);
        }
        if loud {
            last = f + 1;
        } else if last > 0 && f - last > SILENT_END {
            break;
        }
        m.w8(PCM_PARITY, 1 - p as u8)?;
    }
    samples.truncate(last * FRAME_SAMPLES);
    Ok(samples)
}

