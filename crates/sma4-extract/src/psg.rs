//! The GBA's four PSG channels (two squares, the wave channel, noise), synthesized from the
//! sound registers the ROM's driver writes once a frame (0x080E9070). The registers are
//! read after each driver frame; a set trigger bit (bit 15 of SOUND1CNT_X, SOUND2CNT_H,
//! SOUND3CNT_X, SOUND4CNT_H) starts a channel, and the caller clears those bits again so
//! that the next write shows (the emulator keeps IO as plain memory). Wave RAM is the 16
//! bytes at 0x04000090 as last written (the driver's bank switching is not modelled).

/// The register block from SOUND1CNT_L (0x04000060) to the end of wave RAM (0x040000A0).
pub const REGS: u32 = 0x0400_0060;
pub const REGS_LEN: usize = 0x40;
/// Offsets (from `REGS`) of the registers holding the trigger bits.
pub const TRIGGERS: [usize; 4] = [0x04, 0x0C, 0x14, 0x1C];

/// Internal ticks per output sample (a box filter against aliasing).
const OVERSAMPLE: u32 = 16;

#[derive(Default, Clone, Copy)]
struct Envelope {
    vol: i32,
    step: u32,
    up: bool,
    timer: f64,
}

impl Envelope {
    fn start(&mut self, reg: u16) {
        self.vol = (reg >> 12) as i32;
        self.up = reg & 0x800 != 0;
        self.step = (reg >> 8 & 7) as u32;
        self.timer = 0.0;
    }

