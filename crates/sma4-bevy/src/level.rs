//! Draws a level as one native Bevy tilemap from the extracted assets. The atlas holds
//! all 512 metatiles of the tileset as an array texture, so a cell's tile index is simply
//! its metatile value and hit blocks can change into any other metatile.
//!
//! World space: 1 unit = 1 GBA pixel, x right, y up, level top-left at the origin, so a
//! level pixel (px, py) sits at world (px, -py).

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    sprite_render::{TileData, TilemapChunk, TilemapChunkTileData},
};
use sma4_assets::{ANIM_FRAMES, LevelAsset, METATILE, METATILES, TileKind, anim_frame};
use sma4_core::{ItemPhase, Level, level::SKY, player::SUB};

use crate::GameRes;

/// Cell value while a block bounces; the bump sprite draws the block instead.
const BUMP_PLACEHOLDER: u16 = 0xF3;
/// Item sprite depth: behind the tilemap while it rises out of a block, in front after.
const Z_ITEM_EMERGING: f32 = -1.0;
const Z_ITEM: f32 = 5.0;
const Z_BUMP: f32 = 4.0;

#[derive(Resource)]
pub struct LevelRes(pub LevelAsset);

/// Debug: start column for the player (`--spawn-col`), instead of the default, and the
/// row to stand on (`--spawn-row`).
#[derive(Resource, Default)]
pub struct SpawnColumn(pub Option<i32>, pub Option<i32>);

/// Debug: a score popup over the player at the start (`--popup`).
#[derive(Resource, Default)]
pub struct DebugPopup(pub Option<u8>);

/// Shows the `--popup` once the renderer is warmed up (frame 120).
fn debug_popup(mut game: ResMut<GameRes>, mut popup: ResMut<DebugPopup>) {
    if game.0.frame >= 120
        && let Some(kind) = popup.0.take()
    {
        let (x, y) = game.0.player.px();
        game.0.status.popup(x, y - 24, kind);
    }
}

/// How a run starts: on the map or in the level, and the debug overrides (`--hit`,
/// `--form`, `--lives`, `--behind`).
#[derive(Resource, Default)]
pub struct StartOptions {
    pub on_map: bool,
    /// Block cell to hit from below at the start.
    pub hit: Option<(i32, i32)>,
    /// Starting form: 0 small, 1 big, 2 fire, 3 raccoon.
    pub form: u8,
    pub lives: Option<u16>,
    /// Start behind the scenery, as just through a white block.
    pub behind: bool,
    /// `--progress`: the game's progress byte (0x03002C85; not 0 once it has been beaten).
    pub progress: u8,
    /// `--items`: the inventory at the start.
    pub items: Vec<u8>,
    /// `--wand`: Larry's wand drops at the start (his cabin, level 0x213; Larry is not
    /// ported yet).
    pub wand: bool,
    /// `--ending`: the castle's end starts (the restored throne room loads at once).
    pub ending: bool,
}

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            (spawn_level, load_item_art, load_coin_frames, load_sparkle_frames, load_skid_dust_frames, load_debris, load_water_art),
        )
            .add_systems(Update, (debug_popup, load_pending_level, load_pending_area, load_pending_house, follow_area).chain())
            .add_systems(
                Update,
                (
                    sync_tiles,
                    animate_tiles,
                    sync_bumps,
                    sync_items,
                    sync_coins,
                    sync_sparkles,
                    sync_skid_dust,
                    sync_debris,
                    sync_water,
                ),
            )
            .add_systems(Update, sync_background.after(crate::player::CameraMoved))
            .add_systems(Update, sync_backdrop);
    }
}

/// One tilemap per background animation frame (spinning coins and blocks); only the
/// current frame's is visible. Swapping visibility avoids rebuilding a chunk.
#[derive(Component)]
pub struct LevelTiles(pub usize);

#[derive(Component)]
struct BumpSprite;

#[derive(Component)]
struct ItemSprite;

#[derive(Component)]
struct CoinSprite;

/// Coin metatile of tileset 1: fallback when the extracted spin frames are missing.
const COIN_METATILE: u16 = 0x40;

/// Spin frames of the popping coin (extracted from the ROM's sprite graphics).
#[derive(Resource, Default)]
struct CoinFrames(Vec<Handle<Image>>);
const Z_COIN: f32 = 6.0;

/// Single-metatile images cut from the atlas on demand (for bouncing blocks).
#[derive(Resource, Default)]
struct MetatileImages(HashMap<u16, Handle<Image>>);

/// Item images: the mushroom, the 1-Up, the Super Leaf, the Fire Flower and the Starman.
#[derive(Resource)]
struct ItemArt {
    mushroom: Option<Handle<Image>>,
    one_up: Option<Handle<Image>>,
    leaf: Option<Handle<Image>>,
    flower: Option<Handle<Image>>,
    star: Option<Handle<Image>>,
}

/// Coin-collect sparkle frames, 8x8, smallest first.
#[derive(Resource, Default)]
struct SparkleFrames(Vec<Handle<Image>>);

