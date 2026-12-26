//! Hit blocks and the items they release, reimplemented from the ROM's routines
//! (see docs/re-notes.md, "Blocks and items"):
//!
//! * head hit -> behaviour (0x0809FC1C, handlers at 0x0817310C) -> hit result
//! * bump-block object, type 6 (init 0x08084EB8, main 0x08084FBC): 10-frame bounce,
//!   spawns the item on its first frame, writes the final tile on its last
//! * growth item, object type 0x0D (init 0x0804E480, main 0x0804EA38): waits, rises out of
//!   the block, then walks away from the player and turns at walls
//! * Super Leaf, object type 0x1E (init 0x0804E5A0, main 0x0804EBE4): pops up, then sways
//!   down like a pendulum, ignoring the terrain

use sma4_assets::TileKind;

use crate::level::{Level, TILE_PX};
use crate::obj::ObjSprite;
use crate::enemies::NO_SLOT;
use crate::player::{Form, HITBOX_W, Player, SUB};

/// Metatile left in the cell while the block bounces: solid, drawn by the bump sprite.
const BUMP_PLACEHOLDER: u16 = 0xF3;
const BUMP_FRAMES: u8 = 10;

/// Object type of the growth item spawned for hit result 5.
pub const GROWTH_ITEM: u16 = 0x0D;
/// Object type of the Super Leaf (hit result 3: a big player hits the block).
pub const LEAF: u16 = 0x1E;
/// Fire Flower (hit result 2, init 0x0804E548, main 0x0804EB00): rises out of the block
/// and stays put (its speed is cleared while it is not falling).
pub const FIRE_FLOWER: u16 = 0x19;
/// Starman (hit result 4, init 0x0804E4E0, main 0x0804E984): rises out of the block, then
/// bounces along away from the player.
pub const STAR: u16 = 0x0C;
/// 1-Up mushroom (hit result 7, init 0x0804E480, main 0x0804E800): moves like the growth
/// item; touched, a 1-UP.
pub const ONE_UP: u16 = 0x0B;
/// The P-switch a P-switch brick puts on top of itself (tile change 0x12 -> 0x0813AA00[0x11])
/// and the flattened one it becomes when stood on (tile change 9).
pub const PSWITCH: u16 = 0xF2;
/// The grab block's cell (probe code 0x32, 0x0809A450) and the tile change pulling it
/// out leaves (2, 0x080A1D28).
pub const GRAB_BLOCK_TILE: u16 = 0x32;
pub const GRAB_BLOCK_TILE_CHANGE: usize = 2;
const PSWITCH_TILE_CHANGE: usize = 0x12;
pub const PSWITCH_PRESSED_TILE_CHANGE: usize = 9;
/// Starman speeds (1/16 px per frame): across 0x10 away from the player (0x0804E0F4); out
/// of a block hit from below it jumps at 0xC8 (-0x38), and every landing 0xC0 (-0x40).
/// The ROM moves by the speed before its gravity, the port after: both are stored 3 lower
/// (checked in mGBA: the landing frame snaps without moving, the next moves 4 px up).
const STAR_SPEED: i32 = 0x10 * 16;
const STAR_LAUNCH: i32 = -0x38 * 16 - ITEM_GRAVITY;
const STAR_BOUNCE: i32 = -0x40 * 16 - ITEM_GRAVITY;
/// Flower and star can't be taken for 0x10 frames (+0x24).
const ITEM_GRACE: u8 = 0x10;

// Leaf (speeds in 1/16 px per frame). A head hit sets 0x03003CFB = 1, so it starts at
// 0x0816E3A4[1] = -32 and rises while the speed climbs by 1 per frame to 0. Then it
// sways: horizontal speed changes by 0x0816E3AC[dir] = +/-2 per frame until it reaches
// 0x0816E3AE[dir] = +/-32, where dir flips; vertical speed is 0x0816E3B0[dir + (vx < 0)]
// + 6 = 16 / -4 / 14. The player can't take it for its first 16 frames (+0x24).
const LEAF_POP: i32 = -32;
const LEAF_SWAY_ACCEL: [i32; 2] = [2, -2];
const LEAF_SWAY_MAX: [i32; 2] = [32, -32];
const LEAF_SWAY_FALL: [i32; 3] = [16, -4, 14];
const LEAF_GRACE: u8 = 0x10;
/// Out of a note block stood on (0x03003CFB = 0, 0x0804E5A0): 0x0C (1/256 px) lower, speed
/// 0x0816E3A4[0] = 4 and +0x23 = 0x0816E3A8[0] = 8, so it pops down for 7 frames; from
/// below +0x23 = 0xFF and the speed reaching 0 ends the pop.
const LEAF_DROP: i32 = 4;
const LEAF_DROP_SUB: i32 = 0x0C;
const LEAF_POP_SUB: i32 = -0x0D;
const LEAF_DROP_TIME: u8 = 8;
const LEAF_POP_TIME: u8 = 0xFF;
/// Out of a note block stood on (0x03003CFB = 0, 0x0804E480 / 0x0804E548 / 0x0804E4E0) the
/// mushroom, the flower and the star skip the rise: speed y 0x10 (down) from the cell
/// itself, falling through their own block. The ROM moves before its gravity, the port
/// after, so the port starts 3 lower.
const DROP_VY: i32 = 0x10 * 16 - ITEM_GRAVITY;

// Item timings from 0x0804E118: emerge timer starts at 0x3D, rising begins below 0x2D and
// moves 1 px every 3 frames (sub-counter reloads with 2).
const EMERGE_FRAMES: u8 = 0x3D;
/// 0x0804A0C4's fall-out line: y 0x20000 (1/256 px).
const ITEM_GONE_Y: i32 = 0x20000;
const RISE_BELOW: u8 = 0x2D;
const RISE_EVERY: u8 = 3;
/// Horizontal speed byte 0x10 (1/16 px per frame) = 1 px per frame.
const ITEM_SPEED: i32 = 0x10 * 16;
// Shared object gravity (0x08049EC0): speed byte += 0x08169D9E[0] = 3 each frame, capped
// at 0x08169D9C[0] = 64 while falling (1/16 px per frame; water uses 1 and 16, not ported).
const ITEM_GRAVITY: i32 = 3 * 16;
const ITEM_MAX_FALL: i32 = 64 * 16;
const ITEM_SIZE: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bump {
    pub tx: i32,
    pub ty: i32,
    /// Counts down from 10 to 1, like the ROM's per-slot timer at 0x03003CC0.
    pub timer: u8,
    /// Upward displacement of the bouncing block, 1/256 px.
    pub lift: i32,
    /// Displacement across of a block bumped sideways, and its speed (+0x10), 1/256 px.
    pub shift: i32,
    speed: i32,
    pub result: u8,
    /// Metatile the cell turns into when the bounce ends.
    pub final_metatile: u16,
    /// Hit from above (stood on): the block dips first and carries the player.
    pub from: HitFrom,
    /// A was pressed during a bounce from above: the launch is higher (+0x24).
    pub high: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemPhase {
    /// Inside the block; `timer` counts down from `EMERGE_FRAMES`.
    Emerging { timer: u8, sub: u8 },
    Walking,
    /// Leaf popping up out of the block (down, out of a note block stood on); `timer` is
    /// +0x23.
    Popping { timer: u8 },
    /// Mushroom dropping out of a note block stood on: no speed across until it lands
    /// (0x0804EA38), then it walks `dir`.
    Dropping { dir: i32 },
    /// Leaf swaying down; `dir` is the current swing (0 right, 1 left).
    Swaying { dir: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub kind: u16,
    /// Top-left, 1/256 px.
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
    pub phase: ItemPhase,
    /// Frames left before the player can take it.
    pub grace: u8,
    /// Its object slot (0x03007848 + 0x70 each), shared with the list's enemies
    /// (`enemies::NO_SLOT` until the game gives it one, `Game::slot_items`).
    pub slot: u8,
    /// The floor probe found ground last frame (+0x13 bit 2).
    pub grounded: bool,
}

impl Item {
    pub fn px(&self) -> (i32, i32) {
        (self.x.div_euclid(SUB), self.y.div_euclid(SUB))
    }
}

/// Coin that pops out of a hit coin block (slots at 0x03007848 + 0x8AC..0x8DC; init
/// 0x0808A62C, update 0x0808A974): starts 24 px above the block moving up 4 px/frame, the
/// speed grows by 1 every 4 frames and, once it is 4, on the next even counter too
/// (0x0808A974: `(+0xC & 0x1FF00) == 0x400`); going from 4 to 5 ends the spin (33 frames:
/// up 36 px, ends 4 px above its start). That frame 0x080934B4 starts the 100-points popup
/// and the slot stays as the follow-up (speed 5, 0x0808A6DC): a 16x16 OBJ at the coin's
/// last place for 16 frames. `x` is the ROM's x - 4 (the block's column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoinPop {
    /// Top-left in pixels (16x16 box over the block's column).
    pub x: i32,
    pub y: i32,
    /// Pixels per frame, negative = up.
    pub vy: i8,
    counter: u8,
    /// The follow-up's counter (+0xE from 0 at the spin's end), the one drawn this frame.
    pub follow_up: Option<u8>,
}

/// What one frame of a coin pop did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoinPopStep {
    /// The spin ended this frame: 0x080934B4's popup.
    pub popup: bool,
    /// The slot is still in use (0x0808A6D4 clears +0xC otherwise).
    pub alive: bool,
}

