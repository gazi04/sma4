# Changes since `fbf9330`, grouped

The work done on top of `fbf9330` ("Bring Mario in with the world-start stars"), grouped.
Each group lists what it does, the files it touches and how it was checked, and is marked
**committed** (with its commit) once it is in. Asset format changes mean `sma4-extract` must
be re-run (the level magic is now `SMA4LV1A`).

| # | Group | Status |
|---|---|---|
| 1 | Title screen and QUIT | committed, `c35000b` |
| 2 | Spade panel bonus game | committed, `bfb5564` |
| 3 | Mini-fortress sprite sheets | committed, `b90a903` |
| 4 | Hammer Bro | committed, `5beadfe` |
| 5 | Back to the checkpoint after a lost life | committed, `5beadfe` |
| 6 | World 1-5 camera | committed, `fa16957` |
| 7 | World 1-5 sky room background | committed, `c84c6ad` |
| 8 | Extractor emulator | committed, `c35000b`, `825b5d9` |
| 9 | Docs (`docs/`, `CLAUDE.md`, README sections) | committed |
| 10 | Advance Coin (World 1-4) | committed, `30cb187`, fixes `1808892` |
| 11 | Map Toad Houses | committed, `1eb724b` |
| 12 | Spade way in and streak suit | committed, `51ca870` |
| 13 | Item panel (every item, the suits), Warp Whistle, World 9 and its pipes | committed, `203f78d`, `940b0a7`, `4e5f0ca` |
| 14 | King's castle and airship | committed, `2247ac1`, `8a013fc` |
| 15 | Carrying shells | committed, `ccf6a26` |
| 16 | Scroll mode 2 | committed, `8dbcbc9` |
| 17 | Far background (BG3) | committed, `2c96f8c` |
| 18 | Projectiles puff on a star-powered Mario | committed, `816b585` |
| 19 | Larry's and the tally leftovers | committed, `aa82af2`, `0daac2c`, `46cdb25`, `d3d429b`, `69dc174` |
| 20 | World 1-2: 0xF4 camera lock, note blocks, 1-Up, P-switch | committed, `997957c`, `7b59206` |
| 21 | Airship leftovers (barrel, Bills' y, balls vs shells, stomp popup, sky, intro clouds) | committed, `2b09683` |
| 22 | The castle's end: the King, the letter, WORLD 1 CLEAR!, World 2 | committed, `80692bc` |
| 23 | World 1's map at the ROM's view (x 8) | committed, `7a91f91` |
| 24 | The chests' items in their own palettes | committed, `373521c` |
| 25 | Boarding the map's airship after it flew | committed, `bdaa8da` |
| 26 | The return to the map (sub-states 7-0x13) | committed, `344eb1e` |
| 27 | The other sound effects | committed, `c50c40c`, `d5365a1` |
| 28 | A lost suit floats away | committed, `a23400a` |
| 29 | The hammer breaks hammer bricks | committed, `7390d84` |
| 30 | The frog swimming down a sloped pool floor | committed, `a73bb12` |
| 31 | The tail's hit star in every level | committed, `7c3c76f` |
| 32 | The GBA's colours (colour-curve row 1) | committed, `4c17e7f` |
| 33 | The block coin's end: the 100 popup and the sparkle | committed, `950ceed` |
| 34 | The Advance Coin's reward jingle | committed, `8d00708` |
| 35 | The other Advance Coin's reward (type 0xFD) | committed, `6569509` |
| 36 | The star-puff's sound | committed, `f3b46b7` |
| 37 | The frog wading out of a pool | committed, `a73bb12` |
| 38 | A coin knocked out by the tail | committed, `950ceed` |
| 39 | A coin on a bumped brick during a P-switch | committed, `0706349` |
| 40 | The P-switch shakes the screen, pressed by the ROM's foot probes | committed, `1ac60cf` |
| 41 | The map card's flip: its priority checked | committed, `869e532` |
| 42 | A shaken-off Micro-Goomba flies off to a random side | committed, `e466141` |
| 43 | Sound pan and volume by position | committed, `f5f033a` |
| 44 | The item's palette checked: nothing to port | committed, `a6bf66b` |
| 45 | The music box | committed, `2f12340` |
| 46 | Walls: the stop a frame later, and 1-1's push-out | committed, `8e2c739` |
| 47 | World 2's levels extracted; the tilesets' own pre-fill | committed, `7d353be` |
| 48 | World 2-1: the Pile Driver Micro-Goombas | committed, `2c0412e` |
| 49 | World 2-2: the Green Cheep Cheeps | committed, `f997c82` |
| 50 | World 2-1 and 2-3: the Fire Snakes | committed, `d319164` |
| 51 | World 2-4; backgrounds line up in a taller window | committed, `4a446bf` |
| 52 | World 2-5: the Chain Chomp | committed, `e91252d` |
| 53 | The sun's desert: quicksand, the Angry Sun, the whirlwind, falling out | committed, `62c193d` |
| 54 | World 2's fortress: spikes and munchers by tileset class | committed, `7ddabc2` |
| 55 | World 2's crushing-ceiling room: script 1, the player's split, wedged in a block | not committed |

`fbf9330` referenced code that was not committed (`spade`, `title`, `FortressSheet` /
`CHEST_SHEET`); groups 1-3 supplied it, so `HEAD` builds again.

## Features

### 1. Title screen and the game-over menu's QUIT (committed, `c35000b`)
QUIT now fades the screen out (4 off each colour channel every other frame, 8 times) and
goes to the title screen: the curtain, the Mario and Luigi scene, the logo, Koopas walking by,
then "Select a File" and "Select a Mode" into a new game. The title keeps the GBA's video state
as the ROM drives it (VRAM, palette, OAM, scroll, BLDY) and the host draws that.

- New: `sma4-core/src/title.rs`, `sma4-bevy/src/title.rs`, `sma4-extract/src/title.rs`.
- `sma4-assets`: `TitleAsset` (`screens/title.bin`, magic `SMA4TI01`) and the `Cursor` reader.
- `sma4-core/src/screens.rs`: `MenuStage::Quit`, `MenuChoice::Quitted`, `fade()`,
  `Screen::Title` (and `Screen::Spade`, same hunk); `rng.rs`: `set_first` (the title writes
  0x88 to byte 0); `sma4-extract/src/emu.rs`: `Machine::write` (from group 8).
- `sma4-bevy/src/screens.rs`: the black `QuitShade` over the menu; `main.rs`: `--title`.
- Checked frame by frame against the running ROM in mGBA (OAM, palette, scroll, BG maps).

### 2. Spade panel bonus game (committed, `bfb5564`)
Toad's room with its message, then the three picture rows: A stops them, matching rows give
lives, three wins in a row make the bonus rounds. The map's status bar shows meanwhile.

- New: `sma4-core/src/spade.rs`, `sma4-bevy/src/spade.rs`, `sma4-extract/src/spade.rs`.
- `sma4-assets`: `SpadeAsset` / `SlotWin` (`spade/spade.bin`, magic `SMA4SP01`) and the sheet
  paths; `sma4-bevy/src/screens.rs`: the bar on `Screen::Spade`; `main.rs`: `--spade`,
  `--streak <n>`; `sma4-bevy/src/level.rs`: comment on spade spots.
- Checked against the ROM's own routines in Unicorn: 900 games, every streak count and prize.

### 3. Mini-fortress sprite sheets (finishes commit `22afe13`; committed, `b90a903`)
`FortressSheet` and the sheet constants (Podoboo, embers, lava splash, Roto-Disc, Dry Bones,
Boom Boom, ball, sparks, smoke, chest) that the committed fortress rendering already uses.

- `sma4-assets/src/lib.rs`.

### 4. World 1's Hammer Bro (map, battle, fight)
- **Map:** the Hammer Bro stands by the bridge, swaying from side to side. After a lost life it
  walks one or two steps along the paths (random turns, never straight back unless stuck,
  never stopping on panels, Toad Houses or START). Meeting Mario on a path junction starts a
  battle at once.
- **Battle:** arena 0x4E or 0x4F (the level table's entry for that junction). The Hammer Bro
  (type 0x81) walks to and fro, jumps up through the bricks and hops down through them, and
  throws spinning hammers. Once it and its hammers are gone, level effect 7 drops a chest
  holding the map object's item (a Starman). Won: the junction becomes the checkpoint and,
  back on the map, the Bro leaves in a puff of smoke (map sub-states 7 and 8: 14 frames, then
  the puff over Mario's cell shrinking in four steps while Mario and the Bro are hidden).
  Lost: it stays.
- New: `sma4-core/src/map_objects.rs`.
- `sma4-core/src/enemies.rs`: `HAMMER_BRO`, `step_hammer_bro`, `Hammer`, `is_bro` (the Hammer
  Bro shares the Boomerang Bro's box, stomp and knock-out); `lib.rs`: hammers, `battle`,
  effect 7's chest (`chest_effect`); `fortress.rs`: `Chest::at`, `CHEST_DROP_Y`,
  `CHEST_SIDE`; `world_map.rs`: objects, `meeting`, `battle_won`, `object_sprites`, the
  `ObjectsMove` and `Leaving` phases, `puff`; `map_objects.rs`: `sway`, `sprites`' hidden
  slot; `rng.rs`: `bytes()`.
- `sma4-assets`: `hammer_bro_path`, `hammer_path`, `BATTLE_CHEST_SHEET`, `MapObjectsAsset`
  (`map/world1_objects.bin` + `.png`; magic `SMA4MO02` since group 13 added the airship
  routes), `map_puff_path` (`map/puff.png`).
- `sma4-extract`: `worldmap::battle_levels`, `worldmap::extract_map_objects` (and the puff,
  `extract_map_puff`), `screens::draw_oam` honours the vertical flip,
  `objects::extract_hammer_bro`; `main.rs` extracts the arenas and hooks level 0x4E.
- `sma4-bevy`: the Bro and hammers (`enemies.rs`), the battle chest (`fortress.rs`), the map
  sprites and the puff (`worldmap.rs`), `--map-bro <col>,<row>` (`main.rs`).
- Checked in mGBA: the map sway against three RAM dumps, a 64-frame walk after a death (all
  frames identical with the recorded random bytes), a won and a lost battle (the puff's
  frames and OAM after the win, a second walker staying drawn); the fight for 668
  frames (position, speeds and every hammer identical; ground and bricks, 11 throws).
- Tests: `map_objects` (sway, recorded walk, meeting), `world_map`
  (`walking_onto_the_hammer_bro_starts_its_battle`), `lib`
  (`the_hammer_bro_throws_hammers_and_its_chest_comes_once_it_is_gone`), `sma4-assets`
  (`map_objects_round_trip`).

## Fixes

### 5. Mario goes back to the checkpoint after a lost life
After the "WORLD n" panel the ROM slides Mario back to the last cleared spot in 0x20 frames
(map sub-state 3) before the map objects move; the port left him where he died. Recorded in
mGBA: dying in 1-1 sends him back to START. Part of the Hammer Bro work (without it he would
still be standing on the Bro after losing a battle), but it changes every death.

- `sma4-core/src/world_map.rs`: `MapPhase::Return`, `RETURN_FRAMES`; test
  `after_a_lost_life_mario_goes_back_to_the_checkpoint`.

### 6. World 1-5: the camera did not follow Mario back up
Level headers pick one of three vertical scroll modes (0x03003CB2 = header byte 6 bits 5-6).
The port only had mode 0, which keeps the camera at 0xF0 or lower unless Mario flies; 1-5
uses mode 1, which follows freely, so on the hills above the cave Mario was off the top of the
screen.

- `sma4-assets`: `CameraParams::mode` (level magic `SMA4LV18`); `sma4-extract/src/level.rs`
  reads it; `sma4-core/src/camera_zones.rs` follows mode 1 (`level.rs`: default 0).
- Tests: `mode_0_follows_down_and_stays_at_0xf0_and_below`,
  `mode_1_follows_the_player_back_up_past_0xf0`.

### 7. World 1-5's sky room: wrong background
Scene 0x12 (the clouds) has no map in the scene loader; the level init unpacks it from
0x0822123C straight into BG2, so the extractor drew one tile over the whole sky. It also
scrolls at 7/8 down (+0x20).

- `sma4-assets`: `Background::mode` (level magic `SMA4LV19`); `sma4-extract/src/level.rs`
  runs 0x080245F0 for the scene; `sma4-bevy/src/level.rs`: `BackgroundScroll`.
- Checked by playing into the room through the hidden note block in both the port and the ROM;
  all 262144 background pixels match once the colour-curve row is accounted for. Test
  `the_clouds_scroll_at_seven_eighths_down`.

## Tooling

### 8. Extractor emulator (committed)
`Machine::write` (with group 1, `c35000b`) and the PC in emulator errors (`825b5d9`).

### 10. Advance Coin (World 1-4)
The coin quota marker (type 0xCD, with the quota entry 0x1A8): touched like a block, hit from
below it flies to the bottom-left corner and shows the coins still to collect in the level;
with the quota met the collected coin sits there (it falls away if Mario dies). Only appears
once the game counts as beaten (`Game::progress`, `--progress`). `sma4-core/src/advance_coin.rs`
(+ `Spawner`, `Level::solid_cells`, `Game::level_coins` / `coin_quota` / `advance_taken`,
`Player::small_box` made public), `sma4-extract` (`extract_advance_coin`, the new
`objects/advance_coin.png`; re-run it), `sma4-assets` (`ADVANCE_COIN_*`),
`sma4-bevy/src/enemies.rs`, `--progress` in `sma4-bevy`. Checked in mGBA: the contact range
(small / big), the sequence frame by frame (128 frames identical), the quota met, the
counters and the hit flag across an area switch. Notes: `docs/re-notes.md` "Advance Coin".
Then: the map reward (`WorldMap::coin_reward` / `coin_spot` / `house_visited`,
`MapObjects::add` / `has`, `map_objects::WHITE_HOUSE`, `Game::coin_reward` / `white_house` /
`house_toad_kind`, `toad_house::WHITE_HOUSE`; Toad's message 2 extracted, `TOAD_KINDS` 3;
the host loads level 0x106 with level 0x102's list; `--white-house`), the player boxes of
0x080485A4, the sparkle's flip on the coin's own 0x03003CF6, and the hit death
(`Dying::hit`). Checked in mGBA: the house's spawn, sway, OAM, entry and removal.
Toad Houses' end (with group 11): the exit runs the item panel (`ToadHouse::exit_panel`,
`Game::shown_panel`, drawn by `sma4-bevy`'s panel, status bar and fade) and the fade
(`ToadHouse::fade`), the map at frame 328 after B (was 326); the opened chest's cells
change (`Level::set_quiet`). Checked frame by frame in mGBA.

### 11. The map's Toad Houses
A on a map Toad House (tileset 7, level 0x102, chest choice 7 from the enemy word) loads
the three-chest room with Toad's kind-1 message; the chest's item is the ROM's random
mushroom / flower / leaf; the house is done afterwards. `toad_house.rs` (`chest_item`,
`toad_kind`, kinds), `Game::enter_map_house` / `house_choice`, the extractor's level 0x102,
`toad_message_1.bin`, `toad_text_1.png`, `house_items.png` (asset paths take the kind),
Bevy's house loader and `--map-at`. Checked in mGBA (layout, message, item, timing, done
tile); tests: `a_map_toad_house_gives_an_item_and_is_done_after`.

### 12. Spade panel: the way in and the streak's suit
The iris that opens on Toad's room (sub-state 0x23, after 32 black frames) and the map's
spade panel by streak count (spade, heart, club, diamond). `spade.rs` (`Phase::Opening`,
`iris`), Bevy's iris overlay, `map/world1_spade.png` (the map init run per count),
`--streak` without `--spade`. Checked in mGBA (radius per frame, frame 75 / 107, the four
looks).

### 13. Item panel, Warp Whistle, the suits and World 9
L on the map: the panel (open / close slides, cursor, A / B), power-ups, the Starman, and
the Warp Whistle's whirlwind, wave and World 9. New `inventory.rs`, `warp.rs`;
`Game::item_panel` / `warp` / `pending_world` / `enter_world` / `pending_star`; extractor
`extract_item_panel`, World 9's map; Bevy: the panel, the bar's slide, the wave picture,
the whirlwind, the world reload; `--items`, script key `Q` (L). Checked in mGBA (VOFS per
frame, menu tables, whistle timeline, wave samples).
- **Every item:** the panel's checks (0x081324F4) and effects for items 1-12: the Frog,
  Tanooki and Hammer Suits, the cloud (map form 7: past one spot not cleared), the P-Wing
  (map form 8: full P-meter, endless flight), the anchor (and its icon on the airship), the
  hammer (rock -> path). The forms and the hammer hold the map for the item's puff
  (0x03003CB1 = 0x14, recorded). The map Starman now also applies to a level started from
  the map (`Game::play`).
- **New forms in levels:** `Form::Frog / Tanooki / Hammer` with the per-form speed steps;
  the frog's hop and its swimming; the Tanooki's statue; the Hammer Suit's hammer
  (`fire::PlayerFireball::hammer`, hits fire-proof enemies); a suit is lost to a hit.
  Checked against mGBA replays (frog on land, statue, hammer; frog swimming until a sloped
  floor).
- **Maps:** World 9's sign and pipe numbers (`map/world9_overlay.png`); its pipes lead to
  Worlds 2-8 (`Game::enter_world` starts them like a new world; their maps and map objects
  are extracted at their real start spot and view); the map scrolls across
  (`MapPhase::Scroll`); the airship's flight after a death in it
  (`MapPhase::AirshipFlight`, routes in `world{n}_objects.bin`, magic `SMA4MO02`); the
  kind-2 airship is drawn and faces Mario.
- Assets: player sheets for forms 4-6 (new slots `PLAYER_STATUE`, `PLAYER_FROG_*`,
  `PLAYER_FRAMES` 74), `objects/player_hammer.png`, map Mario for map forms 0-9 (with
  their palettes), `map/puff.png` (a second row in palette 1, tile 0x1E), `map/anchor.png`;
  `screens::draw_oam` takes the vertical flip. Re-run `sma4-extract`.
- Tests: the panel's mushroom timeline, a World 9 pipe, the map scroll, the airship's
  flight (with and without the anchor), the hammer against a Buzzy Beetle.

### 14. King's castle and the airship (the end: group 22)
Ported: the castle node leads into the throne room (Toad, the changed King, the message
box, A after 400 frames, the clock hidden), the curtain ("MARIO START!", iris), the intro
(anchor, two cameras, the hull rising), the jump onto the deck, the airship's sky layers
and its guns: diagonal and rotating cannons, cannonballs (hurt, stomp), smoke, Bullet Bill
blasters (Bullet Bill = `Enemy` kind 0x78 drawn as OAM), propellers; in Larry's cabin
the wand (projectile 0x10: falls spinning, bounces, rests), the catch, Mario holding it
up, "LEVEL CLEARED!" and the clock x 200 tally line (Larry's states 3-4), the cabin
flickering away, the sky with its rising clouds fading in and Mario falling out of it
(states 5-7); then the level ends as cleared. Larry Koopa (object 0x0E, states 0-2):
walks, hops, casts three magic rings (projectile 8, aimed with the ROM's 8-bit
accumulator), three stomps or ten fireballs beat him (shell spin and hops between, the
shell's bounce and push, the fireball flash in palette 12), then he spins, flies off the
top and the wand drops. Not yet: the rotating cannon's barrel tiles, lightning, sounds,
the King changed back and the ending, the map airship after a death. Larry:
`sma4-core/src/larry.rs` (`Larry`, `Ring`, `PlayerView`, `Events`), `Game::larry` /
`step_larry` (the wand's entries now go before his), `fortress::OBJECTS` routes type
0x0E, `enemies::projectile_touches` pub(crate); extractor: his flash palette
(`castle/larry_flash.bin`, `sma4_assets::larry_flash_path`, `Machine::r0`), the cabin's
camera x held at 8 (`level.rs`); `ObjBank::render` skips palettes it lacks; Bevy appends
the flash palette to the cabin's bank as palette 16. Checked against five mGBA recordings
(his slot, the rings' slots and their OAM identical every frame; hurts, bounces, pushes
and fireball hits on the same frames); 5 tests. Re-run sma4-extract. The fall: `wand::Cleared` states 5-7,
`Game::level_hidden` / `backdrop`, `obj_front` a count; Bevy hides the level layers and
sets the clear colour (`level.rs`). Checked against mGBA over all 1058 recorded frames
(clouds' OAM, backdrop, flicker). The wand: `sma4-core/src/wand.rs`, `Game::wand` / `wand_clear` / `obj_front` /
`drop_wand`; `Status::bar_clock` (the bar keeps the stopped time during any clock tally:
goal and fortress too); `goal::drain` shared; extractor: Larry's OBJ palette into
`castle/obj_213.bin` (`castle::extract_cabin`), `objects/tally_glyphs.png`
(`sma4_assets::tally_glyphs_path`, `TALLY_*`); Bevy: the tally line and text
(`goal.rs`), OBJ sprites placed relative to the core's camera and in front of the player
when `obj_front` (`castle.rs`), `--wand`. Checked: the fall (260 frames, OAM included)
identical to mGBA, the held wand's position and palette cycle as recorded; the sequence's timing (text 274, line 306, state 5 at 420
frames after the catch) as recorded. New:
`sma4-core/src/castle.rs`, `airship.rs`, `ship.rs`, `obj.rs`; `sma4-bevy/src/castle.rs`;
`sma4-extract/src/castle.rs`; `sma4-assets/src/castle.rs` (`castle/`: castle.bin,
box/text PNGs, obj_XXX.bin OBJ banks, sky PNGs). Changed: player sheets get slot
`PLAYER_HANG` (53 cells), `Player::forced_pose` / `set_frame_sub`, `Game::bg_scroll`,
`Level::shift` used by the intro, scene-0 levels and scene mode 3 in `level.rs`, the
castle no longer left out of `course_levels`; `Enemy::slot` / `Enemy::leaves`, the
spawner's `take_ship`, `Status::clock_hidden`; README section. Re-run sma4-extract. Throne
room checked against mGBA (OAM and counters, 560 frames); the guns against six mGBA
recordings (state and OAM identical every frame). Details and next steps: `docs/re-notes.md`
"King's castle and the airship".

### 15. Carrying shells
B held while touching a resting shell from the side picks it up (state 4): held in front
of Mario (offsets 0x0816943E, swung round while he turns), its timer slower, the Koopa
climbing out at 0; letting go of B kicks it; it knocks out what it touches, itself too.
Mario's carrying, turn and kick poses (the kick pose now shows for every kick). Changed:
`EnemyState::Carried`, `Contact::Grabbed`, `Enemy::hold` / `release` / `woke_stuck`,
`enemies::carried_hits`; `Player::carrying` / `grab` / `hold_turn` / `kick` /
`step_hold`, poses `Hold`, `HoldWag`, `HoldTurn`, `Kick`; `Game::step_carried`; player
sheets get 9 more cells (`PLAYER_HOLD`, `PLAYER_HOLD_WAG`, `PLAYER_HOLD_TURN`,
`PLAYER_KICK`, 62 in all; re-run sma4-extract); Bevy draws a carried shell in front while
turning. Checked in mGBA (offsets, poses, timer, kick); 4 new tests in `lib.rs`.

### 16. Scroll mode 2 (fortress, 1-1's bonus room, Hammer Bro arenas, Toad Houses)
These levels used mode 0's camera path. The ROM's 0x08099A48 keeps the camera in a window
0x20 px tall from player +0x9C (0xF0 or the level's top, 0x080A86B0) and moves it at most 3
px a frame up and 4 down; mode 2 starts the camera at 0x20 or 0xF0 / 0x110 (0x08014F20); the
Toad Houses (0x102, 0x106) hold it at 0x100. 1-1's coin room lost its port-made fixed camera
y (0x080A4D4C only sets x limits): mode 2 now drives it.

- `sma4-core/src/camera_zones.rs`: `CameraZones::new` takes the level id and the player's
  frame y; `rebase`, `window`, `band_limit`; `settle` picks the window for debug starts.
- `sma4-core/src/lib.rs`: passes them; `rebase` at the end of a pipe's way out down and at
  Boom Boom's camera lock; the coin room's fixed y removed from `enter_area`.
- Checked: 0x08099A48 run in Unicorn against `CameraZones` over 86304 cases (camera, player
  y, flying, both windows, a Toad House and not), all equal. Tests
  `mode_2_starts_high_and_stays_in_a_window_0x20_tall_from_the_top`,
  `mode_2_follows_down_4_px_a_frame_and_holds_the_toad_houses`.

### 17. Far background (BG3): World 1-5's cave arches, the fortress, 1-1's clouds
World 1-5's olive arches behind the brown cave were missing, and so were BG3 layers of
other levels: the scene mode's routine (0x081378AC[mode]) unpacks a map into BG3. Modes 2,
9, 0xA and 0xF are extracted and scrolled as the VBlank handler 0x0800092C does; BG3 is
behind BG2 unless the scene loader swapped their priorities (0x080245B4, 1-1's clouds).

- `sma4-assets`: `Background::far` / `FarBackground` (`level_XXX_far.png`, level magic
  `SMA4LV1A`; re-extract).
- `sma4-extract/src/level.rs`: `far_background`, run after the BG2 scene.
- `sma4-bevy/src/level.rs`: `FarArt`, `far_scroll`, `spawn_wrapped` (BG2 drawing moved
  into it); test `the_far_background_scrolls_by_the_scene_mode`.
- Checked in mGBA (the leftover headless driver): BG3 scroll registers in 1-5, 1-1 and the
  fortress equal `far_scroll`; BG3 rendered from VRAM equals the extracted images (shapes
  exactly; colours up to the save's colour-curve row).

### 18. A projectile hitting a star-powered Mario turns into a puff
The port let a fire plant's fireball (and a Bro's hammer or boomerang) fly through a
star-powered Mario. The ROM's 0x0808CAEC turns the projectile's slot into a puff of smoke
(type 0x16, 0x0808CA84) that stays put for 0x17 frames and keeps the slot busy.

- `sma4-core/src/fortress.rs`: `Puff::from_projectile`, `PuffSlot`; `Puff::step` keeps
  the last frame (+0x14 = 0) as 0x0808F568 does.
- `sma4-core/src/lib.rs`: `puff_projectiles`, `puff_slots` (the fire plant's four slots,
  the Bros' numbered ones, the battle chest's wait); test
  `a_projectile_hitting_the_star_turns_into_a_puff_that_holds_its_slot`.
- Drawn with the existing smoke sheet (`sma4-bevy/src/fortress.rs`). Its sound 0x7F is
  played by 0x0808CAEC (group 36).

### 19. Larry's and the tally leftovers
The goal's and the fortress ball's clock tally lines, the wand knocked about by fireballs
and the tail (with its sparkles), the puffs when Larry is beaten or the wand is caught,
Larry's push timer, and the ROM's rule for the cabin's fixed camera.

- `sma4-core/src/goal.rs`: `TallyLine` / `Glyph` moved here from `wand.rs` and given the
  ROM's param (0 goal: row 11, "x 50"; 2 ball: row 8, "x 100"; 4 wand: row 8, "x 200");
  `Goal::line` (the clock kept at the touch); `ClockTally::new` takes the kept clock and
  the param, `ClockTally::text` ("LEVEL CLEARED!" at delay 0x50) / `line`; 4 tests.
- `sma4-core/src/wand.rs`: `Wand::fireball_hit` / `tail_hit` / `sparkle` / `count_down`
  (0x0808E9B0, 0x0808EAA4, 0x0808E930, 0x0809137C), `wand::Sparkle` (effect 6,
  0x08091420), `wand::HitStar` (the tail's hit star, 0x0808C114), the Tanooki statue's
  path (`statue_touch` / `statue_bounce`, `StatueBurst` 0x08088EF4, +0x16 wait); uses
  `goal::TallyLine`; 4 tests.
- `sma4-core/src/ship.rs`: `Smoke::sprites` (shared with the statue's smoke).
- `sma4-core/src/fire.rs`: `PlayerFireball::seen_by_projectiles` / `burst_by_projectile`
  (the ROM's projectiles see fireballs before they move; the port's lead by a frame).
- `sma4-core/src/player.rs`: `statue` (+0x52, not set yet), `push_timer` (+0x70) and `pushed_snap` (0x0809E664's snap to
  the 16 px grid), `tail_hitting_for_projectiles`; test
  `pushed_into_a_wall_the_frame_snaps_to_the_16_px_grid`.
- `sma4-core/src/enemies.rs`: `Enemy::wand_caught` (0x0808CA90), `Enemy::larry_beaten`
  (0x0807214C); test.
- `sma4-core/src/larry.rs`: `PUSH_TIME`.
- `sma4-core/src/lib.rs`: `Game::wand_sparkles` / `hit_star` / `statue_burst` /
  `wand_smoke`, `step_wand_sparkles`, `step_wand_projectile`, the wand's fireball
  and tail tests, the puffs (enemies step on during the clear sequence), the push timer;
  tests `a_fireball_bumps_the_resting_wand_three_frames_after_the_throw`,
  `the_tail_bumps_the_resting_wand_on_the_fourth_frame_of_the_whip`.
- `sma4-bevy/src/goal.rs`: `line_sprites` draws any tally line; the ball's
  "LEVEL CLEARED!" and line.
- `sma4-extract/src/level.rs`: `pinned_camera` (0x08016434's level-data ranges: the boss
  cabins and levels 0x203, 0x21A..0x21E) replaces the cabin's hard-coded camera; output
  unchanged for World 1.
- Checked in mGBA: the goal's line (1-1, row 11, timing), a fireball and a tail bump (frame
  of the hit, then 233 frames of the wand, its sparkles and their OAM identical in a
  temporary replay), the push timer's snap (0x7000 vs 0x6D20), the cabin's camera limits.
- `README.md`, `docs/re-notes.md` (Larry, the wand, the tally line, walls).

### 20. World 1-2: the 0xF4 camera lock, the note blocks' items, the 1-Up and the P-switch
The enemy list's type 0xF4 (the floating pipe near 1-2's start) holds the camera like
0xC8, but only once Mario lands in its box; items from a note block stood on drop out of it
as in the ROM, the Starman included; the star's jump and bounce speeds line up with the ROM.

- `sma4-core/src/camera_zones.rs`: `GROUND_LOCK` (0xF4, 0x08058A04 with player +0x8C bit
  0), the lock kept while held, the bands run twice more on its release (0x080581E8);
  test `a_ground_lock_takes_the_camera_only_on_the_floor_and_keeps_it_in_the_air`.
- `sma4-core/src/blocks.rs`: `Item::spawn` takes the bump direction: stood on, mushroom
  (`ItemPhase::Dropping`), flower and star skip the rise (speed y 0x10), the leaf pops
  down (`ItemPhase::Popping { timer }`, +0x23 = 8); from below items start 1 px up; the
  grace timer +0x24 counts in every phase; the star jumps on the frame its rise ends and
  stores 0xC8 / 0xC0 minus gravity; no wall test without speed across; 4 tests from mGBA
  recordings.
- Checked in mGBA: 1-2's star block stood on and hit from below, the leaf block with small
  and big Mario, the 0xF4 camera (port identical frame for frame once aligned); the hidden
  block at (76, 13) is a 1-Up, and 1-2 has no orange note block.
- World 1-2's invisible 1-Up block and P-switch brick: `blocks.rs` behaviours 9 / 10
  (`HitOutcome::Hidden` / `Switch`, `ONE_UP`, `PSWITCH`), `Game::hidden_used` (kept
  through area changes, put back used), `Game::pswitch` / `step_pswitch`, `Level::seen` /
  `set_pswitch` (coins and bricks swapped for collision, coins, block hits and drawing);
  the 1-Up touch gives a 1-UP popup; `sma4-extract/src/objects.rs`: `objects/one_up.png`
  (`sma4_assets::one_up_path`, re-run `sma4-extract`); Bevy draws it and the swapped tiles;
  3 tests. Checked in mGBA (the 1-Up's motion and life, the switch's tiles and timer).
- `README.md`, `docs/re-notes.md` (note blocks, items, camera triggers, 1-2's other blocks).

### 21. Airship leftovers
The rotating cannon's barrel turns (tile change 0x15, 0x08028174); Bullet Bills ride the
autoscroll's y step (0x080542D4); cannonballs meet carried and sliding Koopa shells
(0x0808E3A4 / 0x0808E228); a stomped ball's popup sits 6 px above it (0x0808C850); the
deck's sky: BG2 in per-line bands (HBlank 0x080262E8, table 0x080263C0), lightning
(0x08008C5C, the first flash darkens the sky), front clouds speeding up with the
autoscroll (0x080925B4, 0x080008C8) and alpha-blended (BLDALPHA 0x090A); the intro's clouds
(scene mode 8, 0x08025E88, x camera / 8, blended over BG2).

- New: `sma4-core/src/sky.rs` (`Sky`, 3 tests).
- Sounds: `Game::sounds` (ROM ids started this frame: 0x8A shot, 0x7E stomp, 0x7F + chain
  shell hit, 0x18 thunder); `sma4-extract/src/sound.rs` renders them with the ROM's own
  driver (`sounds/se_XX.bin`, `sma4_assets::sound`, round-trip test); `sma4-bevy/src/
  audio.rs` plays them (custom `Decodable`, one per driver slot); `input.rs` queues the
  ids of every core frame. Re-run `sma4-extract`.
- The grab block (object 0x5C; not in World 1): `enemies::GRAB_BLOCK`,
  `Enemy::grab_block`, `Game::try_grab_block` / `shatter_grab_blocks`,
  `blocks::GRAB_BLOCK_TILE`; drawn from metatile 0x32 (`sma4-bevy/src/level.rs`); tests
  `b_pulls_out_a_grab_block_that_puffs_away_when_held_too_long`,
  `a_thrown_grab_block_breaks_on_a_wall`, and the cannonball test. Test
  `the_decks_lightning_reports_its_thunder`. A ball meeting a sliding shell shows the
  tail's hit star (`wand::HitStar`, `HIT_STAR_TIME` pub).
- `sma4-core/src/ship.rs`: `Ship::turn` / `turn_barrel`, `Ship::hit_shells`; 2 tests.
- `sma4-core/src/lib.rs`: `Game::sky` (deck start kind 7), the barrel, the Bills' y
  carry, the ball/shell hits, `Status::ball_popup`; test
  `a_bullet_bill_rides_the_autoscrolls_y_step`. `autoscroll.rs`: `Autoscroll::stepped`.
  `status.rs`: `ball_popup` (test). `enemies.rs`: `overlaps_box` pub(crate).
- `sma4-assets/src/castle.rs`: `sky_flash_path`, `SKY_FLASH_STEPS`, `intro_clouds_path`,
  `INTRO_CLOUDS_Y`; `sky_front.png` now pre-mixed for blending.
- `sma4-extract/src/castle.rs`: the sky per lightning step, `blend_front`, `render_map`,
  the intro's clouds. Re-run `sma4-extract`.
- `sma4-bevy/src/castle.rs`: BG2 in strips by band, the lightning look, front x from the
  core, the intro's clouds.
- Checked in mGBA: the barrel's VRAM diff (16 BG entries), the Bill's y against the
  camera's steps, the sky's table, counters, palette steps and BG control registers in
  the intro and on the deck. The ball/shell hits are from the decompile only.

### 22. The castle's end: the King changed back, the letter, WORLD 1 CLEAR!, World 2
After Mario falls out of the sky the screen fades out and the throne room loads again with
the King changed back (`ending::Restored`: the wand thrown back, Toad's hops, Mario dropping
in, the 10-row box and the King's message), then the Princess's letter (her jewel, item 8,
into the inventory, 0x08029C14), its fade (sub-state 0x22), "WORLD 1 CLEAR!" with the save
prompt, and World 2's map with its "WORLD 2" panel.

- `sma4-core/src/lib.rs`: `Game::ending` / `ending_data`, `step_ending` (`Leaving`: the
  darkness and `pending_level` 0x1C5; `Throne`: the scene, the player placed and posed,
  the letter event), `step_ending_screen` (`Screen::Ending`: letter, closing, save screen,
  then `status.world` + 1 and `pending_world`), `player_hidden`, `map_bar_shown`;
  `enter_level` builds `Restored` instead of `Throne` while the end runs (camera (0, 0x20),
  `level.shift` for the BGs at 0x108); `set_time_limit` hides the clock there too.
  `step_wand_clear` hands over to the end (falls back to the map without the assets).
  Test `the_castle_end_brings_back_the_throne_room_then_the_letter_and_the_save_screen`.
- `sma4-core/src/ending.rs`: `Ending::Closing` keeps the letter's video and fades its
  palette (`fade_palette`, `Ending::close`, 0x0800373C); `Restored::mario_falling`.
- `sma4-core/src/screens.rs`: `Screen::Ending`. `player.rs`: `Pose::EndFall` / `EndStand`.
- `sma4-assets`: `PLAYER_END_FALL` / `PLAYER_END_STAND`, `PLAYER_FRAMES` 76.
- `sma4-extract`: the two poses (0x0813F9DF / F9E7) in the player sheets (`objects.rs`);
  the restored room's messages by form (0x0813F6A8) in `castle/castle.bin` (`castle.rs`).
  Re-run `sma4-extract`.
- `sma4-bevy`: `castle.rs` loads `EndingAsset`, draws the restored box and its text, and
  the darkness (`sync_shade`); `title.rs` draws `Ending::video` with the title's renderer;
  `screens.rs` / `hud.rs` show the map's bar in both throne rooms and on the save screen
  (also the first visit's room, as the ROM does); `player.rs` hides the player while
  `player_hidden`; `--ending` (`main.rs`, `level.rs`).
- Checked against an mGBA run of the same sequence (screenshots of every screen; timings in
  `docs/re-notes.md` "After the castle").

### 23. World 1's map at the ROM's view (x 8)
The port drew World 1's map 8 px right of the ROM (view x 0 instead of the new-game view
x 8, 0x08039C30). `sma4-extract/src/worldmap.rs` now runs World 1's map init from x 8 as for
the other worlds: its origin is (-8, -9), all 38400 px as the ROM's view. Nothing else
changes: everything on the map is placed from the origin. Re-run `sma4-extract`. Checked
against an mGBA screenshot.

### 24. The chests' items in their own palettes
The battle chest's Starman was drawn in the chest's palette (1), so it looked pale orange;
an opened chest takes its item's palette (0x08069C54: +0x21 = 0x0816F0A8[item]). The
extractor now sets it (`chest_item` in `sma4-extract/src/objects.rs`): the Starman is
yellow (palette 0, as mGBA shows it), and the fortress chest's Warp Whistle uses its
palette 3. Re-run `sma4-extract`.

### 25. Boarding the map's airship after it flew
Walking onto the waiting airship (map object kind 2) closes the iris and starts the
world's airship level directly (0x08009CC4: 0x0813AF50 / AF70[world], tileset 10; World 1:
0x205, list 0xEF), Mario thrown up onto the deck as from the intro.

- `sma4-core/src/world_map.rs`: `AIRSHIP_LEVELS`, `AIRSHIP_TILESET`, the boarding branch in
  `WorldMap::step`; test `walking_onto_the_flown_airship_boards_it_after_the_iris`.
- `sma4-core/src/lib.rs`: `start_landing` (from `enter_area`, now also `play` for a kind-7
  level).
- `sma4-bevy`: `--map-airship <col>,<row>` (`worldmap::MapAirship`).
- Checked in mGBA (the airship poked onto a cell, boarded: the iris, level 0x205, the throw,
  the clock running from 300) and in the port by screenshots.

### 26. The return to the map (sub-states 7-0x13)
Back on the map after a clear, a Toad House, the spade game, a won battle or a lost life,
the ROM takes input only after its return sequence; the port now plays it: Mario shown as
the "M" card on his spot (flipping over a cleared panel), the panel turning cleared, the
map objects' move (now after a clear too), the status bar sliding up into view, a pause,
then input (147 frames after a clear in World 1 with the Hammer Bro, 93 after a battle).

- `sma4-core/src/world_map.rs`: `MapPhase::Cleared` / `BarRise` / `Settle`,
  `Arrival::Landed` (the whistle's landing), `card`, `bar_lowered`, `clear_here_later`
  (`clear_here` now built on it); timing constants from mGBA; tests (the clear's timeline,
  the battle and the lost life carried on to input). `map_objects.rs`: `start_move` zeroes
  empty slots' counters.
- `sma4-core/src/lib.rs`: clears, houses and the spade game use `clear_here_later`; the
  whistle lands with `Arrival::Landed`; tests step through the return.
- `sma4-extract/src/worldmap.rs`: `map/card.png` (`extract_map_card`: the card, the
  flip's two tiles), `sma4_assets::map_card_path`. Re-run `sma4-extract`.
- `sma4-bevy`: `worldmap.rs` draws the card (`sync_card`), `screens.rs` moves the map's
  bar down by `bar_lowered` (cut at the GBA screen's bottom).
- Checked: recorded in mGBA (a 1-1 clear, a won battle, a lost life: sub-states, BG0 VOFS,
  OAM 69 / 59 per frame), the port's screenshots after a clear.

### 27. The other sound effects
Every effect the game starts now plays, rendered from the ROM: the extractor synthesizes
the PSG channels next to the PCM it already took from the driver, and the core reports the
ids at the ROM's call sites.

- `sma4-extract`: `psg.rs` (the four channels from the registers after each driver
  frame), `sound.rs` mixes them with the PCM into 16-bit samples, every id 0x0B-0x90.
  Re-run `sma4-extract`.
- `sma4-assets/src/sound.rs`: format `SMA4SE02` (i16 samples, `SOUND_FULL`), `sound_ids`.
- `sma4-core/src/sound.rs` (new): the ids with their routines, `Sounds` (a per-frame set);
  `Game::step` gathers the sets of the player, the status, the map and the scenes (throne
  rooms, letter, save prompt, Toad House, spade game, title, game-over menu, goal and
  tallies, Larry, the wand) into `Game::sounds`. Call sites in `player.rs`, `status.rs`,
  `world_map.rs`, `inventory.rs`, `lib.rs`, `castle.rs`, `ending.rs`, `toad_house.rs`,
  `spade.rs`, `title.rs`, `screens.rs`, `goal.rs`, `wand.rs`, `larry.rs`, `fortress.rs`,
  `enemies.rs`. Test `the_game_reports_the_sounds_it_starts`.
- `sma4-bevy/src/audio.rs`: loads every effect, 16-bit samples.
- Checked: the jump against mGBA's audio (see `docs/re-notes.md`, "Sound effects").

### 28. A lost suit floats away (committed, `a23400a`)
A hit out of the Frog, Tanooki or Hammer Suit now shows the ROM's effect (0x0804A420): a white
outline of the suit rises from Mario's position and drifts right until it leaves the screen.

- `sma4-core/src/suit_loss.rs` (new): `SuitLoss` (projectile type 9, handler 0x0808DD7C,
  motion 0x0808D0E4, freed off the screen by 0x0808FB08); `Game::suit_losses`, added by
  `Game::hurt`, stepped after the Micro-Goombas, cleared on entering a level. Tests
  `the_lost_suit_rises_and_falls_like_the_rom` (mGBA positions), `a_lost_suit_floats_away`.
- `sma4-assets`: `suit_loss_path` (`objects/suit_loss.png`, 3 cells of 16 px).
- `sma4-extract/src/objects.rs`: `extract_suit_loss` runs the handler paused (0xBD1).
  Re-run `sma4-extract`.
- `sma4-bevy/src/enemies.rs`: `SuitLossArt`, drawn behind the player.
- Checked in mGBA: a Tanooki hit in World 1-1, slot and OAM for 40 frames; the sheet's
  Tanooki cell matches the screenshot pixel for pixel.

### 29. The hammer breaks hammer bricks (committed, `7390d84`)
The Hammer Suit's hammer now breaks the high-layer brick only it can break (metatile 0x134,
code 0x0F; solid to everything else) and bursts, as 0x080785B0 does. None is in World 1.

- `sma4-core/src/fire.rs`: `HAMMER_BRICK`, `HAMMER_BRICK_BROKEN`, the probe at (x + 4,
  y + 8) in the hammer's step, `FireStep::Smashed`. `lib.rs`: the cell becomes 0x80 and
  `BrickDebris::hammer` (`blocks.rs`) starts at the probe point in palette 3; no sound.
- `sma4-assets` / `sma4-extract`: `brick_debris.png` now has a second cell in palette 3
  (`BRICK_DEBRIS_HAMMER`). Re-run `sma4-extract` (an old one-cell sheet still works).
- `sma4-bevy/src/level.rs`: debris drawn from its cell.
- Tests: `the_hammer_breaks_a_hammer_brick_and_bursts`, `a_hammer_breaks_a_hammer_brick`,
  `a_hammer_bricks_pieces_start_at_the_probe_in_their_own_palette`. Checked in mGBA with a
  poked brick in 1-1.

### 30. The frog swimming down a sloped pool floor
Swimming Down (and across) along a sloped pool floor, the frog now leaves the water when the
slope lifts his head out of it, on the ROM's frame, instead of staying in the water and
stepping on up the slope a frame longer.

- `sma4-core/src/player.rs`: `frog_swim` clears the ground flag only for a rise (0x08096588
  writes only the speed bytes). Test `a_frog_swimming_down_along_the_floor_stays_on_the_ground`.
- Checked: 15 mGBA recordings in World 1-5's two sloped pools (Right, Left, Up / Down / A
  combinations), replayed through `Player::step`: identical in the water but for the
  accepted Up + A leap frame.

### 31. The tail's hit star in every level (committed, `7c3c76f`)
Whipping an enemy with the raccoon or Tanooki tail now flashes the hit star by the tail in
any level, not only in the airship's cabin (0x080496B8 -> 0x0808C114).

- `sma4-core/src/lib.rs`: each object tail hit sets `Game::hit_star` (`wand::HitStar::at_tail`).
  Where no scene rebuilds `obj_sprites` each frame (`Game::owns_obj_sprites`: the deck,
  Larry, the wand, the castle's rooms and end), `step_wand` starts the list afresh, so the
  star's entries do not pile up. Test `tail_whip_knocks_out_goombas_and_flips_koopas`
  checks its 10 frames and the empty list after.
- `sma4-extract/src/main.rs`: an OBJ bank (`castle/obj_XXX.bin`, `sma4_assets::ObjBank`)
  for every level as it loads (the castle rooms still write theirs after their set-up);
  no level format change. Re-run `sma4-extract`.
- `sma4-bevy/src/castle.rs`: the OAM layer draws from any level's bank (warning text).
- Checked in mGBA (1-1, raccoon, Goomba): position, tile, palettes, flips and 10 frames.

### 32. The GBA's colours (colour-curve row 1)
Every palette now goes through the colour curve's second row, as on a GBA: the levels, the
map, the sprites, the title and the castle's sky are a little brighter than before
(0x08007B5C with 0x0300378B = 2, set by the intro's 0x080ADF48 unless a Game Boy Player is
found).

- `sma4-extract/src/emu.rs`: `COLOUR_SETTING` (0x0300378B = 2) written on `Machine::new`
  and after every `clear_ram`. Re-run `sma4-extract` (no format change, every picture's
  colours change).
- `sma4-core/src/title.rs`: `CURVE_ROW` = 1 for its own palette conversion.
- `sma4-core/src/wand.rs`: `SKY_COLOUR` = 0x7EED through row 1 (0x7F30), the backdrop's
  fade target after Larry.
- Checked in mGBA: 0x0300378B is 0 only on the language select, 2 from the intro on; the
  extracted World 1 map, 1-1 and small Mario use only colours found in mGBA's palette RAM
  (before: 5 / 42, 12 / 92, 2 / 14); the title's OBJ palettes match row 1 in all 80.

### 33. The block coin's end: the 100 popup and the sparkle
A coin knocked out of a block now ends as in the ROM: two frames sooner, and where it stops
a sparkle bursts into a ring of dots for 16 frames while the "100" rises from the coin's
place (not 4 px right and below it). The coin starts from the head's height at the hit
(a fast jump pushes the head a few pixels into the block), so it pops out lower than before.

- `sma4-core/src/blocks.rs`: `CoinPop` ends on the ROM's condition (0x0808A974), keeps
  its slot for the follow-up (`follow_up`, `follow_up_sprite`, 0x0808A6DC, tiles
  0x081709C6), frees it off the screen's left; `new(tx, probe_y)` / `at_block`;
  `popup_at` (0x080934B4). Tests updated / added.
- `sma4-core/src/player.rs`: `head_probe_y`, the head's line at a head hit.
- `sma4-core/src/status.rs`: `popup_at`, `ScorePopup::fresh` (no update on the frame it
  is made: 49 frames as in mGBA).
- `sma4-core/src/lib.rs`: `step_coin_pops` (both the level's and the course clear's step);
  `block_outcome` takes the probe y; `step_wand` adds the follow-ups to `obj_sprites`.
- `sma4-bevy/src/level.rs`: draws only spinning coins.
- Checked: 0x0808A974 run frame by frame in Unicorn (positions, speeds, OAM entries, the
  popup slot), and in mGBA (1-1, small Mario jumping under the block at column 11): start
  y, spin, popup position and life, follow-up OAM and timing as the port's.

### 34. The Advance Coin's reward jingle (committed, `8d00708`)
When the 44 coins of World 1-4 put the white Toad House on the map, it now appears with
the ROM's jingle (sound 9, 0x08032CF4), on the frame the map's sub-state 0x0A runs.

- `sma4-assets/src/sound.rs`: `JINGLES` (9) joins `sound_ids`, so the extractor renders
  `sounds/se_09.bin` and the game loads it. Re-run `sma4-extract`.
- `sma4-core/src/sound.rs`: `COIN_REWARD`. `sma4-core/src/world_map.rs`: `coin_reward`
  marks the jingle, `MapPhase::Cleared` plays it at `REWARD_AT`; test
  `a_met_coin_quota_leaves_the_white_house_on_the_old_checkpoint` checks the frame.
- Checked in mGBA: sound slot 0 (0x030000A0) holds 9 from the frame sub-state 0x0A runs.

### 35. The other Advance Coin's reward (type 0xFD) (committed, `6569509`)
The Advance Coin's variant that carries its own coin quota (type 0xFD, used outside World
1) now spawns and, once its quota is met, rewards as in the ROM: a picture zooms in and
rises from the corner, three lives are given, and it ends in a sparkle.

- `sma4-core/src/advance_coin.rs`: `COIN_LIVES`, `own_quota` (the record's first extra
  byte, 0x0804B5F4), `Phase::Reward`, the reward timer +0x24 (0x080772A4 sets 0x48),
  `give` / `reward_sprite` (0x0807742C / 0x08076DF4); `Context::frame`; `Step::lives` /
  `sparkle`. Test against a Unicorn run of the ROM's routines.
- `sma4-core/src/obj.rs`: `ObjSprite::scale` (affine pa = pd); `sma4-bevy/src/castle.rs`
  draws it scaled about the centre.
- `sma4-core/src/wand.rs`: `Sparkle::at` (effect 6). `sma4-core/src/enemies.rs`: the
  spawner takes 0xFD too. `sma4-core/src/lib.rs`: quota, lives, sparkle, removal.

### 36. The star-puff's sound (committed, `f3b46b7`)
A fireball, hammer or boomerang turning into a puff on a star-powered Mario now plays its
sound (0x7F), which 0x0808CAEC starts just before 0x0808CA84 makes the puff.

- `sma4-core/src/lib.rs`: `puff_projectiles` pushes `sound::KICK` once per new puff;
  test `a_projectile_hitting_the_star_turns_into_a_puff_that_holds_its_slot` checks it.
- `sma4-core/src/sound.rs`: `KICK`'s comment names the call site. No re-extract
  (`se_7F.bin` is already there).

### 37. The frog wading out of a pool
Hopping out of a pool up its slope, the frog now speeds up as in the ROM while his feet are
still in the water: to 0x18, 0x28 with B and 0x38 at P-speed, instead of the 0x10 every
other form wades at.

- `sma4-core/src/player.rs`: `FROG_WADE_MAX` (0x08172C82 / 84 / 86), used by `horizontal`
  for a wading frog on the ground. Test `wading_tops_out_at_0x10_but_the_frog_at_his_own_tops`.
- `sma4-core/src/level.rs`: `test_shallows` (one row of shallow water) for it.
- Checked: three mGBA recordings in World 1-5's V-shaped pool (out to the right with Right,
  Right + B; out to the left), replayed through `Player::step`: the right-hand ones
  identical; the left-hand one leaves the small gaps listed in "Known gaps".

### 38. A coin knocked out by the tail
A coin the raccoon's tail knocks out of a block now starts level with the top of Mario's
frame, as in the ROM, instead of from the block's top (8 px higher when he stands beside
it). A kicked shell's coin keeps starting from the block's top, which is the ROM's too.

- `sma4-core/src/player.rs`: `TAIL_PROBE_DY`, `Player::tail_probe_y` (0x08099FB8 keeps the
  probe line unaligned).
- `sma4-core/src/lib.rs`: the block hits carry their probe line (head, tail, none for the
  feet); the shell's call site names 0x08042FF0. Test
  `a_tail_hit_coin_starts_from_the_tail_probe_line`.
- `sma4-core/src/blocks.rs`: `CoinPop::at_block` documented as the shell's.
- Checked in mGBA: World 1-3's coin block at (33, 24) hit by the tail from the ground: the
  coin's y from its first frame on and its frame identical to the port's. Not checked: a
  tail hit in mid-air (the block sits in a one-row tunnel).

### 39. A coin on a bumped brick during a P-switch
A coin sitting on a brick was already knocked out when the brick was hit. While a P-switch
runs, the port now looks, as the ROM does, for the brick that is showing as a coin above
the hit cell, and no longer knocks off a real coin that is showing as a brick.

- `sma4-core/src/blocks.rs`: `PSWITCH_COIN` (0x67) for 0x080A03E0's test while
  `Level::pswitch` is on. Test
  `a_bumped_brick_knocks_off_the_coin_on_it_as_it_looks_with_a_p_switch` (also the small
  player's bump).
- Checked in mGBA (no brick in World 1 carries a coin, so one was poked onto 1-1's brick
  pile): the tail breaking it gives the coin, its pop and its count on the ROM's frame,
  identical to the port's.

### 40. The P-switch shakes the screen, pressed by the ROM's foot probes
Landing on a P-switch now shakes the level and the sprites for 16 frames as in the ROM, and
which part of Mario's feet presses it follows the ROM's probe test: the middle of his feet
in levels with slopes (1-2), either foot in flat levels (1-1).

- `sma4-core/src/lib.rs`: `step_pswitch` probes (8, 0x20) with slopes or (4, 0x20) /
  (11, 0x20) without (0x08172BE3's test); `step_shake` (0x08095790, table 0x08172C2C),
  `Game::shake_y`, `SHAKE_PSWITCH`, `SHAKE_STEPS`. Test
  `the_p_switch_is_pressed_by_the_feet_probes_and_shakes_the_screen`.
- `sma4-core/src/camera_zones.rs`: `CameraZones::bottom` (+0xCA).
- `sma4-bevy/src/player.rs`: the camera moves by `shake_y`; `sma4-bevy/src/level.rs`: the
  far layers keep the unshaken scroll (scene 0x12's clouds shake with BG1).
- Checked in mGBA (switches poked in 1-1 and 1-2, dropped onto from a range of x): the
  press's x range and frame and the shake's offsets, identical to the port's.

### 41. The map card's flip: its priority checked
The ROM draws a clear's card flip at OBJ priority 3, which re-notes listed as not ported.
Recorded in mGBA during a real World 1-1 clear: on World 1's map nothing is drawn over a
priority-3 OBJ there (BG3 is blank, the bar is lowered) and the flip's OAM index puts it
over the map objects, so the port's layering already matched; it is now spelled out.

- `sma4-bevy/src/worldmap.rs`: `Z_CARD` (the card and its flip), with the ROM's layer
  order.
- `docs/re-notes.md`: the registers and OAM read in mGBA.

### 42. A shaken-off Micro-Goomba flies off to a random side
The side was alternating; the ROM picks it from the random byte of the Micro-Goomba's
projectile slot.

- `sma4-core/src/enemies.rs`: `MicroGoomba::slot` / `rand`, `shake_off` from `rand & 0x80`
  (0x0808D910). Test `a_micro_goomba_is_shaken_off_to_the_side_its_slots_random_byte_picks`.
- `sma4-core/src/lib.rs`: a dropped Micro-Goomba takes the highest free projectile slot
  (0x0808C8FC, now also counted for the Bros' hammers and boomerangs); its `rand` is set
  from `Rng::byte(slot)` each frame.
- Checked in mGBA: 23 shake-offs in four slots, the side always from that slot's byte.

### 43. Sound pan and volume by position
Effects played centred at full volume; the ROM pans and fades each positioned one from
the screen x its routine writes to 0x03002D7C (`docs/re-notes.md`, "Sound pan and volume by
position").

- `sma4-core/src/sound.rs`: `pan` (0x080E7C80), `volume` (0x080E7CDC), `SoundX` (`At`,
  `Inherit`, `Null`), `SoundStart`, `MENU_X`; `Sounds` keeps call order and positions in a
  fixed array (the parts holding one stay `Copy`), `SoundLog` for `Game::sounds` (derefs to
  the ids). Tests for the bounds, a second start, inheriting.
- `sma4-core/src/lib.rs`: `Game::sound_starts`, `sound_x` (0x03002D7C, kept across
  frames); the player's sounds from his screen x; each level, fortress, Larry, wand and
  airship site from the x its routine writes. Test
  `sounds_start_from_the_screen_x_their_routine_writes`.
- `sma4-core/src/world_map.rs`, `title.rs`, `status.rs`, `ending.rs`, `enemies.rs`,
  `ship.rs` (`ShellHits::sounds`, `Ship::fired` now carry x), `advance_coin.rs`
  (`sound_x`): their sites.
- `sma4-assets/src/sound.rs`: `SMA4SE04` (flags, PCM / PSG apart, the PCM at pan 0x2A,
  the off-screen gains), `SoundAsset::mix` / `gain`. Re-run `sma4-extract`.
- `sma4-extract/src/sound.rs`: two renderings per effect (`render_at`); a positioned one is
  started again off the screen at volumes 0x10..0x70 on either side and its gain per
  speaker measured against the full-volume rendering (`measure_gain`, pan and volume from
  the ROM's 0x080E7C80 / 0x080E7CDC); the effects render on all cores.
- `sma4-bevy/src/audio.rs`, `input.rs`: plays `Game::sound_starts` through `mix`; a silent
  start still stops its slot's sound.
- Checked in Unicorn (a temporary test, removed): `pan` / `volume` against the ROM's for
  every x in -0x400..0x400; `mix` against the driver at ten positions for all 96
  positioned effects; off the screen, between the knots (volumes 0x08, 0x28, 0x48, 0x68 on
  both sides, 768 starts), the loudness against the driver's went from median 1.02 / 90th
  percentile 1.26 / worst 6.4 with the linear scale to 0.99 / 1.07 / 1.75, the error
  from 0.07 / 0.43 / 6.3 to 0.06 / 0.29 / 1.4.

### 44. The item's palette checked: nothing to port
The item panel's "palette flash", listed as not ported, is not a flash: using a form item
loads OBJ palette 7 with the palette the new form already has (0x080062BC's rows of
0x0821E380 are the very palettes 0x0809FB54 and 0x0800B4F0 load), on the frame the form
changes. Mario's map sprite already shows it, so there is no code to add.

- `docs/re-notes.md` (item panel): the table 0x0813AD00, the rows it points at, why it is
  invisible for Mario (Luigi's rows and item 14 differ).
- `README.md`, this file's "Known gaps": no longer listed.
- Checked: the ROM's table and palettes read directly, the `ldrh` indexing in the
  disassembly of 0x080062BC.

### 45. The music box
The music box (item 13) can be used from the item panel: the world's Hammer Bros lie down
where they stand, stop swaying, stay put after a lost life and can't be met, until Mario
has come back from two levels (a map Toad House's visit doesn't count). It is refused
while they sleep and in World 9. Its music is not played. World 1 gives no music box
(`--items d` to try it). Items 14 and 15 stay refused: only the e-Reader gives them.

- `sma4-core/src/inventory.rs`: `MUSIC_BOX`, `Used::MusicBox`, `Checks::music_box`
  (0x08006DC4). Test `the_music_box_is_refused_while_the_walkers_sleep`.
- `sma4-core/src/map_objects.rs`: `MapObjects::asleep` (0x08031558: no sway but kinds
  9-12, no step in sub-state 0x0C; 0x08031DDC: frame 0, no meeting but kinds 2 / 9-15).
  Tests `asleep_a_walker_neither_sways_nor_meets_mario`,
  `asleep_a_walker_does_not_move_after_a_lost_life`.
- `sma4-core/src/world_map.rs`: no walking sound while asleep.
- `sma4-core/src/lib.rs`: `Game::music_box` (0x03002D50), `exit_kind` /
  `level_exit_kind` (player +0x105 & 0xC0 from 0x08014F20), `music_box_countdown`
  (0x080270B8) at each way back (cleared level, lost life, fortress / battle, Toad House,
  spade game), synced to the map in `to_map` / `enter_world`; cleared by a new game. Test
  `the_music_box_puts_the_walkers_to_sleep_for_two_ways_back`.
- `docs/re-notes.md` (item panel), `README.md` (item panel).
- Checked in mGBA: the box used on World 1's map (the Bro frozen at x 0xA1 in its lying
  pose, 0x03002D50 = 2), then two lives lost in 1-1 (2 -> 1 with no move, 1 -> 0 and the
  Bro walks); the port's screenshot shows the same pose. Not checked: the Toad House and
  spade exits (from the decompile).

### 46. Walls: the stop a frame later, and 1-1's push-out
Walking or running into a wall, Mario now stops as in the ROM: the speed holds at 0 a
frame after the push, then runs up again, so held against a pipe he edges in and is pushed
back 1 px a frame in the ROM's rhythm. In levels without slopes (World 1-1) he used to stop
flush against the wall and, going left, stayed stuck at speed 0; he now overlaps it by a
pixel or two like in the ROM. The frog's leftovers out of 1-5's pool (1 px blips, a -0x19
speed downhill) no longer show in fresh mGBA replays.

- `sma4-core/src/player.rs`: `wall_push` / `wall_stop` (the stop lands on the next frame's
  speed, after its update), `stopped_from` (the side probe reads the speed before the
  stop), `wall_probe` / `push_out` shared by the slope pass and the new `side_walls` (flat
  levels, after the y move: offsets 0x08172D77, push table 0x08172DDD); `move_x` no longer
  snaps to the wall's tile (`pushed_snap` gone). Tests `wall_stops_player` and
  `pushed_into_a_wall_the_frame_snaps_to_the_16_px_grid` updated to the ROM's numbers.
- `docs/re-notes.md` (walls, frog in water).
- Checked in mGBA, frame by frame: 1-5's pipe (small, big, frog), 24 frog runs out of the
  pool, and 1-1's first pipe (small and big from both sides, big running with B): identical
  apart from enemy hits at other frames (savestate vs fresh level) and the known one-frame
  lead on a hop.

### 47. World 2's levels extracted; the tilesets' own pre-fill
World 2's levels are now extracted with World 1's and load in the game: its course levels,
the pipe areas behind them, the fortress, the pyramid, the pipeways, the castle's throne
room, airship and cabin, and the Hammer Bro arena with both of its enemy lists. The desert
levels have their sand floor (before, Mario fell through it at once). Levels are drawn
from the ROM's own per-tileset setup, which also removes pillar columns 1-4 and 1-6 showed
but the ROM does not have, and gives the Toad Houses, the throne room's floor rows, the sky
rooms and the airship the background metatiles their setups lay down. Most of World 2's
enemies are not ported yet (`docs/world2.md`).

- `sma4-extract/src/main.rs`: World 1's and World 2's course and battle levels by default
  (`EXTRACTED_WORLDS`); a level listed again with another enemy list writes only that list.
- `sma4-extract/src/worldmap.rs`: `course_levels` / `battle_levels` keep one entry per
  (level, enemy list).
- `sma4-extract/src/level.rs`: sky fill, then the tileset's setup (0x081361B4[tileset],
  `TILESET_SETUPS`) with its 0x08014F20 call skipped.
- `sma4-extract/src/emu.rs`: `Machine::call_skipping` (a routine run with one callee
  stubbed to `bx lr`).
- `sma4-assets/src/lib.rs`: `LevelAsset::enemy_list_path` / `write_enemy_list` /
  `read_enemy_list` (`level_XXX_list_YYY.bin`, magic `SMA4EL01`); the level format is
  unchanged.
- `sma4-bevy/src/level.rs`: a map spot entered with another list takes that list's file.
- `sma4-bevy/src/main.rs`, `worldmap.rs`: `--world <1-9>` starts on that world's map.
- `sma4-core/src/camera_zones.rs`: the debug start's camera checks the lowest y first,
  then the top, as the follow does (0x080996F0); level 0x180's top (0x1AF) lies below its
  lowest camera y and panicked `clamp`.
- `docs/re-notes.md` ("Tileset setup"), `docs/world2.md`, `README.md` (the map).
- Checked in mGBA: the page buffer of 1-4 entered from its node and of World 2's fortress
  0x18E (reached through the Warp Zone) match the extraction cell for cell. All 21 World 2
  levels and World 1's levels start in the port without a crash; the desert levels and
  the arena hold Mario up. `cargo test --workspace` passes. Not compared with mGBA yet:
  the other tilesets' pre-fills (Toad House, throne room rows 25-26, sky rooms, airship).
  The airship deck's debug start (`--level 205`) loses a life in 150 idle frames with the
  old and the new extraction alike.

### 48. World 2-1: the Pile Driver Micro-Goombas
World 2-1 (level 0x189) has its Pile Driver Micro-Goombas: bricks that, with Mario within
three tiles across, lift to show a Micro-Goomba's feet, hop at him, land with a thud and
rest before the next hop. Stomped, or hit by the tail, a shell, a slide or the star, one
breaks into four pieces; fireballs only burst on it. 2-1's Fire Snakes are next.

- `sma4-core/src/enemies.rs`: `PILE_DRIVER` (0x6B) in `SUPPORTED`; `step_pile_driver` (main
  0x08051A08: the 0x28-frame count, the hop, its own gravity, ceiling / floor / wall
  probes, `thud`), `pile_driver_sprites` (draw 0x08051904 as OAM entries), its contact box
  0x08169F44[0x0C], fire-proof; knocked out it is `shattered` the next frame; two tests.
- `sma4-core/src/lib.rs`: the stomp's knock-out sound 0x7F, the landing sound 0x6B, its
  OAM entries in `obj_sprites` (drawn by `sma4-bevy` from the level's OBJ bank; no new
  assets, no re-extraction).
- `docs/re-notes.md` ("Pile Driver Micro-Goomba"), `docs/world2.md` (2-1 is 0x189; the map
  sprite item closed), `README.md`, `CLAUDE.md` (2-1's level id).
- Checked in Unicorn: all nine of 2-1's 0x6B, the ROM's main next to the port for 700
  frames each with the player walking by: x / y with subpixels, both speeds and the count
  equal on every frame. The draw's OAM entries were read off the ROM's draw on 2-1's OBJ
  VRAM. `cargo test --workspace` passes. Not compared: the pieces (drawn as a brick's, as
  for the grab block), and a whole run of 2-1 in mGBA.

### 49. World 2-2: the Green Cheep Cheeps
World 2-2 is level 0x5B. Its Green Cheep Cheeps swim to and fro across their pools,
bobbing up and down, and turn at the ends of their stretch or at a wall. Touching one
hurts, even from above; a fireball, the tail, a shell or the star knocks it out. The
pool fish of level 0x190 is the same kind. 2-2's 0x80, 0x26, 0xA6 are next.

- `sma4-core/src/enemies.rs`: `GREEN_CHEEP` (0x77) in `SUPPORTED`; it starts in the water;
  `step_green_cheep` (init 0x080533C4 / main 0x0805455C: turn points, bob, the Goomba's
  probe), `floor_bit` (0x08045ABC's floor test without the snap),
  `green_cheep_sprites` (draw 0x080544B8 as OAM entries), hurt-only contact; two tests.
- `sma4-core/src/lib.rs`: its OAM entries in `obj_sprites` (drawn by `sma4-bevy` from the
  level's OBJ bank; no new assets, no re-extraction).
- `docs/re-notes.md` ("Green Cheep Cheep"), `docs/world2.md` (2-2 is 0x5B), `README.md`,
  `CLAUDE.md` (2-2's level id).
- Checked in Unicorn: 2-2's five 0x77 and 0x190's one, the ROM's init and main next to the
  port for 1500 frames each with the player at four places: x / y with subpixels and both
  speeds equal on every frame. OAM entries read off the ROM's draw. `cargo test
  --workspace` passes. Not compared: a whole run of 2-2 in mGBA.

### 50. World 2-1 and 2-3: the Fire Snakes
World 2-3 is level 0x18D. Its Fire Snakes rest on a ledge, then hop toward Mario. Sometimes
one drops straight through the ledge it lands on, down to the next floor. Each trails four
sparks along the path its head took. The head and the sparks both hurt. Fireballs only
burst on it. This also finishes 2-1's enemies (its three Fire Snakes).

- `sma4-core/src/enemies.rs`: `FIRE_SNAKE` (0x59) in `SUPPORTED`; `step_fire_snake` (init
  0x0807037C / main 0x080706E0 / 0x080705FC: rest, hop, drop-through +0x34, its floor
  test, the 2-1 floor rule), the 32-entry `trail`, `snake_sparks`, `spark_hits`
  (0x0806FCD8), `fire_snake_sprites` (head and sparks as OAM entries), fire-proof, hurts
  only; two tests.
- `sma4-core/src/lib.rs`: its OAM entries in `obj_sprites` (no new assets, no
  re-extraction).
- `docs/re-notes.md` ("Fire Snake"), `docs/world2.md` (2-3 is 0x18D; 2-1's and 2-3's
  enemies all ported), `README.md`, `CLAUDE.md` (2-3's level id).
- Checked in Unicorn: all seven 0x59 of 2-1 and 2-3, the ROM's init and main next to the
  port for 1500 frames each with the player at four places: x / y with subpixels and both
  speeds equal on every frame, the sparks' OAM positions equal to the port's. `cargo test
  --workspace` passes. Not ported: the 4-slot trail limit, the knock-out on tile 0xF3, the
  knocked-out script. Not compared: a whole run of 2-1 / 2-3 in mGBA.

### 51. World 2-4; backgrounds line up in a taller window
World 2-4 is level 0x190, the "4" panel. Every enemy type in it was already ported; the 0x77
was the last, in group 49. Compared with the real game in mGBA, the desert's dunes sat
about 28 px too high, with a dark band and a light-blue strip above the ground. Every
level's background had the same fault whenever the window shows more than the GBA screen.
The parallax is now worked out from the GBA screen's camera and continued around it.

- `sma4-bevy/src/level.rs`: `sync_background` takes the BG2 / BG3 scroll from
  `Game::camera()` (plus the shake as before) and anchors it at the GBA screen's
  top-left, not the window's; `spawn_wrapped` covers the whole view from any anchor (the
  room-set `bg_scroll` path uses it too).
- `docs/world2.md` (2-4 is 0x190, map row 1, col 18; checked in mGBA), `CLAUDE.md`
  (the backgrounds' anchor), `README.md`.
- Checked in mGBA: 2-4 entered from the fortress node with 0x190 poked in. At the start,
  BG2's y shadow 0x0300375C = 212 at camera y 272 (= the port's y - y / 4 + 8), and the
  dunes now sit where the ROM draws them. Shots of 1-1, 1-5, 1-5's sky room and 2-2 show
  no gaps. The 0x77 on 2-4's row 10 swims in the air above the camera in the ROM too
  (x 350 -> 288, y 160-168). `cargo test --workspace` passes.

### 52. World 2-5: the Chain Chomp
World 2-5 is level 0x18B, the "5" panel. Its four Chain Chomps (type 0x89) sit chained to
wood blocks: one lunges at Mario when he comes near, its chain stretching behind, then
bounces about the post until the next lunge. Touching it hurts; fire only bursts on it.

- `sma4-core/src/enemies.rs`: `CHAIN_CHOMP`, the `Chomp` state (`Enemy::chain`: phase,
  counters, post, four links, what the draw shows), `step_chain_chomp` with the three
  phases of 0x0816F590 and the link drag 0x08070CC0, `chain_chomp_sprites` (draw
  0x08071050 as OAM entries), contact (hurts only) and fire-proof; a test.
- `sma4-core/src/lib.rs`: the Chomps' sprites into `obj_sprites`.
- `docs/re-notes.md` ("Chain Chomp"), `docs/world2.md`, `README.md`, `CLAUDE.md`.
- Checked in Unicorn: all four Chomps, 3000 frames, four player paths: position, speeds,
  timer, phase, links and OAM equal on every frame. In mGBA 2-5's dark sand gaps are
  plain pits (Mario falls in there too). `cargo test --workspace` passes.

### 53. The sun's desert: quicksand, the Angry Sun, the whirlwind, falling out
The desert after 2-4 (level 0x59, the sand-square panel; World 2 has no "2-6") has
quicksand and the Angry Sun. Quicksand sinks Mario slowly behind the sand; A hops him up.
The Angry Sun rides the screen's top corner, then wakes, circles and swoops. A whirlwind
drifts over, catches Mario and swings him until it blows out. Falling out of
any level now ends the life where the GBA does.

- `sma4-core/src/player.rs`: `quicksand` (0x0809E230: probes, sinking speed 6, A jumps
  0xE0 / 0xD0, no walking), `in_quicksand`; a test.
- `sma4-core/src/enemies.rs`: `ANGRY_SUN`, `Sun`, `step_angry_sun` (phases 0x0816E63C,
  circle 0x080562A0, swoop 0x08056174), `angry_sun_sprites`, contact box 0x13, fire-proof,
  `Enemy::camera`; a test. `WHIRLWIND`, `Whirl`, `step_whirlwind` (0x08060870),
  `wind_blow`, `whirlwind_sprites` (0x08060B2C / 0x08060BDC), `Wind`; nothing touches it
  (`reachable`).
- `sma4-core/src/player.rs`: `blow` (the wind's speeds and push for the next move);
  `object_speed` (a speed an object sets after the move is the next move's: whirlwinds
  and stomp bounces); the walking pose while sunk in quicksand; side probes below the
  level read its bottom row (0x08099FB8).
- `sma4-bevy/src/level.rs`: levels start with the frame at x 0x18, not 0x20.
- `sma4-core/src/lib.rs`: the camera handed to enemies; the suns' sprites; falling out by
  the screen y (0x080952F0: frame y - camera y >= 0xD8); the tests' rooms get a start
  camera and the autoscroll test a ledge on the screen; the wind on the player and the
  whirlwinds' pieces; a whirlwind test against an mGBA trace.
- `sma4-bevy/src/player.rs`: the player behind the level in quicksand (0x080A6E0C).
- `docs/re-notes.md` ("The sun's desert"), `docs/world2.md`, `README.md`, `CLAUDE.md`.
- Checked: quicksand and falling out frame by frame in mGBA (0x59); the sun in Unicorn
  (6000 frames, four camera steps, OAM included); the whirlwind in Unicorn (its life, 9
  player positions, OAM included) and its swing in mGBA; whole runs of the level against
  mGBA with the same input (to the goal with the star; to a Venus fireball without):
  x equal to the subpixel, y within 1 px. `cargo test --workspace` passes.
  The one frame of 2 px left is a jump off a slope: the accepted one-frame input lead.
- Then a clear without the star (1328 frames) with every enemy and the camera compared,
  and what it found:
  - `sma4-core/src/enemies.rs`: Goomba-like types are only stomped from the ground when in
    the air (0x08049224); list enemies do nothing on their spawn frame (`fresh`); the ROM's
    touch boxes (`touches`, 0x08169624 / 0x08169F44) at the drawn position (`drawn`) for the
    Goomba-like types and others with box 1; the red Koopa's ledge flag is +0x3B (`hops`);
    `EnemyState::Sinking` (quicksand, 0x08046358 / 0x08042A7C); list enemies leave the
    screen and come back (`list_leaves`, `Spawner::release`, slots from 0xE down,
    `rand_slot`); the left off-screen limit is inclusive.
  - `sma4-core/src/player.rs`: `rom_box`, `slope_push`, `scroll_centre`.
  - `sma4-core/src/lib.rs`: the horizontal scroll (`Scroll`, `scroll_step`, 0x0809869C);
    released records go back to the spawner; random bytes by slot.
  - `sma4-bevy/src/enemies.rs`: sinking enemies behind the tiles.
  - Checked: the clear, enemies and camera equal on every frame; the earlier inputs to the
    ROM's death likewise. y differs only on A presses taking off from slopes.

### 54. World 2's fortress: spikes and munchers by tileset class
The desert fortress (0x18E / 0x18F, tileset 9) is class 8, not World 1's class 1, and its
spikes are other tiles (0x7E / 0x7D, not 0xE3 / 0xE2). Standing on spikes now hurts in any
level (with one foot on safe ground and not rising, Mario is spared); munchers (0x66) hurt
in every class; the crushing ceiling's spikes use the class's tiles.

- `sma4-core/src/level.rs`: `MUNCHER`, `HURT_TILES` (0x08172E36), `SPIKE_TILES`
  (0x08172E1A), `Level::hurt_tile`, `Level::is_spike`.
- `sma4-core/src/player.rs`: `probe_frame` and `tile_probes` (0x0809B598's four probes,
  taken out of `quicksand`), `tile_hazards` (0x0809D91C feet on spikes, 0x0809DA14 any probe
  on the hurt tile or a muncher; a hit ends the chain before quicksand), `Player::spiked`;
  two tests.
- `sma4-core/src/lib.rs`: the spike hit goes to `Game::hurt` after the player's step; the
  crusher's head test (0x08092030) reads the raw map byte against the class's tiles.
- `sma4-core/src/crusher.rs`: `HURT_TILE` / `SPIKES` removed (now by class).
- `docs/re-notes.md` ("Spikes and munchers"), `docs/world2.md` (7a), `README.md`.
- Checked in mGBA (0x18E entered from its node, state `target/mgba/f18e.state`): class
  0x03003CF1 = 8; the start frame (24, 320) and camera (0, 0x110) match the port; big Mario
  dropped on the row-10 spikes (col 100) shrinks on landing, as in the port.
  `cargo test --workspace` passes. Only the fortress rooms (0x18E, 0x18F, 0x1CC) hold these
  tiles among the extracted levels.
- Not ported: 0x0809AFEC (spikes under a ridden object) and +0x4F (probably the shoe).
  (0x0809D9D0 came with group 55.)

### 55. World 2's crushing-ceiling room: script 1, the player's split, wedged in a block
In World 2's fortress the door (0x18E, column 141) leads to 0x18F, whose spiked blocks come
down only 0x21 px (World 1's ceiling 0x74) and go back up, 256 frames a cycle. They stop
while Mario shrinks from a hit. Caught under one, Mario is pushed out sideways a pixel a
frame, as on the GBA, instead of being stuck there until he dies.

- `sma4-core/src/crusher.rs`: `ENDS` by script (0x0817121E[dir | script << 1]: script 1
  0xEF / 0x10F), `Crusher::start(camera, script, level)`, `restart(script)`; the player's
  split 0x10 px lower in 0x18F (0x08099FB8: 0xAF for level pointer 0x0815EBDF,
  `probe_split_y`); a test against the mGBA trace (+0xBB4, 933 frames).
- `sma4-core/src/lib.rs`: the list entry's script goes to the crusher; the crusher stands
  still while the player transforms (0x08092BF0); the player steps with the probe split.
- `sma4-core/src/player.rs`: `wedged` (0x0809588C: body probe in a solid cell; on the ground
  x + 1 px, speed 0, presses dropped, the spike test 0x0809D9D0; +0x104 bit 3 `wedge` stops
  the wall push-out that frame; the speed down at least 4; in the air down 1 px with the
  crusher, else to the cell line); the side probes see the crusher's split (`row_at`); a test.
- `docs/re-notes.md` ("Crushing ceiling", "Wedged in a block"), `docs/world2.md` (7d),
  `README.md`.
- Checked in mGBA (0x18E's door, states `target/mgba/f18f_door.state`): +0xBB4 equal on all
  933 recorded frames; big Mario under a block: hit at shift 8 (port 7: the one-frame lead),
  blocks frozen during the shrink (port 3 frames longer: its shrink), then pushed right
  1 px a frame to x 0x7D in both (port 3 frames later), alive. `cargo test --workspace`
  passes.
- Known: `--level 18f` starts with another camera than the door's (0x110), so its blocks
  swing elsewhere; enter through 0x18E's door.

### 56. World 2's fortress doors
The wooden doors between World 2's fortress (0x18E, column 141) and its crushing-ceiling
room (0x18F, column 38) work both ways and land Mario where the GBA does; the room's door
only opens while the spiked blocks are up.

- `sma4-core/src/pipes.rs`: `place` takes the level: in 0x18F (level id 399) the frame
  lands 0x10 px below the pointer (0x08005290); a test.
- `sma4-core/src/lib.rs`: `enter_area` passes the level.
- `docs/re-notes.md` ("Doors"), `docs/world2.md` (7e), `README.md`.
- Checked in mGBA, both ways and small / big: arrival frames (0x20, 0x180) and
  (0x9C0, 0x180), camera y 0x110, x 0 / 0x950 as in the port; the room's door refused
  with the blocks down (5 crusher positions). The door codes are 0x43 / second plane
  0x100 (class 8 has no dark door 0x42). `cargo test --workspace` passes.

### 57. World 2's fortress: the Thwomps
The eight Thwomps of World 2's fortress (0x18E, type 0x8A) wait in their alcoves until
Mario is close below, drop, land with sound 0x6B, a screen shake and dust, rest 0x40
frames and climb back 1 px a frame. They only hurt; fire and the tail do nothing, a hammer
knocks them out.

- `sma4-core/src/enemies.rs`: `THWOMP` (in `SUPPORTED`), `Thwomp` state
  (`Enemy::thwomp`), `step_thwomp` (phases 0x0816F458), `thwomp_on_screen` (the
  object loop's off-screen masks), `thwomp_sprites` (body and dust as OAM entries), its
  box, hurt-only contact, fire / tail immunity; a test.
- `sma4-core/src/lib.rs`: the Thwomps' sprites into `obj_sprites`; a landing plays 0x6B
  and sets the shake to 0x18.
- `docs/re-notes.md` ("Thwomp"), `docs/world2.md` (7b), `README.md`.
- Checked in mGBA: six of the eight Thwomps, 1,640 frames replayed through `Enemy::step`
  with the recorded player and camera: position, speed, phase and both timers equal on
  every frame; body and dust OAM read from mGBA. `cargo test --workspace` passes.

### 58. World 2-2: the flying green Paratroopas
World 2-2's three type-0x80 enemies are green Paratroopas that fly left and right: they
speed up to 1 px a frame, hold it a while, slow down and fly back, bobbing up and down and
facing the way they fly. Stomped, one drops its wings and walks on as a green Koopa.

- `sma4-core/src/enemies.rs`: `FLYING_PARATROOPA` (0x80) in `SUPPORTED` and `is_koopa`;
  `fly_to_and_fro` (init 0x080533C0 does nothing, main 0x08053C04); stomp, tail and slide
  knock-outs turn it into a green Koopa (0x0816966C[0x80] = 0x6C) walking the way it
  faced; the red Paratroopa's cells; off the screen by 0x0804A1B4's limits (0x180 / 0x80);
  a test.
- `sma4-bevy/src/enemies.rs`: its sheet; mirrored by its facing, not its speed's sign.
- `sma4-extract/src/objects.rs`, `main.rs`: `objects/koopa_80.png`, drawn by 0x080539E8
  while 2-2 is loaded (**re-extract**).
- `docs/re-notes.md` ("Flying green Paratroopa"), `docs/world2.md`, `README.md`.
- Checked in Unicorn: 2-2's three, the ROM's init and main next to `Enemy::step` for 1500
  frames each: x / y with subpixels, both speeds and the facing equal on every frame.
  `cargo test --workspace` passes. Not compared: a whole run of 2-2 in mGBA, the stomp in
  the ROM.

### 59. World 2-2: the lift that moves right
World 2-2's wooden lift over the pool waits until Mario lands on it, then speeds up to the
right, up to 1 px a frame, and keeps going whether he stays on or not. It never falls.

- `sma4-core/src/lifts.rs`: `RIGHT_LIFT` (0x26) as a second kind of `Lift` (init
  0x0806B82C, main 0x0806B85C; the falling lift's contact and box), `Lift::step` takes the
  frame counter (0x03003CF6), `Lift::sprites` (draw 0x0806B310 as OAM entries); a test.
- `sma4-core/src/enemies.rs`: the spawner hands 0x26 to the lifts.
- `sma4-core/src/lib.rs`: passes the frame to the lifts; 0x26's OAM entries into
  `obj_sprites` (from the level's OBJ bank, no new assets).
- `sma4-bevy/src/enemies.rs`: the sheet-drawn lift is World 1-4's 0x36 only.
- `docs/re-notes.md` ("Right-moving lift"), `docs/world2.md`, `README.md`.
- Checked in Unicorn: 2-2's one, the ROM's init and main next to `Lift::step` for 600
  frames each with three stand-on patterns: x / y with subpixels and the speed equal on
  every frame; the draw's OAM entries equal `Lift::sprites` at six camera offsets. `cargo
  test --workspace` passes. Not compared: the stand-on contact itself in 2-2 (it is the
  falling lift's, checked in World 1-4), a whole run in mGBA.

### 60. World 2-2: the red Venus Fire Trap
The red Venus Fire Trap in 2-2's sand dip rises higher than the green one (0x21 px), turns
its head toward Mario and spits fire, twice each time it comes out past World 1, like the
green one. Fire, the tail, a shell or the star puffs it away.

- `sma4-core/src/enemies.rs`: `RED_FIRE_PIRANHA` (0xA6) in `SUPPORTED` and
  `PIRANHA_TYPES`; `is_red_plant` (reach 0x21, box 0x100A) and `is_fire_plant` cover it; a
  test; the spawner test's unsupported example is now 0xA7.
- `sma4-extract/src/objects.rs`, `main.rs`: `extract_fire_piranha` takes the type;
  `objects/piranha_a6.png` rendered with 2-2 loaded (**re-extract**).
- `sma4-bevy`: no change (it loads every `PIRANHA_TYPES` sheet).
- `docs/re-notes.md` ("Piranha Plant"), `docs/world2.md`, `README.md`.
- Checked in Unicorn: 2-2's one, init and main next to `Enemy::step` for 1200 frames at
  four player places, World 2's two spits: position, phase, timer, facing, spit frames and
  the fireballs equal on every frame. `cargo test --workspace` passes. Not compared: a
  whole run of 2-2 in mGBA. A `--level 5b` start counts as World 1 (one spit; `docs/world2.md`
  7h).

### 61. World 2-2's coin quota: the white Toad House with the Anchor
World 2-2's quota is 30 coins (its quota entry's row byte 0x1E), with the same reward as
World 1-4's: the white Toad House on the map. Its chest depends on the world: the P-Wing in
Worlds 1, 3, 5 and 7, the Anchor in Worlds 2, 4, 6 and 8, so 2-2 gives the Anchor.

- `sma4-core/src/toad_house.rs`: `white_house_choice(world)` (0x0813AFA4[world]'s second
  byte, 2 or 0x0A) replaces the constant `WHITE_HOUSE_CHOICE`; the item table runs on into
  0x08173794 as the ROM reads it (choice 0x0A: the Anchor, it used to clamp to the last
  item); a test.
- `sma4-core/src/world_map.rs`: the house is entered with its world's choice.
- `sma4-core/src/lib.rs`, `advance_coin.rs`: tests (2-2's quota entry; World 2's house:
  29 coins nothing, 30 the house and the Anchor).
- `docs/re-notes.md` ("Advance Coin", map reward), `docs/world2.md`, `README.md`.
- Checked in Unicorn: 0x08009DB4 for worlds 0-7 and the chest routine 0x080A7B9C for
  choices 1-10 with all 16 random bytes, equal to the port. `cargo test --workspace`
  passes. Not compared: a real clear of 2-2 with 30 coins in mGBA; the coin counting itself
  is World 1-4's (checked there).

### 62. World 2-2 against mGBA: a clear, frame by frame
A clear of 2-2 (run right with B, A every 7 frames for 5) recorded in mGBA and in the port
frame by frame. The camera and every object match on every frame, through the end pipe and
in the goal room. So does Mario, except on the frames before a jump, where the port is a
frame ahead. To get there:

- Sideways pipes (2-2's end): walking into the side of a pipe end (0xB5) on the ground with
  the way in held takes Mario in, half a pixel a frame, hidden from 0x23 frames before the
  end (0x0809B598, 0x0809BCB8, 0x080A8000). The push out of the pipe's mouth still happens
  that frame. Objects hold from that frame, as on the way in down.
- Wood blocks bumped from the side (0x72..0x75, 0x71, 0xBC by the side probes,
  0x0809A450 -> 0x0809FC1C): the block slides out 4 px and back over 10 frames (object
  0x1B, 0x08069E30 / 0x08069ECC), knocks Mario back at speed 0x10, pushes him while he
  touches it and lets out its item. New `side_behaviour` table in the level files: magic
  `SMA4LV1B`, re-extract.
- The lift 0x26: the ROM's touch box for landing (a frame later than before), the y
  fraction kept on it, the uphill flag kept while standing on it, its push not counted on
  the jump off. Its off-screen test is param 6 (0x1E0 / 0x100, `lifts::OFFSCREEN_*`), phased
  by its slot.
- Object slots: block items and lifts take slots from the list's pool (0xE down), after the
  list has spawned that frame, so the enemies' off-screen phases match.
- The enemies' and lifts' frame counter is the port's frame + 1 (as in the water); the
  green Cheep Cheep gets its off-screen test (param 4) after its move.
- Items in a slope tileset fall and turn as the ROM's 0x08049EC0 (one floor probe at x + 8,
  the side probe only turns them, gone at y 0x200 px), and walk from the frame after their
  first landing (0x0804EA38).
- Water: a wall push survives the water's speed change (`player.rs`); the speed a wall stop
  takes away in the water is not used to pick the probed side.
- The way out of a pipe up: the first move is made on the arrival frame, then 0x3F more
  with the speed byte at -8, then one frame still before the input counts. The speed
  dither steps through a pipe's way in and out and carries over into the next area. The
  sideways way in holds the speed byte at +8 / -8 from its second frame.
- The area switch after a pipe's way in fades out for 16 frames first (mode 0x1D,
  0x0800373C), and the frame counter starts again from 0 in the new area, as the ROM's
  load leaves it. The load itself (68 frames in mGBA, the loader's CPU time) is still
  instant.
- The vertical camera in scroll mode 2 reads Mario's height before the collision, so
  going up a hill it follows a frame later.
- The fall's speed byte reads 0x40 + 5 at full fall, as in the ROM (the move still clamps
  it to 0x40).
- Water: a ceiling stops a rise one update later, as on land, and a stroke against the
  pool's ceiling right after that moves nothing.
- A jump from an uphill slope leaves from the right height: the take-off undoes the slope
  follow, not that frame's gravity.
- A slow rise (speed -5 or less) into a slope's floor lands at once: the ROM's next update
  stops it whatever is pressed, and its collision after that lands.
- The horizontal scroll reads the speed now, not last frame's (a wood block's knock-back turns
  Mario round in a frame).
- Tests: the grab block's life may tick on its first frame; the item walks 9 px in its first
  10 frames; the raccoon's plain fall reads 0x45; the way out up counts the arrival move;
  the pipe tests run the 16-frame fade before the area is asked for.
- Checked in mGBA, compared exactly: 1424 frames of 2-2 (with the fade) and 139 in the
  goal room 0x192, compared 68 frames on for the ROM's load. Every enemy and the camera
  (x and y) match on every frame. Accepted differences (the port's step order and its
  instant load, not missing ROM logic):
  - Mario's position on the 8 frames before an A press on a slope or the moving lift
    (41, 62, 111, 153, 174, 314, 391, 1252). The ROM's jump frame skips the slope follow
    and the lift's carry. This is the accepted one-frame input lead.
  - The speed byte on 15 landing and pipe-entry rows. The port's step holds the ROM's
    update and its next collision, so a speed the collision clears reads 0 a row early.
    Positions and what objects read are equal.
  - The ROM's 68 load frames.
  `cargo test --workspace` passes.

### 63. World 2's fortress: the Boos
The four Boos of World 2's fortress and its spiked room follow Mario while he looks away:
after a moment they drift toward him, speeding up, with a laugh and a trail, and stop as
soon as he turns to face them, hiding their faces. Any touch hurts; fire bursts on them and
the tail does nothing, a hammer or the star knocks them out.

- `sma4-core/src/enemies.rs`: `BOO` (0x2F, in `SUPPORTED`), `Boo` state (`Enemy::boo`),
  `step_boo` (main 0x0804FC28, the look-away count 0x0804F354), `boo_sprites` (two draws a
  frame, the trail 0x08046970), hurt-only contact without the slide case, tail and fire
  immunity, off the screen by 0x0804A1C0's limits; a test.
- `sma4-core/src/lib.rs`: the Boos' sprites into `obj_sprites`; sound 0x8B when one starts.
- `docs/re-notes.md` ("Boo"), `docs/world2.md` (7c), `README.md`.
- Checked in mGBA: 0x18E's col-66 Boo, 820 frames replayed through `Enemy::step` with the
  recorded player: position, speeds, facing, count and OAM equal on every frame.
  `cargo test --workspace` passes. No re-extraction.

### 64. World 2's fortress: Boom Boom's arena
Boom Boom in World 2's fortress closes his arena with three pairs of blocks (World 1 has four
single ones), and past World 1 he crouches for half as long before his big leap and runs
faster after the second stomp. The puff and sound of each block now come four
frames before the block, as on the GBA.

- `sma4-core/src/boom_boom.rs`: the arena from the level id (`ARENAS`, init 0x0806CB5C),
  per-arena intro steps, block and block rows (0x0816F26E / 0x0816F33E / 0x0816F2A1), block
  0x5D's paired 0x5B and second puff; `BoomBoom::spawn` takes the level id and world; the
  crouch (0x30 / 0x18) and phase 4's speed (0x18 / 0x20) by world; `Events::blocks` /
  `puffs` lists.
- `sma4-core/src/lib.rs`: spawns him with the level id and `status.world`; places each
  block; sound 0x57 with the puffs; a test.
- `docs/re-notes.md` ("Boom Boom": arenas), `docs/world2.md` (7f), `README.md`.
- Checked in mGBA: 3001 frames of 0x18E's fight replayed through `BoomBoom::step`, every
  field equal on every frame; the blocks' cells from mGBA. `cargo test --workspace` passes.
  No re-extraction.

### 65. A fortress cleared: the crumble and the lock
Back on the map after a fortress, the fortress now crumbles to rubble under Mario's card
(no card flip), the map flashes, and the fortress's lock opens in a puff with its jingle:
World 1's lock and World 2's (the lock Boom Boom's row names, as in the ROM). Before this no
lock ever opened.

- `sma4-core/src/world_map.rs`: `MapPhase::Crumble` and `MapPhase::Lock` (sub-states 8 and 9
  on a fortress, 0x0800F8C8 / 0x0801087C), the lock tables (0x0813A9E7, 0x0813A9C7,
  0x0813A8EA, 0x0813A994, 0x0813A9A5), `WorldMap::lock`, `crumble`, `flash`, `lock_puff`;
  a test.
- `sma4-core/src/boom_boom.rs`: `BoomBoom::lock` (+0x3B), carried by `Ball::lock`.
- `sma4-core/src/lib.rs`: the touched ball sets the map's lock. `sound.rs`: `LOCK_OPEN`,
  `MAP_CRUMBLE`.
- `sma4-extract/src/worldmap.rs`, `sma4-assets`: `map/crumble.png`,
  `map/world<n>_flash2.png` / `_flash3.png`.
- `sma4-bevy`: the crumble, the flash tiles, the lock's puff; `--map-return <lock>`.
- `docs/re-notes.md` ("A fortress cleared"), `docs/world2.md` (7g), `README.md`.
- Checked in mGBA: World 2's fortress beaten and the map return recorded frame by frame
  (sub-states, timers, OAM, palettes, the lock cell); the test holds those frames. Re-extract.

### 66. Boom Boom's arena: Mario held still by the lock
Jumping into World 2's fortress arena with Right held, Mario crept right 1/16 px a frame
against the camera lock; now he drops straight down, and walks off after the intro with
the GBA's speeds.

- `sma4-core/src/lib.rs`: the lock's speed 0 also covers the next move
  (`Player::object_vx`; 0x0806CFEC); the speed dither steps during the intro's hold; a test.
- `docs/re-notes.md` ("Boom Boom", phase 0), `docs/world2.md` (7i).
- Checked in mGBA, a whole run of 0x18E / 0x18F: x equal on every frame from the second
  door through the lock, the intro and into the fight (358 frames), where it differed from
  the lock on. `cargo test --workspace` passes. No re-extraction.

### 67. Stomping Boom Boom on the GBA's frame
Boom Boom leaps as far as on the GBA, a stomp lands when the GBA's does (it came a frame
early), and Mario's bounce off him starts at full speed.

- `sma4-core/src/boom_boom.rs`: `touches` is the ROM's box test (`enemies::rom_touch`);
  the landing test is in `contact`, on whole positions and after his move while he leaps;
  his main starts the frame after he spawns; `fireball_touches` keeps the fireballs' test.
- `sma4-core/src/lib.rs`: he is stepped with 0x03003AE8 (the port's frame + 1); the bounce
  goes through `Player::object_speed`; a test.
- `docs/re-notes.md` ("Boom Boom"), `docs/world2.md` (7i).
- Checked in mGBA, a whole run of 0x18E / 0x18F (2336 frames, up to his burst): Mario's
  position equal on all but two (871, a landing; 1159, the door's frame), every field of
  Boom Boom's equal on all 548. `cargo test --workspace` passes. No re-extraction.

### 68. Bouncing off Larry
Mario's bounce off Larry starts at full speed, and so does the push of Larry's shell, which
also throws him to the GBA's side (it was the other one).

- `sma4-core/src/lib.rs`: `step_larry` sets the bounce through `Player::object_speed` and
  the push through `Player::object_vx`, so the next move goes by them as set (0x080735DC);
  Larry is stepped with 0x03003AE8 (the port's frame + 1); a test.
- `docs/re-notes.md` ("Larry Koopa").
- Checked in mGBA: small Mario dropped on Larry in the cabin (`target/mgba/larry/`:
  `reach.py` makes the state, `stomp.py` records, `cmp.py` compares): y, the push timer and
  the hits equal on 230 frames. `cargo test --workspace` passes. No re-extraction.

### 69. The fortress's end: Mario stands still, full points
- Mario stands still from two frames after he touches Boom Boom's ball until the level ends;
  he could walk about before. The clock pays 100 points a second, ten times what it did.
  The ball starts a frame after the burst and is touched by the ROM's boxes.
- `sma4-core/src/player.rs` (`stand_still`), `boom_boom.rs` (`Ball`, `BALL_TALLY_POINTS`),
  `lib.rs` (`step_fortress`); tests.

### 70. The clock's and the camera's skipped frames
- The clock skips the frames on which the GBA draws a new column of the level, so it runs
  slower while the screen scrolls; it holds in Boom Boom's intro and ticks on the frame Mario
  goes into a pipe or a door.
- The camera waits a frame when Mario turns round, follows him with the shake of a Thwomp's
  landing in it, and is back a frame sooner after a pipe's way out up.
- `sma4-core/src/lib.rs` (`step_columns`, `step_clock`, `scroll_step`, `step_pswitch`),
  `camera_zones.rs` (`shake`); tests.

### 71. Enemies: ledges, off screen, pipes
- Every enemy on a flat tileset falls off a ledge when its middle passes the edge (one probe,
  0x08045ABC), not when its whole box has.
- Dry Bones and Thwomps left behind are removed and come back with their column.
- Camera bands take an object slot, which sets the frame the others are removed on.
- Objects run again on the last two frames of a pipe's way out up; a Boo counts Mario's back
  through the pipe; one that appears in 0x18F while the ceiling is down is that much lower.
- `sma4-core/src/enemies.rs` (`land`, `list_leaves`, `pause`, `BandSlot`), `camera_zones.rs`
  (`band_ends`), `lib.rs` (`step_objects` split from `step_frame`, `pause_objects`); tests.
- Groups 69-71 checked in mGBA over the whole route 0x18E -> 0x18F -> 0x18E to the end
  (`target/mgba/f18e/`, 2819 frames; `clear.py`, `clock.py`, `cam.py`, `enemies.py`). What
  still differs is the port's one-frame lead at a change of direction, a pipe's or door's
  frame, and the first Dry Bones, 1 px off from the start state. The spawn height in 0x18F
  is only checked there, not by a test. `cargo test --workspace` passes. No re-extraction.

### 72. A level started with `--level` is in its own world
- `--level 18e` and the other World 2 levels start in World 2: the status bar says WORLD 2,
  World 2's map follows the level, and what depends on the world goes by it (Venus Fire Traps
  spit twice past World 1). They all started in World 1 before.
- `sma4-extract/src/main.rs`, `sma4-assets` (`level_worlds_path`, `write_level_worlds`,
  `level_world`): `levels/worlds.bin`, the world of each course level, arena and the areas
  they lead to.
- `sma4-bevy/src/main.rs`: `--level` without `--world` looks its world up; World 1 when the
  file or the level is missing.
- Checked with screenshots: 0x18E WORLD 2, 1-1 WORLD 1. Re-extract.
- The whole-run replay's temporary test module is gone from `sma4-bevy/src/level.rs`.

### 73. Everything stands still while Mario changes form
- `player.rs`: `busy`, `hit_hold`, `step_timers`; `lib.rs`: `paused` / `pause_check`,
  `hold_objects`; `enemies.rs`: `Enemy::pause`. Enemies, items, bumps, debris and
  projectiles stop with the ROM's 0xBD1: 46 frames for a shrink, 0x20 after a hit on Fire or
  Raccoon Mario. `INVULNERABLE_FRAMES` is 0x71 (was a guessed 120).
- The speeds of the frame of the hit (or of the item) count when he is let go
  (`late_update`).

### 74. Landing on 0x18F's spiked blocks
- `lib.rs`: Mario goes with the blocks from the frame he lands on, so their spikes hurt him
  (`keys_b96.txt`); `undo_move` puts the move off until a shrink ends.
- `player.rs`, `tile_hazards`: rising, the head's probes, so he can jump off spikes while he
  can't be hurt. `bump_head` takes the ceiling's speed (`ceiling_fall`). The wedge push comes
  before the move (`wedge_push`). `wall_probe` picks a still player's side by the ROM's frame.

### 75. Doors, the Boo and the raccoon on the GBA's frame
- `doors.rs`: the door is tested where Mario was before the move (`keys_seed.txt`).
- `enemies.rs`: the Boo touches by the ROM's box (0x08048718, box 1), not the port's larger
  one; its height test in 0x18F takes `Player::room_step`.
- `player.rs`, `raccoon`: the bleed-off from speed 0x18 up.
- Checked in mGBA, x and y compared exactly: the 2819-frame clear (unchanged), 12 more routes
  through 0x18F, four of them on through the second door, one of those routes again as Big,
  Fire and Raccoon Mario, and a first Dry Bones hit in four forms. No re-extraction.

### 76. World 2's pyramid: cameras, doors and pipes
- `fortress.rs`: 0xC7 / 0xEA count extra byte 1; `start_limits` sets the camera's limits as an
  area starts.
- `camera_zones.rs`: `arrive` (0x110 out of the pyramid's door); modes 0 / 1 follow a slope a
  frame later and a landing at the fall's speed (`Player::scroll_y`, `scroll_vy`).
- `enemies.rs`: two bands starting on one column each take a slot; the Buzzy Beetle leaves at
  the wide limits.
- `pipes.rs`: up into the ceiling pipes of levels with slopes.
- Checked in mGBA from the map node: both doors, all three pipes, the coin room, the bands and
  20 landings. The fortress's 13 replays keep every x, y and camera. No re-extraction.

### 77. Coming out of pipes on the GBA's frame
- `pipes.rs`: down out of a pipe at 3.5 px a frame, not 0.5 (1-1's bonus room, equal to mGBA).
- `lib.rs`: two still frames on arrival (`ARRIVAL_HOLD`), with the area's enemies already
  there; the speed dither no longer steps for the switch after a pipe going down.

### 78. The pyramid's last hall holds the camera
- `camera_zones.rs`: 0xCA / 0xCB (`Hall`), between whose ends the camera goes to its own
  height; bands and halls compare Mario's x to the subpixel.
- `enemies.rs`, `lib.rs`: the hall's object takes a slot while it is on screen; coming up around
  Mario it puts the camera there at once.
- Checked in mGBA (in, out and in again, jumps, the snap). The fortress's 13 replays and 8a's
  scripts are unchanged. No re-extraction.

### 79. The pyramid's ceiling beetles
- `enemies.rs`: the ceiling Buzzy Beetle 0x68: walks upside down, turns where the ceiling ends and
  at walls, drops near Mario as a Buzzy's shell that sets off toward him from the floor. (It was
  written to pass other enemies by; wrong, see group 80.)
- `enemies.rs`, `lib.rs`: sliding shells, all of them, are removed off screen like other enemies
  (0x08042E2C) and their enemy can come back; before, they slid on.
- `sma4-bevy`: drawn from the Buzzy's sheet upside down; upside-down Buzzy shells sit 2 px lower.
- Checked in mGBA. The fortress's 13 replays and 8a's scripts are unchanged. No re-extraction.

### 80. Shells and stomps as in the ROM
- `enemies.rs`: a shell dropped from the ceiling knocks out other enemies like any other (group 79
  had it wrong). The ceiling beetle ignores touches and the star; the tail knocks it out.
- Resting shells bounce and lose half their speed on landing, turn walkers away and are removed
  off screen. Sliding ones hit one enemy a time, in slot order, and spare Mario only when he runs
  after them.
- The tail hits a frame later than before, throws enemies higher, waits 8 frames before hitting
  the same one again, and gives no points for a Koopa or Buzzy turned into a shell.
- Stomps: to the subpixel, and not while Mario rises, but for chains and flight. Rising over a Dry
  Bones does nothing. An enemy that hurts Mario turns toward him.
- Knocked-out enemies move before their speed grows, as in the ROM.
- Checked in mGBA with 446 random scripts in the pyramid's hall (201915 rows, small, big, fire
  and raccoon Mario, star); what is left is in `docs/world2.md`. Of the fortress's 13 replays 12
  are unchanged and one passes over a Dry Bones it used to stomp. No re-extraction.

### 81. Buzzys and shells on slopes
- `enemies.rs`: walking enemies that meet turn away from each other (they walked through), and a
  walker turns from a resting shell whichever came first.
- A shell kicked at the foot of a step in a slope gets over it. A knocked-out enemy falls past
  slopes as in the ROM.
- Shells about to wake rock 1 px from side to side (`sma4-bevy` too), and are touched there.
- Walkers and shells leave past the level's left edge instead of turning at it.
- `enemies.rs`, `lib.rs`: an enemy that falls into a pit lasts to y 0x200 and can come back;
  knocked-out ones go once far off screen; both also while the game is paused. A shell thrown up
  comes back down off a ceiling.
- A shell let go starts from where it was held, the way Mario faces; let go inside a wall it is
  knocked out for 100 points. Picked up from a slope it sits up to a follow lower for one frame.
- `lib.rs`, `camera_zones.rs`, `player.rs` (`look_ahead`): the camera reads Mario's speed and
  facing as the ROM's does, after the speed update and before the collision. On slopes it follows
  him up or down by up to 7 px a frame, a landing that lifts him lifts it too, it scrolls through
  a tail whip, and it stays while he is frozen. This is in every level, not just the pyramid.
- `enemies.rs`: list entries spawn at the side the scroll faces (0x03003AFE), also with the camera
  at rest.
- Checked in mGBA with 320 random scripts on the pyramid's slopes and stairs, 36 with shells let go
  at walls, and 8d's 446 (what is left is in `docs/world2.md`). 12 of the fortress's 13 replays
  are unchanged; in `b48` the camera is 1 px off the old port's on 7 rows its ROM recording does
  not cover. No re-extraction.

## Documentation

### 9. Docs
- `README.md`: a section per feature as the player sees it, including those of earlier commits
  that had none yet (blocks, enemies, pipes, goal, World 1-2 to 1-5, the fortress, the map,
  game over), plus the title, spade, Hammer Bro and the fixes above; this file in the table.
- `docs/re-notes.md` (new to git): all reverse-engineering findings.
- `CLAUDE.md` (new): commands, architecture, conventions, how to check against the ROM.
- `sma4-bevy/src/level.rs`: the `sync_tiles` comment back on its function.
- `README.md`: the hammer breaking bricks is no longer listed as not ported (group 29).

## Known gaps
- The coin ship (quota kind 2) is not ported (`docs/re-notes.md`).
- Items: 14 and 15 are refused (e-Reader only). The music box's music is not played.
- Walls in levels with slopes use the port's own probe offsets, matched to mGBA at 1-5's
  pipe; 0x0809E664's branch for cells of kind 0x15 / 0x16 is not decoded
  (`docs/re-notes.md`, walls).
- Audio: no music. Off the screen a positioned effect follows the driver's measured gain
  but not its per-sample rounding (error 0.06 median, ~0.3 at volume 0x08, below the
  first measured volume).
- The Chain Chomp never breaks loose (after 0x32 lunges the ROM frees it as type 0x4F).
- Maps: Worlds 3-8's levels are not extracted (World 2's are, group 47; its
  pyramid, pipeways and airship enemies are not ported: `docs/world2.md`); Worlds 5 and 8 don't scroll (their own
  vertical scheme), nor does any map vertically.

## Suggested commit order
Groups 1-8, 10-29, 31 and 34-36 are in. What is left builds on `HEAD`, each group on its
own; `sma4-core/src/lib.rs`, `sma4-core/src/player.rs`, `sma4-core/src/blocks.rs`,
`README.md` and the docs hold hunks of several: stage by hunk (`git add -p`).
1. 30 (frog swimming down a slope): code only (`player.rs` hunk).
2. 32 (colours): `emu.rs`, `title.rs`, `wand.rs` (`SKY_COLOUR` and the module comment); no
   format change, but re-run `sma4-extract`.
3. 33 (block coin): code only (`blocks.rs`, `player.rs`, `status.rs`, `lib.rs` hunks,
   Bevy `level.rs`'s `sync_coins`).
4. 37 (frog wading): code only (`player.rs`, `level.rs` hunks).
   38 (tail coin): code only (`player.rs`, `lib.rs`, `blocks.rs` hunks); after 33 (it
   shares the probe line `block_outcome` takes).
   39 (brick coin): code only (`blocks.rs` hunks).
   40 (P-switch shake): code only (`lib.rs`, `camera_zones.rs`, Bevy `player.rs` /
   `level.rs`'s `sync_background` hunks).
   41 (map card layer): Bevy `worldmap.rs` hunk.
   42 (Micro-Goomba side): code only (`enemies.rs`, `lib.rs` hunks).
5. Group 9 last: `docs/`, `CLAUDE.md` and the README hunks.
