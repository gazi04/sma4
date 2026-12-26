//! Pipes into another area of the level (World 1-1's coin room): the entry checks, the
//! slow slide in and out, and where the player comes out.
//!
//! * Entry 0x0809B598: down held while standing on, or up held while bumping into, the
//!   end of a pipe (metatile 0xAD / 0xAE; 0xAF / 0xB0 lead elsewhere) close enough to its
//!   middle. 0x0809BCB8 starts the move: +0x4A = direction | kind << 2, timer +0x64 = 0x3C.
//! * Move 0x080A8000 -> 0x080A9064: y speed 0x0817388A[dir & 1] = +8 / -8 (half a pixel a
//!   frame), drawn behind the pipe (0x0809BA58). When the timer runs out, kind 1 switches
//!   the area (0x03003AE7 + 1 -> 0x08005690).
//! * Area switch 0x0800515C / 0x08005290: the header's alternate level; the player's
//!   position from the old area's pointer for the page the pipe was entered on.
//! * End pipes (kind 4): where the tileset's class has pipe flag bit 7 (0x08172E44), the
//!   ends 0xBD / 0xBE lead to the world's end room (transition 4, 0x080056A0: level
//!   0x08131EDA[world], list 0x08131EEA, tileset 0x08131EFA; frame (0x28, 0x180), up out
//!   of a pipe, camera y 0xF0). Seen in mGBA on World 1-5's last pipe: +0x4A = 0x13.
//! * Sideways pipes (end 0xB5, World 2-2's last pipe): walking into one on the ground
//!   (`Player::enters_side_pipe`); 0x0809BCB8 clears the frame x's fraction and rounds y to
//!   the cell. While the timer is 0x10 or more 0x080A8FEC walks the player in at +8 / -8
//!   (0x08173888[dir & 1]) with the walk cycle by 0x03003AE8 (0x080A85CC); from timer 0x23
//!   down it hides him (0x0804B040 with 0x08131860: OBJ y 0xA0). Checked in mGBA, 2-2: 44
//!   frames of 1/2 px from x 0x7C3 to 0x7D9, then still until the switch.
//! * Exit 0x0809F2B8 -> 0x080A866C: up (0x080A86F4: 0x3F frames at -8) or down (0x080A8764:
//!   3.5 px a frame for 8 frames, then falling at 0x38).
//! * Transit pipes within the area (ends 0xB3 / 0xB4 where the class has no end pipes,
//!   kind 5: World 2's fortress 0x18E): after the way in, 0x03003BF1 = 5 and 0x080A87FC
//!   carries the player through the pipe to its other end (`transit`), then the way out.

use sma4_assets::{EndRoom, PipeExit};

use crate::Buttons;
use crate::level::{Level, TILE_PX};
use crate::player::{Form, Player, SUB};

/// Pipe-end metatiles that lead to the other area (0x0809B598: 0xB0 - id >> 1 == 1).
const PIPE_LEFT: u8 = 0xAD;
const PIPE_RIGHT: u8 = 0xAE;
/// Transit pipe ends (0x0809B598: 0xB4 - id < 2, kind 2 -> +0x4A kind 5), checked after
/// the end pipes.
const TRANSIT_LEFT: u8 = 0xB3;
const TRANSIT_RIGHT: u8 = 0xB4;
/// 0x080A87FC: the camera's step a frame (0x03003876 = -2 / 2), the player's 16 px.
const TRANSIT_CAMERA_STEP: i32 = 2;
/// Up, the way through ends with the player at least 0x50 px down the screen and the
/// camera at 0x1F or above; down, with the camera at 0xF0 or below (0x110 at most).
const TRANSIT_UP_SCREEN_Y: i32 = 0x50;
const TRANSIT_UP_CAMERA: i32 = 0x1F;
const TRANSIT_DOWN_CAMERA: i32 = 0xF0;
const TRANSIT_DOWN_MAX: i32 = 0x110;
/// The probe (0x081737F0[dir], x + 8): the head going up, the feet (+0x1F) going down.
const TRANSIT_PROBE: [i32; 2] = [0, 0x1F];

