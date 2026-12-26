//! Toad Houses (tileset 7) and the way into World 1-3's hidden one (see docs/re-notes.md,
//! "Toad House"):
//!
//! * Trigger 0x07 (init 0x0804E460, main 0x0804E718), invisible, just before 1-3's goal:
//!   while the player is behind the scenery (0x03003D06) and its frame is within 16 px
//!   across and 32 px up or down of the trigger ((object - player) >> 10, 4 px steps), the
//!   game warps (0x03003CA0 = 5) to level 0x106 with the enemy list 0x0816BA52 and chest
//!   choice 0x03003CAF = 1.
//! * Arrival (kind 5, 0x0800578C, then the loader 0x08014F20's special case for this house's
//!   object stream 0x0815BA83): frame (0x20, start y 0x140 - 0x10), camera x 0, tileset 7.
//! * Toad (type 0x34, init 0x0806E2B8, main 0x0806E4FC): freezes the player for 0x76 frames
//!   (+0x40) and draws the message box on BG3 (phase 0 0x0806E384: one row per call), then
//!   prints the message (phase 1 0x0806E490: one byte per call every 4 frames, 0x080AB140).
//!   The main runs the phase handler twice a frame.
//! * Chest (0x0809E39C -> 0x080A7B9C): B pressed on the ground over a chest tile (collision
//!   ids 0x81-0x84) opens it, unless the frame's x low byte is in 0x58..0x60 or
//!   0x80..0x88 (between chests); the item object 0x35 (0x0804A9A0, main 0x0804FFFC)
//!   clears the message box, opens the chest (tile change 0x14; its two cells stop being a
//!   chest), rises, blinks and ends the visit.
//! * The end (0x03003CAA): the map's item panel opens with the cursor on the new item,
//!   holds 0x70 frames, and the screen fades out to the map (`EXIT_FRAMES`).

use sma4_assets::EnemySpawn;

use crate::input::Buttons;
use crate::inventory::{self, Inventory};
use crate::level::{Level, TILE_PX};
use crate::player::Player;

pub const WARP_TRIGGER: u16 = 0x07;
pub const TOAD: u16 = 0x34;
/// World 1-3's hidden Toad House.
pub const HIDDEN_HOUSE: u16 = 0x106;
pub const TILESET: u8 = 7;
/// The player's frame on arrival (0x0800578C, 0x08014F20).
pub const ARRIVAL: (i32, i32) = (0x20, 0x130);
/// The player's frame in a house entered from the map (mGBA, World 1: (0x18, 0x130)).
pub const MAP_ARRIVAL: (i32, i32) = (0x18, 0x130);
/// Toad's init freezes the player (+0x40 = 0x76).
pub const ARRIVAL_FREEZE: u8 = 0x76;
/// The item freezes the player while it lives (+0x40 = 2 every frame).
pub const ITEM_FREEZE: u8 = 2;

/// Warp Whistle: chest choice 0x03003CAF = 1 -> 0x08173785[0] (inventory item id).
pub const WARP_WHISTLE: u8 = 0x0C;
/// The hidden house's chest choice (0x0804E718: 0x03003CAF = 1).
pub const HIDDEN_CHOICE: u8 = 1;
/// The map's Toad Houses (tileset 7; level 0x102, enemy word 0x8700): 0x08009A3C sets the
/// chest choice 0x03003CAF to the word's high byte & 0x7F (World 1: 7) and the house's list is
/// 0x0816BA4C (Toad at col 0x0D, row 0x13: kind 1, "Pick a box...").
pub const MAP_HOUSE: u16 = 0x102;
/// The white Toad House a coin quota leaves on the map (map object 10, 0x08009DB4): World
/// 1-8's level 0x106 (0x0813AF90[world]) with the map houses' list 0x0816BA4C, whose Toad
/// (kind 1) speaks message 2 there (+1: entered from a map object, 0x03003AF7), and the
/// chest choice `white_house_choice`.
pub const WHITE_HOUSE: u16 = 0x106;
/// 0x08009DB4 points 0x03003B10 at 0x0813AFA4[world] = 0x0813AFA0 (Worlds 1, 3, 5, 7) or
/// 0x0813AFA2 (2, 4, 6, 8), and the level start 0x08017170 takes the chest choice
/// 0x03003CAF from its second byte (+0x03003CAE from the first, 0): 2 (the P-Wing; mGBA,
/// World 1: 0x03003CAF = 2 once loaded) or 0x0A (the Anchor, World 2-2's house).
const WHITE_HOUSE_CHOICES: [u8; 2] = [2, 0x0A];

