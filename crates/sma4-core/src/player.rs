//! Player movement on the metatile grid, reimplemented from the ROM's player routines (see
//! docs/re-notes.md, "Player physics" and "Raccoon").
//!
//! Positions and velocities are integers in 1/256 pixel units, stepped once per frame. The
//! ROM keeps speeds as signed bytes in 1/16 px per frame; here a speed is that byte * 16.
//!
//! * Horizontal 0x08096884 -> 0x08096D24: target speed walk / run / P-run, acceleration
//!   table 0x08172C96 applied through a dithering accumulator (0x03003CED).
//! * Vertical 0x08096F9C: jump speed, gravity 1 (A held, rising fast) or 5, raccoon flutter,
//!   glide and flight; fall speed capped at 0x40 (0x080A3678).
//! * P-meter 0x0809F9A0 (0x03003C9F): a 7-bit shift register filled while running.
//! * Tail whip 0x080984E8 (raccoon): 18-frame spin; the tail hits on 4 of those frames.
//! * Slopes 0x0809A7E8 (tilesets with slopes): the floor comes from one probe under the
//!   middle of the feet and the shape's heightmap; walls are probed 8 px and more above
//!   the feet; walking uphill lowers the target speed.

use sma4_assets::TileKind;

use crate::Buttons;
use crate::sound::{self, Sounds};
use crate::level::{Level, MUNCHER, TILE_PX};

/// Fixed-point scale: 1 pixel = 256 units.
pub const SUB: i32 = 256;
/// One ROM speed unit (1/16 px per frame) in 1/256 px.
pub const UNIT: i32 = 16;

/// Target speeds (1/16 px per frame): walk 0x08172C82, run (B) 0x08172C84, run with a full
/// P-meter 0x08172C86.
const WALK_MAX: i32 = 0x18;
/// Course-clear walk (0x080A8000 sets speed byte +0x1C = 0x14).
/// Grow / shrink animation length (+0x3B = 0x2F) and transformation puff (+0x3E = 0x17).
pub const MORPH_FRAMES: u8 = 0x2F;
pub const PUFF_FRAMES: u8 = 0x17;
/// Frames the game holds after a form request (+0x50) from the Fire or raccoon form
/// (0x080952F0), counted only while the post-hit timer (+0x3C) runs.
pub const HIT_HOLD: u8 = 0x20;
/// The Tanooki's statue (0x080952F0, request 0x20): +0x52 = 0xC0, -1 a frame.
pub const STATUE_FRAMES: u8 = 0xC0;
/// A statue in the air falls 7 more a frame (0x08097FE0).
const STATUE_FALL: i32 = 7;
/// The frog's hop on land (0x080964C4): +0x67 = 0x1F when a direction is held and the last
/// hop is over; the pose is 0x08172C78[+0x67 >> 3] (the frog's walk poses), 1 in the air.
const FROG_HOP: u8 = 0x1F;
/// The frog swimming (0x08096588): speed bytes 0x08172C7E (across) / 0x08172C80 (up,
/// down), doubled with A held; the pose step 0x0813DD67[(frame >> 3, >> 2 with A) & 7].
const FROG_SWIM: i32 = 0x10;
const FROG_SWIM_STEPS: [u8; 8] = [2, 2, 2, 1, 0, 1, 2, 2];
/// Fire Flower flash (+0x3F) and the star (+0x3D, halved: 0xE0 counts on odd frames).
pub const FIRE_FLASH: u8 = 0x1F;
pub const STAR_TIME: u8 = 0xE0;
/// Throw pose timer (+0x67, 0x0808BECC).
pub const THROW_TIME: u8 = 0xB;
/// Quicksand (0x0809E230): sinking speed, jump out (0xE0, 0xD0 near the top).
const SAND_SINK: i32 = 6;
const SAND_JUMP: i32 = -0x20;
const SAND_JUMP_SHALLOW: i32 = -0x30;
/// White block (0x0809E164): its top tiles, the crouch time and the drop.
const WHITE_BLOCK: [u8; 3] = [0x25, 0x26, 0x27];
pub const WHITE_BLOCK_TIME: u8 = 0xF0;
/// Sky flight starts (+0x27): from the note block, and arriving in the area above.
pub const SKY_LAUNCH: i8 = -0x80;
pub const SKY_ARRIVAL: i8 = -0x30;
const WHITE_BLOCK_DROP: i32 = 6;
// Swimming (0x08096EB4, 0x080974C8; table 0x08172C96 from index 0x40 on the floor of the
// water, 0x44 swimming): friction, acceleration, against the motion; the top speed is
// 0x08172C88[0] = 8 on the floor and 0x18 swimming.
const SWIM_FLOOR: [i32; 3] = [-0xD0, 0x100, 0x100];
const SWIM_AIR: [i32; 3] = [-0x20, 0x30, 0x80];
const SWIM_FLOOR_MAX: i32 = 8;
const SWIM_MAX: i32 = 0x18;
/// The tail's block probe below the frame's top (0x08172DF8: 0x18 for the raccoon and the
/// Tanooki).
const TAIL_PROBE_DY: i32 = 0x18;
/// Wading on the ground (0x08096884): the floor table up to 0x08172C88[0] << 1.
const WADE_MAX: i32 = 0x10;
/// The frog wades on the ground up to his walk / run / P-speed tops 0x08172C82 /
/// 0x08172C84 / 0x08172C86 (0x18, 0x28, 0x38) instead.
const FROG_WADE_MAX: [i32; 3] = [0x18, 0x28, 0x38];
/// A stroke (A) sets the speed byte to -0x20 from the floor, or adds -0x20; it is held
/// within +/-0x20.
const STROKE: i32 = -0x20;
const SWIM_LIMIT: i32 = 0x20;
/// At the surface (0x0809588C) the rise is held to -0xC; Up + A jumps out at 0xCC (small)
/// or 0xCA.
const SURFACE_RISE: i32 = -0xC;
/// 0x080974C8: above -0x14 on the screen (+0x18) a rising swimmer is pushed by +0x10.
const SCREEN_TOP_REACH: i32 = 0x14;
const SCREEN_TOP_PUSH: i32 = 0x10;
const LEAP_SMALL: i32 = -0x34;
const LEAP: i32 = -0x36;
const GOAL_WALK: i32 = 0x14;
const RUN_MAX: i32 = 0x28;
const P_MAX: i32 = 0x38;
/// Target speeds walking uphill: 0x08172C8A[10], with B 0x08172C8A[1] (0x08096884).
const UPHILL_WALK_MAX: i32 = 0x0D;
const UPHILL_RUN_MAX: i32 = 0x16;
/// Target speed with n Micro-Goombas stuck on the player: 0x08172C8A[n] (0x08096884),
/// for n = 1.. (six projectile slots at most).
const STUCK_MAX: [i32; 6] = [0x16, 0x15, 0x14, 0x13, 0x12, 0x11];
/// Slope shapes that are the fill under a slope (0x0809A7E8: shapes 4 and 8): the feet
/// are looked up one cell higher.
const SLOPE_FILL: [u8; 2] = [4, 8];
/// Standing on nothing this deep into a cell, the feet are looked up one cell lower (so the
/// player follows a slope down); 0x0809A7E8.
const SLOPE_FOLLOW_DOWN: i32 = 10;
/// Sliding (+0x28, 0x0809A7E8): at most 0x40 either way.
const SLIDE_MAX: i32 = 0x40;
/// The frame's leftmost x in a level (px).
const LEFT_END: i32 = 4;
/// The x move's limit (0x080A35A0: player +0x8A >> 2, +0x8A = 0x100).
const MOVE_MAX: i32 = 0x40;
/// Jump speed -0x38 - 0x0813DD3C[|speed| >> 4].
const JUMP_BASE: i32 = -0x38;
const JUMP_BONUS: [i32; 8] = [0, 2, 4, 8, 0x10, 0x18, 0x18, 0x18];
/// Gravity per frame: 1 while rising faster than -0x20 with A held, otherwise 5.
const GRAVITY_HOLD: i32 = 1;
/// +0x42 on a turn with a shell (0x08097ACC).
const HOLD_TURN_FRAMES: u8 = 7;
/// +0x41 after a kick (0x080436A0).
pub const KICK_POSE_FRAMES: u8 = 0x0C;
const GRAVITY: i32 = 5;
const HOLD_ABOVE: i32 = -0x20;
const MAX_FALL: i32 = 0x40;
/// P-meter (0x0809F9A0): full at 0x7F; a bit shifts in every 8 frames while running, one
/// shifts out every 0x18 frames otherwise; a full meter is re-armed every 0x10 frames.
pub const P_FULL: u8 = 0x7F;
const P_FILL_FRAMES: u8 = 8;
const P_DRAIN_FRAMES: u8 = 0x18;
const P_HOLD_FRAMES: u8 = 0x10;
const LAND_HOLD_FRAMES: u8 = 0x18;
/// Raccoon (forms with 0x08173040 bit 0): A in the air sets a 16-frame flutter timer.
/// While it runs, a falling player glides at 0x10, a flying one rises at 0x18.
const FLUTTER_FRAMES: u8 = 0x10;
const GLIDE_FALL: i32 = 0x10;
const FLY_RISE: i32 = -0x18;
/// Flight time 0x80, counted down on odd frames (0x0809D72C / 0x0809F9A0).
const FLIGHT_TIME: u16 = 0x80;
/// Tail wag animation after A in the air (0x080981C4: +0x65 = 10).
const WAG_FRAMES: u8 = 10;
/// Tail whip (0x080984E8): +0x6A = 0x12, counted down every frame; the player turns
/// around at 11 and 3; the tail hits on 0x08169D88 frames 8, 9, 12, 13; blocks are probed
/// on frame 9 (0x0809A748).
const WHIP_FRAMES: u8 = 0x12;
/// The jump's sound (0x49) lasts about 0.3 s (its rendering: 18 frames).
const JUMP_SOUND_FRAMES: u8 = 18;

/// Walk-cycle step length in frames by speed (0x0813DD54, indexed by |speed| >> 3 with
/// speed in 1/16 px per frame), from the ground animation routine 0x08097800.
const WALK_STEP_FRAMES: [u8; 16] = [7, 6, 5, 4, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
/// Step shown while standing still (also the standing pose).
pub const STAND_STEP: u8 = 2;

/// Collision box width in pixels.
pub const HITBOX_W: i32 = 12;
/// The no-slope collision's head and feet probes, from the box's x (frame x + 4, + 0x0B).
const FEET_PROBES: (i32, i32) = (2, 9);
/// The ROM's player frame is 16x32 with the feet on its bottom row.
const FRAME_W: i32 = 16;
pub(crate) const FRAME_H: i32 = 32;

/// Power-up form (player byte +0x37 in the ROM: 0 small, 1 big, 2 fire, 3 raccoon, 4 frog,
/// 5 tanooki, 6 hammer).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Small,
    Big,
    /// Fire Mario (+0x37 = 2): throws fireballs with B.
    Fire,
    Raccoon,
    /// Frog suit (4): hops on land (0x080964C4), swims freely (0x08096588).
    Frog,
    /// Tanooki suit (5): the raccoon's tail and flight, and Down + B turns to stone
    /// (0x08097FE0).
    Tanooki,
    /// Hammer suit (6): throws hammers with B (0x0808C068, projectile type 2).
    Hammer,
}

/// Forms by ROM number.
pub const FORMS: [Form; 7] =
    [Form::Small, Form::Big, Form::Fire, Form::Raccoon, Form::Frog, Form::Tanooki, Form::Hammer];

/// Horizontal speed steps by form (0x08172C96[form * 8 + i], 1/256 of a speed unit per
/// frame): friction, acceleration, skid.
/// The frog's are steeper; the Tanooki and Hammer suits use the small form's friction.
const SPEED_STEPS: [(i32, i32, i32); 7] = [
    (-0xA0, 0xE0, 0x200),
    (-0xE0, 0xE0, 0x200),
    (-0xE0, 0xE0, 0x200),
    (-0xE0, 0xE0, 0x200),
    (-0x100, 0x200, 0x200),
    (-0xA0, 0xE0, 0x200),
    (-0xA0, 0xE0, 0x200),
];

impl Form {
    /// Box height: the ROM's head probes sit 16 px (small) / 6 px (others) below the top of
    /// a 32 px frame whose bottom is the feet, giving 16 and 26 px.
    pub const fn height(self) -> i32 {
        match self {
            Form::Small => 16,
            _ => 26,
        }
    }

    /// Hits the player can take: a hit turns raccoon, fire or a suit into big and big into
    /// small (0x0804A5F4), and loses a life when small.
    pub const fn hit_points(self) -> u8 {
        match self {
            Form::Small => 1,
            Form::Big => 2,
            _ => 3,
        }
    }

    /// The ROM's form number (+0x37), which also names the extracted sheets.
    pub const fn id(self) -> u8 {
        match self {
            Form::Small => 0,
            Form::Big => 1,
            Form::Fire => 2,
            Form::Raccoon => 3,
            Form::Frog => 4,
            Form::Tanooki => 5,
            Form::Hammer => 6,
        }
    }

    /// The form with ROM number `id` (0-6).
    pub fn from_id(id: u8) -> Option<Form> {
        FORMS.get(id as usize).copied()
    }

    /// A tail form (0x08173040[form] bit 0: raccoon and Tanooki): flutter, flight, whip.
    pub const fn has_tail(self) -> bool {
        matches!(self, Form::Raccoon | Form::Tanooki)
    }

    /// The big forms' poses (not small).
    pub const fn big(self) -> bool {
        !matches!(self, Form::Small)
    }
}

/// What the sprite should show this frame; `sma4_assets::PLAYER_FRAMES` lists the cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    Walk(u8),
    /// Running at P-speed.
    Run(u8),
    Jump,
    Fall,
    /// Raccoon in flight: rising / falling, tail wag step 0-2.
    FlyUp(u8),
    FlyDown(u8),
    /// Raccoon falling with the tail wagging (glide), step 0-2.
    Glide(u8),
    /// Tail whip step 0-4 (0x6A >> 2), on the ground or in the air.
    Whip(u8),
    WhipAir(u8),
    /// Grow / shrink step 0-11: a cell of `sma4_assets::player_grow_path`.
    Morph(u8),
    /// Skidding: holding against the motion on the ground (0x08097800).
    Skid,
    /// Sliding down a slope (0x08097A94).
    Slide,
    /// Crouching (+0x48).
    Crouch,
    /// Crouched in the air, step 0-2 (the raccoon's tail wag +0x65 >> 2).
    CrouchAir(u8),
    /// Fire Mario throwing, step 0-2 (+0x67 >> 2), on the ground or in the air.
    Throw(u8),
    ThrowAir(u8),
    /// Transformation smoke, tile 0x0817388C[i] (0x83, 0x82, 0x81, 0x80); the player is
    /// not drawn.
    Puff(u8),
    /// Swimming: stroke step 0-5 (0x0813DE43), or paddling in place, step 0-3 (0x0813DE4F).
    Swim(u8),
    SwimIdle(u8),
    /// Hanging on the airship's anchor (0x081737CC[form], 0x080A855C).
    Hang,
    /// Carrying a shell (0x0809EEB4): walk step 0-3 (0x0813DEC0[0x0813DD6F[form] + step]);
    /// in the air step 0 (1 small), the raccoon wagging its tail 0x0813DF00[+0x65 >> 2].
    Hold(u8),
    HoldWag(u8),
    /// Turning round with a shell (+0x42, 0x08097ACC: pose 0x32 small, 0x05 the others).
    HoldTurn,
    /// Kicking a shell (+0x41, 0x08097ACC: pose 0x42 small, 0x2D the others).
    Kick,
    /// The Tanooki's statue (0x08097FE0: pose 0x1E, its own palette).
    Statue,
    /// The frog swimming (0x08096588): 0 up, 1 across, 2 down; step 0-2.
    FrogSwim(u8, u8),
    /// The frog paddling in place: 0x1F / 0x20.
    FrogIdle(u8),
    /// Dropping into the restored throne room after a world's castle, and landed
    /// (0x0802A8C0: 0x0813F9DF / 0x0813F9E7[form]).
    EndFall,
    EndStand,
}

impl Pose {
    /// Cell in the player sheet (`sma4_assets::PLAYER_*`).
    pub fn slot(self) -> usize {
        use sma4_assets as a;
        match self {
            Pose::Walk(s) => a::PLAYER_WALK + s as usize,
            Pose::Run(s) => a::PLAYER_RUN + s as usize,
            Pose::Jump => a::PLAYER_JUMP,
            Pose::Fall => a::PLAYER_FALL,
            Pose::FlyUp(s) => a::PLAYER_FLY_UP + s as usize,
            Pose::FlyDown(s) => a::PLAYER_FLY_DOWN + s as usize,
            Pose::Glide(s) => a::PLAYER_GLIDE + s as usize,
            Pose::Whip(s) => a::PLAYER_WHIP + s as usize,
            Pose::WhipAir(s) => a::PLAYER_WHIP_AIR + s as usize,
            Pose::Skid => a::PLAYER_SKID,
            Pose::Slide => a::PLAYER_SLIDE,
            Pose::Crouch => a::PLAYER_CROUCH,
            Pose::CrouchAir(s) => a::PLAYER_CROUCH_AIR + s as usize,
            Pose::Throw(s) => a::PLAYER_THROW + s as usize,
            Pose::Swim(s) => a::PLAYER_SWIM + s as usize,
            Pose::SwimIdle(s) => a::PLAYER_SWIM_IDLE + s as usize,
            Pose::Hang => a::PLAYER_HANG,
            Pose::Hold(s) => a::PLAYER_HOLD + s as usize,
            Pose::HoldWag(s) => a::PLAYER_HOLD_WAG + s as usize,
            Pose::HoldTurn => a::PLAYER_HOLD_TURN,
            Pose::Kick => a::PLAYER_KICK,
            Pose::ThrowAir(s) => a::PLAYER_THROW_AIR + s as usize,
            Pose::Statue => a::PLAYER_STATUE,
            Pose::FrogSwim(d, s) => a::PLAYER_FROG_UP + 3 * d as usize + s as usize,
            Pose::FrogIdle(s) => a::PLAYER_FROG_IDLE + s as usize,
            Pose::EndFall => a::PLAYER_END_FALL,
            Pose::EndStand => a::PLAYER_END_STAND,
            // Drawn from their own sheets; the standing cell as a fallback.
            Pose::Morph(_) | Pose::Puff(_) => a::PLAYER_WALK + STAND_STEP as usize,
        }
    }
}

