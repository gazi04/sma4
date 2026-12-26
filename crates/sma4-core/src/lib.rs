//! Deterministic game logic. No Bevy, no floats, no wall-clock time: the same input
//! sequence must always produce the same state so it can be diffed against an emulator.

pub mod advance_coin;
pub mod airship;
pub mod ending;
pub mod autoscroll;
pub mod blocks;
pub mod boom_boom;
pub mod castle;
pub mod camera_zones;
pub mod crusher;
pub mod doors;
pub mod coins;
pub mod dust;
pub mod enemies;
pub mod fire;
pub mod fortress;
pub mod goal;
pub mod input;
pub mod inventory;
pub mod larry;
pub mod level;
pub mod obj;
pub mod lifts;
pub mod map_objects;
pub mod map_stars;
pub mod pipes;
pub mod player;
pub mod rng;
pub mod screens;
pub mod ship;
pub mod sky;
pub mod spade;
pub mod title;
pub mod world_map;
pub mod sound;
pub mod status;
pub mod suit_loss;
pub mod toad_house;
pub mod warp;
pub mod wand;
pub mod water;

/// Fireball knockouts score 100 (0x08093560 with popup 5); star chains stop growing at
/// the 9th (0x080488E4 caps +0x107 at 8).
const FIRE_POPUP: u8 = 5;
const STAR_CHAIN_MAX: u16 = 8;
/// A grab block breaking (0x080518A8).
const SOUND_BLOCK_BREAK: u8 = 0x5D;
/// The P-switch timer once pressed (0x08026C8C: 0x84 becomes 0x7F).
const PSWITCH_TIME: u8 = 0x7F;
/// 0x0809A450: the P-switch's screen shake, 0x10 frames.
const SHAKE_PSWITCH: u8 = 0x10;
/// Frames the player holds after coming out of a door (see `enter_area`).
const DOOR_ARRIVAL_HOLD: u8 = 1;
/// The first frames in a new area, on which neither the player nor the objects move (mGBA,
/// 0x180 and 0x040, 0x03003AE8 = 0 and 1): out of a pipe he starts after them, and an
/// enemy by a door takes its first step on the third.
const ARRIVAL_HOLD: u8 = 2;
/// The clock's first frame in a new area is the one with 0x03003AE8 = 4 (the port's frame
/// 3): 1-3 still draw it (0x03003DCF bit 3; mGBA, both ways through 0x18E's and 0x18F's
/// doors).
const AREA_DRAW_FRAMES: u8 = 3;
/// 0x08172C2C: the shake's offsets.
const SHAKE_STEPS: [i32; 8] = [0, 2, 3, 1, 0, -2, -3, -1];

pub use blocks::{Bump, CoinPop, HitFrom, HitOutcome, Item, ItemPhase};
pub use coins::Sparkle;
pub use enemies::{Contact, Enemy, EnemyState, Spawner};
pub use goal::{EndCoin, Goal};
pub use input::Buttons;
pub use level::Level;
pub use pipes::{AreaRequest, Pipe};
pub use player::{Form, Player};
pub use screens::{Dying, GameOver, GameOverMenu, MenuChoice, Screen};
pub use status::{ScorePopup, Status};
pub use sound::{SoundStart, SoundX};
pub use world_map::{MapPhase, WorldMap};

/// GBA frame rate: 16.78 MHz CPU clock / 280_896 cycles per frame.
pub const FRAME_HZ: f64 = 16_777_216.0 / 280_896.0;

pub const SCREEN_W: u32 = 240;
pub const SCREEN_H: u32 = 160;

/// Frame y below the camera's top at which a fall ends the life (0x080952F0).
const FALL_OUT_Y: i32 = 0xD8;

/// The horizontal scroll's state (0x0809869C): camera x, the player's screen x after it
/// (+0x14), which way it faces (+0x104 bit 6), and the facing and speed it last saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scroll {
    x: i32,
    screen: i32,
    left: bool,
    facing: bool,
    /// 0x03003AFE: the side the last scroll went to (true left).
    side: bool,
}

/// 0x0809869C: the player's screen x it keeps, its speeds by |speed| >> 4 (0x08172D6F), and
/// the jump beyond which the port snaps the camera (a new area or a pipe).
const SCROLL_SCREEN: i32 = 0x70;
const SCROLL_SPEEDS: [i32; 8] = [2, 2, 3, 4, 5, 6, 7, 7];
const SCROLL_SNAP: i32 = 0x10;

/// Whole-game state. Grows as subsystems are reverse engineered; layout follows the
/// original RAM structures where that keeps state diffs against the emulator simple.
#[derive(Debug, Default, Clone)]
pub struct Game {
    /// Frames since power-on.
    pub frame: u32,
    pub input: InputState,
    pub level: Level,
    pub player: Player,
    /// Where the player respawns after falling out of the level, in pixels.
    pub spawn: (i32, i32),
    /// Blocks currently bouncing. The ROM has three slots for these.
    pub bumps: Vec<Bump>,
    pub items: Vec<Item>,
    pub coin_pops: Vec<CoinPop>,
    /// Effects left by collected level coins.
    pub sparkles: Vec<Sparkle>,
    /// Puffs behind a skidding player.
    pub skid_dust: dust::SkidDust,
    /// World, lives, clock, coins, score and score popups.
    pub status: Status,
    pub enemies: Vec<Enemy>,
    /// Fireballs from Venus Fire Traps (projectile slots 0x03007848 + 0x8EC).
    pub fireballs: Vec<enemies::Fireball>,
    /// Pieces of broken bricks (effect slots 0x03007848 + 0x7E0).
    pub debris: Vec<blocks::BrickDebris>,
    /// Fire Mario's fireballs (player projectile slots 0x03007848 + 0xAD4 / + 0xAE8).
    pub player_fireballs: Vec<fire::PlayerFireball>,
    /// The ROM's random bytes (0x03003878), stepped every frame.
    pub rng: rng::Rng,
    /// Boomerang Bros' boomerangs (the same projectile slots).
    pub boomerangs: Vec<enemies::Boomerang>,
    /// Hammer Bros' hammers (the same projectile slots).
    pub hammers: Vec<enemies::Hammer>,
    /// Micro-Goombas from the 0x74 Paragoomba (the same projectile slots).
    pub micro_goombas: Vec<enemies::MicroGoomba>,
    /// Suits lost to a hit (projectile slots 14..0, type 9).
    pub suit_losses: Vec<suit_loss::SuitLoss>,
    pub spawner: Spawner,
    /// Goomba pipes in range (generator slots 0x03007848 + 0xA54).
    pub goomba_pipes: Vec<enemies::GoombaPipe>,
    /// Frames of invulnerability left after taking a hit.
    pub invulnerable: u16,
    /// The objects stand still this frame (0x03007848 + 0xBD1, set by 0x08094780 between the
    /// player's update and theirs): he changes form, is held by a hit, or has died in it.
    paused: bool,
    /// The hold after a door (`DOOR_ARRIVAL_HOLD`): the player's main does not run at all, so
    /// his timers and the dither hold too.
    arriving: bool,
    /// Frames left of `ARRIVAL_HOLD`.
    arrival_hold: u8,
    /// Status-bar "P" blink counter (0x03003852), counted down while the P-meter is full.
    pub p_blink: u8,
    /// The level's clock in seconds (0 = none).
    pub time_limit: u16,
    /// Map, level or game over.
    pub screen: Screen,
    /// The death sequence, while it runs.
    pub dying: Option<Dying>,
    /// The level as entered, to restart it after a lost life.
    start: Option<(Level, Vec<sma4_assets::EnemySpawn>)>,
    /// Bumped whenever the level is restored, so views can redraw it all.
    pub level_generation: u32,
    /// The goal card from the enemy list: where it waits to be spawned, then the object.
    goal_spawn: Option<(i32, i32)>,
    pub goal: Option<Goal>,
    /// Course clear: the camera, frozen when the card was touched (0x03003D0F bit 7 stops
    /// the scroll update 0x08026C8C).
    pub goal_camera: Option<(i32, i32)>,
    /// Coins the enemies turned into at the goal, and how many have paid out (chain).
    pub end_coins: Vec<EndCoin>,
    end_coin_chain: u16,
    /// The world map, when its assets are there; without it the map screen just waits for
    /// A / Start and restarts the last level.
    pub world_map: Option<WorldMap>,
    /// A spot entered on the map: the host loads its level and calls `play`.
    pub pending_level: Option<sma4_assets::MapNode>,
    /// The player in a pipe (drawn behind the tiles meanwhile); everything else waits.
    pub pipe: Option<Pipe>,
    /// A pipe led to the other area: the host loads it and calls `enter_area`.
    pub pending_area: Option<AreaRequest>,
    /// The fade out after a pipe's way in (mode 0x1D): frames left, and the area asked for
    /// when it ends.
    pub switch_fade: u8,
    switch_to: Option<AreaRequest>,
    /// World 1-3's warp trigger (type 0x07), in a level that has one.
    warp_trigger: Option<toad_house::WarpTrigger>,
    /// The trigger fired, or a map Toad House was entered: the host loads this Toad House
    /// and calls `enter_house` (`enter_map_house` when `house_choice` is set).
    pub pending_house: Option<u16>,
    /// A map Toad House's chest choice (0x03003CAF: the enemy word's high byte & 0x7F).
    pub house_choice: Option<u8>,
    /// The house was entered from the map.
    map_house: bool,
    /// The house is the white Toad House (map object 10): the host takes the map houses'
    /// list (`toad_house::MAP_HOUSE`'s) for it, Toad speaks `house_toad_kind`'s message.
    pub white_house: bool,
    /// In a Toad House.
    pub house: Option<toad_house::ToadHouse>,
    /// The spade panel's game (`sma4_assets::SpadeAsset`); without it the spade is just
    /// left again.
    pub spade_data: Option<sma4_assets::SpadeAsset>,
    pub spade: Option<spade::Spade>,
    /// Its wins in a row (0x03002CD8 / D9).
    pub spade_streak: spade::Streak,
    /// The title screen's graphics, maps and tables (`sma4_assets::TitleAsset`); without
    /// them QUIT starts a new game on the map straight away.
    pub title_data: Option<std::sync::Arc<sma4_assets::TitleAsset>>,
    pub title: Option<title::Title>,
    /// The player is frozen (+0x40, 0x080A8000): only drawn; counts down.
    freeze: u8,
    /// Items got (0x03002C2E, inventory item ids), used from the map's item panel.
    pub inventory: Vec<u8>,
    /// The map's item panel, open (L on the map, `inventory`).
    pub item_panel: Option<inventory::Inventory>,
    /// The Warp Whistle's whirlwind and wave (`warp`).
    pub warp: Option<warp::Warp>,
    /// The whistle reached World 9: the host loads that world's map (0x03002A69) and calls
    /// `enter_world`.
    pub pending_world: Option<u8>,
    /// A Starman used on the map: the next level starts with it (player +0x5C).
    pub pending_star: bool,
    /// The puff of an item used on the map (0x08005E10): a cell of
    /// `sma4_assets::map_puff_path` and the map spot (y, x) it covers.
    pub item_puff: Option<(u32, u8, u16)>,
    /// The anchors used, a bit per world (0x03002D4C).
    pub anchors: u16,
    /// The music box, two bits per world (0x03002D50): 2 when used, one less at each way
    /// back from a level (0x080270B8); the world's walkers sleep while not 0.
    pub music_box: u16,
    /// Player +0x105 & 0xC0 as the level loader leaves it (0x08014F20, `level_exit_kind`):
    /// a way back from a level counts the music box down only with 0 or 0xC0.
    exit_kind: u8,
    /// Where the item's puff goes (map +0x63 / +0x64).
    puff_spot: (u8, u16),
    /// Autoscroll scripts from the ROM (`sma4_assets::AutoscrollScripts`); without them a
    /// level's autoscroll never starts.
    pub autoscroll_scripts: Option<sma4_assets::AutoscrollScripts>,
    /// The running autoscroll, which the camera follows.
    pub autoscroll: Option<autoscroll::Autoscroll>,
    /// Falling lifts (World 1-4).
    pub lifts: Vec<lifts::Lift>,
    /// How far the game has been played (0x03002C85): the Advance Coin only appears once
    /// it is not 0 (the game has been beaten).
    pub progress: u8,
    /// The level's Advance Coins, its coin counter (0x030037A0) and quota (0x0300379F).
    pub advance_coins: Vec<advance_coin::AdvanceCoin>,
    pub level_coins: u8,
    pub coin_quota: u8,
    /// The quota entry's map reward kind (0x0300379E: 1 the white Toad House, 2 the coin
    /// ship; 0 without a quota entry).
    pub coin_reward: u8,
    /// An Advance Coin has been hit in this level (0x03007848 + 0xE67).
    pub advance_taken: bool,
    /// Each world's end room (`sma4_assets::read_end_rooms`), where end-of-level pipes lead.
    pub end_rooms: Option<[sma4_assets::EndRoom; sma4_assets::WORLDS]>,
    /// The pipe the player is in is an end-of-level pipe.
    pipe_to_end: bool,
    /// The pipe entered is a transit pipe within the area (`pipes::transit`).
    pipe_transit: bool,
    /// Water splashes (effect slots 0x03007848 + 0x888) and air bubbles (+ 0x858).
    pub splashes: Vec<water::Splash>,
    pub bubbles: Vec<water::Bubble>,
    /// Objects' splashes alternate between the last two slots (0x03007848 + 0xC94).
    splash_turn: u8,
    /// Vertical camera triggers of the enemy list (World 1-5).
    pub camera_zones: camera_zones::CameraZones,
    /// The horizontal scroll (`camera_scroll`), once the level has run a frame.
    scroll: Option<Scroll>,
    /// The mini-fortress: Podoboos, Roto-Discs and their effects, Boom Boom and his ball,
    /// the treasure chest, the crushing ceiling.
    pub podoboos: Vec<fortress::Podoboo>,
    pub discs: Vec<fortress::RotoDisc>,
    pub embers: Vec<fortress::Ember>,
    pub lava_splashes: Vec<fortress::LavaSplash>,
    pub sparks: Vec<fortress::Spark>,
    pub puffs: Vec<fortress::Puff>,
    pub boom_boom: Option<boom_boom::BoomBoom>,
    pub ball: Option<boom_boom::Ball>,
    pub chest: Option<fortress::Chest>,
    /// The chest's item (list type 0x1AA, 0x0300379D) and level effect 7 (0x03003CF7).
    chest_item: u8,
    /// Level effect 7's countdown to the end of the level (+0xBE9).
    exit_timer: u8,
    /// Level effect 7 is on (list type 0x166, 0x03003CF7 = 7): a chest comes once the
    /// Bros and their projectiles are gone (0x0804D12C).
    chest_effect: bool,
    /// The P-switch's timer (0x03003CF8): 0x7F when pressed, -1 every fourth frame; coins
    /// and bricks swap while it runs.
    pub pswitch: u8,
    /// The screen shake's counter (0x03007820 + 0x0B, 0x10 from the P-switch), -1 a frame.
    shake: u8,
    /// This frame's shake (0x03003768): added to the level layer's and the objects' y on
    /// the screen (BG1 VOFS and 0x03003CE0), not to the far layers or the status bar.
    pub shake_y: i32,
    /// Invisible 1-Up blocks hit during this visit (0x02001C20, cleared when a level is
    /// entered from the map by 0x08017170): (level id, cell, used metatile). The object
    /// stream loaders (0x08017FC0) put them back used when their area is loaded again.
    hidden_used: Vec<(u16, (i32, i32), u16)>,
    /// The airship's stormy sky (scene 2: its cloud bands, lightning and front clouds).
    pub sky: Option<sky::Sky>,
    /// Sound effects started this frame, as the ROM's sound ids (0x080E7D54's argument,
    /// `sound`), with where each one's position comes from.
    pub sounds: sound::SoundLog,
    /// The same starts with the positions 0x080E7D54 reads (`sound::pan` / `volume` make
    /// them pan and volume); the host plays the extracted renderings.
    pub sound_starts: Vec<sound::SoundStart>,
    /// 0x03002D7C: the screen x the last positioned start wrote, read again by the starts
    /// that write none.
    sound_x: i16,
    /// A map object's battle: the item its chest holds (0x0300379D).
    pub battle: Option<u8>,
    pub crusher: Option<crusher::Crusher>,
    /// The ceiling's shift the player last stood on its blocks with.
    crusher_carry: Option<i32>,
    /// How far they carried him in the last step, 1/256 px.
    carried: i32,
    /// Camera x limits set by objects (min: player +0xA0, max: +0x9E).
    camera_limits: (Option<i32>, Option<i32>),
    /// Boom Boom's intro holds the player (+0x40 = 0xFF).
    boss_freeze: bool,
    /// The ball was touched: the clock tally (`goal::tally`) and the frames to the map.
    pub fortress_clear: Option<goal::ClockTally>,
    /// 0x03003D0F set by Boom Boom's burst or the opened chest: the clock (0x080044B8) holds.
    clock_stopped: bool,
    /// The 8 px column (x & 0xF8) the background was last drawn from (0x03003AFF), and
    /// whether this frame draws a new one (0x03003DCF bit 3): see `step_columns`.
    drawn_column: Option<(bool, i32)>,
    drawing_column: bool,
    /// Frames after an area's load that still draw it (`AREA_DRAW_FRAMES`).
    area_draw: u8,
    /// The castle's tables and messages (`sma4_assets::CastleAsset`); without them the
    /// throne room is an empty room.
    pub castle_data: Option<std::sync::Arc<sma4_assets::CastleAsset>>,
    /// The King's throne room (list type 0x1A9).
    pub throne: Option<castle::Throne>,
    /// Hardware sprites of the objects whose draw routines are ported as they are, in GBA
    /// screen pixels and OAM order (`obj`); the host draws them from the room's OBJ VRAM.
    pub obj_sprites: Vec<obj::ObjSprite>,
    /// The airship's cannons, cannonballs, smoke and propellers (`ship`).
    pub ship: ship::Ship,
    /// The autoscroll's step this frame (0x03003877 / 0x03003876), px.
    scroll_step: (i32, i32),
    /// The screen between the castle's rooms (`castle::Curtain`), and the room it leads to.
    pub curtain: Option<castle::Curtain>,
    curtain_to: Option<AreaRequest>,
    /// The airship's intro (level 0x202, start kind 6).
    pub intro: Option<airship::Intro>,
    /// The background's scroll when a room sets it itself (GBA screen origin), instead of
    /// following the camera.
    pub bg_scroll: Option<(i32, i32)>,
    /// Thrown up onto the airship's deck (start kind 7, player +0x45 = 4): the speed byte.
    landing: Option<i8>,
    /// Larry Koopa in his cabin (object 0x0E) and his rings (`larry`).
    pub larry: Option<larry::Larry>,
    /// Larry's wand falling in his cabin (projectile 0x10, `wand`).
    pub wand: Option<wand::Wand>,
    /// The wand caught: Larry's states 3-4, "LEVEL CLEARED!" and the clock tally.
    pub wand_clear: Option<wand::Cleared>,
    /// The bumped wand's sparkles (effect 6, `wand::Sparkle`).
    pub wand_sparkles: Vec<wand::Sparkle>,
    /// The tail's hit star (0x03007848 + 0xC03, `wand::HitStar`).
    pub hit_star: Option<wand::HitStar>,
    /// A Tanooki statue's touch of the wand: the burst (0xC08) and the smoke (effect 1).
    pub statue_burst: Option<wand::StatueBurst>,
    pub wand_smoke: Option<ship::Smoke>,
    /// How many of `obj_sprites` go in front of the player (their OAM entries come before
    /// his); the rest go behind.
    pub obj_front: usize,
    /// The level's layers show nothing (their camera is on empty rows: Larry's state 5).
    pub level_hidden: bool,
    /// BG colour 0 (BGR555) when a sequence sets it, instead of the level's backdrop.
    pub backdrop: Option<u16>,
    /// After a world's castle (`ending`): the level's end, the throne room with the King
    /// changed back, the Princess's letter and "WORLD n CLEAR!".
    pub ending: Option<ending::Ending>,
    /// The letter's and the save screen's video state and tables
    /// (`sma4_assets::EndingAsset`); without them the castle's end goes back to the map.
    pub ending_data: Option<std::sync::Arc<sma4_assets::EndingAsset>>,
}

/// Autoscroll kind of the crushing ceiling (row >> 4).
const CRUSHER_KIND: u8 = 3;

/// Player +0x105 & 0xC0 as the level loader 0x08014F20 sets it, by the level's object
/// stream: 0x40 for 0x0815B574 (level 0x102, the map's Toad Houses), 0xC0 for 0x0815BA83
/// (0x106, the hidden and the white Toad House), 0x80 for 0x081628A0 (0x240, Toad's spade
/// room), 0 for the rest.
fn level_exit_kind(level: u16) -> u8 {
    match level {
        0x102 => 0x40,
        0x106 => 0xC0,
        0x240 => 0x80,
        _ => 0,
    }
}

/// The post-hit timer +0x3C (0x0804A5F4), -1 with each draw of the player (0x080A6E0C).
const INVULNERABLE_FRAMES: u16 = 0x71;

/// +0x40 on each frame of a hit's hold (0x08094780).
const HIT_HOLD_FREEZE: u8 = 2;

/// Bump-block slots (0x03007848 + 0x690 / 0x700 / 0x770).
const MAX_BUMPS: usize = 3;

/// Held/pressed tracking, done once per frame like the original's input poll.
#[derive(Debug, Default, Clone, Copy)]
pub struct InputState {
    pub held: Buttons,
    pub pressed: Buttons,
}

impl Game {
    pub fn new() -> Self {
        Self::default()
    }

    /// Status-bar P-meter (0x08003BEC): six arrows lit by meter bits 0-5, and the "P",
    /// lit while the meter is full on frames where the blink counter has bit 3 set.
    pub fn p_meter_display(&self) -> ([bool; 6], bool) {
        let m = self.player.p_meter;
        let arrows = std::array::from_fn(|i| m >> i & 1 != 0);
        (arrows, m & 0x40 != 0 && self.p_blink & 8 != 0)
    }

    pub fn enter_level(&mut self, level: Level, spawn: (i32, i32), enemies: &[sma4_assets::EnemySpawn]) {
        // The form the restored throne room's message is picked by (the spawn resets it).
        let form = self.player.form.id();
        self.start = Some((level.clone(), enemies.to_vec()));
        self.dying = None;
        self.exit_kind = level_exit_kind(level.id);
        self.level = level;
        // The deck's scene 2 (0x080247C4 -> 0x08024650) starts its sky.
        self.sky = (self.level.start_kind == airship::LANDING_KIND).then(sky::Sky::default);
        self.spawner = Spawner::new(enemies);
        self.enemies.clear();
        self.fireballs.clear();
        self.micro_goombas.clear();
        self.suit_losses.clear();
        self.player_fireballs.clear();
        self.boomerangs.clear();
        self.hammers.clear();
        self.debris.clear();
        self.pswitch = 0;
        self.shake = 0;
        self.shake_y = 0;
        self.hidden_used.clear();
        self.goomba_pipes.clear();
        self.ship = ship::Ship::default();
        self.scroll_step = (0, 0);
        self.player.stuck = 0;
        self.invulnerable = 0;
        self.paused = false;
        self.arriving = false;
        self.arrival_hold = 0;
        self.spawn = spawn;
        self.player = Player::spawn(spawn.0, spawn.1);
        self.bumps.clear();
        self.items.clear();
        self.coin_pops.clear();
        self.sparkles.clear();
        self.skid_dust = dust::SkidDust::default();
        self.goal_spawn = enemies.iter().find(|e| e.kind == goal::GOAL).map(|e| goal::spawn_px(e.col, e.row));
        self.goal = None;
        self.goal_camera = None;
        self.end_coins.clear();
        self.end_coin_chain = 0;
        self.pipe = None;
        self.pending_area = None;
        self.warp_trigger = toad_house::WarpTrigger::find(enemies);
        self.pending_house = None;
        self.house = None;
        self.freeze = 0;
        self.autoscroll = None;
        self.lifts.clear();
        // The counter, the quota and the hit flag belong to the level, not the area
        // (0x08017170 clears them on the way back to the map; `enter_area` keeps them).
        self.advance_coins.clear();
        self.level_coins = 0;
        self.coin_quota = 0;
        self.coin_reward = 0;
        self.advance_taken = false;
        self.splashes.clear();
        self.bubbles.clear();
        self.podoboos.clear();
        self.discs.clear();
        self.embers.clear();
        self.lava_splashes.clear();
        self.sparks.clear();
        self.puffs.clear();
        self.boom_boom = None;
        self.ball = None;
        self.chest = None;
        self.chest_item = 0;
        self.exit_timer = 0;
        self.chest_effect = false;
        self.crusher = None;
        self.crusher_carry = None;
        self.carried = 0;
        self.level.shift = None;
        self.camera_limits = (None, None);
        self.boss_freeze = false;
        self.fortress_clear = None;
        self.clock_stopped = false;
        self.drawn_column = None;
        self.drawing_column = false;
        self.area_draw = 0;
        self.scroll = None;
        self.camera_limits = fortress::start_limits(enemies, self.camera().0, self.player.frame().0);
        let start_y = self.level.start_camera_y.unwrap_or(0);
        self.camera_zones =
            camera_zones::CameraZones::new(enemies, self.level.camera, start_y, self.level.id, self.player.frame().1);
        self.obj_sprites.clear();
        self.obj_front = 0;
        self.level_hidden = false;
        self.backdrop = None;
        self.larry = None;
        self.wand = None;
        self.wand_clear = None;
        self.wand_sparkles.clear();
        self.hit_star = None;
        self.statue_burst = None;
        self.wand_smoke = None;
        self.intro = None;
        self.landing = None;
        self.bg_scroll = None;
        self.player.forced_pose = None;
        // The throne room (0x0804B768 counts type 0x1A9 into 0x03003D12): the map's
        // airship still at the castle is world slot 0 (0x03002BBE[world * 14]).
        let world = self.status.world.saturating_sub(1);
        let airship = self.world_map.as_ref().is_none_or(|m| m.objects.slots[0].kind != 0);
        self.throne = match &self.castle_data {
            Some(d) if enemies.iter().any(|e| e.kind == castle::THRONE) => Some(castle::Throne::new(d, world, airship)),
            _ => None,
        };
        if let Some(t) = &self.throne {
            self.obj_sprites = t.sprites();
        }
        // The castle's end (0x08017170 loads the map node's level again): the room with the
        // King changed back (`ending::Restored`) instead of the first visit's.
        if matches!(self.ending, Some(ending::Ending::Leaving(_)))
            && let (Some(data), Some(castle)) = (&self.ending_data, &self.castle_data)
        {
            let r = ending::Restored::new(data.clone(), |id| castle.message(id).to_vec(), world, form);
            // Two cameras (0x08029918): the objects and the player at (0, 0x20), the BGs at
            // y 0x108: the level drawn 0xE8 px higher (`step_ending`).
            self.level.camera_x = Some((0, 0));
            self.level.camera_y = Some(ending::OBJ_CAMERA_Y);
            self.throne = None;
            self.obj_sprites = r.sprites();
            self.obj_front = 0;
            self.ending = Some(ending::Ending::Throne(r));
        }
    }

    /// The deck's start (kind 7, 0x0809F43C): the frame x's low byte 0x90, y = BG camera y +
    /// 0x80, speed -0x70, thrown up onto the deck.
    fn start_landing(&mut self, camera_y: i32) {
        let fx = (self.player.frame().0 & !0xFF) | airship::LANDING_X;
        let fy = camera_y + airship::LANDING_DY;
        self.player.set_frame_sub(fx * player::SUB, fy * player::SUB);
        self.player.on_ground = false;
        self.player.vx = 0;
        self.landing = Some(airship::LANDING_SPEED);
        self.player.forced_pose = Some(player::Pose::Jump);
    }

    /// Arrives through a pipe in the other area of the level (0x08005690): its objects
    /// and enemies, the player coming out of the pipe the pointer names. The clock, the
    /// form and the level to restart after a lost life stay as they were.
    pub fn enter_area(&mut self, level: Level, enemies: &[sma4_assets::EnemySpawn], to: &AreaRequest) {
        let (start, spawn, player) = (self.start.take(), self.spawn, self.player);
        let coins = (self.level_coins, self.coin_quota, self.coin_reward, self.advance_taken);
        let hidden = std::mem::take(&mut self.hidden_used);
        self.enter_level(level, spawn, enemies);
        (self.level_coins, self.coin_quota, self.coin_reward, self.advance_taken) = coins;
        for &(id, (tx, ty), m) in &hidden {
            if id == self.level.id {
                self.level.set(tx, ty, m);
            }
        }
        self.hidden_used = hidden;
        self.start = start;
        self.player = player;
        // The camera the ROM sets on arrival (0x08005290); an autoscroll starting there
        // starts from it.
        self.level.start_camera_y = Some(to.exit.camera_y as i32);
        pipes::place(&mut self.player, &to.exit, to.level);
        self.camera_zones.arrive(to.exit.camera_y as i32, to.exit.y as i32);
        // 0x08005290 leaves the camera 0x80 px left of the pointer's x for the limits' scan.
        let x = to.exit.x as i32;
        self.camera_limits = fortress::start_limits(enemies, (x - 0x80).max(0), x);
        // The area load (mode 0x1E, 0x08005C4C) leaves 0x03003AE8 at 0: the next frame is
        // the port's frame 0 (mGBA, World 2-2's goal room: 0, 1, 2 from the arrival on).
        self.frame = u32::MAX;
        self.area_draw = AREA_DRAW_FRAMES;
        // The airship's intro (start kind 6, 0x0809F400) and its deck (kind 7, 0x0809F43C).
        if self.level.start_kind == airship::INTRO_KIND {
            self.pipe = None;
            let anchor = enemies.iter().find(|e| e.kind == airship::ANCHOR).map(|e| (e.col, e.row));
            self.intro = Some(airship::Intro::new(self.player.frame(), anchor));
            self.level_generation = self.level_generation.wrapping_add(1);
            return;
        }
        if self.level.start_kind == airship::LANDING_KIND {
            self.pipe = None;
            self.start_landing(to.exit.camera_y as i32);
            self.level_generation = self.level_generation.wrapping_add(1);
            return;
        }
        self.arrival_hold = ARRIVAL_HOLD;
        // Through a door (exit direction 8): standing there.
        if to.exit.dir == doors::DOOR_EXIT {
            self.pipe = None;
            self.player.on_ground = true;
            // The player's main does not run on the first two frames in the new area (mGBA,
            // 0x18E's door to 0x18F: the speed dither 0x03003CED and the P-meter's timer
            // +0x69 hold from the door frame until then, and the dither did not step for
            // the switch either). The port's moves run a frame ahead of its speeds: it holds
            // one frame, and the dither and the timer hold for the other.
            self.freeze = self.freeze.max(DOOR_ARRIVAL_HOLD);
            self.arriving = true;
            self.player.dither = self.player.dither.wrapping_sub(0x70).wrapping_sub(0x70);
            if self.player.p_timer != 0 {
                self.player.p_timer += 1;
            }
        } else if to.exit.dir == pipes::SKY_EXIT {
            self.pipe = None;
            self.player.sky = player::SKY_ARRIVAL;
        } else {
            self.pipe = Some(Pipe::arrive(&mut self.player, to.exit.dir));
            // 0x0809F2B8: out of a pipe (the host loads the area between frames: the
            // player's set reaches `sounds` with the next frame).
            self.player.sounds.play(sound::PIPE);
        }
        self.level_generation = self.level_generation.wrapping_add(1);
    }

    /// Warps into a Toad House (0x03003CA0 = 5, 0x0800578C): its objects, the player at
    /// `toad_house::ARRIVAL` in the same form, no clock. `message` is Toad's message
    /// (`sma4_assets::toad_message_path`). The level to restart after a lost life stays.
    pub fn enter_house(&mut self, level: Level, enemies: &[sma4_assets::EnemySpawn], message: Vec<u8>) {
        let arrival = toad_house::ARRIVAL;
        self.enter_house_at(level, enemies, message, arrival, toad_house::HIDDEN_CHOICE);
    }

    /// The item panel being shown: the map's (L) or, in a Toad House, the exit's
    /// (`toad_house::ToadHouse::exit_panel`).
    pub fn shown_panel(&self) -> Option<&inventory::Inventory> {
        match self.screen {
            Screen::Map => self.item_panel.as_ref(),
            Screen::Level => self.house.as_ref().and_then(|h| h.exit_panel()),
            _ => None,
        }
    }

    /// Toad's kind (his message) in the house about to be entered with `list`.
    pub fn house_toad_kind(&self, list: &[sma4_assets::EnemySpawn]) -> Option<u8> {
        let extra = if self.white_house { toad_house::MAP_OBJECT_TOAD } else { 0 };
        toad_house::toad_kind(list).map(|k| k + extra)
    }

    /// A Toad House on the map (tileset 7, `pending_house` with `house_choice` set): Mario
    /// at `toad_house::MAP_ARRIVAL`; the spot is cleared when he leaves.
    pub fn enter_map_house(&mut self, level: Level, enemies: &[sma4_assets::EnemySpawn], message: Vec<u8>) {
        let choice = self.house_choice.take().unwrap_or(toad_house::HIDDEN_CHOICE);
        self.enter_house_at(level, enemies, message, toad_house::MAP_ARRIVAL, choice);
        if self.white_house
            && let Some(h) = &mut self.house
        {
            h.kind += toad_house::MAP_OBJECT_TOAD;
        }
        self.map_house = true;
        self.screen = Screen::Level;
    }

    fn enter_house_at(
        &mut self,
        level: Level,
        enemies: &[sma4_assets::EnemySpawn],
        message: Vec<u8>,
        (fx, fy): (i32, i32),
        choice: u8,
    ) {
        let (start, spawn, player) = (self.start.take(), self.spawn, self.player);
        self.enter_level(level, spawn, enemies);
        self.start = start;
        self.player = Player::spawn(fx + 2, fy + 32 - Form::Small.height());
        self.player.set_form(player.form);
        self.player.facing_left = player.facing_left;
        self.status.start_clock(0);
        self.house = toad_house::ToadHouse::new(enemies, message, choice);
        self.map_house = false;
        if self.house.is_some() {
            self.freeze = toad_house::ARRIVAL_FREEZE;
        }
        self.level_generation = self.level_generation.wrapping_add(1);
    }

