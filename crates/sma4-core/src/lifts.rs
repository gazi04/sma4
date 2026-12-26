//! World 1-4's falling lifts (object type 0x36, init 0x0806B9CC, main 0x0806B9DC; see
//! docs/re-notes.md, "Falling lift"):
//!
//! * Init: x speed +0x10 = 0xF8 (left at 1/2 px a frame); y is nudged up (0x0806B82C: -2,
//!   or -1 when its pixel part is not a multiple of 256), so it lies 1 px above its row.
//! * Each frame (0x0806B9DC): y += y speed (capped at 0x40 while falling, 0x08049EA0), x
//!   += x speed (0x08049DE0), then the player contact 0x0806B530. Until someone stands on
//!   it the y speed stays 0; the first frame the player stands on it, it stops moving
//!   across, and from then on its y speed grows by 1 every frame.
//! * Contact (0x0806B530, box 0x08169F44[0x0816A516[0x36] & 0x3F] = (2, 43, -2, 18)):
//!   from above (the player's 32 px frame at least 0x18 px above it, not rising) the
//!   player stands on it, its frame 0x1F px above the lift, and moves across with it;
//!   from the side, 8 px or more below its top (+0x10 for a small or crouching player), a
//!   player pushing against a lift that is not moving across stops, and one in front of a
//!   moving lift is carried at its speed; from below, a rising player is sent down
//!   (speed byte 0x10, sound 0x60).
//! * Off the screen it is removed (0x0804A1EC), so it does not come back.
//!
//! World 2-2's lift (type 0x26, init 0x0806B82C, main 0x0806B85C) is the same object
//! (draw 0x0806B310, tiles 0x0816B4A0[0x26], box, contact 0x0806B530, the same nudge up)
//! that never falls: it waits with speed 0; x += speed (0x08049DE0), then the contact; the
//! first frame the player stands on it the speed byte becomes 1, then it grows by 1 on
//! every frame with 0x03003CF6 odd up to 0x10 (1 px a frame to the right) and stays there,
//! ridden or not.
//!
//! Positions in 1/256 px, speeds in 1/16 px per frame (the ROM's speed bytes).

use sma4_assets::EnemySpawn;
use crate::level::TILE_PX;
use crate::player::{Form, HITBOX_W, Player, SUB, UNIT};

pub const LIFT: u16 = 0x36;
/// World 2-2's lift: moves right once stood on.
pub const RIGHT_LIFT: u16 = 0x26;
/// Both kinds.
pub const KINDS: [u16; 2] = [LIFT, RIGHT_LIFT];
const DRIFT: i32 = -8;
/// 0x0806B85C: the right-moving lift's top speed byte.
const RIGHT_SPEED: i32 = 0x10;
/// 0x0816B4A0[0x26] (= [0x36]): the six 8x16 tiles of the draw 0x0806B310.
const TILES: [u16; 6] = [0x9A, 0x9B, 0x9B, 0x9B, 0x9B, 0x9C];
/// 0x0816A770[0x26] & 7 (+0x21, read by 0x08046D58).
const PALETTE: u8 = 6;
const MAX_FALL: i32 = 0x40;
/// Box (dx, w, dy, h), px.
const BOX: (i32, i32, i32, i32) = (2, 43, -2, 18);
/// Standing: the frame is this far above the lift.
const STAND_OFFSET: i32 = 0x1F;
/// The frame must be more than this above the lift's top to land on it.
const LAND_ABOVE: i32 = 0x18;
/// Below this far under the top it is a side contact (+0x10 small or crouching).
const SIDE_BELOW: i32 = 8;
const SIDE_BELOW_SMALL: i32 = 0x10;
/// A head hit sends the player down at this speed byte.
const HEAD_PUSH: i32 = 0x10;
/// Both mains run 0x0806B46C -> 0x0804A1EC, the off-screen test 0x0804A0C4 with param 6
/// (0x08169DA8[6..8]: x > camera + 0x1E0, x <= camera - 0x100), not the 0x120 / 0x40 of
/// param 0 (checked in mGBA, World 2-2: the lift Mario leaves behind at the end goes on
/// drifting right below the stopped camera).
const OFFSCREEN_RIGHT: i32 = 0x1E0;
const OFFSCREEN_LEFT: i32 = 0x100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lift {
    pub kind: u16,
    pub x: i32,
    pub y: i32,
    vx: i32,
    vy: i32,
    /// Its object slot (`enemies::NO_SLOT` until the game gives it one): the off-screen
    /// test's phase.
    pub slot: u8,
}

