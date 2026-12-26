//! Enemies, reimplemented from the ROM's object routines (see docs/re-notes.md,
//! "Walking enemy" and "Koopa Troopa").
//!
//! * Goomba 0x72, green Koopa Troopa 0x6C and green Paratroopa 0x6E share main 0x08053704:
//!   speed byte 0x0816E586 = +/-8 (1/16 px per frame), turn at walls, walk off ledges;
//!   the Paratroopa hops. Red Koopa Troopa 0x6D (main 0x080538FC) turns at ledges.
//! * Paragoomba 0x73 (main 0x08053E9C): walks like a Goomba, hops three times (speed byte
//!   0xF0), then high (0xD0) and rests 0x50 frames on the ground; stomped, it becomes a
//!   Goomba 0x72 that keeps its own palette.
//! * Micro-Goomba Paragoomba 0x74 (main 0x0805425C, phases 0x0816E5BC): walks, flies up
//!   until 0x38 px above the player, hovers 0x80 frames dropping a Micro-Goomba every
//!   0x20 frames (projectile type 6, `MicroGoomba`), drops back down and walks 0x80 frames.
//! * In slope tilesets (World 1-2's hills) the floor test is 0x08045ABC's: the feet probe's
//!   height map, following the slope down by +0x33 px when the floor drops away.
//! * Init 0x080533A0: faces the player (direction table 0x0816E568, side test 0x08049F48).
//! * Contact 0x080493AC -> 0x08048F80: stomp if the player is high enough, else 0x08048E8C.
//! * Stomp 0x08048B3C: player bounces (0x0809D7C8). Goomba -> squished (state 7, 16
//!   frames); Koopa -> shell (state 3, timer 0xFF); Paratroopa -> Koopa (0x0816966C).
//! * Shell: touching it (or landing on it) kicks it (0x080436A0) to state 5, 3 px per frame
//!   away from the player; a kicked shell knocks out enemies it touches (0x08042C10).
//! * Piranha Plants 0xA0 (green) / 0xA2 (red) share main 0x08055C88: a 4-phase cycle
//!   (hidden, rising, out, sinking) on timer +0x23; they only hurt (+0x64 bit 0x1000) and
//!   vanish in a puff of smoke (state 8) when the tail or a shell hits them.
//! * The Venus Fire Trap 0xA4 (flags 0x0816E56E bit 7) uses the same main: it waits 0x60
//!   frames per phase, turns its head toward the player and, out of the pipe with its
//!   mouth shut, spits a fireball (projectile type 5, 0x08055938) at timer 0x28.

use sma4_assets::{
    EnemySpawn, KOOPA_SHELL, KOOPA_SHELL_WAKING, KOOPA_SPIN, PIRANHA_LOW, PUFF_FRAMES, TileKind, WALKER_SQUISHED,
};

use crate::level::{Level, TILE_PX};
use crate::player::{HITBOX_W, Player, SUB};

/// Goomba.
pub const WALKER: u16 = 0x72;
/// Green Koopa Troopa.
pub const KOOPA: u16 = 0x6C;
/// Red Koopa Troopa: turns around at ledges.
pub const RED_KOOPA: u16 = 0x6D;
/// The white grab block (object 0x5C): pulled out of a block cell, carried and thrown like
/// a shell (`Enemy::grab_block`).
pub const GRAB_BLOCK: u16 = 0x5C;
/// 0x0809A63C: +0x34 = 0x80, counted down like a carried shell's wake timer; at 0 it goes up
/// in smoke (0x08044720 -> 0x08044460: state 8, +0x23 = 0x1F). (0x08044720 also sets +0x2C
/// from it below 0x60, life >> 1 / >> 2 / >> 3; what its draw does with that is not
/// decoded.)
pub const GRAB_BLOCK_LIFE: u8 = 0x80;
/// Green Koopa Paratroopa: hops; loses its wings when stomped.
pub const PARATROOPA: u16 = 0x6E;
/// Buzzy Beetle (World 1-5): the walker main 0x08053704 and a Koopa's shell (0x0816A3E8
/// = 0x45 like the Koopas), but fire-proof (0x0816A516[0x70] = 0x201: bit 0x200 bursts
/// fireballs, 0x0808B2F0).
pub const BUZZY: u16 = 0x70;
/// Buzzy Beetle walking upside down on a ceiling (World 2's pyramid, 0x040): init 0x080510C4,
/// main 0x08052084. Near Mario it drops as a Buzzy's spinning shell.
pub const CEILING_BUZZY: u16 = 0x68;
/// It drops when (byte)(dx + 0x30) < 0x60, dx the player's x less its own in px (0x03003AE3).
const CEILING_DROP: u8 = 0x30;
/// 0x08169457: the speed its shell takes on its first floor (0x080441A4), toward the player.
const DROPPED_SHELL_SPEED: i32 = 0x18 * 16;
/// Red Paratroopa (World 1-4): flies up and down in place (main 0x08053CDC).
pub const RED_PARATROOPA: u16 = 0x6F;
/// Green Paratroopa that flies to and fro (World 2-2; init 0x080533C0 does nothing, main
/// 0x08053C04): the red one's flight on the x axis, bobbing; stomped, a green Koopa.
pub const FLYING_PARATROOPA: u16 = 0x80;
/// Paragoomba: hops and flutters; loses its wings when stomped.
pub const PARAGOOMBA: u16 = 0x73;
/// Brown Paragoomba that drops Micro-Goombas (World 1-2).
pub const MICRO_PARAGOOMBA: u16 = 0x74;
/// Boomerang Bro (World 1-3; main 0x08068F78).
pub const BOOMERANG_BRO: u16 = 0x82;
/// Hammer Bro (the map's Hammer Bro battles; init 0x08068C94, main 0x08068CF8).
pub const HAMMER_BRO: u16 = 0x81;
/// Dry Bones (the mini-fortress; init 0x0804EFD4, main 0x0806EDE8, contact 0x0806EE40).
pub const DRY_BONES: u16 = 0x3F;
/// Pile Driver Micro-Goomba (World 2-1): a Micro-Goomba under a brick that hops at the
/// player (init 0x0804381C does nothing; main 0x08051A08, draw 0x08051904).
pub const PILE_DRIVER: u16 = 0x6B;
/// Green Cheep Cheep (World 2-2's pools; init 0x080533C4, main 0x0805455C, draw 0x080544B8):
/// swims to and fro across a fixed stretch and bobs up and down.
pub const GREEN_CHEEP: u16 = 0x77;
/// Fire Snake (World 2-1, 2-3; init 0x0807037C, main 0x080706E0): a flame that hops at
/// the player trailing four sparks.
pub const FIRE_SNAKE: u16 = 0x59;
/// Chain Chomp (World 2-5; init 0x08070B4C, main 0x08071600, phases 0x0816F590): chained
/// to the post it starts on, it lunges at the player and bounces about the post.
pub const CHAIN_CHOMP: u16 = 0x89;
/// Thwomp (World 2's fortress 0x18E; init 0x0806E7F0, main 0x0806E8F0, phases
/// 0x0816F458): waits until the player is under it, drops, rests and climbs back.
pub const THWOMP: u16 = 0x8A;
/// Boo (World 2's fortress 0x18E / 0x18F; init 0x0804381C does nothing, main 0x0804FC28,
/// shared with type 0x12A): drifts after the player while he looks away from it.
pub const BOO: u16 = 0x2F;
/// Angry Sun (desert 0x059; init 0x08055F68, main 0x080564BC, phases 0x0816E63C): rides
/// the screen's top, circles, then swoops at the player.
pub const ANGRY_SUN: u16 = 0xAF;
/// Whirlwind (the sun's desert; init 0x0806084C, main 0x08060870): drifts toward where the
/// player was, lifts and holds him, and blows itself out.
pub const WHIRLWIND: u16 = 0x5D;
/// Enemy-list type of the Goomba pipe opening to the right (types >= 0x190 are
/// generators, 0x0804B768 -> 0x0804B460: generator kind = type - 0x18F = 6).
pub const GOOMBA_PIPE: u16 = 0x195;
/// Green Piranha Plant: comes 0x19 px out of its pipe.
pub const PIRANHA: u16 = 0xA0;
/// Red Piranha Plant: comes 0x21 px out.
pub const RED_PIRANHA: u16 = 0xA2;
/// Red Piranha Plant hanging from a ceiling pipe (World 1-5; flags 0x0816E56E = 1, init
/// 0x08055140: y + 16, +0x1A = 0x80).
pub const CEILING_PIRANHA: u16 = 0xA3;
/// Green Venus Fire Trap (SMB3's 0xA4, flags 0x80): comes 0x19 px out and spits fire.
pub const FIRE_PIRANHA: u16 = 0xA4;
/// Red Venus Fire Trap (World 2-2; init 0x08055184, flags 0x80): comes 0x21 px out and
/// spits fire, the red plant's reach and box with the green Venus' behaviour.
pub const RED_FIRE_PIRANHA: u16 = 0xA6;
/// Types that live in a pipe and are listed at its top row (ceiling variants 0xA1 / 0xA5 /
/// 0xA7 are not ported yet).
pub const PIRANHA_TYPES: [u16; 5] = [PIRANHA, RED_PIRANHA, CEILING_PIRANHA, FIRE_PIRANHA, RED_FIRE_PIRANHA];
/// Enemy types implemented so far.
pub const SUPPORTED: [u16; 26] = [
    CEILING_BUZZY,
    BOO,
    RED_FIRE_PIRANHA,
    FLYING_PARATROOPA,
    THWOMP,
    WHIRLWIND,
    ANGRY_SUN,
    CHAIN_CHOMP,
    PILE_DRIVER,
    GREEN_CHEEP,
    FIRE_SNAKE,
    WALKER,
    KOOPA,
    RED_KOOPA,
    PARATROOPA,
    RED_PARATROOPA,
    BUZZY,
    PARAGOOMBA,
    MICRO_PARAGOOMBA,
    BOOMERANG_BRO,
    HAMMER_BRO,
    PIRANHA,
    RED_PIRANHA,
    CEILING_PIRANHA,
    FIRE_PIRANHA,
    DRY_BONES,
];

/// 8/16 px per frame.
const WALK_SPEED: i32 = 8 * 16;
/// 0x0816E586[2..]: the walk speed while the last floor value (+0x3E) is negative.
const SLOPE_WALK_SPEED: i32 = 6 * 16;
/// Frames between two turns of a Goomba at a wall (+0x27).
const TURN_WAIT: u8 = 0x10;
/// Goomba walk cycle (main 0x08053704): +0x35 += 0x0816E581[(0xC02 + 2) & 0xFF] each frame,
/// +0x3A += 1 on the carry, frame (+0x3A >> 2) & 1. The ROM indexes with the floor value
/// 0xC02 (see `Enemy::floor`), -15..15, so the table runs past its five entries.
const WALK_STEP: [u8; 18] = [0xFF, 0xC0, 0x80, 0x60, 0x40, 0xF8, 0x08, 0xFA, 0x06, 0xFB, 0x05, 0xF0, 0x10, 0xF4, 0x0C, 0xF7, 0x09, 0x06];
/// The same table at (0xC02 + 2) & 0xFF = 0xF3..0xFF.
const WALK_STEP_WRAPPED: [u8; 13] = [0x99, 0x67, 0x05, 0x08, 0xA9, 0x67, 0x05, 0x08, 0xDD, 0x67, 0x05, 0x08, 0x35];
/// Slope steepness per shape (0x0816955C): -2 / +2 at 45 degrees, -1 / +1 gentle, 0 flat,
/// `NO_FLOOR` for shapes the enemies' floor test ignores (ceilings and the like).
const SLOPE_DIR: [i8; sma4_assets::SLOPE_SHAPES] =
    [0, -2, 2, 0, 0, NO_FLOOR, NO_FLOOR, 0, 0, NO_FLOOR, 0, NO_FLOOR, -1, -1, 1, 1, NO_FLOOR, NO_FLOOR, NO_FLOOR, NO_FLOOR, NO_FLOOR];
const NO_FLOOR: i8 = -0x80;

/// 0x0816955C: a slope shape's steepness, or `None` if it has no floor.
pub fn slope_dir(shape: u8) -> Option<i8> {
    let d = SLOPE_DIR[shape as usize];
    (d != NO_FLOOR).then_some(d)
}
/// 0x08045ABC lands an enemy on a slope once its feet are this deep in the tile, or at the
/// height map.
const SLOPE_DEEP: i32 = 0xB;
/// Ground under a slope (0x08045ABC -> 0x08045430): feet on one of these ids move up to
/// 1 px above the tile and test again, which is how an enemy climbs onto a slope.
const SLOPE_FILL_IDS: [u8; 4] = [0xA8, 0xAA, 0x37, 0xAB];
/// Probe offsets 0x08169E78 (dy, dx) for class 8 (Goombas): walls (9, 0) / (9, 15); in a
/// slope tileset, after a frame on the ground, (2, 1) / (2, 14) (class 0x68).
const WALL_PROBE: (i32, i32, i32) = (9, 0, 15);
const SLOPE_WALL_PROBE: (i32, i32, i32) = (2, 1, 14);
// Shared object gravity (0x08049EC0): speed byte += 0x08169D9E[0] = 3 each frame, capped
// at 0x08169D9C[0] = 64 while falling (1/16 px per frame; water uses 1 and 16, not ported).
const GRAVITY: i32 = 3 * 16;
/// 0x080441A4: a kicked shell that meets a wall on its first frame goes up 0x300.
const KICK_LIFT: i32 = 3 * SUB;
const MAX_FALL: i32 = 64 * 16;
/// In water (+0x32): gravity 0x08169D9E[1] = 1, falling at most 0x08169D9C[1] = 0x10, and
/// rising at most 0x18 (0x08049EC0).
const WATER_GRAVITY: i32 = 16;
const WATER_MAX_FALL: i32 = 0x10 * 16;
const WATER_RISE: i32 = -0x18 * 16;
/// A sliding shell's speed byte while on the floor (0x080441A4).
const KICKED_FLOOR_SPEED: i32 = 0x0C * 16;
/// Paratroopa (0x08053704, type 0x6E): on landing the speed byte becomes 0xD0, and each
/// frame in the air it is lowered by one more (gravity 2 instead of 3).
const HOP_SPEED: i32 = -48 * 16;
const HOP_LIFT: i32 = 16;
/// Red Paratroopa top speed (0x0816E57A: speed byte +/-0x10) and the hold at each end.
const FLY_SPEED: i32 = 0x10 * 16;
const FLY_HOLD: u8 = 0x30;
/// 0x08053C04: the flying green Paratroopa's y speed byte, +/-2 by +0x3A bit 5.
const FLY_BOB: i32 = 2 * 16;
/// Paragoomba (0x08053E9C): on the ground with timer +0x23 at 0, it hops (speed byte
/// 0xF0) and counts the hop in +0x3B; the fourth is high (0xD0), resets the count and
/// sets the timer to 0x50. Gravity is the Paratroopa's (+3 - 1).
const PARA_HOP: i32 = -16 * 16;
const PARA_HIGH_HOP: i32 = -48 * 16;
const PARA_HOPS: u8 = 4;
const PARA_REST: u8 = 0x50;
/// On the ground it turns toward the player when its counter +0x3A is a multiple of 0x40.
const PARA_TURN_MASK: u32 = 0x3F;
/// Micro-Goomba Paragoomba (0x0805425C): phase timer +0x23 = 0x80 on every phase change;
/// the wings rise for the last 0x20 frames on the ground. Phase 0 gravity is 0x08049EC0's
/// +3 (to 0x40) then -2.
const MICRO_PARA_PHASE: u8 = 0x80;
const MICRO_PARA_WINGS_UP: u8 = 0x20;
const MICRO_PARA_LIFT: i32 = 2 * 16;
const MICRO_PARA_MAX_FALL: i32 = 0x40 * 16;
/// Phase 1 rises at speed byte -0x10 (moved twice a frame) until 0x38 px above the player,
/// then slows by 1 a frame; phase 2 bobs at +/-8, flipping every 16 frames of +0x3A.
const MICRO_PARA_RISE: i32 = -0x10 * 16;
const MICRO_PARA_HEIGHT: u8 = 0x37;
const MICRO_PARA_BOB: i32 = 8 * 16;
/// Flying speed (0x08053FBC): toward +/-0x14 (0x0816E576) by 1 a frame (0x0816E574); faces
/// the player every 0x40 frames of +0x1D.
const MICRO_PARA_FLY: i32 = 0x14 * 16;
const MICRO_PARA_DROP_MASK: u8 = 0x1F;
const SIZE: i32 = 16;
/// Stomp check in 0x08048F80: the enemy counts as stomped when the player's 32 px frame is
/// at least 19 px above it, i.e. the player's feet are within its top 13 px.
const STOMP_DEPTH: i32 = 32 - 19;
/// The object speed (byte -0x20) past which that is 0x12 px.
const STOMP_RISING_VY: i32 = -0x20 * 16;
/// What a jump's fall adds near its top (`player::GRAVITY`).
const APEX_GRAVITY: i32 = 5 * 16;
/// 0x08169624[0] (small, or crouching) and [1] (big): x, width, y, height from the
/// player's frame; 0x08169F44[1]: the object box of the Goomba-like types.
const PLAYER_BOXES: [(i32, i32, i32, i32); 2] = [(4, 8, 17, 13), (3, 10, 5, 25)];

/// 0x08048718: an object's box (x, width, y, height from its position `at`, px) against
/// the player's 0x08169624 box at his frame: the gap from the left (top) box's start to
/// the other's may be up to the left (top) box's width (height).
pub(crate) fn rom_touch(player: &Player, at: (i32, i32), (ox, ow, oy, oh): (i32, i32, i32, i32)) -> bool {
    let (fx, fy) = player.frame();
    let (bx, bw, by, bh) = PLAYER_BOXES[player.rom_box()];
    let near = |a: i32, aw: i32, b: i32, bw: i32| if a <= b { b - a <= aw } else { a - b <= bw };
    near(fx + bx, bw, at.0 + ox, ow) && near(fy + by, bh, at.1 + oy, oh)
}
pub(crate) const OBJECT_BOX: (i32, i32, i32, i32) = (1, 13, 2, 8);
/// The Thwomp's box 0x08169F44[0x0816A516[0x8A] & 0x3F = 0x34]: x + 4, 0x11 wide, y + 4,
/// 0x13 high.
const THWOMP_BOX: (i32, i32, i32, i32) = (4, 0x11, 4, 0x13);
/// 0x0806E7F0: the Thwomp starts 4 px right of its column.
const THWOMP_INIT_DX: i32 = 4;
/// 0x0806E804: it drops once (player x - x) >> 8, low byte, + 0x24 is below 0x50.
const THWOMP_REACH: (u8, u8) = (0x24, 0x50);
/// 0x0806E848: falling, the speed byte + 4 a frame up to 0x70.
const THWOMP_GRAVITY: i32 = 4;
const THWOMP_MAX_FALL: i32 = 0x70;
/// Its feet probe 0x08169E78[0x0816A2BB[0x8A] & 0xF8 = 0x10] (dx 8, dy 0x20).
const THWOMP_FEET: (i32, i32) = (8, 0x20);
/// Landed: +0x23 = 0x40 frames of rest, +0x24 = 0x0C frames of dust.
const THWOMP_REST: u8 = 0x40;
const THWOMP_DUST: u8 = 0x0C;
/// 0x0806E8C0: climbing back, speed byte 0xF0 (1 px a frame up).
const THWOMP_CLIMB: i32 = -0x10;
/// The landing's screen shake (0x03007820 + 0x0B = 0x18) and sound 0x6B.
pub const THWOMP_SHAKE: u8 = 0x18;
pub const THWOMP_SOUND: u8 = 0x6B;
/// 0x0804F354: the player must look away (his +0x60 bit 6 equal to 0x0804A3AC's "the Boo
/// is at or left of him") for 0x14 frames (+0x3A) before the Boo moves.
const BOO_STARE: u8 = 0x14;
/// 0x0816E40F / 0x0816E411: the speed bytes head for +0x0B (right, down) or -0x0B (left,
/// up) by 1 a frame, on both axes.
const BOO_SPEED: i32 = 0x0B;
/// 0x0804A3D8: (its y - the player's) >> 10 as a byte, less 4, not negative: it rises.
const BOO_RISE_STEPS: u8 = 4;
/// Sound 0x8B (0x080E7D54) when it starts to move, at its screen x (+0x0C).
pub const BOO_SOUND: u8 = 0x8B;
/// The draw 0x08046C04: tile 0xD4 (hiding its face) or 0xD6 (moving, with the trail's
/// 0x98 at the two trail points), 16x16, attributes 0x2A (0x6A facing right, 0xAA knocked
/// out): palette 5, priority 1.
const BOO_TILES: [u16; 2] = [0xD4, 0xD6];
const BOO_TRAIL_TILE: u16 = 0x98;
const BOO_PAL: u8 = 5;
/// 0x08046970: a new trail point every 5 frames (+0x4E).
const BOO_TRAIL_EVERY: u8 = 5;
/// The off-screen masks the object loop sets before the main (0x08048198 / 0x08048200 with
/// 0x0816A18E[0x8A] = 0x54): x + 0, 8 .. 0x28 against the camera x (0x08048138, offsets
/// 0x08169616), and y + 0x30, + 0x40 against the camera y (0x080481B4).
const THWOMP_MASK_COLUMNS: i32 = 6;
const THWOMP_MASK_ROWS: i32 = 2;
/// Its body tiles (16x16 and a mirrored 8x16 per row, palette 5, priority 1) and the
/// landing dust's 0x0816F44C[+0x24 (at most 0x0B) >> 2], its h-flips 0x0816F452 (left)
/// and 0x0816F455 (right).
const THWOMP_TILES: [u16; 2] = [0xDA, 0xDE];
const THWOMP_PAL: u8 = 5;
const THWOMP_DUST_TILES: [u16; 3] = [0x14, 0x216, 0x218];
const THWOMP_DUST_FLIP: [[bool; 3]; 2] = [[true, true, false], [false, false, false]];
/// Tileset class (0x03003CF1) of the desert, where objects sink in quicksand (0x08046358).
const DESERT_CLASS: u8 = 2;
/// 0x08042A7C: sinking speed byte 4, and the +0x31 value at which the object is freed.
const SINK_SPEED: i32 = 4 * 16;
const SINK_END: u8 = 0x90;
/// Player speed after a stomp: byte 0xC0 = -64/16 px per frame.
pub const STOMP_BOUNCE: i32 = -64 * 16;
/// 0x08049224: from the ground, only an object falling slower than this can be stomped.
const GROUNDED_STOMP_VY: i32 = 0x0A * 16;
/// Squished state 7 lasts while timer +0x34 (set to 0x10) runs down.
const SQUISH_FRAMES: u8 = 0x10;
/// Shell timer +0x34 after a stomp (0x08048B30). The object loop 0x08044AF0 counts it down
/// every other frame while it is >= 0x60 and every frame below; at 0 the Koopa walks again.
const SHELL_TIMER: u8 = 0xFF;
const SHELL_SLOW_TICKS: u8 = 0x60;
/// Legs peek out of the shell while timer < 0x50 and timer & 0x08169436[timer >> 4] != 0.
const SHELL_LEGS_BELOW: u8 = 0x50;
const SHELL_LEG_MASKS: [u8; 5] = [2, 2, 4, 8, 0x10];
/// Kick speed byte 0x08169420[side] = -48 / +48 (away from the player), plus half the
/// player's speed when it points the same way.
const KICK_SPEED: i32 = 48;
/// Contact is ignored for 16 frames after a kick (+0x24).
const KICK_GRACE: u8 = 0x10;
/// Shell held in front of the player: x offsets 0x0816943E (right, left, turning...), y
/// below the frame's top (0x08043434).
const HOLD_DX: [i32; 5] = [0x0B, -0x0B, 4, -4, 4];
const HOLD_DY_SMALL: i32 = 0x0E;
const HOLD_DY_BIG: i32 = 0x0D;
/// Waking up inside a wall while held (0x08044720): speed byte 0xC0.
const WAKE_STUCK_SPEED: i32 = -0x40 * 16;
/// ...and for 8 frames after a stomp (0x08048B3C sets +0x24 = 8; 0x080493AC skips the
/// contact test while it runs), so the bounce does not stomp a Paragoomba twice.
const STOMP_GRACE: u8 = 8;
/// Knocked out (0x08042BA4): state 6, speed byte 0xD0 up, +/-0x10 sideways.
const KNOCKOUT_SPEED: i32 = -48 * 16;
const KNOCKOUT_DRIFT: i32 = 16 * 16;
/// Tail hit (0x0804955C): speed byte 0xB0 up (0xE4 in water), sideways 0x08169D80 = -8/+8
/// (half as much again in water), contact ignored for 12 frames (+0x24 = 0x0C), the tail for
/// 8 (+0x26, 0x080496B8; 0x10 with the player in water).
const TAIL_SPEED: i32 = -0x50 * 16;
const TAIL_WATER_SPEED: i32 = -0x1C * 16;
const TAIL_WAIT: (u8, u8) = (8, 0x10);
const TAIL_DRIFT: i32 = 8 * 16;
const TAIL_GRACE: u8 = 0x0C;
/// Sliding (0x08048F80 with +0x28 set): the player counts as above an enemy once his frame
/// is 0xE px over it (0x13 otherwise, `STOMP_DEPTH`).
const SLIDE_ABOVE: i32 = 0xE;
/// 0x080493AC's knock-out after a slide: speed byte 0xB4 + (random & 0x1F) up.
const SLIDE_KNOCKOUT: i32 = -0x4C;
/// Piranha Plant init (0x0805510C / 0x08055134 -> 0x080550DC): x += 8 (centred on the
/// two-column pipe), home y (+0x35:+0x3A) = spawn y, reach +0x3F = 0x19 / 0x21 px.
const PLANT_X: i32 = 8;
const PLANT_REACH: i32 = 0x19;
/// The red plants (init 0x080550DC with 0x21: 0xA2, 0xA3, 0xA6; box 0x0816A516 = 0x100A).
fn is_red_plant(kind: u16) -> bool {
    matches!(kind, RED_PIRANHA | CEILING_PIRANHA | RED_FIRE_PIRANHA)
}
const RED_PLANT_REACH: i32 = 0x21;
/// Each phase change (0x08055914) sets timer +0x23 to 0x30 (types below 0xA4; the
/// fire-spitting ones wait 0x60). The object loop counts it down every frame.
const PLANT_WAIT: u8 = 0x30;
const FIRE_PLANT_WAIT: u8 = 0x60;
/// Out of its pipe (0x08055B34), a fire plant spits when its timer is 0x28 (World 1, where
/// +0x3D | world is 0), or at 0x40 and 0x10 (later worlds).
const SPIT_AT: u8 = 0x28;
const SPIT_TWICE_AT: [u8; 2] = [0x40, 0x10];
/// Rising and sinking move 1 px per frame (speed byte -0x10 / 0x10, 0x08055AF0).
const PLANT_STEP: i32 = SUB;
/// A hidden plant stays in its pipe while the player is within 27 px horizontally
/// (0x08055A24: side test 0x08049F48 distance + 0x1B > 0x36 to come out).
const PLANT_SHY: u8 = 0x1B;
/// Draw 0x0805564C: while less than 0x11 px out, the stem is left off (frames +2).
const PLANT_LOW: i32 = 0x11;
/// Hit boxes 0x08169F44[+0x64 & 0x3F] (+0x64 = 0x1002 green / 0x100A red):
/// (dx, w, dy, h) = (2, 12, 2, 24) / (2, 12, 2, 20).
const PLANT_BOX: (i32, i32, i32) = (2, 12, 2);
const PLANT_BOX_H: i32 = 24;
const RED_PLANT_BOX_H: i32 = 20;
/// Puff of smoke (state 8, 0x08044550): timer +0x23 = 0x1F, frame = timer >> 3.
const PUFF_TIME: u8 = 0x1F;
/// Boomerang Bro: 16x32 (feet probe at y + 0x20), contact box 0x08169F44[2] = (2, 12, 2,
/// 24). Phases +0x3A & 3 (0x0816F058): stand (0x08068EA8), walk right at 8 (0x08068F5C),
/// stand, walk left (0x08068F68); a walk lasts 0x40 frames, a stand 0x10 (+0x34). Faces
/// the player every 16 frames (0x0816F068). Walking, the throw counter +0x3D throws when
/// (+0x3D & 0xBF) == 0x1F (+0x23 = 0xF: the throw pose) and it hops (speed 0xD0) when the
/// frame counter wraps.
const BRO_HEIGHT: i32 = 32;
const BRO_BOX: (i32, i32, i32, i32) = (2, 12, 2, 24);
const BRO_WALK: i32 = 8 * 16;
const BRO_WALK_TIME: u8 = 0x40;
const BRO_STAND_TIME: u8 = 0x10;
const BRO_HOP: i32 = -0x30 * 16;
const BRO_THROW_POSE: u8 = 0x0F;
/// Hammer Bro (main 0x08068CF8): walks 6 each way; jumps 0x0816F050 (hop -0x30, high
/// -0x60) passing through floors for 0x0816F053 frames (0x28 / 0x20).
const HAMMER_BRO_WALK: i32 = 6 * 16;
const HAMMER_BRO_JUMP: [i32; 3] = [-0x30 * 16, 0, -0x60 * 16];
const HAMMER_BRO_THROUGH: [u8; 3] = [0x28, 0, 0x20];
const HAMMER_BRO_HOP_BAND: i8 = 0x30;
const HAMMER_BRO_FLOOR_DEPTH: i32 = 6;
/// Stomped, a Brother scores 4 steps up the chain (0x08169799[0x82] & 0xF4 == 4).
const BRO_STOMP_BONUS: u16 = 4;
/// Star knockout (0x080488E4): speed 0xC8 up, 0x081698C6 = -8 / 8 across.
const STAR_KNOCKOUT: i32 = -0x38 * 16;
const STAR_DRIFT: i32 = 8 * 16;
/// Dry Bones (main 0x0806EDE8): walks at 0x0816F492[1] = 8 (a Goomba's speed), frame +0x17
/// = frame counter & 0x0816F495[1] (8) on the ground. Stomped (0x0806EE40) it collapses:
/// +0x3A = 9, and each time timer +0x23 runs out +0x3A counts down, with frame
/// 0x0816F497[+0x3A] and timer 0x0816F49F[+0x3A] (0x0806ED9C); at 0 it faces the player
/// (0x0804A3AC) and walks again. Its +0x64 has bit 0x200: fireballs only burst on it.
const DRY_BONES_FRAME_MASK: u32 = 8;
/// 0x0816F497 then (index 8) 0x0816F49F[0].
const DRY_BONES_COLLAPSE_FRAMES: [u8; 9] = [8, 1, 2, 3, 3, 3, 3, 3, 2];
const DRY_BONES_COLLAPSE_TIMES: [u8; 9] = [2, 0x10, 0x0A, 6, 6, 6, 6, 0xFF, 0x0A];
const DRY_BONES_COLLAPSE: u8 = 9;
/// Pile Driver (main 0x08051A08): with its hop timer +0x23 at 0 and the player within
/// 0x30 px across (0x08049F48's pixel difference, low byte, + 0x30 < 0x60) it counts +0x3A
/// down from 0x28; at 0 it hops: speed byte 0xA0 up, 0x0816E4F6[side] = 0x10 / -0x10 toward
/// the player, +0x23 = 0x70 (counted down by the object loop 0x08044AF0).
const PILE_DRIVER_REACH: u8 = 0x30;
const PILE_DRIVER_WAIT: u8 = 0x28;
const PILE_DRIVER_HOP: i32 = -0x60 * 16;
const PILE_DRIVER_ACROSS: i32 = 0x10 * 16;
const PILE_DRIVER_REST: u8 = 0x70;
/// Its own gravity: below 0x70 the speed byte v becomes v + |v| / 16 + 1 rising, v + v / 4
/// + 1 falling; from 0x70 it stays 0x70.
const PILE_DRIVER_MAX_FALL: i8 = 0x70;
/// Landing faster than this plays sound 0x6B (from its screen x).
const PILE_DRIVER_THUD_SPEED: i8 = 0x1F;
pub const PILE_DRIVER_SOUND: u8 = 0x6B;

/// Green Cheep Cheep: init 0x080533C4 sets the speed 0x0816E56A[side] = 8 / -8 toward the
/// player and the pixel x's low byte + 0x30 / - 0x70 (+0x41 / +0x42) where it turns.
const CHEEP_TURN: (u8, u8) = (0x30, 0x70);
/// Main 0x0805455C, every 8th frame (0x03003AE8 & 7 == 0): speed byte y += 0x0816E5CE[+0x3B
/// & 1] = 1 / -1; at 0x0816E5D0[+0x3B & 1] = 4 / -4 +0x3B steps on.
const CHEEP_BOB: [i8; 2] = [1, -1];
const CHEEP_BOB_TURN: [i8; 2] = [4, -4];
/// Draw 0x080544B8 (frame +0x17 = (+0x3A >> 3) & 1, generic 0x080484D4): two 8x16 OBJs,
/// head 0x143 and tail 0x144 / 0x145 by the frame, tail behind when facing left; facing
/// right both are h-flipped and swapped; knocked out, v-flipped. Palette 0x0816A770[0x77]
/// & 7 = 2, priority 1, y + 1 (Unicorn, level 0x5B).
const CHEEP_HEAD: u16 = 0x143;
/// Fire Snake (0x080705FC): resting (+0x23 != 0) it stays; on its last rest frame the hop:
/// speed byte 0x0816F558[random & 1] = -0x18 / -0x24 up, 0x0816F54E[side] = 8 / -8 toward
/// the player, and unless the player is above it (0x08049FDC) the drop-through +0x34 =
/// 0x0816F55A[random & 7]. Moving, gravity +1 a frame below 0x18; on a floor (this frame's
/// probe, taken before the move) with +0x34 at 0 it rests 0x15 frames, snapped (0x08045384).
const SNAKE_HOP: [i8; 2] = [-0x18, -0x24];
const SNAKE_DROP: [u8; 8] = [0x50, 0x70, 0, 0x70, 0x50, 0, 0, 0];
const SNAKE_MAX_FALL: i8 = 0x18;
const SNAKE_REST: u8 = 0x15;
/// 0x080706E0 passes 6 to 0x08045ABC: the floor counts while y is less than this deep in its tile.
const SNAKE_FLOOR_DEPTH: i32 = 6;
/// 0x080705FC: in 2-1 (0x03003B08 == 0x189) at y 0x190 or below the drop-through is off.
const SNAKE_FLOOR_LEVEL: u16 = 0x189;
const SNAKE_FLOOR_Y: i32 = 0x190;
/// The trail (0x08070134: 32 entries per slot at 0x02003620 / 0x02003760, the head's
/// screen position a frame apart, kept in step with the scroll): +0x35 = 4 sparks at
/// entries 7, 15, 23, 31, i.e. the head 6, 14, 22 and 30 frames ago.
pub const SNAKE_TRAIL: usize = 32;
const SNAKE_SPARKS: usize = 4;
/// Sparks (0x0806FDC8, after the head's entries, nearest first): one 8x16 OBJ each at
/// (trail x + 4, trail y), tile 0x94 (types 0x4F..0x59; 0x117 / 0x118 are for 0x5A up),
/// palette 5, priority 1, the head's flips; only with x + 0x10 < 0x100 and y + 0x10 < 0xB0
/// on the screen.
const SNAKE_SPARK_TILE: u16 = 0x94;
const SNAKE_PAL: u8 = 5;
/// Head (main 0x080706E0, generic draw 0x08047400): with i = (0x03003CF6 >> 1) & 3, frame
/// +0x17 = 0x0816F554[i] (0 1 0 1) and flips +0x1A = 0x0816F550[i] (h-flipped for the
/// last two); two 8x16 OBJs at (x, y + 1), (x + 8, y + 1): tiles 0xD0 0xD1 / 0xD2 0xD3,
/// swapped when flipped. Palette 0x0816A770[0x59] & 7 = 5, priority 1.
const SNAKE_HEAD: [u16; 2] = [0xD0, 0xD2];
/// 0x080711B0: |v| / n rounded down, with v's sign.
fn chomp_div(v: i8, n: u8) -> i8 {
    let q = (v.unsigned_abs() / n) as i8;
    if v < 0 { -q } else { q }
}

