//! The world map: Mario walking from spot to spot and entering levels, reimplemented from
//! the map loop (mode 1 sub-state 0x11, 0x0800DE10; see docs/re-notes.md, "World map
//! walking").
//!
//! * Map state (*0x03007824, per player): +0 y, +2 screen, +4 x, +6 walk counter, +8
//!   direction (keys >> 4), +0x66 move cooldown; the last move per world is 0x03002D65.
//! * Tiles: 16 columns per screen, row = (y - 0x10) >> 4 (0x08010C8C).
//! * Idle (map sub-state 0x0E, 0x0801112C): a D-pad press walks two cells if the cell next
//!   to Mario in that direction is a path tile for it (0x08010E20 / 0x08010D18): 2 px per
//!   frame for 16 frames (walk counter 0x20, -2 per frame). Standing on a spot that can be
//!   entered, Mario may only go back the way he came. A on such a spot enters it (map
//!   sub-state 0x17); the iris closes (0x0802F44C) and the level loads.
//! * Cleared spots change tile (0x08009428): panels become 0x00, Toad houses 0x40, the
//!   spade 0xC0, the fortress 0x60 (and its lock opens).
//! * Checkpoint (0x030037B1 / B3 / B5): START when the world begins; clearing a level
//!   (0x080270B8, any tileset below 0x0F except Toad houses, 7) moves it to that level's
//!   spot. After a game over Mario flies back to it (0x080131EC) and the Toad houses and
//!   spade panels come back (0x08012458, mask 0x0813C12E).
//! * After a lost life (sub-state 2, the panel) Mario goes back to the checkpoint in 0x20
//!   frames (sub-state 3, 0x0800ECFC), then the map objects move (0x0C; `map_objects`). A
//!   walker met on a junction starts its battle (`map_objects`).

use sma4_assets::MapNode;

use crate::sound;
use crate::input::Buttons;
use crate::map_objects::{self, MapObjects};

/// Frames of the map intro (map sub-state 0, the "WORLD n" panel) before Mario can move:
/// sub-state 0 for 182 frames, then 1 for one frame.
pub const INTRO_FRAMES: u16 = 183;
/// The world-start intro (map sub-state 0, 0x0800EB0C), by frame: the panel for 0x80
/// frames (0x0800E88C, timer 0x03003850), on the last of them its window starts closing
/// (0x0802F718: half width 0x03003B6A 0x3C, half height 0x03003B64 0x1C, -8 a frame);
/// then the stars (0x08030738, `map_stars`): set up on frame 135, drawn from 136. Mario
/// is not drawn until they have closed on him (0x0800EA10).
const PANEL_CLOSE: u16 = 127;
const STARS_INIT: u16 = 135;
const INTRO_WINDOW: (u8, u8) = (0x3C, 0x1C);
const WINDOW_STEP: u8 = 8;
/// Walk counter for one move (16 frames at 2 px), -2 per frame.
const WALK: u8 = 0x20;
const STEP: i32 = 2;
/// Up and down stop at these map y values.
const TOP: u8 = 0x20;
const BOTTOM: u8 = 0xA0;
/// Single-direction key masks in the order the ROM searches them (0x0813A59A) and their
/// opposites (0x0813A59E).
const DIRS: [u8; 4] = [0x10, 0x20, 0x80, 0x40];
const OPPOSITE: [u8; 4] = [0x20, 0x10, 0x40, 0x80];
/// Path tiles per direction (0x0813A5C8[dir]: right, left, up, down).
const PATHS: [[u8; 9]; 4] = [
    [0x45, 0xB2, 0xB3, 0xAC, 0xB7, 0xB8, 0xDA, 0xB9, 0xE6],
    [0x45, 0xB2, 0xB3, 0xAC, 0xB7, 0xB8, 0xDA, 0xB9, 0xE6],
    [0x46, 0x46, 0x46, 0xB1, 0xAA, 0xAB, 0xB0, 0xDB, 0xBA],
    [0x46, 0x46, 0x46, 0xB1, 0xAA, 0xAB, 0xB0, 0xDB, 0xBA],
];
/// Drawbridges (0x0813A5D8): passable only while 0x030038C4 matches 0x0813A5DC.
const BRIDGES: [u8; 4] = [0xB2, 0xB2, 0xB1, 0xB1];
const BRIDGE_STATE: [u8; 4] = [0, 0, 1, 1];
/// Neighbour cell per direction (0x08010D18 offsets 0x0813A652 / 0x0813A65A).
const NEIGHBOUR: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, -1), (0, 1)];
/// Tiles A always enters (0x0813A616), besides those at or above the thresholds.
const ENTER: [u8; 11] = [0x50, 0xE8, 0xBC, 0xE0, 0xC9, 0x5F, 0xDF, 0x66, 0xBD, 0xE6, 0xCC];
/// Iris-out (0x0800E1C4 / 0x0802F44C): radius 0x03003B64 from 0xFF, -6 per frame; the
/// level loads once it is below 0 (a few frames later, sub-states 0x14 / 0x15).
const IRIS_START: i16 = 0xFF;
/// The airship boarded from the map (0x08009CC4): level 0x0813AF50[world] and enemy list
/// 0x0813AF70[world] (as ids of the tables 0x08136200 / 0x08136B14), tileset 10.
pub const AIRSHIP_LEVELS: [(u16, u16); 8] =
    [(0x205, 0xEF), (0x206, 0xF0), (0x207, 0xF1), (0x208, 0xF2), (0x204, 0xEE), (0x209, 0xF3), (0x20E, 0xF4), (0x20F, 0xF5)];
pub const AIRSHIP_TILESET: u8 = 10;
const IRIS_STEP: i16 = 6;
/// Completion (0x08009428): tiles that become a "done" tile 0x08135AFF[kind] (Mario):
/// panels 0x00, Toad houses 0x40, the spade 0xC0. Spots in 0x08135AFA are always done
/// tiles; otherwise those at or above the thresholds 0x0814D934 except 0x67 / 0xEB.
const DONE_ALWAYS: [u8; 5] = [0x50, 0xE8, 0xE6, 0xBD, 0xE0];
const DONE_THRESHOLDS: [u8; 4] = [0x03, 0x67, 0xBF, 0xE9];
const DONE_PANEL: u8 = 0x00;
const DONE_HOUSE: u8 = 0x40;
const DONE_SPADE: u8 = 0xC0;
/// Other cleared tiles (0x08135AEA -> 0x08135AF2): locks and rocks open into paths, the
/// fortress becomes rubble, the bridge appears.
const CHANGES: [(u8, u8); 8] =
    [(0x51, 0x45), (0x52, 0x46), (0x54, 0x46), (0x67, 0x60), (0xEB, 0xE3), (0xE4, 0xDA), (0x56, 0x45), (0x9D, 0xB3)];
/// Clearing a level of a tileset below this (other than a Toad house) moves the
/// checkpoint there (0x080270B8).
const CHECKPOINT_TILESETS: u8 = 0x0F;
const TOAD_HOUSE_TILESET: u8 = 7;
/// Flight back to the checkpoint after a game over (0x080131EC): 0x20 frames, the
/// distance / 32 each frame in 8.8 fixed point.
pub const FLY_FRAMES: u8 = 0x20;

/// How Mario comes back to the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// Back from a level, a house or a battle: the return's sub-states 7-0x13
    /// (`MapPhase::Cleared`, `Leaving`), then walking.
    Walk,
    /// Straight to walking (the Warp Whistle's landing in World 9).
    Landed,
    /// The "WORLD n" panel, Mario on his spot (after a lost life: map sub-state 2).
    Panel,
    /// A world (re)start: the panel, then the stars bring Mario in (map sub-state 0: a new
    /// game, CONTINUE).
    World,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapPhase {
    /// The "WORLD n" panel (map sub-state 0).
    Intro(u16),
    /// Waiting for input or walking (sub-state 0x0E).
    Idle,
    /// The iris closing on Mario before a level (sub-states 0x12-0x14); the radius.
    Entering(i16),
    /// After a lost life, Mario going back to the checkpoint (sub-state 3, 0x0800ECFC): the
    /// frame, 1 to `RETURN_FRAMES`.
    Return(u8),
    /// Then the map objects' move (sub-state 0x0C); whether it has started.
    ObjectsMove(bool),
    /// After a death in the airship, it flies to another spot (map sub-state 2, 0x08031134 ->
    /// 0x08030978) before Mario goes back; the frame.
    AirshipFlight(u8),
    /// The map scrolling a screen half across (map sub-state 0x0E with 0x0300384F set,
    /// 0x0800D5B4): the frame (1-71) and whether to the left.
    Scroll(u8, bool),
    /// Back from a cleared spot (any return without a lost life): sub-states 7 (0x0800F3B8,
    /// 14 frames), 8 (0x0800F8C8, 10: the card flips over the panel), 9 (0x0801087C: the spot
    /// shows cleared), 0x0A (0x080108A4), 0x0B (0x0800F3B8 again, 14); the frame since the
    /// map came back (0 on its set-up frame, as `Leaving`), up to `CLEARED_FRAMES`.
    Cleared(u8),
    /// Back from a fortress (Mario on its tile 0x67 / 0xEB): sub-state 8 (0x0800F8C8)
    /// crumbles it instead of flipping a card; the frame of it (1 = the map's frame 15),
    /// up to `CRUMBLE_FRAMES` + 1, whose frame is a clear's frame `CLEARED_TILE_AT`.
    Crumble(u8),
    /// Sub-state 9 (0x0801087C) with a lock to open (0x03003872, `WorldMap::lock`): the
    /// frame of it (1 = the frame a clear's sub-state 9 would end on), up to the puff's
    /// end, whose frame is a clear's frame `CLEARED_TILE_AT` + 1.
    Lock(u8),
    /// After the objects' move, BG0 (the status bar) scrolls back up into view (sub-state
    /// 0x12, 0x08011F04: VOFS 0xFF70 + 2 a frame to 0xFF88); its frames so far.
    BarRise(u8),
    /// Sub-state 0x13 (0x08010B58): 0x20 frames before input; its frames so far.
    Settle(u8),
    /// Back from a won battle, the map object leaving in a puff: sub-state 7 (0x0800F3B8,
    /// `LEAVE_WAIT` frames), then 8 (0x0800F8C8) until the puff is over. The frame since
    /// the map came back, which is the game's frame counter 0x03003AE8 (0 on the map's
    /// set-up frame, mGBA).
    Leaving(u8),
}

/// The map's horizontal scroll (0x0800C45C, 0x0800D5B4). Standing with his sprite at screen
/// x 0xD0 or more (0x20 or less going left), Mario starts it unless the view is at the
/// world's end: 0x03003AFA (view x / 16 + 16) at 0x0813A4E3[world] on the right, 0x03003AFB
/// (view x / 16) at 0 on the left. 0x03003CA5 then runs 4, 5, 6 for 7 frames, then the view
/// moves 2 px a frame while 0x0300384F counts 0x80 down by 2 (128 px). Worlds 5 and 8
/// (0x03002A69 = 4, 7) scroll another way (not ported). Recorded in mGBA (World 2).
const SCROLL_END_COLS: [u8; 9] = [0x10, 0x20, 0x30, 0x30, 0x00, 0x30, 0x20, 0x00, 0x26];
const SCROLL_WAIT: u8 = 7;
const SCROLL_STEP: i32 = 2;
const SCROLL_FRAMES: u8 = SCROLL_WAIT + 0x40;
const SCROLL_RIGHT_X: i32 = 0xD0;
const SCROLL_LEFT_X: i32 = 0x20;

