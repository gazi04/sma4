//! The walkable world map, from `map/world1_walk.bin`, `_meta.png` (map metatiles, one
//! column per animation frame) and `_mario.png`, all extracted from the user's own ROM.
//! Walking, entering and clearing spots run in `sma4_core::world_map`; this draws the
//! tiles, Mario and the iris that closes on him before a level. The game-over menu sits on
//! this map too: dimmed while its panel is up, then with Mario spinning as he flies
//! back to the checkpoint (`_mario_spin.png`). A world start brings Mario in with the
//! circle of stars (`_stars.png`, `sma4_core::map_stars`).

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sma4_assets::{MAP_ANIM_FRAMES, MAP_MARIO_H, MAP_MARIO_W, MAP_SPIN_SIZE, MAP_STAR_SIZE, WorldMapAsset};
use sma4_core::screens::MenuMario;
use sma4_core::{MapPhase, SCREEN_H, SCREEN_W, Screen, WorldMap};

use crate::GameRes;
use crate::player::sprite_image;

pub struct WorldMapPlugin;

impl Plugin for WorldMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, spawn_map).add_systems(Update, (reload_world, sync_map, sync_warp, sync_card).chain());
    }
}

/// Over the static map view (z 41), under the panel (42) and the status bar (43).
const Z_TILES: f32 = 41.2;
/// Map objects: OBJ priority 3, over the map (BG1) and under Mario.
const Z_OBJECTS: f32 = 41.4;
const Z_MARIO: f32 = 41.5;
/// Mario's card (OAM 69, priority 2) and a clear's flip of it (OAM 59, priority 3): over
/// the map (BG1, priority 3: an OBJ wins a tie) and the map objects (priority 3, OAM 73
/// and up: the lower OAM index wins); under BG0 (priority 0). BG3 (priority 1) is blank on
/// World 1's map (mGBA: every entry tile 0xFF; DISPCNT 0x1B00, BG1CNT 0xDA03, BG3CNT
/// 0x1F01), so priority 3 leaves the flip drawn exactly as on top of the map.
const Z_CARD: f32 = Z_MARIO;
/// A fortress crumbling (OAM 59, priority 0): over the card (OAM 69).
const Z_CRUMBLE: f32 = Z_MARIO + 0.05;
const Z_STARS: f32 = 41.6;
/// World 9's sign (BG3, priority 1) and pipe numbers (OBJ priority 3): over the tiles,
/// under the map objects and Mario.
const Z_OVERLAY: f32 = 41.3;
/// The puff of a map object leaving: OBJ priority 0.
const Z_PUFF: f32 = 41.7;
const Z_IRIS: f32 = 41.8;
/// The item panel is BG0, the status bar's layer (priority 0: over the map's sprites).
const Z_PANEL: f32 = 43.0;

/// Debug: map cells to mark cleared at the start (`--cleared`).
#[derive(Resource, Default)]
pub struct ClearedSpots(pub Vec<(usize, usize)>);

/// Debug: the map's Hammer Bro on this cell (column, row).
#[derive(Resource, Default)]
pub struct MapBro(pub Option<(usize, usize)>);

/// Debug: the airship waiting on the map (kind 2, as after leaving the throne room) on
/// this cell (column, row).
#[derive(Resource, Default)]
pub struct MapAirship(pub Option<(usize, usize)>);

/// Debug: the white Toad House on this cell (column, row).
#[derive(Resource, Default)]
pub struct WhiteHouse(pub Option<(usize, usize)>);

/// `--world`: the world whose map the game starts on (0 = World 1).
#[derive(Resource)]
pub struct StartWorld(pub u8);

/// `--map-at`: Mario's map cell at the start.
#[derive(Resource)]
pub struct MapAt(pub Option<(usize, usize)>);

/// `--map-return`: start as back from clearing Mario's spot, opening this fortress lock.
#[derive(Resource)]
pub struct MapReturn(pub Option<u8>);

#[derive(Resource)]
struct MapArt {
    /// [frame][tile id]
    tiles: Vec<Vec<Handle<Image>>>,
    /// [form cell * 2 + phase]
    mario: Vec<Handle<Image>>,
    /// Mario spinning after a game over, [phase].
    spin: Vec<Handle<Image>>,
    origin: (i32, i32),
    iris: Handle<Image>,
    /// The world-start stars, [tile].
    stars: Vec<Handle<Image>>,
    /// Map objects (Hammer Bros), [`sma4_assets::map_object_cell`].
    objects: Vec<Handle<Image>>,
    /// The puff of one beaten in battle, [`WorldMap::puff`].
    puff: Vec<Handle<Image>>,
    /// Mario's card on a return and its flip (`sma4_assets::map_card_path`, [`WorldMap::card`]).
    card: Vec<Handle<Image>>,
    /// A fortress crumbling (`sma4_assets::map_crumble_path`, [`WorldMap::crumble`]).
    crumble: Vec<Handle<Image>>,
    /// The tiles in a lock's flash palettes, [kind - 2][frame][id] (`sma4_assets::map_flash_path`,
    /// [`WorldMap::flash`]).
    flash: Vec<Vec<Vec<Handle<Image>>>>,
    /// The anchor shown on an anchored airship (`sma4_assets::map_anchor_path`).
    anchor: Option<Handle<Image>>,
    /// The spade panel by streak count, [count][frame] (`sma4_assets::map_spade_path`).
    spade: Vec<Vec<Handle<Image>>>,
    /// The metatile atlas on the CPU side, for the Warp Whistle's wave, and its picture.
    atlas: sma4_assets::Rgba,
    wave: Handle<Image>,
    /// The item panel (`map/item_panel.png`) and the items ([0] icons, [1] the cursor's;
    /// [0] also holds the whirlwind after the items).
    panel: Option<Handle<Image>>,
    items: Vec<Vec<Handle<Image>>>,
}