    /// Advances `dt` seconds: one volume step every `step` / 64 s.
    fn tick(&mut self, dt: f64) {
        if self.step == 0 {
            return;
        }
        self.timer += dt;
        let period = self.step as f64 / 64.0;
        while self.timer >= period {
            self.timer -= period;
            self.vol = (self.vol + if self.up { 1 } else { -1 }).clamp(0, 15);
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Length {
    on: bool,
    left: f64,
}

impl Length {
    /// False once the length has run out.
    fn tick(&mut self, dt: f64) -> bool {
        if !self.on {
            return true;
        }
        self.left -= dt;
        self.left > 0.0
    }
}

#[derive(Default, Clone, Copy)]
struct Square {
    on: bool,
    phase: f64,
    freq: u32,
    env: Envelope,
    len: Length,
    /// Channel 1's sweep: shift, decrease, time (n / 128 s), timer.
    sweep: (u32, bool, u32, f64),
}

#[derive(Default, Clone, Copy)]
struct Wave {
    on: bool,
    phase: f64,
    len: Length,
    table: [u8; 32],
}

#[derive(Default, Clone, Copy)]
struct Noise {
    on: bool,
    lfsr: u16,
    clock: f64,
    env: Envelope,
    len: Length,
}

#[derive(Default)]
pub struct Psg {
    sq: [Square; 2],
    wave: Wave,
    noise: Noise,
}

fn u16_at(r: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([r[o], r[o + 1]])
}

const DUTY: [f64; 4] = [0.125, 0.25, 0.5, 0.75];

impl Psg {
    /// Applies the frame's triggers from the registers `r` (`REGS`, `REGS_LEN` bytes).
    fn trigger(&mut self, r: &[u8]) {
        for (i, (cnt, x)) in [(0x02usize, 0x04usize), (0x08, 0x0C)].into_iter().enumerate() {
            let x_reg = u16_at(r, x);
            if x_reg & 0x8000 != 0 {
                let h = u16_at(r, cnt);
                let s = &mut self.sq[i];
                s.on = true;
                s.env.start(h);
                s.len = Length { on: x_reg & 0x4000 != 0, left: (64 - (h & 0x3F) as i32) as f64 / 256.0 };
                s.freq = (x_reg & 0x7FF) as u32;
                if i == 0 {
                    let l = u16_at(r, 0x00);
                    s.sweep = ((l & 7) as u32, l & 8 != 0, (l >> 4 & 7) as u32, 0.0);
                }
            }
        }
        let x = u16_at(r, 0x14);
        if x & 0x8000 != 0 {
            let h = u16_at(r, 0x12);
            self.wave.on = true;
            self.wave.phase = 0.0;
            self.wave.len = Length { on: x & 0x4000 != 0, left: (256 - (h & 0xFF) as i32) as f64 / 256.0 };
            for (k, &b) in r[0x30..0x40].iter().enumerate() {
                self.wave.table[2 * k] = b >> 4;
                self.wave.table[2 * k + 1] = b & 0xF;
            }
        }
        let h = u16_at(r, 0x1C);
        if h & 0x8000 != 0 {
            let l = u16_at(r, 0x18);
            let n = &mut self.noise;
            n.on = true;
            n.env.start(l);
            n.len = Length { on: h & 0x4000 != 0, left: (64 - (l & 0x3F) as i32) as f64 / 256.0 };
            n.lfsr = if h & 8 != 0 { 0x7F } else { 0x7FFF };
            n.clock = 0.0;
        }
    }

    /// One frame of `samples` stereo samples at `rate` Hz (left, right interleaved) from the
    /// registers after the driver's frame, in the DAC's 10-bit units (a full PCM sample of
    /// 127 at 100% is 508).
    pub fn frame(&mut self, r: &[u8], samples: usize, rate: u32) -> Vec<i32> {
        self.trigger(r);
        let cnt_l = u16_at(r, 0x20);
        let cnt_h = u16_at(r, 0x22);
        let master = r[0x24] & 0x80 != 0;
        let ratio = [0.25, 0.5, 1.0, 0.0][(cnt_h & 3) as usize];
        let (vol_r, vol_l) = ((cnt_l & 7) as f64 + 1.0, (cnt_l >> 4 & 7) as f64 + 1.0);
        // The squares follow the frequency and duty registers between triggers.
        for (i, (cnt, x)) in [(0x02usize, 0x04usize), (0x08, 0x0C)].into_iter().enumerate() {
            if i == 1 || self.sq[0].sweep.2 == 0 {
                self.sq[i].freq = (u16_at(r, x) & 0x7FF) as u32;
            }
            let _ = cnt;
        }
        let duty = [DUTY[(u16_at(r, 0x02) >> 6 & 3) as usize], DUTY[(u16_at(r, 0x08) >> 6 & 3) as usize]];
        let wave_on = r[0x10] & 0x80 != 0;
        let h3 = u16_at(r, 0x12);
        let wave_vol = if h3 & 0x8000 != 0 { 0.75 } else { [0.0, 1.0, 0.5, 0.25][(h3 >> 13 & 3) as usize] };
        let wave_freq = 2_097_152.0 / (2048 - (u16_at(r, 0x14) & 0x7FF) as i32) as f64;
        let h4 = u16_at(r, 0x1C);
        let div = match h4 & 7 {
            0 => 0.5,
            d => d as f64,
        };
        let noise_freq = 524_288.0 / div / f64::from(1u32 << ((h4 >> 4 & 0xF) + 1));
        let narrow = h4 & 8 != 0;

        let dt = 1.0 / (rate * OVERSAMPLE) as f64;
        let mut out = Vec::with_capacity(samples * 2);
        for _ in 0..samples {
            let (mut l, mut rr) = (0.0, 0.0);
            for _ in 0..OVERSAMPLE {
                let mut ch = [0.0f64; 4];
                for i in 0..2 {
                    let s = &mut self.sq[i];
                    if !s.on {
                        continue;
                    }
                    if !s.len.tick(dt) {
                        s.on = false;
                        continue;
                    }
                    s.env.tick(dt);
                    if i == 0 && s.sweep.2 != 0 {
                        s.sweep.3 += dt;
                        let period = s.sweep.2 as f64 / 128.0;
                        while s.sweep.3 >= period {
                            s.sweep.3 -= period;
                            let d = s.freq >> s.sweep.0;
                            s.freq = if s.sweep.1 { s.freq.saturating_sub(d) } else { s.freq + d };
                            if s.freq > 2047 {
                                s.on = false;
                            }
                        }
                    }
                    let f = 131_072.0 / (2048 - s.freq.min(2047)) as f64;
                    s.phase = (s.phase + f * dt).fract();
                    let v = s.env.vol as f64;
                    ch[i] = if s.phase < duty[i] { v / 2.0 } else { -v / 2.0 };
                }
                let w = &mut self.wave;
                if w.on && wave_on {
                    if w.len.tick(dt) {
                        w.phase = (w.phase + wave_freq * dt / 32.0).fract();
                        let s = w.table[(w.phase * 32.0) as usize & 31] as f64;
                        ch[2] = (s - 7.5) * wave_vol;
                    } else {
                        w.on = false;
                    }
                }
                let n = &mut self.noise;
                if n.on {
                    if n.len.tick(dt) {
                        n.env.tick(dt);
                        n.clock += noise_freq * dt;
                        while n.clock >= 1.0 {
                            n.clock -= 1.0;
                            let bit = n.lfsr & 1;
                            n.lfsr >>= 1;
                            if bit != 0 {
                                n.lfsr ^= if narrow { 0x60 } else { 0x6000 };
                            }
                        }
                        let v = n.env.vol as f64;
                        ch[3] = if n.lfsr & 1 == 0 { v / 2.0 } else { -v / 2.0 };
                    } else {
                        n.on = false;
                    }
                }
                if master {
                    for (k, &c) in ch.iter().enumerate() {
                        if cnt_l >> (12 + k) & 1 != 0 {
                            l += c * vol_l;
                        }
                        if cnt_l >> (8 + k) & 1 != 0 {
                            rr += c * vol_r;
                        }
                    }
                }
            }
            let scale = ratio / OVERSAMPLE as f64;
            out.push((l * scale).round() as i32);
            out.push((rr * scale).round() as i32);
        }
        out
    }
}