/// What a pipe end leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeKind {
    /// The level's other area (junction).
    Area,
    /// The world's end room.
    End,
    /// Its other end in this area.
    Transit,
}

/// End-of-level pipe ends, and the class flag that enables them.
const END_LEFT: u8 = 0xBD;
const END_RIGHT: u8 = 0xBE;
pub const END_PIPES: u8 = 0x80;
/// The fade out before the area switch (0x0800373C, mode 0x1D: 8 steps, one every other
/// frame). Checked in mGBA, World 2-2's end pipe: 16 frames of mode 0x1D, 0x03003AE8 running.
pub const SWITCH_FADE_FRAMES: u8 = 0x10;
/// Entry timer (0x0809BCB8: +0x64 = 0x3C).
pub const ENTER_FRAMES: u8 = 0x3C;
/// Exit timers 0x08173018[dir]: up 0x3F, down 7. The way out up moves 0x40 times by -0x80:
/// once on the arrival frame (`arrive`), then 0x3F frames with the speed byte at -8, then
/// one frame still before the input counts (checked in mGBA, World 2-2's goal room: y
/// 0x18000 to 0x16000, +0x1D 0 on arrival, -8 for 0x3F frames, then 0).
const EXIT_UP_FRAMES: u8 = 0x40;
/// The way out down makes 8 moves of 3.5 px (one on the arrival frame), then one at the drop
/// speed, before the player's own update (mGBA, World 1-1's bonus room).
const EXIT_DOWN_FRAMES: u8 = 8;
/// Half a pixel a frame (speed byte 8, in 1/16 px), in 1/256 px.
const SLIDE: i32 = 8 * 16;
/// The way out down: 0x080A8764 moves him by 0x30 and 0x080A9064 by 8 more, with no
/// collision; the speed byte is left at 8.
const EXIT_DOWN_STEP: i32 = (0x30 + 8) * 16;
/// Fall speed after coming down out of a pipe (0x080A8764: +0x1D = 0x38).
const DROP_SPEED: i32 = 0x38 * 16;
/// How far into the pipe the frame's left edge may be (0x0809B598's alignment test with
/// 0x08172E52[i] = 4 on the ground, 8 in the air): px from the pipe's left edge.
const DOWN_WINDOW: std::ops::RangeInclusive<i32> = 3..=11;
const UP_WINDOW: std::ops::RangeInclusive<i32> = 3..=12;

/// Direction byte +0x4A / 0x03003BF1: 1 up, 2 down.
pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
/// Ways into a sideways pipe (0x03003BF1's 3 right, 4 left).
pub const RIGHT: u8 = 3;
pub const LEFT: u8 = 4;
/// The sideways pipe end (0x0809B598: probe +0x10 = 0xB5).
pub const SIDE_PIPE: u8 = 0xB5;
/// 0x080A8000: the sideways walk in stops below this timer, and the player is hidden from
/// 0x23 down.
const SIDE_WALK_END: u8 = 0x10;
const SIDE_HIDDEN: u8 = 0x23;

/// Arriving from below by the sky flight (World 1-5's pointer to its coin heaven): no exit
/// animation (0x08173018[7] = 0).
pub const SKY_EXIT: u8 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pipe {
    /// Sliding into the pipe.
    Enter { dir: u8, timer: u8 },
    /// In the pipe while the host loads the other area.
    Switching,
    /// Coming out in the new area.
    Exit { dir: u8, timer: u8 },
    /// Carried through a transit pipe in the same area (0x080A87FC).
    Transit { dir: u8 },
}

/// Where the area switch goes: the other area, and the player's frame and camera there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaRequest {
    pub level: u16,
    pub enemies: u16,
    pub tileset: u8,
    pub exit: PipeExit,
}