/// Spark contact (0x0806FCD8, spark k on frames where k + 0x03003AE8 is even, not with the
/// star): (spark x + 8 - frame x) < 0x10 and (spark y - frame y + 8 - 0x0816F520[big]) <
/// 0x0816F522[big] (small 0x12 / 0x0E, big 4 / 0x18).
const SNAKE_SPARK_DY: [i32; 2] = [0x12, 4];
/// Chain Chomp. Init 0x08070B4C: the post is its spawn pixel (x +0x4A, y low byte +0x45);
/// it stays within x post - 0x2C .. post + 0x2C (+0x46, +0x48) and, lunging, below y post
/// - 0x38 (+0x35:+0x43); the four links (0x03007848 + 0xCD4 / 0xD4C + 0x1E k) start there.
const CHOMP_REACH: i32 = 0x2C;
const CHOMP_RISE: i32 = 0x38;
/// Phase 0 (0x080710F8): with the player within 0x40 px (0x08049F48's low byte) the
/// lunge i = distance >> 4, else random & 3: speed byte y 0x0816F584[i], x
/// 0x0816F588[i] toward the player, +0x3E = i, +0x23 = 0x28, +0x1C + 1.
const CHOMP_LUNGE_VY: [i8; 4] = [-0x20, -0x40, -0x30, -0x50];
const CHOMP_LUNGE_VX: [i8; 4] = [0x50, 0x30, 0x40, 0x20];
const CHOMP_LUNGE_TIME: u8 = 0x28;
/// After this many lunges 0x08070BF8 lets it loose (type 0x4F; not ported: it stays).
const CHOMP_LOOSE: u8 = 0x32;
/// From this many lunges on the links' palette cycles (0x08070F60).
const CHOMP_FLASH: u8 = 0x2F;
/// The links' spacing limits by +0x3E (0x08070CC0): x 0x0816F580, y 0x0816F57C.
const CHOMP_LINK_X: [i32; 4] = [0x0C, 0x0A, 0x0A, 0x08];
const CHOMP_LINK_Y: [i32; 4] = [3, 0x0D, 8, 0x0D];
/// Phase 2 (0x080713F0) landing: unless +0x3C & 0x0816F58C[near] the speed x
/// 0x0816F58E[near] toward the post; gravity 3 a frame; landing above 0x27 bounces 0xE8.
const CHOMP_TURN_MASK: [u8; 2] = [0x1F, 0x0F];
const CHOMP_SLIDE: [i8; 2] = [0x10, 0x20];
const CHOMP_GRAVITY: i8 = 3;
const CHOMP_HEAD: u16 = 0x90;
/// Angry Sun. Init 0x08055F68: x - 12 px. Phase 0 waits until x > 0x5AF px.
const SUN_INIT_DX: i32 = -12;
const SUN_WAKE_X: i32 = 0x5AFFF;
/// Circling (0x080562A0): each speed steps by 0x0816E62E toward 0x0816E632 (+/-0x40),
/// turning (and bumping +0x3E / +0x3F) when it gets there.
const SUN_ACCEL: [i8; 3] = [8, -8, 8];
const SUN_TURN: [i8; 2] = [0x40, -0x40];
/// Circling time: 0x0816E636[random & 3].
const SUN_CIRCLE: [u8; 4] = [0x40, 0x60, 0x80, 0xA0];
/// The swoop: speed y 0x4E, x +/-0x13, a 0x10-frame pause then 0x20 frames' steering.
const SUN_DIVE_VY: i8 = 0x4E;
const SUN_DIVE_VX: i8 = 0x13;
const SUN_PAUSE: u8 = 0x10;
const SUN_STEER: u8 = 0x20;
const SUN_CIRCLE_VY: i8 = -0x40;
/// Where it comes back after a swoop: camera x + 0xB7 (from the left) / + 0x14.
const SUN_BACK_X: [i32; 2] = [0xB7, 0x14];
/// Contact box 0x08169F44[0x13] (0x0816A516[0xAF] = 0x1213: box 0x13, fire-proof, only hurts).
const SUN_BOX: (i32, i32, i32, i32) = (4, 0x14, 6, 0x12);
/// Draw 0x08055F78: one 32x32 OBJ, tile 0x0816E63A[+0x17] (0x9C / 0x98), palette 1
/// (0x0816A770[0xAF]), priority 2 while waiting, 1 after; knocked out, a 16x16 tile 0xB9
/// (v-flipped) over its middle first.
const SUN_TILES: [u16; 2] = [0x9C, 0x98];
const SUN_KO_TILE: u16 = 0xB9;
const SUN_PAL: u8 = 1;
/// Whirlwind. Init: speed x 0x0816EA1C[player left] (8 / -8), +0x3B = 0xA5, counted down on
/// even frames; at 0 it is gone.
const WIND_DRIFT: [i8; 2] = [8, -8];
const WIND_LIFE: u8 = 0xA5;
/// The spin's speed (+0x52): 0x0816EA9E[frame >> 4 & 7], 3 in the last 0x40.
const WIND_SPIN: [u8; 8] = [9, 9, 9, 8, 7, 6, 7, 8];
const WIND_SPIN_END: u8 = 3;
/// 0x08060B2C: each piece's angle steps by 0x0816EAC8[i] from the last; its offsets are
/// 0x0816EA1E[i << 4 | k] (x) and that >> 2 (>> 3 on odd 8-frame halves: 0x0816EAA6) (y).
const WIND_STEP: [u8; 8] = [0x38, 0x30, 0x28, 0x20, 0x18, 0x10, 0x08, 0x00];
const WIND_RADIUS: [[u8; 16]; 8] = [
    [0x18, 0x18, 0x17, 0x17, 0x16, 0x15, 0x14, 0x13, 0x11, 0x0F, 0x0D, 0x0B, 0x09, 0x07, 0x05, 0x02],
    [0x12, 0x12, 0x11, 0x11, 0x10, 0x0F, 0x0F, 0x0E, 0x0C, 0x0B, 0x09, 0x08, 0x06, 0x05, 0x03, 0x01],
    [0x0E, 0x0E, 0x0D, 0x0D, 0x0C, 0x0C, 0x0B, 0x0B, 0x09, 0x08, 0x07, 0x06, 0x05, 0x04, 0x02, 0x01],
    [0x0A, 0x0A, 0x09, 0x09, 0x09, 0x08, 0x08, 0x07, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x02, 0x00],
    [0x07, 0x07, 0x06, 0x06, 0x06, 0x06, 0x05, 0x05, 0x04, 0x04, 0x03, 0x03, 0x02, 0x02, 0x01, 0x00],
    [0x03, 0x03, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00],
    [0x02, 0x02, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
];
/// 0x08060BDC: piece i is drawn when (frame & m) == (i & m), m = 0x0816EAD0[speed >> 1 & 7];
/// at y 0x0816EAD8[i] + (frame & 0xF), x wobbling by 0x0816EAE0[i + (frame >> 3 & 7)]; tile
/// 0x223, palette 1 or 3 (by the angle), priority 1.
const WIND_MASK: [u8; 8] = [0x0F, 0x03, 0x01, 0, 0, 0, 0, 0];
const WIND_PIECE_Y: [i32; 8] = [0, 0x0C, 0x18, 0x24, 0x30, 0x3C, 0x48, 0x54];
const WIND_WOBBLE: [i32; 16] = [0, 2, 4, 6, 8, 6, 4, 2, 0, 2, 4, 6, 8, 6, 4, 0x50];
const WIND_TILE: u16 = 0x223;
/// The wind (0x08060870): within y -0x1F..0x70 px of it. Not holding: a pull across by
/// 0x0816EAB0[|dx| >> 5] toward it, and within 16 px an updraft 0x0816EAB8[(y - its top +
/// 0x20) >> 4] on the speed; caught 0x50 px or more below its top. Holding: the speed y steps
/// by 0x0816EAAC (4 / -4) toward 0x0816EAAA (0x40 / -0x40) by whether he is above its top +
/// 0x10, speed x 0, pushed 0x0816EAAE (-8 / 8) toward it.
const WIND_PULL: [i8; 8] = [0x18, 0x10, 0x0A, 0x06, 0, 0, 0, 0];
const WIND_UPDRAFT: [i8; 10] = [0x10, 0x04, -8, -8, -8, -8, -8, -8, -2, -2];
const WIND_HOLD: [i8; 2] = [0x40, -0x40];
const WIND_HOLD_STEP: [i8; 2] = [4, -4];
const WIND_HOLD_PUSH: [i8; 2] = [-8, 8];
const WIND_LIFT: i8 = -0x20;
/// 0x0816EAA6[frame >> 3 & 1]: the pieces' y offsets are >> 2 when 1, >> 3 when 2.
const WIND_RISE_HALF: [u8; 2] = [1, 2];
const CHOMP_LINK_TILE: u16 = 0x96;
const CHOMP_PAL: u8 = 5;
const CHOMP_BOUNCE_FROM: u8 = 0x27;
const CHOMP_BOUNCE: i8 = -0x18;
const SNAKE_SPARK_H: [i32; 2] = [0x0E, 0x18];
const CHEEP_TAIL: [u16; 2] = [0x144, 0x145];
const CHEEP_PAL: u8 = 2;
/// Contact box 0x08169F44[0x0816A516[0x6B] & 0x3F] (0x020C: box 0x0C, fire-proof bit 0x200).
const PILE_DRIVER_BOX: (i32, i32, i32, i32) = (1, 14, -2, 13);
/// Draw 0x08051904 (checked in Unicorn on 2-1's OBJ VRAM): the brick is two 8x16 OBJs,
/// tiles 0xC6 / 0xC7 (0x0816B4A0[0x6B] frame 0, 0x0804821C), palette 0, 1 px below the
/// object; the Micro-Goomba (8x8, tile 0x16F, palette 1, h-flipped while frame counter bit 4
/// is set) sits at (4, 7) behind it, shown only while the brick is lifted: during the count
/// by 0x0816E4F8[+0x3A >> 3] px, while rising by 0x0816E4F8[2].
const PILE_DRIVER_TILES: [u16; 2] = [0xC6, 0xC7];
const PILE_DRIVER_GOOMBA_TILE: u16 = 0x16F;
const PILE_DRIVER_LIFT: [i32; 6] = [1, 0, 2, 4, 5, 2];
const PILE_DRIVER_RISING_LIFT: i32 = 2;
/// Fireball knockout (0x0808B2F0): speed 0xCC up, 0x0C across in the fireball's direction;
/// the box of Goombas and Koopas (0x0816A516[type] = 1 -> 0x08169F44[1]: dx 1, w 13, dy 2,
/// h 8).
const FIRE_KNOCKOUT: i32 = -0x34 * 16;
const FIRE_DRIFT: i32 = 0x0C * 16;
const FIRE_BOX: (i32, i32, i32, i32) = (1, 13, 2, 8);

/// Spawn column by scroll direction (0x08169DD0[0x03003AFE]): 0x110 px right of the camera
/// while it scrolls right, 0x30 px left of it while it scrolls left (0x0804BC6C).
const SPAWN_AHEAD: i32 = 0x110;
const SPAWN_BEHIND: i32 = -0x30;
/// Level start (0x0804C440): the camera stepped from camera - 0x10 to camera + 0x140 in
/// 16 px steps with the left-scroll offset, i.e. every column from camera - 0x40 to
/// camera + 0x110.
const START_FIRST: i32 = -0x10;
const START_LAST: i32 = 0x140;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyState {
    Walking,
    /// Flattened after a stomp; removed when the timer reaches 0.
    Squished(u8),
    /// Koopa shell lying still (state 3), with its wake-up timer.
    Shell(u8),
    /// Shell carried by the player (state 4, 0x08043F0C), with its wake-up timer.
    Carried(u8),
    /// Kicked shell sliding along (state 5).
    Kicked,
    /// Knocked out by a shell: falls off the screen upside down (state 6).
    Dead,
    /// Piranha Plant: phase +0x3B & 3 (0 hidden in the pipe, 1 rising, 2 out, 3 sinking)
    /// and timer +0x23.
    Plant { phase: u8, timer: u8 },
    /// Puff of smoke left by a knocked-out Piranha Plant (state 8), with its timer.
    Puff(u8),
    /// Dry Bones in a heap: +0x3A (9 down to 1) and timer +0x23.
    Collapsed { step: u8, timer: u8 },
    /// Sinking into quicksand (state 6 with +0x31 counting up from 1, 0x08042A7C).
    Sinking(u8),
}

/// What a whirlwind does to the player this frame (0x08060870), applied by the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wind {
    /// Caught this frame: 2 px up, in the air.
    pub caught: bool,
    /// The speed y set (holding, or the catch's 0xE0), then `updraft` added.
    pub vy: Option<i8>,
    pub updraft: i8,
    /// Holding: the speed x is 0.
    pub hold: bool,
    /// The push across (0x03007820 + 10), added to the next move.
    pub push: i8,
}

/// A whirlwind's own bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Whirl {
    /// +0x3B: its life.
    pub life: u8,
    /// +0x50: the spin's angle; +0x52 its speed.
    angle: u8,
    spin: u8,
    /// +0x3C: holding the player; +0x3D his speed y while held.
    pub holding: bool,
    hold_vy: i8,
    /// The pieces' screen offsets this frame (0x08060B2C), drawn by `whirlwind_sprites`.
    pieces: [(i8, i8, u8); 8],
    /// 0x03003AE8 this frame.
    frame: u8,
    /// This frame's effect on the player.
    pub wind: Option<Wind>,
}

/// An Angry Sun's own bytes (main 0x080564BC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sun {
    /// +0x35: 0 waiting, 1 circling, 2 pause, 3 swoop right, 4 circling, 5 pause, 6 swoop left.
    pub phase: u8,
    /// +0x3E / +0x3F: the circling's x / y turn counts (bit 0 = which way it steps).
    turn_x: u8,
    turn_y: u8,
    /// +0x1E: the swoop's steering, from the player's speed when it starts (1 still, 2
    /// right, 3 left).
    steer: u8,
    /// +0x17: the frame.
    pub frame: u8,
    /// The camera x seen last frame (for 0x03003877, its step).
    last_camera: Option<i32>,
    /// What the draw 0x08055F78 shows (x, y, frame, phase): it runs after the camera ride,
    /// before the phase.
    drawn: (i32, i32, u8, u8),
}

/// A Thwomp's own bytes (main 0x0806E8F0); the phase is +0x3A (`Enemy::phase`), the rest
/// +0x23 (`hop_timer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Thwomp {
    /// +0x3B: the low byte of its pixel y at the start, where the climb stops.
    home: u8,
    /// +0x24: the landing dust's frames left; and as the draw saw it this frame.
    pub dust: u8,
    dust_drawn: u8,
    /// Where the draw put it this frame (it draws before it moves).
    drawn: (i32, i32),
}

/// A ceiling Buzzy Beetle's own bytes, some of which its shell keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ceiling {
    /// +0x35: frames in a row without a ceiling over it.
    off: u8,
    /// +0x13 bits 0-1: the last probe read a wall.
    wall: bool,
}

/// A Boo's own bytes (main 0x0804FC28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Boo {
    /// +0x3A: frames the player has looked away, up to 0x14.
    stare: u8,
    /// +0x17: moved this frame (the draw's tile; sound 0x8B when it turns on).
    pub moving: bool,
    /// Started to move this frame.
    pub started: bool,
    /// The trail points +0x46 / +0x4A and +0x48 / +0x4C (px, newest first) and their
    /// counter +0x4E, as the two draws of the frame saw them (0x08047400 before
    /// 0x08046970 moves the trail on, 0x08046C50's after).
    trail: [(i32, i32); 2],
    trail_count: u8,
    drawn: [([(i32, i32); 2], u8); 2],
}

