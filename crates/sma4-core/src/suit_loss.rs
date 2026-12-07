//! The suit Mario loses to a hit (0x0804A5F4 -> 0x0804A420): a white outline of the Frog,
//! Tanooki or Hammer Suit floats up from where he stood and drifts right off the screen.
//!
//! 0x0804A420 takes the first free projectile slot from 14 down to 0 (0x03007848 + 0xA3C,
//! 0x18 bytes each): type 9 (+0x0E), the player's x / y (+0 / +4), speed 0x10 across
//! (+0x0A) and -0x30 up (+0x08), the kind in +0x14 (0x08169DB8[form]: frog 1, Tanooki 2,
//! Hammer 3; 0 for the Kuribo's shoe, not ported). The handler 0x0808DD7C moves it with
//! 0x0808D0E4 (x += vx * 16, y += vy * 16, then vy += 2 up to 0x6E) and draws two 8x16
//! OBJs mirrored side by side (tile 0x08170B06[kind * 2], palette 0x08170B16[kind] = 1,
//! priority 1). The slot loop 0x0808FB08 frees it once it is off the screen (before the
//! handler). Checked in mGBA (Tanooki hit in World 1-1): position, speed and OAM every
//! frame for 40 frames.

use crate::player::Form;

/// 0x0804A420's speeds, 1/16 px a frame.
const START_VX: i32 = 0x10;
const START_VY: i32 = -0x30;
/// 0x0808D0E4: gravity and the fall's limit.
const GRAVITY: i32 = 2;
const MAX_FALL: i32 = 0x6E;
/// Projectile slots 0..=14 (0x0804A420 searches 14 down to 0).
pub const SLOTS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuitLoss {
    /// Top-left of the 16x16 outline, 1/256 px (+0 / +4).
    pub x: i32,
    pub y: i32,
    vx: i32,
    vy: i32,
    /// +0x14: 1 frog, 2 Tanooki, 3 Hammer.
    pub kind: u8,
}

impl SuitLoss {
    /// The suit `form` comes off at the player's position (1/256 px); None for other forms.
    pub fn new(form: Form, x: i32, y: i32) -> Option<Self> {
        // 0x08169DB8[form].
        let kind = match form {
            Form::Frog => 1,
            Form::Tanooki => 2,
            Form::Hammer => 3,
            _ => return None,
        };
        Some(Self { x, y, vx: START_VX, vy: START_VY, kind })
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    /// Cell of `sma4_assets::suit_loss_path`.
    pub fn cell(&self) -> usize {
        self.kind as usize - 1
    }

    /// One frame (0x0808FB08 then 0x0808DD7C). Returns false once it is gone: off the
    /// screen across ((x - camera x + 8) beyond 0..0x100) or below / far above
    /// ((y + 0x14 - camera y) beyond 0..0x100).
    pub fn step(&mut self, camera: (i32, i32)) -> bool {
        let (x, y) = self.px();
        if !(-8..0xF8).contains(&(x - camera.0)) || !(0..0x100).contains(&(y + 0x14 - camera.1)) {
            return false;
        }
        self.x += self.vx * 16;
        self.y += self.vy * 16;
        if self.vy < MAX_FALL {
            self.vy += GRAVITY;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mGBA, a Tanooki hit in World 1-1 (camera y 0x110): the slot's x / y on the frames
    /// after the hit frame (spawned at x 0x8900, y 0x18000 and moved on that frame too).
    #[test]
    fn the_lost_suit_rises_and_falls_like_the_rom() {
        let mut s = SuitLoss::new(Form::Tanooki, 0x8900, 0x18000).unwrap();
        assert_eq!(s.kind, 2);
        let cam = |x: i32| (x, 0x110);
        let want_y = [0x17A20, 0x17760, 0x174C0, 0x17240, 0x16FE0];
        assert!(s.step(cam(0x18)));
        for (i, &y) in want_y.iter().enumerate() {
            assert!(s.step(cam(0x1A)));
            assert_eq!((s.x, s.y), (0x8B00 + i as i32 * 0x100, y), "frame {i}");
        }
        // mGBA row 22: back down to vy 0 at y 0x15A80, 0x16 frames after row 0.
        for _ in 0..18 {
            s.step(cam(0x2E));
        }
        assert_eq!((s.x, s.y, s.vy), (0xA100, 0x15A80, 0));
    }

    #[test]
    fn only_suits_come_off() {
        assert!(SuitLoss::new(Form::Big, 0, 0).is_none());
        assert!(SuitLoss::new(Form::Raccoon, 0, 0).is_none());
        assert_eq!(SuitLoss::new(Form::Frog, 0, 0).unwrap().cell(), 0);
        assert_eq!(SuitLoss::new(Form::Hammer, 0, 0).unwrap().cell(), 2);
    }

    #[test]
    fn it_is_gone_off_the_screen() {
        let mut s = SuitLoss::new(Form::Frog, 0x100 * 0x100, 0x80 * 0x100).unwrap();
        assert!(!s.step((0, 0)));
    }
}