const COIN_ABOVE_PROBE: i32 = 0x18;
/// 0x080934B4: the popup's type (100 points) and its screen y range.
pub const COIN_POPUP: u8 = 5;
pub const COIN_POPUP_Y: (i32, i32) = (5, 0x98);
/// 0x0808A6DC: the follow-up's tiles 0x081709C6[counter & 0xF] (16x16, palette 0,
/// priority 1, at the ROM's x - 4: this x).
const FOLLOW_UP_TILES: [u16; 16] = [
    0x210, 0x210, 0x210, 0x210, 0x212, 0x212, 0x212, 0x212, 0x214, 0x214, 0x214, 0x214, 0x214, 0x214,
    0x214, 0x214,
];
/// 0x0808A974: a slot whose screen x low byte (the ROM's x, this x + 4) is 0xF8 or more
/// is freed.
const OFF_SCREEN_X: i32 = 0xF8;
const ROM_X: i32 = 4;

impl CoinPop {
    /// 0x0808A62C: at the block's column (0x080A03A8: probe x | 4, drawn from x - 4 here)
    /// and 0x18 px above the probe's y (0x03003AE0:AE1): a head hit's is the head's line
    /// at the hit, inside the block (mGBA, 1-1: 0x16D under a block from 0x160), so the
    /// coin starts lower the faster the head came up.
    pub fn new(tx: i32, probe_y: i32) -> Self {
        Self { x: tx * TILE_PX, y: probe_y - COIN_ABOVE_PROBE, vy: -4, counter: 1, follow_up: None }
    }

    /// A sliding shell's hit (0x08042FF0): its probe is the wall cell's top (0x08045FE4
    /// aligns it), so from the block's top.
    pub fn at_block(tx: i32, ty: i32) -> Self {
        Self::new(tx, ty * TILE_PX)
    }

    /// Spin frame 0..3 (draw routine 0x0808A7F8: counter >> 2 & 3).
    pub fn frame(&self) -> usize {
        ((self.counter >> 2) & 3) as usize
    }

    /// Still spinning (drawn by 0x0808A7F8, not the follow-up).
    pub fn spinning(&self) -> bool {
        self.follow_up.is_none()
    }

    /// One frame of 0x0808A974 with the objects' camera x.
    pub fn step(&mut self, camera_x: i32) -> CoinPopStep {
        let mut popup = false;
        match &mut self.follow_up {
            // 0x0808A6DC counts after its draw and frees the slot at 16.
            Some(n) => {
                *n += 1;
                if *n >= FOLLOW_UP_TILES.len() as u8 {
                    return CoinPopStep { popup, alive: false };
                }
            }
            None => {
                self.counter = self.counter.wrapping_add(1);
                self.y += self.vy as i32;
                if (self.vy == 4 && self.counter & 1 == 0) || self.counter & 3 == 0 {
                    let old = self.vy;
                    self.vy += 1;
                    if old == 4 {
                        self.counter = 0;
                        self.follow_up = Some(0);
                        popup = true;
                    }
                }
            }
        }
        let alive = ((self.x + ROM_X - camera_x) & 0xFF) < OFF_SCREEN_X;
        CoinPopStep { popup, alive }
    }

    /// 0x080934B4: the popup at the ROM's x - 4 (this x) and y, its screen y kept within
    /// `COIN_POPUP_Y`.
    pub fn popup_at(&self, camera_y: i32) -> (i32, i32) {
        let sy = (self.y - camera_y) as i16 as i32;
        (self.x, camera_y + sy.clamp(COIN_POPUP_Y.0, COIN_POPUP_Y.1))
    }

    /// 0x0808A6DC's OAM entry for the follow-up; none while spinning or below the screen
    /// (screen y + 0x10 above 0xBF: y 0xC0).
    pub fn follow_up_sprite(&self, camera: (i32, i32)) -> Option<ObjSprite> {
        let n = self.follow_up?;
        let sy = self.y - camera.1;
        if ((sy + 0x10) as u16) > 0xBF {
            return None;
        }
        let x = (self.x - camera.0) & 0x1FF;
        Some(ObjSprite {
            x: if x >= 0x100 { x - 0x200 } else { x },
            y: if (sy & 0xFF) >= 0xC0 { (sy & 0xFF) - 0x100 } else { sy & 0xFF },
            tile: FOLLOW_UP_TILES[n as usize],
            size: 1,
            prio: 1,
            ..Default::default()
        })
    }
}

/// What a hit on a block produced, for counters and sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitOutcome {
    Nothing,
    Coin,
    Item,
    /// A brick broke (0x080A0024: sound 0x5D, 10 points, debris); no bump. `coin`: a coin
    /// sitting on it was knocked out too.
    Broken { coin: bool },
    /// An invisible 1-Up block (behaviour 9, 0x080A0214): it stays used for the rest of
    /// the visit (0x02001C20).
    Hidden,
    /// A P-switch brick (behaviour 10, 0x080A0234): a puff and the P-switch on the cell
    /// above.
    Switch,
}

/// Where a block was hit from: the bump direction 0x03003CFB the bump object keeps in
/// +0x1D (0x0809FC1C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitFrom {
    /// The feet probe, moving down or standing (0): a note block dips and launches.
    Above,
    /// The head (1).
    Below,
    /// The raccoon's tail or a kicked shell (probe 4): bricks break even for a small player.
    Side,
    /// A side probe (2 or 3, 0x0809FC1C): a wood block bumps sideways (object 0x1B), to
    /// the right (0x03003CFB = 2) when the player moves right, or stands in the left half
    /// of a cell; to the left (3) otherwise.
    Wall { right: bool },
}

/// Tile 0x66 is skipped outside tileset 0 (0x0809FC1C); World 1 never uses tileset 0.
const SKIPPED_TILE: u16 = 0x66;