/// The pipe end at `(tx, ty)` (its left column) and where it leads.
fn pipe_end(level: &Level, tx: i32, ty: i32) -> Option<PipeKind> {
    match (level.collision_id(tx, ty)?, level.collision_id(tx + 1, ty)?) {
        (PIPE_LEFT, PIPE_RIGHT) if level.junction.is_some() => Some(PipeKind::Area),
        (END_LEFT, END_RIGHT) if level.pipe_flags & END_PIPES != 0 => Some(PipeKind::End),
        (TRANSIT_LEFT, TRANSIT_RIGHT) => Some(PipeKind::Transit),
        _ => None,
    }
}

/// A transit pipe's end (0x080A87FC: 0xB3 - id < 2).
fn transit_end(id: Option<u8>) -> bool {
    matches!(id, Some(TRANSIT_LEFT | TRANSIT_RIGHT))
}

/// One frame of the way through a transit pipe (0x080A87FC without 0x03003CB3, 0x03003A2F
/// clear): the camera y (0x03003754) moves 2 px toward the way; while the probe isn't on
/// a pipe end the player moves 16 px (the frame y rounded down to its cell); at the end,
/// once the camera is far enough, the way out starts (0x03003BF1 = 1 up / 2 down,
/// 0x0809F2B8). Checked in mGBA, 0x18E's pipe at columns 78-79: y 0x10F, then 0xF0 to 0x90
/// in 7 frames while the camera goes 0x110 -> 0x1E by 2 a frame, then out up from 0x90.
pub fn transit(level: &Level, p: &mut Player, dir: u8, camera_y: &mut i32) -> Option<Pipe> {
    p.vx = 0;
    p.vy = 0;
    p.on_ground = false;
    let up = dir == UP;
    let mut cam = *camera_y + if up { -TRANSIT_CAMERA_STEP } else { TRANSIT_CAMERA_STEP };
    let done = if up && cam < 0 {
        cam = 0;
        true
    } else if !up && cam >= TRANSIT_DOWN_MAX {
        cam = TRANSIT_DOWN_MAX;
        true
    } else {
        let (fx, fy) = p.frame();
        let probe = level.collision_id((fx + 8).div_euclid(TILE_PX), (fy + TRANSIT_PROBE[!up as usize]).div_euclid(TILE_PX));
        if !transit_end(probe) {
            let fy = fy + if up { -TILE_PX } else { TILE_PX };
            p.y += (fy & !0xF) * SUB - p.frame().1 * SUB;
            false
        } else if up {
            fy - cam >= TRANSIT_UP_SCREEN_Y && cam <= TRANSIT_UP_CAMERA
        } else {
            cam >= TRANSIT_DOWN_CAMERA
        }
    };
    *camera_y = cam;
    // 0x0809F2B8 on the last frame: the way out's first move (as on an arrival).
    Some(if done { Pipe::arrive(p, dir) } else { Pipe::Transit { dir } })
}

/// Left edge of the player's 16 px frame (`Player::frame`, the ROM's x).
fn frame_x(p: &Player) -> i32 {
    p.frame().0
}

/// The pipe the player is lined up with: its left column, if the frame's left edge is
/// within `window` px of the pipe's left edge.
fn lined_up(level: &Level, p: &Player, ty: i32, window: std::ops::RangeInclusive<i32>) -> Option<PipeKind> {
    let x = frame_x(p);
    let tx = (x - window.start()).div_euclid(TILE_PX);
    if window.contains(&(x - tx * TILE_PX)) { pipe_end(level, tx, ty) } else { None }
}

/// 0x0809B598: down held standing on a pipe end, or up held with the head against one:
/// the direction, and whether it is an end-of-level pipe. Only areas with somewhere to go
/// have working junction pipes.
pub fn entry(level: &Level, p: &Player, held: Buttons) -> Option<(u8, PipeKind)> {
    let (_, py) = p.px();
    if p.on_ground && held.contains(Buttons::DOWN) {
        let feet = (py + p.height()).div_euclid(TILE_PX);
        return lined_up(level, p, feet, DOWN_WINDOW).map(|kind| (DOWN, kind));
    }
    // With slopes, the head-centre probe against a ceiling (+0x72, 0x0809A7E8), in the tile
    // it read (+0x0F). It still touches on the first frames of the fall, so up may come a
    // little after the jump (mGBA, 0x040's ceiling pipe: in on the bump frame, the head 3 px
    // inside the pipe's tile).
    // Without slopes the ROM's collision leaves the head inside the tile it hit and sets
    // +0x72 on that frame only (0x0809E898; checked in mGBA, 0x18E's transit pipe: in on
    // the bump frame, y 0x12D).
    if !p.on_ground && held.contains(Buttons::UP) {
        let head = if level.has_slopes() {
            p.ceiling_probe()?.div_euclid(TILE_PX)
        } else if p.head_bumped {
            py.div_euclid(TILE_PX)
        } else {
            return None;
        };
        return lined_up(level, p, head, UP_WINDOW).map(|kind| (UP, kind));
    }
    None
}