/// A Chain Chomp's own bytes (main 0x08071600).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Chomp {
    /// +0x3A: 0 set up a lunge, 1 lunge, 2 bounce about the post.
    pub phase: u8,
    /// +0x3B (frame +0x17 = bit 3), +0x3C (the landing's turn counter).
    pub anim: u8,
    count: u8,
    /// +0x3E: the lunge's (and link spacing's) index.
    spacing: u8,
    /// +0x3F: landed since the lunge: the links sink to the post's height.
    settled: bool,
    /// +0x1C: lunges so far.
    pub lunges: u8,
    /// The post: pixel x, y.
    pub post: (i32, i32),
    /// The four links' pixel positions, nearest the Chomp first.
    pub links: [(i16, i16); 4],
    /// +0x17 (the frame, set from +0x3B mid-main).
    frame: u8,
    /// What the draw 0x08071050 shows this frame: it runs before the update, so the
    /// position, frame, facing and links as the last frame left them.
    drawn: ChompDrawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ChompDrawn {
    at: (i32, i32),
    frame: u8,
    flip: bool,
    links: [(i16, i16); 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enemy {
    pub kind: u16,
    /// Top-left of the 16x16 box, 1/256 px.
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
    pub state: EnemyState,
    /// Frames alive; drives the walk animation.
    pub age: u32,
    /// Frames left in which player contact is ignored (after a kick).
    pub grace: u8,
    /// +0x26: frames until the tail can hit it again.
    tail_wait: u8,
    /// +0x1B / +0x14 as its last main left them, for the higher slots that look at it before
    /// it runs again: wholly in view, partly in view.
    view: (bool, bool),
    /// +0x2E: a shell close to waking rocks. Its draw (0x08042A00) sets it to timer & 7 below
    /// 0x60, the object loop 0x08044AF0 counts it down, and 0x08046D58 draws the object
    /// 1 px to the right while it is odd (`rocked`), where the player also touches it.
    rock: u8,
    pub rocked: bool,
    /// +0x6C, cleared in every state but 5 (0x08044958): a kicked shell has moved once.
    slid: bool,
    /// Wall flags (+0x13 & 3) of its last move.
    at_wall: bool,
    /// Turned by another walker (0x080534B0) after this frame's move: facing right, and the
    /// slope follow's sign changed.
    turn_after: Option<(bool, bool)>,
    /// Shell lying upside down after a tail hit (+0x1A bit 7).
    pub flipped: bool,
    /// Cell a sliding shell ran into this frame; the game bumps it like a head hit.
    pub wall_hit: Option<(i32, i32)>,
    /// Enemies this shell knocked out since it was kicked (+0x0E), for the score chain.
    pub knockouts: u16,
    /// A grab block that hit a wall: state 6, which for type 0x5C (0x0816A89D[0x5C] & 0xF =
    /// 9 -> 0x08044AB4 -> 0x08052034) removes it and, on the screen, breaks it into four
    /// pieces (0x080518A8: sound 0x5D, projectiles 0x13). The game spawns them.
    pub shattered: bool,
    /// Piranha Plant: y of the pipe top it hides below (+0x35:+0x3A), in px.
    pub home_y: i32,
    /// Piranha Plant: how far it comes out (+0x3F), in px.
    reach: i32,
    /// Piranha Plant: chomp counter +0x3C, +1 per frame.
    chomp: u8,
    /// Venus Fire Trap: looks right (+0x1A bit 6 from 0x0816E62C[side], main 0x08055C88)
    /// and up (the draw 0x0805564C v-flips the head while the player is above it).
    pub looks_right: bool,
    pub looks_up: bool,
    /// Venus Fire Trap: spits twice per appearance (0x08055B34: outside World 1).
    pub spits_twice: bool,
    /// Fireball spat this frame; the game puts it in a free projectile slot.
    pub spit: Option<Fireball>,
    /// +0x3B: a Paragoomba's hops so far, a red Paratroopa's frame counter, a red Koopa's
    /// "already turned at this ledge" (0x080538FC: nonzero, it does not turn, so a red
    /// Paratroopa stomped in the air keeps its way; mGBA, 0x59). Paragoomba: the rest timer (+0x23) and the wing counter
    /// (+0x3C: +1 a frame, +3 while rising from the high hop, 0 on the ground before it).
    hops: u8,
    hop_timer: u8,
    wings: u8,
    /// Wing counter as this frame's draw saw it (0x08053D88 runs before the update).
    wings_drawn: u8,
    /// A Goomba that was a Paragoomba: it keeps the Paragoomba's palette (+0x21).
    pub was_para: bool,
    /// Floor value 0xC02 of this frame's floor test (0x08045ABC): on a slope tile, the
    /// feet's depth in the tile (y & 15, before the snap), negated while moving left; 0
    /// elsewhere. The Goomba keeps last frame's in +0x3E for its speed.
    floor: i8,
    floor_seen: i8,
    /// +0x33: px to follow the slope down when the floor drops away under the feet.
    slope_drop: i32,
    /// Stood on the ground last frame (0x03007848 + 0xBE7 bit 2): picks the wall probes.
    grounded: bool,
    /// Goomba turn cooldown +0x27 (main 0x08053704).
    turn_wait: u8,
    /// Goomba walk cycle: +0x35 accumulator and +0x3A counter.
    walk_acc: u8,
    walk_count: u8,
    /// Micro-Goomba Paragoomba: phase +0x3B, facing right (+0x1A bit 6), its flight turn
    /// counter +0x1D and the body frame its draw picked this frame (+0x17).
    phase: u8,
    pub facing_right: bool,
    drift: u8,
    body: u8,
    /// Micro-Goomba dropped this frame; the game puts it in a free projectile slot.
    pub dropped: Option<MicroGoomba>,
    /// A Goomba coming out of a Goomba pipe: frames left of +0x1C, during which it only
    /// moves across and is drawn behind the scenery (main 0x08053704, draw 0x08053664).
    pub emerging: u8,
    /// A carried shell woke up inside a wall this frame and was knocked out (0x08044720:
    /// 100 points, 0x08093560 kind 5).
    pub woke_stuck: bool,
    /// Made by a Goomba pipe: removed once off the screen (0x0804A0C4).
    pub from_pipe: bool,
    /// Object slot (0x0804CB98 gives 4..0 to what generators make); the off-screen test
    /// of a Bullet Bill runs on frames picked by it.
    pub slot: u8,
    /// Boomerang Bro: phase timer +0x34 and the boomerang thrown this frame.
    wait: u8,
    pub thrown: Option<Boomerang>,
    /// Hammer Bro: frames it passes through floors after a jump (+0x24), the floor flag
    /// of its last move (+0x13 bit 2), and the hammer thrown this frame.
    through: u8,
    on_floor: bool,
    pub hammer: Option<Hammer>,
    /// Identity of this enemy (the boomerang finds its Bro by it).
    pub id: u32,
    /// This frame's random byte for its slot (0x03003879[slot]), set by the game.
    pub rand: u8,
    /// In water (+0x32; 0x080462A0 from the probe 0x08169E78[0x6C] = (4, 8)).
    pub in_water: bool,
    /// Went into or out of the water this frame (0x0804A224): the game makes the splash,
    /// and a bubble when it was falling in.
    pub splash: Option<bool>,
    /// Pile Driver: landed hard this frame (sound `PILE_DRIVER_SOUND`).
    pub thud: bool,
    /// Green Cheep Cheep: the pixel x low bytes it turns at (+0x41, +0x42).
    turn_px: [u8; 2],
    /// Fire Snake: the head's past positions in px, newest first, and the drop-through
    /// +0x34; the frame counter of its last step (the sparks' contact parity).
    pub trail: [(i16, i16); SNAKE_TRAIL],
    drop_through: u8,
    frame_seen: u8,
    pub chain: Chomp,
    pub thwomp: Thwomp,
    pub ceiling: Ceiling,
    pub boo: Boo,
    pub sun: Sun,
    pub whirl: Whirl,
    /// Where it was drawn this frame: the Goomba/Koopa mains 0x08053704 and 0x080538FC
    /// draw first (0x08053664 -> 0x0804821C writes the screen position +0x0C/+0x0E,
    /// 0x0804A038), then move, then test the player against that box (0x08049474 ->
    /// 0x08048960 -> 0x08048718). mGBA, 0x59: a Paratroopa 1 px further right before its
    /// move is missed that frame and stomped the next.
    drawn: Option<(i32, i32)>,
    /// Spawned from the level's list this frame: its main first runs the next frame, so it
    /// neither moves nor touches the player now (mGBA, 0x59: every object of the list is
    /// where the list puts it on its first frame, a whirlwind's life still 0xA5).
    pub fresh: bool,
    idle: bool,
    /// The list record it came from: freed off the screen (0x08049D4C -> 0x08049D14), the
    /// record's flag 0x020038A0 bit 7 is cleared and it can spawn again.
    pub record: Option<EnemySpawn>,
    /// The camera (top-left px) this frame, set by the game before `step`.
    pub camera: (i32, i32),
    /// Where the last frame drew it and from which camera (+0x0C, +0x0E), set by the game
    /// after `step`: a shell's mains draw last, so its contact sees that place on the screen.
    pub shown: Option<((i32, i32), (i32, i32))>,
    /// `shown` in this frame's level pixels, and where it was (1/256 px) before this frame's step.
    seen: Option<(i32, i32)>,
    start: (i32, i32),
}

/// What touching an enemy did this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    None,
    /// The player has the star: the enemy is knocked out (0x080488E4).
    StarKill,
    /// Landed on it: the player bounces.
    Stomped,
    /// Kicked a shell from the side.
    Kicked,
    /// Landed on a resting shell, kicking it (0x08048E58: chain points, no bounce).
    KickedFromAbove,
    /// Picked up a resting shell (B held, 0x08048E8C): state 4.
    Grabbed,
    /// Slid into it: knocked out, the stomp's chain points, no bounce (0x080493AC).
    SlideKill,
    /// Slid into a shell from the side: knocked out, no points.
    SlideKnock,
    HurtPlayer,
}

/// The Boomerang Bro and the Hammer Bro share their size, box, stomp and knock-out.
pub fn is_bro(kind: u16) -> bool {
    matches!(kind, BOOMERANG_BRO | HAMMER_BRO)
}

/// A new enemy identity.
fn next_id() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Direction toward the player (0x08049F48 side test): +1 if the left of the player's
/// 16x32 frame is at or right of the object's `x` (1/256 px, subpixels included).
fn toward(player: &Player, x: i32) -> i32 {
    let frame_x = player.frame().0 * SUB + player.x.rem_euclid(SUB);
    if frame_x >= x { 1 } else { -1 }
}

impl Enemy {
    pub fn px(&self) -> (i32, i32) {
        (self.x.div_euclid(SUB), self.y.div_euclid(SUB))
    }

    fn spawn(s: &EnemySpawn, player: &Player) -> Self {
        Self::spawn_at(s.kind, s.col as i32 * TILE_PX, s.row as i32 * TILE_PX, player)
    }

    /// A walking enemy with its box's top-left at pixel `(x, y)`, facing the player.
    pub fn spawn_at(kind: u16, x: i32, y: i32, player: &Player) -> Self {
        if PIRANHA_TYPES.contains(&kind) {
            return Self::plant(kind, x, y);
        }
        // 0x08055F68: the Angry Sun starts 12 px left of its column.
        let x = if kind == ANGRY_SUN { x + SUN_INIT_DX } else { x };
        // 0x0806E7F0: the Thwomp 4 px right; +0x3B = its y's low byte.
        let x = if kind == THWOMP { x + THWOMP_INIT_DX } else { x };
        // 0x080510C4: the ceiling Buzzy 1 px up, into the ceiling's cell.
        let y = if kind == CEILING_BUZZY { y - 1 } else { y };
        Self {
            kind,
            x: x * SUB,
            y: y * SUB,
            // The Bro's init (0x08068E80), the Pile Driver's (0x0804381C), the Fire
            // Snake's (0x0807037C) and the flying Paratroopa's (0x080533C0) leave the speed at 0.
            vx: if kind == WHIRLWIND {
                // 0x0806084C: toward the player, by 0x08049F48's side.
                WIND_DRIFT[(player.frame().0 * SUB + player.x.rem_euclid(SUB) < x * SUB) as usize] as i32 * 16
            } else if is_bro(kind) || matches!(kind, PILE_DRIVER | FIRE_SNAKE | CHAIN_CHOMP | ANGRY_SUN | THWOMP | FLYING_PARATROOPA | BOO) { 0 } else { toward(player, x * SUB) * WALK_SPEED },
            vy: 0,
            state: EnemyState::Walking,
            age: 0,
            grace: 0,
            tail_wait: 0,
            view: (true, true),
            rock: 0,
            rocked: false,
            slid: false,
            at_wall: false,
            turn_after: None,
            flipped: false,
            wall_hit: None,
            knockouts: 0,
            shattered: false,
            home_y: 0,
            reach: 0,
            chomp: 0,
            looks_right: false,
            looks_up: false,
            spits_twice: false,
            spit: None,
            hops: 0,
            hop_timer: 0,
            wings: 0,
            wings_drawn: 0,
            was_para: false,
            floor: 0,
            floor_seen: 0,
            slope_drop: 0,
            grounded: false,
            turn_wait: 0,
            walk_acc: 0,
            walk_count: 0,
            phase: 0,
            // 0x08070B4C (and the no-op 0x080533C0) leave +0x1A at 0 (facing left).
            facing_right: !matches!(kind, CHAIN_CHOMP | ANGRY_SUN | THWOMP | FLYING_PARATROOPA | BOO) && toward(player, x * SUB) > 0,
            drift: 0,
            body: 0,
            dropped: None,
            emerging: 0,
            from_pipe: false,
            woke_stuck: false,
            slot: 0,
            wait: 0,
            thrown: None,
            through: 0,
            on_floor: false,
            hammer: None,
            id: next_id(),
            rand: 0,
            // 0x080533C4: +0x32 + 1, the Cheep Cheep starts in the water.
            in_water: kind == GREEN_CHEEP,
            splash: None,
            thud: false,
            turn_px: [(x as u8).wrapping_add(CHEEP_TURN.0), (x as u8).wrapping_sub(CHEEP_TURN.1)],
            // 0x0806FBEC: the whole trail starts at the spawn.
            trail: [(x as i16, y as i16); SNAKE_TRAIL],
            drop_through: 0,
            frame_seen: 0,
            chain: Chomp {
                post: (x, y),
                links: [(x as i16, y as i16); 4],
                drawn: ChompDrawn { at: (x, y), links: [(x as i16, y as i16); 4], ..ChompDrawn::default() },
                ..Chomp::default()
            },
            thwomp: Thwomp { home: y as u8, drawn: (x, y), ..Thwomp::default() },
            ceiling: Ceiling::default(),
            boo: Boo::default(),
            sun: Sun::default(),
            whirl: Whirl { life: if kind == WHIRLWIND { WIND_LIFE } else { 0 }, ..Whirl::default() },
            drawn: None,
            shown: None,
            seen: None,
            start: (0, 0),
            fresh: false,
            idle: false,
            record: None,
            camera: (0, 0),
        }
    }

    /// A Piranha Plant in the pipe whose top is at pixel `(x, y)` (left column, top row).
    fn plant(kind: u16, x: i32, y: i32) -> Self {
        // 0x08055140: a ceiling plant starts 16 px lower, hanging below its pipe.
        let y = if kind == CEILING_PIRANHA { y + TILE_PX } else { y };
        Self {
            kind,
            x: (x + PLANT_X) * SUB,
            y: y * SUB,
            vx: 0,
            vy: 0,
            state: EnemyState::Plant { phase: 0, timer: 0 },
            age: 0,
            grace: 0,
            tail_wait: 0,
            view: (true, true),
            rock: 0,
            rocked: false,
            slid: false,
            at_wall: false,
            turn_after: None,
            flipped: false,
            wall_hit: None,
            knockouts: 0,
            shattered: false,
            home_y: y,
            reach: if is_red_plant(kind) { RED_PLANT_REACH } else { PLANT_REACH },
            chomp: 0,
            looks_right: false,
            looks_up: false,
            spits_twice: false,
            spit: None,
            hops: 0,
            hop_timer: 0,
            wings: 0,
            wings_drawn: 0,
            was_para: false,
            floor: 0,
            floor_seen: 0,
            slope_drop: 0,
            grounded: false,
            turn_wait: 0,
            walk_acc: 0,
            walk_count: 0,
            phase: 0,
            facing_right: false,
            drift: 0,
            body: 0,
            dropped: None,
            emerging: 0,
            from_pipe: false,
            woke_stuck: false,
            slot: 0,
            wait: 0,
            thrown: None,
            through: 0,
            on_floor: false,
            hammer: None,
            id: next_id(),
            rand: 0,
            in_water: false,
            splash: None,
            thud: false,
            turn_px: [0; 2],
            trail: [(0, 0); SNAKE_TRAIL],
            drop_through: 0,
            frame_seen: 0,
            chain: Chomp::default(),
            thwomp: Thwomp::default(),
            ceiling: Ceiling::default(),
            boo: Boo::default(),
            sun: Sun::default(),
            whirl: Whirl::default(),
            drawn: None,
            shown: None,
            seen: None,
            start: (0, 0),
            fresh: false,
            idle: false,
            record: None,
            camera: (0, 0),
        }
    }

    pub fn is_plant(&self) -> bool {
        PIRANHA_TYPES.contains(&self.kind)
    }

    /// Piranha Plant drawn this frame: out of its pipe (main 0x08055C88 skips the draw in
    /// phase 0). Only the part above `home_y` shows: the ROM masks the rest with two OBJs
    /// (0x080A39EC) over the 32 px above the pipe top.
    pub fn plant_visible(&self) -> bool {
        matches!(self.state, EnemyState::Plant { phase: 1..=3, .. })
    }

    /// Hangs from a ceiling pipe (flags 0x0816E56E bit 0; +0x1A bit 7).
    pub fn is_ceiling_plant(&self) -> bool {
        self.kind == CEILING_PIRANHA
    }

    /// Spits fire (flags 0x0816E56E bit 7: 0xA4-0xA7).
    pub fn is_fire_plant(&self) -> bool {
        matches!(self.kind, FIRE_PIRANHA | RED_FIRE_PIRANHA)
    }

    pub fn is_koopa(&self) -> bool {
        matches!(self.kind, KOOPA | RED_KOOPA | PARATROOPA | RED_PARATROOPA | FLYING_PARATROOPA | BUZZY)
    }

    /// Can hurt, be stomped or be knocked out.
    /// Alive and something touches, shells and fire can reach (not a whirlwind: 0x08060870
    /// has no contact).
    fn reachable(&self) -> bool {
        self.alive() && self.kind != WHIRLWIND
    }

    fn alive(&self) -> bool {
        !matches!(self.state, EnemyState::Squished(_) | EnemyState::Dead | EnemyState::Puff(_) | EnemyState::Sinking(_))
    }

    /// A frame with the objects paused (0x03007848 + 0xBD1), for the kinds whose main does
    /// more than draw then: the Boo's 0x0804FC28 keeps counting the frames the player looks
    /// away (mGBA, 0x18E's transit pipe: it sets off as soon as he is out).
    pub(crate) fn pause(&mut self, player: &Player) {
        // 0x08052084 turns a ceiling Buzzy that last read a wall, every paused frame.
        if self.kind == CEILING_BUZZY && self.state == EnemyState::Walking && self.ceiling.wall && !self.fresh {
            self.vx = -self.vx;
        }
        // A new one's first frame (its init 0x0804381C) passes all the same.
        self.fresh = false;
        // 0x08043DC8: a carried shell stays in Mario's hands, its timer held.
        if matches!(self.state, EnemyState::Carried(_)) {
            self.hold(player);
        }
        if self.kind == BOO && self.state == EnemyState::Walking {
            self.step_boo(player, true);
        }
    }

    /// One frame. Returns false when the enemy should be removed.
    pub fn step(&mut self, level: &Level, player: &Player, frame: u32) -> bool {
        self.idle = std::mem::take(&mut self.fresh);
        self.seen = self.shown.map(|_| self.shown_at());
        self.start = (self.x, self.y);
        if self.idle {
            return true;
        }
        self.age = self.age.wrapping_add(1);
        self.view = (self.in_view(self.camera, true), self.in_view(self.camera, false));
        self.rock = self.rock.saturating_sub(1);
        self.rocked = self.rock & 1 != 0;
        let shell = matches!(self.state, EnemyState::Shell(_) | EnemyState::Kicked) && self.is_koopa();
        let walks = self.state == EnemyState::Walking && matches!(self.kind, WALKER | KOOPA | RED_KOOPA | BUZZY | PARATROOPA | BOO);
        self.drawn = if shell { Some(self.shown_at()) } else { walks.then(|| self.px()) };
        self.grace = self.grace.saturating_sub(1);
        self.tail_wait = self.tail_wait.saturating_sub(1);
        self.turn_wait = self.turn_wait.saturating_sub(1);
        self.slid &= self.state == EnemyState::Kicked;
        self.wall_hit = None;
        self.woke_stuck = false;
        self.spit = None;
        self.dropped = None;
        self.thrown = None;
        self.splash = None;
        self.thud = false;
        match self.state {
            EnemyState::Squished(t) => {
                self.state = EnemyState::Squished(t - 1);
                return t > 1;
            }
            EnemyState::Walking if self.kind == RED_KOOPA => self.walk_red(level),
            EnemyState::Walking if self.kind == RED_PARATROOPA => self.fly_up_and_down(),
            EnemyState::Walking if self.kind == FLYING_PARATROOPA => self.fly_to_and_fro(),
            EnemyState::Walking if self.kind == PARAGOOMBA => self.step_paragoomba(level, player),
            EnemyState::Walking if self.kind == MICRO_PARAGOOMBA => self.step_micro_paragoomba(level, player),
            EnemyState::Walking if self.kind == BOOMERANG_BRO => self.step_bro(level, player, frame),
            EnemyState::Walking if self.kind == HAMMER_BRO => self.step_hammer_bro(level, player, frame),
            EnemyState::Walking if self.kind == PILE_DRIVER => self.step_pile_driver(level, player),
            EnemyState::Walking if self.kind == GREEN_CHEEP => self.step_green_cheep(level, frame),
            EnemyState::Walking if self.kind == FIRE_SNAKE => self.step_fire_snake(level, player, frame),
            EnemyState::Walking if self.kind == CHAIN_CHOMP => self.step_chain_chomp(player),
            EnemyState::Walking if self.kind == CEILING_BUZZY => self.step_ceiling_buzzy(level, player, frame),
            EnemyState::Walking if self.kind == THWOMP => self.step_thwomp(level, player),
            EnemyState::Walking if self.kind == BOO => self.step_boo(player, false),
            EnemyState::Walking if self.kind == ANGRY_SUN => self.step_angry_sun(player, frame),
            EnemyState::Walking if self.kind == WHIRLWIND => return self.step_whirlwind(player, frame),
            // Main 0x08051A08 in any other state (knocked out: state 6) breaks it into four
            // pieces (0x080518F8 -> 0x080518A8, sound 0x5D) and frees the slot; the game
            // makes the pieces (`shattered`).
            EnemyState::Dead if self.kind == PILE_DRIVER => {
                self.shattered = true;
                return true;
            }
            EnemyState::Walking if self.kind == DRY_BONES => {
                // 0x0804F318: move and fall, reverse at walls; 0x0806ED1C sets the speed.
                let landed = self.move_and_turn(level);
                // 0x0806ED1C: the speed follows the facing (+0x1A bit 6).
                self.vx = if self.facing_right { WALK_SPEED } else { -WALK_SPEED };
                if landed {
                    self.body = (frame & DRY_BONES_FRAME_MASK != 0) as u8;
                }
            }
            EnemyState::Collapsed { step, timer } => self.step_collapsed(level, player, step, timer.saturating_sub(1)),
            // 0x08053704 with +0x1C: out of the pipe, across only, the walk cycle +1 a frame.
            // 0x0805440C: straight across (0x08049DE0), drawn behind for +0x23 frames.
            // The autoscroll's y step carries it (0x080542D4, `Game::step`).
            EnemyState::Walking if self.kind == crate::ship::BULLET_BILL => {
                self.emerging = self.emerging.saturating_sub(1);
                self.x += self.vx;
            }
            EnemyState::Walking if self.emerging > 0 => {
                self.emerging -= 1;
                self.x += self.vx;
                self.walk_count = self.walk_count.wrapping_add(1);
            }
            EnemyState::Walking => {
                // Main 0x08053704: speed 0x0816E586[direction, +2 if +0x3E < 0].
                self.vx = self.walk_speed();
                let wall = self.move_x(level);
                self.at_wall = wall;
                let landed = self.fall(level);
                if wall {
                    // With slopes the wall is only flagged; a Goomba (0x0816AAF7 bit 1)
                    // steps back out of it after the floor test, turning at most once
                    // every 0x10 frames (+0x27).
                    if level.has_slopes() && matches!(self.kind, WALKER | KOOPA | BUZZY) {
                        self.x -= self.vx;
                        if self.turn_wait == 0 {
                            self.turn_wait = TURN_WAIT;
                            self.vx = -self.vx;
                        }
                    } else {
                        self.vx = -self.vx;
                    }
                }
                if self.kind == PARATROOPA {
                    self.vy = if landed { HOP_SPEED } else { self.vy - HOP_LIFT };
                }
                self.floor_seen = self.floor;
                self.walk_cycle(landed);
                if let Some((right, follow)) = self.turn_after.take() {
                    self.face(right);
                    self.slope_drop = if follow { -self.slope_drop } else { self.slope_drop };
                }
            }
            EnemyState::Shell(t) => self.shell(level, player, t, frame),
            EnemyState::Carried(t) => self.carried(level, player, t, frame),
            EnemyState::Kicked => {
                // 0x08042FF0: the wall probe's cell is hit like a head hit (0x08042EF8 ->
                // 0x0809FC1C(4)), then the shell turns around.
                // 0x080441A4: 0x08049EC0 moves across and down, then the probes (the wall
                // one in slope tilesets at the new y, before the floor snaps it); on the
                // floor the speed byte is set to 0x0C every frame, so the shell leaves a
                // ledge already falling (0x0C + 3).
                if level.has_slopes() {
                    self.x += self.water_vx();
                    self.y += self.vy;
                    // 0x08046358: at speed 0 (a dropped ceiling Buzzy) the wall probe looks
                    // right and left in turn, by the frame counter's bit 0.
                    let right = self.vx > 0 || self.vx == 0 && frame & 1 != 0;
                    let mut wall = self.slope_wall(level, right);
                    // A wall on the first frame lifts it 3 px and all is probed again: a shell
                    // kicked at the foot of a slope's step gets over it.
                    if wall && !self.slid {
                        self.floor_bit(level);
                        self.y -= KICK_LIFT;
                        wall = self.slope_wall(level, right);
                    }
                    let landed = self.fall_moved(level);
                    if wall {
                        self.wall_hit = Some(self.wall_probe());
                    }
                    self.launch(player, landed);
                    if wall {
                        self.vx = -self.vx;
                        self.shatter_on_wall();
                    }
                } else {
                    let wall = self.move_x(level);
                    if wall {
                        self.wall_hit = Some(self.wall_probe());
                        self.vx = -self.vx;
                        self.shatter_on_wall();
                    }
                    if wall && !self.slid {
                        self.y -= KICK_LIFT;
                    }
                    let landed = self.fall(level);
                    self.launch(player, landed);
                }
                self.slid = true;
            }
            EnemyState::Dead => {
                // 0x08044DB8: moved, then the fall's 3.
                self.x += self.vx;
                self.y += self.vy;
                if level.has_slopes() {
                    self.fall_past_slopes(level);
                }
                self.vy = (self.vy + GRAVITY).min(MAX_FALL);
            }
            EnemyState::Plant { phase, timer } => self.step_plant(player, phase, timer.saturating_sub(1)),
            EnemyState::Puff(t) => {
                self.state = EnemyState::Puff(t - 1);
                return t > 1;
            }
            // 0x08042A7C: +0x31 + 1 (freed by 0x08049D4C the frame it was 0x90), speed y 4,
            // y += it (0x08049E80), drawn behind the tiles (+0x1A bit 4); 0x080437A8 frees
            // it off screen first (x more than 0x80 px left of the camera or past 0x16F).
            EnemyState::Sinking(n) => {
                let sx = self.px().0 - self.camera.0;
                if n == SINK_END || !(-0x80..=0x16F).contains(&sx) {
                    return false;
                }
                self.state = EnemyState::Sinking(n + 1);
                self.vy = SINK_SPEED;
                self.y += self.vy;
                return true;
            }
        }
        // The off-screen tests (`list_leaves`, `dead_gone`) come first, at y 0x200.
        self.px().1 < OFFSCREEN_DOWN.max(level.pixel_height()) + TILE_PX
    }

    /// Knocked out by an object of a higher slot, which runs before it: its own main moved it
    /// as such this frame already (state 6), not as what it was.
    fn step_as_hit(&mut self) {
        (self.x, self.y) = self.start;
        self.x += self.vx;
        self.y += self.vy;
        self.vy += GRAVITY;
    }

    /// Its type's box 0x08169F44[0x0816A516[type] & 0x3F]: x, width, y, height.
    fn object_box(&self) -> (i32, i32, i32, i32) {
        if self.is_plant() {
            let (dx, w, dy) = PLANT_BOX;
            return (dx, w, dy, if is_red_plant(self.kind) { RED_PLANT_BOX_H } else { PLANT_BOX_H });
        }
        match self.kind {
            PILE_DRIVER => PILE_DRIVER_BOX,
            ANGRY_SUN => SUN_BOX,
            THWOMP => THWOMP_BOX,
            k if is_bro(k) => BRO_BOX,
            _ => OBJECT_BOX,
        }
    }

    /// Notes this frame's draw for the next (`shown`): the walkers' mains draw before they move.
    pub fn note_draw(&mut self) {
        let at = if self.state == EnemyState::Walking { self.drawn } else { None };
        let (x, y) = at.unwrap_or(self.px());
        self.shown = Some(((x + self.rocked as i32, y), self.camera));
        if let EnemyState::Shell(t) | EnemyState::Carried(t) = self.state {
            self.set_rock(t);
        }
    }

    /// 0x08042A00, after a shell's draw.
    fn set_rock(&mut self, t: u8) {
        if t < SHELL_SLOW_TICKS && self.is_koopa() {
            self.rock = t & 7;
        }
    }

    /// The last frame's place on the screen, in this frame's level pixels.
    fn shown_at(&self) -> (i32, i32) {
        self.shown.map_or(self.px(), |((x, y), (cx, cy))| (x + self.camera.0 - cx, y + self.camera.1 - cy))
    }

    /// 0x08053704's speed 0x0816E586[direction, + 2 going up a slope (+0x3E < 0)].
    fn walk_speed(&self) -> i32 {
        self.vx.signum() * if self.floor_seen < 0 && self.kind != DRY_BONES { SLOPE_WALK_SPEED } else { WALK_SPEED }
    }

    /// The off-screen flags of 0x080481B4 (+0x1B, none set) and 0x08048138 (+0x14): `whole`, its
    /// two columns both on the screen, else at least one (0x0816A18E[type] = 0x14, Dry Bones
    /// 0x10).
    fn in_view(&self, camera: (i32, i32), whole: bool) -> bool {
        let (sx, sy) = (self.px().0 - camera.0, self.px().1 - camera.1);
        let rows = -0x30..if self.kind == DRY_BONES { 0xC0 } else { 0xB0 };
        rows.contains(&sy) && if whole { (0..0xE8).contains(&sx) } else { (-8..0xF0).contains(&sx) }
    }

    /// 0x08045ABC in a slope tileset for a knocked-out object: nothing lands it, but the slope
    /// follow (+0x33) still moves it down once (0x0804545C) and is set again over a slope.
    fn fall_past_slopes(&mut self, level: &Level) {
        if self.vy >= 0 {
            self.floor_bit(level);
        }
    }

    /// Turns a walker (0x0816A770[type] bit 0x10; +0x1A bit 6 is its facing).
    fn face(&mut self, right: bool) {
        match self.kind {
            WALKER | KOOPA | RED_KOOPA | BUZZY | PARATROOPA => self.vx = if right { self.vx.abs() } else { -self.vx.abs() },
            RED_PARATROOPA | FLYING_PARATROOPA | DRY_BONES => self.facing_right = right,
            _ => {}
        }
    }

    /// 0x08048D88: a walker that hurts the player turns toward him.
    pub fn turn_to(&mut self, player: &Player) {
        if self.state == EnemyState::Walking {
            self.face(toward(player, self.x) > 0);
        }
    }

    /// 0x08048D88: the player's speed byte is not 0 and has the shell's sign (0 counts as
    /// positive), and he walks after it: his side of it (0x08049F48) is not the one he heads for.
    fn runs_ahead_of(&self, player: &Player) -> bool {
        let speed = player.vx / 16;
        speed != 0 && (speed < 0) == (self.vx < 0) && (toward(player, self.x) < 0) != (speed < 0)
    }

    /// 0x08045ABC, rising: the head probe (x + 8, y) in a solid cell, or in slope tilesets in
    /// a top-solid one.
    fn under_ceiling(&self, level: &Level) -> bool {
        let (px, py) = self.px();
        let over = level.at(probe_col(px + SIZE / 2), py.div_euclid(TILE_PX));
        if level.has_slopes() { over != TileKind::Empty } else { over == TileKind::Solid }
    }

    /// Ceiling Buzzy main 0x08052084 (state 2, objects not paused): the picture from the frame
    /// counter, across (0x08049DE0), then the probes 0x08045DF4 as for a rising object: the
    /// ceiling at (x + 8, y), which in slope tilesets may be top-solid, and the wall. The first
    /// frame past a ceiling's end turns it and takes the step back; a second one in a row, or
    /// Mario below, drops it. It does not touch Mario: the main has no contact call.
    fn step_ceiling_buzzy(&mut self, level: &Level, player: &Player, frame: u32) {
        self.body = (frame >> 3 & 1) as u8;
        self.x += self.vx;
        let (px, py) = self.px();
        let ceiling = self.under_ceiling(level);
        let dx = if self.vx > 0 { WALL_PROBE.2 } else { WALL_PROBE.1 };
        self.ceiling.wall = level.at(probe_col(px + dx), (py + WALL_PROBE.0).div_euclid(TILE_PX)) == TileKind::Solid;
        self.ceiling.off = if ceiling { 0 } else { self.ceiling.off + 1 };
        if self.ceiling.off == 1 {
            self.vx = -self.vx;
            self.x += self.vx;
        }
        // 0x08049F48: the player's x less its own.
        let away = player.frame().0 * SUB + player.x.rem_euclid(SUB) - self.x;
        let near = (away.div_euclid(SUB) as u8).wrapping_add(CEILING_DROP) < 2 * CEILING_DROP;
        if self.ceiling.off >= 2 || near {
            // State 5 as a Buzzy (0x0816966C[0x68] = 0x70), still upside down (+0x1A bit 7),
            // the speed byte y at the probe's 0xFF.
            self.state = EnemyState::Kicked;
            self.kind = BUZZY;
            self.flipped = true;
            self.vx = 0;
            self.vy = -16;
        } else if self.ceiling.wall {
            self.vx = -self.vx;
        }
    }

    /// Pile Driver main 0x08051A08 (state 2, objects not paused): the hop count (+0x3A),
    /// then x += speed (0x08049DE0), y += speed (0x08049E80), its gravity, and the probes
    /// 0x08045DF4: a ceiling sets the speed byte to 1, the floor snaps it (0x08045384) and
    /// stops it across (playing sound 0x6B when the speed byte was above 0x1F), a wall
    /// turns it (0x0804A028).
    fn step_pile_driver(&mut self, level: &Level, player: &Player) {
        // +0x23 is counted down by the object loop before the main.
        self.hop_timer = self.hop_timer.saturating_sub(1);
        if self.wait == 0 {
            // 0x08049F48: (player x - x) >> 8, its low byte (0x03003AE3).
            let frame_x = player.frame().0 * SUB + player.x.rem_euclid(SUB);
            let dx = ((frame_x - self.x) >> 8) as u8;
            if self.hop_timer == 0 && dx.wrapping_add(PILE_DRIVER_REACH) < 2 * PILE_DRIVER_REACH {
                self.wait = PILE_DRIVER_WAIT;
            }
        } else {
            self.wait -= 1;
            if self.wait == 0 {
                self.vy = PILE_DRIVER_HOP;
                self.hop_timer = PILE_DRIVER_REST;
                self.vx = toward(player, self.x) * PILE_DRIVER_ACROSS;
            }
        }
        self.x += self.vx;
        self.y += self.vy;
        let v = (self.vy / 16) as i8;
        let v = if v >= PILE_DRIVER_MAX_FALL {
            PILE_DRIVER_MAX_FALL
        } else if v < 0 {
            v.wrapping_add((v.unsigned_abs() >> 4) as i8).wrapping_add(1)
        } else {
            v.wrapping_add(v >> 2).wrapping_add(1)
        };
        self.vy = v as i32 * 16;
        if self.vy < 0 && self.ceiling(level) {
            self.vy = 16;
        }
        let hard = (self.vy / 16) as i8 > PILE_DRIVER_THUD_SPEED;
        if self.land(level) {
            self.thud = hard;
            self.vx = 0;
        }
        let (px, py) = self.px();
        let dx = if self.vx > 0 { WALL_PROBE.2 } else { WALL_PROBE.1 };
        if self.vx != 0 && level.at(probe_col(px + dx), (py + WALL_PROBE.0).div_euclid(TILE_PX)) == TileKind::Solid {
            self.vx = -self.vx;
            self.facing_right = !self.facing_right;
        }
    }

    /// Green Cheep Cheep, main 0x0805455C: +0x3A +1 a frame (the swim cycle), the bob, then
    /// x and y by the speed (0x08049DE0, 0x08049E80). At either turn point 0x08054540 turns
    /// it (speed negated, two steps back across); elsewhere the probe 0x08045E00 runs (the
    /// Goomba's: wall point by last frame's floor bit, the floor snaps it, the water flag)
    /// and a wall (+0x13 bits 0-1) turns it the same way.
    fn step_green_cheep(&mut self, level: &Level, frame: u32) {
        self.walk_count = self.walk_count.wrapping_add(1);
        if frame & 7 == 0 {
            let i = (self.hops & 1) as usize;
            let v = ((self.vy / 16) as i8).wrapping_add(CHEEP_BOB[i]);
            self.vy = v as i32 * 16;
            if v == CHEEP_BOB_TURN[i] {
                self.hops = self.hops.wrapping_add(1);
            }
        }
        self.x += self.vx;
        self.y += self.vy;
        let turn = self.turn_px.contains(&((self.x >> 8) as u8)) || {
            let wall = self.vx != 0 && self.slope_wall(level, self.vx > 0);
            let probe = self.px();
            self.floor_bit(level);
            self.water(level, probe);
            wall
        };
        if turn {
            self.vx = -self.vx;
            self.x += 2 * self.vx;
        }
        // 0x0804A204 (in the draw): the facing follows the speed.
        if self.vx != 0 {
            self.facing_right = self.vx > 0;
        }
    }

    /// Fire Snake, main 0x080706E0 (state 2, objects not paused): the probe 0x08045E00 at
    /// the old position, the hop / fall 0x080705FC, then the trail 0x08070134.
    fn step_fire_snake(&mut self, level: &Level, player: &Player, frame: u32) {
        self.frame_seen = frame as u8;
        // The object loop 0x08044AF0 counts +0x23 and (state 2) +0x34 down before the main.
        self.hop_timer = self.hop_timer.saturating_sub(1);
        self.drop_through = self.drop_through.saturating_sub(1);
        // 0x08045E00 -> 0x08045ABC(obj, 6), falling only: the feet probe (x + 8, y + 16) in
        // a tile at least top-solid and, without slopes, 0x080453E8: y less than 6 px into
        // its tile. The snap (0x08045384) puts y on its tile plus 0xBD9 (the slope height;
        // 0 without slopes).
        let mut probe = *self;
        let floor = self.vy >= 0
            && if level.has_slopes() {
                probe.land(level)
            } else {
                let (px, py) = self.px();
                probe.y = py.div_euclid(TILE_PX) * TILE_PX * SUB;
                level.at((px + SIZE / 2).div_euclid(TILE_PX), (py + SIZE).div_euclid(TILE_PX)) != TileKind::Empty
                    && py.rem_euclid(TILE_PX) < SNAKE_FLOOR_DEPTH
            };
        if self.hop_timer == 0 {
            self.x += self.vx;
            self.y += self.vy;
            if ((self.vy / 16) as i8) < SNAKE_MAX_FALL {
                self.vy += 16;
            }
            if floor {
                if level.id == SNAKE_FLOOR_LEVEL && self.px().1 >= SNAKE_FLOOR_Y {
                    self.drop_through = 0;
                }
                if self.drop_through == 0 {
                    self.hop_timer = SNAKE_REST;
                    // 0x08045384: the tile's top plus the floor height 0xBD9.
                    self.y = (self.y & !0xFFF) + (probe.y & 0xFFF);
                    self.vy = 0;
                }
            }
        } else if self.hop_timer == 1 {
            self.vy = SNAKE_HOP[(self.rand & 1) as usize] as i32 * 16;
            let player_y = player.frame().1 * SUB + player.y.rem_euclid(SUB);
            if player_y >= self.y {
                self.drop_through = SNAKE_DROP[(self.rand & 7) as usize];
            }
            self.vx = toward(player, self.x) * WALK_SPEED;
        }
        self.trail.copy_within(0..SNAKE_TRAIL - 1, 1);
        let (x, y) = self.px();
        self.trail[0] = (x as i16, y as i16);
    }

    /// Thwomp, main 0x0806E8F0: draw (0x0806E6E4, with the dust while +0x24 runs), then
    /// (state 2, objects not paused) the contact 0x080493AC at the drawn place and phase
    /// 0x0816F458[+0x3A & 3]. +0x23 and +0x24 are counted down by the object loop first.
    fn step_thwomp(&mut self, level: &Level, player: &Player) {
        self.hop_timer = self.hop_timer.saturating_sub(1);
        let at = self.px();
        let t = &mut self.thwomp;
        t.dust = t.dust.saturating_sub(1);
        t.dust_drawn = t.dust;
        t.drawn = at;
        match self.phase {
            // 0x0806E804: whole on the screen (0x08049D00: +0x1B | +0x14 = 0) and the
            // player near (0x08049F48's low byte, 0x03003AE3): drop, speed 0.
            0 => {
                let frame_x = player.frame().0 * SUB + player.x.rem_euclid(SUB);
                let dx = ((frame_x - self.x) >> 8) as u8;
                if self.thwomp_on_screen() && dx.wrapping_add(THWOMP_REACH.0) < THWOMP_REACH.1 {
                    self.phase = 1;
                    self.vy = 0;
                }
            }
            // 0x0806E848: y += speed (0x08049E80), speed + 4 up to 0x70, the floor probe
            // (0x08045DF4); landed (+0x13 bit 2): snapped onto the tile (0x08045384),
            // shake 0x18, sound 0x6B, dust 0x0C, rest 0x40.
            1 => {
                self.y += self.vy;
                if self.vy < THWOMP_MAX_FALL * 16 {
                    self.vy += THWOMP_GRAVITY * 16;
                }
                let (px, py) = self.px();
                let (fx, fy) = (px + THWOMP_FEET.0, py + THWOMP_FEET.1);
                if level.at(fx.div_euclid(TILE_PX), fy.div_euclid(TILE_PX)) != TileKind::Empty {
                    self.y = (py & !(TILE_PX - 1)) * SUB;
                    self.vy = 0;
                    self.thud = true;
                    self.thwomp.dust = THWOMP_DUST;
                    self.hop_timer = THWOMP_REST;
                    self.phase = 2;
                }
            }
            // 0x0806E8C0: rested, back to phase 0 at its first height (y's low byte = +0x3B),
            // else 1 px up.
            _ => {
                if self.hop_timer == 0 {
                    if (self.y >> 8) as u8 == self.thwomp.home {
                        self.phase = 0;
                    } else {
                        self.vy = THWOMP_CLIMB * 16;
                        self.y += self.vy;
                    }
                }
            }
        }
    }

    /// No bit of the Thwomp's off-screen masks (+0x14 / +0x1B) set: every probe point's
    /// screen coordinate in 0..0xEF.
    fn thwomp_on_screen(&self) -> bool {
        let (x, y) = self.px();
        let (cx, cy) = self.camera;
        (0..THWOMP_MASK_COLUMNS).all(|k| ((x + 8 * k - cx) as u16) < 0xF0)
            && (1..=THWOMP_MASK_ROWS).all(|k| ((y - cy + 0x20 + 0x10 * k) as u16) < 0xF0)
    }

    /// The Thwomp's OAM entries, front first: the dust pieces (0x0806E5FC, slots 0x0C /
    /// 0x0E), then the body (0x08047340 and 0x0806E6E4's mirrored right column) at the
    /// drawn place, screen y + 1.
    pub fn thwomp_sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let t = &self.thwomp;
        let (sx, sy) = (t.drawn.0 - camera.0, t.drawn.1 - camera.1);
        let mut out = Vec::new();
        if !matches!(self.state, EnemyState::Walking | EnemyState::Dead) {
            return out;
        }
        if t.dust_drawn != 0 && ((sy + 0x18 + 0x30) as u16) < 0x100 {
            let i = (t.dust_drawn.min(0x0B) >> 2) as usize;
            for (side, x) in [sx - 9, sx - 9 + 0x1A].into_iter().enumerate() {
                if ((x + 0x30) as u16) <= 0x14F {
                    out.push(ObjSprite { x, y: sy + 0x18, tile: THWOMP_DUST_TILES[i], size: 1, pal: 0, prio: 1, hflip: THWOMP_DUST_FLIP[side][i], ..ObjSprite::default() });
                }
            }
        }
        if ((sx + 0x20) as u16) < 0x120 {
            let dead = self.state == EnemyState::Dead;
            for (row, &tile) in THWOMP_TILES.iter().enumerate() {
                let y = sy + 1 + 16 * row as i32;
                out.push(ObjSprite { x: sx, y, tile, size: 1, pal: THWOMP_PAL, prio: 1, vflip: dead, ..ObjSprite::default() });
                out.push(ObjSprite { x: sx + 16, y, tile, shape: 2, pal: THWOMP_PAL, prio: 1, hflip: true, vflip: dead, ..ObjSprite::default() });
            }
        }
        out
    }

    /// Boo, main 0x0804FC28 (state 2): 0x0804F354 counts the frames the player looks away
    /// (+0x3A, reset while he faces it); from 0x14 on, and unless it shares his pixel
    /// column, the speeds head for 0x0816E40F[side] (0x08049F48's side; up when it is at
    /// least 16 px below him, 0x0804A3D8) by 0x0816E411, it faces 0x0816E413[side] and moves
    /// (0x08049DE0, 0x08049EA0). Else both speeds are 0. Then the contact (0x08048AC4: a
    /// touch hurts, 0x0804A5F4), the draw and the trail (0x08046970).
    ///
    /// `paused` (0xBD1): the count and the trail go on, a Boo on the move holds still.
    fn step_boo(&mut self, player: &Player, paused: bool) {
        let (fx, fy) = player.frame();
        let (rx, ry) = (fx * SUB + player.x.rem_euclid(SUB), fy * SUB + player.y.rem_euclid(SUB));
        // 0x0804A3AC: +0x40 when (its x - his) >> 8 < 1.
        let left_of = (self.x - rx) >> 8 < 1;
        let looks_away = left_of != player.facing_left;
        let old = if looks_away { self.boo.stare } else { 0 };
        if old < BOO_STARE {
            self.boo.stare = old + 1;
        }
        let moving = old >= BOO_STARE && self.x >> 8 != rx >> 8;
        self.boo.started = moving && !self.boo.moving && !paused;
        if !paused || !moving {
            self.boo.moving = moving;
        }
        if moving && paused {
            // 0x0804FC28 only draws; the speeds stay.
        } else if moving {
            let approach = |v: i32, plus: bool| {
                let target = if plus { BOO_SPEED * 16 } else { -BOO_SPEED * 16 };
                if v == target { v } else if plus { v + 16 } else { v - 16 }
            };
            let right = toward(player, self.x) > 0;
            self.vx = approach(self.vx, right);
            self.facing_right = right;
            // In 0x18F he is a pixel off on the frames the room moves (`Player::room_step`;
            // mGBA: the Boo turns up at 0x18F of his 0x181 when the ceiling comes down one).
            let steps = ((self.y - ry - player.room_step * SUB) >> 10) as u8;
            let rise = (steps.wrapping_sub(BOO_RISE_STEPS) as i8) >= 0;
            self.vy = approach(self.vy, !rise);
            self.x += self.vx;
            self.y += self.vy;
        } else {
            self.vx = 0;
            self.vy = 0;
        }
        // 0x08047400 draws, then 0x08046970 moves the trail on and 0x08046C04 draws again.
        let at = self.px();
        let b = &mut self.boo;
        b.drawn[0] = (b.trail, b.trail_count);
        if (b.trail_count.wrapping_sub(1) as i8) < 1 {
            b.trail = [at, b.trail[0]];
            b.trail_count = BOO_TRAIL_EVERY;
        } else {
            b.trail_count -= 1;
        }
        b.drawn[1] = (b.trail, b.trail_count);
    }

    /// The Boo's OAM entries (0x08046C04, twice a frame: 0x08046AD0 for the body, then
    /// 0x08046B2C's trail points while it moves, skipped by +0x4E: the first at 2 and 5,
    /// the second at 1 and 3), each through 0x080469CC: screen x + 0x10 below 0x100, y +
    /// 0x10 below 0xB0, OBJ y = screen y + 1.
    pub fn boo_sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let mut out = Vec::new();
        let dead = match self.state {
            EnemyState::Walking => false,
            EnemyState::Dead => true,
            _ => return out,
        };
        let moving = self.boo.moving && !dead;
        let hflip = self.facing_right && !dead;
        let mut put = |(x, y): (i32, i32), tile: u16| {
            let (sx, sy) = (x - camera.0, y - camera.1);
            if ((sx + 0x10) as u16) < 0x100 && ((sy + 0x10) as u16) < 0xB0 {
                out.push(ObjSprite { x: sx, y: sy + 1, tile, size: 1, pal: BOO_PAL, prio: 1, hflip, vflip: dead, ..ObjSprite::default() });
            }
        };
        for (trail, count) in self.boo.drawn {
            put(self.px(), BOO_TILES[moving as usize]);
            if moving {
                if !matches!(count, 2 | 5) {
                    put(trail[0], BOO_TRAIL_TILE);
                }
                if !matches!(count, 1 | 3) {
                    put(trail[1], BOO_TRAIL_TILE);
                }
            }
        }
        out
    }

    /// Chain Chomp, main 0x08071600 (state 2, objects not paused): the facing from the
    /// speed (0x0804A204), +0x3C + 1, +0x3B + 1, then the phase 0x0816F590[+0x3A].
    fn step_chain_chomp(&mut self, player: &Player) {
        // +0x23 is counted down by the object loop before the main.
        self.hop_timer = self.hop_timer.saturating_sub(1);
        let at = (self.x >> 8, self.y >> 8);
        let c = &mut self.chain;
        c.drawn = ChompDrawn { at, frame: c.frame, flip: self.facing_right, links: c.links };
        if self.vx != 0 {
            self.facing_right = self.vx > 0;
        }
        c.count = c.count.wrapping_add(1);
        c.anim = c.anim.wrapping_add(1);
        c.frame = c.anim >> 3 & 1;
        // 0x08049F48: the player's pixel x minus ours, low byte (0x03003AE3).
        let frame_x = player.frame().0 * SUB + player.x.rem_euclid(SUB);
        let dx = ((frame_x - self.x) >> 8) as u8 as i8;
        match self.chain.phase {
            0 => self.chomp_set_up(dx),
            1 => self.chomp_lunge(),
            _ => self.chomp_bounce(dx),
        }
    }

    /// Angry Sun, main 0x080564BC (state 2, objects not paused): it rides the camera's x
    /// step (0x03003877), is drawn (0x08055F78), takes frame 1 while 0x03003AE8 & 0xC,
    /// else 0, then runs phase 0x0816E63C[+0x35]. +0x23 is counted down by the object loop.
    fn step_angry_sun(&mut self, player: &Player, frame: u32) {
        self.hop_timer = self.hop_timer.saturating_sub(1);
        let cam = self.camera.0;
        let step = self.sun.last_camera.map_or(0, |c| cam - c) as i8;
        self.sun.last_camera = Some(cam);
        self.x += step as i32 * SUB;
        self.sun.drawn = (self.x >> 8, self.y >> 8, self.sun.frame, self.sun.phase);
        self.sun.frame = (frame & 0xC != 0) as u8;
        let mut vx = (self.vx / 16) as i8;
        let mut vy = (self.vy / 16) as i8;
        match self.sun.phase {
            0 => {
                // 0x08056324.
                self.sun.frame = 0;
                if self.x > SUN_WAKE_X {
                    self.sun_circle_start(&mut vx, &mut vy);
                }
            }
            1 | 4 => {
                // 0x08056344 / 0x08056438.
                self.sun_circle(&mut vx, &mut vy);
                if self.hop_timer == 0 {
                    self.sun.phase += 1;
                    vy = SUN_DIVE_VY;
                    vx = if self.sun.phase == 2 { SUN_DIVE_VX } else { -SUN_DIVE_VX };
                    self.hop_timer = SUN_PAUSE;
                }
            }
            2 | 5 => {
                // 0x08056374: still for the pause.
                if self.hop_timer == 0 {
                    self.sun.phase += 1;
                    self.hop_timer = SUN_STEER;
                    self.sun.steer = 0;
                }
            }
            _ => {
                // 0x0805639C / 0x08056468: the swoop, down and back up to y low byte 0x10.
                let left = self.sun.phase == 6;
                self.x += vx as i32 * 16;
                self.y += vy as i32 * 16;
                self.sun_swoop(&mut vx, &mut vy, left, player, frame);
                if (self.y >> 8) & 0xFF < 0x10 {
                    self.y = (self.y & !0xFFFF) | 0x1000;
                    self.x = (cam + SUN_BACK_X[left as usize]) * SUB;
                    if left {
                        self.sun_circle_start(&mut vx, &mut vy);
                    } else {
                        self.sun.phase += 1;
                        self.sun.turn_x = 1;
                        self.sun.turn_y = 1;
                        vx = 0;
                        vy = SUN_CIRCLE_VY;
                        self.hop_timer = SUN_CIRCLE[(self.rand & 3) as usize];
                    }
                }
            }
        }
        self.vx = vx as i32 * 16;
        self.vy = vy as i32 * 16;
        if self.vx != 0 {
            self.facing_right = self.vx > 0;
        }
    }

    /// Whirlwind, main 0x08060870 (objects not paused): x by its speed; at the end of its
    /// life it is gone (0x08049D4C); else the life runs down on even frames, the spin turns,
    /// the pieces are placed (0x08060B2C) and the wind blows. Returns false when gone.
    fn step_whirlwind(&mut self, player: &Player, frame: u32) -> bool {
        self.x += self.vx;
        let w = &mut self.whirl;
        w.wind = None;
        if w.life == 0 {
            return false;
        }
        let f = frame as u8;
        w.frame = f;
        let life = w.life;
        if f & 1 == 0 {
            w.life -= 1;
        }
        w.spin = if life < 0x40 { WIND_SPIN_END } else { WIND_SPIN[(f >> 4 & 7) as usize] };
        w.angle = w.angle.wrapping_add(w.spin);
        let wide = WIND_RISE_HALF[(f >> 3 & 1) as usize] == 1;
        let mut a = w.angle;
        for i in (0..8).rev() {
            a = a.wrapping_add(WIND_STEP[i]);
            // Mirrored in the odd quarters (the decompiled `^ 0xFF`; its `== 0x10` case
            // never comes up).
            let k = a & 0xF;
            let (kx, ky) = if a & 0x10 != 0 { (!k & 0xF, k) } else { (k, !k & 0xF) };
            let mut dx = WIND_RADIUS[i][kx as usize] as i8;
            let r = WIND_RADIUS[i][ky as usize];
            let mut dy = (if wide { r >> 2 } else { r >> 3 }) as i8;
            let q = a & 0x30;
            if q == 0x10 || q == 0x20 {
                dx = -dx;
            }
            if q == 0x20 || q == 0x30 {
                dy = -dy;
            }
            w.pieces[i] = (dx, dy, a);
        }
        self.wind_blow(player);
        true
    }

    /// The wind of 0x08060870 (the player not dying, `Game` checks).
    fn wind_blow(&mut self, player: &Player) {
        // Not while the player is dying (the level stops) or behind the scenery (+0x55); a
        // Tanooki statue (+0x52) is let go (+0x3C = 0, the spin 0).
        if player.hidden {
            return;
        }
        if player.statue != 0 {
            self.whirl.holding = false;
            return;
        }
        // The player's position now: in a level the whirlwind comes with the camera, which
        // leads the ROM's by the player's frame, so it lines up with the port's position
        // (checked in mGBA, 0x59: a run past it, x and y to the subpixel).
        let (fx, fy) = player.frame();
        let (px, py) = (fx * SUB + player.x.rem_euclid(SUB), fy * SUB + player.y.rem_euclid(SUB));
        let fy = py >> 8;
        let dy = ((self.y - py) >> 8) as i16;
        if (dy as u16).wrapping_add(0x70) >= 0x90 {
            return;
        }
        let dx = ((px - self.x) >> 8) as i16;
        let left = dx < 0;
        let mut wind = Wind::default();
        let w = &mut self.whirl;
        if !w.holding {
            let mut d = dx as u8;
            if left {
                d = d.wrapping_neg();
            }
            if d < 0x10 && self.y + 0x5000 <= py {
                w.holding = true;
                w.hold_vy = WIND_LIFT;
                wind.caught = true;
                wind.vy = Some(WIND_LIFT);
            }
            let pull = WIND_PULL[(d >> 5) as usize];
            wind.push = if left { pull } else { -pull };
            if d < 0x10 {
                // The y byte after the catch's 2 px.
                let y = if wind.caught { fy - 2 } else { fy };
                let i = ((y as u8) as i32 - (((self.y >> 8) - 0x20) as u8) as i32) >> 4;
                wind.updraft = WIND_UPDRAFT.get(i as usize).copied().unwrap_or(0);
            }
        } else {
            let below = self.y + 0x1000 <= py;
            if w.hold_vy != WIND_HOLD[below as usize] {
                w.hold_vy = w.hold_vy.wrapping_add(WIND_HOLD_STEP[below as usize]);
            }
            wind.vy = Some(w.hold_vy);
            wind.hold = true;
            wind.push = WIND_HOLD_PUSH[left as usize];
        }
        w.wind = Some(wind);
    }

    /// The OBJ entries of a whirlwind's pieces (0x08060BDC) at the camera `camera`.
    pub fn whirlwind_sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let w = &self.whirl;
        if self.state != EnemyState::Walking || w.spin == 0 {
            return Vec::new();
        }
        let (sx, sy) = ((self.x >> 8) - camera.0, (self.y >> 8) - camera.1);
        let f = w.frame;
        let m = WIND_MASK[(w.spin >> 1 & 7) as usize];
        let mut out = Vec::new();
        for (i, &(dx, dy, a)) in w.pieces.iter().enumerate() {
            if m & f != m & i as u8 {
                continue;
            }
            let y = (WIND_PIECE_Y[i] + (f & 0xF) as i32 + sy + dy as u8 as i32) as u16;
            if y >= 0xC0 {
                continue;
            }
            let x = dx as i32 + (sx as u16) as i32 + WIND_WOBBLE[(i + (f >> 3 & 7) as usize) & 0xF];
            if ((x + 8) as u16) >= 0xF8 {
                continue;
            }
            let pal = if a & 0x3F > 0x1F { 1 } else { 3 };
            out.push(ObjSprite { x: x & 0x1FF, y: ((y as u8) as i32 + 8) & 0xFF, tile: WIND_TILE, pal, prio: 1, ..ObjSprite::default() });
        }
        out
    }

    /// 0x08056118: circling from the left (phase 1).
    fn sun_circle_start(&mut self, vx: &mut i8, vy: &mut i8) {
        self.sun.phase = 1;
        self.sun.turn_y = 1;
        self.sun.turn_x = 0;
        *vx = 0;
        *vy = SUN_CIRCLE_VY;
        self.hop_timer = SUN_CIRCLE[(self.rand & 3) as usize];
    }

    /// 0x080562A0: move, then each speed steps toward its turn point.
    fn sun_circle(&mut self, vx: &mut i8, vy: &mut i8) {
        self.x += *vx as i32 * 16;
        self.y += *vy as i32 * 16;
        for (v, turn) in [(vx, &mut self.sun.turn_x), (vy, &mut self.sun.turn_y)] {
            let mut i = (*turn & 1) as usize;
            if *v == SUN_TURN[i] {
                *turn = turn.wrapping_add(1);
                i += 1;
            }
            *v = v.wrapping_add(SUN_ACCEL[i]);
        }
    }

    /// 0x08056174: the swoop's speeds. Fast (y speed outside -0x2E..0x2D) it brakes by 2
    /// with x 0x0F; then it steers by the player's speed at that point (+0x1E): standing
    /// still (speed -8..7), x 0x13 and 0x15 near the top; with the player running its way, x
    /// 0x1B / 0x19, against, 0x0B / 0x11; y slows by 1 a frame (every other frame within
    /// -8..7). Mirrored when swooping left.
    fn sun_swoop(&mut self, vx: &mut i8, vy: &mut i8, left: bool, player: &Player, frame: u32) {
        let odd = frame & 1 != 0;
        let mut speed: i8 = 0x13;
        if (*vy as u8).wrapping_add(0x2E) < 0x5C {
            if self.sun.steer == 0 {
                let pvx = (player.vx / 16) as i8;
                self.sun.steer = if ((pvx as i16 + 8) as u16) < 0x10 {
                    1
                } else if pvx < 1 {
                    3
                } else {
                    2
                };
            }
            let near_top = (*vy as u8).wrapping_add(8) < 0x10;
            if self.sun.steer == 1 {
                if !near_top {
                    *vy = vy.wrapping_sub(1);
                } else {
                    if odd {
                        *vy = vy.wrapping_sub(1);
                    }
                    speed = 0x15;
                }
            } else {
                let mut with = if self.sun.steer == 2 { *vy <= 0 } else { *vy > 0 };
                if *vx < 0 {
                    with = !with;
                }
                if near_top {
                    if odd {
                        *vy = vy.wrapping_sub(1);
                    }
                    speed = if with { 0x19 } else { 0x11 };
                } else {
                    *vy = vy.wrapping_sub(1);
                    speed = if with { 0x1B } else { 0x0B };
                }
            }
        } else {
            *vy = vy.wrapping_sub(2);
            speed = 0x0F;
        }
        *vx = if left { -speed } else { speed };
    }

    /// The OBJ entries of an Angry Sun's draw 0x08055F78 at the camera `camera`: shown
    /// while its screen x + 0x20 <= 0x10F and screen y + 0x20 < 0xC0.
    pub fn angry_sun_sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let (x, y, frame, phase) = match self.state {
            EnemyState::Walking => self.sun.drawn,
            EnemyState::Dead => (self.x >> 8, self.y >> 8, 1, self.sun.phase),
            _ => return Vec::new(),
        };
        let (sx, sy) = (x - camera.0, y - camera.1);
        if ((sx + 0x20) as u16) > 0x10F || ((sy + 0x20) as u16) >= 0xC0 {
            return Vec::new();
        }
        let prio = if phase == 0 { 2 } else { 1 };
        let mut out = Vec::new();
        if self.state == EnemyState::Dead {
            out.push(ObjSprite { x: sx + 8, y: sy + 8, tile: SUN_KO_TILE, shape: 0, size: 1, pal: SUN_PAL, prio, vflip: true, ..ObjSprite::default() });
        }
        out.push(ObjSprite { x: sx, y: sy, tile: SUN_TILES[frame as usize & 1], shape: 0, size: 2, pal: SUN_PAL, prio, ..ObjSprite::default() });
        out
    }

    /// The OBJ entries of a Chain Chomp's draw 0x08071050 at the camera `camera` on frame
    /// `frame` (0x03003CF6): the head (generic 0x080484D4: two 8x16 OBJs at (x, y + 1),
    /// tiles 0x90 0x91 / 0x92 0x93 by +0x17, swapped and h-flipped facing right; palette
    /// 0x0816A770[0x89] & 7 = 5, priority 1), then the links (0x08070F60, while the head's
    /// y - camera + 0x40 < 0x100): an 8x16 OBJ (shape 2, size left 0) at (link + 4), tile
    /// 0x96, priority 1, palette 5 or, from +0x1C = 0x2F on, (0x03003CF6 >> 1) & 3; each
    /// one OAM entry lower than the last, so the one at the post is in front.
    pub fn chain_chomp_sprites(&self, camera: (i32, i32), frame: u32) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let d = &self.chain.drawn;
        let (sx, sy) = (d.at.0 - camera.0, d.at.1 - camera.1);
        let dead = self.state == EnemyState::Dead;
        if !matches!(self.state, EnemyState::Walking | EnemyState::Dead) || !(-0x20..0x100).contains(&sx) {
            return Vec::new();
        }
        let obj = |x: i32, y: i32, tile: u16, pal: u8, hflip: bool| ObjSprite { x, y, tile, shape: 2, pal, prio: 1, hflip, vflip: dead, ..ObjSprite::default() };
        let tile = CHOMP_HEAD + 2 * d.frame as u16;
        let (left, right) = if d.flip { (tile + 1, tile) } else { (tile, tile + 1) };
        let mut out = vec![obj(sx, sy + 1, left, CHOMP_PAL, d.flip), obj(sx + 8, sy + 1, right, CHOMP_PAL, d.flip)];
        if ((sy + 0x40) as u16) < 0x100 && !dead {
            let pal = if self.chain.lunges < CHOMP_FLASH { CHOMP_PAL } else { (frame >> 1 & 3) as u8 };
            out.extend(d.links.iter().rev().map(|&(x, y)| (x as i32 + 4 - camera.0, y as i32 + 4 - camera.1)).filter(|&(_, y)| {
                ((y + 0x20) as u16) < 0xE0
            }).map(|(x, y)| obj(x, y, CHOMP_LINK_TILE, pal, false)));
        }
        out
    }

    /// 0x080710F8.
    fn chomp_set_up(&mut self, dx: i8) {
        if self.hop_timer != 0 {
            return;
        }
        let d = dx.unsigned_abs();
        let i = if d < 0x40 { d >> 4 } else { self.rand & 3 } as usize;
        let c = &mut self.chain;
        c.spacing = i as u8;
        self.vy = CHOMP_LUNGE_VY[i] as i32 * 16;
        self.vx = if dx < 0 { -(CHOMP_LUNGE_VX[i] as i32) } else { CHOMP_LUNGE_VX[i] as i32 } * 16;
        self.hop_timer = CHOMP_LUNGE_TIME;
        c.phase += 1;
        c.lunges = c.lunges.wrapping_add(1);
        // At CHOMP_LOOSE 0x08070BF8 would turn it into type 0x4F (not ported).
        let _ = CHOMP_LOOSE;
    }

    /// 0x08071340: lunging while inside its box; when the time is up, back toward the post.
    fn chomp_lunge(&mut self) {
        let post = self.chain.post;
        if self.hop_timer == 0 {
            self.hop_timer = (self.rand & 0x3F) | 0x20;
            self.chain.phase += 1;
            self.vy = 0;
            self.vx = if self.px().0 < post.0 { 8 * 16 } else { -8 * 16 };
            return;
        }
        // (x << 8) >> 16: the pixel x as a signed 16-bit value.
        let x = self.px().0 as i16 as i32;
        if (post.0 - CHOMP_REACH..post.0 + CHOMP_REACH).contains(&x) && (post.1 - CHOMP_RISE) - self.px().1 < 0 {
            self.chomp_move();
        }
        // 0x0807120C: the links evenly between the Chomp and the post.
        let c = &mut self.chain;
        c.anim = c.anim.wrapping_add(2);
        let (x, y) = (self.x >> 8, self.y >> 8);
        let sx = chomp_div((post.0 as u8).wrapping_sub(x as u8) as i8, 4) as i32;
        let sy = chomp_div((post.1 as u8).wrapping_sub(y as u8) as i8, 5) as i32;
        for (k, l) in c.links.iter_mut().enumerate() {
            let k = k as i32 + 1;
            *l = ((x as i16).wrapping_add((sx * k) as i16), (y as i16).wrapping_add((sy * k) as i16));
        }
    }

    /// 0x080713F0: bouncing about the post; back to a lunge once the time is up with the
    /// player within 0x60 px.
    fn chomp_bounce(&mut self, dx: i8) {
        let near = (dx as u8).wrapping_add(0x60) < 0xC0;
        if near {
            self.chain.anim = self.chain.anim.wrapping_add(1);
            if self.hop_timer == 0 {
                self.chain.phase = 0;
                self.chain.settled = false;
                return;
            }
        }
        let near = near as usize;
        self.chomp_move();
        self.vy = ((self.vy / 16) as i8).wrapping_add(CHOMP_GRAVITY) as i32 * 16;
        let post = self.chain.post;
        let post_y = post.1 as u8;
        if self.chain.settled {
            for l in &mut self.chain.links {
                if (l.1 as u8) < post_y {
                    l.1 += 2;
                }
            }
        }
        if post_y > (self.y >> 8) as u8 {
            return;
        }
        self.chain.settled = true;
        let v = (self.vy / 16) as i8 as u8;
        // 0x08045384: on its tile (0xBD9 is 0 off slopes), speed 0.
        self.y &= !0xFFF;
        self.vy = 0;
        if v > CHOMP_BOUNCE_FROM {
            self.vy = CHOMP_BOUNCE as i32 * 16;
            self.chain.count = 0;
        }
        self.chain.spacing = if near == 0 { 3 } else { 0 };
        let slide = CHOMP_SLIDE[near] as i32 * 16;
        let x = self.px().0 as i16 as i32;
        if CHOMP_TURN_MASK[near] & self.chain.count == 0 {
            self.vx = if post.0 < x { -slide } else { slide };
        }
        if self.rand & 0xD5 == 0 {
            self.vx = 0;
        }
        // +0x1A bit 6 (last frame's facing): turned back at the box's edges.
        if !self.facing_right {
            if x < post.0 + CHOMP_REACH {
                return;
            }
            self.vx = -slide;
        } else {
            if post.0 - CHOMP_REACH <= x {
                return;
            }
            self.vx = slide;
        }
        self.chomp_move();
    }

    /// 0x08070CC0: y then x by the speeds; each link follows the one ahead once more than
    /// 0x0816F580 / 0x0816F57C[+0x3E] px behind it, by this frame's pixel step.
    fn chomp_move(&mut self) {
        let (oy, ox) = (self.y >> 8, self.x >> 8);
        self.y += self.vy;
        let dy = (self.y >> 8) - oy;
        self.x += self.vx;
        let dx = (self.x >> 8) - ox;
        let i = self.chain.spacing as usize & 3;
        let (head_x, head_y) = (self.x >> 8, self.y >> 8);
        let links = &mut self.chain.links;
        let drag = |links: &mut [(i16, i16); 4], head: i32, back: bool, gap: i32, step: i32, get: fn(&mut (i16, i16)) -> &mut i16| {
            let mut ahead = head;
            for l in links.iter_mut() {
                let v = get(l);
                let follow = if back { ahead <= *v as i32 - gap } else { *v as i32 + gap < ahead };
                if !follow {
                    return;
                }
                *v = v.wrapping_add(step as i16);
                ahead = *v as i32;
            }
        };
        drag(links, head_x, self.vx < 0, CHOMP_LINK_X[i], dx, |l| &mut l.0);
        drag(links, head_y, self.vy < 0, CHOMP_LINK_Y[i], dy, |l| &mut l.1);
    }

    /// The sparks of a Fire Snake: their top-left in px, nearest the head first.
    pub fn snake_sparks(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (0..SNAKE_SPARKS).map(|k| {
            let (x, y) = self.trail[6 + 8 * k];
            (x as i32 + 4, y as i32)
        })
    }

    /// The OBJ entries of a Fire Snake (head 0x08047400, sparks 0x0806FDC8) at the camera
    /// `camera` on frame `frame` (0x03003CF6).
    pub fn fire_snake_sprites(&self, camera: (i32, i32), frame: u32) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let (x, y) = self.px();
        let (sx, sy) = (x - camera.0, y - camera.1);
        if !matches!(self.state, EnemyState::Walking | EnemyState::Dead) || !(-0x20..0x100).contains(&sx) {
            return Vec::new();
        }
        let step = (frame >> 1) & 3;
        let (tile, flip) = (SNAKE_HEAD[(step & 1) as usize], step >= 2);
        let dead = self.state == EnemyState::Dead;
        let obj = |x: i32, y: i32, tile: u16| ObjSprite { x, y, tile, shape: 2, pal: SNAKE_PAL, prio: 1, hflip: flip, vflip: dead, ..ObjSprite::default() };
        let (left, right) = if flip { (tile + 1, tile) } else { (tile, tile + 1) };
        let mut out = vec![obj(sx, sy + 1, left), obj(sx + 8, sy + 1, right)];
        if !dead {
            out.extend(self.snake_sparks().map(|(x, y)| (x - camera.0, y - camera.1)).filter(|&(x, y)| {
                ((x + 0x10) as u16) < 0x100 && ((y + 0x10) as u16) < 0xB0
            }).map(|(x, y)| obj(x, y, SNAKE_SPARK_TILE)));
        }
        out
    }

    /// A spark touching the player this frame (0x0806FCD8).
    fn spark_hits(&self, player: &Player) -> bool {
        if player.star != 0 {
            return false;
        }
        let (fx, fy) = player.frame();
        let big = !player.small_box() as usize;
        self.snake_sparks().enumerate().any(|(i, (x, y))| {
            // Drawn (and tested) from the 4th spark back: spark number 4 - i.
            (SNAKE_SPARKS - i + self.frame_seen as usize) & 1 == 0
                && ((x + 8 - fx) as u16) < 0x10
                && ((y - fy + 8 - SNAKE_SPARK_DY[big]) as u16 as i32) < SNAKE_SPARK_H[big]
        })
    }

    /// The OBJ entries of a Green Cheep Cheep's draw (0x080544B8), at the camera `camera`.
    pub fn green_cheep_sprites(&self, camera: (i32, i32)) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let (x, y) = self.px();
        let (sx, sy) = (x - camera.0, y - camera.1);
        if !matches!(self.state, EnemyState::Walking | EnemyState::Dead) || !(-0x20..0x100).contains(&sx) {
            return Vec::new();
        }
        let tail = CHEEP_TAIL[(self.walk_count >> 3 & 1) as usize];
        let (left, right) = if self.facing_right { (tail, CHEEP_HEAD) } else { (CHEEP_HEAD, tail) };
        let tall = |x: i32, tile: u16| ObjSprite {
            x,
            y: sy + 1,
            tile,
            shape: 2,
            pal: CHEEP_PAL,
            prio: 1,
            hflip: self.facing_right,
            vflip: self.state == EnemyState::Dead,
            ..ObjSprite::default()
        };
        vec![tall(sx, left), tall(sx + 8, right)]
    }

    /// The OBJ entries of a Pile Driver's draw (0x08051904), at the camera `camera`; brick
    /// first (the lower OAM entries, in front).
    pub fn pile_driver_sprites(&self, camera: (i32, i32), frame: u32) -> Vec<crate::obj::ObjSprite> {
        use crate::obj::ObjSprite;
        let (x, y) = self.px();
        let (sx, sy) = (x - camera.0, y - camera.1);
        // 0x0804821C: only while x + 0x20 is on the 0x120 px band.
        if self.state != EnemyState::Walking || !(-0x20..0x100).contains(&sx) {
            return Vec::new();
        }
        let lift = if self.vy < 0 {
            Some(PILE_DRIVER_RISING_LIFT)
        } else if self.wait != 0 {
            Some(PILE_DRIVER_LIFT[(self.wait >> 3) as usize])
        } else {
            None
        };
        let tall = |x: i32, tile: u16| ObjSprite { x, y: sy + 1 - lift.unwrap_or(0), tile, shape: 2, prio: 1, ..ObjSprite::default() };
        let mut out = vec![tall(sx, PILE_DRIVER_TILES[0]), tall(sx + 8, PILE_DRIVER_TILES[1])];
        if lift.is_some() {
            out.push(ObjSprite {
                x: sx + 4,
                y: sy + 7,
                tile: PILE_DRIVER_GOOMBA_TILE,
                pal: 1,
                prio: 1,
                hflip: frame & 0x10 != 0,
                ..ObjSprite::default()
            });
        }
        out
    }

    /// 0x0806ED9C: the heap of bones, then up again facing the player.
    fn step_collapsed(&mut self, level: &Level, player: &Player, step: u8, timer: u8) {
        self.move_and_turn(level);
        self.state = EnemyState::Collapsed { step, timer };
        if timer != 0 {
            return;
        }
        let step = step - 1;
        if step == 0 {
            // 0x0804A3AC: right when the player is at or right of it. The speed follows
            // after next frame's move (0x0806ED1C).
            self.facing_right = player.x - self.x >= -(SUB - 1);
            self.state = EnemyState::Walking;
            return;
        }
        self.body = DRY_BONES_COLLAPSE_FRAMES[step as usize];
        self.state = EnemyState::Collapsed { step, timer: DRY_BONES_COLLAPSE_TIMES[step as usize] };
    }

    /// 0x0804F318 (flat tilesets): move across and down (0x08049EC0), then the probes of
    /// 0x08046358 at the new position: a solid wall probe (class 8: dy 9, dx 0 moving left /
    /// 15 moving right) reverses the speed without pushing the object out. Returns whether
    /// it stands on the ground.
    fn move_and_turn(&mut self, level: &Level) -> bool {
        self.at_wall = false;
        self.x += self.vx;
        let landed = self.fall(level);
        let (px, py) = self.px();
        let dx = if self.vx > 0 { WALL_PROBE.2 } else { WALL_PROBE.1 };
        if self.vx != 0 && level.at(probe_col(px + dx), (py + WALL_PROBE.0).div_euclid(TILE_PX)) == TileKind::Solid {
            self.at_wall = true;
            // 0x0804A028: speed and facing both turn.
            self.vx = -self.vx;
            self.facing_right = !self.facing_right;
        }
        landed
    }

    /// The stomp frame: 0x0806ED9C already runs once (+0x3A 9 -> 8).
    fn step_collapsed_now(&mut self) {
        let step = DRY_BONES_COLLAPSE - 1;
        self.body = DRY_BONES_COLLAPSE_FRAMES[step as usize];
        self.state = EnemyState::Collapsed { step, timer: DRY_BONES_COLLAPSE_TIMES[step as usize] };
    }

    /// Dry Bones' frame +0x17: walking 0 / 1, in a heap 1-3 (0x0816F497).
    pub fn dry_bones_frame(&self) -> u8 {
        self.body
    }

    /// Piranha Plant main 0x08055C88, phase handlers 0x0816E61C. `timer` has already been
    /// counted down for this frame (object loop 0x08044AF0).
    fn step_plant(&mut self, player: &Player, phase: u8, timer: u8) {
        let (x, y) = self.px();
        let (fx, fy) = player.frame();
        let fire = self.is_fire_plant();
        if fire && phase != 0 {
            // Main: face the player (side test 0x08049F48); the draw looks up while the
            // player is above (0x08049FDC).
            self.looks_right = fx - x >= 0;
            self.looks_up = fy - y < 0;
        }
        // Main 0x08055C88: a ceiling plant (+0x1A bit 7) runs handler (phase + 2) & 3: it
        // waits in its pipe with 0x08055B34, comes down with 0x08055C04 (to home), waits out
        // with 0x08055A24 and goes back up with 0x08055AFC; neither wait has the shy test
        // (flags bit 0) and a red one does not spit.
        let ceiling = self.is_ceiling_plant();
        let handler = if ceiling { (phase + 2) & 3 } else { phase };
        let advance = match handler {
            0 if ceiling => timer == 0,
            2 if ceiling => timer == 0,
            // 0x08055A24: once the timer runs out, come out unless the player is close.
            0 => {
                let d = (player.centre().0 - (self.px().0 + SIZE / 2)) as u8;
                timer == 0 && d.wrapping_add(PLANT_SHY) > 2 * PLANT_SHY
            }
            // 0x08055AFC: rise until `reach` px above home.
            1 if y > self.home_y - self.reach => {
                self.y -= PLANT_STEP;
                false
            }
            // 0x08055C04: sink until 1 px above home (it compares y + 1 < home).
            3 if y + 1 < self.home_y => {
                self.y += PLANT_STEP;
                false
            }
            // 0x08055B34: wait out of the pipe; a fire plant spits on the way.
            2 => {
                let spits = if self.spits_twice { SPIT_TWICE_AT.contains(&timer) } else { timer == SPIT_AT };
                if fire && spits {
                    self.spit = Some(Fireball::spat(x, y, fx, fy));
                }
                timer == 0
            }
            _ => true,
        };
        // 0x08055914: next phase, timer 0x30 (0x60 for the fire plants).
        let wait = if self.kind < FIRE_PIRANHA { PLANT_WAIT } else { FIRE_PLANT_WAIT };
        self.state = if advance {
            EnemyState::Plant { phase: (phase + 1) & 3, timer: wait }
        } else {
            EnemyState::Plant { phase, timer }
        };
        // 0x08055C3C: the chomp counter runs every frame; out of the pipe, 0x08055B34 keeps
        // a fire plant's mouth shut (+0x3C = 0).
        self.chomp = if fire && phase == 2 { 0 } else { self.chomp.wrapping_add(1) };
    }


    /// Paragoomba main 0x08053E9C. `self.age` is its counter +0x3A after this frame's +1.
    fn step_paragoomba(&mut self, level: &Level, player: &Player) {
        // The object loop counts the timer down; the draw comes before the counters move.
        self.hop_timer = self.hop_timer.saturating_sub(1);
        self.wings_drawn = self.wings;
        // 0x08049EC0: move, collide, gravity; then one less (+0x12 - 1).
        let wall = self.move_x(level);
        self.y += self.vy;
        let landed = self.land(level);
        self.vy = (self.vy + GRAVITY).min(MAX_FALL) - HOP_LIFT;
        // Wings beat faster while it rises from the high hop.
        if self.hops == 0 && self.vy < 0 {
            self.wings = self.wings.wrapping_add(2);
        }
        self.wings = self.wings.wrapping_add(1);
        if landed {
            if self.age & PARA_TURN_MASK == 0 {
                self.vx = toward(player, self.x) * WALK_SPEED;
            }
            // 0x08045384 snaps it to the ground.
            self.vy = 0;
            if self.hops == 0 {
                self.wings = 0;
            }
            if self.hop_timer == 0 {
                self.hops += 1;
                if self.hops == PARA_HOPS {
                    self.hops = 0;
                    self.hop_timer = PARA_REST;
                    self.vy = PARA_HIGH_HOP;
                } else {
                    self.vy = PARA_HOP;
                }
            }
        }
        // 0x0804A01C: walls turn it around.
        if wall {
            self.vx = -self.vx;
        }
    }

    /// Goomba walk cycle (main 0x08053704): the step depends on the floor value; off the
    /// ground +0x3A is held at 1.
    fn walk_cycle(&mut self, landed: bool) {
        let i = (self.floor as i32 + 2) as u8;
        let step = match i {
            0..=17 => WALK_STEP[i as usize],
            0xF3.. => WALK_STEP_WRAPPED[(i - 0xF3) as usize],
            _ => 0,
        };
        let acc = self.walk_acc.wrapping_add(step);
        if acc <= self.walk_acc {
            self.walk_count = self.walk_count.wrapping_add(1);
        }
        self.walk_acc = acc;
        if !landed {
            self.walk_count = 1;
        }
    }

    /// Red Paratroopa main 0x08053CDC: +0x3A counts frames; y += speed (0x08049E80); with
    /// the timer +0x23 out, every 4th frame (+0x3B) the speed byte steps by
    /// 0x0816E578[+0x3C & 1] (+1 / -1) and on reaching 0x0816E57A[+0x3C & 1] (0x10 / -0x10)
    /// the direction flips and the timer is 0x30, during which it keeps that speed.
    fn fly_up_and_down(&mut self) {
        self.walk_count = self.walk_count.wrapping_add(1);
        self.y += self.vy;
        self.hop_timer = self.hop_timer.saturating_sub(1);
        if self.hop_timer != 0 {
            return;
        }
        self.hops = self.hops.wrapping_add(1);
        if self.hops & 3 == 0 {
            let up = self.wings & 1 != 0;
            self.vy += if up { -16 } else { 16 };
            if self.vy == if up { -FLY_SPEED } else { FLY_SPEED } {
                self.wings = self.wings.wrapping_add(1);
                self.hop_timer = FLY_HOLD;
            }
        }
    }

    /// Flying green Paratroopa main 0x08053C04, the red one's (0x08053CDC) on the x axis:
    /// with the speed byte +0x10 not 0, +0x1A = 0x40 (facing right) for > 0, 0 for < 0;
    /// +0x3A counts frames; x, y += speeds (0x08049DE0, 0x08049E80); with the timer +0x23
    /// out, every 4th frame (+0x3B) +0x10 steps by 0x0816E578[+0x3C & 1] (+1 / -1) and on
    /// reaching 0x0816E57A[+0x3C & 1] (0x10 / -0x10) +0x3C flips and +0x23 = 0x30. Last,
    /// the y speed byte +0x12 = 2 while +0x3A bit 5 is clear, else -2 (the bob; 0 on the
    /// first frame, the init leaves it).
    fn fly_to_and_fro(&mut self) {
        if self.vx != 0 {
            self.facing_right = self.vx > 0;
        }
        self.walk_count = self.walk_count.wrapping_add(1);
        self.x += self.vx;
        self.y += self.vy;
        self.hop_timer = self.hop_timer.saturating_sub(1);
        if self.hop_timer == 0 {
            self.hops = self.hops.wrapping_add(1);
            if self.hops & 3 == 0 {
                let left = self.wings & 1 != 0;
                self.vx += if left { -16 } else { 16 };
                if self.vx == if left { -FLY_SPEED } else { FLY_SPEED } {
                    self.wings = self.wings.wrapping_add(1);
                    self.hop_timer = FLY_HOLD;
                }
            }
        }
        self.vy = if self.walk_count & 0x20 == 0 { FLY_BOB } else { -FLY_BOB };
    }

    /// Micro-Goomba Paragoomba main 0x0805425C. The draw (body frame from +0x3A & 8, wings
    /// from +0x3C) runs before the phase handler.
    fn step_micro_paragoomba(&mut self, level: &Level, player: &Player) {
        self.hop_timer = self.hop_timer.saturating_sub(1);
        self.wings_drawn = self.wings;
        // TODO(re): the mask is 0x0816E57E[0xC02 of the last floor test], 8 off slopes.
        self.body = (self.walk_count & 8 != 0) as u8;
        match self.phase {
            // 0x08054084: walk like a Goomba, take off when the timer runs out.
            0 => {
                self.walk_count = self.walk_count.wrapping_add(1);
                self.vx = if self.facing_right { WALK_SPEED } else { -WALK_SPEED };
                let wall = self.move_x(level);
                self.y += self.vy;
                let landed = self.land(level);
                // 0x08049EC0: gravity after the move, then 2 less.
                self.vy = (self.vy + GRAVITY).min(MICRO_PARA_MAX_FALL) - MICRO_PARA_LIFT;
                if landed {
                    if self.walk_count as u32 & PARA_TURN_MASK == 0 {
                        self.facing_right = toward(player, self.x) > 0;
                    }
                    self.vy = 0;
                    if self.hop_timer == 0 {
                        self.phase = 1;
                    } else {
                        self.wings = if self.hop_timer >= MICRO_PARA_WINGS_UP { 0 } else { 8 };
                    }
                } else {
                    self.wings = 8;
                }
                if wall {
                    self.facing_right = !self.facing_right;
                }
            }
            // 0x08054120: rise (moved twice a frame) until 0x38 px above the player.
            1 => {
                self.wings = self.wings.wrapping_add(3);
                let dy = player.frame().1 - self.px().1;
                if dy >= 0 && dy as u8 > MICRO_PARA_HEIGHT {
                    let was = self.vy;
                    self.vy += 16;
                    if was == -16 {
                        self.next_phase();
                        return;
                    }
                } else {
                    self.vy = MICRO_PARA_RISE;
                }
                self.y += self.vy;
                self.fly(level, player);
            }
            // 0x080541C4: hover, bobbing, dropping a Micro-Goomba every 0x20 frames.
            _ => {
                if self.hop_timer == 0 {
                    self.phase = 0;
                    self.hop_timer = MICRO_PARA_PHASE;
                }
                self.wings = self.wings.wrapping_add(2);
                self.walk_count = self.walk_count.wrapping_add(1);
                if self.walk_count & MICRO_PARA_DROP_MASK == 0 {
                    // 0x08054028: projectile type 6 at the body + (4, 4).
                    self.dropped = Some(MicroGoomba::new(self.x + 4 * SUB, self.y + 4 * SUB));
                }
                self.vy = if self.walk_count & 0x10 == 0 { MICRO_PARA_BOB } else { -MICRO_PARA_BOB };
                self.fly(level, player);
            }
        }
    }

    /// Boomerang Bro main 0x08068F78. The object loop counts +0x23 and +0x34 down first.
    fn step_bro(&mut self, level: &Level, player: &Player, frame: u32) {
        self.hop_timer = self.hop_timer.saturating_sub(1);
        self.wait = self.wait.saturating_sub(1);
        // 0x08049EC0: move (walls are only flagged), fall, land, then gravity.
        self.x += self.vx;
        if self.drop(level) {
            self.vy = 0;
        } else {
            self.vy = (self.vy + GRAVITY).min(MAX_FALL);
        }
        if frame & 0xF == 0 {
            self.facing_right = toward(player, self.x) > 0;
        }
        match self.phase & 3 {
            // 0x08068EA8: stand; then walk for 0x40 frames.
            0 | 2 => {
                if self.wait == 0 {
                    self.phase = self.phase.wrapping_add(1);
                    self.wait = BRO_WALK_TIME;
                }
                self.vx = 0;
            }
            // 0x08068ECC: walk right / left.
            p => {
                self.vx = if p == 1 { BRO_WALK } else { -BRO_WALK };
                self.walk_count = self.walk_count.wrapping_add(2);
                // When the frame counter wraps and the slot's random byte has bit 7.
                if frame & 0xFF == 0 && self.rand & 0x80 != 0 {
                    self.vy = BRO_HOP;
                }
                if self.wait == 0 {
                    self.phase = self.phase.wrapping_add(1);
                    self.wait = BRO_STAND_TIME;
                }
                let c = self.drift;
                self.drift = self.drift.wrapping_add(1);
                if c & 0xBF == 0x1F {
                    self.hop_timer = BRO_THROW_POSE;
                    self.thrown = Some(Boomerang::thrown(self, player));
                }
            }
        }
    }

    /// Per-type init that reads the slot's random byte: the Boomerang Bro starts in phase
    /// 0x03003879[slot] (0x08068E80); the Hammer Bro of a battle (level effect 7, map kind
    /// 3: 0x0816F046[3] = 0x81) starts its throw counter +0x3D there (0x08068C94).
    pub fn init_random(&mut self, rand: u8) {
        match self.kind {
            BOOMERANG_BRO => self.phase = rand,
            HAMMER_BRO => self.drift = rand,
            _ => {}
        }
    }

    /// Hammer Bro main 0x08068CF8. The object loop counts +0x23, +0x24 and +0x34 down first.
    fn step_hammer_bro(&mut self, level: &Level, player: &Player, frame: u32) {
        self.hop_timer = self.hop_timer.saturating_sub(1);
        self.through = self.through.saturating_sub(1);
        self.wait = self.wait.saturating_sub(1);
        // Faces the player every frame (0x0816F056).
        self.facing_right = toward(player, self.x) > 0;
        // +0x3A: 0x40 frames each way at 6.
        self.phase = self.phase.wrapping_add(1);
        self.vx = if self.phase & 0x40 == 0 { -HAMMER_BRO_WALK } else { HAMMER_BRO_WALK };
        if !self.on_floor {
            self.walk_count = 0;
        } else if self.through == 0 {
            self.walk_count = self.walk_count.wrapping_add(1);
            // 0x08045384: onto the floor.
            self.y &= !0xFFF;
            self.vy = 0;
            if self.wait == 0 {
                self.wait = (self.rand & 0x3E).wrapping_sub(0x40);
                // By the pixel row's low byte: from the ground (0x80..) a high jump, near
                // the top of a 0x100 band a hop, else either (0x0816F050 / 0x0816F053).
                let row = (self.y >> 8) as u8 as i8;
                let jump = if row < 0 {
                    2
                } else if row < HAMMER_BRO_HOP_BAND {
                    0
                } else {
                    (self.rand & 2) as usize
                };
                self.vy = HAMMER_BRO_JUMP[jump];
                self.through = HAMMER_BRO_THROUGH[jump];
            }
        }
        // 0x08049EC0: move, test the floor (only flagged: the main lands it), fall.
        self.x += self.vx;
        self.y += self.vy;
        self.on_floor = self.vy >= 0 && self.floor_flag(level);
        self.vy = (self.vy + GRAVITY).min(MAX_FALL);
        // The throw counter +0x3D runs 7 frames in 8; it throws at 0x1F of 0x40 on the
        // floor (0x20 in the air) when not already throwing (0x08068A84).
        if frame & 7 != 0 {
            self.drift = self.drift.wrapping_add(1);
        }
        let mask = if self.on_floor { 0x3F } else { 0x1F };
        if self.drift & mask == 0x1F && self.hop_timer == 0 {
            self.hop_timer = BRO_THROW_POSE;
            self.hammer = Some(Hammer::thrown(self, player));
        }
    }

    /// 0x08045ABC's floor flag for the Hammer Bro: its feet (0x20 below, 8 across) in a tile
    /// at least top-solid, within the tile's top 6 px (0x080453E8); in a slope tileset any
    /// depth of a flat tile.
    fn floor_flag(&self, level: &Level) -> bool {
        let (px, py) = self.px();
        let (fx, fy) = (px + SIZE / 2, py + BRO_HEIGHT);
        if level.at(fx.div_euclid(TILE_PX), fy.div_euclid(TILE_PX)) == TileKind::Empty {
            return false;
        }
        level.has_slopes() || py & 0xF < HAMMER_BRO_FLOOR_DEPTH
    }

    /// Points step bonus for a stomp (0x08048B3C).
    pub fn stomp_bonus(&self) -> u16 {
        if is_bro(self.kind) { BRO_STOMP_BONUS } else { 0 }
    }

    /// +0x3B += 1 with the phase timer at 0x80.
    fn next_phase(&mut self) {
        self.phase += 1;
        self.hop_timer = MICRO_PARA_PHASE;
    }

    /// 0x08053FBC and the flying phases' collision: speed toward 0x14 the way it faces, a
    /// turn toward the player every 0x40 frames of +0x1D, move; land (back to phase 0),
    /// walls (reverse), ceiling (stop rising and hover).
    fn fly(&mut self, level: &Level, player: &Player) {
        let target = if self.facing_right { MICRO_PARA_FLY } else { -MICRO_PARA_FLY };
        if self.vx != target {
            self.vx += if self.facing_right { 16 } else { -16 };
        }
        self.drift = self.drift.wrapping_add(1);
        if self.drift & 0x3F == 0 {
            self.facing_right = toward(player, self.x) > 0;
        }
        let wall = self.move_x(level);
        self.y += self.vy;
        if self.land(level) {
            self.vy = 0;
            self.phase = 0;
            self.hop_timer = MICRO_PARA_PHASE;
        }
        if wall {
            self.vx = -self.vx;
            self.facing_right = !self.facing_right;
        }
        if self.vy < 0 && self.ceiling(level) {
            self.vy = 0;
            if self.phase == 1 {
                self.next_phase();
            }
        }
    }

    /// Head probe (0, 8) in a solid tile: pushed down below it.
    fn ceiling(&mut self, level: &Level) -> bool {
        let (px, py) = self.px();
        let ty = py.div_euclid(TILE_PX);
        if level.at((px + 8).div_euclid(TILE_PX), ty) != TileKind::Solid {
            return false;
        }
        self.y = (ty + 1) * TILE_PX * SUB;
        true
    }

    /// Course clear (0x0806833C): a live enemy turns into a puff of smoke (its coin is
    /// made by the caller). Returns false if it was already gone.
    pub fn end_level(&mut self) -> bool {
        if !self.alive() {
            return false;
        }
        self.puff();
        true
    }

    /// The wand caught (0x0808CA90): an object in state 2, 3 or 5 (walking, a shell lying or
    /// sliding; not carried) whose 0x0816AC24 bit 7 is clear (all of the port's enemies)
    /// becomes a puff 8 px to the right. Returns whether it did.
    pub fn wand_caught(&mut self) -> bool {
        let caught = matches!(
            self.state,
            EnemyState::Walking
                | EnemyState::Shell(_)
                | EnemyState::Kicked
                | EnemyState::Plant { .. }
                | EnemyState::Collapsed { .. }
        );
        if caught {
            self.puff();
            self.x += 8 * SUB;
        }
        caught
    }

    /// Larry beaten (0x0807214C): whatever is in object slots 4..0 becomes a puff (state 8,
    /// +0x23 = 0x1F).
    pub fn larry_beaten(&mut self) {
        if self.slot <= 4 {
            self.puff();
        }
    }

    /// Knocked out with no body left to fall (0x0804448C class 7 -> 0x08044460): state 8.
    /// 0x08042FF0 -> 0x08042EB4: a grab block bumps the wall's cell (sound 0x60) and, instead
    /// of turning around, breaks (state 6).
    fn shatter_on_wall(&mut self) {
        if self.kind == GRAB_BLOCK {
            self.state = EnemyState::Dead;
            self.shattered = true;
            self.vx = 0;
        }
    }

    /// 0x0809A63C: the block pulled out by the player, held at once (state 4, then
    /// 0x08043434 places it each frame).
    pub fn grab_block(player: &Player) -> Self {
        let (fx, fy) = player.frame();
        let mut b = Self::spawn_at(GRAB_BLOCK, fx, fy, player);
        b.state = EnemyState::Carried(GRAB_BLOCK_LIFE);
        b.hold(player);
        b
    }

    fn puff(&mut self) {
        self.state = EnemyState::Puff(PUFF_TIME);
        self.vx = 0;
        self.vy = 0;
    }

    fn shell(&mut self, level: &Level, player: &Player, t: u8, frame: u32) {
        let t = if t >= SHELL_SLOW_TICKS && frame & 1 != 0 { t } else { t - 1 };
        if t == 0 {
            // Wakes up walking toward the player (0x08044720, direction 0x08169488).
            self.state = EnemyState::Walking;
            self.vx = toward(player, self.x) * WALK_SPEED;
            self.flipped = false;
            return;
        }
        self.state = EnemyState::Shell(t);
        // 0x08049EC0: across and down, then the probes (in slope tilesets the wall one at the
        // new y); its speed byte y has the fall's 3 when 0x08043984 looks at it.
        let falling = (self.vy / 16 + GRAVITY / 16).min(MAX_FALL / 16);
        let rising = self.vy < 0;
        let (wall, landed) = if level.has_slopes() {
            self.x += self.water_vx();
            self.y += self.vy;
            let wall = self.vx != 0 && self.slope_wall(level, self.vx > 0);
            (wall, self.fall_moved(level))
        } else {
            (self.move_x(level), self.fall(level))
        };
        if landed {
            // Friction on the ground: the speed byte halves until it is tiny. It bounces back
            // at a quarter of its fall, unless that is under 3.
            let b = (self.vx / 16) >> 1;
            self.vx = if b == 0 || b == -1 { 0 } else { b * 16 };
            if falling >> 2 > 2 {
                self.vy = -(falling >> 2) * 16;
            }
        }
        // Back down off a ceiling.
        if rising && self.under_ceiling(level) {
            self.vy = (-self.vy).max(0);
        }
        if wall {
            self.vx = -self.vx;
        }
    }

    /// State 4 (0x08043F0C), after the game has handled B's release. The timer runs down
    /// more slowly than on the ground (0x08044AF0: at 0x60 and above only on frames where
    /// 0x03003AE8 & 3 is 0). At 0 (0x08044720) the Koopa comes out, walking toward the
    /// player, or, stuck in a wall (0x08045DF4's flags), is knocked out (state 6, speed byte
    /// 0xC0, 100 points: `woke_stuck`). Otherwise it sits in the player's hands.
    fn carried(&mut self, level: &Level, player: &Player, t: u8, frame: u32) {
        let t = if t >= SHELL_SLOW_TICKS && frame & 3 != 0 { t } else { t - 1 };
        if t == 0 && self.kind == GRAB_BLOCK {
            self.puff();
            return;
        }
        if t == 0 {
            let (x, y) = self.px();
            let (cx, cy) = ((x + SIZE / 2).div_euclid(TILE_PX), (y + SIZE / 2).div_euclid(TILE_PX));
            self.flipped = false;
            if level.at(cx, cy) == TileKind::Solid {
                self.state = EnemyState::Dead;
                self.vx = 0;
                self.vy = WAKE_STUCK_SPEED;
                self.woke_stuck = true;
            } else {
                self.state = EnemyState::Walking;
                self.vx = toward(player, self.x) * WALK_SPEED;
            }
            return;
        }
        self.state = EnemyState::Carried(t);
        self.hold(player);
        // 0x08043434 ends with the probes 0x08045DF4: picked up from a slope, the follow left
        // over (+0x33) puts it that much lower for one frame.
        if level.has_slopes() {
            self.floor_bit(level);
        }
    }

    /// 0x08043434: in front of the player's frame by 0x0816943E[i] px (i from 0x08043354:
    /// 0 facing right, 1 left; + 2 while turning (+0x42), + 3 when +0x42 > 4), 14 px below
    /// its top (13 for the big forms); the speed is the player's.
    pub fn hold(&mut self, player: &Player) {
        let (fx, fy) = player.frame();
        let mut i = player.facing_left as usize;
        if player.hold_turn != 0 {
            i += if player.hold_turn > 4 { 3 } else { 2 };
        }
        let dy = if player.form == crate::player::Form::Small { HOLD_DY_SMALL } else { HOLD_DY_BIG };
        self.x = (fx + HOLD_DX[i]) * SUB + player.x.rem_euclid(SUB);
        self.y = (fy + dy) * SUB + player.y.rem_euclid(SUB);
        self.vx = player.vx;
        self.vy = player.vy;
    }

    /// B let go (0x08043F0C -> 0x080436A0): kicked the way the player faces (+0x60), from where
    /// the last frame held it, 0x08043434 not running again. In a wall there (0x08043630: the
    /// probes facing that way, and 2 px lower) it is knocked out instead (state 6, speed byte
    /// 0xC0, 100 points: `woke_stuck`), but for the grab block.
    pub fn release(&mut self, level: &Level, player: &Player) {
        (self.x, self.y) = self.start;
        let right = !player.facing_left;
        if self.kind != GRAB_BLOCK && self.held_in_wall(level, right) {
            self.state = EnemyState::Dead;
            self.vx = 0;
            self.vy = WAKE_STUCK_SPEED;
            self.grace = KICK_GRACE;
            self.woke_stuck = true;
            return;
        }
        self.kick_to(player, if right { 1 } else { -1 });
    }

    /// 0x08043630's two wall probes (0x08045DF4 with the speed byte 1 / -1).
    fn held_in_wall(&self, level: &Level, right_side: bool) -> bool {
        let (px, py) = self.px();
        let (dy, left, right) = WALL_PROBE;
        let tx = probe_col(px + if right_side { right } else { left });
        [0, 2].iter().any(|d| level.at(tx, (py + dy + d).div_euclid(TILE_PX)) == TileKind::Solid)
    }

    /// 0x080538FC: on walking off a ledge, turn around and step back onto it.
    fn walk_red(&mut self, level: &Level) {
        let (y, vy) = (self.y, self.vy);
        self.at_wall = self.move_x(level);
        if self.at_wall {
            self.vx = -self.vx;
        }
        let landed = self.fall(level);
        if matches!(self.state, EnemyState::Sinking(_)) {
            return;
        }
        if landed {
            self.hops = 0;
        } else if self.hops == 0 {
            self.hops = 1;
            self.vx = -self.vx;
            self.x += 2 * self.vx;
            self.y = y;
            self.vy = vy;
        }
    }

    /// Cell of the wall probe (0x08045FE4): offsets 0x08169E78[class | 4 (+2 moving right)]
    /// with class 0x0816A2BB[type] & 0xF8 = 8 for these enemies: (dy 9, dx 0) moving left,
    /// (dy 9, dx 15) moving right; taken once the move pushed the enemy out of the wall,
    /// so the probe point is one pixel further on.
    fn wall_probe(&self) -> (i32, i32) {
        let (px, py) = self.px();
        let x = if self.vx > 0 { px + 15 + 1 } else { px - 1 };
        (x.div_euclid(TILE_PX), (py + 9).div_euclid(TILE_PX))
    }

    /// 0x080441A4 on a floor: a shell with no speed (a dropped ceiling Buzzy's) sets off toward
    /// the player.
    fn launch(&mut self, player: &Player, landed: bool) {
        if landed {
            if self.vx == 0 {
                self.vx = toward(player, self.x) * DROPPED_SHELL_SPEED;
            }
            self.vy = KICKED_FLOOR_SPEED;
        }
    }

    /// The move across: in water anything but a walking enemy moves at half its speed byte
    /// (0x08049EC0).
    fn water_vx(&self) -> i32 {
        if self.in_water && self.state != EnemyState::Walking { (self.vx >> 4 >> 1) << 4 } else { self.vx }
    }

    /// Horizontal move; returns true if it ran into a wall (and was pushed out). In water,
    /// anything but a walking enemy moves at half its speed byte (0x08049EC0).
    fn move_x(&mut self, level: &Level) -> bool {
        self.x += self.water_vx();
        if self.vx == 0 {
            return false;
        }
        if level.has_slopes() {
            return self.slope_wall(level, self.vx > 0);
        }
        let (px, py) = self.px();
        let rows = (py + 2).div_euclid(TILE_PX)..=(py + SIZE - 2).div_euclid(TILE_PX);
        let front = if self.vx > 0 { px + SIZE - 1 } else { px };
        let tx = probe_col(front);
        if rows.into_iter().any(|ty| level.at(tx, ty) == TileKind::Solid) {
            self.x = if self.vx > 0 { (tx * TILE_PX - SIZE) * SUB } else { (tx + 1) * TILE_PX * SUB };
            return true;
        }
        false
    }

    /// Fall and land, then gravity (0x08049EC0: move, collide, speed += 3 up to 0x40);
    /// returns true if standing on ground after the move.
    /// In water the speed is held above -0x18, gravity is 1 and the fall at most 0x10.
    fn fall(&mut self, level: &Level) -> bool {
        self.y += self.vy;
        self.fall_moved(level)
    }

    /// `fall` once y has moved: land, water, gravity.
    fn fall_moved(&mut self, level: &Level) -> bool {
        // 0x08046358 takes the water probe before the floor snaps the object.
        let probe = self.px();
        let landed = self.land(level);
        self.water(level, probe);
        if !landed {
            let (g, max) = if self.in_water { (WATER_GRAVITY, WATER_MAX_FALL) } else { (GRAVITY, MAX_FALL) };
            if self.in_water && self.vy < WATER_RISE {
                self.vy = WATER_RISE;
            }
            self.vy = (self.vy + g).min(max);
        }
        landed
    }

    /// 0x080462A0: the water flag from the probe (x + 8, y + 4), kept while the probe is in
    /// a colliding cell (0x08046358 only calls it for open ones); going in or out (not out of
    /// the bottom of the level) splashes, and stops a fall (0x0804A224).
    fn water(&mut self, level: &Level, (px, py): (i32, i32)) {
        let (tx, ty) = ((px + 8).div_euclid(TILE_PX), (py + 4).div_euclid(TILE_PX));
        if level.at(tx, ty) != TileKind::Empty {
            return;
        }
        let water = level.is_water(tx, ty);
        if water != self.in_water && py + 4 < level.pixel_height() {
            let falling = self.vy >= 0;
            if falling {
                self.vy = 0;
            }
            self.splash = Some(falling);
        }
        self.in_water = water;
    }

    /// The wall probe of a slope tileset (0x08045ABC): one point, high up the body after a
    /// frame on the ground so the slope underfoot never counts. Nothing is pushed out.
    fn slope_wall(&self, level: &Level, right_side: bool) -> bool {
        let (dy, left, right) = if self.grounded { SLOPE_WALL_PROBE } else { WALL_PROBE };
        let (px, py) = self.px();
        let x = px + if right_side { right } else { left };
        level.at(probe_col(x), (py + dy).div_euclid(TILE_PX)) == TileKind::Solid
    }

    /// 0x08045ABC's floor test for an object whose main does its own landing (the Green
    /// Cheep Cheep): it only sets the floor bit (+0x13 bit 2, `grounded`) and the slope
    /// follow +0x33; falling (rising takes the ceiling branch) with no floor and a follow
    /// pending, it moves y down by it (0x0804545C) and tests again. Nothing is snapped and
    /// the speed is kept.
    fn floor_bit(&mut self, level: &Level) {
        let mut test = *self;
        if !level.has_slopes() {
            self.grounded = test.land(level);
            return;
        }
        test.floor = 0;
        self.grounded = self.vy >= 0 && test.slope_floor(level);
        if !self.grounded && self.vy >= 0 && self.slope_drop != 0 && !self.left_in_fill(level) {
            self.y += self.slope_drop * SUB;
            self.slope_drop = 0;
            test = *self;
            test.floor = 0;
            self.grounded = test.slope_floor(level);
        }
        self.floor = test.floor;
        if self.grounded {
            self.slope_drop = test.slope_drop;
        }
    }

    /// Moves by `vy` and lands on the ground below.
    fn drop(&mut self, level: &Level) -> bool {
        self.y += self.vy;
        self.land(level)
    }

    /// 0x08045E00 -> 0x08045ABC(obj, 6), falling only: the feet probe (x + 8, y + height) in a
    /// tile at least top-solid lands it when the feet are less than 6 px into the tile
    /// (0x080453E8), and snaps it there (0x08045384). One point, so it falls off a ledge as
    /// soon as its middle is past the edge (mGBA, 0x18E's Dry Bones). The Pile Driver's main
    /// 0x08051A08 passes 0xFF (0x08045DF4): any depth.
    fn land(&mut self, level: &Level) -> bool {
        if self.sinks(level) {
            return false;
        }
        if level.has_slopes() {
            self.floor = 0;
            self.grounded = self.vy >= 0 && (self.slope_floor(level) || self.follow_slope_down(level));
            return self.grounded;
        }
        let (px, py) = self.px();
        let h = self.height();
        let ty = (py + h).div_euclid(TILE_PX);
        let top = ty * TILE_PX;
        let deep = self.kind != PILE_DRIVER && py + h - top >= FLOOR_DEPTH;
        let lands = !deep && level.at(probe_col(px + SIZE / 2), ty) != TileKind::Empty;
        if lands && self.vy >= 0 {
            self.y = (top - h) * SUB;
            self.vy = 0;
            return true;
        }
        false
    }

    /// 0x08046358, after the move: in a desert level (tileset class 0x03003CF1 = 2) the floor
    /// probe in quicksand (0x49 / 0x4A) knocks the object out into the sand: state 6, speed
    /// x 0, +0x31 + 1 (mGBA, 0x59: a red Koopa falling in sinks 0x40 a frame from the next
    /// frame on). The probe is 0x08169E78[class], (feet, 8) falling.
    // TODO(re): rising (or carried, or type 0xCF) it sets +0x31 = 0xFF instead, whose
    // handler (0x08042A7C) probes again; not seen in a level yet.
    fn sinks(&mut self, level: &Level) -> bool {
        if level.class != DESERT_CLASS || self.vy < 0 || !matches!(self.state, EnemyState::Walking | EnemyState::Shell(_) | EnemyState::Kicked) {
            return false;
        }
        let (px, py) = self.px();
        let id = level.collision_id(probe_col(px + SIZE / 2), (py + self.height()).div_euclid(TILE_PX));
        if !id.is_some_and(|id| matches!(id, 0x49 | 0x4A)) {
            return false;
        }
        self.state = EnemyState::Sinking(1);
        self.vx = 0;
        true
    }

    /// Feet below the object's y: 16, or 32 for the Brothers (probe offsets 0x08169E78,
    /// class 0x10: feet (0x20, 8)).
    pub fn height(&self) -> i32 {
        if is_bro(self.kind) { BRO_HEIGHT } else { SIZE }
    }

    /// 0x08045ABC's floor in a slope tileset: the feet probe (16, 8) in a tile at least
    /// top-solid, whose shape has a floor (0x0816955C != 0x80), lands the enemy once the
    /// feet reach the height map (or are more than 11 px into the tile), and snaps it there
    /// (0x08045384). It also sets the floor value 0xC02 and the slope follow +0x33 =
    /// (speed byte >> 4, or 1 when 0) down the slope.
    fn slope_floor(&mut self, level: &Level) -> bool {
        let (px, mut py) = self.px();
        let h = self.height();
        let (fx, mut ty) = (px + SIZE / 2, (py + h).div_euclid(TILE_PX));
        let tx = probe_col(fx);
        let fill = |ty| level.collision_id(tx, ty).is_some_and(|id| SLOPE_FILL_IDS.contains(&id));
        if self.left_in_fill(level) {
            return false;
        }
        while fill(ty) && ty > 0 {
            py = py.div_euclid(TILE_PX) * TILE_PX - 1;
            self.y = py * SUB;
            ty = (py + h).div_euclid(TILE_PX);
        }
        if level.at(tx, ty) == TileKind::Empty {
            return false;
        }
        let shape = level.slope(tx, ty);
        let dir = SLOPE_DIR[shape as usize];
        if dir == NO_FLOOR {
            return false;
        }
        let depth = py.rem_euclid(TILE_PX);
        let height = level.slope_height(shape, fx);
        if depth <= SLOPE_DEEP && depth < height {
            return false;
        }
        self.y = (py - depth + height) * SUB;
        self.vy = 0;
        let follow = match (self.vx / 16) >> 4 {
            0 => 1,
            v => v,
        };
        self.slope_drop = match dir {
            0 => 0,
            d if d < 0 => -follow,
            _ => follow,
        };
        self.floor = if self.vx < 0 { -depth as i8 } else { depth as i8 };
        true
    }

    /// 0x08045430 leaves a knocked-out or carried object (states 6 and 4) with its feet in the
    /// ground under a slope where it is, and nothing follows.
    fn left_in_fill(&self, level: &Level) -> bool {
        let (px, py) = self.px();
        let id = level.collision_id(probe_col(px + SIZE / 2), (py + self.height()).div_euclid(TILE_PX));
        matches!(self.state, EnemyState::Dead | EnemyState::Carried(_)) && id.is_some_and(|id| SLOPE_FILL_IDS.contains(&id))
    }

    /// 0x0804545C: no floor under the feet; once, move down by +0x33 px and test again
    /// (0x08045DF4), so an enemy walking down a slope stays on it.
    fn follow_slope_down(&mut self, level: &Level) -> bool {
        if self.slope_drop == 0 || self.left_in_fill(level) {
            return false;
        }
        self.y += self.slope_drop * SUB;
        self.slope_drop = 0;
        self.slope_floor(level)
    }

    pub(crate) fn overlaps_box(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        let (ex, ey) = self.px();
        if self.is_plant() {
            let (dx, bw, dy) = PLANT_BOX;
            let bh = if is_red_plant(self.kind) { RED_PLANT_BOX_H } else { PLANT_BOX_H };
            return ex + dx < x + w && x < ex + dx + bw && ey + dy < y + h && y < ey + dy + bh;
        }
        if is_bro(self.kind) || matches!(self.kind, PILE_DRIVER | ANGRY_SUN) {
            let (dx, bw, dy, bh) = match self.kind {
                PILE_DRIVER => PILE_DRIVER_BOX,
                ANGRY_SUN => SUN_BOX,
                _ => BRO_BOX,
            };
            return ex + dx < x + w && x < ex + dx + bw && ey + dy < y + h && y < ey + dy + bh;
        }
        ex + 2 < x + w && x < ex + SIZE - 2 && ey + 2 < y + h && y < ey + SIZE
    }

    fn overlaps(&self, player: &Player) -> bool {
        if matches!(
            self.kind,
            WALKER | KOOPA | RED_KOOPA | PARATROOPA | RED_PARATROOPA | FLYING_PARATROOPA | BUZZY | PARAGOOMBA | MICRO_PARAGOOMBA | DRY_BONES | CHAIN_CHOMP | FIRE_SNAKE | GREEN_CHEEP | BOO
        ) {
            return self.touches(player);
        }
        let (px, py) = player.px();
        self.overlaps_box(px, py, HITBOX_W, player.height())
    }

    /// 0x08048960's box test 0x08048718 on screen bytes: the object's box 0x08169F44
    /// [+0x64 & 0x3F] (0x0816A516[type]; 1 for these: x + 1, 13 wide, y + 2, 8 high) at
    /// its drawn position (`drawn`, else where it is), the player's 0x08169624[index]
    /// (0x080485A4) at his frame; the gap from the left (top) box's start to the other's
    /// may be up to the left (top) box's width (height). mGBA, 0x59: a Paratroopa 14 px
    /// below small Mario's box top is not touched yet.
    fn touches(&self, player: &Player) -> bool {
        rom_touch(player, self.drawn.unwrap_or_else(|| self.px()), OBJECT_BOX)
    }

    /// Player contact for this frame.
    pub fn contact(&mut self, player: &Player) -> Contact {
        // 0x0806FD98: a Fire Snake's sparks hurt on their own.
        if self.kind == FIRE_SNAKE && self.state == EnemyState::Walking && !self.overlaps(player) && self.spark_hits(player) {
            return Contact::HurtPlayer;
        }
        // 0x08042A7C -> 0x08048AC4: sinking, only the star's knock-out (0x080488E4) touches
        // it; its contact handler (0x081698C8[type] = 0x0804381C) does nothing.
        if matches!(self.state, EnemyState::Sinking(_)) && player.star != 0 && self.overlaps(player) {
            self.state = EnemyState::Dead;
            self.vy = STAR_KNOCKOUT;
            self.vx = -toward(player, self.x) * STAR_DRIFT;
            return Contact::StarKill;
        }
        // 0x08052084 (the ceiling Buzzy) has no contact call: not even the star touches it.
        if self.kind == CEILING_BUZZY && self.state == EnemyState::Walking {
            return Contact::None;
        }
        if self.idle || !self.reachable() || self.grace > 0 || !self.overlaps(player) {
            return Contact::None;
        }
        // 0x08048960: with the star, any touch knocks the object out (0x080488E4): state 6,
        // speed 0xC8 up and 0x081698C6[side] = -8 / 8 away from the player.
        if player.star != 0 {
            if self.is_plant() {
                self.puff();
            } else {
                self.state = EnemyState::Dead;
                self.flipped = false;
                self.vy = STAR_KNOCKOUT;
                self.vx = -toward(player, self.x) * STAR_DRIFT;
            }
            return Contact::StarKill;
        }
        // 0x080493AC: sliding, a touch from above (it scores as a stomp, 0x08048B3C, whose
        // bounce the slide cancels) knocks the object out whatever the stomp did; from the
        // side a walking one hurts as usual, but a shell (any state but 2) is knocked out as
        // well, after what the touch does. Plants only ever hurt (+0x64 bit 0x1000).
        // The Boo's main touches through 0x08048AC4 only, which has no slide case.
        if player.slide != 0 && !self.is_plant() && self.kind != BOO {
            let above = player.frame().1 <= self.px().1 - SLIDE_ABOVE;
            let touch = match self.state {
                EnemyState::Shell(_) if above => Some(Contact::KickedFromAbove),
                EnemyState::Shell(_) => Some(Contact::Kicked),
                EnemyState::Kicked if !above && self.runs_ahead_of(player) => Some(Contact::SlideKnock),
                EnemyState::Kicked if !above => Some(Contact::HurtPlayer),
                _ => above.then_some(Contact::SlideKill),
            };
            if let Some(touch) = touch {
                self.slide_knock_out(player);
                return touch;
            }
        }
        let feet = player.px().1 + player.height();
        // 0x080493AC -> 0x08049224 for 0x0816A2BB[type] bit 1 (Goomba, Koopas, Buzzy): with
        // the player on the ground (+0x35 = 0) only an airborne one (+0x13 bit 2 clear)
        // rising or falling slower than 0x0A (+0x12) gets the stomp test of 0x08048F80;
        // else it is a touch from the side (0x08048E8C). mGBA, 0x59: running down a slope
        // into a walking Koopa hurts even with the feet in its top 13 px.
        let side_only = matches!(self.kind, WALKER | KOOPA | RED_KOOPA | BUZZY)
            && player.on_ground
            && (self.grounded || self.vy >= GROUNDED_STOMP_VY);
        // 0x08048F80: a player on the way up is beside it too, unless in the middle of a chain
        // or flying (+0x20). The ROM reads the speed its fall 0x080974C8 has already added to
        // after the move, the port's is the one that moved (mGBA, 0x18E: a stomp at -4).
        let speed = if player.in_water { player.vy } else { player.vy + APEX_GRAVITY };
        let rising = speed < 0 && player.stomp_chain == 0 && player.flight == 0;
        // The heights are compared in 1/256 px, 1 px deeper on something rising faster
        // than 0x20.
        let depth = STOMP_DEPTH + (self.vy < STOMP_RISING_VY) as i32;
        let feet_sub = feet * SUB + player.y.rem_euclid(SUB);
        let stomp = !side_only && !rising && feet_sub <= self.y + depth * SUB;
        // 0x0806EE40, the Dry Bones' own: touched from above (0x03003ADF bit 0, which
        // 0x08048960 leaves set with at most 9 px of overlap: 19 px here too, in whole pixels)
        // it falls into a heap, but not under a player on the way up, who passes unhurt.
        if self.kind == DRY_BONES && self.state == EnemyState::Walking && feet <= self.px().1 + STOMP_DEPTH {
            if speed < 0 {
                return Contact::None;
            }
            self.grace = STOMP_GRACE;
            self.vx = 0;
            self.step_collapsed_now();
            return Contact::Stomped;
        }
        match self.state {
            // Any other touch of it hurts.
            EnemyState::Walking if self.kind == DRY_BONES => Contact::HurtPlayer,
            // +0x64 bit 0x1000: 0x08048F80 sends even a landing to 0x08048D88, which hurts.
            EnemyState::Plant { .. } => Contact::HurtPlayer,
            // 0x0816A516[0x59] = [0x89] = 0x1201, [0x77] = 0x1001: the Fire Snake, the Chain
            // Chomp and the Green Cheep Cheep only hurt too; [0x8A] = 0x1234, the Thwomp.
            EnemyState::Walking if matches!(self.kind, FIRE_SNAKE | CHAIN_CHOMP | THWOMP) => Contact::HurtPlayer,
            // The Boo's 0x08048AC4 -> 0x08048B18 -> 0x081698C8[0x2F] = 0x08048AD4: any
            // touch hurts (0x0804A5F4).
            EnemyState::Walking if self.kind == BOO => Contact::HurtPlayer,
            // 0x080564BC: contact only once it has woken (+0x35).
            EnemyState::Walking if self.kind == ANGRY_SUN => {
                if self.sun.phase == 0 { Contact::None } else { Contact::HurtPlayer }
            }
            // (0x77)
            EnemyState::Walking if self.kind == GREEN_CHEEP => Contact::HurtPlayer,
            EnemyState::Walking if stomp => {
                self.grace = STOMP_GRACE;
                match self.kind {
                    WALKER => {
                        self.state = EnemyState::Squished(SQUISH_FRAMES);
                        self.vx = 0;
                    }
                    PARATROOPA => {
                        self.kind = KOOPA;
                        self.vy = 0;
                    }
                    // 0x0816966C[0x6F] = 0x6D.
                    RED_PARATROOPA => {
                        self.kind = RED_KOOPA;
                        self.vy = 0;
                    }
                    // 0x0816966C[0x80] = 0x6C; the Koopa main 0x08053704 then takes its speed
                    // from the facing (+0x1A bit 6), whatever the flight's speed was.
                    FLYING_PARATROOPA => {
                        self.kind = KOOPA;
                        self.vy = 0;
                        self.vx = if self.facing_right { WALK_SPEED } else { -WALK_SPEED };
                    }
                    // 0x08048B3C: 0x0816966C[0x73] = 0x72, speed byte 0; the palette stays.
                    PARAGOOMBA => {
                        self.kind = WALKER;
                        self.vy = 0;
                        self.was_para = true;
                    }
                    // 0x08048B3C, 0x0816A2BB[type] bit 0: knocked out (state 6, sound 0x7F).
                    BOOMERANG_BRO | HAMMER_BRO | PILE_DRIVER | crate::ship::BULLET_BILL => {
                        self.state = EnemyState::Dead;
                        self.vx = 0;
                        self.vy = 0;
                    }
                    // 0x0816966C[0x74] = 0x72 too; its palette is the Goomba's.
                    MICRO_PARAGOOMBA => {
                        self.kind = WALKER;
                        self.vy = 0;
                        self.vx = if self.facing_right { WALK_SPEED } else { -WALK_SPEED };
                    }
                    _ => self.state = EnemyState::Shell(SHELL_TIMER),
                }
                Contact::Stomped
            }
            // 0x08048E8C: touched from the side with B held and nothing carried: picked up
            // (state 4).
            EnemyState::Shell(t) if !stomp && player.grab => {
                // Its state 4 main 0x08043F0C puts it in his hands from the next frame on.
                self.state = EnemyState::Carried(t);
                Contact::Grabbed
            }
            // Landing on or touching a resting shell kicks it (0x08048E58 / 0x08048E8C).
            EnemyState::Shell(_) => {
                self.kick(player);
                if stomp { Contact::KickedFromAbove } else { Contact::Kicked }
            }
            EnemyState::Kicked if stomp => {
                self.grace = STOMP_GRACE;
                self.state = EnemyState::Shell(SHELL_TIMER);
                Contact::Stomped
            }
            EnemyState::Carried(_) => Contact::None,
            // 0x08048D88: a sliding shell going the way the player walks hurts only from behind
            // him; it always does when he stands still or walks against it.
            EnemyState::Kicked if self.runs_ahead_of(player) => Contact::None,
            _ => Contact::HurtPlayer,
        }
    }

    fn kick(&mut self, player: &Player) {
        // A resting shell's main draws it again after the kick's own draw (0x080432E4).
        if let (EnemyState::Shell(_), Some(((x, _), _))) = (self.state, &mut self.shown) {
            *x += (self.rock & 1) as i32 - self.rocked as i32;
            self.rocked = self.rock & 1 != 0;
        }
        self.kick_to(player, -toward(player, self.x));
    }

    /// 0x080436A0: speed 0x08169420[side], and half the player's when he goes that way.
    fn kick_to(&mut self, player: &Player, dir: i32) {
        let mut speed = dir * KICK_SPEED;
        let pv = player.vx / 16;
        if speed * pv > 0 {
            speed += pv >> 1;
        }
        self.vx = speed * 16;
        self.vy = 0;
        self.state = EnemyState::Kicked;
        self.grace = KICK_GRACE;
        self.knockouts = 0;
    }

    /// The raccoon's tail box `(x, y, w, h)` touched this enemy (0x08049970 -> 0x080496B8
    /// -> 0x0804955C): Goombas are knocked out; Koopas flip over into their shell (state 3,
    /// timer 0xFF, wings lost). Both hop up with speed byte 0xD0 and move 8/16 px per frame
    /// away from the player (0x08169D80).
    pub fn tail_hit(&mut self, (x, y, w, h): (i32, i32, i32, i32), player: &Player) -> bool {
        // 0x080496B8: types with 0x0816A3E8 bit 7 (Dry Bones; the Thwomp, [0x8A] = 0x85;
        // the Boo, [0x2F] = 0x81) shrug off the tail.
        // It runs right after the object's own main (0x08049A64), on what that drew; state 4
        // is out (0x08049970).
        let at = self.shown.map_or(self.px(), |s| s.0);
        if !self.reachable()
            || self.tail_wait > 0
            || matches!(self.kind, DRY_BONES | THWOMP | BOO)
            || matches!(self.state, EnemyState::Carried(_))
            || !boxes_touch((x, y), (0, w, 0, h), at, self.object_box())
        {
            return false;
        }
        // 0x080496B8: a plant hidden in its pipe (+0x14 set by main) is out of reach
        // (0x0816AAF7 bit 0x80); otherwise 0x0804955C knocks it out into a puff.
        if self.is_plant() {
            if !self.plant_visible() {
                return false;
            }
            self.puff();
            return true;
        }
        let away = -toward(player, self.x);
        if self.is_koopa() {
            if self.kind == PARATROOPA {
                self.kind = KOOPA;
            }
            if self.kind == RED_PARATROOPA {
                self.kind = RED_KOOPA;
            }
            if self.kind == FLYING_PARATROOPA {
                self.kind = KOOPA;
            }
            self.state = EnemyState::Shell(SHELL_TIMER);
            self.flipped = true;
        } else {
            self.state = EnemyState::Dead;
        }
        (self.vx, self.vy) = if self.in_water {
            (away * (TAIL_DRIFT + TAIL_DRIFT / 2), TAIL_WATER_SPEED)
        } else {
            (away * TAIL_DRIFT, TAIL_SPEED)
        };
        self.grace = TAIL_GRACE;
        self.tail_wait = if player.in_water { TAIL_WAIT.1 } else { TAIL_WAIT.0 };
        true
    }

    /// A fireball at `(x, y)` px (8x8, flying in direction `dir`) hits this enemy
    /// (0x0808B2F0): box 0x08169F44[+0x64 & 0x3F] widened by 8 px to the left and 0xE px
    /// up. The enemy is knocked out (state 6, speed 0xCC up and 0x0C away; plants puff).
    /// A player fireball at `(x, y)`: None if it misses, Some(true) if it knocks the
    /// object out, Some(false) if it only bursts (a fire-proof object).
    pub fn fireball_hit(&mut self, (x, y): (i32, i32), dir: i32, hammer: bool) -> Option<bool> {
        if !self.reachable() || (self.is_plant() && !self.plant_visible()) {
            return None;
        }
        let (ex, ey) = self.px();
        let (dx, w, dy, h) = if self.is_plant() {
            let (dx, w, dy) = PLANT_BOX;
            (dx, w, dy, if is_red_plant(self.kind) { RED_PLANT_BOX_H } else { PLANT_BOX_H })
        } else if is_bro(self.kind) {
            BRO_BOX
        } else if self.kind == PILE_DRIVER {
            PILE_DRIVER_BOX
        } else if self.kind == THWOMP {
            THWOMP_BOX
        } else {
            FIRE_BOX
        };
        let vertical = (y - (ey + dy) + 0xE) as u16 as i32;
        let across = (x - (ex + dx) + 8) as u16 as i32;
        if vertical >= h + 0xE || across >= w + 8 {
            return None;
        }
        // 0x0816A516[0x78] = 0x201: Bullet Bills are fire-proof too. Hammers (type 2) knock
        // them out all the same (none has bit 0x400).
        // 0x0816A516[0x6B] = 0x20C: the Pile Driver too.
        // 0x0816A516[0x59] = [0x89] = 0x1201: the Fire Snake and the Chain Chomp too;
        // [0x8A] = 0x1234, the Thwomp (a hammer knocks it out); [0x2F] = 0x201, the Boo.
        if !hammer && matches!(self.kind, BUZZY | CEILING_BUZZY | DRY_BONES | PILE_DRIVER | FIRE_SNAKE | CHAIN_CHOMP | ANGRY_SUN | THWOMP | BOO | crate::ship::BULLET_BILL) {
            return Some(false);
        }
        if self.is_plant() {
            self.puff();
        } else {
            self.state = EnemyState::Dead;
            self.flipped = false;
            self.vy = FIRE_KNOCKOUT;
            self.vx = dir * FIRE_DRIFT;
        }
        Some(true)
    }

    /// 0x0804955C then 0x080493AC: state 6, speed byte 0xB4 + (random & 0x1F) up, and
    /// 0x08169D80[side] = -8 / 8 away (half as much again in water) plus half the player's
    /// speed; contact ignored for 12 frames. Paratroopas lose their wings (0x0816966C).
    fn slide_knock_out(&mut self, player: &Player) {
        match self.kind {
            PARATROOPA | FLYING_PARATROOPA => self.kind = KOOPA,
            RED_PARATROOPA => self.kind = RED_KOOPA,
            _ => {}
        }
        let mut vx = -toward(player, self.x) * TAIL_DRIFT / 16;
        if self.in_water {
            vx += vx >> 1;
        }
        vx += (player.vx / 16) >> 1;
        self.state = EnemyState::Dead;
        self.flipped = false;
        self.vx = vx * 16;
        self.vy = (SLIDE_KNOCKOUT + (self.rand & 0x1F) as i32) * 16;
        self.grace = TAIL_GRACE;
    }

    /// Knocked out by a shell moving in direction `dir`.
    fn knock_out(&mut self, dir: i32) {
        if self.is_plant() {
            self.puff();
            return;
        }
        self.state = EnemyState::Dead;
        self.vy = KNOCKOUT_SPEED;
        self.vx = dir * KNOCKOUT_DRIFT;
    }

    /// Sprite cell for this frame: the Goomba's `walker.png` or the Koopa sheet. `frame` is
    /// the global frame counter (the spinning shell uses 0x03003CF6 >> 1).
    pub fn sprite_cell(&self, frame: u32) -> usize {
        match (self.state, self.kind) {
            // 0x0805564C: frame (+0x3C >> 3) & 1, +2 (no stem) while less than 0x11 px out.
            (EnemyState::Plant { .. }, _) => {
                // (A ceiling plant's draw flips this too: its +2 frames are the ones with
                // the stem, shown near home where it hangs out of its pipe.)
                let low = if self.home_y - self.px().1 < PLANT_LOW { PIRANHA_LOW } else { 0 };
                let frame = ((self.chomp >> 3) & 1) as usize + low;
                if self.is_fire_plant() {
                    sma4_assets::fire_piranha_cell(self.looks_right, self.looks_up, frame)
                } else {
                    frame
                }
            }
            (EnemyState::Puff(t), _) => (PUFF_FRAMES as usize - 1).saturating_sub((t >> 3) as usize),
            (EnemyState::Squished(_), _) => WALKER_SQUISHED,
            // Dry Bones' sheet is its frame +0x17 (0x0806EC40: 0-1 standing, 2-3 the heap).
            (EnemyState::Walking, DRY_BONES | CEILING_BUZZY) | (EnemyState::Collapsed { .. }, _) => self.body as usize,
            (EnemyState::Dead, DRY_BONES) => 0,
            (EnemyState::Walking, PARATROOPA) => ((self.age >> 2) & 3) as usize,
            // 0x08053CDC / 0x080539E8: cells by +0x3A >> 1 (body (+0x3A >> 3) & 1, wing by
            // (+0x3A + 2) & 4).
            (EnemyState::Walking, RED_PARATROOPA | FLYING_PARATROOPA) => ((self.walk_count >> 1) & 7) as usize,
            // 0x08053E9C: body frame (frame counter >> 3) & 1; 0x08053D88 wings 0x107 while
            // +0x3C bit 3 is set, else 0x108.
            (EnemyState::Walking, PARAGOOMBA) => {
                sma4_assets::paragoomba_cell(((frame >> 3) & 1) as usize, self.wings_drawn & 8 != 0)
            }
            // 0x08068BB8: frame = walk step (+0x3B bit 4) + 2 while throwing (+0x23).
            (EnemyState::Walking, BOOMERANG_BRO | HAMMER_BRO) => sma4_assets::boomerang_bro_cell(
                self.facing_right,
                self.hop_timer != 0,
                ((self.walk_count >> 4) & 1) as usize,
            ),
            (EnemyState::Dead, BOOMERANG_BRO | HAMMER_BRO) => sma4_assets::boomerang_bro_cell(self.facing_right, false, 0),
            (EnemyState::Walking, MICRO_PARAGOOMBA) => sma4_assets::paragoomba_cell(self.body as usize, self.wings_drawn & 8 != 0),
            // 0x08053704: frame (+0x3A >> 2) & 1.
            (EnemyState::Walking, WALKER) => ((self.walk_count >> 2) & 1) as usize,
            (EnemyState::Walking, _) => (self.age / 8 % 2) as usize,
            (EnemyState::Shell(t) | EnemyState::Carried(t), _) => {
                let legs = t < SHELL_LEGS_BELOW && t & SHELL_LEG_MASKS[(t >> 4) as usize] != 0;
                if legs { KOOPA_SHELL_WAKING } else { KOOPA_SHELL }
            }
            (EnemyState::Kicked, _) => KOOPA_SPIN + ((frame >> 1) & 3) as usize,
            (EnemyState::Dead, WALKER) => 0,
            (EnemyState::Dead, _) => KOOPA_SHELL,
            // 0x0804448C sets frame +0x17 = 2 (0x080470B8 draws it behind the tiles, where
            // little of it shows); the port shows the first walking cell.
            (EnemyState::Sinking(_), _) => 0,
        }
    }
}