/// The airship's flight (0x08030978): 0x03003850 = 0x2C frames, then 32 steps on frames
/// with the counter a multiple of 4, each 1/32 of the way (8.8 fixed point). Anchored, it
/// stays and Mario's way back starts once the 0x2C frames are over. Recorded in mGBA (World
/// 1, (0x80, 0xC0) -> (0xA0, 0x60): 1 px down and 3 px left a step, from frame 48 to 172).
const FLIGHT_WAIT: u8 = 0x2C;
const FLIGHT_STEPS: u8 = 0x20;

/// The flight under way: where it is (8.8 fixed point), the step, the steps left, the spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Flight {
    slot: usize,
    pos: (i32, i32),
    step: (i32, i32),
    left: u8,
    to: (u8, u16),
}

/// Sub-state 7 after a level: 0x03003850 = 0x0E, -1 a frame.
pub const LEAVE_WAIT: u8 = 0x0E;
/// A return's sub-states 7-0x0B (`MapPhase::Cleared`), recorded in mGBA after World 1-1
/// (the sub-state after each frame, 0 the map's set-up frame): 7 after 0-13, 8 after
/// 14-23, 9 after 24, 0x0A after 25, 0x0B after 26-39, 0x0C (the objects' move) after
/// 40-102, 0x12 after 103-114, 0x13 after 115-146, 0x0E (input) after 147.
pub const CLEARED_FRAMES: u8 = 40;
/// Sub-state 9: the spot is redrawn cleared (0x02001420 bit; the port defers `clear_here`
/// to this frame).
const CLEARED_TILE_AT: u8 = 24;
/// Sub-state 0x0A's frame (0x080108A4), when a coin quota's reward appears with its jingle
/// (0x08032CF4: sound 9; mGBA: slot 0 holds 9 from the frame sub-state 0x0A runs).
const REWARD_AT: u8 = 26;
/// Sub-state 9's frame, where a won battle's return goes on after the puff.
const AFTER_PUFF: u8 = CLEARED_TILE_AT;
/// Sub-state 0x12: BG0's VOFS from 0xFF70 up by 2 a frame to 0xFF88 (24 px).
pub const BAR_RISE_FRAMES: u8 = 12;
pub const BAR_LOWERED: i32 = 24;
/// Sub-state 0x13 (0x08010B58: 0x03003850 = 0x20).
pub const SETTLE_FRAMES: u8 = 0x20;
/// Mario's map draw 0x0800C45C in sub-states 7-0x0D: the lower OBJ (OAM 69) is the card
/// (tile 0x0813A557[player], palette 0x0813A559[player]) and the upper one is hidden; his
/// own tiles are back on the third frame of sub-state 0x12 (mGBA). Sub-state 8 of a clear
/// draws the card flipping instead (OAM 59, tiles 0x56 on frames 16 and 21-24, 0x58 on
/// 17-20, palette 0); no card on frames 0-1 and 25.
const CARD_FROM: u8 = 2;
const MARIO_BACK: u8 = 2;
const FLIP_START: u8 = 16;
const FLIP_END: u8 = 25;
/// Cells of `sma4_assets::map_card_path`: the card, then the flip's tiles 0x56 and 0x58.
const CARD_FLIP: u32 = 1;
/// Sub-state 8: the puff's step 0x03003AF8 + 1 when the frame counter is a multiple of 4; at
/// 5 the slot is emptied (and sub-state 9 follows).
pub const PUFF_STEPS: u8 = 5;

/// A fortress's crumble (0x0800F8C8 with Mario on tile 0x67 / 0xEB, 0x03003AF8 = 0):
/// 0x0800F6D4 draws OAM 59 from 0x0813D64C[0x0813D660[0x03003850]] over Mario's lower OBJ
/// while 0x03003850 counts 0..0x18 (one a frame); at 10 the spot is redrawn as rubble
/// (0x0813A7B4 entry 8) with sound 0x19; at 0x19, 0x03003AF8 = 7 and the next frame with
/// the counter a multiple of 4 changes the tile (0x0813A7A3[8] = 0x60) and goes on to
/// sub-state 9. Recorded in mGBA (World 2's fortress): 8 after frames 14-38, 9 after 39.
pub const CRUMBLE_FRAMES: u8 = 0x19;
const CRUMBLE_RUBBLE: u8 = 10;
/// The frame counter 0x03003AE8 (0 on the map's set-up frame) less `MapPhase::Crumble`'s
/// frame, and less `MapPhase::Lock`'s after a crumble (the only way to a lock).
const CRUMBLE_FROM: u8 = FLIP_START - 2;
const LOCK_FROM: u8 = CRUMBLE_FROM + CRUMBLE_FRAMES + 1;
/// 0x0813D660: the frame's picture (`sma4_assets::map_crumble_path` cell).
const CRUMBLE_STEP: [u8; CRUMBLE_FRAMES as usize] =
    [0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4];
/// 0x0813D5EC.. +0 (the OBJ's y offset): tiles 0x246 / 0x248 / 0x24A 16x16, 0x24C / 0x26C
/// 16x8 from 2 and 4 px higher.
const CRUMBLE_DY: [i32; 5] = [0, 0, 0, -2, -4];
pub const CRUMBLE_CELLS: u32 = 5;

/// Fortress locks (0x0801087C's handlers by 0x03003A75, table 0x08135D3C). The ball of
/// Boom Boom (0x0806DF60) leaves 0x03003872 = his +0x3B (the list row >> 4, init
/// 0x0806CB5C): which of the world's locks to open. Handler 0 (0x08010480) goes on to
/// 0x0A without one; 1 (0x080104BC) flashes the BG palettes for 0x2C frames (0x0801022C,
/// 0x03003850 from 0x2C down: pattern 0x0813D5C0[0x03003850], 2 -> 0x0813D038[world],
/// 3 -> 0x0813D59C[world], 1 or 0 the map's own); 4 (0x08010628): sound 9, entry
/// 0x0813A9C7[0x0813A9E7[world] + lock - 1], its completion bit set (0x0813A8EA: column,
/// bit; the tile turns as a cleared lock, 0x0813A9B6) and 0x03003AF8 = 1; 5 (0x08010578):
/// the puff (0x0800F61C) at the lock's cell (0x0813A994 y, 0x0813A9A5 x), its step + 1 on
/// frames with the counter a multiple of 4, done at 5 (sub-state 0x0A). An entry whose bit
/// is set already skips the opening and the puff. (Handlers 2 and 3, a circle for a lock
/// off the screen while 0x03003DAC is set, are not ported.) Recorded in mGBA (World 2's
/// fortress, lock 1): 0x03003A75 = 1 after frame 41, the flash after 42-84, the lock open
/// after 86, 0x0A after 100.
const LOCK_FIRST: [u8; 9] = [0x00, 0x04, 0x08, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20];
const LOCK_ENTRY: [u8; 32] = [
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x03, 0x00, 0x00, 0x04, 0x05, 0x00, 0x00, 0x06, 0x07, 0x00,
    0x00, 0x08, 0x09, 0x0A, 0x00, 0x0B, 0x0C, 0x00, 0x00, 0x0D, 0x0E, 0x0F, 0x10,
];
const LOCK_BIT: [(u8, u8); 17] = [
    (0x04, 0x10),
    (0x08, 0x01),
    (0x09, 0x02),
    (0x16, 0x10),
    (0x13, 0x20),
    (0x0B, 0x08),
    (0x03, 0x08),
    (0x17, 0x08),
    (0x0D, 0x08),
    (0x19, 0x80),
    (0x25, 0x08),
    (0x0D, 0x20),
    (0x17, 0x04),
    (0x08, 0x20),
    (0x19, 0x10),
    (0x2C, 0x08),
    (0x35, 0x04),
];
const LOCK_Y: [u8; 17] = [0x50, 0x90, 0x80, 0x50, 0x40, 0x60, 0x60, 0x60, 0x60, 0x20, 0x60, 0x40, 0x70, 0x40, 0x50, 0x60, 0x70];
/// Screen in the low nibble, the x in it in the high one.
const LOCK_X: [u8; 17] = [0x40, 0x80, 0x90, 0x61, 0x31, 0xB0, 0x30, 0x71, 0xD0, 0x91, 0x52, 0xD0, 0x71, 0x80, 0x91, 0xC2, 0x53];
const LOCK_WAIT: u8 = 1;
const FLASH_FRAMES: u8 = 0x2C;
/// 0x0813D5C0, by 0x03003850 after its decrement.
const FLASH: [u8; FLASH_FRAMES as usize] = [
    2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3,
    3, 3, 2, 2, 2,
];
/// The frame of `MapPhase::Lock` that opens it (handler 4).
const LOCK_OPEN: u8 = LOCK_WAIT + FLASH_FRAMES + 1;

/// Sub-state 3: 0x20 frames, the distance split as the game-over flight.
pub const RETURN_FRAMES: u8 = 0x20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMap {
    /// Map tiles as built from the ROM, `cols` x `rows`.
    base: Vec<u8>,
    pub cols: usize,
    pub rows: usize,
    thresholds: [u8; 4],
    pub nodes: Vec<MapNode>,
    start: (u8, u16),
    /// Where a game over sends Mario back to (0x030037B1 y, B3 screen, B5 x).
    pub checkpoint: (u8, u16),
    /// Completion bits a game over keeps, per column (0x0813C12E).
    game_over_keep: Vec<u8>,
    /// Where the flight back to the checkpoint started.
    fly_from: (u8, u16),
    /// Completion bits per column (0x02001420[world * 0x80 + column]).
    cleared: Vec<u8>,
    /// Tiles with the completions applied.
    grid: Vec<u8>,
    /// Map position (+0 y, +2/+4 x).
    pub y: u8,
    pub x: u16,
    walk: u8,
    dir: u8,
    last_dir: u8,
    cooldown: u8,
    pub phase: MapPhase,
    /// Tile animation (0x0800ADFC): frame 0x03003B5D and its timer 0x03003DAE.
    pub anim_frame: u8,
    anim_timer: i8,
    anim_ticks: [u8; 4],
    /// The spot being entered.
    target: Option<MapNode>,
    /// Screen position of map position (0, 0) with Mario's sprite offsets: his lower 16x16
    /// is at (x, y) + this (0x0800C45C: x - scroll, y - 0x10 - scroll).
    pub sprite_origin: (i32, i32),
    /// The intro is a world start (stars), and its frame (0-based, map sub-state 0).
    world_intro: bool,
    intro_frame: u16,
    pub stars: Option<crate::map_stars::MapStars>,
    /// The map objects (Hammer Bros).
    pub objects: MapObjects,
    /// This frame's random bytes (0x03003879..) and frame counter (0x03003AE8), set by the
    /// game before each step.
    pub rand: [u8; 18],
    pub frame: u32,
    /// The map object Mario met (its slot and item), whose battle is being played.
    pub meeting: Option<(usize, u8)>,
    /// Where the way back to the checkpoint started.
    return_from: (u8, u16),
    /// The checkpoint before the last one (0x030037A1 / A2 / A3): where a coin quota's
    /// white Toad House appears.
    pub coin_spot: (u8, u16),
    /// This world's white Toad House has been given (0x03002CDA[world]).
    pub white_house_given: bool,
    /// It was placed for this return: its jingle (sound 9) plays at sub-state 0x0A.
    reward_jingle: bool,
    /// The fortress lock to open on this return (0x03003872, 1-based; 0 = none), and the
    /// one being opened (a `LOCK_BIT` entry) with its puff's step (0x03003AF8).
    pub lock: u8,
    opening: Option<usize>,
    lock_step: u8,
    /// The map object beaten in battle, to leave in a puff when the map is back (+0x62) and
    /// the puff's step (0x03003AF8).
    leaving: Option<usize>,
    puff_step: u8,
    /// BG0 lowered on a return until sub-state 0x12 (`bar_lowered`).
    bar_low: bool,
    /// `clear_here_later`: the cell that shows cleared at sub-state 9.
    deferred_clear: Option<(usize, usize)>,
    /// Sound effects started this frame (`crate::sound`).
    pub sounds: crate::sound::Sounds,
    /// Mario rides the cloud (map form 0x03003CB6 = 7): he may leave a spot not cleared
    /// yet in any direction, once (0x0801112C).
    pub cloud: bool,
    /// The P-Wing is on (map form 8): the next level's P-meter stays full.
    pub p_wing: bool,
    /// The world (0x03002A69, 0-8) and how far the view has scrolled right of where the
    /// extracted picture's origin has it (px).
    pub world: u8,
    pub scroll_x: i32,
    /// The airship's routes (`sma4_assets::MapObjectsAsset::airship_routes`), the one this
    /// world start picked (0x0300386F, 0x0802FBB8), its next spot (0x030037EF), this world's
    /// anchor (0x03002D4C bit) and a flight armed by a death in it (0x080270B8: its counter
    /// 0x03003D51[slot] = 0x20).
    airship_routes: Vec<[(u8, u16); sma4_assets::AIRSHIP_SPOTS]>,
    airship_route: usize,
    airship_spot: usize,
    pub anchored: bool,
    flight_armed: bool,
    flight: Option<Flight>,
}