#[derive(Component)]
struct MapObjectSprite(usize);

#[derive(Component)]
struct MapPuff;

/// Mario's card (and its flip) on a return to the map.
#[derive(Component)]
struct MapCard;

/// A fortress crumbling on a return to the map.
#[derive(Component)]
struct MapCrumble;

/// The anchor on an anchored airship.
#[derive(Component)]
struct MapAnchor;

/// A world's overlay picture (World 9: the "WARP ZONE" sign and the pipes' numbers).
#[derive(Component)]
struct MapOverlay;

#[derive(Component)]
struct MapTile(usize);

#[derive(Component)]
struct MapMario;

#[derive(Component)]
struct Iris;

#[derive(Component)]
struct MapStar(usize);

/// Camera-local transform of something `w` x `h` whose top-left is at GBA screen (x, y).
fn at(x: i32, y: i32, w: i32, h: i32, z: f32) -> Transform {
    Transform::from_xyz(
        x as f32 + w as f32 / 2.0 - SCREEN_W as f32 / 2.0,
        SCREEN_H as f32 / 2.0 - y as f32 - h as f32 / 2.0,
        z,
    )
}

/// Everything a world's map spawns, despawned when the Warp Whistle changes worlds.
#[derive(Component)]
struct WorldEntity;

/// The Warp Whistle: the wavy map (a picture made each frame), the whirlwind, and the
/// item panel's parts.
#[derive(Component)]
struct WaveView;
#[derive(Component)]
struct Whirlwind;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum PanelPart {
    Panel,
    Icon(usize),
    Cursor,
}

#[allow(clippy::too_many_arguments)]
fn spawn_map(
    mut commands: Commands,
    dir: Res<crate::AssetDir>,
    mut game: ResMut<GameRes>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<Camera2d>>,
    cleared: Option<Res<ClearedSpots>>,
    bro: Option<Res<MapBro>>,
    airship: Option<Res<MapAirship>>,
    house: Option<Res<WhiteHouse>>,
    start_at: Option<Res<MapAt>>,
    map_return: Option<Res<MapReturn>>,
    start_world: Option<Res<StartWorld>>,
) {
    let world = start_world.map_or(0, |w| w.0);
    let Some(mut map) = build_world(&mut commands, &dir.0, world, &mut images, *camera) else { return };
    game.0.status.world = world + 1;
    for &(c, r) in cleared.iter().flat_map(|c| c.0.iter()) {
        map.clear_cell(c, r);
    }
    if let Some((c, r)) = bro.and_then(|b| b.0) {
        map.objects.place(sma4_core::map_objects::HAMMER_BRO, (r * 16 + 0x10) as u8, (c * 16) as u16);
    }
    if let Some((c, r)) = airship.and_then(|a| a.0) {
        // 0x08094140: slot 1 the waiting airship, slot 0 (the castle's) empty.
        map.objects.slots[0].kind = 0;
        map.objects.slots[1].kind = sma4_core::map_objects::AIRSHIP;
        map.objects.place(sma4_core::map_objects::AIRSHIP, (r * 16 + 0x10) as u8, (c * 16) as u16);
    }
    if let Some((c, r)) = house.and_then(|h| h.0) {
        map.objects.add(sma4_core::map_objects::WHITE_HOUSE, (r * 16 + 0x10) as u8, (c * 16) as u16);
        map.white_house_given = true;
    }
    if let Some((c, r)) = start_at.and_then(|a| a.0) {
        map.y = (r * 16 + 0x10) as u8;
        map.x = (c * 16) as u16;
    }
    if let Some(lock) = map_return.and_then(|r| r.0) {
        map.clear_here_later();
        map.lock = lock;
        map.show(sma4_core::world_map::Arrival::Walk);
    }
    game.0.world_map = Some(map);
}