/// A carried shell touching another live object (0x08043434 -> 0x08048868, while its
/// +0x24 grace is 0): both are knocked out (state 6, speed byte 0xD0; the other moves
/// 0x0816944A[side] = -8 / 8 away from the player). Returns where the shell was, for the
/// 100-point popup (0x08093654 with chain 0).
pub fn carried_hits(enemies: &mut [Enemy], player: &Player) -> Option<(i32, i32)> {
    let c = enemies.iter().position(|e| matches!(e.state, EnemyState::Carried(_)) && e.grace == 0)?;
    // 0x08048868 widens its box by 2 px upward; 0x0804A038 has just placed it on the screen.
    let (x, w, y, h) = OBJECT_BOX;
    let at = enemies[c].px();
    let hit = first_touched(enemies, c, at, (x, w, y - 2, h + 2), |e| !e.is_plant())?;
    let before = enemies[hit].slot < enemies[c].slot;
    let o = &mut enemies[hit];
    o.state = EnemyState::Dead;
    o.flipped = false;
    o.vy = KNOCKOUT_SPEED;
    if before {
        o.step_as_hit();
    }
    o.vx = -toward(player, o.x) * CARRY_KNOCK_DRIFT;
    let shell = &mut enemies[c];
    shell.state = EnemyState::Dead;
    shell.vy = KNOCKOUT_SPEED;
    Some(at)
}