impl WorldMap {
    /// Mario's screen x, the position his map sounds start from (0x0801112C, 0x0800ECFC:
    /// his x, +2 / +4 of 0x03007824, less the scroll 0x03003750).
    fn screen_x(&self) -> i32 {
        self.x as i32 - self.scroll_x
    }

    pub fn new(
        grid: Vec<u8>,
        (cols, rows): (usize, usize),
        start: (u8, u16),
        thresholds: [u8; 4],
        nodes: Vec<MapNode>,
        anim_ticks: [u8; 4],
    ) -> Self {
        let mut map = Self {
            base: grid.clone(),
            cols,
            rows,
            thresholds,
            nodes,
            start,
            checkpoint: start,
            game_over_keep: vec![0xFF; cols],
            fly_from: start,
            cleared: vec![0; cols],
            grid,
            y: start.0,
            x: start.1,
            walk: 0,
            dir: 0,
            last_dir: 0,
            cooldown: 0,
            phase: MapPhase::Intro(INTRO_FRAMES),
            sprite_origin: (0, -0x19),
            world_intro: true,
            intro_frame: 0,
            stars: None,
            anim_frame: 0,
            anim_timer: anim_ticks[0] as i8 - 1,
            anim_ticks,
            target: None,
            objects: MapObjects::default(),
            rand: [0; 18],
            frame: 0,
            meeting: None,
            return_from: start,
            coin_spot: start,
            white_house_given: false,
            reward_jingle: false,
            lock: 0,
            opening: None,
            lock_step: 0,
            leaving: None,
            puff_step: 0,
            bar_low: false,
            deferred_clear: None,
            sounds: Default::default(),
            cloud: false,
            p_wing: false,
            world: 0,
            scroll_x: 0,
            airship_routes: Vec::new(),
            airship_route: 0,
            airship_spot: 0,
            anchored: false,
            flight_armed: false,
            flight: None,
        };
        map.rebuild();
        map
    }

    /// Where the map's cell (0, 0) is on screen (`WorldMapAsset::origin`); Mario's sprite is
    /// 0x10 above his map y.
    pub fn with_origin(mut self, origin: (i32, i32)) -> Self {
        self.sprite_origin = (origin.0, origin.1 - 0x10);
        self
    }

    /// The world number (0x03002A69: 0 = World 1).
    pub fn with_world(mut self, world: u8) -> Self {
        self.world = world;
        self
    }

    /// The world's airship routes (`sma4_assets::MapObjectsAsset::airship_routes`).
    pub fn with_airship_routes(mut self, routes: &[[(u8, u16); sma4_assets::AIRSHIP_SPOTS]]) -> Self {
        self.airship_routes = routes.to_vec();
        self
    }

    /// The world's map objects (`sma4_assets::MapObjectsAsset`).
    pub fn with_objects(mut self, spawns: &[sma4_assets::MapObjectSpawn]) -> Self {
        self.objects = MapObjects::new(spawns);
        self
    }

    /// The completion bits a game over keeps, per column (`WorldMapAsset::game_over_keep`).
    pub fn with_game_over_keep(mut self, keep: Vec<u8>) -> Self {
        self.game_over_keep = keep;
        self.game_over_keep.resize(self.cols, 0xFF);
        self
    }

    /// A new game: Mario back at START, nothing cleared.
    pub fn reset(&mut self) {
        self.cleared.iter_mut().for_each(|c| *c = 0);
        self.rebuild();
        (self.y, self.x) = self.start;
        self.checkpoint = self.start;
        self.white_house_given = false;
        self.last_dir = 0;
        self.objects.reset();
        self.show(Arrival::World);
    }

    /// Game over (0x08012458): the Toad houses and spade panels are no longer done (their
    /// bits go now; the tiles change when the map is set up again after CONTINUE), and the
    /// flight back starts from where Mario entered the last level.
    pub fn game_over(&mut self) {
        for (c, keep) in self.cleared.iter_mut().zip(&self.game_over_keep) {
            *c &= keep;
        }
        self.walk = 0;
        self.target = None;
        self.fly_from = (self.y, self.x);
    }

    /// Frame `k` (1 to `FLY_FRAMES`) of the flight to the checkpoint (0x080131EC): the
    /// distance is split into 32 steps in 8.8 fixed point (+0x19/+0x1A for y, +0x1D..+0x1F
    /// for x), added (or taken away, with borrow) once per frame.
    pub fn fly(&mut self, k: u8) {
        let along = |from: i32, to: i32| ((from << 8) + (to - from) * 8 * k as i32) >> 8;
        self.y = along(self.fly_from.0 as i32, self.checkpoint.0 as i32) as u8;
        self.x = along(self.fly_from.1 as i32, self.checkpoint.1 as i32) as u16;
        // 0x080131EC: every 4 frames of the flight.
        if self.frame & 3 == 0 && self.fly_from != self.checkpoint {
            self.sounds.play_at(sound::MAP_FLY, self.screen_x());
        }
    }

    /// After the flight (0x08012BA8): the map is set up again with the game-over bits.
    pub fn continue_game(&mut self) {
        (self.y, self.x) = self.checkpoint;
        self.rebuild();
        self.show(Arrival::World);
    }

    /// Back on the map.
    pub fn show(&mut self, arrival: Arrival) {
        // 0x0800B648: the map form is the level form again (no cloud, no P-Wing).
        self.cloud = false;
        self.p_wing = false;
        self.walk = 0;
        self.target = None;
        self.meeting = None;
        self.return_from = (self.y, self.x);
        // A world start (0x0802FC00) takes the coin spot from the checkpoint.
        if arrival == Arrival::World {
            self.coin_spot = self.checkpoint;
        }
        // 0x0800D5B4: the objects on their cells, facing at random.
        self.objects.set_up(&self.rand);
        // 0x0802FBB8 at a world start: the airship's route 0x0813A042[random & 0xF] (0, 1, 2
        // in turn), its first spot.
        if arrival == Arrival::World {
            self.airship_route = (self.rand[0] & 0xF) as usize % 3;
            self.airship_spot = 0;
        }
        // 0x080270B8: a life lost in a spot entered from the airship's cell sets it off.
        self.flight_armed = arrival == Arrival::Panel
            && self.objects.slots.iter().any(|o| o.kind == map_objects::AIRSHIP && (o.y, o.x) == (self.y, self.x));
        self.flight = None;
        self.phase = match arrival {
            Arrival::Walk if self.leaving.is_some() => MapPhase::Leaving(0),
            Arrival::Walk => MapPhase::Cleared(0),
            Arrival::Landed => MapPhase::Idle,
            _ => MapPhase::Intro(INTRO_FRAMES),
        };
        // A return (not a world start) brings the map with BG0 lowered (0x0300374C =
        // 0xFF70): the bar comes up in sub-state 0x12.
        self.bar_low = matches!(arrival, Arrival::Walk | Arrival::Panel);
        self.puff_step = 0;
        self.world_intro = arrival == Arrival::World;
        self.intro_frame = 0;
        self.stars = None;
    }

    /// Mario's lower 16x16 map sprite on screen.
    pub fn sprite_pos(&self) -> (i32, i32) {
        (self.x as i32 + self.sprite_origin.0 - self.scroll_x, self.y as i32 + self.sprite_origin.1)
    }

    /// The airship's next spot (0x08030978): from 0x030037EF on, up to six tries, a spot
    /// other than where it is, not within 0x40 px (right and down) of 0x20 px above-left of
    /// the checkpoint, and with no walker (kinds 3-6) on it.
    fn airship_target(&mut self, slot: usize) -> Option<(u8, u16)> {
        let route = *self.airship_routes.get(self.airship_route)?;
        let o = self.objects.slots[slot];
        for _ in 0..sma4_assets::AIRSHIP_SPOTS {
            let (ty, tx) = route[self.airship_spot];
            if (ty, tx) != (o.y, o.x) {
                let (cy, cx) = self.checkpoint;
                let near = cy.wrapping_sub(ty.wrapping_sub(0x20)) < 0x41
                    && (cx as i32 - (tx as i32 - 0x20)).rem_euclid(0x10000) < 0x41;
                let walker = self.objects.slots.iter().any(|w| (3..=6).contains(&w.kind) && (w.y, w.x) == (ty, tx));
                if !near && !walker {
                    return Some((ty, tx));
                }
            }
            self.airship_spot = (self.airship_spot + 1) % sma4_assets::AIRSHIP_SPOTS;
        }
        None
    }

    /// One frame (`k`, from 1) of the airship's flight; true once Mario's way back starts.
    fn step_flight(&mut self, k: u8) -> bool {
        if k == 1 {
            let Some(slot) = self.objects.slots.iter().position(|o| o.kind == map_objects::AIRSHIP) else { return true };
            let Some(to) = self.airship_target(slot) else { return true };
            let o = self.objects.slots[slot];
            let step = ((to.0 as i32 - o.y as i32) * 8, (to.1 as i32 - o.x as i32) * 8);
            self.flight = Some(Flight { slot, pos: ((o.y as i32) << 8, (o.x as i32) << 8), step, left: FLIGHT_STEPS, to });
            return false;
        }
        if k <= FLIGHT_WAIT {
            return false;
        }
        if self.anchored {
            // Anchored: it stays, and the route starts over (0x030037EF = 0).
            self.airship_spot = 0;
            self.flight = None;
            return true;
        }
        let screen_x = |x: u16| x as i32 - self.scroll_x;
        let ship_x = screen_x(self.objects.slots.get(self.flight.as_ref().map_or(0, |f| f.slot)).map_or(0, |o| o.live_x));
        let Some(f) = &mut self.flight else { return true };
        // 0x08030978: once, as it sets off, from its screen x.
        if k == FLIGHT_WAIT + 1 {
            self.sounds.play_at(sound::AIRSHIP, ship_x);
        }
        if k & 3 != 0 {
            return false;
        }
        f.pos = (f.pos.0 + f.step.0, f.pos.1 + f.step.1);
        f.left -= 1;
        let o = &mut self.objects.slots[f.slot];
        (o.live_y, o.live_x) = ((f.pos.0 >> 8) as u8, (f.pos.1 >> 8) as u16);
        if f.left != 0 {
            return false;
        }
        (o.y, o.x) = f.to;
        (o.live_y, o.live_x) = f.to;
        self.airship_spot = (self.airship_spot + 1) % sma4_assets::AIRSHIP_SPOTS;
        self.flight = None;
        true
    }