/// The Warp Whistle reached World 9 (`Game::pending_world`): its map replaces World 1's.
fn reload_world(
    mut commands: Commands,
    dir: Res<crate::AssetDir>,
    mut game: ResMut<GameRes>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<Camera2d>>,
    old: Query<Entity, With<WorldEntity>>,
) {
    let Some(world) = game.0.pending_world.take() else { return };
    for e in &old {
        commands.entity(e).despawn();
    }
    match build_world(&mut commands, &dir.0, world, &mut images, *camera) {
        Some(map) => game.0.enter_world(map),
        None => warn!("no map for world {} (re-run sma4-extract)", world + 1),
    }
}

/// Loads world `world`'s map: its entities under the camera, `MapArt`, and the core map.
fn build_world(
    commands: &mut Commands,
    dir: &std::path::Path,
    world: u8,
    images: &mut Assets<Image>,
    camera: Entity,
) -> Option<WorldMap> {
    let asset = match WorldMapAsset::read(dir, world) {
        Ok(a) => a,
        Err(e) => {
            warn!("{e}; re-run sma4-extract for the walkable world map");
            return None;
        }
    };
    // Atlas: 256 metatiles down, one 16-px column per animation frame.
    let cell_of = |a: &sma4_assets::Rgba, f: u32, id: u32| {
        let mut pixels = Vec::with_capacity(16 * 16 * 4);
        for y in id * 16..id * 16 + 16 {
            let o = ((y * a.width + f * 16) * 4) as usize;
            pixels.extend_from_slice(&a.pixels[o..o + 64]);
        }
        sma4_assets::Rgba { width: 16, height: 16, pixels }
    };
    let mut sheet_tiles = |a: &sma4_assets::Rgba| -> Vec<Vec<Handle<Image>>> {
        (0..MAP_ANIM_FRAMES).map(|f| (0..256).map(|id| images.add(sprite_image(cell_of(a, f, id)))).collect()).collect()
    };
    let tiles = sheet_tiles(&asset.atlas);
    let flash = match [2, 3].map(|k| sma4_assets::Rgba::read_png(&sma4_assets::map_flash_path(dir, world, k))) {
        [Ok(a), Ok(b)] => vec![sheet_tiles(&a), sheet_tiles(&b)],
        _ => {
            if world != 8 {
                warn!("no map/world{}_flash2.png; re-run sma4-extract", world + 1);
            }
            Vec::new()
        }
    };
    let mario = asset.mario.cells(MAP_MARIO_W, MAP_MARIO_H).into_iter().map(|c| images.add(sprite_image(c))).collect();
    let spin = if asset.mario_spin.width == 0 {
        warn!("no map/world1_mario_spin.png; re-run sma4-extract");
        vec![]
    } else {
        asset.mario_spin.cells(MAP_SPIN_SIZE, MAP_SPIN_SIZE).into_iter().map(|c| images.add(sprite_image(c))).collect()
    };
    let stars = if asset.stars.width == 0 {
        warn!("no map/world1_stars.png; re-run sma4-extract");
        vec![]
    } else {
        asset.stars.cells(MAP_STAR_SIZE, MAP_STAR_SIZE).into_iter().map(|c| images.add(sprite_image(c))).collect()
    };
    let iris = images.add(Image::new(
        Extent3d { width: SCREEN_W, height: SCREEN_H, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; (SCREEN_W * SCREEN_H * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    let objects_asset = match sma4_assets::MapObjectsAsset::read(dir, world) {
        Ok(a) => Some(a),
        Err(e) => {
            // World 9 (the Warp Zone) has none.
            if world == 0 {
                warn!("{e}; re-run sma4-extract for the map's Hammer Bros");
            }
            None
        }
    };
    let objects = objects_asset
        .as_ref()
        .map(|a| {
            let s = sma4_assets::MAP_OBJECT_SIZE;
            a.sprites.cells(s, s).into_iter().map(|c| images.add(sprite_image(c))).collect()
        })
        .unwrap_or_default();
    let card = match sma4_assets::Rgba::read_png(&sma4_assets::map_card_path(dir)) {
        Ok(sheet) => sheet.cells(16, 16).into_iter().map(|c| images.add(sprite_image(c))).collect(),
        Err(e) => {
            warn!("{e}; re-run sma4-extract for the map's card");
            Vec::new()
        }
    };
    let crumble = match sma4_assets::Rgba::read_png(&sma4_assets::map_crumble_path(dir)) {
        Ok(sheet) => sheet.cells(16, 16).into_iter().map(|c| images.add(sprite_image(c))).collect(),
        Err(e) => {
            warn!("{e}; re-run sma4-extract for the map's crumbling fortress");
            Vec::new()
        }
    };
    let puff = match sma4_assets::Rgba::read_png(&sma4_assets::map_puff_path(dir)) {
        Ok(sheet) => {
            // Row by row (`MAP_PUFF_OBJECT`, `MAP_PUFF_ITEM`).
            let s = sma4_assets::MAP_PUFF_SIZE;
            (0..sheet.height / s)
                .flat_map(|row| {
                    let o = (row * s * sheet.width * 4) as usize;
                    let r = sma4_assets::Rgba {
                        width: sheet.width,
                        height: s,
                        pixels: sheet.pixels[o..o + (s * sheet.width * 4) as usize].to_vec(),
                    };
                    r.cells(s, s)
                })
                .map(|c| images.add(sprite_image(c)))
                .collect()
        }
        Err(e) => {
            warn!("{e}; re-run sma4-extract for the map's puff");
            Vec::new()
        }
    };
    let spade = match sma4_assets::Rgba::read_png(&sma4_assets::map_spade_path(dir, world)) {
        Ok(sheet) => (0..sheet.height / 16)
            .map(|look| {
                let o = (look * 16 * sheet.width * 4) as usize;
                let row = sma4_assets::Rgba {
                    width: sheet.width,
                    height: 16,
                    pixels: sheet.pixels[o..o + (16 * sheet.width * 4) as usize].to_vec(),
                };
                row.cells(16, 16).into_iter().map(|c| images.add(sprite_image(c))).collect()
            })
            .collect(),
        Err(e) => {
            warn!("{e}; re-run sma4-extract for the spade panel's looks");
            Vec::new()
        }
    };
    let origin = asset.origin;
    let wave = images.add(Image::new(
        Extent3d { width: SCREEN_W, height: SCREEN_H, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; (SCREEN_W * SCREEN_H * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    let load = |name: &str| {
        sma4_assets::Rgba::read_png(&sma4_assets::item_panel_path(dir, name))
            .map_err(|e| warn!("{e}; re-run sma4-extract for the item panel"))
            .ok()
    };
    let panel = load("panel").map(|p| images.add(sprite_image(p)));
    let items = load("items")
        .map(|sheet| {
            (0..2)
                .map(|row| {
                    let o = (row * 16 * sheet.width * 4) as usize;
                    let r = sma4_assets::Rgba {
                        width: sheet.width,
                        height: 16,
                        pixels: sheet.pixels[o..o + (16 * sheet.width * 4) as usize].to_vec(),
                    };
                    r.cells(16, 16).into_iter().map(|c| images.add(sprite_image(c))).collect()
                })
                .collect()
        })
        .unwrap_or_default();
    commands.entity(camera).with_children(|cam| {
        // Every cell; `sync_map` places them by the view's scroll and cuts them at the GBA
        // screen's edges.
        for r in 0..asset.rows {
            for c in 0..asset.cols {
                let tile = MapTile(r * asset.cols + c);
                cam.spawn((WorldEntity, tile, Sprite::default(), Transform::default(), Visibility::Hidden));
            }
        }
        cam.spawn((WorldEntity, MapMario, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, MapPuff, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, MapCard, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, MapCrumble, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, MapAnchor, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, Iris, Sprite::from_image(iris.clone()), at(0, 0, 240, 160, Z_IRIS), Visibility::Hidden));
        for i in 0..8 {
            cam.spawn((WorldEntity, MapStar(i), Sprite::default(), Transform::default(), Visibility::Hidden));
        }
        for i in 0..sma4_core::map_objects::SLOTS {
            cam.spawn((WorldEntity, MapObjectSprite(i), Sprite::default(), Transform::default(), Visibility::Hidden));
        }
        cam.spawn((WorldEntity, WaveView, Sprite::from_image(wave.clone()), at(0, 0, 240, 160, Z_TILES + 0.05), Visibility::Hidden));
        // World 9's sign and pipe numbers (`sma4_assets::map_overlay_path`), over the tiles.
        if let Ok(o) = sma4_assets::Rgba::read_png(&sma4_assets::map_overlay_path(dir, world)) {
            let sprite = Sprite::from_image(images.add(sprite_image(o)));
            cam.spawn((WorldEntity, MapOverlay, sprite, at(0, 0, 240, 160, Z_OVERLAY), Visibility::Hidden));
        }
        cam.spawn((WorldEntity, Whirlwind, Sprite::default(), Transform::default(), Visibility::Hidden));
        cam.spawn((WorldEntity, PanelPart::Panel, Sprite::default(), Transform::default(), Visibility::Hidden));
        for i in 0..sma4_core::inventory::SLOTS {
            cam.spawn((WorldEntity, PanelPart::Icon(i), Sprite::default(), Transform::default(), Visibility::Hidden));
        }
        cam.spawn((WorldEntity, PanelPart::Cursor, Sprite::default(), Transform::default(), Visibility::Hidden));
    });
    let map =
        WorldMap::new(asset.grid, (asset.cols, asset.rows), asset.start, asset.thresholds, asset.nodes, asset.anim_ticks)
            .with_game_over_keep(asset.game_over_keep)
            .with_origin(origin)
            .with_world(world)
            .with_objects(objects_asset.as_ref().map(|a| a.objects.as_slice()).unwrap_or(&[]))
            .with_airship_routes(objects_asset.as_ref().map(|a| a.airship_routes.as_slice()).unwrap_or(&[]));
    let atlas = asset.atlas;
    commands.insert_resource(MapArt {
        tiles,
        mario,
        spin,
        origin,
        iris,
        stars,
        objects,
        puff,
        card,
        crumble,
        flash,
        anchor: sma4_assets::Rgba::read_png(&sma4_assets::map_anchor_path(dir)).ok().map(|a| images.add(sprite_image(a))),
        spade,
        atlas,
        wave,
        panel,
        items,
    });
    Some(map)
}

/// Iris (0x0802F44C): everything outside a circle of `r` px round (cx, cy) is black.
fn draw_iris(image: &mut Image, (cx, cy): (i32, i32), r: i32) {
    let Some(data) = image.data.as_mut() else { return };
    for y in 0..SCREEN_H as i32 {
        for x in 0..SCREEN_W as i32 {
            let (dx, dy) = (x - cx, y - cy);
            let a = if dx * dx + dy * dy > r * r { 255 } else { 0 };
            data[((y * SCREEN_W as i32 + x) * 4 + 3) as usize] = a;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_map(
    game: Res<GameRes>,
    art: Option<Res<MapArt>>,
    mut images: ResMut<Assets<Image>>,
    mut tiles: Query<(&MapTile, &mut Sprite, &mut Transform, &mut Visibility), (Without<MapMario>, Without<Iris>)>,
    mut mario: Query<(&mut Sprite, &mut Transform, &mut Visibility), (With<MapMario>, Without<Iris>)>,
    mut iris: Query<&mut Visibility, (With<Iris>, Without<MapTile>, Without<MapMario>)>,
    mut stars: Query<
        (&MapStar, &mut Sprite, &mut Transform, &mut Visibility),
        (Without<MapTile>, Without<MapMario>, Without<Iris>),
    >,
    mut objects: Query<
        (&MapObjectSprite, &mut Sprite, &mut Transform, &mut Visibility),
        (Without<MapTile>, Without<MapMario>, Without<Iris>, Without<MapStar>),
    >,
    mut puff: Query<
        (&mut Sprite, &mut Transform, &mut Visibility),
        (With<MapPuff>, Without<MapTile>, Without<MapMario>, Without<Iris>, Without<MapStar>, Without<MapObjectSprite>),
    >,
    mut anchor: Query<
        (&mut Sprite, &mut Transform, &mut Visibility),
        (
            With<MapAnchor>,
            Without<MapOverlay>,
            Without<MapPuff>,
            Without<MapTile>,
            Without<MapMario>,
            Without<Iris>,
            Without<MapStar>,
            Without<MapObjectSprite>,
        ),
    >,
    mut overlay: Query<
        &mut Visibility,
        (
            With<MapOverlay>,
            Without<MapPuff>,
            Without<MapTile>,
            Without<MapMario>,
            Without<Iris>,
            Without<MapStar>,
            Without<MapObjectSprite>,
        ),
    >,
) {
    let (Some(art), Some(map)) = (art, &game.0.world_map) else { return };
    let menu = match game.0.screen {
        Screen::GameOverMenu(m) => Some(m),
        _ => None,
    };
    let shown = game.0.screen == Screen::Map || menu.is_some();
    let vis = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    let frame = map.anim_frame as usize;
    // 0x08012458 halves the palette under the menu (BLDY); the dimming goes once the
    // panel's window has closed.
    let tint = if menu.is_some_and(|m| m.dimmed()) { Color::srgb(0.5, 0.5, 0.5) } else { Color::WHITE };
    // The view's scroll (0x03003750 beyond the extracted picture's).
    let origin = (art.origin.0 - map.scroll_x, art.origin.1);
    for (tile, mut sprite, mut t, mut v) in &mut tiles {
        let (c, r) = ((tile.0 % map.cols) as i32, (tile.0 / map.cols) as i32);
        // Only what the GBA screen shows: cells are cut at its edges.
        let (x, y) = (origin.0 + c * 16, origin.1 + r * 16);
        let (x0, x1) = (x.max(0), (x + 16).min(SCREEN_W as i32));
        let (y0, y1) = (y.max(0), (y + 16).min(SCREEN_H as i32));
        let inside = x0 < x1 && y0 < y1;
        *v = vis(shown && inside);
        if shown && inside {
            sprite.rect = Some(Rect::new((x0 - x) as f32, (y0 - y) as f32, (x1 - x) as f32, (y1 - y) as f32));
            *t = at(x0, y0, x1 - x0, y1 - y0, Z_TILES);
            sprite.color = tint;
            let id = map.tile(c, r);
            // The spade panel shows the streak's suit (0x0800AFC4).
            let look = (game.0.spade_streak.count as usize).min(sma4_assets::MAP_SPADE_LOOKS as usize - 1);
            let image = match art.spade.get(look).and_then(|l| l.get(frame)) {
                Some(image) if id == sma4_assets::MAP_SPADE_TILE && look > 0 => image,
                _ => match map.flash().and_then(|k| art.flash.get(k as usize - 2)) {
                    Some(flash) => &flash[frame][id as usize],
                    None => &art.tiles[frame][id as usize],
                },
            };
            if sprite.image != *image {
                sprite.image = image.clone();
            }
        }
    }
    // Mario: lower OBJ at (x, y - 25), the upper one 16 px above (0x0800C45C); the two
    // poses alternate on frame-counter bit 3.
    let (sx, sy) = (map.x as i32 + origin.0, map.y as i32 - 0x10 + origin.1);
    for (mut sprite, mut t, mut v) in &mut mario {
        match menu.map(|m| m.mario()) {
            None => {}
            Some(None) => {
                *v = Visibility::Hidden;
                continue;
            }
            // Lower OBJ only: the spin replaces it (the small form has no upper half).
            Some(Some(MenuMario::Spin(phase))) => {
                *v = Visibility::Inherited;
                if let Some(image) = art.spin.get(phase as usize) {
                    sprite.image = image.clone();
                }
                let size = MAP_SPIN_SIZE as i32;
                *t = at(sx, sy, size, size, Z_MARIO);
                continue;
            }
            Some(Some(MenuMario::Normal)) => {}
        }
        // A world start: the stars bring him in (0x0800EA10).
        *v = vis(shown && !map.mario_hidden() && !game.0.warp.is_some_and(|w| w.mario_hidden || w.black()));
        // The map form (0x03003CB6): the cloud and the P-Wing, else the level form.
        let form = if map.cloud {
            sma4_core::inventory::MAP_FORM_CLOUD as usize
        } else if map.p_wing {
            sma4_core::inventory::MAP_FORM_P_WING as usize
        } else {
            game.0.player.form.id() as usize
        };
        let phase = (game.0.frame >> 3 & 1) as usize;
        if let Some(image) = art.mario.get(form * 2 + phase) {
            sprite.image = image.clone();
        }
        *t = at(sx, sy - 16, MAP_MARIO_W as i32, MAP_MARIO_H as i32, Z_MARIO);
    }
    // The stars: 16x16 OBJs at their byte-sized screen positions, cut at the GBA screen.
    let drawn: Vec<(i32, i32, usize)> = map.stars.iter().flat_map(|s| s.stars()).collect();
    for (star, mut sprite, mut t, mut v) in &mut stars {
        let Some(&(x, y, cell)) = drawn.get(star.0).filter(|_| shown) else {
            *v = Visibility::Hidden;
            continue;
        };
        let Some(image) = art.stars.get(cell) else { continue };
        // OAM y 160-255 is above the screen.
        let y = if y >= SCREEN_H as i32 { y - 256 } else { y };
        let size = MAP_STAR_SIZE as i32;
        let (x0, x1) = (x.max(0), (x + size).min(SCREEN_W as i32));
        let (y0, y1) = (y.max(0), (y + size).min(SCREEN_H as i32));
        if x0 >= x1 || y0 >= y1 {
            *v = Visibility::Hidden;
            continue;
        }
        sprite.image = image.clone();
        sprite.rect = Some(Rect::new((x0 - x) as f32, (y0 - y) as f32, (x1 - x) as f32, (y1 - y) as f32));
        *t = at(x0, y0, x1 - x0, y1 - y0, Z_STARS);
        *v = Visibility::Inherited;
    }
    // Map objects (0x08031DDC): 16x16 OBJs placed as Mario's lower half, under him.
    let drawn = map.object_sprites();
    for (o, mut sprite, mut t, mut v) in &mut objects {
        let Some(d) = drawn.get(o.0).filter(|_| shown) else {
            *v = Visibility::Hidden;
            continue;
        };
        let Some(image) = art.objects.get(sma4_assets::map_object_cell(d.kind, d.frame) as usize) else {
            *v = Visibility::Hidden;
            continue;
        };
        sprite.image = image.clone();
        sprite.color = tint;
        sprite.flip_x = d.flip;
        let size = sma4_assets::MAP_OBJECT_SIZE as i32;
        *t = at(d.x + origin.0, d.y - 0x10 + origin.1, size, size, Z_OBJECTS);
        *v = Visibility::Inherited;
    }
    // The puffs, 32x32 from 8 px left of and above a cell's lower OBJ: a map object
    // leaving (0x0800F61C, over Mario) or an item used (0x08005E10, over Mario or the rock).
    let n = sma4_assets::MAP_PUFF_FRAMES;
    let drawn = map
        .puff()
        .map(|cell| (sma4_assets::MAP_PUFF_OBJECT * n + cell, map.y, map.x))
        .or(map.lock_puff().map(|(cell, y, x)| (sma4_assets::MAP_PUFF_OBJECT * n + cell, y, x)))
        .or(game.0.item_puff.map(|(cell, y, x)| (sma4_assets::MAP_PUFF_ITEM * n + cell, y, x)))
        .filter(|_| shown);
    for (mut sprite, mut t, mut v) in &mut puff {
        let image = drawn.and_then(|(cell, y, x)| Some((art.puff.get(cell as usize)?, y, x)));
        *v = vis(image.is_some());
        if let Some((image, y, x)) = image {
            sprite.image = image.clone();
            let size = sma4_assets::MAP_PUFF_SIZE as i32;
            let (px, py) = (x as i32 + origin.0, y as i32 - 0x10 + origin.1);
            *t = at(px - 8, py - 8, size, size, Z_PUFF);
        }
    }
    // The anchor (0x08031C74): 10 px right of the airship, 7 px above it, shown while frame
    // counter bits 4-5 are not both clear (not in sub-state 2, the flight).
    let ship = map.objects.slots.iter().find(|o| o.kind == sma4_core::map_objects::AIRSHIP);
    for (mut sprite, mut t, mut v) in &mut anchor {
        let on = shown
            && map.anchored
            && map.frame & 0x30 != 0
            && !matches!(map.phase, MapPhase::AirshipFlight(_))
            && ship.is_some()
            && art.anchor.is_some();
        *v = vis(on);
        if let (true, Some(o), Some(image)) = (on, ship, &art.anchor) {
            sprite.image = image.clone();
            let (x, y) = (o.live_x as i32 + origin.0 + 10, o.live_y as i32 - 0x10 + origin.1 - 7);
            *t = at(x, y, 8, 8, Z_OBJECTS + 0.05);
        }
    }
    // The "WORLD n" panel covers BG3 while it shows (map sub-state 0).
    for mut v in &mut overlay {
        *v = vis(shown && !matches!(map.phase, MapPhase::Intro(_)));
    }
    let radius = match map.phase {
        MapPhase::Entering(r) if shown => Some(r as i32),
        _ => None,
    };
    for mut v in &mut iris {
        *v = vis(radius.is_some());
    }
    if let Some(r) = radius
        && let Some(mut image) = images.get_mut(&art.iris)
    {
        draw_iris(&mut image, (sx + 8, sy + 8), r);
    }
}

/// The Warp Whistle and the item panel over the map.
#[allow(clippy::type_complexity)]
fn sync_warp(
    game: Res<GameRes>,
    art: Option<Res<MapArt>>,
    mut images: ResMut<Assets<Image>>,
    mut wave: Query<&mut Visibility, (With<WaveView>, Without<Whirlwind>, Without<PanelPart>)>,
    mut whirl: Query<(&mut Sprite, &mut Transform, &mut Visibility), (With<Whirlwind>, Without<WaveView>, Without<PanelPart>)>,
    mut parts: Query<(&PanelPart, &mut Sprite, &mut Transform, &mut Visibility), (Without<WaveView>, Without<Whirlwind>)>,
) {
    let (Some(art), Some(map)) = (art, &game.0.world_map) else { return };
    let on_map = game.0.screen == Screen::Map;
    let warp = game.0.warp.filter(|_| on_map);
    // The wave: the map redrawn line by line, each shifted (black past the map's edges).
    let waving = warp.is_some_and(|w| w.amp > 0 || w.black());
    for mut v in &mut wave {
        *v = if waving { Visibility::Inherited } else { Visibility::Hidden };
    }
    if let Some(w) = warp.filter(|_| waving)
        && let Some(mut image) = images.get_mut(&art.wave)
        && let Some(data) = image.data.as_mut()
    {
        let frame = map.anim_frame as i32;
        let a = &art.atlas;
        for y in 0..SCREEN_H as i32 {
            let shift = w.shift(y);
            for x in 0..SCREEN_W as i32 {
                let (mx, my) = (x + shift - art.origin.0, y - art.origin.1);
                let (c, r) = (mx.div_euclid(16), my.div_euclid(16));
                let o = ((y * SCREEN_W as i32 + x) * 4) as usize;
                let inside = !w.black() && (0..map.cols as i32).contains(&c) && (0..map.rows as i32).contains(&r);
                if !inside {
                    data[o..o + 4].copy_from_slice(&[0, 0, 0, 255]);
                    continue;
                }
                let id = map.tile(c, r) as i32;
                let (ax, ay) = (frame * 16 + mx.rem_euclid(16), id * 16 + my.rem_euclid(16));
                let s = ((ay * a.width as i32 + ax) * 4) as usize;
                data[o..o + 4].copy_from_slice(&a.pixels[s..s + 4]);
            }
        }
    }
    // The whirlwind: a 16x16 OBJ on Mario's row (0x080117B4), mirrored coming from the right.
    for (mut sprite, mut t, mut v) in &mut whirl {
        let shown = warp.and_then(|w| w.whirlwind().map(|(x, flip)| (w, x, flip)));
        let Some((w, x, flip)) = shown else {
            *v = Visibility::Hidden;
            continue;
        };
        let cell = sma4_assets::ITEM_KINDS as usize + w.whirlwind_frame();
        let Some(image) = art.items.first().and_then(|r| r.get(cell)) else { continue };
        sprite.image = image.clone();
        sprite.flip_x = flip;
        let y = w.row as i32 + map.sprite_origin.1;
        let x = if x >= 0xF0 { x - 0x100 } else { x };
        *t = at(x, y, 16, 16, Z_MARIO + 0.5);
        *v = Visibility::Inherited;
    }
    // The item panel: BG0's line L at screen y L - VOFS; the icons in it, the cursor over.
    // A Toad House's exit shows it too (`Game::shown_panel`).
    let panel = game.0.shown_panel().filter(|p| p.panel_map);
    for (part, mut sprite, mut t, mut v) in &mut parts {
        let Some(p) = panel else {
            *v = Visibility::Hidden;
            continue;
        };
        let top = -(p.vofs as i32);
        let placed = match *part {
            PanelPart::Panel => art.panel.clone().map(|image| (image, 0, top, 256, 256)),
            PanelPart::Icon(i) => game.0.inventory.get(i).filter(|&&it| it != 0).and_then(|&it| {
                let (r, c) = ((i / sma4_core::inventory::PER_ROW) as i32, (i % sma4_core::inventory::PER_ROW) as i32);
                let (x, y) = (sma4_core::inventory::CURSOR_X0 + c * sma4_core::inventory::CURSOR_DX, top + sma4_core::inventory::ICON_LINE0 + 24 * r);
                art.items.first().and_then(|row| row.get(it as usize)).map(|im| (im.clone(), x, y, 16, 16))
            }),
            PanelPart::Cursor => (p.state == sma4_core::inventory::State::Menu)
                .then(|| game.0.inventory.get(p.slot()).copied())
                .flatten()
                .and_then(|it| art.items.get(1).and_then(|row| row.get(it as usize)))
                .map(|im| {
                    let x = sma4_core::inventory::CURSOR_X0 + p.col as i32 * sma4_core::inventory::CURSOR_DX;
                    (im.clone(), x, sma4_core::inventory::CURSOR_Y[p.row], 16, 16)
                }),
        };
        let Some((image, x, y, w, h)) = placed else {
            *v = Visibility::Hidden;
            continue;
        };
        // Cut at the GBA screen.
        let (x0, x1) = (x.max(0), (x + w).min(SCREEN_W as i32));
        let (y0, y1) = (y.max(0), (y + h).min(SCREEN_H as i32));
        if x0 >= x1 || y0 >= y1 {
            *v = Visibility::Hidden;
            continue;
        }
        sprite.image = image;
        sprite.rect = Some(Rect::new((x0 - x) as f32, (y0 - y) as f32, (x1 - x) as f32, (y1 - y) as f32));
        let z = match *part {
            PanelPart::Panel => Z_PANEL,
            PanelPart::Icon(_) => Z_PANEL + 0.1,
            PanelPart::Cursor => Z_PANEL + 0.2,
        };
        *t = at(x0, y0, x1 - x0, y1 - y0, z);
        *v = Visibility::Inherited;
    }
}

/// On a return to the map 0x0800C45C draws Mario's lower OBJ as a card (and a clear's
/// sub-state 8 its flip): a 16x16 OBJ where his lower half goes.
fn sync_card(
    game: Res<GameRes>,
    art: Option<Res<MapArt>>,
    mut card: Query<(&mut Sprite, &mut Transform, &mut Visibility), (With<MapCard>, Without<MapCrumble>)>,
    mut crumble: Query<(&mut Sprite, &mut Transform, &mut Visibility), With<MapCrumble>>,
) {
    let (Some(art), Some(map)) = (art, &game.0.world_map) else { return };
    let shown = game.0.screen == Screen::Map;
    // 0x0800F6D4: the crumble's OBJ where Mario's lower one goes, its frame's y offset.
    let drawn = map.crumble().filter(|_| shown).and_then(|(c, dy)| Some((art.crumble.get(c as usize)?, dy)));
    for (mut sprite, mut t, mut v) in &mut crumble {
        let Some((image, dy)) = drawn else {
            *v = Visibility::Hidden;
            continue;
        };
        sprite.image = image.clone();
        let (sx, sy) = (map.x as i32 + art.origin.0 - map.scroll_x, map.y as i32 - 0x10 + art.origin.1 + dy);
        *t = at(sx, sy, 16, 16, Z_CRUMBLE);
        *v = Visibility::Inherited;
    }
    let cell = map.card().flatten().filter(|_| shown).and_then(|c| art.card.get(c as usize));
    for (mut sprite, mut t, mut v) in &mut card {
        let Some(image) = cell else {
            *v = Visibility::Hidden;
            continue;
        };
        sprite.image = image.clone();
        let (sx, sy) = (map.x as i32 + art.origin.0 - map.scroll_x, map.y as i32 - 0x10 + art.origin.1);
        *t = at(sx, sy, 16, 16, Z_CARD);
        *v = Visibility::Inherited;
    }
}