/// 0x08048790: the first other live object, from the highest slot down, whose box touches `b`
/// at `at`. Objects run from the highest slot down, each drawn as it runs: those above slot
/// `i`'s are where this frame drew them, those below still where the last one did.
fn first_touched(enemies: &[Enemy], i: usize, at: (i32, i32), b: (i32, i32, i32, i32), wanted: impl Fn(&Enemy) -> bool) -> Option<usize> {
    let mut order: Vec<usize> = (0..enemies.len()).filter(|&j| j != i).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(enemies[j].slot));
    order.into_iter().find(|&j| {
        let o = &enemies[j];
        let there = if o.slot > enemies[i].slot { o.shown.map_or(o.px(), |s| s.0) } else { o.seen.unwrap_or(o.px()) };
        o.reachable() && wanted(o) && boxes_touch(at, b, there, o.object_box())
    })
}

/// Column of an object's probe (0x08045FE4): left of the level it is column 0's.
fn probe_col(x: i32) -> i32 {
    x.max(0).div_euclid(TILE_PX)
}

/// 0x08048718 for two objects' boxes (x, width, y, height from their positions).
fn boxes_touch(a: (i32, i32), (ax, aw, ay, ah): (i32, i32, i32, i32), b: (i32, i32), (bx, bw, by, bh): (i32, i32, i32, i32)) -> bool {
    let near = |a: i32, aw: i32, b: i32, bw: i32| if a <= b { b - a <= aw } else { a - b <= bw };
    near(a.0 + ax, aw, b.0 + bx, bw) && near(a.1 + ay, ah, b.1 + by, bh)
}