/// Where an end-of-level pipe leads: the world's end room (0x080056A0).
pub fn end_room(room: &EndRoom) -> AreaRequest {
    let (x, y) = sma4_assets::END_ROOM_ARRIVAL;
    let exit = PipeExit { page: 0, x, y, dir: UP, camera_y: sma4_assets::END_ROOM_CAMERA_Y };
    AreaRequest { level: room.level, enemies: room.enemies, tileset: room.tileset, exit }
}

/// Where the pipe the player is in leads: the pointer of the page it was entered on.
pub fn destination(level: &Level, p: &Player) -> Option<AreaRequest> {
    let j = level.junction.as_ref()?;
    let page = frame_x(p).div_euclid(256);
    let exit = *j.exits.iter().find(|e| e.page as i32 == page)?;
    Some(AreaRequest { level: j.level, enemies: j.enemies, tileset: j.tileset, exit })
}

/// 0x08005290 places the player 0x10 px below the pointer in this one area (level id 399,
/// World 2's crushing-ceiling room 0x18F, whose door pointer says 0x170: checked in mGBA,
/// small and big arrive with the frame at y 0x180).
const LOWER_ARRIVAL_LEVEL: u16 = 0x18F;
const LOWER_ARRIVAL: i32 = 0x10;

/// The player placed in the pipe it comes out of in `level`: the pointer gives the 16x32
/// frame's top-left.
pub fn place(p: &mut Player, exit: &PipeExit, level: u16) {
    let form = p.form;
    let facing_left = p.facing_left;
    let dither = p.dither;
    // 0x08005290 writes the pixel bytes only: the x fraction carries over (mGBA, 0x18E's
    // door at col 141: x 0x8D0C0 in, 0x20C0 out; the pipes' ways in clear it).
    let fraction = p.x & (SUB - 1);
    // The P-meter (0x03003C9F), its timer (+0x69) and the take-off permission (+0x1F)
    // carry over too (mGBA, 0x18E's door: 0x7F in and out, the timer held through the
    // switch, and a jump in 0x18F takes off: +0x20 = 0x7F).
    let (p_meter, p_timer, fly_ready) = (p.p_meter, p.p_timer, p.fly_ready);
    let lower = if level == LOWER_ARRIVAL_LEVEL { LOWER_ARRIVAL } else { 0 };
    *p = Player::spawn(exit.x as i32 + 2, exit.y as i32 + lower + 32 - Form::Small.height());
    p.set_form(form);
    p.x += fraction;
    (p.p_meter, p.p_timer, p.fly_ready) = (p_meter, p_timer, fly_ready);
    p.facing_left = facing_left;
    // The speed dither carries over, stepped by the switch's first frame, where the
    // player's main still runs (checked in mGBA, World 2-2's goal room: 0x03003CED 0xB0
    // held through the switch, so the run out of the pipe speeds up 1, 2, 2, 3).
    p.dither = dither;
    p.step_dither();
}

impl Pipe {
    pub fn enter(dir: u8) -> Self {
        Pipe::Enter { dir, timer: ENTER_FRAMES }
    }

    /// The way in up or down (0x0809BCB8): the frame's x and y fractions cleared.
    pub fn enter_vertical(p: &mut Player, dir: u8) -> Self {
        let (fx, fy) = p.frame();
        p.set_frame_sub(fx * SUB, fy * SUB);
        p.bump_speed = false;
        Pipe::enter(dir)
    }