/// The white Toad House's chest choice in world `world` (0x03002A69, 0-based).
pub fn white_house_choice(world: u8) -> u8 {
    WHITE_HOUSE_CHOICES[(world & 1) as usize]
}
/// Toad's kind in a house entered from a map object (0x0806E2B8: +1 with 0x03003AF7).
pub const MAP_OBJECT_TOAD: u8 = 1;

/// Chest items (0x080A7B9C): choice c, index c - 1; from index 5 on, the index is
/// 0x08173794[index] + 0x08173775[0x03003879 & 0xF]; item = 0x08173785[index] (+1 in the
/// ROM, whose item numbers start at 1 there). The item table runs on into 0x08173794's:
/// choice 10 (index 9 -> 0x11 + 0..2) reads 0x08173796..98 = 0x0A, the Anchor.
const ITEM_RANDOM: [u8; 16] = [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0];
/// 0x08173785..0x0817379D: the items, then 0x08173794's ten bytes.
const ITEMS: [u8; 25] = [
    0x0C, 0x08, 0x04, 0x05, 0x06, 0x04, 0x05, 0x06, 0x01, 0x02, 0x03, 0x04, 0x02, 0x03, 0x05, //
    0x02, 0x03, 0x0A, 0x0A, 0x0A, 0x05, 0x08, 0x0B, 0x0E, 0x11,
];
/// 0x08173794 (= `ITEMS[15..]`).
const ITEM_BASE: [u8; 10] = [0x02, 0x03, 0x0A, 0x0A, 0x0A, 0x05, 0x08, 0x0B, 0x0E, 0x11];

/// 0x080A7B9C: the chest's item for chest choice `choice` and the random byte 0x03003879.
pub fn chest_item(choice: u8, rand: u8) -> u8 {
    let mut i = choice.wrapping_sub(1) as usize;
    if i >= 5 {
        i = ITEM_BASE[i % ITEM_BASE.len()] as usize + ITEM_RANDOM[(rand & 0xF) as usize] as usize;
    }
    ITEMS[i.min(ITEMS.len() - 1)]
}
/// Chest x by position (0x08173772): left, middle, right.
const CHEST_X: [i32; 3] = [0x40, 0x68, 0x90];
/// The chest's top row (0x03003CBD:CBC = 0x160). When the item comes out (its first move,
/// 4 frames after B), tile change 0x14 draws the open lid there (2x2 BG tiles at the
/// item's x, in 8 px steps) and the page buffer's two cells under it, (x >> 4, 0x16) and
/// the next, get low bytes 0x86 / 0x87, their plane byte kept (mGBA: 0x10C 0x10D -> 0x186
/// 0x187 for the middle chest, 0x81 0x82 -> 0x86 0x87 for the right one), so the probe no
/// longer finds a chest id there.
const CHEST_Y: i32 = 0x160;
const OPEN_LID: [u16; 2] = [0x86, 0x87];
/// Collision ids of the chest's cells (0x080A7B9C: 0x84 - id < 4).
const CHEST_IDS: std::ops::RangeInclusive<u8> = 0x81..=0x84;
/// Item spawn (0x0804A9A0): screen y 0x60, speed 0xD0 up, 5 frames before it moves.
const ITEM_SCREEN_Y: i32 = 0x60;
const ITEM_VY: i32 = -0x30;
const ITEM_WAIT: u8 = 5;
/// It blinks this long once it stops (+0x24 = 0x70).
const ITEM_SHOW: u8 = 0x70;
/// The exit (0x03003CAA = 1 once the item is done, 0x08132534[0x03003CAA]), by frame from
/// its start (mGBA, map and white houses alike; B at frame 0: the item in the inventory at
/// 51, the exit at 163, mode 0x1B at 295, 0x1C at 310, the map at 328):
/// * 0-19: the map's item panel opening (`inventory`: the bar down from its first frame,
///   the panel's map, its icons, the panel up to VOFS -0xF);
/// * 20 (0x0800737C, 0x08028548: a Toad House): no menu, 0x03003CAA = 9, the cursor on the
///   last item (0x03003CAB / CAD from the highest used slot), the timer 0x03003CB1 = 0x70;
///   0x0800755C shows the cursor until it runs out (frame 132: mode 0x1B);
/// * then the screen fades out as QUIT's does, 4 off each colour channel every other
///   frame from frame 134, black at 148 (mode 0x1C from 147); the map at 165.
const EXIT_PANEL_OPEN: u16 = 20;
const EXIT_HOLD: u16 = 0x70;
const EXIT_FADE: u16 = EXIT_PANEL_OPEN + EXIT_HOLD + 2;
const FADE_STEPS: u16 = 8;
const EXIT_FRAMES: u16 = 165;