/// The object loop 0x08044AF0 runs the slots from high to low: what the higher ones do to the
/// lower ones before those move, on the places the last frame drew.
pub fn meet(enemies: &mut [Enemy], level: &Level, camera: (i32, i32), frame: u32) {
    let mut order: Vec<usize> = (0..enemies.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(enemies[i].slot));
    for (n, &i) in order.iter().enumerate() {
        match enemies[i].state {
            EnemyState::Shell(_) => turn_from_shell(enemies, i, camera, frame),
            EnemyState::Walking | EnemyState::Collapsed { .. } => meet_walkers(enemies, i, &order[n + 1..], level, camera, frame),
            _ => {}
        }
    }
}

/// 0x080438BC, at the end of a resting shell's main on every other frame: enemies walking in
/// lower slots that touch it turn away from it (types with 0x0816A770 bit 0x10), both on the
/// screen (0x08049D00).
fn turn_from_shell(enemies: &mut [Enemy], i: usize, camera: (i32, i32), frame: u32) {
    let shell = enemies[i];
    let Some((at, _)) = shell.shown else { return };
    if (shell.slot as u32 + frame) & 1 != 0 || !shell.is_koopa() || !shell.in_view(camera, true) {
        return;
    }
    for e in enemies.iter_mut().filter(|e| e.slot < shell.slot && e.state == EnemyState::Walking) {
        let Some((there, _)) = e.shown else { continue };
        if e.view.0 && boxes_touch(at, OBJECT_BOX, there, e.object_box()) {
            e.face(there.0 >= at.0);
        }
    }
}

/// 0x0805353C, in the mains of the Goomba, Koopas, Buzzy (0x08053704, 0x080538FC) and Dry Bones
/// (0x0806EDE8) on even frames, away from walls: a walker turns away from one in a lower slot
/// that it touches, and that one from it; a resting shell only turns the walker (0x080534B0).
/// The last one it finds decides. The slope follow (+0x33) of two walkers changes sign too.
fn meet_walkers(enemies: &mut [Enemy], i: usize, lower: &[usize], level: &Level, camera: (i32, i32), frame: u32) {
    let me = enemies[i];
    if frame & 1 != 0
        || !matches!(me.kind, WALKER | KOOPA | RED_KOOPA | PARATROOPA | BUZZY | DRY_BONES)
        || me.fresh
        || me.emerging > 0
        || me.turn_wait > 1
        || !me.in_view(camera, false)
    {
        return;
    }
    // 0x080538FC looks before it moves, the others after; only the Dry Bones draws, and so
    // sets the place its box is at, after the move as well.
    let mut moved = me;
    let wall = if me.kind == RED_KOOPA {
        me.at_wall
    } else {
        moved.vx = me.walk_speed();
        moved.move_x(level)
    };
    if wall {
        return;
    }
    let at = if me.kind == DRY_BONES { moved.px() } else { me.px() };
    for &j in lower {
        let e = &mut enemies[j];
        let walks = match e.state {
            EnemyState::Walking => true,
            EnemyState::Shell(_) | EnemyState::Collapsed { .. } => false,
            _ => continue,
        };
        if !matches!(e.kind, WALKER | KOOPA | RED_KOOPA | PARATROOPA | RED_PARATROOPA | FLYING_PARATROOPA | BUZZY | DRY_BONES)
            || e.fresh
            || e.emerging > 0
            || e.at_wall
            || !e.view.1
            || !boxes_touch(at, OBJECT_BOX, e.px(), e.object_box())
        {
            continue;
        }
        let right = e.x < moved.x;
        if walks {
            e.face(!right);
        }
        let follow = !matches!(e.state, EnemyState::Shell(_));
        if follow {
            e.slope_drop = -e.slope_drop;
        }
        let me = &mut enemies[i];
        // 0x08053704 has taken this frame's speed from the facing already.
        if matches!(me.kind, RED_KOOPA | DRY_BONES) {
            me.face(right);
            me.slope_drop = if follow { -me.slope_drop } else { me.slope_drop };
        } else {
            me.turn_after = Some((right, follow != me.turn_after.is_some_and(|t| t.1)));
        }
    }
}

/// 0x0816944A: an object hit by the carried shell moves away at speed byte 8.
const CARRY_KNOCK_DRIFT: i32 = 8 * 16;

/// Kicked shells knock out enemies they touch, one a frame, on the frames their slot picks
/// (0x08042C10); two sliding shells knock each other out. A shell dropped from a ceiling does so
/// too: +0x6B only keeps it from the special blocks of 0x08077C00. Returns (the shell's
/// top-left, the chain, whether it sounds) for the score popups (0x08093654 with the +0x38
/// counters).
pub fn shell_hits(enemies: &mut [Enemy], frame: u32) -> Vec<((i32, i32), u16, bool)> {
    let mut out = Vec::new();
    let mut order: Vec<usize> = (0..enemies.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(enemies[i].slot));
    for i in order {
        if enemies[i].state != EnemyState::Kicked || (enemies[i].slot as u32 + frame) & 1 == 0 {
            continue;
        }
        let at = enemies[i].drawn.unwrap_or(enemies[i].px());
        let Some(j) = first_touched(enemies, i, at, OBJECT_BOX, |_| true) else { continue };
        let dir = if enemies[i].vx < 0 { -1 } else { 1 };
        let place = enemies[i].px();
        if enemies[j].state == EnemyState::Kicked {
            out.push((place, enemies[j].knockouts, false));
            enemies[i].knock_out(-dir);
        }
        let before = enemies[j].slot < enemies[i].slot;
        enemies[j].knock_out(dir);
        if before && enemies[j].state == EnemyState::Dead {
            enemies[j].step_as_hit();
        }
        out.push((place, enemies[i].knockouts, true));
        enemies[i].knockouts += 1;
    }
    out
}

/// Goomba pipe (generator kind 6, handler 0x0809006C; slots 0x03007848 + 0xA54, eight,
/// newest first): every 0x70 frames, three times out of four, a Goomba comes out of the
/// pipe's mouth, 3 px above the entry's row, walking right for 0x28 frames before it
/// starts to fall and collide; only while the player is to the right of the pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoombaPipe {
    /// The list entry's position, px.
    pub x: i32,
    pub y: i32,
    /// +0x0A: frames to the next Goomba (0x60 at first, 0x0804B460).
    timer: u8,
    /// +0x0C: Goombas tried so far; every fourth is skipped.
    count: u8,
}

/// Generator slots (0x08090448 runs eight).
pub const GENERATOR_SLOTS: usize = 8;
/// Goombas from pipes take object slots 4..0 (0x0804CB98).
pub const PIPE_GOOMBA_SLOTS: usize = 5;
const PIPE_FIRST: u8 = 0x60;
const PIPE_EVERY: u8 = 0x70;
const PIPE_EMERGE: u8 = 0x28;
const PIPE_RISE: i32 = 3;
/// Off-screen removal (0x0804A0C4, table 0x08169DA8): more than 0x120 px right of the
/// camera, or 0x40 px left of it.
const OFFSCREEN_RIGHT: i32 = 0x120;
/// ... and any fallen this far, whatever the counter.
const OFFSCREEN_DOWN: i32 = 0x200;
const OFFSCREEN_LEFT: i32 = 0x40;
const OFFSCREEN_RIGHT_WIDE: i32 = 0x140;
const OFFSCREEN_LEFT_WIDE: i32 = 0x60;
/// 0x08169DA8[2] / [3]: the flying green Paratroopa's (0x0804A1B4).
const OFFSCREEN_RIGHT_FAR: i32 = 0x180;
const OFFSCREEN_LEFT_FAR: i32 = 0x80;
/// 0x08045E00's depth: feet this far into a tile don't land on it.
const FLOOR_DEPTH: i32 = 6;

/// 0x0804B768: list objects take the highest free slot from here down (0xF: goal card).
pub(crate) const LIST_SLOT_TOP: u8 = 0xE;
/// No object slot given yet.
pub const NO_SLOT: u8 = 0xFF;

/// 0x0804B768: the highest free object slot from 0xE down.
pub(crate) fn top_free_slot(used: impl Iterator<Item = u8> + Clone) -> u8 {
    (0..=LIST_SLOT_TOP).rev().find(|&i| !used.clone().any(|u| u == i)).unwrap_or(0)
}

impl GoombaPipe {
    pub fn new(s: &EnemySpawn) -> Self {
        Self { x: s.col as i32 * TILE_PX, y: s.row as i32 * TILE_PX, timer: PIPE_FIRST, count: 0 }
    }

    /// One frame (the loop counts the timer down first). `room` is whether one of the
    /// five object slots is free.
    pub fn step(&mut self, player: &Player, room: bool) -> Option<Enemy> {
        self.timer = self.timer.saturating_sub(1);
        if self.timer != 0 {
            return None;
        }
        self.timer = PIPE_EVERY;
        self.count = self.count.wrapping_add(1);
        // 0x08049F48 must say the player is right of the mouth (kind 6; kind 5 = left).
        if self.count & 3 == 0 || !room || toward(player, self.x * SUB) < 0 {
            return None;
        }
        let mut e = Enemy::spawn_at(WALKER, self.x, self.y - PIPE_RISE, player);
        e.vx = WALK_SPEED;
        e.emerging = PIPE_EMERGE;
        e.from_pipe = true;
        Some(e)
    }
}

impl Enemy {
    /// 0x0804A0C4 as it runs: on frames where (slot + frame counter 0x03003AE8) & 3 is 0
    /// the right limit (camera + 0x120) is tested, at 2 the left one (camera - 0x40).
    pub fn leaves(&self, camera_x: i32, counter: u32) -> bool {
        self.leaves_by(camera_x, counter, (OFFSCREEN_RIGHT, OFFSCREEN_LEFT))
    }

    fn leaves_by(&self, camera_x: i32, counter: u32, (right, left): (i32, i32)) -> bool {
        // Left of the level the ROM divides toward 0.
        let x = self.x / SUB;
        match (self.slot as u32 + counter) & 3 {
            0 => x > camera_x + right,
            // (camera - left - x) >> 8 as a byte, sign flipped: gone from camera - left on.
            2 => x <= camera_x - left,
            _ => false,
        }
    }

    /// Which of 0x03003879's bytes it reads: its slot (0x03007848 + 0xBD0) when it came from
    /// the list (mGBA, 0x59: the Angry Sun in slot 0xE circles 0x0816E636[that byte & 3]),
    /// else its place in the port's list.
    pub fn rand_slot(&self, index: usize) -> usize {
        if self.record.is_some() { self.slot as usize } else { index }
    }

    /// The off-screen test of the mains the port knows (0x0804A0C4 with 0x08169DA8[param]):
    /// the Goomba / Koopa / Paratroopa / Buzzy main 0x08053704 calls 0x0804A1A8 (param 4: the
    /// camera plus 0x140 / minus 0x60), the red Koopa 0x080538FC, red Paratroopa 0x08053CDC
    /// and Piranha Plant 0x08055C88 mains 0x0804A1C0 (param 0: 0x120 / 0x40), the flying green
    /// Paratroopa 0x08053C04 0x0804A1B4 (param 2: 0x180 / 0x80). mGBA, 0x59: a Venus
    /// Fire Trap left behind is freed and comes back with its column.
    // TODO(re): the other mains and states (shells) have their own.
    pub fn list_leaves(&self, camera_x: i32, counter: u32) -> bool {
        let limits = match (self.state, self.kind) {
            // The green Cheep Cheep's 0x0805455C, state 2, also 0x0804A1A8 (mGBA, World 2-2).
            (EnemyState::Walking, WALKER | KOOPA | PARATROOPA | BUZZY | GREEN_CHEEP) => (OFFSCREEN_RIGHT_WIDE, OFFSCREEN_LEFT_WIDE),
            // The Boo's 0x0804FC28 also 0x0804A1C0 (mGBA, 0x18E: freed past camera + 0x120).
            (EnemyState::Walking, RED_KOOPA | RED_PARATROOPA | BOO) | (EnemyState::Plant { .. }, _) => (OFFSCREEN_RIGHT, OFFSCREEN_LEFT),
            // The Dry Bones' 0x0806EDE8 and the Thwomp's 0x0806E8F0 too (mGBA, 0x18E), and the
            // ceiling Buzzy's 0x08052084.
            (EnemyState::Walking, DRY_BONES | THWOMP | CEILING_BUZZY) | (EnemyState::Collapsed { .. }, _) => (OFFSCREEN_RIGHT, OFFSCREEN_LEFT),
            // Sliding shells, in 0x08042E2C at the end of their main 0x080441A4 (mGBA, 0x040: a
            // dropped ceiling Buzzy's is freed there and the Buzzy can come back).
            // Resting ones too, in 0x08043984.
            (EnemyState::Kicked | EnemyState::Shell(_), _) => (OFFSCREEN_RIGHT, OFFSCREEN_LEFT),
            // 0x08053C04: 0x0804A1B4 (param 2).
            (EnemyState::Walking, FLYING_PARATROOPA) => (OFFSCREEN_RIGHT_FAR, OFFSCREEN_LEFT_FAR),
            _ => return false,
        };
        self.record.is_some() && (self.px().1 >= OFFSCREEN_DOWN || self.leaves_by(camera_x, counter, limits))
    }

    /// 0x080437A8, first thing in a knocked-out object's main 0x0804448C (state 6): fallen to
    /// y 0x200, or more than 0x80 px left of the camera or past 0x16F, it frees its slot
    /// (0x08044EE0), but not its record: it does not come back.
    pub fn dead_gone(&self, camera_x: i32) -> bool {
        let (x, y) = self.px();
        self.state == EnemyState::Dead && (y >= OFFSCREEN_DOWN || !(-0x80..=0x16F).contains(&(x - camera_x)))
    }

    /// 0x0804A0C4: off the screen for good.
    pub fn off_screen(&self, camera: (i32, i32)) -> bool {
        let x = self.px().0;
        x > camera.0 + OFFSCREEN_RIGHT || x < camera.0 - OFFSCREEN_LEFT
    }
}

/// Enemy list of a level, spawning entries as the camera reaches their column (0x0804C92C
/// -> 0x0804BC6C, every frame).
#[derive(Debug, Clone, Default)]
pub struct Spawner {
    pending: Vec<EnemySpawn>,
    /// Camera x last frame; `None` until the level-start sweep has run.
    camera_x: Option<i32>,
    /// Scrolling left (0x03003AFE = 1; set by the camera update 0x0809869C).
    left: bool,
    /// That side as this frame's scroll left it: it can change with the camera at rest
    /// (mGBA, 0x040: turning round spawns the other edge's Buzzy). `None` without a scroll:
    /// `left` then goes by the camera's moves.
    pub(crate) side: Option<bool>,
    /// The goal card's column was reached.
    goal: bool,
    /// An autoscroll entry's column was reached: its row.
    autoscroll: Option<u8>,
    /// Lifts whose column was reached.
    lifts: Vec<EnemySpawn>,
    /// Advance Coins whose column was reached, and the level's coin quota entry (row byte).
    advance: Vec<EnemySpawn>,
    quota: Option<EnemySpawn>,
    /// Mini-fortress objects and level settings whose column was reached
    /// (`crate::fortress::OBJECTS`).
    fortress: Vec<EnemySpawn>,
    /// The airship's generators and propellers whose column was reached (`crate::ship`).
    ship: Vec<EnemySpawn>,
    /// The camera bands (0xE0 / 0xE1 pairs) of the list, for the object slots they hold.
    bands: Vec<BandSlot>,
    /// Camera halls whose object came up (`crate::camera_zones`, by number).
    halls: Vec<usize>,
}

/// A camera band's object (`crate::camera_zones` does its work): it takes a slot when the
/// column of one of its ends comes up (the other end, spawned later, deletes itself: its
/// init sees the band's flag, 0x08057AA4), and frees it off screen (0x08057FD8: the right
/// end more than 0x40 px left of the camera, or the left end past camera + 0x12F). The
/// slots count for the others' off-screen test, which is phased by them (mGBA, 0x18E: the
/// Thwomps spawn in slots 0xC, 0xB, 0xA next to its band in 0xD).
#[derive(Debug, Clone, Copy)]
struct BandSlot {
    /// The band's own slot byte (extra byte 1): two bands can start on one column (0x040).
    band: u8,
    /// A camera hall's (0xCA / 0xCB, which has no slot byte) number: the same life.
    hall: Option<usize>,
    left: i32,
    right: i32,
    slot: u8,
}

impl Spawner {
    pub fn new(list: &[EnemySpawn]) -> Self {
        // TODO(re): other enemy types.
        let wanted = |k: &u16| {
            SUPPORTED.contains(k)
                || [GOOMBA_PIPE, crate::goal::GOAL, crate::autoscroll::AUTOSCROLL, crate::lifts::LIFT, crate::lifts::RIGHT_LIFT, crate::advance_coin::COIN, crate::advance_coin::QUOTA].contains(k)
                || crate::fortress::OBJECTS.contains(k)
                || crate::ship::handles(*k)
        };
        let halls = crate::camera_zones::hall_ends(list).enumerate().map(|(i, (l, right))| BandSlot {
            band: 0,
            hall: Some(i),
            left: l.col as i32 * TILE_PX,
            right,
            slot: NO_SLOT,
        });
        let bands = crate::camera_zones::band_ends(list).map(|(band, l, r)| BandSlot { band, hall: None, left: l, right: r, slot: NO_SLOT }).chain(halls).collect();
        let band = |k: u16| {
            use crate::camera_zones::{BAND_LEFT, BAND_RIGHT, HALL_LEFT, HALL_RIGHT};
            [BAND_LEFT, BAND_RIGHT, HALL_LEFT, HALL_RIGHT].contains(&k)
        };
        Self { pending: list.iter().copied().filter(|e| wanted(&e.kind) || band(e.kind)).collect(), bands, ..Self::default() }
    }

    /// The object slots the camera bands and halls hold.
    pub(crate) fn band_slots(&self) -> impl Iterator<Item = u8> + '_ {
        self.bands.iter().map(|b| b.slot).filter(|&s| s != NO_SLOT)
    }

    /// 0x08057FD8, the bands' off-screen test.
    pub(crate) fn step_bands(&mut self, camera_x: i32) {
        for b in &mut self.bands {
            if crate::camera_zones::ends_off_screen(b.left, b.right, camera_x) {
                b.slot = NO_SLOT;
            }
        }
    }

    /// The columns (left edge, px) whose entries spawn this frame: on the first frame
    /// everything from camera - 0x40 to camera + 0x110 (0x0804C440), then the one column at
    /// the edge the camera scrolls toward. Entries match their column exactly (x & 0xFFF0).
    fn columns(&mut self, camera_x: i32) -> Vec<i32> {
        let Some(last) = self.camera_x.replace(camera_x) else {
            let (first, end) = ((camera_x + START_FIRST) & !0xF, (camera_x + START_LAST) & !0xF);
            return (first..=end).step_by(16).map(|c| c + SPAWN_BEHIND).collect();
        };
        if let Some(side) = self.side {
            self.left = side;
        } else if camera_x != last {
            self.left = camera_x < last;
        }
        vec![(camera_x + if self.left { SPAWN_BEHIND } else { SPAWN_AHEAD }) & !0xF]
    }

    /// Moves list entries whose column came up into `active`, Goomba pipes into `pipes`
    /// (0x0804B460 shifts the eight generator slots and puts the new one first). Columns
    /// left of the level never spawn anything (the page test fails on them).
    /// `taken`: the other objects' slots (the block items').
    pub fn spawn(&mut self, camera_x: i32, player: &Player, active: &mut Vec<Enemy>, pipes: &mut Vec<GoombaPipe>, taken: &[u8]) {
        let columns = self.columns(camera_x);
        let mut goal = false;
        let mut autoscroll = None;
        let lifts = &mut self.lifts;
        let advance = &mut self.advance;
        let quota = &mut self.quota;
        let fortress = &mut self.fortress;
        let ship = &mut self.ship;
        let bands = &mut self.bands;
        let halls = &mut self.halls;
        self.pending.retain(|s| {
            let x = s.col as i32 * TILE_PX;
            if !columns.contains(&x) {
                return true;
            }
            match s.kind {
                crate::camera_zones::BAND_LEFT
                | crate::camera_zones::BAND_RIGHT
                | crate::camera_zones::HALL_LEFT
                | crate::camera_zones::HALL_RIGHT => {
                    let hall = s.kind == crate::camera_zones::HALL_LEFT || s.kind == crate::camera_zones::HALL_RIGHT;
                    let held: Vec<u8> = active.iter().map(|a| a.slot).chain(taken.iter().copied()).chain(bands.iter().map(|b| b.slot)).collect();
                    if let Some(b) = bands.iter_mut().find(|b| b.hall.is_some() == hall && (hall || b.band == s.extra[0]) && (b.left == x || b.right == x))
                        && b.slot == NO_SLOT
                    {
                        b.slot = top_free_slot(held.into_iter());
                        halls.extend(b.hall);
                    }
                    return true;
                }
                GOOMBA_PIPE => {
                    pipes.insert(0, GoombaPipe::new(s));
                    pipes.truncate(GENERATOR_SLOTS);
                }
                crate::goal::GOAL => goal = true,
                crate::autoscroll::AUTOSCROLL => autoscroll = Some(s.row),
                crate::lifts::LIFT | crate::lifts::RIGHT_LIFT => lifts.push(*s),
                crate::advance_coin::COIN | crate::advance_coin::COIN_LIVES => advance.push(*s),
                crate::advance_coin::QUOTA => *quota = Some(*s),
                k if crate::fortress::OBJECTS.contains(&k) => fortress.push(*s),
                k if crate::ship::handles(k) => ship.push(*s),
                _ => {
                    let mut e = Enemy::spawn(s, player);
                    e.fresh = true;
                    e.record = Some(*s);
                    e.slot = top_free_slot(active.iter().map(|a| a.slot).chain(taken.iter().copied()).chain(bands.iter().map(|b| b.slot)));
                    active.push(e);
                }
            }
            false
        });
        self.goal |= goal;
        self.autoscroll = self.autoscroll.or(autoscroll);
    }

    /// 0x08049D14: a record whose object left the screen can spawn again.
    pub fn release(&mut self, record: EnemySpawn) {
        self.pending.push(record);
    }

    /// Camera halls whose object came up.
    pub(crate) fn take_halls(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.halls)
    }

    /// Lifts whose column came up.
    pub fn take_lifts(&mut self) -> Vec<EnemySpawn> {
        std::mem::take(&mut self.lifts)
    }

    /// Advance Coins whose column came up.
    pub fn take_advance_coins(&mut self) -> Vec<EnemySpawn> {
        std::mem::take(&mut self.advance)
    }

    /// The coin quota entry's column came up (once).
    pub fn take_quota(&mut self) -> Option<EnemySpawn> {
        self.quota.take()
    }

    /// The airship's generators and propellers whose column came up.
    pub fn take_ship(&mut self) -> Vec<EnemySpawn> {
        std::mem::take(&mut self.ship)
    }

    /// Mini-fortress objects whose column came up.
    pub fn take_fortress(&mut self) -> Vec<EnemySpawn> {
        std::mem::take(&mut self.fortress)
    }

    /// An autoscroll entry's column came up (once): its row.
    pub fn take_autoscroll(&mut self) -> Option<u8> {
        self.autoscroll.take()
    }

    /// The goal card's column came up (once).
    pub fn take_goal(&mut self) -> bool {
        std::mem::take(&mut self.goal)
    }
}

/// A fireball spat by a Venus Fire Trap: projectile slot type 5 (0x03007848 + 0x8EC +
/// i * 0x18), handler 0x0808D774 in table 0x08170BB4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fireball {
    /// Top-left, 1/256 px (+0 / +4).
    pub x: i32,
    pub y: i32,
    /// Speeds in 1/16 px per frame (+0x0A / +0x08).
    pub vx: i32,
    pub vy: i32,
    /// Frame counter +0x13, +1 per frame: the spin is (counter >> 2) & 3.
    pub age: u8,
}

/// Fireball speeds 0x0816E618 (y) / 0x0816E61A (x): [near, far]; far when the player is
/// 0x50 px or more away ((u8)(dx + 0x50) > 0x9F).
const FIRE_VY: [i32; 2] = [0x0B, 0x05];
const FIRE_VX: [i32; 2] = [0x0B, 0x0E];
const FIRE_FAR: u8 = 0x50;
/// Spawn point (0x08055938): plant x + 3 px, plant y (+16 for ceiling plants).
const FIRE_DX: i32 = 3;
/// Projectiles a fire plant can use: 0x0808C950 searches slots 3 down to 0.
pub const FIREBALL_SLOTS: usize = 4;
/// Player contact (0x0808CC9C): (fy - player y - 0x08170A9C[big] + 8) as u16 below
/// 0x08170A9E[big], and (fx - player x + 6) as u16 below 0x10; big = not small.
const FIRE_TOP: [i32; 2] = [0x12, 0x0A];
const FIRE_H: [i32; 2] = [0x10, 0x16];
const FIRE_W: i32 = 0x10;

impl Fireball {
    /// 0x08055938: aimed at the player whose 16x32 frame is at (fx, fy) from a plant at
    /// (x, y), all in px.
    fn spat(x: i32, y: i32, fx: i32, fy: i32) -> Self {
        let far = ((fx - x) as u8).wrapping_add(FIRE_FAR) > 0x9F;
        let far = far as usize;
        let up = (fy - y) < 0;
        let left = (fx - x) < 0;
        Self {
            x: (x + FIRE_DX) * SUB,
            y: y * SUB,
            vx: if left { -FIRE_VX[far] } else { FIRE_VX[far] },
            vy: if up { -FIRE_VY[far] } else { FIRE_VY[far] },
            age: 0,
        }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    /// One frame (0x0808FB08 -> 0x0808D774). Returns false once it has left the screen
    /// (x more than 8 px left of the view or past 0xF8, y outside -0x14..0xEC), which the
    /// dispatcher tests before moving it.
    pub fn step(&mut self, camera: (i32, i32)) -> bool {
        let (x, y) = self.px();
        let (sx, sy) = (x - camera.0, y - camera.1);
        if !(-8..0xF8).contains(&sx) || !(-0x14..0xEC).contains(&sy) {
            return false;
        }
        self.age = self.age.wrapping_add(1);
        // 0x0808D0C4 / 0x0808D0D4: a straight line.
        self.x += self.vx * 16;
        self.y += self.vy * 16;
        true
    }

    /// Spin frame 0-3, a cell of `sma4_assets::fireball_path` (h-flipped cells follow for
    /// fireballs flying left).
    pub fn frame(&self) -> usize {
        ((self.age >> 2) & 3) as usize
    }

    /// 0x0808CC9C: touches the player.
    pub fn touches(&self, player: &Player) -> bool {
        projectile_touches(self.px(), player)
    }
}

/// 0x0808CC9C: a projectile at `(x, y)` px touches the player.
pub(crate) fn projectile_touches((x, y): (i32, i32), player: &Player) -> bool {
    let (fx, fy) = player.frame();
    let big = (player.form != crate::player::Form::Small) as usize;
    let dy = (y - fy - FIRE_TOP[big] + 8) as u16;
    let dx = (x - fx + 6) as u16;
    dy < FIRE_H[big] as u16 && dx < FIRE_W as u16
}

/// A Boomerang Bro's boomerang: projectile type 2 (thrown by 0x08068B04, handler
/// 0x0808D378). It sits in the Bro's hand for 15 frames (0x0808C9AC: +0x14 low nibble),
/// then flies: across at +/-0x20 for the first 0x40 frames of +0x15, then 1 a frame back
/// toward -/+0x20, holding 0x30 frames at each end (0x08170ADE / 0x08170ADC); up and down
/// every other frame by 1 between -0x16, 0x12 and back to 0 (0x08170AE0). Coming back it
/// is caught by the Bro (0x0808D2D4). It hurts like a fireball (0x0808CC9C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boomerang {
    /// Sound effects started this frame (`crate::sound`).
    pub sounds: crate::sound::Sounds,
    /// Top-left, 1/256 px.
    pub x: i32,
    pub y: i32,
    /// Speeds in 1/16 px per frame (+0x0A / +0x08).
    pub vx: i32,
    vy: i32,
    /// +0x0C: direction step (bit 0: accelerate left), 0xFF once it no longer turns.
    dir: u8,
    /// +0x0D: vertical step.
    vert: u8,
    /// +0x13: spin counter.
    pub spin: u8,
    /// +0x15: frames before it may turn.
    hold: u8,
    /// Frames left in the Bro's hand (+0x14 & 0xF).
    pub held: u8,
    /// The thrower (`Enemy::id`).
    pub owner: u32,
    /// Projectile slot (0x0808C8FC: the highest free); the catch test runs on frames where
    /// slot + frame is even.
    pub slot: u8,
}

const BOOMERANG_VX: [i32; 2] = [0x20, -0x20];
const BOOMERANG_ACCEL: [i32; 2] = [1, -1];
const BOOMERANG_VY_END: [i32; 2] = [0x12, -0x12];
const BOOMERANG_VY: i32 = -0x16;
const BOOMERANG_HOLD: u8 = 0x40;
const BOOMERANG_TURN_HOLD: u8 = 0x30;
const BOOMERANG_IN_HAND: u8 = 0x0F;
/// In the hand (0x08170A90 / 0x08170A96, type 2): 8 px behind the facing, 3 px down.
const HAND_DX: i32 = 8;
const HAND_DY: i32 = 3;

impl Boomerang {
    /// 0x08068B04: at the Bro, speed 0x0816F042[side] (+0x20 toward a player on the right),
    /// direction 0x0816F044[side].
    fn thrown(bro: &Enemy, player: &Player) -> Self {
        let right = toward(player, bro.x) > 0;
        Self {
            sounds: Default::default(),
            x: bro.x,
            y: bro.y,
            vx: if right { 0x20 } else { -0x20 },
            vy: BOOMERANG_VY,
            dir: right as u8,
            vert: 0,
            spin: 0,
            hold: BOOMERANG_HOLD,
            held: BOOMERANG_IN_HAND,
            owner: bro.id,
            slot: PROJECTILE_SLOTS as u8 - 1,
        }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    /// Spin frame, a cell of `sma4_assets::boomerang_path` (flying left: the next four).
    pub fn cell(&self) -> usize {
        ((self.spin >> 2) & 3) as usize + if self.vx < 0 { sma4_assets::BOOMERANG_FRAMES as usize } else { 0 }
    }

    /// One frame (0x0808FB08 -> 0x0808D378). `owner` is the thrower if it is still alive.
    /// Returns false once it is gone (off the screen, caught, or its Bro is gone while it
    /// is held).
    pub fn step(&mut self, owner: Option<&Enemy>, player: &Player, camera: (i32, i32), frame: u32) -> bool {
        let (x, y) = self.px();
        if !(-8..0xF8).contains(&(x - camera.0)) || y - camera.1 + 0x14 >= 0x100 {
            return false;
        }
        self.hold = self.hold.saturating_sub(1);
        if self.held > 0 {
            // 0x0808C9AC: in the hand, the speed's sign following the Bro's facing.
            let Some(bro) = owner.filter(|b| b.state == EnemyState::Walking) else { return false };
            self.held -= 1;
            // 0x0808C9AC: let go, from its screen x.
            if self.held == 0 {
                self.sounds.play_at(crate::sound::BRO_THROW, self.px().0 - camera.0);
            }
            self.x = bro.x + if bro.facing_right { -HAND_DX } else { HAND_DX } * SUB;
            self.y = bro.y + HAND_DY * SUB;
            if (self.vx > 0) != bro.facing_right {
                self.vx = -self.vx;
                self.dir = self.dir.wrapping_add(1);
            }
            return true;
        }
        self.spin = self.spin.wrapping_add(1);
        // 0x0808D378: its whirr on frames with bits 1 and 3 clear.
        if frame & 10 == 0 {
            self.sounds.play_at(crate::sound::LARRY_SPIN, self.px().0 - camera.0);
        }
        let d = (self.dir & 1) as usize;
        if self.dir & 0x80 == 0 && self.hold == 0 {
            self.vx += BOOMERANG_ACCEL[d];
            if self.vx == BOOMERANG_VX[d] {
                self.hold = BOOMERANG_TURN_HOLD;
                self.dir = if self.vert != 0 { 0xFF } else { self.dir.wrapping_add(1) };
            }
        }
        if frame & 1 == 0 && (self.vert == 0 || self.vy != 0) {
            let v = (self.vert & 1) as usize;
            self.vy += BOOMERANG_ACCEL[v];
            if self.vy == BOOMERANG_VY_END[v] {
                self.vert += 1;
            }
        }
        self.x += self.vx * 16;
        self.y += self.vy * 16;
        // 0x0808D2D4: back home, the Bro catches it.
        if self.dir & 0x80 != 0
            && (self.slot as u32 + frame) & 1 == 0
            && let Some(bro) = owner.filter(|b| b.state == EnemyState::Walking)
        {
            let dy = ((self.y - (bro.y - 8 * SUB)) >> 8) - 8;
            let dx = (self.x - (bro.x - 8 * SUB)) >> 8;
            if (0..0x10).contains(&dy) && (0..0x10).contains(&dx) {
                return false;
            }
        }
        let _ = player;
        true
    }

    /// 0x0808CC9C, only once it has left the hand.
    pub fn touches(&self, player: &Player) -> bool {
        self.held == 0 && projectile_touches(self.px(), player)
    }
}

/// A Hammer Bro's hammer: projectile type 1 (thrown by 0x08068A84, handler 0x0808D280).
/// It starts at the Bro with speed -0x30 up and +/-0x12 across toward the player
/// (0x0816F040), sits in its hand for 15 frames (0x0808C9AC: +0x14 low nibble; 8 px behind
/// the facing, 3 down, the speed's sign following the facing; sound 0x8D on letting go),
/// then flies (0x0808D0E4): across at its speed, falling 2 faster a frame down to 0x6E,
/// spinning (+0x13 + 1 a frame; drawn 0x08170AA8[(+0x13 >> 2) & 7]). It hurts like a
/// fireball (0x0808CC9C) and goes through everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hammer {
    /// Sound effects started this frame (`crate::sound`).
    pub sounds: crate::sound::Sounds,
    /// Top-left, 1/256 px.
    pub x: i32,
    pub y: i32,
    /// Speeds in 1/16 px per frame (+0x0A / +0x08).
    pub vx: i32,
    vy: i32,
    /// +0x13: spin counter.
    pub spin: u8,
    /// Frames left in the Bro's hand (+0x14 & 0xF).
    pub held: u8,
    /// The thrower (`Enemy::id`).
    pub owner: u32,
    pub slot: u8,
}