/// What the lift did to the player this frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    /// The player stands on it.
    pub standing: bool,
    /// The player's head hit it.
    pub head: bool,
}

impl Lift {
    pub fn spawn(s: &EnemySpawn) -> Self {
        let y = s.row as i32 * TILE_PX * SUB;
        let nudge = if y & 0xFF00 == 0 { 2 } else { 1 };
        // 0x0806B9CC: speed 0xF8 for 0x36; 0x0806B82C alone leaves 0x26's at 0.
        let vx = if s.kind == RIGHT_LIFT { 0 } else { DRIFT };
        Self { kind: s.kind, x: s.col as i32 * TILE_PX * SUB, y: y - nudge, vx, vy: 0, slot: crate::enemies::NO_SLOT }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    /// Its speed byte across (+0x10).
    pub fn speed(&self) -> i32 {
        self.vx
    }

    pub fn falling(&self) -> bool {
        self.vy != 0
    }

    /// One frame: move, then the player contact (0x0806B9DC; 0x0806B85C for 0x26 with the
    /// frame counter `frame`, 0x03003CF6). False once it has fallen out of the level
    /// (the off-screen test is `leaves`).
    pub fn step(&mut self, player: &mut Player, level_h: i32, frame: u32) -> (bool, Contact) {
        if self.kind == RIGHT_LIFT {
            let old = self.x >> 8;
            self.x += self.vx * 16;
            let contact = self.contact(player, (self.x >> 8) - old);
            if (self.vx == 0 && contact.standing) || (self.vx != 0 && self.vx != RIGHT_SPEED && frame & 1 != 0) {
                self.vx += 1;
            }
            return (true, contact);
        }
        self.vy = self.vy.min(MAX_FALL);
        self.y += self.vy * 16;
        let old = self.x >> 8;
        self.x += self.vx * 16;
        let dx = (self.x >> 8) - old;
        let contact = self.contact(player, dx);
        if self.vy != 0 || contact.standing {
            if self.vy == 0 {
                self.vx = 0;
            }
            self.vy += 1;
        }
        (self.px().1 < level_h + TILE_PX, contact)
    }

    /// 0x0804A0C4 on frames where its slot + 0x03003AE8 (`counter`) is even: & 3 = 0 tests
    /// the right side, 2 the left.
    pub fn leaves(&self, camera_x: i32, counter: u32) -> bool {
        let x = self.px().0;
        match (self.slot as u32).wrapping_add(counter) & 3 {
            0 => x > camera_x + OFFSCREEN_RIGHT,
            2 => x <= camera_x - OFFSCREEN_LEFT,
            _ => false,
        }
    }

    /// The OBJ entries of the draw 0x0806B310 at the camera `camera` (World 2-2's lift is
    /// drawn from the level's OBJ VRAM): six 8x16 OBJs at (x + 8k, y + 1) (0x08046D58's
    /// screen y + 1), priority 1, palette 6, while x + 0x30 is on the 0x150 px band.
    pub fn sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        let (x, y) = self.px();
        let (sx, sy) = (x - camera.0, y - camera.1);
        if !(-0x30..0x120).contains(&sx) {
            return Vec::new();
        }
        let tall = |k: usize| crate::obj::ObjSprite {
            x: sx + 8 * k as i32,
            y: sy + 1,
            tile: TILES[k],
            shape: 2,
            pal: PALETTE,
            prio: 1,
            ..crate::obj::ObjSprite::default()
        };
        (0..TILES.len()).map(tall).collect()
    }