    /// Top-left of a GBA-sized view following the player, clamped to the level (the view
    /// `sma4-bevy` centres on the player).
    pub fn camera(&self) -> (i32, i32) {
        let cx = self.player.centre().0;
        let (w, h) = (SCREEN_W as i32, SCREEN_H as i32);
        if let Some(i) = &self.intro {
            return (i.camera_x, airship::OBJECT_CAMERA_Y);
        }
        if let Some(a) = &self.autoscroll {
            let (x, y) = a.camera();
            return (x, y.clamp(0, (self.level.pixel_height() - h).max(0)));
        }
        let (min_x, max_x) = self.scroll_limits();
        let x = match self.scroll {
            Some(s) => s.x.clamp(min_x, max_x),
            None => (cx - w / 2).clamp(min_x, max_x),
        };
        let y = self.level.camera_y.unwrap_or(self.camera_zones.y);
        (x, y)
    }

    /// A block's item and a lift take object slots from the same pool as the list's
    /// enemies (the highest free from 0xE, 0x0804B768), after the list has spawned that
    /// frame (checked in mGBA, World 2-2: the wood block's item in slot 0xC, the Piranha
    /// Plant then in 0xB; the lift in 0xE, the Cheep Cheeps below it; the off-screen test
    /// 0x0804A0C4 is phased by the slot).
    fn slot_items(&mut self) {
        let used = |g: &Self| -> Vec<u8> {
            g.enemies.iter().map(|e| e.slot).chain(g.items.iter().map(|i| i.slot)).chain(g.lifts.iter().map(|l| l.slot)).chain(g.spawner.band_slots()).collect()
        };
        for i in 0..self.items.len() {
            if self.items[i].slot == enemies::NO_SLOT {
                self.items[i].slot = enemies::top_free_slot(used(self).into_iter());
            }
        }
        for i in 0..self.lifts.len() {
            if self.lifts[i].slot == enemies::NO_SLOT {
                self.lifts[i].slot = enemies::top_free_slot(used(self).into_iter());
            }
        }
    }

    fn scroll_limits(&self) -> (i32, i32) {
        let w = SCREEN_W as i32;
        let (min_x, max_x) = self.level.camera_x.unwrap_or((0, (self.level.pixel_width() - w).max(0)));
        let (min_x, max_x) = (self.camera_limits.0.unwrap_or(min_x), self.camera_limits.1.unwrap_or(max_x));
        (min_x, max_x.max(min_x))
    }

    /// The horizontal scroll of 0x0809869C, after the player's move. The player's screen x
    /// is held at 0x70 (0x6F..0x70 while the scroll faces right, 0x70..0x71 while it faces
    /// left, player +0x104 bit 6), but the camera moves at most 0x08172D6F[|speed + slope
    /// push (+0x1C + +0x47)| >> 4] px a frame, 1 more while last frame's screen x (+0x14)
    /// was off 0x6F..0x71. It faces left / right when the screen x is not 0x70 and the
    /// facing (+0x60 bit 6) is last frame's (+0x23): by the speed's sign, at speed 0 by the
    /// facing. mGBA, 0x59: the camera of a whole clear and of runs back and forth, every
    /// frame, once the whirlwind's pull moves Mario 4 px in a frame it lags 1 px.
    /// The ROM scrolls after the move and the speed update, before the collision: speed and
    /// facing are `Player::look_ahead`'s (mGBA, 0x040: turning round, the last px he drifts
    /// on do not scroll).
    /// During the tail whip (+0x6A), which turns him every few frames, only the speed's sign
    /// counts, and the camera does not wait for a turn.
    // TODO(re): the look-ahead (+0x104 bit 7, 0x10), the offset +0xBE, and a whirlwind's
    // hold (0x03007820 + 9) and catch (0x030038C5), which steer it by the push.
    fn scroll_step(&mut self) {
        let (min_x, max_x) = self.scroll_limits();
        let w = SCREEN_W as i32;
        let target = (self.player.scroll_centre() - w / 2).clamp(min_x, max_x);
        let v = self.player.scroll_vx() / player::UNIT + self.player.slope_push();
        let facing = self.player.scroll_facing();
        let Some(mut s) = self.scroll.filter(|s| (target - s.x).abs() <= SCROLL_SNAP) else {
            self.scroll = Some(Scroll { x: target, screen: SCROLL_SCREEN, left: facing, facing, side: false });
            return;
        };
        // Screen x of the player's frame, as the ROM keeps it.
        let screen = SCROLL_SCREEN + target - s.x;
        let spin = self.player.whip != 0;
        if screen != SCROLL_SCREEN {
            if v != 0 && (spin || facing == s.facing) {
                s.left = v < 0;
            } else if !spin && facing == s.facing {
                s.left = facing;
            }
        }
        let near = (SCROLL_SCREEN - 1..=SCROLL_SCREEN + 1).contains(&s.screen);
        let step = SCROLL_SPEEDS[((v.unsigned_abs() >> 4) as usize).min(7)] + !near as i32;
        let (lo, hi) = if s.left { (SCROLL_SCREEN, SCROLL_SCREEN + 1) } else { (SCROLL_SCREEN - 1, SCROLL_SCREEN) };
        // Turning round (+0x60 != +0x23), 0x0809869C jumps past the x scroll to 0x080992A6
        // (unless he stands on an object, 0x030038C5): the camera waits a frame (mGBA, 0x18E
        // and 0x18F: each change between Left and Right held).
        let d = if facing != s.facing && !spin && self.player.riding.is_none() {
            0
        } else if screen > hi {
            s.side = false;
            (screen - hi).min(step)
        } else if screen < lo && (s.left || s.x != 0) {
            s.side = true;
            (screen - lo).max(-step)
        } else {
            // Facing left at screen x 0x71 is the branch that scrolls right, by 0.
            s.side = s.left && screen < hi;
            0
        };
        s.x = (s.x + d).clamp(min_x, max_x);
        s.screen = SCROLL_SCREEN + target - s.x;
        s.facing = facing;
        self.scroll = Some(s);
    }

    /// 0x0808CAEC with the star: every projectile touching the player becomes a puff.
    fn puff_projectiles(&mut self) {
        use fortress::{Puff, PuffSlot};
        let before = self.puffs.len();
        let player = &self.player;
        let puffs = &mut self.puffs;
        self.fireballs.retain(|f| {
            let hit = f.touches(player);
            if hit {
                puffs.push(Puff::from_projectile(f.px(), PuffSlot::Fireball));
            }
            !hit
        });
        self.boomerangs.retain(|b| {
            let hit = b.touches(player);
            if hit {
                puffs.push(Puff::from_projectile(b.px(), PuffSlot::Slot(b.slot)));
            }
            !hit
        });
        self.hammers.retain(|h| {
            let hit = h.touches(player);
            if hit {
                puffs.push(Puff::from_projectile(h.px(), PuffSlot::Slot(h.slot)));
            }
            !hit
        });
        // 0x0808CAEC plays sound 0x7F for each slot it turns into a puff, from the
        // projectile's screen x, before 0x0808CA84.
        let cam_x = self.camera().0;
        for p in &self.puffs[before..] {
            self.sounds.push_at(sound::KICK, p.x - cam_x);
        }
    }

    /// Projectile slots held by puffs: all of them, those of fire plants' fireballs, and
    /// the numbered ones.
    fn puff_slots(&self) -> (usize, usize, Vec<u8>) {
        use fortress::PuffSlot;
        let held = self.puffs.iter().filter(|p| p.slot != PuffSlot::None).count();
        let fire = self.puffs.iter().filter(|p| p.slot == PuffSlot::Fireball).count();
        let numbered = self.puffs.iter().filter_map(|p| if let PuffSlot::Slot(s) = p.slot { Some(s) } else { None }).collect();
        (held, fire, numbered)
    }

    /// The player takes a hit: big shrinks to small, small dies.
    pub fn hurt(&mut self) {
        // 0x0804A5F4 ignores hits while the star (+0x3D) or the Tanooki's statue (+0x52)
        // runs.
        if self.invulnerable > 0
            || self.dying.is_some()
            || self.player.transforming()
            || self.player.star != 0
            || self.player.statue != 0
        {
            return;
        }
        let form = self.player.form;
        if self.player.hurt() {
            self.invulnerable = INVULNERABLE_FRAMES;
            // 0x0804A5F4 -> 0x0804A420: a lost suit floats away.
            if let Some(s) = suit_loss::SuitLoss::new(form, self.player.x, self.player.y)
                && self.suit_losses.len() < suit_loss::SLOTS
            {
                self.suit_losses.push(s);
            }
        } else {
            self.die();
            if let Some(d) = &mut self.dying {
                d.hit = true;
            }
        }
    }

    /// Starts the death sequence (0x0804A474); everything else stops meanwhile.
    pub fn die(&mut self) {
        if self.dying.is_none() {
            self.sounds.push(sound::DEATH);
            self.player.vx = 0;
            self.player.vy = 0;
            self.dying = Some(Dying::new());
        }
    }

    /// The player's splash and bubbles (0x0809F4C8 on going in or out, 0x08089B4C while
    /// in), then the effects' own update (0x0808A5B8, 0x08089E9C).
    fn step_water(&mut self, held: Buttons) {
        if let Some(change) = self.player.splash {
            // 0x0809F4C8: the sound only with the speed upward (leaving the water).
            if self.player.vy < 0 {
                self.sounds.push_at(sound::SPLASH, self.player.frame().0 - self.camera().0);
            }
            self.splashes.retain(|s| s.slot != 0);
            self.splashes.push(water::Splash::player(&self.player, &self.level));
            if self.player.vy >= 0 && change == player::WaterChange::In {
                let rng = &self.rng;
                water::dive(&mut self.bubbles, &self.player, |i| rng.byte(i));
            }
        }
        // Those two hold with the objects.
        if self.paused {
            return;
        }
        if self.player.in_water {
            let moving = held.contains(Buttons::A) || held.contains(Buttons::LEFT) || held.contains(Buttons::RIGHT);
            water::breathe(&mut self.bubbles, &self.player, moving, self.frame);
        }
        let frame = self.frame;
        self.splashes.retain_mut(|s| s.step(frame));
        let level = &self.level;
        self.bubbles.retain_mut(|b| b.step(level));
    }

    /// Spawns the goal card when its column comes up (`enemies::Spawner`) and runs it; touching it starts the
    /// course clear (0x080684D4).
    fn step_goal(&mut self) {
        if let Some((x, y)) = self.goal_spawn
            && self.spawner.take_goal()
        {
            self.goal = Some(Goal::spawn(x, y, &self.player, self.frame));
            self.goal_spawn = None;
        }
        let camera = self.camera();
        let Some(g) = &mut self.goal else { return };
        if !g.step(&self.player, camera, &mut self.status.clock, self.frame).touched {
            return;
        }
        let card = g.card_id();
        self.goal_camera = Some(camera);
        // Stomp chain cleared (player +0x5A = 0); the coins count their own chain.
        self.player.stomp_chain = 0;
        self.end_coin_chain = 0;
        self.status.add_card(card);
        // 0x080684D4: the course clear's sounds; a row of three alike adds 0x21; all from
        // the player's screen x (+0x14).
        let player_x = self.player.frame().0 - self.camera().0;
        for id in sound::COURSE_CLEAR {
            self.sounds.push_at(id, player_x);
        }
        let c = self.status.cards;
        if c[2] != 0 && c[0] == c[2] && c[1] == c[2] {
            self.sounds.push_at(sound::CARDS_MATCH, player_x);
        }
        // 0x0806833C: every other object becomes a puff of smoke and a coin (sound 0x5F).
        let before = self.end_coins.len();
        for e in &mut self.enemies {
            if e.end_level() {
                let (x, y) = e.px();
                self.end_coins.push(EndCoin::new(x, y));
            }
        }
        for i in self.items.drain(..) {
            let (x, y) = i.px();
            self.end_coins.push(EndCoin::new(x, y));
        }
        // 0x0806833C: from the (last) coin's screen x.
        if let Some(c) = self.end_coins[before..].last() {
            self.sounds.push_at(sound::COIN, c.px().0 - self.camera().0);
        }
    }

    /// A mini-fortress list entry whose column came up.
    fn spawn_fortress(&mut self, s: &sma4_assets::EnemySpawn) {
        match s.kind {
            fortress::PODOBOO => self.podoboos.push(fortress::Podoboo::spawn(s)),
            fortress::ROTO_DISC | fortress::ROTO_DISC_CCW => self.discs.push(fortress::RotoDisc::spawn(s)),
            boom_boom::BOOM_BOOM => {
                self.boom_boom = Some(boom_boom::BoomBoom::spawn(
                    s.col as i32 * level::TILE_PX,
                    s.row as i32 * level::TILE_PX,
                    self.level.id,
                    self.status.world,
                ))
            }
            larry::LARRY => self.larry = Some(larry::Larry::spawn(s.col as i32 * level::TILE_PX, s.row as i32 * level::TILE_PX)),
            fortress::CAMERA_MAX | fortress::CAMERA_MIN => {
                self.camera_limits = fortress::camera_limit(s, self.camera().0, self.camera_limits);
            }
            fortress::CHEST => self.chest = Some(fortress::Chest::spawn(s)),
            // 0x0804B768: the record's row byte.
            fortress::CHEST_ITEM => self.chest_item = s.row,
            fortress::CHEST_EXIT => self.chest_effect = true,
            _ => {}
        }
    }

    /// The fortress's objects for this frame; true if one hurt the player.
    fn step_fortress(&mut self) -> bool {
        let frame = self.frame;
        let mut hurt = false;
        let (px, py) = self.player.px();
        let pbox = (px, py, player::HITBOX_W, self.player.height());
        let star = self.player.star != 0;
        let cam_x = self.camera().0;
        for (i, p) in self.podoboos.iter_mut().enumerate() {
            let ev = p.step(&self.level, frame, self.rng.byte(i));
            if ev.jumped {
                // 0x0805548C: from its screen x.
                self.sounds.push_at(sound::PODOBOO, p.px().0 - cam_x);
            }
            self.embers.extend(ev.ember.map(fortress::Ember::new));
            self.lava_splashes.extend(ev.splash.map(fortress::LavaSplash::new));
            if p.touches(pbox) {
                if star {
                    p.knock_out();
                    let (x, y) = p.px();
                    self.status.chain_popup(x, y, self.player.star_chain.min(STAR_CHAIN_MAX));
                    self.player.star_chain += 1;
                } else {
                    hurt = true;
                }
            }
        }
        let height = self.level.pixel_height();
        self.podoboos.retain(|p| p.px().1 < height + 32);
        for d in &mut self.discs {
            d.step();
            hurt |= d.touches(pbox) && !star;
        }
        self.embers.retain_mut(|e| e.step());
        self.lava_splashes.retain_mut(|s| s.step());
        self.sparks.retain_mut(|s| s.step(frame));
        self.puffs.retain_mut(|p| p.step());

        let camera_x = self.camera().0;
        let had_ball = self.ball.is_some();
        if let Some(b) = &mut self.boom_boom {
            let (bx, by) = b.px();
            let touching = b.touches(&self.player);
            if star && touching && let Some(ball) = b.star_hit() {
                self.status.chain_popup(bx, by, self.player.star_chain.min(STAR_CHAIN_MAX));
                self.player.star_chain += 1;
                self.sparks.extend(fortress::Spark::burst(b.x, b.y));
                self.ball = Some(ball);
                self.boom_boom = None;
                self.clock_stopped = true;
                self.sounds.push_at(sound::BOOM_BOOM_BURST, bx - camera_x);
                return hurt;
            }
            // 0x03003AE8 is the port's frame + 1, as for the enemies (mGBA, 0x18E: his leap's
            // speed eases on its odd frames, 0x23, 0x25, ...).
            let ev = b.step(&self.level, &self.player, camera_x, self.player.on_ground, touching, frame.wrapping_add(1));
            if let Some(c) = ev.lock_camera {
                self.camera_limits = (Some(c), Some(c));
                // 0x0806CFEC: scroll mode 2's window from where the camera is.
                self.camera_zones.rebase();
                // Speed 0 every frame he waits for Mario to land. The ROM's next move goes by
                // it, before the held direction speeds him up again (mGBA, 0x18E: Right held
                // in the air there, x stays 0xA65F0), and so does the first one after the
                // intro.
                self.player.vx = 0;
                self.player.object_vx = Some(0);
                if b.phase == 1 {
                    self.boss_freeze = true;
                }
            }
            for &(m, (tx, ty)) in &ev.blocks {
                self.level.set(tx, ty, m);
            }
            if !ev.puffs.is_empty() {
                // 0x0806D280: with the puffs, 4 steps before the block; 0x03002D7C = 0 first.
                self.sounds.push_at(sound::BOOM_BOOM_BLOCK, 0);
            }
            self.puffs.extend(ev.puffs.iter().copied().map(fortress::Puff::new));
            if ev.camera_step {
                self.camera_limits = (self.camera_limits.0.map(|x| x + 1), self.camera_limits.1.map(|x| x + 1));
            }
            if ev.fight {
                self.boss_freeze = false;
            }
            if let Some(kind) = ev.stomped {
                self.sounds.push_at(sound::STOMP, bx - camera_x);
                // The next move goes by it as set (mGBA, 0x18E: 3 px up, then speed 0xD5).
                self.player.object_speed(boom_boom::STOMP_BOUNCE, false);
                self.player.on_ground = false;
                self.status.popup(bx, by, kind);
            }
            hurt |= ev.hurt_player && !star;
            if let Some(ball) = ev.burst {
                self.sounds.push_at(sound::BOOM_BOOM_BURST, bx - camera_x);
                self.clock_stopped = true;
                self.sparks.extend(fortress::Spark::burst(b.x, b.y));
                self.ball = Some(ball);
                self.boom_boom = None;
            }
        }
        // Player fireballs: five beat him (+0x36).
        if let Some(b) = &mut self.boom_boom {
            let bx = b.px().0;
            for f in &mut self.player_fireballs {
                let (fx, fy) = f.px();
                if f.live() && b.fireball_touches((fx, fy, 8, 8)) {
                    b.fireball();
                    f.hit();
                    // 0x0808B2F0: from the object's screen x.
                    self.sounds.push_at(sound::KICK, bx - camera_x);
                }
            }
        }
        // 0x0806DF60: while the touched ball is there (the tally and its 0x40 frames), the
        // player stands still.
        self.player.stand_still |= self.fortress_clear.is_some();
        // The burst makes the ball in Boom Boom's slot: its main starts the frame after.
        if had_ball
            && let Some(ball) = &mut self.ball
            && ball.step(&self.level, &self.player)
        {
            // 0x0806DF60: the map is to open Boom Boom's lock (0x03003872).
            if let Some(map) = &mut self.world_map {
                map.lock = ball.lock;
            }
            // 0x0806DDD4: course clear music 0x21, the clock stops and is counted.
            self.fortress_clear = Some(goal::ClockTally::new(
                boom_boom::BALL_TALLY_DELAY,
                boom_boom::BALL_TALLY_POINTS,
                self.status.clock,
                goal::LINE_BALL,
            ));
            self.ball = None;
        }
        // 0x0804D12C: no projectile and no Bro left, a chest drops in on the far side
        // (camera + 0xC0, or + 0x30 with the player right of 0x80).
        if self.chest_effect
            && self.chest.is_none()
            && self.exit_timer == 0
            && self.fireballs.is_empty()
            && self.micro_goombas.is_empty()
            && self.boomerangs.is_empty()
            && self.hammers.is_empty()
            && self.puffs.iter().all(|p| p.slot == fortress::PuffSlot::None)
            && !self.enemies.iter().any(|e| enemies::is_bro(e.kind))
        {
            let x = self.camera().0 + if self.player.x < fortress::CHEST_SIDE * player::SUB { 0xC0 } else { 0x30 };
            self.chest = Some(fortress::Chest::at(x, fortress::CHEST_DROP_Y));
        }
        if let Some(c) = &mut self.chest {
            let item = self.battle.unwrap_or(self.chest_item);
            let mut ev = c.step(&self.level, item, pbox);
            // The chest's appearing and opening from its screen x (0x08069DBC, 0x08069C54);
            // its item's rise writes none (0x08069AC8).
            let chest_x = c.px().0 - camera_x;
            for (id, _) in ev.sounds.drain() {
                if id == sound::CHEST_ITEM {
                    self.sounds.push(id);
                } else {
                    self.sounds.push_at(id, chest_x);
                }
            }
            self.puffs.extend(ev.puff.map(fortress::Puff::new));
            self.clock_stopped |= ev.opened;
            if let Some(item) = ev.got {
                self.inventory.push(item);
                self.chest = None;
                self.exit_timer = fortress::CHEST_EXIT_FRAMES;
            }
        }
        // 0x08092BF0: nothing runs while the player is busy (+0x3E / +0x3B: a hit's shrink,
        // a power-up), the spike test included (checked in mGBA, 0x18F).
        if let Some(c) = &mut self.crusher
            && !self.paused
        {
            // 0x0809290C: the thud at the bottom (a null position). Stepped with
            // 0x03003AE8, the port's frame + 1 as for the enemies (mGBA, whole run of
            // 0x18F: the ceiling's speed first steps on the eighth frame after it starts).
            if c.step(frame.wrapping_add(1)) {
                self.sounds.push_x(sound::THUD, SoundX::Null);
            }
            self.level.shift = Some((c.split_y(), c.camera_shift()));
            self.level.camera_y = Some(c.base());
            // 0x08092030: the head against the spikes: the raw map byte (page buffers
            // 0x08136134, no second-plane mapping) against the class's hurt tile
            // 0x08172E36 and spikes 0x08172E1A.
            let (fx, fy) = self.player.frame();
            let head = if self.player.form == Form::Small { crusher::HEAD_SMALL } else { crusher::HEAD_BIG };
            let y = fy + head - c.camera_shift();
            let byte = self.level.metatile((fx + 8).div_euclid(level::TILE_PX), y.div_euclid(level::TILE_PX)).map(|m| m as u8);
            if byte.is_some_and(|b| b == self.level.hurt_tile() || self.level.is_spike(b)) {
                hurt = true;
            }
        }
        hurt
    }

    /// 0x0800CFF4: when the camera (as the last frame left it) has crossed into another 8 px
    /// column, or scrolls the other way (0x03003AFE: the other side's column), this frame
    /// draws it and 0x0802917C leaves the status bar (0x08004A60), and so the clock, alone:
    /// a second lasts longer while the screen scrolls (mGBA, 0x18E: about 59 frames
    /// walking, 41 standing).
    fn step_columns(&mut self) {
        let column = (self.scroll.is_some_and(|s| s.side), self.camera().0 & 0xF8);
        self.drawing_column = self.drawn_column.replace(column).is_some_and(|c| c != column) || self.area_draw != 0;
        self.area_draw = self.area_draw.saturating_sub(1);
    }

    /// The clock's frame (0x080044B8), wherever the player's update ends: the ROM asks
    /// whether he is held (0x03003D08) before that update, so the clock still runs on the
    /// frame he goes into a pipe or a door (mGBA, 0x18E). Running out of time kills him.
    fn step_clock(&mut self) {
        if !self.drawing_column && !self.clock_stopped && self.landing.is_none() && self.status.tick_clock() {
            self.die();
        }
    }

    /// The end of a fortress: the ball's tally then the map (cleared), or the chest's
    /// countdown then the map (not cleared). The player keeps moving meanwhile. True once
    /// the level is over.
    fn step_fortress_end(&mut self) -> bool {
        if self.exit_timer != 0 {
            self.exit_timer -= 1;
            if self.exit_timer == 0 {
                // A battle won: its map object is gone.
                if self.battle.take().is_some()
                    && let Some(map) = &mut self.world_map
                {
                    map.battle_won();
                }
                self.music_box_countdown();
                self.to_map(world_map::Arrival::Walk);
                return true;
            }
            return false;
        }
        let Some(t) = &mut self.fortress_clear else { return false };
        let (points, done) = t.step(&mut self.status.clock);
        self.status.add_score(points);
        if done {
            self.fortress_clear = None;
            self.finish_level();
        }
        done
    }

    /// 0x0809E40C's probes 2, 1, 0 (probe 3, the upper wall one, never grabs) on the grab
    /// block's cell (code 0x32) with B pressed and nothing carried (0x0809A450 ->
    /// 0x0809A63C): the cell takes tile change 2 and the block is held (`Enemy::grab_block`).
    /// Probes (dy, dx) from 0x08172D77: small or crouching from index 0x26, big from 6, + 0x10
    /// moving up, + 8 facing left (0x080A1D78, here by the speed, or the frame's parity
    /// standing still).
    fn try_grab_block(&mut self, pressed: Buttons) {
        let p = &self.player;
        if p.carrying || !pressed.contains(Buttons::B) || p.statue != 0 || p.transforming() {
            return;
        }
        let small = p.form == Form::Small || p.crouch;
        let up = p.vy < 0;
        let left = p.vx < 0 || (p.vx == 0 && self.frame & 1 == 0);
        // Probes 0, 1, 2 by (small, up, left).
        let probes: [(i32, i32); 3] = match (small, up, left) {
            (true, false, false) => [(32, 4), (32, 11), (27, 13)],
            (true, false, true) => [(32, 4), (32, 11), (27, 2)],
            (true, true, false) => [(16, 8), (16, 8), (27, 13)],
            (true, true, true) => [(16, 8), (16, 8), (27, 2)],
            (false, false, false) => [(32, 4), (32, 11), (27, 14)],
            (false, false, true) => [(32, 4), (32, 11), (27, 1)],
            (false, true, false) => [(6, 8), (6, 8), (27, 14)],
            (false, true, true) => [(6, 8), (6, 8), (27, 1)],
        };
        let (fx, fy) = p.frame();
        for &(dy, dx) in probes.iter().rev() {
            let (tx, ty) = ((fx + dx).div_euclid(level::TILE_PX), (fy + dy).div_euclid(level::TILE_PX));
            if self.level.metatile(tx, ty).is_some_and(|m| m & 0xFF == blocks::GRAB_BLOCK_TILE) {
                let m = self.level.rules.final_metatile[blocks::GRAB_BLOCK_TILE_CHANGE - 1];
                self.level.set(tx, ty, m);
                self.enemies.push(enemies::Enemy::grab_block(&self.player));
                self.player.carrying = true;
                return;
            }
        }
    }

    /// A grab block that hit a wall goes (0x08052034); on the screen it breaks into four
    /// pieces with sound 0x5D (0x080518A8; drawn as a brick's pieces, its own projectile 0x13
    /// not being ported).
    fn shatter_grab_blocks(&mut self) {
        let camera = self.camera();
        let mut pieces = Vec::new();
        self.enemies.retain(|e| {
            if !e.shattered {
                return true;
            }
            let (x, y) = e.px();
            // On the screen (+0x1B | +0x14 clear).
            if (-0x10..0x100).contains(&(x - camera.0)) {
                pieces.push((x, y));
            }
            false
        });
        for (x, y) in pieces {
            self.debris.push(blocks::BrickDebris::new(x.div_euclid(level::TILE_PX), y.div_euclid(level::TILE_PX)));
            // 0x080518A8: from the block's screen x.
            self.sounds.push_at(SOUND_BLOCK_BREAK, x - camera.0);
        }
    }

    /// Coins and debris from a block hit.
    /// The P-switch (0x0809A450): a feet probe on it flattens it (tile change 9, a puff,
    /// sound 0x67), shakes the screen (0x03007820 + 0x0B = 0x10) and starts the swap:
    /// 0x84, which 0x08026C8C turns into 0x7F the next frame; 0x08094AB4 then counts it
    /// down on frames where 0x03003AE8 & 3 == 0 (the last step at once), about 508 frames.
    /// Which probes press it is 0x08172BE3[(0x03007820 + 0x32 ? 0x20 : 0) + probe - 3 +
    /// player +0x8E] == 1 (probes 0 / 1 only): with slopes (0x03003CF4) the loop
    /// 0x0809A7E8 (+0x32 = 1) passes only probe 0, the frame's (8, 0x20); without, the
    /// loop 0x0809E40C (+0x32 = 0) passes both feet probes, (4, 0x20) and (11, 0x20), and
    /// none while rising (its head probes then). mGBA (1-1, frame x 0x7E5..0x7FB over the
    /// switch at column 127): pressed on the landing frame. Not ported: its music.
    fn step_pswitch(&mut self) {
        if self.pswitch != 0 && (self.pswitch == 1 || self.frame & 3 == 0) {
            self.pswitch -= 1;
        }
        let (fx, fy) = self.player.frame();
        let probes: &[i32] = if self.level.has_slopes() { &[8] } else { &[4, 11] };
        let ty = (fy + 32).div_euclid(level::TILE_PX);
        let hit = probes
            .iter()
            .map(|dx| (fx + dx).div_euclid(level::TILE_PX))
            .find(|&tx| self.level.seen(tx, ty) == Some(blocks::PSWITCH));
        if self.player.on_ground && let Some(tx) = hit {
            let flat = self.level.rules.final_metatile[blocks::PSWITCH_PRESSED_TILE_CHANGE - 1];
            self.level.set(tx, ty, flat);
            self.puffs.push(fortress::Puff::new((tx * level::TILE_PX, ty * level::TILE_PX)));
            self.pswitch = PSWITCH_TIME;
            self.shake = SHAKE_PSWITCH;
            self.sounds.push_at(sound::P_SWITCH, fx - self.camera().0);
        }
        self.level.set_pswitch(self.pswitch != 0);
        self.step_shake();
        self.camera_zones.shake(self.shake_y);
    }

    /// 0x08095790, after the player's collision: while the counter runs, the offset
    /// 0x08172C2C[(counter & 3) | 4 when the camera y less 0x20 has its low byte's top bit
    /// set, or is near the level's bottom] (counter before the -1), else 0. mGBA (1-1,
    /// camera y 0x110): 0, -1, -3, -2 four times from the press frame.
    fn step_shake(&mut self) {
        self.shake_y = 0;
        if self.shake == 0 {
            return;
        }
        let cam = self.camera().1;
        let up = if cam < 0x20 {
            false
        } else if cam < self.camera_zones.bottom() - 0xA2 {
            (cam - 0x20) & 0x80 != 0
        } else {
            true
        };
        self.shake_y = SHAKE_STEPS[(self.shake & 3) as usize | if up { 4 } else { 0 }];
        self.shake -= 1;
    }

    /// `probe_y`: a head or tail hit's probe line (`Player::head_probe_y`, `tail_probe_y`),
    /// where a coin starts from; `None` for a shell's, from the block's top.
    fn block_outcome(&mut self, tx: i32, ty: i32, outcome: HitOutcome, probe_y: Option<i32>) {
        // The block's sound: an item coming out (0x080A077C / 0x080A1634), the bump of one
        // with nothing left (0x08084EB8), the brick breaking (0x080A0024); a coin's own.
        // All from the player's screen x (+0x14), whoever hit the block.
        let player_x = self.player.frame().0 - self.camera().0;
        match outcome {
            HitOutcome::Item | HitOutcome::Hidden | HitOutcome::Switch => self.sounds.push_at(sound::SPROUT, player_x),
            HitOutcome::Nothing => self.sounds.push_at(sound::BUMP, player_x),
            HitOutcome::Broken { .. } => self.sounds.push_at(SOUND_BLOCK_BREAK, player_x),
            HitOutcome::Coin => {}
        }
        let coin = match outcome {
            HitOutcome::Coin => true,
            HitOutcome::Broken { coin } => {
                // 0x080A0024: 10 points (0x030038AC = 1) and the pieces.
                self.status.add_score(1);
                self.debris.push(blocks::BrickDebris::new(tx, ty));
                coin
            }
            // 0x080A0234: the puff on the cell above, where the P-switch now sits.
            HitOutcome::Switch => {
                self.puffs.push(fortress::Puff::new((tx * level::TILE_PX, (ty - 1) * level::TILE_PX)));
                false
            }
            HitOutcome::Item | HitOutcome::Nothing | HitOutcome::Hidden => false,
        };
        if coin {
            // 0x0808A62C: from the coin's screen x (the block's column | 4).
            self.sounds.push_at(sound::COIN, tx * level::TILE_PX + 4 - self.camera().0);
            self.status.add_coin();
            self.level_coins = self.level_coins.wrapping_add(1);
            self.coin_pops.push(match probe_y {
                Some(y) => CoinPop::new(tx, y),
                None => CoinPop::at_block(tx, ty),
            });
        }
    }

    /// One frame of the course clear: the player walks off, coins pay out, the goal runs
    /// its texts and clock tally; then back to the map.
    fn step_course_clear(&mut self, camera: (i32, i32)) {
        let stop = Goal::player_stopped(&self.player, camera);
        self.player.goal_walk(&self.level, self.frame, stop);
        self.skid_dust.step(&self.player);
        let (level, frame) = (&mut self.level, self.frame);
        let player = &mut self.player;
        self.bumps.retain_mut(|b| !b.step(level, player, false).1);
        let (level, player) = (&*level, &self.player);
        self.enemies.retain_mut(|e| e.step(level, player, frame));
        Self::step_coin_pops(&mut self.coin_pops, &mut self.status, camera, false);
        self.sparkles.retain_mut(|s| s.step(frame));
        let mut paid = Vec::new();
        self.end_coins.retain_mut(|c| {
            let alive = c.step();
            if !alive {
                paid.push(c.px());
            }
            alive
        });
        for (x, y) in paid {
            // 0x0808EFD4: from the coin's screen x.
            self.sounds.push_at(sound::GOAL_COIN, x - self.camera().0);
            self.status.add_coin();
            let kind = (goal::COIN_POPUP + self.end_coin_chain).min(status::POPUP_1UP as u16) as u8;
            self.status.popup(x, y, kind);
            self.end_coin_chain += 1;
        }
        let mut leave = false;
        if let Some(g) = &mut self.goal {
            let ev = g.step(&self.player, camera, &mut self.status.clock, self.frame);
            self.status.add_score(ev.points);
            leave = ev.leave;
        }
        self.status.step_popups(self.frame);
        if leave {
            self.finish_level();
        }
    }

    /// 0x08092214: at the screen's edges (frame screen x < 5 or > 0xDF) the player moves at
    /// least (left edge) or at most (right edge) as fast as the scroll, `speed`.
    fn push_along(&mut self, speed: i32) {
        let sx = self.player.frame().0 - self.camera().0;
        let p = &mut self.player;
        let push = (sx < autoscroll::EDGE_LEFT && p.vx < speed) || (sx > autoscroll::EDGE_RIGHT && p.vx > speed);
        // TODO(re): 0x08092214 also clears byte +0 of the player struct when the speeds
        // have the same sign; done to this port's x fraction it would stop the push.
        if push {
            p.vx = speed;
        }
        // TODO(re): the ROM's clamp at the screen's left edge is not located; friction
        // between pushes would otherwise let the player drift off it.
        if sx < 0 {
            p.x -= sx * player::SUB;
        }
    }