/// Reacts to the player's head (or feet, for `HitFrom::Above`) hitting tile `(tx, ty)`.
/// Returns `None` if the tile does not react (a plain ceiling or floor).
pub fn hit_block(level: &mut Level, player: &Player, tx: i32, ty: i32, from: HitFrom) -> Option<(Option<Bump>, HitOutcome)> {
    // 0x08099FB8 / 0x08046194: the tile as seen (a P-switch swaps coins and bricks).
    let m = level.seen(tx, ty)?;
    if m >= 0x100 || m == SKIPPED_TILE {
        return None; // high-layer specials (codes 0x080A06E8) are not ported; see fire::HAMMER_BRICK
    }
    let behaviour = match from {
        HitFrom::Below | HitFrom::Side => level.rules.bump_behaviour[m as usize],
        HitFrom::Above => level.rules.land_behaviour[m as usize],
        HitFrom::Wall { .. } => level.rules.side_behaviour[m as usize],
    };
    let small = player.form == Form::Small;
    let mut hi = level.rules.result_hi[m as usize];
    // Behaviour handlers (table 0x0817310C) return the low nibble of the hit result.
    let (low, outcome) = match behaviour {
        // 0x0809FF30: a plain bump (note blocks), result 1: no item.
        0 => (1, HitOutcome::Nothing),
        // 0x0809FF34: mushroom for a small player, else the fire flower (result 2).
        1 => (if small { 5 } else { 2 }, HitOutcome::Item),
        // 0x0809FF64: power-up block. Small player gets result 5, otherwise 3.
        2 => (if small { 5 } else { 3 }, HitOutcome::Item),
        // 0x0809FF94: star (result 4, 0x03003D04 = 0x80).
        3 => (4, HitOutcome::Item),
        // 0x0809FFAC: coin block (0x080A03A8 gives the coin), result 1. The multi-coin
        // block's cell keeps its own result while its timer runs (block index 0x17).
        4 => {
            if level.coin_block == Some((tx, ty)) && level.coin_timer != 0 {
                hi = level.coin_hi;
            }
            (1, HitOutcome::Coin)
        }
        // 0x080A0024: brick. A coin on top of it is knocked out first (0x080A03E0: the raw
        // tile above (0x080A3760) is 0x40, or 0x67 while a P-switch runs (0x03003CF8): the
        // brick shown as a coin; tile change kind 2 there, then 0x080A03A8 gives the coin
        // from the hit's own probe point). A small player only bumps it; anything else
        // breaks it: no bump object (0x0804C8B8 needs a result), the cell empties (tile
        // change kind 2).
        6 => {
            let above = level.metatile(tx, ty - 1);
            let coin_id = if level.pswitch() { PSWITCH_COIN } else { crate::coins::COIN };
            let coin = above == Some(coin_id);
            if coin {
                level.set(tx, ty - 1, crate::level::SKY);
            }
            if small && from == HitFrom::Below {
                (1, if coin { HitOutcome::Coin } else { HitOutcome::Nothing })
            } else {
                level.set(tx, ty, crate::level::SKY);
                return Some((None, HitOutcome::Broken { coin }));
            }
        }
        // 0x080A0154: multi-coin block: notes its cell (0x03003D00) and starts the timer
        // (0x03003CFE = 200), then gives a coin like a coin block.
        8 => {
            level.coin_block = Some((tx, ty));
            level.coin_timer = MULTI_COIN_TIME;
            level.coin_hi = hi;
            (1, HitOutcome::Coin)
        }
        // 0x080A0214: the invisible 1-Up block notes itself (0x080A406C), result 7.
        9 => (7, HitOutcome::Hidden),
        // 0x080A0234: a puff (projectile 0x16, +0x14 = 0x20) on the cell above and tile
        // change 0x12 there: the P-switch. Result 1.
        10 => {
            let k = PSWITCH_TILE_CHANGE - 1;
            level.set(tx, ty - 1, level.rules.final_metatile[k]);
            (1, HitOutcome::Switch)
        }
        // TODO(re): other behaviours (vines, ...).
        _ => return None,
    };
    let result = low | hi;
    let kind = level.rules.final_kind[(result >> 4) as usize];
    let final_metatile = match kind {
        0 => m,
        // Kind 2 restores the tileset's empty tile (0x03003DCA = sky).
        2 => crate::level::SKY,
        k => level.rules.final_metatile[(k - 1) as usize],
    };
    level.set(tx, ty, BUMP_PLACEHOLDER);
    // The sideways bump's main runs from the frame after its init (`Bump::step_wall`).
    let timer = if matches!(from, HitFrom::Wall { .. }) { BUMP_FRAMES + 1 } else { BUMP_FRAMES };
    let bump = Bump { tx, ty, timer, lift: 0, shift: 0, speed: 0, result, final_metatile, from, high: false };
    Some((Some(bump), outcome))
}

/// 0x080A03E0: the raw tile a coin on a brick has while a P-switch runs (a brick, shown as
/// a coin by 0x08045E0C); 0x66 / 0x05 show as coins too but are not knocked out.
const PSWITCH_COIN: u16 = 0x67;

/// Multi-coin block timer (0x080A0154: 0x03003CFE = 200, -1 a frame in 0x08094780).
const MULTI_COIN_TIME: u8 = 200;

/// The four pieces of a broken brick (effect kind 2: init 0x080A0024, step 0x0809098C,
/// draw 0x080907F0): from the cell's top-left, the top pair rises at -6 and the bottom pair
/// (8 px lower) 2 px faster down each frame; the speed grows by 1 every 4th frame (frame
/// counter & 3); the pieces spread 1 px a frame to each side (x - t and x + 8 + t). Tile
/// 0xA5, flipped by the frame counter (bits 1 and 2). Gone once the top pair is 0xB0 px
/// into the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrickDebris {
    x: i32,
    y_top: i32,
    y_bottom: i32,
    vy: i32,
    spread: i32,
    /// A hammer brick's pieces (+0x12 = 1: palette 3, `sma4_assets::BRICK_DEBRIS_HAMMER`).
    pub hammer: bool,
}

const DEBRIS_VY: i32 = -6;
const DEBRIS_BOTTOM_EXTRA: i32 = 2;
const DEBRIS_GONE: i32 = 0xB0;

impl BrickDebris {
    pub fn new(tx: i32, ty: i32) -> Self {
        let (x, y) = (tx * TILE_PX, ty * TILE_PX);
        Self { x, y_top: y, y_bottom: y + 8, vy: DEBRIS_VY, spread: 0, hammer: false }
    }

    /// A hammer brick broken by a hammer whose probe was at (x, y) px (0x080785B0): the
    /// pieces start at that point, not the cell's corner.
    pub fn hammer(x: i32, y: i32) -> Self {
        Self { x, y_top: y, y_bottom: y + 8, vy: DEBRIS_VY, spread: 0, hammer: true }
    }

    /// Cell of `sma4_assets::brick_debris_path`.
    pub fn cell(&self) -> usize {
        if self.hammer { sma4_assets::BRICK_DEBRIS_HAMMER } else { 0 }
    }

    /// One frame; false once it has fallen out of view.
    pub fn step(&mut self, frame: u32, camera: (i32, i32)) -> bool {
        if frame & 3 == 0 {
            self.vy += 1;
        }
        self.y_top += self.vy;
        self.spread += 1;
        self.y_bottom += self.vy + DEBRIS_BOTTOM_EXTRA;
        self.y_top - camera.1 < DEBRIS_GONE
    }

    /// Top-left of each 8x8 piece.
    pub fn pieces(&self) -> [(i32, i32); 4] {
        let (l, r) = (self.x - self.spread, self.x + 8 + self.spread);
        [(l, self.y_top), (r, self.y_top), (l, self.y_bottom), (r, self.y_bottom)]
    }

    /// (h-flip, v-flip) for frame counter `frame` (0x03003CF6 bits 1 and 2).
    pub fn flips(frame: u32) -> (bool, bool) {
        (frame & 2 != 0, frame & 4 != 0)
    }
}