/// What the ROM's scroll reads of the player (`Player::look_ahead`): his speeds (1/256 px) once
/// updated after the move, whether he still slides and where he faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ahead {
    vx: i32,
    vy: i32,
    slides: bool,
    facing_left: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Player {
    /// Top-left of the hitbox, 1/256 px.
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
    pub on_ground: bool,
    pub facing_left: bool,
    /// A pose set by a scripted mode (the airship's intro, +0x45) instead of the usual one.
    pub forced_pose: Option<Pose>,
    pub form: Form,
    /// Walk-cycle step 0-3 (player byte +0x36); picks the ground pose.
    pub walk_step: u8,
    /// Frames into the current step (+0x4B).
    walk_timer: u8,
    /// P-meter (0x03003C9F) and its step timer (+0x69).
    pub p_meter: u8,
    pub(crate) p_timer: u8,
    /// +0x6C: after a landing out of a take-off with the meter full (0x080A517C from the
    /// floor routine), 0x18 frames in which the full meter does not drain.
    land_hold: u8,
    /// Running at run speed this frame (+0x53) and allowed to take off (+0x1F).
    running: bool,
    pub(crate) fly_ready: bool,
    /// Flight time left (+0x20); counts down on odd frames.
    pub flight: u16,
    /// Raccoon flutter (+0x39) and tail wag animation (+0x65) timers.
    flutter: u8,
    wag: u8,
    /// Tail whip timer (+0x6A).
    pub whip: u8,
    /// Push timer +0x70 (8 after Larry's shell pushes the player, 0x080735DC): while it
    /// runs, the wall push-out 0x0809E664 snaps the frame to the 16 px grid in one go
    /// instead of 1 px a frame, and clears it.
    pub push_timer: u8,
    /// A wall push-out (0x0809E664) this frame, by the direction it pushed: the stop it
    /// makes lands on the next frame's speed (`wall_stop`).
    wall_push: i8,
    /// The speed the wall stop took away this frame: the ROM picks the side to probe
    /// (0x0809E528 -> 0x080A1D78) before 0x0809E664 clears it.
    stopped_from: i32,
    /// The buttons held this frame (0x03003AEA), for the sideways pipe test.
    held: Buttons,
    /// This frame's lower side probe read a sideways pipe end on the ground with the way
    /// into it held (0x0809B598, before the push out): the pipe's direction
    /// (`pipes::RIGHT` / `pipes::LEFT`). Taken by `Game::step`, which starts the entry.
    pub(crate) side_pipe: Option<u8>,
    /// The cell id the lower side probe read (0x03007820 + 0x10).
    side_id: u8,
    /// On the ground before this frame's y move.
    grounded: bool,
    /// The cells of this frame's side probes (3 upper, then 2 lower), for the blocks that
    /// bump sideways (0x0809A450 -> 0x0809FC1C).
    pub(crate) side_cells: [(i32, i32); 2],
    /// An x speed an object set after this frame's update (the sideways bump's init
    /// 0x08069E30, Boom Boom's wait 0x0806CFEC): it replaces the next update's, as `object_speed` does for y.
    pub(crate) object_vx: Option<i32>,
    /// 0x03007820 + 0x0C, written by the touched ball every frame (0x0806DF60): the next
    /// step (0x0809588C) has no speed across and no input, and 0x08097ACC shows the
    /// standing pose 0x0813DEF0[form].
    pub(crate) stand_still: bool,
    /// The step it held: for the pose.
    stood_still: bool,
    /// Tanooki statue timer +0x52 (Down + B as a Tanooki, 0x08097FE0). The port has no
    /// Tanooki suit yet, so nothing sets it; the wand reacts to it (`wand`).
    pub statue: u8,
    /// The P-Wing is on (map form 0x03003CB6 = 8), set at the level's start.
    pub p_wing: bool,
    /// Speed dithering accumulator (0x03003CED).
    pub(crate) dither: u8,
    /// Enemies stomped since last on the ground (+0x5A), for the score chain; cleared on
    /// landing (0x080A3A5C).
    pub stomp_chain: u16,
    /// The transformation held the player this frame (0x08094BD8: no update, so the clock,
    /// the camera and the block probes wait too).
    pub busy: bool,
    /// 0x03007820 + 8: frames a hit on a Fire or tail form holds the game (`HIT_HOLD`), set by
    /// the form request (0x080952F0) and counted while the post-hit timer runs (0x08094780).
    pub hit_hold: u8,
    /// The move put off by a hit inside the player's update (`undo_move`).
    pub put_off: Option<(i32, i32)>,
    /// How far the crushing ceiling's camera moved this frame, px: the ROM moves him with it
    /// before the objects run, them after.
    pub room_step: i32,
    /// A hit hold asked for: one more update to run on its first frame (`late_update`), and
    /// the move of that update, for when the hold ends.
    pub late_hold: bool,
    late_move: Option<(i32, i32)>,
    /// That move ran this frame.
    pub caught_up: bool,
    /// Grow / shrink animation timer (+0x3B): 0x2F, -1 per frame; the player is frozen.
    pub morph: u8,
    /// Smoke puff of a transformation (+0x3E): 0x17, -1 per frame; the player is hidden
    /// and frozen.
    pub puff: u8,
    /// Standing on a slope that pushes against the motion (0x03003CE4, set by the slope
    /// pass 0x0809A7E8 on landing, read by the next frame's speed update).
    uphill: bool,
    /// The push of the slope stood on (0x0816A179[shape], player +0x94), from the last
    /// landing.
    push: i32,
    /// The push the last move took (`slope_push`).
    push_taken: i32,
    /// x after this frame's move, before the walls (`scroll_centre`).
    moved_x: Option<i32>,
    /// The speed x that move left, before a wall stopped it (`look_ahead`).
    moved_vx: i32,
    /// That move began on a slope (+0x94), and sliding (+0x28).
    moved_on_slope: bool,
    moved_slide: bool,
    /// This step only made the move a hold had put off (`put_off`, `late_move`).
    let_go: bool,
    /// What the scroll reads of the update after this move (`look_ahead`).
    ahead: Option<Ahead>,
    /// Sliding down a slope (+0x28): the speed byte, set as the speed every frame.
    pub slide: i32,
    /// The head probe's y (pixels) when the last head hit was reported, before the snap
    /// below the block: the ROM keeps it in 0x03003AE0:AE1 and a block's coin starts 0x18
    /// px above it (0x080A03A8 -> 0x0808A62C).
    pub head_probe_y: i32,
    /// The slope pass stopped a rise at a ceiling: the ROM's collision comes after the speed
    /// update, so the stop is applied after the next one (`vertical`).
    bonk: bool,
    /// The last slope pass found the head against a ceiling (pushed out, or just touching).
    /// In the water the ROM's collision after this frame's stroke clears the new rise
    /// (0x0809A7E8: speed byte 0 while rising there; mGBA, World 2-2: a stroke under the
    /// pool's ceiling right after a push out moves nothing).
    ceiling_touch: bool,
    /// +0x72 in a level without slopes: the head hit a solid tile this frame
    /// (`bump_head`), which a pipe's way in from below needs (0x0809B598).
    pub(crate) head_bumped: bool,
    /// `bump_head` sets the speed byte to 1 at the next speed update (dropped when a pipe
    /// takes the player instead: its way in sets the speed).
    pub(crate) bump_speed: bool,
    /// The crushing ceiling's speed down (0x03007848 + 0xBBA negated), which that speed takes.
    pub ceiling_fall: i32,
    /// How far the last slope pass moved a grounded player to the floor (1/256 px). The
    /// ROM's jump (or stroke) comes before its collision, which then leaves a rising player
    /// where the move put him; the port's collision ran a step earlier, so a take-off takes
    /// it back.
    floor_snap: i32,
    /// A landing the last slope pass held back only because the player was rising: the
    /// floor y (1/256 px) and its push. The ROM's collision reads the speed after the
    /// next update, so the landing happens if that one no longer rises (`land_late`).
    late_landing: Option<(i32, i32)>,
    /// Stopped at the level's left end (`move_x`).
    at_left_end: bool,
    /// The position after the last move, before its collision: what the ROM's next update
    /// probes (it moves, updates, then collides).
    moved: (i32, i32),
    /// The speed y (1/256 px) of that move, before a landing or a bump clears it.
    moved_vy: i32,
    /// `moved` is this step's (a move ran).
    moved_now: bool,
    /// The frame counter of this step; the slope pass probes the walls on alternate sides
    /// with it while standing still.
    clock: u32,
    /// The slide pose this frame (0x08097A94).
    slide_pose: bool,
    /// Crouching (+0x48, `crouch`): the collision is the small form's.
    pub crouch: bool,
    /// Carrying a shell (0x03007820 + 0, set each frame by the shell, 0x08043434).
    pub carrying: bool,
    /// B is held and nothing is carried yet: touching a resting shell from the side picks
    /// it up (0x08048E8C; set by the game).
    pub grab: bool,
    /// +0x42: frames of the turn with a shell (7 when the facing changes, 0x08097ACC), and
    /// whether this frame showed it.
    pub hold_turn: u8,
    turning: bool,
    /// +0x41: frames of the kick pose (0x0C from 0x080436A0), and whether this frame shows it.
    pub kick: u8,
    kicking: bool,
    /// Standing on an object (0x030038C5), with its speed byte across; set by the game.
    pub riding: Option<i32>,
    /// What the lift the player stands on moved him across last frame (1/256 px). The
    /// ROM's lift sees a jump that starts this frame (0x0806B530 runs after the player's
    /// speed update): rising, it neither stands him on it nor carries him, so a jump off
    /// the lift takes the port's carry back (mGBA, 2-2's lift 0x26).
    pub(crate) lift_carry: i32,
    /// Micro-Goombas riding the player (0x03007820 + 7), set by the game every frame.
    pub stuck: u8,
    /// Fire Flower flash (+0x3F = 0x1F, 0x0806B1E4): the player and the objects stop.
    pub flash: u8,
    /// Starman (+0x3D = 0xE0, 0x0806B058): -1 every other frame; invincible meanwhile.
    pub star: u8,
    /// Enemies knocked out by the star in a row (+0x107), for the points.
    pub star_chain: u16,
    /// Star palette step (+0x25, palette 0x08133210[+0x25 & 3]) and its timer (+0x24).
    pub star_palette: u8,
    star_timer: i8,
    /// Throw pose timer (+0x67 = 0xB when a fireball is thrown).
    pub throw: u8,
    /// Frames crouched on a white block (+0x49, 0x0809E164).
    white_block: u8,
    /// Quicksand (0x0809E230): +0x57, the 16 px row the feet sank in from (its low bit set
    /// while sinking), 0 out of it.
    sand: u8,
    /// +0x58: a probe in quicksand this frame (rising or sinking).
    pub in_sand: bool,
    /// A spike or muncher tile under a probe hurt the player this step (0x0809D91C /
    /// 0x0809DA14); `Game` applies the hit.
    pub spiked: bool,
    /// The head hit the class's spikes on the way up this step (`move_y`).
    pub head_spiked: bool,
    /// The body probe was in a solid cell this frame (+0x104 bit 3, `wedge_push`).
    wedge: bool,
    /// Wedged on the ground before this step's move: the next update's presses are dropped,
    /// and a body probe on spikes hurts in it.
    wedged: bool,
    wedge_spiked: bool,
    /// A whirlwind's push across (0x03007820 + 10, a speed byte; 0x08060870), added to the
    /// next move (0x080A35A0) and cleared after it (0x0809869C).
    pub wind_push: i8,
    /// A speed y an object set after the player's move (a stomp's bounce, a whirlwind's
    /// catch or hold: +0x3D), and whether the speed x is 0 too (held): the ROM moves by
    /// them before its next update, so the port's next move uses them as set (checked in
    /// mGBA, level 0x59: a stomp, then 0x400 up on the next frame, not 0x3B0).
    object_speed: Option<(bool, i32)>,
    /// Sky flight (+0x27, negative while it runs): 0x80 from an orange note block, 0xD0
    /// arriving in the area above (0x080A8000).
    pub sky: i8,
    /// Behind the scenery (0x03003D06): 0xF0, -1 on odd frames, held at 1 while the player
    /// is inside scenery.
    pub behind: u8,
    /// Behind and inside scenery this frame (0x03003D05): enemies and their shots miss.
    pub hidden: bool,
    /// Course clear: has stood on the ground since touching the card (+0x43).
    goal_walking: bool,
    /// Skidding this frame: the skid pose, and the skid dust follows (0x08097800).
    pub skidding: bool,
    /// In water (+0x4C).
    pub in_water: bool,
    /// Strokes still showing (+0x4E) and the stroke's step (+0x54, stepped with the walk
    /// cycle).
    stroke: u8,
    stroke_step: u8,
    /// The swimming pose 0x08097724 picked this frame.
    swim_pose: Option<Pose>,
    /// The frog's pose its handler (0x080964C4) picked this frame.
    frog_pose: Option<Pose>,
    /// Held at the water's surface this frame (0x0809588C: +0x103 bit 2).
    surface_hold_active: bool,
    /// Position (1/256 px) and ground flag at the start of this step and of the last one.
    /// The ROM moves the player by last frame's speed before its update; the port moves by
    /// the new speed after it, so its position runs a frame ahead. The water code
    /// (0x0809588C, the swimming handlers) decides on what the ROM sees, the state a step
    /// earlier, and a speed it changes redoes the last move (the ROM's move comes after it).
    now: Option<(i32, i32, bool)>,
    pub(crate) seen: (i32, i32, bool),
    /// The camera y as of last frame, set by the game: the draw (0x080A6E0C) leaves the
    /// player's screen y in +0x18 for the next update.
    pub camera_y: i32,
    /// Last step's handlers left the ground (a jump or stroke): the ROM's air flag changes
    /// at once, only the collision's lags.
    took_off: bool,
    /// Went into or out of the water this frame (0x0809F4C8): the splash follows.
    pub splash: Option<WaterChange>,
    /// Sound effects started this frame (`crate::sound`); the game collects them.
    pub sounds: Sounds,
    /// Frames the jump's sound still plays (0x080E7EB0(0x49) in the tail wag).
    jump_sound: u8,
}

/// Into or out of the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterChange {
    In,
    Out,
}

impl Player {
    /// `px, py` = top-left of a small player's box.
    pub fn spawn(px: i32, py: i32) -> Self {
        Self { x: px * SUB, y: py * SUB, ..Self::default() }
    }

    pub fn px(&self) -> (i32, i32) {
        (self.x.div_euclid(SUB), self.y.div_euclid(SUB))
    }

    pub fn height(&self) -> i32 {
        if self.crouch { Form::Small.height() } else { self.form.height() }
    }

    /// The slope's push the last move took (+0x47).
    pub fn slope_push(&self) -> i32 {
        self.push_taken
    }

    /// Index of the player's touch box in 0x08169624 (0x080485A4): +0x93 & 0xE (0 unless
    /// riding something), | 1 for a big form (+0x37) not crouching (+0x48), + 1 as a
    /// statue (+0x52).
    pub fn rom_box(&self) -> usize {
        (self.form != Form::Small && (!self.crouch || self.statue != 0)) as usize
    }

    /// The small form's probes and box: small, or crouching (+0x48).
    pub fn small_box(&self) -> bool {
        self.form == Form::Small || self.crouch
    }

    /// Centre of the box in pixels.
    pub fn centre(&self) -> (i32, i32) {
        let (px, py) = self.px();
        (px + HITBOX_W / 2, py + self.height() / 2)
    }

    /// Top-left of the ROM's 16x32 player frame, in pixels.
    pub fn frame(&self) -> (i32, i32) {
        self.frame_at(self.x, self.y)
    }

    /// The frame after this step's move, before its collision (`moved`); the frame when
    /// no move ran.
    pub fn moved_frame(&self) -> (i32, i32) {
        if self.moved_now { self.frame_at(self.moved.0, self.moved.1) } else { self.frame() }
    }

    /// The y the head-centre probe read when the last slope pass found the head against a
    /// ceiling (+0x72 set).
    pub(crate) fn ceiling_probe(&self) -> Option<i32> {
        self.ceiling_touch.then_some(self.head_probe_y)
    }

    /// The speed y (1/256 px) the vertical scroll reads (+0x1D).
    pub(crate) fn scroll_vy(&self) -> i32 {
        match self.ahead {
            Some(a) => a.vy,
            None if self.moved_now => self.moved_vy,
            None => self.vy,
        }
    }

    /// Moved by a pipe instead: `moved_frame` is where he is.
    pub(crate) fn moved_here(&mut self) {
        self.moved_now = false;
    }

    /// Puts the frame's top-left at (fx, fy), 1/256 px (the ROM's +0 / +4).
    pub fn set_frame_sub(&mut self, fx: i32, fy: i32) {
        self.x = fx + (FRAME_W / 2 - HITBOX_W / 2) * SUB;
        self.y = fy + (FRAME_H - self.height()) * SUB;
    }

    /// The frame for a box at (x, y), 1/256 px.
    fn frame_at(&self, x: i32, y: i32) -> (i32, i32) {
        let (px, py) = (x.div_euclid(SUB), y.div_euclid(SUB));
        (px + HITBOX_W / 2 - FRAME_W / 2, py + self.height() - FRAME_H)
    }

    fn is_raccoon(&self) -> bool {
        self.form.has_tail()
    }

    /// Changes form, keeping the feet where they are.
    pub fn set_form(&mut self, form: Form) {
        self.set_crouch(false);
        self.y += (self.form.height() - form.height()) * SUB;
        self.form = form;
        if !form.has_tail() {
            self.flight = 0;
            self.whip = 0;
        }
        if form != Form::Tanooki {
            self.statue = 0;
        }
    }

    /// Entering a level from the map (0x08094E4C in sub-state 0x19): standing if the probe
    /// at frame (8, 0x21) is at least top-solid, and the header's start kind becomes the
    /// slide byte (+0x28), so World 1-5 (kind 1) starts with Mario already sliding, in the
    /// slide pose.
    pub fn start(&mut self, kind: u8, map: &Level) {
        let (fx, fy) = self.frame();
        self.on_ground = map.at((fx + 8).div_euclid(TILE_PX), (fy + 0x21).div_euclid(TILE_PX)) != TileKind::Empty;
        self.slide = kind as i32;
        self.slide_pose = kind == 1;
    }

    /// Mushroom (0x0806B158): small -> big, with the grow animation (+0x3B = 0x2F; the form
    /// request +0x50 is applied the next frame, so the animation runs with the new form).
    pub fn grow(&mut self) {
        if self.form == Form::Small {
            self.set_form(Form::Big);
            self.morph = MORPH_FRAMES;
            self.sounds.play_all(&sound::POWER_UP);
        } else {
            self.sounds.play(sound::POWER_KEPT);
        }
    }

    /// Super Leaf (0x0806B254): any other form -> raccoon behind a puff of smoke (+0x3E =
    /// 0x17, sound 0x4B).
    pub fn leaf(&mut self) {
        if self.form != Form::Raccoon {
            self.request_hold();
            self.set_form(Form::Raccoon);
            self.puff = PUFF_FRAMES;
            self.sounds.play(sound::PUFF);
        } else {
            self.sounds.play(sound::POWER_KEPT);
        }
    }

    /// Fire Flower (0x0806B1E4): any other form -> fire (request +0x50 = 3) with the flash
    /// +0x3F = 0x1F; already fire, nothing but the points.
    pub fn fire_flower(&mut self) {
        if self.form != Form::Fire {
            self.request_hold();
            self.set_form(Form::Fire);
            self.flash = FIRE_FLASH;
            self.sounds.play_all(&sound::POWER_UP);
        } else {
            self.sounds.play(sound::POWER_KEPT);
        }
    }

    /// Starman (0x0806B058): +0x3D = 0xE0, the chain restarts unless a star is running,
    /// palette timer +0x24 = 3, step +0x25 = 0.
    pub fn starman(&mut self) {
        self.sounds.play(sound::STAR);
        if self.star == 0 {
            self.star_chain = 0;
        }
        self.star = STAR_TIME;
        self.star_palette = 0;
        self.star_timer = 3;
    }

    /// 0x08009180 (each frame the star runs): the palette steps every 4 frames while
    /// +0x3D >= 0x40, then every 6, then every 7 below 0x1E; plain again below 5.
    fn star_flash(&mut self) {
        if self.star == 1 {
            self.star_palette = 0;
            return;
        }
        self.star_timer -= 1;
        if self.star_timer < 0 {
            self.star_timer = match self.star {
                0x40.. => 3,
                0x1E..=0x3F => 5,
                _ => 6,
            };
            self.star_palette = self.star_palette.wrapping_add(1);
            if self.star < 5 {
                self.star_palette = 0;
            }
        }
    }

    /// 0x0808C068: Fire Mario (a fireball) or the Hammer Suit (a hammer) throws on a new B
    /// press, not crouching (+0x48); the game checks the slots.
    pub fn wants_fireball(&self, pressed: Buttons) -> bool {
        matches!(self.form, Form::Fire | Form::Hammer)
            && pressed.contains(Buttons::B)
            && !self.transforming()
            && !self.crouch
    }

    /// Busy with a transformation: frozen, and hits are ignored (0x0804A5F4 returns early
    /// while +0x3B or +0x3E is set).
    pub fn transforming(&self) -> bool {
        self.morph != 0 || self.puff != 0 || self.flash != 0
    }

    /// 0x080952F0, on a form request: 0x20 frames' hold from the Fire and raccoon forms (2, 3
    /// and 7), none from the others.
    fn request_hold(&mut self) {
        self.hit_hold = if matches!(self.form, Form::Fire | Form::Raccoon) { HIT_HOLD } else { 0 };
        self.late_hold = self.hit_hold != 0;
    }

    /// Takes a hit. Returns false if the player had no hit points left.
    pub fn hurt(&mut self) -> bool {
        self.request_hold();
        match self.form {
            Form::Raccoon | Form::Fire => {
                self.set_form(Form::Big);
                self.sounds.play_all(&sound::HURT);
            }
            // 0x0804A5F4: a suit is lost with sound 0x4F (and the outline floating away,
            // 0x0804A420: `Game::hurt` adds a `suit_loss::SuitLoss`); big again, no animation.
            Form::Frog | Form::Tanooki | Form::Hammer => {
                self.set_form(Form::Big);
                self.sounds.play(sound::SUIT_LOST);
            }
            Form::Big => {
                // 0x0804A5F4: big shrinks with the same animation, played backwards.
                self.set_form(Form::Small);
                self.morph = MORPH_FRAMES;
                self.sounds.play_all(&sound::HURT);
            }
            Form::Small => return false,
        }
        true
    }