const HAMMER_VX: i32 = 0x12;
const HAMMER_VY: i32 = -0x30;
const HAMMER_FALL: i32 = 2;
const HAMMER_MAX_FALL: i32 = 0x6E;

impl Hammer {
    fn thrown(bro: &Enemy, player: &Player) -> Self {
        let right = toward(player, bro.x) > 0;
        Self {
            sounds: Default::default(),
            x: bro.x,
            y: bro.y,
            vx: if right { HAMMER_VX } else { -HAMMER_VX },
            vy: HAMMER_VY,
            spin: 0,
            held: BOOMERANG_IN_HAND,
            owner: bro.id,
            slot: PROJECTILE_SLOTS as u8 - 1,
        }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    /// Spin frame, a cell of `sma4_assets::hammer_path` (flying left: the next eight).
    pub fn cell(&self) -> usize {
        ((self.spin >> 2) & 7) as usize + if self.vx < 0 { sma4_assets::HAMMER_FRAMES as usize } else { 0 }
    }

    /// One frame (0x0808FB08 -> 0x0808D280). `owner` is the thrower if it is still alive.
    /// Returns false once it is gone (off the screen, or its Bro is gone while it is held).
    pub fn step(&mut self, owner: Option<&Enemy>, camera: (i32, i32)) -> bool {
        let (x, y) = self.px();
        if !(-8..0xF8).contains(&(x - camera.0)) || y - camera.1 + 0x14 >= 0x100 {
            return false;
        }
        if self.held > 0 {
            let Some(bro) = owner.filter(|b| b.state == EnemyState::Walking) else { return false };
            self.held -= 1;
            if self.held == 0 {
                // 0x0808C9AC: from its screen x.
                self.sounds.play_at(crate::sound::BRO_THROW, x - camera.0);
            }
            self.x = bro.x + if bro.facing_right { -HAND_DX } else { HAND_DX } * SUB;
            self.y = bro.y + HAND_DY * SUB;
            if (self.vx > 0) != bro.facing_right {
                self.vx = -self.vx;
            }
            return true;
        }
        self.spin = self.spin.wrapping_add(1);
        self.x += self.vx * 16;
        self.y += self.vy * 16;
        if self.vy < HAMMER_MAX_FALL {
            self.vy += HAMMER_FALL;
        }
        true
    }

    /// 0x0808CC9C, only once it has left the hand.
    pub fn touches(&self, player: &Player) -> bool {
        self.held == 0 && projectile_touches(self.px(), player)
    }
}

/// The highest projectile slot not in `used` (0x0808C8FC searches 5 down to 0).
pub fn free_slot(used: impl Iterator<Item = u8> + Clone) -> Option<u8> {
    (0..PROJECTILE_SLOTS as u8).rev().find(|s| !used.clone().any(|u| u == *s))
}

/// Projectile slots 0x03007848 + 0x8EC + i * 0x18 (six in all) shared by fireballs and
/// Micro-Goombas; 0x0808C8FC gives a Micro-Goomba the first free one from the top.
pub const PROJECTILE_SLOTS: usize = 6;

/// A Micro-Goomba dropped by the 0x74 Paragoomba: projectile type 6, handler 0x0808D95C.
/// It sways down to the ground; touching the player it sticks (0x0808CAEC: +0x14 = 5)
/// and rides along, holding the player's speed down, until enough button presses shake it
/// off; then it falls upside down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MicroGoomba {
    /// Top-left of its 8x8 OBJ, 1/256 px (+0 / +4).
    pub x: i32,
    pub y: i32,
    /// Speeds in 1/16 px per frame (+0x0A / +0x08).
    vx: i32,
    vy: i32,
    /// +0x14: 0 falling, 1-5 stuck to the player (presses left to shake it off), negative
    /// shaken off.
    pub state: i8,
    /// +0x13: sway phase while falling, the ride's wobble while stuck.
    count: u8,
    /// Its projectile slot (0x0808C8FC); the projectile loop 0x0808FBD0 puts it in
    /// 0x03007848 + 0xBD0 while it runs.
    pub slot: u8,
    /// This frame's random byte for its slot (0x03003879[slot]), set by the game.
    pub rand: u8,
}

/// Falling (0x0808D95C, state 0): down to 0x10 by 1 a frame, swaying by 1 a frame between
/// +/-0x10 (0x08170B02 / 0x08170B04). Shaken off (0x0808D910 / 0x0808D0E4): speed -0x20 up,
/// +/-8 across, then +2 a frame down to 0x6E.
const MICRO_FALL: i32 = 0x10;
const MICRO_SWAY: i32 = 0x10;
const MICRO_OFF_VY: i32 = -0x20;
const MICRO_OFF_VX: i32 = 8;
const MICRO_OFF_FALL: i32 = 0x6E;
/// Stuck: 0x0808CAEC sets 5; +1 every 16 frames (back to 5), -1 per press.
const MICRO_GRIP: i8 = 5;
/// Buttons whose press shakes it (0x03003AEC's low byte: A, B, Select, Start, the pad).
const MICRO_SHAKE: u16 = 0xFF;