/// Bump init 0x08084EB8: a block hit by the head pushes the player down (speed byte 0x20,
/// sound 0x60); the tail and shells do not.
pub const HEAD_BUMP_PUSH: i32 = 0x20 * 16;
/// Launch when a note block's bounce ends (0x08084FBC): speed byte 0xC8, or 0x90 if A
/// was pressed during the bounce (+0x24 = 0xB).
pub const NOTE_LAUNCH: i32 = -0x38 * 16;
pub const NOTE_LAUNCH_HIGH: i32 = -0x70 * 16;
/// Hit-result high nibble of the note block that launches to the sky.
const SKY_RESULT: u8 = 0x10;

impl Bump {
    /// One frame of the bump-block object (0x08084FBC). Returns an item to spawn, and
    /// whether it ended. A block stood on carries the player and launches it at the end;
    /// `a_pressed` is this frame's new A press (0x03003AEC bit 0).
    pub fn step(&mut self, level: &mut Level, player: &mut Player, a_pressed: bool) -> (Option<Item>, bool) {
        if let HitFrom::Wall { right } = self.from {
            return self.step_wall(level, player, right);
        }
        let mut spawned = None;
        if self.timer == BUMP_FRAMES {
            let kind = level.rules.item_types[(self.result & 0xF) as usize];
            if matches!(kind, GROWTH_ITEM | ONE_UP | LEAF | FIRE_FLOWER | STAR) {
                spawned = Some(Item::spawn(kind, self.tx, self.ty, player, self.from));
            }
            // TODO(re): other item types (vine...).
        }
        if self.timer == 1 {
            level.set(self.tx, self.ty, self.final_metatile);
            if self.from == HitFrom::Above {
                player.vy = if self.high { NOTE_LAUNCH_HIGH } else { NOTE_LAUNCH };
                player.on_ground = false;
                // With A pressed during the bounce, a block whose result high nibble is 1
                // (World 1-5's orange note block 0x71) sends the player up to the sky
                // (+0x27 = 0x80, sounds 0x4A / 0x39).
                if self.high && self.result & 0xF0 == SKY_RESULT {
                    player.sky = crate::player::SKY_LAUNCH;
                }
            }
            return (spawned, true);
        }
        // Bounce speed per timer value (1/16 px per frame). Positive values move the block
        // up first, then back down; over timers 10..2 the profile sums to zero. Hit from
        // above, it goes down first (+0x12 = the table value, not its negation).
        let speed = level.rules.bounce[self.timer as usize] as i32 * 16;
        match self.from {
            HitFrom::Below | HitFrom::Side | HitFrom::Wall { .. } => self.lift += speed,
            HitFrom::Above => {
                self.lift -= speed;
                // The player rides it: its speed follows the block's while the block rises
                // or the player is not rising.
                if speed < 0 || player.vy >= 0 {
                    player.vy = speed;
                }
                self.high |= a_pressed;
            }
        }
        self.timer -= 1;
        (spawned, false)
    }
}

impl Bump {
    /// A wood block bumped sideways (object 0x1B; init 0x08069E30, main 0x08069ECC; mGBA,
    /// World 2-2's wood block at (26, 19), walked into while rising). The init (the frame
    /// of the hit) sets the player's speed byte to -0x10 (pushed right) or 0x10 and sound
    /// 0x60; the main runs from the next frame with the slot's timer 0x03003CC0 = 10:
    /// * at 10 the item 0x08170340[result & 0xF] comes out of the cell, 1 px up, as from a
    ///   head hit (the inits see 0x03003CFB = 2 / 3, not 0);
    /// * each frame the block moves by its speed (0x08049DE0), then takes the next one,
    ///   0x08170377[timer] (negated for a push to the left): 4 px out, back by timer 1;
    /// * touching the player (0x08048AC4 with box 0x08169F44[1] = (1, 13, 2, 8)), it puts
    ///   him beside it while the timer is 6 or more, then carries him by its speed;
    /// * at 0 the cell gets its final tile and the object goes.
    fn step_wall(&mut self, level: &mut Level, player: &mut Player, right: bool) -> (Option<Item>, bool) {
        if self.timer > BUMP_FRAMES {
            self.timer -= 1;
            return (None, false);
        }
        if self.timer == 0 {
            level.set(self.tx, self.ty, self.final_metatile);
            return (None, true);
        }
        let mut spawned = None;
        if self.timer == BUMP_FRAMES {
            let kind = level.rules.item_types[(self.result & 0xF) as usize];
            if matches!(kind, GROWTH_ITEM | ONE_UP | LEAF | FIRE_FLOWER | STAR) {
                spawned = Some(Item::spawn(kind, self.tx, self.ty, player, self.from));
            }
        }
        self.shift += self.speed;
        let speed = level.rules.bounce[self.timer as usize] as i32 * 16;
        self.speed = if right { speed } else { -speed };
        // TODO(re): the push is not checked in mGBA (2-2's run moves away from the block).
        let at = (self.tx * TILE_PX + self.shift.div_euclid(SUB), self.ty * TILE_PX);
        if crate::enemies::rom_touch(player, at, WALL_BUMP_BOX) {
            if self.timer < WALL_CARRY_BELOW {
                player.x += self.speed;
            } else {
                // The frame's x (+0) is set, its fraction with it.
                let frame_dx = (HITBOX_W / 2 - TILE_PX / 2) * SUB;
                let block = self.tx * TILE_PX * SUB + self.shift;
                let to = if block < player.x + frame_dx { block + TILE_PX * SUB } else { block - TILE_PX * SUB };
                player.x = to - frame_dx;
            }
        }
        self.timer -= 1;
        (spawned, false)
    }
}

/// The sideways bump's box (0x08169F44[0x0816A516[0x1B] & 0x3F]: x + 1, 13 wide, y + 2, 8
/// high), and the timer below which it carries the player instead of placing him.
const WALL_BUMP_BOX: (i32, i32, i32, i32) = (1, 13, 2, 8);
const WALL_CARRY_BELOW: u8 = 6;
/// 0x08069E30: the player's speed byte after hitting a wood block from the left / right.
pub const WALL_BUMP_KNOCK: i32 = 0x10 * 16;

impl Item {
    fn spawn(kind: u16, tx: i32, ty: i32, player: &Player, from: HitFrom) -> Self {
        let x = tx * TILE_PX;
        // 0x08084FBC: 1 px above the cell, unless stood on (+0x1D = 0).
        let above = from == HitFrom::Above;
        let y = ty * TILE_PX * SUB - if above { 0 } else { SUB };
        // 0x0804E08C: moves right when the player is at or left of the item.
        let dir = if player.px().0 <= x { 1 } else { -1 };
        if kind == LEAF {
            let (vy, timer, y) = if above { (LEAF_DROP, LEAF_DROP_TIME, y + LEAF_DROP_SUB) } else { (LEAF_POP, LEAF_POP_TIME, y + LEAF_POP_SUB) };
            return Self { kind, x: x * SUB, y, vx: 0, vy: vy * 16, phase: ItemPhase::Popping { timer }, grace: LEAF_GRACE, slot: NO_SLOT, grounded: false };
        }
        // +0x24 = 0x10 for all three (0x0804E480 / 0x0804E548 / 0x0804E4E0), counted down
        // every frame, the rise included.
        let grace = ITEM_GRACE;
        if above {
            let (vx, phase) = match kind {
                GROWTH_ITEM | ONE_UP => (0, ItemPhase::Dropping { dir }),
                STAR => (dir * STAR_SPEED, ItemPhase::Walking),
                _ => (0, ItemPhase::Walking),
            };
            return Self { kind, x: x * SUB, y, vx, vy: DROP_VY, phase, grace, slot: NO_SLOT, grounded: false };
        }
        let (vx, vy) = match kind {
            FIRE_FLOWER => (0, 0),
            STAR => (dir * STAR_SPEED, STAR_LAUNCH),
            _ => (dir * ITEM_SPEED, 0),
        };
        Self { kind, x: x * SUB, y, vx, vy, phase: ItemPhase::Emerging { timer: EMERGE_FRAMES, sub: 0 }, grace, slot: NO_SLOT, grounded: false }
    }