/// Message box rows (0x0806E384).
pub const BOX_ROWS: u8 = 8;
/// Text timing (0x0806E384 / 0x0806E490): the first byte 0x10 frames after the box, then one
/// every 4.
const TEXT_DELAY: u8 = 0x10;
const TEXT_STEP: u8 = 4;
const NEWLINE: u8 = 0xF0;
const SKIP: u8 = 0xFE;
const END: u8 = 0xFF;

/// The invisible warp trigger (type 0x07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarpTrigger {
    x: i32,
    y: i32,
}

impl WarpTrigger {
    pub fn find(list: &[EnemySpawn]) -> Option<Self> {
        list.iter()
            .find(|e| e.kind == WARP_TRIGGER)
            .map(|e| Self { x: e.col as i32 * TILE_PX, y: e.row as i32 * TILE_PX })
    }

    /// 0x0804E718: behind the scenery and close enough.
    pub fn hit(&self, p: &Player) -> bool {
        let (fx, fy) = p.frame();
        let dx = (self.x - fx).div_euclid(4);
        let dy = (self.y - fy).div_euclid(4);
        p.behind != 0 && (-4..4).contains(&dx) && (-8..8).contains(&dy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Drawing the box: rows done.
    Box(u8),
    Text,
    Idle,
}

/// The chest's item (object 0x35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChestItem {
    /// Inventory item id (+0x17).
    pub kind: u8,
    /// Left edge and top, px; y in 1/256 px.
    pub x: i32,
    y: i32,
    vy: i32,
    /// +0x24.
    timer: u8,
    /// Drawn this frame.
    pub visible: bool,
}

impl ChestItem {
    pub fn px(&self) -> (i32, i32) {
        (self.x, self.y >> 8)
    }
}

/// What the house did this frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// The item went into the inventory.
    pub got: Option<u8>,
    /// The visit is over: back to the map.
    pub leave: bool,
}

/// The visit's end (0x03003772 = 1): the item panel, then the fade.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Exit {
    frame: u16,
    panel: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToadHouse {
    /// Sound effects started this frame (`crate::sound`); the game collects them.
    pub sounds: crate::sound::Sounds,
    /// Toad's frame (16x32) top-left, px: the list's cell with y = 0x100 + its low byte.
    pub toad: (i32, i32),
    /// Toad faces right (+0x1A = 0x40) while the player is at or right of him.
    pub toad_right: bool,
    phase: Phase,
    /// +0x23.
    timer: u8,
    message: Vec<u8>,
    /// Message bytes read so far.
    printed: usize,
    /// Box rows from this one down are cleared again (0x0804FF38).
    cleared_from: u8,
    pub item: Option<ChestItem>,
    opened: bool,
    /// The open lid's top-left, px, once drawn.
    pub chest_lid: Option<(i32, i32)>,
    exit: Option<Exit>,
    /// 0x03003CAF.
    choice: u8,
    /// Toad's kind (his message).
    pub kind: u8,
}

/// Toad's kind (+0x3A = row >> 4): picks his message (0x0816F3C4[kind]).
pub fn toad_kind(list: &[EnemySpawn]) -> Option<u8> {
    list.iter().find(|e| e.kind == TOAD).map(|t| t.row >> 4)
}

impl ToadHouse {
    /// The house's list (Toad), Toad's message (BG3 tile ids, see `ToadHouse::text_cells`)
    /// and the chest choice (0x03003CAF).
    pub fn new(list: &[EnemySpawn], message: Vec<u8>, choice: u8) -> Option<Self> {
        let toad = list.iter().find(|e| e.kind == TOAD)?;
        // Init: y high half = 1; the kind (+0x3A = row >> 4) picks the message (0x0816F3C4).
        let y = 0x100 | (toad.row as i32 * TILE_PX) & 0xFF;
        Some(Self {
            sounds: Default::default(),
            toad: (toad.col as i32 * TILE_PX, y),
            toad_right: false,
            phase: Phase::Box(0),
            timer: 0,
            message,
            printed: 0,
            cleared_from: BOX_ROWS,
            item: None,
            opened: false,
            chest_lid: None,
            exit: None,
            choice,
            kind: toad.row >> 4,
        })
    }