impl MicroGoomba {
    /// 0x08054028: dropped at `(x, y)` (1/256 px), still.
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y, vx: 0, vy: 0, state: 0, count: 0, slot: 0, rand: 0 }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x >> 8, self.y >> 8)
    }

    pub fn stuck(&self) -> bool {
        self.state > 0
    }

    /// Cell of `sma4_assets::micro_goomba_path`: the OBJ flips every 16 frames (0x03003CF6
    /// bit 4); shaken off it falls upside down.
    pub fn cell(&self, frame: u32) -> usize {
        if self.state < 0 {
            sma4_assets::MICRO_GOOMBA_OFF
        } else if frame & 0x10 != 0 {
            sma4_assets::MICRO_GOOMBA_FLIP
        } else {
            0
        }
    }

    /// One frame (0x0808FB08 -> 0x0808D95C). `pressed` are this frame's new buttons;
    /// `can_stick` is false while the player cannot be hit (0x0808CAEC). Returns false once
    /// it has left the screen (x more than 8 px off either side, or more than 0xEC px
    /// below the view's top; above it is fine for this type).
    pub fn step(&mut self, player: &Player, camera: (i32, i32), frame: u32, pressed: u16, can_stick: bool) -> bool {
        let (x, y) = self.px();
        if !(-8..0xF8).contains(&(x - camera.0)) || y - camera.1 + 0x14 >= 0x100 {
            return false;
        }
        match self.state {
            0 => {
                self.x += self.vx * 16;
                self.y += self.vy * 16;
                if self.vy < MICRO_FALL {
                    self.vy += 1;
                }
                let right = self.count & 1 == 0;
                self.vx += if right { 1 } else { -1 };
                if self.vx == if right { MICRO_SWAY } else { -MICRO_SWAY } {
                    self.count = self.count.wrapping_add(1);
                }
                // The draw's touch test (0x0808CC9C -> 0x0808CAEC).
                if can_stick && projectile_touches(self.px(), player) {
                    self.state = MICRO_GRIP;
                }
            }
            s if s < 0 => {
                self.x += self.vx * 16;
                self.y += self.vy * 16;
                if self.vy < MICRO_OFF_FALL {
                    self.vy += 2;
                }
            }
            s => {
                if s < MICRO_GRIP && frame & 0xF == 0 {
                    self.state += 1;
                }
                if pressed & MICRO_SHAKE != 0 {
                    self.state -= 1;
                    if self.state == 0 {
                        self.shake_off();
                    }
                }
                self.ride(player);
            }
        }
        true
    }

    /// 0x0808D95C while stuck: wobbles over the player's frame, 0-15 px down (8-15 for a
    /// small player) and -3..12 px across, on a triangle of +0x13.
    fn ride(&mut self, player: &Player) {
        self.count = self.count.wrapping_add(1);
        let tri = |v: u8| if v > 15 { (v ^ 0xF) & 0xF } else { v } as i32;
        let mut dy = tri((self.count >> 2) & 0x1F);
        if player.form == crate::player::Form::Small {
            dy = (dy >> 1) + 8;
        }
        let dx = tri(self.count & 0x1F) - 3;
        let (fx, fy) = player.frame();
        self.x = (fx + dx) * SUB;
        self.y = (fy + dy) * SUB;
    }

    /// 0x0808D910: flung up, to the right unless its slot's random byte
    /// (0x03003879[0x03007848 + 0xBD0]) has bit 7, then to the left.
    fn shake_off(&mut self) {
        self.state = -1;
        self.vy = MICRO_OFF_VY;
        self.vx = if self.rand & 0x80 == 0 { MICRO_OFF_VX } else { -MICRO_OFF_VX };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Buttons;

    /// 30x8 level with ground on the last row, a wall at column 20 and a ledge: no ground
    /// under columns 24-25.
    fn level() -> Level {
        let (w, h) = (30, 8);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            if !(24..26).contains(&x) {
                kinds[(h - 1) * w + x] = TileKind::Solid;
            }
        }
        kinds[6 * w + 20] = TileKind::Solid;
        Level::from_kinds(w, h, &kinds)
    }

    fn enemy(kind: u16, col: u16) -> EnemySpawn {
        EnemySpawn { kind, col, row: 6, ..Default::default() }
    }

    fn far_player() -> Player {
        Player::spawn(0, 0)
    }

    fn run(e: &mut Enemy, lvl: &Level, p: &Player, frames: u32) {
        for f in 0..frames {
            e.step(lvl, p, f);
        }
    }

    #[test]
    fn spawns_facing_the_player_and_walks_half_a_pixel_per_frame() {
        let lvl = level();
        let player = Player::spawn(2 * TILE_PX, 6 * TILE_PX - 16);
        let mut e = Enemy::spawn(&enemy(WALKER, 8), &player);
        assert!(e.vx < 0, "player is to the left");
        let x0 = e.px().0;
        run(&mut e, &lvl, &player, 20);
        assert_eq!(x0 - e.px().0, 10);
    }

    #[test]
    fn turns_around_at_walls() {
        let lvl = level();
        let player = Player::spawn(25 * TILE_PX, 6 * TILE_PX - 16);
        let mut e = Enemy::spawn(&enemy(WALKER, 17), &player);
        assert!(e.vx > 0);
        run(&mut e, &lvl, &player, 200);
        assert!(e.vx < 0);
        assert!(e.px().0 + SIZE <= 20 * TILE_PX);
    }

    #[test]
    fn landing_on_top_squishes_a_goomba_for_16_frames() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(WALKER, 8), &p0);
        e.step(&lvl, &p0, 0);
        let (ex, ey) = e.px();
        // Player feet 4 px into the enemy's top.
        let player = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&player), Contact::Stomped);
        let mut frames = 1;
        while e.step(&lvl, &p0, frames) {
            frames += 1;
        }
        assert_eq!(frames, SQUISH_FRAMES as u32);
    }

    #[test]
    fn touching_from_the_side_hurts_the_player() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(KOOPA, 8), &p0);
        e.step(&lvl, &p0, 0);
        let (ex, ey) = e.px();
        let player = Player::spawn(ex - 6, ey);
        assert_eq!(e.contact(&player), Contact::HurtPlayer);
    }

    #[test]
    fn green_koopa_walks_off_ledges_red_koopa_turns_back() {
        let lvl = level();
        let player = Player::spawn(29 * TILE_PX, 0);
        let mut green = Enemy::spawn(&enemy(KOOPA, 22), &player);
        let mut red = Enemy::spawn(&enemy(RED_KOOPA, 22), &player);
        run(&mut green, &lvl, &player, 120);
        run(&mut red, &lvl, &player, 120);
        assert!(green.px().1 > 6 * TILE_PX, "fell into the gap");
        assert_eq!(red.px().1, 6 * TILE_PX, "stayed on the ground");
        assert!(red.vx < 0, "turned around at the ledge");
    }

    #[test]
    fn a_walker_falls_once_its_middle_is_past_the_ledge() {
        // One floor probe, 8 px across (0x08169E78): mGBA, 0x18E's Dry Bones at x 0x2C780.
        let (w, h) = (12, 10);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[5 * w + 6..6 * w].fill(TileKind::Solid);
        let lvl = Level::from_kinds(w, h, &kinds);
        let p = Player::spawn(0, 4 * TILE_PX);
        for kind in [WALKER, DRY_BONES] {
            let mut e = Enemy::spawn_at(kind, 8 * TILE_PX, 4 * TILE_PX, &p);
            let mut f = 0;
            while e.vy == 0 && f < 400 {
                e.step(&lvl, &p, f);
                f += 1;
            }
            assert!(f > 1 && f < 400, "{kind:#x} walked, then fell");
            assert_eq!((e.x + 8 * SUB).div_euclid(SUB), 6 * TILE_PX - 1, "{kind:#x}");
        }
    }

    #[test]
    fn a_boo_counts_the_players_back_through_a_pause_but_holds_still() {
        // 0x0804FC28 with 0xBD1 set (mGBA, 0x18E's transit pipe).
        let mut p = Player::spawn(200, 100);
        p.facing_left = false;
        let mut b = Enemy::spawn_at(BOO, 40, 100, &p);
        for _ in 0..40 {
            b.pause(&p);
        }
        assert_eq!(b.boo.stare, BOO_STARE);
        assert_eq!((b.px(), b.vx, b.boo.moving), ((40, 100), 0, false));
        b.step_boo(&p, false);
        assert!(b.boo.started && b.vx > 0, "off on the first frame after");
    }

    #[test]
    fn stomped_koopa_becomes_a_shell_that_wakes_up_later() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(KOOPA, 8), &p0);
        e.step(&lvl, &p0, 0);
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex, ey + 4 - 16)), Contact::Stomped);
        assert_eq!(e.state, EnemyState::Shell(SHELL_TIMER));
        run(&mut e, &lvl, &p0, 30);
        assert_eq!(e.vx, 0, "friction stops it");
        // (0xFF - 0x5F) ticks every other frame, then 0x60 every frame.
        let mut frames = 0;
        while matches!(e.state, EnemyState::Shell(_)) {
            e.step(&lvl, &p0, frames);
            frames += 1;
        }
        assert!((410..=420).contains(&(frames + 30)), "woke after {} frames", frames + 30);
        assert_eq!(e.state, EnemyState::Walking);
    }

    #[test]
    fn touching_a_shell_kicks_it_away_and_it_knocks_out_enemies() {
        let lvl = level();
        let p0 = far_player();
        let mut shell = Enemy::spawn(&enemy(KOOPA, 4), &p0);
        shell.state = EnemyState::Shell(SHELL_TIMER);
        shell.vx = 0;
        shell.step(&lvl, &p0, 0);
        let (sx, sy) = shell.px();
        // Player on the left touches it: it slides right at 3 px per frame.
        let player = Player::spawn(sx - 8, sy);
        assert_eq!(shell.contact(&player), Contact::Kicked);
        assert_eq!(shell.vx, KICK_SPEED * 16);
        assert_eq!(shell.contact(&player), Contact::None, "grace period");

        let mut goomba = Enemy::spawn(&enemy(WALKER, 10), &p0);
        let mut all = [shell, goomba];
        for f in 0..60 {
            for e in all.iter_mut() {
                e.step(&lvl, &p0, f);
            }
            shell_hits(&mut all, f);
        }
        goomba = all[1];
        assert_eq!(goomba.state, EnemyState::Dead);
        assert_eq!(all[0].state, EnemyState::Kicked);
    }

    #[test]
    fn stomping_a_paratroopa_takes_its_wings() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(PARATROOPA, 8), &p0);
        run(&mut e, &lvl, &p0, 3);
        assert!(e.vy < 0, "hops after landing");
        // The touch is tested against where it was drawn, before this frame's move.
        let (ex, ey) = e.drawn.expect("drawn before its move");
        assert_eq!(e.contact(&Player::spawn(ex, ey + 4 - 16)), Contact::Stomped);
        assert_eq!((e.kind, e.state), (KOOPA, EnemyState::Walking));
    }

    /// 0x08053C04 (checked in Unicorn on 2-2's three, 1500 frames each): speed up to 1 px
    /// a frame right, held 0x30 frames, back to 1 px left; the bob flips every 0x20 frames.
    #[test]
    fn flying_paratroopa_flies_to_and_fro() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(FLYING_PARATROOPA, 8), &p0);
        assert_eq!((e.vx, e.vy, e.facing_right), (0, 0, false), "0x080533C0 sets nothing");
        let x0 = e.x;
        run(&mut e, &lvl, &p0, 4 * 16);
        assert_eq!((e.vx, e.hop_timer), (FLY_SPEED, FLY_HOLD), "+1 every 4th frame to 0x10");
        assert!(e.facing_right && e.x > x0);
        assert_eq!(e.vy, FLY_BOB, "+0x3A = 0x40: bit 5 clear");
        run(&mut e, &lvl, &p0, FLY_HOLD as u32 + 4 * 16);
        assert_eq!(e.vx, 0, "slowing down toward -0x10");
        assert!(e.facing_right, "+0x1A kept while the speed is 0");
        run(&mut e, &lvl, &p0, 4);
        assert!(!e.facing_right);
        // Stomped: a green Koopa (0x0816966C[0x80]) walking the way it faced.
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex, ey + 4 - 16)), Contact::Stomped);
        assert_eq!((e.kind, e.vx, e.vy), (KOOPA, -WALK_SPEED, 0));
    }

    /// Red Piranha Plant in a pipe whose top is row 6, columns 10-11.
    fn red_plant() -> Enemy {
        Enemy::spawn(&EnemySpawn { kind: RED_PIRANHA, col: 10, row: 6, ..Default::default() }, &far_player())
    }

    fn phase(e: &Enemy) -> u8 {
        match e.state {
            EnemyState::Plant { phase, .. } => phase,
            s => panic!("not a plant: {s:?}"),
        }
    }

    #[test]
    fn piranha_plant_rises_waits_and_sinks_back() {
        let lvl = level();
        let p = far_player();
        let mut e = red_plant();
        assert_eq!(e.px(), (10 * TILE_PX + PLANT_X, 6 * TILE_PX));
        assert!(!e.plant_visible());
        // Timer 0 at spawn and the player far away: out straight away, 1 px per frame.
        e.step(&lvl, &p, 0);
        assert_eq!(phase(&e), 1);
        let mut f = 1;
        while phase(&e) == 1 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(e.px().1, e.home_y - RED_PLANT_REACH);
        assert_eq!(f, 1 + RED_PLANT_REACH as u32 + 1, "33 px, then one frame to switch phase");
        let out = f;
        while phase(&e) == 2 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(f - out, PLANT_WAIT as u32);
        while phase(&e) == 3 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(e.px().1, e.home_y - 1, "stops 1 px above home");
        let hidden = f;
        while phase(&e) == 0 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(f - hidden, PLANT_WAIT as u32);
    }

    #[test]
    fn paragoomba_hops_three_times_low_then_high_then_rests() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn(&enemy(PARAGOOMBA, 8), &p);
        let ground = 6 * TILE_PX;
        // Record the take-off speeds and the frames spent on the ground in between.
        let mut hops = Vec::new();
        let mut grounded = 0;
        let mut rests = Vec::new();
        for f in 0..600 {
            let was = e.vy;
            e.step(&lvl, &p, f);
            if e.vy < 0 && was >= 0 {
                hops.push(e.vy);
                rests.push(grounded);
                grounded = 0;
            } else if e.px().1 == ground && e.vy == 0 {
                grounded += 1;
            }
        }
        assert_eq!(&hops[..5], [PARA_HOP, PARA_HOP, PARA_HOP, PARA_HIGH_HOP, PARA_HOP]);
        // After the high hop it waits out the 0x50 timer (minus its air time) on the ground.
        assert!(rests[4] > 20, "rests after the high hop: {rests:?}");
        assert!(rests[1..4].iter().all(|&r| r == 0), "low hops chain straight away: {rests:?}");
    }

    #[test]
    fn paragoomba_wings_beat_and_a_stomp_leaves_a_goomba() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn(&enemy(PARAGOOMBA, 8), &p);
        let mut ups = 0;
        for f in 0..200 {
            e.step(&lvl, &p, f);
            ups += (e.sprite_cell(f) & 1) as u32;
        }
        assert!(ups > 0, "the wings flap");
        // Stomp from above.
        let (x, y) = e.px();
        let mut player = Player::spawn(x + 2, y - 12);
        player.vy = 2 * SUB;
        assert_eq!(e.contact(&player), Contact::Stomped);
        assert_eq!((e.kind, e.state, e.was_para), (WALKER, EnemyState::Walking, true));
        assert_eq!(e.contact(&player), Contact::None, "not twice in one bounce (+0x24 = 8)");
        run(&mut e, &lvl, &p, STOMP_GRACE as u32);
        let (x, y) = e.px();
        let mut player = Player::spawn(x + 2, y - 12);
        player.vy = 2 * SUB;
        assert_eq!(e.contact(&player), Contact::Stomped, "a second stomp flattens the Goomba");
        assert!(matches!(e.state, EnemyState::Squished(_)));
    }

    /// 0xA6 (checked in Unicorn against 2-2's one, 1200 frames at four player places): the
    /// red plant's reach and box, the green Venus' 0x60 waits and spits.
    #[test]
    fn red_venus_comes_out_0x21_px_and_spits_twice_past_world_1() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn(&EnemySpawn { kind: RED_FIRE_PIRANHA, col: 10, row: 6, ..Default::default() }, &p);
        e.spits_twice = true;
        assert!(e.is_fire_plant() && e.is_plant() && !e.is_ceiling_plant());
        let mut f = 0;
        while phase(&e) != 2 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(e.px().1, e.home_y - RED_PLANT_REACH);
        let mut spits = 0;
        let mut frames = 0;
        while phase(&e) == 2 {
            e.step(&lvl, &p, f);
            spits += e.spit.is_some() as u32;
            f += 1;
            frames += 1;
        }
        assert_eq!((frames, spits), (FIRE_PLANT_WAIT as u32, 2), "0x60 frames, timers 0x40 and 0x10");
    }

    #[test]
    fn fire_plant_waits_0x60_and_spits_once_with_its_mouth_shut() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn(&EnemySpawn { kind: FIRE_PIRANHA, col: 10, row: 6, ..Default::default() }, &p);
        let mut f = 0;
        while phase(&e) != 2 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        assert_eq!(e.px().1, e.home_y - PLANT_REACH);
        let mut spits = Vec::new();
        let mut frames = 0;
        while phase(&e) == 2 {
            e.step(&lvl, &p, f);
            assert_eq!(e.chomp, 0, "mouth shut while out");
            if let Some(b) = e.spit {
                spits.push((frames, b));
            }
            f += 1;
            frames += 1;
        }
        assert_eq!(frames, FIRE_PLANT_WAIT as u32);
        assert_eq!(spits.len(), 1);
        let (at, b) = spits[0];
        assert_eq!(at, (FIRE_PLANT_WAIT - SPIT_AT - 1) as u32, "at timer 0x28");
        assert!(!e.looks_right && e.looks_up, "the player is up on the left");
        // Far away (|dx| >= 0x50): flat and fast, toward the player.
        assert_eq!((b.vx, b.vy), (-0x0E, -0x05));
        assert_eq!(b.px(), (e.px().0 + 3, e.px().1));
        // Hidden for 0x60 frames too.
        let mut hidden = 0;
        while phase(&e) != 0 {
            e.step(&lvl, &p, f);
            f += 1;
        }
        while phase(&e) == 0 {
            e.step(&lvl, &p, f);
            f += 1;
            hidden += 1;
        }
        assert_eq!(hidden, FIRE_PLANT_WAIT as u32);
    }

    #[test]
    fn fire_plant_spits_twice_after_world_1() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn(&EnemySpawn { kind: FIRE_PIRANHA, col: 10, row: 6, ..Default::default() }, &p);
        e.spits_twice = true;
        let mut spits = 0;
        for f in 0..0x100 {
            e.step(&lvl, &p, f);
            spits += e.spit.is_some() as u32;
        }
        assert_eq!(spits, 2);
    }

    #[test]
    fn fireballs_aim_steeply_up_close_and_hurt_on_touch() {
        // Plant at (100, 80); player frame 32 px to the right, below it: near shot.
        let p = Player::spawn(132 - 6 + 8, 96);
        let (fx, fy) = p.frame();
        let mut b = Fireball::spat(100, 80, fx, fy);
        assert_eq!((b.vx, b.vy), (0x0B, 0x0B), "near: 11/16 px a frame each way");
        assert_eq!(b.px(), (103, 80));
        let camera = (0, 0);
        for _ in 0..16 {
            assert!(b.step(camera));
        }
        assert_eq!(b.px(), (103 + 11, 80 + 11), "16 frames x 11/16 px");
        assert_eq!(b.frame(), 0);
        b.step(camera);
        // Touch box: (fx - x + 6) < 16 and small: y - fy in 10..26.
        b.x = (fx + 2) * SUB;
        b.y = (fy + 12) * SUB;
        assert!(b.touches(&p));
        b.y = (fy + 30) * SUB;
        assert!(!b.touches(&p));
        // Off screen: gone before it moves.
        b.x = 0xF8 * SUB;
        assert!(!b.step(camera));
    }

    #[test]
    fn piranha_plant_stays_in_while_the_player_is_close() {
        let lvl = level();
        let mut e = red_plant();
        // Standing on the pipe, 20 px from its centre.
        let (cx, _) = (e.px().0 + SIZE / 2, 0);
        let near = Player::spawn(cx + 20 - HITBOX_W / 2, 0);
        run(&mut e, &lvl, &near, 200);
        assert_eq!(phase(&e), 0);
        let away = Player::spawn(cx + 40 - HITBOX_W / 2, 0);
        e.step(&lvl, &away, 0);
        assert_eq!(phase(&e), 1);
    }

    #[test]
    fn piranha_plant_hurts_even_from_above_and_the_tail_turns_it_to_smoke() {
        let lvl = level();
        let p = far_player();
        let mut e = red_plant();
        run(&mut e, &lvl, &p, 40);
        assert_eq!(phase(&e), 2);
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex, ey + 4 - 16)), Contact::HurtPlayer);
        assert!(e.tail_hit((ex, ey + 4, 12, 15), &p));
        assert_eq!(e.state, EnemyState::Puff(PUFF_TIME));
        assert_eq!(e.contact(&Player::spawn(ex, ey)), Contact::None);
        let mut frames = 1;
        while e.step(&lvl, &p, frames) {
            frames += 1;
        }
        assert_eq!(frames, PUFF_TIME as u32);
    }

    #[test]
    fn ceiling_plants_hang_out_below_their_pipe_then_go_up_into_it_even_with_the_player_near() {
        let lvl = level();
        let s = EnemySpawn { kind: CEILING_PIRANHA, col: 10, row: 3, ..Default::default() };
        // The player right under it: a ceiling plant has no shy test.
        let p = Player::spawn(10 * 16 + 8, 6 * 16);
        let mut e = Enemy::spawn(&s, &p);
        assert_eq!((e.px().1, e.home_y), (4 * 16, 4 * 16), "16 px below its row, at home");
        let (mut top, mut bottom) = (i32::MAX, i32::MIN);
        for f in 0..0x200 {
            e.step(&lvl, &p, f);
            top = top.min(e.px().1);
            bottom = bottom.max(e.px().1);
        }
        assert_eq!((top, bottom), (4 * 16 - RED_PLANT_REACH, 4 * 16));
    }

    /// A room with a floor in row 13 and a ceiling in row 2 over columns `from..to`.
    fn ceiling_room(from: usize, to: usize) -> Level {
        let (w, h) = (40, 14);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        kinds[2 * w + from..2 * w + to].fill(TileKind::Solid);
        Level::from_kinds(w, h, &kinds)
    }

    fn ceiling_buzzy(col: u16, p: &Player) -> Enemy {
        let mut e = Enemy::spawn(&EnemySpawn { kind: CEILING_BUZZY, col, row: 3, ..Default::default() }, p);
        e.fresh = false;
        e
    }

    #[test]
    fn ceiling_buzzies_turn_where_the_ceiling_ends() {
        // Mario out of reach, but not 0x100 px away: the drop test sees a byte.
        let (lvl, p) = (ceiling_room(15, 20), Player::spawn(140, 0));
        let mut e = ceiling_buzzy(18, &p);
        assert_eq!((e.px().1, e.vx), (3 * TILE_PX - 1, -WALK_SPEED), "in the ceiling's cell, toward Mario");
        let (mut lo, mut hi) = (i32::MAX, 0);
        for f in 0..1000 {
            e.step(&lvl, &p, f);
            assert_eq!((e.kind, e.state), (CEILING_BUZZY, EnemyState::Walking));
            (lo, hi) = (lo.min(e.px().0), hi.max(e.px().0));
        }
        // Its middle (x + 8) stays under columns 15-19.
        assert_eq!((lo + 8, hi + 8), (15 * TILE_PX, 20 * TILE_PX - 1));
    }

    #[test]
    fn ceiling_buzzies_drop_as_a_shell_over_mario_that_knocks_others_out() {
        let lvl = ceiling_room(0, 40);
        let x = 20 * TILE_PX;
        // 0x30 px to its right is too far, 0x2F is not; to its left 0x30 is near enough.
        for (dx, drops) in [(0x31, false), (0x2F, true), (-0x2F, true), (-0x32, false)] {
            let mut p = Player::spawn(0, 0);
            let mut e = ceiling_buzzy(20, &p);
            p.x += (x + dx - p.frame().0) * SUB;
            e.step(&lvl, &p, 0);
            assert_eq!(e.state == EnemyState::Kicked, drops, "{dx}");
        }
        let mut p = Player::spawn(0, 0);
        p.x += (x - 0x20 - p.frame().0) * SUB;
        let mut e = ceiling_buzzy(20, &p);
        e.step(&lvl, &p, 0);
        assert_eq!((e.kind, e.vx, e.flipped, e.state), (BUZZY, 0, true, EnemyState::Kicked));
        let from = e.x;
        while e.vx == 0 {
            assert_eq!(e.x, from, "straight down");
            e.step(&lvl, &p, 0);
        }
        assert_eq!(e.vx, -DROPPED_SHELL_SPEED, "toward him from the floor on");
        // 0x08042C10: on every other frame, by its slot.
        let mut other = Enemy::spawn(&enemy(WALKER, 0), &p);
        (other.x, other.y) = (e.x, e.y);
        (e.slot, other.slot) = (1, 0);
        let mut all = vec![e, other];
        assert!(shell_hits(&mut all, 1).is_empty());
        assert_eq!(all[1].state, EnemyState::Walking);
        assert_eq!(shell_hits(&mut all, 2).len(), 1);
        assert_eq!((all[0].state, all[1].state), (EnemyState::Kicked, EnemyState::Dead));
        assert!(all[1].vx < 0, "the way the shell slides");
    }

    #[test]
    fn a_ceiling_buzzy_ignores_mario_and_fire_but_not_the_tail() {
        let mut p = Player::spawn(0, 0);
        let mut e = ceiling_buzzy(20, &p);
        let (x, y) = e.px();
        p.x += (x - p.frame().0) * SUB;
        p.y += (y - p.frame().1) * SUB;
        assert_eq!(e.contact(&p), Contact::None);
        p.star = 100;
        assert_eq!(e.contact(&p), Contact::None, "the star neither: its main has no contact call");
        assert_eq!(e.clone().fireball_hit((x + 4, y + 4), 1, false), Some(false), "the fireball bursts");
        assert_eq!(e.clone().fireball_hit((x + 4, y + 4), 1, true), Some(true), "a hammer does not");
        // 0x0816A3E8[0x68] = 5, no bit 0x40: knocked out, where a walking one becomes a shell.
        assert!(e.tail_hit((x, y, 12, 15), &p));
        assert_eq!((e.state, e.vy), (EnemyState::Dead, TAIL_SPEED));
        let mut b = Enemy::spawn(&enemy(BUZZY, 8), &p);
        let (x, y) = b.px();
        assert!(b.tail_hit((x, y, 12, 15), &p));
        assert!(matches!(b.state, EnemyState::Shell(_)));
        assert!(!b.tail_hit((x, y, 12, 15), &p), "not again for 8 frames (+0x26)");
    }

    /// Mario over an enemy, his frame's top `above` px (and `sub`/256) over its own.
    fn over(kind: u16, above: i32, sub: i32, vy: i32) -> Contact {
        let mut p = Player::spawn(0, 0);
        let mut e = Enemy::spawn(&enemy(kind, 8), &p);
        let (x, y) = e.px();
        p.x += (x - p.frame().0) * SUB;
        p.y += (y - above - p.frame().1) * SUB + sub;
        p.vy = vy * 16;
        p.on_ground = false;
        e.contact(&p)
    }

    #[test]
    fn stomps_need_19_px_to_the_subpixel_and_a_player_not_on_the_way_up() {
        assert_eq!(over(BUZZY, 19, 0, 40), Contact::Stomped);
        assert_eq!(over(BUZZY, 19, 0xD0, 40), Contact::HurtPlayer);
        // 0x08048F80 reads the speed the fall has already added its 5 to.
        assert_eq!(over(BUZZY, 19, 0, -4), Contact::Stomped);
        assert_eq!(over(BUZZY, 19, 0, -6), Contact::HurtPlayer);
    }

    #[test]
    fn dry_bones_do_nothing_to_a_player_rising_over_them() {
        // 0x0806EE40.
        assert_eq!(over(DRY_BONES, 19, 0, 40), Contact::Stomped);
        assert_eq!(over(DRY_BONES, 19, 0, -40), Contact::None);
        assert_eq!(over(DRY_BONES, 18, 0, 40), Contact::HurtPlayer);
    }

    #[test]
    fn a_sliding_shell_spares_mario_only_when_he_runs_after_it() {
        // Mario on its left (0) or right (1), his speed, the shell's.
        for (right, speed, shell, touch) in [
            (0, 20, 24, Contact::None),
            (0, 0, 24, Contact::HurtPlayer),
            (0, 20, -24, Contact::HurtPlayer),
            (1, 20, 24, Contact::HurtPlayer),
            (1, -20, -24, Contact::None),
        ] {
            let mut p = Player::spawn(0, 0);
            let mut e = Enemy::spawn(&enemy(BUZZY, 8), &p);
            e.state = EnemyState::Kicked;
            e.vx = shell * 16;
            let (x, y) = e.px();
            p.x += (x + if right == 1 { 6 } else { -6 } - p.frame().0) * SUB;
            p.y += (y - 16 - p.frame().1) * SUB;
            p.vx = speed * 16;
            assert_eq!(e.contact(&p), touch, "{right} {speed} {shell}");
        }
    }

    /// Buzzys at columns 8 and 8.5, the first facing right in slot `first`.
    fn two_buzzys(first: u8, second: u8) -> Vec<Enemy> {
        let p = far_player();
        let mut a = Enemy::spawn(&enemy(BUZZY, 8), &p);
        let mut b = Enemy::spawn(&enemy(BUZZY, 8), &p);
        a.vx = -a.vx;
        b.x += 8 * SUB;
        (a.slot, b.slot) = (first, second);
        let mut all = vec![a, b];
        for e in &mut all {
            e.fresh = false;
            e.note_draw();
        }
        all
    }

    #[test]
    fn walkers_that_meet_turn_away_from_each_other() {
        let (p, lvl) = (far_player(), level());
        for (a, b) in [(1, 2), (2, 1)] {
            let mut all = two_buzzys(a, b);
            meet(&mut all, &lvl, (0, 0), 1);
            all.iter_mut().for_each(|e| assert!(e.step(&lvl, &p, 1)));
            assert!(all[0].vx > 0 && all[1].vx < 0, "not on odd frames");
            meet(&mut all, &lvl, (0, 0), 2);
            all.iter_mut().for_each(|e| assert!(e.step(&lvl, &p, 2)));
            assert!(all[0].vx < 0 && all[1].vx > 0, "slots {a} {b}");
        }
    }

    #[test]
    fn a_walker_turns_from_a_shell_in_a_lower_slot_and_the_shell_rests_on() {
        let (p, lvl) = (far_player(), level());
        let mut all = two_buzzys(2, 1);
        all[1].state = EnemyState::Shell(100);
        all[1].vx = 0;
        meet(&mut all, &lvl, (0, 0), 0);
        all.iter_mut().for_each(|e| assert!(e.step(&lvl, &p, 0)));
        assert!(all[0].vx < 0);
        assert!(all[1].vx == 0 && matches!(all[1].state, EnemyState::Shell(_)));
    }

    #[test]
    fn walkers_leave_past_the_levels_left_edge() {
        let (p, lvl) = (far_player(), level());
        let mut e = Enemy::spawn(&enemy(BUZZY, 1), &p);
        e.vx = -WALK_SPEED;
        run(&mut e, &lvl, &p, 80);
        assert!(e.x < 0 && e.vx < 0, "{:x}", e.x);
        assert_eq!(e.y, 6 * TILE_PX * SUB, "column 0's floor goes on");
        // 0x0804A0C4 rounds toward 0 there.
        e.x = -0x60 * SUB - 1;
        assert!(e.leaves_by(0, 2 + 4 - e.slot as u32 % 4, (0x140, 0x60)));
        e.x += 2 * SUB;
        assert!(!e.leaves_by(0, 2 + 4 - e.slot as u32 % 4, (0x140, 0x60)));
    }

    #[test]
    fn a_shell_kicked_at_a_step_in_a_slope_level_gets_over_it() {
        let slopes = sma4_assets::Slopes { height: [[0; 16]; sma4_assets::SLOPE_SHAPES], no_floor: [false; sma4_assets::SLOPE_SHAPES], ..Default::default() };
        let (p, lvl) = (far_player(), level().with_slopes(Some(slopes)));
        for (slid, over) in [(false, true), (true, false)] {
            let mut e = Enemy::spawn(&enemy(BUZZY, 19), &p);
            e.fresh = false;
            e.state = EnemyState::Kicked;
            e.vx = KICK_SPEED * 16;
            (e.grounded, e.slid) = (true, slid);
            e.step(&lvl, &p, 0);
            assert_eq!(e.vx > 0, over, "slid before: {slid}");
            assert_eq!(e.y == (6 * TILE_PX - 3) * SUB, over);
        }
    }

    #[test]
    fn a_shell_about_to_wake_rocks() {
        let (p, lvl) = (far_player(), level());
        let mut e = Enemy::spawn(&enemy(BUZZY, 8), &p);
        e.fresh = false;
        e.vx = 0;
        e.state = EnemyState::Shell(0x61);
        let mut seen = Vec::new();
        for _ in 0..10 {
            e.step(&lvl, &p, 0);
            e.note_draw();
            seen.push(e.rocked);
        }
        // Timer 0x60, 0x5F, 0x5E ... 0x57: +0x2E = timer & 7 after the draw, less 1 at the
        // next one (at 0 it stays, so 0x57 rests).
        assert_eq!(seen, [false, false, false, true, false, true, false, true, false, false]);
    }

    #[test]
    fn fallen_enemies_go_at_0x200_and_only_a_knocked_out_one_keeps_its_record() {
        let p = far_player();
        let mut e = Enemy::spawn(&enemy(BUZZY, 8), &p);
        e.record = Some(enemy(BUZZY, 8));
        e.y = 0x1FF * SUB;
        assert!((0..4).all(|c| !e.list_leaves(0, c)));
        e.y = 0x200 * SUB;
        assert!((0..4).all(|c| e.list_leaves(0, c)), "whatever the frame");
        e.state = EnemyState::Dead;
        assert!((0..4).all(|c| !e.list_leaves(0, c)), "its record is not released");
        assert!(e.dead_gone(0));
        e.y = 0;
        assert!(!e.dead_gone(0));
        assert!(e.dead_gone(8 * TILE_PX + 0x81) && !e.dead_gone(8 * TILE_PX + 0x80));
    }

    #[test]
    fn a_shell_thrown_up_comes_back_down_off_a_ceiling() {
        let (w, h) = (30, 8);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[2 * w..3 * w].fill(TileKind::Solid);
        kinds[7 * w..].fill(TileKind::Solid);
        let (p, lvl) = (far_player(), Level::from_kinds(w, h, &kinds));
        let mut e = Enemy::spawn(&enemy(BUZZY, 8), &p);
        e.fresh = false;
        e.state = EnemyState::Shell(SHELL_TIMER);
        (e.vx, e.vy) = (0, -0x60 * 16);
        let mut top = e.y;
        for f in 0..60 {
            e.step(&lvl, &p, f);
            top = top.min(e.y);
        }
        assert!(top > 2 * TILE_PX * SUB, "never through it: {top:x}");
        assert_eq!(e.y, 6 * TILE_PX * SUB);
    }

    #[test]
    fn walkers_turn_from_a_resting_shell_in_a_higher_slot() {
        let p = far_player();
        for (slot, turned) in [(2, true), (0, false)] {
            let mut shell = Enemy::spawn(&enemy(BUZZY, 8), &p);
            shell.state = EnemyState::Shell(100);
            shell.slot = slot;
            let mut walker = Enemy::spawn(&enemy(BUZZY, 8), &p);
            walker.x += 8 * SUB;
            walker.slot = 1;
            assert!(walker.vx < 0);
            let mut all = vec![shell, walker];
            all.iter_mut().for_each(|e| e.note_draw());
            meet(&mut all, &level(), (0, 0), 1);
            assert!(all[1].vx < 0, "every other frame");
            meet(&mut all, &level(), (0, 0), 0);
            assert_eq!(all[1].vx > 0, turned, "slot {slot}");
        }
    }

    #[test]
    fn buzzy_beetles_are_fire_proof_and_leave_a_shell_when_stomped() {
        let p = Player::spawn(0, 0);
        let mut e = Enemy::spawn(&enemy(BUZZY, 8), &p);
        let (x, y) = e.px();
        assert_eq!(e.fireball_hit((x + 4, y + 4), 1, false), Some(false), "the fireball bursts");
        assert_eq!(e.state, EnemyState::Walking);
        // A hammer (type 2) knocks it out all the same (0x0808B2F0).
        let mut h = e.clone();
        assert_eq!(h.fireball_hit((x + 4, y + 4), 1, true), Some(true));
        assert_eq!(h.state, EnemyState::Dead);
        // Landing on it.
        let mut p = Player::spawn(x + 2, y - 12);
        p.vy = 16;
        assert_eq!(e.contact(&p), Contact::Stomped);
        assert!(matches!(e.state, EnemyState::Shell(_)));
        let mut g = Enemy::spawn(&enemy(WALKER, 8), &p);
        let (gx, gy) = g.px();
        assert_eq!(g.fireball_hit((gx + 4, gy + 4), 1, false), Some(true), "a Goomba is knocked out");
    }

    #[test]
    fn hidden_piranha_plant_ignores_the_tail() {
        let mut e = red_plant();
        let (ex, ey) = e.px();
        assert!(!e.tail_hit((ex, ey, 16, 16), &far_player()));
    }

    #[test]
    fn the_spawner_goes_by_the_scrolled_side_with_the_camera_at_rest() {
        // 0x03003AFE turns with the player, before the camera moves (mGBA, 0x040).
        let mut s = Spawner { left: true, ..Spawner::default() };
        s.columns(0x400);
        s.side = Some(false);
        assert_eq!(s.columns(0x400), [0x400 + SPAWN_AHEAD]);
        s.side = Some(true);
        assert_eq!(s.columns(0x400), [0x400 + SPAWN_BEHIND]);
    }

    #[test]
    fn spawner_releases_supported_enemies_in_view_at_the_start_then_at_the_edge_once() {
        // Columns 5, 0x11 (x 0x110: the last one of the start), 0x12, 0x40; 0xA7 unsupported.
        let mut sp = Spawner::new(&[enemy(WALKER, 5), enemy(WALKER, 0x12), enemy(0xA7, 6), enemy(KOOPA, 0x11), enemy(WALKER, 0x40)]);
        let player = Player::spawn(0, 0);
        let mut active = Vec::new();
        sp.spawn(0, &player, &mut active, &mut Vec::new(), &[]);
        assert_eq!(active.len(), 2);
        sp.spawn(0, &player, &mut active, &mut Vec::new(), &[]);
        assert_eq!(active.len(), 2, "the camera has not moved");
        // Scrolling right: column 0x12 comes up at camera 0x10 (0x10 + 0x110 = 0x120).
        sp.spawn(0x0F, &player, &mut active, &mut Vec::new(), &[]);
        assert_eq!(active.len(), 2);
        sp.spawn(0x10, &player, &mut active, &mut Vec::new(), &[]);
        assert_eq!(active.len(), 3);
        sp.spawn(0x10, &player, &mut active, &mut Vec::new(), &[]);
        assert_eq!(active.len(), 3, "once");
    }

    /// A player standing on the floor of `level()` with the left of its frame at `x`.
    fn player_at(x: i32) -> Player {
        let p0 = Player::spawn(0, 0);
        let (ox, oy) = (p0.px().0 - p0.frame().0, p0.px().1 - p0.frame().1);
        Player::spawn(x + ox, 7 * TILE_PX - 32 + oy)
    }

    #[test]
    fn goomba_climbs_over_a_hill_and_follows_the_slope_down() {
        let lvl = crate::level::test_hill();
        let p = player_at(40 * TILE_PX);
        let mut e = Enemy::spawn_at(WALKER, 2 * TILE_PX, 6 * TILE_PX, &p);
        let mut top = i32::MAX;
        for f in 0..900 {
            e.step(&lvl, &p, f);
            top = top.min(e.px().1);
            let (x, y) = e.px();
            // On the flat top (feet probe in columns 9-12) it stands on row 4.
            if (9 * TILE_PX..12 * TILE_PX).contains(&(x + 8)) {
                assert_eq!(y + SIZE, 4 * TILE_PX, "on the hilltop at x {x}");
            }
        }
        assert_eq!(top, 4 * TILE_PX - SIZE, "reached the top");
        assert!(e.px().0 > 16 * TILE_PX, "over the hill: {:?}", e.px());
        assert_eq!(e.px().1 + SIZE, 7 * TILE_PX, "back on the ground");
    }

    #[test]
    fn goomba_walks_slower_on_a_slope_moving_left() {
        let lvl = crate::level::test_hill();
        let p = player_at(0);
        // Walking left down the far side of the hill: the floor value is negative.
        let mut e = Enemy::spawn_at(WALKER, 16 * TILE_PX, 6 * TILE_PX, &p);
        let mut speeds = std::collections::BTreeSet::new();
        for f in 0..200 {
            e.step(&lvl, &p, f);
            speeds.insert(e.vx.abs());
        }
        assert_eq!(speeds.into_iter().collect::<Vec<_>>(), [SLOPE_WALK_SPEED, WALK_SPEED]);
    }

    #[test]
    fn micro_paragoomba_flies_above_the_player_and_drops_micro_goombas() {
        let lvl = level();
        let p = player_at(4 * TILE_PX);
        let (_, fy) = p.frame();
        let mut e = Enemy::spawn_at(MICRO_PARAGOOMBA, 8 * TILE_PX, 6 * TILE_PX, &p);
        let mut drops = Vec::new();
        let mut highest = i32::MAX;
        let mut landed_again = None;
        for f in 0..400 {
            e.step(&lvl, &p, f);
            highest = highest.min(e.px().1);
            if let Some(m) = e.dropped {
                // Dropped from where the body was before this frame's move.
                let (dx, dy) = (m.px().0 - e.px().0, m.px().1 - e.px().1);
                assert!((3..=5).contains(&dx) && (3..=5).contains(&dy), "{:?} {:?}", m.px(), e.px());
                drops.push(f);
            }
            if landed_again.is_none() && !drops.is_empty() && e.px().1 == 6 * TILE_PX {
                landed_again = Some(f);
            }
        }
        // Up until 0x38 px above the player's frame, then it slows to a stop (16 frames).
        assert!(fy - highest > MICRO_PARA_HEIGHT as i32, "rose to {highest}, player at {fy}");
        // Hovering 0x80 frames: a Micro-Goomba every 0x20 frames.
        assert!(drops[..4].windows(2).all(|w| w[1] - w[0] == 0x20), "{drops:?}");
        // Then it comes back down, walks out the 0x80 timer and flies off again.
        let landed = landed_again.expect("comes back down");
        assert!(drops[3] < landed && drops[4] > landed, "{drops:?}, landed at {landed}");
    }

    #[test]
    fn stomping_a_micro_paragoomba_leaves_a_goomba() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn_at(MICRO_PARAGOOMBA, 8 * TILE_PX, 6 * TILE_PX, &p);
        e.step(&lvl, &p, 0);
        let (ex, ey) = e.px();
        let jumper = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&jumper), Contact::Stomped, "{e:?}");
        assert_eq!(e.kind, WALKER);
        assert!(!e.was_para, "brown like any Goomba");
    }

    #[test]
    fn micro_goomba_sways_down_sticks_to_the_player_and_is_shaken_off() {
        let p = player_at(100);
        let (fx, fy) = p.frame();
        let mut m = MicroGoomba::new((fx + 4) * SUB, (fy - 40) * SUB);
        let camera = (0, 0);
        let mut xs = Vec::new();
        let mut f = 0;
        while !m.stuck() {
            assert!(m.step(&p, camera, f, 0, true));
            xs.push(m.px().0);
            f += 1;
            assert!(f < 200, "never reached the player");
        }
        // It swayed both ways on the way down.
        assert!(xs.iter().max() > xs.iter().min());
        assert_eq!(m.state, MICRO_GRIP);
        // Riding: it stays over the player's frame.
        for _ in 0..40 {
            m.step(&p, camera, f, 0, true);
            let (x, y) = m.px();
            assert!((fx - 3..=fx + 12).contains(&x) && (fy..=fy + 15).contains(&y), "{:?}", m.px());
            f += 1;
        }
        // Five presses, quicker than the grip comes back (+1 every 16 frames).
        for _ in 0..5 {
            m.step(&p, camera, f, Buttons::A.bits(), true);
            f += 1;
        }
        assert!(m.state < 0, "shaken off: {}", m.state);
        let y = m.px().1;
        for _ in 0..60 {
            m.step(&p, camera, f, 0, true);
            f += 1;
        }
        assert!(m.px().1 > y, "falls away");
    }

    #[test]
    fn a_micro_goomba_is_shaken_off_to_the_side_its_slots_random_byte_picks() {
        let p = player_at(100);
        let (fx, fy) = p.frame();
        for (rand, vx) in [(0x7F, MICRO_OFF_VX), (0x80, -MICRO_OFF_VX), (0x00, MICRO_OFF_VX), (0xC3, -MICRO_OFF_VX)] {
            let mut m = MicroGoomba::new((fx + 4) * SUB, (fy + 8) * SUB);
            m.state = 1;
            m.rand = rand;
            m.step(&p, (0, 0), 1, Buttons::A.bits(), true);
            assert_eq!((m.state, m.vx, m.vy), (-1, vx, MICRO_OFF_VY), "rand {rand:#x}");
        }
    }

    #[test]
    fn micro_goomba_does_not_stick_while_the_player_cannot_be_hit() {
        let p = player_at(100);
        let (fx, fy) = p.frame();
        let mut m = MicroGoomba::new((fx + 4) * SUB, (fy + 12) * SUB);
        for f in 0..10 {
            m.step(&p, (0, 0), f, 0, false);
        }
        assert!(!m.stuck());
    }

    #[test]
    fn goomba_pipe_sends_goombas_out_three_times_in_four_while_the_player_is_right() {
        let pipe = EnemySpawn { kind: GOOMBA_PIPE, col: 4, row: 5, ..Default::default() };
        let mut g = GoombaPipe::new(&pipe);
        let right = player_at(12 * TILE_PX);
        let mut out = Vec::new();
        for f in 0..(0x60 + 4 * 0x70 - 1) {
            if let Some(e) = g.step(&right, true) {
                assert_eq!(e.px(), (4 * TILE_PX, 5 * TILE_PX - 3));
                assert!(e.from_pipe && e.emerging == PIPE_EMERGE && e.vx > 0);
                out.push(f + 1);
            }
        }
        // First after 0x60 frames, then every 0x70; the fourth try is skipped.
        assert_eq!(out, [0x60, 0x60 + 0x70, 0x60 + 2 * 0x70]);
        // With the player on the pipe's left, or no free slot, nothing comes out.
        let left = player_at(0);
        let mut g = GoombaPipe::new(&pipe);
        assert!((0..0x200).all(|_| g.step(&left, true).is_none()));
        let mut g = GoombaPipe::new(&pipe);
        assert!((0..0x200).all(|_| g.step(&right, false).is_none()));
    }

    #[test]
    fn a_goomba_from_a_pipe_slides_out_for_0x28_frames_then_falls_and_walks() {
        let lvl = level();
        let p = player_at(20 * TILE_PX);
        let mut g = GoombaPipe::new(&EnemySpawn { kind: GOOMBA_PIPE, col: 4, row: 4, ..Default::default() });
        let mut e = (0..0x100).find_map(|_| g.step(&p, true)).unwrap();
        let (x0, y0) = e.px();
        for f in 0..PIPE_EMERGE as u32 {
            e.step(&lvl, &p, f);
            assert_eq!(e.px().1, y0, "no gravity while it comes out");
        }
        assert_eq!(e.emerging, 0);
        assert_eq!(e.px().0, x0 + PIPE_EMERGE as i32 / 2, "half a pixel a frame");
        for f in 0..60 {
            e.step(&lvl, &p, f);
        }
        assert_eq!(e.px().1, 6 * TILE_PX, "landed on the floor");
        assert!(e.off_screen((e.px().0 - 0x121, 0)) && e.off_screen((e.px().0 + 0x41, 0)));
        assert!(!e.off_screen((e.px().0 - 0x120, 0)) && !e.off_screen((e.px().0 + 0x40, 0)));
    }

    #[test]
    fn boomerang_bro_paces_throws_and_catches_its_boomerang() {
        let lvl = level();
        let p = player_at(2 * TILE_PX);
        let mut e = Enemy::spawn_at(BOOMERANG_BRO, 10 * TILE_PX, 4 * TILE_PX, &p);
        e.init_random(0);
        let mut xs = Vec::new();
        let mut boomerangs: Vec<Boomerang> = Vec::new();
        let (mut thrown, mut caught) = (0, 0);
        for f in 1..600 {
            e.step(&lvl, &p, f);
            xs.push(e.px().0);
            if let Some(mut b) = e.thrown.take() {
                b.slot = free_slot(boomerangs.iter().map(|b| b.slot)).unwrap();
                assert!(b.vx < 0, "thrown toward the player on the left");
                boomerangs.push(b);
                thrown += 1;
            }
            let before = boomerangs.len();
            boomerangs.retain_mut(|b| b.step(Some(&e), &p, (0, 0), f));
            caught += before - boomerangs.len();
        }
        assert_eq!(e.px().1 + BRO_HEIGHT, 7 * TILE_PX, "stands on the floor");
        // It paces: never more than a walk (0x40 frames at half a pixel) from home.
        let (lo, hi) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
        assert!(hi - lo <= 33 && hi > lo, "paces {lo}..{hi}");
        assert!(thrown >= 4, "throws twice per walk cycle: {thrown}");
        assert!(caught >= 2, "boomerangs come back: {caught}");
    }

    #[test]
    fn stomping_a_boomerang_bro_knocks_it_out_for_a_bigger_score() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn_at(BOOMERANG_BRO, 8 * TILE_PX, 4 * TILE_PX, &p);
        for f in 0..30 {
            e.step(&lvl, &p, f);
        }
        let (ex, ey) = e.px();
        let jumper = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&jumper), Contact::Stomped);
        assert_eq!(e.state, EnemyState::Dead);
        assert_eq!(e.stomp_bonus(), BRO_STOMP_BONUS);
    }

    #[test]
    fn the_caught_wand_and_beaten_larry_turn_objects_into_puffs() {
        let p = Player::spawn(0, 0);
        let mut e = Enemy::spawn_at(WALKER, 0x40, 0x40, &p);
        e.slot = 2;
        assert!(e.wand_caught());
        assert!(matches!(e.state, EnemyState::Puff(PUFF_TIME)));
        assert_eq!(e.px().0, 0x48, "8 px to the right");
        assert!(!e.wand_caught(), "already a puff");
        let mut far = Enemy::spawn_at(WALKER, 0x40, 0x40, &p);
        far.slot = 5;
        far.larry_beaten();
        assert_eq!(far.state, EnemyState::Walking, "slot 5 is left alone");
        e.slot = 4;
        e.state = EnemyState::Kicked;
        e.larry_beaten();
        assert!(matches!(e.state, EnemyState::Puff(_)));
    }

    #[test]
    fn pile_driver_waits_0x28_frames_near_the_player_then_hops_toward_him() {
        let lvl = level();
        let far = player_at(2 * TILE_PX);
        let mut e = Enemy::spawn(&enemy(PILE_DRIVER, 10), &far);
        run(&mut e, &lvl, &far, 30);
        assert_eq!((e.vx, e.vy, e.wait), (0, 0, 0), "too far: it stays put");
        assert!(e.pile_driver_sprites((0, 0), 0).len() == 2, "a brick alone");
        // 0x20 px to the left: inside the 0x30 px reach.
        let near = player_at(10 * TILE_PX - 0x20);
        e.step(&lvl, &near, 0);
        assert_eq!(e.wait, PILE_DRIVER_WAIT);
        let sprites = e.pile_driver_sprites((0, 0), 0);
        assert_eq!(sprites.len(), 3, "the Micro-Goomba peeks out");
        assert_eq!(sprites[0].y, e.px().1 + 1 - 2, "lifted by 0x0816E4F8[5]");
        for _ in 1..PILE_DRIVER_WAIT {
            e.step(&lvl, &near, 0);
            assert_eq!(e.vy, 0);
        }
        e.step(&lvl, &near, 0);
        // The hop's speed byte 0xA0 became 0xA0 + 6 + 1 after the move.
        assert_eq!(e.vy, (-0x60 + 6 + 1) * 16);
        assert_eq!(e.vx, -PILE_DRIVER_ACROSS);
        let y0 = 6 * TILE_PX;
        let mut top = y0;
        let mut frames = 0;
        let mut thud = false;
        while frames < 200 {
            e.step(&lvl, &near, 0);
            top = top.min(e.px().1);
            thud |= e.thud;
            frames += 1;
            if e.vy == 0 && e.vx == 0 {
                break;
            }
        }
        assert!(thud, "a hard landing plays sound 0x6B");
        assert_eq!(e.px().1, y0, "back on the floor");
        assert!(top < y0 - 2 * TILE_PX, "{top}");
        // +0x23 = 0x70: it rests before the next count.
        e.step(&lvl, &near, 0);
        assert_eq!(e.wait, 0);
    }

    #[test]
    fn a_stomped_pile_driver_shatters_and_fire_only_bursts_on_it() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(PILE_DRIVER, 8), &p0);
        e.step(&lvl, &p0, 0);
        let (ex, ey) = e.px();
        assert_eq!(e.fireball_hit((ex + 4, ey + 4), 1, false), Some(false));
        let player = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&player), Contact::Stomped);
        assert_eq!(e.state, EnemyState::Dead);
        assert!(!e.shattered);
        e.step(&lvl, &p0, 1);
        assert!(e.shattered, "0x080518F8 the next frame");
    }
    fn cheep(col: u16, p: &Player) -> Enemy {
        Enemy::spawn(&EnemySpawn { kind: GREEN_CHEEP, col, row: 5, ..Default::default() }, p)
    }

    #[test]
    fn green_cheep_swims_between_its_turn_points_and_bobs() {
        let lvl = crate::level::test_pool();
        let right = player_at(15 * TILE_PX);
        // x 0x80: turns at the low bytes 0xB0 and 0x10.
        let mut e = cheep(8, &right);
        assert_eq!(e.vx, WALK_SPEED, "0x0816E56A: toward the player");
        let (mut xs, mut vys) = (Vec::new(), Vec::new());
        for f in 0..600 {
            e.step(&lvl, &right, f);
            xs.push(e.px().0);
            vys.push(e.vy / 16);
        }
        assert_eq!(*xs.iter().max().unwrap(), 0xAF, "turned at 0xB0, two steps back");
        assert_eq!(*xs.iter().min().unwrap(), 0x11, "and at 0x10 (x 0x10.8, back to 0x11.8)");
        assert_eq!((*vys.iter().min().unwrap(), *vys.iter().max().unwrap()), (-4, 4));
        assert!(e.in_water && e.splash.is_none());
        // x 0xA0: its right turn point (0xD0) is past the wall at 192 px: the wall turns it.
        let mut e = cheep(10, &right);
        let mut most = 0;
        for f in 0..100 {
            e.step(&lvl, &right, f);
            most = most.max(e.px().0);
        }
        assert!(most < 12 * TILE_PX - TILE_PX + 2, "{most}");
        assert!(e.vx < 0);
    }

    #[test]
    fn green_cheep_only_hurts_fire_knocks_it_out_and_it_is_drawn_from_obj_vram() {
        let lvl = crate::level::test_pool();
        let left = player_at(0);
        let mut e = cheep(8, &left);
        e.step(&lvl, &left, 1);
        let (ex, ey) = e.px();
        let sprites = e.green_cheep_sprites((0, 0));
        assert_eq!(sprites.iter().map(|o| (o.x, o.y, o.tile, o.hflip)).collect::<Vec<_>>(), [
            (ex, ey + 1, CHEEP_HEAD, false),
            (ex + 8, ey + 1, CHEEP_TAIL[0], false)
        ]);
        let above = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&above), Contact::HurtPlayer, "0x0816A516[0x77] = 0x1001");
        assert_eq!(e.fireball_hit((ex + 4, ey + 4), 1, false), Some(true));
        assert_eq!(e.state, EnemyState::Dead);
        assert!(e.green_cheep_sprites((0, 0)).iter().all(|o| o.vflip));
    }
    #[test]
    fn fire_snake_rests_hops_at_the_player_and_its_sparks_trail_behind() {
        let lvl = level();
        let right = player_at(14 * TILE_PX);
        let mut e = Enemy::spawn(&enemy(FIRE_SNAKE, 8), &right);
        assert_eq!(e.vx, 0, "0x0807037C");
        e.rand = 1;
        e.step(&lvl, &right, 0);
        assert_eq!((e.hop_timer, e.vy), (SNAKE_REST, 0), "on the floor: it rests 0x15 frames");
        for f in 1..SNAKE_REST as u32 - 1 {
            e.step(&lvl, &right, f);
        }
        assert_eq!(e.px(), (8 * TILE_PX, 6 * TILE_PX));
        e.step(&lvl, &right, 20);
        assert_eq!((e.vx, e.vy), (WALK_SPEED, -0x24 * 16), "0x0816F558[1], toward the player");
        let mut top = e.px().1;
        let mut f = 21;
        e.step(&lvl, &right, f);
        while e.hop_timer == 0 {
            e.step(&lvl, &right, f);
            top = top.min(e.px().1);
            f += 1;
        }
        assert_eq!(e.px().1, 6 * TILE_PX, "landed, snapped");
        assert!(top < 4 * TILE_PX, "{top}");
        // The sparks: the head 6, 14, 22, 30 frames ago, 4 px in.
        let at = |k: usize| (e.trail[k].0 as i32 + 4, e.trail[k].1 as i32);
        assert_eq!(e.snake_sparks().collect::<Vec<_>>(), [at(6), at(14), at(22), at(30)]);
        let sprites = e.fire_snake_sprites((0, 0), 0);
        assert_eq!(sprites.len(), 6);
        assert_eq!((sprites[0].tile, sprites[1].tile, sprites[2].tile), (0xD0, 0xD1, SNAKE_SPARK_TILE));
    }

    #[test]
    fn fire_snake_hurts_by_head_and_sparks_and_fire_only_bursts_on_it() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(FIRE_SNAKE, 8), &p0);
        e.step(&lvl, &p0, 0);
        let (ex, ey) = e.px();
        assert_eq!(e.fireball_hit((ex + 4, ey + 4), 1, false), Some(false));
        let above = Player::spawn(ex, ey + 4 - 16);
        assert_eq!(e.contact(&above), Contact::HurtPlayer);
        // The last spark (0x0806FDC8's number 1, tested when 1 + 0x03003AE8 is even), away
        // from the head: small Mario's frame 0x12 above it.
        e.trail[30] = ((ex - 40) as i16, ey as i16);
        e.frame_seen = 1;
        let p = player_at(0);
        let (ox, oy) = (p.px().0 - p.frame().0, p.px().1 - p.frame().1);
        let small = Player::spawn(ex - 40 + 4 + 8 - 8 + ox, ey - 0x12 + oy);
        assert_eq!(e.contact(&small), Contact::HurtPlayer, "spark 1 (entry 31)");
        e.frame_seen = 2;
        assert_eq!(e.contact(&small), Contact::None, "tested every other frame");
    }
    /// 0x08048718 with box 1: x + 1, 13 wide, against a small player's x + 4 (mGBA, 0x18F: he
    /// is hurt 13 px from box to box, not 14).
    #[test]
    fn a_boo_touches_by_the_roms_box() {
        let mut p = Player::spawn(200, 200);
        p.on_ground = true;
        let (fx, fy) = p.frame();
        for (gap, hurt) in [(14, Contact::None), (13, Contact::HurtPlayer)] {
            let mut b = Enemy::spawn_at(BOO, fx + 4 - 1 - gap, fy + 17, &p);
            b.idle = false;
            assert_eq!(b.contact(&p), hurt, "gap {gap}");
        }
    }

    #[test]
    fn boo_follows_while_the_player_looks_away() {
        let lvl = level();
        // The player at frame x 0x40 facing right; the Boo 0x60 px to his right, 0x40 up.
        let mut p = player_at(0x40);
        p.facing_left = false;
        let (fx, fy) = p.frame();
        let mut e = Enemy::spawn_at(BOO, fx + 0x60, fy - 0x40, &p);
        let start = (e.x, e.y);
        // Faced, it stays (and draws the hiding tile, no trail).
        run(&mut e, &lvl, &p, 40);
        assert_eq!(((e.x, e.y), e.boo.stare, e.boo.moving), (start, 1, false));
        assert_eq!(e.boo_sprites((0, 0)).iter().map(|o| o.tile).collect::<Vec<_>>(), [0xD4, 0xD4]);
        // Looked away: +0x3A counts on from 1 to 0x14 (0x13 frames), then it moves; the speeds ramp
        // by 1 to -0x0B across and +0x0B down (mGBA, 0x18E: 0x41FF0 / 0x12010 first).
        p.facing_left = true;
        run(&mut e, &lvl, &p, BOO_STARE as u32 - 1);
        assert_eq!(((e.x, e.y), e.boo.moving), (start, false));
        e.step(&lvl, &p, 0);
        assert!(e.boo.moving && e.boo.started, "sound 0x8B");
        assert_eq!((e.x - start.0, e.y - start.1, e.vx, e.vy), (-0x10, 0x10, -0x10, 0x10));
        run(&mut e, &lvl, &p, 20);
        assert_eq!((e.vx, e.vy, e.facing_right, e.boo.started), (-BOO_SPEED * 16, BOO_SPEED * 16, false, false));
        // Faced again it stops at once, both speeds 0.
        p.facing_left = false;
        let at = (e.x, e.y);
        e.step(&lvl, &p, 0);
        assert_eq!(((e.x, e.y), e.vx, e.vy, e.boo.stare), (at, 0, 0, 1));
        // Any touch hurts, even from above or sliding; the tail does nothing, fire bursts,
        // a hammer knocks it out.
        let mut over = player_at(e.px().0);
        over.y = e.y - 8 * SUB;
        over.slide = 0x40;
        assert_eq!(e.contact(&over), Contact::HurtPlayer);
        let (x, y) = e.px();
        assert!(!e.tail_hit((x, y, 16, 16), &over));
        assert_eq!(e.fireball_hit((x + 4, y + 4), 1, false), Some(false));
        assert_eq!(e.fireball_hit((x + 4, y + 4), 1, true), Some(true));
        assert_eq!(e.state, EnemyState::Dead);
    }

    #[test]
    fn thwomp_drops_on_a_near_player_rests_and_climbs_back() {
        let lvl = level();
        let p = player_at(150);
        // Column 10, row 1: x 0xA4 (4 px right of the column), y 0x10.
        let mut e = Enemy::spawn_at(THWOMP, 10 * TILE_PX, TILE_PX, &p);
        assert_eq!(e.px(), (0xA4, 0x10));
        // Off the screen (+0x14 / +0x1B set) it waits, the player near or not.
        for camera in [(0xA4 - 0xF0 + 1, 0), (0xA4 - 0x28 + 0xF0, 0), (0x40, 0x10 + 0x30 + 1)] {
            e.camera = camera;
            run(&mut e, &lvl, &p, 5);
            assert_eq!((e.phase, e.y), (0, 0x10 * SUB), "{camera:?}");
        }
        e.camera = (0x40, 0);
        let far = player_at(0xA4 + 0x2C);
        run(&mut e, &lvl, &far, 5);
        assert_eq!(e.phase, 0, "(dx + 0x24) & 0xFF >= 0x50");
        e.step(&lvl, &p, 0);
        assert_eq!((e.phase, e.vy), (1, 0));
        // y += speed, then speed + 4 (mGBA, 0x18E: 0x11000, 0x11000, 0x11040, 0x110C0, ..);
        // the feet (y + 0x20) reach row 7 on the 24th frame: (k - 1) k / 2 * 0x40 >= 0x4000.
        let mut ys = Vec::new();
        for _ in 0..24 {
            assert!(!e.thud);
            e.step(&lvl, &p, 0);
            ys.push(e.y);
        }
        assert_eq!(ys[..4], [0x1000, 0x1040, 0x10C0, 0x1180]);
        assert!(e.thud, "sound 0x6B and the shake");
        assert_eq!((e.y, e.vy, e.phase, e.hop_timer, e.thwomp.dust), (0x50 * SUB, 0, 2, THWOMP_REST, THWOMP_DUST));
        // The next frame's draw shows the dust (0x0B: tile 0x218) in front of the body.
        e.step(&lvl, &p, 0);
        let s = e.thwomp_sprites(e.camera);
        assert_eq!(s.iter().map(|o| o.tile).collect::<Vec<_>>(), [0x218, 0x218, 0xDA, 0xDA, 0xDE, 0xDE]);
        assert_eq!((s[2].x, s[2].y, s[3].x, s[3].shape, s[3].hflip), (0xA4 - 0x40, 0x51, 0xA4 - 0x40 + 16, 2, true));
        // +0x23 runs out 0x3F frames after the landing; then 1 px up a frame (the first on
        // the frame it reaches 0) to y 0x10, and phase 0 a frame later (mGBA, 0x18E: landed
        // on frame 103, 0x60 px up, phase 0 on frame 263).
        let mut f = 1;
        while e.phase != 0 {
            e.step(&lvl, &p, 0);
            f += 1;
        }
        assert_eq!(f, THWOMP_REST as i32 - 1 + (0x50 - 0x10) + 1);
        assert_eq!(e.y, 0x10 * SUB);
        // It only hurts; fire bursts on it and the tail does nothing, a hammer knocks it out.
        assert_eq!(e.contact(&p), Contact::None, "the player is below its box");
        let mut over = player_at(0xA4);
        over.y = e.y + 8 * SUB;
        assert_eq!(e.contact(&over), Contact::HurtPlayer);
        let (x, y) = e.px();
        assert!(!e.tail_hit((x, y, 16, 16), &p));
        assert_eq!(e.fireball_hit((x + 8, y + 8), 1, false), Some(false));
        assert_eq!(e.fireball_hit((x + 8, y + 8), 1, true), Some(true));
    }

    #[test]
    fn chain_chomp_lunges_from_its_post_trails_its_links_and_only_hurts() {
        let lvl = level();
        let p0 = far_player();
        let mut e = Enemy::spawn(&enemy(CHAIN_CHOMP, 8), &p0);
        let post = e.chain.post;
        assert!(!e.facing_right, "0x08070B4C leaves +0x1A at 0");
        // Frame 0 sets up a lunge at once (+0x23 starts at 0).
        e.step(&lvl, &p0, 0);
        assert_eq!(e.chain.phase, 1);
        assert_eq!(e.chain.lunges, 1);
        assert!(e.vy < 0, "it leaps up");
        let (mut min_x, mut max_x, mut min_y) = (i32::MAX, i32::MIN, i32::MAX);
        for f in 1..2000 {
            e.rand = (f as u8).wrapping_mul(37) ^ 0x5A;
            e.step(&lvl, &p0, f);
            let (x, y) = e.px();
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            // The links stay about the post.
            for l in e.chain.links {
                assert!((l.0 as i32 - post.0).abs() <= CHOMP_REACH + 8 && (l.1 as i32) <= post.1 + 1, "f{f} link {l:?} at {x}");
            }
        }
        assert!(min_x >= post.0 - CHOMP_REACH - 8 && max_x <= post.0 + CHOMP_REACH + 8, "{min_x}..{max_x} about {}", post.0);
        assert!(min_y >= post.1 - CHOMP_RISE - 8, "{min_y}");
        assert_eq!(e.chain.lunges, 1, "with the player 0x60 px or more away it only bounces");
        let p = player_at(8 * 16 + 0x30);
        for f in 2000..3000 {
            e.rand = (f as u8).wrapping_mul(37) ^ 0x5A;
            e.step(&lvl, &p, f);
        }
        assert!(e.chain.lunges > 3, "near, it lunges again and again");
        // Hurts only; fire bursts on it (0x0816A516[0x89] = 0x1201).
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex, ey + 4 - 16)), Contact::HurtPlayer);
        assert_eq!(e.fireball_hit((ex + 4, ey + 4), 1, false), Some(false));
        // Drawn from OBJ VRAM: the head's two halves, then four links.
        let spr = e.chain_chomp_sprites((ex - 0x70, ey - 0x80), 0);
        assert_eq!(spr.len(), 6);
        assert!(spr[2..].iter().all(|o| o.tile == CHOMP_LINK_TILE));
    }
    #[test]
    fn the_angry_sun_rides_the_screen_wakes_circles_and_swoops_down_and_back() {
        let lvl = level();
        let p = far_player();
        let mut e = Enemy::spawn_at(ANGRY_SUN, 32, 0x110, &p);
        assert_eq!(e.px(), (20, 0x110), "0x08055F68: 12 px left");
        // Asleep it only rides the camera's x step; no contact yet.
        let mut cam = 0;
        for f in 0..100 {
            e.camera = (cam, 0x10D);
            e.step(&lvl, &p, f);
            cam += 2;
        }
        assert_eq!((e.px(), e.sun.phase), ((20 + 2 * 99, 0x110), 0));
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex + 8, ey)), Contact::None);
        // Past x 0x5AF it wakes and circles, then swoops down and back up to the top.
        let (mut low, mut phases) = (0, Vec::new());
        for f in 100..2000 {
            e.rand = f as u8;
            e.camera = (cam, 0x10D);
            e.step(&lvl, &p, f);
            if cam < 0x5C0 {
                cam += 2;
            }
            low = low.max(e.px().1);
            if phases.last() != Some(&e.sun.phase) {
                phases.push(e.sun.phase);
            }
        }
        assert_eq!(&phases[..7], &[0, 1, 2, 3, 4, 5, 6]);
        assert!(low > 0x110 + 0x40, "swoops {low}");
        let (ex, ey) = e.px();
        assert_eq!(e.contact(&Player::spawn(ex + 8, ey)), Contact::HurtPlayer);
        assert_eq!(e.fireball_hit((ex + 8, ey + 8), 1, false), Some(false), "fire-proof (0x1213)");
        let spr = e.angry_sun_sprites((cam, 0x10D));
        assert!(spr.iter().all(|o| o.size == 2 && o.pal == SUN_PAL && SUN_TILES.contains(&o.tile)));
    }
}