    /// Leaf (0x0804EBE4), speeds in 1/16 px per frame.
    fn leaf(&mut self) {
        let (mut vx, mut vy) = (self.vx / 16, self.vy / 16);
        if let ItemPhase::Popping { timer } = &mut self.phase {
            // +0x23 counts down before the main; while it runs the leaf pops.
            *timer = timer.saturating_sub(1);
            if *timer != 0 {
                self.y += vy * 16;
                vy += 1;
                if vy != 0 {
                    self.vy = vy * 16;
                    return;
                }
            }
            self.phase = ItemPhase::Swaying { dir: 0 };
        }
        let ItemPhase::Swaying { dir } = &mut self.phase else { return };
        let d = (*dir & 1) as usize;
        vx += LEAF_SWAY_ACCEL[d];
        if vx == LEAF_SWAY_MAX[d] {
            *dir = dir.wrapping_add(1);
        }
        vy = LEAF_SWAY_FALL[d + (vx < 0) as usize];
        self.vx = vx * 16;
        self.vy = vy * 16;
        self.x += self.vx;
        self.y += self.vy;
    }

    /// One frame. Returns false when the item left the level.
    pub fn step(&mut self, level: &Level) -> bool {
        self.grace = self.grace.saturating_sub(1);
        match &mut self.phase {
            ItemPhase::Emerging { timer, sub } => {
                if *timer < RISE_BELOW {
                    if *sub == 0 {
                        *sub = RISE_EVERY - 1;
                        self.y -= SUB;
                    } else {
                        *sub -= 1;
                    }
                }
                *timer -= 1;
                if *timer == 0 {
                    self.phase = ItemPhase::Walking;
                    // 0x0804E984: the star jumps on the frame its rise ends.
                    if self.kind == STAR {
                        return self.walking(level);
                    }
                    // 0x0804EA38: the speed across (0x0804E0F4) is set only with the floor
                    // flag up and none yet, so it lands first and walks from the frame after
                    // (checked in mGBA, World 2-2: the wood block's mushroom).
                    if self.vx != 0 {
                        self.phase = ItemPhase::Dropping { dir: self.vx.signum() };
                        self.vx = 0;
                    }
                }
                true
            }
            ItemPhase::Dropping { dir } => {
                let dir = *dir;
                if self.walk(level) {
                    self.vx = dir * ITEM_SPEED;
                    self.phase = ItemPhase::Walking;
                }
                self.in_level(level)
            }
            ItemPhase::Walking => self.walking(level),
            ItemPhase::Popping { .. } | ItemPhase::Swaying { .. } => {
                self.leaf();
                self.in_level(level)
            }
        }
    }

    /// 0x0804A0C4: gone once y reaches 0x200 px (its high half above 1; checked in mGBA,
    /// World 2-2: the mushroom that fell down the shaft goes at y 0x1FF50 + 0x400); the
    /// port keeps its old limit, the level's bottom + 16, in taller levels.
    fn in_level(&self, level: &Level) -> bool {
        self.y < ITEM_GONE_Y.max((level.pixel_height() + TILE_PX) * SUB)
    }

    fn walking(&mut self, level: &Level) -> bool {
        let landed = self.walk(level);
        // 0x0804E984: the star bounces off the ground.
        if landed && self.kind == STAR {
            self.vy = STAR_BOUNCE;
        }
        self.in_level(level)
    }

    /// Returns true if it is standing on the ground.
    fn walk(&mut self, level: &Level) -> bool {
        if level.has_slopes() {
            return self.walk_slopes(level);
        }
        // Horizontal: turn around at walls.
        self.x += self.vx;
        let (px, py) = self.px();
        let rows = (py + 2).div_euclid(TILE_PX)..=(py + ITEM_SIZE - 2).div_euclid(TILE_PX);
        let front = if self.vx > 0 { px + ITEM_SIZE - 1 } else { px };
        let tx = front.div_euclid(TILE_PX);
        if self.vx != 0 && rows.into_iter().any(|ty| level.at(tx, ty) == TileKind::Solid) {
            self.x = if self.vx > 0 { (tx * TILE_PX - ITEM_SIZE) * SUB } else { (tx + 1) * TILE_PX * SUB };
            self.vx = -self.vx;
        }
        // Vertical: fall, land on solid or top tiles.
        let old_bottom = py + ITEM_SIZE;
        self.vy = (self.vy + ITEM_GRAVITY).min(ITEM_MAX_FALL);
        self.y += self.vy;
        let (px, py) = self.px();
        let ty = (py + ITEM_SIZE).div_euclid(TILE_PX);
        let top = ty * TILE_PX;
        let cols = (px + 2).div_euclid(TILE_PX)..=(px + ITEM_SIZE - 3).div_euclid(TILE_PX);
        let lands = cols.into_iter().any(|tx| match level.at(tx, ty) {
            TileKind::Solid => true,
            TileKind::Top => old_bottom <= top,
            TileKind::Empty => false,
        });
        if lands && self.vy >= 0 {
            self.y = (top - ITEM_SIZE) * SUB;
            self.vy = 0;
            return true;
        }
        false
    }

    /// 0x08049EC0 in a slope tileset: move across and down by the speeds, the feet probe
    /// (0x08045E00: (8, 16), as the enemies' `slope_floor`), then gravity, and on the
    /// ground the snap 0x08045384 with speed 0. The port's speed is this frame's move
    /// (gravity added first), so the frame after a landing moves by none (checked in mGBA,
    /// World 2-2: the mushroom walks off the wood block once x + 8 is past its edge).
    // TODO(re): the snap's slope offset (0x03007848 + 0xBD9) and slope floors.
    fn walk_slopes(&mut self, level: &Level) -> bool {
        self.x += self.vx;
        let old_bottom = self.px().1 + ITEM_SIZE;
        self.vy = if self.grounded { 0 } else { (self.vy + ITEM_GRAVITY).min(ITEM_MAX_FALL) };
        self.y += self.vy;
        let (px, py) = self.px();
        // After both moves, the side probe (the enemies' (0 left, 15 right; 9 down)) in a
        // wall only turns it, without a push back (mGBA, World 2-2: falling down a shaft one
        // cell wide, x swings between its walls).
        let front = px + if self.vx > 0 { ITEM_SIZE - 1 } else { 0 };
        if self.vx != 0 && level.at(front.div_euclid(TILE_PX), (py + 9).div_euclid(TILE_PX)) == TileKind::Solid {
            self.vx = -self.vx;
        }
        let ty = (py + ITEM_SIZE).div_euclid(TILE_PX);
        let top = ty * TILE_PX;
        self.grounded = self.vy >= 0
            && match level.at((px + ITEM_SIZE / 2).div_euclid(TILE_PX), ty) {
                TileKind::Solid => true,
                TileKind::Top => old_bottom <= top,
                TileKind::Empty => false,
            };
        if self.grounded {
            self.y = (top - ITEM_SIZE) * SUB;
            self.vy = 0;
        }
        self.grounded
    }