    /// Per-frame timers of the player loop (0x08094780: bytes +0x64..+0x70) and the speed
    /// dither.
    pub(crate) fn step_timers(&mut self) {
        self.p_timer = self.p_timer.saturating_sub(1);
        self.land_hold = self.land_hold.saturating_sub(1);
        self.wag = self.wag.saturating_sub(1);
        self.whip = self.whip.saturating_sub(1);
        self.throw = self.throw.saturating_sub(1);
        self.push_timer = self.push_timer.saturating_sub(1);
        self.step_dither();
    }

    /// Advances one frame. `frame` is the global frame counter. Returns the tile the
    /// head-centre probe hit while moving up, if any.
    pub fn step(&mut self, held: Buttons, pressed: Buttons, map: &Level, frame: u32) -> Option<(i32, i32)> {
        // 0x080A8000: the puff (+0x3E) and the grow / shrink steps (+0x3B) replace the
        // player's update while they run.
        self.moved_now = false;
        self.let_go = false;
        self.ahead = None;
        self.skidding = false;
        self.held = held;
        self.side_pipe = None;
        self.side_cells = [(-1, -1); 2];
        // 0x08094780 runs these whatever holds the player (mGBA: 0x03003CED through a shrink).
        self.step_timers();
        // 0x08094BD8 asks for the puff and the flash before 0x080A8000 counts them, for the
        // grow / shrink steps after: the player moves again on the frame those end.
        self.caught_up = false;
        let was_busy = self.busy;
        self.busy = self.flash != 0 || self.puff != 0;
        self.flash = self.flash.saturating_sub(1);
        self.puff = self.puff.saturating_sub(1);
        if !self.busy && self.morph != 0 {
            self.morph -= 1;
            self.busy = self.morph != 0;
        }
        if self.busy {
            if !was_busy && self.put_off.is_none() {
                self.late_update(held, pressed, map, frame);
            }
            return None;
        }
        // The move a hit inside the update put off (`undo_move`), by the speed it was given.
        if let Some((dx, dy)) = self.put_off.take() {
            self.caught_up = true;
            self.x += dx;
            self.y += dy;
            self.let_go = true;
            return None;
        }
        if let Some((dx, dy)) = self.late_move.take() {
            self.x += dx;
            self.y += dy;
            self.let_go = true;
            return None;
        }
        self.update(held, pressed, map, frame)
    }

    /// The player's update while nothing holds him.
    fn update(&mut self, held: Buttons, pressed: Buttons, map: &Level, frame: u32) -> Option<(i32, i32)> {
        let lift_carry = std::mem::take(&mut self.lift_carry);
        // 0x080A8000: sky flight: no speed across; the y speed byte is +0x27, which counts
        // up to 0 one a frame. In the ROM the player moves +0x27 + 1 a frame (checked in
        // mGBA: 126, 125, ... / 16 px after +0x27 = 0x80).
        let flying = self.sky < 0;
        if flying {
            self.vx = 0;
            self.sky += 1;
        }
        // 0x080A6E0C: the star runs down on odd frames.
        if self.star != 0 {
            if frame & 1 != 0 {
                self.star -= 1;
            }
            if self.star == 0 {
                self.star_chain = 0;
            } else {
                self.star_flash();
            }
        }
        self.clock = frame;
        self.stood_still = std::mem::take(&mut self.stand_still);
        let (held, pressed) = if self.stood_still { (Buttons::empty(), Buttons::empty()) } else { (held, pressed) };
        if self.stood_still {
            self.vx = 0;
            self.held = held;
        }

        let wall_push = std::mem::take(&mut self.wall_push);
        let last = self.now.replace((self.x, self.y, self.on_ground));
        self.seen = last.unwrap_or((self.x, self.y, self.on_ground));
        self.seen.2 &= !self.took_off;
        let grounded = self.on_ground;
        self.crouch_check(held, map);
        let wedged = std::mem::take(&mut self.wedged);
        self.spiked |= std::mem::take(&mut self.wedge_spiked);
        // The Tanooki's handler (0x08096778 / 0x08096798) first runs the statue
        // (0x08097FE0): while it holds, nothing else moves him.
        if self.form == Form::Tanooki && self.statue_step(held, pressed) {
            self.frog_pose = None;
            self.update_p_meter(frame);
            self.move_x(map);
            return self.move_y(map);
        }
        // 0x0809588C: wedged on the ground, this frame's presses are dropped (0x03003AEC).
        let mut pressed = if wedged { Buttons::empty() } else { pressed };
        let (vx, vy) = (self.vx, self.vy);
        let mut jumped = false;
        self.splash = self.water(held, &mut pressed, map, frame);
        if (vx, vy) != (self.vx, self.vy) {
            self.x = self.seen.0 + self.vx + wall_push as i32 * SUB;
            self.y = self.seen.1 + self.vy;
        }
        if self.in_water {
            // 0x0809A7E8: no sliding in the water, but a landing still sets the uphill flag.
            self.slide = 0;
            // 0x0809588C steps the walk cycle (0x08097800) before the swimming handlers.
            self.animate_walk(held);
            if self.form != Form::Frog {
                self.swim_horizontal(held);
                self.swim_vertical(pressed, frame);
            }
            self.land_late();
            if self.on_ground {
                self.set_uphill();
            }
            self.swim_pose = None;
            if !self.seen.2 {
                self.stroke_pose(pressed, frame);
            }
        } else {
            self.horizontal(held, map);
            let standing = self.on_ground;
            self.vertical(held, pressed);
            // The jump sets the ROM's air flag (+0x35) before the form's handler reads it.
            jumped = standing && !self.on_ground;
            if jumped && self.riding.is_some() {
                self.x -= lift_carry;
            }
            self.land_late();
            self.slide(held);
        }
        self.frog_pose = None;
        if self.form == Form::Frog && !self.carrying {
            if self.in_water {
                self.frog_swim(held, frame);
            } else {
                self.frog_hop(held, self.seen.2 && !jumped);
            }
        }
        self.took_off = grounded && !self.on_ground;
        if self.took_off {
            self.y -= self.floor_snap;
        }
        if flying {
            self.vx = 0;
            self.vy = (self.sky as i32 + 1) * UNIT;
        }
        if self.is_raccoon() && !self.in_water {
            self.raccoon(pressed);
        }
        self.update_p_meter(frame);
        // The P-Wing (map form 8, 0x08094E4C each frame): a full meter and endless flight.
        if self.p_wing {
            self.p_meter = P_FULL;
            self.flight = u16::MAX;
        }
        // 0x0809B598's tile handlers: spikes and munchers end the chain before quicksand.
        let spiked = self.tile_hazards(map);
        self.spiked |= spiked;
        if spiked {
            self.in_sand = false;
        } else {
            self.quicksand(pressed, map);
        }
        // The ROM's next water check comes before its move: falling in stops the fall (and
        // in the air the motion across), at the surface the rise is held (`surface_hold`),
        // and the move goes by that; the speeds themselves change next step (`water`).
        self.wall_stop(wall_push);
        let (x, y, ground) = self.now.unwrap_or((self.x, self.y, self.on_ground));
        let mut speeds = (self.vx, self.vy);
        if !self.in_water && self.head_in_water(map, x, y) {
            if self.vy >= 0 {
                self.vy = 0;
                if !ground {
                    self.vx = 0;
                }
            }
        } else if let Some(rise) = self.surface_hold(map, x, y, ground, frame.wrapping_add(1)) {
            self.vy = rise * UNIT;
        }
        // The speed an object set replaces this update's (the ROM updates after the move
        // by it) and stays after the move.
        if let Some((hold, vy)) = self.object_speed.take() {
            self.vy = vy;
            speeds.1 = vy;
            if hold {
                self.vx = 0;
                speeds.0 = 0;
            }
        }
        if let Some(vx) = self.object_vx.take() {
            self.vx = vx;
            speeds.0 = vx;
        }
        if self.wedge_push(map) {
            speeds.0 = 0;
        }
        speeds.1 = if self.wedge { self.vy } else { speeds.1 };
        let moved_by = (self.vx, self.vy);
        self.move_x(map);
        let head_hit = self.move_y(map);
        if self.vx == moved_by.0 {
            self.vx = speeds.0;
        }
        if self.vy == moved_by.1 {
            self.vy = speeds.1;
        }
        self.white_block(held, map);
        self.behind_scenery(map, frame);
        if (self.on_ground || self.sunk()) && !self.in_water {
            self.animate_walk(held);
        }
        if self.on_ground && !self.in_water {
            self.skidding = self.skids(held);
        }
        head_hit
    }