    /// 0x0800C45C: a scroll starts with Mario standing near the screen's edge (see
    /// `SCROLL_END_COLS`).
    fn scroll_start(&self) -> Option<bool> {
        if matches!(self.world, 4 | 7) {
            return None;
        }
        // The view's x as the ROM has it (the extracted origin is minus its x).
        let view = self.scroll_x - self.sprite_origin.0;
        let screen = self.sprite_pos().0 & 0xFF;
        let end = SCROLL_END_COLS.get(self.world as usize).copied().unwrap_or(0) as i32;
        if screen >= SCROLL_RIGHT_X && view / 16 + 16 != end {
            Some(false)
        } else if view / 16 != 0 && screen <= SCROLL_LEFT_X {
            Some(true)
        } else {
            None
        }
    }

    /// One frame of the intro (map sub-state 0 / 2).
    fn step_intro(&mut self) {
        let f = self.intro_frame;
        self.intro_frame += 1;
        if !self.world_intro {
            return;
        }
        if f == STARS_INIT {
            self.stars = Some(crate::map_stars::MapStars::new(self.sprite_pos()));
            // 0x0802FF40.
            self.sounds.play(sound::MAP_STARS);
        } else if let Some(stars) = &mut self.stars {
            stars.step();
        }
    }

    /// The panel's window (x, y, w, h on screen), or `None` once it has closed. The HDMA
    /// table built during a frame shows the next one.
    pub fn panel_window(&self) -> Option<(i32, i32, i32, i32)> {
        if !matches!(self.phase, MapPhase::Intro(_)) {
            return None;
        }
        let (w, h) = if self.world_intro {
            // Frames of closing up to the one before this.
            let k = self.intro_frame.saturating_sub(PANEL_CLOSE + 1).min(0xFF) as u8;
            let k = k.min(INTRO_WINDOW.0 / WINDOW_STEP + 1) * WINDOW_STEP;
            (INTRO_WINDOW.0.saturating_sub(k), INTRO_WINDOW.1.saturating_sub(k))
        } else {
            INTRO_WINDOW
        };
        let (w, h) = (w as i32, h as i32);
        use crate::screens::{MENU_WINDOW_X, MENU_WINDOW_Y};
        (w > 0 && h > 0).then_some((MENU_WINDOW_X - w, MENU_WINDOW_Y - h - 1, 2 * w, 2 * h))
    }

    /// Mario is drawn only once the stars have brought him in, and not while a map object
    /// puffs away (mGBA: his OBJs are gone in sub-state 8).
    pub fn mario_hidden(&self) -> bool {
        matches!(self.phase, MapPhase::Intro(_)) && self.world_intro && !self.stars.as_ref().is_some_and(|s| s.done)
            || self.puff().is_some()
            || self.card().is_some()
    }

    /// What 0x0800C45C draws instead of Mario on a return (sub-states 7-0x0D and the first
    /// frames of 0x12): the card at his lower OBJ, or a step of its flip over the cleared
    /// panel; `Some(None)` draws nothing there. A cell of `sma4_assets::map_card_path`.
    pub fn card(&self) -> Option<Option<u32>> {
        match self.phase {
            MapPhase::Cleared(t) if t < CARD_FROM => Some(None),
            MapPhase::Cleared(t) if (FLIP_START..=FLIP_END).contains(&t) => Some(match t {
                FLIP_END => None,
                17..=20 => Some(CARD_FLIP + 1),
                _ => Some(CARD_FLIP),
            }),
            MapPhase::Cleared(_) | MapPhase::Crumble(_) | MapPhase::Lock(_) | MapPhase::ObjectsMove(_) => Some(Some(0)),
            MapPhase::BarRise(k) if k < MARIO_BACK => Some(Some(0)),
            MapPhase::Leaving(n) if self.puff().is_none() => Some((n >= CARD_FROM).then_some(0)),
            _ => None,
        }
    }

    /// How far BG0 (the status bar) is below its place (0xFF88 - 0x0300374C), px.
    pub fn bar_lowered(&self) -> i32 {
        match self.phase {
            MapPhase::BarRise(k) => BAR_LOWERED - 2 * k as i32,
            _ if self.bar_low => BAR_LOWERED,
            _ => 0,
        }
    }

    /// Tests: the map shown and idle at once (no return sequence).
    #[cfg(test)]
    pub(crate) fn show_idle(&mut self) {
        self.show(Arrival::Walk);
        if let Some((c, r)) = self.deferred_clear.take() {
            self.mark_cleared(c, r);
        }
        self.phase = MapPhase::Idle;
        self.bar_low = false;
    }


    fn cell(&self, y: i32, x: i32) -> (i32, i32) {
        ((x >> 4), ((y - 0x10) >> 4))
    }

    /// Tile at map position (y, x); outside the map counts as ground (0x02).
    pub fn tile_at(&self, y: i32, x: i32) -> u8 {
        let (c, r) = self.cell(y, x);
        self.tile(c, r)
    }

    pub fn tile(&self, col: i32, row: i32) -> u8 {
        if col < 0 || row < 0 || col as usize >= self.cols || row as usize >= self.rows {
            return 0x02;
        }
        self.grid[row as usize * self.cols + col as usize]
    }

    fn enterable(&self, tile: u8) -> bool {
        tile >= self.thresholds[(tile >> 6) as usize]
    }

    /// Re-applies the completion bits to the ROM tiles (0x08009428).
    fn rebuild(&mut self) {
        self.grid = self.base.clone();
        for col in 0..self.cols {
            for bit in 0..8 {
                if self.cleared[col] & (0x80 >> bit) != 0 {
                    self.complete(col, bit + 1, bit == 7);
                }
            }
        }
    }

    fn complete(&mut self, col: usize, mut row: usize, last_bit: bool) {
        while row < self.rows {
            let i = row * self.cols + col;
            let tile = self.grid[i];
            let done = DONE_ALWAYS.contains(&tile)
                || (tile != 0x67 && tile != 0xEB && tile >= DONE_THRESHOLDS[(tile >> 6) as usize]);
            if done {
                self.grid[i] = match tile {
                    0xE8 => DONE_SPADE,
                    0x50 | 0xE0 => DONE_HOUSE,
                    _ => DONE_PANEL,
                };
                return;
            }
            if let Some(&(_, to)) = CHANGES.iter().find(|&&(from, _)| from == tile) {
                self.grid[i] = to;
                return;
            }
            // Bit 0 covers the last two rows: look one row further down.
            if !last_bit || row >= 9 {
                return;
            }
            row += 1;
        }
    }

    /// Marks the spot at cell (col, row) cleared, as if its level had been beaten.
    pub fn clear_cell(&mut self, col: usize, row: usize) {
        if col < self.cols && (1..self.rows).contains(&row) {
            self.cleared[col] |= 0x80 >> (row - 1).min(7);
            self.rebuild();
        }
    }

    /// Marks the spot under Mario cleared (its bit in 0x02001420) and redraws it; a
    /// level there becomes the checkpoint (0x080270B8).
    pub fn clear_here(&mut self) {
        self.clear_here_later();
        if let Some((c, r)) = self.deferred_clear.take() {
            self.mark_cleared(c, r);
        }
    }

    /// A cleared level: the checkpoint moves now (0x080270B8); the spot shows cleared once
    /// the return reaches sub-state 9 (0x02001420 bit, redrawn by 0x08009428).
    pub fn clear_here_later(&mut self) {
        if self.node_here().is_some_and(|n| n.tileset < CHECKPOINT_TILESETS && n.tileset != TOAD_HOUSE_TILESET) {
            self.move_checkpoint();
        }
        let (c, r) = self.cell(self.y as i32, self.x as i32);
        self.deferred_clear = (c >= 0 && r >= 1 && (c as usize) < self.cols).then_some((c as usize, r as usize));
    }

    fn mark_cleared(&mut self, c: usize, r: usize) {
        self.cleared[c] |= 0x80 >> (r - 1).min(7);
        self.rebuild();
    }

    /// 0x08006D20: a rock (tile 0x51 / 0x52) in a cell next to Mario's, looking down, up,
    /// left, then right (0x08010D18 directions 3..0); its (column, row).
    pub fn rock_next(&self) -> Option<(i32, i32)> {
        let (c, r) = self.cell(self.y as i32, self.x as i32);
        (0..4).rev().map(|d| (c + NEIGHBOUR[d].0, r + NEIGHBOUR[d].1)).find(|&(c, r)| matches!(self.tile(c, r), 0x51 | 0x52))
    }

    /// The hammer (0x08006610): the rock next to Mario gets its completion bit and opens
    /// into a path (0x0813AD3F: 0x45 / 0x46, as `rebuild` does). Its map spot (y, x), where
    /// the puff shows.
    pub fn break_rock(&mut self) -> Option<(u8, u16)> {
        let (c, r) = self.rock_next()?;
        self.clear_cell(c as usize, r as usize);
        Some(((r * 16 + 0x10) as u8, (c * 16) as u16))
    }

    /// The level-table entry for Mario's position (0x08009A3C).
    pub fn node_here(&self) -> Option<MapNode> {
        self.nodes.iter().copied().find(|n| n.y == self.y & 0xF0 && n.x == self.x & 0xFFF0)
    }

    /// 0x08010E20: starts a move if the key is one direction and the neighbouring cell is a
    /// path for it.
    fn try_move(&mut self, held: Buttons, pressed: Buttons) -> bool {
        if self.cooldown != 0 && self.cooldown != 0x18 {
            return false;
        }
        let keys = (held.bits() & 0xF0) as u8;
        if !DIRS.contains(&keys) {
            return false;
        }
        let dir = keys.trailing_zeros() as usize - 4;
        let (dx, dy) = NEIGHBOUR[dir];
        let (c, r) = self.cell(self.y as i32, self.x as i32);
        let next = self.tile(c + dx, r + dy);
        if !PATHS[dir].contains(&next) || (next == BRIDGES[dir] && BRIDGE_STATE[dir] != 0) {
            // A new direction press into no path: the bump.
            if pressed.bits() & 0xF0 != 0 {
                self.sounds.play(sound::BUMP);
            }
            return false;
        }
        self.walk = WALK;
        self.dir = keys >> 4;
        self.last_dir = keys;
        true
    }

    fn walk_step(&mut self) {
        self.walk -= 2;
        match self.dir {
            1 => self.x = self.x.wrapping_add(STEP as u16),
            2 => self.x = self.x.wrapping_sub(STEP as u16),
            4 => self.y = self.y.wrapping_sub(STEP as u8),
            _ => self.y = self.y.wrapping_add(STEP as u8),
        }
    }