    /// Whether the item's box overlaps the player's.
    pub fn touches(&self, player: &Player) -> bool {
        if matches!(self.phase, ItemPhase::Emerging { .. }) || self.grace > 0 {
            return false;
        }
        let (ix, iy) = self.px();
        let (px, py) = player.px();
        ix < px + HITBOX_W && px < ix + ITEM_SIZE && iy < py + player.height() && py < iy + ITEM_SIZE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(level: &mut Level, player: &Player, tx: i32, ty: i32, from: HitFrom) -> (Bump, HitOutcome) {
        let (bump, outcome) = hit_block(level, player, tx, ty, from).unwrap();
        (bump.expect("a bump"), outcome)
    }
    use crate::level::{SKY, TEST_SOLIDITY};
    use sma4_assets::BlockRules;

    const QBLOCK: u16 = 0x61;
    const COIN_BLOCK: u16 = 0x63;
    const USED: u16 = 0x5F;
    const NOTE: u16 = 0x2E;
    const BRICK: u16 = 0x67;
    const MULTI: u16 = 0x6D;
    const MULTI_ON: u16 = 0x6B;
    const NOTE_LEAF: u16 = 0x30;
    const GROUND: u16 = 0x53;

    /// Rules with the values the extractor reads from the European ROM for tileset 1.
    fn rules() -> BlockRules {
        let mut r = BlockRules::default();
        r.bump_behaviour[QBLOCK as usize] = 2;
        r.bump_behaviour[COIN_BLOCK as usize] = 4;
        r.result_hi[QBLOCK as usize] = 0x20;
        r.result_hi[COIN_BLOCK as usize] = 0x20;
        r.item_types[5] = GROWTH_ITEM;
        r.item_types[3] = 0x1E;
        r.final_kind[2] = 8;
        r.final_metatile[7] = USED;
        r.bounce = [0, -64, -64, -48, -32, -16, 0, 16, 32, 48, 64];
        // Note blocks: plain (behaviour 0) and with a leaf (2), from below and from above;
        // high nibble 0x40 -> kind 5 -> the plain note block again.
        for (id, b) in [(NOTE, 0), (NOTE_LEAF, 2)] {
            r.bump_behaviour[id as usize] = b;
            r.land_behaviour[id as usize] = b;
            r.result_hi[id as usize] = 0x40;
        }
        r.final_kind[4] = 5;
        r.final_metatile[4] = NOTE;
        // Brick (behaviour 6, hi 0x30 -> kind 7 -> itself), multi-coin brick (8, hi 0x60 ->
        // kind 11 -> 0x6B) and the coin block it turns into (4, hi 0x20 -> used block).
        r.bump_behaviour[BRICK as usize] = 6;
        r.result_hi[BRICK as usize] = 0x30;
        r.final_kind[3] = 7;
        r.final_metatile[6] = BRICK;
        r.bump_behaviour[MULTI as usize] = 8;
        r.result_hi[MULTI as usize] = 0x60;
        r.final_kind[6] = 11;
        r.final_metatile[10] = MULTI_ON;
        r.bump_behaviour[MULTI_ON as usize] = 4;
        r.result_hi[MULTI_ON as usize] = 0x20;
        r
    }

    /// 20x8 level, ground on the last row, a block at (5, 4).
    fn level(block: u16) -> Level {
        let (w, h) = (20, 8);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = GROUND;
        }
        m[4 * w + 5] = block;
        Level::new(w, h, m, TEST_SOLIDITY, rules())
    }

    #[test]
    fn question_block_releases_growth_item_and_becomes_used() {
        let mut lvl = level(QBLOCK);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Item);
        assert_eq!(bump.result, 0x25);
        assert_eq!(lvl.metatile(5, 4), Some(BUMP_PLACEHOLDER));

