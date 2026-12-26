//! The mini-fortress's crushing ceiling (autoscroll kind 3: enemy-list type 0x1A7 with row
//! 0x3s, start 0x0804B0A4, each frame 0x08092BF0 -> 0x0809290C). See docs/re-notes.md,
//! "Crushing ceiling".
//!
//! * The screen is split: lines from 0x7F down show the room's floor where it is, the lines
//!   above scroll with +0xBB4, which swings between 0x0817121E[dir | script << 1] (script 0:
//!   0x9C going up, 0x10F going down; script 1: 0xEF / 0x10F), starting at the camera's y.
//!   So World 1's spiked ceiling comes down to 0x74 px lower and goes back up; World 2's
//!   spiked blocks (0x18F) only 0x21 px.
//! * Speed +0xBBA steps by 0x0817121A[dir] (-1 / +1) every 8 frames up to 0x0817121C[dir]
//!   (-8 / +8, half a pixel a frame). At the end it stops, turns, waits 0x20 frames (+0xBBE,
//!   shaking a pixel every other two frames) and, having come down, thuds (sound 0x6B, a
//!   rumble).
//! * Probes of the player and objects below screen line 0x7F read the fixed floor
//!   (0x08099FB8, 0x08045FE4 with 0x03003D07); everything else sees the moving part.
//! * 0x08092030 each frame: the tile at the player's frame + (8, 0x12 small / 6 big) in the
//!   moving part being the class's hurt tile (0x08172E36[class] = 0x66) or 0x08172E1A[class]
//!   (0xE3 in class 1, 0x7E in the desert's class 8) or one less (the spikes) hurts the
//!   player (0x0804A5F4): `Level::hurt_tile`, `Level::is_spike`.
//! * Doors only work while it is within 3 px of its top (0x0809588C).
//!
//! Here the room keeps its starting camera and the part above the split is drawn and
//! collides `shift()` px lower (`Level::shift`).

/// End positions by script and direction (0x0817121E[dir | script << 1], u16): script 0
/// (World 1's room 0x1CC) 0x9C / 0x10F, script 1 (World 2's 0x18F) 0xEF / 0x10F. Later
/// entries of the table are not end pairs; other scripts fall back to script 0.
const ENDS: [[i32; 2]; 2] = [[0x9C, 0x10F], [0xEF, 0x10F]];
const ACCEL: [i32; 2] = [-1, 1];
const MAX_SPEED: [i32; 2] = [-8, 8];
const PAUSE: u8 = 0x20;
/// Screen line where the fixed floor starts (0x9F - 0x20).
pub const SPLIT: i32 = 0x80;
/// 0x08099FB8 (the player's probes) puts the fixed floor from 0xAF instead of 0x9F when
/// the level pointer 0x03003B0C is 0x0815EBDF, World 2's room 0x18F: 0x10 px lower there.
/// (Objects' probes, 0x08045FE4, keep 0x9F.)
const PLAYER_SPLIT_LEVEL: u16 = 0x18F;
const PLAYER_SPLIT_LOWER: i32 = 0xAF - 0x9F;
/// Head probe below the frame's top: small (or crouching) 0x12, big 6.
pub const HEAD_SMALL: i32 = 0x12;
pub const HEAD_BIG: i32 = 6;
/// Doors work within this many px of the top position.
const DOOR_SLACK: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crusher {
    /// +0xBB4, 1/256 px.
    y: i32,
    /// +0xBBA, 1/16 px per frame.
    speed: i32,
    /// +0xBC1: 0 going up (the ceiling comes down), 1 going down.
    dir: usize,
    /// +0xBBE.
    pause: u8,
    /// The room's camera y, where the floor stays.
    base: i32,
    /// +0xBC0: the script (the list entry's row & 0xF), which picks the ends.
    script: usize,
    /// How much lower the player's probes see the fixed floor (`PLAYER_SPLIT_LOWER`).
    probe_lower: i32,
    /// +0xBB4 before the last step: the camera (0x03003CE0) follows it a frame late, and
    /// the player's y is kept against the camera.
    last_y: i32,
}

impl Crusher {
    /// Start (0x0804B0A4, kind 3): at the camera's y, at rest, heading up, with the entry's
    /// script (+0xBC0 = row & 0xF).
    pub fn start(camera_y: i32, script: u8, level: u16) -> Self {
        let script = if (script as usize) < ENDS.len() { script as usize } else { 0 };
        let probe_lower = if level == PLAYER_SPLIT_LEVEL { PLAYER_SPLIT_LOWER } else { 0 };
        Self { y: camera_y << 8, speed: 0, dir: 0, pause: 0, base: camera_y, script, probe_lower, last_y: camera_y << 8 }
    }

    /// A second entry restarts it from where it is: CpuSet 0x080EAA88 (fill, 0x10
    /// halfwords) clears +0xBB0..+0xBCF, direction +0xBC1 included; +0xBB4 = camera y,
    /// +0xBC0 = its script.
    pub fn restart(&mut self, script: u8) {
        let y = self.y >> 8 << 8;
        *self = Self { y, last_y: y, probe_lower: self.probe_lower, ..Self::start(self.base, script, 0) };
    }