    /// 0x0809588C: into the water when the head probe at frame (8, 0x14 small / 0x0A) is
    /// in it. With the head out of it: on the ground, out of the water; in the air, out once
    /// the foot probe at frame (8, 0x20) is in open air (tested while falling), otherwise
    /// at the surface: the rise is held to -0xC, A does nothing and Up + A jumps out.
    fn water(&mut self, held: Buttons, pressed: &mut Buttons, map: &Level, frame: u32) -> Option<WaterChange> {
        self.surface_hold_active = false;
        let (fx, fy) = self.frame_at(self.seen.0, self.seen.1);
        let ground = self.seen.2;
        let dy = if self.small_box() { 0x14 } else { 0x0A };
        let (hx, hy) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + dy));
        let head_solid = map.at(hx, hy) != TileKind::Empty;
        if !head_solid && map.is_water(hx, hy) {
            if self.in_water {
                return None;
            }
            self.in_water = true;
            return Some(self.enter_or_leave_water(WaterChange::In));
        }
        if !self.in_water {
            return None;
        }
        let vy = self.vy / UNIT;
        if ground {
            if head_solid {
                return None;
            }
            return Some(self.leave_water());
        }
        if head_solid || vy >= 0 {
            let (tx, ty) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + 0x20));
            if map.at(tx, ty) == TileKind::Empty && !map.is_water(tx, ty) {
                return Some(self.leave_water());
            }
            if head_solid {
                return None;
            }
        }
        let mut rise = vy.max(SURFACE_RISE);
        if frame & 7 == 0 {
            rise += 1;
        }
        self.vy = rise * UNIT;
        self.surface_hold_active = true;
        pressed.remove(Buttons::A);
        if held.contains(Buttons::UP | Buttons::A) {
            self.vy = if self.small_box() { LEAP_SMALL } else { LEAP } * UNIT;
            return Some(self.leave_water());
        }
        None
    }

    /// `water`'s head probe for a box at (x, y): in a water cell that does not collide.
    fn head_in_water(&self, map: &Level, x: i32, y: i32) -> bool {
        let (fx, fy) = self.frame_at(x, y);
        let dy = if self.small_box() { 0x14 } else { 0x0A };
        let (hx, hy) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + dy));
        map.at(hx, hy) == TileKind::Empty && map.is_water(hx, hy)
    }

    /// The surface part of `water` for a frame at box (x, y) with ground flag `ground`: in
    /// the water, airborne, the head probe out of it and not in ground, and (falling) the
    /// foot probe still in water or ground: the speed byte held to -0xC, +1 when
    /// `frame & 7 == 0`.
    fn surface_hold(&self, map: &Level, x: i32, y: i32, ground: bool, frame: u32) -> Option<i32> {
        if !self.in_water || ground {
            return None;
        }
        let (fx, fy) = self.frame_at(x, y);
        let dy = if self.small_box() { 0x14 } else { 0x0A };
        let (hx, hy) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + dy));
        if map.at(hx, hy) != TileKind::Empty || map.is_water(hx, hy) {
            return None;
        }
        let vy = self.vy / UNIT;
        if vy >= 0 {
            let (tx, ty) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + 0x20));
            if map.at(tx, ty) == TileKind::Empty && !map.is_water(tx, ty) {
                return None;
            }
        }
        Some(vy.max(SURFACE_RISE) + (frame & 7 == 0) as i32)
    }

    fn leave_water(&mut self) -> WaterChange {
        self.in_water = false;
        self.stroke = 0;
        self.enter_or_leave_water(WaterChange::Out)
    }

    /// 0x0809F4C8: falling in (or walking out) stops the fall, and the motion across if in
    /// the air; air bubbles come out (the game spawns them with the splash).
    fn enter_or_leave_water(&mut self, change: WaterChange) -> WaterChange {
        if self.vy >= 0 {
            self.vy = 0;
            if !self.seen.2 {
                self.vx = 0;
            }
        }
        change
    }

    /// 0x08096EB4 -> 0x08096D24 with the swimming table; friction applies in the water too.
    fn swim_horizontal(&mut self, held: Buttons) {
        let dir = match (held.contains(Buttons::LEFT), held.contains(Buttons::RIGHT)) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        };
        let (table, target) = if self.seen.2 { (SWIM_FLOOR, SWIM_FLOOR_MAX) } else { (SWIM_AIR, SWIM_MAX) };
        let speed = self.vx / UNIT;
        if dir == 0 {
            if speed != 0 {
                self.accelerate(if speed < 0 { -table[0] } else { table[0] });
            }
            return;
        }
        self.facing_left = dir < 0;
        let delta = if speed != 0 && speed.signum() != dir {
            table[2]
        } else if speed.abs() == target {
            return;
        } else if speed.abs() < target {
            table[1]
        } else {
            table[0]
        };
        self.accelerate(delta * dir);
    }

    /// 0x080974C8: A strokes; in the water the speed byte rises by 1 a frame, or every
    /// other frame (bit 1 of the frame counter clear) while sinking.
    fn swim_vertical(&mut self, pressed: Buttons, frame: u32) {
        let mut vy = self.vy / UNIT;
        if pressed.contains(Buttons::A) {
            self.sounds.play(sound::SWIM);
            if self.seen.2 {
                vy = STROKE;
                self.on_ground = false;
                self.seen.2 = false;
            } else {
                vy += STROKE;
            }
        }
        if !self.seen.2 {
            if vy < 0 || frame & 2 == 0 {
                vy += 1;
            }
            // Rising more than 0x14 px above the top of the screen pushes back down.
            let screen_y = self.frame_at(self.seen.0, self.seen.1).1 - self.camera_y;
            if vy < 0 && screen_y < -SCREEN_TOP_REACH {
                vy += SCREEN_TOP_PUSH;
            }
            if !(-SWIM_LIMIT..SWIM_LIMIT).contains(&vy) {
                vy = if vy < 0 { -SWIM_LIMIT } else { SWIM_LIMIT };
            }
            if (std::mem::take(&mut self.bonk) || self.ceiling_touch) && vy < 0 {
                vy = 0;
            }
            if std::mem::take(&mut self.bump_speed) {
                vy = self.ceiling_fall.max(1);
            }
        }
        self.vy = vy * UNIT;
        self.flight = 0;
    }

    /// 0x08097724: a stroke starts on A (+0x4E counts the strokes to show, +0x54 restarts);
    /// each shows for six walk-cycle steps, the last step held while the count runs down.
    /// Without strokes and with no speed across, the paddling steps with the frame counter.
    fn stroke_pose(&mut self, pressed: Buttons, frame: u32) {
        if pressed.contains(Buttons::A) {
            if self.stroke == 0 {
                self.walk_timer = 0;
            }
            self.stroke_step = 0;
            self.stroke = self.stroke.saturating_add(1);
        }
        self.swim_pose = Some(if self.stroke == 0 {
            if self.vx / UNIT == 0 {
                self.walk_step = ((frame >> 4) & 3) as u8;
            }
            Pose::SwimIdle(self.walk_step)
        } else {
            if self.stroke_step > 5 {
                self.stroke -= 1;
            }
            Pose::Swim(self.stroke_step.min(5))
        });
    }

    /// Adds `delta` (1/256 speed units) to the speed byte through the dithering accumulator.
    /// 0x08097FE0: Down held and B pressed (not carrying, not already stone) turns the
    /// Tanooki to stone behind a puff (+0x3E = 0x17, sound 0x4B; the request 0x20 sets
    /// +0x52 = 0xC0). Each frame of it: -1, back with a puff at 1 or when Down is let go;
    /// the speed across is 0 (unless sliding), in the air the fall gains 7. True while it
    /// holds (the other handlers do not run).
    fn statue_step(&mut self, held: Buttons, pressed: Buttons) -> bool {
        if self.statue == 0 {
            if !self.carrying && held.contains(Buttons::DOWN) && pressed.contains(Buttons::B) {
                self.set_crouch(false);
                self.statue = STATUE_FRAMES;
                self.puff = PUFF_FRAMES;
                self.sounds.play(sound::PUFF);
            }
            return false;
        }
        if self.statue == 1 || !held.contains(Buttons::DOWN) {
            self.statue = 0;
            self.puff = PUFF_FRAMES;
            // 0x0809811C.
            self.sounds.play(sound::PUFF);
        } else {
            self.statue -= 1;
        }
        if self.slide == 0 {
            self.vx = 0;
        }
        if !self.seen.2 {
            self.vy = (self.vy / UNIT + STATUE_FALL).min(MAX_FALL) * UNIT;
        }
        true
    }

    /// The frog on land (0x080964C4, after the speed updates): on the ground with no hop
    /// running the speed across is 0, and a direction held starts the next hop (+0x67 =
    /// 0x1F, sound 0x42); in the air +0x67 = 0.
    fn frog_hop(&mut self, held: Buttons, ground: bool) {
        let step = if ground {
            if self.throw == 0 {
                self.vx = 0;
                if !(held & (Buttons::LEFT | Buttons::RIGHT)).is_empty() {
                    self.throw = FROG_HOP;
                    self.sounds.play(sound::FROG_HOP);
                }
            }
            self.throw >> 3
        } else {
            self.throw = 0;
            1
        };
        self.frog_pose = Some(Pose::Walk(step));
    }

    /// The frog in the water (0x08096588), instead of the swimming handlers: Up / Down set
    /// the speed byte to -0x10 / 0x10 (no rising more than 0x14 px above the screen; Up is
    /// ignored at the surface), else it eases to 0 by 1 a frame; Left / Right set 0x10 the
    /// held way, else it eases to 0. A held doubles them. The pose: the way he swims (across
    /// over up / down) by step 0x0813DD67[(frame >> 3, >> 2 with A) & 7]; idle, 0x15 on the
    /// floor or paddling 0x1F / 0x20 by frame bit 3.
    fn frog_swim(&mut self, held: Buttons, frame: u32) {
        let fast = held.contains(Buttons::A);
        let double = |v: i32| if fast { v * 2 } else { v };
        let mut dir = None;
        let mut vy = self.vy / UNIT;
        let surface = self.surface_hold_active;
        let up = held.contains(Buttons::UP) && !surface;
        if held.contains(Buttons::DOWN) || up {
            let down = held.contains(Buttons::DOWN);
            dir = Some(if down { 2 } else { 0 });
            let screen_y = self.frame_at(self.seen.0, self.seen.1).1 - self.camera_y;
            vy = if down { FROG_SWIM } else if screen_y < -SCREEN_TOP_REACH { 0 } else { -FROG_SWIM };
            vy = double(vy);
            // Rising leaves the floor; Down keeps the ground flag (the ROM's collision
            // clears it only for a rise), so the next water check still sees him standing.
            if vy < 0 {
                self.on_ground = false;
            }
        } else {
            vy -= vy.signum();
        }
        self.vy = vy * UNIT;
        let speed = self.vx / UNIT;
        let lr = held & (Buttons::LEFT | Buttons::RIGHT);
        if lr.is_empty() {
            if speed == 0 && self.seen.2 && dir.is_none() {
                self.frog_pose = Some(Pose::Walk(0));
                return;
            }
            self.vx = (speed - speed.signum()) * UNIT;
        } else {
            let left = lr.contains(Buttons::LEFT);
            self.facing_left = left;
            self.vx = double(if left { -FROG_SWIM } else { FROG_SWIM }) * UNIT;
            dir = Some(1);
        }
        self.frog_pose = Some(match dir {
            Some(d) => {
                let step = (frame >> if fast { 2 } else { 3 }) & 7;
                if step == 0 && frame & 3 == 0 {
                    self.sounds.play(sound::SWIM);
                }
                Pose::FrogSwim(d, FROG_SWIM_STEPS[step as usize])
            }
            None => Pose::FrogIdle((frame & 8 != 0) as u8),
        });
    }

    fn accelerate(&mut self, delta: i32) {
        let step = (self.dither as i32 + delta).div_euclid(256);
        self.vx += step * UNIT;
    }

    /// 0x08096884 / 0x08096D24.
    fn horizontal(&mut self, held: Buttons, map: &Level) {
        // The ROM's speed update reads the air flag its last collision left: the one the
        // port's collision left a step earlier (its position runs a frame ahead).
        let ground = self.seen.2;
        let dir = match (held.contains(Buttons::LEFT), held.contains(Buttons::RIGHT)) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        };
        let speed = self.vx / UNIT;
        let run = held.contains(Buttons::B);
        let wading = self.wading(map);
        let target = match (run, self.p_meter == P_FULL) {
            _ if wading && !ground => SWIM_MAX,
            (run, full) if wading && self.form == Form::Frog => FROG_WADE_MAX[run as usize + (run && full) as usize],
            _ if wading => WADE_MAX,
            _ if self.uphill => {
                // The walk cycle also runs twice as fast (+0x4B).
                self.walk_timer += 1;
                if run { UPHILL_RUN_MAX } else { UPHILL_WALK_MAX }
            }
            _ if self.stuck > 0 => STUCK_MAX[(self.stuck as usize).min(STUCK_MAX.len()) - 1],
            (false, _) => WALK_MAX,
            (true, false) => RUN_MAX,
            (true, true) => P_MAX,
        };
        // P-meter input (+0x53) and take-off permission (+0x1F); not uphill, nor with
        // Micro-Goombas on.
        if run && ground && !wading && !self.uphill && self.stuck == 0 && self.slide == 0 {
            self.running = speed.abs() >= RUN_MAX;
            if speed.abs() >= WALK_MAX && dir != 0 && dir == speed.signum() && self.p_timer == 0 && self.p_meter > 0x3E {
                self.fly_ready = true;
            }
        }
        let (friction, accel, skid) = match () {
            _ if wading => {
                let t = if ground { SWIM_FLOOR } else { SWIM_AIR };
                (t[0], t[1], t[2])
            }
            _ => SPEED_STEPS[self.form.id() as usize],
        };
        if dir == 0 {
            if ground && speed != 0 {
                self.accelerate(if speed < 0 { -friction } else { friction });
            }
            return;
        }
        if self.whip == 0 {
            self.facing_left = dir < 0;
        }
        let delta = if speed != 0 && speed.signum() != dir {
            skid
        } else if speed.abs() == target {
            return;
        } else if speed.abs() < target {
            accel
        } else if !ground {
            return;
        } else {
            friction
        };
        self.accelerate(delta * dir);
    }

    /// 0x08096884: wading, out of the water (+0x4C) with the probe at frame (8, 0x1D) in it
    /// and the one at (8, 0x14 small / 8) not (`Level::player_water`).
    fn wading(&self, map: &Level) -> bool {
        let (fx, fy) = self.frame_at(self.moved.0, self.moved.1);
        let water = |dy: i32| map.player_water((fx + 8).div_euclid(TILE_PX), (fy + dy).div_euclid(TILE_PX));
        water(0x1D) && !water(if self.small_box() { 0x14 } else { 8 })
    }

    /// 0x08096F9C: jump, gravity.
    fn vertical(&mut self, held: Buttons, pressed: Buttons) {
        let mut vy = self.vy / UNIT;
        // As in `horizontal`: the air flag of the ROM's last collision. Its collision comes
        // after this update, so a landing (the port's last collision) still stops the fall.
        let mut ground = self.seen.2;
        let landed = self.on_ground;
        self.jump_sound = self.jump_sound.saturating_sub(1);
        if ground && pressed.contains(Buttons::A) {
            self.sounds.play(sound::JUMP);
            self.jump_sound = JUMP_SOUND_FRAMES;
            let speed = (self.vx / UNIT).unsigned_abs() as usize;
            vy = JUMP_BASE - JUMP_BONUS[(speed >> 4).min(7)];
            self.on_ground = false;
            ground = false;
            self.flutter = 0;
            // 0x0809D72C: a full P-meter and a running start lets the raccoon take off.
            if self.p_meter == P_FULL && self.fly_ready {
                self.fly_ready = false;
                self.flight = FLIGHT_TIME;
            }
            if self.p_meter == P_FULL {
                self.land_hold = 0;
            }
        }
        if ground || (landed && self.on_ground) {
            // Landing ends the take-off's flight timer (+0x20) but for the raccoon; the
            // meter stays full (mGBA, 0x18F: small Mario's +0x20 0 on landing, 0x03003C9F
            // still 0x7F).
            // 0x080A517C: a landing with the take-off's timer running and the meter full
            // holds the meter 0x18 frames (mGBA, 0x18F: +0x6C 0x17, 0x16, ... after the
            // landing, 0x03003C9F 0x7F until the next jump).
            if self.flight != 0 && self.p_meter == P_FULL && self.land_hold == 0 {
                self.land_hold = LAND_HOLD_FRAMES;
            }
            // 0x08096F9C on the ground: the timer ends there (0x08173040[form] bit 0 clear),
            // the raccoon's only once that hold is over.
            if !self.is_raccoon() || self.land_hold == 0 {
                self.flight = 0;
            }
            self.vy = vy * UNIT;
            return;
        }
        let g = if vy < HOLD_ABOVE && held.contains(Buttons::A) { GRAVITY_HOLD } else { GRAVITY };
        // The ROM's move clamps the fall to 0x40 and 0x08096F9C adds gravity after it, so
        // the byte reads 0x40 + 5 at full fall (mGBA, World 2-2: 60, 65, 69, 69, ...); the
        // port's move clamps it (`move_y`).
        vy = vy.min(MAX_FALL) + g;
        self.flutter = self.flutter.saturating_sub(1);
        if self.is_raccoon() && pressed.contains(Buttons::A) {
            self.flutter = FLUTTER_FRAMES;
        }
        if self.flutter != 0 && vy >= FLY_RISE {
            if self.flight == 0 {
                if vy >= GLIDE_FALL {
                    vy = GLIDE_FALL;
                }
            } else if self.flight < 0xF {
                vy = if self.flight & 8 != 0 { -0x10 } else { 0 };
            } else {
                vy = FLY_RISE;
            }
        }
        // A ceiling met in the last collision (`slope_pass`) stops what is left of the rise.
        if std::mem::take(&mut self.bonk) && vy < 0 {
            vy = 0;
        }
        if std::mem::take(&mut self.bump_speed) {
            vy = self.ceiling_fall.max(1);
        }
        self.vy = vy * UNIT;
    }

    /// Raccoon extras: tail wag (0x080981C4), speed limit while flying or gliding, tail
    /// whip (0x080984E8).
    fn raccoon(&mut self, pressed: Buttons) {
        if !self.on_ground {
            if pressed.contains(Buttons::A) {
                self.wag = WAG_FRAMES;
                // 0x080981C4: not over the jump's own sound.
                if self.jump_sound == 0 {
                    self.sounds.play(sound::TAIL);
                }
            }
            // While flying or fluttering (a jump's own press flutters too, +0x39), speed from
            // walking speed up (0x08172C82) bleeds off by 1.
            let speed = self.vx / UNIT;
            if (self.flight != 0 || self.flutter != 0) && speed.abs() >= WALK_MAX {
                self.vx -= speed.signum() * UNIT;
            }
        }
        if pressed.contains(Buttons::B) && self.whip == 0 {
            self.whip = WHIP_FRAMES;
            self.sounds.play(sound::TAIL);
        }
        if self.whip == 11 || self.whip == 3 {
            self.facing_left = !self.facing_left;
        }
    }

    /// 0x0809F9A0. A full meter while running sets the hold timer on every frame, not
    /// only once the timer is out (mGBA, 0x18E: +0x69 reads 0x0F all through a full-speed
    /// run, so the meter stays full for 0x10 frames after it).
    fn update_p_meter(&mut self, frame: u32) {
        if self.flight != 0 {
            if frame & 1 != 0 {
                self.flight -= 1;
                if self.flight == 0 && self.land_hold == 0 {
                    self.p_meter = 0;
                }
            }
        } else if self.p_meter == P_FULL && self.land_hold != 0 {
        } else if self.p_meter == P_FULL && self.running {
            self.p_timer = P_HOLD_FRAMES;
        } else if self.p_timer == 0 {
            if self.running {
                self.p_meter = (self.p_meter << 1 | 1) & P_FULL;
                self.p_timer = P_FILL_FRAMES;
            } else {
                self.p_meter >>= 1;
                self.fly_ready = false;
                if self.p_meter != 0 {
                    self.p_timer = P_DRAIN_FRAMES;
                }
            }
        }
        self.running = false;
    }

    /// Tail hit box (x, y, w, h) in pixels while the whip is on a hitting frame
    /// (0x08049970: x + 0x08169D82[facing], 12 wide; y + 16, 15 high in the 16x32 frame).
    pub fn tail_box(&self) -> Option<(i32, i32, i32, i32)> {
        if !self.tail_hitting_for_projectiles() {
            return None;
        }
        let (fx, fy) = self.frame();
        let dx = if self.facing_left { 17 } else { -12 };
        Some((fx + dx, fy + 16, 12, 15))
    }

    /// Whether the ROM's objects (0x08049970) and projectiles (0x0808EAA4) see the tail on a hitting frame
    /// (0x08169D88[+0x6A]: 8, 9, 12, 13). The ROM sets +0x6A = 0x12 before its timer loop
    /// takes 1 off in the same frame (mGBA: 17 after the press frame), so its +0x6A is
    /// `whip` - 1 when they run.
    pub fn tail_hitting_for_projectiles(&self) -> bool {
        self.is_raccoon() && matches!(self.whip.wrapping_sub(1), 8 | 9 | 12 | 13)
    }

    /// Block cell the tail probes this frame (0x0809A748 on whip frame 9: (dy, dx) from
    /// 0x08172DF8 = (24, -7) facing right, (24, 22) facing left).
    pub fn tail_block(&self) -> Option<(i32, i32)> {
        if !self.is_raccoon() || self.whip != 9 {
            return None;
        }
        let (fx, fy) = self.frame();
        let dx = if self.facing_left { 22 } else { -7 };
        Some(((fx + dx).div_euclid(TILE_PX), (fy + TAIL_PROBE_DY).div_euclid(TILE_PX)))
    }

    /// The tail probe's line (0x08099FB8 keeps it unaligned in 0x03003AE0:AE1), where a
    /// coin it knocks out of a block starts from (0x080A03A8).
    pub fn tail_probe_y(&self) -> i32 {
        self.frame().1 + TAIL_PROBE_DY
    }

    /// 0x08097ACC's timers, after the player's update: the kick pose (+0x41) and, on the
    /// ground with a shell, the turn (+0x42 = 7 when the facing changed this frame, then
    /// down by 1 a frame, the turn pose while it ran).
    pub fn step_hold(&mut self, was_left: bool) {
        self.kicking = self.kick != 0;
        self.kick = self.kick.saturating_sub(1);
        if self.hold_turn == 0 && self.carrying && self.on_ground && self.facing_left != was_left {
            self.hold_turn = HOLD_TURN_FRAMES;
        }
        self.turning = self.hold_turn != 0 && self.carrying;
        self.hold_turn = self.hold_turn.saturating_sub(1);
        if !self.carrying {
            self.hold_turn = 0;
        }
    }

    /// Sprite pose, following the ROM's pose routines (0x08097800, 0x08097ACC,
    /// 0x080981C4, 0x080984E8, 0x080983F8).
    pub fn pose(&self) -> Pose {
        if let Some(p) = self.forced_pose {
            return p;
        }
        if self.puff == 0 && self.morph == 0 && !self.in_water {
            // 0x08097ACC, last of all (in the air too).
            if self.stood_still {
                return if self.carrying { Pose::Hold(0) } else { Pose::Walk(0) };
            }
            // 0x08097ACC: the kick pose last, over everything else; before it the shell's
            // poses (0x0809EEB4) replace the walking, running and jumping ones.
            if self.kicking {
                return Pose::Kick;
            }
            if self.carrying {
                if self.turning {
                    return Pose::HoldTurn;
                }
                if self.on_ground {
                    return Pose::Hold(self.walk_step);
                }
                return match self.form {
                    Form::Raccoon | Form::Tanooki => Pose::HoldWag((self.wag >> 2).min(2)),
                    Form::Small => Pose::Hold(1),
                    _ => Pose::Hold(0),
                };
            }
        }
        if self.puff != 0 {
            return Pose::Puff((self.puff & 0xC) >> 2);
        }
        if self.morph != 0 {
            // 0x080A8000: step morph >> 2 of 0x0813DE2F, reversed when the form is small.
            let step = self.morph >> 2;
            return Pose::Morph(if self.form == Form::Small { 11 - step } else { step });
        }
        if self.statue != 0 {
            return Pose::Statue;
        }
        // 0x08096374: sunk in quicksand (+0x57 and +0x58) the air pose is skipped and the
        // ground pose 0x08097800 runs (mGBA, level 0x59, small: 0x3F / 0x3E as the speed
        // dies, 0x3E jumping out).
        if self.sunk() {
            return Pose::Walk(self.walk_step);
        }
        if self.throw != 0 && matches!(self.form, Form::Fire | Form::Hammer) {
            // 0x08098648: 0x0813DE9E[(+0x67 >> 2) (+3 in the air)].
            let step = (self.throw >> 2).min(2);
            return if self.on_ground { Pose::Throw(step) } else { Pose::ThrowAir(step) };
        }
        // In water: the swimming pose the handler picked (before the collision, so it stays
        // on the frame he lands), or 0x08097800's walking pose when it did not run.
        if self.in_water {
            return self.frog_pose.or(self.swim_pose).unwrap_or(Pose::Walk(self.walk_step));
        }
        if self.whip != 0 && self.is_raccoon() {
            let step = (self.whip >> 2).min(4);
            return if self.on_ground { Pose::Whip(step) } else { Pose::WhipAir(step) };
        }
        // 0x08097A94 (from 0x08097800, before the handlers): the slide pose stays on the
        // frame he slides off an edge; a jump's handler replaces it.
        if self.slide_pose && (self.on_ground || self.vy >= 0) {
            return Pose::Slide;
        }
        // 0x080981C4: a crouching raccoon in the air shows 0x0813DE9B[+0x65 >> 2].
        if self.crouch {
            return if self.on_ground { Pose::Crouch } else { Pose::CrouchAir((self.wag >> 2).min(2)) };
        }
        let speed = (self.vx / UNIT).abs();
        // The frog's hop poses replace the others; at P-speed 0x08097ACC shows 0x17.
        if let Some(p) = self.frog_pose {
            return if self.on_ground && speed >= P_MAX - 1 { Pose::Run(0) } else { p };
        }
        if self.on_ground {
            if self.skidding {
                return Pose::Skid;
            }
            return if speed >= P_MAX - 1 { Pose::Run(self.walk_step) } else { Pose::Walk(self.walk_step) };
        }
        let falling = self.vy >= 0;
        if self.is_raccoon() {
            let wag = (self.wag >> 2).min(2);
            return match (self.flight != 0, falling) {
                (true, false) => Pose::FlyUp(wag),
                (true, true) => Pose::FlyDown(wag),
                (false, false) => Pose::Jump,
                (false, true) => Pose::Glide(wag),
            };
        }
        if falling && matches!(self.form, Form::Big | Form::Fire | Form::Hammer) { Pose::Fall } else { Pose::Jump }
    }

    /// After the goal card is touched (0x080A8000 while +0x43 is set; the goal object sets it
    /// every frame the player is on the ground, 0x08067E70 / 0x0806743C): no input. On the
    /// ground the player walks right at speed byte 0x14 (0x080A855C), the walk cycle stepped
    /// by the frame counter ((frame & 6) >> 1, 0x080A85CC); in the air the goal object clears
    /// the speed and the player just falls. `stop` freezes it (+0x40 = 0xFF once it is 0x120
    /// px into the screen).
    pub fn goal_walk(&mut self, map: &Level, frame: u32, stop: bool) {
        self.skidding = false;
        self.whip = 0;
        self.flight = 0;
        self.flutter = 0;
        if stop {
            self.vx = 0;
            return;
        }
        // +0x43 is set the first time the player stands on the ground; from then on
        // 0x080A8000 walks right, also through the air (e.g. off the end of World 1-2's
        // ground), until the player is off the screen.
        self.goal_walking |= self.on_ground;
        if self.goal_walking {
            self.vx = GOAL_WALK * UNIT;
            self.facing_left = false;
            if self.on_ground {
                self.walk_step = ((frame & 6) >> 1) as u8;
            }
        } else {
            self.vx = 0;
        }
        self.vertical(Buttons::empty(), Buttons::empty());
        // The ROM lets the player walk out past the end of the level; here the map's edge
        // is a wall, so it is ignored once reached.
        if self.px().0 + HITBOX_W + 1 >= map.pixel_width() {
            self.x += self.vx;
        } else {
            self.move_x(map);
        }
        self.move_y(map);
    }

    /// 0x08097800: on the ground, moving (speed byte not -1..1) and holding the other way
    /// (+0x63 = the direction of the motion, compared shifted into the pad's left / right
    /// bits).
    fn skids(&self, held: Buttons) -> bool {
        let speed = self.vx / UNIT;
        speed.abs() > 1 && held.contains(if speed > 0 { Buttons::LEFT } else { Buttons::RIGHT })
    }

    /// Sliding down a slope (+0x28). 0x08097800 ends a slide in the air or with Left, Right
    /// or Up held (and shows the slide pose, 0x08097A94: 0x33 small, 0x31 others); then
    /// 0x0809A7E8, on the ground: Down alone on a slope that pushes (0x0816A179: 45 degrees
    /// +/-3, gentle +/-2) starts one; each frame the push is added (not while going up a
    /// slope against the slide), the slide is held within +/-0x40 and loses 1, and it is
    /// the speed. On flat ground it runs down by 1 a frame.
    fn slide(&mut self, held: Buttons) {
        self.slide_pose = self.slide != 0;
        // 0x08097800 runs before the handlers: the air flag of the ROM's last collision, as
        // in `horizontal`.
        if self.slide != 0
            && (!self.seen.2 || held.contains(Buttons::LEFT) || held.contains(Buttons::RIGHT) || held.contains(Buttons::UP))
        {
            self.slide = 0;
        }
        if !self.on_ground {
            return;
        }
        // Only the tile collision's landing writes 0x03003CE4 (0x0809A7E8): standing on an
        // object keeps the last one (mGBA, 2-2: jumping off an uphill slope onto the lift
        // 0x26, the speed runs down to the uphill target 0x16 there).
        if self.riding.is_none() {
            self.set_uphill();
        }
        let (p, mut s) = (self.push, self.slide);
        let against = s != 0 && (if s < 0 { -p } else { p }) < 0;
        if !against {
            if s == 0 {
                // (0x03003AEA & 0xB0) == 0x80: Down, without Left or Right.
                let down_only = held.contains(Buttons::DOWN) && !held.contains(Buttons::LEFT) && !held.contains(Buttons::RIGHT);
                if p == 0 || !down_only {
                    return;
                }
                self.slide_pose = true;
            }
            s = (s + p).clamp(-SLIDE_MAX, SLIDE_MAX);
        }
        s += if s < 0 { 1 } else { -1 };
        self.slide = s;
        self.vx = s * UNIT;
    }

    /// 0x03003CE4, for the next frame's speed: the push against the motion (a speed of 0
    /// counts as rightward). Set only on landing on tiles: a jump, or standing on an
    /// object, keeps it.
    fn set_uphill(&mut self) {
        self.uphill = self.push != 0 && (self.push < 0) != (self.vx < 0);
    }

    /// 0x0809588C, first thing: big forms crouch (+0x48) on the ground with Down alone on
    /// the pad, not while sliding, nor where the slope pushes a moving player (+0x46, so on
    /// a slope Down slides); a crouch lasts through a jump and ends in the water. Not with
    /// Micro-Goombas on.
    fn crouch_check(&mut self, held: Buttons, map: &Level) {
        let pad = held & (Buttons::DOWN | Buttons::UP | Buttons::LEFT | Buttons::RIGHT);
        // 0x0809588C: the small form and the frog never crouch.
        let crouch = if matches!(self.form, Form::Small | Form::Frog) || self.slide != 0 || self.stuck != 0 {
            false
        } else if self.seen.2 {
            !(map.has_slopes() && self.push != 0 && self.vx != 0) && (pad == Buttons::DOWN || self.held_down(map))
        } else {
            self.crouch && !self.in_water
        };
        self.set_crouch(crouch);
    }

    /// 0x0809F0F4: crouched on an object, ground at frame (8, 0x0A) keeps the player down,
    /// as does ground at (0x0E, 0x0E) on one moving right, (1, 0x0E) moving left.
    fn held_down(&self, map: &Level) -> bool {
        let Some(speed) = self.riding.filter(|_| self.crouch) else { return false };
        let (fx, fy) = self.frame();
        let solid = |dx: i32, dy: i32| map.at((fx + dx).div_euclid(TILE_PX), (fy + dy).div_euclid(TILE_PX)) == TileKind::Solid;
        solid(8, 0x0A) || (speed != 0 && solid(if speed > 0 { 0x0E } else { 1 }, 0x0E))
    }

    /// Crouches or stands, keeping the feet where they are.
    fn set_crouch(&mut self, crouch: bool) {
        if crouch != self.crouch {
            let h = self.height();
            self.crouch = crouch;
            self.y += (h - self.height()) * SUB;
        }
    }

    /// Back to where this step started (`now`): a hit from the tile handlers stops the
    /// player before the port's move. Returns whether he stood on the ground there.
    /// Puts the player back at the x the ROM sees this frame (`seen`): its move of this
    /// frame, the port's of the last step, not taken.
    pub(crate) fn back_to_seen_x(&mut self) {
        self.x = self.seen.0;
    }

    /// The update the ROM still ran in the frame of a hit or a change of form that holds him
    /// (`late_hold`, `busy`; the port's moves are one ahead of its speeds): the speeds change now, by that frame's
    /// input and dither, and the move comes when the hold ends (mGBA, 0x18F: Fire Mario
    /// landing on the spiked blocks, Raccoon Mario running into an enemy, Big Mario hit in
    /// the air: 0x20 and 3 when he moves on).
    pub(crate) fn late_update(&mut self, held: Buttons, pressed: Buttons, map: &Level, frame: u32) {
        self.late_hold = false;
        let (x, y) = (self.x, self.y);
        self.update(held, pressed, map, frame);
        self.late_move = Some((self.x - x, self.y - y));
        (self.x, self.y) = (x, y);
    }

    /// The frame's top left before this step's move, where 0x0809588C has the player, and
    /// whether he stood there.
    pub fn seen_frame(&self) -> ((i32, i32), bool) {
        (self.frame_at(self.seen.0, self.seen.1), self.seen.2)
    }

    /// Back to where this step's move began (`height`: his height then), the move put off
    /// until a change of form ends; moving blocks had just `carried` him and will again.
    /// Returns whether he stood there.
    pub(crate) fn undo_move(&mut self, height: i32, carried: i32) -> bool {
        let Some((x, y, ground)) = self.now else { return false };
        let y = y + (height - self.height()) * SUB - carried;
        if self.transforming() {
            self.put_off = Some((self.x - x, self.y - y - carried));
        }
        (self.x, self.y) = (x, y);
        ground
    }

    /// Sets the walk cycle's step (a scripted walk, such as into a sideways pipe).
    /// The speed dither 0x03003CED steps (+0x70) in every frame the player's main runs,
    /// a pipe's way in or out included (checked in mGBA, World 2-2's end pipe: it steps
    /// through the walk in and the way out, and holds only while the area switches).
    pub(crate) fn step_dither(&mut self) {
        self.dither = (self.dither & 0xF0).wrapping_add(0x70);
    }

    pub(crate) fn set_walk_step(&mut self, step: u8) {
        self.walk_step = step & 3;
        self.on_ground = true;
    }

    /// 0x08097800: advance the walk cycle at a speed-dependent rate; standing still with
    /// no direction held shows the standing step.
    fn animate_walk(&mut self, held: Buttons) {
        let speed = (self.vx.abs() / UNIT) as usize;
        self.walk_timer += 1;
        if self.walk_timer >= WALK_STEP_FRAMES[(speed >> 3).min(15)] {
            self.walk_timer = 0;
            self.walk_step = (self.walk_step + 1) & 3;
            self.stroke_step = self.stroke_step.wrapping_add(1);
        }
        if !held.contains(Buttons::LEFT) && !held.contains(Buttons::RIGHT) && speed == 0 {
            self.walk_step = STAND_STEP;
        }
    }

    /// The x move (0x0809588C -> 0x080A35A0): on a slope, moving, the slope's push (+0x46,
    /// kept by 0x0809A7E8 while the speed is not 0) is added for the move: downhill faster,
    /// uphill slower. The sum is held within +/-0x40 (+0x8A >> 2) and the speed keeps what
    /// is left of it once the push is taken off again.
    fn move_x(&mut self, map: &Level) {
        // In the water 0x0809A7E8 returns before keeping it, and a jump leaves no landing.
        // Stopped at the level's left end, the speed stays 0 while it points into it.
        if self.at_left_end && self.vx < 0 {
            self.vx = 0;
        }
        let from = self.frame().0;
        let push = if self.vx != 0 && !self.in_water && self.on_ground { self.push } else { 0 };
        self.push_taken = push;
        let v = self.vx / UNIT + push;
        if v.abs() >= MOVE_MAX {
            self.vx = (v.signum() * MOVE_MAX - push) * UNIT;
        }
        self.x += self.vx + push * UNIT + self.wind_push as i32 * UNIT;
        self.wind_push = 0;
        // The level's left end (checked in mGBA, 1-1 and 1-2, whatever the camera): moving
        // left from a frame at x 4 or less stops the speed, a frame left of 4 is put back at
        // 4 (its fraction kept), and Left no longer moves the player until he turns away.
        if self.vx < 0 && from <= LEFT_END {
            let fx = self.frame().0;
            if fx < LEFT_END {
                self.x += (LEFT_END - fx) * SUB;
            }
            self.vx = 0;
            self.at_left_end = true;
        } else if self.vx > 0 {
            self.at_left_end = false;
        }
        // The walls are pushed out after the y move (`side_walls`, or `slope_pass`); the
        // right end stops the player.
        let max = (map.pixel_width() - HITBOX_W) * SUB;
        if self.x > max {
            self.x = max;
            self.vx = 0;
        }
        self.moved_x = Some(self.x);
        self.moved_vx = if self.stopped_from != 0 { self.stopped_from } else { self.vx };
        self.moved_on_slope = self.push != 0;
        self.moved_slide = self.slide != 0;
    }

    /// Works out `ahead`, what the scroll of this step reads. The ROM moves, updates the speeds,
    /// scrolls and then collides (0x080952F0); the port updates before it moves, so those are
    /// the next step's speeds, taken with the buttons held now and from the speeds before this
    /// step's collision.
    pub(crate) fn look_ahead(&mut self, held: Buttons, map: &Level, frame: u32) {
        self.ahead = None;
        if !self.moved_now && !self.let_go {
            return;
        }
        let mut next = self.clone();
        if self.landed() {
            next.on_ground = false;
        }
        if next.vy == 0 && !next.on_ground {
            next.vy = self.moved_vy;
        }
        (next.bonk, next.bump_speed) = (false, false);
        next.step(held, Buttons::empty(), map, frame);
        if next.moved_now {
            self.ahead = Some(Ahead { vx: next.moved_vx, vy: next.moved_vy, slides: next.moved_slide, facing_left: next.facing_left });
        }
    }

    /// A step for the camera's tests: moved `dy` px lower than where the collision left him.
    #[cfg(test)]
    pub(crate) fn moved_lower(&mut self, dy: i32, landed: bool, on_slope: bool) {
        (self.moved_now, self.on_ground, self.grounded) = (true, true, !landed);
        self.moved = (self.x, self.y + dy * SUB);
        self.moved_on_slope = on_slope;
    }

    /// Landed in this step's collision (in the air when the step began, +0x87).
    pub(crate) fn landed(&self) -> bool {
        self.moved_now && self.on_ground && !self.grounded
    }

    /// The speed x the horizontal scroll reads (+0x1C).
    pub(crate) fn scroll_vx(&self) -> i32 {
        self.ahead.map_or(self.vx, |a| a.vx)
    }

    /// The facing the horizontal scroll reads (+0x60), true left.
    pub(crate) fn scroll_facing(&self) -> bool {
        self.ahead.map_or(self.facing_left, |a| a.facing_left)
    }

    /// On a slope (+0x94, from the last collision) or sliding (+0x28), for the vertical scroll.
    pub(crate) fn scroll_on_slope(&self) -> bool {
        self.moved_now && self.moved_on_slope || self.ahead.map_or(self.slide != 0, |a| a.slides)
    }

    /// The centre x the horizontal scroll follows: where this frame's move put the player,
    /// before a wall pushed him out (0x080952F0 runs the scroll 0x0809869C before the
    /// collision 0x0809A190; mGBA, 0x59: sunk against the quicksand pit's side, the camera
    /// moves 1 px for the move the side takes back).
    pub fn scroll_centre(&mut self) -> i32 {
        self.moved_x.take().unwrap_or(self.x).div_euclid(SUB) + HITBOX_W / 2
    }

    /// 0x0809A190 in a level without slopes: the side probes after both moves, then the
    /// push out of a wall, as in `slope_pass` (checked in mGBA, World 1-1's first pipe:
    /// walking in, the frame is pushed back 1 px a frame and the speed runs up from 0
    /// again, as in 1-5).
    fn side_walls(&mut self, map: &Level) {
        let fx = self.frame_x_sub();
        let fy = self.y + (self.height() - FRAME_H) * SUB;
        // 0x0809E664 does nothing while the player is wedged (+0x104 bit 3, `wedge_push`).
        if self.wedge {
            return;
        }
        let side = self.wall_probe(map, fx, fy);
        self.enters_side_pipe(fx);
        if let Some(side) = side {
            self.x += self.push_out(fx, side, false) - fx;
        }
    }

    /// The side probes (0x0809E40C / 0x0809E528 -> 0x080A1D78, offsets 0x08172D77): the
    /// side by the speed (read before `wall_stop` clears it), by the frame counter when
    /// still. A big box probes at frame x 0xE right / 1 left and y 0xE and 0x1B, a small
    /// one (or crouching) at x 0xD / 2 and y 0x14 and 0x1B (checked in mGBA, World 1-1's
    /// first pipe from both sides, small and big). Levels with slopes keep the port's
    /// earlier probes (x 0xD / 3, y 0x17 small or 0xC big and 0x18), which match mGBA at
    /// World 1-5's pipe where the table's do not: 0x0809E664 has another branch for cell
    /// kinds 0x15 / 0x16 (8 px alignment) that is not decoded yet. Returns the side probed
    /// (1 right, -1 left) when either probe is in a solid cell.
    fn wall_probe(&mut self, map: &Level, fx: i32, fy: i32) -> Option<i8> {
        let vx = if self.vx == 0 { std::mem::take(&mut self.stopped_from) } else { self.vx };
        // The ROM's collision runs after its move, which is this step's in the next frame: that
        // frame's counter (mGBA, 0x18F: pushed out by the blocks coming down beside him).
        let right = vx > 0 || (vx == 0 && self.clock & 1 == 0);
        let small = self.small_box();
        let (dx, upper, lower) = if map.has_slopes() {
            (if right { 0xD } else { 3 }, if small { 0x17 } else { 0xC }, 0x18)
        } else {
            let dx = match (right, small) {
                (true, false) => 0xE,
                (true, true) => 0xD,
                (false, false) => 1,
                (false, true) => 2,
            };
            (dx, if small { 0x14 } else { 0xE }, 0x1B)
        };
        // 0x08099FB8: a probe below the level's bottom (player +0xCA) reads the bottom row
        // (mGBA, 0x59: sunk below it, the quicksand pit's sides still stop him).
        let bottom = map.height as i32 * TILE_PX - 1;
        let wall = |dy: i32| {
            let x = fx.div_euclid(SUB) + dx;
            let y = (fy.div_euclid(SUB) + dy).min(bottom);
            map.at(x.div_euclid(TILE_PX), map.row_at(y)) == TileKind::Solid
        };
        let (x, y) = (fx.div_euclid(SUB) + dx, (fy.div_euclid(SUB) + lower).min(bottom));
        self.side_id = map.collision_id(x.div_euclid(TILE_PX), map.row_at(y)).unwrap_or(0);
        let upper_y = (fy.div_euclid(SUB) + upper).min(bottom);
        self.side_cells = [(x.div_euclid(TILE_PX), map.row_at(upper_y)), (x.div_euclid(TILE_PX), map.row_at(y))];
        (wall(upper) || wall(lower)).then_some(if right { 1 } else { -1 })
    }

    /// 0x0809B598, run by the collision after the side probes and before the push out: on
    /// the ground (+0x35 = 0), the lower side probe (+0x10) on a sideways pipe end 0xB5, and
    /// the way in held, picked by the frame x's pixel: right (0x08172E55[0] = R) in a cell's
    /// left half, left (L) in its right half. The push out still follows, and then the
    /// entry clears the x fraction (checked in mGBA, World 2-2's end pipe: running in at
    /// speed 35, the frame moves to x 0x7C44, is pushed to 0x7C34 and the entry +0x4A is
    /// set that frame with x 0x7C300). Which side was probed is not checked, as in the ROM.
    fn enters_side_pipe(&mut self, fx: i32) -> bool {
        if !self.grounded || self.side_id != crate::pipes::SIDE_PIPE {
            return false;
        }
        let (dir, key) = if fx.div_euclid(SUB) & 0xF < 8 {
            (crate::pipes::RIGHT, Buttons::RIGHT)
        } else {
            (crate::pipes::LEFT, Buttons::LEFT)
        };
        if !self.held.contains(key) {
            return false;
        }
        self.side_pipe = Some(dir);
        true
    }

    /// 0x0809E664's push out of a wall: 1 px a frame away from the side probed until the
    /// frame x lines up (0x08172DDD: x + 0xE / 2 big, 0xD / 3 small, a multiple of 16; in
    /// levels with slopes, as checked at World 1-5's pipe, toward the cell's nearer side
    /// with x + 0xD / 4; to
    /// the 16 px grid at once while the push timer +0x70 runs, clearing it); the stop
    /// follows next frame (`wall_stop`).
    fn push_out(&mut self, mut fx: i32, side: i8, slopes: bool) -> i32 {
        let px = fx.div_euclid(SUB);
        let small = self.form == Form::Small;
        let (dir, edge) = if slopes {
            if px & 0xF < 8 { (-1, 0xD) } else { (1, 4) }
        } else {
            let edge = match (side > 0, small) {
                (true, false) => 0xE,
                (true, true) => 0xD,
                (false, false) => 2,
                (false, true) => 3,
            };
            (-side as i32, edge)
        };
        if (px + edge) & 0xF != 0 {
            fx += dir * SUB;
            if self.push_timer != 0 {
                self.push_timer = 0;
                fx = (fx & !0xFFF) + if dir > 0 { 0x1000 } else { 0 };
            }
            self.wall_push = dir as i8;
        }
        fx
    }

    /// The stop of 0x0809E664: pushed out of a wall and moving into it, the speed and the
    /// slide (+0x28) go to 0. The ROM's frame updates the speed, moves by the old one and
    /// then pushes; the port moves by the new speed, so a push found by this frame's move
    /// stops the next frame's speed, after its update and before its move, and is tested
    /// against that speed (checked in mGBA, 1-5: walking into the pipe at x 748 the speed
    /// holds 0 a frame after the push, then runs up again 0, -1, -2, -3 to the next push;
    /// the frog's 0, 0, -2, ...).
    fn wall_stop(&mut self, dir: i8) {
        self.stopped_from = 0;
        if dir != 0 && (dir < 0) == (self.vx >= 0) {
            self.stopped_from = if self.in_water { 0 } else { self.vx };
            self.vx = 0;
            self.slide = 0;
        }
    }

    /// The frame's x in 1/256 px (the ROM's +0).
    fn frame_x_sub(&self) -> i32 {
        self.x + (HITBOX_W / 2 - FRAME_W / 2) * SUB
    }

    /// 0x0809E898 (no slopes), the head against a solid tile on the way up: +0x72 set and
    /// the speed byte 1 (the negated speed of the crushing ceiling 0x03007848 + 0xBBA when
    /// it is negative, `ceiling_fall`: 0x080A2DB4), the position left where the move put it, inside the
    /// tile (checked in mGBA, World 2's 0x18E: small Mario rising at -4 px stops with the
    /// frame at y 0x11D under a block whose bottom is 0x130, speed 1, then 6, 11, ...).
    ///
    /// The ROM's collision comes after its speed update, so the port, whose speed update
    /// comes first, sets the 1 at the next one (`bump_speed`; mGBA, whole run of 0x18E:
    /// the move after the bump is 1/16 px, then the speed is 6).
    pub(crate) fn bump_head(&mut self) {
        self.bump_speed = true;
        self.head_bumped = true;
    }

    /// The ROM's collision on the way out's still last frame (no slopes): feet that the
    /// slide left inside a solid tile stand on it (mGBA, 0x18E: out of the transit pipe at
    /// frame y 0x70.80, on the block at 0x70 that frame).
    pub(crate) fn settle_on_floor(&mut self, map: &Level) {
        if map.has_slopes() {
            return;
        }
        let (px, py) = self.px();
        let h = self.height();
        let ty = map.row_at(py + h);
        let top = map.row_top(ty, py + h);
        let cols = tile_span(px + FEET_PROBES.0, FEET_PROBES.1 - FEET_PROBES.0 + 1);
        if self.y + h * SUB > top * SUB && cols.into_iter().any(|tx| map.at(tx, ty) == TileKind::Solid) {
            self.land(top);
        }
    }

    fn move_y(&mut self, map: &Level) -> Option<(i32, i32)> {
        let h = self.height();
        let old_bottom = self.y.div_euclid(SUB) + h;
        self.y += self.vy.min(MAX_FALL * UNIT);
        let py = self.px().1;
        let grounded = self.on_ground;
        self.grounded = grounded;
        self.on_ground = false;
        self.push = 0;
        self.ceiling_touch = false;
        self.head_bumped = false;
        self.moved = (self.x, self.y);
        self.moved_vy = self.vy;
        self.moved_now = true;
        if map.has_slopes() {
            return self.slope_pass(map, grounded);
        }
        self.side_walls(map);
        // 0x0809A190: the wall push-out (0x0809E664) comes before the head and feet probes
        // (0x0809E898 / 0x0809EA00), at frame x + 4 and + 0x0B (the box's x + 2 and + 9;
        // mGBA, whole run of 0x18E: small Mario walking right off a ledge falls with the
        // frame at x + 4 past it, and jumping into a wall does not bump the ceiling there).
        let px = self.px().0;
        let cols = tile_span(px + FEET_PROBES.0, FEET_PROBES.1 - FEET_PROBES.0 + 1);
        if self.vy >= 0 {
            let ty = map.row_at(py + h);
            let top = map.row_top(ty, py + h);
            // "Top" tiles only catch the player if they were above the tile last frame.
            let lands = cols.clone().any(|tx| match map.at(tx, ty) {
                TileKind::Solid => true,
                TileKind::Top => old_bottom <= top,
                TileKind::Empty => false,
            });
            if lands && py + h >= top {
                self.land(top + map.floor_drop(py + h));
            }
            None
        } else {
            let ty = map.row_at(py);
            // Hidden blocks (World 1-5's 0x46): passable tiles with a bump behaviour stop
            // the head-centre probe from below only (checked in mGBA: the head turns there
            // and the tile becomes 0x71).
            let centre_tx = (px + HITBOX_W / 2).div_euclid(TILE_PX);
            self.head_probe_y = py;
            if map.at(centre_tx, ty) == TileKind::Empty
                && map.metatile(centre_tx, ty).is_some_and(|m| {
                    m < 0x100 && map.rules.bump_behaviour[m as usize] != sma4_assets::BlockRules::NOT_BUMPABLE
                })
            {
                self.bump_head();
                return Some((centre_tx, ty));
            }
            if cols.clone().any(|tx| map.at(tx, ty) == TileKind::Solid) {
                // 0x0809D91C reads the collision's last probes: rising, the head's. On the
                // class's spikes they hurt and clear the speed (mGBA, 0x18F: small Mario
                // jumping into the spiked blocks' 0x7D stops with speed 0 and dies).
                if cols.clone().any(|tx| map.collision_id(tx, ty).is_some_and(|id| map.is_spike(id))) {
                    self.vy = 0;
                    self.head_spiked = true;
                    return None;
                }
                self.bump_head();
                // The ROM's head-centre probe (probe 1) decides which block was hit.
                return (map.at(centre_tx, ty) == TileKind::Solid).then_some((centre_tx, ty));
            }
            None
        }
    }

    /// The feet probe (probe 0, frame + (0x20, 8)) on a tile that reacts to being stood on
    /// (note blocks: `BlockRules::land_behaviour`), while on the ground.
    pub fn feet_block(&self, map: &Level) -> Option<(i32, i32)> {
        if !self.on_ground {
            return None;
        }
        let (px, py) = self.px();
        let (tx, ty) = ((px + HITBOX_W / 2).div_euclid(TILE_PX), map.row_at(py + self.height()));
        let m = map.metatile(tx, ty)?;
        (m < 0x100 && map.rules.land_behaviour[m as usize] != sma4_assets::BlockRules::NOT_BUMPABLE).then_some((tx, ty))
    }

    /// 0x0809E164 (plains tilesets): standing on a white block (ids 0x25-0x27) with Down
    /// held for 0xF0 frames drops the player 6 px through it, behind the scenery.
    fn white_block(&mut self, held: Buttons, map: &Level) {
        let (px, py) = self.px();
        let feet = (py + self.height()).div_euclid(TILE_PX);
        let on_white = self.on_ground
            && tile_span(px, HITBOX_W).any(|tx| map.collision_id(tx, feet).is_some_and(|id| WHITE_BLOCK.contains(&id)));
        if !on_white || !held.contains(Buttons::DOWN) {
            self.white_block = 0;
            return;
        }
        self.white_block = self.white_block.wrapping_add(1);
        if self.white_block == WHITE_BLOCK_TIME {
            self.white_block = 0;
            self.behind = WHITE_BLOCK_TIME;
            self.vy = 0;
            self.y += WHITE_BLOCK_DROP * SUB;
            self.on_ground = false;
        }
    }

    /// Sunk in quicksand: +0x57 and +0x58.
    fn sunk(&self) -> bool {
        self.sand != 0 && self.in_sand
    }

    /// In quicksand (+0x57 or +0x58): the draw 0x080A6E0C puts the player at OBJ priority
    /// 2, behind the level, as behind the scenery.
    pub fn in_quicksand(&self) -> bool {
        self.sand != 0 || self.in_sand
    }

    /// An object sets the speed y after the player's move (and the speed x to 0 when
    /// `stop_x`); the next move uses it as set.
    pub fn object_speed(&mut self, vy: i32, stop_x: bool) {
        self.vy = vy;
        self.object_speed = Some((stop_x, vy));
    }

    /// A whirlwind's wind this frame (0x08060870, after the player's move): caught, 2 px up
    /// and the speed y 0xE0; an updraft on the speed; held, the speeds for the next move; the
    /// push across for the next move.
    pub fn blow(&mut self, w: crate::enemies::Wind) {
        // Held (from the catch on) the port moves by the speeds the wind set, as the ROM
        // does, so its position no longer leads: the catch puts him back where the ROM has
        // him (`now`), 2 px up. Free, the updraft and the push go into the next move
        // (checked in mGBA, 0x59: a run past it, x and y to the subpixel).
        if w.caught {
            if let Some((x, y, _)) = self.now {
                (self.x, self.y) = (x, y);
            }
            self.y -= 2 * SUB;
            self.on_ground = false;
        }
        if let Some(vy) = w.vy {
            let vy = vy.wrapping_add(w.updraft);
            self.object_speed(vy as i32 * UNIT, w.hold);
        } else if w.updraft != 0 {
            self.vy = ((self.vy / UNIT) as i8).wrapping_add(w.updraft) as i32 * UNIT;
        }
        if w.hold {
            self.vx = 0;
            // Held, 0x03007820 + 9 = frame & 0x1F | 0x20; while it is set 0x0809869C turns
            // the player by the push (+0x41 bit 0x40) instead of the input.
            self.facing_left = w.push < 0;
        }
        self.wind_push = w.push;
    }


    /// 0x0809588C, after the crouch: the body probe (0x08099FB8 at the frame + (8, 0x14), or
    /// at (8, 0x0A) for a big player not crouching) in a solid id (at or above the quadrant's
    /// solid threshold 0x030037D6), at the position before the move, which in the port's step
    /// comes after the speed update:
    /// * On the ground (+0x35 clear), out of the water (+0x4C): speed across 0 (+0x1C), this
    ///   frame's presses dropped (0x03003AEC = 0), the frame 1 px right, then 0x0809D9D0: the
    ///   probe on the class's spikes hurts (`spiked`). (With +0x103 bit 3 and a second-plane
    ///   id 4-7 the push goes by +0x99's sign instead; not seen here.)
    /// * +0x104 |= 8 (`wedge`: no wall push-out this frame, 0x0809E664); a speed down below 1
    ///   (+0x1D) becomes 4.
    /// * Not on the floor (+0x8C bit 0): with the crushing ceiling running (+0xCC4 set each
    ///   frame by 0x08092030, `Level::shift`) 1 px down; otherwise (0x03007848 + 0xDF6 =
    ///   0xFF) down to the probe's next cell line, at most 5 px.
    ///
    /// The crushing ceiling's blocks coming down on Mario push him out sideways this way
    /// (checked in mGBA, World 2's 0x18F). True when wedged on the ground.
    fn wedge_push(&mut self, map: &Level) -> bool {
        let (fx, fy) = self.frame_at(self.x, self.y);
        let dy = if self.form != Form::Small && !self.crouch { 0x0A } else { 0x14 };
        let (tx, ty) = ((fx + 8).div_euclid(TILE_PX), map.row_at(fy + dy));
        self.wedge = map.at(tx, ty) == TileKind::Solid;
        if !self.wedge {
            return false;
        }
        self.wedged = self.on_ground && !self.in_water;
        if self.wedged {
            self.vx = 0;
            self.x += SUB;
            self.wedge_spiked = map.collision_id(tx, ty).is_some_and(|id| map.is_spike(id));
        }
        if self.vy < UNIT {
            self.vy = 4 * UNIT;
        }
        if !self.on_ground {
            let down = if map.shift.is_some() { 1 } else { (0x10 - ((fy + dy) & 0xF)).min(5) };
            self.y += down * SUB;
        }
        self.wedged
    }

    /// The frame where 0x0809B598's tile handlers probe: the position the ROM has just moved
    /// to (the port's position before its move).
    fn probe_frame(&self) -> (i32, i32) {
        let (x, y, _) = self.now.unwrap_or((self.x, self.y, self.on_ground));
        self.frame_at(x, y)
    }

    /// The four collision probes 0x0809B598's tile handlers read (0x03007820 + 0xE..0x11,
    /// frame + 0x08172E7B): feet (4, 0x20) and (0xB, 0x20), side (1, 0x1B) and (1, 0x0E big /
    /// 0x14 small). 0x08099FB8: a probe below the level's bottom (player +0xCA) reads the
    /// bottom row.
    fn tile_probes(&self, map: &Level) -> [Option<u8>; 4] {
        let (fx, fy) = self.probe_frame();
        let side = if self.form == Form::Small { 0x14 } else { 0x0E };
        let bottom = map.height as i32 * TILE_PX - 1;
        [(4, 0x20), (0xB, 0x20), (1, 0x1B), (1, side)].map(|(dx, dy)| {
            let row = map.row_at((fy + dy).min(bottom));
            map.collision_id((fx + dx).div_euclid(TILE_PX), row)
        })
    }

    /// The first two of 0x0809B598's tile handlers; true if one hurt the player (0x0804A5F4),
    /// which ends the chain (quicksand is not looked at).
    ///
    /// * 0x0809D91C, the feet on the class's spikes (`Level::is_spike`, 0x08172E1A[class]):
    ///   a foot on them hurts unless the other foot stands on something that is not spikes
    ///   (an id at or above the quadrant's top threshold, 0x030037D2).
    /// * 0x0809DA14: any of the four probes on the class's hurt tile (0x08172E36[class]) or
    ///   the muncher 0x66 hurts.
    ///
    /// (+0x4F, which skips both, probably the Goomba's shoe, is not in the port.)
    fn tile_hazards(&mut self, map: &Level) -> bool {
        let ids = self.tile_probes(map);
        let feet = [ids[0], ids[1]];
        let hurt = map.hurt_tile();
        let hurts = |id: u8| id == hurt || id == MUNCHER;
        // Rising, the collision's first two probes are the head's, (8, 0x10) small and (8, 6)
        // big, not the feet's: he can jump off spikes while they can't hurt him (mGBA, 0x18F,
        // after a shrink on the blocks). The spikes over his head are `head_spiked`'s.
        if self.vy < 0 {
            let (fx, fy) = self.probe_frame();
            let dy = if self.small_box() { 0x10 } else { 6 };
            let head = map.collision_id((fx + 8).div_euclid(TILE_PX), map.row_at(fy + dy));
            return [head, ids[2], ids[3]].into_iter().flatten().any(hurts);
        }
        (0..2).any(|i| {
            feet[i].is_some_and(|id| map.is_spike(id))
                && !feet[i ^ 1].is_some_and(|o| o >= map.solidity.top[(o >> 6) as usize] && !map.is_spike(o))
        }) || ids.into_iter().flatten().any(hurts)
    }

    /// Quicksand, 0x0809E230 (classes 2 and 13, 0x03003CF1; the last of 0x0809B598's tile
    /// handlers): the four collision probes (0x0809B8E4, frame + 0x08172E7B: feet (4, 0x20)
    /// and (0xB, 0x20), side (1, 0x1B) and (1, 0x0E big / 0x14 small)) at the position the
    /// ROM has just moved to (the port's position before its move), on ids 0x49 / 0x4A. Rising, that only sets
    /// +0x58. Otherwise: no slide or crouch, flight 0 (but the P-Wing's), +0x57 = the row the
    /// feet came in at (y & 0xF0); A pressed jumps out (sound 0x49) at speed 0xE0, or 0xD0
    /// within 3 px of that row, else +0x57 + 1 and the speed is 6 (sinking 6/16 px a frame);
    /// the speed across is halved toward 0 each frame (unless +0x8C bit 0, not seen here).
    /// No probe in it while falling: +0x57 = 0. Checked in mGBA (level 0x59).
    fn quicksand(&mut self, pressed: Buttons, map: &Level) {
        self.in_sand = false;
        if !matches!(map.class, 2 | 13) {
            return;
        }
        let (_, fy) = self.probe_frame();
        let sand = self.tile_probes(map).iter().any(|id| id.is_some_and(|id| matches!(id, 0x49 | 0x4A)));
        if self.vy < 0 {
            self.in_sand |= sand;
            return;
        }
        if !sand {
            self.sand = 0;
            return;
        }
        self.slide = 0;
        self.set_crouch(false);
        let y_lo = fy as u8;
        if self.sand == 0 {
            self.sand = y_lo;
        }
        self.sand &= 0xF0;
        self.in_sand = true;
        let depth = y_lo.wrapping_sub(self.sand);
        let vy = if pressed.contains(Buttons::A) {
            self.sounds.play(sound::JUMP);
            if depth < 3 { SAND_JUMP_SHALLOW } else { SAND_JUMP }
        } else {
            self.sand += 1;
            SAND_SINK
        };
        if self.flight != u16::MAX {
            self.flight = 0;
        }
        self.vy = vy * UNIT;
        self.vx = self.vx / UNIT / 2 * UNIT;
    }

    /// 0x0809588C: the behind-the-scenery timer runs down on odd frames; while the tile at
    /// (frame x + 8, frame y + 0x14 small / 0x0A big) is scenery (not sky 0x80 or 0x41) the
    /// player stays behind, and is out of the enemies' reach.
    fn behind_scenery(&mut self, map: &Level, frame: u32) {
        self.hidden = false;
        if self.behind == 0 {
            return;
        }
        if frame & 1 != 0 {
            self.behind -= 1;
        }
        let (fx, fy) = self.frame();
        let dy = if self.small_box() { 0x14 } else { 0x0A };
        let id = map.metatile((fx + 8).div_euclid(TILE_PX), (fy + dy).div_euclid(TILE_PX));
        let inside = id.is_some_and(|m| m != crate::level::SKY && m != 0x41);
        if inside {
            self.hidden = true;
            if self.behind == 0 {
                self.behind = 1;
            }
        }
    }

    /// Puts the feet on `floor` (px) and lands (0x080A3A5C).
    fn land(&mut self, floor: i32) {
        self.y = (floor - self.height()) * SUB;
        self.vy = 0;
        self.on_ground = true;
        self.flutter = 0;
        self.stomp_chain = 0;
    }

    /// The ROM's collision for tilesets with slopes, 0x0809A7E8, on the 16x32 frame (as
    /// 1/256 px from here on). Probes (0x08172DB7, (y, x) from the frame's top-left; x 3
    /// for the left side, 0xD the right, by the motion, by the frame counter when still):
    /// 0 feet (0x20, 8), 1 head (5, 8; small 0x12), 2 / 3 walls (0x18, side) and (0xC, side;
    /// small 0x17); a probe reads the cell's slope shape (0x080A3760) or, for the walls, its
    /// solidity.
    /// * Feet on the fill under a slope (shapes 4, 8): the frame goes up so the feet are on
    ///   the cell above's last line, probed again. On the ground with nothing under the feet
    ///   and the feet 10 or more into their cell: down so the feet are on the next cell's top
    ///   line, probed again (the player follows a slope down). Otherwise, with the head in
    ///   ground (shapes 4, 7): down to the next cell line under the head.
    /// * Walls: either wall probe solid pushes the frame 1 px a frame until the side probe
    ///   lines up with the cell edge (toward the left in the cell's left half), and moving
    ///   into the push stops the speed and any slide.
    /// * Floor (the feet's shape has one, 0x08172DE3): not while rising unless sliding; in
    ///   the air not rising faster than -0x1C and only once the feet reach the height map's
    ///   floor; then the feet's line in the cell becomes the floor and the player lands
    ///   (0x080A3A5C, which drops the fraction). The push of the shape is kept (`slide`, `move_x`).
    /// * No floor: with the head on a shape (a ceiling slope, 5 / 6 / 0x13 / 0x14, or
    ///   solid), the head is pushed down to the ceiling line of the height map (high nibble)
    ///   when it is above it, stopping a rise (sound 0x60). With nothing at the head, on the
    ///   ground: a last probe at (0x20, 0xB) in the cell's left half, (0x20, 4) in its right,
    ///   keeps the player standing if it is solid ground (shape 3); otherwise he falls.
    fn slope_pass(&mut self, map: &Level, grounded: bool) -> Option<(i32, i32)> {
        let h = self.height();
        let small = self.small_box();
        self.floor_snap = 0;
        self.late_landing = None;
        let mut fx = self.x + (HITBOX_W / 2 - FRAME_W / 2) * SUB;
        let mut fy = self.y + (h - FRAME_H) * SUB;
        let px = |v: i32| v.div_euclid(SUB);
        let cell = |x: i32, y: i32| (x.div_euclid(TILE_PX), y.div_euclid(TILE_PX));
        let shape_at = |fx: i32, fy: i32, dy: i32, dx: i32| {
            let (tx, ty) = cell(px(fx) + dx, px(fy) + dy);
            map.slope(tx, ty)
        };
        let head_dy = if small { 0x12 } else { 5 };
        // All four probes come first; the wall test reads them later.
        let walls = self.wall_probe(map, fx, fy);
        let mut feet = shape_at(fx, fy, 0x20, 8);
        let mut head = shape_at(fx, fy, head_dy, 8);
        // Hidden blocks (World 1-5's 0x46): passable tiles with a bump behaviour stop the
        // head-centre probe from below (checked in mGBA: the head turns there and the tile
        // becomes 0x71).
        if self.vy < 0 {
            let (hx, hy) = self.px();
            let (tx, ty) = ((hx + HITBOX_W / 2).div_euclid(TILE_PX), map.row_at(hy));
            if map.at(tx, ty) == TileKind::Empty
                && map.metatile(tx, ty).is_some_and(|m| {
                    m < 0x100 && map.rules.bump_behaviour[m as usize] != sma4_assets::BlockRules::NOT_BUMPABLE
                })
            {
                self.y = map.row_top(ty + 1, hy) * SUB;
                self.vy = 0;
                return Some((tx, ty));
            }
        }
        let line = |fy: i32, to: i32| (fy & !(0xF * SUB)) + to * SUB;
        // Where a rising player would be left (see `floor_snap`): the ROM moved by the
        // last frame's speed, 0 on the ground, not by this update's gravity (mGBA, World
        // 2-2: a jump from an uphill slope at 0x6FC30 leaves from y 0x14B00).
        let mut air_y = if grounded { self.y - self.vy.min(MAX_FALL * UNIT) } else { self.y };
        if SLOPE_FILL.contains(&feet) {
            fy = line(fy, -1);
            feet = shape_at(fx, fy, 0x20, 8);
            air_y = fy - (h - FRAME_H) * SUB;
        } else if grounded && feet == 0 && px(fy) & 0xF >= SLOPE_FOLLOW_DOWN {
            fy = line(fy, TILE_PX);
            feet = shape_at(fx, fy, 0x20, 8);
        } else if head == 4 || head == 7 {
            fy += ((-(head_dy + px(fy))) & 0xF) * SUB;
            // 0x0809B508 with 0x08172E02: a small player's feet, a big one's head at 0x12.
            if small {
                feet = shape_at(fx, fy, 0x20, 8);
            } else {
                head = shape_at(fx, fy, 0x12, 8);
            }
        }
        self.enters_side_pipe(fx);
        if let Some(side) = walls.filter(|_| !self.wedge) {
            fx = self.push_out(fx, side, true);
        }
        self.x = fx - (HITBOX_W / 2 - FRAME_W / 2) * SUB;
        self.y = fy - (h - FRAME_H) * SUB;
        let col = px(fx) + 8;
        let Some(floor) = map.slope_floor(feet, col) else {
            if head != 0 {
                return self.ceiling(map, head, head_dy, col, fy);
            }
            if grounded {
                let dx = if px(fx) & 0xF < 8 { 0xB } else { 4 };
                if shape_at(fx, fy, 0x20, dx) == 3 {
                    self.on_ground = true;
                }
            }
            return None;
        };
        // 0x080A3A5C drops the fraction.
        let floor_y = (line(fy, floor) & !(SUB - 1)) - (h - FRAME_H) * SUB;
        if !grounded && px(fy) & 0xF < floor {
            return None;
        }
        // The ROM's collision runs after the next speed update. A rise at -5 or slower ends
        // there whatever the input (gravity 5 from `HOLD_ABOVE` up), so it lands now, as
        // the ROM does then (mGBA, World 2-2: up a hill at vy -5, y 0x13F00 a frame before
        // the late landing put it there); raccoon flight can still lift again.
        let vy = self.vy / UNIT;
        let rise_ends = vy >= HOLD_ABOVE
            && vy + GRAVITY >= 0
            && !self.in_water
            && self.form != Form::Frog
            && (!self.is_raccoon() || self.flight == 0);
        if (self.slide == 0 && self.vy < 0 && !rise_ends) || (!grounded && self.vy < -0x1C * UNIT) {
            if !grounded {
                self.late_landing = Some((floor_y, map.slope_push(feet)));
            }
            return None;
        }
        self.y = floor_y;
        self.vy = 0;
        self.on_ground = true;
        self.flutter = 0;
        self.stomp_chain = 0;
        self.push = map.slope_push(feet);
        if grounded {
            self.floor_snap = self.y - air_y;
        }
        None
    }

    /// The landing `slope_pass` held back, once this step's update has stopped the rise
    /// (in the ROM, the collision after that update lands).
    fn land_late(&mut self) {
        let Some((y, push)) = self.late_landing.take() else { return };
        if self.vy < 0 && self.slide == 0 {
            return;
        }
        self.y = y;
        self.vy = 0;
        self.on_ground = true;
        self.flutter = 0;
        self.stomp_chain = 0;
        self.push = push;
        // The ROM was standing there already at the end of the last step.
        if let Some(now) = &mut self.now {
            (now.1, now.2) = (y, true);
        }
    }

    /// The ceiling part of 0x0809A7E8: the head's line in its cell against the height
    /// map's ceiling.
    fn ceiling(&mut self, map: &Level, head: u8, head_dy: i32, col: i32, fy: i32) -> Option<(i32, i32)> {
        let at = (fy.div_euclid(SUB) + head_dy) & 0xF;
        self.head_probe_y = fy.div_euclid(SUB) + head_dy;
        let ceiling = map.slope_ceiling(head, col);
        if ceiling < at {
            return None;
        }
        self.ceiling_touch = true;
        let rising = self.vy < 0;
        if rising {
            // In the water too the stop comes after the next update (mGBA, World 2-2: the
            // speed byte reads -29 on the push-out frame, 0 the next).
            self.bonk = true;
        }
        self.y += (ceiling - at) * SUB;
        // The block under the head-centre probe takes the bump.
        let (tx, ty) = (col.div_euclid(TILE_PX), (fy.div_euclid(SUB) + head_dy).div_euclid(TILE_PX));
        (rising && map.at(tx, ty) == TileKind::Solid).then_some((tx, ty))
    }
}