    /// One frame. Returns the spot to enter once the iris has closed.
    pub fn step(&mut self, held: Buttons, pressed: Buttons) -> Option<MapNode> {
        // 0x0800ADFC: tile animation.
        self.anim_timer -= 1;
        if self.anim_timer < 0 {
            self.anim_frame = (self.anim_frame + 1) & 3;
            self.anim_timer = self.anim_ticks[self.anim_frame as usize] as i8 - 1;
        }
        match self.phase {
            MapPhase::Intro(t) => {
                // The objects sway on the world-start panel (sub-state 0), not on the one
                // after a lost life (2).
                if self.world_intro {
                    self.objects.step_idle(self.frame);
                }
                self.step_intro();
                self.phase = if t > 1 {
                    MapPhase::Intro(t - 1)
                } else if self.world_intro {
                    MapPhase::Idle
                } else if std::mem::take(&mut self.flight_armed) {
                    MapPhase::AirshipFlight(0)
                } else {
                    MapPhase::Return(0)
                };
                None
            }
            MapPhase::Return(k) => {
                // 0x0800ECFC: the distance to the checkpoint in 32 steps of 8.8 fixed point.
                let k = k + 1;
                let along = |from: i32, to: i32| ((from << 8) + (to - from) * 8 * k as i32) >> 8;
                self.y = along(self.return_from.0 as i32, self.checkpoint.0 as i32) as u8;
                self.x = along(self.return_from.1 as i32, self.checkpoint.1 as i32) as u16;
                if self.frame & 3 == 0 && self.return_from != self.checkpoint {
                    self.sounds.play_at(sound::MAP_FLY, self.screen_x());
                }
                self.phase = if k < RETURN_FRAMES { MapPhase::Return(k) } else { MapPhase::ObjectsMove(false) };
                None
            }
            MapPhase::ObjectsMove(started) => {
                let mut objects = std::mem::take(&mut self.objects);
                if !started {
                    objects.start_move();
                }
                let done = objects.step_move(&self.rand, self);
                // 0x08031558: a walker walking, every 4 frames (none asleep).
                // From the screen x of the last walker that moved (the loop writes each).
                if !done
                    && !objects.asleep
                    && self.frame & 3 == 0
                    && let Some(o) = objects.slots.iter().rev().find(|o| o.count != 0 && map_objects::walker(o.kind))
                {
                    self.sounds.play_at(sound::MAP_WALKERS, o.live_x as i32 - self.scroll_x);
                }
                self.objects = objects;
                self.phase = if done { MapPhase::BarRise(0) } else { MapPhase::ObjectsMove(true) };
                None
            }
            MapPhase::Cleared(t) => {
                let t = t + 1;
                // 0x0800F8C8 on a fortress's tile: the crumble, not the card.
                if t == FLIP_START - 1
                    && self.deferred_clear.is_some()
                    && matches!(self.tile_at(self.y as i32, self.x as i32), 0x67 | 0xEB)
                {
                    self.phase = MapPhase::Crumble(1);
                    return None;
                }
                // Sub-state 9 with a lock to open (0x08010480: 0x03003A75 = 1).
                if t == CLEARED_TILE_AT + 1 && self.lock != 0 {
                    self.phase = MapPhase::Lock(LOCK_WAIT);
                    return None;
                }
                // 0x0800F8C8's first frame: the card flipping over a cleared panel (not the
                // fortress's tiles 0x67 / 0x6A / 0xEB).
                if t == FLIP_START - 1
                    && self.deferred_clear.is_some()
                    && !matches!(self.tile_at(self.y as i32, self.x as i32), 0x67 | 0x6A | 0xEB)
                {
                    self.sounds.play(sound::PUFF);
                }
                if t == CLEARED_TILE_AT
                    && let Some((c, r)) = self.deferred_clear.take()
                {
                    self.mark_cleared(c, r);
                }
                if t == REWARD_AT && std::mem::take(&mut self.reward_jingle) {
                    self.sounds.play(sound::COIN_REWARD);
                }
                // Sub-state 0x0B ends on frame `CLEARED_FRAMES`: 0x0C from the next.
                self.phase = if t >= CLEARED_FRAMES { MapPhase::ObjectsMove(false) } else { MapPhase::Cleared(t) };
                None
            }
            MapPhase::Crumble(n) => {
                let n = n + 1;
                if n == CRUMBLE_RUBBLE
                    && let Some((c, r)) = self.deferred_clear.take()
                {
                    self.sounds.play(sound::MAP_CRUMBLE);
                    self.mark_cleared(c, r);
                }
                // The tile change on the next frame with the counter a multiple of 4.
                self.phase = if n > CRUMBLE_FRAMES && (n + CRUMBLE_FROM) & 3 == 0 {
                    MapPhase::Cleared(CLEARED_TILE_AT)
                } else {
                    MapPhase::Crumble(n)
                };
                None
            }
            MapPhase::Lock(n) => {
                let n = n + 1;
                if n == LOCK_OPEN {
                    // Handler 4 (0x08010628).
                    self.sounds.play(sound::LOCK_OPEN);
                    let first = LOCK_FIRST[self.world.min(8) as usize] as usize;
                    let e = LOCK_ENTRY[(first + self.lock as usize - 1).min(LOCK_ENTRY.len() - 1)] as usize;
                    self.lock = 0;
                    let (col, bit) = LOCK_BIT[e];
                    let col = col as usize;
                    if col < self.cols && self.cleared[col] & bit == 0 {
                        self.cleared[col] |= bit;
                        self.rebuild();
                        self.opening = Some(e);
                        self.lock_step = 1;
                    } else {
                        self.phase = MapPhase::Cleared(CLEARED_TILE_AT + 1);
                        return None;
                    }
                }
                // Handler 5 (0x08010578), from the opening's own frame.
                if self.opening.is_some() && (n + LOCK_FROM) & 3 == 0 {
                    self.lock_step += 1;
                    if self.lock_step == PUFF_STEPS {
                        self.opening = None;
                        self.lock_step = 0;
                        self.phase = MapPhase::Cleared(CLEARED_TILE_AT + 1);
                        return None;
                    }
                }
                self.phase = MapPhase::Lock(n);
                None
            }
            MapPhase::BarRise(k) => {
                let k = k + 1;
                self.phase = if k >= BAR_RISE_FRAMES {
                    self.bar_low = false;
                    MapPhase::Settle(0)
                } else {
                    MapPhase::BarRise(k)
                };
                None
            }
            MapPhase::Settle(k) => {
                let k = k + 1;
                self.phase = if k >= SETTLE_FRAMES { MapPhase::Idle } else { MapPhase::Settle(k) };
                None
            }
            MapPhase::Leaving(n) => {
                let n = n.wrapping_add(1);
                self.objects.sway();
                // 0x0800F8C8's first frame: the puff.
                if n == LEAVE_WAIT + 1 && self.leaving.is_some() {
                    self.sounds.play(sound::PUFF);
                }
                if n > LEAVE_WAIT && n & 3 == 0 {
                    self.puff_step += 1;
                    if self.puff_step == PUFF_STEPS {
                        // 0x0800F8C8: the slot is emptied, then sub-states 9 -> 0x13 as
                        // after a clear (mGBA: 9 the frame after the puff's last step).
                        if let Some(slot) = self.leaving.take() {
                            self.objects.remove(slot);
                        }
                        self.puff_step = 0;
                        // This frame is sub-state 9's.
                        self.phase = MapPhase::Cleared(AFTER_PUFF);
                        return None;
                    }
                }
                self.phase = MapPhase::Leaving(n);
                None
            }
            MapPhase::Entering(r) => {
                let r = r - IRIS_STEP;
                if r < 0 {
                    self.phase = MapPhase::Idle;
                    return self.target.take();
                }
                self.phase = MapPhase::Entering(r);
                None
            }
            MapPhase::AirshipFlight(k) => {
                let k = k + 1;
                self.phase = if self.step_flight(k) { MapPhase::Return(0) } else { MapPhase::AirshipFlight(k) };
                None
            }
            MapPhase::Scroll(k, left) => {
                let k = k + 1;
                self.objects.step_idle(self.frame);
                if k > SCROLL_WAIT {
                    self.scroll_x += if left { -SCROLL_STEP } else { SCROLL_STEP };
                }
                self.phase = if k == SCROLL_FRAMES { MapPhase::Idle } else { MapPhase::Scroll(k, left) };
                None
            }
            MapPhase::Idle => {
                self.idle(held, pressed);
                self.objects.step_idle(self.frame);
                self.objects.face_airship(self.x);
                if self.walk == 0
                    && self.target.is_none()
                    && self.phase == MapPhase::Idle
                    && let Some(left) = self.scroll_start()
                {
                    self.phase = MapPhase::Scroll(0, left);
                    return None;
                }
                // 0x08031DDC: Mario idle on the airship's cell (kind 2, any tile:
                // 0x08031D5C) boards it: 0x03003AF7 = 2, and 0x08009CC4 loads the world's
                // airship (`AIRSHIP_LEVELS`, tileset 10) after the iris, as for a spot (mGBA).
                if self.walk == 0
                    && self.target.is_none()
                    && self.objects.slots.iter().any(|o| o.kind == map_objects::AIRSHIP && (o.y, o.x) == (self.y, self.x))
                    && let Some(&(level, enemies)) = AIRSHIP_LEVELS.get(self.world as usize)
                {
                    self.target = Some(MapNode { y: self.y, x: self.x, tileset: AIRSHIP_TILESET, level, enemies });
                    self.phase = MapPhase::Entering(IRIS_START);
                    self.sounds.play_all(&sound::MAP_ENTER);
                    return None;
                }
                // 0x08031DDC: Mario standing on a walker's junction starts its battle at
                // once (map sub-state 0x16, no iris).
                if self.walk == 0
                    && self.target.is_none()
                    && let Some(slot) = self.objects.meeting(self.y, self.x, self.tile_at(self.y as i32, self.x as i32))
                {
                    if self.objects.slots[slot].kind == map_objects::WHITE_HOUSE {
                        // The white Toad House (0x08009DB4): the iris closes as for a spot,
                        // then its house (mGBA: map modes 0x12-0x16, level 0x106).
                        self.meeting = Some((slot, 0));
                        self.target = Some(MapNode {
                            y: self.y,
                            x: self.x,
                            tileset: TOAD_HOUSE_TILESET,
                            level: crate::toad_house::WHITE_HOUSE,
                            enemies: 0x8000 | (crate::toad_house::white_house_choice(self.world) as u16) << 8,
                        });
                        self.phase = MapPhase::Entering(IRIS_START);
                        self.sounds.play_all(&sound::MAP_ENTER);
                        return None;
                    }
                    if let Some(node) = self.node_here() {
                        self.meeting = Some((slot, self.objects.slots[slot].item));
                        self.sounds.play_all(&sound::MAP_ENTER);
                        return Some(node);
                    }
                }
                None
            }
        }
    }

    /// The battle with the map object Mario met was won (its chest opened): as for a
    /// cleared level, the spot is the checkpoint (0x080270B8; recorded in mGBA), and the
    /// object leaves in a puff once the map is back (`MapPhase::Leaving`).
    pub fn battle_won(&mut self) {
        if let Some((slot, _)) = self.meeting.take() {
            self.leaving = Some(slot);
            self.move_checkpoint();
        }
    }

    /// The fortress's crumble over Mario's lower OBJ (`MapPhase::Crumble`): the cell of
    /// `sma4_assets::map_crumble_path` and its y offset.
    pub fn crumble(&self) -> Option<(u32, i32)> {
        match self.phase {
            MapPhase::Crumble(n) if n <= CRUMBLE_FRAMES => {
                let c = CRUMBLE_STEP[n as usize - 1];
                Some((c as u32, CRUMBLE_DY[c as usize]))
            }
            _ => None,
        }
    }