    /// The item is out or the visit is ending: the player is held.
    pub fn busy(&self) -> bool {
        self.item.is_some() || self.exit.is_some()
    }

    /// The item panel of the exit (drawn as the map's; BG0 VOFS, cursor), once it has begun.
    pub fn exit_panel(&self) -> Option<&Inventory> {
        self.exit.as_ref().map(|e| &e.panel)
    }

    /// The exit's fade: how much is taken off each colour channel (0-32, as
    /// `GameOverMenu::fade`).
    pub fn fade(&self) -> Option<u8> {
        let t = self.exit.as_ref()?.frame;
        (t >= EXIT_FADE).then(|| ((t - EXIT_FADE) / 2 + 1).min(FADE_STEPS) as u8 * 4)
    }

    /// Box rows drawn and not cleared.
    pub fn box_rows(&self) -> u8 {
        let drawn = match self.phase {
            Phase::Box(n) => n,
            _ => BOX_ROWS,
        };
        drawn.min(self.cleared_from)
    }

    /// Cells of the message printed so far, in box tiles (`sma4_assets::TOAD_TEXT_AT` first):
    /// 0xF0 starts the next row, 0xFE leaves a cell blank.
    pub fn text_cells(&self) -> Vec<(u32, u32)> {
        let (mut col, mut row) = (0, 0);
        let mut out = Vec::new();
        for &b in &self.message[..self.printed] {
            match b {
                NEWLINE => (col, row) = (0, row + 1),
                SKIP => col += 1,
                END => break,
                _ => {
                    if row + 1 < self.cleared_from as u32 {
                        out.push((col, row));
                    }
                    col += 1;
                }
            }
        }
        out
    }