    /// 0x0806B530 for types 0x36 and 0x26.
    fn contact(&self, p: &mut Player, dx: i32) -> Contact {
        let (lx, ly) = self.px();
        let (bdx, bw, _, _) = BOX;
        let (px, _) = p.px();
        // 0x08048718 with the player's box 0x08169624 (mGBA, 2-2: small Mario falling onto
        // the lift 0x26, 14 px from his box top (frame + 17) to its box's (lift - 2) does
        // not touch yet, 9 does).
        if !crate::enemies::rom_touch(p, (lx, ly), BOX) {
            return Contact::default();
        }
        let fy = p.frame().1;
        if fy + LAND_ABOVE < ly {
            if p.vy < 0 {
                return Contact::default();
            }
            // 0x0806B4B4: on top, carried across (0x080A3C6C lands the player).
            // The frame's y is the lift's less 0x1F px, its fraction kept (mGBA, 2-2: the
            // lift at 0x13FFF, the frame at 0x120FF).
            p.y = self.y - STAND_OFFSET * SUB + (32 - p.height()) * SUB;
            p.vy = 0;
            p.on_ground = true;
            p.x += dx * SUB;
            p.lift_carry = dx * SUB;
            return Contact { standing: true, head: false };
        }
        let below = if p.form == Form::Small || p.crouch { SIDE_BELOW_SMALL } else { 0 };
        if fy + below < ly + SIDE_BELOW {
            // Side: against a lift that does not move across, the push stops; in front of
            // a moving one the player goes at its speed.
            let right_of = px + HITBOX_W / 2 > lx + bdx + bw / 2;
            if self.vx == 0 {
                if (p.vx > 0 && !right_of) || (p.vx < 0 && right_of) {
                    p.vx = 0;
                }
            } else if right_of == (self.vx > 0) {
                p.vx = self.vx * UNIT;
            }
            return Contact::default();
        }
        if p.vy < 0 {
            p.vy = HEAD_PUSH * UNIT;
            return Contact { standing: false, head: true };
        }
        Contact::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lift() -> Lift {
        Lift::spawn(&EnemySpawn { kind: LIFT, col: 4, row: 6, ..Default::default() })
    }

    #[test]
    fn it_drifts_left_until_stood_on_then_falls_ever_faster() {
        let mut l = lift();
        assert_eq!(l.px(), (64, 95), "1 px above its row");
        let mut away = Player::spawn(300, 0);
        for _ in 0..32 {
            l.step(&mut away, 1000, 0);
        }
        assert_eq!(l.px(), (48, 95), "1/2 px a frame to the left");
        // The player lands on it: it stops across and starts to fall.
        let mut p = Player::spawn(l.px().0 + 10, l.px().1 - 16);
        p.vy = 16;
        let (_, c) = l.step(&mut p, 1000, 0);
        assert!(c.standing && p.on_ground);
        assert_eq!(p.frame().1, l.px().1 - STAND_OFFSET);
        let x = l.px().0;
        let mut speeds = Vec::new();
        for _ in 0..0x50 {
            let y = l.y;
            l.step(&mut p, 1000, 0);
            speeds.push(l.y - y);
        }
        assert_eq!(l.px().0, x, "no longer drifts");
        assert_eq!(speeds[0], 16, "speed 1 the frame after");
        assert_eq!(*speeds.last().unwrap(), MAX_FALL * 16, "capped at 4 px a frame");
    }

    /// 0x0806B85C: still until stood on, then +1 on odd frames up to 0x10, kept after.
    #[test]
    fn the_right_lift_waits_then_speeds_up_to_the_right() {
        let mut l = Lift::spawn(&EnemySpawn { kind: RIGHT_LIFT, col: 4, row: 6, ..Default::default() });
        assert_eq!(l.px(), (64, 95));
        let mut away = Player::spawn(300, 0);
        for f in 0..32 {
            l.step(&mut away, 1000, f);
        }
        assert_eq!((l.px(), l.speed()), ((64, 95), 0), "waits");
        let mut p = Player::spawn(l.px().0 + 10, l.px().1 - 16);
        p.vy = 16;
        let (_, c) = l.step(&mut p, 1000, 32);
        assert!(c.standing && p.on_ground);
        assert_eq!(l.speed(), 1);
        for f in 33..33 + 2 * 15 {
            l.step(&mut away, 1000, f);
        }
        assert_eq!(l.speed(), RIGHT_SPEED, "+1 every other frame, ridden or not");
        l.step(&mut away, 1000, 63);
        assert_eq!(l.speed(), RIGHT_SPEED);
        assert!(!l.falling());
    }
}