        let (item, done) = bump.step(&mut lvl, &mut player, false);
        let item = item.expect("growth item spawned on the first bump frame");
        assert_eq!(item.kind, GROWTH_ITEM);
        assert!(!done);
        assert!(bump.lift > 0, "block moves up first");
        let mut frames = 1;
        while !bump.step(&mut lvl, &mut player, false).1 {
            frames += 1;
        }
        assert_eq!(frames + 1, BUMP_FRAMES as usize);
        assert_eq!(bump.lift, 0, "block returns to its cell");
        assert_eq!(lvl.metatile(5, 4), Some(USED));
        assert_eq!(lvl.at(5, 4), TileKind::Solid);
    }

    #[test]
    fn big_player_gets_a_different_result() {
        let mut lvl = level(QBLOCK);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        player.grow();
        let (bump, _) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(bump.result, 0x23);
    }

    #[test]
    fn coin_block_gives_coin_and_no_item() {
        let mut lvl = level(COIN_BLOCK);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Coin);
        assert!(bump.step(&mut lvl, &mut player, false).0.is_none());
    }

    #[test]
    fn coin_pop_rises_falls_and_disappears() {
        let mut c = CoinPop::at_block(5, 4);
        let start = c.y;
        let (mut frames, mut top) = (0, c.y);
        // 0x0808A974 run in Unicorn from y 0x60: spin ends on its 33rd frame at y 0x5C.
        loop {
            let s = c.step(0);
            frames += 1;
            top = top.min(c.y);
            assert!(s.alive);
            if s.popup {
                break;
            }
            assert!(c.spinning());
        }
        assert_eq!(frames, 33);
        assert_eq!(start - top, 36, "rises 36 px");
        assert_eq!(start - c.y, 4, "ends slightly above where it started");
        assert_eq!(start, 4 * TILE_PX - 24, "starts 24 px above the block");
        assert_eq!(c.popup_at(0), (5 * TILE_PX, c.y));
        // The follow-up: tiles 0x210 x4, 0x212 x4, 0x214 x8 at (x - 4, y), then freed.
        let mut tiles = vec![c.follow_up_sprite((0, 0)).unwrap().tile];
        while c.step(0).alive {
            let o = c.follow_up_sprite((0, 0)).unwrap();
            assert_eq!((o.x, o.y, o.size, o.prio, o.pal), (5 * TILE_PX, c.y, 1, 1, 0));
            tiles.push(o.tile);
        }
        assert_eq!(tiles.len(), 16);
        assert_eq!((tiles[3], tiles[4], tiles[7], tiles[8], tiles[15]), (0x210, 0x212, 0x212, 0x214, 0x214));
    }

    #[test]
    fn coin_pop_popup_stays_on_the_screen_and_scrolling_off_frees_it() {
        // mGBA, 1-1 (camera y 0x110): head probe 0x16D -> screen y 0x45.
        assert_eq!(CoinPop::new(11, 0x16D).y - 0x110, 0x45);
        let mut c = CoinPop::at_block(5, 0);
        c.y = -20;
        assert_eq!(c.popup_at(0).1, 5);
        c.y = 0x120;
        assert_eq!(c.popup_at(0x40).1, 0x40 + 0x98);
        // The ROM's screen x 0xF8..0xFF (just left of the screen) frees the slot.
        assert!(!c.step(c.x + 4 + 8).alive);
        assert!(CoinPop::at_block(5, 4).step(5 * TILE_PX + 4 - 0xF7).alive);
    }

    #[test]
    fn plain_tiles_do_not_react() {
        let mut lvl = level(GROUND);
        let player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        assert!(hit_block(&mut lvl, &player, 5, 4, HitFrom::Below).is_none());
    }

    #[test]
    fn item_rises_out_of_the_block_then_walks_away_from_player() {
        let mut lvl = level(QBLOCK);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16); // left of the block
        let (mut bump, _) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        let mut item = bump.step(&mut lvl, &mut player, false).0.unwrap();
        while !bump.step(&mut lvl, &mut player, false).1 {}
        let start_y = item.px().1;
        // Waits 16 frames, then rises 1 px every 3 frames.
        for _ in 0..(EMERGE_FRAMES - RISE_BELOW) {
            item.step(&lvl);
        }
        assert_eq!(item.px().1, start_y);
        while matches!(item.phase, ItemPhase::Emerging { .. }) {
            item.step(&lvl);
        }
        assert_eq!(start_y - item.px().1, 15);
        // Lands on the block for a frame (0x0804EA38 sets the speed with the floor flag
        // up), then walks right (away from the player) at 1 px/frame and falls to the ground.
        let x0 = item.px().0;
        for _ in 0..10 {
            item.step(&lvl);
        }
        assert_eq!(item.px().0 - x0, 9);
        for _ in 0..200 {
            item.step(&lvl);
        }
        assert_eq!(item.px().1 + ITEM_SIZE, 7 * TILE_PX, "landed on the ground");
    }

    #[test]
    fn item_turns_at_walls() {
        let mut lvl = level(QBLOCK);
        lvl.set(12, 6, GROUND);
        let player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let mut item = Item {
            kind: GROWTH_ITEM,
            x: 8 * TILE_PX * SUB,
            y: 6 * TILE_PX * SUB,
            vx: ITEM_SPEED,
            vy: 0,
            phase: ItemPhase::Walking,
            grace: 0,
            slot: NO_SLOT,
            grounded: false,
        };
        for _ in 0..80 {
            item.step(&lvl);
        }
        assert!(item.vx < 0);
        let _ = player;
    }

    #[test]
    fn a_note_block_stood_on_dips_carries_the_player_and_launches_it() {
        let mut lvl = level(NOTE);
        let mut player = Player::spawn(5 * TILE_PX, 4 * TILE_PX - 16);
        player.on_ground = true;
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Above);
        assert_eq!(outcome, HitOutcome::Nothing);
        let mut lifts = Vec::new();
        let mut speeds = Vec::new();
        loop {
            let (item, done) = bump.step(&mut lvl, &mut player, false);
            assert!(item.is_none());
            if done {
                break;
            }
            lifts.push(bump.lift);
            speeds.push(player.vy / 16);
        }
        assert!(lifts[0] < 0, "goes down first: {lifts:?}");
        assert_eq!(*lifts.last().unwrap(), 0, "back in its cell");
        // The player follows the block down, then up.
        assert_eq!(speeds, [64, 48, 32, 16, 0, -16, -32, -48, -64]);
        assert_eq!(player.vy, NOTE_LAUNCH);
        assert!(!player.on_ground);
        assert_eq!(lvl.metatile(5, 4), Some(NOTE), "still a note block");
    }

    #[test]
    fn pressing_a_during_the_bounce_launches_higher() {
        let mut lvl = level(NOTE);
        let mut player = Player::spawn(5 * TILE_PX, 4 * TILE_PX - 16);
        let (mut bump, _) = hit(&mut lvl, &player, 5, 4, HitFrom::Above);
        let mut f = 0;
        while !bump.step(&mut lvl, &mut player, f == 6).1 {
            f += 1;
        }
        assert_eq!(player.vy, NOTE_LAUNCH_HIGH);
    }

    #[test]
    fn a_note_block_hit_from_below_goes_up_and_does_not_launch() {
        let mut lvl = level(NOTE);
        let mut player = Player::spawn(5 * TILE_PX, 6 * TILE_PX - 16);
        let (mut bump, _) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        player.vy = HEAD_BUMP_PUSH;
        assert!(!bump.step(&mut lvl, &mut player, true).1);
        assert!(bump.lift > 0);
        while !bump.step(&mut lvl, &mut player, true).1 {}
        assert_eq!(player.vy, HEAD_BUMP_PUSH, "the player is left alone");
    }

    #[test]
    fn a_note_block_with_an_item_releases_it_when_stood_on_and_stays_a_note_block() {
        let mut lvl = level(NOTE_LEAF);
        let mut player = Player::spawn(5 * TILE_PX, 4 * TILE_PX - 16);
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Above);
        assert_eq!(outcome, HitOutcome::Item);
        let (item, _) = bump.step(&mut lvl, &mut player, false);
        assert_eq!(item.map(|i| i.kind), Some(GROWTH_ITEM), "small player: mushroom");
        while !bump.step(&mut lvl, &mut player, false).1 {}
        assert_eq!(lvl.metatile(5, 4), Some(NOTE));
    }

    const NOTE_STAR: u16 = 0x31;

    /// A level with `block` at (5, `row`) over the ground row 7, and the star note block's
    /// rules (behaviour 3, result 4 -> 0x0C).
    fn note_level(block: u16, row: usize) -> Level {
        let mut lvl = level(SKY);
        lvl.rules.bump_behaviour[NOTE_STAR as usize] = 3;
        lvl.rules.land_behaviour[NOTE_STAR as usize] = 3;
        lvl.rules.result_hi[NOTE_STAR as usize] = 0x40;
        lvl.rules.item_types[4] = STAR;
        lvl.set(5, row as i32, block);
        lvl
    }

    /// The player's x on the block's (as in the recordings): items go right.
    fn on_block(row: i32, from: HitFrom) -> Player {
        let mut p = Player::spawn(5 * TILE_PX, row * TILE_PX - 32);
        if from == HitFrom::Below {
            p.y += 3 * TILE_PX * SUB;
        }
        p.x += (5 * TILE_PX - p.px().0) * SUB;
        p
    }

    /// Runs the bump to its spawn and the item `n` frames (stepped on its spawn frame, as
    /// the game does); returns the item's (x, y) in 1/256 px relative to the cell after
    /// each frame.
    fn item_path(lvl: &mut Level, row: i32, from: HitFrom, n: usize) -> (Item, Vec<(i32, i32)>) {
        let mut player = on_block(row, from);
        let (mut bump, outcome) = hit(lvl, &player, 5, row, from);
        assert_eq!(outcome, HitOutcome::Item);
        let mut item = bump.step(lvl, &mut player, false).0.expect("an item");
        let mut path = Vec::new();
        let mut bumping = true;
        for _ in 0..n {
            if bumping {
                bumping = !bump.step(lvl, &mut player, false).1;
            }
            item.step(lvl);
            path.push((item.x - 5 * TILE_PX * SUB, item.y - row * TILE_PX * SUB));
        }
        (item, path)
    }

    /// Recorded in mGBA (World 1-2, small Mario standing on the star note block at column
    /// 119, row 18): no rise, it falls through its own block at 0x10 + 3 a frame, 1 px a
    /// frame across, lands 64 px down and bounces at 0xC0.
    #[test]
    fn a_star_note_block_stood_on_drops_the_star_through_it() {
        let mut lvl = note_level(NOTE_STAR, 3);
        let (item, path) = item_path(&mut lvl, 3, HitFrom::Above, 28);
        assert_eq!(item.kind, STAR);
        let ys: Vec<i32> = path.iter().map(|p| p.1 >> 8).collect();
        let rom = [1, 2, 3, 5, 6, 8, 10, 13, 15, 18, 21, 24, 27, 31, 34, 38, 42, 46, 48, 44, 40, 36, 33, 29, 26, 23, 21, 18];
        assert_eq!(ys, rom);
        let xs: Vec<i32> = path.iter().map(|p| p.0 >> 8).collect();
        assert_eq!(xs, (1..=28).collect::<Vec<_>>());
        assert_eq!(lvl.metatile(5, 3), Some(NOTE), "stays a note block");
    }

    /// Recorded in mGBA (1-2's leaf note block at column 96, row 17, small Mario): the
    /// mushroom falls straight down and walks off once it lands (80 px down).
    #[test]
    fn a_mushroom_stood_on_drops_straight_down_then_walks() {
        let mut lvl = note_level(NOTE_LEAF, 2);
        let (_, path) = item_path(&mut lvl, 2, HitFrom::Above, 30);
        let rom_y = [1, 2, 3, 5, 6, 8, 10, 13, 15, 18, 21, 24, 27, 31, 34, 38, 42, 46, 50, 54, 58, 62, 64, 64, 64];
        assert_eq!(path[..25].iter().map(|p| p.1 >> 8).collect::<Vec<_>>(), rom_y);
        // Still above the cell until it lands (frame 23), then 1 px a frame.
        assert!(path[..23].iter().all(|p| p.0 == 0), "{path:x?}");
        assert_eq!(path[23].0 >> 8, 1);
        assert_eq!(path[29].0 >> 8, 7);
    }

    /// Recorded in mGBA (the same block, big Mario): 0x0C lower, pops down at 4 + 1 a frame
    /// for 7 frames (+0x23 = 8), then sways.
    #[test]
    fn a_leaf_stood_on_pops_down_for_seven_frames_then_sways() {
        let mut lvl = note_level(NOTE_LEAF, 2);
        let mut player = on_block(2, HitFrom::Above);
        player.grow();
        let (mut bump, _) = hit(&mut lvl, &player, 5, 2, HitFrom::Above);
        let mut item = bump.step(&mut lvl, &mut player, false).0.unwrap();
        assert_eq!(item.kind, LEAF);
        let mut path = Vec::new();
        for _ in 0..8 {
            item.step(&lvl);
            path.push((item.x - 5 * TILE_PX * SUB, item.y - 2 * TILE_PX * SUB));
        }
        let rom_y = [0x4C, 0x9C, 0xFC, 0x16C, 0x1EC, 0x27C, 0x31C, 0x41C];
        assert_eq!(path.iter().map(|p| p.1).collect::<Vec<_>>(), rom_y);
        assert_eq!(path[6].0, 0);
        assert_eq!(path[7].0, 0x20, "swaying: 2/16 px across");
    }

    /// Recorded in mGBA (the star note block hit from below from the pipe under it): 1 px
    /// above the cell, risen 15 px after 60 frames, and on the frame the rise ends it jumps
    /// at -0x38 (then gravity).
    #[test]
    fn a_star_hit_from_below_jumps_on_the_frame_its_rise_ends() {
        let mut lvl = note_level(NOTE_STAR, 4);
        let (_, path) = item_path(&mut lvl, 4, HitFrom::Below, 64);
        assert_eq!(path[59], (0, -16 * SUB), "risen out of the block");
        let rom = [(0x100, -0x1000 - 0x380), (0x200, -0x1000 - 0x6D0), (0x300, -0x1000 - 0x9F0), (0x400, -0x1000 - 0xCE0)];
        assert_eq!(path[60..], rom);
    }

    /// World 1-2's invisible 1-Up block (behaviour 9) and P-switch brick (behaviour 10).
    #[test]
    fn the_invisible_block_gives_a_1_up_and_the_p_switch_brick_puts_up_the_switch() {
        const HIDDEN: u16 = 0x45;
        const SWITCH_BRICK: u16 = 0x70;
        let mut lvl = level(HIDDEN);
        lvl.rules.bump_behaviour[HIDDEN as usize] = 9;
        lvl.rules.result_hi[HIDDEN as usize] = 0x20;
        lvl.rules.item_types[7] = ONE_UP;
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Hidden);
        assert_eq!(bump.result, 0x27);
        assert_eq!(bump.step(&mut lvl, &mut player, false).0.map(|i| i.kind), Some(ONE_UP));
        while !bump.step(&mut lvl, &mut player, false).1 {}
        assert_eq!(lvl.metatile(5, 4), Some(USED));

        let mut lvl = level(SWITCH_BRICK);
        lvl.rules.bump_behaviour[SWITCH_BRICK as usize] = 10;
        lvl.rules.result_hi[SWITCH_BRICK as usize] = 0x20;
        lvl.rules.final_metatile[PSWITCH_TILE_CHANGE - 1] = PSWITCH;
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Switch);
        assert_eq!(lvl.metatile(5, 3), Some(PSWITCH), "the switch on top");
        assert!(bump.step(&mut lvl, &mut player, false).0.is_none());
        while !bump.step(&mut lvl, &mut player, false).1 {}
        assert_eq!(lvl.metatile(5, 4), Some(USED));
    }

    #[test]
    fn a_small_player_bumps_a_brick_and_a_big_one_breaks_it() {
        let mut lvl = level(BRICK);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let (mut bump, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Nothing);
        while !bump.step(&mut lvl, &mut player, false).1 {}
        assert_eq!(lvl.metatile(5, 4), Some(BRICK), "still a brick");
        player.grow();
        let (bump, outcome) = hit_block(&mut lvl, &player, 5, 4, HitFrom::Below).unwrap();
        assert!(bump.is_none(), "no bump object");
        assert_eq!(outcome, HitOutcome::Broken { coin: false });
        assert_eq!(lvl.at(5, 4), TileKind::Empty);
    }

    #[test]
    fn the_tail_breaks_bricks_even_small_and_a_coin_on_top_is_knocked_out() {
        let mut lvl = level(BRICK);
        lvl.set(5, 3, crate::coins::COIN);
        let player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let (_, outcome) = hit_block(&mut lvl, &player, 5, 4, HitFrom::Side).unwrap();
        assert_eq!(outcome, HitOutcome::Broken { coin: true });
        assert_eq!(lvl.at(5, 3), TileKind::Empty);
    }

    /// 0x080A03E0: a small player's bump knocks a coin off a brick too (the brick stays).
    /// While a P-switch runs it looks for the raw brick id 0x67 (shown as a coin) above
    /// the bumped cell, which is itself a raw coin shown as a brick; a raw coin above
    /// (shown as a brick) stays.
    #[test]
    fn a_bumped_brick_knocks_off_the_coin_on_it_as_it_looks_with_a_p_switch() {
        let player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let mut lvl = level(BRICK);
        lvl.set(5, 3, crate::coins::COIN);
        let (_, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
        assert_eq!(outcome, HitOutcome::Coin);
        assert_eq!(lvl.metatile(5, 3), Some(SKY));
        for (above, knocked) in [(BRICK, true), (crate::coins::COIN, false)] {
            let mut lvl = level(crate::coins::COIN);
            lvl.set_pswitch(true);
            lvl.set(5, 3, above);
            let (_, outcome) = hit(&mut lvl, &player, 5, 4, HitFrom::Below);
            assert_eq!(outcome, if knocked { HitOutcome::Coin } else { HitOutcome::Nothing });
            assert_eq!(lvl.metatile(5, 3), Some(if knocked { SKY } else { above }));
        }
    }

    #[test]
    fn the_multi_coin_brick_pays_until_its_timer_runs_out() {
        let mut lvl = level(MULTI);
        let mut player = Player::spawn(4 * TILE_PX, 6 * TILE_PX - 16);
        let mut coins = 0;
        let mut hits = 0;
        loop {
            let Some((bump, outcome)) = hit_block(&mut lvl, &player, 5, 4, HitFrom::Below) else { break };
            hits += 1;
            coins += (outcome == HitOutcome::Coin) as u32;
            let mut bump = bump.unwrap();
            // Hit it again every 20 frames.
            for _ in 0..20 {
                bump.step(&mut lvl, &mut player, false);
                lvl.coin_timer = lvl.coin_timer.saturating_sub(1);
            }
            assert!(hits < 30);
        }
        assert_eq!(lvl.metatile(5, 4), Some(USED));
        // 200 frames at one hit every 20: ten while the timer runs, and one more after.
        assert_eq!((hits, coins), (11, 11));
    }

    #[test]
    fn a_hammer_bricks_pieces_start_at_the_probe_in_their_own_palette() {
        let d = BrickDebris::hammer(0x53, 0x47);
        assert_eq!(d.pieces(), [(0x53, 0x47), (0x5B, 0x47), (0x53, 0x4F), (0x5B, 0x4F)]);
        assert_eq!(d.cell(), sma4_assets::BRICK_DEBRIS_HAMMER);
        assert_eq!(BrickDebris::new(5, 4).cell(), 0);
    }

    #[test]
    fn brick_debris_flies_up_spreads_and_falls_away() {
        let mut d = BrickDebris::new(5, 4);
        let top = d.pieces()[0].1;
        let mut highest = top;
        let mut f = 0;
        while d.step(f, (0, 0)) {
            highest = highest.min(d.pieces()[0].1);
            f += 1;
            assert!(f < 200);
        }
        assert!(top - highest > 10, "rose {}", top - highest);
        let [l, r, bl, _] = d.pieces();
        assert_eq!(r.0 - l.0, 8 + 2 * f as i32 + 2);
        assert!(bl.1 > l.1, "the bottom pair falls faster");
    }
}