    /// The BG palettes' flash before a lock opens (`MapPhase::Lock`): 2 or 3, the
    /// palettes 0x0813D038 / 0x0813D59C (`sma4_assets::map_flash_path`).
    pub fn flash(&self) -> Option<u8> {
        match self.phase {
            MapPhase::Lock(n) if n > LOCK_WAIT && n < LOCK_OPEN => {
                let k = FLASH_FRAMES + LOCK_WAIT - n;
                let p = FLASH[k as usize];
                (k != 0 && p != 1).then_some(p)
            }
            _ => None,
        }
    }

    /// The puff of a lock opening (0x08010578 -> 0x0800F61C): its step's cell of the map
    /// puff (as `puff`) and the lock's map position (y, x).
    pub fn lock_puff(&self) -> Option<(u32, u8, u16)> {
        let e = self.opening?;
        let x = LOCK_X[e];
        Some((self.lock_step as u32 - 1, LOCK_Y[e], (x & 0xF0) as u16 | ((x & 0xF) as u16) << 8))
    }

    /// The puff of the map object leaving (0x0800F61C), shown in sub-state 8: its
    /// `sma4_assets::map_puff_path` cell (step 0x0813A799[step]: steps 0 and 1 look alike),
    /// over Mario's cell.
    pub fn puff(&self) -> Option<u32> {
        match self.phase {
            MapPhase::Leaving(n) if n > LEAVE_WAIT && self.leaving.is_some() => {
                Some(self.puff_step.max(1) as u32 - 1)
            }
            _ => None,
        }
    }

    /// 0x080270B8: the checkpoint moves to Mario's spot; the old one is the coin spot.
    fn move_checkpoint(&mut self) {
        self.coin_spot = self.checkpoint;
        self.checkpoint = (self.y, self.x);
    }

    /// Map sub-state 0x0A after a cleared level (0x080108A4 -> 0x08032CF4): with reward
    /// kind 1 (`advance_coin::quota`) and at least `quota` coins collected in the level, the
    /// white Toad House appears on the coin spot, once per world and only while none is on
    /// the map; its jingle (sound 9) plays at sub-state 0x0A (`REWARD_AT`). (Kind 2, the coin ship 0x08032EC0, and the score's N-Spade 0x08032B2C are
    /// not ported.)
    pub fn coin_reward(&mut self, kind: u8, coins: u8, quota: u8) {
        if kind != 1 || coins < quota || self.white_house_given || self.objects.has(map_objects::WHITE_HOUSE) {
            return;
        }
        let (y, x) = self.coin_spot;
        if self.objects.add(map_objects::WHITE_HOUSE, y, x).is_some() {
            self.white_house_given = true;
            self.reward_jingle = true;
        }
    }

    /// The white Toad House's visit is over: it is gone (map sub-state 9 empties its slot,
    /// recorded in mGBA); Mario stays on its cell and nothing is cleared.
    pub fn house_visited(&mut self) {
        if let Some((slot, _)) = self.meeting.take() {
            self.objects.remove(slot);
        }
    }

    /// The map object Mario is visiting is the white Toad House.
    pub fn in_white_house(&self) -> bool {
        self.meeting.is_some_and(|(slot, _)| self.objects.slots[slot].kind == map_objects::WHITE_HOUSE)
    }

    /// The map objects as drawn.
    pub fn object_sprites(&self) -> Vec<map_objects::MapObjectSprite> {
        let hidden = self.puff().and(self.leaving);
        self.objects.sprites(self.frame, matches!(self.phase, MapPhase::ObjectsMove(_)), hidden)
    }

    /// Map sub-state 0x0E (0x0801112C), with the cooldown update of 0x0800D5B4 before it.
    fn idle(&mut self, held: Buttons, pressed: Buttons) {
        if self.walk == 0 {
            if self.cooldown != 0x18 {
                self.cooldown = self.cooldown.wrapping_add(1);
            }
            if pressed.bits() & 0x3FF == 0 {
                self.cooldown = 0xFF;
            }
            let blocked = (held.contains(Buttons::UP) && self.y == TOP) || (held.contains(Buttons::DOWN) && self.y == BOTTOM);
            if blocked {
                return;
            }
            let tile = self.tile_at(self.y as i32, self.x as i32);
            let keys = (held.bits() & 0xF0) as u8;
            // 0x0801112C: a move starting plays 0x45; one a spot not cleared undoes, 0x60.
            if !self.enterable(tile) || keys == 0 {
                if self.try_move(held, pressed) {
                    self.sounds.play_at(sound::MAP_MOVE, self.screen_x());
                }
            } else {
                // On a spot not cleared yet: only back the way Mario came.
                let i = (1..4).rev().find(|&i| DIRS[i] == keys).unwrap_or(0);
                if self.last_dir == OPPOSITE[i] {
                    if self.try_move(held, pressed) {
                        self.sounds.play_at(sound::MAP_MOVE, self.screen_x());
                    }
                } else {
                    let last = self.last_dir;
                    if self.try_move(held, pressed) {
                        if self.cloud {
                            // 0x0801112C: the cloud carries him on, and is used up.
                            self.cloud = false;
                            self.sounds.play_at(sound::MAP_MOVE, self.screen_x());
                        } else {
                            self.walk = 0;
                            self.last_dir = last;
                            self.sounds.play_at(sound::BUMP, self.screen_x());
                        }
                    } else {
                        self.last_dir = last;
                    }
                }
            }
            if self.walk == 0 {
                if pressed.contains(Buttons::A) && (ENTER.contains(&tile) || self.enterable(tile)) {
                    self.target = self.node_here();
                    if self.target.is_some() {
                        // 0x0800E1C4 (mode 1 sub-state 0x12).
                        self.phase = MapPhase::Entering(IRIS_START);
                        self.sounds.play_all(&sound::MAP_ENTER);
                    }
                }
                return;
            }
        }
        self.walk_step();
    }

    /// Whether Mario is walking (for the sprite).
    pub fn walking(&self) -> bool {
        self.walk != 0
    }
}

impl map_objects::Grid for WorldMap {
    fn tile_at(&self, y: i32, x: i32) -> u8 {
        WorldMap::tile_at(self, y, x)
    }
    fn enterable(&self, tile: u8) -> bool {
        WorldMap::enterable(self, tile)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// World 1's grid (rows 0-11), as the map init builds it.
    pub(crate) const W1: [&str; 12] = [
        "b4 b4 b4 b4 42 42 42 42 42 42 42 42 42 b4 b4 b4",
        "b4 b4 b4 b4 03 45 47 45 04 45 05 45 47 b4 b4 b4",
        "b4 b4 b4 b4 46 b4 b4 b4 46 b4 b4 b4 46 b4 b4 b4",
        "49 49 e5 45 4a b4 b4 b4 48 45 06 45 50 b4 b4 b4",
        "b4 b4 b4 b4 54 b4 b4 b4 46 b4 b4 b4 b4 b4 b4 b4",
        "b4 b4 b4 b4 48 45 67 45 e8 b4 b4 99 a2 9a b4 b4",
        "b4 b4 42 42 46 42 b4 b4 b4 99 a2 a7 c8 9d b4 b4",
        "42 42 42 53 48 53 50 45 47 b3 47 45 c9 9d b4 b4",
        "42 42 53 53 46 53 53 42 46 9d 42 42 42 9d b4 b4",
        "42 42 53 53 07 45 47 45 08 a6 a2 a2 a2 a7 b4 b4",
        "42 42 42 53 53 53 42 42 42 42 42 42 b4 42 42 b4",
        "42 42 42 42 42 42 42 42 42 42 42 42 42 42 42 42",
    ];

    pub(crate) fn world1() -> WorldMap {
        let grid = W1.iter().flat_map(|r| r.split(' ').map(|t| u8::from_str_radix(t, 16).unwrap())).collect();
        let node = |y, x, level| MapNode { y, x, tileset: 1, level, enemies: 0 };
        let nodes = vec![node(0x20, 0x40, 0x22), node(0x20, 0x80, 0x4B), node(0x40, 0xC0, 0x102)];
        // World 1's game-over mask (0x0813C12E): levels 1-1 to 1-6, the fortress and its lock.
        let mut keep = vec![0; 16];
        (keep[4], keep[6], keep[8], keep[10]) = (0x91, 0x08, 0x81, 0xA0);
        let mut m = WorldMap::new(grid, (16, 12), (0x40, 0x20), [0x03, 0x67, 0xBF, 0xE9], nodes, [17; 4])
            .with_game_over_keep(keep);
        m.show_idle();
        m
    }

    #[test]
    fn after_a_death_in_it_the_airship_flies_on_unless_anchored() {
        // Recorded in mGBA (World 1, route 0, the airship (slot 1, kind 2) at (0x80, 0xC0)
        // and the death in a level entered from there): it waits 0x2C frames, then moves a
        // step every 4 frames from frame 48 to 172, to (0xA0, 0x60); then Mario goes back.
        // Anchored, the way back starts at frame 46.
        let route = [(0xA0, 0x60), (0x20, 0x60), (0x20, 0xC0), (0xA0, 0x60), (0x20, 0x60), (0x20, 0xC0)];
        let ship = sma4_assets::MapObjectSpawn { slot: 1, kind: map_objects::AIRSHIP, y: 0x80, x: 0xC0, item: 0 };
        for anchored in [false, true] {
            let mut m = world1().with_objects(&[ship]).with_airship_routes(&[route]);
            m.anchored = anchored;
            (m.y, m.x) = (0x80, 0xC0);
            m.show(Arrival::Panel);
            run(&mut m, &[(Buttons::empty(), INTRO_FRAMES as u32)]);
            assert_eq!(m.phase, MapPhase::AirshipFlight(0));
            let mut seen = vec![];
            for k in 1..=200u32 {
                run(&mut m, &[(Buttons::empty(), 1)]);
                let o = m.objects.slots[1];
                seen.push((k, o.live_y, o.live_x));
                if !matches!(m.phase, MapPhase::AirshipFlight(_)) {
                    break;
                }
            }
            if anchored {
                assert_eq!(seen.len(), 45);
                assert_eq!((m.objects.slots[1].y, m.objects.slots[1].x), (0x80, 0xC0));
                continue;
            }
            assert_eq!(seen[46], (47, 0x80, 0xC0));
            assert_eq!(seen[47], (48, 0x81, 0xBD));
            assert_eq!(seen[51], (52, 0x82, 0xBA));
            assert_eq!(*seen.last().unwrap(), (172, 0xA0, 0x60));
            assert_eq!((m.objects.slots[1].y, m.objects.slots[1].x), (0xA0, 0x60));
            assert_eq!(m.phase, MapPhase::Return(0));
        }
    }

    #[test]
    fn standing_near_the_edge_scrolls_a_wide_map_128_px() {
        // Recorded in mGBA (World 2, view x 0): Mario's sprite at screen x 0xD0 starts the
        // scroll; 7 frames of 0x03003CA5, then 2 px a frame for 64 frames.
        let grid = vec![0x45; 32 * 12];
        let mut m = WorldMap::new(grid, (32, 12), (0xA0, 0x20), [0x03, 0x67, 0xBF, 0xE9], vec![], [17; 4])
            .with_origin((0, -9))
            .with_world(1);
        m.show_idle();
        m.x = 0xC0;
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Idle, "screen x 0xC0: no scroll");
        m.x = 0xD0;
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Scroll(0, false));
        let mut seen = vec![];
        for _ in 0..71 {
            run(&mut m, &[(Buttons::RIGHT, 1)]);
            seen.push(m.scroll_x);
        }
        assert_eq!(&seen[..8], &[0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!((m.scroll_x, m.phase, m.x), (0x80, MapPhase::Idle, 0xD0), "no walking meanwhile");
        // World 2's view stops at x 0x100 (0x0813A4E3[1] = 0x20 columns).
        m.x = 0x150;
        run(&mut m, &[(Buttons::empty(), 1)]);
        run(&mut m, &[(Buttons::empty(), 71)]);
        assert_eq!(m.scroll_x, 0x100);
        m.x = 0x1D0;
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Idle, "at the end");
        // Back left at screen x 0x20.
        m.x = 0x100 + 0x20;
        run(&mut m, &[(Buttons::empty(), 72)]);
        assert_eq!(m.scroll_x, 0x80);
    }