    /// One frame. `pressed` / `held` are the player's buttons (cleared while frozen).
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        player: &mut Player,
        level: &mut Level,
        items: &[u8],
        pressed: Buttons,
        frozen: bool,
        camera_y: i32,
        frame: u32,
        rand: u8,
    ) -> Event {
        let mut ev = Event::default();
        if let Some(e) = &mut self.exit {
            e.frame += 1;
            if e.panel.state != inventory::State::Menu {
                e.panel.step(Buttons::empty(), &mut Vec::new());
            }
            ev.leave = e.frame >= EXIT_FRAMES;
            return ev;
        }
        self.toad_right = self.toad.0 - player.frame().0 < 1;
        self.timer = self.timer.saturating_sub(1);
        for _ in 0..2 {
            self.step_toad();
        }
        if self.item.is_none() && !self.opened && !frozen && pressed.contains(Buttons::B) {
            self.open_chest(player, level, camera_y, rand);
            // 0x0804A9A0: the item comes out.
            if self.item.is_some() {
                self.sounds.play(crate::sound::HOUSE_ITEM);
            }
        }
        if let Some(item) = &mut self.item {
            item.timer = item.timer.saturating_sub(1);
            item.visible = false;
            if item.vy == ITEM_VY {
                if item.timer != 0 {
                    // 0x0804FF38: two rows of the box cleared a frame, bottom up; Toad
                    // stops talking.
                    self.cleared_from = self.cleared_from.min(2 * (item.timer - 1));
                    if item.timer == 4 {
                        self.phase = Phase::Idle;
                    }
                    return ev;
                }
                self.chest_lid = Some((item.x & !7, CHEST_Y));
                // The page buffer under the lid: no chest any more.
                let (tx, ty) = (item.x >> 4, CHEST_Y / TILE_PX);
                for (i, low) in OPEN_LID.into_iter().enumerate() {
                    if let Some(m) = level.metatile(tx + i as i32, ty) {
                        level.set_quiet(tx + i as i32, ty, m & 0xFF00 | low);
                    }
                }
            }
            if item.timer == 0 {
                if item.vy >= 0 {
                    // Sound 0x11; the exit starts (0x03003772, 0x03003CAA = 1): the panel's
                    // first step this frame, its cursor on the last item (0x0800737C).
                    self.sounds.play(crate::sound::HOUSE_GOT);
                    self.item = None;
                    let mut panel = Inventory::open();
                    let last = items.iter().rposition(|&i| i != 0).unwrap_or(0).min(inventory::SLOTS - 1);
                    (panel.row, panel.col) = (last / inventory::PER_ROW, last % inventory::PER_ROW);
                    panel.step(Buttons::empty(), &mut Vec::new());
                    self.exit = Some(Exit { frame: 0, panel });
                    return ev;
                }
                // 0x08049E80: up only.
                item.y += item.vy * 16;
                item.vy += 1;
                if item.vy < 0 {
                    item.visible = true;
                    return ev;
                }
                item.timer = ITEM_SHOW;
                ev.got = Some(item.kind);
            }
            item.visible = frame & 0xC != 0;
        }
        ev
    }

    /// Toad's phase handler (0x0816F440[+0x3B]).
    fn step_toad(&mut self) {
        match self.phase {
            Phase::Box(n) => {
                if n + 1 >= BOX_ROWS {
                    self.phase = Phase::Text;
                    self.timer = TEXT_DELAY;
                } else {
                    self.phase = Phase::Box(n + 1);
                }
            }
            Phase::Text => {
                if self.timer != 0 {
                    return;
                }
                let b = self.message.get(self.printed).copied().unwrap_or(END);
                self.printed += 1;
                if b == END {
                    self.phase = Phase::Idle;
                }
                if crate::sound::is_letter(b) {
                    self.sounds.play(crate::sound::LETTER);
                }
                self.timer = TEXT_STEP;
            }
            Phase::Idle => {}
        }
    }

    /// 0x0809E39C / 0x080A7B9C.
    fn open_chest(&mut self, player: &mut Player, level: &Level, camera_y: i32, rand: u8) {
        let fx = player.frame().0;
        let lo = fx & 0xFF;
        let py = player.px().1;
        // TODO(re): the probe is 0x03007820 + 0x0D; the cell at the body's lower half is
        // assumed here.
        let probe = level.collision_id((fx + 8).div_euclid(TILE_PX), (py + player.height() - 8).div_euclid(TILE_PX));
        if !player.on_ground
            || !probe.is_some_and(|id| CHEST_IDS.contains(&id))
            || (0x58..0x60).contains(&lo)
            || (0x80..0x88).contains(&lo)
        {
            return;
        }
        let i = if lo < 0x60 {
            0
        } else if lo < 0x88 {
            1
        } else {
            2
        };
        player.vx = 0;
        self.opened = true;
        self.item = Some(ChestItem {
            kind: chest_item(self.choice, rand),
            x: CHEST_X[i],
            y: (camera_y + ITEM_SCREEN_Y) << 8,
            vy: ITEM_VY,
            timer: ITEM_WAIT,
            visible: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house() -> ToadHouse {
        let list = [EnemySpawn { kind: TOAD, col: 0x0C, row: 0x03, ..Default::default() }];
        // "Hi" / "!"
        ToadHouse::new(&list, vec![0x10, 0x11, NEWLINE, SKIP, 0x12, END], HIDDEN_CHOICE).unwrap()
    }

    #[test]
    fn chest_items_come_from_the_rom_tables() {
        assert_eq!(chest_item(HIDDEN_CHOICE, 0x37), WARP_WHISTLE);
        // World 1's map houses: mushroom, flower or leaf by the random byte's low nibble
        // (mGBA: 0x5A -> the fire flower).
        assert_eq!(chest_item(7, 0x5A), 2);
        let got: Vec<u8> = (0..16).map(|r| chest_item(7, r)).collect();
        assert_eq!(got, [1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1]);
        // The white houses: the P-Wing in odd worlds, the Anchor in even ones (World 2-2).
        assert_eq!(chest_item(white_house_choice(0), 0x5A), inventory::P_WING);
        for r in 0..16 {
            assert_eq!(chest_item(white_house_choice(1), r), inventory::ANCHOR);
        }
    }

    #[test]
    fn toad_stands_at_y_0x100_plus_the_rows_low_byte() {
        assert_eq!(house().toad, (0xC0, 0x130));
    }

    #[test]
    fn box_takes_four_frames_then_text_one_byte_every_four() {
        let mut h = house();
        h.step_toad();
        h.step_toad();
        assert_eq!(h.box_rows(), 2);
        for _ in 0..3 {
            h.step_toad();
            h.step_toad();
        }
        assert_eq!(h.box_rows(), BOX_ROWS);
        assert_eq!(h.phase, Phase::Text);
        let mut frames = 0;
        while h.phase != Phase::Idle {
            h.timer = h.timer.saturating_sub(1);
            h.step_toad();
            h.step_toad();
            frames += 1;
        }
        assert_eq!(frames, TEXT_DELAY as u32 + 5 * TEXT_STEP as u32);
        assert_eq!(h.text_cells(), [(0, 0), (1, 0), (1, 1)]);
    }
}