/// Tile indices covered by `[start, start + len)` pixels.
fn tile_span(start: i32, len: i32) -> std::ops::RangeInclusive<i32> {
    start.div_euclid(TILE_PX)..=(start + len - 1).div_euclid(TILE_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 40x6 map with a solid floor on the last row.
    fn floor() -> Level {
        let (w, h) = (40, 6);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        Level::from_kinds(w, h, &kinds)
    }

    struct Sim {
        p: Player,
        map: Level,
        frame: u32,
        held: Buttons,
    }

    impl Sim {
        fn new(map: Level, x: i32) -> Self {
            let mut s = Self { p: Player::spawn(x, 0), map, frame: 0, held: Buttons::empty() };
            s.run(Buttons::empty(), 120);
            s
        }

        fn run(&mut self, held: Buttons, frames: u32) -> Option<(i32, i32)> {
            let mut hit = None;
            for _ in 0..frames {
                let pressed = held & !self.held;
                self.held = held;
                self.frame += 1;
                hit = hit.or(self.p.step(held, pressed, &self.map, self.frame));
            }
            hit
        }
    }

    /// Drops a player into `test_pool` at column `col` and lets it settle on the floor of
    /// the water.
    fn in_pool(col: i32, form: Form) -> Sim {
        let mut s = Sim { p: Player::spawn(col * TILE_PX, 0), map: crate::level::test_pool(), frame: 0, held: Buttons::empty() };
        s.p.set_form(form);
        s.run(Buttons::empty(), 300);
        s
    }

    /// Wading (0x08096884): on the ground the top speed is 0x08172C88[0] << 1 = 0x10, but the
    /// frog's are his own walk / run / P-speed tops 0x08172C82 / 84 / 86 (0x18, 0x28, 0x38),
    /// so a frog hopping out of a pool up a slope speeds on past 0x10 (mGBA, World 1-5's
    /// V-shaped pool: identical speeds and positions).
    #[test]
    fn wading_tops_out_at_0x10_but_the_frog_at_his_own_tops() {
        let top = |form: Form, held: Buttons, meter: u8| {
            let mut s = Sim { p: Player::spawn(2 * TILE_PX, 0), map: crate::level::test_shallows(), frame: 0, held: Buttons::empty() };
            s.p.set_form(form);
            s.run(Buttons::empty(), 120);
            assert!(s.p.on_ground && !s.p.in_water && s.p.wading(&s.map));
            let mut top = 0;
            // A hop starts from 0 and lasts 0x1F frames: keep it going to see the top.
            for _ in 0..80 {
                s.p.p_meter = meter;
                if form == Form::Frog {
                    s.p.throw = FROG_HOP;
                }
                s.run(held, 1);
                top = top.max(s.p.vx / UNIT);
            }
            assert!(s.p.wading(&s.map));
            top
        };
        let run = Buttons::RIGHT | Buttons::B;
        assert_eq!(top(Form::Big, Buttons::RIGHT, 0), WADE_MAX);
        assert_eq!(top(Form::Big, run, P_FULL), WADE_MAX);
        assert_eq!(top(Form::Frog, Buttons::RIGHT, 0), 0x18);
        assert_eq!(top(Form::Frog, run, 0), 0x28);
        assert_eq!(top(Form::Frog, run, P_FULL), 0x38);
    }

    /// 0x08096588 sets only the speed byte: a frog swimming Down along the floor stays on
    /// the ground, so the next water check (0x0809588C) still sees him standing and takes
    /// him out of the water once a slope lifts his head out (mGBA, World 1-5's pools: the
    /// port used to clear the ground flag and step him on up the slope a frame longer).
    /// Swimming up does leave the floor.
    #[test]
    fn a_frog_swimming_down_along_the_floor_stays_on_the_ground() {
        // An idle frog does not sink: swim down to the floor first.
        let mut s = in_pool(3, Form::Frog);
        s.run(Buttons::DOWN, 60);
        assert!(s.p.in_water && s.p.on_ground);
        for _ in 0..8 {
            s.run(Buttons::DOWN | Buttons::RIGHT, 1);
            assert!(s.p.on_ground && !s.p.took_off);
        }
        s.run(Buttons::UP, 1);
        assert!(!s.p.on_ground && s.p.took_off);
    }

    #[test]
    fn falling_in_stops_the_fall_and_sinks_slowly_to_the_floor() {
        let mut s = Sim { p: Player::spawn(3 * TILE_PX, 0), map: crate::level::test_pool(), frame: 0, held: Buttons::empty() };
        let mut entered = None;
        for _ in 0..200 {
            s.run(Buttons::empty(), 1);
            if s.p.splash == Some(WaterChange::In) {
                entered = Some(s.p.vy);
            }
            if s.p.in_water {
                assert!(s.p.vy <= SWIM_LIMIT * UNIT, "sinks at most 0x20");
            }
        }
        assert_eq!(entered, Some(0), "0x0809F4C8 stops the fall on the way in");
        assert!(s.p.in_water && s.p.on_ground);
        assert_eq!(s.p.px().1 + s.p.height(), 7 * TILE_PX);
    }

    #[test]
    fn a_stroke_from_the_floor_sets_minus_0x20_and_a_second_adds_to_it_within_the_limit() {
        let mut s = in_pool(3, Form::Big);
        s.run(Buttons::A, 1);
        // -0x20, then +1 in the same frame (rising).
        assert_eq!(s.p.vy, (STROKE + 1) * UNIT);
        assert_eq!(s.p.pose(), Pose::Swim(0));
        s.run(Buttons::empty(), 1);
        s.run(Buttons::A, 1);
        // -0x1E - 0x20 + 1, held at -0x20.
        assert_eq!(s.p.vy, -SWIM_LIMIT * UNIT);
    }

    #[test]
    fn swimming_speed_tops_out_at_0x18_and_8_on_the_floor() {
        let mut s = in_pool(2, Form::Big);
        s.run(Buttons::RIGHT, 40);
        assert_eq!(s.p.vx, SWIM_FLOOR_MAX * UNIT);
        // 0x30 / 256 a frame from 8 to 0x18, stroking now and then to stay off the floor.
        for _ in 0..6 {
            s.run(Buttons::RIGHT | Buttons::A, 1);
            s.run(Buttons::RIGHT, 15);
        }
        assert!(!s.p.on_ground);
        assert_eq!(s.p.vx, SWIM_MAX * UNIT);
    }

    #[test]
    fn at_the_surface_a_does_nothing_and_up_a_jumps_out() {
        for (form, leap) in [(Form::Big, LEAP), (Form::Small, LEAP_SMALL)] {
            let mut s = in_pool(3, form);
            // Stroke up to the surface and stay there.
            for _ in 0..12 {
                s.run(Buttons::A, 1);
                s.run(Buttons::empty(), 7);
            }
            assert!(s.p.in_water, "{form:?}: A alone never leaves the water");
            assert!(s.p.px().1 + s.p.height() > 4 * TILE_PX, "{form:?}: held at the surface");
            let mut left = None;
            for _ in 0..40 {
                s.run(Buttons::UP | Buttons::A, 1);
                if s.p.splash == Some(WaterChange::Out) {
                    left = Some(s.p.vy);
                    break;
                }
                s.run(Buttons::empty(), 1);
            }
            // Out of the water the land gravity runs the same frame: +1 with A held.
            assert_eq!(left, Some((leap + GRAVITY_HOLD) * UNIT), "{form:?}");
            assert!(!s.p.in_water);
        }
    }

    #[test]
    fn walking_out_onto_the_ledge_leaves_the_water() {
        let mut s = in_pool(9, Form::Big);
        // The ledge is 3 tiles up: swim up and over it.
        let mut out = false;
        for _ in 0..30 {
            s.run(Buttons::RIGHT | Buttons::A | Buttons::UP, 1);
            s.run(Buttons::RIGHT, 3);
            out |= !s.p.in_water;
        }
        assert!(out);
    }

    #[test]
    fn falls_and_lands_on_floor() {
        let s = Sim::new(floor(), 32);
        assert!(s.p.on_ground);
        assert_eq!(s.p.px().1, 5 * TILE_PX - 16);
    }

    #[test]
    fn walks_and_runs_at_the_rom_speeds() {
        let mut s = Sim::new(floor(), 32);
        s.run(Buttons::RIGHT, 40);
        assert_eq!(s.p.vx, WALK_MAX * UNIT);
        s.run(Buttons::RIGHT | Buttons::B, 30);
        assert_eq!(s.p.vx, RUN_MAX * UNIT);
    }

    #[test]
    fn running_fills_the_p_meter_and_unlocks_p_speed() {
        let mut s = Sim::new(floor(), 16);
        s.run(Buttons::RIGHT | Buttons::B, 120);
        assert_eq!(s.p.p_meter, P_FULL);
        s.run(Buttons::RIGHT | Buttons::B, 30);
        assert_eq!(s.p.vx, P_MAX * UNIT);
        // Letting go drains it again.
        s.run(Buttons::empty(), 7 * P_DRAIN_FRAMES as u32 + 2);
        assert_eq!(s.p.p_meter, 0);
    }

    #[test]
    fn walk_cycle_speeds_up_and_stops_on_the_standing_step() {
        let mut s = Sim::new(floor(), 32);
        assert_eq!(s.p.walk_step, STAND_STEP);
        s.run(Buttons::RIGHT, 60);
        // Walk speed 0x18: a new step every 0x0813DD54[3] = 4 frames.
        let s0 = s.p.walk_step;
        s.run(Buttons::RIGHT, 4);
        assert_eq!(s.p.walk_step, (s0 + 1) & 3);
        s.run(Buttons::empty(), 60);
        assert_eq!(s.p.walk_step, STAND_STEP);
    }

    #[test]
    fn jump_height_depends_on_holding_a() {
        let mut s = Sim::new(floor(), 32);
        let ground = s.p.px().1;
        let peak = |s: &mut Sim, held: Buttons| {
            let mut top = ground;
            s.run(Buttons::empty(), 2);
            s.run(Buttons::A, 1);
            for _ in 0..80 {
                s.run(held, 1);
                top = top.min(s.p.px().1);
            }
            ground - top
        };
        let tap = peak(&mut s, Buttons::empty());
        let hold = peak(&mut s, Buttons::A);
        assert!(hold > tap * 2, "hold {hold} tap {tap}");
        assert!((60..=72).contains(&hold), "standing jump with A held: {hold} px");
    }

    #[test]
    fn wall_stops_player() {
        let (w, h) = (40, 6);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        for y in 0..h {
            kinds[y * w + 4] = TileKind::Solid;
        }
        let mut s = Sim::new(Level::from_kinds(w, h, &kinds), 8 * TILE_PX);
        s.run(Buttons::LEFT, 200);
        // 0x0809E664 (checked in mGBA, World 1-1): held into the wall, the player runs up
        // from 0 again, overlaps it by the probe's 2 px and is pushed back 1 px a frame
        // to frame x 0x4D (x + 3 on the 16 px grid); he never gets through.
        let mut xs = Vec::new();
        for _ in 0..100 {
            s.run(Buttons::LEFT, 1);
            xs.push(s.p.frame().0);
        }
        assert_eq!(xs.iter().max(), Some(&(5 * TILE_PX - 3)), "{xs:?}");
        assert!(*xs.iter().min().unwrap() >= 5 * TILE_PX - 6, "{xs:?}");
    }

    #[test]
    fn pushed_into_a_wall_the_frame_snaps_to_the_16_px_grid() {
        let (w, h) = (40, 6);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        for y in 0..h {
            kinds[y * w + 4] = TileKind::Solid;
        }
        let mut s = Sim::new(Level::from_kinds(w, h, &kinds), 6 * TILE_PX);
        s.run(Buttons::empty(), 10);
        // Larry's shell push: speed 0x30 left (3 px a frame), +0x70 = 8.
        s.p.vx = -0x30 * UNIT;
        s.p.push_timer = 8;
        let mut snapped = false;
        for _ in 0..40 {
            s.run(Buttons::empty(), 1);
            if s.p.vx == 0 && s.p.frame().0 < 5 * TILE_PX + 8 {
                snapped = true;
                break;
            }
        }
        assert!(snapped);
        // 0x0809E664: x & ~0xFFF + 0x1000 (pushed right), not the wall's edge (frame x 0x4E).
        assert_eq!(s.p.frame().0, 5 * TILE_PX);
        assert_eq!(s.p.push_timer, 0, "used up");
        // Without the timer: 1 px a frame, to frame x 0x4D (small: x + 3 on the grid).
        let mut s = Sim::new(Level::from_kinds(w, h, &kinds), 6 * TILE_PX);
        s.run(Buttons::empty(), 10);
        s.p.vx = -0x30 * UNIT;
        s.run(Buttons::empty(), 10);
        assert_eq!(s.p.frame().0, 5 * TILE_PX - 3);
    }

    /// 10x6 map: a solid floor on row 5 and a row of white blocks (id 0x25) on row 3.
    fn white_blocks() -> Level {
        let (w, h) = (10, 6);
        let mut m = vec![crate::level::SKY; w * h];
        for x in 0..w {
            m[3 * w + x] = WHITE_BLOCK[0] as u16;
            m[5 * w + x] = 0x53;
        }
        Level::new(w, h, m, crate::level::TEST_SOLIDITY, sma4_assets::BlockRules::default())
    }

    #[test]
    fn holding_down_on_a_white_block_drops_behind_the_scenery() {
        let mut s = Sim::new(white_blocks(), 32);
        let top = 3 * TILE_PX - s.p.height();
        assert_eq!(s.p.px().1, top);
        // Letting go of Down starts the count again.
        s.run(Buttons::DOWN, WHITE_BLOCK_TIME as u32 - 1);
        s.run(Buttons::empty(), 1);
        s.run(Buttons::DOWN, WHITE_BLOCK_TIME as u32 - 1);
        assert_eq!((s.p.px().1, s.p.behind), (top, 0));
        s.run(Buttons::DOWN, 1);
        assert_eq!(s.p.behind, WHITE_BLOCK_TIME);
        assert!(!s.p.on_ground);
        // Through the block (inside it: out of the enemies' reach) and down to the floor.
        let mut hidden = 0;
        for _ in 0..62 {
            s.run(Buttons::empty(), 1);
            hidden += s.p.hidden as u32;
        }
        assert!(hidden > 0);
        assert_eq!(s.p.px().1, 5 * TILE_PX - s.p.height());
        assert!(!s.p.hidden);
        // The timer runs down on odd frames only.
        assert_eq!(s.p.behind, WHITE_BLOCK_TIME - 31);
    }

    #[test]
    fn top_tile_is_passable_from_below() {
        let (w, h) = (10, 6);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
            kinds[3 * w + x] = TileKind::Top;
        }
        let mut s = Sim::new(Level::from_kinds(w, h, &kinds), 32);
        s.p.y = (4 * TILE_PX - 16) * SUB;
        s.run(Buttons::empty(), 60);
        s.run(Buttons::A, 30);
        s.run(Buttons::empty(), 60);
        assert_eq!(s.p.px().1, 3 * TILE_PX - 16);
    }

    #[test]
    fn head_hit_reports_centre_tile() {
        let block = (2, 2);
        let mut s = Sim::new(floor(), block.0 * TILE_PX + 2);
        s.map.set(block.0, block.1, 0x53);
        let hit = s.run(Buttons::A, 40);
        assert_eq!(hit, Some(block));
    }

    #[test]
    fn hits_step_down_through_the_forms() {
        let mut s = Sim::new(floor(), 32);
        let feet = s.p.px().1 + s.p.height();
        s.p.leaf();
        assert_eq!((s.p.form, s.p.form.hit_points()), (Form::Raccoon, 3));
        assert_eq!(s.p.px().1 + s.p.height(), feet);
        assert!(s.p.hurt());
        assert_eq!(s.p.form, Form::Big);
        assert!(s.p.hurt());
        assert_eq!(s.p.form, Form::Small);
        assert_eq!(s.p.px().1 + s.p.height(), feet);
        assert!(!s.p.hurt());
    }

    #[test]
    fn raccoon_glides_when_tapping_a() {
        // Tall empty map: fall for a while.
        let (w, h) = (10, 60);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        let mut s = Sim::new(Level::from_kinds(w, h, &kinds), 32);
        s.p.leaf();
        s.p.y = 0;
        s.p.on_ground = false;
        s.run(Buttons::empty(), 20);
        // The byte reads 0x40 + gravity at full fall; the move goes 0x40.
        assert_eq!(s.p.vy, (MAX_FALL + GRAVITY) * UNIT, "plain fall");
        s.p.y = 0;
        for _ in 0..4 {
            s.run(Buttons::A, 1);
            s.run(Buttons::empty(), 7);
        }
        assert_eq!(s.p.vy, GLIDE_FALL * UNIT, "tapping A slows the fall");
        assert!(matches!(s.p.pose(), Pose::Glide(_)));
    }

    #[test]
    fn raccoon_flies_after_a_running_start() {
        let mut s = Sim::new(floor(), 16);
        s.p.leaf();
        s.run(Buttons::RIGHT | Buttons::B, 140);
        assert_eq!(s.p.p_meter, P_FULL);
        let ground = s.p.px().1;
        s.run(Buttons::RIGHT | Buttons::B | Buttons::A, 1);
        // Counted down on odd frames, possibly already on the take-off frame.
        assert!(s.p.flight >= FLIGHT_TIME - 1);
        // Keep tapping A: the raccoon climbs.
        for _ in 0..20 {
            s.run(Buttons::RIGHT | Buttons::B, 3);
            s.run(Buttons::RIGHT | Buttons::B | Buttons::A, 3);
        }
        assert!(ground - s.p.px().1 > 80, "climbed {} px", ground - s.p.px().1);
        assert!(matches!(s.p.pose(), Pose::FlyUp(_) | Pose::FlyDown(_)));
        // Down on the ground the timer ends once the landing's hold (+0x6C, 0x18 frames)
        // is over, and the meter drains from there.
        s.run(Buttons::empty(), 2 * FLIGHT_TIME as u32);
        assert_eq!(s.p.flight, 0);
        assert!(s.p.p_meter < P_FULL);
    }

    #[test]
    fn small_player_cannot_fly() {
        let mut s = Sim::new(floor(), 16);
        s.run(Buttons::RIGHT | Buttons::B, 140);
        s.run(Buttons::RIGHT | Buttons::B | Buttons::A, 1);
        assert!(s.p.flight >= FLIGHT_TIME - 1, "the timer starts for any form...");
        s.run(Buttons::RIGHT | Buttons::B, 1);
        s.run(Buttons::empty(), 90);
        assert!(s.p.on_ground, "...but only the raccoon uses it");
    }

    #[test]
    fn mushroom_grows_in_12_steps_and_leaf_puffs_into_a_raccoon() {
        let mut s = Sim::new(floor(), 64);
        s.p.grow();
        assert_eq!(s.p.form, Form::Big);
        let (x, y) = (s.p.x, s.p.y);
        let mut steps = Vec::new();
        while s.p.transforming() {
            if let Pose::Morph(i) = s.p.pose() {
                if steps.last() != Some(&i) {
                    steps.push(i);
                }
            }
            assert_eq!((s.p.x, s.p.y), (x, y), "frozen meanwhile");
            s.run(Buttons::RIGHT | Buttons::A, 1);
        }
        assert_eq!(steps, (0..12).rev().collect::<Vec<u8>>(), "growing plays 0x0813DE2F backwards");
        // The update of the frame he grew on still counts, its move when he is through.
        assert_eq!((s.p.x - x, s.p.vx, s.p.vy < 0), (UNIT, UNIT, true));
        s.run(Buttons::empty(), 120);
        // A hit plays it forwards while small.
        assert!(s.p.hurt());
        assert_eq!((s.p.form, s.p.pose()), (Form::Small, Pose::Morph(0)));
        s.run(Buttons::empty(), MORPH_FRAMES as u32);
        assert!(!s.p.transforming());
        s.p.leaf();
        assert_eq!((s.p.form, s.p.pose()), (Form::Raccoon, Pose::Puff(1)));
        let mut frames = 0;
        while s.p.transforming() {
            s.run(Buttons::empty(), 1);
            frames += 1;
        }
        assert_eq!(frames, PUFF_FRAMES as u32);
    }

    #[test]
    fn tail_whip_hits_on_four_frames_and_turns_around() {
        let mut s = Sim::new(floor(), 64);
        s.p.leaf();
        // The puff, then the move put off from its first frame.
        s.run(Buttons::empty(), PUFF_FRAMES as u32 + 1);
        s.p.facing_left = false;
        let mut boxes = 0;
        let mut blocks = 0;
        s.run(Buttons::B, 1);
        for _ in 0..WHIP_FRAMES {
            boxes += s.p.tail_box().is_some() as u32;
            blocks += s.p.tail_block().is_some() as u32;
            s.run(Buttons::B, 1);
        }
        assert_eq!((boxes, blocks), (4, 1));
        assert!(!s.p.facing_left, "turned twice, facing the same way again");
    }

    fn hill() -> Level {
        crate::level::test_hill()
    }

    #[test]
    fn walks_over_a_hill_without_jumping() {
        let mut s = Sim::new(hill(), 8);
        assert!(s.p.on_ground);
        let mut last_up = 0;
        for _ in 0..240 {
            s.run(Buttons::RIGHT, 1);
            assert!(s.p.on_ground, "left the ground at x {}", s.p.px().0);
            let cx = s.p.px().0 + HITBOX_W / 2;
            let (tx, bottom) = (cx / TILE_PX, s.p.px().1 + s.p.height());
            // The feet stay on the heightmap: 45 degrees up, flat on top, 45 degrees down.
            let floor = match tx {
                6..=8 => (13 - tx) * TILE_PX - 1 - cx % TILE_PX,
                9..=12 => 4 * TILE_PX,
                13..=15 => (tx - 9) * TILE_PX + cx % TILE_PX,
                _ => 7 * TILE_PX,
            };
            assert_eq!(bottom, floor, "feet off the slope at x {cx}");
            if (6..=8).contains(&tx) {
                last_up = s.p.vx / UNIT;
            }
        }
        assert!(s.p.px().0 > 17 * TILE_PX, "got over the hill");
        assert!(last_up < WALK_MAX, "slowed down uphill: {last_up:#x}");
    }

    #[test]
    fn walking_uphill_is_slower() {
        let mut s = Sim::new(hill(), 6 * TILE_PX + 4);
        let mut max = 0;
        for _ in 0..20 {
            s.run(Buttons::RIGHT, 1);
            max = max.max(s.p.vx / UNIT);
        }
        assert_eq!(max, UPHILL_WALK_MAX);
        // Downhill (left) the walk speed is the usual one.
        s.run(Buttons::LEFT, 40);
        assert_eq!(s.p.vx / UNIT, -WALK_MAX);
    }

    #[test]
    fn lands_on_a_slope_from_a_jump() {
        let mut s = Sim::new(hill(), 7 * TILE_PX);
        assert!(s.p.on_ground);
        let cx = s.p.px().0 + HITBOX_W / 2;
        assert_eq!(s.p.px().1 + s.p.height(), 5 * TILE_PX + 15 - cx % TILE_PX);
        s.run(Buttons::A, 1);
        assert!(!s.p.on_ground);
        s.run(Buttons::empty(), 80);
        assert!(s.p.on_ground);
        assert_eq!(s.p.px().1 + s.p.height(), 5 * TILE_PX + 15 - cx % TILE_PX, "back on the slope");
    }

    #[test]
    fn down_on_a_slope_slides_and_gathers_speed_down_it() {
        // The hill's right side goes down to the right (push 3).
        let mut s = Sim::new(hill(), 13 * TILE_PX + 4);
        assert!(s.p.on_ground && s.p.slide == 0);
        s.run(Buttons::DOWN, 1);
        assert_eq!(s.p.slide, 2, "the push less 1");
        assert_eq!(s.p.pose(), Pose::Slide);
        s.run(Buttons::DOWN, 4);
        assert_eq!((s.p.slide, s.p.vx / UNIT), (10, 10));
        // On the flat it runs down by 1 a frame, Down or not, and stops.
        s.run(Buttons::empty(), 120);
        assert!(s.p.px().0 > 16 * TILE_PX, "slid off the slope");
        assert_eq!((s.p.slide, s.p.vx), (0, 0));
        assert_ne!(s.p.pose(), Pose::Slide);
    }

    #[test]
    fn down_on_flat_ground_does_not_slide_and_left_right_or_up_end_a_slide() {
        let mut s = Sim::new(hill(), 2 * TILE_PX);
        s.run(Buttons::DOWN, 10);
        assert_eq!(s.p.slide, 0);
        for end in [Buttons::LEFT, Buttons::RIGHT, Buttons::UP] {
            let mut s = Sim::new(hill(), 13 * TILE_PX + 4);
            s.run(Buttons::DOWN, 4);
            assert!(s.p.slide > 0);
            s.run(end, 1);
            assert_eq!(s.p.slide, 0, "{end:?}");
        }
    }

    #[test]
    fn big_forms_crouch_with_down_alone_and_keep_it_through_a_jump() {
        let mut s = Sim::new(floor(), 64);
        s.p.set_form(Form::Big);
        s.run(Buttons::empty(), 4);
        let feet = s.p.px().1 + s.p.height();
        s.run(Buttons::DOWN, 2);
        assert!(s.p.crouch);
        assert_eq!((s.p.height(), s.p.px().1 + s.p.height()), (16, feet), "small box, feet kept");
        assert_eq!(s.p.pose(), Pose::Crouch);
        s.run(Buttons::DOWN | Buttons::A, 1);
        s.run(Buttons::empty(), 10);
        assert!(!s.p.on_ground && s.p.crouch, "crouched through the jump");
        s.run(Buttons::empty(), 60);
        assert!(s.p.on_ground && !s.p.crouch, "stands on landing without Down");
        s.run(Buttons::DOWN | Buttons::RIGHT, 4);
        assert!(!s.p.crouch, "not with Left or Right");
        let mut small = Sim::new(floor(), 64);
        small.run(Buttons::DOWN, 4);
        assert!(!small.p.crouch);
    }

    #[test]
    fn crouched_on_a_lift_under_a_low_ceiling_the_player_stays_down() {
        let (w, h) = (40, 6);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        // Ground over the crouching head: frame (8, 0x0A) is in row 3 at column 4.
        kinds[3 * w + 4] = TileKind::Solid;
        let map = Level::from_kinds(w, h, &kinds);
        for riding in [Some(0), None] {
            let p = Player::spawn(4 * TILE_PX + 2, 5 * TILE_PX - Form::Small.height());
            let mut s = Sim { p, map: map.clone(), frame: 0, held: Buttons::empty() };
            s.p.set_form(Form::Big);
            s.run(Buttons::empty(), 4);
            assert!(s.p.on_ground);
            s.run(Buttons::DOWN, 4);
            assert!(s.p.crouch);
            s.p.riding = riding;
            s.run(Buttons::empty(), 4);
            assert_eq!(s.p.crouch, riding.is_some(), "riding {riding:?}");
        }
    }

    #[test]
    fn the_level_left_end_stops_the_frame_at_x_4() {
        // As in mGBA (1-1 / 1-2): the frame stops at x 4 (fraction kept) and Left no longer
        // moves him; Right does.
        let mut s = Sim::new(floor(), 40);
        s.run(Buttons::LEFT | Buttons::B, 60);
        let fx = s.p.frame().0;
        assert_eq!((fx, s.p.vx), (LEFT_END, 0));
        let x = s.p.x;
        s.run(Buttons::LEFT, 30);
        assert_eq!(s.p.x, x, "held at the end");
        s.run(Buttons::RIGHT, 10);
        assert!(s.p.x > x);
    }

    #[test]
    fn a_jump_from_a_slope_leaves_from_where_the_move_put_the_player() {
        // Walking down the hill, the collision follows the slope down; the ROM jumps before
        // that collision (checked in mGBA, World 1-5), so the jump starts from the higher y.
        let mut s = Sim::new(hill(), 14 * TILE_PX);
        s.run(Buttons::RIGHT, 6);
        let y = s.p.y - s.p.floor_snap;
        s.run(Buttons::RIGHT | Buttons::A, 1);
        assert_eq!(s.p.y, y + s.p.vy);
    }

    #[test]
    fn turning_around_at_speed_skids_until_the_motion_reverses() {
        let mut s = Sim::new(floor(), 16);
        s.run(Buttons::RIGHT | Buttons::B, 40);
        assert!(!s.p.skidding);
        let v0 = s.p.vx / UNIT;
        let mut skid = 0;
        for _ in 0..40 {
            s.run(Buttons::LEFT, 1);
            if s.p.skidding {
                skid += 1;
                assert_eq!(s.p.pose(), Pose::Skid);
                assert!(s.p.vx > 0 && s.p.facing_left, "slides on, facing the new way");
            }
        }
        // Down to 1 at the skid deceleration (0x200 / 256 = 2 per frame).
        assert_eq!(skid, (v0 - 2) / 2, "skid frames from speed {v0:#x}");
        assert!(!s.p.skidding && s.p.vx < 0);
        // Letting go is no skid, nor is a jump.
        s.run(Buttons::empty(), 1);
        assert!(!s.p.skidding);
    }

    #[test]
    fn the_fire_flower_flashes_into_fire_mario_and_a_hit_leaves_him_big() {
        let mut s = Sim::new(floor(), 40);
        s.p.fire_flower();
        assert_eq!((s.p.form, s.p.flash), (Form::Fire, FIRE_FLASH));
        let x = s.p.x;
        s.run(Buttons::RIGHT, FIRE_FLASH as u32);
        assert_eq!(s.p.x, x, "frozen during the flash");
        assert!(!s.p.transforming());
        s.p.fire_flower();
        assert_eq!(s.p.flash, 0, "already fire: no flash");
        assert!(s.p.hurt());
        assert_eq!(s.p.form, Form::Big);
    }

    #[test]
    fn the_star_lasts_0xe0_odd_frames_and_its_palette_steps_slower_at_the_end() {
        let mut s = Sim::new(floor(), 40);
        s.p.starman();
        let mut frames = 0;
        let mut steps = Vec::new();
        let mut last = s.p.star_palette;
        while s.p.star != 0 {
            s.run(Buttons::empty(), 1);
            frames += 1;
            if s.p.star_palette != last {
                steps.push((s.p.star, frames));
                last = s.p.star_palette;
            }
        }
        assert!((2 * STAR_TIME as u32 - 1..=2 * STAR_TIME as u32 + 1).contains(&frames), "{frames}");
        // Every 4 frames early on, every 7 near the end.
        let gap = |w: &[(u8, u32)]| w[1].1 - w[0].1;
        assert_eq!(gap(&steps[1..3]), 4);
        let late: Vec<_> = steps.iter().filter(|s| (6..0x1E).contains(&s.0)).collect();
        assert!(late.windows(2).all(|w| w[1].1 - w[0].1 == 7), "{late:?}");
        assert_eq!(s.p.star_palette, 0);
    }

    #[test]
    fn fire_mario_wants_a_fireball_on_a_new_b_press_only() {
        let mut p = Player::spawn(0, 0);
        assert!(!p.wants_fireball(Buttons::B));
        p.set_form(Form::Fire);
        assert!(p.wants_fireball(Buttons::B));
        assert!(!p.wants_fireball(Buttons::A));
        p.throw = THROW_TIME;
        assert_eq!(p.pose(), Pose::ThrowAir(2));
    }
    /// Quicksand (ids 0x49) from column 4 on, rows 4-7, in a class-2 level.
    fn quicksand_pit() -> Level {
        let (w, h) = (10, 8);
        let mut m = vec![crate::level::SKY; w * h];
        for y in 4..h {
            for x in 0..w {
                m[y * w + x] = if x < 4 { 0x53 } else { 0x49 };
            }
        }
        Level::new(w, h, m, crate::level::TEST_SOLIDITY, sma4_assets::BlockRules::default()).with_class(2)
    }

    #[test]
    fn quicksand_sinks_the_player_6_a_frame_and_a_jumps_out() {
        let map = quicksand_pit();
        let mut s = Sim { p: Player::spawn(6 * TILE_PX, 0), map, frame: 0, held: Buttons::empty() };
        // Falls in, then sinks by speed 6 (0x60 / 256 px a frame), Right does not move him.
        let mut first = None;
        for f in 0..120 {
            s.run(Buttons::empty(), 1);
            if s.p.in_quicksand() && first.is_none() {
                first = Some(f);
                // The first frame in it, within 3 px of where he came in: a higher jump.
                let mut j = Sim { p: s.p, map: quicksand_pit(), frame: s.frame, held: Buttons::empty() };
                j.run(Buttons::A, 1);
                assert_eq!(j.p.vy, SAND_JUMP_SHALLOW * UNIT);
            }
        }
        assert!(first.is_some());
        let y = s.p.y;
        s.run(Buttons::RIGHT, 10);
        assert_eq!((s.p.y - y, s.p.vx, s.p.vy, s.p.on_ground), (10 * SAND_SINK * UNIT, 0, SAND_SINK * UNIT, false));
        // Deeper in, A jumps out at 0xE0; rising, gravity as usual, then sinking again.
        s.run(Buttons::A, 1);
        assert_eq!(s.p.vy, SAND_JUMP * UNIT);
        assert_eq!(s.p.pose(), Pose::Walk(STAND_STEP));
        let mut speeds = vec![];
        for _ in 0..8 {
            s.run(Buttons::empty(), 1);
            speeds.push(s.p.vy / UNIT);
        }
        assert_eq!(speeds, [-27, -22, -17, -12, -7, -2, 6, 6], "mGBA, level 0x59");
        // Sunk, the ground pose stays, standing, through the hop (mGBA: 0x3E, small).
        assert_eq!(s.p.pose(), Pose::Walk(STAND_STEP));
        assert!(s.p.in_quicksand());
        // Not in a class-2 or class-13 level: just open space.
        let plain = quicksand_pit().with_class(0);
        let mut q = Sim { p: Player::spawn(6 * TILE_PX, 0), map: plain, frame: 0, held: Buttons::empty() };
        q.run(Buttons::empty(), 60);
        assert!(!q.p.in_quicksand() && q.p.vy > SAND_SINK * UNIT);
    }

    /// A floor row 5 of `left` up to column 4, then `right`, in a level of `class`.
    fn split_floor(left: u16, right: u16, class: u8) -> Level {
        let (w, h) = (10, 6);
        let mut m = vec![crate::level::SKY; w * h];
        for x in 0..w {
            m[5 * w + x] = if x < 4 { left } else { right };
        }
        Level::new(w, h, m, crate::level::TEST_SOLIDITY, sma4_assets::BlockRules::default()).with_class(class)
    }

    /// The player's frame standing on row 5 at frame x `fx`, moving at `vy`.
    fn standing(fx: i32, vy: i32) -> Player {
        let mut p = Player::spawn(0, 0);
        p.set_frame_sub(fx * SUB, (5 * TILE_PX - 0x20) * SUB);
        p.vy = vy;
        p
    }

    #[test]
    fn the_desert_fortress_spikes_hurt_the_feet_unless_the_other_foot_is_safe() {
        // Class 8's spikes are 0x7E and 0x7D (0x08172E1A[8]).
        let map = split_floor(0x7D, 0x7E, 8);
        assert!(standing(0x60, 0).tile_hazards(&map), "both feet on spikes");
        let map = split_floor(0x53, 0x7E, 8);
        // Feet at fx + 4 (column 3, ground) and fx + 0xB (column 4, spikes).
        assert!(!standing(0x38, 0).tile_hazards(&map), "one foot on the ground, not rising");
        let mut p = standing(0x38, -0x20);
        assert!(!p.tile_hazards(&map), "rising, the first two probes are the head's");
        assert_eq!(p.vy, -0x20, "so he can jump off them");
        // World 1's fortress spikes (class 1, 0xE3) are just ground here; class 0 has none.
        assert!(!standing(0x60, 0).tile_hazards(&split_floor(0x53, 0x7E, 1)));
        assert!(!standing(0x60, 0).tile_hazards(&split_floor(0x53, 0x7E, 0)));
    }

    #[test]
    fn munchers_hurt_in_every_class_and_a_landing_reports_the_hit() {
        assert!(standing(0x60, 0).tile_hazards(&split_floor(0x53, MUNCHER as u16, 0)));
        // 0x0809DA14 needs no second foot: one probe on it is enough.
        assert!(standing(0x38, 0).tile_hazards(&split_floor(0x53, MUNCHER as u16, 3)));
        // Falling onto the desert's spikes flags the hit for `Game`.
        let mut s = Sim { p: Player::spawn(6 * TILE_PX, 0), map: split_floor(0x7E, 0x7E, 8), frame: 0, held: Buttons::empty() };
        let mut spiked = false;
        for _ in 0..60 {
            s.run(Buttons::empty(), 1);
            spiked |= s.p.spiked;
        }
        assert!(spiked);
    }

    #[test]
    fn wedged_on_the_ground_the_player_is_pushed_right_a_pixel_a_frame() {
        // A solid cell (column 6, row 4) where a small player's body probe (frame + (8, 0x14))
        // is, the floor on row 5.
        let mut map = split_floor(0x53, 0x53, 0);
        map.set(6, 4, 0x53);
        let mut s = Sim { p: standing(0x60, 0), map, frame: 0, held: Buttons::empty() };
        s.p.on_ground = true;
        s.run(Buttons::empty(), 1);
        let mut xs = vec![s.p.frame().0];
        for _ in 0..7 {
            s.run(Buttons::A, 1);
            xs.push(s.p.frame().0);
            assert!(s.p.on_ground, "presses are dropped: no jump");
        }
        // 1 px a frame (no wall push-out on top, +0x104 bit 3) until the probe is out.
        assert_eq!(xs, (0x61..=0x68).collect::<Vec<_>>());
        // Then the left side probe (frame + 3) pushes out to the cell edge, as in mGBA at
        // 0x18F (stopping at 0x7D there).
        s.run(Buttons::empty(), 20);
        assert_eq!(s.p.frame().0, 0x6D);
    }

    /// 0x0809E40C: rising, the first two probes are the head's.
    #[test]
    fn a_player_who_cannot_be_hurt_jumps_off_spikes() {
        let mut s = Sim { p: standing(0x60, 0), map: split_floor(0x7E, 0x7E, 8), frame: 0, held: Buttons::empty() };
        s.run(Buttons::empty(), 5);
        assert!(s.p.on_ground && s.p.spiked);
        s.run(Buttons::A, 2);
        assert!(!s.p.on_ground && s.p.vy < 0);
    }

    /// 0x080A2DB4: a head bump sets speed 1, or the crushing ceiling's own speed down.
    #[test]
    fn a_head_bump_takes_the_speed_of_the_ceiling_coming_down() {
        for (fall, speed) in [(0, 1), (3, 3)] {
            let mut p = standing(0x60, -0x20 * UNIT);
            p.on_ground = false;
            p.ceiling_fall = fall;
            p.bump_head();
            p.vertical(Buttons::empty(), Buttons::empty());
            assert_eq!(p.vy, speed * UNIT);
        }
    }

    /// 0x080981C4: +0x39, set by the jump's own press, bleeds off speed from 0x18 up.
    #[test]
    fn a_raccoon_jump_holds_walking_speed_at_0x17() {
        let mut s = Sim::new(floor(), 16);
        s.p.set_form(Form::Raccoon);
        s.run(Buttons::empty(), 60);
        s.run(Buttons::RIGHT, 40);
        s.run(Buttons::RIGHT | Buttons::A, 6);
        assert_eq!(s.p.vx, 0x17 * UNIT);
    }
}