    /// The arrival frame of a way out: the first move is already made.
    pub fn arrive(p: &mut Player, dir: u8) -> Self {
        p.y += match dir {
            UP => -SLIDE,
            DOWN => EXIT_DOWN_STEP,
            _ => 0,
        };
        Pipe::exit(dir)
    }

    pub fn exit(dir: u8) -> Self {
        let timer = if dir == DOWN { EXIT_DOWN_FRAMES } else { EXIT_UP_FRAMES };
        Pipe::Exit { dir, timer }
    }

    /// Starts a sideways entry (0x0809BCB8 with direction 0 / 1): the frame x's fraction
    /// cleared, the frame y rounded to the nearest cell, no speed.
    pub fn enter_sideways(p: &mut Player, dir: u8) -> Self {
        let drop = (p.height() - crate::player::FRAME_H) * SUB;
        let fy = p.y + drop;
        p.y = ((fy + 0x800) & !0xFFF) - drop;
        p.x &= !(SUB - 1);
        p.vx = 0;
        p.vy = 0;
        p.facing_left = dir == LEFT;
        Pipe::enter(dir)
    }

    /// The player is hidden (0x080A8000: the sideways way in from timer 0x23).
    pub fn hides_player(self) -> bool {
        matches!(self, Pipe::Enter { dir: RIGHT | LEFT, timer } if timer <= SIDE_HIDDEN)
    }