    /// Runs a script like the probe's: (keys, frames), keys pressed on the first frame.
    fn run(m: &mut WorldMap, script: &[(Buttons, u32)]) -> Option<MapNode> {
        let mut held = Buttons::empty();
        let mut entered = None;
        for &(keys, n) in script {
            for _ in 0..n {
                let pressed = keys & !held;
                held = keys;
                entered = entered.or(m.step(held, pressed));
            }
        }
        entered
    }

    #[test]
    fn a_cleared_fortress_crumbles_then_its_lock_opens() {
        // Recorded in mGBA after World 2's fortress (the frame after each step, 0 the map's
        // set-up frame): the crumble over Mario after frames 15-39 (0x03003850 1-0x19, the
        // rubble from 24), sub-state 9 after 39, the flash after 42-84, the lock open and
        // its puff after 86-99 (steps 1-4 from 86, 88, 92, 96), 0x0A after 100, 0x0B after
        // 101-114, the objects' move from 115. Here World 1's: the fortress at (5, 6), the
        // lock (0x0813A994[0], 0x0813A9A5[0]) at row 4, column 4.
        let mut m = world1();
        (m.y, m.x) = (0x60, 0x60);
        m.clear_here_later();
        m.lock = 1;
        m.show(Arrival::Walk);
        let mut seen = vec![];
        for f in 1..=115u32 {
            m.step(Buttons::empty(), Buttons::empty());
            seen.push((f, m.phase, m.crumble(), m.flash(), m.lock_puff().map(|p| p.0), m.tile(6, 5), m.tile(4, 4)));
            let ids = m.sounds.take();
            assert_eq!(ids.contains(&sound::MAP_CRUMBLE), f == 24, "frame {f}");
            assert_eq!(ids.contains(&sound::LOCK_OPEN), f == 86, "frame {f}");
            assert!(!ids.contains(&sound::PUFF), "no card flip");
        }
        let at = |f: u32| seen[f as usize - 1];
        assert_eq!(at(14).2, None);
        assert_eq!(at(15).2, Some((0, 0)));
        assert_eq!(at(20).2, Some((1, 0)));
        assert_eq!(at(30).2, Some((3, -2)));
        assert_eq!(at(39).2, Some((4, -4)));
        assert_eq!(at(40).2, None);
        assert_eq!((at(23).5, at(24).5), (0x67, 0x60), "rubble from frame 24");
        assert_eq!(at(41).1, MapPhase::Lock(1));
        assert_eq!((at(41).3, at(42).3, at(45).3, at(54).3, at(84).3, at(85).3), (None, Some(2), Some(3), None, Some(2), None));
        assert_eq!((at(85).6, at(86).6), (0x54, 0x46), "the lock opens on frame 86");
        let puff: Vec<_> = (85..=100).map(|f| at(f).4).collect();
        assert_eq!(puff, [None, Some(0), Some(0), Some(1), Some(1), Some(1), Some(1), Some(2), Some(2), Some(2), Some(2), Some(3), Some(3), Some(3), Some(3), None]);
        assert_eq!(at(100).1, MapPhase::Cleared(CLEARED_TILE_AT + 1));
        assert_eq!(at(114).1, MapPhase::Cleared(CLEARED_FRAMES - 1));
        assert_eq!(at(115).1, MapPhase::ObjectsMove(false));
        assert_eq!(m.lock, 0);
        // Again with the lock open already: the flash, no puff.
        let mut m = world1();
        m.cleared[4] |= 0x10;
        m.rebuild();
        (m.y, m.x) = (0x60, 0x60);
        m.clear_here_later();
        m.lock = 1;
        m.show(Arrival::Walk);
        let mut end = 0;
        for f in 1..=100u32 {
            m.step(Buttons::empty(), Buttons::empty());
            assert_eq!(m.lock_puff(), None);
            if end == 0 && m.phase == MapPhase::Cleared(CLEARED_TILE_AT + 1) && f > 40 {
                end = f;
            }
        }
        assert_eq!(end, 86);
    }