#[derive(Component)]
struct SparkleSprite;
/// Above the player (z 10), so the sparkle is never hidden behind it.
const Z_SPARKLE: f32 = 11.0;

/// Skid dust frames, 8x8 (`objects/skid_dust.png`).
#[derive(Resource, Default)]
struct SkidDustFrames(Vec<Handle<Image>>);

#[derive(Component)]
struct SkidDustSprite;
/// Just behind the player.
const Z_SKID_DUST: f32 = 9.5;

/// The level's background scene (BG2), when it has one, and its far layer (BG3).
#[derive(Resource, Default)]
struct BackgroundArt {
    image: Option<Handle<Image>>,
    scroll: BackgroundScroll,
    far: Option<FarArt>,
}

/// BG3: its image, whether it is drawn over BG2, and the scene mode that scrolls it.
struct FarArt {
    image: Handle<Image>,
    front: bool,
    mode: u8,
}

/// How BG2 follows the camera (VBlank 0x0800092C).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum BackgroundScroll {
    /// x / 2 and y * 3/4 + 8 (0x0300375C).
    #[default]
    Normal,
    /// The scene's flag 0x03003BBD: y with the camera.
    FollowY,
    /// Scene 0x12 (the clouds) with a scene mode (0x03003B9A) other than 0: x / 2 (0x03003AB4)
    /// and y * 7/8 + 0x20 (0x03003BA2 + 0x20).
    Clouds,
}

/// Scene 0x12: the clouds of World 1-5's sky area.
const SCENE_CLOUDS: u8 = 0x12;

impl BackgroundScroll {
    fn of(b: &sma4_assets::Background) -> Self {
        if b.scene == SCENE_CLOUDS && b.mode != 0 {
            Self::Clouds
        } else if b.follow_y {
            Self::FollowY
        } else {
            // TODO(re): scene 0x12 with mode 0 scrolls by 0x03003BA6 / 0x03003BA8.
            Self::Normal
        }
    }
}

#[derive(Component)]
struct BackgroundSprite;
/// Behind the level and the items coming out of blocks.
const Z_BACKGROUND: f32 = -10.0;
/// BG3 (priority 3 behind BG2's 2, or 2 in front of BG2's 3).
const Z_FAR_BEHIND: f32 = -11.0;
const Z_FAR_FRONT: f32 = -9.5;

fn tile(m: u16) -> Option<TileData> {
    (m != SKY && m != BUMP_PLACEHOLDER).then(|| TileData::from_tileset_index(m))
}