    fn ends(&self) -> [i32; 2] {
        ENDS[self.script]
    }

    /// The room's camera y (the floor's), kept while the crusher runs.
    pub fn base(&self) -> i32 {
        self.base
    }

    /// How far down the ceiling has come, px.
    pub fn shift(&self) -> i32 {
        self.base - (self.y >> 8)
    }

    /// How far down the ceiling has come as the camera shows it (0x03003CE0, which takes
    /// +0xBB4 a frame late: mGBA, 0x18F, camera 250 with +0xBB4 0xFB50, 251 the frame
    /// after). The player's probes, the spike test and the picture go by it.
    pub fn camera_shift(&self) -> i32 {
        self.base - (self.last_y >> 8)
    }

    /// Fixed-frame screen line from which the floor is fixed (`Level::shift`'s split).
    pub fn split_y(&self) -> i32 {
        self.base + SPLIT
    }

    /// The split as the player's probes see it.
    pub fn probe_split_y(&self) -> i32 {
        self.split_y() + self.probe_lower
    }

    /// The ceiling's speed down (+0xBBA negated), 0 while it goes up.
    pub fn fall(&self) -> i32 {
        (-self.speed).max(0)
    }

    pub fn door_open(&self) -> bool {
        ((self.y >> 8) - self.ends()[1]).abs() <= DOOR_SLACK
    }

    /// One frame (0x08092BF0 -> 0x0809290C). Returns true when it thuds at the bottom.
    pub fn step(&mut self, frame: u32) -> bool {
        self.last_y = self.y;
        // 0x08092BF0 counts the pause down first; while it runs the ceiling shakes
        // (0x080928E8: y ^= (pause & 1) << 8, a pixel).
        if self.pause != 0 {
            self.pause -= 1;
            if self.pause != 0 {
                if self.pause & 1 != 0 {
                    self.y ^= 0x100;
                }
                return false;
            }
        }
        self.y += self.speed * 16;
        if frame & 7 == 0 && self.speed != MAX_SPEED[self.dir] {
            self.speed += ACCEL[self.dir];
        }
        if self.y >> 8 != self.ends()[self.dir] {
            return false;
        }
        self.speed = 0;
        self.dir ^= 1;
        self.pause = PAUSE;
        self.dir != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_down_0x74_px_waits_and_goes_back_up() {
        let mut c = Crusher::start(0x110, 0, 0x1CC);
        let (mut max, mut thuds) = (0, 0);
        for f in 0..2000 {
            if c.step(f) {
                thuds += 1;
            }
            max = max.max(c.shift());
        }
        assert_eq!(max, 0x110 - 0x9C);
        assert!(thuds >= 2);
    }

    /// World 2's room 0x18F (entry 0x1A7 row 0x31: script 1), recorded in mGBA after the
    /// door from 0x18E: +0xBB4 every 8 frames from the start (camera 0x110), stepped with
    /// the frame counter 0x03003AE8 of each frame (2 on the first). All 933 recorded
    /// frames matched; the pause shakes 0x10F00 to 0x10E00.
    #[test]
    fn script_1_swings_between_0xef_and_0x10f_as_in_the_rom() {
        const ROM: [i32; 33] = [
            0x11000, 0x10FF0, 0x10F60, 0x10E50, 0x10CC0, 0x10AB0, 0x10820, 0x10510, 0x10180, 0xFD80, 0xF980,
            0xF580, 0xF180, 0xEF80, 0xEF80, 0xEF80, 0xEF80, 0xEF90, 0xF020, 0xF130, 0xF2C0, 0xF4D0, 0xF760,
            0xFA70, 0xFE00, 0x10200, 0x10600, 0x10A00, 0x10E00, 0x10E00, 0x10E00, 0x10E00, 0x10E00,
        ];
        let mut c = Crusher::start(0x110, 1, 0x18F);
        let mut thuds = vec![];
        for f in 0..ROM.len() as u32 * 8 {
            if f % 8 == 0 {
                assert_eq!(c.y, ROM[(f / 8) as usize], "frame {f}");
            }
            if c.step(f + 2) {
                thuds.push(f);
            }
        }
        // The thud (0x0809290C: sound 0x6B when +0xBC1 turns 1) on reaching 0xEF, the blocks
        // at their lowest; mGBA: +0xBBE = 0x20 in the state after the 100th frame.
        assert_eq!(thuds, [99]);
        assert_eq!(c.shift(), 0x110 - 0x10E);
        // Doors open within 3 px of 0x10F: at the start (0x110), not at 0xEF.
        assert!(Crusher::start(0x110, 1, 0x18F).door_open());
        let mut low = Crusher::start(0x110, 1, 0x18F);
        (0..100).for_each(|f| _ = low.step(f + 2));
        assert_eq!((low.y >> 8, low.door_open()), (0xEF, false));
    }
}