    /// The Toad House's frame; true once the visit is over (back on the map).
    fn step_house(&mut self, pressed: Buttons, frozen: bool) -> bool {
        let camera_y = self.camera().1;
        let Some(h) = &mut self.house else { return false };
        let ev = h.step(&mut self.player, &mut self.level, &self.inventory, pressed, frozen, camera_y, self.frame, self.rng.byte(0));
        if let Some(item) = ev.got {
            self.inventory.push(item);
        }
        // The item (+0x40 = 2 every frame) and the exit (0x08007594) hold the player.
        if h.busy() {
            self.freeze = self.freeze.max(toad_house::ITEM_FREEZE);
        }
        if ev.leave {
            // A map house's spot is done (mGBA: tile 0x40 after the visit); the hidden one
            // leaves 1-3 not cleared, Mario back on its spot.
            self.house = None;
            let white = std::mem::take(&mut self.white_house);
            if std::mem::take(&mut self.map_house)
                && let Some(map) = &mut self.world_map
            {
                // The white house's object goes; the cell Mario is on stays as it was.
                if white {
                    map.house_visited();
                } else {
                    map.clear_here_later();
                }
            }
            self.music_box_countdown();
            self.to_map(world_map::Arrival::Walk);
            return true;
        }
        false
    }

    /// The throne room's frame (0x08093CBC from the object loop); true once Mario leaves.
    fn step_throne(&mut self) -> bool {
        let (Some(t), Some(d)) = (&mut self.throne, &self.castle_data) else { return false };
        let leave = t.step(d, self.input.pressed);
        self.obj_sprites = t.sprites();
        match leave {
            // 0x08094140: the map's slot 1 becomes the airship (kind 2), slot 0 empty, and
            // the area switch 3 to the room's junction (the airship's intro, level 0x202).
            Some(castle::Leave::Airship) => {
                if let Some(map) = &mut self.world_map {
                    map.objects.slots[1].kind = castle::MAP_AIRSHIP;
                    map.objects.slots[0].kind = 0;
                }
                self.throne = None;
                self.obj_sprites.clear();
                self.curtain_to = pipes::destination(&self.level, &self.player);
                self.curtain = Some(castle::Curtain::new(castle::CurtainKind::MarioStart));
                true
            }
            // 0x03003851 = 0, sub-state 0x1B: back to the map.
            Some(castle::Leave::Map) => {
                self.throne = None;
                self.obj_sprites.clear();
                self.to_map(world_map::Arrival::Walk);
                true
            }
            None => false,
        }
    }

    /// Between the castle's rooms: the level is held while the curtain runs; the next room
    /// is asked for on its load frame. True while it holds the game.
    fn step_curtain(&mut self) -> bool {
        let Some(c) = &mut self.curtain else { return false };
        let ev = c.step();
        self.obj_sprites = c.sprites();
        if ev.load {
            self.pending_area = self.curtain_to.take();
            self.pipe = self.pending_area.as_ref().map(|_| Pipe::Switching);
        }
        if !ev.done {
            return true;
        }
        self.curtain = None;
        self.obj_sprites.clear();
        false
    }

    /// The shell in the player's hands (state 4, 0x08043F0C), after the objects' update:
    /// B let go kicks it (0x080436A0, with the kick pose); a shell that woke up in a wall
    /// scores 100 (0x08093560 kind 5); touching another object knocks both out
    /// (0x08043434 -> 0x08048868, 100 points, chain 0). The player's flag 0x03007820 + 0
    /// follows.
    fn step_carried(&mut self, b_held: bool) {
        let cam_x = self.camera().0;
        for e in &mut self.enemies {
            let released = matches!(e.state, EnemyState::Carried(_)) && !b_held;
            if released {
                e.release(&self.level, &self.player);
            }
            if e.woke_stuck {
                let (x, y) = e.px();
                self.status.popup(x, y, 5);
            }
            if released {
                self.player.kick = player::KICK_POSE_FRAMES;
                // 0x080436A0: from the shell's screen x.
                self.sounds.push_at(sound::KICK, e.px().0 - cam_x);
            }
        }
        if let Some((x, y)) = enemies::carried_hits(&mut self.enemies, &self.player) {
            // 0x08043434: from the screen x of the one knocked out.
            self.sounds.push_at(sound::KICK, x - cam_x);
            self.status.chain_popup(x, y, 0);
        }
        self.player.carrying = self.enemies.iter().any(|e| matches!(e.state, EnemyState::Carried(_)));
    }

    /// The airship's deck (`ship`), after the objects as in 0x0808C4EC: smoke, then the
    /// cannonballs (a stomp bounces the player and scores the chain, 0x0808E05C), then the
    /// generators. Returns whether a ball hurt the player.
    fn step_ship(&mut self, hidden: bool) -> bool {
        if self.ship == ship::Ship::default() {
            return false;
        }
        let view = ship::View { camera: self.camera(), scroll_dy: self.scroll_step.1, counter: self.frame as u8 };
        let autoscroll = self.autoscroll.is_some();
        self.ship.step_smoke(&view, self.scroll_step.0, autoscroll);
        let camera_y = self.camera().1;
        let hits = self.ship.step_balls(&view, autoscroll, &self.player, camera_y);
        for (x, y) in &hits.stomped {
            // 0x0808E05C: from the ball's screen x.
            self.sounds.push_at(ship::SOUND_STOMP, x - view.camera.0);
            self.player.vy = ship::BALL_BOUNCE;
            self.player.on_ground = false;
            // 0x0808C8E0 -> 0x0808C850(5, 0x0809347C): the stomp chain's popup.
            self.status.ball_popup(*x, *y, self.player.stomp_chain, camera_y);
            self.player.stomp_chain += 1;
        }
        let shells = self.ship.hit_shells(&mut self.enemies, &view);
        for &((x, y), chain) in &shells.popups {
            self.status.chain_popup(x, y, chain);
        }
        if let Some((x, y)) = shells.star {
            self.hit_star = Some(wand::HitStar { x, y, timer: wand::HIT_STAR_TIME });
        }
        self.sounds.extend(shells.sounds);
        self.player.carrying = self.enemies.iter().any(|e| matches!(e.state, EnemyState::Carried(_)));
        self.ship.step_propellers(view.camera.0);
        self.obj_sprites = self.ship.sprites(&view, &self.enemies);
        let rand = self.rng.bytes();
        self.ship.step_guns(&view, &rand, &self.player, &mut self.enemies);
        if let Some(x) = self.ship.fired {
            self.sounds.push_at(ship::SOUND_SHOT, x);
        }
        // 0x08028478 after the generators: the rotating cannon's barrel turns.
        self.ship.turn_barrel(&mut self.level);
        hits.hurt && !hidden
    }

    /// Drops Larry's wand as his state 1 does once he has flown off the top (0x0807230C);
    /// debug starts (`--wand`) call this in his cabin too.
    pub fn drop_wand(&mut self) {
        self.wand = Some(wand::Wand::spawn());
    }

    /// Larry Koopa (`larry`), with the objects: his main, then his rings (with the
    /// projectiles), then the player's fireballs on him (0x0808B2F0). His and the rings'
    /// OAM entries go behind the player. True if he or a ring hurt the player.
    fn step_larry(&mut self, hidden: bool) -> bool {
        let camera = self.camera();
        let Some(l) = &mut self.larry else { return false };
        // 0x03003AE8, the port's frame + 1 as for the enemies.
        let counter = self.frame.wrapping_add(1) as u8;
        let mut view = larry::PlayerView::of(&self.player);
        view.ignore = hidden;
        // 0x03007848 + 0xBD1: everything waits while the player changes form.
        let held = self.paused;
        let ev = l.step(&self.level, &view, camera, counter, held);
        let mut hurt = ev.hurt_player;
        let larry_x = l.px().0 - camera.0;
        if ev.stomped {
            // 0x08048B3C: from his screen x.
            self.sounds.push_at(sound::STOMP, larry_x);
        }
        if ev.bounce {
            // The next move goes by it as set (mGBA: 3 px up, then speed 0xD5).
            self.player.object_speed(larry::STOMP_BOUNCE, false);
            self.player.on_ground = false;
        }
        if let Some(vx) = ev.push {
            // As the bounce: 3 px across on the next move, whatever is held.
            self.player.vx = vx;
            self.player.object_vx = Some(vx);
            // 0x080735DC: +0x70 = 8 (`Player::push_timer`).
            self.player.push_timer = larry::PUSH_TIME;
        }
        // 0x03003D0F = 0x81: the clock stops; objects in slots 4..0 become puffs.
        if ev.beaten {
            self.clock_stopped = true;
            self.enemies.iter_mut().for_each(enemies::Enemy::larry_beaten);
        }
        for f in &mut self.player_fireballs {
            if f.live() && l.fireball(f.px()) {
                f.hit();
                // 0x0808B2F0: from his screen x.
                self.sounds.push_at(sound::KICK, larry_x);
            }
        }
        // 0x0808CC9C -> 0x0808CAEC: a ring hurts; with the star it becomes a puff.
        if !hidden {
            if self.player.star != 0 {
                for at in l.take_rings_touching(&self.player) {
                    self.puffs.push(fortress::Puff::from_projectile(at, fortress::PuffSlot::None));
                }
            } else if l.ring_touches(&self.player) {
                hurt = true;
            }
        }
        self.obj_sprites = l.sprites(camera, counter);
        self.obj_front = 0;
        if ev.wand {
            self.drop_wand();
        }
        hurt
    }