    /// One frame. Returns the pipe's next state (None once the player is out).
    pub fn step(self, p: &mut Player, frame: u32) -> Option<Self> {
        if let Pipe::Enter { dir: dir @ (RIGHT | LEFT), timer } = self {
            p.vy = 0;
            // The speed byte holds the walk's +8 / -8 from the second frame to the switch,
            // still or not (mGBA, World 2-2: +0x1C reads 0 on the first frame, then 8); the
            // walk itself moves x here.
            let walk = if dir == RIGHT { SLIDE } else { -SLIDE };
            p.vx = if timer == ENTER_FRAMES { 0 } else { walk };
            if timer > SIDE_WALK_END {
                p.x += walk;
                p.set_walk_step(((frame & 0xC) >> 2) as u8);
            }
            let timer = timer - 1;
            return Some(if timer == 0 { Pipe::Switching } else { Pipe::Enter { dir, timer } });
        }
        match self {
            Pipe::Enter { dir, timer } | Pipe::Exit { dir, timer } => {
                p.vx = 0;
                p.vy = 0;
                p.on_ground = false;
                let exit = matches!(self, Pipe::Exit { .. });
                if exit && dir == UP {
                    if timer > 1 {
                        p.y -= SLIDE;
                        p.vy = -SLIDE;
                    }
                } else if exit {
                    // The last frame falls at the drop speed, the ROM's first own update.
                    let last = timer == 1;
                    p.y += if last { DROP_SPEED } else { EXIT_DOWN_STEP };
                    p.vy = if last { DROP_SPEED } else { SLIDE };
                } else if timer > 1 {
                    // The way in: 0x0809BCB8's frame already counts the timer down, so it
                    // moves 0x3B times; the frame the timer runs out holds (mGBA, 0x18E's
                    // transit pipe: y 0x12D00 to 0x10F80, then still for a frame).
                    p.y += if dir == UP { -SLIDE } else { SLIDE };
                }
                // The way in: the speed byte reads the slide's 8 / -8 to the switch (mGBA).
                if !exit {
                    p.vy = if dir == UP { -SLIDE } else { SLIDE };
                }
                let timer = timer - 1;
                if timer != 0 {
                    return Some(match self {
                        Pipe::Enter { .. } => Pipe::Enter { dir, timer },
                        _ => Pipe::Exit { dir, timer },
                    });
                }
                match self {
                    Pipe::Enter { .. } => Some(Pipe::Switching),
                    _ => None,
                }
            }
            Pipe::Switching => Some(Pipe::Switching),
            // Stepped by the game (`transit`), which has the level and the camera.
            Pipe::Transit { .. } => Some(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Game;
    use crate::level::{SKY, TEST_SOLIDITY};
    use sma4_assets::{BlockRules, Junction};

    const W: usize = 20;
    const H: usize = 14;

    /// Floor on the last row; a pipe end (0xAD, 0xAE) at columns 4-5 of `row`.
    fn area(id: u16, row: usize, to: u16, exit: PipeExit) -> Level {
        let mut m = vec![SKY; W * H];
        for x in 0..W {
            m[(H - 1) * W + x] = 0x53;
        }
        m[row * W + 4] = PIPE_LEFT as u16;
        m[row * W + 5] = PIPE_RIGHT as u16;
        let junction = Junction { level: to, enemies: 0, tileset: 1, exits: vec![exit] };
        Level::new(W, H, m, TEST_SOLIDITY, BlockRules::default()).with_area(id, Some(junction), None)
    }

    fn run(g: &mut Game, held: Buttons, frames: u32) {
        for _ in 0..frames {
            g.step(held);
        }
    }

    /// 1-1 -> coin room -> 1-1: down into a pipe, out of the room's ceiling pipe, up into
    /// the room's other pipe from below, out on top of a pipe back in the level.
    #[test]
    fn a_pipe_leads_to_the_other_area_and_back() {
        // The level: a pipe standing on the floor, top at row 11 (y 176).
        let into_room = PipeExit { page: 0, x: 0xC8, y: 0x10, dir: DOWN, camera_y: 0 };
        let level = area(0x22, 11, 0x23, into_room);
        let mut g = Game::new();
        // Frame left edge 7 px into the pipe (x 64 + 7): hitbox at +2.
        g.enter_level(level, (4 * 16 + 7 + 2, 176 - 16), &[]);
        run(&mut g, Buttons::empty(), 2);
        assert!(g.player.on_ground);
        let y0 = g.player.y;

        g.step(Buttons::DOWN);
        assert_eq!(g.pipe, Some(Pipe::enter(DOWN)));
        run(&mut g, Buttons::DOWN, ENTER_FRAMES as u32);
        assert_eq!(g.pipe, Some(Pipe::Switching));
        assert_eq!(g.player.y - y0, (ENTER_FRAMES as i32 - 1) * SLIDE, "half a pixel a frame, 0x3B times");
        // The fade out comes first; nothing moves meanwhile.
        assert!(g.pending_area.is_none());
        let y = g.player.y;
        run(&mut g, Buttons::DOWN, SWITCH_FADE_FRAMES as u32 - 1);
        assert!(g.pending_area.is_none());
        run(&mut g, Buttons::DOWN, 1);
        assert_eq!(g.player.y, y);
        let to = g.pending_area.expect("the pipe leads somewhere");
        assert_eq!((to.level, to.exit), (0x23, into_room));
        // Nothing moves while the host loads the room.
        run(&mut g, Buttons::empty(), 3);
        assert_eq!(g.pipe, Some(Pipe::Switching));

        // The room: its exit pipe hangs from the ceiling, end at row 8, leading back on
        // page 0.
        let back = PipeExit { page: 0, x: 0x108, y: 0xA0, dir: UP, camera_y: 0 };
        let room = area(0x23, 8, 0x22, back);
        g.pending_area = None;
        g.enter_area(room, &[], &to);
        assert_eq!(g.level.id, 0x23);
        assert_eq!(g.player.frame(), (0xC8, 0x13));
        // Down out of the ceiling pipe after the hold: 8 moves of 3.5 px, the first already
        // made, then one at the drop speed.
        let y = g.player.y;
        run(&mut g, Buttons::empty(), 2);
        assert_eq!(g.player.y, y);
        run(&mut g, Buttons::empty(), EXIT_DOWN_FRAMES as u32);
        assert_eq!(g.pipe, None);
        assert_eq!(g.player.vy, DROP_SPEED);
        assert_eq!(g.player.y - y, 7 * EXIT_DOWN_STEP + DROP_SPEED);
        run(&mut g, Buttons::empty(), 60);
        assert!(g.player.on_ground);

        // Walk under the exit pipe (frame left edge 5 px into it) and jump holding up.
        g.player.x = (4 * 16 + 5 + 2) * SUB;
        let mut entered = false;
        for _ in 0..40 {
            g.step(Buttons::A | Buttons::UP);
            if g.pipe.is_some() {
                entered = true;
                break;
            }
        }
        assert!(entered, "jumping into the pipe from below with up held");
        assert_eq!(g.pipe, Some(Pipe::enter(UP)));
        run(&mut g, Buttons::empty(), (ENTER_FRAMES + SWITCH_FADE_FRAMES) as u32);
        let to = g.pending_area.take().expect("back to the level");
        assert_eq!((to.level, to.exit), (0x22, back));

        g.enter_area(area(0x22, 11, 0x23, into_room), &[], &to);
        // The arrival frame made the first move.
        let y = g.player.y + SLIDE;
        run(&mut g, Buttons::empty(), 2 + EXIT_UP_FRAMES as u32);
        assert_eq!(g.pipe, None);
        assert_eq!(g.player.y - y, -(EXIT_UP_FRAMES as i32) * SLIDE);
    }

    /// 0x080A86F4 clears +0x4A as its timer ends, and the objects run again on that frame,
    /// the one before he stands (mGBA, 0x18E's transit pipe).
    #[test]
    fn the_objects_run_again_on_the_way_outs_last_two_frames() {
        let exit = PipeExit { page: 0, x: 0x48, y: 0xA0, dir: UP, camera_y: 0 };
        let to = AreaRequest { level: 0x22, enemies: 0, tileset: 1, exit };
        let goomba = sma4_assets::EnemySpawn { kind: crate::enemies::WALKER, col: 12, row: 12, ..Default::default() };
        let mut g = Game::new();
        g.enter_area(area(0x22, 11, 0x23, exit), &[goomba], &to);
        // There from the first frame, standing still.
        g.step(Buttons::empty());
        let x = g.enemies[0].x;
        let mut moved = 0;
        while g.pipe.is_some() {
            g.step(Buttons::empty());
            moved += (g.enemies[0].x != x) as u32;
        }
        assert_eq!(moved, 2, "they ran on the last two frames");
    }

    /// World 1-5's orange note block: the sky flight leaves the top of the area and the
    /// page's pointer (exit direction 7) puts the player at the bottom of the other area,
    /// still rising.
    #[test]
    fn the_sky_flight_leaves_through_the_top_into_the_other_area() {
        let sky = PipeExit { page: 0, x: 0x78, y: 0x180, dir: SKY_EXIT, camera_y: 0xF0 };
        let level = area(0x82, 11, 0x154, sky);
        let mut g = Game::new();
        g.enter_level(level, (2 * 16, 176 - 16), &[]);
        run(&mut g, Buttons::empty(), 2);
        g.player.sky = crate::player::SKY_LAUNCH;
        let mut frames = 0;
        while g.pending_area.is_none() {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 100, "flies up out of the area");
            assert_eq!(g.player.vx, 0);
        }
        let to = g.pending_area.take().unwrap();
        assert_eq!((to.level, to.exit), (0x154, sky));
        g.enter_area(area(0x154, 11, 0x82, sky), &[], &to);
        assert_eq!(g.player.frame(), (0x78, 0x180));
        assert_eq!(g.pipe, None);
        let y = g.player.y;
        run(&mut g, Buttons::empty(), 10);
        assert!(g.player.y < y, "still rising");
    }

    /// World 1-5's last pipe: an end-of-level pipe end (0xBD / 0xBE) hanging from the
    /// ceiling, in a tileset whose class allows them, leads to the world's end room.
    #[test]
    fn end_of_level_pipes_lead_to_the_worlds_end_room() {
        let mut m = vec![SKY; W * H];
        m[(H - 1) * W..].fill(0x53);
        m[8 * W + 4] = END_LEFT as u16;
        m[8 * W + 5] = END_RIGHT as u16;
        let level = Level::new(W, H, m, TEST_SOLIDITY, BlockRules::default());
        let mut g = Game::new();
        let room = EndRoom { level: 0x27, enemies: 0x52, tileset: 1 };
        g.end_rooms = Some([room; sma4_assets::WORLDS]);
        g.enter_level(level.clone(), (4 * 16 + 5 + 2, (H as i32 - 1) * 16 - 16), &[]);
        run(&mut g, Buttons::empty(), 2);
        for _ in 0..40 {
            g.step(Buttons::A | Buttons::UP);
        }
        assert!(g.pipe.is_none(), "not without the class flag");
        g.enter_level(level.with_pipe_flags(END_PIPES), (4 * 16 + 5 + 2, (H as i32 - 1) * 16 - 16), &[]);
        run(&mut g, Buttons::empty(), 2);
        for _ in 0..40 {
            g.step(Buttons::A | Buttons::UP);
            if g.pipe.is_some() {
                break;
            }
        }
        assert_eq!(g.pipe, Some(Pipe::enter(UP)));
        run(&mut g, Buttons::empty(), (ENTER_FRAMES + SWITCH_FADE_FRAMES) as u32);
        let to = g.pending_area.take().expect("the end room");
        assert_eq!((to.level, to.enemies, to.tileset), (0x27, 0x52, 1));
        assert_eq!((to.exit.x, to.exit.y, to.exit.dir), (0x28, 0x180, UP));
    }

    /// The room's exit pipe hangs 6 px above the raccoon's head: the head hits it on the
    /// second frame of the jump, and up counts only with the bump (+0x72 on that frame,
    /// 0x0809E898 -> 0x0809B598).
    #[test]
    fn up_counts_on_the_bump_frame_only() {
        let exit = PipeExit { page: 0, x: 0, y: 0, dir: UP, camera_y: 0 };
        // Pipe end at row 8 (bottom y 144); a ledge at row 11 (top y 176), 32 px lower.
        let mut level = area(0x23, 8, 0x22, exit);
        for x in 0..W as i32 {
            level.set(x, 11, 0x53);
        }
        for late in 0..4 {
            let mut g = Game::new();
            g.enter_level(level.clone(), (4 * 16 + 7 + 2, 176 - 16), &[]);
            g.player.set_form(Form::Raccoon);
            run(&mut g, Buttons::empty(), 2);
            let mut entered = false;
            for f in 0..30 {
                g.step(if f < late { Buttons::A } else { Buttons::A | Buttons::UP });
                entered |= g.pipe.is_some();
            }
            assert_eq!(entered, late < 2, "up {late} frames after the jump");
        }
    }

    #[test]
    fn pipes_need_lining_up_and_somewhere_to_go() {
        let exit = PipeExit { page: 0, x: 0, y: 0, dir: DOWN, camera_y: 0 };
        let mut p = Player::spawn(0, 176 - 16);
        p.on_ground = true;
        let level = area(0x22, 11, 0x23, exit);
        for (left, ok) in [(2, false), (3, true), (11, true), (12, false), (20, false)] {
            p.x = (4 * 16 + left + 2) * SUB;
            assert_eq!(entry(&level, &p, Buttons::DOWN).is_some(), ok, "frame {left} px into the pipe");
        }
        p.x = (4 * 16 + 7 + 2) * SUB;
        assert_eq!(entry(&level, &p, Buttons::RIGHT), None, "down must be held");
        let mut shut = level;
        shut.junction = None;
        assert_eq!(entry(&shut, &p, Buttons::DOWN), None, "no other area");
    }

    #[test]
    fn arriving_in_0x18f_the_frame_is_0x10_below_the_pointer() {
        let exit = PipeExit { page: 8, x: 0x20, y: 0x170, dir: 8, camera_y: 0x110 };
        for form in [Form::Small, Form::Big] {
            let mut p = Player::spawn(0, 0);
            p.set_form(form);
            place(&mut p, &exit, 0x18F);
            assert_eq!(p.frame(), (0x20, 0x180), "mGBA: 0x18E's door into 0x18F");
            place(&mut p, &exit, 0x18E);
            assert_eq!(p.frame(), (0x20, 0x170), "elsewhere the pointer's place");
        }
    }
}