/// The level's tilemaps (one per animation frame), backdrop colour and metatile cache.
fn spawn_tilemaps(commands: &mut Commands, images: &mut Assets<Image>, level: &LevelAsset) {
    let frame_bytes = (METATILE * METATILE * METATILES * 4) as usize;
    let tilesets: Vec<Handle<Image>> = level
        .atlas
        .pixels
        .chunks_exact(frame_bytes)
        .take(ANIM_FRAMES as usize)
        .map(|pixels| {
            let mut atlas = Image::new(
                Extent3d { width: METATILE, height: METATILE * METATILES, depth_or_array_layers: 1 },
                TextureDimension::D2,
                pixels.to_vec(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            atlas.reinterpret_stacked_2d_as_array(METATILES).expect("metatile atlas");
            images.add(atlas)
        })
        .collect();
    info!("level {:#x}: {}x{} metatiles", level.level_id, level.width, level.height);

    let mut add = |image: &sma4_assets::Rgba| {
        images.add(Image::new(
            Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
            TextureDimension::D2,
            image.pixels.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        ))
    };
    let background = level.background.as_ref().map(|b| add(&b.image));
    let far = level
        .background
        .as_ref()
        .and_then(|b| b.far.as_ref().map(|f| FarArt { image: add(&f.image), front: f.front, mode: b.mode }));
    commands.insert_resource(BackgroundArt {
        image: background,
        scroll: level.background.as_ref().map(BackgroundScroll::of).unwrap_or_default(),
        far,
    });

    let size = UVec2::new(level.width as u32, level.height as u32);
    let tiles = level.metatiles.iter().map(|&m| tile(m)).collect();
    let half = Vec2::new(level.width as f32, level.height as f32) * METATILE as f32 / 2.0;
    let tiles: Vec<Option<TileData>> = tiles;
    for (i, tileset) in tilesets.into_iter().enumerate() {
        commands.spawn((
            LevelTiles(i),
            TilemapChunk { chunk_size: size, tile_display_size: UVec2::splat(METATILE), tileset, ..default() },
            TilemapChunkTileData::from_y_down_tiles(size, tiles.clone()),
            Transform::from_xyz(half.x, -half.y, 0.0),
            if i == 0 { Visibility::Inherited } else { Visibility::Hidden },
        ));
    }

    let [r, g, b] = level.backdrop;
    commands.insert_resource(ClearColor(Color::srgb_u8(r, g, b)));
    commands.insert_resource(MetatileImages::default());
}

fn core_level(level: &LevelAsset) -> Level {
    let camera_x = level.camera_x.map(|(a, b)| (a as i32, b as i32));
    Level::new(level.width, level.height, level.metatiles.clone(), level.solidity, level.rules.clone()).with_area(
        level.level_id,
        level.junction.clone(),
        camera_x,
    )
    .with_slopes(level.slopes.clone())
    .with_start_camera_y(level.start_camera_y as i32)
    .with_start_kind(level.start_kind)
    .with_pipe_flags(level.pipe_flags)
    .with_class(level.class)
    .with_tileset(level.tileset)
    .with_water(level.water)
    .with_camera(level.camera)
}

fn spawn_level(
    mut commands: Commands,
    dir: Res<crate::AssetDir>,
    level: Res<LevelRes>,
    spawn_col: Option<Res<SpawnColumn>>,
    start: Option<Res<StartOptions>>,
    mut game: ResMut<GameRes>,
    mut images: ResMut<Assets<Image>>,
) {
    let level = &level.0;
    // Autoscroll scripts (World 1-4); without them levels just don't scroll by themselves.
    match sma4_assets::AutoscrollScripts::read(&dir.0) {
        Ok(s) => game.0.autoscroll_scripts = Some(s),
        Err(e) => warn!("{e} (re-run sma4-extract for autoscrolling levels)"),
    }
    // Where end-of-level pipes lead (World 1-5).
    match sma4_assets::read_end_rooms(&dir.0) {
        Ok(r) => game.0.end_rooms = Some(r),
        Err(e) => warn!("{e} (re-run sma4-extract for end-of-level pipes)"),
    }
    spawn_tilemaps(&mut commands, &mut images, level);
    let core_level = core_level(level);
    let debug_spawn = spawn_col.is_some();
    let spawn = match spawn_col.map(|c| (c.0, c.1)) {
        // Centred on the column's right edge: the middle of a pipe starting there.
        Some((Some(col), Some(row))) => ((col + 1) * sma4_core::level::TILE_PX - 6, row * sma4_core::level::TILE_PX - 16),
        Some((Some(col), None)) => spawn_point(&core_level, col),
        _ => start_point(level),
    };
    game.0.enter_level(core_level, spawn, &level.enemies);
    game.0.set_time_limit(level.time_limit);
    if let Some(s) = &start {
        game.0.inventory = s.items.clone();
        if s.wand {
            game.0.drop_wand();
        }
        if s.ending {
            game.0.ending = Some(sma4_core::ending::Ending::Leaving(sma4_core::ending::LOAD - 1));
        }
    }
    let start = start.map(|s| (s.on_map, s.hit, s.form, s.lives, s.behind, s.progress)).unwrap_or_default();
    let (on_map, hit, form, lives, behind, progress) = start;
    game.0.progress = progress;
    if behind {
        game.0.player.behind = sma4_core::player::WHITE_BLOCK_TIME;
    }
    if let Some(n) = lives {
        game.0.status.lives = n.saturating_sub(1);
    }
    if on_map {
        game.0.screen = sma4_core::Screen::Map;
    }
    match form {
        1 => game.0.player.set_form(sma4_core::Form::Big),
        2 => game.0.player.set_form(sma4_core::Form::Fire),
        f => {
            if let Some(form) = sma4_core::Form::from_id(f) {
                game.0.player.set_form(form);
            }
        }
    }
    // A debug start mid-level: the camera as if it had followed the player there.
    if debug_spawn {
        let g = &mut game.0;
        g.camera_zones.settle(&g.player);
    }
    if let Some((tx, ty)) = hit {
        let g = &mut game.0;
        if let Some((Some(bump), _)) = sma4_core::blocks::hit_block(&mut g.level, &g.player, tx, ty, sma4_core::HitFrom::Below) {
            g.bumps.push(bump);
        }
    }
}

/// A spot entered on the world map: load its level (extracted by `sma4-extract`) and play
/// it. Spots without a level asset (Toad houses) just return to the map; the spade starts
/// its game in the core.
fn load_pending_level(
    mut commands: Commands,
    mut game: ResMut<GameRes>,
    dir: Res<crate::AssetDir>,
    mut level_res: ResMut<LevelRes>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<LevelTiles>>,
) {
    let Some(node) = game.0.pending_level.take() else { return };
    // A level entered with another enemy list than its file's (World 2's arena 0x184 with
    // list 0xC1) takes that list's file.
    let level = LevelAsset::read(&dir.0, node.level).and_then(|mut l| {
        if let Some(enemies) = LevelAsset::read_enemy_list(&dir.0, node.level, node.enemies)? {
            l.enemies = enemies;
        }
        Ok(l)
    });
    let level = match level {
        Ok(l) if node.level & 0x8000 == 0 => l,
        result => {
            if let Err(e) = result {
                warn!("{e}");
            }
            info!("map spot {:#x} (tileset {}) has no playable level here", node.level, node.tileset);
            game.0.battle = None;
            if let Some(map) = &mut game.0.world_map {
                map.show(sma4_core::world_map::Arrival::Walk);
            }
            return;
        }
    };
    for e in &old {
        commands.entity(e).despawn();
    }
    spawn_tilemaps(&mut commands, &mut images, &level);
    let core = core_level(&level);
    let spawn = start_point(&level);
    info!("level {:#x}: {}x{} metatiles", level.level_id, level.width, level.height);
    game.0.play(core, spawn, &level.enemies, level.time_limit);
    level_res.0 = level;
}

/// A pipe led to the level's other area (0x08005690): load it and come out of its pipe.
/// Without the area's asset, the player just climbs back out.
fn load_pending_area(
    mut commands: Commands,
    mut game: ResMut<GameRes>,
    dir: Res<crate::AssetDir>,
    mut level_res: ResMut<LevelRes>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<LevelTiles>>,
) {
    let Some(to) = game.0.pending_area.take() else { return };
    let level = match LevelAsset::read(&dir.0, to.level) {
        Ok(l) => l,
        Err(e) => {
            warn!("{e} (re-run sma4-extract to get the areas behind pipes)");
            game.0.pipe = None;
            return;
        }
    };
    for e in &old {
        commands.entity(e).despawn();
    }
    spawn_tilemaps(&mut commands, &mut images, &level);
    let core = core_level(&level);
    game.0.enter_area(core, &level.enemies, &to);
    level_res.0 = level;
}

/// World 1-3's warp trigger fired, or a map Toad House was entered: load the house and
/// Toad's message (by his kind).
fn load_pending_house(
    mut commands: Commands,
    mut game: ResMut<GameRes>,
    dir: Res<crate::AssetDir>,
    mut level_res: ResMut<LevelRes>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<LevelTiles>>,
) {
    let Some(id) = game.0.pending_house.take() else { return };
    // The white Toad House is level 0x106 with the map houses' list (level 0x102's).
    let white = game.0.white_house;
    let level = LevelAsset::read(&dir.0, id).and_then(|mut l| {
        if white {
            l.enemies = LevelAsset::read(&dir.0, sma4_core::toad_house::MAP_HOUSE)?.enemies;
        }
        Ok(l)
    });
    let level = level.map(|l| {
        let kind = game.0.house_toad_kind(&l.enemies).unwrap_or(0);
        let message = std::fs::read(sma4_assets::toad_message_path(&dir.0, kind));
        (l, message)
    });
    let level = match level {
        Ok((l, Ok(m))) => (l, m),
        Err(e) => {
            warn!("{e} (re-run sma4-extract to get the Toad Houses)");
            game.0.white_house = false;
            if game.0.house_choice.take().is_some()
                && let Some(map) = &mut game.0.world_map
            {
                map.show(sma4_core::world_map::Arrival::Walk);
            }
            return;
        }
        Ok((_, Err(e))) => {
            warn!("Toad's message: {e} (re-run sma4-extract)");
            return;
        }
    };
    let (level, message) = level;
    for e in &old {
        commands.entity(e).despawn();
    }
    spawn_tilemaps(&mut commands, &mut images, &level);
    let core = core_level(&level);
    if game.0.house_choice.is_some() {
        game.0.enter_map_house(core, &level.enemies, message);
    } else {
        game.0.enter_house(core, &level.enemies, message);
    }
    level_res.0 = level;
}

/// The game went back to another area by itself (a new attempt after a lost life in a
/// pipe's room restarts the level): draw that one.
fn follow_area(
    mut commands: Commands,
    game: Res<GameRes>,
    dir: Res<crate::AssetDir>,
    mut level_res: ResMut<LevelRes>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<LevelTiles>>,
) {
    let id = game.0.level.id;
    if game.0.level.width == 0 || id == level_res.0.level_id {
        return;
    }
    let level = match LevelAsset::read(&dir.0, id) {
        Ok(l) => l,
        Err(e) => {
            warn!("{e}");
            return;
        }
    };
    for e in &old {
        commands.entity(e).despawn();
    }
    spawn_tilemaps(&mut commands, &mut images, &level);
    level_res.0 = level;
}

/// Pushes cells the game changed (hit blocks, collected coins) into the tilemaps; redraws
/// everything when the level was restored (a new attempt from the map).
fn sync_tiles(
    mut game: ResMut<GameRes>,
    mut generation: Local<u32>,
    mut maps: Query<&mut TilemapChunkTileData, With<LevelTiles>>,
) {
    let restored = game.0.level_generation != *generation;
    *generation = game.0.level_generation;
    let level = &mut game.0.level;
    let (w, h) = (level.width, level.height);
    if restored {
        level.changed.clear();
        // Tilemaps of the area being left (despawned at the end of the frame) are skipped.
        for mut tiles in maps.iter_mut().filter(|t| t.0.len() == w * h) {
            for ty in 0..h {
                for tx in 0..w {
                    tiles.0[(h - 1 - ty) * w + tx] = tile(level.seen(tx as i32, ty as i32).unwrap_or(SKY));
                }
            }
        }
        return;
    }
    if level.changed.is_empty() {
        return;
    }
    for (tx, ty) in std::mem::take(&mut level.changed) {
        // As seen: a running P-switch shows coins as bricks and bricks as coins.
        let m = level.seen(tx as i32, ty as i32).unwrap_or(SKY);
        for mut tiles in maps.iter_mut().filter(|t| t.0.len() == w * h) {
            // Tile data is stored bottom row first.
            tiles.0[(h - 1 - ty) * w + tx] = tile(m);
        }
    }
}

/// The backdrop: the level's, or the colour a sequence sets (`Game::backdrop`, BGR555;
/// Larry's sky).
fn sync_backdrop(game: Res<GameRes>, level: Res<LevelRes>, mut clear: ResMut<ClearColor>) {
    let want = match game.0.backdrop {
        Some(c) if game.0.screen == sma4_core::Screen::Level => {
            let ch = |s: u16| {
                let v = ((c >> s) & 0x1F) as u8;
                (v << 3) | (v >> 2)
            };
            Color::srgb_u8(ch(0), ch(5), ch(10))
        }
        _ => {
            let [r, g, b] = level.0.backdrop;
            Color::srgb_u8(r, g, b)
        }
    };
    if clear.0 != want {
        clear.0 = want;
    }
}

/// Background tile animation: shows the tilemap of the current animation frame.
fn animate_tiles(game: Res<GameRes>, mut maps: Query<(&LevelTiles, &mut Visibility)>) {
    let current = anim_frame(game.0.frame);
    for (map, mut vis) in &mut maps {
        // The crushing ceiling's split draws copies instead (`crate::fortress`).
        // `Game::level_hidden`: the ROM scrolled the level's BGs onto empty rows.
        let shown = map.0 == current && game.0.level.shift.is_none() && !game.0.level_hidden;
        let want = if shown { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
    }
}

fn metatile_image(cache: &mut MetatileImages, level: &LevelAsset, images: &mut Assets<Image>, m: u16) -> Handle<Image> {
    cache
        .0
        .entry(m)
        .or_insert_with(|| {
            let bytes = (METATILE * METATILE * 4) as usize;
            let start = m as usize * bytes;
            images.add(Image::new(
                Extent3d { width: METATILE, height: METATILE, depth_or_array_layers: 1 },
                TextureDimension::D2,
                level.atlas.pixels[start..start + bytes].to_vec(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            ))
        })
        .clone()
}

/// Bouncing blocks: drawn with the tile they turn into, lifted by the bounce offset (or moved
/// across, bumped sideways).
fn sync_bumps(
    mut commands: Commands,
    game: Res<GameRes>,
    level: Res<LevelRes>,
    mut cache: ResMut<MetatileImages>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<BumpSprite>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for b in &game.0.bumps {
        let image = metatile_image(&mut cache, &level.0, &mut images, b.final_metatile);
        let x = (b.tx * 16 + 8 + b.shift.div_euclid(SUB)) as f32;
        let y = -((b.ty * 16 + 8) as f32) + (b.lift / SUB) as f32;
        commands.spawn((BumpSprite, Sprite::from_image(image), Transform::from_xyz(x, y, Z_BUMP)));
    }
    // Grab blocks (object 0x5C) look like the cell they came out of (metatile 0x32).
    for e in game.0.enemies.iter().filter(|e| e.kind == sma4_core::enemies::GRAB_BLOCK) {
        if matches!(e.state, sma4_core::enemies::EnemyState::Puff(_)) {
            continue;
        }
        let image = metatile_image(&mut cache, &level.0, &mut images, sma4_core::blocks::GRAB_BLOCK_TILE);
        let (x, y) = e.px();
        commands.spawn((BumpSprite, Sprite::from_image(image), Transform::from_xyz((x + 8) as f32, -((y + 8) as f32), Z_GRAB_BLOCK)));
    }
}

/// A carried or thrown grab block: with the enemies (0x08043060 draws it as an object).
const Z_GRAB_BLOCK: f32 = 8.0;

fn sync_items(mut commands: Commands, game: Res<GameRes>, art: Res<ItemArt>, old: Query<Entity, With<ItemSprite>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for item in &game.0.items {
        let leaf = item.kind == sma4_core::blocks::LEAF;
        let image = match item.kind {
            sma4_core::blocks::LEAF => &art.leaf,
            sma4_core::blocks::FIRE_FLOWER => &art.flower,
            sma4_core::blocks::STAR => &art.star,
            // Without its art (an older extraction) the 1-Up shows as a mushroom.
            sma4_core::blocks::ONE_UP if art.one_up.is_some() => &art.one_up,
            _ => &art.mushroom,
        };
        let Some(image) = image else { continue };
        let (x, y) = item.px();
        let z = if matches!(item.phase, ItemPhase::Emerging { .. }) { Z_ITEM_EMERGING } else { Z_ITEM };
        let mut sprite = Sprite::from_image(image.clone());
        // 0x0804EBAC: the leaf faces the way it swings.
        sprite.flip_x = leaf && item.vx > 0;
        commands.spawn((
            ItemSprite,
            sprite,
            Transform::from_xyz((x + 8) as f32, -((y + 8) as f32), z),
        ));
    }
}

/// Cuts `objects/coin_spin.png` into one image per frame.
fn load_coin_frames(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let path = sma4_assets::coin_spin_path(&dir.0);
    let frames = match sma4_assets::Rgba::read_png(&path) {
        Ok(sheet) => (0..sheet.width / 16)
            .map(|f| {
                let mut px = Vec::with_capacity(16 * 16 * 4);
                for y in 0..16 {
                    let o = ((y * sheet.width + f * 16) * 4) as usize;
                    px.extend_from_slice(&sheet.pixels[o..o + 16 * 4]);
                }
                images.add(Image::new(
                    Extent3d { width: 16, height: 16, depth_or_array_layers: 1 },
                    TextureDimension::D2,
                    px,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
                ))
            })
            .collect(),
        Err(e) => {
            warn!("{e}; coins will not spin (re-run sma4-extract)");
            Vec::new()
        }
    };
    commands.insert_resource(CoinFrames(frames));
}

fn sync_coins(
    mut commands: Commands,
    game: Res<GameRes>,
    level: Res<LevelRes>,
    frames: Res<CoinFrames>,
    mut cache: ResMut<MetatileImages>,
    mut images: ResMut<Assets<Image>>,
    old: Query<Entity, With<CoinSprite>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for c in game.0.coin_pops.iter().filter(|c| c.spinning()) {
        let image = match frames.0.get(c.frame()) {
            Some(f) => f.clone(),
            None => metatile_image(&mut cache, &level.0, &mut images, COIN_METATILE),
        };
        commands.spawn((
            CoinSprite,
            Sprite::from_image(image),
            Transform::from_xyz((c.x + 8) as f32, -((c.y + 8) as f32), Z_COIN),
        ));
    }
}

fn load_sparkle_frames(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let frames = crate::player::load_cells(&sma4_assets::sparkle_path(&dir.0), 8, 8, &mut images);
    commands.insert_resource(SparkleFrames(frames));
}

/// Sparkles where coins were collected: four 8x8 pieces each (top-left anchored).
fn sync_sparkles(
    mut commands: Commands,
    game: Res<GameRes>,
    frames: Res<SparkleFrames>,
    old: Query<Entity, With<SparkleSprite>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for s in &game.0.sparkles {
        for (x, y, f) in s.pieces() {
            let Some(image) = frames.0.get(f) else { continue };
            commands.spawn((
                SparkleSprite,
                Sprite::from_image(image.clone()),
                Transform::from_xyz((x + 4) as f32, -((y + 4) as f32), Z_SPARKLE),
            ));
        }
    }
}

/// A piece of a broken brick (`objects/brick_debris.png`).
#[derive(Resource)]
struct DebrisImage(Vec<Handle<Image>>);

#[derive(Component)]
struct DebrisSprite;

fn load_debris(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let pieces = crate::player::load_cells(&sma4_assets::brick_debris_path(&dir.0), 8, 8, &mut images);
    commands.insert_resource(DebrisImage(pieces));
}

/// Broken bricks: four 8x8 pieces each, flipped by the frame counter (0x080907F0).
fn sync_debris(mut commands: Commands, game: Res<GameRes>, art: Res<DebrisImage>, old: Query<Entity, With<DebrisSprite>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let (flip_x, flip_y) = sma4_core::blocks::BrickDebris::flips(game.0.frame);
    for d in &game.0.debris {
        // An old one-cell sheet draws a hammer brick's pieces in the brick's palette.
        let Some(image) = art.0.get(d.cell()).or(art.0.first()) else { continue };
        for (x, y) in d.pieces() {
            let mut sprite = Sprite::from_image(image.clone());
            sprite.flip_x = flip_x;
            sprite.flip_y = flip_y;
            commands.spawn((DebrisSprite, sprite, Transform::from_xyz((x + 4) as f32, -((y + 4) as f32), Z_SPARKLE)));
        }
    }
}

/// Water splash steps (16x16) and the air bubble (8x8).
#[derive(Resource, Default)]
struct WaterArt {
    splash: Vec<Handle<Image>>,
    bubble: Option<Handle<Image>>,
}

#[derive(Component)]
struct WaterSprite;
/// OBJ priority 1, over the level's tiles; under the player.
const Z_WATER: f32 = 9.6;

fn load_water_art(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let splash = crate::player::load_cells(&sma4_assets::splash_path(&dir.0), 16, 16, &mut images);
    let bubble = crate::player::load_cells(&sma4_assets::bubble_path(&dir.0), 8, 8, &mut images).into_iter().next();
    commands.insert_resource(WaterArt { splash, bubble });
}

/// Splashes (top-left at their x, y) and bubbles (swaying with the frame counter).
fn sync_water(mut commands: Commands, game: Res<GameRes>, art: Res<WaterArt>, old: Query<Entity, With<WaterSprite>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
    for s in &game.0.splashes {
        let Some(image) = art.splash.get(s.step_index()) else { continue };
        let at = Transform::from_xyz((s.x + 8) as f32, -((s.y + 8) as f32), Z_WATER);
        commands.spawn((WaterSprite, Sprite::from_image(image.clone()), at));
    }
    let Some(image) = &art.bubble else { return };
    for b in &game.0.bubbles {
        let at = Transform::from_xyz((b.draw_x(game.0.frame) + 4) as f32, -((b.y + 4) as f32), Z_WATER);
        commands.spawn((WaterSprite, Sprite::from_image(image.clone()), at));
    }
}

fn load_skid_dust_frames(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let frames = crate::player::load_cells(&sma4_assets::skid_dust_path(&dir.0), 8, 8, &mut images);
    commands.insert_resource(SkidDustFrames(frames));
}

/// Puffs behind a skidding player (top-left anchored). The ROM draws the player 1 px lower
/// than its y (0x080A6E0C) and the dust at y + 0x1A; here the player is drawn at its y, so
/// the dust moves up with it.
fn sync_skid_dust(
    mut commands: Commands,
    game: Res<GameRes>,
    frames: Res<SkidDustFrames>,
    old: Query<Entity, With<SkidDustSprite>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    // Priority 2 with the player behind the scenery (0x03003D06).
    let z = if game.0.player.behind != 0 { crate::player::Z_BEHIND_TILES - 0.5 } else { Z_SKID_DUST };
    for (x, y, cell) in game.0.skid_dust.puffs() {
        let Some(image) = frames.0.get(cell) else { continue };
        commands.spawn((
            SkidDustSprite,
            Sprite::from_image(image.clone()),
            Transform::from_xyz((x + 4) as f32, -((y - 1 + 4) as f32), z),
        ));
    }
}

/// BG2 scroll from the camera (the player loop 0x0809869C, written by VBlank 0x0800092C):
/// x = camera x / 2; y = camera y * 3/4 + 8, the camera y when the scene follows it, or
/// camera y * 7/8 + 0x20 for the clouds.
fn background_scroll(camera: (i32, i32), scroll: BackgroundScroll) -> (i32, i32) {
    let (x, y) = camera;
    let y = match scroll {
        BackgroundScroll::Normal => y - (y >> 2) + 8,
        BackgroundScroll::FollowY => y,
        BackgroundScroll::Clouds => y - (y >> 3) + 0x20,
    };
    (x >> 1, y)
}

/// BG3 scroll from the camera (VBlank 0x0800092C, by scene mode 0x03003B9A): mode 2
/// (0x03003760 = BG2's x, 0x03003764 = y * 7/8 + 0x20) and modes 9, 0xA, 0xF (x / 4,
/// BG2's y + 0x11); `bg2_y` is BG2's y (0x0300375C).
fn far_scroll(camera: (i32, i32), mode: u8, bg2_y: i32) -> (i32, i32) {
    let (x, y) = camera;
    match mode {
        2 => (x >> 1, y - (y >> 3) + 0x20),
        _ => (x >> 2, bg2_y + 0x11),
    }
}

/// An image repeated every `w` x `h` px (the BG wraps) to cover the view whose top-left
/// is `corner`, with its pixel (hofs, vofs) at `anchor`.
#[allow(clippy::too_many_arguments)]
fn spawn_wrapped(
    commands: &mut Commands,
    image: &Handle<Image>,
    (w, h): (i32, i32),
    anchor: (i32, i32),
    (hofs, vofs): (i32, i32),
    corner: (i32, i32),
    view: Vec2,
    z: f32,
) {
    // A copy's top-left lands on anchor - scroll (mod the size); start at the one at or
    // left of / above the view's corner.
    let x0 = corner.0 - (corner.0 - (anchor.0 - hofs)).rem_euclid(w);
    let y0 = corner.1 - (corner.1 - (anchor.1 - vofs)).rem_euclid(h);
    let (nx, ny) = ((view.x as i32) / w + 2, (view.y as i32) / h + 2);
    for i in 0..nx {
        for j in 0..ny {
            let (x, y) = (x0 + i * w, y0 + j * h);
            commands.spawn((
                BackgroundSprite,
                Sprite::from_image(image.clone()),
                Transform::from_xyz((x + w / 2) as f32, -((y + h / 2) as f32), z),
            ));
        }
    }
}

/// The background, repeated every 512 px (the BG wraps) to cover the view.
fn sync_background(
    mut commands: Commands,
    game: Res<GameRes>,
    art: Option<Res<BackgroundArt>>,
    cam: Single<(&Transform, &Projection), With<Camera2d>>,
    old: Query<Entity, With<BackgroundSprite>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(art) = art else { return };
    let Some(image) = art.image.clone() else { return };
    if game.0.screen != sma4_core::Screen::Level || game.0.level_hidden {
        return;
    }
    let (transform, projection) = *cam;
    let view = match projection {
        Projection::Orthographic(o) => o.area.size(),
        _ => Vec2::new(sma4_core::SCREEN_W as f32, sma4_core::SCREEN_H as f32),
    };
    // Top-left of the view in level pixels.
    let left = (transform.translation.x - view.x / 2.0).round() as i32;
    let top = (-transform.translation.y - view.y / 2.0).round() as i32;
    let size = sma4_assets::BACKGROUND_PX as i32;
    // The background pixel at the view's top-left is (hofs, vofs), modulo the BG size; a
    // room that sets the scroll itself gives it for the GBA screen's top-left.
    if let Some((hofs, vofs)) = game.0.bg_scroll {
        let (cx, cy) = game.0.camera();
        spawn_wrapped(&mut commands, &image, (size, size), (cx, cy), (hofs, vofs), (left, top), view, Z_BACKGROUND);
        return;
    }
    // The scroll comes from the GBA screen's camera and is anchored at its top-left, so a
    // view wider or taller than the GBA's continues the layer around it (the parallax
    // factors applied to the bigger view's own corner would shift it by a fraction of the
    // extra rows). The far layers mostly do not shake (BG2 / BG3 scroll from 0x0300375C,
    // without 0x03003768; scene 0x12's clouds use BG1's shaken y): their scroll is the
    // unshaken camera's, drawn at the shaken one.
    let (gx, gy) = game.0.camera();
    let shaken = gy + game.0.shake_y;
    let still = if matches!(art.scroll, BackgroundScroll::Clouds) { shaken } else { gy };
    let scroll = background_scroll((gx, still), art.scroll);
    spawn_wrapped(&mut commands, &image, (size, size), (gx, shaken), scroll, (left, top), view, Z_BACKGROUND);
    if let Some(far) = &art.far {
        let (w, h) = (sma4_assets::FAR_BACKGROUND_W as i32, sma4_assets::FAR_BACKGROUND_H as i32);
        let z = if far.front { Z_FAR_FRONT } else { Z_FAR_BEHIND };
        spawn_wrapped(&mut commands, &far.image, (w, h), (gx, shaken), far_scroll((gx, still), far.mode, scroll.1), (left, top), view, z);
    }
}

/// The growth item (mushroom) and the 1-Up, extracted from the ROM (`objects/growth_item.png`,
/// `objects/one_up.png`).
fn load_item_art(mut commands: Commands, dir: Res<crate::AssetDir>, mut images: ResMut<Assets<Image>>) {
    let mut load = |path: std::path::PathBuf| crate::player::load_cells(&path, 16, 16, &mut images).into_iter().next();
    let mushroom = load(sma4_assets::growth_item_path(&dir.0));
    let one_up = load(sma4_assets::one_up_path(&dir.0));
    let leaf = load(sma4_assets::leaf_path(&dir.0));
    let flower = load(sma4_assets::fire_flower_path(&dir.0));
    let star = load(sma4_assets::star_path(&dir.0));
    commands.insert_resource(ItemArt { mushroom, one_up, leaf, flower, star });
}

/// Where a level starts (0x08014F20): the header's start y (top of the 32 px frame, so a
/// small player's box is 16 px lower); the frame at x 0x18 (set outside the loader; mGBA:
/// 1-1, 2-1 and level 0x59 all start at frame (0x18, 0x180)), its box 2 px in.
fn start_point(level: &LevelAsset) -> (i32, i32) {
    (START_FRAME_X + 2, level.start_y as i32 + 32 - 16)
}

const START_FRAME_X: i32 = 0x18;

/// Column `tx`, standing on the lowest surface (normally the ground): `--spawn-col`.
fn spawn_point(map: &Level, tx: i32) -> (i32, i32) {
    use sma4_core::level::TILE_PX;
    let ty = (1..map.height as i32)
        .rev()
        .find(|&ty| map.at(tx, ty) != TileKind::Empty && map.at(tx, ty - 1) == TileKind::Empty)
        .unwrap_or(0);
    (tx * TILE_PX + 2, ty * TILE_PX - 16)
}

#[cfg(test)]
mod tests {
    use super::{BackgroundScroll, background_scroll, far_scroll};

    #[test]
    fn the_far_background_scrolls_by_the_scene_mode() {
        // Measured in mGBA in World 1-5 (mode 0xA, BG2 following the camera): camera
        // (0x198, 0x110) -> BG2 (0xCC, 0x110), BG3 (0x66, 0x121).
        let bg2 = background_scroll((0x198, 0x110), BackgroundScroll::FollowY);
        assert_eq!(bg2, (0xCC, 0x110));
        assert_eq!(far_scroll((0x198, 0x110), 0xA, bg2.1), (0x66, 0x121));
    }

    #[test]
    fn background_scrolls_at_half_speed_across_and_three_quarters_down() {
        assert_eq!(background_scroll((0x200, 0x110), BackgroundScroll::Normal), (0x100, 0x110 - 0x44 + 8));
        assert_eq!(background_scroll((0x201, 0x110), BackgroundScroll::FollowY), (0x100, 0x110));
    }

    #[test]
    fn the_clouds_scroll_at_seven_eighths_down() {
        // Measured in mGBA in World 1-5's sky area: camera (0x68, 0x110) -> BG2 (0x34, 0x10E).
        assert_eq!(background_scroll((0x68, 0x110), BackgroundScroll::Clouds), (0x34, 0x10E));
    }
}