    /// The wand with the projectiles (0x0808FBD0, after the objects): the player's fireballs
    /// and tail bump it (0x0808E9B0 / 0x0808EAA4), it sparkles, falls, is drawn, and the
    /// draw tests the player (0x0808CC9C -> 0x0808CAEC). Its sparkles and smoke are effects,
    /// which run before the projectiles; the tail's hit star (0x0808C114) and a statue's
    /// burst (0x08088EF4) after them (0x0808C4EC).
    fn step_wand(&mut self) {
        // In an ordinary level nothing rebuilds the OBJ list each frame: start it afresh so
        // the hit star and the statue's burst are this frame's alone.
        if !self.owns_obj_sprites() {
            self.obj_sprites.clear();
            self.obj_front = 0;
        }
        let camera = self.camera();
        let effects = self.step_wand_sparkles(camera);
        self.step_wand_projectile(camera, effects);
        let mut star = Vec::new();
        if let Some(h) = &mut self.hit_star
            && !h.step(camera, self.frame, &mut star)
        {
            self.hit_star = None;
        }
        // The block coins' follow-ups (0x0808A6DC): coin slot k writes OAM k, slots 3..0.
        star.extend(self.coin_pops.iter().rev().filter_map(|c| c.follow_up_sprite(camera)));
        // OAM 0-3: in front of everything.
        self.obj_front += star.len();
        self.obj_sprites.splice(0..0, star);
        let mut burst = Vec::new();
        if let Some(b) = &mut self.statue_burst
            && !b.step(camera, &mut burst)
        {
            self.statue_burst = None;
        }
        self.obj_sprites.extend(burst);
        // Pile Drivers (0x08051904): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::PILE_DRIVER) {
            self.obj_sprites.extend(e.pile_driver_sprites(camera, self.frame));
        }
        // Angry Suns (0x08055F78): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::ANGRY_SUN) {
            self.obj_sprites.extend(e.angry_sun_sprites(camera));
        }
        // Whirlwinds (0x08060BDC): their pieces, from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::WHIRLWIND) {
            self.obj_sprites.extend(e.whirlwind_sprites(camera));
        }
        // Thwomps (0x0806E6E4): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::THWOMP) {
            self.obj_sprites.extend(e.thwomp_sprites(camera));
        }
        // Boos (0x08046C04): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::BOO) {
            self.obj_sprites.extend(e.boo_sprites(camera));
        }
        // Chain Chomps (0x08071050): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::CHAIN_CHOMP) {
            self.obj_sprites.extend(e.chain_chomp_sprites(camera, self.frame));
        }
        // Fire Snakes (0x08047400, 0x0806FDC8): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::FIRE_SNAKE) {
            self.obj_sprites.extend(e.fire_snake_sprites(camera, self.frame));
        }
        // Green Cheep Cheeps (0x080544B8): drawn from the level's OBJ VRAM.
        for e in self.enemies.iter().filter(|e| e.kind == enemies::GREEN_CHEEP) {
            self.obj_sprites.extend(e.green_cheep_sprites(camera));
        }
        // World 2-2's lifts (0x0806B310): drawn from the level's OBJ VRAM.
        for l in self.lifts.iter().filter(|l| l.kind == lifts::RIGHT_LIFT) {
            self.obj_sprites.extend(l.sprites(camera));
        }
        // A `COIN_LIVES` Advance Coin's reward (0x08076DF4).
        self.obj_sprites.extend(self.advance_coins.iter().filter_map(|c| c.reward_sprite()));
    }

    /// 0x0808AA20: the block coins (slots 3..0). A spin's end starts the 100-points popup
    /// (0x080934B4, type 5, at the coin's x - 4 and its y kept on the screen); the slot then
    /// shows the follow-up (`step_wand` draws it).
    /// `paused`: a spinning coin holds with the objects (0x0808A974), its sparkle does not
    /// (0x0808A6DC).
    fn step_coin_pops(coin_pops: &mut Vec<CoinPop>, status: &mut Status, camera: (i32, i32), paused: bool) {
        coin_pops.retain_mut(|c| {
            if paused && c.spinning() {
                return true;
            }
            let s = c.step(camera.0);
            if s.popup {
                let (x, y) = c.popup_at(camera.1);
                status.popup_at(x, y, blocks::COIN_POPUP);
            }
            s.alive
        });
    }

    /// A scene that builds `obj_sprites` itself every frame (the deck's guns, Larry, the
    /// wand, the castle's rooms and their end).
    fn owns_obj_sprites(&self) -> bool {
        self.ship != ship::Ship::default()
            || self.larry.is_some()
            || self.wand.is_some()
            || self.throne.is_some()
            || self.curtain.is_some()
            || self.intro.is_some()
            || self.ending.is_some()
            || self.wand_clear.is_some()
    }

    /// 0x0808ED40 for the wand; `effects` are the effects' OAM entries this frame.
    fn step_wand_projectile(&mut self, camera: (i32, i32), effects: Vec<obj::ObjSprite>) {
        let Some(w) = &mut self.wand else {
            self.obj_sprites.extend(effects);
            return;
        };
        // 0x0808FB08 before the handler.
        w.count_down();
        if w.wait == 0 {
            let seen: Vec<(usize, (i32, i32))> = (self.player_fireballs.iter().enumerate())
                .filter_map(|(i, f)| f.seen_by_projectiles().map(|at| (i, at)))
                .collect();
            if let Some(k) = w.fireball_hit(seen.iter().map(|&(_, at)| at)) {
                // Sound 0x60: the fireball bursts (type 3).
                self.player_fireballs[seen[k].0].burst_by_projectile();
            }
            if w.tail_hit(&self.player) {
                self.hit_star = Some(wand::HitStar::at_tail(&self.player));
            }
        }
        self.wand_sparkles.extend(w.sparkle(camera, self.frame));
        w.statue_bounce(&mut self.player);
        w.step(&self.level);
        // Larry's step rebuilt `obj_sprites` this frame; without him (`--wand`) they are
        // the wand's alone.
        if w.gone(camera) {
            self.wand = None;
            if self.larry.is_none() {
                self.obj_sprites.clear();
                self.obj_front = 0;
            }
            self.obj_sprites.extend(effects);
            return;
        }
        let sprites = w.sprites(camera);
        self.obj_front = sprites.len();
        if self.larry.is_some() {
            self.obj_sprites.splice(0..0, sprites);
        } else {
            self.obj_sprites = sprites;
        }
        // The effects' OAM entries come after the player's (index 0x10 on).
        self.obj_sprites.extend(effects);
        // 0x0808CAEC: not while the post-hurt flash runs (+0x3C) or the player is dying.
        if self.invulnerable == 0 && self.dying.is_none() && w.touches(&self.player) {
            if self.player.statue != 0 {
                // A Tanooki statue (+0x52): it bounces off once it turns back.
                let (burst, smoke) = w.statue_touch(&mut self.player, camera);
                self.statue_burst = Some(burst);
                self.wand_smoke = Some(smoke);
                return;
            }
            // The catch: the clock stops (0x03003BB0 / 0x03003771) and is kept for the
            // tally line, the slot is freed (its OAM entries stay for this frame).
            self.wand = None;
            self.wand_clear = Some(wand::Cleared::new(self.status.clock));
            self.clock_stopped = true;
            // 0x0808CA90: the objects still around become puffs.
            for e in &mut self.enemies {
                e.wand_caught();
            }
        }
    }

    /// The wand's sparkles (0x08091F6C -> 0x08091420): one frame each, their OAM entries.
    fn step_wand_sparkles(&mut self, camera: (i32, i32)) -> Vec<obj::ObjSprite> {
        let mut out = Vec::new();
        self.wand_sparkles.retain_mut(|s| s.step(camera, false, &mut out));
        // A statue's smoke (effect 1, 0x0809054C; the camera does not move in the cabin).
        if let Some(s) = &mut self.wand_smoke {
            if s.life & 0x7F == 0 {
                self.wand_smoke = None;
            } else {
                s.life -= 1;
                s.sprites(self.frame as u8, &mut out);
            }
        }
        out
    }

    /// Larry's states 3-7 after the catch (`wand::Cleared`). While the state is 3 or more
    /// the player is held (0x08094BD8) and drawn in pose 0x0813DEE8[form] (the jump pose)
    /// with the wand over his head (0x080A83EC); from state 7 he falls 2 px a frame
    /// (0x080A8000) through the sky, the clouds rising past him. Everything else waits.
    fn step_wand_clear(&mut self) -> bool {
        let Some(c) = &mut self.wand_clear else { return false };
        // The player's update comes before the objects.
        if c.falling() {
            self.player.y += wand::FALL_STEP * player::SUB;
        }
        // The clouds are drawn (0x08071EC4) before they move.
        let clouds = c.cloud_sprites();
        let ev = c.step(&mut self.status.clock, self.frame, self.player.frame().1);
        self.status.add_score(ev.points);
        self.level_hidden = c.level_hidden;
        self.backdrop = (c.state >= 5).then_some(c.backdrop);
        // 0x08073210: speed 0.
        self.player.vx = 0;
        self.player.forced_pose = Some(player::Pose::Jump);
        let camera = self.camera();
        let (fx, fy) = self.player.frame();
        self.obj_sprites = wand::held_sprites(&self.player, (fx - camera.0, fy - camera.1), self.frame);
        // The wand's entries come before the player's, the clouds' after.
        self.obj_front = self.obj_sprites.len();
        self.obj_sprites.extend(clouds);
        let sparkles = self.step_wand_sparkles(camera);
        self.obj_sprites.extend(sparkles);
        // The object loop runs on: the puffs 0x0808CA90 left fade out.
        let (level, player, frame) = (&self.level, &self.player, self.frame);
        self.enemies.retain_mut(|e| e.step(level, player, frame));
        if ev.done {
            self.wand_clear = None;
            // 0x08073548: 0x0300386B set, mode 1 sub-state 0x1B: the castle's end
            // (`step_ending`). The sky stays up while the palette fades.
            if self.ending_data.is_some() && self.castle_data.is_some() {
                self.ending = Some(ending::Ending::Leaving(0));
                return true;
            }
            self.obj_sprites.clear();
            self.obj_front = 0;
            self.level_hidden = false;
            self.backdrop = None;
            self.player.forced_pose = None;
            self.finish_level();
        }
        true
    }

    /// The castle's end in the level (`ending`): sub-states 0x1B-0x1F (the fade, black, the
    /// throne room loading) and the restored room (0x20, 0x21). True while it holds the game.
    fn step_ending(&mut self) -> bool {
        match &mut self.ending {
            Some(ending::Ending::Leaving(t)) => {
                *t = t.saturating_add(1);
                // 0x080277EC: the map node's level again (World 1: 0x1C5, list 0xCE).
                if *t == ending::LOAD {
                    let (y, x) = self.world_map.as_ref().map_or((0, 0), |m| (m.y, m.x));
                    self.pending_level = Some(sma4_assets::MapNode {
                        y,
                        x,
                        tileset: ending::THRONE_TILESET,
                        level: ending::THRONE_LEVEL,
                        enemies: ending::THRONE_ENEMIES,
                    });
                }
                true
            }
            Some(ending::Ending::Throne(r)) => {
                // Set from the scene's first frame on (the host has the room's tiles by then).
                self.level.shift = Some((self.level.pixel_height(), ending::OBJ_CAMERA_Y - ending::BG_CAMERA_Y));
                let ev = r.step(self.frame);
                self.obj_sprites = r.sprites();
                // 0x0802A8C0 moves and draws the player (x 0x60 facing right, y from -0x100).
                self.player.x = ending::Restored::MARIO_X * player::SUB;
                self.player.y = r.mario_y;
                self.player.vx = 0;
                self.player.vy = 0;
                self.player.facing_left = false;
                self.player.forced_pose = Some(if r.mario_falling { player::Pose::EndFall } else { player::Pose::EndStand });
                if let Some(ending::RestoredEvent::Letter { item }) = ev {
                    // 0x08029C14: the world's item into the first free slot (the last one when
                    // they are all taken).
                    if item != 0 {
                        if self.inventory.len() < inventory::SLOTS {
                            self.inventory.push(item);
                        } else {
                            self.inventory[inventory::SLOTS - 1] = item;
                        }
                    }
                    if let Some(data) = &self.ending_data {
                        self.ending = Some(ending::Ending::Letter(ending::Letter::new(data.clone(), item)));
                        self.obj_sprites.clear();
                        self.player.forced_pose = None;
                        self.screen = Screen::Ending;
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The letter, its fade (sub-state 0x22) and "WORLD n CLEAR!" (0x48 / 0x49), then the
    /// next world's map (sub-state 0x0A).
    fn step_ending_screen(&mut self) {
        let (pressed, frame) = (self.input.pressed, self.frame);
        let Some(data) = self.ending_data.clone() else {
            self.ending = None;
            self.to_map(world_map::Arrival::Walk);
            return;
        };
        match &mut self.ending {
            Some(ending::Ending::Letter(l)) => {
                if l.step(pressed, frame) {
                    let video = Box::new(l.video.clone());
                    self.ending = Some(ending::Ending::Closing(0, video));
                }
            }
            Some(ending::Ending::Closing(t, video)) => {
                if ending::Ending::close(t, video) {
                    let world = self.status.world.saturating_sub(1);
                    self.ending = Some(ending::Ending::Clear(ending::WorldClear::new(data, world, frame)));
                }
            }
            Some(ending::Ending::Clear(c)) => {
                if c.step(pressed, frame) {
                    // 0x0802AA34 moved the world on; the bar kept the old one until now.
                    self.ending = None;
                    self.status.world += 1;
                    self.pending_world = Some(self.status.world - 1);
                    self.screen = Screen::Map;
                }
            }
            _ => {
                self.ending = None;
                self.to_map(world_map::Arrival::Walk);
            }
        }
    }

    /// The player is not drawn: before the restored throne room's scene starts (0x20) and
    /// after its letter.
    pub fn player_hidden(&self) -> bool {
        if self.pipe.is_some_and(Pipe::hides_player) {
            return true;
        }
        match &self.ending {
            Some(ending::Ending::Throne(r)) => !r.mario_shown(),
            Some(ending::Ending::Leaving(t)) => *t >= ending::LOAD,
            _ => false,
        }
    }

    /// The status bar is the map's (BG0 0x0300374C = 0xFF88): the throne rooms and the
    /// castle's end.
    pub fn map_bar_shown(&self) -> bool {
        match &self.ending {
            Some(ending::Ending::Throne(_)) => self.screen == Screen::Level,
            Some(ending::Ending::Clear(c)) => c.loaded(),
            _ => self.throne.is_some() && self.screen == Screen::Level,
        }
    }

    /// The airship's intro (`airship::Intro`): the player is scripted, the clock holds
    /// (the player is busy, 0x08094BD8). True while it holds the game.
    fn step_intro(&mut self) -> bool {
        let Some(intro) = &mut self.intro else { return false };
        let ev = intro.step(&mut self.player, self.frame);
        self.obj_sprites = intro.sprites();
        self.level.shift = Some((self.level.pixel_height(), intro.level_shift()));
        self.bg_scroll = Some((intro.camera_x >> 2, airship::INTRO_BG_Y));
        if ev.switch {
            self.curtain_to = pipes::destination(&self.level, &self.player);
            self.curtain = Some(castle::Curtain::new(castle::CurtainKind::Plain));
        }
        true
    }

    /// Sub-state 7 done (0x08068160): a full row of cards is used up, three of a kind
    /// giving extra lives (0x080680C4); back to the map.
    fn finish_level(&mut self) {
        if self.status.cards.iter().all(|&c| c != 0) {
            self.status.lives += goal::bonus_lives(&self.status.cards);
            self.status.cards = [0; 3];
        }
        self.goal = None;
        self.goal_camera = None;
        self.end_coins.clear();
        self.status.popups.clear();
        // The spot is cleared (0x02001420 bit, 0x08009428 redraws it at the return's
        // sub-state 9); no panel this time.
        if let Some(map) = &mut self.world_map {
            map.clear_here_later();
            // Map sub-state 0x0A (0x080108A4): enough coins for the quota leave its reward.
            map.coin_reward(self.coin_reward, self.level_coins, self.coin_quota);
        }
        self.music_box_countdown();
        self.to_map(world_map::Arrival::Walk);
    }

    /// After a death (0x080270B8): one life less, back to the map small; with no life
    /// left (lives & 0x8000), the game-over screen.
    fn lose_life(&mut self) {
        self.dying = None;
        self.battle = None;
        self.player.set_form(Form::Small);
        self.music_box_countdown();
        // Lives go below zero (0xFFFF: the bars show 0) on game over.
        self.status.lives = self.status.lives.wrapping_sub(1);
        if self.status.lives == status::NO_LIVES {
            if let Some(map) = &mut self.world_map {
                map.game_over();
            }
            // The game-over menu (0x08012458) ends the spade streak.
            self.spade_streak = spade::Streak::default();
            self.screen = Screen::GameOver(GameOver::new());
        } else {
            self.to_map(world_map::Arrival::Panel);
        }
    }

    /// QUIT's fade is over: the title screen (sub-state 9).
    pub fn show_title(&mut self) {
        self.title = self.title_data.clone().map(title::Title::new);
        self.screen = Screen::Title;
    }

    /// A new game from the title (0x0802DF94 -> sub-states 0x0A, 0x0F: a new file): World
    /// 1's map with its "WORLD 1" panel, 4 lives, nothing cleared or carried.
    fn new_game(&mut self) {
        self.status = Status::default();
        self.spade_streak = spade::Streak::default();
        self.inventory.clear();
        // A new file's save block (0x03002A60..) starts with no music box used.
        self.music_box = 0;
        self.player.set_form(Form::Small);
        if let Some(map) = &mut self.world_map {
            map.reset();
        }
        self.screen = Screen::Map;
    }

    /// Enters the level again from the map: the level as it was first entered, a fresh
    /// clock, the player at the start in its current form.
    pub fn restart_level(&mut self) {
        if let Some((level, enemies)) = self.start.clone() {
            let form = self.player.form;
            self.enter_level(level, self.spawn, &enemies);
            self.player.set_form(form);
            self.player.start(self.level.start_kind, &self.level);
        // A Starman used on the map (0x08006454: player +0x5C).
        if std::mem::take(&mut self.pending_star) {
            self.player.starman();
        }
        }
        self.status.popups.clear();
        self.status.start_clock(self.time_limit);
        self.level_generation = self.level_generation.wrapping_add(1);
        self.screen = Screen::Level;
    }

    /// Starts a level chosen on the map: the player at `spawn`, a fresh clock.
    pub fn play(&mut self, level: Level, spawn: (i32, i32), enemies: &[sma4_assets::EnemySpawn], time_limit: u16) {
        let form = self.player.form;
        self.enter_level(level, spawn, enemies);
        self.player.set_form(form);
        self.player.start(self.level.start_kind, &self.level);
        // The airship boarded from the map (after a death in it) starts on the deck as from
        // its intro (mGBA: the same throw, from the level's start camera).
        if self.level.start_kind == airship::LANDING_KIND {
            self.start_landing(self.level.start_camera_y.unwrap_or(0));
        }
        // A Starman used on the map (0x08006454: player +0x5C).
        if std::mem::take(&mut self.pending_star) {
            self.player.starman();
        }
        // The P-Wing (map form 8): a full P-meter all level (0x08094E4C).
        self.player.p_wing = self.world_map.as_ref().is_some_and(|m| m.p_wing);
        self.status.popups.clear();
        self.set_time_limit(time_limit);
        self.level_generation = self.level_generation.wrapping_add(1);
        self.screen = Screen::Level;
    }

    /// A spade spot (tileset 15, game kind 0x030038EC = enemy word & 0x7FFF) starts its
    /// game (0x08009790); false for anything else.
    pub fn enter_spade(&mut self, node: &sma4_assets::MapNode) -> bool {
        let slots = node.tileset == spade::TILESET && node.enemies & 0x7FFF == spade::KIND_SLOTS;
        let Some(data) = self.spade_data.as_ref().filter(|_| slots) else { return false };
        self.spade = Some(spade::Spade::new(data.clone(), self.spade_streak));
        self.screen = Screen::Spade;
        true
    }

    /// Back to the map.
    fn to_map(&mut self, arrival: world_map::Arrival) {
        let asleep = self.world_map.as_ref().is_some_and(|m| self.asleep(m.world));
        if let Some(map) = &mut self.world_map {
            map.objects.asleep = asleep;
            map.show(arrival);
        }
        self.screen = Screen::Map;
    }

    /// Starts the level clock (seconds; 0 = no clock).
    pub fn set_time_limit(&mut self, seconds: u16) {
        self.time_limit = seconds;
        self.status.start_clock(seconds);
        // The throne room hides and holds the clock (0x08093CE4: 0x03003D0F = 0x81); its
        // digits stay for the airship, whose landing clears 0x03003D0F (0x0809F43C).
        let throne = self.throne.is_some() || matches!(self.ending, Some(ending::Ending::Throne(_)));
        self.status.clock_hidden = throne;
        self.clock_stopped |= throne;
    }

    /// One frame of the level's Advance Coins (0x08077720). The objects are frozen (+0xBD1)
    /// while one of them held the game last frame (+0xDF8) or the player is dying.
    fn step_advance_coins(&mut self) {
        let dying = self.dying.as_ref().map(|d| d.vy);
        let cx = advance_coin::Context {
            camera: self.camera(),
            coins: self.level_coins,
            quota: self.coin_quota,
            frozen: dying.is_some() || self.advance_coins.iter().any(|c| c.freezes()),
            dying,
            hit_death: self.dying.is_some_and(|d| d.hit),
            frame: self.frame,
        };
        for c in &mut self.advance_coins {
            let s = c.step(&cx, &mut self.player);
            if let Some(id) = s.sound {
                self.sounds.push_at(id, c.sound_x());
            }
            // 0x03007848 + 0xE00: the lives, paid as a 1-UP popup's.
            if s.lives != 0 {
                self.status.lives += s.lives as u16;
                self.sounds.push(sound::ONE_UP);
            }
            if let Some((x, y)) = s.sparkle {
                self.wand_sparkles.push(wand::Sparkle::at(cx.camera.0 + x, cx.camera.1 + y));
            }
        }
        self.advance_taken |= self.advance_coins.iter().any(|c| c.taken());
        self.advance_coins.retain(|c| !c.gone());
    }

    /// The item panel and the Warp Whistle on the map; true while they hold the map.
    fn step_map_items(&mut self) -> bool {
        let pressed = self.input.pressed;
        self.item_puff = None;
        if let Some(w) = &mut self.warp {
            let ev = w.step(self.frame);
            if ev.switch_world {
                self.pending_world = Some(warp::WARP_ZONE);
                self.status.world = warp::WARP_ZONE + 1;
            }
            if ev.done {
                self.warp = None;
            }
            return true;
        }
        if self.item_panel.is_some() {
            let checks = self.item_checks();
            let Some(panel) = &mut self.item_panel else { return true };
            panel.checks = checks;
            let mut step = panel.step(pressed, &mut self.inventory);
            self.sounds.extend(step.sounds.take());
            if step.done {
                self.item_panel = None;
            }
            if let Some(used) = step.used {
                self.use_item(used);
            }
            let (y, x) = self.puff_spot;
            self.item_puff = step.puff.map(|cell| (cell, y, x));
            return true;
        }
        // 0x0800D5B4: L on the idle map opens the panel.
        let idle = self.world_map.as_ref().is_some_and(|m| m.phase == world_map::MapPhase::Idle && !m.walking());
        if idle && pressed.contains(Buttons::L) {
            self.item_panel = Some(inventory::Inventory::open());
            self.sounds.push(inventory::SOUND_PANEL);
            return true;
        }
        false
    }

    /// What the item checks (0x081324F4) see.
    fn item_checks(&self) -> inventory::Checks {
        let Some(map) = &self.world_map else { return inventory::Checks::default() };
        let world = self.status.world.saturating_sub(1) as u16;
        inventory::Checks {
            star_pending: self.pending_star,
            // 0x08006CC8: Worlds 1-8, this world's anchor unused, an airship on the map.
            anchor: world < 8
                && self.anchors >> world & 1 == 0
                && map.objects.slots.iter().any(|o| o.kind == castle::MAP_AIRSHIP),
            rock: map.rock_next().is_some(),
            // 0x08006DC4: Worlds 1-8, this world's walkers awake.
            music_box: world < 8 && self.music_box >> (world * 2) & 3 == 0,
        }
    }

    /// The world's walkers sleep (0x03002D50's two bits for it).
    fn asleep(&self, world: u8) -> bool {
        self.music_box >> (world as u16 * 2) & 3 != 0
    }

    /// 0x080270B8 on a way back from a level (0x080277EC, sub-state 0x1C; a lost life
    /// too): this world's music box bits one less, unless the level was a map Toad House or
    /// Toad's spade room (player +0x105 & 0xC0 = 0x40 / 0x80). The King's room after the
    /// castle (0x0300386B) and e-Reader levels skip it.
    fn music_box_countdown(&mut self) {
        let world = self.status.world.saturating_sub(1) as u16 * 2;
        let bits = self.music_box >> world & 3;
        if bits != 0 && matches!(self.exit_kind, 0 | 0xC0) {
            self.music_box = self.music_box & !(3 << world) | (bits - 1) << world;
        }
    }

    /// An item's effect once the panel is up again (0x0813249C).
    fn use_item(&mut self, used: inventory::Used) {
        let Some(map) = &mut self.world_map else { return };
        match used {
            // 0x080062BC: the map form, and the level form but for the cloud (the P-Wing's
            // is the raccoon's); the puff over Mario.
            inventory::Used::Form(f) => {
                map.cloud = f == inventory::MAP_FORM_CLOUD;
                map.p_wing = f == inventory::MAP_FORM_P_WING;
                let form = if map.p_wing { Some(Form::Raccoon) } else { Form::from_id(f) };
                if let Some(form) = form {
                    self.player.set_form(form);
                }
                self.puff_spot = (map.y, map.x);
            }
            inventory::Used::Starman => self.pending_star = true,
            // 0x080064C4: this world's bit.
            inventory::Used::Anchor => {
                self.anchors |= 1 << self.status.world.saturating_sub(1);
                map.anchored = true;
            }
            // 0x08006610: the rock opens into a path, the puff over it.
            inventory::Used::Hammer => {
                if let Some(spot) = map.break_rock() {
                    self.puff_spot = spot;
                }
            }
            inventory::Used::WarpWhistle => self.warp = Some(warp::Warp::start(map.sprite_pos().0, map.y)),
            // 0x08006944: this world's two bits = 2 (music 0x0F, not ported).
            inventory::Used::MusicBox => {
                self.music_box |= 2 << (self.status.world.saturating_sub(1) * 2);
                map.objects.asleep = true;
            }
        }
    }

    /// The world in `pending_world` has been loaded: after the Warp Whistle, Mario's spot in
    /// World 9 (0x08007950); through a World 9 pipe, the world starts as a new one (map
    /// sub-state 0: the "WORLD n" panel and the stars, Mario at its start; mGBA).
    pub fn enter_world(&mut self, mut map: world_map::WorldMap) {
        map.anchored = self.anchors >> map.world & 1 != 0;
        map.objects.asleep = self.asleep(map.world);
        if self.warp.is_some() {
            map.show(world_map::Arrival::Landed);
            (map.y, map.x) = warp::LANDING;
        } else {
            map.show(world_map::Arrival::World);
        }
        self.world_map = Some(map);
    }

    /// Advances one frame.
    pub fn step(&mut self, held: Buttons) {
        self.sounds.clear();
        self.step_frame(held);
        // The sounds the player and the map started this frame (`sound::Sounds`).
        // The status bar's: the coins passing 99 from the low byte of the player's screen
        // x (0x08003E84: +0x14 as a byte).
        let camera_x = self.camera().0;
        let player_x = self.player.frame().0 - camera_x;
        let mut started: Vec<(u8, SoundX)> = self
            .status
            .sounds
            .drain()
            .into_iter()
            .map(|(id, x)| (id, if sound::COINS_100.contains(&id) { SoundX::at(player_x & 0xFF) } else { x }))
            .collect();
        if let Some(map) = &mut self.world_map {
            started.extend(map.sounds.drain());
        }
        // The scenes' own.
        if let Screen::GameOverMenu(m) = &mut self.screen {
            started.extend(m.sounds.drain());
        }
        if let Some(t) = &mut self.title {
            started.extend(t.sounds.drain());
        }
        if let Some(g) = &mut self.goal {
            started.extend(g.sounds.drain());
        }
        if let Some(t) = &mut self.fortress_clear {
            started.extend(t.sounds.drain());
        }
        // The wand's bounces (0x0808E930, 0x0808D108) and Larry's (0x08072268 the ring,
        // 0x08072954 the spin, 0x08073124 the flight) from their screen x; his landing's
        // thud (0x0807244C) writes none.
        if let Some(w) = &mut self.wand {
            let x = (w.x >> 8) - camera_x;
            started.extend(w.sounds.drain().into_iter().map(|(id, _)| (id, SoundX::at(x))));
        }
        if let Some(l) = &mut self.larry {
            let x = l.px().0 - camera_x;
            started.extend(l.sounds.drain().into_iter().map(|(id, sx)| (id, if id == sound::THUD { sx } else { SoundX::at(x) })));
        }
        if let Some(c) = &mut self.wand_clear {
            started.extend(c.sounds.drain());
        }
        if let Some(t) = &mut self.throne {
            started.extend(t.sounds.drain());
        }
        if let Some(h) = &mut self.house {
            started.extend(h.sounds.drain());
        }
        if let Some(sp) = &mut self.spade {
            started.extend(sp.sounds.drain());
            if let Some(sl) = &mut sp.slots {
                started.extend(sl.sounds.drain());
            }
        }
        match &mut self.ending {
            Some(ending::Ending::Throne(r)) => started.extend(r.sounds.drain()),
            Some(ending::Ending::Letter(l)) => started.extend(l.sounds.drain()),
            Some(ending::Ending::Clear(c)) => started.extend(c.sounds.drain()),
            _ => {}
        }
        // Every player routine writes his screen x (+0x14) first; the swim strokes
        // (0x08096588, 0x080974C8) its low byte only.
        let player: Vec<_> = self
            .player
            .sounds
            .take()
            .into_iter()
            .map(|id| (id, SoundX::at(if id == sound::SWIM { player_x & 0xFF } else { player_x })))
            .collect();
        for (id, x) in player.into_iter().chain(started) {
            if !self.sounds.contains(&id) {
                self.sounds.push_x(id, x);
            }
        }
        self.sound_starts = self.sounds.resolve(&mut self.sound_x);
    }

    fn step_frame(&mut self, held: Buttons) {
        self.input.pressed = held & !self.input.held;
        self.input.held = held;
        self.frame = self.frame.wrapping_add(1);
        // 0x08000698: the random bytes move on every frame.
        self.rng.step();
        match &mut self.screen {
            Screen::Map => {
                if self.step_map_items() {
                    return;
                }
                if let Some(map) = &mut self.world_map {
                    map.rand = self.rng.bytes();
                    map.frame = self.frame;
                    if let Some(node) = map.step(held, self.input.pressed) {
                        // World 9's pipes (0x08009A3C: 0x03003CB7 = the spot's tileset
                        // nibble) lead to Worlds 2-8 once the iris has closed.
                        if map.world == warp::WARP_ZONE {
                            self.pending_world = Some(node.tileset);
                            self.status.world = node.tileset + 1;
                            return;
                        }
                        self.white_house = map.in_white_house();
                        self.battle = map.meeting.filter(|_| !self.white_house).map(|(_, item)| item);
                        if node.tileset == toad_house::TILESET && node.enemies & 0x8000 != 0 {
                            // 0x08009A3C: a bit-15 enemy word is the chest choice.
                            self.house_choice = Some((node.enemies >> 8) as u8 & 0x7F);
                            self.pending_house = Some(node.level);
                        } else if !self.enter_spade(&node) {
                            self.pending_level = Some(node);
                        }
                    }
                } else if self.input.pressed.contains(Buttons::A) || self.input.pressed.contains(Buttons::START) {
                    self.restart_level();
                }
                return;
            }
            Screen::GameOver(g) => {
                if !g.step() {
                    self.screen = Screen::GameOverMenu(GameOverMenu::new());
                    // 0x08012458: the menu's window opens.
                    self.sounds.push(sound::WINDOW);
                }
                return;
            }
            Screen::GameOverMenu(menu) => {
                let choice = menu.step(self.input.pressed);
                // 0x080131EC: Mario flies back to the checkpoint.
                if let (Some(k), Some(map)) = (menu.flight(), &mut self.world_map) {
                    map.fly(k);
                }
                match choice {
                    // The window closes and Mario flies back (menu handlers 2-8).
                    Some(MenuChoice::Continue) if self.world_map.is_some() => {}
                    // 0x08012BA8: lives back to 4, on to the map.
                    Some(MenuChoice::Continue | MenuChoice::Continued) => {
                        self.status.lives = status::START_LIVES;
                        if let Some(map) = &mut self.world_map {
                            map.continue_game();
                        }
                        self.to_map(world_map::Arrival::World);
                    }
                    // The fade, then the title screen.
                    Some(MenuChoice::Quit) => {}
                    Some(MenuChoice::Quitted) => self.show_title(),
                    None => {}
                }
                return;
            }
            Screen::Title => {
                let pressed = self.input.pressed;
                match self.title.as_mut().map(|t| t.step(pressed)) {
                    // Without the title's assets: a new game straight away.
                    None => self.new_game(),
                    Some(Some(title::TitleEvent::Seed(b))) => self.rng.set_first(b),
                    Some(Some(title::TitleEvent::Start { .. })) => {
                        self.title = None;
                        self.new_game();
                    }
                    Some(None) => {}
                }
                return;
            }
            Screen::Spade => {
                let pressed = self.input.pressed;
                let done = match &mut self.spade {
                    Some(s) => s.step(pressed, &self.rng, self.frame, &mut self.spade_streak, &mut self.status.lives),
                    None => true,
                };
                if done {
                    // State 3 (0x080343FC) leaves like a cleared level (sub-state 0x1C).
                    self.spade = None;
                    if let Some(map) = &mut self.world_map {
                        map.clear_here_later();
                    }
                    // Sub-state 0x1C (0x080277EC) with the last level's +0x105.
                    self.music_box_countdown();
                    self.to_map(world_map::Arrival::Walk);
                }
                return;
            }
            Screen::Ending => {
                self.step_ending_screen();
                return;
            }
            Screen::Level => {}
        }
        if self.level.width == 0 {
            return;
        }
        if self.step_ending() {
            return;
        }
        if self.step_curtain() {
            return;
        }
        if self.step_intro() {
            return;
        }
        if self.step_wand_clear() {
            return;
        }
        self.step_columns();
        let screen_y = self.player.frame().1 - self.camera().1;
        if let Some(d) = &mut self.dying {
            match d.step(screen_y) {
                Some(dy) => self.player.y += dy,
                None => {
                    self.lose_life();
                    return;
                }
            }
            // A collected Advance Coin falls out of the corner (0x0807742C).
            self.step_advance_coins();
            return;
        }

        if let Some(camera) = self.goal_camera {
            self.step_course_clear(camera);
            return;
        }
        // In a pipe: only the slide runs (the player is busy, 0x08094BD8, so the clock
        // holds too); at the end of the way in, the host switches the area.
        if let Some(pipe) = self.pipe {
            // Out of a pipe: the area's objects are there from its first frame (the loader's
            // sweep 0x0804C440), standing still until he is out.
            if matches!(pipe, Pipe::Exit { .. }) && self.arrival_hold != 0 {
                self.arrival_hold -= 1;
                let before = self.spawn_objects();
                self.init_enemies(before);
                self.pause_objects();
                return;
            }
            if pipe != Pipe::Switching {
                self.player.step_dither();
            }
            if let Pipe::Transit { dir } = pipe {
                let mut y = self.camera_zones.y;
                self.pipe = pipes::transit(&self.level, &mut self.player, dir, &mut y);
                self.camera_zones.set(y);
                // Scroll mode 2's window follows the camera where the way through ends
                // (mGBA, 0x18E: the camera stays at 0x20 above the pipe, not 0xF0).
                if matches!(self.pipe, Some(Pipe::Exit { .. })) {
                    self.camera_zones.rebase();
                }
                self.pause_objects();
                return;
            }
            self.pipe = pipe.step(&mut self.player, self.frame);
            // A transit pipe's way in ends in the way through (0x03003BF1 = 5).
            if self.pipe_transit && self.pipe == Some(Pipe::Switching) {
                if let Pipe::Enter { dir, .. } = pipe {
                    self.pipe = Some(Pipe::Transit { dir });
                }
                self.pipe_transit = false;
                self.pause_objects();
                return;
            }
            // 0x080A8764 / 0x080A8CC0: the end of a way out down or sideways sets scroll
            // mode 2's window from the camera (the way out up, 0x080A86F4, does not).
            if matches!(pipe, Pipe::Exit { dir, .. } if dir != pipes::UP) && self.pipe.is_none() {
                self.camera_zones.rebase();
            }
            if matches!(pipe, Pipe::Exit { dir: pipes::UP, .. }) && self.pipe.is_none() {
                self.player.settle_on_floor(&self.level);
                // The usual player update already runs on this frame, the scroll with it
                // (mGBA, 0x18E's transit pipe: camera y 0x1E, then 0x20 as he stands).
                self.player.moved_here();
                self.camera_zones.step(&self.player);
            }
            // The objects run again from the frame the way out's timer (+0x64) ends and
            // clears +0x4A, the clock (0x03003D08) a frame later. The way out up lasts a
            // frame longer here, that next one (mGBA, 0x18E's transit pipe).
            if let Pipe::Exit { dir, timer } = pipe
                && timer <= if dir == pipes::UP { 2 } else { 1 }
            {
                self.step_objects(held, dir != pipes::UP || self.pipe.is_some());
                return;
            }
            if pipe != Pipe::Switching {
                self.pause_objects();
            }
            if pipe != Pipe::Switching && self.pipe == Some(Pipe::Switching) {
                // `pipes::place` steps the dither for the switch, which makes up for a way in
                // begun a frame ahead of the ROM's. Down, from standing, it is not ahead
                // (mGBA, 0x180's coin room: 0x03003CED 0x70 before and after the switch).
                if matches!(pipe, Pipe::Enter { dir: pipes::DOWN, .. }) {
                    self.player.dither = self.player.dither.wrapping_sub(0x70);
                }
                let world = (self.status.world as usize).saturating_sub(1);
                self.switch_to = if self.pipe_to_end {
                    self.end_rooms.and_then(|r| r.get(world).map(pipes::end_room))
                } else {
                    pipes::destination(&self.level, &self.player)
                };
                if self.switch_to.is_none() {
                    self.pipe = None;
                } else {
                    self.switch_fade = pipes::SWITCH_FADE_FRAMES;
                }
            } else if pipe == Pipe::Switching && self.switch_fade != 0 {
                // 0x0800373C (mode 0x1D): the screen fades out, the frame counter runs and
                // nothing else moves; the area is loaded after the last step.
                self.switch_fade -= 1;
                if self.switch_fade == 0 {
                    self.pending_area = self.switch_to.take();
                }
            }
            return;
        }

        // Advance Coins (docs/re-notes.md): while one flies to the corner (+0xDF8) the whole
        // game waits. The player touches an idle one through its contact (`step_advance_coins`)
        // only, so its solid cell is left out of his own tile collision.
        self.level.solid_cells.clear();
        if self.advance_coins.iter().any(|c| c.freezes()) {
            self.step_advance_coins();
            return;
        }
        // The throne room holds the player every frame (+0x40 = 2, 0x08093E18).
        if self.throne.is_some() {
            self.freeze = self.freeze.max(1);
        }
        // Frozen (+0x40): no input, no movement (0x080A8000 only draws the player).
        let frozen = self.freeze > 0 || self.boss_freeze;
        self.freeze = self.freeze.saturating_sub(1);
        // 0x08094780 counts the player's timers and the speed dither 0x03003CED whatever holds
        // him (mGBA, 0x18E, Boom Boom's intro (+0x40 = 0xFF): 0xA0, 0x10, 0x80, ...).
        if frozen && !std::mem::take(&mut self.arriving) {
            self.player.step_timers();
        }
        if self.step_fortress_end() {
            return;
        }
        let (held, pressed) = if frozen { (Buttons::empty(), Buttons::empty()) } else { (held, self.input.pressed) };
        self.player.camera_y = self.camera().1;
        // 0x080A7D94 (+0x45 = 4): only once the autoscroll runs; up with gravity 4 and along
        // with the scroll until the speed is no longer negative, then the usual control.
        let landing = self.landing.is_some();
        if let Some(vy) = self.landing
            && self.autoscroll.is_some()
        {
            self.player.y += vy as i32 * 16;
            self.landing = (vy < 0).then_some(vy.wrapping_add(4));
            self.player.vy = vy.wrapping_add(4) as i32 * player::UNIT;
            if self.landing.is_none() {
                self.player.forced_pose = None;
                // 0x080A7D94: +0x45 = 0 and 0x03003D0F = 0, the clock shows and runs.
                self.status.clock_hidden = false;
                self.clock_stopped = false;
            }
        }
        let was_left = self.player.facing_left;
        // The player's probes see the crusher's split where 0x08099FB8 puts it (lower in 0x18F).
        let shown = self.level.shift;
        let (mut carried, mut before_carry) = (0, None);
        if let (Some(c), Some(_)) = (&self.crusher, shown) {
            // The port's coordinates are the ROM's moved by the camera (0x03003CE0), which
            // takes the ceiling a frame late. Standing, the player stays where the ROM
            // keeps him, against that camera; in the air 0x08092214 carries him with the
            // ceiling's new y (mGBA, 0x18F: a jump into the spiked blocks hurts with the
            // new y, a walk into them stops at the camera's, and standing on the blocks
            // he shakes with the camera).
            // Standing on the ceiling's blocks, above the fixed floor, he goes with them,
            // by the ceiling's own y (the camera takes it this frame, after the player).
            let feet = self.player.frame().1 + player::FRAME_H;
            let on_blocks = self.player.on_ground && feet < c.probe_split_y();
            let d = if self.player.on_ground && !on_blocks { c.camera_shift() } else { c.shift() };
            // From the frame he lands on: the feet probes then read the blocks' row at any
            // height (mGBA, 0x18F: he dies landing at frame (0x55, 0x141), +0xBB4 0xFF00).
            before_carry = self.crusher_carry;
            if on_blocks && self.player.put_off.is_none() {
                carried = (d - self.crusher_carry.unwrap_or(d)) * player::SUB;
                self.player.y += carried;
            }
            if self.player.put_off.is_none() {
                self.crusher_carry = Some(d);
            }
            self.level.shift = Some((c.probe_split_y(), d));
            self.level.fixed_drop = ((c.base() - 0x20) & 0xF) + 1;
        }
        // This frame's camera takes the ceiling's y, after the player and before the objects.
        self.player.room_step = self.crusher.map_or(0, |c| c.camera_shift() - c.shift());
        self.player.ceiling_fall = self.crusher.map_or(0, |c| c.fall());
        let morphing = self.player.morph != 0;
        if frozen && self.player.late_hold {
            self.player.late_update(self.input.held, self.input.pressed, &self.level, self.frame);
        }
        let head_hit = if frozen || landing { None } else { self.player.step(held, pressed, &self.level, self.frame) };
        // Held by a change of form: nothing of his update runs.
        let busy = !frozen && !landing && self.player.busy;
        // Off the ground the blocks no longer carry him from the ROM's frame on
        // (0x08092214 keeps him still against the floor): this step's, and for a jump the
        // last one's too, made before the port knew of it (mGBA, 0x18F: jumping off them).
        let last_carried = std::mem::replace(&mut self.carried, carried);
        if !self.player.on_ground && before_carry.is_some() && (carried != 0 || last_carried != 0) {
            self.player.y -= if self.player.vy < 0 { carried + last_carried } else { 0 };
            self.carried = 0;
        }
        if busy {
            self.player.splash = None;
        }
        self.level.shift = shown;
        self.level.fixed_drop = 0;
        // 0x0809D91C / 0x0809DA14 call 0x0804A5F4 from inside the player's handlers.
        if std::mem::take(&mut self.player.head_spiked) {
            self.hurt();
            // As for the feet below: the hit comes inside the ROM's collision, its speed
            // cleared (no hop), and the drop starts a frame sooner than after an object's.
            if let Some(d) = &mut self.dying {
                d.vy = 0;
                d.freeze -= 1;
            } else {
                // Living on, he has bumped his head as on any block (mGBA: Raccoon Mario
                // shrinking under the blocks as they come down at 3: speed 3, then 8).
                self.player.bump_head();
            }
        }
        if std::mem::take(&mut self.player.spiked) {
            let height = self.player.height();
            self.hurt();
            // The ROM's handlers test where it has just moved to, the port's position
            // before this step's move; the hit stops the player there, so the port's move
            // (the ROM's next) does not happen (mGBA, 0x18F: landing on the spiked blocks,
            // frozen at x 0x6510 with the port a move further on).
            if self.dying.is_some() || self.player.transforming() {
                // The collision after the handlers still runs on that frame: on the floor
                // it clears the death's hop (+0x1D), so he only drops after the freeze
                // (mGBA, 0x18F: speed 0, then 2, 4, 6 down). The death began a move earlier
                // than the port's step, and the port's moves run a frame ahead: the drop
                // starts two frames sooner than after a hit from an object.
                let ground = self.player.undo_move(height, carried);
                self.crusher_carry = before_carry;
                // A shrink too: it began in the port's last step.
                self.player.morph = self.player.morph.saturating_sub(1);
                if let Some(d) = &mut self.dying {
                    d.freeze -= 2;
                    if ground {
                        d.vy = 0;
                    }
                }
            }
        }
        self.pause_check(morphing);
        let paused = self.paused;
        if !frozen && !landing && !busy {
            self.try_grab_block(pressed);
        }
        self.player.step_hold(was_left);
        // 0x0809B598 from the collision: walking into a sideways pipe (`pipes::RIGHT`).
        let mut side_entered = false;
        if let Some(dir) = self.player.side_pipe.take()
            && self.pipe.is_none()
            && !self.player.transforming()
            && self.level.junction.is_some()
        {
            self.pipe = Some(Pipe::enter_sideways(&mut self.player, dir));
            self.pipe_to_end = false;
            self.pipe_transit = false;
            side_entered = true;
            // 0x0809BCB8: from the player's screen x (+0x14).
            self.sounds.push_at(sound::PIPE, self.player.frame().0 - self.camera().0);
        }
        // Tile 0x79 on an idle Advance Coin's cell (0x080750F0) for everything else.
        let camera = self.camera();
        self.level.solid_cells = self.advance_coins.iter().filter(|c| c.solid(camera)).map(|c| c.cell()).collect();
        if !paused {
            self.skid_dust.step(&self.player);
        }
        self.step_water(held);
        // 0x0809869C, the scroll, is part of the player's update.
        // Frozen (+0x40) he is only drawn (0x080A8000), so nothing scrolls either.
        if !busy && !frozen {
            self.player.look_ahead(self.input.held, &self.level, self.frame.wrapping_add(1));
            self.camera_zones.step(&self.player);
            self.scroll_step();
        }
        if let Some(t) = self.warp_trigger
            && t.hit(&self.player)
        {
            self.warp_trigger = None;
            self.pending_house = Some(toad_house::HIDDEN_HOUSE);
            return;
        }
        if self.step_house(pressed, frozen) {
            return;
        }
        if self.step_throne() {
            return;
        }
        // 0x080A8000: flying out of the top of the area (+0x27 sky flight, frame y < 0):
        // the area switch 0x03003CA0 = 3, by the pointer for the page the player is on.
        if self.player.sky < 0
            && self.player.frame().1 < 0
            && let Some(to) = pipes::destination(&self.level, &self.player)
        {
            self.pending_area = Some(to);
            self.pipe = Some(Pipe::Switching);
            return;
        }
        // 0x0808C068 -> 0x0808BFEC: a free slot (a bursting fireball still holds its own).
        if !paused && self.player.wants_fireball(self.input.pressed) && self.player_fireballs.len() < fire::FIREBALL_SLOTS {
            self.player_fireballs.push(if self.player.form == Form::Hammer {
                fire::PlayerFireball::hammer(&self.player)
            } else {
                fire::PlayerFireball::thrown(&self.player)
            });
            self.player.throw = player::THROW_TIME;
            // 0x0808BFEC: from the player's screen x.
            self.sounds.push_at(sound::FIREBALL, self.player.frame().0 - self.camera().0);
        }
        // Doors (0x0809588C).
        if !busy
            && !self.player.transforming()
            && self.crusher.is_none_or(|c| c.door_open())
            && let Some(snap) = doors::entry(&self.level, &self.player, pressed, self.level.class)
        {
            // 0x0809588C runs before the player's move: he goes in from where the last
            // frame left him (mGBA, 0x18F's door: x 0x25EA0 then 0x260A0, the speed's step
            // not taken; 0x18E's 0x8C9C0 then 0x8D0C0). The port is a move ahead, so that
            // is the x it started its last step at.
            self.player.back_to_seen_x();
            if snap.is_some() {
                let fx = self.player.frame().0;
                let x = doors::snap_x(fx);
                self.player.x += (x - fx) * player::SUB;
            }
            self.pending_area = pipes::destination(&self.level, &self.player);
            if self.pending_area.is_some() {
                self.pipe = Some(Pipe::Switching);
                self.player.vx = 0;
                // 0x0809588C: from the player's screen x (+0x14).
                self.sounds.push_at(sound::DOOR, self.player.frame().0 - self.camera().0);
                self.step_clock();
                return;
            }
        }
        // As on the way in down, the objects already hold on the frame the player goes in
        // sideways (mGBA, World 2-2's end pipe).
        if side_entered {
            self.step_clock();
            self.pause_objects();
            return;
        }
        if !busy
            && !self.player.transforming()
            && let Some((dir, kind)) = pipes::entry(&self.level, &self.player, held)
        {
            self.pipe = Some(Pipe::enter_vertical(&mut self.player, dir));
            self.pipe_to_end = kind == pipes::PipeKind::End;
            self.pipe_transit = kind == pipes::PipeKind::Transit;
            // 0x0809BCB8: from the player's screen x (+0x14).
            self.sounds.push_at(sound::PIPE, self.player.frame().0 - self.camera().0);
            self.step_clock();
            self.pause_objects();
            return;
        }
        if self.player.p_meter & 0x40 != 0 {
            self.p_blink = self.p_blink.wrapping_sub(1);
        }
        // Blocks react the same to a head hit and to the raccoon's tail (0x0809A748); the
        // feet probe bumps note blocks the player stands on.
        // Each with its probe's line, where a coin starts from (none for the feet: note
        // blocks give no coins).
        // The side probes (0x0809A450 for probes 3 and 2): 0x03003CFB by the speed, or by
        // the frame x's half of its cell when still.
        let wall_from = HitFrom::Wall {
            right: if self.player.vx == 0 { self.player.frame().0 & 0xF < 8 } else { self.player.vx > 0 },
        };
        let side_cells = if frozen || landing { Vec::new() } else { self.player.side_cells.to_vec() };
        let hits = head_hit
            .map(|t| (t, HitFrom::Below, Some(self.player.head_probe_y)))
            .into_iter()
            .chain(side_cells.into_iter().map(|t| (t, wall_from, None)))
            .chain(self.player.tail_block().map(|t| (t, HitFrom::Side, Some(self.player.tail_probe_y()))))
            .chain(self.player.feet_block(&self.level).map(|t| (t, HitFrom::Above, None)));
        let hits: Vec<_> = if busy { Vec::new() } else { hits.collect() };
        for ((tx, ty), from, probe_y) in hits {
            let head = from == HitFrom::Below;
            // An Advance Coin's cell is no block (the coin handles the hit itself).
            if self.level.solid_cells.contains(&(tx, ty)) {
                continue;
            }
            if self.bumps.len() < MAX_BUMPS
                && let Some((bump, outcome)) = blocks::hit_block(&mut self.level, &self.player, tx, ty, from)
                .or_else(|| {
                    // A head against a plain ceiling (0x0809A7E8): the bump's sound only,
                    // from the player's screen x (+0x14).
                    if head {
                        self.sounds.push_at(sound::BUMP, self.player.frame().0 - self.camera().0);
                    }
                    None
                })
            {
                self.block_outcome(tx, ty, outcome, probe_y);
                if let Some(bump) = bump {
                    if outcome == HitOutcome::Hidden {
                        self.hidden_used.push((self.level.id, (tx, ty), bump.final_metatile));
                    }
                    if head {
                        self.player.vy = blocks::HEAD_BUMP_PUSH;
                    }
                    // 0x08069E30: pushed back off the wood block, sound 0x60 (player +0x14).
                    if let HitFrom::Wall { right } = from {
                        self.player.object_vx = Some(if right { -blocks::WALL_BUMP_KNOCK } else { blocks::WALL_BUMP_KNOCK });
                        self.sounds.push_at(sound::BUMP, self.player.frame().0 - self.camera().0);
                    }
                    self.bumps.push(bump);
                }
            }
        }
        // Level coins: one coin and 50 points each (0x08094780).
        let player_x = self.player.frame().0 - self.camera().0;
        let collected = if busy { Vec::new() } else { coins::collect(&mut self.level, &self.player, self.frame) };
        for (tx, ty) in collected {
            // 0x0809A450: from the player's screen x (+0x14).
            self.sounds.push_at(sound::COIN, player_x);
            self.status.add_coin();
            self.level_coins = self.level_coins.wrapping_add(1);
            self.status.add_score(5);
            self.sparkles.push(Sparkle::new(tx, ty));
        }

        let view = self.camera();
        let (level, player) = (&mut self.level, &mut self.player);
        let a_pressed = self.input.pressed.contains(Buttons::A);
        let mut spawned = Vec::new();
        if !paused {
            self.bumps.retain_mut(|b| {
                let (item, done) = b.step(level, player, a_pressed);
                spawned.extend(item);
                !done
            });
            self.items.extend(spawned);
            self.items.retain_mut(|i| i.step(level));
        }
        Self::step_coin_pops(&mut self.coin_pops, &mut self.status, view, paused);
        if !paused {
            let frame = self.frame;
            self.sparkles.retain_mut(|s| s.step(frame));
            self.debris.retain_mut(|d| d.step(frame, view));
        }
        // 0x08094780: the multi-coin block's timer.
        self.level.coin_timer = self.level.coin_timer.saturating_sub(1);

        // Touching an item: the mushroom makes a small player big, the leaf gives the
        // raccoon form (power-up request +0x50, form = request - 1).
        // Power-ups give 1000 points (0x0806AF68, popup type 9).
        let mut taken = Vec::new();
        self.items.retain(|i| {
            let t = !paused && i.touches(player);
            if t {
                taken.push((i.kind, i.px()));
            }
            !t
        });
        for (kind, (x, y)) in taken {
            match kind {
                // A 1-UP popup (the life comes with it, 0x08093A48).
                blocks::ONE_UP => {
                    self.status.popup(x, y, status::POPUP_1UP);
                    continue;
                }
                blocks::LEAF => self.player.leaf(),
                blocks::FIRE_FLOWER => self.player.fire_flower(),
                blocks::STAR => self.player.starman(),
                _ => self.player.grow(),
            }
            self.status.popup(x, y, 9);
        }
        self.step_pswitch();

        // Autoscroll (0x08092BF0, after the player and the objects): held while the player
        // is busy (transforming).
        if !paused
            && let (Some(a), Some(scripts)) = (&mut self.autoscroll, &self.autoscroll_scripts)
        {
            let before = a.camera().0;
            let before_y = a.camera().1;
            a.step(scripts);
            if a.stepped
                && let Some(sky) = &mut self.sky
            {
                sky.autoscroll_step(self.status.world.saturating_sub(1));
            }
            self.scroll_step = (a.camera().0 - before, a.camera().1 - before_y);
            let speed = a.vx * player::UNIT;
            if self.landing.is_some() {
                // 0x08092214: until the first landing the player moves with the scroll.
                self.player.x += (a.camera().0 - before) * player::SUB;
            } else {
                self.push_along(speed);
            }
        }
        self.step_objects(held, frozen || busy);
    }

    /// 0x08094780 after the player's update: the post-hit timer (+0x3C) and whether the
    /// objects stand still this frame (+0xBD1). `morphing`: the grow / shrink steps ran as the
    /// frame began.
    fn pause_check(&mut self, morphing: bool) {
        // 0x080A6E0C counts +0x3C each time it draws him: twice on the frame the grow or
        // shrink ends, for its last step and for the update (mGBA: 0x43, then 0x41).
        let draws = if morphing && self.player.morph == 0 { 2 } else { 1 };
        self.invulnerable = self.invulnerable.saturating_sub(draws);
        // A hit on a Fire or tail form (0x03007820 + 8): 0x20 frames, the player held (+0x40)
        // from the one after the first and two frames longer (mGBA, 0x18E's first Dry Bones).
        let hold = self.invulnerable != 0 && self.player.hit_hold != 0;
        if hold {
            self.player.hit_hold -= 1;
            self.freeze = self.freeze.max(HIT_HOLD_FREEZE);
        }
        // A hit inside his update holds them from that very frame; the port, a move ahead, had
        // run them on it already, so they make up for it on the frame he moves again.
        self.paused = hold || self.player.transforming() || self.player.caught_up || self.dying.is_some();
    }

    /// The objects while the player is in a pipe (+0x4A, so 0x03007848 + 0xBD1): their mains
    /// still run, but hold.
    fn pause_objects(&mut self) {
        for e in &mut self.enemies {
            e.pause(&self.player);
        }
    }

    /// The objects' half of a frame they stand still on (+0xBD1): new ones still come up, a
    /// carried shell stays with the player, Larry is drawn, and the points go on unless a
    /// hit's hold is all that stops them (0x08093A48).
    fn hold_objects(&mut self, frozen: bool) {
        self.player.riding = None;
        self.pause_objects();
        // Their off-screen tests go on (0x08053704, 0x08042E2C, 0x0804448C before +0xBD1).
        let (camera_x, counter, spawner) = (self.camera().0, self.frame.wrapping_add(1), &mut self.spawner);
        self.enemies.retain(|e| {
            let leaves = e.list_leaves(camera_x, counter);
            if leaves && let Some(r) = e.record {
                spawner.release(r);
            }
            !leaves && !e.dead_gone(camera_x)
        });
        self.step_larry(true);
        if let Some(sky) = &mut self.sky {
            sky.step(self.rng.byte(0), self.dying.is_none());
            sky.move_front();
            if sky.thunder {
                self.sounds.push(sky::SOUND_THUNDER);
            }
        }
        if self.player.transforming() {
            self.status.step_popups(self.frame);
        }
        if !frozen {
            self.step_clock();
        }
    }

    /// The random byte the inits of the enemies from index `first` on read.
    fn init_enemies(&mut self, first: usize) {
        for (i, e) in self.enemies.iter_mut().enumerate().skip(first) {
            e.init_random(self.rng.byte(e.rand_slot(i)));
        }
    }

    /// The list entries whose columns come up (0x0804C92C). Returns the first new enemy's
    /// index.
    fn spawn_objects(&mut self) -> usize {
        let before = self.enemies.len();
        let camera_x = self.camera().0;
        let taken: Vec<u8> = self.items.iter().map(|i| i.slot).chain(self.lifts.iter().map(|l| l.slot)).collect();
        // List entries' y is absolute: one spawned while 0x18F's ceiling is down is that
        // much lower against the floor the port keeps still (mGBA, 0x18F: the Boo of col 30).
        let sunk = self.crusher.as_ref().map_or(0, |c| c.shift());
        self.spawner.side = if self.autoscroll.is_none() { self.scroll.map(|s| s.side) } else { None };
        self.spawner.spawn(camera_x, &self.player, &mut self.enemies, &mut self.goomba_pipes, &taken);
        for e in &mut self.enemies[before..] {
            e.y += sunk * player::SUB;
        }
        self.slot_items();
        for i in self.spawner.take_halls() {
            self.camera_zones.hall_up(i, &self.player);
        }
        for s in self.spawner.take_ship() {
            self.ship.add(&s);
        }
        if let Some(row) = self.spawner.take_autoscroll() {
            let camera_y = self.level.start_camera_y.unwrap_or(self.camera().1);
            if row >> 4 == CRUSHER_KIND {
                match &mut self.crusher {
                    Some(c) => c.restart(row & 0xF),
                    None => self.crusher = Some(crusher::Crusher::start(self.camera().1, row & 0xF, self.level.id)),
                }
            } else {
                self.autoscroll = autoscroll::Autoscroll::start(row, camera_y);
            }
        }
        for s in self.spawner.take_fortress() {
            self.spawn_fortress(&s);
        }
        self.lifts.extend(self.spawner.take_lifts().iter().map(lifts::Lift::spawn));
        self.slot_items();
        before
    }

    /// The objects' half of the frame (0x08044AF0 on), after the player's: spawning, the
    /// enemies, what they throw, the contacts, then the clock.
    fn step_objects(&mut self, held: Buttons, frozen: bool) {
        let before = self.spawn_objects();
        let arriving = self.arrival_hold == 1;
        self.arrival_hold = self.arrival_hold.saturating_sub(1);
        if self.paused || arriving {
            self.hold_objects(frozen);
            return;
        }
        let (camera, level_h, frame) = (self.camera(), self.level.pixel_height(), self.frame);
        let player = &mut self.player;
        player.riding = None;
        self.lifts.retain_mut(|l| {
            let (alive, contact) = l.step(player, level_h, frame);
            // The off-screen test's 0x03003AE8, as the enemies'.
            let alive = alive && !l.leaves(camera.0, frame.wrapping_add(1));
            // 0x030038C5: the object the player stands on, for the crouch (0x0809F0F4).
            if contact.standing {
                player.riding = Some(l.speed());
            }
            alive
        });
        if let Some(q) = self.spawner.take_quota() {
            (self.coin_quota, self.coin_reward) = advance_coin::quota(&q);
        }
        let coins = self.spawner.take_advance_coins();
        // 0x08076C94: none once one has been hit in this level (+0xE67).
        if self.progress != 0 && !self.advance_taken {
            for s in &coins {
                if let Some(q) = advance_coin::AdvanceCoin::own_quota(s) {
                    self.coin_quota = q;
                }
            }
            self.advance_coins.extend(coins.iter().map(advance_coin::AdvanceCoin::spawn));
        }
        self.step_advance_coins();
        self.init_enemies(before);
        // Generators run before the objects (0x08090448).
        for i in 0..self.goomba_pipes.len() {
            let room = self.enemies.iter().filter(|e| e.from_pipe).count() < enemies::PIPE_GOOMBA_SLOTS;
            if let Some(e) = self.goomba_pipes[i].step(&self.player, room) {
                self.enemies.push(e);
            }
        }
        // 0x08055B34: past World 1 (0x03002A69 != 0; `status.world` counts from 1), fire
        // plants spit twice per appearance.
        let twice = self.status.world > 1;
        // The enemies' frame counter 0x03003AE8: the port's frame + 1, their positions
        // running a frame ahead of the ROM's as the player's do (checked in mGBA, World
        // 2-2: the Goomba's off-screen test, the Cheep Cheeps' bob).
        let (level, player, frame) = (&self.level, &self.player, self.frame.wrapping_add(1));
        let camera = self.camera();
        for (i, e) in self.enemies.iter_mut().enumerate() {
            e.rand = self.rng.byte(e.rand_slot(i));
        }
        let b_held = held.contains(Buttons::B);
        // 0x0805432C -> 0x080542D4: while the autoscroll runs (+0xCC4) and the scroll mode
        // (0x03003CB2) is not 1, a Bullet Bill with no floor probe (+0x13 bit 2; it only
        // moves across, 0x08049DE0, so never set) moves with its y step (0x03003876).
        let carry_dy = if self.autoscroll.is_some() && self.level.camera.mode != 1 { self.scroll_step.1 } else { 0 };
        let mut released = Vec::new();
        enemies::meet(&mut self.enemies, level, camera, frame);
        self.enemies.retain_mut(|e| {
            e.spits_twice = twice;
            e.camera = camera;
            // 0x0804A1C0 -> 0x0804A0C4 for Bullet Bills and whirlwinds (a whirlwind left
            // behind would still blow: 0x08060870 measures the distance in a byte; mGBA,
            // 0x59: removed 0x40 px left of the camera).
            // The green Cheep Cheep's main 0x0805455C runs its test after the move (mGBA,
            // World 2-2), and so does the Dry Bones' 0x0806EDE8; the others' before.
            // A shell's mains 0x080441A4 and 0x08043984 too.
            let after = matches!(e.kind, enemies::GREEN_CHEEP | enemies::DRY_BONES) || matches!(e.state, EnemyState::Kicked | EnemyState::Shell(_));
            let mut gone = if matches!(e.kind, ship::BULLET_BILL | enemies::WHIRLWIND) {
                e.leaves(camera.0, frame)
            } else if !after && e.list_leaves(camera.0, frame) {
                released.extend(e.record);
                true
            } else {
                e.dead_gone(camera.0) || e.from_pipe && e.off_screen(camera)
            };
            let alive = e.step(level, player, frame);
            e.note_draw();
            if after && alive && !gone && e.list_leaves(camera.0, frame) {
                released.extend(e.record);
                gone = true;
            }
            if e.kind == ship::BULLET_BILL {
                e.y += carry_dy * player::SUB;
            }
            alive && !gone
        });
        for r in released {
            self.spawner.release(r);
        }
        self.spawner.step_bands(camera.0);
        self.camera_zones.step_halls(camera.0);
        // 0x08060870: a whirlwind's wind on the player, after his move. (Its catch also
        // puts its slot in 0x030038C5, which stops the vertical scroll in 0x0809869C, but
        // that is 0xFF again by the next frame: mGBA, level 0x59.)
        for e in &self.enemies {
            if let Some(w) = e.whirl.wind {
                self.player.blow(w);
            }
        }
        self.step_carried(b_held);
        for e in &self.enemies {
            // 0x08051A08: a Pile Driver landing hard, from its screen x.
            // 0x0804FC28: a Boo starting to move, at its screen x (+0x0C, last frame's draw).
            if e.boo.started {
                self.sounds.push_at(enemies::BOO_SOUND, e.px().0 - camera.0);
            }
            if e.thud && e.kind == enemies::THWOMP {
                // 0x0806E848: the Thwomp's landing shakes the screen.
                self.sounds.push_at(enemies::THWOMP_SOUND, e.px().0 - camera.0);
                self.shake = enemies::THWOMP_SHAKE;
            } else if e.thud {
                self.sounds.push_at(enemies::PILE_DRIVER_SOUND, e.px().0 - camera.0);
            }
            if let Some(falling) = e.splash {
                // 0x0804A224: slots 1 and 2 in turn.
                self.splash_turn = self.splash_turn.wrapping_add(1);
                let slot = (self.splash_turn & 1) as usize + 1;
                let (x, y) = e.px();
                self.splashes.retain(|s| s.slot != slot);
                self.splashes.push(water::Splash::object(x, y, slot));
                if falling {
                    water::object_dive(&mut self.bubbles, x, y);
                }
            }
        }
        // 0x08055938 takes a free slot among the first four, or does not spit; 0x0808C8FC
        // gives a Micro-Goomba any free slot.
        // Puffs left by projectiles that hit a player with the star keep their slots.
        let (puff_held, puff_fire, puff_numbered) = self.puff_slots();
        for e in &mut self.enemies {
            let used =
                self.fireballs.len() + self.micro_goombas.len() + self.boomerangs.len() + self.hammers.len() + puff_held;
            let taken: Vec<u8> = self
                .boomerangs
                .iter()
                .map(|b| b.slot)
                .chain(self.hammers.iter().map(|h| h.slot))
                .chain(self.micro_goombas.iter().map(|m| m.slot))
                .chain(puff_numbered.iter().copied())
                .collect();
            // 0x08068B04 -> 0x0808C8FC: any free slot.
            if let Some(mut b) = e.thrown.take()
                && used < enemies::PROJECTILE_SLOTS
                && let Some(slot) = enemies::free_slot(taken.iter().copied())
            {
                b.slot = slot;
                self.boomerangs.push(b);
            }
            // 0x08068A84 -> 0x0808C8FC: the same.
            let taken: Vec<u8> = self
                .boomerangs
                .iter()
                .map(|b| b.slot)
                .chain(self.hammers.iter().map(|h| h.slot))
                .chain(self.micro_goombas.iter().map(|m| m.slot))
                .chain(puff_numbered.iter().copied())
                .collect();
            if let Some(mut h) = e.hammer.take()
                && used < enemies::PROJECTILE_SLOTS
                && let Some(slot) = enemies::free_slot(taken.iter().copied())
            {
                h.slot = slot;
                self.hammers.push(h);
            }
            let used =
                self.fireballs.len() + self.micro_goombas.len() + self.boomerangs.len() + self.hammers.len() + puff_held;
            if let Some(f) = e.spit.take()
                && self.fireballs.len() + puff_fire < enemies::FIREBALL_SLOTS
                && used < enemies::PROJECTILE_SLOTS
            {
                self.fireballs.push(f);
            }
            // 0x08054028 -> 0x0808C8FC: the same.
            let taken: Vec<u8> = self
                .boomerangs
                .iter()
                .map(|b| b.slot)
                .chain(self.hammers.iter().map(|h| h.slot))
                .chain(self.micro_goombas.iter().map(|m| m.slot))
                .chain(puff_numbered.iter().copied())
                .collect();
            if let Some(mut m) = e.dropped.take()
                && used < enemies::PROJECTILE_SLOTS
                && let Some(slot) = enemies::free_slot(taken.iter().copied())
            {
                m.slot = slot;
                self.micro_goombas.push(m);
            }
        }
        let camera = self.camera();
        self.fireballs.retain_mut(|f| f.step(camera));
        let (enemies, player) = (&self.enemies, &self.player);
        let mut thrown = Vec::new();
        self.boomerangs.retain_mut(|b| {
            let owner = enemies.iter().find(|e| e.id == b.owner);
            let alive = b.step(owner, player, camera, frame);
            thrown.extend(b.sounds.drain());
            alive
        });
        self.hammers.retain_mut(|h| {
            let owner = enemies.iter().find(|e| e.id == h.owner);
            let alive = h.step(owner, camera);
            thrown.extend(h.sounds.drain());
            alive
        });
        for (id, x) in thrown {
            if !self.sounds.contains(&id) {
                self.sounds.push_x(id, x);
            }
        }
        // Fire Mario's fireballs: move and bounce, then knock out what they touch
        // (0x0808B648; a fireball bursting this frame still hits everything it touches).
        let level = &self.level;
        let mut burst = None;
        let mut smashed = Vec::new();
        self.player_fireballs.retain_mut(|f| {
            let st = f.step(level, camera);
            if st == fire::FireStep::Burst {
                burst = Some(f.px().0 + 6 - camera.0);
            }
            if let fire::FireStep::Smashed(x, y) = st {
                smashed.push((x, y));
            }
            st != fire::FireStep::Gone
        });
        // 0x080785B0: a hammer brick broken by a hammer.
        for (x, y) in smashed {
            self.level.set(x.div_euclid(level::TILE_PX), y.div_euclid(level::TILE_PX), fire::HAMMER_BRICK_BROKEN);
            self.debris.push(blocks::BrickDebris::hammer(x, y));
        }
        // 0x0808E9B0: a fireball bursting against a wall, from its screen x + 6.
        if let Some(x) = burst {
            self.sounds.push_at(sound::BUMP, x);
        }
        for f in &mut self.player_fireballs {
            if !f.can_hit() {
                continue;
            }
            let mut hit = false;
            for e in &mut self.enemies {
                // A hammer hits one at a time (its cooldown, 0x0808B2F0).
                if f.hammer && hit {
                    break;
                }
                match e.fireball_hit(f.px(), f.vx.signum(), f.hammer) {
                    Some(true) => {
                        hit = true;
                        let (x, y) = e.px();
                        self.status.popup(x, y, FIRE_POPUP);
                        // 0x0808B2F0: the knock-out, from the enemy's screen x.
                        self.sounds.push_at(sound::KICK, x - camera.0);
                    }
                    // Fire-proof (Buzzy Beetle): the fireball just bursts (sound 0x60).
                    Some(false) => {
                        hit = true;
                        self.sounds.push_at(sound::BUMP, e.px().0 - camera.0);
                    }
                    None => {}
                }
            }
            if hit {
                if f.hammer {
                    f.hammer_hit();
                } else {
                    f.hit();
                }
            }
        }
        // 0x0808FBD0 counts the Micro-Goombas riding the player (0x03007820 + 7) for the
        // next frame's speed limit (0x08096884).
        let (player, pressed) = (&self.player, self.input.pressed.bits());
        let can_stick = self.invulnerable == 0 && !player.transforming();
        let rng = &self.rng;
        self.micro_goombas.retain_mut(|m| {
            m.rand = rng.byte(m.slot as usize);
            m.step(player, camera, frame, pressed, can_stick)
        });
        self.player.stuck = self.micro_goombas.iter().filter(|m| m.stuck()).count() as u8;
        self.suit_losses.retain_mut(|s| s.step(camera));
        for ((x, y), chain, sounds) in enemies::shell_hits(&mut self.enemies, frame) {
            self.status.chain_popup(x, y, chain);
            // 0x08042C10: 0x80 to 0x86 along the chain, from the shell's screen x.
            if sounds {
                self.sounds.push_at(sound::KICK + (chain + 1).min(7) as u8, x - camera.0);
            }
        }
        // Sliding shells bump blocks they run into, like the player's head (0x08042EF8).
        let walls: Vec<(i32, i32)> = self.enemies.iter().filter_map(|e| e.wall_hit).collect();
        self.shatter_grab_blocks();
        for (tx, ty) in walls {
            if self.bumps.len() < MAX_BUMPS
                && let Some((bump, outcome)) = blocks::hit_block(&mut self.level, &self.player, tx, ty, HitFrom::Side)
            {
                // 0x08042FF0: the probe is the wall cell's (0x03007848 + 0xBE1..BE4), its
                // top row aligned, so the coin starts from the block's top.
                self.block_outcome(tx, ty, outcome, None);
                self.bumps.extend(bump);
            }
        }
        // Tail hits score with the stomp chain without advancing it (0x0804955C), and each
        // starts the hit star by the tail (0x080496B8: 0x03007848 + 0xC03 = 10; the tail's
        // box height is 0x0C, never the 0x0F that skips it).
        if let Some(tail) = self.player.tail_box() {
            for e in &mut self.enemies {
                if e.tail_hit(tail, &self.player) {
                    let (x, y) = e.px();
                    // 0x0804955C: sound 0x7F; points only for what it knocks out, not for a
                    // Koopa or Buzzy turned into a shell.
                    self.sounds.push_at(sound::KICK, x - camera.0);
                    if !matches!(e.state, EnemyState::Shell(_)) {
                        self.status.chain_popup(x, y, self.player.stomp_chain);
                    }
                    self.hit_star = Some(wand::HitStar::at_tail(&self.player));
                }
            }
        }
        let mut hurt = false;
        // 0x08048E8C: B held, nothing carried (0x03007848 + 0xC91), not swimming (+0x4F).
        self.player.grab = held.contains(Buttons::B) && !self.player.carrying && !self.player.in_water;
        // 0x08048960 / 0x0808CAEC: nothing touches a player hidden behind the scenery.
        let hidden = self.player.hidden;
        // Each from the enemy's screen x.
        for e in self.enemies.iter_mut().filter(|_| !hidden) {
            let ex = e.px().0 - camera.0;
            match e.contact(&self.player) {
                // Stomps (0x08048B3C) and kicks from above (0x08048E58) score the chain.
                Contact::Stomped => {
                    self.sounds.push_at(sound::STOMP, ex);
                    // 0x08048B3C: 0x0816A2BB[type] bit 0 knocks it out (sound 0x7F).
                    if e.kind == enemies::PILE_DRIVER {
                        self.sounds.push_at(sound::KICK, ex);
                    }
                    self.player.object_speed(enemies::STOMP_BOUNCE, false);
                    self.player.on_ground = false;
                    let (x, y) = e.px();
                    self.status.chain_popup(x, y, self.player.stomp_chain + e.stomp_bonus());
                    self.player.stomp_chain += 1;
                }
                // 0x08048B3C scores a slide's stomp too (the slide cancels the bounce).
                Contact::SlideKill => {
                    self.sounds.push_at(sound::STOMP, ex);
                    let (x, y) = e.px();
                    self.status.chain_popup(x, y, self.player.stomp_chain + e.stomp_bonus());
                    self.player.stomp_chain += 1;
                }
                // 0x0804955C.
                Contact::SlideKnock => self.sounds.push_at(sound::KICK, ex),
                Contact::KickedFromAbove => {
                    self.sounds.push_at(sound::KICK, ex);
                    self.player.kick = player::KICK_POSE_FRAMES;
                    let (x, y) = e.px();
                    self.status.chain_popup(x, y, self.player.stomp_chain);
                    self.player.stomp_chain += 1;
                }
                Contact::HurtPlayer => {
                    hurt = true;
                    // 0x08048D88 does nothing while he flashes (+0x3C).
                    if self.invulnerable == 0 {
                        e.turn_to(&self.player);
                    }
                }
                // 0x080488E4: the star's own chain (+0x107), 100 points up to a 1-UP.
                Contact::StarKill => {
                    self.sounds.push_at(sound::KICK, ex);
                    let (x, y) = e.px();
                    self.status.chain_popup(x, y, self.player.star_chain.min(STAR_CHAIN_MAX));
                    self.player.star_chain += 1;
                }
                // 0x080436A0: the kick pose (+0x41 = 0x0C).
                Contact::Kicked => {
                    self.player.kick = player::KICK_POSE_FRAMES;
                    self.sounds.push_at(sound::KICK, ex);
                }
                Contact::Grabbed => self.player.carrying = true,
                Contact::None => {}
            }
        }
        if !hidden && self.step_fortress() {
            hurt = true;
        }
        if self.step_larry(hidden) {
            hurt = true;
        }
        // 0x0808CC9C -> 0x0808CAEC: a fireball, boomerang or hammer hurts like an enemy
        // (0x0804A5F4) and flies on; with the star (+0x3D) it turns into a puff of smoke in
        // its own slot instead (sound 0x7F, then 0x0808CA84).
        if !hidden {
            if self.player.star != 0 {
                self.puff_projectiles();
            } else if self.fireballs.iter().any(|f| f.touches(&self.player))
                || self.boomerangs.iter().any(|b| b.touches(&self.player))
                || self.hammers.iter().any(|h| h.touches(&self.player))
            {
                hurt = true;
            }
        }
        if self.step_ship(hidden) {
            hurt = true;
        }
        // 0x08028C78 -> 0x080263C0, and the VBlank's 0x080008C8.
        if let Some(sky) = &mut self.sky {
            sky.step(self.rng.byte(0), self.dying.is_none());
            sky.move_front();
            if sky.thunder {
                self.sounds.push(sky::SOUND_THUNDER);
            }
        }
        self.step_wand();
        if hurt {
            self.hurt();
        }

        self.step_goal();
        self.status.step_popups(self.frame);
        // 0x080044B8 holds the clock while the player is busy (0x03003D08: growing, or held
        // by +0x40, Boom Boom's intro), not on the frame of the hit itself.
        if !frozen {
            self.step_clock();
        }
        // Falling out of the level costs a life straight away: 0x080952F0, when the
        // player's screen y byte +0x18 (frame y - camera y) reaches 0xD8..0xDF (mGBA: frame
        // y 485 under 0x59's quicksand, camera 269).
        if self.player.frame().1 - self.camera().1 >= FALL_OUT_Y {
            self.lose_life();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use enemies::EnemyState;
    use crate::level::{SKY, TEST_SOLIDITY, TILE_PX};
    use sma4_assets::{BlockRules, TileKind};

    #[test]
    fn pressed_is_edge_triggered() {
        let mut g = Game::new();
        g.step(Buttons::A);
        assert_eq!(g.input.pressed, Buttons::A);
        g.step(Buttons::A | Buttons::B);
        assert_eq!(g.input.pressed, Buttons::B);
        g.step(Buttons::empty());
        assert!(g.input.pressed.is_empty());
    }

    /// Full loop: jump into a question block, wait for the item, walk into it, grow.
    #[test]
    fn hitting_question_block_and_collecting_item_makes_player_big() {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = 0x53;
        }
        let block = (4, 5);
        m[block.1 * w + block.0] = 0x61;
        let mut rules = BlockRules::default();
        rules.bump_behaviour[0x61] = 2;
        rules.result_hi[0x61] = 0x20;
        rules.item_types[5] = blocks::GROWTH_ITEM;
        rules.final_kind[2] = 8;
        rules.final_metatile[7] = 0x5F;
        rules.bounce = [0, -64, -64, -48, -32, -16, 0, 16, 32, 48, 64];

        let mut g = Game::new();
        // Spawn on the ground under the block.
        let ground = (h as i32 - 1) * TILE_PX - 16;
        g.enter_level(Level::new(w, h, m, TEST_SOLIDITY, rules), (block.0 as i32 * TILE_PX + 2, ground), &[]);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.player.form, Form::Small);
        g.step(Buttons::A);
        for _ in 0..30 {
            g.step(Buttons::A);
        }
        assert_eq!(g.level.metatile(4, 5), Some(0x5F), "block used up");
        assert_eq!(g.items.len(), 1);
        // The item moves away from the player (0x0804E08C); here the player stands right of
        // the block's left edge, so it goes left. Follow it.
        assert!(g.items[0].vx < 0);
        for _ in 0..400 {
            g.step(Buttons::LEFT);
            if g.player.form == Form::Big {
                break;
            }
        }
        assert_eq!(g.player.form, Form::Big);
        assert!(g.items.is_empty());
        g.hurt();
        assert_eq!(g.player.form, Form::Big, "no hits while growing");
        for _ in 0..player::MORPH_FRAMES {
            g.step(Buttons::empty());
        }

        g.hurt();
        assert_eq!(g.player.form, Form::Small, "the extra hit point absorbs a hit");
    }

    /// Flat level with a question block, using the ROM's tileset-1 rules.
    fn block_level(block: (usize, usize)) -> Level {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = 0x53;
        }
        m[block.1 * w + block.0] = 0x61;
        let mut rules = BlockRules::default();
        rules.bump_behaviour[0x61] = 2;
        rules.result_hi[0x61] = 0x20;
        rules.item_types[5] = blocks::GROWTH_ITEM;
        rules.item_types[3] = blocks::LEAF;
        rules.final_kind[2] = 8;
        rules.final_metatile[7] = 0x5F;
        rules.bounce = [0, -64, -64, -48, -32, -16, 0, 16, 32, 48, 64];
        Level::new(w, h, m, TEST_SOLIDITY, rules)
    }

    /// A floor with a note block (0x2E) at column 6 of the ground row.
    fn note_level() -> Level {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = 0x53;
        }
        m[(h - 1) * w + 6] = 0x2E;
        let mut rules = BlockRules::default();
        rules.bump_behaviour[0x2E] = 0;
        rules.land_behaviour[0x2E] = 0;
        rules.result_hi[0x2E] = 0x40;
        rules.final_kind[4] = 5;
        rules.final_metatile[4] = 0x2E;
        rules.bounce = [0, -64, -64, -48, -32, -16, 0, 16, 32, 48, 64];
        Level::new(w, h, m, TEST_SOLIDITY, rules)
    }

    /// Highest point (smallest y) of the player after falling onto the note block, tapping
    /// A during its bounce or not.
    fn bounce_height(press_a: bool) -> i32 {
        let mut g = Game::new();
        g.enter_level(note_level(), (6 * TILE_PX + 2, 5 * TILE_PX), &[]);
        g.screen = Screen::Level;
        let mut top = i32::MAX;
        let mut bounced = false;
        for f in 0..120 {
            // Tap A once the block is bouncing.
            let held = if press_a && !g.bumps.is_empty() && f % 2 == 0 { Buttons::A } else { Buttons::empty() };
            g.step(held);
            bounced |= !g.bumps.is_empty();
            if bounced {
                top = top.min(g.player.px().1);
            }
        }
        assert!(bounced, "the note block bounced");
        let standing = 9 * TILE_PX - g.player.height();
        assert!(top < standing - 16, "launched: {top} vs {standing}");
        top
    }

    /// A P-switch on the ground at column 6, a coin at 10 and a brick at 12 on the row above
    /// the ground.
    fn pswitch_level() -> Level {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = 0x53;
        }
        m[(h - 2) * w + 6] = blocks::PSWITCH;
        m[(h - 2) * w + 10] = coins::COIN;
        m[(h - 2) * w + 12] = 0x67;
        let mut rules = BlockRules::default();
        rules.final_metatile[blocks::PSWITCH_PRESSED_TILE_CHANGE - 1] = 0xD7;
        Level::new(w, h, m, TEST_SOLIDITY, rules)
    }

    /// Checked in mGBA (World 1-2's P-switch): landing on it flattens it with a puff and
    /// swaps coins and bricks for 0x7F steps of 4 frames.
    #[test]
    fn standing_on_the_p_switch_swaps_coins_and_bricks_for_a_while() {
        let mut g = Game::new();
        g.enter_level(pswitch_level(), (6 * TILE_PX + 2, 5 * TILE_PX), &[]);
        g.screen = Screen::Level;
        let mut pressed = None;
        for f in 0..60 {
            g.step(Buttons::empty());
            if g.pswitch != 0 {
                pressed = Some(f);
                break;
            }
        }
        assert!(pressed.is_some(), "pressed on landing");
        assert_eq!(g.level.metatile(6, 8), Some(0xD7), "flattened");
        assert_eq!(g.level.at(6, 8), TileKind::Empty);
        assert!(!g.puffs.is_empty(), "a puff");
        assert_eq!(g.level.at(10, 8), TileKind::Solid, "the coin is a brick");
        assert_eq!(g.level.seen(12, 8), Some(coins::COIN), "the brick is a coin");
        let mut frames = 0;
        while g.pswitch != 0 {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 1000);
        }
        // mGBA: about 503 frames from the press (0x7F steps of 4, by the frame counter).
        assert!((500..=508).contains(&frames), "{frames} frames");
        assert_eq!(g.level.at(10, 8), TileKind::Empty, "back to a coin");
        assert_eq!(g.level.seen(12, 8), Some(0x67));
    }

    /// 0x08172BE3's test (0x0809A450): without slopes (0x0809E40C) both feet probes, x + 4
    /// and x + 11, press it; with slopes (0x0809A7E8) only the middle one, x + 8 (mGBA:
    /// World 1-1, frame x 0x7E5..0x7FB over column 127; World 1-2, 0x4A8..0x4B7 over 75).
    /// The press shakes the screen (0x08095790): 0, -1, -3, -2 four times (camera y 0x110).
    #[test]
    fn the_p_switch_is_pressed_by_the_feet_probes_and_shakes_the_screen() {
        let pressed_at = |dx: i32, slopes: bool| {
            let mut level = pswitch_level();
            if slopes {
                // Slope collision on (0x03003CF4), every tile flat.
                // Slope collision on (0x03003CF4): the ground and the switch flat (shape 7).
                let mut slopes = sma4_assets::Slopes::default();
                for id in [0x53, blocks::PSWITCH as usize] {
                    slopes.shape[id] = 7;
                }
                slopes.no_floor[7] = false;
                slopes.height[7] = [0; 16];
                level = level.with_slopes(Some(slopes));
            }
            let mut g = Game::new();
            g.enter_level(level, (6 * TILE_PX + 2, 5 * TILE_PX), &[]);
            g.screen = Screen::Level;
            g.player.set_frame_sub((6 * TILE_PX + dx) * player::SUB, 5 * TILE_PX * player::SUB);
            g.player.on_ground = false;
            (0..60).find_map(|f| {
                g.step(Buttons::empty());
                (g.pswitch != 0).then_some((f, g.shake_y))
            }).map(|(f, first)| {
                let mut shakes = vec![first];
                for _ in 0..16 {
                    g.step(Buttons::empty());
                    shakes.push(g.shake_y);
                }
                (f, shakes)
            })
        };
        let range = |slopes| (-16..16).filter(|&dx| pressed_at(dx, slopes).is_some()).collect::<Vec<_>>();
        assert_eq!(range(false), (-11..=11).collect::<Vec<_>>(), "x + 4 or x + 11 on it");
        assert_eq!(range(true), (-8..=7).collect::<Vec<_>>(), "x + 8 on it");
        let (_, shakes) = pressed_at(0, false).unwrap();
        // The test level's camera stays at 0: under 0x20, the steps go down.
        assert_eq!(shakes, [0, 1, 3, 2, 0, 1, 3, 2, 0, 1, 3, 2, 0, 1, 3, 2, 0]);
    }

    /// Recorded in mGBA (World 1-2's hidden 1-Up): touching it, a 1-UP popup; the life
    /// comes a few frames later.
    #[test]
    fn touching_a_1_up_gives_a_life() {
        let mut g = Game::new();
        g.enter_level(note_level(), (4 * TILE_PX, 7 * TILE_PX), &[]);
        g.screen = Screen::Level;
        let (x, y) = g.player.px();
        g.items.push(Item { kind: blocks::ONE_UP, x: x * player::SUB, y: y * player::SUB, vx: 0, vy: 0, phase: ItemPhase::Walking, grace: 0, slot: enemies::NO_SLOT, grounded: false });
        let lives = g.status.lives;
        g.step(Buttons::empty());
        assert!(g.items.is_empty());
        assert_eq!(g.status.popups[0].kind, status::POPUP_1UP);
        assert_eq!(g.player.form, player::Form::Small, "no power-up");
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.status.lives, lives + 1);
    }

    /// Ground on row 9, a grab block (metatile 0x32) at (5, 8), a wall at (14, 8); tile
    /// change 2 empties the cell.
    fn grab_level() -> Level {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        m[(h - 1) * w..].fill(0x53);
        m[(h - 2) * w + 5] = blocks::GRAB_BLOCK_TILE;
        m[(h - 2) * w + 14] = 0x53;
        let mut rules = BlockRules::default();
        rules.final_metatile[blocks::GRAB_BLOCK_TILE_CHANGE - 1] = SKY;
        Level::new(w, h, m, TEST_SOLIDITY, rules)
    }

    /// Small Mario standing against the block's left side presses B until the probe looks
    /// right (standing still, 0x080A1D78 alternates the side by frame); true once grabbed.
    fn grab(g: &mut Game) -> bool {
        for _ in 0..8 {
            g.player.set_frame_sub((5 * TILE_PX - 13) * player::SUB, (9 * TILE_PX - 32) * player::SUB);
            g.player.on_ground = true;
            g.player.vx = 0;
            g.step(Buttons::empty());
            if g.frame & 1 == 1 {
                g.step(Buttons::empty());
            }
            g.step(Buttons::B);
            if g.player.carrying {
                return true;
            }
        }
        false
    }

    /// 0x0809A450 / 0x0809A63C: B pressed with the lower wall probe on the grab block's cell
    /// pulls it out (tile change 2) and Mario holds it; held, it goes up in smoke once its
    /// life (0x80) runs out and he holds nothing.
    #[test]
    fn b_pulls_out_a_grab_block_that_puffs_away_when_held_too_long() {
        let mut g = Game::new();
        g.enter_level(grab_level(), (4 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.screen = Screen::Level;
        assert!(grab(&mut g), "grabbed");
        assert_eq!(g.level.metatile(5, 8), Some(SKY), "the cell is empty");
        let b = g.enemies.iter().find(|e| e.kind == enemies::GRAB_BLOCK).expect("the block");
        // Its life may have ticked once already (on frames where 0x03003AE8 & 3 is 0).
        assert!(
            matches!(b.state, EnemyState::Carried(t) if t >= enemies::GRAB_BLOCK_LIFE - 1),
            "{:?}",
            b.state
        );
        let mut frames = 0;
        while g.player.carrying {
            g.step(Buttons::B);
            frames += 1;
            assert!(frames < 2000);
        }
        assert!(g.enemies.iter().any(|e| e.kind == enemies::GRAB_BLOCK && matches!(e.state, EnemyState::Puff(_))));
        assert!(frames > enemies::GRAB_BLOCK_LIFE as u32, "{frames} frames");
    }

    /// 0x080436A0 throws it like a shell; at the wall (0x08042FF0 -> 0x08042EB4) it does not
    /// turn but breaks (state 6 -> 0x08052034): gone, four pieces, sound 0x5D.
    #[test]
    fn a_thrown_grab_block_breaks_on_a_wall() {
        let mut g = Game::new();
        g.enter_level(grab_level(), (4 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.screen = Screen::Level;
        assert!(grab(&mut g));
        g.player.facing_left = false;
        g.step(Buttons::B);
        g.step(Buttons::empty());
        assert!(g.enemies.iter().any(|e| e.kind == enemies::GRAB_BLOCK && e.state == EnemyState::Kicked), "thrown");
        let mut broke = false;
        for _ in 0..120 {
            g.step(Buttons::empty());
            broke |= g.sounds.contains(&SOUND_BLOCK_BREAK);
            if g.enemies.iter().all(|e| e.kind != enemies::GRAB_BLOCK) {
                break;
            }
        }
        assert!(broke && g.enemies.is_empty() && !g.debris.is_empty());
    }

    #[test]
    fn landing_on_a_note_block_bounces_the_player_and_a_bounces_it_higher() {
        let low = bounce_height(false);
        let high = bounce_height(true);
        assert!(high < low - 32, "A during the bounce: {high} vs {low}");
    }

    /// A big player gets a Super Leaf; it pops up, sways down and makes the player a raccoon.
    #[test]
    fn big_player_gets_a_leaf_that_sways_down_and_makes_a_raccoon() {
        let block = (4, 5);
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level(block), (block.0 as i32 * TILE_PX + 2, ground), &[]);
        g.player.set_form(Form::Big);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        for _ in 0..12 {
            g.step(Buttons::A);
        }
        assert_eq!(g.items.len(), 1);
        assert_eq!(g.items[0].kind, blocks::LEAF);
        let start_y = block.1 as i32 * TILE_PX;
        let mut highest = g.items[0].px().1;
        let mut xs = Vec::new();
        for _ in 0..120 {
            g.step(Buttons::empty());
            if let Some(i) = g.items.first() {
                highest = highest.min(i.px().1);
                xs.push(i.px().0);
            }
        }
        assert!(start_y - highest >= 30, "pops up about 33 px, got {}", start_y - highest);
        let (lo, hi) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
        assert!(hi - lo >= 16, "sways from side to side");
        // It falls onto the player standing under the block.
        for _ in 0..200 {
            if g.player.form == Form::Raccoon {
                break;
            }
            let leaf_x = g.items.first().map_or(0, |i| i.px().0);
            let dir = if leaf_x > g.player.px().0 { Buttons::RIGHT } else { Buttons::LEFT };
            g.step(dir);
        }
        assert_eq!(g.player.form, Form::Raccoon);
        assert!(g.items.is_empty());
    }

    /// The raccoon's tail bumps a question block beside it (0x0809A748).
    #[test]
    fn tail_whip_bumps_a_block_beside_the_player() {
        // Block on the ground row level with the tail probe (24 px below the frame top), in
        // front of the player: by whip frame 9 the spin has turned the player around, so
        // the probe (x + 22 facing left) points the way the player started facing.
        let block = (8, 8);
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 26;
        g.enter_level(block_level(block), (7 * TILE_PX + 4, ground), &[]);
        g.player.set_form(Form::Raccoon);
        g.player.facing_left = false;
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::B);
        for _ in 0..20 {
            g.step(Buttons::B);
        }
        assert_eq!(g.level.metatile(8, 8), Some(0x5F), "block used up");
        assert_eq!(g.items.len(), 1, "it released its item");
    }

    /// A coin the tail knocks out of a block starts 0x18 px above the tail probe's own line
    /// (0x08099FB8 leaves it unaligned), the frame's top, not the block's (mGBA, World 1-3's
    /// coin block at (33, 24): first y 0x16C, 4 px up the same frame, for a frame at 0x170).
    #[test]
    fn a_tail_hit_coin_starts_from_the_tail_probe_line() {
        let block = (8, 8);
        let mut g = Game::new();
        let mut level = block_level(block);
        level.rules.bump_behaviour[0x61] = 4;
        g.enter_level(level, (7 * TILE_PX + 4, 9 * TILE_PX - 26), &[]);
        g.player.set_form(Form::Raccoon);
        g.player.facing_left = false;
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let top = g.player.frame().1;
        assert_ne!(top, block.1 as i32 * TILE_PX, "the frame's top is not the block's");
        let mut first = None;
        for f in 0..20 {
            g.step(if f < 2 { Buttons::B } else { Buttons::empty() });
            if first.is_none() {
                first = g.coin_pops.first().map(|c| c.y);
            }
        }
        assert_eq!(first, Some(top - 4), "made at the frame's top, then 4 px up");
    }

    #[test]
    fn tail_whip_knocks_out_goombas_and_flips_koopas() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 26;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        g.player.set_form(Form::Raccoon);
        g.player.facing_left = true;
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let p = g.player;
        let place = |kind, x: i32| {
            let mut e = enemies::Enemy::spawn_at(kind, x, 8 * TILE_PX, &p);
            e.vx = 0;
            e
        };
        // Tail box covers x + 17..+29 (facing left) and x - 12..x (facing right).
        let fx = p.centre().0 - 8;
        g.enemies = vec![place(enemies::WALKER, fx + 18), place(enemies::KOOPA, fx - 14)];
        g.step(Buttons::B);
        // 0x080496B8: each hit starts the hit star by the tail, drawn 10 frames as two
        // 8x16 OBJs of tile 0x8B in front of everything (0x0808C114).
        let mut star_frames = 0;
        for _ in 0..18 {
            g.step(Buttons::empty());
            if g.obj_sprites.iter().take(g.obj_front).any(|s| s.tile == 0x8B) {
                star_frames += 1;
            }
        }
        assert_eq!(g.enemies[0].state, EnemyState::Dead);
        assert!(matches!(g.enemies[1].state, EnemyState::Shell(_)) && g.enemies[1].flipped);
        assert!(star_frames >= wand::HIT_STAR_TIME as u32, "{star_frames}");
        // The second hit restarted it; 10 frames after that it is over.
        for _ in 0..wand::HIT_STAR_TIME {
            g.step(Buttons::empty());
        }
        assert!(g.hit_star.is_none(), "over");
        // Nothing else draws OBJs here: the list is rebuilt each frame, not piled up.
        assert!(g.obj_sprites.is_empty());
    }

    #[test]
    fn map_spots_lead_into_levels_and_clearing_one_changes_its_tile() {
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.show_idle();
        g.world_map = Some(map);
        g.screen = Screen::Map;
        let tap = |g: &mut Game, b: Buttons| {
            g.step(Buttons::empty());
            g.step(b);
            for _ in 0..20 {
                g.step(b);
            }
        };
        tap(&mut g, Buttons::RIGHT);
        tap(&mut g, Buttons::UP);
        tap(&mut g, Buttons::A);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        let node = g.pending_level.take().expect("entered panel 1");
        assert_eq!(node.level, 0x22);
        // The host loads the level and plays it; the goal is touched and the level ends.
        let (w, h) = (40, 10);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        let list = [sma4_assets::EnemySpawn { kind: goal::GOAL, col: 6, row: 8, ..Default::default() }];
        g.play(Level::from_kinds(w, h, &kinds), (6 * TILE_PX, 9 * TILE_PX - 16), &list, 0);
        assert_eq!(g.screen, Screen::Level);
        let mut frames = 0;
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 2000);
        }
        // No panel after a clear: the return's sub-states (7-0x13), then input.
        assert!(matches!(g.world_map.as_ref().unwrap().phase, MapPhase::Cleared(0)));
        for _ in 0..world_map::CLEARED_FRAMES as u32 + 1 + (world_map::BAR_RISE_FRAMES + world_map::SETTLE_FRAMES) as u32 {
            g.step(Buttons::empty());
        }
        let map = g.world_map.as_ref().unwrap();
        assert_eq!(map.phase, MapPhase::Idle);
        assert_eq!(map.tile(4, 1), 0x00, "panel 1 is done");
        assert_eq!((map.y, map.x), (0x20, 0x40));
        // A lost life brings the panel back.
        g.play(Level::from_kinds(w, h, &kinds), (6 * TILE_PX, 9 * TILE_PX - 16), &[], 0);
        g.die();
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
        }
        assert!(matches!(g.world_map.as_ref().unwrap().phase, MapPhase::Intro(_)));
    }

    /// mGBA, World 1: A on the Toad House at (12, 3) loads level 0x102 with chest choice 7;
    /// a chest gives a mushroom, flower or leaf, and the house is done afterwards (tile 0x40).
    #[test]
    fn a_map_toad_house_gives_an_item_and_is_done_after() {
        use toad_house::{MAP_ARRIVAL, MAP_HOUSE, TOAD};
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.show_idle();
        (map.y, map.x) = (0x40, 0xC0);
        // World 1's houses: tileset 7, enemy word 0x8700 (0x08133AD0).
        for n in map.nodes.iter_mut().filter(|n| n.level == MAP_HOUSE) {
            (n.tileset, n.enemies) = (toad_house::TILESET, 0x8700);
        }
        g.world_map = Some(map);
        g.screen = Screen::Map;
        g.step(Buttons::empty());
        g.step(Buttons::A);
        for _ in 0..80 {
            g.step(Buttons::empty());
        }
        assert_eq!((g.pending_house.take(), g.house_choice), (Some(MAP_HOUSE), Some(7)));
        assert_eq!(g.pending_level, None);
        let (w, h) = (16, 27);
        let mut m = vec![SKY; w * h];
        m[24 * w..25 * w].fill(0x53);
        for y in 22..24 {
            m[y * w + 4..y * w + 11].fill(0x81);
        }
        let list = [sma4_assets::EnemySpawn { kind: TOAD, col: 0x0D, row: 0x13, ..Default::default() }];
        g.enter_map_house(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), &list, vec![0x10, 0xFF]);
        assert_eq!((g.screen, g.player.frame()), (Screen::Level, MAP_ARRIVAL));
        assert_eq!(g.house.as_ref().unwrap().kind, 1, "Toad's \"Pick a box\" message");
        for _ in 0..toad_house::ARRIVAL_FREEZE {
            g.step(Buttons::empty());
        }
        g.player = Player::spawn(0x40 + 2, 24 * TILE_PX - 16);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::B);
        // mGBA (frames after B's): the item in the inventory at 51; the chest's cells
        // change at 4; the exit at 163 (the bar going down), the panel open at 183 with the
        // cursor on the new item, the fade from 297 (black at 311), the map at 328.
        let (mut frames, mut got, mut lid, mut exit, mut open, mut dark, mut black) = (0, None, None, None, None, None, None);
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
            frames += 1;
            if got.is_none() && !g.inventory.is_empty() {
                got = Some(frames);
            }
            if lid.is_none() && g.level.metatile(4, 22) == Some(0x86) {
                lid = Some(frames);
                assert_eq!(g.level.metatile(5, 22), Some(0x87));
                assert_eq!(g.level.metatile(6, 22), Some(0x81), "two cells only");
            }
            if let Some(p) = g.shown_panel() {
                exit = exit.or(Some((frames, p.vofs)));
                if open.is_none() && p.state == inventory::State::Menu {
                    open = Some((frames, p.vofs, p.slot()));
                }
            }
            let fade = g.house.as_ref().and_then(|h| h.fade());
            if dark.is_none() && fade.is_some() {
                dark = Some((frames, fade));
            }
            if black.is_none() && fade == Some(32) {
                black = Some(frames);
            }
            assert!(frames < 500);
        }
        assert_eq!((got, lid), (Some(51), Some(4)));
        assert_eq!(exit, Some((163, -0x7C)));
        assert_eq!(open, Some((183, inventory::PANEL_OPEN, 0)));
        assert_eq!((dark, black, frames), (Some((297, Some(4))), Some(311), 328));
        assert!(matches!(g.inventory.as_slice(), [1..=3]), "{:?}", g.inventory);
        // The house shows done at the return's sub-state 9.
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.world_map.as_ref().unwrap().tile(12, 3), 0x40, "the house is done");
    }

    /// mGBA (World 1, quota met): clearing a level leaves the white Toad House on the old
    /// checkpoint; stepping on it loads level 0x106 with Toad's kind-2 message and chest
    /// choice 2 (item 8); after the visit the house is gone and the spot under it unchanged.
    #[test]
    fn a_met_quota_gives_the_white_house_and_its_item() {
        use toad_house::{MAP_ARRIVAL, TOAD, WHITE_HOUSE};
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        (map.y, map.x) = (0x20, 0x40);
        map.clear_here();
        (map.y, map.x) = (0x20, 0x80);
        g.world_map = Some(map);
        (g.coin_reward, g.level_coins, g.coin_quota) = (1, 44, 44);
        g.finish_level();
        let map = g.world_map.as_mut().unwrap();
        assert!(map.objects.has(map_objects::WHITE_HOUSE));
        // Mario steps onto it (1-1's cleared panel) once the return is over.
        (map.y, map.x) = (0x20, 0x40);
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        assert_eq!((g.pending_house.take(), g.house_choice, g.battle), (Some(WHITE_HOUSE), Some(2), None));
        assert!(g.white_house);
        let (w, h) = (16, 27);
        let mut m = vec![SKY; w * h];
        m[24 * w..25 * w].fill(0x53);
        for y in 22..24 {
            m[y * w + 6..y * w + 9].fill(0x81);
        }
        // The map houses' list (0x0816BA4C), as the host gives it.
        let list = [sma4_assets::EnemySpawn { kind: TOAD, col: 0x0D, row: 0x13, ..Default::default() }];
        assert_eq!(g.house_toad_kind(&list), Some(2));
        g.enter_map_house(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), &list, vec![0x10, 0xFF]);
        assert_eq!((g.player.frame(), g.house.as_ref().unwrap().kind), (MAP_ARRIVAL, 2));
        for _ in 0..toad_house::ARRIVAL_FREEZE {
            g.step(Buttons::empty());
        }
        g.player = Player::spawn(0x70 + 2, 24 * TILE_PX - 16);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        g.inventory = vec![1, 2];
        g.step(Buttons::B);
        let (mut frames, mut cursor) = (0, None);
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
            frames += 1;
            if let Some(p) = g.shown_panel().filter(|p| p.state == inventory::State::Menu) {
                cursor = Some(p.slot());
            }
            assert!(frames < 500);
        }
        assert_eq!(g.inventory.as_slice(), [1, 2, 8]);
        assert_eq!(cursor, Some(2), "the exit's panel points at the new item (0x0800737C)");
        let map = g.world_map.as_ref().unwrap();
        assert!(!map.objects.has(map_objects::WHITE_HOUSE) && !g.white_house);
        assert_eq!(((map.y, map.x), map.tile(4, 1)), ((0x20, 0x40), 0x00));
    }

    /// World 2-2's quota (30 coins, kind 1): the white house too, but World 2's chest
    /// choice 0x0A (0x0813AFA4[1] = 0x0813AFA2) gives the Anchor.
    #[test]
    fn world_2_2s_quota_gives_the_white_house_and_the_anchor() {
        use toad_house::{TOAD, WHITE_HOUSE};
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.world = 1;
        (map.y, map.x) = (0x20, 0x40);
        map.clear_here();
        (map.y, map.x) = (0x20, 0x80);
        g.world_map = Some(map);
        let (quota, kind) = advance_coin::quota(&sma4_assets::EnemySpawn { kind: advance_coin::QUOTA, col: 0, row: 0x1E, ..Default::default() });
        (g.coin_reward, g.coin_quota) = (kind, quota);
        g.level_coins = 29;
        g.finish_level();
        assert!(!g.world_map.as_ref().unwrap().objects.has(map_objects::WHITE_HOUSE), "29 of 30");
        let map = g.world_map.as_mut().unwrap();
        map.white_house_given = false;
        (map.y, map.x) = (0x20, 0x40);
        map.clear_here();
        (map.y, map.x) = (0x20, 0x80);
        g.level_coins = 30;
        g.finish_level();
        let map = g.world_map.as_mut().unwrap();
        assert!(map.objects.has(map_objects::WHITE_HOUSE));
        (map.y, map.x) = (0x20, 0x40);
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        assert_eq!((g.pending_house.take(), g.house_choice), (Some(WHITE_HOUSE), Some(0x0A)));
        let (w, h) = (16, 27);
        let mut m = vec![SKY; w * h];
        m[24 * w..25 * w].fill(0x53);
        for y in 22..24 {
            m[y * w + 6..y * w + 9].fill(0x81);
        }
        let list = [sma4_assets::EnemySpawn { kind: TOAD, col: 0x0D, row: 0x13, ..Default::default() }];
        g.enter_map_house(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), &list, vec![0x10, 0xFF]);
        for _ in 0..toad_house::ARRIVAL_FREEZE {
            g.step(Buttons::empty());
        }
        g.player = Player::spawn(0x70 + 2, 24 * TILE_PX - 16);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::B);
        let mut frames = 0;
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 500);
        }
        assert_eq!(g.inventory.as_slice(), [inventory::ANCHOR]);
    }

    /// mGBA, World 1's spade: A at frame 0, the iris on Toad's room starts growing at frame
    /// 75 (sub-state 0x23) and the room's own handler (sub-state 0x24) runs from frame 107.
    #[test]
    fn the_spade_room_opens_75_frames_after_a() {
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.show_idle();
        map.nodes.push(sma4_assets::MapNode { y: 0x60, x: 0x80, tileset: spade::TILESET, level: 0x8000, enemies: 0x8001 });
        (map.y, map.x) = (0x60, 0x80);
        g.world_map = Some(map);
        g.spade_data = Some(sma4_assets::SpadeAsset::default());
        g.screen = Screen::Map;
        g.step(Buttons::empty());
        g.step(Buttons::A);
        let (mut f, mut iris_from, mut room_from) = (0, None, None);
        while room_from.is_none() {
            g.step(Buttons::empty());
            f += 1;
            let s = g.spade.as_ref();
            if iris_from.is_none() && matches!(s.map(|s| s.phase), Some(spade::Phase::Opening(k)) if k >= spade::OPEN_BLACK) {
                iris_from = Some(f);
            }
            if s.is_some_and(|s| s.phase == spade::Phase::Room) {
                room_from = Some(f);
            }
            assert!(f < 300);
        }
        assert_eq!((iris_from, room_from), (Some(75), Some(107)));
    }

    /// L opens the item panel; a mushroom makes Mario big; the Warp Whistle's whirlwind
    /// takes him to World 9 (`warp`), where he lands on its first spot.
    #[test]
    fn the_item_panel_uses_power_ups_and_the_warp_whistle() {
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.show_idle();
        g.world_map = Some(map);
        g.screen = Screen::Map;
        g.inventory = vec![inventory::MUSHROOM, inventory::WARP_WHISTLE];
        let press = |g: &mut Game, b: Buttons, wait: u32| {
            g.step(Buttons::empty());
            g.step(b);
            for _ in 0..wait {
                g.step(Buttons::empty());
            }
        };
        press(&mut g, Buttons::L, 30);
        assert_eq!(g.item_panel.as_ref().map(|p| p.state), Some(inventory::State::Menu));
        // Recorded in mGBA (A at frame 0): the panel down in 13 frames, the bar up in 6;
        // the form changes at 19, then the puff over Mario (palette 1) from 20 to 39 by
        // 0x03003CB1 (tiles 0x16 x5, 0x18, 0x1A, 0x1C x4, 0x1E x3); the map goes on at 40.
        g.step(Buttons::empty());
        g.step(Buttons::A);
        let mut cells = vec![];
        for f in 1..=39 {
            g.step(Buttons::empty());
            assert_eq!(g.player.form == Form::Big, f >= 19, "frame {f}");
            assert_eq!(g.item_panel.is_none(), f >= 39, "frame {f}");
            if let Some((cell, y, x)) = g.item_puff {
                let map = g.world_map.as_ref().unwrap();
                assert_eq!((y, x), (map.y, map.x));
                cells.push((f, cell));
            }
        }
        let want: Vec<(u32, u32)> = (20..=39).map(|f| (f, [0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4][f as usize - 20])).collect();
        assert_eq!(cells, want);
        g.step(Buttons::empty());
        assert_eq!(g.item_puff, None);
        assert_eq!((g.player.form, g.inventory.as_slice()), (Form::Big, &[inventory::WARP_WHISTLE][..]));
        press(&mut g, Buttons::L, 30);
        press(&mut g, Buttons::A, 30);
        assert!(g.warp.is_some() && g.inventory.is_empty());
        let mut frames = 0;
        while g.pending_world.is_none() {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 600);
        }
        assert_eq!((g.pending_world.take(), g.status.world), (Some(warp::WARP_ZONE), 9));
        g.enter_world(world_map::tests::world1());
        while g.warp.is_some() {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 2000);
        }
        let map = g.world_map.as_ref().unwrap();
        assert_eq!((map.y, map.x), warp::LANDING);
    }

    /// The music box (recorded in mGBA, World 1): 0x03002D50 = 2 once used, the walkers
    /// asleep; a lost life counts it to 1 (still asleep), a second to 0. A second box is
    /// refused while they sleep. A map Toad House's way back does not count.
    #[test]
    fn the_music_box_puts_the_walkers_to_sleep_for_two_ways_back() {
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.show_idle();
        g.world_map = Some(map);
        g.screen = Screen::Map;
        g.inventory = vec![inventory::MUSIC_BOX, inventory::MUSIC_BOX];
        let use_first = |g: &mut Game| {
            g.step(Buttons::empty());
            g.step(Buttons::L);
            for _ in 0..30 {
                g.step(Buttons::empty());
            }
            g.step(Buttons::A);
            for _ in 0..30 {
                g.step(Buttons::empty());
            }
        };
        use_first(&mut g);
        assert_eq!(g.music_box, 2);
        assert!(g.world_map.as_ref().unwrap().objects.asleep);
        assert_eq!(g.inventory, vec![inventory::MUSIC_BOX]);
        assert!(!g.item_checks().music_box, "refused while they sleep");
        g.exit_kind = level_exit_kind(0x102);
        g.lose_life();
        assert_eq!(g.music_box, 2, "a map Toad House does not count");
        g.exit_kind = level_exit_kind(0x22);
        g.lose_life();
        assert_eq!(g.music_box, 1);
        assert!(g.world_map.as_ref().unwrap().objects.asleep);
        g.lose_life();
        assert_eq!(g.music_box, 0);
        assert!(!g.world_map.as_ref().unwrap().objects.asleep);
        assert!(g.item_checks().music_box);
    }

    #[test]
    fn a_world_9_pipe_leads_to_its_world_once_the_iris_has_closed() {
        // mGBA: A on pipe "2" closes the iris (map sub-state 0x17), then World 2 (0x03002A69 =
        // the spot's tileset nibble, 1) starts with its "WORLD 2" panel.
        let mut g = Game::new();
        let mut map = world_map::tests::world1().with_world(warp::WARP_ZONE);
        map.nodes = vec![sma4_assets::MapNode { y: 0x20, x: 0x40, tileset: 1, level: 0x813, enemies: 0x813 }];
        (map.y, map.x) = (0x20, 0x40);
        g.world_map = Some(map);
        g.screen = Screen::Map;
        g.step(Buttons::empty());
        g.step(Buttons::A);
        let mut frames = 0;
        while g.pending_world.is_none() {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!((g.pending_world, g.status.world, g.pending_level.is_none()), (Some(1), 2, true));
        g.pending_world = None;
        g.enter_world(world_map::tests::world1().with_world(1));
        let map = g.world_map.as_ref().unwrap();
        assert!(matches!(map.phase, world_map::MapPhase::Intro(_)), "the world's panel and stars");
        assert_eq!((map.y, map.x), (0x40, 0x20), "at the world's start");
    }

    #[test]
    fn a_whirlwind_drifts_over_catches_and_swings_the_player_as_in_the_rom() {
        let mut g = Game::new();
        // Level 0x59 at col 81: ground at row 26, the whirlwind's top at row 18.
        let (w, h) = (30, 27);
        let mut m = vec![SKY; w * h];
        m[26 * w..27 * w].fill(0x53);
        let list = [sma4_assets::EnemySpawn { kind: enemies::WHIRLWIND, col: 14, row: 18, ..Default::default() }];
        g.play(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), (12 * TILE_PX, 26 * TILE_PX - 16), &list, 0);
        let mut held = Vec::new();
        for _ in 0..300 {
            g.step(Buttons::empty());
            let Some(e) = g.enemies.iter().find(|e| e.kind == enemies::WHIRLWIND) else { break };
            if e.whirl.holding {
                let (x, y) = g.player.frame();
                held.push((x - e.px().0, y - e.px().1));
            }
        }
        // mGBA (level 0x59, small Mario standing still under it): from the catch on, the
        // frame's y less the whirlwind's top, and its x less the whirlwind's x.
        let rom_y = [
            94, 91, 89, 86, 84, 81, 77, 74, 70, 66, 62, 58, 54, 50, 46, 42, 38, 34, 30, 26, 22, 18, 14, 10, 7, 4, 1,
            -2, -5, -7, -9, -11, -12, -13, -14, -15, -16, -16, -16, -16, -15, -14, -13, -12, -11, -9, -7, -5, -2, 1,
            4, 7, 10, 14, 18, 22, 25, 29, 32, 34, 37, 39, 41, 43, 44, 46, 47, 47, 48, 48, 48, 48, 47, 47, 46, 44, 43,
            41, 39, 37, 34, 32, 29, 25, 22, 18, 14,
        ];
        let rom_x = [-15, -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0];
        assert!(held.len() > rom_y.len(), "caught");
        let ys: Vec<i32> = held.iter().map(|&(_, y)| y).collect();
        assert_eq!(&ys[..rom_y.len()], &rom_y[..], "the swing, as the ROM's");
        for (i, &(x, _)) in held.iter().take(rom_y.len()).enumerate() {
            let rom = rom_x.get(i).copied().unwrap_or(0);
            assert!((x - rom).abs() <= 1, "{i}: {x} vs {rom}");
        }
    }

    #[test]
    fn behind_the_scenery_the_warp_trigger_leads_to_the_toad_house_and_its_chest() {
        use toad_house::{ARRIVAL, HIDDEN_HOUSE, TOAD, WARP_TRIGGER, WARP_WHISTLE};
        let mut g = Game::new();
        // 1-3's end: dark scenery (metatile 0, not sky) over the ground, the trigger ahead.
        let (w, h) = (20, 10);
        let mut m = vec![0u16; w * h];
        m[(h - 1) * w..].fill(0x53);
        let list = [sma4_assets::EnemySpawn { kind: WARP_TRIGGER, col: 10, row: 7, ..Default::default() }];
        let start = (2 * TILE_PX, 9 * TILE_PX - 16);
        g.play(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), start, &list, 0);
        for _ in 0..200 {
            g.step(Buttons::RIGHT);
        }
        assert_eq!(g.pending_house, None, "in front of the scenery nothing happens");
        g.play(g.level.clone(), start, &list, 0);
        g.player.behind = player::WHITE_BLOCK_TIME;
        for _ in 0..200 {
            g.step(Buttons::RIGHT);
            if g.pending_house.is_some() {
                break;
            }
        }
        assert_eq!(g.pending_house.take(), Some(HIDDEN_HOUSE));
        // The house: floor on row 24, a chest (collision ids 0x81-0x84) on rows 22-23.
        let (w, h) = (16, 27);
        let mut m = vec![SKY; w * h];
        m[24 * w..25 * w].fill(0x53);
        for y in 22..24 {
            m[y * w + 6..y * w + 9].fill(0x81);
        }
        let list = [sma4_assets::EnemySpawn { kind: TOAD, col: 0x0C, row: 0x03, ..Default::default() }];
        g.enter_house(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), &list, vec![0x10, 0xFF]);
        assert_eq!(g.player.frame(), ARRIVAL);
        for _ in 0..toad_house::ARRIVAL_FREEZE {
            g.step(Buttons::RIGHT);
        }
        assert_eq!(g.player.frame(), ARRIVAL, "frozen while Toad talks");
        g.player = Player::spawn(0x68 + 2, 24 * TILE_PX - 16);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::B);
        assert!(g.house.as_ref().unwrap().item.is_some(), "the chest opens");
        let mut frames = 0;
        let mut lid = None;
        while g.screen == Screen::Level {
            g.step(Buttons::RIGHT);
            lid = lid.or(g.house.as_ref().and_then(|h| h.chest_lid));
            frames += 1;
            assert!(frames < 400);
        }
        assert_eq!(g.inventory, [WARP_WHISTLE]);
        assert_eq!(lid, Some((0x68, 0x160)), "the chest opens");
        assert_eq!(g.player.frame().0, 0x68, "held while the item is out");
    }

    #[test]
    fn venus_fire_trap_spits_once_per_appearance_in_world_1_and_twice_later() {
        let shots = |world: u8| {
            let (w, h) = (40, 10);
            let mut kinds = vec![TileKind::Empty; w * h];
            kinds[(h - 1) * w..].fill(TileKind::Solid);
            let list = [sma4_assets::EnemySpawn { kind: enemies::FIRE_PIRANHA, col: 6, row: 6, ..Default::default() }];
            let mut g = Game::new();
            g.status.world = world;
            g.enter_level(Level::from_kinds(w, h, &kinds).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), (12 * TILE_PX, 9 * TILE_PX - 16), &list);
            let (mut n, mut last) = (0, 0);
            // One appearance: hidden 0x60, up, out 0x60, down.
            for _ in 0..0xF0 {
                g.invulnerable = 2;
                g.step(Buttons::empty());
                n += g.fireballs.len().saturating_sub(last);
                last = g.fireballs.len();
            }
            n
        };
        assert_eq!(shots(1), 1);
        assert_eq!(shots(2), 2);
    }

    /// A Hammer Bro battle like World 1's arena 0x4E: one screen, ground on row 26, bricks
    /// on row 22 (columns 7-13), the Bro at (12, 24) and level effect 7 (list type 0x166).
    fn battle() -> Game {
        let (w, h) = (16, 27);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[26 * w..].fill(TileKind::Solid);
        kinds[22 * w + 7..22 * w + 14].fill(TileKind::Solid);
        let list = [
            sma4_assets::EnemySpawn { kind: enemies::HAMMER_BRO, col: 12, row: 24, ..Default::default() },
            sma4_assets::EnemySpawn { kind: fortress::CHEST_EXIT, col: 13, row: 20, ..Default::default() },
        ];
        let mut g = Game::new();
        g.enter_level(Level::from_kinds(w, h, &kinds).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), (2 * TILE_PX, 26 * TILE_PX - 16), &list);
        g.set_time_limit(200);
        g.battle = Some(9);
        g
    }

    #[test]
    fn a_projectile_hitting_the_star_turns_into_a_puff_that_holds_its_slot() {
        let mut g = battle();
        g.enemies.clear();
        g.player.star = 0xFF;
        g.camera_zones.settle(&g.player);
        let form = g.player.form;
        let (fx, fy) = g.player.frame();
        // A fireball on the player's frame (0x0808CC9C: x - frame x + 6 < 0x10, y 0x12 down).
        g.fireballs.push(enemies::Fireball { x: fx * player::SUB, y: (fy + 0x12) * player::SUB, vx: 0, vy: 0, age: 0 });
        g.step(Buttons::empty());
        assert!(g.fireballs.is_empty(), "the slot became the puff");
        assert_eq!(g.puffs.len(), 1);
        let p = g.puffs[0];
        assert_eq!((p.x, p.y, p.life, p.slot), (fx, fy + 0x12, fortress::PUFF_LIFE, fortress::PuffSlot::Fireball));
        assert_eq!(g.player.form, form, "no hit");
        assert_eq!(g.sounds.iter().filter(|&&s| s == sound::KICK).count(), 1, "0x0808CAEC: sound 0x7F");
        // 0x0808F568: drawn with +0x14 = 0x16 down to 0, then the slot is free.
        let mut shown = 0;
        while !g.puffs.is_empty() {
            g.step(Buttons::empty());
            shown += g.puffs.len();
        }
        assert_eq!(shown, 0x17);
        // Without the star it hurts and flies on.
        g.player.star = 0;
        g.fireballs.push(enemies::Fireball { x: fx * player::SUB, y: (fy + 0x12) * player::SUB, vx: 0, vy: 0, age: 0 });
        g.step(Buttons::empty());
        assert!(g.puffs.is_empty());
        assert_eq!(g.fireballs.len(), 1);
        assert!(g.invulnerable > 0 || g.dying.is_some(), "hurt");
    }

    #[test]
    fn the_hammer_bro_throws_hammers_and_its_chest_comes_once_it_is_gone() {
        let mut g = battle();
        let mut thrown = 0;
        for _ in 0..300 {
            g.invulnerable = 100;
            let before = g.hammers.len();
            g.step(Buttons::empty());
            thrown += g.hammers.len().saturating_sub(before);
            assert!(g.chest.is_none(), "not while the Bro is there");
        }
        assert!(g.enemies.iter().any(|e| e.kind == enemies::HAMMER_BRO));
        assert!(thrown >= 3, "it throws hammers ({thrown})");
        // Knocked out: once its hammers have gone too, the chest drops on the far side
        // (the player is left of x 0x80: camera + 0xC0, y 0x170, 0x0804D12C).
        g.enemies.clear();
        for _ in 0..200 {
            g.invulnerable = 100;
            g.step(Buttons::empty());
            if g.chest.is_some() {
                break;
            }
        }
        assert!(g.hammers.is_empty());
        let c = g.chest.expect("a chest");
        assert_eq!(c.px(), (0xC0, 0x170));
        // Opened: its item (the map object's, a Starman) goes into the inventory and the
        // level ends 0x60 frames later.
        let mut got = false;
        for _ in 0..400 {
            g.invulnerable = 100;
            g.step(if g.player.px().0 < 0xB8 { Buttons::RIGHT } else { Buttons::empty() });
            got |= g.inventory.contains(&9);
            if g.screen == Screen::Map {
                break;
            }
        }
        assert!(got, "the Starman");
        assert_eq!(g.screen, Screen::Map);
        assert_eq!(g.battle, None);
    }

    /// A flat arena 0x100 px into a 0xA00 px level, Boom Boom in it.
    fn arena() -> Game {
        let (w, h) = (160, 27);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[25 * w..].fill(TileKind::Solid);
        let list = [sma4_assets::EnemySpawn { kind: boom_boom::BOOM_BOOM, col: 156, row: 23, ..Default::default() }];
        let mut g = Game::new();
        g.enter_level(Level::from_kinds(w, h, &kinds).with_start_camera_y(h as i32 * TILE_PX - SCREEN_H as i32), (130 * TILE_PX, 25 * TILE_PX - 16), &list);
        g.set_time_limit(300);
        g
    }

    #[test]
    fn the_star_bursts_boom_boom_at_once_and_the_clock_stops() {
        let mut g = arena();
        for _ in 0..600 {
            g.invulnerable = 100;
            g.step(if g.camera().0 < 0x8F0 { Buttons::RIGHT } else { Buttons::empty() });
        }
        assert!(g.boom_boom.is_some_and(|b| b.phase >= 2));
        let b = g.boom_boom.unwrap();
        let (bx, by) = b.px();
        g.player = Player::spawn(bx + 10, by + 12);
        g.player.star = 100;
        g.step(Buttons::empty());
        assert!(g.boom_boom.is_none() && g.ball.is_some(), "burst at once");
        let clock = g.status.clock;
        for _ in 0..120 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.status.clock, clock, "the clock holds after the burst");
    }

    #[test]
    fn the_arena_lock_holds_mario_still_in_the_air_and_after_the_intro() {
        // mGBA, 0x18E: jumping in with Right held, x stays 0xA65F0 from the lock to the
        // first frame after the intro, while the speed dither 0x03003CED steps on.
        let mut g = arena();
        let mut locked = None;
        let (mut waited, mut held) = (0, 0);
        for _ in 0..900 {
            g.invulnerable = 100;
            let jump = if g.camera().0 >= 0x8D8 { Buttons::A } else { Buttons::empty() };
            let (frozen, dither) = (g.boss_freeze, g.player.dither);
            g.step(Buttons::RIGHT | jump);
            let Some(x) = locked else {
                if g.camera_limits.0 == Some(0x8F8) {
                    assert!(!g.player.on_ground, "locked in the air");
                    locked = Some(g.player.x);
                }
                continue;
            };
            if held == 0 || frozen {
                assert_eq!(g.player.x, x, "no creep");
            }
            if frozen {
                held += 1;
                assert_eq!(g.player.dither, dither.wrapping_add(0x70), "the dither steps in the hold");
            } else if held == 0 {
                waited += 1;
            } else {
                assert_eq!((g.player.x, g.player.vx), (x, 0), "the first frame goes by the held speed");
                g.step(Buttons::RIGHT);
                g.step(Buttons::RIGHT);
                assert!(g.player.x > x, "then he walks");
                assert!(waited > 5, "waited in the air ({waited})");
                return;
            }
        }
        panic!("the intro never ended");
    }

    #[test]
    fn a_stomp_on_boom_boom_needs_the_roms_boxes_to_meet_and_bounces_as_set() {
        // mGBA, 0x18E: small Mario falling at x + 8 with his frame 0x18 px above Boom Boom is
        // not on him yet (his box starts 17 px down, 13 high; Boom Boom's 10 px down).
        let mut g = arena();
        for _ in 0..600 {
            g.invulnerable = 100;
            g.step(if g.camera().0 < 0x8F0 { Buttons::RIGHT } else { Buttons::empty() });
        }
        while g.boom_boom.unwrap().anim != 0 {
            g.step(Buttons::empty());
        }
        let b = g.boom_boom.unwrap();
        let (bx, by) = b.px();
        let at = |dy: i32| {
            let mut p = Player::spawn(0, 0);
            p.set_frame_sub((bx + 8) * player::SUB, (by - dy) * player::SUB);
            assert_eq!(p.frame(), (bx + 8, by - dy));
            p
        };
        assert!(!b.touches(&at(0x15)), "a pixel short");
        assert!(b.touches(&at(0x14)), "the boxes meet");
        // From the side (less than 8 px above him) he hurts; from above he is stomped.
        let hit = |dy: i32| {
            let (mut b, p) = (b, at(dy));
            b.step(&g.level, &p, g.camera().0, false, true, 1)
        };
        assert!(hit(8).stomped.is_some() && !hit(8).hurt_player);
        assert!(hit(7).stomped.is_none() && hit(7).hurt_player);
        // The first move of the bounce goes by the speed as set: 3 px up.
        g.player = at(0x10);
        g.player.on_ground = false;
        g.player.vy = 0x20 * player::UNIT;
        while g.boom_boom.unwrap().hp == b.hp {
            g.step(Buttons::empty());
        }
        let y = g.player.y;
        assert_eq!(g.player.vy, boom_boom::STOMP_BOUNCE);
        g.step(Buttons::empty());
        assert_eq!(g.player.y - y, -3 * player::SUB);
    }

    #[test]
    fn world_2s_boom_boom_closes_his_arena_with_paired_blocks() {
        let mut g = arena();
        g.level.id = 0x18E;
        g.status.world = 2;
        // He spawns when his column comes up, after this (init 0x0806CB5C reads the id).
        let mut seen = Vec::new();
        for _ in 0..600 {
            g.invulnerable = 100;
            g.step(if g.camera().0 < 0x8F0 { Buttons::RIGHT } else { Buttons::empty() });
            if let Some(b) = g.boom_boom {
                seen.push(b.arena);
            }
        }
        assert!(seen.iter().all(|&a| a == 1), "arena 1");
        let b = g.boom_boom.unwrap();
        assert!(b.phase >= 2);
        // Three steps (0x70): blocks 0x5D at rows 0x17-0x19, 0x5B one column left of them.
        let col = (0x8F8 + 8) / TILE_PX;
        for row in 0x17..=0x19 {
            assert_eq!(g.level.metatile(col, row), Some(0x5D), "row {row:#x}");
            assert_eq!(g.level.metatile(col - 1, row), Some(0x5B), "row {row:#x}");
        }
        assert_ne!(g.level.metatile(col, 0x16), Some(0x5D));
    }

    #[test]
    fn boom_boom_locks_the_arena_takes_three_stomps_and_leaves_the_ball() {
        let mut g = arena();
        // Walk in until the camera locks and the intro runs.
        for _ in 0..600 {
            g.invulnerable = 100;
            g.step(if g.camera().0 < 0x8F0 { Buttons::RIGHT } else { Buttons::empty() });
        }
        let b = g.boom_boom.expect("Boom Boom spawned");
        assert!(b.phase >= 2, "the fight started (phase {})", b.phase);
        assert_eq!(g.camera().0, 0x908, "camera locked after the slide");
        assert_eq!(g.level.metatile(144, 21), Some(boom_boom::INTRO_BLOCK), "the arena is closed behind the player");
        let mut stomps = 0;
        for _ in 0..4000 {
            let Some(b) = g.boom_boom else { break };
            // Drop onto him whenever he can be stomped.
            if b.dazed == 0 && b.phase != 5 && g.player.vy >= 0 {
                let (bx, by) = b.px();
                g.player = Player::spawn(bx + 10, by - 4);
                g.player.vy = 0x20;
            }
            g.invulnerable = 100;
            let before = g.boom_boom.map(|b| b.hp);
            g.step(Buttons::empty());
            if g.boom_boom.is_some() && g.boom_boom.map(|b| b.hp) != before {
                stomps += 1;
            }
            if g.boom_boom.is_none() {
                let ball = g.ball.expect("the ball");
                assert_eq!(ball.vy(), boom_boom::BALL_LEAP, "its first step is the next frame's");
            }
        }
        assert_eq!(stomps, 3);
        assert!(g.boom_boom.is_none() && g.ball.is_some(), "he burst into the ball");
        // Touch the ball once it falls.
        for _ in 0..200 {
            if let Some(ball) = g.ball {
                let (x, y) = ball.px();
                g.player = Player::spawn(x + 2, y);
            }
            g.step(Buttons::empty());
        }
        assert!(g.fortress_clear.is_some(), "touching the ball clears the fortress");
        let score = g.status.score;
        for _ in 0..2000 {
            g.step(Buttons::empty());
        }
        assert!(g.status.score > score, "the clock is counted into the score");
        assert_eq!(g.screen, Screen::Map);
    }

    #[test]
    fn mario_stands_still_from_the_ball_to_the_end_and_the_clock_pays_full_points() {
        // mGBA, 0x18E: 0x0806DF60 and 0x0809588C hold him every frame, whatever is pressed.
        let mut g = arena();
        for _ in 0..600 {
            g.invulnerable = 100;
            g.step(if g.camera().0 < 0x8F0 { Buttons::RIGHT } else { Buttons::empty() });
        }
        let b = g.boom_boom.expect("Boom Boom");
        g.player.star = 100;
        g.player.x = b.x;
        g.player.y = b.y;
        g.step(Buttons::empty());
        let ball = g.ball.expect("the ball");
        assert_eq!((ball.x, ball.y), {
            let b = boom_boom::Ball::burst(&b);
            (b.x, b.y)
        }, "it only starts to move the frame after the burst");
        g.player.star = 0;
        for _ in 0..200 {
            if g.fortress_clear.is_some() {
                break;
            }
            let (x, y) = g.ball.expect("still there").px();
            g.player.x = (x + 2) * player::SUB;
            g.player.y = y * player::SUB;
            g.step(Buttons::RIGHT);
        }
        assert!(g.fortress_clear.is_some(), "touched");
        for _ in 0..3 {
            g.step(Buttons::RIGHT);
        }
        let units = |c: [u8; 3]| c.iter().fold(0u32, |n, &d| n * 10 + d as u32);
        let (x, clock, score) = (g.player.x, units(g.status.clock), g.status.score);
        while g.fortress_clear.is_some() {
            g.step(Buttons::RIGHT | Buttons::B);
            assert_eq!((g.player.x, g.player.vx), (x, 0));
        }
        // 0x0816EE44: 100 points a unit, in tens.
        assert!(clock > 0);
        assert_eq!(g.status.score - score, clock * 10);
    }

    #[test]
    fn the_clock_skips_the_frames_that_draw_a_new_column() {
        // 0x03003DCF bit 3 (0x0800CFF4): walking along loses clock frames, standing none.
        let ticks = |held: Buttons| {
            let mut g = arena();
            g.enemies.clear();
            g.player.x = 20 * TILE_PX * player::SUB;
            for _ in 0..100 {
                g.step(held);
            }
            // From one tick to the fourth after it.
            let mut ticks = Vec::new();
            for f in 0..2000 {
                let clock = g.status.clock;
                g.step(held);
                if g.status.clock != clock {
                    ticks.push((f, g.camera().0));
                }
                if ticks.len() == 5 {
                    break;
                }
            }
            (ticks[4].0 - ticks[0].0, (ticks[4].1 >> 3) - (ticks[0].1 >> 3))
        };
        let (still, none) = ticks(Buttons::empty());
        let (walking, columns) = ticks(Buttons::RIGHT);
        assert_eq!(none, 0);
        assert!(columns > 10);
        assert_eq!(still, 4 * 41);
        assert!((walking - still - columns).abs() <= 1, "{walking} frames, {still} standing, {columns} columns");
    }

    #[test]
    fn the_camera_waits_the_frame_mario_turns_round() {
        // 0x0809869C jumps past the x scroll when +0x60 differs from +0x23.
        let mut g = arena();
        g.enemies.clear();
        g.player.x = 60 * TILE_PX * player::SUB;
        for _ in 0..80 {
            g.step(Buttons::RIGHT);
        }
        let x = g.camera().0;
        g.step(Buttons::RIGHT);
        assert!(g.camera().0 > x, "scrolling along");
        let x = g.camera().0;
        g.step(Buttons::LEFT);
        assert!(g.player.facing_left && g.player.vx > 0, "still sliding right");
        assert_eq!(g.camera().0, x);
        g.step(Buttons::LEFT);
        assert!(g.camera().0 > x, "and on with the slide");
    }

    #[test]
    fn the_camera_stays_while_mario_is_frozen() {
        // +0x40: 0x080A8000 only draws him.
        let mut g = arena();
        g.enemies.clear();
        g.player.x = 60 * TILE_PX * player::SUB;
        for _ in 0..80 {
            g.step(Buttons::RIGHT);
        }
        let at = g.camera();
        g.freeze = 5;
        for _ in 0..5 {
            g.step(Buttons::RIGHT);
            assert_eq!(g.camera(), at);
        }
    }

    #[test]
    fn a_dry_bones_left_behind_comes_back_with_its_column_and_bands_hold_a_slot() {
        let (w, h) = (160, 27);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[25 * w..].fill(TileKind::Solid);
        let s = |kind, col, extra| sma4_assets::EnemySpawn { kind, col, row: 24, extra };
        let list = [
            s(camera_zones::BAND_LEFT, 28, [0, 0]),
            s(enemies::DRY_BONES, 28, Default::default()),
            s(camera_zones::BAND_RIGHT, 40, [0, 0]),
        ];
        let mut g = Game::new();
        g.enter_level(Level::from_kinds(w, h, &kinds).with_start_camera_y(272), (18 * TILE_PX, 24 * TILE_PX), &list);
        g.set_time_limit(300);
        let walk = |g: &mut Game, held: Buttons, until: &dyn Fn(&Game) -> bool| {
            for _ in 0..2000 {
                g.invulnerable = 100;
                g.step(held | Buttons::B);
                if until(g) {
                    return;
                }
            }
            panic!("never");
        };
        walk(&mut g, Buttons::RIGHT, &|g| !g.enemies.is_empty());
        assert_eq!(g.enemies[0].slot, enemies::LIST_SLOT_TOP - 1, "below the band's");
        walk(&mut g, Buttons::RIGHT, &|g| g.enemies.is_empty());
        walk(&mut g, Buttons::RIGHT, &|g| g.camera().0 > 41 * TILE_PX + 0x40);
        assert_eq!(g.spawner.band_slots().count(), 0, "the band went off screen too");
        walk(&mut g, Buttons::LEFT, &|g| !g.enemies.is_empty());
        assert_eq!(g.enemies[0].kind, enemies::DRY_BONES);
    }

    #[test]
    fn a_buzzy_that_fell_into_a_pit_comes_back_with_its_column() {
        let (w, h) = (160, 27);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in (0..w).filter(|x| !(30..33).contains(x)) {
            kinds[25 * w + x] = TileKind::Solid;
        }
        let list = [sma4_assets::EnemySpawn { kind: enemies::BUZZY, col: 36, row: 24, extra: Default::default() }];
        let mut g = Game::new();
        g.enter_level(Level::from_kinds(w, h, &kinds).with_start_camera_y(272), (18 * TILE_PX, 23 * TILE_PX), &list);
        g.set_time_limit(300);
        let until = |g: &mut Game, held: Buttons, end: &dyn Fn(&Game) -> bool| {
            for _ in 0..2000 {
                g.invulnerable = 100;
                g.step(held);
                if end(g) {
                    return;
                }
            }
            panic!("never");
        };
        until(&mut g, Buttons::RIGHT, &|g| !g.enemies.is_empty());
        let mut deepest = 0;
        for _ in 0..2000 {
            g.invulnerable = 100;
            g.step(Buttons::empty());
            let Some(e) = g.enemies.first() else { break };
            deepest = e.px().1;
        }
        assert!(g.enemies.is_empty() && (0x1F0..0x204).contains(&deepest), "{deepest:x}");
        // Its column goes out of the band and comes in again.
        until(&mut g, Buttons::LEFT, &|g| g.camera().0 == 0);
        until(&mut g, Buttons::RIGHT, &|g| !g.enemies.is_empty());
        assert_eq!(g.enemies[0].kind, enemies::BUZZY);
    }

    #[test]
    fn advance_coin_needs_progress_and_a_head_hit_then_counts_the_coins_to_go() {
        let (w, h) = (30, 12);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        let list = [
            sma4_assets::EnemySpawn { kind: advance_coin::QUOTA, col: 1, row: 44, ..Default::default() },
            sma4_assets::EnemySpawn { kind: advance_coin::COIN, col: 7, row: 6, ..Default::default() },
        ];
        let start = (7 * TILE_PX + 2, 11 * TILE_PX - 32);
        // A new game (progress 0) never shows it.
        let mut g = Game::new();
        g.enter_level(Level::from_kinds(w, h, &kinds), start, &list);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        assert!(g.advance_coins.is_empty());
        assert_eq!(g.coin_quota, 44, "the quota entry is read either way");
        // Beaten: the coin is there, its cell solid; a jump into it sets it off.
        let mut g = Game::new();
        g.progress = 1;
        g.enter_level(Level::from_kinds(w, h, &kinds), start, &list);
        g.player.set_form(Form::Big);
        g.step(Buttons::empty());
        g.step(Buttons::empty());
        assert_eq!(g.advance_coins.len(), 1);
        assert_eq!(g.level.at(7, 6), TileKind::Solid);
        let mut jumped = false;
        for f in 0..400 {
            let held = if (15..35).contains(&f) { Buttons::A } else { Buttons::empty() };
            g.step(held);
            jumped |= g.advance_coins[0].freezes();
        }
        assert!(jumped, "the head hit freezes the game while the coin flies");
        assert_eq!(g.advance_coins[0].phase(), advance_coin::Phase::Counting);
        assert_eq!(g.advance_coins[0].remaining(g.level_coins, g.coin_quota), [0, 4, 4]);
    }

    /// World 1-4 in mGBA: the coin counter, the quota and the hit flag (+0xE67) survive an
    /// area switch; a hit coin does not come back in the same level.
    #[test]
    fn advance_coin_state_belongs_to_the_level_not_the_area() {
        let (w, h) = (30, 12);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        let level = || Level::from_kinds(w, h, &kinds);
        let list = [
            sma4_assets::EnemySpawn { kind: advance_coin::QUOTA, col: 1, row: 44, ..Default::default() },
            sma4_assets::EnemySpawn { kind: advance_coin::COIN, col: 7, row: 6, ..Default::default() },
        ];
        let mut g = Game::new();
        g.progress = 1;
        g.enter_level(level(), (7 * TILE_PX + 2, 11 * TILE_PX - 32), &list);
        g.player.set_form(Form::Big);
        for f in 0..300 {
            g.step(if (15..35).contains(&f) { Buttons::A } else { Buttons::empty() });
        }
        assert!(g.advance_taken);
        g.level_coins = 7;
        let to = pipes::AreaRequest {
            level: 0,
            enemies: 0,
            tileset: 0,
            exit: sma4_assets::PipeExit { page: 0, x: 0x40, y: 0x40, dir: pipes::SKY_EXIT, camera_y: 0 },
        };
        g.enter_area(level(), &list, &to);
        for _ in 0..5 {
            g.step(Buttons::empty());
        }
        assert_eq!((g.level_coins, g.coin_quota, g.advance_taken), (7, 44, true));
        assert!(g.advance_coins.is_empty(), "0x08076C94 removes a coin once one was hit");
        // Starting the level again (from the map, or after a lost life) clears it all.
        g.enter_level(level(), (7 * TILE_PX + 2, 11 * TILE_PX - 32), &list);
        g.step(Buttons::empty());
        assert_eq!((g.level_coins, g.advance_taken, g.advance_coins.len()), (0, false, 1));
    }

    /// The head hit counts anywhere the ROM's touch boxes overlap (mGBA: frame x 100-124
    /// for big Mario under World 1-4's coin at x 112), not only under the head's centre.
    #[test]
    fn advance_coin_is_hit_off_centre() {
        let (w, h) = (30, 12);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        let list = [sma4_assets::EnemySpawn { kind: advance_coin::COIN, col: 7, row: 6, ..Default::default() }];
        for fx in [100, 104, 120, 124] {
            let mut g = Game::new();
            g.progress = 1;
            g.enter_level(Level::from_kinds(w, h, &kinds), (fx + 2, 11 * TILE_PX - 32), &list);
            g.player.set_form(Form::Big);
            let mut hit = false;
            for f in 0..60 {
                g.step(if (15..35).contains(&f) { Buttons::A } else { Buttons::empty() });
                hit |= g.advance_taken;
            }
            assert!(hit, "frame x {fx}");
        }
    }

    #[test]
    fn world_1_4_scrolls_by_itself_pushes_the_player_and_its_lifts_fall_when_stood_on() {
        // Ground on the last row; the autoscroll entry at column 0 and a lift over a gap.
        let (w, h) = (60, 12);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..(h - 1) * w + 12].fill(TileKind::Solid);
        let list = [
            sma4_assets::EnemySpawn { kind: autoscroll::AUTOSCROLL, col: 0, row: 0, ..Default::default() },
            sma4_assets::EnemySpawn { kind: lifts::LIFT, col: 20, row: 8, ..Default::default() },
        ];
        let mut g = Game::new();
        g.autoscroll_scripts = Some(autoscroll::tests::scripts());
        g.enter_level(Level::from_kinds(w, h, &kinds), (2 * TILE_PX, 11 * TILE_PX - 16), &list);
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        let (cx, _) = g.camera();
        assert!(cx > 100, "the camera moved on its own: {cx}");
        assert!(g.player.frame().0 >= cx, "the player is pushed along, not left behind");
        assert!(g.lifts[0].px().0 < 20 * TILE_PX - 50, "the lift drifts left");
        assert!(!g.lifts[0].falling());
        // Stand on it: it falls, carrying the player.
        let (lx, ly) = g.lifts[0].px();
        g.player = Player::spawn(lx + 16, ly - 16 - 4);
        let mut rode = 0;
        for _ in 0..20 {
            g.step(Buttons::empty());
            if g.player.on_ground && g.player.frame().1 == g.lifts[0].px().1 - 0x1F {
                rode += 1;
            }
        }
        assert!(g.lifts[0].falling());
        assert!(g.lifts[0].px().1 > ly + 5);
        assert!(rode > 10, "the player rides it down ({rode} frames)");
    }

    /// The deck's sky (start kind 7) runs with the level: a flash starts with the thunder's
    /// sound and its first colour step on the same frame.
    #[test]
    fn the_decks_lightning_reports_its_thunder() {
        let (w, h) = (40, 20);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        let mut g = Game::new();
        let level = Level::from_kinds(w, h, &kinds).with_start_kind(airship::LANDING_KIND);
        g.enter_level(level, (4 * TILE_PX, (h as i32 - 1) * TILE_PX - 16), &[]);
        g.screen = Screen::Level;
        let mut flash = None;
        for f in 0..3000 {
            g.step(Buttons::empty());
            if g.sounds.contains(&sky::SOUND_THUNDER) {
                flash = Some((f, g.sky.unwrap().look));
                break;
            }
            assert_eq!(g.sky.unwrap().look, None, "no colour step before the first thunder");
        }
        let (_, look) = flash.expect("a flash within 3000 frames");
        assert_eq!(look, Some(0));
        g.step(Buttons::empty());
        assert!(!g.sounds.contains(&sky::SOUND_THUNDER), "once per flash");
    }

    /// mGBA (World 1's airship): while the autoscroll moves the camera down or up, a Bullet
    /// Bill's y moves by the same step in the same frame (0x080542D4).
    #[test]
    fn a_bullet_bill_rides_the_autoscrolls_y_step() {
        let (w, h) = (60, 30);
        let mut kinds = vec![TileKind::Empty; w * h];
        kinds[(h - 1) * w..].fill(TileKind::Solid);
        // A ledge on the screen: below it the player would fall out of view and die.
        kinds[8 * w..9 * w].fill(TileKind::Solid);
        let list = [sma4_assets::EnemySpawn { kind: autoscroll::AUTOSCROLL, col: 0, row: 0, ..Default::default() }];
        let mut g = Game::new();
        g.autoscroll_scripts = Some(sma4_assets::AutoscrollScripts {
            steps: [0, 1, -1, -1],
            scripts: vec![sma4_assets::ScrollScript { commands: vec![0x01, 0x00], durations: vec![0x08, 0xFF], then: 0 }],
            subs: vec![],
        });
        g.enter_level(Level::from_kinds(w, h, &kinds), (2 * TILE_PX, 8 * TILE_PX - 16), &list);
        g.screen = Screen::Level;
        g.step(Buttons::empty());
        let mut bill = ship::bullet_bill(0xA0, 0x100, &g.player);
        bill.vx = 0;
        g.enemies.push(bill);
        let mut moved = 0;
        for _ in 0..120 {
            let (cy, by) = (g.camera().1, g.enemies[0].y);
            g.step(Buttons::empty());
            let dy = g.camera().1 - cy;
            assert_eq!(g.enemies[0].y - by, dy * player::SUB);
            moved += dy;
        }
        assert!(moved > 10, "the camera went down {moved} px");
    }

    #[test]
    fn the_course_clear_walk_carries_on_off_the_end_of_the_ground() {
        // World 1-2: slope collision, and the ground ends before the player is off the
        // screen, so he walks off it and must keep going through the air (+0x43).
        let mut level = crate::level::test_hill();
        for x in 17..24 {
            level.set(x, 7, 0x80);
        }
        let mut g = Game::new();
        let list = [sma4_assets::EnemySpawn { kind: goal::GOAL, col: 1, row: 6, ..Default::default() }];
        g.enter_level(level, (TILE_PX, 7 * TILE_PX - 16), &list);
        g.set_time_limit(100);
        g.screen = Screen::Level;
        g.step(Buttons::empty());
        assert!(g.goal_camera.is_some(), "touched");
        let mut frames = 0;
        while g.screen == Screen::Level {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 3000, "stuck at {:?}", g.player.px());
        }
        assert_eq!(g.screen, Screen::Map);
    }

    #[test]
    fn touching_the_goal_card_clears_the_level() {
        let (w, h) = (40, 10);
        let mut kinds = vec![TileKind::Empty; w * h];
        for x in 0..w {
            kinds[(h - 1) * w + x] = TileKind::Solid;
        }
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        let list = [sma4_assets::EnemySpawn { kind: goal::GOAL, col: 6, row: 8, ..Default::default() }];
        g.enter_level(Level::from_kinds(w, h, &kinds), (6 * TILE_PX, ground), &list);
        g.set_time_limit(100);
        g.screen = Screen::Level;
        g.step(Buttons::empty());
        assert!(g.goal_camera.is_some(), "touched");
        let card = g.status.cards[0];
        assert!((1..=3).contains(&card));
        let x0 = g.player.px().0;
        let mut frames = 0;
        while g.screen == Screen::Level {
            // Input is ignored meanwhile.
            g.step(Buttons::LEFT | Buttons::A);
            frames += 1;
            assert!(frames < 2000, "never left the level");
        }
        assert_eq!(g.screen, Screen::Map);
        assert!(g.player.px().0 > x0 + 100, "walked off to the right");
        assert_eq!(g.status.seconds(), 0);
        assert_eq!(g.status.score, 10 * 50, "100 s at 50 points a second");
        assert_eq!(g.status.cards, [card, 0, 0]);
    }

    /// A Piranha Plant all the way out of a pipe whose top is at `y`, left column at `x`.
    fn plant_out(x: i32, y: i32, p: &player::Player) -> enemies::Enemy {
        let mut e = enemies::Enemy::spawn_at(enemies::PIRANHA, x, y, p);
        e.state = EnemyState::Plant { phase: 2, timer: 0x30 };
        e.y = (y - 0x19) * player::SUB;
        e
    }

    #[test]
    fn a_micro_goomba_on_the_player_holds_its_speed_down_until_shaken_off() {
        let mut g = Game::new();
        g.enter_level(block_level((40, 2)), (2 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.step(Buttons::empty());
        let (fx, fy) = g.player.frame();
        // Dropped right onto the player.
        g.micro_goombas = vec![enemies::MicroGoomba::new((fx + 4) * 256, (fy + 14) * 256)];
        let run = Buttons::RIGHT | Buttons::B;
        for _ in 0..90 {
            g.step(run);
        }
        assert_eq!(g.player.stuck, 1);
        assert_eq!(g.player.vx / 16, 0x16, "0x08172C8A[1]: below the walk speed, no running");
        assert_eq!(g.player.p_meter, 0, "no P-meter while carrying it");
        // Each new press of a button loosens it (it tightens again every 16 frames): five
        // and then some shake it off.
        for _ in 0..8 {
            g.step(run | Buttons::A);
            g.step(run);
        }
        assert_eq!(g.player.stuck, 0);
        for _ in 0..60 {
            g.step(run);
        }
        assert!(g.player.vx / 16 > 0x18, "runs again: {:#x}", g.player.vx / 16);
    }

    /// A level with a floor and one Goomba to the right of the player.
    fn goomba_ahead() -> Game {
        let mut g = Game::new();
        let list = [sma4_assets::EnemySpawn { kind: enemies::WALKER, col: 10, row: 8, ..Default::default() }];
        g.enter_level(block_level((20, 2)), (2 * TILE_PX, 9 * TILE_PX - 16), &list);
        g.screen = Screen::Level;
        g
    }

    #[test]
    fn fire_mario_throws_two_fireballs_at_most_and_they_knock_out_a_goomba() {
        let mut g = goomba_ahead();
        g.player.set_form(Form::Fire);
        g.step(Buttons::empty());
        assert_eq!(g.enemies.len(), 1);
        for _ in 0..3 {
            g.step(Buttons::B);
            g.step(Buttons::empty());
        }
        assert_eq!(g.player_fireballs.len(), 2, "two slots");
        let score = g.status.score;
        let mut killed = false;
        for _ in 0..150 {
            g.step(Buttons::empty());
            killed |= g.enemies.first().is_some_and(|e| e.state == EnemyState::Dead);
        }
        assert!(killed, "knocked out");
        assert_eq!(g.status.score, score + 10, "100 points");
    }

    #[test]
    fn with_the_star_touching_an_enemy_knocks_it_out_and_hits_do_not_count() {
        let mut g = goomba_ahead();
        g.player.starman();
        let mut killed = false;
        for _ in 0..200 {
            g.step(Buttons::RIGHT);
            killed |= g.enemies.iter().any(|e| e.state == EnemyState::Dead);
        }
        assert!(killed, "the Goomba was knocked out");
        assert_eq!(g.player.star_chain, 1);
        assert_eq!(g.player.form, Form::Small, "no hit taken");
        assert!(g.dying.is_none());
    }

    #[test]
    fn sliding_into_an_enemy_knocks_it_out_without_a_bounce() {
        // Checked in mGBA (World 1-1's first Goomba, slide byte poked to 0x30): it flies off
        // for 100 points and Mario slides on.
        let mut g = goomba_ahead();
        for _ in 0..3 {
            g.step(Buttons::empty());
        }
        g.player.slide = 0x40;
        let score = g.status.score;
        let mut killed = false;
        for _ in 0..80 {
            g.step(Buttons::empty());
            assert!(g.player.on_ground && g.player.vy == 0, "no bounce");
            killed |= g.enemies.iter().any(|e| e.state == EnemyState::Dead && e.vy < 0);
        }
        assert!(killed, "the Goomba was knocked out");
        assert_eq!(g.player.form, Form::Small, "no hit taken");
        assert!(g.dying.is_none());
        assert_eq!(g.status.score, score + 10, "100 points");
    }

    #[test]
    fn a_fire_flower_from_a_block_makes_a_big_player_fire_mario() {
        let block = (4, 5);
        let mut g = Game::new();
        let mut level = block_level(block);
        level.rules.item_types[2] = blocks::FIRE_FLOWER;
        level.rules.bump_behaviour[0x61] = 1;
        g.enter_level(level, (block.0 as i32 * TILE_PX + 2, 9 * TILE_PX - 16), &[]);
        g.screen = Screen::Level;
        g.player.set_form(Form::Big);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        for f in 0..120 {
            g.step(if f < 12 { Buttons::A } else { Buttons::empty() });
        }
        // It rose out of the block and stays on top of it.
        let flower = g.items.first().copied().expect("a flower");
        assert_eq!(flower.kind, blocks::FIRE_FLOWER);
        assert_eq!(flower.px(), (block.0 as i32 * TILE_PX, (block.1 as i32 - 1) * TILE_PX));
        // Stand on the block next to it.
        g.player = Player::spawn(flower.px().0 + 4, flower.px().1 + 16 - Form::Big.height());
        g.player.set_form(Form::Big);
        g.step(Buttons::empty());
        assert_eq!((g.player.form, g.player.flash), (Form::Fire, player::FIRE_FLASH));
    }

    #[test]
    fn a_fireball_hurts_the_player_and_flies_on() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.player.grow();
        for _ in 0..player::MORPH_FRAMES {
            g.step(Buttons::empty());
        }
        let (fx, fy) = g.player.frame();
        // Just left of the player, flying right at it.
        let mut b = enemies::Fireball { x: (fx - 6) * 256, y: (fy + 10) * 256, vx: 0x0B, vy: 0, age: 0 };
        b.x -= 0x0B * 16;
        g.fireballs = vec![b];
        g.step(Buttons::empty());
        assert_eq!(g.player.form, Form::Small, "big shrinks");
        assert_eq!(g.fireballs.len(), 1, "the fireball is not used up");
    }

    #[test]
    fn piranha_plant_hurts_on_touch_and_the_tail_puffs_it_away() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 26;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        g.player.set_form(Form::Raccoon);
        g.player.facing_left = true;
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let p = g.player;
        // Its box overlaps the player: a hit (raccoon -> big).
        g.enemies = vec![plant_out(p.px().0 - 8, 9 * TILE_PX + 8, &p)];
        g.step(Buttons::empty());
        assert_eq!(g.player.form, Form::Big);

        // Out of reach of the body but inside the tail box (x + 17..+29 facing left).
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        g.player.set_form(Form::Raccoon);
        g.player.facing_left = true;
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let p = g.player;
        g.enemies = vec![plant_out(p.centre().0 - 8 + 18 - 8, 9 * TILE_PX + 8, &p)];
        g.step(Buttons::B);
        for _ in 0..18 {
            g.step(Buttons::empty());
        }
        assert!(matches!(g.enemies[0].state, EnemyState::Puff(_)));
        assert_eq!(g.player.form, Form::Raccoon);
        assert_eq!(g.status.score, 10, "100 points");
        for _ in 0..0x1F {
            g.step(Buttons::empty());
        }
        assert!(g.enemies.is_empty(), "the puff is gone");
    }

    #[test]
    fn p_meter_display_lights_arrows_and_blinks_the_p_when_full() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (16, 9 * TILE_PX - 16), &[]);
        g.player.p_meter = 0b0000111;
        assert_eq!(g.p_meter_display(), ([true, true, true, false, false, false], false));
        g.player.p_meter = player::P_FULL;
        let mut lit = Vec::new();
        for _ in 0..32 {
            g.p_blink = g.p_blink.wrapping_sub(1);
            lit.push(g.p_meter_display().1);
        }
        // 8 frames on, 8 off.
        assert_eq!(lit.iter().filter(|&&l| l).count(), 16);
        assert!(lit.windows(2).filter(|w| w[0] != w[1]).count() >= 3);
    }

    /// A kicked shell sliding into a ? block on the ground bumps it (0x08042EF8).
    #[test]
    fn kicked_shell_bumps_a_block_it_runs_into() {
        let block = (12, 8);
        let mut g = Game::new();
        g.enter_level(block_level(block), (2 * TILE_PX, 9 * TILE_PX - 16), &[]);
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let mut shell = enemies::Enemy::spawn_at(enemies::KOOPA, 4 * TILE_PX, 8 * TILE_PX, &g.player);
        shell.state = EnemyState::Shell(0xFF);
        shell.vx = 0;
        g.enemies = vec![shell];
        // Walk into it: it slides right, into the block.
        for _ in 0..90 {
            g.step(Buttons::RIGHT);
            if g.enemies[0].state == EnemyState::Kicked {
                break;
            }
        }
        assert_eq!(g.enemies[0].state, EnemyState::Kicked);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.level.metatile(block.0 as i32, block.1 as i32), Some(0x5F), "block used up");
        assert_eq!(g.items.len(), 1, "it released its item");
        assert!(g.enemies[0].vx < 0, "the shell bounced back");
    }

    /// A game with a Koopa shell resting on the ground 2 tiles right of the player.
    fn shell_game() -> Game {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (2 * TILE_PX, 9 * TILE_PX - 16), &[]);
        for _ in 0..30 {
            g.step(Buttons::empty());
        }
        let mut shell = enemies::Enemy::spawn_at(enemies::KOOPA, 4 * TILE_PX, 8 * TILE_PX, &g.player);
        shell.state = EnemyState::Shell(0xFF);
        shell.vx = 0;
        g.enemies = vec![shell];
        g
    }

    fn walk_into_shell(g: &mut Game, held: Buttons) {
        for _ in 0..90 {
            g.step(held);
            if g.enemies[0].state != EnemyState::Shell(0xFF) && !matches!(g.enemies[0].state, EnemyState::Shell(_)) {
                break;
            }
        }
    }

    /// mGBA (1-1, a Koopa poked into a shell): walking into it with B held picks it up; it
    /// sits 0xB px ahead of the frame and 0xE below its top, Mario shows the carrying
    /// poses; letting go of B kicks it away with the kick pose for 12 frames.
    #[test]
    fn b_held_picks_up_a_shell_and_letting_go_kicks_it() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        assert!(matches!(g.enemies[0].state, EnemyState::Carried(_)));
        assert!(g.player.carrying);
        for _ in 0..10 {
            g.step(Buttons::B | Buttons::RIGHT);
            let (fx, fy) = g.player.frame();
            assert_eq!(g.enemies[0].px(), (fx + 0x0B, fy + 0x0E));
            assert!(matches!(g.player.pose(), player::Pose::Hold(_)), "{:?}", g.player.pose());
        }
        g.step(Buttons::empty());
        assert_eq!(g.enemies[0].state, EnemyState::Kicked);
        assert!(g.enemies[0].vx > 0, "away from the player");
        assert!(!g.player.carrying);
        let mut kick = 0;
        for _ in 0..20 {
            g.step(Buttons::empty());
            kick += (g.player.pose() == player::Pose::Kick) as u32;
        }
        assert_eq!(kick, 12);
    }

    /// 0x080436A0 (mGBA, 0x040): let go, the shell starts from where the last frame held it,
    /// the way Mario faces.
    #[test]
    fn a_shell_let_go_starts_where_it_was_held_and_goes_where_mario_faces() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        for _ in 0..10 {
            g.step(Buttons::B | Buttons::RIGHT);
        }
        let held = (g.enemies[0].x, g.enemies[0].y);
        assert!(g.player.vx > 0);
        // Turning on the frame B goes up: the shell is still on Mario's right.
        g.step(Buttons::LEFT);
        assert_eq!((g.enemies[0].x, g.enemies[0].y), held);
        assert_eq!(g.enemies[0].state, EnemyState::Kicked);
        assert!(g.player.facing_left && g.enemies[0].vx < 0);
    }

    /// 0x08043630 (mGBA, 0x040's stairs: 12 of 12): let go inside a wall, the shell is knocked
    /// out on the spot, up at speed byte 0xC0, for 100 points.
    #[test]
    fn a_shell_let_go_in_a_wall_is_knocked_out() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        for _ in 0..5 {
            g.step(Buttons::B);
        }
        let (x, y) = g.enemies[0].px();
        let at = ((x + 15) / TILE_PX, (y + 9) / TILE_PX);
        let solid = (0..g.level.width as i32)
            .flat_map(|tx| (0..g.level.height as i32).map(move |ty| (tx, ty)))
            .find(|&(tx, ty)| g.level.at(tx, ty) == TileKind::Solid)
            .and_then(|(tx, ty)| g.level.metatile(tx, ty))
            .unwrap();
        g.level.set_quiet(at.0, at.1, solid);
        g.step(Buttons::empty());
        let e = &g.enemies[0];
        assert_eq!((e.state, e.vx, e.vy), (EnemyState::Dead, 0, -64 * 16));
        assert_eq!(e.px().1, y);
        assert_eq!(g.status.popups.len(), 1);
    }

    /// Without B the shell is kicked as before; turning round with it shows the turn pose
    /// for 7 frames and swings it round (0x0816943E: 4 px, then -4).
    #[test]
    fn turning_round_with_a_shell() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::RIGHT);
        assert_eq!(g.enemies[0].state, EnemyState::Kicked);
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        for _ in 0..30 {
            g.step(Buttons::B);
        }
        let mut turn = Vec::new();
        for _ in 0..40 {
            g.step(Buttons::B | Buttons::LEFT);
            let fx = g.player.frame().0;
            turn.push((g.player.pose() == player::Pose::HoldTurn, g.enemies[0].px().0 - fx));
            if !g.player.facing_left {
                turn.clear();
            }
        }
        let frames: Vec<i32> = turn.iter().filter(|t| t.0).map(|t| t.1).collect();
        assert_eq!(frames, [4, 4, -4, -4, -4, -4, -0x0B]);
        assert_eq!(turn.last().unwrap().1, -0x0B);
    }

    /// The carried shell knocks out what it touches, and goes too (0x08048868).
    #[test]
    fn a_carried_shell_knocks_out_an_enemy_and_itself() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        let goomba = enemies::Enemy::spawn_at(enemies::WALKER, g.player.px().0 + 40, 8 * TILE_PX, &g.player);
        g.enemies.push(goomba);
        for _ in 0..30 {
            g.step(Buttons::B | Buttons::RIGHT);
        }
        assert!(g.enemies.iter().all(|e| e.state == EnemyState::Dead), "{:?}", g.enemies.iter().map(|e| e.state).collect::<Vec<_>>());
        assert!(!g.player.carrying);
        assert_eq!(g.status.popups.len(), 1);
    }

    /// Held too long, the Koopa comes out (0x08044720) and walks toward the player.
    #[test]
    fn a_shell_held_too_long_wakes_up() {
        let mut g = shell_game();
        walk_into_shell(&mut g, Buttons::B | Buttons::RIGHT);
        g.enemies[0].state = EnemyState::Carried(2);
        g.step(Buttons::B);
        g.step(Buttons::B);
        assert_eq!(g.enemies[0].state, EnemyState::Walking);
        assert!(!g.player.carrying);
    }

    /// 0x080785B0: a hammer breaks a hammer brick in its way: the cell becomes 0x80, palette-3
    /// debris flies from the probe point, and no bump sound plays.
    #[test]
    fn a_hammer_breaks_a_hammer_brick() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        g.step(Buttons::empty());
        g.player.set_form(Form::Hammer);
        // Where the hammer's probe is after 6 frames with nothing in the way.
        let mut h = fire::PlayerFireball::hammer(&g.player);
        for _ in 0..6 {
            h.step(&g.level, g.camera());
        }
        let (x, y) = h.px();
        let (tx, ty) = ((x + 4).div_euclid(TILE_PX), (y + 8).div_euclid(TILE_PX));
        g.level.set(tx, ty, fire::HAMMER_BRICK);
        g.player_fireballs = vec![fire::PlayerFireball::hammer(&g.player)];
        let mut bumped = false;
        for _ in 0..6 {
            g.step(Buttons::empty());
            bumped |= g.sounds.contains(&sound::BUMP);
        }
        assert_eq!(g.level.metatile(tx, ty), Some(fire::HAMMER_BRICK_BROKEN));
        assert_eq!(g.debris.len(), 1);
        assert!(g.debris[0].hammer);
        assert!(!bumped);
        assert!(g.player_fireballs.iter().all(|f| !f.live()));
    }

    /// 0x0804A5F4 -> 0x0804A420: a suit lost to a hit floats away from where Mario stood,
    /// then is gone off the screen; a hit out of the raccoon form leaves nothing.
    #[test]
    fn a_lost_suit_floats_away() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        g.step(Buttons::empty());
        g.player.set_form(Form::Hammer);
        let (x, y) = (g.player.x, g.player.y);
        g.hurt();
        assert_eq!(g.player.form, Form::Big);
        assert_eq!(g.suit_losses.len(), 1);
        assert_eq!((g.suit_losses[0].x, g.suit_losses[0].y, g.suit_losses[0].kind), (x, y, 3));
        g.step(Buttons::empty());
        assert!(g.suit_losses[0].y < y, "rising");
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        assert!(g.suit_losses.is_empty(), "off the screen");
        g.invulnerable = 0;
        g.player.set_form(Form::Raccoon);
        g.hurt();
        assert!(g.suit_losses.is_empty());
    }

    /// A player's sound starts from his screen x (+0x14, mGBA: frame x - camera x
    /// 0x03003750); a start that writes none (the death, 0x0804A474) reads it again, also a
    /// frame later (0x03002D7C keeps it).
    #[test]
    fn sounds_start_from_the_screen_x_their_routine_writes() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        for _ in 0..5 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::A);
        let x = g.player.frame().0 - g.camera().0;
        let jump = g.sound_starts.iter().find(|s| s.id == sound::JUMP).copied();
        assert_eq!(jump, Some(SoundStart { id: sound::JUMP, x: Some(x as i16) }));
        assert_eq!(sound::volume(Some(x as i16)), 0x80, "on the screen: full volume");
        g.step(Buttons::empty());
        g.sounds.push(sound::DEATH);
        assert_eq!(g.sounds.resolve(&mut g.sound_x), vec![SoundStart { id: sound::DEATH, x: Some(x as i16) }]);
    }

    /// Stomping two enemies without landing scores 100 then 200 (0x08093654 chain).
    #[test]
    fn the_game_reports_the_sounds_it_starts() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground), &[]);
        for _ in 0..5 {
            g.step(Buttons::empty());
        }
        // A jump (0x08096F9C).
        g.step(Buttons::A);
        assert!(g.sounds.contains(&sound::JUMP), "{:?}", g.sounds);
        g.step(Buttons::empty());
        assert!(!g.sounds.contains(&sound::JUMP), "once");
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        // A stomp (0x08048B3C).
        let x = g.player.px().0;
        g.player.y -= 48 * player::SUB;
        let mut e = enemies::Enemy::spawn_at(enemies::WALKER, x, ground, &g.player);
        e.vx = 0;
        g.enemies = vec![e];
        let mut stomped = false;
        for _ in 0..40 {
            g.step(Buttons::empty());
            stomped |= g.sounds.contains(&sound::STOMP);
        }
        assert!(stomped);
        // A power-up and a hit, through the player's own set.
        g.player.grow();
        g.step(Buttons::empty());
        assert!(sound::POWER_UP.iter().all(|id| g.sounds.contains(id)), "{:?}", g.sounds);
        for _ in 0..80 {
            g.step(Buttons::empty());
        }
        g.hurt();
        g.step(Buttons::empty());
        assert!(sound::HURT.iter().all(|id| g.sounds.contains(id)), "{:?}", g.sounds);
    }

    #[test]
    fn stomp_chain_scores_100_then_200() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground - 64), &[]);
        let goomba = |g: &Game| {
            let x = g.player.px().0;
            let mut e = enemies::Enemy::spawn_at(enemies::WALKER, x, ground, &g.player);
            e.vx = 0;
            e
        };
        // Falls onto a goomba, bounces; a second one appears under it before it lands.
        g.enemies = vec![goomba(&g)];
        for _ in 0..60 {
            g.step(Buttons::empty());
            if g.player.stomp_chain == 1 {
                break;
            }
        }
        assert_eq!(g.player.stomp_chain, 1);
        let second = goomba(&g);
        g.enemies.push(second);
        for _ in 0..60 {
            g.step(Buttons::empty());
            if g.player.stomp_chain == 2 {
                break;
            }
        }
        assert_eq!(g.player.stomp_chain, 2);
        for _ in 0..10 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.status.score, 10 + 20, "100 + 200 points");
    }

    #[test]
    fn first_jump_on_a_paragoomba_takes_its_wings_the_second_flattens_it() {
        let mut g = Game::new();
        let ground = 9 * TILE_PX - 16;
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, ground - 64), &[]);
        let x = g.player.px().0;
        let mut e = enemies::Enemy::spawn_at(enemies::PARAGOOMBA, x, ground, &g.player);
        e.vx = 0;
        g.enemies = vec![e];
        // Falls onto it: the wings come off and it lives on as a Goomba.
        while g.player.stomp_chain == 0 {
            g.step(Buttons::empty());
        }
        let e = g.enemies[0];
        assert_eq!((e.kind, e.state, e.was_para), (enemies::WALKER, EnemyState::Walking, true));
        // The bounce does not stomp it again (8 frames of contact grace, 0x08048B3C).
        for _ in 0..12 {
            g.step(Buttons::empty());
        }
        assert_eq!((g.player.stomp_chain, g.enemies[0].state), (1, EnemyState::Walking));
        // Coming down on it a second time flattens it.
        while g.player.stomp_chain == 1 {
            g.step(Buttons::empty());
        }
        assert!(matches!(g.enemies[0].state, EnemyState::Squished(_)));
        assert_eq!(g.dying, None);
    }

    #[test]
    fn running_out_of_time_kills_and_returns_to_the_map() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.set_time_limit(1);
        let lives = g.status.lives;
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        assert!(g.dying.is_some(), "time up starts the death sequence");
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.screen, Screen::Map);
        assert_eq!(g.status.lives, lives - 1);
        // A from the map enters the level again with a fresh clock.
        g.step(Buttons::A);
        assert_eq!(g.screen, Screen::Level);
        assert_eq!(g.status.seconds(), 1);
    }

    #[test]
    fn losing_the_last_life_shows_game_over_then_a_new_game() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.status.lives = 0;
        g.status.score = 500;
        g.die();
        for _ in 0..300 {
            g.step(Buttons::empty());
        }
        assert!(matches!(g.screen, Screen::GameOver(_)));
        for _ in 0..400 {
            g.step(Buttons::empty());
        }
        assert!(matches!(g.screen, Screen::GameOverMenu(_)));
        assert_eq!(g.status.lives, status::NO_LIVES, "the bar shows 0 lives");
        for _ in 0..20 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::A);
        assert_eq!(g.screen, Screen::Map);
        assert_eq!((g.status.lives, g.status.score), (status::START_LIVES, 500), "continue keeps the score");
    }

    #[test]
    fn quit_fades_out_to_the_title_which_starts_a_new_game() {
        let mut g = Game::new();
        g.title_data = Some(std::sync::Arc::new(sma4_assets::TitleAsset::default()));
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.status.lives = 0;
        g.status.score = 500;
        g.die();
        while !matches!(g.screen, Screen::GameOverMenu(_)) {
            g.step(Buttons::empty());
        }
        for _ in 0..0x10 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::DOWN);
        g.step(Buttons::empty());
        g.step(Buttons::A);
        // Sub-state 8: 8 palette steps every other frame, the 8th on the 15th frame.
        let mut fades = Vec::new();
        while let Screen::GameOverMenu(m) = g.screen {
            fades.push(m.fade().expect("fading"));
            g.step(Buttons::empty());
        }
        assert_eq!(fades, [0, 4, 4, 8, 8, 12, 12, 16, 16, 20, 20, 24, 24, 28, 28]);
        assert_eq!(g.screen, Screen::Title);
        // The title: Start skips the scene once it is up, A opens the file select, A on File
        // 1 the mode select, A starts.
        let mut started = None;
        for f in 0..400 {
            let t = g.title.as_ref().map(|t| t.phase);
            let keys = if f % 20 == 19 { if t == Some(0) || t.is_none() { Buttons::START } else { Buttons::A } } else { Buttons::empty() };
            g.step(keys);
            if g.screen == Screen::Map {
                started = Some(f);
                break;
            }
        }
        assert!(started.is_some(), "a new game on the map");
        assert_eq!((g.status.lives, g.status.score), (status::START_LIVES, 0));
        assert!(g.title.is_none());
    }

    #[test]
    fn continue_closes_the_panel_and_flies_mario_back_to_the_world_start() {
        use crate::screens::{MenuMario, MenuStage};
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        // Mario entered 1-2 (cleared 1-1 is behind him, but the Toad house spot is done too).
        map.clear_cell(12, 3);
        (map.y, map.x) = (0x20, 0x80);
        let start = map.checkpoint;
        g.world_map = Some(map);
        g.enter_level(block_level((20, 2)), (8 * TILE_PX, 9 * TILE_PX - 16), &[]);
        g.status.lives = 0;
        g.die();
        while !matches!(g.screen, Screen::GameOverMenu(_)) {
            g.step(Buttons::empty());
        }
        for _ in 0..0x10 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::A);
        let menu = |g: &Game| match g.screen {
            Screen::GameOverMenu(m) => m,
            _ => panic!("left the menu early: {:?}", g.screen),
        };
        // The window shrinks 8 px a side per frame; it is gone once its 0x28 half height is
        // (the frame A was pressed on, then 5 frames).
        let mut widths = Vec::new();
        while let Some((_, _, w, _)) = menu(&g).window() {
            widths.push(w);
            g.step(Buttons::empty());
        }
        assert_eq!(widths, [0x78, 0x78, 0x68, 0x58, 0x48, 0x38]);
        // The map stays dim until the half width is 0 too (0x3C: 8 frames in all).
        let mut dim = 0;
        while menu(&g).dimmed() {
            g.step(Buttons::empty());
            dim += 1;
        }
        assert_eq!(dim, 2);
        let mut frames = 0;
        let mut phases = Vec::new();
        let mut path = Vec::new();
        while matches!(menu(&g).stage, MenuStage::Close | MenuStage::Wait(_) | MenuStage::Fly(_)) {
            if let Some(MenuMario::Spin(p)) = menu(&g).mario() {
                phases.push(p);
            }
            let m = g.world_map.as_ref().unwrap();
            path.push((m.y, m.x));
            g.step(Buttons::empty());
            frames += 1;
        }
        assert_eq!(&phases[..8], [3, 3, 2, 2, 1, 1, 0, 0], "Mario spins, 2 frames a side");
        assert_eq!(path.first(), Some(&(0x20, 0x80)), "from where he entered the level");
        let m = g.world_map.as_ref().unwrap();
        assert_eq!((m.y, m.x), start, "...straight back to START");
        assert!(frames >= 0x10 + 0x20);
        assert_eq!(menu(&g).mario(), Some(MenuMario::Normal));
        assert_eq!(g.status.lives, status::NO_LIVES, "4 lives only once back on the map");
        for _ in 0..0x11 {
            g.step(Buttons::empty());
        }
        assert_eq!(g.screen, Screen::Map);
        assert_eq!(g.status.lives, status::START_LIVES);
        let m = g.world_map.as_ref().unwrap();
        assert!(matches!(m.phase, MapPhase::Intro(_)), "with the WORLD 1 panel");
        assert_eq!(m.tile(12, 3), 0x50, "the Toad house is back");
    }

    #[test]
    fn the_spade_spot_plays_the_bonus_game_then_is_cleared() {
        let mut g = Game::new();
        let mut map = world_map::tests::world1();
        map.nodes.push(sma4_assets::MapNode { y: 0x60, x: 0x80, tileset: 15, level: 0x8000, enemies: 0x8001 });
        (map.y, map.x) = (0x60, 0x80);
        g.world_map = Some(map);
        g.screen = Screen::Map;
        g.spade_data = Some(spade::tests::data());
        g.status.lives = 4;
        g.step(Buttons::A);
        let mut frames = 0;
        while g.screen == Screen::Map {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 100, "the iris closes, then the game");
        }
        assert_eq!(g.screen, Screen::Spade);
        assert!(g.pending_level.is_none(), "no level to load");
        // Tap A until the rows have stopped and the game is over.
        let mut frames = 0;
        while g.screen == Screen::Spade {
            g.step(if frames % 30 == 0 { Buttons::A } else { Buttons::empty() });
            frames += 1;
            assert!(frames < 3000);
        }
        assert_eq!(g.screen, Screen::Map);
        while g.world_map.as_ref().unwrap().phase != MapPhase::Idle {
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 4000);
        }
        let m = g.world_map.as_ref().unwrap();
        assert_eq!(m.tile(8, 5), 0xC0, "the spade's done tile");
        assert_eq!(m.checkpoint, (0x40, 0x20), "not a checkpoint (tileset 15)");
        assert!(g.status.lives == 4 || g.status.lives >= 6, "lost, or 2 lives or more won");
    }

    #[test]
    fn larrys_bounce_and_shell_push_start_at_full_speed() {
        // mGBA, 0x213: small Mario dropped on Larry goes up 3 px on the first move (speed
        // 0xD0, then 0xD5); on the shell he is also pushed 3 px across, left (0xD0) when
        // 0x03003AE8 is even, right (0x30) when odd, whatever is held.
        let mut g = Game::new();
        let list = [sma4_assets::EnemySpawn { kind: larry::LARRY, col: 10, row: 7, ..Default::default() }];
        g.enter_level(block_level((20, 2)), (0x20, 9 * TILE_PX - 16), &list);
        g.set_time_limit(300);
        while g.larry.as_ref().is_none_or(|l| l.bits & 4 == 0 || l.magic != 0) {
            g.invulnerable = 100;
            g.step(Buttons::empty());
        }
        let drop = |g: &mut Game, held: Buttons| {
            let (lx, ly) = g.larry.as_ref().unwrap().px();
            g.player.set_frame_sub(lx * player::SUB, (ly - 0x20) * player::SUB);
            (g.player.vx, g.player.vy, g.player.on_ground) = (0, 0x20 * player::UNIT, false);
            for _ in 0..40 {
                g.invulnerable = 100;
                g.step(held);
                if g.player.vy == larry::STOMP_BOUNCE {
                    return (g.player.x, g.player.y);
                }
            }
            panic!("no bounce");
        };
        let (_, y) = drop(&mut g, Buttons::empty());
        assert_eq!(g.larry.as_ref().unwrap().hits, 1);
        g.step(Buttons::empty());
        assert_eq!(g.player.y - y, -3 * player::SUB, "the bounce");
        while g.larry.as_ref().unwrap().frame < 4 {
            g.step(Buttons::empty());
        }
        let mut sides = [false; 2];
        for wait in 0..2 {
            for held in [Buttons::LEFT, Buttons::RIGHT] {
                let mut g = g.clone();
                (0..wait).for_each(|_| g.step(Buttons::empty()));
                let (x, y) = drop(&mut g, held);
                let odd = g.frame.wrapping_add(1) & 1;
                g.step(held);
                let dx = if odd == 1 { 3 } else { -3 } * player::SUB;
                assert_eq!((g.player.x - x, g.player.y - y), (dx, -3 * player::SUB), "the push");
                sides[odd as usize] = true;
            }
        }
        assert_eq!(sides, [true; 2], "both sides");
    }

    #[test]
    fn larry_beaten_by_three_stomps_flies_off_and_his_wand_comes_down() {
        let mut g = Game::new();
        let list = [sma4_assets::EnemySpawn { kind: larry::LARRY, col: 10, row: 7, ..Default::default() }];
        g.enter_level(block_level((20, 2)), (0x20, 9 * TILE_PX - 16), &list);
        g.set_time_limit(300);
        let (mut cooldown, mut stomps, mut drawn) = (0u32, 0, false);
        for _ in 0..3000 {
            g.invulnerable = 100;
            if let Some(l) = &g.larry {
                drawn |= l.state == 0 && g.obj_sprites.iter().any(|s| s.pal == larry::PALETTE);
                if l.state == 0 && l.shell == 0 && l.magic == 0 && cooldown == 0 {
                    // Dropped onto him from a little above.
                    let (lx, ly) = l.px();
                    g.player.set_frame_sub((lx + 4) * player::SUB, (ly - 0x18) * player::SUB);
                    g.player.vy = 0x20 * player::UNIT;
                    g.player.on_ground = false;
                    cooldown = 40;
                }
            }
            cooldown = cooldown.saturating_sub(1);
            let hits = g.larry.as_ref().map_or(0, |l| l.hits);
            g.step(Buttons::empty());
            if g.larry.as_ref().is_some_and(|l| l.hits > hits) {
                stomps += 1;
                assert!(g.player.vy < 0, "the player bounces off him");
            }
            if g.wand.is_some() {
                break;
            }
        }
        assert!(drawn, "his sprites");
        assert_eq!(stomps, 3);
        assert!(g.clock_stopped, "the third stomp stops the clock");
        assert_eq!(g.larry.as_ref().map(|l| l.state), Some(2), "flew off the top");
        assert!(g.wand.is_some(), "the wand falls");
    }

    #[test]
    fn the_castle_end_brings_back_the_throne_room_then_the_letter_and_the_save_screen() {
        use std::sync::Arc;
        let mut g = Game::new();
        g.castle_data = Some(Arc::new(sma4_assets::CastleAsset::default()));
        g.ending_data = Some(Arc::new(sma4_assets::EndingAsset::default()));
        g.enter_level(block_level((20, 2)), (0x7C, 9 * TILE_PX - 16), &[]);
        g.player.set_form(Form::Big);
        g.ending = Some(ending::Ending::Leaving(0));
        // The fade and the black screen, then the map node's level again.
        let mut frames = 0;
        while g.pending_level.is_none() {
            assert!(g.ending.as_ref().unwrap().darkness() <= 16);
            g.step(Buttons::empty());
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!(frames, ending::LOAD as u32);
        assert_eq!(g.ending.as_ref().unwrap().darkness(), 16);
        let node = g.pending_level.take().unwrap();
        assert_eq!((node.level, node.tileset, node.enemies), (ending::THRONE_LEVEL, ending::THRONE_TILESET, ending::THRONE_ENEMIES));
        g.play(block_level((20, 2)), (0x7C, 9 * TILE_PX - 16), &[], 0);
        assert!(matches!(g.ending, Some(ending::Ending::Throne(_))) && g.throne.is_none());
        assert!(g.map_bar_shown() && g.player_hidden() && g.status.clock_hidden);
        assert_eq!(g.camera(), (0, ending::OBJ_CAMERA_Y));
        // Mario drops in (4 px a frame from -0x100) and lands at y 0x88, then the box and
        // the text; the fade ends in the letter.
        let mut landed = false;
        while g.screen == Screen::Level {
            g.step(Buttons::RIGHT | Buttons::A);
            frames += 1;
            assert!(frames < 3000);
            if !g.player_hidden() {
                assert_eq!(g.player.x, ending::Restored::MARIO_X * player::SUB, "the scene places him");
                landed |= g.player.forced_pose == Some(player::Pose::EndStand);
            }
        }
        assert!(landed && g.player.y == 0x88 << 8);
        assert_eq!(g.level.shift, Some((g.level.pixel_height(), ending::OBJ_CAMERA_Y - ending::BG_CAMERA_Y)));
        assert!(matches!(g.ending, Some(ending::Ending::Letter(_))) && g.screen == Screen::Ending);
        assert!(g.ending.as_ref().unwrap().video().is_some() && !g.map_bar_shown());
        // A ends the letter (once it has faded in); its palette fades out over 15 frames.
        for _ in 0..200 {
            g.step(Buttons::empty());
        }
        g.step(Buttons::A);
        assert!(matches!(g.ending, Some(ending::Ending::Closing(0, _))));
        for k in 1..ending::CLOSING {
            g.step(Buttons::empty());
            assert!(matches!(g.ending, Some(ending::Ending::Closing(t, _)) if t == k));
        }
        g.step(Buttons::empty());
        let Some(ending::Ending::Clear(c)) = &g.ending else { panic!("the save screen") };
        assert_eq!(c.world, 0, "World 1 cleared");
    }

    #[test]
    fn catching_the_wand_holds_mario_and_counts_the_clock_at_200_points_a_second() {
        let mut g = Game::new();
        // Standing where the wand comes down (x 0x80).
        g.enter_level(block_level((20, 2)), (0x7C, 9 * TILE_PX - 16), &[]);
        g.set_time_limit(100);
        g.drop_wand();
        for _ in 0..200 {
            g.step(Buttons::empty());
            if g.wand_clear.is_some() {
                break;
            }
        }
        assert!(g.wand.is_none() && g.wand_clear.is_some(), "caught");
        let kept = g.status.clock;
        let (pos, score) = (g.player.px(), g.status.score);
        let mut frames = 0;
        let mut states = [0u32; 8];
        while g.screen == Screen::Level {
            let fy = g.player.frame().1;
            let was = g.wand_clear.map_or(0, |c| c.state);
            g.step(Buttons::RIGHT | Buttons::A);
            frames += 1;
            let Some(c) = g.wand_clear else { break };
            states[c.state as usize] += 1;
            assert_eq!(g.player.forced_pose, Some(player::Pose::Jump));
            assert_eq!(g.status.bar_clock, kept, "the bar keeps the stopped clock");
            if was < 7 {
                assert_eq!(g.player.px(), pos, "held");
                assert_eq!(g.obj_front, 2, "the wand over his head");
                assert!(g.obj_sprites[..2].iter().all(|s| s.tile == 0x97));
            }
            if c.state < 7 {
                assert_eq!(g.obj_front, 2);
            }
            if was == 7 {
                assert_eq!(g.player.frame().1, fy + wand::FALL_STEP, "falling");
                assert!(g.level_hidden && g.backdrop.is_some());
            }
            assert!(frames < 2000);
        }
        // States 3-4: 0x150 frames of delay, a drain step per ten seconds and per second,
        // 0x30 + 1 frames after (mGBA, 287 s: 420 frames from the catch); state 5 0xC0
        // frames, state 6 0xFF, state 7 until the frame y reaches 0x200.
        let steps = kept[0] as u32 * 10 + kept[1] as u32 + kept[2] as u32;
        assert_eq!(states[3] + states[4] + 1, 385 + steps);
        assert_eq!((states[5], states[6]), (0xC0, 0xFF));
        assert_eq!(g.player.frame().1, 0x200);
        assert!(g.wand_clear.is_none() && g.backdrop.is_none());
        let seconds = kept[0] as u32 * 100 + kept[1] as u32 * 10 + kept[2] as u32;
        assert_eq!(g.status.score - score, seconds * 20);
        assert_eq!(g.status.clock, [0, 0, 0]);
    }

    #[test]
    fn a_fireball_bumps_the_resting_wand_three_frames_after_the_throw() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (0x40, 9 * TILE_PX - 16), &[]);
        g.player.form = Form::Fire;
        g.drop_wand();
        for _ in 0..250 {
            g.step(Buttons::empty());
        }
        let w = g.wand.unwrap();
        assert_eq!(w.vy, 0, "resting");
        // mGBA (cabin): Fire Mario standing at x 0x8E (the wand at 0x80) facing left throws
        // on frame 0; the wand is bumped during frame 3 (speed -32, then -31 after its
        // move), sparkles appear from frame 4; the fireball is a puff (type 4) where it was.
        let (fx, fy) = g.player.frame();
        g.player.set_frame_sub(((w.x >> 8) + 0x0E) * player::SUB, fy * player::SUB);
        g.player.facing_left = true;
        assert_eq!(g.player.frame(), ((w.x >> 8) + 0x0E, fy), "{fx}");
        let mut bumped = None;
        for f in 0..12 {
            g.step(if f < 2 { Buttons::B } else { Buttons::empty() });
            if bumped.is_none() && g.wand.unwrap().vy < 0 {
                bumped = Some(f);
                assert_eq!(g.wand.unwrap().vy, -31);
                assert!(!g.player_fireballs[0].live());
            }
        }
        assert_eq!(bumped, Some(3));
        // A sparkle on frames with (counter & 7) == 0 while it flies.
        assert!(!g.wand_sparkles.is_empty() || g.obj_sprites.iter().any(|s| (0x68..=0x6C).contains(&s.tile)));
    }


    #[test]
    fn the_tail_bumps_the_resting_wand_on_the_fourth_frame_of_the_whip() {
        let mut g = Game::new();
        g.enter_level(block_level((20, 2)), (0x40, 9 * TILE_PX - 16), &[]);
        g.player.form = Form::Raccoon;
        g.drop_wand();
        for _ in 0..250 {
            g.step(Buttons::empty());
        }
        let w = g.wand.unwrap();
        // mGBA (cabin): Raccoon Mario at x 0x73 (the wand at 0x80) facing left whips on
        // frame 0; the wand is bumped during frame 4 (+0x15 = 8).
        let (_, fy) = g.player.frame();
        g.player.set_frame_sub(((w.x >> 8) - 0x0D) * player::SUB, fy * player::SUB);
        g.player.facing_left = true;
        let mut bumped = None;
        for f in 0..20 {
            g.step(if f < 2 { Buttons::B } else { Buttons::empty() });
            if bumped.is_none() && g.wand.unwrap().vy < 0 {
                bumped = Some(f);
                assert_eq!(g.wand.unwrap().vy, -31);
            }
            // mGBA: the hit star (tile 0x8B, OAM 0 / 1) in frames 4..13.
            let star = g.obj_sprites.len() >= 2 && g.obj_sprites[..2].iter().all(|o| o.tile == 0x8B);
            assert_eq!(star, (4..14).contains(&f), "frame {f}");
        }
        assert_eq!(bumped, Some(4));
        assert!(g.wand.unwrap().vy > -31, "once: the tail waits 8 frames, then it is out of reach");
    }

    /// A floor with a Goomba far to the right of the player, on screen.
    fn floor_with_a_goomba() -> Game {
        let (w, h) = (24, 10);
        let mut m = vec![SKY; w * h];
        for x in 0..w {
            m[(h - 1) * w + x] = 0x53;
        }
        let mut g = Game::new();
        g.enter_level(Level::new(w, h, m, TEST_SOLIDITY, BlockRules::default()), (16, 8 * TILE_PX), &[]);
        for _ in 0..60 {
            g.step(Buttons::empty());
        }
        g.enemies.push(enemies::Enemy::spawn_at(enemies::WALKER, 12 * TILE_PX, 8 * TILE_PX, &g.player));
        for _ in 0..4 {
            g.step(Buttons::empty());
        }
        g
    }

    /// 0x08094780 -> 0x03007848 + 0xBD1: how many frames the Goomba stands still after a hit.
    fn stopped_after_a_hit(form: Form) -> usize {
        let mut g = floor_with_a_goomba();
        g.player.set_form(form);
        g.hurt();
        assert_eq!(g.invulnerable, INVULNERABLE_FRAMES);
        let mut last = g.enemies[0].x;
        let mut stopped = 0;
        for _ in 0..100 {
            g.step(Buttons::empty());
            stopped += (g.enemies[0].x == last) as usize;
            last = g.enemies[0].x;
        }
        assert_eq!(g.invulnerable, 0x71 - 100 - (form == Form::Big) as u16);
        stopped
    }

    #[test]
    fn the_objects_stand_still_while_a_hit_changes_the_players_form() {
        // mGBA, 0x18E's first Dry Bones: 46 frames for Big Mario's shrink, 0x20 for Fire
        // and Raccoon Mario, none for a suit.
        assert_eq!(stopped_after_a_hit(Form::Big), 46);
        assert_eq!(stopped_after_a_hit(Form::Fire), 0x20);
        assert_eq!(stopped_after_a_hit(Form::Raccoon), 0x20);
        assert_eq!(stopped_after_a_hit(Form::Frog), 0);
    }
}