    #[test]
    fn a_press_walks_two_cells_in_16_frames() {
        let mut m = world1();
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 1)]);
        assert_eq!((m.x, m.walk), (0x22, 0x1E), "first step on the press frame");
        run(&mut m, &[(Buttons::RIGHT, 15)]);
        assert_eq!((m.y, m.x, m.walk), (0x40, 0x40, 0));
        // Ground to the right: no move.
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 20)]);
        assert_eq!(m.x, 0x40);
    }

    #[test]
    fn holding_the_pad_stops_at_the_next_spot() {
        let mut m = world1();
        m.clear_here();
        (m.y, m.x) = (0x20, 0x40);
        m.clear_here();
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 80)]);
        assert_eq!(m.x, 0x60, "one move per press");
    }

    #[test]
    fn on_an_uncleared_panel_only_back_the_way_he_came() {
        let mut m = world1();
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 20), (Buttons::empty(), 1), (Buttons::UP, 20)]);
        assert_eq!((m.y, m.x), (0x20, 0x40), "on panel 1");
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 20)]);
        assert_eq!((m.y, m.x), (0x20, 0x40), "can't pass it");
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::DOWN, 20)]);
        assert_eq!((m.y, m.x), (0x40, 0x40), "back down");
    }

    #[test]
    fn cleared_panels_turn_into_done_tiles_and_open_the_way() {
        let mut m = world1();
        (m.y, m.x) = (0x20, 0x40);
        m.clear_here();
        assert_eq!(m.tile_at(0x20, 0x40), DONE_PANEL);
        run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 20)]);
        assert_eq!(m.x, 0x60);
        // Panel 5 on the last row shares bit 0 with row 8.
        (m.y, m.x) = (0xA0, 0x40);
        m.clear_here();
        assert_eq!(m.tile(4, 9), DONE_PANEL);
        assert_eq!(m.tile(4, 8), 0x46);
        // Toad house and fortress.
        (m.y, m.x) = (0x40, 0xC0);
        m.clear_here();
        assert_eq!(m.tile(12, 3), DONE_HOUSE);
        (m.y, m.x) = (0x60, 0x60);
        m.clear_here();
        assert_eq!(m.tile(6, 5), 0x60);
    }

    #[test]
    fn walking_onto_the_flown_airship_boards_it_after_the_iris() {
        // mGBA: the airship (kind 2) put on the cell right of START; Right, and once Mario
        // stands there the iris closes and level 0x205 (list 0xEF, tileset 10) starts.
        let ship = sma4_assets::MapObjectSpawn { slot: 1, kind: map_objects::AIRSHIP, y: 0x40, x: 0x40, item: 0 };
        let mut m = world1().with_objects(&[ship]);
        let entered = run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 20), (Buttons::empty(), 1)]);
        assert!(entered.is_none());
        assert_eq!((m.y, m.x), (0x40, 0x40));
        assert!(matches!(m.phase, MapPhase::Entering(_)), "the iris closes");
        let mut frames = 0;
        let node = loop {
            frames += 1;
            assert!(frames < 200);
            if let Some(n) = m.step(Buttons::empty(), Buttons::empty()) {
                break n;
            }
        };
        assert_eq!((node.level, node.enemies, node.tileset), (0x205, 0xEF, AIRSHIP_TILESET));
        assert!(m.meeting.is_none(), "no battle");
    }

    #[test]
    fn a_on_a_panel_closes_the_iris_then_enters_its_level() {
        let mut m = world1();
        let entered = run(&mut m, &[
            (Buttons::empty(), 1),
            (Buttons::RIGHT, 20),
            (Buttons::empty(), 1),
            (Buttons::UP, 20),
            (Buttons::A, 1),
        ]);
        assert!(entered.is_none());
        assert_eq!(m.phase, MapPhase::Entering(IRIS_START));
        let mut frames = 0;
        let node = loop {
            frames += 1;
            if let Some(n) = m.step(Buttons::empty(), Buttons::empty()) {
                break n;
            }
        };
        assert_eq!(node.level, 0x22);
        assert_eq!(frames, 43, "0xFF down by 6 until below 0");
        // Not on a path tile.
        let mut m = world1();
        (m.y, m.x) = (0x40, 0x40);
        run(&mut m, &[(Buttons::A, 1)]);
        assert_eq!(m.phase, MapPhase::Idle);
    }

    #[test]
    fn intro_lasts_183_frames() {
        let mut m = world1();
        m.show(Arrival::Panel);
        run(&mut m, &[(Buttons::empty(), 182)]);
        assert!(matches!(m.phase, MapPhase::Intro(1)));
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Return(0));
    }

    #[test]
    fn walking_onto_the_hammer_bro_starts_its_battle() {
        // As set up in mGBA: the Hammer Bro (slot 2, item 9) moved onto the junction right
        // of START; walking right onto it loads that cell's level (0x4E) at once.
        let mut m = world1();
        m.nodes.push(MapNode { y: 0x40, x: 0x40, tileset: 3, level: 0x4E, enemies: 0x61 });
        m = m.with_objects(&[sma4_assets::MapObjectSpawn { slot: 2, kind: map_objects::HAMMER_BRO, y: 0x40, x: 0x40, item: 9 }]);
        m.show_idle();
        let node = run(&mut m, &[(Buttons::empty(), 1), (Buttons::RIGHT, 1), (Buttons::empty(), 20)]).expect("a battle");
        assert_eq!((node.level, node.enemies), (0x4E, 0x61));
        assert_eq!(m.meeting, Some((2, 9)));
        assert_eq!(m.phase, MapPhase::Idle, "no iris");
        // Won: the junction is the checkpoint, and the Bro leaves in a puff once the map
        // is back.
        m.battle_won();
        assert_eq!(m.checkpoint, (0x40, 0x40));
        (m.y, m.x) = (0x40, 0x40);
        m.show(Arrival::Walk);
        assert_eq!(m.phase, MapPhase::Leaving(0));
        // Recorded in mGBA (a won battle, map frame counter 0x03003AE8 from 0 at the set-up):
        // sub-state 7 on frames 1-14 with the Bro drawn and Mario's lower OBJ the card (from
        // frame 2); sub-state 8 shows the puff from 15 (tiles 0x16 / 0x16 / 0x18 / 0x1A /
        // 0x1C as 0x03003AF8 steps on multiples of 4), the Bro gone; at 32 the slot is empty
        // (sub-state 9).
        let shown = |m: &WorldMap| (m.puff(), m.card(), m.object_sprites().len());
        for n in 1..=31u8 {
            // Input waits.
            run(&mut m, &[(Buttons::RIGHT, 1)]);
            assert_eq!((m.y, m.x), (0x40, 0x40));
            let want = match n {
                1 => (None, Some(None), 1),
                2..=14 => (None, Some(Some(0)), 1),
                15..=19 => (Some(0), None, 0),
                20..=23 => (Some(1), None, 0),
                24..=27 => (Some(2), None, 0),
                _ => (Some(3), None, 0),
            };
            assert_eq!(shown(&m), want, "frame {n}");
            assert!(m.mario_hidden());
            assert_eq!(m.objects.slots[2].kind, map_objects::HAMMER_BRO);
        }
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.objects.slots[2].kind, 0);
        assert_eq!(m.phase, MapPhase::Cleared(AFTER_PUFF));
        // Then as after a clear (mGBA, the sub-state after each frame): 0x0B 34-47 with the
        // card, the objects' move (none left) 48, 0x12 49-60 (Mario back from 51), 0x13
        // 61-92, input from 93.
        for n in 33..=92u8 {
            run(&mut m, &[(Buttons::RIGHT, 1)]);
            assert_eq!((m.y, m.x), (0x40, 0x40), "frame {n}");
            match n {
                34..=47 => assert_eq!(m.card(), Some(Some(0)), "frame {n}"),
                48 => assert_eq!(m.phase, MapPhase::ObjectsMove(false)),
                49 => assert_eq!((m.phase, m.bar_lowered(), m.card()), (MapPhase::BarRise(0), BAR_LOWERED, Some(Some(0)))),
                50 => assert_eq!(m.bar_lowered(), BAR_LOWERED - 2),
                51 => assert!(!m.mario_hidden()),
                61 => assert_eq!((m.phase, m.bar_lowered()), (MapPhase::Settle(0), 0)),
                _ => {}
            }
        }
        assert_eq!(m.phase, MapPhase::Settle(SETTLE_FRAMES - 1));
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Idle);
    }

    #[test]
    fn a_clear_flips_the_card_then_the_bar_comes_up_and_input_waits_147_frames() {
        // Recorded in mGBA after World 1-1 (frames from the map's set-up): the card from 2,
        // its flip 16-24 (0x56, 0x58 x4, 0x56 x4), the panel done at 24, nothing at 25,
        // the card again 26-104 (the objects' move 40-102 with the Hammer Bro), Mario from
        // 105, BG0 rising 103-114, input at 147. Without map objects the move takes frame
        // 40 only, so everything after it comes 62 frames sooner.
        let late = |t: u32| t - 62;
        let mut m = world1();
        (m.y, m.x) = (0x20, 0x40);
        m.clear_here_later();
        m.show(Arrival::Walk);
        assert_eq!((m.phase, m.bar_lowered()), (MapPhase::Cleared(0), BAR_LOWERED));
        let mut idle = None;
        for t in 1..=150u32 {
            run(&mut m, &[(Buttons::empty(), 1)]);
            if idle.is_none() && m.phase == MapPhase::Idle {
                idle = Some(t);
            }
            let want = match t {
                16 | 21..=24 => Some(Some(1)),
                17..=20 => Some(Some(2)),
                0..=1 | 25 => Some(None),
                _ if t >= 2 && t < late(105) => Some(Some(0)),
                _ => None,
            };
            if t < late(147) {
                assert_eq!(m.card(), want, "frame {t}");
            }
            assert_eq!(m.tile(4, 1) == DONE_PANEL, t >= 24, "frame {t}");
            if t <= late(103) {
                assert_eq!(m.bar_lowered(), BAR_LOWERED, "frame {t}");
            } else if t >= late(115) {
                assert_eq!(m.bar_lowered(), 0, "frame {t}");
            }
        }
        assert_eq!(idle, Some(late(147)), "0x0E after frame 147");
    }

    #[test]
    fn after_a_lost_life_mario_goes_back_to_the_checkpoint() {
        // Recorded in mGBA: dying in 1-1 (0x20, 0x40) slides Mario back to START (0x40,
        // 0x20) in 0x20 frames (sub-state 3), then the objects move (0x0C).
        let mut m = world1();
        (m.y, m.x) = (0x20, 0x40);
        m.show(Arrival::Panel);
        run(&mut m, &[(Buttons::empty(), INTRO_FRAMES as u32)]);
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!((m.y, m.x), (0x21, 0x3F));
        run(&mut m, &[(Buttons::empty(), RETURN_FRAMES as u32 - 1)]);
        assert_eq!((m.y, m.x), (0x40, 0x20));
        assert_eq!(m.phase, MapPhase::ObjectsMove(false));
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::BarRise(0), "no objects: the move is over at once");
        // Then BG0 comes up (0x12, 12 frames) and 0x13 waits 32 (mGBA: 97-108, 109-140).
        run(&mut m, &[(Buttons::empty(), (BAR_RISE_FRAMES + SETTLE_FRAMES) as u32 - 1)]);
        assert_eq!(m.phase, MapPhase::Settle(SETTLE_FRAMES - 1));
        run(&mut m, &[(Buttons::empty(), 1)]);
        assert_eq!(m.phase, MapPhase::Idle);
    }

    #[test]
    fn tiles_animate_every_17_frames() {
        let mut m = world1();
        let mut seen = Vec::new();
        for _ in 0..70 {
            m.step(Buttons::empty(), Buttons::empty());
            seen.push(m.anim_frame);
        }
        assert_eq!(seen[15], 0);
        assert_eq!(seen[16], 1);
        assert_eq!(seen[33], 2);
    }

    #[test]
    fn clearing_a_level_moves_the_checkpoint_and_game_over_flies_back_to_it() {
        let mut m = world1();
        assert_eq!(m.checkpoint, (0x40, 0x20), "START");
        (m.y, m.x) = (0x20, 0x40);
        m.clear_here();
        assert_eq!(m.checkpoint, (0x20, 0x40), "1-1 cleared");
        m.clear_cell(12, 3);
        m.clear_cell(8, 5);
        (m.y, m.x) = (0x20, 0x80);
        m.game_over();
        assert_eq!(m.tile(12, 3), 0x40, "the old tiles stay until the map is set up again");
        let path: Vec<(u8, u16)> = (1..=FLY_FRAMES).map(|k| {
            m.fly(k);
            (m.y, m.x)
        }).collect();
        assert_eq!(path[0], (0x20, 0x7E), "64 px in 32 steps of 2");
        assert_eq!(path[31], (0x20, 0x40));
        m.continue_game();
        assert_eq!((m.y, m.x), (0x20, 0x40));
        assert_eq!(m.tile(4, 1), 0x00, "1-1 stays cleared");
        assert_eq!((m.tile(12, 3), m.tile(8, 5)), (0x50, 0xE8), "Toad house and spade come back");
        m.reset();
        assert_eq!(m.checkpoint, (0x40, 0x20));
    }

    /// Recorded in mGBA (quota met, map sub-state 0x0A): map object 10 in slot 6 on the
    /// checkpoint from before the clear (0x030037A1-3), once per world (0x03002CDA); Mario
    /// stepping on it enters it after the iris (level 0x106), and after the visit its slot
    /// is empty.
    #[test]
    fn a_met_coin_quota_leaves_the_white_house_on_the_old_checkpoint() {
        use crate::map_objects::WHITE_HOUSE;
        let mut m = world1();
        (m.y, m.x) = (0x20, 0x40);
        m.clear_here();
        (m.y, m.x) = (0x20, 0x80);
        m.clear_here();
        assert_eq!((m.checkpoint, m.coin_spot), ((0x20, 0x80), (0x20, 0x40)));
        m.coin_reward(1, 43, 44);
        m.coin_reward(2, 44, 44);
        assert!(!m.objects.has(WHITE_HOUSE), "short of the quota, or the other kind");
        m.coin_reward(1, 44, 44);
        let o = m.objects.slots[6];
        assert_eq!((o.kind, o.y, o.x), (WHITE_HOUSE, 0x20, 0x40));
        // Its jingle at sub-state 0x0A of the return, once.
        m.phase = MapPhase::Cleared(0);
        m.sounds.take();
        let mut at = Vec::new();
        for t in 1..=CLEARED_FRAMES {
            m.step(Buttons::empty(), Buttons::empty());
            if m.sounds.take().contains(&sound::COIN_REWARD) {
                at.push(t);
            }
        }
        assert_eq!(at, [REWARD_AT]);
        m.objects.remove(6);
        m.coin_reward(1, 50, 44);
        assert!(!m.objects.has(WHITE_HOUSE), "once per world");
        m.white_house_given = false;
        m.coin_reward(1, 44, 44);
        m.show_idle();
        let s = m.object_sprites();
        assert!(s.iter().any(|s| s.kind == WHITE_HOUSE && !s.flip), "drawn, never flipped");
        let entered = run(&mut m, &[(Buttons::empty(), 1), (Buttons::LEFT, 20), (Buttons::empty(), 1), (Buttons::LEFT, 20)]);
        assert_eq!(entered, None);
        assert_eq!((m.y, m.x), (0x20, 0x40));
        assert!(matches!(m.phase, MapPhase::Entering(_)), "the iris closes");
        assert!(m.in_white_house());
        let node = run(&mut m, &[(Buttons::empty(), 60)]).expect("the house");
        assert_eq!((node.level, node.tileset, node.enemies), (0x106, 7, 0x8200));
        m.house_visited();
        assert!(!m.objects.has(WHITE_HOUSE));
        assert_eq!(m.tile(4, 1), DONE_PANEL, "1-1's spot stays as it was");
    }

    #[test]
    fn the_flight_rounds_like_the_rom() {
        let mut m = world1();
        (m.y, m.x) = (0xA0, 0xC0);
        m.game_over();
        m.fly(1);
        // y 0xA0 -> 0x40: -0x60 = 3 px a frame; x 0xC0 -> 0x20: -0xA0 = 5 px a frame.
        assert_eq!((m.y, m.x), (0x9D, 0xBB));
        m.checkpoint = (0x40, 0x23);
        m.fly(1);
        assert_eq!(m.x, 0xBB, "-0x9D / 32 = -4.9: the borrow rounds down");
        m.fly(FLY_FRAMES);
        assert_eq!((m.y, m.x), (0x40, 0x23));
    }

    #[test]
    fn a_world_start_closes_the_panel_then_the_stars_bring_mario_in() {
        let mut m = world1().with_origin((0, -9));
        m.show(Arrival::World);
        assert_eq!(m.sprite_pos(), (0x20, 0x27), "the ROM's OAM for Mario on START");
        let full = m.panel_window();
        let mut first_star = None;
        let mut mario_at = None;
        for f in 0..INTRO_FRAMES {
            m.step(Buttons::empty(), Buttons::empty());
            if f < PANEL_CLOSE {
                assert_eq!(m.panel_window(), full, "frame {f}");
            }
            if f == PANEL_CLOSE + 7 {
                assert_eq!(m.panel_window(), None, "closed");
            }
            if first_star.is_none() && m.stars.as_ref().is_some_and(|s| s.stars().next().is_some()) {
                first_star = Some(f);
            }
            if mario_at.is_none() && !m.mario_hidden() {
                mario_at = Some(f);
            }
        }
        assert_eq!((first_star, mario_at), (Some(136), Some(181)));
        assert_eq!(m.phase, MapPhase::Idle);

        // After a lost life: the panel only, Mario on his spot.
        m.show(Arrival::Panel);
        assert!(!m.mario_hidden());
        for _ in 0..INTRO_FRAMES {
            m.step(Buttons::empty(), Buttons::empty());
            assert!(m.stars.is_none());
        }
    }
}
