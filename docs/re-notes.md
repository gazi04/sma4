# SMA4 reverse-engineering notes (EU, AX4P rev 0)

Addresses are for the European ROM. Other regions differ.

## Boot
| Address | Name (ours) | Notes |
|---|---|---|
| 0x08000000 | rom_header_entry | ARM branch over header |
| 0x080000C0 | crt0 | ARM; sets up stacks, jumps to main |
| 0x08000698 | main | Init, soft-reset check (A+B+Start+Select), then dispatches to game mode and never returns |
| 0x080004BC | sleep_check | L+R+Select puts the console to sleep (SWI 3 Stop). Not needed in port |
| 0x080EB348 | call_via_r0 | `bx r0` trampoline used for function-pointer calls |
| 0x080EAAB4 | soft_reset? | Called with 0xFD on reset combo |

## Game-mode table @ 0x081317D8 (6 entries, Thumb)
The game is a two-level state machine. `main` dispatches on the mode index at `0x030077D8`;
each mode then dispatches on its own sub-state byte through a second table.
`tools/ghidra/run_headless.sh --ptr-tables 081317d8 6` creates the missing functions.

| # | Entry | Sub-table | Sub-state var | Notes |
|---|---|---|---|---|
| 0 | 0x0803DEE8 | 0x0814C9C4 | 0x03003785 | Calls 0x0800295C first; clears 0x03003781 |
| 1 | 0x0800394C | 0x081318CC | 0x03003774 | Plain dispatcher |
| 2 | 0x08000288 | - | - | 466 bytes, not a dispatcher |
| 3 | 0x080D3D18 | 0x082F2000 | 0x03003AE7 | **Likely gameplay.** Increments a counter via ptr at 0x030076C4, calls 0x080CA6A4 before and 0x080AB608 (sprites/OAM?) after, depending on sub-state |
| 4 | 0x080AA870 | 0x08173A38 | 0x03003785 | Shares sub-state var with mode 0 |
| 5 | 0x080004B0 | - | - | Calls 0x0803D360 |

The sub-table sizes are still unknown. Next step: find the max sub-state values in their writers.

## RAM variables
| Address | Meaning |
|---|---|
| 0x03002DBC | keys held (bits match KEYINPUT, active-high) |
| 0x03002DBE | keys pressed this frame (likely) |
| 0x030077D8 | top-level game mode index |
| 0x03003785 | sub-state for modes 0 and 4 |
| 0x03003774 | sub-state for mode 1 |
| 0x03003AE7 | sub-state for mode 3 (gameplay?) |
| 0x03003A78 | sleep state machine |

## Level storage
Levels are uncompressed byte streams in ROM. A level area is described by two separate
streams: an **object stream** (terrain, blocks, pipes, and so on, which builds the tile map) and
an **enemy list**. The loader is `0x08014F20` (called "load_level_objects" here).

### Tables
| Address | Entries | Indexed by | Contents |
|---|---|---|---|
| 0x08136200 | 581 | level id (`0x03003B08`) | pointer → object stream (data 0x08153794–0x081628D0) |
| 0x08136B14 | 263 | enemy-list id (`0x03003B14`) | pointer → enemy list (data 0x0816BA58–0x0816E398) |
| 0x08136F30 | ? | level id | pointer → 0x20-byte settings block (u16 fields: camera/start position, etc.) |
| 0x08168494 | ? | level id | alternative object-stream table (used by 0x08009890 / 0x0800583C) |
| 0x0300393C | - | - | RAM copy of an e-Reader level (same format) |

The **tileset** (0..17, `0x03003849`) is *not* stored in the object stream. The caller sets it:
world-map entry, or the parent level's header for pipe destinations.

### Tileset setup (0x08015BAC -> 0x081361B4[tileset])
Before the loader, the tileset's own setup pre-fills the level pages and the fill metatiles
0x03003DCA / 0x03003DCB (read by generators such as 0x08019974), then calls 0x08014F20.
The fill routines: 0x08014A48(id, i) writes byte i (< 0xF0: rows 0-14) of all 16 pages,
0x08014B94(id, i) byte 0xC0 + i (< 0x340: rows 12-63); both clear the high plane there.

| Tileset | Setup | Pre-fill (classic game, 0x03003A2F = 0) | 0x03003DCA / DCB |
|---|---|---|---|
| 0 (map) | 0x0800932C | 0x080092EC | - |
| 1 | 0x080174EC | 0x80 everywhere | 0x80 / 0x80 |
| 2 | 0x08022850 | row 0 0xE5, rows 1-24 2, row 25 0x15/0x16, from row 26 0x17/0x18 | 2 / 2 |
| 3, 14 | 0x0801CF68 | 2 everywhere | 2 / 2 |
| 4, 12 | 0x0801DE4C | row 0 0x86, the rest 0x80 | 0x86 / 0x80 |
| 5, 11 | 0x08020150 | (not read yet) | 0x80 / 0x80 |
| 6 | 0x0801F148 | 0x8A everywhere | 0x8A / 0x8C |
| 7 | 0x0801F198 | rows 0-14 0x42, rows 15-25 0x48, from row 26 0x0A/0x0B | unchanged |
| 8 | 0x0801F1FC | 0x8D (0x80 with 0x03003A2F set), via 0x0801EEC4 | 0x80 / 0x80 |
| 9 | 0x08021BA8 | 0x80, from row 26 down **0x56: the desert's sand floor** (0x80 with 0x03003A2F set) | 0x80 / 0x80 |
| 10 | 0x08023DE0 | (2 in the levels extracted) | |
| 13 | 0x080201A8 | (0x12 in the levels extracted) | 0x12 / 0x12 |
| 15-17 | 0x08024304 | (not read yet) | |

The extractor (`sma4-extract/src/level.rs`) first fills everything with 0x80 (as earlier
levels leave the buffers), then calls the setup with its 0x08014F20 call stubbed and runs
the objects itself. Checked against mGBA's page buffer (0x0202E000..): World 1-4 (0xD2,
tileset 4) entered from its map node and World 2's fortress 0x18E (tileset 9) identical cell
for cell. Before this the extractor filled 0x80 for every tileset: desert levels had no floor
(Mario fell through at once), and 1-4 / 1-6 showed pillar columns (0x87-0x89) the ROM does
not have. Note: the setup runs in the same frame the map writes 0x03003849 (map sub-state
0x16), so poking another level's tileset in mGBA afterwards does not change its pre-fill;
enter the level from its own node.

The map's level entries (0x08009A3C) pair a level with an enemy list per cell, so one level
can be entered with several lists: World 2's Hammer Bro arena 0x184 has lists 0xC2 and 0xC1.
The extractor writes the level once and each other list as `level_184_list_0c1.bin`.

### Object stream
```
header   11 bytes
[ext]     3 bytes   only if byte 11 has bits 7-6 = 11 (C0..FE)
records  variable   repeated until a 0xFF byte
0xFF
```

Header (bytes are numbered from 0):
| Byte | Bits | Meaning |
|---|---|---|
| 0-1 | BE u16 | level id of the alternate area (pipe/door destination) → `0x030037CE`. In e-Reader mode, a BCD timer instead |
| 2-3 | BE u16 | enemy-list id for that alternate area → `0x030037D0` |
| 4 | 7-5 | start-position preset (indexes tables 0x0813789A (X) and 0x0813600E (Y)) |
| 4 | 3-0 | → `0x03003AE6`: **last screen page** (width = pages x 16 columns; the camera stops at page * 0x100, 0x0809869C, and the goal scrolls it to page * 0x100 + 0x10, 0x080679D8). Some levels (1-2, 1-4..1-6) fill all 16 pages with a background metatile, so this is the only reliable width |
| 5 | 1-0, 4-2, 6-5, 7 | → `0x03003869`, `0x0300386A`, `0x03003CB4`, `0x03003CF3` (scroll/palette flags, TBD) |
| 6 | 7 / 6-5 / 4 | flag / scroll mode (2 = special) / **vertical level** |
| 6 | 3-0 | **tileset of the alternate area** |
| 7 | 7-5 | → level-state +0x28 |
| 7 + 8 | (8 bits 5-4 << 1) \| 7 bits 4-0 | → `0x030037DF` (graphics set; 7 = no timer) |
| 8 | 7-6 | timer preset, index into 0x08136016 (hundreds digit, 0 = none) |
| 8 | 3-0 | music, index into 0x08136022 |
| 9 | 7-4 / 3-0 | → `0x03003B99` / `0x03003B9A` |
| 10 | all | background scene id → table 0x08139A2C, loader table 0x08139C90 (see `0x08025460`) |

Extension (when byte 11 ≥ 0xC0): if `byte11 & 0x0F` matches the current entry point, bytes 12-13
override the start flags (`0x03003869`/`0x0300386A`/`0x03003849`).

Records. Bits 7-6 of the first byte select the kind:
```
00 / 40 / C0  object   [kind|param6] [y] [x] [id] [extra bytes...]
80            pointer  [80|..] [page] [value_a] [value_b]  → 0x0300381E[page & 15] / 0x0300382E[page & 15]
              (0x08014CE0; where a pipe entered on that screen page leads, see "Pipes")
```
- **y** is the row in 16×16 metatiles (high nibble selects a 256-byte block). **x** is the column (high nibble = screen page).
- **param6** (bits 5-0) is the object's size/length parameter (→ `0x03003846`).
- **Bank 0** (`00`) objects dispatch through 0x08135F84[tileset] → per-tileset table. **Bank 1** (`40`/`C0`) dispatch through 0x08135F38[tileset].
- In tilesets 2-14, IDs at or above **0x43 (bank 0) / 0x51 (bank 1)** fall back to tileset 1's tables (0x081382F4 / 0x081380F0), so those are the shared "common" objects. Tilesets 15-17 bank 1 index by `(id >> 4) - 1` (SMB3-style: high nibble = type).
- Tileset 0 has empty generators (no objects).
- **Extra bytes:** some generators read 1-2 more bytes from the stream (for example bank-1 ids 0x23-0x2A take one, usually a width). The count is defined by the generator code, not by a flag in the record. `tools/analysis/emulate_levels.py` runs the real generators under Unicorn to measure it.

Validation: executing the generators parses **547 / 581** streams exactly, each ending on 0xFF immediately before the next stream. In 4 (tileset, id) pairs the size depends on state (1 or 2 bytes): (1,b1,0x2E), (3,b1,0x4E), (14,b1,0x4E), (9,b1,0x3B).

Open: the 34 non-parsing slots (3, 5, 22, 26, 41, 45, 63, 65, 66, 69, 76, 84, 85, 132, 146, 147, 191, 200, 202, 203, 207, 212, 255, 319, 324-326, 333, 343, 383, 457, 480, 511, 575). No parsing level uses them as a pipe destination. They are likely unused, or special levels that the loader special-cases by pointer (0x0815B574, 0x0815BA83, 0x0815F1FC.., 0x08161224.., 0x081628A0).

### Enemy list
```
header  1 byte
records mostly 4 bytes, until 0xFF
```
A 4-byte record size fits 214 of 263 lists exactly. The rest contain some longer records, likely
per-enemy-ID like the objects. Field order (id/x/y/param) is still to be confirmed from the enemy loader.

### Tools
- `tools/ghidra/run_headless.sh --ptr-tables ...`: generator tables must be registered, or Ghidra misses about 100 generator functions.
- `tools/analysis/emulate_levels.py`: exact per-level parse plus candidate tilesets (venv: `tools/.venv`).
- `crates/sma4-extract`: the same emulation approach in Rust; builds the game's level assets.
- `tools/analysis/object_extra_bytes.py`, `fit_object_sizes.py`: earlier static and heuristic attempts (superseded by the emulator).

## Pipes and the alternate area
Ported in `crates/sma4-core/src/pipes.rs`; World 1-1's coin room (level 0x23) is the case
tested in play.

**Entry** (0x0809B598, player collision): standing with down held (keys 0x03003AEA &
0x08172E55[2] = 0x80) on the foot-probe tile (0x03007820 + 0x0E), or in the air with up held
(0x08172E55[3] = 0x40) and the head-probe tile (+0x0F) against the head (+0x72: cleared
each frame by 0x0809A190, counted up by 0x0809A7E8 when the rising head hits a solid
tile, so only on the bump frame). The port accepts up for as long as the head stays in the
pixel under the pipe (the bump frame plus the first 2-3 frames of the fall): World 1-1's
coin-room exit hangs only 6 px above a standing raccoon, so the head hits it on the jump's
second frame, and up pressed a moment after the jump otherwise never counted.
`0xB0 - tile` must be 0..3: metatiles 0xAD / 0xAE (kind 1, the junction) or 0xAF / 0xB0
(kind 0, elsewhere). Alignment: with `lx` = player x & 0x0F, `lx |= 0xF0` unless
`(lx + 0x08172E52[i]) & 0x10` (i = 0 in the air → 8, else 4), plus 0x10 on the left tile
(0xAD), minus 3, must be below 10. For the port: the 16 px frame's left edge 3..11 px (down)
or 3..12 px (up) right of the pipe's left edge.

**Move** (0x0809BCB8): +0x4A = direction (2 down, 3 up) | kind << 2, timer +0x64 = 0x3C,
sound 0x4C. Each frame (0x080A8000 → 0x080A9064) y speed +0x1D = 0x0817388A[dir & 1]
(+8 / -8: half a pixel), drawn behind the pipe (0x0809BA58). The player struct is busy
(0x08094BD8 → 0x03003D08), so the clock holds. At 0: kind 1 → 0x03003CA0 = 1 and the
gameplay sub-state 0x03003AE7 + 1, which runs 0x08005690.

**Area switch** 0x08005690 → 0x0800515C: level 0x030037CE, enemy list 0x030037D0, tileset
0x030037DE (header bytes 0-3 and 6 of the area being left; the alternate area's own header
points back); then 0x08005290 places the player from the *old* area's pointer for the page
the player is on (x >> 8):
- 0x0300382E[page]: low nibble = x page, high nibble | 8 = x low byte (left of the 16x32
  frame).
- 0x0300381E[page]: bits 0-3 = exit direction 0x03003BF1 (1 up, 2 down, 3 right, 4 left;
  3/4 also clear the x low nibble and set the facing +0x60); bits 6-4 = k: y =
  0x08131EC1[k] (low nibble = page, high nibble = low byte); camera y = 0x08131ECA[k]
  (+0x20 if y > 0x6F), but in a horizontal area with y ≥ 0x100: 0xF0, or 0x110 if the low
  byte > 0x6F; bit 7 = vertical area.

0x08131EC1 = `00 40 70 B0 F0 41 71 81`, 0x08131ECA = `0 0 0x10 0x50 0xD0 0xD0 0xF0 0xF0`.

**Exit** (0x0809F2B8 with +0x4A set → 0x080A866C → 0x081737D8[dir]): timer +0x64 =
0x08173018[dir] (up 0x3F, down 7, sideways 0x20). Up (0x080A86F4): +0x4A = 0x83, -8 a frame.
Down (0x080A8764): +0x4A = 0x82, in the air; it moves the player by 0x30 (0x080A3678), then
0x080A9064 by 8 more and leaves +0x1D at 8: 3.5 px a frame, no collision. At 0 the player drops
at 0x38 (mGBA, 1-1's bonus room: y 0xF0, 8 moves to 0x10C, then speed 0x38, 0x3D, 0x42, 0x45).

World 1-1 (level 0x22): page 8 pointer `42 80` → room x 0x88, y 0xF0, down out of the left
ceiling pipe, camera y 0xF0. The room (0x23, object stream 0x08155460): page 1 `71 19` →
x 0x918, y 0x180, up out of the short pipe at column 145, camera 0x110. 0x080A4D4C
special-cases the room's camera x (by stream address): min 0x70 (player +0xA0), max 0xA0
(+0x9E); the port also holds its camera y at the arrival value (the ROM's vertical scroll
is not decoded; the room has nothing above it to scroll to).

Open: the player's front-facing pipe pose (0x0809BA58 picks frame 0x0813DE3B[form]; the
port shows the standing pose), the screen transition between the areas, kind 0 pipes
(0x08005480: tileset-14 pipe-maze areas 0x92-0x99 by world), sideways pipes and the
pipe-maze runner 0x080A87FC.

## Blocks and items
Traced through the ROM's code and checked by running the routines in Unicorn
(`tools/analysis/probe_block_hit.py`). Implemented in `crates/sma4-core/src/blocks.rs`.

### RAM
| Address | Meaning |
|---|---|
| 0x03007818 | ptr -> player: +0 x, +4 y (24.8 px), +0x1C/+0x1D speed bytes (negative = up), +0x37 form (0 = small), +0x71 bump timer |
| 0x03007820 | ptr -> hit/probe record: +0x0E..0x12 probed tiles, +0x28..0x2C probe codes, +0x3E code of a high-layer tile |
| 0x03007848 | ptr -> object area: slots of 0x70 bytes (+0x16 state, +0x18 type), bump-block slots at +0x690/+0x700/+0x770 |
| 0x03003CC3 | bump queue (3 entries: kind, position) |
| 0x03003CFA | hit result of the current block hit |
| 0x03003CC0 | per-slot bump timer (10 -> 1) |

### Head hit (0x0809E40C -> 0x0809A450 -> 0x0809FC1C)
* Moving up, the head probes are at (+8, +16) small / (+8, +6) big inside the 32 px frame
  (probe offset table 0x08172D77). Small player = 16 px tall, big = 26 px.
* For the head-centre probe (probe 1) the tile id is searched in range tables
  (start 0x081730E8, length 0x081730CA, base 0x081730D9, probe mask 0x081730F7) -> block index.
  In tileset 1 the question-block family is 0x60..0x70.
* Block index -> behaviour (0x0817307C) -> handler table 0x0817310C:
  behaviour 2 (tile 0x61) returns 5 if small, else 3; behaviour 4 (tile 0x63) gives a coin, returns 1.
* Result = handler value | 0x081730A3[index] (0x20 for 0x61/0x63).
* The cell becomes 0xF3 (solid, invisible) while the block bounces; a bump is queued.
* High-layer tiles (id | 0x100, low byte >= 0x26) take code low - 0x25 in player +0x3E
  (0x080A06E8) and run 0x0817315C[code - 1]; see "Hammer bricks" under the Hammer Suit for
  code 0x0F. The rest is not ported.

### Note blocks (ids 0x2E-0x31, tilesets 1 and 3)
* Range table (0x081730E8 / CA / D9 / F7, probe masks 0x08173106 = 1, 2, 4, 8 for probes
  0-3): range 0 = 0xBC, 1 = 0x71 (all probes), 2 = 0x2E..0x31 (probes 0 and 1: feet and
  head centre), 3 = 0x72..0x75 (wood blocks, probes 2 and 3), 4.. = ? blocks and the
  like (head only). 0x0809FC1C searches from range 3 down while the player moves down
  (speed >= 0), from 6 (7 for class 8) moving up; tile 0x66 is ignored outside tileset 0.
  So standing on 0x2E..0x31, 0x71 or 0xBC bumps them through the feet probe (probe 0).
* Behaviours 0x0817307C: 0x2E 0 (0x0809FF30: result 1, nothing), 0x2F 1 (0x0809FF34:
  mushroom if small, else result 2 = fire flower 0x19), 0x30 2 (mushroom / leaf), 0x31 3
  (0x0809FF94: result 4 = star 0x0C). High nibble 0x40 -> kind 5 -> metatile 0x2E: they
  stay note blocks. 0x71 (hi 0x10) is the orange one that sends the player to the sky.
* Bump direction 0x03003CFB -> bump +0x1D: 0 = feet (from above), 1 = head, 2 / 3 =
  sideways (tail, shells). Init 0x08084EB8: a head hit (not tail/shell, +8 clear) sets
  the player speed byte +0x1D = 0x20 (pushed down) and sound 0x60.
* Main 0x08084FBC, direction 0: the block's speed is +0x08170377[timer] (down first; from
  below it is negated); the player's speed follows it while it rises or the player is not
  rising; an A press (0x03003AEC bit 0) during the bounce sets +0x24 = 0xB. On the last
  frame: sound 0x60, player speed 0xC8 (-0x38; 0xDC in another mode), or 0x90 (-0x70;
  0xA8) with +0x24; result high nibble 1 also sets +0x27 = 0x80 (sky, not ported).
* World 1-2 has a run of them around columns 93-119, two holding a leaf (0x30 at (96, 17))
  and a star (0x31 at (119, 18)). Stood on, the item comes out of the block's own cell
  (the bump spawns it at its y, not 1 px up as from below, 0x08084FBC) and the inits see
  0x03003CFB = 0: the mushroom (0x0804E480), flower (0x0804E548) and star (0x0804E4E0)
  skip the rise (+0x23 stays 0) with speed y 0x10, falling through their own block; the
  mushroom has no speed across until it lands, then walks away from the player; the star
  moves 1 px a frame across at once. The leaf (0x0804E5A0) starts 0x0C (1/256 px) lower
  with speed 0x0816E3A4[0] = 4 and +0x23 = 0x0816E3A8[0] = 8: it pops down for 7 frames
  (+0x23 counts down before the main 0x0804EBE4, the speed +1 a frame), then sways; from
  below it is 0x0D higher with -0x20 and +0x23 = 0xFF (the speed reaching 0 ends the pop).
  All checked in mGBA (small and big Mario on 1-2's blocks).
* 1-2 has no orange note block. Only 0x08084FBC sets the sky flight (+0x27 = 0x80; no other
  writer in the export), on a stood-on bump whose result high nibble is 0x10. No cell of
  0x4B or 0x1E has a bump / land behaviour with result_hi 0x10 (the same scan finds 1-5's
  0x46 at (57, 12)), and the high-layer cells (0x102..0x165 / 0x113..0x11D) go through
  0x080A12BC, which only stops the player and plays sounds: no result, no item, no flight. Its other special
  blocks: an invisible block (0x45 at (76, 13), over the Venus Fire Trap's pipe; behaviour
  9, 0x080A0214: sets a bit in 0x02001C20 (per level, 0x0817369E[row & 7]) and returns
  result 7 -> object 0x0B, a 1-Up mushroom (init 0x0804E480, main 0x0804E800; checked in
  mGBA); hi 0x20 -> used block), and a brick with a P-switch (0x70 at (75, 23); behaviour
  10, 0x080A0234: a puff (projectile +0x0E = 0x16, 0x20 frames) 16 px above and tile
  change 0x12 there (metatile 0xF2, the P-switch); result 1 | 0x20). Both ported.
* The 1-Up (0x0B): main 0x0804E800 moves like the growth item (speed only set on the ground
  with none across, capped at 0x10), drawn by 0x0804E900 (0x080475D4, its own palette).
  Touched (mGBA): it goes at once, a 1-UP popup gives the life 5 frames later. The bit set
  by 0x080A406C (0x02001C20[0x03003CA2 * 0x80 + ...] |= 0x0817369E[row & 7]) is read by the
  object stream loaders (0x08017FC0 from 0x08018058 / 0x08018E20 / 0x08019A1C) so the block
  comes back used when its area is loaded again; 0x08017170 (entering a level from the
  map) clears all 0x200 bytes. Port: `Game::hidden_used`.
* P-switch (0x0809A450, a player probe on metatile 0xF2): probes 0 / 1 (feet), table
  0x08172BE3[...] == 1 and no tile change 9 pending -> tile change 9 (0x0813AA00[8] = 0xD7,
  the flat switch, not solid), 0x03007820 + 0x0B = 0x10 (the screen shakes: BG y offset
  0x03003768 -1 .. -3), sound 0x67, 0x03003CF8 = 0x84, music 0x19, effect slot +0x7E0
  kind 1 (a puff, +0x11 = 0x1F). 0x08026C8C turns 0x84 (bit 7) into 0x7F; 0x08094AB4
  (from the player main 0x08094780) counts it down when 0x03003AE8 & 3 == 0, the last step
  (1 -> 0) at once with the level music back. mGBA: 0 about 503 frames after the press.
* While 0x03003CF8 != 0, 0x08045E0C (the player's probes 0x08099FB8 and the objects'
  0x08046194) reads tile ids 0x08169F38 [0x40, 0x67, 0x66, 0x05] as 0x08169F3C [0x67,
  0x40, 0x40, 0x40]: coins are bricks and bricks (and 0x66 / 0x05) coins; the VBlank tile
  animation 0x080016DC copies the coin frames over the brick tiles and the brick over the
  coin tiles. Collected, a brick-coin leaves the blank tile; the map itself never changes.
  Port: `Level::seen` / `set_pswitch`, `Game::pswitch`; Bevy draws `seen`. Not ported:
  the music.
* Which probes press it: 0x08172BE3[(0x03007820 + 0x32 ? 0x20 : 0) + probe - 3 + player
  +0x8E] == 1, probes 0 / 1 only (and no tile change 9 pending, 0x03003CF5). The probe
  loops set +0x8E = the first table entry >> 1. With slopes (0x03003CF4, 0x0809A190):
  0x0809A7E8 (entries 0x16 small or crouching / 6, +8 by 0x0809A7E8's side rule) via
  0x0809B508, which sets +0x32 = 1: only probe 0, (dy 0x20, dx 8) from 0x08172DB7, gives
  1 (probe 1, the head, gives 2); its second pass 0x0809E528 calls 0x0809A450 only for
  high-plane tiles. Without slopes: 0x0809E40C (entries 0x26 / 6, +0x10 rising, +8 by
  0x080A1D78), +0x32 left 0 by 0x08094780: probes 0 and 1 are the feet (dy 0x20, dx 4 /
  0xB) and both give 1; rising, they are the head (dy 6) and give 2. There is no ground
  check: the feet probe is in the switch only once he stands on it. mGBA, a switch poked
  at 1-1's (127, 22), big Mario dropped from y 0x110: pressed on the landing frame (y
  0x140) for frame x 0x7E5..0x7FB; 1-2's at (75, 22) from y 0x138: x 0x4A8..0x4B7. The
  port (`Game::step_pswitch`): identical in both.
* The shake: 0x0809A450 sets 0x03007820 + 0x0B = 0x10; 0x08095790 (the player main
  0x080952F0, after the collision, so from the press frame) while it is set: -1, offset
  0x08172C2C[(the value before & 3) | 4 when camera y >= 0x20 and ((y - 0x20) & 0x80 or
  y >= +0xCA - 0xA2)] = (0, 2, 3, 1 | 0, -2, -3, -1), added to 0x03003CE0 (the objects'
  camera y, set again each frame) and kept in 0x03003768 (0 otherwise), which the VBlank
  0x0800092C adds to BG1's VOFS (BG2 / BG3 scroll from 0x0300375C, except scene 0x12's
  clouds); +0x95 1 / 2 (not the P-switch's) also moves the player. mGBA (1-1, camera y
  0x110): 0x03003768 = 0, -1, -3, -2 four times from the press frame, then 0; 0x03003CE0
  = 0x110 + it. Port: `Game::shake` / `shake_y`; Bevy moves its camera by it and keeps the
  far layers' scroll.

### Bump-block object, type 6 (init 0x08084EB8, main 0x08084FBC)
* Timer 10 -> 1. On the first frame it spawns object type 0x08170340[result & 0xF]
  (5 -> **0x0D growth item**, 3 -> 0x1E for a big player).
* Speed per timer value: 0x08170377 (0, -64, -64, -48, -32, -16, 0, 16, 32, 48, 64 in 1/16 px).
* On the last frame the cell is written via kind 0x0817036D[result >> 4] -> metatile
  0x0813AA00[kind - 1]: for 0x61/0x63 kind 8 -> **0x5F (used block)**.

### Growth item, object type 0x0D (init 0x0804E480, main 0x0804EA38)
* Object state routines: 0x0816948C; per-type init 0x08168604, main 0x08168AB8.
* Emerge timer starts at 0x3D. From 0x2D (sound 0x6C) it rises 1 px every 3 frames. Hit from
  below, the bump spawns it 1 px above the cell (0x08084FBC: y - 0x100), so it ends 15 px
  up on top of the block. The grace timer +0x24 = 0x10 counts down meanwhile (recorded).
* The star (0x0804E984) jumps on the frame its rise ends: speed 0xC8 moves it, then gravity
  (+3); landing snaps it without moving and sets 0xC0. The port moves after its gravity, so
  it stores both speeds 3 lower (recorded in mGBA, 1-2's star block from below and above).
* Then it walks at speed byte 0x10 = 1 px/frame, away from the player (0x0804E08C), turns at walls.
* Touching the player (0x0804A1F8) makes a small player big.
* Not decoded yet: grow animation.
* Object gravity (shared, 0x08049EC0): vertical speed byte += 0x08169D9E[in water] (3 / 1),
  capped at 0x08169D9C[in water] (64 / 16) while falling, in 1/16 px per frame.
  0x08045384 is the landing routine (snap to the ground, speed 0).

### Coin from a coin block (behaviour 4 -> 0x080A03A8)
* Increments the coin counters, then 0x0808A688 takes a free slot of 4 coin-pop slots
  (0x10 bytes each at 0x03007848 + 0x8AC..0x8DC; update loop 0x0808AA20, called each frame).
* 0x080A03A8 sets the coin's point 0x03003AD4 = (probe y low 0x03003AE1, probe x low
  0x03003AE3 | 4); the probe point is y 0x03003AE0:AE1, x 0x03003AE2:AE3 (x cell-aligned).
* The probe point by hitter: the head's line (above); the tail's 0x0809A748 -> 0x08099FB8
  keeps frame y + 0x08172DF8[i] (0x18; 0x14 for +0x37 = 7) unaligned, so the coin starts at
  the frame's top (mGBA, World 1-3's coin block (33, 24), raccoon at frame (0x21E, 0x170)
  facing left: the spin turns him and the probe x - 7 hits it; coin y 0x170, first seen
  0x16C); a sliding shell's 0x08042FF0 copies the wall probe's cell (0x03007848 +
  0xBE1..BE4: 0x08045FE4 stores y & 0xF0), so from the block's top. 0x0809FC1C aligns
  0x03003AE1 only after the behaviour ran.
* Init 0x0808A62C: in screen pixels (x 0x03003750, y 0x03003CE0), y = probe y - 0x18, x =
  cell x + 4, speed -4 px/frame (+0xD = 0xFC), counter +0xE = 1, +0xC = 1 (in use), sound
  0x5F. A head hit's probe y is the head's line at the hit, inside the block: mGBA 1-1,
  small Mario under the block at row 22 (0x160-0x16F) jumping from the ground: 0x16D, the
  coin's first screen y 0x45 with camera 0x110 (11 px above the block's top, not 24).
* Update 0x0808A974 (slots 3..0 by 0x0808AA20, 0x03007848 + 0xBD0 = slot): unless the
  speed is 5: counter + 1, y += speed; the speed + 1 when the counter & 3 == 0 or (speed 4
  and the counter even: `(+0xC & 0x1FF00) == 0x400`); going from 4 to 5 ends the spin:
  +8 = y, counter 0, 0x080934B4. Then x -= the camera's x step (0x03003877); a screen x low
  byte >= 0xF8 frees the slot (0x0808A6D4: +0xC = 0), else 0x0808A958 draws it (speed 5:
  0x0808A6DC, else the spin 0x0808A7F8). Spin: 33 frames, rises 36 px, ends 4 px above its
  start (run in Unicorn, and in mGBA's 1-1: slot 3 from counter 2 at y 0x41 to the end).
  (0x03007848 + 0xBD1 set: no motion, the draws move y by 0x03003876 instead.)
* 0x080934B4: popup slot 0x0809347C (the first free of 14..0 at 0x03007848 + 0xAFC, else
  4): type 5 (100 points), timer 0x30, +0xA = 0, y = the coin's screen y kept in 5..0x98,
  x = coin x - 4; it is made after this frame's popup update (0x08093A48), so mGBA shows it
  49 frames (timer 0x30..0).
* The follow-up 0x0808A6DC (speed 5): OAM entry = slot, y = +8 (0xC0 when screen y + 0x10
  is above 0xBF), x = coin x - 4, 16x16 (attr1 0x4000), tile 0x081709C6[counter & 0xF]
  (0x210 x4, 0x212 x4, 0x214 x8: a sparkle, a ring, scattered dots), priority 1, palette
  0 (left from the spin's entry); counter + 1 after the draw, at 16 the slot is freed:
  16 frames. mGBA (1-1): OAM (65, 115) tiles 0x210 / 0x212 / 0x214, the slot free 15
  frames after the end, as the Unicorn run of 0x0808A974.
* Port: `blocks::CoinPop` (x is the ROM's x - 4, the block's column; `new(tx, probe y)`
  from `Player::head_probe_y` for a head hit, `Player::tail_probe_y` for a tail hit,
  `at_block` for a shell's), `CoinPopStep`, `follow_up_sprite`; `Game::step_coin_pops`
  (popup via `Status::popup_at`, `ScorePopup::fresh`); `step_wand` puts the follow-ups
  first in `obj_sprites` (OAM 0-3), drawn from the level's OBJ bank. Bevy draws only
  spinning coins from `coin_spin.png`. Tests `coin_pop_rises_falls_and_disappears`,
  `coin_pop_popup_stays_on_the_screen_and_scrolling_off_frees_it`.
* Drawing 0x0808A7F8: spin frame f = (counter >> 2) & 3, OBJ tile 0x0816B954[f]
  (0x18, 0x1A, 0x1B, 0x1A), h-flip 0x0816B958[f] bit 0 (frame 1); frame 0 is a 16x16
  sprite at x - 4, frames 1-3 are 8x16; OBJ palette 0; OBJ tiles use 2D mapping
  (32 tiles per row). `sma4-extract` renders them to `objects/coin_spin.png`.

## Walking enemy (object type 0x72)
Enemy lists (0x08136B14[id], copied by 0x08004F38): one header byte, then records
`[type hi, type lo, column, row]` until 0xFF, each followed by the extra bytes its type asks
for: types < 0x160 take one if 0x0816A9CA[type] bit 2 is set and a second if bit 3 is;
0x160..0x18F the same with 0x0816ABF1[type] bits 0 / 1; 0x1AB always one. (1-2's list has
such records: 0xE0 / 0xE1 / 0xF4 take two.) 1-1 uses list 0x4F (world map table
0x08133AD0). Types 0x6C/0x6E/0x72 share main 0x08053704.
* Init 0x080533A0: direction flag 0x0816E568[side of player (0x08049F48)], so it walks
  toward the player.
* Main 0x08053704: speed byte 0x0816E586[dir (+2 on slopes)] = -8, 8, -6, 6 (1/16 px/frame);
  turns at walls (0x0804A01C flips +0x1A bit 6); 0x6E/0x7E variants hop (not ported).
* Contact 0x080493AC -> 0x08048F80: stomp when the player's 32 px frame is >= 19 px above
  the enemy (18 if the enemy moves up fast), i.e. feet within the enemy's top 13 px;
  otherwise 0x08048E8C hurts the player.
* Stomp 0x08048B3C: sound 0x7E, points (0x08093654), player speed byte 0xC0 (0x0809D7C8),
  enemy -> state 3 -> (flag 0x10 in 0x0816A3E8) state 7 with timer 0x10: flat for 16 frames,
  then removed (0x08044EE0).
* Spawn window (0x08044AF0 -> 0x0804C92C -> 0x0804BC6C, every frame): spawn column x =
  (camera x 0x03003750 + 0x08169DD0[0x03003AFE]) & 0xFFF0, i.e. camera + 0x110 while the
  camera scrolls right (0x03003AFE = 0, set by 0x0809869C) and camera - 0x30 while it
  scrolls left (1); 0x10 px less when 0x03007848 + 0xCC4 and + 0xBB8 > 7 (not ported). The list's
  per-page first-record index (0x03007848 + 0xC0E[x >> 8], pages up to 0x03003AE6) finds
  the records; those on exactly that column whose flag 0x020038A0[i] is not negative
  (not already out) go to the spawner 0x0804B768 (0x0804BBE0 adds a row test in vertical
  areas, 0x03007848 + 0xDEA). Level start (end of 0x0804C440): 0x03003AFE = 1 and the
  camera stepped from camera - 0x10 to camera + 0x140 by 16, calling 0x0804BC6C twice per
  step: every column from camera - 0x40 to camera + 0x110 spawns at once. The goal card
  (0x41) comes from the list the same way.
* Not decoded yet: post-hit invulnerability length. Gravity: see items.
* Draw 0x08053664 -> 0x080484C4/0x080484D4 -> 0x0804821C: two 8x16 OBJs at x and x+8,
  tiles 0x0816B4A0[type] + frame*4 (u16 left, u16 right; 0x72: 10C/10D, 10D/10C, -, 14C/14C),
  palette 0x0816A770[type] & 7 (= 1). Mirror mode (0x0816E598[+0xBE6] bit 0x10) h-flips the
  right OBJ. Frame +0x17 = (+0x3A >> 2) & 1; +0x3A ticks when +0x35 += 0x0816E581[2] = 0x80
  wraps, so the frame toggles every 8 frames. Squished: state 7 sets frame 3 (0x080470B8).

## Player physics (classic mode: 0x03002D53 bit 0 and 0x03003A2F clear, Mario)
Speeds are signed bytes in 1/16 px per frame (player +0x1C x, +0x1D y); y += vy << 4.
* Horizontal 0x08096884: target speed 0x08172C82 walk 0x18, B held 0x08172C84 run 0x28,
  P-meter full 0x08172C86 0x38 (both bytes per character). 0x08096D24(index) adds
  0x08172C96[index] (u16, 1/256 units) through the dither byte 0x03003CED, which the player
  main 0x08094780 steps as (x & 0xF0) + 0x70 every frame: speed += (dither + v) >> 8.
  Index = form*8 (+4 with B): +0 friction (small 0xFF60, others 0xFF20), +1 accel 0xE0,
  +2 skid 0x200 (holding against the motion). No direction: friction on the ground only.
  At the target speed: nothing; above it: friction on the ground, nothing in the air.
* Jump 0x08096F9C on A (pressed, 0x03003AEC): vy = -0x38 - 0x0813DD3C[|vx| >> 4]
  (0,2,4,8,0x10,0x18,..). Gravity +5, or +1 while vy < -0x20 with A held. Fall cap 0x40
  (0x080A3678).
* P-meter 0x03003C9F, 0x0809F9A0 after the movement: running flag +0x53 (B, on the ground,
  |vx| >= 0x28); timer +0x69: running -> meter = meter << 1 | 1 every 8 frames; full and
  running -> re-arm 0x10; otherwise meter >>= 1 every 0x18 frames and +0x1F cleared.
  Take-off flag +0x1F: B, on the ground, |vx| >= 0x18, holding the way it moves, +0x69
  == 0, meter > 0x3E. On a jump with a full meter and +0x1F: flight timer +0x20 = 0x80
  (0x0809D72C), counted down on odd frames; at 0 the meter empties.
* Player timers +0x64..+0x70 count down every frame in 0x08094780.

## Level background scene (BG2)
* Level init 0x08016434: BG CNT DA4 = 0x9400 (BG0 status bar), DA6 = 0xD801 (BG1 level,
  char block 0, map 0xC000, 512x512), DA8 = 0xDC02 (BG2 scene, char block 0, map 0xE000,
  512x512), DAA = 0x960B (BG3); DISPCNT 0x1F00. The BG gfx loader 0x0802E860 puts every
  BG tile (scene ones too) relative to BG1's char base.
* Level loader 0x08014F20 -> 0x08025460: scene = header byte 10 (0x03003BBF); data
  0x08139A2C[scene]: byte 0 -> 0x03003BA4 (scene palette), byte 1 -> 0x03003BBD (follow
  y); loader 0x08139C90[scene] unpacks the 64x64 map into 0x0201C000 (scene 5, 1-1:
  LZ77 0x08221738; scene 10, 1-2: 0x0822246C; e-Reader variants for 0x03003A2F) and
  0x080245B4 sets BG2 priority 3, BG3 2. The map is copied to BG2's screen base, shifted
  by 0x03003DC6 (set by level object 0x0801A3E8; 0 in World 1).
* Palettes 0x080085AC -> 0x08007E00 -> 0x08007D2C: BG palettes 1-2 from 0x08132744[0x03003BA4],
  two colours from 0x0821D3E0[0x0300386A]. Header vars: 0x03003869 = byte 5 & 3,
  0x0300386A = (byte 5 >> 2) & 7, 0x03003B99 / 0x03003B9A = byte 9 high / low nibble.
* Scroll (player loop 0x0809869C, VBlank 0x0800092C): BG2HOFS = 0x03003758 = camera x >> 1;
  BG2VOFS = 0x0300375C + 0x03003DC6, 0x0300375C = camera y - (camera y >> 2) + 8 (camera y
  when 0x03003BBD). Scenes 2, 0x23 and modes 0x03003B9A != 0 have their own rules
  (not ported, except scene 0x12 below).
* Scene 0x12 (the clouds; World 1-5's sky area 0x154 and most bonus-sky areas, header byte
  9 = 0x2C: mode 0xC): its loader 0x08024620 unpacks nothing. The level init 0x08016434
  calls 0x080257BC -> 0x080245F0, which unpacks LZ77 0x0822123C (0x2000 bytes, the whole
  64x64 map) straight into BG2's screen block, and 0x08015BD4 fills BG3 with 0x90FD
  (transparent). Scroll (VBlank 0x0800092C, mode != 0): BG2HOFS = 0x03003AB4 = camera x
  >> 1, BG2VOFS = 0x03003BA2 + 0x20 + 0x03003DC6, 0x03003BA2 = y - (y >> 3) with y the
  BG1 y (camera y + 0x03003768). Mode 0 (level 0x14B) uses 0x03003BA6 / 0x03003BA8 (not
  ported). Checked in mGBA in 0x154: BG2CNT 0xDC02, camera (0x68, 0x110) -> BG2 scroll
  (0x34, 0x10E). BG2 drawn from its VRAM has the extracted image's shapes and transparency
  exactly; its colours differed only by the colour-curve row (see "Colours"; the port now
  uses row 1): the extracted colours mapped back through 0x08132DE4 row 0 and forward
  through row 1 gave all 262144 pixels exactly. The extractor had read the scene buffer 0x0201C000, empty for
  this scene, so the port drew tile 0 everywhere.
* Getting there (checked by playing both the port and the ROM in mGBA with the same
  buttons from column 56, row 15, big / small Mario): 1-5's hidden block is metatile 0x46 at
  column 57, row 12 (result high nibble 0x10 -> kind 6 -> metatile 0x71, the orange note
  block), at the top of the narrow shaft; jump into it from below, land on it, press A
  during its bounce: sky flight (+0x27 = 0x80), out of the top into 0x154. Both reach x
  908, y 90 on the same frame.
* World 1-5's main area also shows a far background on BG3 (BG3CNT 0x960B: char block 2,
  map 0xB000, 256x512; seen in mGBA at column 56): blue at the top, olive arches and a dark
  fill below, behind BG2's open arches. Ported, see "Far background (BG3)".

## Far background (BG3)
* The level init 0x08016434 calls 0x081378AC[scene mode 0x03003B9A] after the scene
  loader. Modes 0, 4 and 0xC (0x08015BD4): scene 0x12 fills BG3 with 0x90FD (transparent),
  any other scene turns BG3 off (DISPCNT shadow 0x03002D84 &= ~0x800). Others unpack a map
  into 0x0201C000 and copy it to BG3's screen block (0x080257DC: 0x1000 bytes, shifted by
  0x03003DC8 / 0x03003B9E, both 0 in World 1): mode 2 0x08025F10 (LZ77 0x08239594; level 0
  / 0x18 0x0823AF48, 0x21A its own), 9 0x08025BCC, 0xA 0x08025DD4 (LZ77 0x08239A28), 0xF
  0x08025AB4, 3 0x08025E10 (the airship's sky), 8 0x08025E88 (BG3CNT high byte 0x5E).
  Tiles: char block 2 (0x06008000), loaded with the rest by 0x0802E860.
* World 1: mode 2 in 1-1, 1-2, 1-3, 1-6, 0x27, 0x31, the Hammer Bro arenas 0x4E / 0x4F
  (clouds); mode 9 in the fortress 0x1CB / 0x1CC (dark green pillars and arches); 0xA in
  1-5 (0x82); 8 in 0x202; 0 / 0xC elsewhere.
* Mode 8 (0x08025E88, the airship's intro 0x202): LZ77 0x0823A2EC (512x256, palette 0) to
  0x0201C000 -> BG3 (0x080257DC), BG3CNT 0x5609 at run time (priority 1, char block 2;
  BG1 is priority 1 too and wins), BLDCNT 0x2448 (BG3 over BG2 + backdrop), BLDALPHA
  0x080A. VBlank: BG3 x camera >> 3 (0x03003BBE = 1), y 0x17. Extracted with the intro as
  `castle/intro_clouds.png` (pre-mixed like the deck's front clouds), drawn by
  `sma4-bevy/src/castle.rs` between the level's tiles and its background.
* Priority: the level init sets BG2CNT 0xDC02 / BG3CNT 0x960B (2 / 3, BG3 behind); scene
  loaders that call 0x080245B4 (scenes 5, 0xA, 0xF, ...; not scene 4 or 6) set 2 / 3 the
  other way: 1-1's clouds are in front of BG2's hills (mGBA: BG2CNT 0xDC03, BG3CNT 0x960A).
* Scroll (VBlank 0x0800092C, BG3 = 0x03003760 / 0x03003764): mode 2 (not level 0x21A):
  x = 0x03003758 (BG2's, camera x >> 1), y = 0x03003BA2 + 0x20 with 0x03003BA2 = y - (y >> 3)
  of the BG1 y (camera y + 0x03003768); modes 9, 0xA, 0xF: x = camera x >> 2, y = 0x0300375C
  (BG2's y) + 0x11; mode 8: y 0x17, x camera x (>> 3 with 0x03003BBE). Measured in mGBA:
  1-5 camera (0x198, 0x110) -> BG2 (0xCC, 0x110), BG3 (0x66, 0x121); camera (0x344, 0xB3)
  -> BG3 (0xD1, 0xC4); 1-1 camera (0, 0x110) -> BG3 (0, 0x10E); fortress (0, 0x100) ->
  BG3 (0, 0x111).
* Port: the extractor runs the mode's routine after the scene (modes 2, 9, 0xA, 0xF) and
  draws BG3 from its screen block over char block 2 (`levels/level_XXX_far.png`, level
  magic `SMA4LV1A`); `sma4-bevy/src/level.rs` (`far_scroll`) wraps it every 256 x 512 px.
  Checked in mGBA (1-5, 1-1, the fortress): BG3 rendered from VRAM matches the extracted
  image in every pixel's transparency, and every colour once mapped back through
  0x08132DE4 row 0 and forward through row 1 (the GBA's colour curve, which the port now
  extracts with).

## Skid (0x08097800) and skid dust (0x0808C270)
* +0x63 = direction of the motion (0x0809588C: 2 moving right, 1 left, 0 still). The
  ground pose routine picks the skid pose 0x0813DE41[form != 0] (0x41 small, 0x30 the
  others) when +0x4C == 0, the speed byte is not -1..1, (+0x63 << 4) & held (holding the
  other way), +0x3E == 0 and on the ground (+0x35 == 0). If both dust slots are free, slot
  0 (0x03003890) = 0x10, x 0x03003894 = player x, y 0x0300389C = player y, 0x030038A4 =
  facing (+0x60, 0x40 = right).
* 0x0808C270 (each frame, while the pose is 0x41 / 0x30 or a slot is live; sound 5 while
  skidding): slots 1 then 0 age by one (low nibble). At age 4 and still skidding, the other
  slot = its own number + 0x10 (stays 0x40), age 0, at the player's position now; at age
  8 a slot ends. A slot restarted after its own turn in the loop is drawn at age 0, so puffs
  come 3 and 4 frames apart.
* Draw: 8x8 OBJ, tile u16 0x08170A88[age >> 1] (0x21D, 0x21E, 0x23D, 0x23E; the last two
  are blank in a level's OBJ VRAM), palette 0, priority 1 (2 when 0x03003D06), x = slot x +
  0x08170A80[(facing right) * 4 + number - 1] (-1, 2, 5, 8 / 8, 5, 2, -1), y = slot y +
  0x1A.

## Slopes (SMB3's slope collision)
* 0x080A1CEC sets 0x03003CF4 (slopes on) for tilesets 3 (hills) and 14 (underground), and 5
  when 0x030037DA == 2 (not traced). The player's collision 0x0809A190 then runs the slope
  pass 0x0809A7E8, then the flat pass 0x0809AE58 from the saved pre-move state; the flat
  floor/wall checks only apply to probes on special second-plane tiles (+0x3F, ids >=
  0x126; 0x0809A394 / 0x0809A41C), so in practice the slope pass decides.
* Probe 0x08099FB8 -> 0x080A3760: shape 0x030038BB = 0x08169E68[id >> 6][id - top[q]]
  (only in tilesets 3 / 14; second-plane ids mapped through 0x0813E174 first), copied per
  probe to 0x03007848 + 0xBF9 + probe.
* Probe offsets 0x08172DB7 (y, x pairs from the 16x32 frame's top-left; +8 for the right
  side): feet (0x20, 8); head (5, 8) big / (0x12, 8) small; walls (0x18, 3 / 0xD) and
  (0x0C / 0x17, 3 / 0xD). So walls are never probed in the lowest 8 px.
* Heightmaps 0x0816A029 (+0x30 of the player, 16 bytes per shape, indexed by (x + 8) & 15):
  low nibble = floor offset in the tile, high nibble = ceiling. Shapes: 0 none, 1 45 deg up
  to the right, 2 45 deg down, 3 solid, 4 fill under a slope, 7 flat top, 0xC/0xD gentle up
  (lower / upper half), 0xE/0xF gentle down, 5/6/0x11-0x14 ceilings. 0x08172DE3[shape] != 0:
  no floor (0, ceilings, 8, 9, 0xB, 0x10).
* Floor: feet probe shape 4 or 8 -> set y into the tile above and probe again; shape 0, on
  the ground (+0x35 clear) and (y & 15) >= 10 -> probe the tile below (follows a slope down).
  Then y & 15 = floor offset (on the ground always; in the air only once y & 15 >= it), land
  0x080A3A5C.
* Push 0x0816A179[shape] (shape 1: -3, 2: +3, 0xC/0xD: -2, 0xE/0xF: +2), kept on landing
  in +0x46 (not in the water) while the speed is not 0. 0x03003CE4 = (push ^ vx) & 0x80
  (pushing against the motion), set on every landing, in the water too (before 0x0809A7E8
  returns for it): the horizontal routine 0x08096884 then targets 0x08172C8A[10] = 0x0D,
  with B [1] = 0x16, skips the P-meter running input and steps the walk cycle (+0x4B) twice.
* x move 0x080A35A0 (from 0x0809588C): +0x46 is added to the speed byte for the move and
  taken off again; the sum is held within +/-0x40 (+0x8A >> 2), so the speed keeps 0x40 -
  push at the top.
* Slide (+0x28, checked in mGBA on 1-2's hills): 0x0809A7E8 after a landing, not in the
  water: with +0x28 = 0, the push not 0 and 0x03003AEA & 0xB0 == 0x80 (Down without Left /
  Right) a slide starts (pose 0x08097A94: 0x33 small, 0x31 others; skid dust 0x08091150);
  each frame +0x28 += push unless going up a slope against the slide, held within +/-0x40,
  then 1 toward 0, and the speed byte = +0x28. On flat ground it just runs down. 0x08097800
  (before the handlers, so with the air flag of the last collision) ends it in the air or
  with Left / Right / Up held; the frame he slides off an edge still shows the slide pose,
  a jump's pose replaces it. World 1-5 starts sliding: header byte 7 bits 7-5 (start kind)
  -> +0x28 on entering (0x08094E4C), with the feet probe (8, 0x21) deciding the ground.
* Sliding into objects (0x080493AC): 0x08048F80 counts the player as above an object once
  his frame is 0xE px over it (0x13 otherwise) and lets a slide stomp even on the ground;
  the stomp 0x08048B3C scores the chain (+0x5A) but zeroes the bounce. Whatever that did,
  unless the object is left in state 2, 0x0804955C (no points while sliding) and then
  0x080493AC knock it out: state 6, speed byte 0xB4 + (0x03003879[slot] & 0x1F), across
  0x08169D80[side] = -8 / 8 (x 1.5 in water) + player speed >> 1, +0x24 = 0xC. Checked in
  mGBA with the slide byte poked in 1-1: the Goomba flies off, 100 points, no bounce.
* Ceiling (no floor under the feet, a shape at the head): the head's line in its cell is
  pushed down to the height map's high nibble when above it; a rise stops (sound 0x60,
  speed byte 0 or the water's 0x03003BBA). Checked in mGBA under 1-5's cave roof (shapes 5,
  6, 8), small and big.
* Walls in the slope pass: 0x0809A31C(2) on the two wall probes against the solid
  threshold; pushes the player out 1 px a frame and stops vx (and the slide) when moving
  into it (0x0809E664, also used by the flat collision 0x0809A190; with player +0x70 set
  it snaps to the 16 px grid instead: see Larry Koopa).
* The wall stop's frame: the ROM updates the speed, moves by the old one, then pushes, so
  the push clears the speed just updated. The port moves by the new speed, so its push
  clears the next frame's speed, after that frame's update (`Player::wall_stop`). Held
  into a wall the speed then runs 0, 0, 1, 2, ... up to the next push (frog 0, 0, 2, ...),
  never 0, 1, 2. The side probed is picked (0x080A1D78) from the speed before 0x0809E664
  clears it. mGBA, 1-5's pipe at x 748 (small, big, frog) and 1-1's first pipe (cols
  0x16-0x17, small and big, both sides, with and without B): identical every frame.
* Side probes and push in a level without slopes (0x0809E40C, offsets 0x08172D77 (y, x)
  by 0x080A1D78's index; checked in mGBA, 1-1): big x 0xE right / 1 left, y 0xE and 0x1B;
  small (form 0 or +0x48) x 0xD / 2, y 0x14 and 0x1B. 0x0809E664's last branch pushes away
  from the side probed (+0x8E bit 2) until x + 0x08172DDD[side + 2 if small] (0xE / 2 big,
  0xD / 3 small) is on the 16 px grid. The port used to stop the player flush against the
  wall's tile; the ROM overlaps it by a pixel or two and pushes back 1 px a frame. In 1-5
  (slopes) the port keeps its earlier probes (x 0xD / 3, y 0x17 / 0xC and 0x18) and push
  (toward the cell's nearer side, x + 0xD / 4), which match mGBA at the pipe there while
  the table's are a pixel off: 0x0809E664 has another branch for probe cells of kind 0x15 /
  0x16 (8 px alignment, x & 7) that is not decoded.
* Left end of a level (mGBA, 1-1 and 1-2, any camera; both collision kinds): after the
  move, if the frame was at x 4 or less before it and the player moved left, the speed
  stops and a frame left of 4 is put back at 4 with its fraction (0x3A0 -> 0x220 ->
  0x420); Left then no longer moves him. (0x080A35A0 also holds the frame at +0xA0, which
  is 0 in these levels.)
* Order: the ROM moves, runs the handlers, then collides; the port runs the handlers,
  moves, then collides, a frame ahead. So a jump or stroke from a slope leaves from the
  moved y, before the slope pass followed the floor (`Player::floor_snap`); a landing the
  pass refused only for rising lands once the next update stops the rise
  (`Player::late_landing`); probes of the handlers (wading) use the moved position.
* Wading (0x08096884, out of the water): the probe at frame (8, 0x1D) in the water and the
  one at (8, 0x14 small / 8) not -> the swimming table 0x08172C96: on the ground index 0x40
  up to 0x08172C88[char] << 1 = 0x10 (the frog, +0x37 = 4: his walk top 0x08172C82 = 0x18,
  with B 0x08172C84 = 0x28, at P-speed 0x03003C9F = 0x7F 0x08172C86 = 0x38), in the air
  0x44 up to 0x18; before the uphill and
  P-meter code (+0x4D marks it; 0x0809F7E0 on entering / leaving, not ported). The water
  test 0x080A1E60 counts solid ids as water by tileset (0x0817341C[tileset - 1]): 1, 2, 5,
  6, 9, 11, 13: 0xDB-0xE1; 3, 12: 0xC2-0xE8 but 0xD7; 4, 14: 0xDB-0xEF; 8: 0x7B-0x7F and
  0xDB-0xE0; others none. So 1-5's slopes into the pools are wading ground.
* Crouch +0x48 (0x0809588C, first thing each frame): 0 for the small form, while sliding,
  with Micro-Goombas on (*0x03007820) or holding (+0x4F); on the ground (+0x35 clear): 0 on
  a slope pushing a moving player (0x03003CF4 and +0x46), else the form when 0x03003AEA &
  0xF0 == 0x80 (Down alone) or 0x0809F0F4 (already crouched, standing on an object
  0x030038C5: solid at frame (8, 0x0A), or on one moving across (+0x10) solid at (0x0E,
  0x0E) moving right / (1, 0x0E) left), else 0; in the air it is kept, and cleared in the water. Crouched, the probes
  and boxes are the small form's (slope pass, water and scenery probes 0x14, wading, the
  water leap 0xCC). Poses seen in mGBA: 0x0F big and fire, 0x07 raccoon; in the air the
  raccoon shows 0x0813DE9B[+0x65 >> 2] (0xB0, 0xAF, 0xAE: the tail wag, 0x080981C4), the
  others keep 0x0F (0x080983F8 skips them). Standing still on a slope, Down crouches for a frame
  and then slides (+0x46 is only kept while moving); the slide pose shows. Checked frame by
  frame: 1-1 (forms 1-3), crouch-jumps under 1-5's cave roof, 1-2's slopes.

## Enemies on slopes (0x08045ABC, slope tilesets)
Checked against the ROM's own code: the extractor's Unicorn machine loads 1-2 and runs the
real mains 0x08053704 / 0x08053E9C / 0x0805425C and the projectile loop 0x0808FBD0 frame
by frame; the port matches them pixel for pixel.
* 0x08049EC0 (most walkers): move x, move y, collide (0x08045ABC), then speed += 3 up to
  0x40. Probes 0x08169E78 (dy, dx) for class 8 (0x0816A2BB[type] & 0xF8): feet (16, 8),
  head (0, 8), walls (9, 0) / (9, 15); in a slope tileset after a frame on the ground
  (0x03007848 + 0xBE7 bit 2) the walls are (2, 1) / (2, 14) (class 0x68), so the slope
  underfoot never counts. Wall = solid threshold; nothing is pushed out.
* Floor (speed >= 0), feet tile at least top-solid: ids 0xA8 / 0xAA / 0x37 / 0xAB (the
  ground under slopes) go to 0x08045430: y = tile top - 1, test again (0x08045DF4); this is
  how an enemy steps onto a slope from below. Otherwise shape 0x08169E68 (0xBF9);
  0x0816955C[shape] = 0x80 means no floor, else the steepness (-2 / +2 at 45 degrees,
  -1 / +1 gentle, 0 flat). Lands once the feet's depth d = y & 15 is > 11 or >= the
  height map's low nibble h (0x0816A029[shape][(x + 8) & 15]); 0xBD9 = h for the snap
  0x08045384 (y = (y & ~15) + h, speed 0).
* On landing: +0x33 = (speed byte >> 4, or 1 if 0), 0 when flat, negated when the
  steepness is negative; 0xC02 = d (the depth before the snap), negated when moving left.
  Not landing (0x0804545C): y += +0x33 once, +0x33 = 0, test again: an enemy walking down
  a slope stays on it. A stale +0x33 after turning round on a slope lifts the enemy 1 px
  and it falls for a few frames (the ROM does this too).
* Goomba main 0x08053704: speed 0x0816E586[dir + 2 if +0x3E < 0] (+/-8, +/-6), +0x3E =
  0xC02 of the last frame: walking left on a slope (d != 0) is slower. Walk cycle: +0x35
  += 0x0816E581[(0xC02 + 2) & 0xFF], +0x3A += 1 on the carry, frame (+0x3A >> 2) & 1; off
  the ground +0x3A = 1. Walls: 0x0816AAF7 bit 1 (0x72, 0x6C) step back x -= speed after the
  floor test (with a 0x10-frame turn cooldown +0x27), others only turn.
* The side test 0x08049F48 compares the left of the player's 16x32 frame with the
  object's x in 1/256 px: player to the right when the difference is >= 0.

## Fire Flower and Starman (items 0x19 and 0x0C)
* Block results: 2 -> 0x19 Fire Flower, 4 -> 0x0C star (0x08170340); behaviour 1 gives the
  mushroom to a small player, else the flower; behaviour 3 the star (0x03003D04 = 0x80).
* Flower init 0x0804E548: grace +0x24 = 0x10, rises out (+0x23 = 0x3D) unless stood on;
  main 0x0804EB00: rise (0x0804E118), gravity / landing (0x0804E348), speed x cleared while
  not falling: it stays on the block. Touch 0x0806B1E4: if not fire, flash +0x3F = 0x1F
  (objects and the player stop, the player cycles OBJ palettes 7, 1, 2, 3 each frame in
  0x080A6E0C) and form request +0x50 = 3 (form 2); 1000 points either way.
* Star init 0x0804E4E0: speed x 0x10 away from the player (0x0804E08C / 0x0804E0F4), out
  of a block hit from below speed y 0xC8 after the rise; main 0x0804E984: bounces at 0xC0
  on every landing, turns at walls. Frame +0x17 = 0x03003D04 & 3, palette 0x0816E3A0[..].
  Touch 0x0806B058 (+0x17 = 0): sound 0x3A, music 0x1A, star chain +0x107 = 0 unless a star
  runs, +0x3D = 0xE0, +0x25 = 0, +0x24 = 3.
* Star (+0x3D): 0x080A6E0C counts it down on odd frames (0xE0 -> 448 frames) while
  nothing is frozen; at 0x20 the level music returns; at 0 0x08090E94 ends the chain.
  0x08009180 each frame: +0x24 -1, below 0 reload 3 (+0x3D >= 0x40), 5 (0x1E..0x3F) or 6,
  and +0x25 += 1 (0 again below 5); 0x08009208 copies palette 0x08133210[+0x25 & 3] into
  OBJ palette 7 (0 = the player's own at 0x02000800). 0x0804A5F4 ignores hits.
  0x08048960: touching any object without +0x64 bit 0x400 with the star calls 0x080488E4:
  state 6, speed 0xC8 up and 0x081698C6[side] (-8 / 8, away), sound 0x7F, points popup
  min(+0x107, 8) + 5, +0x107 += 1.
* Player palette 0x0809FB54: OBJ palette 7 and 0x02000800 = 0x08173050[2 for fire, else
  the character] through 0x08007B5C.
* Hits (0x0804A5F4): fire and raccoon (forms 2, 3) become big.

## Fire Mario
* 0x0808C068: form 2 (or 6, hammer) and B newly pressed -> 0x0808BFEC: the first free of
  the player-projectile slots 0x03007848 + 0xAE8, + 0xAD4 (0x14 bytes, type +0x0C = 0
  free), sound 0x59. 0x0808BECC: type 1, x = player x + 1 px (left) / 7 px (right), y = +5
  px, speed y +0x30, x +/-0x30 (1/16 px); throw pose timer +0x67 = 0xB, poses
  0x0813DE9E[(+0x67 >> 2) (+3 in the air)] = 0E 11 10 / 34 35 36 (0x08098648).
* 0x0808BD64 runs both slots; type < 3 -> 0x0808B9F4: y += vy, +0x0F += 1, x += vx; every
  4th frame vy += 0x10 (cap 0x40). Screen x outside -0x10..0xFF: gone; screen y outside
  -0x20..0xBF: gone below, untouched above. Then 0x0808B028: wall probe 0x0808AE98 at (x or
  x + 8 moving right, y + 8) solid -> burst (type 3, sound 0x60); floor at (x, y + 0xE):
  top-solid within its top 5 px -> bounce 0x0808AA6C (vy = 0x081709E6[0] = -0x30, +0x0F =
  3); in slope tilesets 0x0808AB50 uses the height map: no floor -> burst, flat -0x30,
  against the slope -0x50, with it -0x20; solid: +0x0E += 1, the 2nd in a row bursts,
  else y -= 2 px and bounce (0x37 / 0xAB / 0xF9, the ground under slopes, just bounce).
* 0x0808B648 -> 0x0808B2F0 on live objects (state table 0x0816A020) without +0x64 bit
  0x100: box 0x08169F44[+0x64 & 0x3F] with the fireball 8 px / 0xE px leeway; bit 0x200 =
  fire-proof (burst only); else the fireball bursts and the object: +0x36 > 0 loses one,
  otherwise speed 0xCC up and 0x0C the fireball's way, 100 points, state 6, sound 0x7F.
* Burst (types 3..0x10, 0x0808BC0C): 13 frames, tiles 0x08170A03[type >> 2] = 0x82, 0x80,
  0x81, 0x83 at x - 4. Drawn like the Venus fireball (tiles 0xC2 / 0xC3 by the frame counter
  >> 2, palette 1).
* Checked in the emulator: 0x0808BECC + 0x0808B9F4 on World 1-2 and the port give the same
  path, bounces and bursts frame for frame.
* `sma4-extract`: `player_form2.png` (Fire Mario, throw poses in cells 31-36 of every
  sheet), `player_form{0..3}_star{1..3}.png` (the star palettes, made by running 0x0809FB54
  and 0x08009208), `fire_flower.png`, `star.png`.

## Goomba pipes (enemy-list type 0x195, generator kind 6)
World 1-2 has three sideways pipes (tiles 0xB6-0xB9, the mouth on the right) with an
0x195 entry on the mouth's cell: (0x19, 0x13), (0x2B, 0x13), (0x8B, 0x14).
* Spawner 0x0804B768: types >= 0x190 are generators -> 0x0804B460(type - 0x18F): the eight
  generator slots at 0x03007848 + 0xA54 (0x10 bytes) shift down, the new one goes first:
  +0 x = column * 16, +4 y = row * 16, +8 kind, +9 list index, +0x0A timer = 0x60 (0 for
  kind 4). Slots are only dropped by the shift or a new level.
* 0x08090448 runs slots 7..0 each frame: timers +0x0A / +0x0B count down, then handler
  0x08170C80[kind - 1]; kinds 5 / 6 -> 0x0809006C.
* 0x0809006C: when +0x0A reaches 0 it reloads 0x70 and +0x0C += 1; if +0x0C & 3 != 0 it
  takes a free object slot among 4..0 (0x0804CB98) and keeps the Goomba only if the side
  test 0x08049F48 matches the kind (kind 6: player right of the mouth, kind 5: left):
  x = generator x, y = generator y - 3, +0x1A = 0x08170C7C[side] (0x40: walks right), type
  0x72 (0x71 when 0x03002D53 bit 3), palette 1, +0x1C = 0x28.
* Goomba main 0x08053704 while +0x1C: count it down, move x only (no gravity or floor),
  +0x3A += 1, and the draw 0x08053664 sets +0x1A bit 4 (behind the scenery). So it slides
  out of the pipe 20 px, then falls and walks.
* Off-screen removal (main -> 0x0804A1C0 -> 0x0804A0C4 when +0x14 says off-screen): on
  alternate frames, x > camera + 0x120 or x < camera - 0x40 (table 0x08169DA8) removes the
  object. The port applies it to pipe Goombas only (list enemies don't respawn yet).
* Checked in the emulator: the real 0x08090448 + 0x08053704 on 1-2's first pipe and the
  port give the same Goombas, frame for frame.

## Micro-Goomba Paragoomba (type 0x74, main 0x0805425C)
1-2 has one at column 0x9D, row 0x19. Init 0x080533A0 (faces the player), palette
0x0816A770[0x74] & 7 = 1 (brown, like the Goomba). Main: body frame +0x17 = (+0x3A &
0x0816E57E[0xC02]) != 0 (mask 8 off slopes), draw 0x08053D88 (as 0x73), then phase
0x0816E5BC[+0x3B]:
* 0 (0x08054084): +0x3A += 1; speed +/-8 from +0x1A; 0x08049EC0 then speed -= 2. On the
  ground: faces the player every 0x40 of +0x3A, snaps; timer +0x23 = 0 -> phase 1, else
  wings +0x3C = 0 while the timer is >= 0x20, 8 below; in the air wings 8. Walls turn.
* 1 rising (0x08054120): wings += 3. If the player is below and the frame-top difference
  (low byte) is > 0x37: speed += 1, and when it was -1 -> phase 2, timer 0x80 (no move
  that frame); otherwise speed -0x10. Moves y, then 0x08053FBC: speed x toward
  0x0816E576 (+/-0x14) by 0x0816E574 (+/-1), faces the player every 0x40 of +0x1D, moves x
  and y again (so it rises 2 px a frame). Ground -> phase 0, timer 0x80; walls reverse;
  ceiling -> phase 2.
* 2 hovering (0x080541C4): timer 0 -> phase 0, timer 0x80 (it then falls). Wings += 2,
  +0x3A += 1; every (+0x3A & 0x1F) == 0 it drops a Micro-Goomba (0x08054028); speed y
  +8 / -8 by +0x3A bit 4; 0x08053FBC.
* Stomp: 0x0816966C[0x74] = 0x72.

## Micro-Goomba (projectile type 6, handler 0x0808D95C)
* 0x08054028 -> 0x0808C8FC: the highest free projectile slot (5..0, slots 0x03007848 +
  0x8EC + i * 0x18, shared with the fire plants' fireballs, which use 3..0); x, y = the
  Paragoomba's + 4 px; speeds 0. The loop 0x0808FB08 removes it when off-screen (x - 8..
  0xF8, y below 0xEC; above the view is kept for this type). It never touches the ground.
* +0x14 = 0, falling: x += vx, y += vy (1/16 px), vy += 1 up to 0x10; vx += 0x08170B02[+0x13
  & 1] (+1 / -1), +0x13 += 1 when vx reaches 0x08170B04 (+/-0x10): a sway. The draw
  0x0808D7E0 (one 8x8 OBJ, tile 0x16F, palette 1, h-flip while 0x03003CF6 bit 4) runs the
  touch test 0x0808CC9C (as the fireball): 0x0808CAEC sets +0x14 = 5 (stuck) unless the
  player is flashing (+0x3C), dying, paused...
* Stuck (+0x14 > 0): counts itself in 0x03007820 + 7 (reset by 0x0808FBD0 each frame);
  +0x14 += 1 every 16 frames (0x03003AE8 & 0xF) up to 5; any new press in 0x03003AEC's low
  byte (A, B, Select, Start, the pad) does -1, at 0 0x0808D910 shakes it off. Position:
  +0x13 += 1; y = player y + tri((+0x13 >> 2) & 0x1F) (tri: 0..15..0; small player:
  tri / 2 + 8), x = player x + tri(+0x13 & 0x1F) - 3. With a star (+0x3D) it falls off.
* Shaken off (+0x14 = 0xFF): vy -0x20, vx +8 (right) or -8 when 0x03003879[0x03007848 +
  0xBD0] & 0x80, then vy += 2 up to 0x6E; drawn v-flipped in palette 3. +0xBD0 is the
  projectile slot: the loop 0x0808FBD0 sets it to 0xE..0 as it runs slot +0xA3C - 0x18 *
  (0xE - i). mGBA (1-1, a stuck Micro-Goomba poked into slots 5 / 3 / 0 / 2, one A press,
  23 shake-offs at different frames): vx = +8 exactly when that slot's byte, as left after
  the frame, has bit 7 clear. Port: `MicroGoomba::slot` (0x0808C8FC's highest free slot,
  shared with the Bros' hammers and boomerangs) and `rand` (`Rng::byte(slot)`, set by the
  game each frame).
* 0x08096884: with n stuck the target speed is 0x08172C8A[n] = 0x17 - n, with or without
  B, and the P-meter gets no input.
* `sma4-extract`: `objects/paragoomba_74.png`, `objects/micro_goomba.png` (falling, flipped,
  shaken off).

## Status bar and score
* Level init 0x08016434: BG CNT shadows DA4=0x9400 (BG0: char base 0, map 0x0600A000,
  32x64), DA6=0xD801, DA8=0xDC02, DAA=0x960B; BG0 vscroll 0x0300374C = 0. The status-bar
  template map is LZ77 0x0821F788 (normal levels; 0x0821F528 otherwise). Row 0 is the
  status line, rows 18-19 the P-meter. Entries 0x280-0x2FF in BG palette 0 (yellow) or 15
  (white digits: the routines write digit - 0x1000).
* 0x08004A60 each frame (map = (DA4 & 0x1F00) * 8 + 0x06000000), in-level offsets:
  - world digit +0x08: 0x08131E6C[0x03002A69 + 1] (0x08004B6C); 0x03002A69 is the map's world
    (from 0), set before a level is entered. A level has no world of its own: the port's
    `--level` starts look it up in `levels/worlds.bin`. Character icon +0x0C:
    0x08131E64[char * 2] (0x08004ACC); "WORLD" and "x" are in the template.
  - lives +0x12 (0x08004058): 0x03002A6A[char] + 1 (cap 0x3E6), 1-3 white digits, blank
    tens (0xFF in levels), blank after when < 99. A new game stores 4 (0x08012BA8).
  - clock +0x1C (0x08004434): digits 0x03003D0B/0C/0D, yellow. 0x080044B8: counter
    0x03003D0E -1 per frame, at -1 reload 0x28 and take a second; at 100 the music speeds
    up; level start: hundreds = 0x08136016[header[8] >> 6] (3, 4, 2, 0 = no clock).
  - coins +0x26 (0x08003E84): 0x03002C2E[0x2A] += pending 0x03003CB0; >= 100 -> -100 and
    a life (sounds 0x20, 0x37); two digits via 0x08003DF4 (blank tens).
  - score +0x2C (0x08004290): 0x03003854 += pending 0x030038AC (tens), cap 999999, six white
    digits (0x08131E80 powers of ten); the trailing 0 is in the template.
  - P-meter +0x48C (0x08003BEC), below.
* Points: popups (8 slots at 0x03007848 + 0xAFC, 12 bytes: y, x, type, timer 0x30). Spawn
  0x08093560(obj, type): at obj (x + 0x08171D9C[class], y + 4); type > 12 = 1-UP (lives via
  +0xCD3). 0x08093A48: timer -1; when it passes 0x2B add 0x08171DDE[type-1] tens (1, 2, 4,
  8, 10, 20, 40, 80, 100, 200, 400, 800); rise 1 px when 0x08171DFC[timer >> 4] & frame
  == 0; gone at 0. Draw 0x08093750: 8x8 tiles 0x08171DA4[type-1] (0xFF none) and
  0x08171DBE[type-1], palette 0 (1-UP palette 1).
* Types 13-15 (1UP/2UP/3UP) are handled by 0x08093B5C / drawn by 0x080938B4 instead
  (dispatch 0x08093C3C): one 32x16 affine OBJ, tile 0x08171DD8[type-13] (0x54 = "1UP"),
  palette 1 (9 in the last 4 frames); scale 0x200 above timer 0x30, timer*16 - 0xF0 down
  to 0x20, then 0x100 (zooms in); the lives (type - 12) go to 0x03007848 + 0xE00 when the
  timer passes 0x2B. (0x08171DA4/DBE[12] = 0xE6/0xE7 are block tiles in every sprite bank:
  not used for the 1-UP.)
* Item-card slots (0x080047A0 / 0x08004674) are only drawn when 0x03003A2F is set
  (e-Reader levels); the normal status bar has none (no card cells in the template).
* Chain popups 0x08093654(obj, n): type n + 5, > 12 -> 13 (1-UP). Stomps use the player's
  +0x5A and increment it (0x08048B3C), as does landing on a resting shell (0x08048E58);
  tail hits use it without incrementing (0x0804955C); landing clears it (0x080A3A5C).
  Kicked shells count their own knockouts (+0x0E, 0x08042C10).
* Level coin +5 tens (0x08094780); block coin: popup type 5 when the spin ends
  (0x080934B4, see "Coin from a coin block"); power-up taken: type 9 (0x0806AF68 from 0x0806B058).

## Death
* 0x0804A474 (small player hit, time up): +0x62 = 1 (dying), speed byte +0x1D = 0xC0,
  timer +0x64 = 0x30, music 0x24; objects freeze. Dying handler 0x08173810[+0x62] ->
  0x080A8DAC: while +0x64 runs 0x080A8FC0 draws pose 0x4B with the form forced to small;
  then 0x080A8FA4: speed +2 per frame and move (cap 0x40); once the screen y reaches
  0xB0 the level ends (0x03003AE7++).
* 0x080270B8: lives -1; if that sets bit 15 (no life was left) -> mode-1 sub-state 0x29
  (game over), else back to the map.

## World map screen (mode 1 sub-states 0x10-0x13)
* 0x0800BE48: BG CNT DA4=0xD600 (BG0 bar, char 0, 64x64), DA6=0xDA03 (BG1 map, prio 3),
  DA8=0x1E02, DAA=0x1F01 (BG3 panel, prio 1); DISPCNT 0x3B00 (BG0, BG1, BG3, OBJ). Then
  0x0800B648: 0x0800AD30 clears the BG maps and loads the map-mode bar template LZ77
  0x0821F528 into BG0; the status routines (0x08004A60 etc.) write the bar in map mode
  (offsets: world 0xCA, icon 0xCC, lives 0xD2, coins 0xDA, score 0xE0, blank 0x2AD);
  BG0 vscroll 0x0300374C = 0xFF88 puts it at the bottom; three empty item-card boxes.
* Panel "WORLD n / MARIO x n" on BG3 (scroll 8, 0x1A): 0x0800B0E4 queues VBlank writes:
  world digit at map 0x0600FAA4 = (world + 1 | 0x1F0) + 0x200, lives at 0x0600FB66 x3 =
  the bar's lives cells (0x03003812..16) + 0x160 (blank 0x2AD -> 0x3FE). Sprites (one map
  step, 0x0800DE10 / 0x0800E1C4 / 0x0800E4F4): Mario's face 16x16 tile 0x4C palette 7 next to
  "MARIO", the "L" hint.
* 0x0801403C / 0x08014224 (sub-table 0x08135EAC): the two-player lives-transfer panel
  (LZ77 0x0823B1BC), not used in one-player games.
* `sma4-extract` (screens.rs) runs this setup and saves the map view, both BG maps, their
  tiles and the panel sprites (`map/world1*`).

## World map walking (mode 1 sub-state 0x11, 0x0800DE10)
Per frame: tile animation 0x0800ADFC, then 0x0800D5B4 (start/select/items, move cooldown)
which dispatches the map sub-state 0x0300385D through 0x08135D88 (34 entries; 0 intro, 1 ->
0x0E, 0x0E idle 0x0801112C, 0x17 enter). Map VBlank 0x080013E0 (table 0x08131824).
`tools/analysis/probe_map_walk.py` runs this loop in Unicorn with scripted keys (and
`MAP_CLEARED=col:bits` completion bits); everything below was checked with it.
* Map state *0x03007824 (per player): +0 y, +2 screen, +4 x, +6 walk counter, +8 direction
  (keys >> 4), +0x66 move cooldown. The init 0x0800BE48 copies the saved position
  0x030037A9 / AB / AD; a world starts on START at y 0x40, x 0x20.
* Grid: 0x08009428 copies 12 rows x 16 columns per screen from 0x08135AAC[world] (u16:
  low byte -> 0x0202E100 + screen * 0x400, high byte -> +0x4400) to the RAM the pointers
  0x08136134[screen] + 0x100 address; tile at (y, x) = [((y - 0x10) & 0xF0) | x >> 4]
  (0x08010C8C). World 1 is one screen; panels 1-6 are tiles 03-08, START e5, Toad houses
  50, the spade e8, the mini-fortress 67, the King's castle c9, paths 45 (horizontal) / 46
  (vertical), the fortress lock 54.
* Idle 0x0801112C (when +6 = 0): up stops at y 0x20, down at y 0xA0. On a tile below the
  enterable threshold 0x030037D6[id >> 6] (World 1: 03 67 bf e9) the move test 0x08010E20
  runs; on an enterable tile only the direction opposite to the last move (0x03002D65[world],
  keys 0x0813A59A -> opposite 0x0813A59E) may move. A pressed on a tile in 0x0813A616 (50 e8
  bc e0 c9 5f df 66 bd e6 cc) or at/above the threshold -> sub-state 0x17.
* Move test 0x08010E20: blocked while the cooldown +0x66 is neither 0 nor 0x18 (0x0800D5B4
  adds 1 unless 0x18 and sets 0xFF on frames without a new key: a move needs a fresh press,
  holding stops at the next spot); keys must be one direction; the neighbour cell
  (0x08010D18, offsets 0x0813A652 / 56 / 5A) must be in 0x0813A5C8[dir] (right/left 45 b2 b3
  ac b7 b8 da b9 e6, up/down 46 b1 aa ab b0 db ba; drawbridges b2/b1 need 0x030038C4 =
  0x0813A5DC[dir]). Then +6 = 0x20, +8 = keys >> 4, and the walk starts the same frame:
  +6 -= 2, y/x += 0x0813A5E0 / 0x0813A5E9 (2 px), 16 frames = two cells.
* Entering: 0x0800DE10 moves to mode 1 sub-state 0x12 (0x0800E1C4: save the position),
  0x13 (0x0802F44C: iris radius 0x03003B64 from 0xFF, -6 per frame, centre 0x03003B79 / 78
  = Mario + 8; window via HDMA 0x02001020/0x02001220), 0x14, 0x15 (0x0800E570) and 0x16
  (level load). The level comes from 0x08009A3C: per-world tables 0x08133A64 (start index
  per screen), 0x08133A88 (row | tileset), 0x08133AAC (screen << 4 | column), 0x08133AD0
  (enemy list), 0x08133AF4 (level). World 1: 1-1 0x22/1/0x4F, 1-2 0x4B/3/0x5E, 1-3
  0x0C/1/0x3F, 1-4 0xD2/4/0x8D, 1-5 0x82/14/0x6E, 1-6 0xD1/4/0x8C, fortress 0x1CB/2/0xD3,
  castle 0x1C5/2/0xCE, Toad houses 0x102/7 (enemies 0x8700: an item), spade tileset 15.
* Cleared spots: bit 0x80 >> (row - 1) of 0x02001420[world * 0x80 + column] (bit 0x01
  covers rows 8 and 9). 0x08009428 turns tiles in 0x08135AFA or at/above 0x0814D934 (not 67
  / eb) into 0x08135AFF[kind] (Mario): panels 00 ("M"), Toad houses 40, spade c0; other
  tiles 0x08135AEA -> 0x08135AF2 (51/56 -> 45, 52/54 -> 46, 67 -> 60, eb -> e3, e4 -> da,
  9d -> b3).
* Tile animation: 0x0800ADFC steps 0x03003B5D (0-3) when timer 0x03003DAE runs out, reload
  0x08135C5E[world * 4 + frame] (World 1: 16, i.e. 17 frames); the map VBlank copies 0x1000
  bytes (BG tiles 0x000-0x07F) from 0x0201E000 + frame * 0x1000, filled by 0x0800AFC4 from
  LZ77 0x08135C84[frame] + 0x08135CA4[frame]. Metatiles: 0x08135C0C[map tileset] (4 BG
  entries per id: top-left, bottom-left, top-right, bottom-right). Grid cell (c, r) is at
  screen (16c, 16r - 9).
* Mario (0x0800C45C): OAM 68 (upper half) / 69 (lower) at (x - scroll, y - 25); pose
  0x0813A4EB/EC[form * 2 (+0x12 when frame-counter bit 3 is clear)], attributes
  0x0813A533/534 (flip, palette); map form 0x03003CB6.
* Levels: start y = 0x0813789A[header byte 4 >> 5] (top of the 32 px frame; 0x08014F20).
  Second-plane metatiles (the 0x4000 plane) with a low byte below 0x26 collide like
  0x0813E174[tileset][low] (0x080A3760 -> 0x080A06E8); higher ones run 0x0817315C handlers
  (slopes, not ported).

## World start: panel and stars (map sub-state 0, 0x0800EB0C)
* Map sub-state 0 runs on a new game and after CONTINUE (0x08012BA8); a lost life comes back
  with sub-state 2 (0x080270B8: 0x03003851 set), a cleared level with 7. Sub-state 0 steps
  0x0300385C through 0x08135D2C (`run_headless.sh --ptr-tables 08135d2c 4`):
  0 0x0800E88C: the "WORLD n" panel, timer 0x03003850 = 0x80 (0x0802F6E4: window half
  height 0x03003B64 = 0x1C, half width 0x03003B6A = 0x3C); at 0 the window starts closing;
  1 0x0800E8E0: 0x0802F718 closes it, -8 a side per frame (HDMA 0x02001220 for WIN0H);
  2 0x0800EA10: the stars (0x08030738 -> 0x08142688[map +0x16]) until +0x16 is 0, then
  Mario is drawn (0x0800C45C, not drawn before) and sub-state 1 -> 0x0E.
* 0x0802FF40 (+0x16 = 0; +0x4F = 2 from the panel): sound 0x22, angles +0x47..+0x4E from
  0x0813A65E (0x14 0x10 0x0C 08 04 00 0x1C 0x18, 32 per turn), centre +0x3C/+0x3D =
  (0x70, 0x44), target 0x03003C9D = scroll x + map x - 0x10 (World 2: no - 0x10),
  0x03003C9E = map y - 0x10 - scroll y (Mario's lower sprite). 0x0802FE84 = |d| / 0x17 ->
  0x03003C8B / C8C, remainder -> +0x3A / +0x45. Radius +0x36 = 0, +0x43 = 0x8C, +0x16 = 2.
* 0x080304D0 per frame: radius + 4 while below 0x5F (23 frames, to 0x5C); after that the
  centre moves (quotient, +1 while the remainder counter, decremented first, is >= 0)
  and the radius - 4; at 0 the stars end (+0x16 = 0), 23 frames later, on the target.
  +0x41 += 0x20: on carry +0x42 ^= 1, tile +0x43 = 0x0813A676[+0x42] (0x8C, 0x8E); +0x3B +=
  0x70: its carry is added to every angle. Then for each star 0x080302A4: offset = high
  byte of 2 * radius * 0x0813A666[a & 15] (half sine 0..0x80, 0x080301A4 with +0x3F = 9
  rounds); x = centre +/- it (+ for (a & 0x18) < 0x10), y likewise with a + 8 (sign from
  a - 8); 0x08030240 hides a star (y 0xF0) when x, x + 8 or y wraps round the byte. OAM
  0x08030488 (slots 38-45, 0x03002EF8): y, x | 0x4000 (16x16), tile | 0x2C00 (palette 2).
* Checked frame by frame in Unicorn (0x0800DE10 from the map init): panel frames 0-126,
  closing 127-133, set-up 135, stars drawn 136-180, Mario from 181, idle from 183.

## Game over (mode 1 sub-states 0x29 / 0x2A)
* 0x080138D0: DISPCNT 0x1000 (sprites only), letter tiles (0x08135E4C[language] -> OBJ
  0x06012000) and the Mario head (0x08135CBC[language] -> OBJ tile 8), palettes; music
  0x25. 0x03003777 = language (0 English).
* 0x08013C88 each frame: slide 0x03003DB4 from 0xC0 down by 4 to 0x0C, then hold
  0x03003DB3 = 0xFF frames and continue (0x2B). Ten 8x16 letters (0x08013AB8): slots 10..6
  at x = slide + 0x94 - 8k ("OVER"), slots 5..1 at x = 0x74 - slide - 8k ("GAME"), y 0x44,
  tile 0x100 | 0x08135E7C[language][i], palette 1. Head (0x08013BE8 / 0x08013B7C): 16x16
  tile 8 palette 7 at x 0x72, y from -0x40 falling at +0x20/256 per frame (cap 4), bounces
  at y > 0x43 with -2 then -1, then rests.

## Game-over menu (mode 1 sub-state 0x2C, 0x08012458)
* Rebuilds the map screen with a dimmed palette and loads the panel LZ77
  0x08135DFC[language] into BG3: "GAME [Mario head] OVER / CONTINUE / QUIT"; the bar
  shows 0 lives (0x03002A6A = 0xFFFF: 0x08004058 writes blank, 0, blank).
* Handlers 0x08135E20[0x0300385C]: 0x08012F00 waits 0x03003BAF = 0x10 frames, then
  0x08012FE4: Up -> cursor 0x030037CC = 0x58 (CONTINUE), Down -> 0x68 (QUIT), sound 0x45;
  A or Start (0x09) -> sound 0x5F; CONTINUE -> 0x08012BA8 (lives = 4, map position from
  the last checkpoint). QUIT with 0x03003BBB set (the menu init sets it; one player):
  sub-state 8 with 0x0300385C = 1, 0x03003930 = 0 -> the fade 0x0800373C, then the title
  (sub-state 9, see "Title screen"). Without it (two players), QUIT goes to handler 9 or 10.
* Cursor 0x08012E6C: OAM slot 72, y = cursor - 0x16, x = 0x08135E16[language] (0x4E),
  tile 0xF3 palette 1; 0x08012EB8 blinks it with 0x03003B74 bit 4 (reset by Up/Down).
* `sma4-extract` saves the menu screen and the cursor (`screens/game_over_menu.png`,
  `screens/game_over_cursor.png`).
* Map position on the menu: 0x08012458 copies the saved position 0x030037A9 / AB / AD (where
  Mario entered the level he died in) into the map state. It also ANDs the completion bits
  0x02001420[world * 0x80 + column] with 0x0813C12E[world * 0x40 + column] (64 columns;
  World 1: col 4 0x91, col 6 0x08, col 8 0x81, col 10 0xA0): levels, fortress and lock stay
  cleared, Toad houses and the spade panel come back. The grid was built before (0x08009428),
  so the tiles only change when the map is set up again. 0x08012304 also drops map objects
  of kinds 9 / 0x0A / 0x0C (0x0813B1BE) from 0x03002BBE (none in World 1).
* Checkpoint 0x030037B1 / B3 / B5 (y, screen, x): set to START by the world init (0x0802FC00),
  to the castle tile c9 when stepped on (0x0801112C), and by the level exit 0x080270B8 when a
  level was cleared (0x03003851 = 0) with tileset 0x03003849 below 0x0F other than 7 (Toad
  house): the spot of that level (0x030037A9). Previous checkpoint kept in 0x030037A1..A3.
* 0x080270B8 also sets map state +0x17 = 1 on game over: 0x0800C45C then decrements +0x21
  each draw and replaces the lower OBJ (slot 69) with 0x0813A55F[(+0x21 & 6) >> 1] = tiles
  0x0C (flipped), 0x4C, 0x0C, 0x4E, palette 7 (0x0813A563): small Mario facing left, front,
  right, back: he spins, 2 frames a side.

## CONTINUE (menu handlers 0x08135E20[2..9])
* 1 (0x08012FE4): A / Start on CONTINUE -> handler 2 with 0x03003B68 = 2.
* 2 (0x0801315C -> 0x0802F718): the window (WIN0 via HDMA 0x02001220; x 0x03003B70 = 0x78 +-
  0x03003B6A, lines from 0x03003AD0 = 0x46 - 0x03003B64 for 2 * 0x03003B64; menu init sets
  half width "<<<h<"[language] = 0x3C, half height 0x28) is drawn, then both halves shrink
  by 8 (to 0). Both 0 -> handler 3, window and BG3 off (DISPCNT & 0xD7FF), blend off (the
  dimming: 0x0300376D / 0x03002DBA = 0). Mario is not drawn in handlers 0-2.
* 3 (0x08013168): 0x10 frames (0x03003850), drawing Mario (0x0800C9E8: spinning).
* 4 (0x080131EC): first call: distance from the map position to the checkpoint, split into
  y (+0x19 / +0x1A) and x (+0x1D / +0x1E / +0x1F) magnitudes in 8.8 fixed point shifted right
  5 times (/ 32), directions in +0x23 (bit 0 x left, bit 1 y up), timer +0x22 = 0x20. If
  the screen bytes differ or the path leaves the screen, handler 5 walks / scrolls instead
  (0x0801358C, 0x0801366C, 0x080137B0; not needed for one-screen World 1). Each frame adds
  (or subtracts with borrow) the step, sound 0x4D every 4 frames; when +0x22 runs out,
  0x080131B0: handler 8, +0x17 = 0 (normal sprite), +0x50 = 0.
* 8 (0x08013838): 0x10 frames. 9 -> 0x08012BA8 (from 0x08012CD8): lives 0x03002A6A = 4,
  saves the position into 0x030037A9.., map sub-state 0x10 (map init and "WORLD n" intro).
* `sma4-extract` saves the four spin cells (`map/world1_mario_spin.png`) and the mask
  (`map/world1_walk.bin`, format SMA4WM02).

## Status-bar P-meter (0x08003BEC)
* Writes 8 cells into the status-bar map (+0x48C): cell i < 6 = BG tile 0x2F0 (empty) or
  0x2F1 (lit) by meter bit i; then the "P" 0x2F2, 0x2F3, replaced by 0x2F4, 0x2F5 while
  bit 6 is set and the blink counter 0x03003852 (decremented each frame then) has bit 3
  set. Second row = tile + 6 (cells are 8x16). Palette 0, char base 0.
  Drawn from `hud/status_tiles.png` with the rest of the bar.

## Raccoon (form 3; 0x08173040[form] bit 0 = tail forms 3 and 5)
* Per-form handlers 0x08172C34[form]; raccoon 0x080964AC calls 0x08096884, 0x08096F9C,
  0x080981C4 (air poses, tail wag), 0x080984E8 (tail whip).
* Super Leaf: block result 3 (big player) -> item table 0x08170340[3] = 0x1E.
  Init 0x0804E5A0, main 0x0804EBE4: head hit sets 0x03003CFB = 1 -> vy 0x0816E3A4[1] = -32,
  +1 per frame until 0; then sway: vx += 0x0816E3AC[d] (+2/-2) until 0x0816E3AE[d] (+-32)
  flips d; vy = 0x0816E3B0[d + (vx < 0)] + 6 (16, -4, 14); no terrain collision; facing
  0x40 while vx > 0; not collectable for 16 frames (+0x24). Collecting requests form 3
  (+0x50 = form + 1, applied by 0x080952F0). Draw 0x08047400: tiles 0x8E/0x8F, palette 1.
* A in the air: flutter timer +0x39 = 0x10 (decremented in the air), tail wag +0x65 = 10.
  While +0x39 and vy >= -0x18: not flying -> vy capped at 0x10 (glide); flying -> vy = -0x18,
  or near the end (+0x20 < 0xF) 0xF0/0 by +0x20 & 8. While flying/fluttering, |vx| above
  0x08172C82 bleeds off by 1 per frame (0x080981C4).
* Air poses 0x0813DEB4[(flying ? 0 : 6) + (falling ? 3 : 0) + (+0x65 >> 2)]; walk
  0x0813DD77[12..16] = 0,1,2,1; jump 0x0813DEE8[3] = 0x50; P-run 0x0813DEA8[8..12].
* Tail whip 0x080984E8: B pressed, +0x6A == 0 -> +0x6A = 0x12, sound 0x4D. Poses
  0x0813DE6E[(+0x6A >> 2) (+5 in the air)]; facing flips at +0x6A == 11 and 3.
  Hits on 0x08169D88[+0x6A] = frames 8, 9, 12, 13 (0x08049970): box x + 0x08169D82[facing]
  (17 / -12), 12 wide, y + 0x10, 15 high in the 16x32 frame. 0x080496B8 -> 0x0804955C:
  0x0816A3E8[type] bit 0x40 clear (Goomba) -> state 6; set (Koopas) -> state 3, timer 0xFF,
  upside down (+0x1A = 0x80), Paratroopa -> Koopa; vy 0xB0 (0xE4 in water), vx 0x08169D80[side]
  (-8/+8, half more in water), +0x26 = 8 (0x10 with the player in water): no second tail hit
  until it runs out. Not on state 4.
  Blocks: 0x0809A748 on frame 9 probes (dy, dx) 0x08172DF8 = (24, -7) / (24, 22) and calls
  the block hit 0x0809FC1C(4).
* Damage 0x0804A5F4: forms 1-3 request form 1 (+0x50 = 2); big shrinks (+0x3B = 0x2F).

## Power-up transformations (0x080A8000)
* Mushroom 0x0806B158: small -> form request +0x50 = 2 (applied the next frame) and the grow
  animation +0x3B = 0x2F; already big: sound 0x38 and points only.
* Super Leaf 0x0806B254: form request +0x50 = 4 (raccoon), sound 0x4B, smoke puff +0x3E =
  0x17; already raccoon: sound 0x38.
* Hit 0x0804A5F4: ignored while +0x3B or +0x3E is set; big -> request small and +0x3B =
  0x2F (the same animation backwards); fire / raccoon -> request big, no animation
  (checked by running the routine in Unicorn).
* 0x080A8000 (before the player update): with +0x3E set, 0x080A90C0 draws only the smoke:
  two 8x16 OBJs at the player's x and x + 8, 8 px below the frame top, tile
  0x0817388C[(t & 0xC) >> 2] (83 82 81 80; the same tiles as the enemy puff), palette 1,
  the right half h+v flipped; t -1 per frame. With +0x3B set: pose 0x0813DE2F[t >> 2]
  (0e 27 0e 27 0e 27 0b 27 0b 27 0b 27 = big, middle, small) drawn with the big form's
  graphics, the index reversed (11 - i) while the form is small; t -1 per frame. Both stop
  the player (0x08094BD8) and the clock (0x03003D08, 0x080044B8); objects keep moving.

## Growth item graphics (type 0x0D)
* Main 0x0804EA38 draws with 0x080475D4: two 8x16 OBJs, tile 0x0816B4A0[0x0D] frame 0 =
  0x88 and its h-flipped copy, palette 0x0816A770[0x0D] & 7 = 1, at y + 1. Item 0x0D never
  changes frame (0x89 / 0x74,0x76 are other frames of the shared table).

## Koopa Troopa (types 0x6C green, 0x6D red, 0x6E green Paratroopa)
1-1 enemy list: 0x72 Goomba x4, 0x6D red Koopa x2, 0x6E Paratroopa x2, 0x6C Koopa, 0x73
Paragoomba, 0xA0/0xA2 Piranha Plants, 0xA4 Venus Fire Trap, 0x41 goal card.
* Type groups (0x08044958): 0x081694B0 = 00 24 48 6C 90; 0x03007848+0xBE6 = type - group
  base, indexing per-group tables such as 0x0816E598 (Goomba mirror-draw flag).
* 0x6C/0x6E use the Goomba main 0x08053704; 0x6E on landing sets speed byte 0xD0 (0xE8 if
  +0x32) and lowers it by 1 more each frame in the air. 0x6D main 0x080538FC: speed +/-8
  from +0x1A bit 6, frame (+0x3A >> 3) & 1; first frame off the ground (+0x3B): turn, step
  back twice (0x08049DE0), snap to ground.
* Draw 0x080539E8 (types < 0x70): body via 0x080484E4 (two 8x16, 0x0816B4A0 tiles 101/102,
  105/106), head 8x8 tile 0x120 at y-8, feet 16x8 0x0816E594[frame] (0x103/0x123), wings
  0x107/0x108 for types > 0x6D by (+0x3A + 2) & 4. `sma4-extract` renders these by running
  the draw routines and reading the OAM shadow 0x03002DC8 (`oam.rs`).
* Stomp 0x08048B3C: +0x36 hit count; 0x08169799[type] & 0xF8 == 8 -> becomes 0x0816966C[type]
  (0x6E -> 0x6C, 0x73 -> 0x72); else 0x0816A2BB[type] bit 0 clear -> 0x08048B30: state 3,
  timer +0x34 = 0xFF. State 3 (0x08043984) with 0x0816A3E8[type] bit 0x10 (Goomba) -> state 7
  squish; otherwise the shell: on ground speed byte >>= 1 (0 when -1..0), walls reverse.
* Object loop 0x08044AF0 counts +0x34 down: >= 0x60 only when frame & 1 == 0 (& 3 if
  held); 0x08044720 at 0 -> state 2 walking, direction 0x08169488[side]. Shell draw
  0x08043060: legs (tile 0x123) when timer < 0x50 and timer & 0x08169436[timer >> 4].
* Contact on a state-3 shell: stomp -> 0x08048E58 kick (no bounce); side -> 0x08048E8C:
  B held (0x03003AEA & 2), player +0x52 / +0x4F (swimming) clear and nothing carried
  (0x03007848 + 0xC91 = 0) -> state 4 (carried, below), else kick 0x080436A0: speed
  0x08169420[side] = D0/30 plus half the player's speed if same sign, state 5, +0x24 =
  0x10 contact grace, player kick pose (+0x41 = 0xC).
* Carried, state 4 (handler 0x08043F0C via table 0x0816948C; ported: `EnemyState::Carried`,
  `Game::step_carried`, `Player::step_hold`). Checked in mGBA (1-1, the Koopa at col 0x5B
  poked into state 3 in front of Mario, B + Right / B / B + Left / B + A / release).
  * Timer +0x34 (0x08044AF0): at 0x60 and above only on frames where 0x03003AE8 & 3 is
    0 (state 2 every frame, other states & 1), below 0x60 every frame (0xFE -> 0xF2 in 40
    frames). At 0 (0x08044720): state 2 walking, facing 0x08169488[side of player], or,
    with 0x08045DF4's collision flags (+0x13) set (inside a wall), state 6 with speed byte
    0xC0, popup 0x08093560 kind 5 (100), sound 0x7F. Port: a solid cell under the shell's
    centre.
  * B released (and no area switch 0x03003CA0 / pipe +0x4A): kick 0x080436A0 (the side
    kick). Port: after the objects' update (the ROM kicks before the hold, so the port's
    shell gets one more frame in the hands).
  * Else 0x08043434: player flag 0x03007820 + 0 = 1; x = player x + 0x0816943E[i] = (0xB,
    -0xB, 4, -4, 4, ...): i from 0x08043354 = (player +0x60 == 0) [facing left], + 2 while
    +0x42 runs (+3 when > 4), + 5 with object +0x40, 10/11 during an area switch or pipe;
    y = player y + 0x0E (0x0D when +0x37 != 0; -2 with +0x40); speed = the player's. OAM
    slot 0x108 (after the player's), 0x28 while turning (in front). 0x08048868: touching
    another object knocks both out (state 6, speed byte 0xD0; the other 0x0816944A[side] =
    -8/8 away; 0x08093654 chain 0 = 100), except types 0x13 / 0x10 and 0x0816A18E bit 0.
  * Player poses (0x0809EEB4, called by 0x08097ACC and 0x080A85CC): 0x0813DEC0[step (+0x36)
    + 0x0813DD6F[form]] (small 2E 2F 2E 2F, big / fire 29 2A 2B 2A, raccoon 61 62 63 62);
    in the air (+0x87) step 0, small 1; the raccoon in the air 0x0813DF00[+0x65 >> 2] (72
    73 74). Turn (0x08097ACC, +0x4A == 0): +0x42 = 7 when the facing (+0x60) differs from
    last frame's (+0x23) with a shell, then - 1 a frame, pose 0x32 small / 0x05 others
    (0x5A form 4). Kick: +0x41 (0x0C) - 1 a frame, pose 0x42 small / 0x2D others (0x60
    form 4), over all others: 12 frames. Not ported: the frog / swimming ([1] / [2] of
    0x03007820) variants, the hold through a pipe.
* State 5 (0x080441A4): gravity, walls -> 0x08042FF0 (bump the block via 0x0809FC1C(4),
  sound 0x60, reverse). The wall probe (0x08045FE4) uses offsets 0x08169E78[class | 4
  (+2 moving right)], class 0x0816A2BB[type] & 0xF8 = 8 -> (dy 9, dx 0) / (dy 9, dx 15);
  its cell (0x03007848 + 0xBE1..0xBE4) is the one bumped. This is how 1-1's ? block at
  (41, 24), sitting on the ground, is opened (or with the raccoon's tail, 0x0809A748).
  0x08042C10 every other frame: touched object
  -> 0x08042BA4 state 6, vy 0xD0, vx +/-0x10 in the shell's direction (two shells: both).
  Spin frames 0x0816942A[(0x03003CF6 >> 1) & 3] = 4,6,5,6 with h-flip 0x08169426.
* Side contact with a sliding shell (0x08048D88) hurts unless the player's speed byte is not 0,
  has the shell's sign and he is behind it (his side, 0x08049F48, is not the one he heads for).
  Any other hurting touch turns types with 0x0816A770 bit 0x10 (Goomba, Koopas, Buzzy, ...)
  toward him.
* 0x08048F80, stomp or side: a stomp needs his frame's y at most object y - 0x13 px, compared in
  1/256 px (0x12 on an object rising faster than 0x20, 0xE sliding, 8 for one in water: not
  ported), and no rising player (+0x1D < 0, the speed after this frame's gravity) unless he is
  flying (+0x20) or in a chain (+0x5A). The Dry Bones' own 0x0806EE40: touched from above by a
  rising player, nothing happens.
* 0x08042C10 picks one object a time, on frames where slot + 0x03003AE8 is odd, slots 14 to 0.
* State 3 (0x08043984): on landing the speed byte halves and it bounces with -(vy >> 2) when that
  is over 2. 0x080438BC, frames where slot + counter is even: walkers in lower slots touching the
  resting shell turn away from it. States 3 and 5 are both removed off screen by 0x0804A1C0.
* Sliding (+0x28) into a shell from the side knocks it out too (0x080493AC); into a walker it hurts.
* State 6: moved, then + 3 to the speed.

## Paragoomba (type 0x73, main 0x08053E9C)
1-1 has one at column 0x3B, row 0x18. Init 0x080533A0 like the Goomba (faces the player);
palette +0x21 = 0x0816A770[0x73] & 7 = 2 (red) from 0x08049CE8.
* Each frame: speed byte +0x10 = +8 if +0x1A else -8; gravity 0x08049EC0 then +0x12 -= 1
  (net +2, as the Paratroopa); body frame +0x17 = (0x03003AE8 >> 3) & 1; move and collide
  0x08048198; draw 0x08053D88; +0x3A += 1; if no hop is counted (+0x3B = 0) and it rises,
  wing counter +0x3C += 2; then +0x3C += 1; ceiling (+0x13 bit 3) -> speed 1.
* On the ground (+0x13 bit 2): every 0x40 frames of +0x3A it faces the player (0x0816E568
  [side] = 0x40 / 0); 0x08045384 snaps it to the ground (speed 0); +0x3B = 0 -> +0x3C = 0
  (wings folded); when timer +0x23 is 0: +0x3B += 1; at 4: +0x3B = 0, +0x23 = 0x50, speed
  0xD0 (high hop), else 0xF0 (low hop). So: three low hops in a row, a high one, then it
  walks for the rest of the 0x50 frames. Walls (+0x13 & 3): turn (0x0804A01C).
* Draw 0x08053D88: body 0x080484C4 (= 0x0804821C(obj, 0x80, 0), the Goomba's), then two
  8x16 wings in the next two OAM entries: y - 10, x - 2 and x + 10 (second h-flipped), tile
  0x107 while +0x3C bit 3 is set, else 0x108, priority 1.
* Stomp 0x08048B3C: 0x08169799[0x73] & 0xF8 = 8 -> type = 0x0816966C[0x73] = 0x72, speed
  0: a Goomba; +0x21 is not reset, so it stays red.
* Every stomp (0x08048B3C) first sets the enemy's contact grace +0x24 = 8; 0x080493AC skips
  the contact test while it is set. Without it the player, still overlapping on the bounce,
  would stomp the new Goomba straight away: one jump takes the wings, the next one kills.
* `sma4-extract`: `objects/paragoomba.png` (winged: body frame x wings down / up; then the
  red Goomba's walk frames and flattened frame).

## Piranha Plant (types 0xA0-0xA7, main 0x08055C88)
Object tables: init 0x08168604[type], main 0x08168AB8[type] (state 2), state handlers
0x0816948C[state]. 1-1 has 0xA2 (red, col 22), 0xA0 (green, col 112), 0xA4 (col 116).
SMB3 numbering: A0/A1 green, A2/A3 red, A4/A5 green fire, A6/A7 red Venus Fire Trap; odd
types hang from the ceiling (init: y + 8/16, +0x1A = 0x80). Flags 0x0816E56E[type] -> +0x1D
(bit 0 ceiling, bit 7 spits fire). Ported: 0xA0, 0xA2, 0xA3, 0xA4, 0xA6.
* 0xA6, the red Venus Fire Trap (World 2-2: level 0x5B, col 38, row 25, in a sand dip):
  init 0x08055184 = 0x080550DC with 0x21 (the red plants' reach), flags 0x80 (spits, not
  ceiling), box 0x0816A516[0xA6] = 0x100A (the red plants'), palette 0x0816A770 = 1; the
  phase timer is 0x60 (0x08055914: type >= 0xA4). Nothing else in the main, the handlers
  or the spit 0x08055938 tests the type. Checked in Unicorn: init and main next to
  `Enemy::step` for 1200 frames at four player places with 0x03002A69 = 1 (World 2: two
  spits, timers 0x40 / 0x10): position, phase, timer, facing, every spit's frame and the
  fireball's position and speeds equal. Harness notes: the main sets +0x14 = 1 while
  hidden and the object loop clears it (an on-screen object); without that 0x0808C950
  (0x08049D00: +0x1B | +0x14) refuses the slot; 0x080A39EC's OAM index 0x03003B20 counts
  down per call and must be reset each frame; the fireball's slot shows as +0x0E = 5.
  Sheet `objects/piranha_a6.png`, rendered with 2-2 loaded.
* List row = the pipe's top row; init 0x080550DC: x + 8 (centred on the 2-column pipe),
  home y +0x35:+0x3A = y, reach +0x3F = 0x19 (A0/A4) / 0x21 (A2/A6), +0x1C = reach - 16.
* Phase +0x3B & 3 through 0x0816E61C (ceiling plants use phase + 2 for the hidden test):
  0 hidden 0x08055A24: when timer +0x23 is 0, come out unless the player is within 27 px
  ((u8)(dx + 0x1B) > 0x36, dx from 0x08049F48); 1 rising 0x08055AFC: 1 px/frame (speed byte
  -0x10 via 0x08049E80) until y = home - reach; 2 out 0x08055B34: until the timer runs out;
  3 sinking 0x08055C04: 1 px/frame while y + 1 < home (stops 1 px above home). Each change
  (0x08055914): timer 0x30 (types < 0xA4) or 0x60. Timers +0x23..+0x28 count down every
  frame in the object loop (0x08044ACC). Chomp counter +0x3C +1 per frame (0x08055C3C).
* Fire (types with +0x1D bit 7; 0xA4 ported): every phase waits 0x60 (0x08055914). Main
  sets +0x1A bit 6 = 0x0816E62C[side] (0x40 when the player is right: the head turns). Out
  of the pipe (floor plant: phase 2 0x08055B34; ceiling plants do it in phase 0 0x08055A24)
  +0x3C is zeroed after main's +1 (mouth shut) and it spits at timer 0x28 if
  (+0x3D | world) is 0 (World 1), else at 0x10 and 0x40 (0x03003A2F set: only +0x3D).
* Spit 0x08055938: 0x0808C950(obj, 3) looks for a free slot among projectiles 3..0 (slots
  0x03007848 + 0x8EC + i * 0x18, six in all, +0x0E type 0 = free) and gives up if the plant
  has +0x1B | +0x14 set (0x08049D00). Slot: +0 x = plant x + 3 px, +4 y = plant y (+16 px
  for ceiling plants), +0x0E = 5, +8 y speed = 0x0816E618[far] (0x0B, 0x05), negated if the
  player is above (0x08049FDC: player y - y < 0), +0x0A x speed = 0x0816E61A[far] (0x0B,
  0x0E), negated if the player is left; far = (u8)(dx + 0x50) > 0x9F.
* Projectiles: 0x0808FB08 per slot (after a platform carry 0x0808FAC0): removed (0x0808C9A4)
  unless screen x + 8 is in 0..0x100 and (screen y + 0x14) >> 8 is 0, then handler
  0x08170BB4[type] (4 and 5: 0x0808D774): +0x13 += 1, x += vx * 0x10, y += vy * 0x10 (1/16
  px per frame, a straight line), draw 0x0808D5F0.
* Fireball draw 0x0808D5F0: OAM index 0x46 + 0xCCD + 0xCD2 (0x08088EAC), tall 8x16 (attr0
  0x80), tile 0x08170AEA[(+0x13 >> 2) & 3] = 0xC2 / 0xC3, palette 1, priority 1, h-flip when
  vx < 0, frames 2 and 3 flipped both ways. Then 0x0808CC9C: touches the player when
  (y - player y - 0x08170A9C[big] + 8) as u16 < 0x08170A9E[big] ((0x12, 0x10) small,
  (0x0A, 0x16) big; big = form != 0 and not ducking) and (x - player x + 6) as u16 < 0x10:
  0x0808CAEC hurts (0x0804A5F4); with +0x3D (star) the fireball turns into a puff (0x16,
  sound 0x7F) instead. The fireball is not used up by a hit.
* 0x0808CAEC in full (only with player +0x3C, 0x03007848 + 0xBD1, +0x62, 0x03003D05 and
  0x03003AE1 all 0): with player +0x52 set (the Tanooki statue's timer, 0x08097FE0) only
  type 0x10 does something (its +0x12 = 1, player +0x1D = 0xF0, sound 0x8A); else type 6 sets +0x14 = 5, type 0x10 (unless
  0x03007820 + 0x39) adds 1 to 0x030038C6, plays 0x21, keeps the clock digits and frees the
  slot, and any other type (1 hammer, 2 boomerang, 5 fireball, ...) hurts (0x0804A5F4) or,
  with the star (+0x3D), 0x0808CA84 turns the slot itself into a puff: +0x0E = 0x16, +0x14
  = 0x1F; 0x0808CAEC plays sound 0x7F first (pan 0x03002D7C = x - camera x, not ported).
  Ported (`Game::puff_projectiles`, sound included).
* Puff, type 0x16 (0x08170BB4[0x16] = 0x0808F568): +0x14 = 0 -> slot freed (0x0808C9A4);
  else clamped to 0x17, -1 unless the player is busy (0xBD1), drawn: two 8x16 OBJs at x and
  x + 8 (the second h-flipped), tile 0x08170B64[+0x14 >> 3] (0x83, 0x82, 0x81), palette 1,
  priority 1. It does not move. So it shows 0x17 frames (+0x14 0x16 down to 0) after the
  hit frame, holding its projectile slot (the fire plant's four, 0x0808C950; the Bros'
  0x0808C8FC; the battle chest's 0x0804D12C wait for the slots to empty). The port's
  `fortress::Puff` used to drop the frame at 0; it now keeps it (the same handler draws the
  fortress's puffs). On the hit frame the ROM still shows the projectile (drawn before
  0x0808CC9C); the port shows the puff from that frame.
* `sma4-extract`: `objects/piranha_a4.png` (16 cells: 4 frames x looking left / right x down /
  up, the draw run with the scratch player above or below) and `objects/fireball.png` (spin
  frames flying right, then left; 0x0808D5F0 run on a fake slot).
* Draw 0x0805564C (only in phases 1-3): head 16x16 (two 8x16, tiles 0x0816B4A0[type] =
  0x140 / 0x142 chomp, mirrored halves; Venus 0x148/0x149) at y + 1, palette
  0x0816A770[type] (A0 2, A2 1); stem 0x141 (palette 2) at y + 17. Frame (+0x3C >> 3) & 1,
  +2 while less than 0x11 px out (stem tile 0xC8 = blank). Main then draws two 16x16 mask
  OBJs (0x080A39EC, tile 0x46, priority 1) over the 32 px above the pipe top, hiding the
  part of the plant inside the pipe.
* Contact: +0x64 = 0x0816A516[type] = 0x1002 / 0x100A: bit 0x1000 makes 0x08048F80 send
  even a landing to 0x08048D88 (hurt). Box 0x08169F44[+0x64 & 0x3F] (dx, w, dy, h) =
  (2, 12, 2, 24) green / (2, 12, 2, 20) red.
* Tail (0x080496B8): skipped while hidden (+0x14 set by main in phase 0, 0x0816AAF7 bit
  0x80); otherwise 0x0804955C: sound 0x7F, chain points, state 6 -> class 0x0816A89D & 0xF
  = 7 (0x08044460): state 8 puff, timer +0x23 = 0x1F. Puff 0x08044550: two 8x16 at x, x + 8,
  tile 0x08169484[timer >> 3] (0x83, 0x82, 0x80, 0x81), palette 1, removed at 0.

## World 1-3 (level 0x0C, tileset 1, enemy list 0x3F)
Goombas, Paragoombas and Koopas as in 1-1; new: two Boomerang Bros (0x82), bricks
(behaviour 6), the multi-coin brick 0x6D (behaviour 8), the white block and the invisible
trigger 0x07. Tile 0x74 is a wood block; second-plane ids 0x164/0x165 are grass tufts
(not solid). Pipe area 0x14E has no reachable entrance.

## Boomerang Bro (type 0x82, init 0x08068E80, main 0x08068F78)
* 16x32 (feet probe y + 0x20), contact box 0x08169F44[2] = (2, 12, 2, 24). Init leaves
  the speed at 0.
* Phases +0x3A & 3 (0x0816F058): stand 0x08068EA8, walk right at 8 0x08068F5C, stand, walk
  left 0x08068F68; a walk lasts 0x40 frames, a stand 0x10 (+0x34). Faces the player every
  16 frames (0x0816F068).
* Walking, the throw counter +0x3D throws when (+0x3D & 0xBF) == 0x1F (+0x23 = 0xF: throw
  pose); it hops (speed 0xD0) when the frame counter wraps. Random hop / start phase read
  the slot's random byte 0x03003879[slot].
* Stomped: 4 steps up the score chain (0x08169799[0x82] & 0xF4 == 4; first one 1000).
* Boomerang: projectile type 2, thrown by 0x08068B04 into the highest free slot
  (0x0808C8FC), handler 0x0808D378. In the hand 15 frames (0x0808C9AC, +0x14 low nibble),
  8 px behind the facing, 3 px down (0x08170A90 / 0x08170A96). Then across at +/-0x20 for
  0x40 frames of +0x15, 1 a frame back toward -/+0x20 holding 0x30 frames at each end
  (0x08170ADE / 0x08170ADC); vertical every other frame by 1 between -0x16, 0x12 and back
  to 0 (0x08170AE0). Caught by its Bro (0x0808D2D4, on frames where slot + frame is even).
  Hurts like a fireball (0x0808CC9C).
* Validated: ROM main + projectile loop vs port on both 1-3 Bros, player either side, 600
  frames each, identical (random bytes 0).

## Random generator (0x08026294)
19 bytes at 0x03003878, seeded 0x88, 0, ... (0x08094CBC / 0x080ADF48), stepped once per
main-loop frame (0x08000698): new top bit = bit 1 of byte 0 xor bit 1 of byte 1, every byte
shifts right into the next. Objects read 0x03003879[slot]. Port checked against the ROM
routine for 5000 steps from the seed.

## Bricks (behaviour 6, 0x080A0024) and multi-coin brick (behaviour 8, 0x080A0154)
* Brick: a coin sitting on it is knocked out (0x080A03E0, the brick handler's first call;
  nothing else calls it): the raw tile above (0x080A3760, no P-switch swap) is 0x40, or
  0x67 while 0x03003CF8 runs (a brick shown as a coin; 0x66 / 0x05 are not), -> tile
  change kind 2 on it, then 0x080A03A8 with the hit's own probe point (AE1 put back): a
  coin and its pop as from a coin block. mGBA (1-1, coin poked on (127, 23), the tail
  breaking (127, 24)): coin +1, pop y 0x16C.. at column 127 on the hit frame, as the port.
  Small player's head only bumps
  it; big head, raccoon tail or kicked shell (probe 4) breaks it: sound 0x5D, 10 points, no
  bump object (0x0804C8B8 needs a result), cell emptied (tile change kind 2).
* Debris (effect kind 2: init 0x080A0024, step 0x0809098C, draw 0x080907F0): four 8x8
  pieces of tile 0xA5 from the cell's top-left; top pair rises at -6, bottom pair (8 px
  lower) 2 faster down; speed +1 every 4th frame; spread 1 px a frame each side; flips from
  frame counter bits 1/2; gone 0xB0 px into the screen.
* Multi-coin: notes its cell (0x03003D00), timer 0x03003CFE = 200 (-1 a frame in
  0x08094780), coin like a coin block (0x080A03A8); while the timer runs the cell keeps
  its result; after, it becomes a used block.
* Bump init 0x08084EB8 pushes the player down (speed byte 0x20, sound 0x60) only for head
  hits, not tail or shell hits.

## White block (0x0809E164) and behind the scenery (0x0809588C)
* Plains tilesets: standing on ids 0x25-0x27 with Down held for 0xF0 frames drops the
  player 6 px into the block and sets 0x03003D06 = 0xF0.
* 0x0809588C: 0x03003D06 runs down on odd frames; while the tile at (frame x + 8, frame y
  + 0x14 small / 0x0A big) is not sky (0x80 / 0x41) it is held at >= 1 and 0x03003D05 is
  set: enemies and their projectiles ignore the player.
* While 0x03003D06 != 0 the player (and skid dust) use OBJ priority 2: under the level
  (BG1), over the background scene (BG2).
* 1-3's end zone (from col ~0x8E) is metatile 0x00, not sky, so a player who reaches it
  while still behind stays behind (0x03003D06 held at 1) and can get to trigger 0x07.

## Warp trigger 0x07 and World 1-3's hidden Toad House (level 0x106)
* Trigger (1-3 list: col 0x96, row 0x18; init 0x0804E460, main 0x0804E718): when
  0x03007848 + 0xBD1 == 0 (nothing busy), 0x03003D06 != 0, ((obj x - player x) >> 10) + 4
  < 8 and ((obj y - player y) >> 10) + 8 < 16 (1/256 px: 16 px across, 32 px up/down of
  the player's frame): 0x03003CAF = 1 (chest choice), player +0x1C/+0x1D = 0, 0x03003B10 =
  0x0816BA52 (enemy list by address: Toad 0x34 at col 0x0C row 3), level 0x03003B0A /
  0x03003B08 = 0x106, object stream 0x0815BA83, 0x03003CA0 = 5, 0x030037A5 = 5 (a stats
  flag only).
* Switch 0x08005C4C -> 0x08132464[5] = 0x0800578C: camera x 0, player x = 0x20 (byte +1,
  +2 = 0), y high half = 1, tileset 0x03003849 = 7, then 0x08005260. The loader 0x08014F20
  special-cases stream 0x0815BA83: y = start y 0x0813789A[header 4 >> 5] (0x140) - 0x10.
* Tileset 7 class 0x08172BCC[7] = 6 (0x03003CF1). High ids 0x10C-0x111 collide as
  0x81-0x84 (the chest, 0x0813E174[7]).
* Toad (type 0x34, init 0x0806E2B8): +0x3A = kind = y bits 16-23 (row >> 4; +1 if
  0x03003AF7), y high half = 1 (frame y 0x130 here), player freeze +0x40 = 0x76 (0x080A8000
  only draws while it counts down), 0x03003D06 = 0, scroll stop 0x03003D0F = 1, BG3 on
  (0x03002D84 | 0x800) with priority 0 and scroll 0x03003760/64 = 0, box address
  0x0300384B/C = (BG3CNT & 0x1E00) * 8 + 0x4C. Main 0x0806E4FC: +0x1A = facing (0x40 when
  Toad x - player x < 1 px), then phase 0x0816F440[+0x3B], draw 0x08047340 (frame 0;
  sprite y + 6 .. y + 32), phase again (twice a frame unless 0x03003774 == 0x19).
  - Phase 0 0x0806E384: one box row through the VRAM queue 0x02000400: 0x12 entries from
    0x0816F3CA + 0x0816F436[row] * 2, +0x40 bytes a row; after 8: text 0x080AB0CC(message
    0x0816F3C4[kind] = 0x0C / 0x0B / 0x0D, map index (BG3CNT & 0x1E00) * 4 + 0x47), +0x23 =
    0x10.
  - Phase 1 0x0806E490: when +0x23 is 0, 0x080AB140 writes the next byte as a BG3 tile id
    (0xF0 next row +0x20, 0xFE skip, 0xFF end -> phase 2); sound 0x1B per letter; +0x23 = 4.
  - Messages: 0x08244318[language] -> pointer table -> bytes. Kind 0 (1-3): "One toot on /
    this whistle / will send you / to a faraway / land!".
* Chest 0x0809E39C (class 6, player +0x3B/+0x52/+0x3E clear, B pressed 0x03003AEC bit 1)
  -> 0x080A7B9C: probe tile 0x03007820 + 0x0D in 0x81-0x84, player +0x8C bit 0, frame x
  low byte not in 0x58..0x60 / 0x80..0x88; chest i = 0 / 1 / 2 by x < 0x60 / < 0x88;
  0x03003CB8 = 0x08173772[i] (0x40, 0x68, 0x90), 0x03003CBC/BD = 0x160; item = 0x08173785[
  0x03003CAF - 1] (CAF > 5: + 0x08173775[random & 0xF] via 0x08173794); player speed 0.
  0x0804A9A0 makes object 0x35 in slot 0: +0x17 item, x = chest x, screen y 0x60, speed
  0xD0, +0x24 = 5, +0x1C = first free inventory slot (0x03002C2E), sound 0x1C.
* Item 0x35 main 0x0804FFFC: player +0x40 = 2 every frame, input cleared. While +0x24
  runs and speed is 0xD0: 0x0804FF38 clears two box rows a frame (fill 0xFF from row
  2 (+0x24 - 1)); at +0x24 == 4 Toad -> phase 2. Then each frame: speed 0xD0 -> tile change
  0x14 (0x03003CF5 / 0x03003BF5; 0x08027E3C: cell id 0x0813AA00[0x13] = 0x007, BG entries
  0x0813AA24[0x13 * 4..] = 0xB308 0xB309 / 0xB318 0xB319 at x >> 3); 0x08049E80 moves y
  only (+ speed * 16); speed + 1; at 0: +0x24 = 0x70, inventory[+0x1C] = item, 0x03003CA9 =
  0xC. Drawn every frame while rising, then when frame & 0xC != 0: two 8x16 OBJs, tiles
  0x0816E43E / 0x0816E44B[item], 0x0816E458[item] (palette bits 3-1, right half flips
  bits 6/7), OAM y = y - 1. When +0x24 runs out: sound 0x11, 0x03003772 = 1, 0x03003CAA = 1
  and the item stops drawing.
* The chest's cells (mGBA, page buffer 0x0202E000 diffed every frame): 4 frames after B
  (the item's first move) the two cells under the lid, (chest x >> 4, 0x16) and the next,
  get low bytes 0x86 / 0x87 with their plane byte kept: the middle chest 0x10C 0x10D ->
  0x186 0x187, the right one 0x81 0x82 -> 0x86 0x87 (not the 0x007 of 0x08027E3C's table,
  whose index 0x03003AD8 was stale then). The probe 0x080A7B9C no longer finds 0x81-0x84
  there; the picture is the BG lid alone.
* The exit is the map's item panel (0x08132534[0x03003CAA], see "Item panel"), recorded in
  mGBA in a map house and the white one alike (frames after B; the item in the inventory
  at 51): CAA 1 at 163 (BG0 VOFS -0x7C that frame, the bar going down by 4), 2 at 168
  (VOFS -0x77, the panel's map), 3 at 169, 4 at 170 (+ 8 a frame), VOFS -0xF at 183, where
  0x0800737C asks 0x08028548 (level in 0x0813F724, tileset 7 or 0x11, or mode 0x48: yes for
  a Toad House, unless 0x03003AF7 = 2): no menu, CAA = 9, 0x03003CB1 = 0x70 and the cursor
  on the highest used inventory slot (0x03003CAB = slot - column, 0x03003CAD = column,
  0x03003CAC = (column + 1) * 0x18). 9 (0x0800755C) draws the cursor (0x08006A80; in OAM
  from 185) until CB1 runs out: 0x03003851 = 0, mode 0x1B at 295. The screen fades out as
  QUIT's does (4 off each 5-bit channel every other frame: darker at 297, 299, ... black at
  311), mode 0x1C at 310, the map (mode 0x11) at 328.
* Port: `sma4-core/src/toad_house.rs` (`ToadHouse::exit_panel` runs `inventory::Inventory`
  for the panel, `ToadHouse::fade`; `Level::set_quiet` for the chest's cells; the test
  `a_map_toad_house_gives_an_item_and_is_done_after` checks every frame above). Not ported:
  the sounds.

## The map's Toad Houses (tileset 7, level 0x102)
Checked in mGBA (World 1, Mario poked onto the house at (12, 3), A).
* Map node: tileset 7, level 0x102, enemy word 0x8700. 0x08009A3C: a bit-15 enemy word
  sets 0x03003CAE = low byte, the chest choice 0x03003CAF = high byte & 0x7F (7). The
  house's list is 0x0816BA4C (0x03003B10): Toad (0x34) at col 0x0D, row 0x13, so kind 1:
  message 0x0816F3C4[1] = 0x0B, "Pick a box. / Its contents / will help you / on your
  way." Three chests (collision ids 0x81-0x84 at cols 4-5, 6-8, 9-10, rows 22-23).
* Arrival: frame (0x18, 0x130); Toad's freeze and box as in the hidden house.
* Item (0x080A7B9C): index = choice - 1; from 5 on, 0x08173794[index] +
  0x08173775[0x03003879 & 0xF] (0, 1, 2 repeating); item = 0x08173785[index]: choice 7 ->
  1 / 2 / 3 (mushroom, fire flower, leaf). mGBA: random byte 0x5A -> the flower.
* Timing (mGBA, B at frame 0): the item in the inventory at 49, the exit (mode 0x1B) at
  293, the map (0x11) at 326. The house's spot is done afterwards (tile 0x40).
* Items 1-11 as the house draws them (object 0x35's tables 0x0816E43E / 4B / 58):
  mushroom, flower, leaf, frog, tanooki, hammer suit, cloud, P-wing, star, anchor,
  hammer (`objects/house_items.png`).
* Port: `toad_house::chest_item`, `Game::enter_map_house` (`house_choice` from the node),
  `sma4-extract` level 0x102 and `toad_message_1.bin` / `toad_text_1.png`.

## The map's item panel (L)
Checked in mGBA (items poked into 0x03002C2E). See `sma4-core/src/inventory.rs`.
* L on the idle map (0x0800D5B4): sound 0x1E, 0x03003772 ^= 1 (the map pauses), then
  0x08132534[0x03003CAA]: 0 0x08005ECC init (cursor row 0x03003CAB = 0, column 0x03003CAD
  = 0, x 0x03003CAC = 0x18); 1 0x0800731C BG0 VOFS (0x0300374C) - 4 a frame from -0x78
  to -0x90, then -0x77 and the panel's map LZ77 0x0821F674 into BG0; 2 0x08005F44, 3
  0x080069FC (0x0800602C: icons, BG entries 0x0813AC28[item * 4..], top-left, top-right,
  bottom-left, bottom-right; 9 a row, rows 24 px apart); 4 0x0800737C VOFS + 8 to -0xF;
  5 0x08006E48 the menu; 6 0x08007458 VOFS - 8 to -0x77, then -0x90 and the bar's map
  0x0821F528; 7 0x080074C4 VOFS + 4 to -0x78, then the item's effect; 8 0x08007524
  unpause. mGBA: VOFS -0x7C at frame 2 ... -0x77 at 7, -0xF at 22.
* Menu: B / L close (sound 0x1E). Up / Down (only when slot 9 is used): row +- 9
  (0x0813AC16), not into an empty row; the column then moves left onto an item. Left /
  Right (only when slot 1 is used): column +- 1 (0x0813AC22), x +- 0x18 (0x0813AC1C),
  wrapping at 0xF0 / 0 (0x0813AC1E -> 0x0813AC24 / 0x0813AC20), skipping empty slots;
  sound 0x45. A: 0x081324F4[item] decides (sound 0x1A if not), map +0x68 = item << 2 | 1,
  close; the whistle (+0x68 & 0x3C = 0x30) stops the music.
* Cursor 0x08006A80: OAM 0 at (0x03003CAC - 8, 0x081324EC[row] = 0x3F / 0x57 / 0x6F /
  0x87), 16x16, tile ((item & 7) << 1 | ((item & 8) << 2 | 0xC0) << 1 | 0x10), palette
  0x081324DC[item]: the item in colour over its faded icon.
* Effects 0x0813249C: items 1-8, 14 0x080062BC (map form 0x03003CB6 = 0x0813ACF0[item],
  0x03002CE2 = form (8 -> 3, 7 not kept), the new form's palette (below), sound
  0x0813ACD0[item], 0x03003CB1 = 0x14); 9 0x08006454 (player +0x5C = 1: the next level
  starts with a star); 10 anchor 0x080064C4; 11 hammer 0x08006610; 12 Warp Whistle
  0x08006850; 13 0x08006944; 15 0x08006984. The used item leaves the list (0x080061E8:
  the rest closes up).
* Checks 0x081324F4[item] (nonzero = refused, sound 0x1A): items 0-3, 5-8, 14 0x08006C7C
  (never); frog 0x08006C80 (0x03003A74 bit 4, set only by item 15); Starman 0x08006CA8
  (player +0x5C already set); anchor 0x08006CC8 (refused once this world's 0x03002D4C bit
  is set, in World 9, or with no map object of kind 2, the airship); hammer 0x08006D20
  (directions 3..0 through 0x08010D18: a neighbouring tile 0x51 / 0x52, a rock); whistle
  0x08006D60; music box 0x08006DC4; 15 0x08006DFC.
* Map forms (0x0813ACF0[item]): 1-6 the forms, 7 the cloud, 8 the P-Wing; 0x03002CE2 (the
  level form) takes the item's but for the cloud (8 -> 3). 0x0800B648 (the map init after
  any level) sets the map form back to 0x03002CE2: the cloud and the P-Wing last until the
  next level. The P-Wing: 0x08094E4C each frame with map form 8 (and +0x105 & 0x30 = 0)
  sets the P-meter 0x7F and +0x20 = 0xFFFF. The cloud (0x0801112C): on a spot not cleared,
  a move away (not back the way he came) is allowed with map form 7, which then becomes
  0x03002CE2.
* Puff (0x08005E10, mGBA with a mushroom): the form changes at the end of state 7 (frame
  19 after A), 0x03003CB1 = 0x14; OAM 24-27 (4 x 16x16, flips none / h / v / both,
  palette 1) at map +0x63 / +0x64 - 8 (Mario, or the rock) with tile 0x0813AD24[(CB1 &
  0x1C) >> 2] (0x1E, 0x1C, 0x1A, 0x18, 0x16, 0x16), drawn then counted down; state 8 waits
  for 0 (frames 20-39), the map goes on at 40.
* Hammer 0x08006610: the rock's tile becomes 0x0813AD3F[tile - 0x51] (0x45 / 0x46), its
  completion bit 0x02001420 is set (so the map init redraws it open), sound 0x5D, the puff.
* Anchor 0x080064C4: 0x03002D4C |= 1 << world, sound 0x4B. An anchored airship shows an
  anchor (0x08031C74): OBJ tile 0x8C, palette 0, priority 2, 10 px right of it and 7 px
  above, while frame counter bits 4-5 are not both 0, not in sub-state 2.
* Port: all of items 1-13 (checks and effects; items 14 / 15 refused: only the e-Reader
  gives them; 14 is map form 9, whose map init loads player form 7's palette, and 15 sets
  0x03003A74 bit 4, read by some 40 routines).
* Music box (13): 0x08006944 sets 0x03002D50 |= 2 << world * 2 (world = 0x03002A69 &
  0x7F), music 0x0F (0x080E7A8C, 0x0300392E = 0x0F; the map music 0x0800B57C /
  0x0800D5B4 picks 0x0F while the bits are set), no sound, no puff; checked by 0x08006DC4
  (refused with the two bits set or world >= 8). The bits are counted down by 0x080270B8,
  run by the level exit 0x080277EC (sub-state 0x1C, also the spade game's end, and after a
  lost life) unless player +0x105 & 0xC0 is 0x40 or 0x80 (0x08014F20 sets it at level
  load: 0x40 for stream 0x0815B574, level 0x102, the map's Toad Houses; 0xC0 for 0x0815BA83,
  level 0x106; 0x80 for 0x081628A0, level 0x240) or an e-Reader level runs ((0x03007616 |
  0x0300761A) & 7). 0x080277EC skips 0x080270B8 for the King's room after the castle
  (0x0300386B) and object 0x120's exit (0x0300388E, not in World 1); with 0x03003A53 & 6
  (e-Reader) 0x080270B8 restores the bits saved at level entry (0x08026DA8: 0x0300760A).
  The save block 0x03002A60..+0x31C holds them (a new file: 0).
* While a world's bits are not 0: 0x08031558 returns for walkers not of kinds 9-12 (no
  sway; frozen where they are), and in sub-state 0x0C skips the direction and the step;
  0x08031264 still copies the position and counts down, but no meeting (0x08031190) and
  no walking sound 0x7D. 0x08031DDC: frame index (kind - 1) * 3 without the frame
  counter's + 1 / + 2 (the lying pose, frame 0) but for kinds 1, 2 and 13-16; kind 5 loses
  its 16x32 shape (attr0 0x9000 / attr1 0x8000, tile | 0x200, y - 0x10) for 16x16; contact
  only for kinds 2 and 9-15.
* mGBA (World 1, the box poked into inventory slot 0): used at sway timer 0xB7, the
  Hammer Bro stays at x 0xA1 lying down; a life lost in 1-1: bits 2 -> 1, sub-state 0x0C
  lasts 0x20 frames with no step, the Bro snaps to its cell 0xA0; a second: 1 -> 0 at the
  exit, so the Bro walks on that same way back (0xA0 -> 0x80). Port: `Game::music_box`,
  `MapObjects::asleep`, `level_exit_kind`.
  Art: `map/item_panel.png` (BG0's panel map), `map/item_items.png` (icons, cursor items,
  the whirlwind), `map/puff.png` (row 1: the item puff), `map/anchor.png`, the map forms'
  sprites `map/world{n}_mario.png` (map forms 0-9; 0x0800B4F0 loads each form's palette,
  the P-Wing keeps Mario's own), from the maps' VRAM. Their sounds play (0x0813ACD0[item],
  see "Sound effects").
* The item's palette (0x080062BC, no flash): OBJ palette 7's buffer 0x020002E0 (copied at
  the next VBlank, 0x03003782 |= 2) gets 16 colours `ldrh` from 0x0821E380 + (0x0813AD00[i]
  + n) * 2 through the colour curve 0x08007B5C; i = the item (14: 3), + 9 for Luigi.
  0x0813AD00 = 0x50, 0x50, 0x90, 0x50, 0x70, 0x60, 0x80, 0, 0x50 (Mario's 0-8), 0x70, 0x70,
  0xA0, 0x70, 0x70, 0x60, 0x80, 0, 0x70 (Luigi's). Halfword 0x50 / 0x60 / 0x70 / 0x80 /
  0x90 are 0x0821E420 / E440 / E460 / E480 / E4A0, the very palettes 0x0809FB54 loads for
  forms 0-1-3 / 5 / 4 / 6 / 2 (0x08173050); 0 is the cloud's, the one 0x0800B4F0 loads for
  map form 7; the P-Wing's 0x50 is Mario's own, which 0x0800B4F0 then leaves alone. So the
  palette changes on the frame the form does, to the one the new form's sprite already
  has: for Mario nothing to port. Luigi's rows differ (0xA0 = 0x0821E4C0, his fire), and
  item 14 (map form 9: 0x0800B4F0 loads player form 7's palette, Mario's Tanooki-like
  0x0821EF80 with 0x33FF) is refused.

## Frog, Tanooki and Hammer suits (forms 4, 5, 6)
Checked in mGBA (form poked into player +0x37 in World 1-1 / 1-5, frame-by-frame replays
of the player against the port). See `sma4-core/src/player.rs`, `fire.rs`.
* Per-form handlers 0x08172C34[form (+8 in water)]: frog 0x080964C4 / water 0x08096588;
  Tanooki 0x08096778 / 0x08096798 (the statue 0x08097FE0 first, then the raccoon's);
  hammer 0x0809647C (as fire) / 0x08096494. Speed steps 0x08172C96[form * 8]: the frog's
  friction -0x100 and acceleration 0x200; the Tanooki and Hammer suits use the small
  form's friction -0xA0. Tail forms (0x08173040 bit 0): 3 and 5. The small form and the
  frog never crouch (0x0809588C). Hit (0x0804A5F4): a suit is lost with sound 0x4F and an
  effect (0x0804A420, below), Mario big.
* Lost suit (0x0804A420(0x08169DB8[form]): frog 1, Tanooki 2, Hammer 3; 0 when +0x4F is set,
  the Kuribo's shoe, which takes this branch whatever the form and clears +0x4F): the first
  free projectile slot from 14 down to 0 (0x03007848 + 0xA3C - k * 0x18): type 9 (+0x0E),
  x / y the player's +0 / +4, +0x08 (vy) = -0x30, +0x0A (vx) = 0x10, +0x14 the kind. The
  form itself changes the next frame (+0x50 = 2 -> big). Handler 0x08170BB4[9] = 0x0808DD7C:
  0x0808D0E4 unless paused (0xBD1): x += vx * 16, y += vy * 16, vy += 2 below 0x6E; OAM
  from 0x08088EAC (entries 70 + 0xCCD + 0xCD2). Kind 0: one 16x16 OBJ, tile 0x58, palette
  2, h-flip while vx > 0. Kinds 1-3: two 8x16 OBJs (shape 2, size bits left as they are:
  0), the second a copy 8 px right and h-flipped (0x0804B040), tile 0x08170B06[kind * 2]
  (0x20D / 0x20E / 0x20F; 2D mapping), palette 0x08170B16[kind] = 1, priority 1. The slot
  loop 0x0808FB08 frees it (before the handler) when (x - camera x + 8) leaves 0..0x100 or
  (y + 0x14 - 0x03003CE0) leaves 0..0x100 (type 9 is not among the types allowed above the
  screen). mGBA (Tanooki, World 1-1, form poked): the slot moves on the hit frame itself;
  40 frames of slot and OAM as the decompile says, white outline (palette 1). Port:
  `sma4_core::suit_loss`, its own list (World 1's projectiles never use slots 6-14).
* Frog on land: after the speed updates, on the ground with +0x67 = 0 the speed is 0, and
  Left / Right start a hop: +0x67 = 0x1F (sound 0x42), counted down each frame; pose
  0x08172C78[+0x67 >> 3] (0x15 0x17 0x16 0x15; the jump's air flag counts), in the air
  +0x67 = 0, pose 0x17; at P-speed 0x17 (0x08097ACC). mGBA replay: identical.
* Frog in water (0x08096588): Up / Down (Up not at the surface, +0x103 bit 2) set the speed
  byte to -0x10 / 0x10 (0 when 0x14 px above the screen), else it eases to 0; Left / Right
  set 0x10 the held way, else it eases to 0; A held doubles both. Pose 0x0813DD64[up,
  down, across] (0x12, 0x24, 0x21) + 0x0813DD67[(frame >> 3, >> 2 with A) & 7]; idle
  0x15 on the floor, else 0x1F / 0x20 by frame bit 3. The handler touches only the speed
  bytes and the pose: the ground flag stays as the collision left it, so swimming Down
  along a sloped floor he is still standing when the next 0x0809588C finds his head out of
  the water, and he leaves it there (the port used to clear the flag for Up / Down alike,
  so it kept him in the water and stepped him on up the slope a frame longer; now only a
  rise clears it). mGBA replays (World 1-5's first pool and the V-shaped one at columns
  61-67; Right, Left, Up / Down / A combinations, 110 frames each): positions, speeds and
  the water flag identical for the whole time in the water, except the Up + A leap frame
  at the surface, which hangs on the next frame's buttons (one frame, then identical).
  Climbing out up the slope he wades (feet in the water, head out) and 0x08096884 lets the
  frog's hop grow to his own tops (0x18 / 0x28 / 0x38, see "Wading"), 1 a frame from the
  floor table, where the port used to hold him at 0x10 (`FROG_WADE_MAX`). mGBA replays (the
  V-shaped pool, out to the right with Right and Right + B, 150 frames each): speeds and
  positions identical. Left (2026-12-11, 24 runs from four start x and two heights: Left
  then Left + B, Left + B, and Left with A hops): identical out of the pool and down the dry
  slope (the 1 px blips and the -0x19 speed seen earlier are gone), up to the pipe at x 748,
  where the wall stop was a frame early (see "Walls in the slope pass"). What still differs:
  a hop pressed the frame after a button (the one-frame lead), and the pipe's enemy hitting
  the frog at another frame (the recording starts from a savestate, the port from a fresh
  level).
* Tanooki statue (0x08097FE0): Down held + B pressed (not carrying) -> puff +0x3E = 0x17
  (sound 0x4B), request +0x50 = 0x20 -> +0x52 = 0xC0 (0x080952F0), crouch off. While
  +0x52 is set: -1 a frame, pose 0x1E in palette 0x08173050[7], speed across 0 (unless
  sliding), +7 to the fall in the air (it may still rise), no other handlers; Down let go
  or 1 left: a puff again. Hits ignored (0x0804A5F4). mGBA replay: identical (the frozen
  frames' move lands one frame earlier in the port, as for every move).
* Hammer (0x0808C068, forms 2 and 6, not crouching): projectile type 2 (0x0808BECC): 3 px
  left of a fireball, speed -0x30 up, 0x10 across plus the player's own speed when it goes
  the facing way; y += vy * 16, x += vx * 16, every 8th frame vy + 0x10, no limit, no walls
  (0x0808B9F4). Enemies (0x0808B2F0): knocked out like by a fireball, fire-proof ones too
  (none has 0x0816A516 bit 0x400), cooldown +0x10 = 2. A hammer brick breaks and bursts it
  (below). Draw 0x0808B6A0: tile
  0x21C, spin step (+0x0F >> 2) & 3. mGBA: spawn, path and fall steps identical.
* Hammer bricks (0x0808B9F4 -> 0x0808B258 each frame, after the draw, not paused):
  0x080785B0(x + 4, y + 8): 0x080784D8 reads the cell (0xFF below the level height
  (player +0xCA) or past x 0xFFF; level RAM low plane 0x08136134[x >> 8], high plane
  0x08136174[..], offset (y & 0xFF00) | (y & 0xF0) | (x >> 4 & 0xF)); a high-plane cell
  gets its code from 0x080A06E8. Code 0x0F = metatile 0x134 (handler 0x0817315C[0x0E] =
  0x080A04B0 returns 0x60: solid for everything else). Then 0x0804AB08(x, y, 0x80): the cell
  becomes 0x080 (redraw queued at 0x02000400); an effect kind 2 (0x080904FC slot, 0x7E0 +
  k * 0x14) at the probe point itself (screen y, y + 8, x; not the cell corner, unlike the
  head's 0x080A0024), vy -6, +0x12 = 1 (draw 0x080907F0: palette 3 instead of 1); no sound
  and no points; 0x0808AA64 sets the hammer's type to 3 (the puff). No World 1 level has
  0x134 (scanned all extracted levels). mGBA (1-1, Hammer form poked, 0x34 / 1 poked into
  both planes 16 px right of and above Mario, B): the cell is 0x80 and the effect at the
  probe with +0x12 = 1 on the hammer's 6th frame, not moved that frame (effects run first),
  hammer type 3. Port: `fire::HAMMER_BRICK`, `FireStep::Smashed`, `BrickDebris::hammer`;
  the other high-plane codes (slopes and such) are still not ported.
* Art: `objects/player_form4..6*.png` (the pose slots, the statue and the frog's swim
  cells), `objects/player_hammer.png`.

## Airship on the map after a death (map object kind 2)
Checked in mGBA (World 1, slot 1 kind 2 poked as the throne leaves it, a death in a level
entered from its cell; with and without the anchor). See `sma4-core/src/world_map.rs`.
* 0x080270B8 (a life lost): the airship's counter 0x03003D51[slot] = 0x20 if the spot
  entered from (0x030037A9 / AB / AD) is its cell, else 0. Map sub-state 2 (0x08031134)
  with an airship runs 0x08030978: with its counter 0 nothing; else it picks the next spot
  of its route (0x0300386F = 0x0813A03A[world] + 0x0813A042[random & 0xF] at the world
  start, spots 0x0813AE90 / AEF0[route][0x030037EF]): not its own cell, not within 0x40 px
  right / down of 0x20 px above-left of a player's checkpoint, no walker (kinds 3-6) on
  it, up to six tries. Then 0x03003850 = 0x2C frames; then every frame with the counter a
  multiple of 4 it moves 1/32 of the way (8.8 fixed point), 32 steps, sound 0x17; at the
  end the slot is there and 0x030037EF + 1. Anchored: after the 0x2C frames it stays and
  0x030037EF = 0. Recorded: (0x80, 0xC0) -> (0xA0, 0x60) from map frame 48 to 172;
  anchored, sub-state 3 at 46.
* 0x08030844 (sub-state 0x0E): the airship faces Mario (0x03003D43).
* Port: `MapPhase::AirshipFlight` after the lost life's panel; the routes in
  `world{n}_objects.bin` (format SMA4MO02). The kind-2 airship is now drawn.
* Boarding it (0x08031DDC, map sub-state 0x0E, Mario's saved y / screen / x equal to the
  slot's; 0x08031D5C lets kind 2 through on any tile): 0x0300379D = 0x03003790[slot],
  0x0300385D = 0x16, 0x03003AF7 = 2. The iris closes as for a spot (modes 0x12-0x16), then
  0x08009A3C -> 0x08009F10 -> handler 0x08135B2C[2] = 0x08009CC4: level pointer
  0x0813AF50[world], list 0x0813AF70[world], tileset 10 (World 1: level 0x205, list 0xEF;
  then 0x206/F0, 0x207/F1, 0x208/F2, 0x204/EE, 0x209/F3, 0x20E/F4, 0x20F/F5). No throne
  room, no intro: the deck starts with its usual throw (start kind 7, 0x0809F43C), the
  clock showing and running from the start. mGBA (airship poked onto the cell right of
  START: slots 0x03002A6F / B4F / ADF / BBF and live 0x03003D16 / D34 / D25): Right held 12
  frames, sub-state 0x16 3 frames after, level mode 0x1A 198 frames later; the player
  thrown from frame x 0x90 at camera y 0x70 and landing on frame 42.
* Port: `world_map::AIRSHIP_LEVELS`, the airship branch before the walkers' meeting in
  `WorldMap::step` (no battle); `Game::play` starts the deck's throw for a kind-7 level
  (`start_landing`, shared with the area switch from the intro). Debug: `--map
  --map-airship 4,3` puts it right of START.

## Warp Whistle (item 12) and World 9
Checked in mGBA (whistle used from the panel, Mario on START). See
`sma4-core/src/warp.rs`.
* 0x08006850: side +0x15 = 1 when Mario's screen x + 8 is below 0x80 (whirlwind from the
  right, x 0x0813AD52[1] = 0xF0, else from x 0), +0x12 = 0, Mario's spot saved, map
  state +0x16 = 1, music 0x0E. Then +0x16 runs through 0x0813255C (0x08007B24).
* 1 (0x08007760): waits for 0x03003850, puts in the HBlank wave handler 0x08007664 (BG1
  line offsets 0x020033A0); +0x69 = 0. mGBA: 44 frames, the whirlwind moves from the
  frame after +0x16 = 2.
* 2 (0x08007848): the whirlwind (OBJ 59, 0x080117B4: 16x16 on Mario's row +0x11, tile
  0x0813A9FC / A9FE[1] by +0x14 bit 4, palette (0x0813A9FA[1] & 0xE) >> 1, h-flipped
  from the right) moves 0x0813AD56[side] (+2 / -2) a frame as a byte; meeting Mario's
  screen x hides him (0x030037A8 = 0xF0). Back at 0x0813AD5A (0xF0) the wave grows:
  +0x69 + 1 when 0x03003AE8 & 3 == 0, to 0x40; then 0x03003CB7 = world, 0x03002A69 = 8.
* 3 (0x08007950): Mario's World 9 spot x = 0x0813AD65[old world], y = 0x0813AD5C[old
  world] (World 1: 0x40, 0x50); the whirlwind back at 0xF0; the map reloads (mode-1
  sub-state 0x12 for 24 frames). 4 (0x08007A04): the wave shrinks the same way, then the
  whirlwind crosses again and drops Mario on his spot; at 0xF0 it is over.
* mGBA timeline (A on the whistle at 0): panel down by 19, +0x16 = 1 at 19, 2 at 64,
  whirlwind on Mario at 172, gone at 192, World 9 at 447, +0x16 = 4 at 486.
* Wave (0x020033A0 sampled at +0x69 = 39, 40): line L shifted by about (2 * amp - 1) *
  sin(2 pi (3L + phase) / 256), the phase + 1 a frame.
* World 9's map (0x03002A69 = 8) extracts with the world-map routines (16x12). Its view x
  is the one kept from the world the whistle came from (0x03003858; World 1's 8), so the
  extractor starts it there: origin (-8, -23), all 38400 px as the ROM's view.
* Its sign: the map init (0x0800B648) writes it to BG3 with 0x0800A078(0x08135D08[language])
  before the "WORLD 9" panel covers BG3; once the panel has closed BG3 holds the sign alone
  (rows 0-3, priority 1). The pipes' numbers: 0x0800C0B4 each frame (from the Mario draw)
  sets OAM 73-79 from 0x0813A577 (x, y, tile, attributes): 8x8 tiles 0xD1-0xDD, palette 1,
  priority 3. Port: `map/world9_overlay.png` (both, as a picture of the screen).
* Its pipes: the level table's tileset nibble is the world (1-7 = Worlds 2-8). 0x08009A3C
  in World 9 sets 0x03003CB7 = that and returns; after the iris (map sub-state 0x17, modes
  0x13-0x16, 58 frames) the world is switched and starts like a new one (sub-state 0: the
  "WORLD n" panel and the stars), Mario at its start (0x08039C30 / 0x0802FC00: y
  0x0813A000[world], x 0x20, view x 8, World 2: 0). Recorded in mGBA (pipe "2").
  Worlds 2-8's maps and map objects are extracted (their levels are not).

## Map scrolling across (worlds wider than a screen)
Recorded in mGBA (World 2). See `sma4-core/src/world_map.rs` (`MapPhase::Scroll`).
* 0x0800C45C (the Mario draw, Mario standing): his sprite at screen x 0xD0 or more and
  0x03003AFA (view x / 16 + 16) not yet 0x0813A4E3[world] (10 20 30 30 00 30 20 00 26) ->
  0x03003AFE = 0 (right); else with 0x03003AFB (view x / 16) not 0 and screen x 0x20 or
  less -> 1 (left); then 0x0300384F = 0x80, 0x03003CA5 = 4. 0x0800D5B4: 0x03003CA5 runs
  4, 5, 6 for 7 frames (0x080122DC), then the view moves 0x0813A4D6[dir] (2 / -2) a frame
  while 0x0300384F counts down by 2: 64 frames, 128 px. Input waits (0x0801112C).
* Worlds 5 and 8 (0x03002A69 = 4, 7) go to the vertical branch (0x03003CB2) instead; not
  ported. Vertical scrolling in general is not ported (taller windows show the map's rows).
* World 1's view in the ROM is x 8 (its new-game view, 0x08039C30). The extractor now
  starts World 1's map init from it too (0x03003858 = 8): origin (-8, -9), every pixel as
  the ROM's view; Mario, the map objects, the stars, the puffs, the iris, the wave and the
  whirlwind all follow the origin. Checked against an mGBA screenshot of the new-game map
  (best alignment at shift 0).

## World 1-4 (level 0xD2, tileset 4, enemy list 0x8D)
List: 0x1A7 (autoscroll, col 0 row 0), 0x1A8 (col 1 row 0x2C), 0xCD (col 7 row 0x12),
fourteen 0x36 falling lifts, red Koopas 0x6D, a red Paratroopa 0x6F. Header byte 4 = 0x67
(start y 0x0813789A[3] = 0x140, camera y 0x0813600E[3] = 0xF0). The pipe at col 121
(pointer page 7) leads to area 0x31 (list 0x55: Boomerang Bro at col 2, goal card at col
0x18). The tall pillars (metatiles 0x87-0x89) are level tiles; coins over them (0x40) show
the BG2 scene through their cell.
* 0x1A8 (0x0804B768): 0x0300379E = (row & 1) + 1, 0x0300379F = row & 0x7F (here 0x2C):
  the Advance Coin bookkeeping. 0xCD is the Advance Coin (init 0x08076C94, main
  0x08077720, phases 0x0816FA1C); 0x0804B768 does not spawn it while 0x03002C85 (game
  progress) is 0, i.e. in a new game. See "Advance Coin" below.

## Advance Coin (type 0xCD, init 0x08076C94, main 0x08077720)
Not what the name suggests: it is a quota marker. World 1-4 has one at (col 7, row 18).
Checked in mGBA (World 1-4 loaded from the map with 0x03002C85 poked to 1): the contact
range, the whole hit-flight-sparkle-count sequence frame by frame (phase, +0x3B, +0x23, x,
y, +0xDF8 identical to the port for 128 frames), the quota met (coins poked to 44), and an
area switch (0x03003CA0 = 3).
* Quota entry 0x1A8 (0x0804B768; World 1-4: col 1, row byte 0x2C): 0x0300379F = row & 0x7F
  (44 coins), 0x0300379E = (row & 1) + 1 (the map reward kind). 0x030037A0 is the level's
  coin counter: +1 for a coin tile (0x08094780), a coin block (0x080A03A8), a coin object
  (0x08076C10) and a few other sources. All three are cleared by 0x08017170 on the way back
  to the map (and 0x080A5A38, the e-Reader path), not by an area switch: in mGBA 7 / 9 / 1
  poked in 1-1 were still there in its coin room. Init 0x08076C94 for type 0xFD (not in
  World 1) takes the quota from +0x1C instead.
* Only spawned when 0x03002C85 != 0 (0x0804B768; 0 = new game, so the coin only shows
  once the game has been beaten). The port's `Game::progress`, `--progress <n>`.
* 0x03007848 + 0xE67 = slot + 1 when one is hit; init 0x08076C94 removes any coin while it
  is set. It survives area switches (mGBA: still 15 in 1-4's goal room) and goes with the
  object area at a level start.
* Main 0x08077720 = `0x0816FA1C[+0x3A]` (0x080770CC, 0x08077160, 0x08077218, 0x080772A4,
  0x080773E4, 0x0807742C), then the corner HUD while +0x3B != 0. The object loop counts
  +0x23 down before the handler when 0xBD1 is clear (the generic timers +0x23..+0x28).
* The objects stop while Mario changes form: see "Held while Mario changes form".
* 0xBD1 is recomputed by the player main each frame (0x08094780): player +0x62 | +0x4A |
  +0x3E | +0x3F | +0x3B | +0xDF8 | 0x03003CA0; while it is set objects (and the frame
  counter 0x03003CF6) stand still.
* Phase 0 (0x080770CC): 0x080750F0 puts collision id 0x79 (solid: 1-4's quadrant-1
  threshold is 0x4A) in the coin's cell of the page buffer 0x0202E000 while its x - camera
  - 0x10 < 0xD0 and y - camera - 0x10 < 0x80 (u16), else restores the saved byte. Draw
  0x08076CD8: phase 0 only while screen x + 0x20 <= 0x11F (and +0x1B clear), one 16x16
  OBJ, tile 0x5E, priority 1; other phases at the screen position; phase 5: tile 0x25E,
  palette 2. Then, drawn and with BD1 clear, the contact 0x0807536C (player not dying
  +0x62, +0x55, 0x03003D05 clear): boxes coin (x + 1, 14 wide, y - 3, 19 high; 0x08075330)
  and player 0x08169624[i] from the frame's top-left (0x080485A4: i = +0x93 & 0xE, | 1 for
  a big player not crouching (+0x37, +0x48), 0x11 when small and holding (+0x4F); 0 = (4,
  8, 17, 13), 1 = (3, 10, 5, 25)). 0x08048718 overlap: on each axis the distance from the
  box further left / up to the other is at most its own size (bit 1 of 0x03003ADF: player
  left, bit 0: player above). Player below: depth |dy| < 16 -> side, else head: a rising
  player (+0x1D < 0) gets +0x1D = 0 and y + 2 px; 0x03003ADF = 1 -> phase 1, +0xE67, the
  saved tile back, sound 0x5B. Player above: |dy| < his box height - 3 -> side, else, not
  rising, frame y = coin y - 0x20 and landed (0x080A3C54). Side: x speed 0, 1 px away.
  mGBA: frame x 101-123 small, 100-124 big trigger it; nothing outside that range touches
  the tile (no bonk on the invisible block).
* Phase 1 (0x08077160, the frame after): x, y -= camera (0x03003750, 0x03003754): screen
  position. t = ((0x90 - y) & 0xFFFF) / 3; x speed byte +0x10 = (-(x - 0x10) * 16) /
  (t + 0x30) (signed, truncated to a byte); y speed +0x12 = 0xD0 (-48). +0x3A = 2, 0xBD1 =
  0xDF8 = 1, player +0x40 = 0x20, sound 0x5B. mGBA: from (76, 21), speeds (-10, -48).
* Phase 2 (0x08077218): player +0x40 = 0x20, +0xDF8 = 1; x += speed * 16 (0x08049DE0), y
  speed += 2 (at most 0x30), y += speed * 16 (0x08049E80). At y >= 0x90: y = 0x90, phase 3,
  sparkle (0x08076F28), +0x23 = 0x1F. 88 frames in mGBA.
* Phase 3 (0x080772A4), timer +0x23: at 0 (and not paused): +0x3A += +0x3B, BD1 = DF8 = 0,
  player +0x40 = 0. Else the sparkle is drawn; with +0x3B = 0 BD1 = DF8 = 1 are kept and
  the handler counts the timer down (the object loop does not, BD1 being set). At 0x0F:
  +0x3B = 2 -> phase 5; +0x3B = 1 -> nothing; +0x3B = 0 -> +0x3B = 1 and, short of the
  quota (0x030037A0 < 0x0300379F), sound 0x5C and stay frozen to 0, then phase 4;
  otherwise phase 4 at once with the freeze released. 32 frames in mGBA.
* Phase 4 (0x080773E4): quota reached -> +0x3B = 2; with +0x3B = 2 back to phase 3 with
  +0x23 = 0x1F and the sparkle, unfrozen: the object loop counts it down, and at 0x0F it
  is phase 5 (mGBA: 16 frames after the coins reached 44).
* Type 0xFD (shares init / main; not in World 1): init 0x08076C94 sets the quota
  0x0300379F = +0x1C, which 0x0804B5F4 fills from the record's first extra byte (the
  0x03007848 + 0xC20 table, 3 bytes an entry). Phase 3 at timer 0x0F with +0x3B = 2 also
  sets +0x24 = 0x48 for 0xFD. Its phase 5 (0x0807742C, type != 0xCD), the reward, with
  +0x24 counted down by the object loop (the generic timers +0x23..+0x28): at 0 the slot
  is emptied (+0x16 = 0); at 0x2A 0x03007848 + 0xE00 += 3 (three lives); y - 1 px when
  0x0816FA16[+0x24 >> 4] (3, 3, 1, 0, 0) & 0x03003AE8 is 0 and y >= 4; drawn by
  0x08076DF4: a 32x16 affine OBJ (attr0 0x4100 | y, attr1 0x8000 | 8, attr2 0x1658:
  tile 0x258, priority 1, palette 1, 9 below +0x24 = 5), pa = pd 0x03007852 = 0x100, or
  +0x24 * 0x10 - 0x270 from 0x38 (0x200 down to 0x110: it zooms in), pb = pc = 0
  (0x08049C88, group 0x03007848 + 0xCCE); at 4 the sparkle 0x08091340 (effect 6, timer
  0x12, at the reward's x / y). Run in Unicorn (0x080772A4 then 0x0807742C each frame from
  (0x12, 0x90)): 72 frames, lives on the 30th, sparkle at (0x12, 0x69) on the 68th, the OAM
  entry as above. Port: `advance_coin::COIN_LIVES`, `own_quota`, `Phase::Reward`,
  `give`, `reward_sprite` (`ObjSprite::scale`, drawn scaled by Bevy's OAM layer);
  `Game::step_advance_coins` pays the lives with the 1-UP sound, starts
  `wand::Sparkle::at`, drops the coin when `gone`. Test
  `a_lives_coin_rises_zooming_gives_three_lives_and_sparkles`.
* Phase 5 (0x0807742C, type 0xCD): x = 0x10, y stays 0x90: the collected coin (blue, in
  the frame). If the player dies (+0x62: 1 fell, 2 hit, 3 time up; 0x080952F0) and he is
  hit (2) or his y speed is no longer the death hop's 0xC0, it jumps (y speed 0xD8,
  +0x3E = 1), then falls (y += speed, + 3 a frame up to 0x40, y at most 0xF0).
* Corner HUD (0x08077720, +0x3B != 0): the frame 0x08077518 (two 8x16 OBJs, tile 0x20A,
  x = 4 and 0x24, y 0x90; the right one mirrored) and, with +0x3B = 1, the coins to go
  0x0300379F - 0x030037A0 (0x080775CC) as hundreds / tens / units at x = 0x0C / 0x14 /
  0x1C with leading zeros left out, tile 0x240 + digit, 8x16 OBJs. Sparkle 0x08076F28: six
  8x16 OBJs from x = 0 in steps of 8, y 0x90, tile 0x0816FA12[+0x23 >> 3] = 0x80..0x83,
  palette 1, v-flip toggling with 0x03003CF6 bit 1.
* Map reward (checked in mGBA: the quota variables poked, map sub-state 7 forced, then
  Mario stepped on the object; frame by frame OAM / map-object RAM):
  - After a clear the map runs sub-states 7 -> 8 -> 9 -> 0x0A -> 0x0B -> 0x0C -> 0x12 ->
    0x13 -> 0x0E. 0x0A = 0x080108A4: for k = 3..0, unless a map object of type
    0x0813A793[k] (09 0a 0b 0c) is already on the map (k = 0 always runs), 0x03003AD1 = k
    and 0x08032FA0 calls 0x081427B8[k]: 0x08032B2C (k 0: the score's N-Spade, type 9),
    0x08032CF4 (k 1), 0x08032E00 (k 2: a type-3 object becomes 0xB on matching clock
    digits), 0x08032EC0 (k 3).
  - 0x08032CF4: 0x03002CDA[world] = 0 (once per world), 0x0300379E = 1 and 0x0300379F <=
    0x030037A0: object type 10, the white Toad House, in the first free slot from 6
    (0x08032AF4) at 0x030037A1 / A2 / A3 (y, screen, x), live position too; 0x03002CDA +
    1. 0x08032EC0: 0x0300379E = 2 and the quota met: type 0xC, the coin ship, at (0x60,
    0, 0x60), no once-per-world byte.
  - 0x030037A1-3 is the checkpoint before the last one: 0x080270B8 copies the checkpoint
    0x030037B1/B3/B5 there before moving it to the cleared spot, the world start
    0x0802FC00 copies it too. The quota variables are only cleared at the next level entry
    (0x08017170 calls the level selector 0x08009A3C), so sub-state 0x0A still sees them.
  - Drawn from sub-state 0x0C on: a 16x16 OBJ, tile 0x002, palette 2, priority 3 (the
    blue house), at the live position; it sways like a walker (0x08031558 runs kinds 9-12
    whatever the music box bits; mGBA: x 0x58..0x68 in step with the Hammer Bro) and is
    never flipped (0x08031DDC skips the flip for kinds 7 and 9-12).
  - Contact (0x08031DDC, kinds 2, 9 and 10 on any tile): Mario idle on its cell -> the
    iris (map modes 0x12-0x15, 42 frames of 0x13) and 0x08135B2C[10] = 0x08009DB4: level
    0x0813AF90[world] (0x106 in Worlds 1-8, 0x200 in World 9), tileset 7. Loaded: list
    0x0816BA4C (the map houses'; Toad kind 1 + 1 for 0x03003AF7 -> message 2, "Hello! You
    found my shop of strange and wonderful things!"), one chest. Chest choice: 0x08009DB4
    writes 0x03003CAF = 10 and 0x03003B10 = 0x0813AFA4[world] (0x0813AFA0 in Worlds 1, 3,
    5, 7; 0x0813AFA2 in 2, 4, 6, 8); the level start 0x08017170 (tileset 7) then sets
    0x03003CAE / 0x03003CAF from its two bytes (0, 2 or 0, 0x0A) and points 0x03003B10 at
    the list 0x0816BA4C. Choice 2 -> item 8 (P-Wing), choice 0x0A -> item 0x0A (Anchor):
    0x080A7B9C's index 9 -> 0x08173794[9] = 0x11 + 0x08173775[rand] (0-2), and 0x08173785
    [0x11..0x13] runs past the 15 items into 0x08173794's bytes (0x0A each). Checked in
    Unicorn: 0x08009DB4 for worlds 0-7, and 0x080A7B9C for choices 1-10 x 16 random bytes,
    equal to `toad_house::white_house_choice` / `chest_item`. Mario at frame (0x18, 0x130).
  - World 2-2's quota entry (list 0x6B's first record, col 0, row 0x1E): 30 coins, kind 1,
    so 2-2 leaves this white house too, with the Anchor.
  - After the visit (mode 0x1C -> map sub-state 7, 0x11): sub-state 9 empties the slot;
    Mario stays on the cell, which is not marked cleared; 0x03002CDA keeps a second house
    from appearing.
* Port: `sma4-core/src/advance_coin.rs` (contact, phases, the timer as above), the cell is
  `Level::solid_cells` for everything but the player (set after his move: he touches the
  coin through the contact only), the counter / quota / hit flag kept by `enter_area`;
  art `objects/advance_coin.png` (`sma4_assets::ADVANCE_COIN_*`, extract_advance_coin runs
  the ROM's draw routines in 1-4's graphics). The player's box follows 0x080485A4 (small
  and holding: 0x11; a big statue keeps index 1 crouching; +0x93, the angle on tiles
  0x7B-0x7E, and +0x96 are never set in the port). The sparkle flips with the coin's own
  copy of 0x03003CF6 (counted only on unfrozen frames, `AdvanceCoin::sparkle_flip`). A hit
  death (`Dying::hit`, +0x62 = 2) makes the collected coin jump at once, the clock's waits
  for the hop. The map reward: `WorldMap::coin_reward` (kind 1, at `coin_spot`; once per
  world), `map_objects::WHITE_HOUSE`, entered through `MapObjects::meeting` and the iris;
  the host loads level 0x106 with level 0x102's list (`Game::white_house`,
  `house_toad_kind`); `WorldMap::house_visited` removes it. The hit's and the count's
  sounds play (0x5B, 0x5C). The house's appearance plays sound 9 (0x08032CF4, also the
  coin ship's 0x08032EC0), a jingle in slot 0 below the effects' ids: mGBA (quota poked,
  sub-state 7 forced) shows 9 in 0x030000A0 from the frame sub-state 0x0A runs, for 42
  frames; the extractor renders it like the effects (`sma4_assets::sound::JINGLES`, 36
  frames) and `WorldMap` plays it on the return's frame `REWARD_AT` (26, the frame
  sub-state 0x0A runs after a cleared level) when `coin_reward` placed the house. Not
  ported: the coin ship (kind 2) and the other rewards of 0x080108A4.

## Autoscroll (type 0x1A7)
* Start 0x0804B0A4 (classic mode): 0x03007848 + 0xBB0..0xBBF cleared, kind +0xBBF = row
  >> 4, script +0xBC0 = row & 0xF (| 0x10 for kind 1), +0xBC1 = 0xFF (+0xBC1 = 0xFF only
  for kinds < 3), then 0x080A86B0, y +0xBB4 = camera y << 8, 0x03003CFD + 1.
* Each frame (main loop 0x0802917C, after the player 0x08094780 and the objects
  0x08044AF0; while 0x03003CFD): 0x08092BF0, when player +0x3E / +0x3B and 0xBD1 are
  clear: timer +0xBBE - 1 if not 0, then 0x08171244[kind]; kind 0 = 0x080926F4:
  - 0x0809216C: x +0xBB0 += speed +0xBB8 * 16, +0xBC6 = the pixel step.
  - (scripts 0x11 / 0x0E: 0x08091FC4 / 0x080921A8.)
  - 0x08092214: +0xCC4 = 1; +0xBC8 = 1 once player +0x35 is 0 (on the ground). With the
    player's screen x (+0x14) < 5 or > 0xDF: if the scroll speed and the player's speed
    byte have the same sign, player byte +0 = 0; if (scroll - player speed) ^ screen x is
    not negative, player speed +0x1C = scroll speed (pushed along at the left edge, held
    back at the right). Otherwise, until +0xBC8, the player moves with the scroll (+0xBC6).
  - 0x080925B4: on even +0xBBE: y +0xBB4 += speed +0xBBA * 16 (0x08092130); and at
    +0xBBE <= 1: if +0xBBD (steps left) or 0x080923F0 gives a command: +0xBBD - 1, command
    = 0x08170F4C[script][+0xBC1] (or the sub-script's 0x08171170[+0xBC2][+0xBC4] when one
    runs and it is not negative), x speed += 0x08170E14[(cmd >> 2) & 3], y speed +=
    0x08170E14[cmd & 3] (0, 1, -1, -1), +0xBBE = 4.
  - 0x080923F0: a running sub-script (+0xBC3 repeats, 0xFF = forever) moves to its next
    entry (durations 0x081711C4), repeating at its end; else the next command: high nibble
    0 -> +0xBBD = duration (0x081710E0[script]); else sub-script (high nibble - 1) repeated
    duration times. Past the last command: x speed 0, then 0x081711F1[script] - 1 loops a
    sub-script forever, or 0 stops (y speed 0, x fraction cleared, returns 1).
* Camera (0x0809869C with +0xCC4 > 0 -> 0x08099434 / 0x080994D0): x = +0xBB0 >> 8,
  0x03003AFE = +0xBC5 (scrolling left), y = +0xBB4 >> 8 (at most the level bottom - 0x9F).
* Script 0 (World 1-4): 04/08, 10/03 (sub-script 0 = 00/0xFF, three times), 00/0x86: x
  speed +1 every 4 frames to 8 (1/2 px a frame), then steady; it stops at camera x 1807.
* Port: `sma4-core/src/autoscroll.rs`, scripts extracted to `objects/autoscroll.bin` (23
  scripts, 9 sub-scripts). Checked in the emulator: 0x0809216C + 0x080925B4 against the
  port for scripts 0-15, 6000 frames each, identical (x, y, speed). Only kind 0 is
  ported. TODO(re): the byte +0 clear (it would stop this port's push) and the ROM's clamp
  at the screen's left edge (the port keeps the frame on the screen).

## Falling lift (type 0x36, init 0x0806B9CC, main 0x0806B9DC)
* Init: speed +0x10 = 0xF8; 0x0806B82C: y - 2 (y & 0xFF00 == 0) or - 1.
* Main: draw/off-screen 0x0806B46C (0x0804A1EC, draw 0x0806B310: six 8x16 OBJs, tiles
  0x0816B4A0[0x36] = 0x9A, 0x9B x 4, 0x9C); unless 0xBD1: 0x08049EA0 (y speed capped at
  0x40, y += speed * 16), 0x08049DE0 (x += speed * 16, 0xBD2 = pixel step), contact
  0x0806B530; while the y speed is 0 nothing else happens unless the player stands on it,
  which sets the x speed to 0; from then the y speed + 1 every frame.
* Contact 0x0806B530 (type 0x36): 0x08048AB4 overlap, box 0x08169F44[0x0816A516[0x36] &
  0x3F] = (2, 43, -2, 18) (0x0816A516 is a u16 table). Player frame y + 0x18 < lift y
  (screen coords): from above; rising (+0x1D < 0) -> nothing, else 0x0806B4B4: player y =
  lift y - 0x1F00, landed (0x080A3C6C), x += 0xBD2 unless against a wall (+0x23 bits 2 /
  3). Else if frame y (+0x10 small / crouching) < lift y + 8: side; a lift with speed 0
  sets the player speed to 0x0816F138[side] (4 / -4) when pushing into it, else 0; a
  moving one: player on its trailing side -> speed 0; else player speed = lift speed (or 0
  against a wall). Else below: rising -> speed byte 0x10, sound 0x60.
* Port: `sma4-core/src/lifts.rs` (the player's hitbox instead of 0x08169624's boxes).

## Right-moving lift (type 0x26, World 2-2: level 0x5B, list 0x6B)
* 2-2 has one, at (col 51, row 20), over the pool after the first hill.
* Init 0x0806B82C (the falling lift's nudge alone): y - 2 (y & 0xFF00 == 0) or - 1; the x
  speed stays 0.
* Main 0x0806B85C: draw / off-screen 0x0806B46C (0x0804A1EC, draw 0x0806B310); unless
  0xBD1: x += speed (0x08049DE0), contact 0x0806B530 (the falling lift's, box
  0x0816A516[0x26] = 0x508 like 0x36); speed 0: + 1 when the contact says the player
  stands on it; else + 1 on frames with 0x03003CF6 odd, up to 0x10 (1 px a frame to the
  right), ridden or not. No y speed: it never falls.
* Draw 0x0806B310 (via 0x08046D58: screen x, screen y + 1, palette +0x21 =
  0x0816A770[0x26] & 7 = 6): only while screen x + 0x30 < 0x150 (u16) and 0x03003AD8 bit 0
  is clear; six 8x16 OBJs at x + 8k, tiles 0x0816B4A0[0x26] = 0x9A, 0x9B x 4, 0x9C,
  priority 1, no flips. 2-2's OBJ bank has a wooden block there (World 1-4's lift tiles
  differ), so the port draws it from the level's OBJ VRAM.
* Checked in Unicorn: the ROM's init and main next to `Lift::step` for 600 frames, stood on
  for 1, 73 and 1 frames at different times (0x0806B530 replaced by a stub returning a RAM
  flag; rewriting the stub's code between frames does not work, Unicorn keeps the old
  translation): x, y with subpixels and the speed equal on every frame. The draw's six OAM
  entries equal `Lift::sprites` at six camera offsets, both cut-off edges included.
* Port: `lifts::RIGHT_LIFT`, `Lift::step` (its branch), `Lift::sprites`.
* In play (mGBA, a whole clear of 2-2): landing uses the enemies' touch test 0x08048718
  (player box 0x08169624) against the lift's box, so it lands a frame later than a plain
  overlap; standing keeps the player's y fraction (y = lift y - 0x1F00 + height offset);
  the uphill flag 0x03003CE4 is only written by the tile landing 0x0809A7E8, so on the lift
  it keeps the last slope's value (0x08096884 then caps the speed at 0x08172C8A[1] = 0x16
  with B). The ROM carries the player by the lift's pixel move while he stands; on the
  jump-off frame it does not. Both lift mains run 0x0804A0C4 with param 6
  (0x08169DA8[6] / [7]: x > camera + 0x1E0, x <= camera - 0x100): the lift left behind at
  the end drifts on under the stopped camera. Its slot is the list's (0xE in 2-2).

## World 2-2 in mGBA, frame by frame
* Recording: World 2's map with the fortress node poked open, 2-2 entered and saved 160
  frames in; at load 0x03003CED = 0xD0 (dither), 0x03003CF6 = 26 (object counter) and
  0x03003AE8 = 27 (frame counter) to line up with the port's idle of 27 frames. The port's
  frame f then equals the ROM's frame f + 1 in position, and 0x03003AE8 there is the port's
  frame + 1: the water's surface hold, the side probe's parity (`clock & 1 != 0` = right)
  and the enemies' and lifts' phases (off-screen tests, the Cheep Cheeps' bob) all read it.
* Sideways pipe (end pipe, cell 0xB5): 0x0809B598 tests the lower side probe (+0x10) on
  the ground and the way in held by the frame x's pixel (< 8 in the cell: right). The push
  out of the mouth runs that frame anyway (x 0x7C44 -> 0x7C34), then 0x0809BCB8 clears the
  x fraction and rounds y to the cell. 0x080A8000: +-8 a frame while the timer is >= 0x10,
  hidden from 0x23; kind 3 -> mode 0x1D -> the goal room 0x192. Objects hold from the
  entry frame.
* The area switch: mode 0x1D (0x0800373C) fades out in 8 steps, one every other frame (16
  frames, 0x03003AE8 running, nothing else moving); mode 0x1E (0x08005C4C) calls the area
  loader 0x08016434. The load takes 68 frames in mGBA, all spent in the loader: 0x03003AE8
  frozen (173) for 49, then reset to 0 and frozen for 18 more, and one more before mode 0x1A
  runs. Those frames are the emulated CPU's load time, not game logic, so the port's host
  loads at once; the fade and the counter's reset are ported.
* The vertical camera in scroll mode 2 (0x08099A48) reads the frame y between the move and
  the collision: going up a hill it follows a frame after the player is lifted.
* The way out up (0x08173018[2] = 0x3F) moves 0x40 times (-0x80 each, y 0x18000 ->
  0x16000): once on the arrival frame (speed byte 0), then 0x3F frames with +0x1D = -8,
  then one frame still; the speed takes the input after that. 0x03003CED steps (+0x70) in
  every frame the player's main runs, the pipe frames included; it holds through the switch.
* The sideways walk in: +0x1C reads 0 on its first frame, then +8 / -8 to the switch,
  also once the player stands still at timer < 0x10.
* Wood blocks hit from the side (0x72..0x75, range 3, mask 0x0C; 0x71, 0xBC): 0x0809A450
  -> 0x0809FC1C with probe 2 / 3; 0x03003CFB = 2 (speed > 0, or 0 and x & 0xF < 8) else 3.
  Bump object 0x1B (slot 0xF): init 0x08069E30 sets the player's speed byte 0xF0 (cfb 2) or
  0x10, timer 0x03003CC0[slot] = 10, sound 0x60; main 0x08069ECC: item at t = 10
  (0x08170340[result & 0xF], 1 px above the block), moves by last frame's speed, speed
  0x08170377[t] (negated for cfb 3), contact 0x08048AC4 box (1, 13, 2, 8): t < 6 the
  player moves with it, else he is put at the block's side; at 0 the tile comes back.
* The scroll 0x0809869C reads the speed the frame's update left: the knock-back (38 ->
  -16) turns it left in that frame.
* Water: a wall push-out made last frame stays when the water changes the speed (the port
  re-moves from `seen`); in the water the speed a wall stop clears is not the one the side
  probe is picked by (0x080A1D78 sees speed 0 and goes by the frame's parity).
* Objects' slots: block items (0x0D) and lifts take slots from the same 0xE-down pool as
  the list (0x0804B768), after the list's spawns that frame; the slot phases 0x0804A0C4.
* Green Cheep Cheep main 0x0805455C: 0x0804A1A8 (param 4) after its moves.
* Items in a slope tileset (0x08049EC0): x and y move by the speeds, then the probe
  0x08045E00 (floor at (8, 16), sides 0 / 15 at 9: a wall only negates the speed), then
  gravity +3, then 0x0804E348 snaps on the ground (0x08045384, speed 0). 0x0804EA38 sets
  the speed across only once the floor flag is up, so the item lands a frame before it
  walks. 0x0804A0C4 removes it once y >> 16 > 1 (y 0x200 px).
* Fall byte: the move clamps the fall to 0x40, then 0x08096F9C adds gravity, so the byte
  reads 0x45 (69) at full fall.
* Water ceiling: 0x0809A7E8's ceiling clears a rising speed byte after the update, also
  in the water (-29 on the push-out frame, 0 the next). A stroke (0x080974C8, +0x1D - 0x20)
  while the head is against the pool's ceiling moves nothing: the collision after it
  clears the rise again (the stroke still counts in +0x4E for the pose).
* Jumping from an uphill slope: the ROM moved by the last speed (0 on the ground) before
  its collision, so the take-off undoes only the slope follow, not this frame's gravity.
* A rise at -5 or slower (above -0x20, so gravity 5 whatever the input) into a slope's
  floor ends in the next update; the ROM's collision after it lands then.
* Compared exactly (no tolerance; port row f against ROM row f + 1 for x, y, camera and
  enemies, row f for the speed bytes) over 1424 frames in 2-2 (the fade included) and 139
  in the goal room, past the ROM's 68-frame load. Every enemy (types 0x26, 0x72, 0x77,
  0x80, 0xA4, 0xA6) and the camera (x and y) match on every frame. The run counts as
  matched; three differences are accepted (they come from the port's step order and its
  instant load, not from missing ROM logic):
  * The player's position on the frame before an A press on a slope or a moving lift
    (frames 41, 62, 111, 153, 174, 314, 391, 1252). The ROM's jump frame skips the slope
    follow and the lift's carry, which the port, a frame ahead, has already made and
    takes back on the jump frame. This is the accepted one-frame input lead.
  * The speed bytes on landing and pipe-entry rows (15 rows: 35, 60, 104, ...). The
    port's step f holds the ROM's frame-f update and its frame-f+1 move and collision, so
    a speed the collision clears reads 0 one row early. The objects of frame f+1 read
    0 in both, and the positions are equal.
  * The 68 frames of the ROM's area load (see the area switch above).

## Red Paratroopa (type 0x6F, init 0x080533A0, main 0x08053CDC)
* +0x3A += 1, frame +0x17 = (+0x3A >> 3) & 1; y += speed * 16 (0x08049E80). With +0x23
  at 0: +0x3B += 1, every 4th: speed += 0x0816E578[+0x3C & 1] (1 / -1); at
  0x0816E57A[+0x3C & 1] (0x10 / -0x10): +0x3C + 1, +0x23 = 0x30 (it keeps that speed).
  Contact 0x080493AC; stomped it becomes 0x0816966C[0x6F] = 0x6D (red Koopa). Draw
  0x080539E8: Koopa body, wing tile 0x107 / 0x108 by (+0x3A + 2) & 4.
* Checked in the emulator: the real 0x08053CDC and the port, 600 frames, same y.

## Flying green Paratroopa (type 0x80, World 2-2: level 0x5B, list 0x6B)
* 2-2's three: (col 57, row 19), (96, 19), (105, 18), in and over the pools. NES-style name
  from its behaviour: the red Paratroopa's flight (above) on the x axis.
* Init 0x080533C0 is `bx lr`: speed, +0x1A (facing left) and +0x12 stay 0.
* Main 0x08053C04 (shares the red one's draw 0x080539E8 and steps 0x0816E578 / 0x0816E57A):
  off-screen test 0x0804A1B4 = 0x0804A0C4 param 2 (0x08169DA8[2] / [3]: camera + 0x180 /
  - 0x80); the draw; objects not paused (+0xBD1): with the x speed byte +0x10 != 0, +0x1A =
  0x40 for > 0, 0 for < 0 (kept while it is 0); +0x3A + 1, +0x17 = (+0x3A >> 3) & 1; x, y
  by the speeds (0x08049DE0, 0x08049E80); with +0x23 at 0: +0x3B + 1 and every 4th, +0x10
  += 0x0816E578[+0x3C & 1] (1 / -1), at 0x0816E57A[+0x3C & 1] (0x10 / -0x10) +0x3C + 1 and
  +0x23 = 0x30. Then, paused or not, +0x12 = 2 while +0x3A bit 5 is clear, else -2 (the bob,
  used next frame). Contact 0x080493AC.
* Tables: 0x0816A516[0x80] = 1 (the Koopas' box), 0x0816A770 = 0x32 (the green
  Paratroopa's palette), 0x0816966C = 0x6C: stomped (0x08048B3C: type, +0x12 = 0) it is a
  green Koopa; the Koopa main 0x08053704 sets the speed from +0x1A, so it walks the way it
  last faced. Type 0x6F (the red one) has main 0x08053CDC, init 0x080533A0.
* Checked in Unicorn: 2-2's three, the ROM's init and main next to `Enemy::step` for 1500
  frames each: x, y with subpixels, both speeds and the facing equal on every frame.
* Port: `enemies::FLYING_PARATROOPA`, `Enemy::fly_to_and_fro`; sheet `objects/koopa_80.png`
  (the red one's cells in 0x80's palette, extracted with 2-2 loaded). The sheet must be
  drawn by 0x080539E8 itself: the walker draw 0x08053664 sends types >= 0x7A to
  0x080480F8, which scrambles the pieces.

## Goal card and course clear (object type 0x41)
The level ends at the roulette card from the enemy list (1-1: type 0x41 at col 0xA8, row
0x15). Init 0x0806826C, main 0x08068248: sub-state +0x13 through 0x0816EFBC (8 entries),
then 0x080675D0 draws the box. Ghidra: register the touch table with
`run_headless.sh --ptr-tables 081698c8 301 0816efbc 8`.
* Init: +0x17 card = 2 (star) if the card is < 0xB0 px right of the player, else 1; +0x3C
  = (frame & 3) + 4; +0x3D = 0xFF (box solid); +0x46/+0x4A = original position.
* 0 roulette 0x08067914: +0x3C += 1; when its low 3 bits (4 bits if 0x03003D10) are 0 the
  card advances 0 mushroom -> 1 flower -> 2 star. Touch test 0x08048AC4 -> 0x08048960(obj,
  0) -> touch table 0x081698C8[type] = 0x080684D4. Box 0x08169F44[1] = (1, 13, 2, 8).
* Touch 0x080684D4: player +0x5A chain and +0x3D cleared, 0x03003BB0 = 1 (no pause),
  0x0806833C (every other object: puff state 8 timer 0x1F + effect type 0x11 coin, sound
  0x5F), 0x03003D0F = 0x81 (bit 7 skips the scroll update 0x08026C8C in 0x0802917C; low
  bits stop the clock 0x080044B8), card speed x 0xFF, y 0xD8, frame 3 + card (0x0816EFDC),
  0x08009FCC(card + 1) stores the card in 0x03002C52..54 (first empty slot; with all full
  the row shifts left), 0x03003BB4 = 0xA8 (tally delay), music 0x1D, sub-state 4, +0x3D =
  0x10 (box fade). Three equal cards: sub-state 1 / 6 instead (lives 0x0816EF0E[card] =
  2, 3, 5).
* 4 0x08067EF8: 0x08049EA0 moves the card; when +0x1B is set (off screen) -> 5, timer
  +0x23 = 0x60. Player control 0x08067E70 / 0x0806743C every frame: input cleared
  (0x03003B62), speed +0x1C = 0, +0x60 = 0x41 (faces right); on the ground +0x43 = 0xFF.
  0x080A8000 with +0x43: walk right at speed 0x14, pose step (frame & 6) >> 1 (0x080A855C);
  at screen x 0x120 +0x40 = 0xFF freezes the player. +0x43 stays set, so once he has
  stood on the ground he keeps walking right through the air: in World 1-2 the ground ends
  before screen x 0x120 and he walks off it, falling, until he is off the screen.
* 5 0x08068004: box fade 0x08067F40 (BLDALPHA b / 16 - b every other frame); timer 0x30
  -> text 0xAF, 2 -> text 0xB0, 1 -> the card into its frame (0x080671AC). Tally
  0x08066F08: 0x03003BB4 counts down to 0x10, then per frame the clock loses 10 s (while
  hundreds or tens are left) or 1 s, adding 0x0816EE44[0/1] = 50 / 5 (tens of points) via
  0x030038AC; clock empty -> 0x0806894C, sound 0x1F. Below 0x30 and at each drain step the
  tally line (0x08066C3C(0), BG0 row 11; see "The wand and LEVEL CLEARED"). Tally done + timer 0 + player screen x
  low byte 0x20 -> 7 (timer 0x80) or the 3-card bonus 6.
* 7 0x08068160: timer 0 -> 0x03003AE7 + 1 (leave the level); a full card row is cleared.
* Enemy coins (effect slots 0x03007848 + 0x8EC + i*0x18, type 0x11, 0x0808F194): speed
  -0x40, +2 below 0x6E and +2 more below 0x70 each frame; ends at 0x30 (0x0808EFD4): +1 coin
  (0x03003CB0), popup 9 + player +0x5A (0x0808C850: 1000, 2000, ... 1UP), sound 0x12.
* Texts: 0x08002C90 / 0x0802AAE0 write lists from 0x081431BC[lang * 3 + id - 0xAE] straight
  into VRAM ([offset, count | 0x8000 down | 0x4000 repeat, entries], 0xFFFF ends) on the
  BG0 map at 0xA000. Language 0x03003777: 0 English ("LEVEL CLEARED!", "YOU GOT A
  PANEL"), 1 French, ... Glyphs: tiles 0x2B0-0x2CF from 0x08067F94 (LZ77 0x0816EFA8[lang]),
  0x2D0-0x2EF left over from the world map's font (0x08015F10: LZ77 0x08140CD8[lang] +
  0x3000 at tile 0x280; the level's status-bar font only covers 0x280-0x2CF).

## Level coins and background tile animation
* VBlank 0x080016DC (if gfx set 0x030037DF is not 7, 0x10-0x12, 0x16, 0x2C): frame
  f = (0x03003AE8 & 0x18) >> 3; DMA 0x80 bytes from 0x02001E20 + f*0x80 to BG char +0x1300
  (tile 0x98, question block) and 0x02002020 + f*0x80 to +0x1B80 (tile 0xDC, coin). Filled
  by 0x08016434 from LZ77 0x0818B604 at u16 offsets 0x08135F26[f] / 0x08135F2E[f].
  `sma4-extract` renders the atlas once per frame (16 x 32768).
* Pickup: player probes 0x0809A7E8 -> 0x0809B508, 4 points (dy, dx) from 0x08172DB7, entry
  0x16 - 2k small / 6 - 2k big, +8 for the right side (moving right; alternate frames when
  still). Probe on metatile 0x40 -> 0x0809A450: change kind 1 (0x080A1D28), coin bitmap
  0x080A406C, sound 0x5F. Kind 1 (0x08027E3C, table 0x0813F6B8) writes 0x0813AA00[0] = 0x41.
  Player main 0x08094780: if kind was 1, score +5, coins +1, effect type 3 at the cell
  (0x08090AD4).
* Effects: 6 slots of 0x14 at 0x03007848 + 0x7E0, type +0x10, table 0x08170DDC. Type 3
  (0x08090C10): +0x12 ticks on odd frames, ends at 11. Draw 0x08090B0C: 4 8x8 OBJs at
  (dx, dy) 0x08170CDA / 0x08170CDE = (-2,4) (4,14) (10,4) (4,-6), tiles u16 0x08170CE2[k*11 +
  tick] (0x6C..0x68, piece k from tick 2k; 0xFFFF hidden), palette 1.
* A coin sitting on a bumped brick: see "Bricks" (0x080A03E0).

## Player graphics
* Per frame (VBlank 0x08001870 -> 0x080A3EB0): clear OBJ tiles 0-3 of rows 0-3, then copy the
  chunk list set up by 0x080A6D80 from the player gfx struct (*0x03007820): +0x44 dest list
  (0x0813E938[layout]), +0x48 source base (0x081736AC[character*8 + form]), +0x4C source
  offsets in 4-byte units (0x0813F218[pose]), +0x50 lengths (0x0813EC94[layout]), +0x54 count
  (0x0813EFB4[layout]); layout = 0x0813F07C[pose*2]. Pose = player +0x38, form +0x37,
  character 0x03002D77 (0 = Mario).
* OAM 0x080A6E0C: one 32x32 OBJ at tile 0, palette 7 (flags 0x2E; star power cycles it),
  at (x, y+1); art faces left in the left 16 columns, h-flipped and x-16 when facing right.
* Ground pose 0x08097800: 0x0813DD77[form*4 + step]; step +0x36 advances when timer +0x4B
  reaches 0x0813DD54[|speed| >> 3] (7,6,5,4,3,2,1...), forced to 2 when idle. Small 3E/3F,
  big 0C/0D/0E. Jump pose 0x0813DEE8[form] (small 40, big 4F); big air pose set by
  0x080983F8 (4F rising, 06 falling). Per-form handlers: 0x08172C34[form].

## Graphics
- 503 LZ77 streams of at least 256 bytes (tile-aligned) found by `Rom::scan_lz77`; the first is at 0x08144854.

## Water (World 1-5's pools)
* Water ids (0x080A1E60 player, 0x080462A0 objects): id below the top-solid threshold
  0x030037D2[q], not 0xD7 (objects: not 0xE0 / 0xE1 either; for the player those two are
  water kind 2, handled by 0x08089C54), and above 0x0813DD04[class * 4 + q], class =
  0x08172BCC[tileset] (0x03003CF1). Tileset 14 (class 13): FF FF FF C1, so 0xC2.. in the
  last quadrant (1-5: 0xC2 surface, 0xC3; 0xE2 / 0xE3 are the top-solid pool floor).
* Player +0x4C = in water, from the head probe (frame + (8, 0x14 small / 0x0A), 0x0809588C).
  Head out of the water: on the ground -> out; in the air, falling or head in solid, the
  foot probe (0x03007820 + 0x0E, frame + (8, 0x20)) in open air -> out; otherwise at the
  surface: speed byte held >= -0xC (+1 every 8 frames), A press dropped (0x03003AEC bit 0),
  Up + A held -> speed 0xCC (small) / 0xCA and out.
* Movement table 0x08172C34[form + 8 in water]: small/big/raccoon 0x08096454 = 0x08096EB4,
  0x080974C8, 0x08097724; fire 0x08096494 adds the throw 0x08098648.
  - 0x08096EB4: 0x08096D24 with index 0x40 on the bottom (top speed 0x08172C88[char] = 8)
    or 0x44 swimming (0x18), +0x35 forced 0 so friction always applies. 0x08172C96[0x40..]
    = -0xD0, 0x100, 0x100 / [0x44..] = -0x20, 0x30, 0x80 (friction, accel, against).
  - 0x080974C8: A: from the bottom speed 0xE0 and airborne, else speed - 0x20; airborne:
    +1 if rising or frame bit 1 clear; +0x10 while screen y (+0x18) < -0x14; outside
    -0x20..0x1F -> +/-0x20.
  - 0x08097724 (airborne): A: +0x4E += 1 (from 0: +0x4B = 0), +0x54 = 0. +0x4E == 0: no
    speed across -> +0x36 = (frame >> 4) & 3; pose 0x0813DE4F[+0x36 (+4 small)]. Else pose
    0x0813DE43[min(+0x54, 5) (+6 small)], +0x4E - 1 while +0x54 > 5. +0x54 steps with the
    walk cycle (0x08097800).
* Order: 0x0809588C's water check comes before the ROM's move, so the move already uses
  its result: falling in stops the move (and across in the air), at the surface the move
  goes by the held rise (-0xC, +1 every 8 frames). The port runs that check (for the next
  frame) before its own move (`Player::surface_hold`, `head_in_water`); checked in mGBA on
  1-5's first pool, which leaves only the take-off / landing frames that hang on the next
  frame's buttons.
* 0x0809F4C8 on +0x4C changing (not between kinds 1 and 2): splash slot 0 (0x03007848 +
  0x888: y = ((y + 10 small / 0) & ~0xF) + 2, a row lower if that row is open background
  0x03003DCA / DCB; x; +8 = 1). Speed byte >= 0: it becomes 0, airborne also speed across 0,
  and bubbles in slots 0x858.. 0x870 (y + 16 / 22 / 19, x + 0 / 4 / 11, counter
  0x03003879[i] | 0x10).
* Splash update 0x0808A5B8: +8 += 1 (+2 on odd frames), gone past 0x2F; draw 0x0808A128:
  tile 0x081709BA[+8 >> 3] (0x200, 0x201, 0x202, 0x83 x3) and +0x20 under it, mirrored on
  the right, palette 1; steps >= 3 sink 1 px on even frames.
* Bubbles 0x08089E9C (four slots 0x858..0x87C): counter + 1 | 0x80, rise 1 px unless
  counter & 0x30 == 0; gone once the cell at ((y + 2) & ~0xF, x) is not water. Tile 0x223,
  palette 1, x - 0x081709AF[(0x03003CF6 >> 2) & 3] (0, 1, 0, -1). Breath 0x08089B4C (via
  0x08089E2C while +0x4C == 1): frame & 0x7F (0x3F holding A / left / right) == 0, slots
  0x870 down: mouth 0x0813F07C[pose * 2] -> x 0x08170906 (1; facing right 0xD - 1), y
  0x081707B4 (16, small 22).
* Objects (0x08049EC0): +0x32 from the probe 0x08169E78[0x6C] = (dy 4, dx 8); speed across
  halved for the move unless state 2 (walking); speed byte < -0x18 -> -0x18, gravity
  0x08169D9E[1] = 1, fall cap 0x08169D9C[1] = 0x10. 0x080462A0 on a change between open
  cells (y + 4 < level height): 0x0804A224 splash in slot 1 / 2 by turns (0xC94) at
  ((y - 4) & ~0xF) + 2, and when falling the speed byte = 0 and a bubble in slot 0x87C.

## Camera triggers (enemy list types 0xC8, 0xF4, 0xE0 / 0xE1)
* Extra bytes (0x0804B5F4): 0xE0 / 0xE1 / 0xF7 / 0xF8 / 0x11A / 0x11B take +0x1D = byte 1,
  +0x1C = byte 2; other two-byte types +0x1C = byte 1, +0x1D = byte 2.
* 0xC8 (init 0x080589A8, main 0x08058A04): +0x22 = +0x1C >> 4 (width, tiles), +0x3A = +0x1C
  & 0xF (height); target y = y - +0x1D clamped to +0xDA .. +0xCA - 0x9F. Player frame x in
  [x - 8, x + w * 16 - 8), y - (h - 1) * 16 < frame y + 0x20, frame y (+0x10 small) <= y +
  0x10 -> player +0xA2 = slot + 1, +0xAC = target; 0x0809C638 then moves the camera y
  (0x03003754) at most 3 px a frame toward it instead of the normal follow. World 1-5: two
  boxes (69, 22) 8x5 and (77, 22) 7x5, target 0x110 (the bottom).
* 0xF4 (same init and main as 0xC8): main 0x08058A04 only takes the camera for type 0xC8
  (+0x18 == 200), or with player +0x8C bit 0 set (standing on the floor: the landing
  routines 0x080A3A5C / 0x080A3DA4 set it), or while it already holds it (+0xA2 == slot +
  1). Leaving the box while holding: +0xA2 = 0 and 0x080581E8 runs the other triggers'
  mains at once (bands 0xE0 / 0xE1 / 0xF7 / 0xF8 twice, 0xCA / 0xCB / 0xF5 / 0xF6 twice,
  0x11A / 0x11B twice, 0xC8 once with +0xBD0 = its slot). Outside camera x - 0x40 ..
  camera x + 0x140 the object is removed (0x08049D4C). World 1-2: (36, 17), bytes 0xA1,
  0x10: ten tiles wide, one row, target 0x110 - 0x10 = 0x100 - the floating pipe at
  columns 38-43. Checked in mGBA (small Mario dropped onto it): +0xA2 set on the landing
  frame, the camera 0xC0 -> 0x100 at 3 px a frame from the next, held while he walks off
  and falls until frame y + 0x10 passes y + 0x10 (y 273), then the normal follow (0x104,
  0x108, ...); the port's camera matches frame for frame.
* 0xE0 / 0xE1 (inits 0x0805780C / 0x08057AA4 pair the ends with the same slot +0x1D; mains
  0x08057934 / 0x08057BE4): player x within [left x - 8, right x + 8] -> +0xA3[slot] =
  0x80 | n; once frame y + 0x1F <= y + 0x10 -> +0xA3[slot] = n and +0xAE[slot] = y - +0x1C +
  0xA0 (>= 0xA0). 0x08099C60: the camera may not go below +0xAE - 0xA0, climbing back at 3
  px a frame. World 1-5: (115..142, 22) slot 0, limit 0x160 - 0x78 = 0xE8; World 1-2 has
  three (limit y - 0x80).

## Vertical scroll (0x0809869C -> 0x080992A6)
* Settings per level id: 0x08136F30[0x03003B0A] (classic game), u16s loaded by 0x08014F20:
  +0 -> player +0xCA (last pixel row), +2 -> +0xC8 (bit 15: fixed camera y), +4 / +6 ->
  +0xCC / +0xCE and +0xD0 / +0xD4, +0x16 / +0x18 -> +0xD2 / +0xD6, +0x1E -> +0xDA (top).
  World 1-5 (0x82): 0x1AF, 0, 0x10 / 0x30, 0x10 / 0x30, top 7.
* Scroll mode 0x03003CB2 = (header byte 6 & 0x60) >> 5 (0x08014F20) picks the follow in
  0x080992A6 (after the lock 0x0809C638): 0 -> 0x08099624 (the 0xF0 floor below); 1 ->
  the classic dead zone +0xD0 / +0xD4 (0x03003A2F clear) and 0x080996F0(+0xDA): free up to
  the level's top wherever the camera is; 2 -> 0x08099A48, a window from +0x9C to +0x9C +
  0x20 (below). World 1: 1-1, 1-2, 1-3, 1-4, 1-6 mode 0; 1-5 (0x82, byte 6 0xAD) and its
  area 0x154 mode 1; the fortress 0x1CB, 1-1's bonus room 0x23, the Hammer Bro arenas
  0x4E / 0x4F and the Toad Houses 0x102 / 0x106 mode 2. The earlier emulator check of 1-5's
  scroll left 0x03003CB2 at 0, so it ran mode 0's path and missed this: in 1-5 the camera
  stuck at 0xF0 with Mario on the hills above the cave (rows 5-10) off the top.
* Mode 2, 0x08099A48 (ported, `camera_zones.rs`; checked against the routine run in
  Unicorn over 86304 camera / player y / flying / window cases, all equal): +0xCC / +0xCE
  are the classic +0xD0 / +0xD4 (0x080992A6, 0x03003A2F clear). d = frame y - 0x03003CE0;
  +0xC6 and d < 0 -> -3; d < +0xCC -> max(d - +0xCC, -3); d < +0xCE -> 0; else
  min(d - +0xCE, 4): no speed table. New y >= +0xCA - 0x9F -> that; < +0x9C -> +0x9C;
  >= +0x9C + 0x20 -> +0x9C + 0x20. Then 0x08099C60 (bands) and no 0x080A1A4C. +0x104 bit 0
  set: 0x03003754 kept, 0x03003CE0 = 0x108 (not ported). Data 0x081628A0 (level 0x240,
  Toad's spade room): camera 0x110; 0x0815B574 (0x102, the map's Toad Houses) and
  0x0815BA83 (0x106, 1-3's hidden one): 0x100 (also set by the loader 0x08014F20).
  0x03003B0C is the level table's pointer 0x08136200[id] (0x0800515C / 0x08005480).
* +0x9C, 0x080A86B0 (mode 2 only): 0xF0 if 0x03003754 >= 0xF0, else +0xDA. Called by the
  loader 0x08014F20 (with the header's camera, before mode 2's start below), the pipe
  ways out down 0x080A8764 and sideways 0x080A8CC0 (when +0x64 runs out; up 0x080A86F4
  does not), Boom Boom's 0x0806CFEC / 0x0806D4F8 (which also force mode 2 when 0x03003A2F
  is clear), 0x080741F4, the autoscroll / crusher start 0x0804B0A4 (mode from the script),
  0x080C820C and the spade room 0x08015F10. 0x080A49FC (+0x87 set) also clamps to +0x9C.
* Mode 2's start (0x08014F20, +0xC8 bit 15 clear): camera < 0xB0 -> 0x20; else 0xF0, or
  0x110 with the player's y high half (+6) non-zero (frame y >= 0x100). 1-1's bonus room
  starts at 0x30 -> 0x20, window from the top; through the sky pipe it arrives at the
  pointer's camera and the way out down moves the window to 0xF0. 0x080A4D4C, the room's
  x limits (stream 0x08155460: camera x 0x70, +0x9E 0xA0), sets no y: the port's fixed y
  for that room was a stand-in and is gone.
* 0x0809869C picks +0xCC / +0xCE = +0xD0 / +0xD4, or +0xD2 / +0xD6 with +0xC6 set (flight
  +0x20, +0x26, +0x104 bits, +0x7B, +0x7C, +0x98). 0x0809C638 first: a lock (+0xA2) moves
  the camera 3 px a frame toward +0xAC. Else 0x08099624: camera < 0xF0 or +0xC6 -> the
  flying zone and 0x080996F0(+0xDA), otherwise 0x080996F0(0xF0).
* Order in the player's update (0x080952F0): move and speeds (0x0809588C), scroll (0x0809869C),
  collision (0x0809A190). So the scroll reads the speeds after the update and before a wall,
  floor or ceiling stops them, and +0x94 (the slope's push, 0x0809ECA8) and +0x28 from the last
  collision. The port updates before it moves: `Player::look_ahead` runs the next update for it.
* 0x080996F0's step is 0x08172D6F[|+0x1D| >> 4], but 7 with +0x28, +0x94 or +0x104 bit 0x20 set:
  on any slope, whatever the speed.
* 0x080A49FC, from the landing 0x080A3A5C: in the air last frame (+0x87), no fixed camera, no
  autoscroll, and the y before the collision (+0x10) - camera y = +0xCE (the camera is following
  him down): camera y -= what the collision lifted him, not above 0xF0 / +0xDA (mode 2: +0x9C).
  mGBA, 0x040: up to 8 px in one frame.
* The x scroll during a tail whip (+0x6A; also +0x1E, +0x7A): the direction bit +0x104 & 0x40
  follows the speed's sign alone, and the turn does not skip the scroll.
* 0x03003AFE with the camera at rest: facing left it is 1 up to screen x 0x70, but 0 at 0x71
  (the branch that scrolls right, by 0). The edge spawner reads it, so a turn alone can spawn an
  entry of the other side (mGBA, 0x040).
* 0x03003CE0 includes the screen shake: after a Thwomp's landing the camera moves by up to
  the shake's offset while the player is at the edge of the dead zone (mGBA, 0x18E).
* 0x0809869C skips the x scroll (to 0x080992A6) on the frame the facing +0x60 differs from
  last frame's +0x23, unless the player stands on an object (0x030038C5 not 0xFF). Checked
  by feeding the recorded inputs of 2164 frames to the rule: 3 differ, all walls hit after
  the scroll.
* The way out up of a pipe (0x080A86F4): objects run again (+0x4A = 0) on the frame its
  timer ends, the player's usual update, the scroll and the clock on the next.
* 0x080996F0(top): speed 0x08172D6F[|+0x1D| >> 4] (2, 2, 3, 4, 5, 6, 7, 7, 32); d = frame y
  - 0x03003CE0 (last camera y); d < +0xCC -> max(d - +0xCC, -speed); d < +0xCE -> 0; else
  min(d - +0xCE, speed) (+0xC6 and d < 0: max(d, -speed)). New y >= +0xCA - 0x9F -> that;
  < top -> top. Then 0x08099C60 (bands, the first armed slot: limit < camera -> up at most 3,
  else moving down past the limit -> the limit), 0x080A1A4C (scroll stops; nothing in World
  1-5), 0x03003CE0 = y.
* +0x18 (short) = frame y - camera y, set by the draw 0x080A6E0C for the next frame
  (0x080974C8's push +0x10 below -0x14).
* Order: the scroll runs in the player update, the triggers' objects after it, so the
  camera sees their state a frame late; a band arms over two frames (+0xA3 = n | 0x80 on
  entering across, n once the y test passes).
* Checked frame by frame against 0x0809C638 / 0x08099624 and the trigger objects' own
  code in the emulator over runs through World 1-5 (its lock boxes and band).

## The clock's frames (0x080044B8, called through 0x08004A60 in 0x0802917C)
* Skipped on a frame where 0x03003DCF bit 3 is set: 0x0800CFF4 draws a new 8 px column (the
  camera x & 0xF8 changed since the last frame, or the scrolled side 0x03003AFE did). So a
  second lasts 41 frames standing and about 59 walking. Also skipped after a tile change
  (0x03003BF5, set by 0x08028174 / 0x0804FFFC), with text up (0x03003780), 0x03003C7A and
  0x03003CAA: not ported.
* 0x03003D08 (the player busy: changing form, in a pipe, held by +0x40) holds it too, but is
  read before the player's update, so it still ticks on the frame he goes into a pipe or a
  door. After an area loads frames 1-3 don't tick, 4 does.
* Checked in mGBA (0x18E -> 0x18F -> 0x18E, 2819 frames): the clock's phase stays a constant
  apart from the port's, but for the frames next to a change of direction.

## Player update order
* The ROM moves the player by last frame's speed (0x080A35A0 inside 0x0809588C) before the
  handlers update it; the port moves by the new speed after them, so its position runs a
  frame ahead (speeds line up). The water code decides on the state a step earlier (the
  ROM's) and redoes the last move when it changes the speed (falling in, the surface).
* Kicked shells (state 5, 0x080441A4): 0x08049EC0 moves across and down, then probes (the
  wall probe in slope tilesets at the new y, before the floor snap); on the floor the speed
  byte is set to 0x0C every frame.

## Mini-fortress (World 1: level 0x1CB, tileset 2, list 0xD3; other area 0x1CC, list 0xD4)
Tileset 2 is class 1 (0x08172BCC[2]). 0x1CB: lava pits with five Podoboos (0x9E), three
Roto-Discs (0x5A, 0x5B), Dry Bones (0x3F), a camera stop (0xC7 at column 122), the wooden
door (0x100 / 0x043 at column 109) and the dark door high up (0x102 / 0x103 at column 114,
rows 5-6), Boom Boom (0x4B) in the arena at the end. 0x1CC: the crushing-ceiling room
(two 0x1A7 entries, row 0x30) whose door (column 31) leads back to 0x1CB column 123, and
the secret room (0xEA / 0xC7 camera limits, 0x1AA item 0x0C, 0x166, the chest 0x52).
Junction pointers (direction 8 = door): 0x1CB page 6 -> 0x1CC (0x10, 0x170), page 7 ->
(0x450, 0xF0); 0x1CC page 1 -> 0x1CB (0x7B0, 0x170). Every routine below was checked
frame by frame against the ROM in the emulator (the port's Podoboos, Roto-Discs, Dry
Bones, Boom Boom and his ball, the crusher).

Emulator notes: the level's page buffers are 0x0202E000-0x02035FFF (0x08136134 /
0x08136174), so scratch object areas must avoid them; the object loop sets the OAM index
0x03007848 + 0xC96[slot] = 0xCCD * 4 + 0x198 before each slot (without it draws write
anywhere, e.g. over 0x03003CF4); Boom Boom's arena comes from the level id 0x03003B08.

### Object slot layout (0x70 bytes)
+0 x, +8 y (24.8), +0x10 / +0x12 speed bytes, +0x13 probe bits (1 / 2 walls, 4 ground, 8
ceiling), +0x14 off-screen bits, +0x16 state, +0x17 frame, +0x18 type, +0x1A flags (bit 6
facing right, bit 7 v-flip), +0x23..+0x28 timers counted down by the object loop
0x08044AF0 (+0x34 too, every other frame above 0x5F unless walking), +0x64 contact flags
(low 6 bits: box 0x08169F44; 0x200 fireproof, 0x400 star-proof, 0x1000 hurts even
landed on). Projectile slots (0x18 bytes, 0x03007848 + 0x8EC..): +0 x, +4 y, +8 / +0xA
speeds (x += +0xA * 16, y += +8 * 16), +0xE type, +0x15 timer.

### Podoboo (0x9E, init 0x080550BC, main 0x0805548C)
* Init: x + 8 px, home y (+0x3A / +0x3B) = spawn y.
* 0x080552D4 (timer +0x23 = 0): flip +0x1A = 0x80 while falling; frame +0x17 steps every 4
  frames through 0-2. Falling, the feet probe (class 0: 16 down, 3 across) on tile 0x94
  (lava top): speed 0x0816E5F8[((y - home) >> 4) & 0x1F] (negative: that speed;
  positive: +0x34 = it, speed 0x80, so no gravity for that long), splash (projectile
  0x18 at x, y), +0x23 = (random & 0x3F) | 0x40. Else 0x08055208: y += speed; gravity +2 up
  to 0x70 while +0x34 is 0.
* Hidden (+0x23 != 0): +0x64 |= 0x500; at 1: sound 0x8E and the splash.
* 0x080553F0: rising faster than -0x20, an ember every 4 frames (+0x1D): projectile 0x17
  at (x + (random & 7), y + 0xE).
* Embers (0x0808F6E4): steps +0x13 0-2, 4 frames each, tile 0x08170B6C[step]. Splash
  (0x0808F7E4): 0x18 frames; four 8x8 pieces by timer >> 2 (0x08170B75 / 7B across,
  0x08170B81 / 87 down, tiles 0x08170B8E).
* The lava itself: tiles 0x94 / 0x95 are open (water ids only from 0xDB in quadrant 3);
  the player sinks out of the level. (The hazard tiles of 0x0809DA78 are second-plane
  0x186-0x189, none here.)

### Roto-Disc (0x5A / 0x5B, init 0x08051034 / 0x08051058 -> 0x08050F80, main 0x0805166C)
* Init: x - 0x30 px, y + 3 / - 2 px, speed y -0x28 / +0x28.
* 0x0805152C with mode +0x3B = 6: move; +0x3C += 1; every other frame each speed steps by
  0x0816E4CC (+/-2) toward 0x0816E4DB (+/-0x28), flipping +0x3E / +0x3F at the limit: a
  circle round the pivot block (0x09E). Contact hurts; +0x64 = 0x1501 (star-proof).
* Draw 0x08046C50: flips and palette from the frame counter (period 16).

### Dry Bones (0x3F, init 0x0804EFD4, main 0x0806EDE8, contact 0x0806EE40)
* Walk (0x0806ED1C): speed 0x0816F492[1] = 8 from +0x1A bit 6 (set every frame, after the
  move); on the ground frame +0x17 = frame counter & 8. 0x0804F318: move and fall
  (0x08049EC0), the wall probe (9, 0) / (9, 15) at the new position: reverse speed and
  facing (0x0804A028), no push-out.
* Stomped (+0x3A = 0, player not rising): +0x3A = 9, speed 0, player 0xC0, sound 0x7C,
  points. While +0x3A: each time +0x23 runs out, +0x3A - 1 with frame 0x0816F497[+0x3A]
  and timer 0x0816F49F[+0x3A] (2/10, 3/0xFF, 3/6 x4, 2/0x0A, 1/0x10); at 0 it faces the
  player (0x0804A3AC) and walks after the next move. Harmless meanwhile.
* +0x64 = 0x1201: fireballs burst on it; 0x0816A3E8 bit 7: the raccoon tail does nothing.
* Draw 0x0806EC40: frames 0-1 standing (16x32), 2-3 the heap.
* Off screen 0x0804A1C0, after the move (so do the Thwomps, before theirs): removed and
  released to come back with its column.
* The weed tiles 0x164 / 0x165 collide as 0xC0 with the second-plane flag (0x080A04E4):
  open.

### Camera limits (0xC7 init 0x0805D7C0, 0xEA init 0x0805D808)
* 0xC7: x - 0xF0 below the camera -> nothing; else player +0x9E (max camera x) = x - 0xF0.
* 0xEA: x above the camera -> nothing; else +0xA0 (min camera x) = x. (Level 0x081545D6
  with the player above y 0xC0: nothing.)

### Doors (0x0809588C)
* Body probe 0x08099FB8 at the frame + (8, 0x14) (big and not crouching: + (8, 0x0A)):
  code 0x43 with 0x03007820 + 0x40 (second-plane tile) clear for a small player, set for
  a big one; or 0x42 in class 1 (any height). Up newly pressed, on the ground, not
  carrying, no lock object near (0x080962E4): 0x03003CA0 = 1 (3 with 0x03003BF3); for 0x43
  the frame x is rounded to the door column (x + 0x10 if x & 8, then & ~0xF); sound 0x62,
  the door drawn open (0x0809BE40).
* Second-plane ids map through 0x0813E174[2]: 0x00 / 0x05 -> 0x43, 0x02 / 0x03 -> 0x42.
* With the crushing ceiling running (+0xCC4, kind 3), only within 3 px of its top
  (0x0817121E[1 | script << 1]). In mGBA at 0x18F (script 1, top 0x10F): Up at +0xBB4
  0x110 and 0x10F goes through, at 0x102, 0xEF and 0x103 nothing.
* Arrival (0x08005290): the pointer's place, except in level 399 (0x18F), where the frame
  goes 0x1000 (0x10 px) lower: 0x18E's door pointer (0x20, 0x170) lands small and big Mario
  at frame (0x20, 0x180), camera (0, 0x110); 0x18F's door back (0x9C0, 0x180) lands at
  (0x9C0, 0x180), camera y 0x110 and x 0x940, 0x950 once the fade is over. The switch takes
  45 frames after Up in both.

### Crushing ceiling (0x1A7 kind 3: start 0x0804B0A4, frame 0x08092BF0 -> 0x0809290C)
* Start: +0xBB0..+0xBCF cleared (CpuSet 0x080EAA88, fill, 0x10 halfwords: the direction
  +0xBC1 too), +0xBBF = row >> 4, +0xBC0 = row & 0xF (the script), 0x080A86B0, +0xBB4 =
  camera y << 8, 0x03003CFD + 1. A second entry restarts it the same way.
* 0x08092BF0 counts +0xBBE down; while non-zero 0x080928E8 toggles +0xBB4 bit 8 on odd
  values (a 1 px shake). At 0: +0xBB4 += +0xBBA * 16 (0x08092130); every 8 frames +0xBBA
  += 0x0817121A[+0xBC1] (-1 / +1) until 0x0817121C[+0xBC1] (-8 / +8); at
  0x0817121E[+0xBC1 | +0xBC0 << 1] (0x9C / 0x10F for script 0, 0xEF / 0x10F for script 1;
  the words after are not end pairs): speed 0, +0xBC1 ^= 1, pause 0x20, sound 0x6B on
  reaching the top (the ceiling at its lowest) and a rumble.
* 0x08092BF0 runs none of it (pause, move, 0x08092030's spike test) while player +0x3E or
  +0x3B (a hit's shrink, a power-up) or 0x03007848 + 0xBD1 is set: in mGBA the 0x18F blocks
  stand still for the ~46 frames of a hit's shrink.
* 0x080920EC: 0x03003D07 = 1 (split screen), 0x03003CB5 = 0x81, then 0x08092030: the tile at
  the player's frame + (8, 0x12 small / 6 big) in the level map equal to 0x08172E36[class]
  (0x66) or 0x08172E1A[class] (0xE3) or one less hurts (0x0804A5F4).
* The camera y is +0xBB4; with 0x03003D07 the probes 0x08099FB8 (player) and 0x08045FE4
  (objects) read screen lines 0x7F and below as the fixed floor: row 0x100 + ((screen y +
  0x10) & 0xF0). So rows from 25 down stay, the rest moves: the ceiling comes 0x74 px down.
  Exactly: line = (probe dy + y low byte) - (0x03003CE0 low byte - 0x20), as a byte, >= 0x9F
  (0x03003CE0 ran camera y - 8 in 0x18F). For the player only (0x08099FB8) the limit is
  0xAF when the level pointer 0x03003B0C is 0x0815EBDF, World 2's room 0x18F: there the
  player's probes see the moving blocks 0x10 px further down (in mGBA the body probe read
  the blocks' 0x7D at screen line 0x85). The side probes (0x0809E40C / 0x0809E528) go
  through 0x08099FB8 too.
* World 2's 0x18F (entry 0x1A7 row 0x31: kind 3, script 1), entered through 0x18E's door
  (col 141; the forced switch 0x03003CA0 = 3 did not start it): from camera 0x110 up to 0xEF
  (the spiked blocks 0x21 px down), pause, back to 0x10F, pause; 256 frames a cycle. All
  933 recorded frames of +0xBB4 equal the port's model stepped with the frame counter
  0x03003AE8 of each frame.

### Wedged in a block (0x0809588C)
* After the crouch: the body probe (0x08099FB8 at frame + (8, 0x14), (8, 0x0A) big and not
  crouching) at or above the quadrant's solid threshold (0x030037D6), with +0x93 clear:
  * on the ground (+0x35 clear), +0x4C (water) and +0x4A clear: +0x1C (speed across) = 0,
    0x03003AEC (presses) = 0, x += 0x100 (with +0x103 bit 3 and the second-plane id
    0x03007820 + 0x3E in 4-7: by +0x99's sign, < 1 right, else left), then 0x0809D9D0
    (the probe on the class's spikes hurts, without +0x4F);
  * +0x104 |= 8 (0x0809E664, the wall push-out, then does nothing); +0x1D < 1 -> 4;
  * +0x8C bit 0 clear (not on the floor): with +0xCC4 (set 0x81 each frame by 0x08092030,
    the crushing ceiling) y + 1 px; else, with 0x03007848 + 0xDF6 = 0xFF, y down to the
    probe's next cell line, at most 5 px.
* In mGBA at 0x18F: big Mario standing under a spiked block (x 0x60) is hit at shift 8,
  shrinks (the blocks stop), and once the blocks come down onto small Mario's body probe
  (0x7D at frame 120) he is pushed right 1 px a frame to x 0x7D (the left side probe's edge,
  0x7D + 3 = 0x80), and lives.

* Order in a frame: this push, then the move by the speed it just cleared, the collision, the
  speed update. The port updates speeds first, so it pushes between that and the move
  (`Player::wedge_push`); the presses it drops and its spike hit belong to the next step
  (mGBA, 0x18F: small Mario running at 24 under a block coming down goes on 1 px a frame).

### Held while Mario changes form (0xBD1, mGBA 0x18E / 0x18F)
* 0x08094780 sets 0x03007848 + 0xBD1 after the player's update, so the objects of that same
  frame already stand still. The frame counter 0x03003AE8, the dither 0x03003CED and the
  player's timers +0x64..+0x70 keep running.
* Big Mario hit on frame F: +0x3B = 0x2F, the objects stop for 46 frames, he and they run
  again on F + 0x2F.
* Fire and Raccoon Mario (old form 2, 3 or 7): the form request 0x080952F0 sets 0x03007820
  + 8 = 0x20. He still moves on F + 1, is held (+0x40) F + 2 .. F + 0x22, and the objects
  stop F + 1 .. F + 0x20. The suits (4, 5, 6): no hold.
* The frame of the hit has already updated his speeds: he moves by them when he is let go.
* +0x3C after a hit starts at 0x71 and goes down with each draw (0x080A6E0C), twice on the
  frame the shrink ends.
* The clock ticks on the hit's frame and holds with the player (0x03003D08). Points
  (0x08093A48) go on through a shrink but not through the 0x20 hold; coin sparkles go on;
  spinning coins, bumps, items, debris, splashes and projectiles hold.
* A hit from inside his own update (spikes, 0x0809D91C) stops him where he landed; the move
  that would have followed comes when the shrink ends.

### Landing on the moving blocks, head bumps and doors in 0x18F
* The feet probes of the frame he lands on read the blocks' row with that frame's camera
  (0x03003CE0): landing at frame (0x55, 0x141) with the ceiling at 0xFF kills small Mario.
* Rising, 0x0809E40C's first two probes are the head's ((8, 0x10) small, (8, 6) big), so
  0x0809D91C does not see spikes under the feet: he can jump off them while +0x3C runs.
* 0x080A2DB4: a head bump sets +0x1D to 1, or to the ceiling's speed down (-(+0xBBA)).
* 0x0809E664's side for a still player goes by 0x03003AE8 of the frame of the collision.
* 0x0809588C tests the door at the position before the move: Up pressed at frame x 598 while
  running does not open the door whose column starts at 608 (the probe is x + 8).
* When the ceiling's camera moves a pixel, Mario moves with it before the objects run and
  they after: for that frame the Boo's height test (0x0804A3D8) is a pixel off.
* 0x080981C4: the raccoon's bleed-off starts at speed 0x18 (0x08172C82), not above it, and a
  jump's own press sets +0x39: a running jump at walking speed holds 0x17.

### Spikes and munchers (by tileset class 0x03003CF1)
* Tables by class: hurt tile 0x08172E36 = 66 66 66 66 66 F4 66 66 66 66 66 F4 66 66; spikes
  0x08172E1A = FF E3 FF FF FF 0D FF 0D 7E FF FF FF FF FF (0xFF none; the id and the one
  below hurt: (spike - id) < 2). Tileset 9 (the desert, World 2's fortress 0x18E / 0x18F) is
  class 8 (0x08172BCC[9]; 0x03003CF1 = 8 read in mGBA): spikes 0x7E (up) / 0x7D (down).
* 0x0809B598's tile handlers, after the floor (0x0809D84C, 0x0809D8A0), each returning 0 to
  end the chain: 0x0809D91C, 0x0809DA14, 0x0809DA78, then 0x0809E030 .. 0x0809E230
  (quicksand last). Probe ids at 0x03007820 + 0xE..0x11 (feet (4, 0x20) / (0xB, 0x20), side
  (1, 0x1B) / (1, 0x0E big or 0x14 small)).
* 0x0809D91C: feet probes +0xF then +0xE: one on spikes hurts (0x0804A5F4) unless the
  player is not rising (+0x1D >= 0) and the other foot's id is at or above its quadrant's
  top threshold (0x030037D2) and not spikes. Rising, +0x1D = 0 after the hit.
* 0x0809DA14: any of the four probes equal to 0x08172E36[class] or 0x66 hurts.
* Both skip with +0x4F set (0x0809DA14 still hurts when +0x72 is set too); +0x4F is
  probably the Goomba's shoe, not in the port.
* Also by class: 0x08092030 (crushing ceiling: the raw map byte 0x08136134 at the head),
  0x0809D9D0 (from 0x0809588C: the body probe inside a solid id pushes the player 1 px
  sideways, then the spike test on it; "Wedged in a block"), 0x0809AFEC (riding an
  object moving down: the probe under the feet; not ported). 0x0805F9D0 tests the spikes
  for an object.
* Checked in mGBA: big Mario dropped on 0x18E's row-10 spikes (col 100) shrinks on landing
  and +0x3C counts down from 0x70.

### Boom Boom (0x4B, init 0x0806CB5C, main 0x0806DC24, phases 0x0816F3A0)
* Init: +0x3B = y >> 8, y = (y & 0xFFFF) | 0x10000, +0x40 = 1, +0x36 = 0x25, +0x1E = 3 hit
  points, frame 7, arena +0x43 by level id (0x1CB -> 0).
* Main: +0x36 = 0x20 (five fireballs, each -1 with sound 0x7F and +0x25 = 0x10 flash) ->
  phase 5, timer 0x50. Phase 5 (0x0806DB34): frame 8 until +0x23 runs out, then
  0x0806C9FC. +0x24 (dazed): frames 8 / 9 by frame & 4; at 1, +0x3D = 0x2F. +0x3D
  (0x0806DB5C): physics, +0x3D - 1, frame 0x0816F256[+0x3D >> 3]; at 0x10 on the ground a
  hop 0xD3 and speed 0x0816F250 (+/-0x10) toward the player, else wait (0x11); on odd
  frames the speed eases toward 0; then the contact. Otherwise: contact, +0x3C += 1, phase.
* Physics 0x0806CF10: 0x08049EC0 (move, probe, gravity 3 to 0x40) and the probe again
  (class 0xB8: feet (32, 16), head (0, 16), walls (17, 4) / (17, 28)); ground: snap; ceiling:
  speed 1; walls: reverse, 1 px out (0x0816F24B); else 0x0806CEE0: screen x (+0xC, from this
  frame's draw) < 8 going left or > 0xCF going right turns him.
* Contact 0x0806C84C (0x08049474 -> generic 0x080493AC sets +0x2D on a landing): frame 7
  hurts the player; else sound 0x7E, player speed 0xD0, popup phase + 7, phase + 1 (at most
  4), hit points - 1: at 0 timer 0x80 and phase 5; else speeds, +0x35, +0x3C cleared, +0x24
  = 0x30. The phase routine still runs that frame. A side touch hurts (generic).
* Phase 0 (0x0806CFEC, arena 0): frame 7; camera low byte + 0xC <= 7 -> camera = .. 0xF8,
  player +0xA0 = it, player speed 0; player on the ground -> phase 1, player +0x40 = 0xFF
  (held), +0x4E = 0x0816F26E[0] = 0x90.
* Phase 0 zeroes the player's speed +0x1C on every frame from the camera lock until he
  stands, and phase 1 holds him (+0x40 = 0xFF, counting down; 0x0806D4A0 clears it at the
  end). The ROM moves before it updates the speed, so with a direction held in the air his
  x does not change at all, nor on the first frame after the intro. The speed dither
  0x03003CED keeps stepping by 0x70 through the hold. Checked in mGBA, whole run of 0x18E
  (`target/mgba/f18e/`): x 0xA65F0 from the lock to the first frame after the intro.
* Boxes 0x08048718: his 0x08169F44[0xD] where he was drawn this frame (before his move)
  against the player's 0x08169624. The landing test then compares whole positions, his
  after the move while +0x3D runs (0x0806DB5C: physics, then contact). The player's next
  move goes by the bounce 0xD0 as set (3 px), gravity after it.
* His counter tests use 0x03003AE8, which is the port's frame + 1; +0x3C starts the frame
  after he spawns. Checked in mGBA in a whole run of 0x18E: every field of his on all 548
  frames from the spawn through three stomps, and the player's position.
* Phase 1 (0x0806D4F8 -> 0x0816F390[+0x3E]): 0x0806D280: while +0x4E >> 5, at +0x4E & 0x1F
  = 0 the block 0x0816F33E[0] = 0xE4 at (camera + 8, 0x100 + 0x0816F2A1[+0x4E >> 5]) (rows
  21-24), at 4 a puff (projectile 0x16) and sound 0x57; then 0x0806D424: 0x10 frames, the
  camera + 1 for 0x10 frames. Done (+0x3E = 2): player released, music 0x16, +0x3D = 0x2F,
  phase 2, camera locked (+0x9E = +0xA0 = camera).
* Phase 2 (0x0806D680): +0x1C += 1; at 0 (every 256): +0x3D = 0x3F, speed +/-0x20 toward the
  player; every 0x40: speed +/-0x10 toward; 0x0806CFC0 (run frames 0-5, a step every 4 of
  +0x3C; physics).
* Phase 3 (0x0806D8F4): in the air (last frame's bits) x moves twice; run; on the ground
  every 0x40 frames re-aimed; when the frame counter's low byte is 0x61 (((frame & 0xFF)
  + 0x1F) & 0xFF7F == 0), +0x35 = 0x30 (0x18 past World 1): crouch (frame 0xB), every 4
  frames the speed toward 0 (-1, or +2 when negative), at 0 speed 0xA0 up and +/-0x10.
* Phase 4 (0x0806DA98): +0x3C + 1 more; run; on the ground every 0x20 frames speed
  0x0816F252[side + 2] = +/-0x18 (World 1), [side] = +/-0x20 past it.
* Arenas (+0x43 from the level id in init 0x0806CB5C, 0x03003A2F clear): 0x1CB 0, 0x18E 1,
  0x1CF 2, 0x1CE 3, 0x1DE 4, 0x1DF 5, 0x1D2 6, 0x1C7 7, 0x1D8 8, 0xC6 9, 0x1D6 0xA, 0x1DA
  0xB, 0x1D5 0xC, 0x1E1 0xD; else 0xFF (phase 0 then locks at camera low byte 8, only in
  levels 0x21B-0x21D; not ported). Per arena: intro steps 0x0816F26E (u16: 90 70 90 B0 90
  90 90 90 90 70 90 90 70 50), block 0x0816F33E (u16: E4, 5D, E4 x7, 3A, E4 x4), rows
  0x0816F2A1[arena * 6 + step], graphics table 0x0816F372 (5, 0xD, 5 x7, 6, 5 x4) for
  0x0806E120's VRAM write. Block 0x5D also writes 0x5B 16 px left (table 0xD) and a second
  puff (0x0806D21C(1): screen x 0x0816F38C[1] = 0, [0] = 8). The puff and sound 0x57 come
  at +0x4E & 0x1F = 4, four frames before the block (the count runs down).
* Arena 1 (World 2's fortress 0x18E, Boom Boom at col 173, row 0x18): camera locked at
  0x9F8, 0x70 steps: blocks at rows 0x17, 0x18, 0x19 of col 0xA0 (0x5B in col 0x9F), 17,
  49 and 81 frames after the lock; the slide to 0xA08 99-114 frames after; the fight 115.
  Checked in mGBA (`target/mgba/bb18e.state`, Boom Boom just spawned; walk right 40
  frames, then the player put above him when he can be stomped): 3001 frames replayed
  through `BoomBoom::step` with the recorded player, camera, frame counter and stomps:
  position, speeds, frame, phase, hit points, +0x3D, +0x35, +0x24, +0x1C, +0x3C equal on
  every frame through phases 0-4; the crouch is 0x18 and phase 4 runs at 0x20. The intro's
  cells read from mGBA's level buffer. The burst's +0xBEB = 0x20 / +0xBEC (5 in 0x18E,
  4 in 0x21C/D, else 3; a backdrop effect, 0x0802659C) is not ported in any arena.
* The star: 0x08048960 -> 0x080488E4 (state 6, star-chain points) unless +0x64 has 0x400
  (0x60D while frame 7 and phase < 2), then 0x0806C84C sees state 6 with the star: state 2,
  phase 5, +0x23 = 0, and the phase routine 0x0806DB34 bursts him the same frame. No
  contact at all while dazed.
* 0x0806C9FC: type 0x4A, x + 8 px, speed 0xC8 up, eight sparks (0x0806C98C: projectile
  0x0D at (x + 4, y + 16), speeds 0x0816F1C0[i] down, [(i + 2) & 7] across, 0x3F frames;
  0x0808E480 moves them when frame & 0x08170B2A[(life >> 4) & 3] is 0), sound 0x5A,
  0x03003D0F = 1: the clock (0x080044B8) stops. The opened chest sets it too.

### The ball (0x4A, main 0x0806DF60)
* 0x08069920: 0x08049EC0, then on the ground a bounce at -(speed >> 2) while below -2.
* 0x0806DDD4 once falling: touched -> +0x3A = 1, music 0x21, 0x03003BB4 = 0x150, y = camera
  + 0xA0. Then each frame 0x08066F08(obj, 2, 1): the clock drained for 0x0816EE44[2..]
  (100 per ten seconds, 10 per second, in tens: 1000 and 100 points); done -> +0x23 = 0x40;
  at 1 the level ends (0x03003AE7 + 1, 0x03003872 = +0x3B).
* The player stands still from the touch to the end: the main writes 0x03007820 + 0x0C
  every frame, for which 0x0809588C clears his speed and his input and 0x08097ACC shows the
  standing pose 0x0813DEF0[form] (mGBA, 0x18E: Left and Right held through the tally).
  Player +0x105 bit 3 only mutes the P-meter sound (0x0809FAD4), 0x03003BB0 only blocks
  the pause.
* Its main first runs the frame after the burst; the touch is 0x08048AB4 with box
  0x08169F44[1] against the player's. Checked in mGBA (0x18E): 96 frames equal.

### Chest (0x52, init 0x08069A00, main 0x08069DBC) and level effect 7
* List 0x1AA: 0x0300379D = the record's row byte (the item: 0x0C, the Warp Whistle). 0x166:
  0x03003CF7 = 7 (0x0804B768: low byte - 0x5F).
* Init: +0x3A = item, +0x23 = 0x1F (puff and sound 0x6D at 0x18). Then it falls (0x08069920);
  touched: sounds 0x6E / 0x6F, the clock stops (0x03003BB0), item palette (0x08069C54:
  +0x21 = 0x0816F0A8[item]: the Starman 0, the Warp Whistle 3; mGBA: OAM palette 0 for
  the battle chest's Starman, tile 0x1D4, two 8x16 halves), speed 0xD0, a
  puff, +0x3B = 1. The item rises (+1 a frame) until the speed is no longer negative, then
  blinks 0x70 frames (+0x24 & 0xC), goes into the inventory (0x08069998) and the effect's
  counter +0xBE9 = 0x60; at 0 the level ends (0x0804D12C), not cleared.
* Effect 7 also makes a chest (x = camera + 0xC0 or + 0x30, y 0x170) when no projectile
  and no object with 0x0816AAF7 bit 2 is left (not needed here: the list has one).

## Map objects and Hammer Bros
Checked in mGBA (map RAM, OAM and VRAM dumps; a battle won, a battle lost, a death in 1-1)
and frame by frame against recordings (`sma4-core/src/map_objects.rs` tests,
`Enemy::step_hammer_bro`).
* Slots: 14 per player at 0x03002A6E (y) / 0x03002B4E (screen) / 0x03002ADE (x) /
  0x03002BBE (kind), + player * 14. A new game (0x08039AC8) copies six per world from the
  pointer tables 0x08139F60 / 80 / A0 / C0 (y, screen, x, kind; 9 bytes per world). The world
  start 0x0802FC00 copies 0x08139FE0[world] (9 bytes) to 0x03003790: the item each slot's
  battle chest holds. World 1: slot 0 kind 1 (0x70, 0xD0; drawn by the castle, no walking),
  slot 2 kind 3 = Hammer Bro at (0x80, 0xA0) holding 9 (a Starman).
* Live state: 0x03003D15 y, 0x03003D33:0x03003D24 screen:x, 0x03003D42 direction (0 right,
  1 left, 2 down, 3 up), 0x03003D51 counter (slot 0's byte doubles as the sway timer). Map
  set-up after a level (0x0800D5B4): live = slot position, direction = 0x03003879[slot] & 3.
* Per map frame 0x080329F4: behaviours 0x081426A4[kind] (walkers, kinds 3-6 and 8-11:
  0x08031558), draw + contact 0x08031DDC for the visible ones, then (sub-state 0 or 0x0E,
  frame & 3 == 0) the sway timer + 1.
* Sway (0x08031558 outside sub-state 0x0C): x = cell x + 0x0813A704[(t & 0x1F) ^ (slot & 1)
  << 4] (-8..8; kind 5: 0x0813A724), the screen byte + 0x0813A744 with carry; direction =
  (t >> 4 & 1) ^ (slot & 1). Matches the dumps (t 163 -> 0x9B, 181 -> 0xA3, 211 -> 0xA5).
* Moves happen only in map sub-state 0x0C, which only follows the way back after a lost
  life (sub-state 3, 0x0800ECFC; 6, 0x0800F2D4): after the "WORLD n" panel (2) Mario slides
  to the checkpoint 0x030037B1 / B3 / B5 in 0x20 frames (deltas >> 5 in 8.8 fixed point,
  sound 0x4D every 4 frames) - also after a normal death (1-1 -> START, recorded). A clear
  goes 7 -> 0x0A -> 0x12 with no move. 0x0C (0x08010938 + 0x08031A88): on its first frame
  every object's counter = 0x0813A6E4[kind] (0x20 for walkers); per frame, slots 13..0 with
  a counter: at a multiple of 0x20 pick a direction (0x080313AC, below; none: counter 0, no
  move), step 1 px (0x0813A6F8 y / 0x0813A6FC x / 0x0813A700 screen), copy x and screen to
  the slot (0x08031264), counter - 1; at 0 another collidable walker (0x08142694) on the
  same live spot makes both walk 0x20 more (0x08031190). All counters 0: slots snap to
  ((live + 8) & 0xF0), sway timer = 8, sub-state 0x12 -> 0x13 -> 0x0E.
* 0x080313AC(start = 0x03003879[slot] & 3): up to four tries: direction += 1 if the slot's
  random byte has bit 7, else - 1, skipping the reverse of the current one; the fourth try
  is the reverse. The cell one step over (0x080312D4, offsets 0x0813A764 / 6C / 74) must be
  in Mario's path list 0x0813A5C8[dir]; the spot two cells over must not be in 0x0813A77C
  (17: cleared panels 00 / 01, Toad houses 40 / 41, START e5, spade e8, ...); it doubles the
  move (counter 0x20 -> 0x40) across 0x0813A78D (50 e0 c9 66) or a tile at or above the
  enterable threshold (a level not cleared). Recorded after the 1-1 death: from (0x80,
  0xA0) direction 3, right with 0x40, at 0x20 nowhere on but back, home again - the port
  matches all 64 frames with the recorded random bytes (the RNG steps before the objects).
* Drawn (0x08031DDC): 16x16 at the live position like Mario's lower OBJ, tile / palette from
  0x0813A678 / 0x0813A6A8[(kind - 1) * 3 + frame] (Hammer Bro: tiles 0x184 / 0x186,
  palette 3, priority 3), frame 1 + (frame counter & 8 != 0) (& 4 while moving, frame 0 only
  while frozen), h-flipped facing right.
* Contact (0x08031DDC): map sub-state 0x0E, the slot's cell = Mario's, and (kinds 2, 9, 10
  always) Mario's tile (second plane << 8 | tile) in 0x081426EC (13: the path junctions 44
  47 48 4a ae af b5 b6 d9 dc dd de, 0x101) -> 0x0300379D = 0x03003790[slot], sub-state 0x16
  (no iris), 0x03003AE3 = 1, 0x03003AF7 = kind. 0x08009A3C loads the level-table entry of
  Mario's cell as for a spot (0x08135B2C[3] = 0x08009D1C does nothing): World 1's junctions
  hold the arenas 0x4E / 0x4F (tileset 3, enemy list 0x61: Hammer Bro 0x81 at (12, 24),
  level effect 0x166 at (13, 20); 0x4E: bricks on row 22, columns 7-13; 200 s).
* Won (the chest's countdown, 0x03003851 = 0): the checkpoint moves to the battle spot
  (0x080270B8). Lost: the slot stays; the way back and the move above follow.
* The puff (recorded in mGBA: the arena entered by poking Mario onto the Bro, the Bro stomped,
  the chest opened; frames counted by 0x03003AE8, which is 0 on the map's set-up frame):
  back on the map (mode 0x11) as after a clear, sub-states 7 -> 8 -> 9 -> 0x0A -> 0x0B ->
  0x0C -> 0x12 -> 0x13 -> 0x0E (table 0x08135D88). 7 (0x0800F3B8): 0x03003850 = 0x0E, -1 a
  frame (frames 1-14; Mario and the Bro drawn, the sway timer still). 8 (0x0800F8C8):
  Mario's tile below the enterable threshold and not in 0x0813A7AE, 0x030037A6 = 0, a slot
  (13..0) whose cell is Mario's -> +0x62 = slot; kind 2 -> sub-state + 1; else sound 0x4B
  while 0x03003AF8 = 0, and on multiples of 4 of the frame counter 0x03003AF8 + 1; below 5
  0x0800F61C draws the puff, at 5 the slot is emptied, 0x03003AF8 = 0, sub-state 9. Puff
  (0x0800F61C): OAM 59-62, four 16x16 at Mario's cell (y + 0xE8 - scroll y, x - 8 - scroll
  x; the right ones + 0x10 x, the lower ones + 0x10 y), flips none / h / v / both, tile
  0x0813A799[step] (06 06 08 0A 0C) as t & 0xF | (t & 0xF0) << 1 | 0x10, palette 3,
  priority 0: frames 15-19 tile 0x16, 20-23 0x18, 24-27 0x1A, 28-31 0x1C; at 32 the slot
  is empty. Mario's OBJs and the leaving slot's are not drawn in sub-state 8 (another
  walker poked into slot 3 stays drawn). 0x0B = 0x0800F3B8 again (14 frames), 0x12 12
  frames, 0x13 32: the map takes input at frame 93.
* Port: `MapPhase::Leaving` (sub-states 7 and 8, `WorldMap::puff`, `mario_hidden`), then
  the return's sub-states 9-0x13 (`MapPhase::Cleared` from sub-state 9, see "Return to the
  map"); art `map/puff.png` (`extract_map_puff` draws the four OBJs in the map's VRAM).
  The puff's sound 0x4B plays (see "Sound effects").

## Return to the map (sub-states 7-0x13)
Recorded in mGBA: World 1-1 cleared (Mario teleported near the goal), a won Hammer Bro
battle, a life lost in 1-1 (the sub-state after each frame, 0 the map's set-up frame).
* Clear: 7 (0x0800F3B8: 0x03003850 = 0x0E, - 1 a frame) after 0-13, 8 (0x0800F8C8) after
  14-23, 9 (0x0801087C) after 24, 0x0A (0x080108A4: the quota reward) after 25, 0x0B
  (0x0800F3B8) after 26-39, 0x0C (0x08010938: the map objects' move; the Hammer Bro walked
  0x1F px out and back) after 40-102, 0x12 (0x08011F04: BG0 VOFS 0x0300374C + 2 a frame
  from 0xFF70 to 0xFF88, the status bar coming up 24 px) after 103-114, 0x13 (0x08010B58:
  0x03003850 = 0x20) after 115-146, 0x0E (input) after 147. The spot's map tile turns
  cleared after frame 24.
* Won battle: 7 after 0-13, 8 (the puff) 14-31, 9 32, 0x0A 33, 0x0B 34-47, 0x0C 48 (nothing
  left to move), 0x12 49-60, 0x13 61-92, 0x0E 93. Lost life: 2, 3 (Mario back to the
  checkpoint) after 1-32, 0x0C 33-96, 0x12 97-108, 0x13 109-140, 0x0E 141. BG0 is at 0xFF70
  (the bar off the bottom) from the map's set-up on every return.
* Mario's map draw 0x0800C45C in sub-states 7-0x0D (and 0x16): the lower OBJ (OAM 69) is a
  card, tile 0x0813A557[player] (0x86 -> 0x106), palette (0x0813A559[player] & 0xE) >> 1
  (1); the upper one hidden. Seen after frames 2-15 and 26-104 of a clear, 2-15 and 34-50
  of a battle; Mario's own tiles from the third frame of 0x12. A clear's sub-state 8 draws
  the card flipping over the panel instead (OAM 59, palette 0, priority 3: tile 0x56 after
  16 and 21-24, 0x58 after 17-20; nothing after 25); a battle's draws the puff.
* Port: `Arrival::Walk` -> `MapPhase::Cleared` (sub-states 7-0x0B; a won battle enters it
  at sub-state 9 after `Leaving`), `ObjectsMove` (0x0C, now on every return), `BarRise`
  (0x12, `WorldMap::bar_lowered`), `Settle` (0x13), then `Idle`. `WorldMap::card` (the
  card or its flip, `map/card.png` from `extract_map_card`), `clear_here_later` (the
  checkpoint moves at once, the tile after frame 24). An empty slot's counter no longer
  holds the objects' move (slot 0's doubles as the sway timer). The Warp Whistle's landing
  in World 9 stays idle at once (`Arrival::Landed`). The flip's OBJ priority 3 (the card's
  2) changes nothing on World 1's map: mGBA during a real 1-1 clear's sub-state 8,
  DISPCNT 0x1B00 (BG0, BG1, BG3, OBJ), BG0CNT 0xD600 (priority 0, the bar, lowered: VOFS
  0xFF70), BG1CNT 0xDA03 (the map, priority 3: the OBJ wins the tie), BG3CNT 0x1F01
  (priority 1, but every entry tile 0xFF, blank); the map objects are priority 3 at OAM
  73 and up, so the flip (OAM 59) is over them. The port's card layer (`Z_CARD` in
  `sma4-bevy/src/worldmap.rs`) is that order. Tests: `a_clear_flips_the_card_then_the_bar_comes_
  up_and_input_waits_147_frames`, the battle and lost-life tests extended.

### A fortress cleared: the crumble and the lock (sub-states 8 and 9)
Recorded in mGBA after World 2's fortress (Boom Boom beaten in 0x18E, the ball touched;
state `target/mgba/fortress_map.state` is the map's set-up frame; the frame after each step,
0 the set-up frame):
* Sub-state 8 (0x0800F8C8) with Mario's tile 0x67 / 0xEB: 0x03003AF8 stays 0 (those tiles
  don't step it, and no sound 0x4B), so each frame 0x0800F6D4 draws OAM 59 from
  0x0813D64C[0x0813D660[0x03003850]] at Mario's lower OBJ (y + offset), 0x03003850 + 1. The
  frames: 0x246, 0x248, 0x24A (16x16, attr0 shape 0), 0x24C (16x8, y - 2), 0x26C (16x8, y -
  4), palette 0, priority 0; 0x0813D660 = 5 frames each. At 10 (frame 24): the cell's BG is
  redrawn as rubble (0x0813A7B4 entry 8), sound 0x19 and 0x0800F880 (0x03003BF4 = 1,
  0x03003A54 = 0x0D, 0x03003DCF |= 0x10: not ported, no audible change). At 0x19 (frame 39):
  0x03003AF8 = 7, 0x03003850 = 0. On the next frame with 0x03003AE8 & 3 = 0 (frame 40): the
  tile 0x0813A7A3[8] = 0x60, the bit (0x0800F480), sub-state 9. The card (OAM 69) stays
  drawn under the crumble. 8 after 14-38, 9 after 39 (a panel's: 8 after 14-23).
* Sub-state 9 (0x0801087C) by 0x03003A75 (table 0x08135D3C): 0 (0x08010480) goes on unless
  0x03003872 (the lock, set by the ball 0x0806DF60 from Boom Boom's +0x3B: init 0x0806CB5C
  copies the u16 at +0x0A, the list row >> 4, then y |= 0x10000) -> 1. 1 (0x080104BC -> 0x0801022C): 0x03003850 = 0x2C, - 1 a
  frame; pattern 0x0813D5C0[0x03003850] (index 0-0x2B: 2 x4, 3 x16, 2 x8, 1 x4, 2 x3, 3 x6,
  2 x3): 2 copies 0x0813D038[world], 3 0x0813D59C[world] into BG palettes 1-2 and 4-7 (and
  12 / 13 from 0x0813C02C / 0x0813C046 etc., 0x080100B8); 1 or 0 restores the map's own
  (0x080082AC). At 0: 0x03003A75 = 4 (2 while 0x03003DAC is set: a circle round a lock off
  the screen, not ported). 4 (0x08010628): sound 9, the entry 0x0813A9C7[0x0813A9E7[world]
  + lock - 1] (World 1 lock 1: 0, World 2 lock 1: 1); its BG drawn from 0x0813A90C; if its
  completion bit (0x0813A8EA[e * 2] column, [e * 2 + 1] bit; World 1: column 4 bit 0x10,
  World 2: column 8 bit 0x01) is clear, set it, the grid cell (screen 0x0813A9A5[e] & 0xF,
  0x0813A9A5[e] >> 4 | 0x0813A994[e]) = 0x0813A9B6[e] (0x46 for both), 0x03003AF8 = 1 and
  handler 5 runs at once; else 0x03003872 = 0 and on as handler 0. 5 (0x08010578):
  0x03003AF8 + 1 on frames with the counter & 3 = 0; at 5 done (0x03003872 = 0, sub-state
  0x0A); else the puff (0x0800F61C, tile 0x0813A799[step], palette 3) at (0x0813A994[e],
  0x0813A9A5[e] & 0xF0).
* World 2's run: 0x03003A75 = 1 after 41, palettes flashing after 42-84 (the map's own after
  54-57 and 85), the lock 0x54 -> 0x46 and its bit after 86, the puff tiles 0x16 after
  86-87, 0x18 88-91, 0x1A 92-95, 0x1C 96-99; 0x0A after 100, 0x0B after 101-114, 0x0C from
  115 (a panel's 0x0C from 40: 75 frames later).
* Port: `MapPhase::Crumble` (entered from `Cleared` on frame 15 on a fortress tile; back to
  `Cleared(24)` on frame 40) and `MapPhase::Lock` (from `Cleared` on frame 25 with
  `WorldMap::lock` set; back to `Cleared(25)` when done); `WorldMap::crumble`, `flash`,
  `lock_puff`. `BoomBoom::lock` -> `Ball::lock` -> `WorldMap::lock` when the ball is
  touched. Art: `map/crumble.png` (`extract_map_crumble`), `map/world<n>_flash2.png` /
  `_flash3.png` (the atlas again after 0x0801022C run with 0x03003850 = 0x2C and 0x29).
  Before this the port flipped a card over the fortress and never opened a lock (World 1's
  either). Test `a_cleared_fortress_crumbles_then_its_lock_opens` (World 1's lock, the
  recorded frames). Debug: `--world 2 --map-at 8,5 --map-return 1`.


### Hammer Bro (type 0x81, init 0x08068C94, main 0x08068CF8)
* Init: with level effect 7 (0x03003CF7 = 7) the type becomes 0x0816F046[0x03003AF7] (3 ->
  0x81, 4 -> 0x82, 5 -> 0x86, 6 -> 0x87); a 0x81 there takes +0x3D = 0x03003879[slot].
* Main: 0x0804A1C0 (off-screen removal); +0x1A = 0x0816F056[side] (faces the player every
  frame); +0x3A + 1, speed byte 6 while bit 6 is set, else -6. Off the floor (+0x13 bit 2
  of the last move) +0x3B = 0; on it with +0x24 = 0: +0x3B + 1, 0x08045384 snaps it onto the
  tile (speed 0) and with +0x34 = 0 it jumps: +0x34 = (random & 0x3E) - 0x40, by the pixel
  row's low byte as signed (y >> 8 & 0xFF): negative -> 2, below 0x30 -> 0, else random &
  2; speed 0x0816F050[i] (-0x30 / -0x60), +0x24 = 0x0816F053[i] (0x28 / 0x20). Then
  0x08049EC0 (move, floor flag only, gravity), 0x08049474 (player contact); +0x3D + 1 on
  frames where frame & 7 != 0; when +0x3D & (on the floor 0x3F, else 0x1F) == 0x1F and
  +0x23 = 0: +0x23 = 0xF (throw pose) and 0x08068A84 throws. Draw 0x08068BB8 (the Boomerang
  Bro's): frame (+0x3B bit 4) + 2 while +0x23.
* The object loop counts +0x23..+0x28 down every frame, +0x34 every frame in state 2.
* Floor flag: the probe 0x08045ABC -> (flat tilesets) 0x080453E8 sets +0x13 bit 2 when the
  feet (0x20 down, 8 across) are in a tile at or above the solidity threshold within its top
  6 px and the speed is not negative; it never moves the object. So while +0x24 runs the Bro
  passes through floors: the high jump (-0x60, 0x20 frames) takes it up through the bricks
  onto them, the hop (-0x30, 0x28) down through them.
* Hammer (projectile type 1, 0x08068A84 -> 0x0808C8FC free slot): at the Bro, speed -0x30
  up, 0x0816F040[side] (+/-0x12) across, +0x14 = slot << 4 | 0xF, type via 0x08068A64. Per
  frame 0x0808D280: held (+0x14 & 0xF != 0, 0x0808C9AC): +0x14 - 1 (sound 0x8D at 0), at the
  Bro + (0x08170A90 / 96)[facing] = (8 / -8, 3), the speed's sign following the facing;
  then 0x0808D0E4: +0x13 + 1, x += speed, y += speed, speed + 2 up to 0x6E. Draw 0x0808CDF8:
  16x16, tile 0x08170AA8[(+0x13 >> 2) & 7] (0x1C0 / 0x1C7), flips 0x08170AA0 xor (left: h),
  priority 1, palette 0. Contact 0x0808CC9C (hurts like an enemy) once let go.
* Tables 0x0816A516 / AAF7 / A89D / 9799 / A2BB / A3E8 / A9CA are the Boomerang Bro's; only
  the palette differs (0x0816A770: 0x2B / 0x22). The port reuses its contact and knock-out.
* Checked against the ROM in mGBA: 668 frames in arena 0x4E with Mario standing still (the
  slot's random byte fed each frame): position, speeds and every hammer identical; it stood
  on the ground (y 0x180) and the bricks (0x140) and threw 11 hammers.
* Level effect 7 (0x0804D12C) per frame while +0xBE9 = 0: no projectile slot used and no
  object with 0x0816AAF7 bit 2 alive (the Bros, the chest) -> a chest (0x52) in object slot
  0, y 0x170, x the camera + 0xC0 (player x < 0x80) or + 0x30. Its item: 0x0300379D.

## Spade panel: Toad's room and the picture slots (World 1: kind 1)
Checked frame by frame against the ROM (0x08033450 and 0x0803470C run in Unicorn next to
`sma4-core/src/spade.rs`: 900 games with random presses, streak counts 0-7, every prize).
* Map: the spade (tile 0xE8, tileset nibble 15) has level 0x8000 and enemy word 0x8001.
  0x08009A3C stores bit-15 words elsewhere: 0x03003ABC = enemy & 0x7FFF, 0x03003AC0 = level
  & 0x7FFF; 0x08009790 (tileset 15) then sets the game kind 0x030038EC = 0x03003ABC (1),
  0x03003904[0xB] = its high byte, level 0x03003B08 = u16 0x08135B20[0x03003AC0 >> 8] =
  0x240 (0x240-0x244 are the bonus rooms), pointer 0x08136200[level].
* Level init 0x08016434: level - 0x240 < 5 -> 0x08015F10 builds Toad's room (BG1 room, BG2
  wallpaper, BG3 box layer, status bar 0x0821F528, BG1 vscroll 0x110), player y 0x16000,
  state block 0x03003904 = 0x18 bytes, 0x0300384D = 4, mode-1 sub-state 0x23 (the level
  loop 0x08028E80) until 0x03003918 = 0x38, then 0x24.
* Mode-1 sub-table 0x081318CC: 0x24 0x08033618, 0x25 0x0800373C, 0x26 0x0803377C, 0x27
  0x08033A00, 0x28 0x0803470C (0x31-0x36 the N-Spade card game, kind 2).
* 0x24 (0x08033618): 0x08033450, then the keys are cleared (0x03002DBC / DBE, 0x03003AEA-F2)
  and the objects run. Once 0x03003AE7 is set: kind 4 / 7 extras, sub-state 0x25, tileset
  0x03003849 = 0x10 (0x11 and sub-state 0x31 for kind 2), player pose by form.
* 0x08033450: OAM from slot 0x40, Toad 0x081440F0[0x03003904[0xB]] (0x08033418: sprite
  list 0x08143DFC[player x > 0x98] at (0xA0, 0x68)). A (0x03003AEC bit 0) with the room
  state above 6, the player standing (+0x35, +0x52, +0x3B, +0x3E clear), x - 0x3E00 <=
  0xC00 and y - 0x15E01 < 0x11FF -> state 9, 0x03003AE7 = 1, x = 0x4400. Then the state
  handler 0x081440C8[state]:
  - 0 (0x08032FC8): box row 0x03003904[5]: 0x1A entries from 0x08143DDC[row] to BG3 map +
    0x84 + row * 0x40; after the 8th, message min(streak count, 3) (kind 2: 4) through
    0x080AB0CC (0x08244318[language][k], at BG3 map entry 100) and state 7 (kinds 1-2).
  - 7 (0x080330B8): 0x0300384D - 1, at 0 back to 4 and 0x080AB140 writes the next byte
    (0x03003BAC counts them; sound 0x1B per letter); the end byte -> state 8 (and
    0x03003BAC = 0).
  - 1-6 (box sliding etc.) are other kinds' paths; 8, 9 do nothing.
  Messages (English): 0 "Line up the pictures / and get a prize! / You only get one try."
  1 "...It's your big chance to get a 7-Up!", 2 "...to get a 10-Up!", 3 "You did it! You
  matched three pictures! ... lucky chance!"
* Mario's 32x32 sprite in the room: OAM 60 at (0x34, 0x59), h-flipped (read from mGBA).
* 0x25 (0x0800373C): every other call (counter 0x03003784) every palette colour loses 4
  per channel; after 8 steps sub-state + 1. 0x26 (0x0803377C): BLDY = 0x10, 0x08016434
  with tileset 0x10 (slot graphics), BG maps LZ77 0x08143D00[streak] (BG1, pictures),
  0x08143D20[streak] (BG2, icons), 0x0823DBE4 (BG3, frame), the BG palettes 8-11 from
  0x0823D098, scrolls BG1 (0, -4), BG2 (0, 0), BG0 vscroll 0xFF88; clears 0x030038EE,
  0x03003BB7/8; HBlank handler 0x030077F0 = 0x08033748 (BG1HOFS = 0x02001020[VCOUNT]).
  Layers: BG3 frame and BG0 bar priority 0, BG1 1, BG2 2; OBJ priority 1.
* 0x27 (0x08033A00): 0x03002DB0 (BLDY) - 1 a frame; at 0 sub-state + 1.
* VBlank 0x08001C9C (sub-state >= 0x26, 0x030038EE != 0): 0x02001020[line] = row x + 8,
  rows by line: top to 0x30, middle to 0x64, bottom to 0x100 (u16 0x0813181E). The
  HBlank of line L writes BG1HOFS for line L + 1.
* 0x0803470C: 0x0800295C, OAM from 0x40, 0x080346CC (state > 3: 0x03003BB7 + 1, then
  0x08144130[0x03003BB8]), then 0x08144118[0x030038EE]:
  - 0 (0x08033A2C): rows' states 0x030038EF-F1 = 0, speeds 0x030038F2-F4 = 0x70, 0x90,
    0x7F, x (24 bits: 0x030038FE-0x03003900 high, FB-FD, F8-FA low) = 0, prize
    0x03003904[1] = 0, 0x03003904[3] = 0x30, 0x03003BB1 = 6; state 1.
  - 1 (0x0803426C): A: top row idle -> state 1, timer 0x030038F5 = (0x03003879 & 0xF) |
    0x20; else middle idle and top >= 2 -> (0x0300387A & 0x1F) | 0x20; else bottom idle and
    middle >= 2 -> (0x0300387B & 0x3F) | 0x40. Then rows 2, 1, 0: timer - 1 unless 0,
    0x08144100[row state]:
    0 0x08033B9C: (bottom row: 0x03003904[2] += [3], tick sound every 7 calls) x += speed
      (signed) * 16 (0x08033AE4).
    1 0x08033C4C: timer 0 -> state 2; move.
    2 0x08033C88: (speed + 0x3F) as u8 < 0x7F -> state 3; else (bottom row: [3] - 1 or
      2 down to 0x10) negative speed + 4, speed - 2; move.
    3 0x08033D30: (x >> 8) & 0x7C == 0 -> sound 0x1C, timer 0x12, x = ((x >> 8) + 0x20) &
      0xFF80 (low byte kept), state 4; move.
    4 0x08033F30: timer running: speed 0x10, or 0xF0 when timer bit 2; move. Timer 0: snap
      again, picture 0x03003901[row] = (x >> 15) & 3; top/middle -> state 5. Bottom: timer
      0x50; unless the middle and bottom pictures are both in 0x08143E0C[top * 2..+2] (0/2,
      1/1, 2/0, 3/3) or the streak count is 3 or more: sound 0x1A, state 5. Win: prize =
      0x08143E14[count * 4 + top picture] (2 3 2 5 / 2 3 2 7 / 2 3 2 10 / 2,2,2,2 / 3.. / 5..
      / 7.. / 10..), 0x08033E54(prize), 0x03002CD9 += 0x08143E34[prize] (2: 1, 3: 2, 5-10:
      3), count + 1 (> 3: count and 0x03002CD9 cleared; > 2: count = 0x08143E3F[CD9] = 3 3 3
      3 4 4 5 5 6 7), music 0x23, 0x03003BAF = 0x60, state 4, 0x030038EF = 0xF0, 0x030038F5
      = 0.
    5 0x080341E4: bottom row with its timer out: 0x03003904[4] == 0 (always here) -> state
      2 (0x080341B0), count and 0x03002CD9 cleared.
  - 2 (0x080343A0): first call 0x030038EF = 1; then on even frames (0x03003AE8) BLDY + 1
    (music fade at the first); at 0x10 state 3.
  - 3 (0x080343FC): 0x03003AE7 = 1, sub-state 0x1C (the level end: the spot is cleared).
  - 4 (0x08034440): 0x03003BAF down to 0, then state 5.
  - 5 (0x0803446C): timer 0x030038F5 = 0: y 0x030038EF - 4; below 0x48 -> lives to add
    0x030038F0 = prize, timer 0x50 (sound 0x36 if prize > 1). Timer running: - 1, at 0
    state 2; when 0x03003AE8 & 0x1F == 0 and lives are left: timer 0xA0, one life (below
    999), sound 0x20. Draws 0x0814409C[prize] (three or four 8x16 OBJs, y - 8) at (0x78, y).
* Win on BG2 (map entry indices, 2x2 blocks through 0x08033DBC): 0x08033E54 writes the
  three entries 0x08143EA0[prize * 4..] at the four 0x08143E74[prize] spots ("nUP" signs)
  and blanks (tile 0xFD) the blocks of 0x08143F3C[prize * 2] and [+1]. 0x08034578 (first):
  when 0x03003BB7 & 7 == 0, sparkle step (BB7 & 0x18) >> 3 of 0x08144034[prize] into those
  blocks; at 0x18 the blocks 0x08144060[prize] are blanked, BB7 = 0, BB8 = 1. 0x08034650
  (then): every 8 frames step (BB7 & 0x18) >> 3 into the blocks 0x0814408C[(BB7 & 0x60)
  >> 5].
* Streak 0x03002CD8 bits 2-5 (the count, at most 3 here) also pick the map's spade panel:
  0x0800AFC4 puts one tile of LZ77 0x081F9CA8 (offset 0x08135CB4[count] + frame * 0x80)
  over BG tile 0x68 of each animation frame (0x0201ED00 + frame * 0x1000), and 0x0800B648
  gives BG palette 12 the colours 0x0821E980 when the count is odd or 3 and up: count 0 a
  spade (blue), 1 a heart (red on orange), 2 a club (blue), 3 a diamond (red on orange).
  Checked in mGBA (the streak poked, the map reloaded). `map/world1_spade.png` comes from
  the map init run with each count. The game-over menu 0x08012458 clears it and
  0x03002CD9.
* The way in (mGBA, A on the spade at frame 0): the map's iris, sub-states 0x14 (15
  frames), 0x15 (1), 0x16 (15, black), then 0x23 at 75: the level loop grows the iris
  radius 0x03003B64 by 8 a frame for 32 frames (0x03003918 = 0x38 ends it), centred on
  (120, 80), drawn with a lag: at the 0x23 frame k a circle of radius 8k - 17. The room's
  handler (0x24) runs from 107.

## Title screen (mode 1 sub-state 9, 0x0802E2C0)
Where QUIT goes (and boot: SMA4's title 0x39 -> game select 7 -> A -> 0x3A -> 8 -> 9).
* Sub-state 8 (0x0800373C, also between other screens): 0x03003784 counts down; each time
  it goes negative it is set to 1 and every colour of 0x02000000-0x020003FF loses 4 per
  channel (floor 0), 0x03003782 = 3; after the 8th step (0x03003783 > 7) the OAM buffer
  is cleared and the sub-state goes up. Steps on frames 1, 3, ... 15; nothing else runs.
* VBlank handler 0x08000EA4 (0x0300376C = 0, table 0x08131824): 0x03003AE8 + 1, OAM buffer
  0x03002DC8 -> OAM (0x400 bytes), palette buffers 0x02000000 / 0x02000200 uploaded when
  0x03003782 bit 0 / 1 (then cleared), player tiles (0x08035B88), registers from their
  shadows (0x08000790), scroll: BG0 and BG1 both 0x03003750 / 54, BG2 58 / 5C, BG3 60 / 64.
* Per frame: OAM buffer cleared (0x0800295C), +0xF4 = 0, step 0x08140CC4[0x03003930]
  (B in steps 0-3 and phases 0-3: sub-state 5, SMA4's game select; not ported):
  0 0x0802BE9C: BLDY 0x10, BLDCNT 0xFF, DISPCNT 0x1E00, BG0-3 CNT D400 D801 DC02 0F03,
  state block 0x03007828 (0xFC bytes) cleared (0x0802AC70), graphics (0x0802AE30), scroll
  0. 1 0x0802C044: lives 4, 0x0300385E = 0, +0xE9 = 0xFF, both players y 0xA0 x 0xF0 big,
  0x03003878 = 0x88, BG2 map 0x0822B114 (VOFS 0x20), BG1 curtain 0x0821F8C0, BG palette
  0x0802BE20 (0x0821DB80 x 0x40, 0x0821ECE0 x 0x30 to colour 0x80, colours 0, 8, 0x1F,
  0x2F black), OBJ palette 0x08008DCC, BG3 map 0x0823ADD0, +0xE0 = 0x35. These two unpack
  whole screens: on the running ROM their effects show 9 and 6 frames apart (8 and 6 when
  the title times out and restarts; the screen is black either way). 2 0x0802E1FC: BLDY -1
  a frame, at 0 BLDCNT 0. 3 0x0802C0EC: +0xE0 down past 0 (0x36 frames), or A / Start:
  phase 6 (sound 0x21). 4 0x0802E234: Koopa spawns (+0xE9 < 6: +0xEA down to 0, then
  0x08140CBE[+0xE9] frames, prop 0x08140CB8[+0xE9] state 1), then 0x0802E1BC (0x03003781
  = 0, +0x1A / +0x4A = 0, phase 0x08140C74[+0xDB]); +0xDE set: sub-state 8 and step 0.
* State block (0x03007828): players 0x30 bytes at +0 (Mario) / +0x30 (Luigi): x, y (u16),
  fractions +8 / 9, speeds +0xA / B, air +0xC, facing +0xD (0x40 right), motion +0xE (1
  left, 2 right), walk frame / timer +0xF / 0x10, pose +0x11, form +0x12, OAM slot * 4
  +0x13, buttons held / pressed +0x19 / 1A (1 right, 2 left, 4 down, 8 up, 0x10 grab,
  0x20 hold, 0x40 run, 0x80 jump), tile pointers +0x1C-0x2C. Six props 0x14 bytes from
  +0x60: x, y, speeds +8 / 9, fractions, flips +0xC, state +0xD (1 start, 2+ run), timer
  +0xE, +0xF, frame +0x10. Globals +0xD8 on (see `sma4_core::title` for each).
* Phases: 0 0x0802C360 curtain: BG1 VOFS + 2 to 0xA8 (then +0xE7 = 2, +0xE8 = 2); at 0x26
  the players walk in place at 0x08144138 (+0xF0 = +0xD9 = 0x40 frames still first).
  1 0x0802C5A0 scene: scripts 0x08142600 (Mario: frames, buttons; 0xFF event, 0xFE end)
  and 0x08142658 (Luigi, 0xFF loops), event 0x0814087C[+0xE7] (2: stage map 0x08221040
  after 0x1B frames, colours 4-9 black; 3: logo drops 4 px a frame; 4/5: shakes 0x10
  times; 6: Koopa spawns on, 0x08008D20; 7: logo fade 0x08008E98 until 0x03003B90 = 2,
  then +0xEB palette cycle on), players and props 0x08034748, palette cycle 0x0802C410
  (every 5 frames, 0x081425C0[+0xEC & 7] into colours 0x13-0x16). 2 0x0802C64C: props
  1-4 off, prop 0 starts (the first Koopa), timeout 0x20 x 0x60 frames. 3 0x0802C72C:
  timeout, Koopas, copyright 0x0802C6B0, palette cycle; A / Start: phase 7. 6 0x0802C840:
  skipped: BG1 stage, palette 0x08008E50, phase 2.
* Players 0x08034748 (Luigi first): speed 0x08034DBC (0x08144174 = -0xA0 / 0xE0 / 0x170
  in 1/256 speed units, carried in +0xEE, which gains 0x70 a frame keeping its high
  nibble; top speed 0x18, running 0x28), jump / gravity 0x08034ECC (floor y 0xA0), pose
  0x08034858, puff 0x08034D00 (while +0xEF counts, neither player is drawn), sprite
  0x08035AB0 + 0x08034B54 (32x32, tile 0x80 / 0x84, palette 0x08144158). Props 0x08035070
  (inits 0x0814418C, mains 0x081441A4, prop 5 by state 0x081441C4), Koopas 0x08035C64.
* Logo fade 0x08008E98: 0x08008D20 copies the target colours to 0x02000820 (converted),
  blacks palettes 0, 4-7; each frame per-channel step masks for the frame (0x081330E8 /
  0x08133128 & 0x08133190[frame & 0xF], into 0x02000C20) pick which channels move, by
  0x08133188[direction] steps; colours 0, 0x41-0x7F (not 0 of a palette), 1-0xF, 0x1F,
  0x2F. 0x20 frames, then 0x03003B90 ^= 2.
* Phase 7 0x0802DCB4 (file select, +0xF1): 0x0802C9D0 (BG1 0x08140850[lang], HOFS 0x100,
  rows 0x0802B5C4: 9 entries 0x08140124[file & 0x1F] each, line 0x0802C88C), 0x0802CB90
  (Up / Down over files 0-2 and Erase File 4; rows recoloured 0x0802B54C -> 0x0802B000,
  palette 8 / 9; hand 0x0813FA20 at y 0x08140937[row], x 0x0814093C[lang]; A: new file
  (0x03003A64 bit 7 clear) -> phase 8, Erase File -> +0xF1 = 2; B -> phase 15), 2: erase
  0x08140BE8[+0xF5] (sign 0x0802CEE8, choose 0x0802D1D4: new files buzz, sound 0x1A),
  icons 0x0802D914 (a new file's stay at y 0xA0). Phase 8 0x0802DEEC: 0x0802DD50 (BG1
  0x08140864[lang], HOFS 0), 0x0802DDEC (Up / Down, A -> phase 4, B -> 15). 4 0x0802C7D0:
  0x0300385E + 1 = players, 9 0x0802DF14 / 10 0x0802DF60: BLDY up to 0x10, 11 0x0802DF94:
  when sound 0x21 is over (15 frames) the save loads and sub-state 0x0A starts the game.
  15 / 16 0x0802E12C / 0x0802E18C: B's fade out to the stage and back to phase 3.
* Colours: 0x08007B5C maps each channel through 0x08132DE4 (BG) / 0x08132EE4 (OBJ) + row
  ((0x0300378B & 7) >> 1) * 0x40. Bits 1-2 are written only by the intro's set-up
  0x080ADF48: 2 (row 1), cleared again when 0x080AA8B0 (0x03000034, the Game Boy Player
  found) returns 1. So on a GBA only the language select (sub-state 0x58) uses row 0;
  from the intro (0x39) on, title, map and levels use row 1 (mGBA: 0x0300378B = 0 through
  0x58 / 0x38, 2 from 0x39). Rows 1-3 of the two curves are equal; row 0 differs (OBJ 0 ->
  1). Port: the extractor's emulator keeps 0x0300378B = 2 (`emu::COLOUR_SETTING`, also
  after `clear_ram`), so every palette the ROM's loaders build is row 1;
  `sma4_core::title` reads row 1 (`CURVE_ROW`); the wand's sky target is 0x7EED through
  row 1 (`wand::SKY_COLOUR` = 0x7F30). Checked in mGBA: every opaque colour of the
  extracted World 1 map (45), 1-1 (91) and small Mario's sheet (14) is in palette RAM
  (with row 0: 5 / 42, 12 / 92, 2 / 14), and the title's OBJ palettes 0-4 match row 1 in
  all 80 colours. Some map colours are curved twice by the ROM (a palette built from
  already-curved colours): with row 0 that hardly showed, with row 1 they agree with mGBA.
* Checked by recording the running ROM in mGBA (libmgba, headless) frame by frame from
  QUIT: OAM, palette RAM, scroll and BLD shadows, BG maps and the player tile rows, against
  `sma4_core::title` stepped with the same buttons: identical for the scene, skips (step
  3, curtain, scene), the menus (file select, erase prompt, mode select, B back, start) and
  the timeout, given the same 0x03003AE8 phase; only the black setup frames differ.


## King's castle and the airship (World 1)
Port status (2026-11-29): throne room, the curtain, the intro, the deck landing, the
airship's guns (cannons, cannonballs, smoke, Bullet Bills, propellers), Larry Koopa and
his rings (`larry.rs`, states 0-2), the wand, "LEVEL CLEARED!" with its tally and the fall
through the sky (`wand.rs`, Larry's states 3-7) and the end (the restored throne room,
the letter, "WORLD 1 CLEAR!", World 2: `ending.rs`) and boarding the airship from the map
after it flew are ported. Code: `sma4-core/src/castle.rs` (Throne, Curtain),
`airship.rs` (Intro), `ship.rs` (the deck's guns), `obj.rs` (OAM sprites); `sma4-bevy/src/
castle.rs` (draws `Game::obj_sprites` from the room's OBJ bank); `sma4-extract/src/
castle.rs`; `sma4-assets/src/castle.rs` (`castle/` dir).
Debug: `--map --map-at 12,7` puts Mario on the castle; script `-300 A2 -1000 A2 -n` enters,
waits out the text and leaves for the airship.

### Flow (mGBA, World 1, fresh save)
* Map tile 0xC9 (col 12 row 7, map y 0x80 x 0xC0) -> level 0x1C5 tileset 2 list 0xCE (the
  throne room). Level headers chain by bytes 0-1 (big endian alternate area): 0x1C5 ->
  0x202 (intro, tileset 10, list 0xEC) -> 0x205 (airship, list 0xEF) -> 0x213 (Larry's
  cabin, list 0xF9). The extractor now extracts 0x1C5 (KINGS_CASTLE exclusion removed) and
  follows the junctions. Scene 0 has no data (`SCENE_DATA[0] == 0`): no background.
* Map objects: World 1 slot 0 kind 1 = the airship "drawn by the castle" (0x03002BBE +
  world * 14). Leaving the throne for the airship (0x08094140): slot 1 kind = 2 (airship
  waiting on the map), slot 0 kind = 0, 0x03003CA0 = 3. With slot 0 kind 0 the throne shows
  message 6 ("Hurry! Hurry!") and A/B (during the text too) ends the level (0x03003851 = 0,
  0x03003AE7 + 1) back to the map. Kind 2 on the map (drawn, facing Mario, flying off
  after a death in it, the anchor): see "Airship on the map after a death".

### Throne room (list type 0x1A9) — ported, checked
* 0x0804B768: type 0x1A9 only bumps 0x03003D12; the object loop 0x08044AF0 then calls
  0x08093CBC each frame: init 0x08093CE4 once (D12 -> 2), then 0x08093E18.
* Init: delay 0x0300384A = 0x20, box address 0x0300384B/C = (BG3CNT & 0x1E00) * 8 + 4,
  0x03003BAC = 0, slot 0 (Toad) +0x3F = 0xFF in World 2 (holds the box), +0x35 =
  0x08171EFD[world]; slot 1 (King) speed 0xF0; slot 2 +0x10 = 200, +0x23 = 7; BG3 on;
  0x03003D0F = 0x81 (no clock).
* Per frame: delay - 1 (to 0); player +0x40 = 2; unless +0xBD1: Toad 0x080946EC (hop:
  speed -0x28, +4 a frame, land when height byte 1 is 0; 7 frames down, 7 up; tile
  0x08171EE4[+0x17]), King by world 0x081720B0 (World 1 0x0809461C: x +-1 px a frame
  between 0 and -0x20), phase 0x08171E04[+0x3B]; then draw 0x080941B8.
* Phases: 0 0x08093EA0 one box row a frame (0x1A entries from 0x08171EC0[row]) once the
  delay is 0; after 8 text 0x080AB0CC(msg 5, or 6 without the airship) at map entry
  (BG3CNT & 0x1E00) * 4 + 0x24, delay 0x10. 1 0x08094040: 0x0300760C + 1; when the delay is
  0 the next byte (0x080AB140); 0xFF -> phase 2; delay 1 for 0xFE, else 4. 2 0x08094104:
  0x0300760C > 400 and A/B pressed -> 0x08094140.
* Draw: Toad OAM 64 (y = height + 0x59, x 0x98, 32x32 hflip, pal 5); the King's 4 16x16
  pieces OAM 77-80 from 0x08171F74 tiles / 0x08172024 attribute bytes (bit7 vflip, bit6
  hflip, prio 3 - bits 4-5, pal bits 1-3) / offsets 0x08171EE7, animation 0x08171F3C,
  timers 0x08171F04; extra piece OAM 81 (tile 0x18D/0x18E, offsets 0x0817207C/92).
* The fade-in (sub-states 0x17-0x19) runs 30 frames with the objects held before the
  port's first level frame; `Throne::new` runs them. Checked: OAM and counters identical
  to mGBA for 560 frames.

### Curtain between rooms — ported (`castle::Curtain`)
* Throne -> intro (frames after the A press): 0x1D fade 1-15 (0x0800373C), 0x1E from 16
  (area switch 0x08005C4C -> 0x0800515C, which for levels 0x200-0x202 / 0x20A-0x20D calls
  0x080244F4: "MARIO START!" = OAM 3x 32x16 tiles 0x390/0x394/0x398 pal 1 at x 0x48/68/88
  y 0x44), shown 17-66; black 0x17/0x18 67-124; iris 0x19 125-155 (0x08028E80, radius +8 a
  frame, as the spade's 0x23); intro runs from 156.
* Intro -> airship: fade 1-15, load 17, black to 69, the room from 70 (no iris).

### Intro, level 0x202 (start kind 6) — ported, timings checked
* 0x0809F1FC (area entry) kind 6 -> 0x0809F400: player +0x45 = 1, 0x03003754 = -5. Player
  scripted modes 0x081737A0[+0x45] (0x081737B4 when +0x98): 1 0x080A7C9C walk at 0x20; at
  camera x 0x80 vy -0x60 -> 2. 2 0x080A7CF0 walk until frame x low byte >= 0x36, then fly
  (+4 a frame) until vy >= 0x0F -> 3. 3 0x080A7D4C vy -0x14, hang pose 0x081737CC[form]
  (new player sheet slot PLAYER_HANG = 52); BG camera y > 0x6F -> 0x03003CA0 = 3, state 4.
* 0x080A8000 with +0x45: camera x + 1 every frame; past 0x5F player +0x3A + 1 and the BG
  camera y + 1 when +0x3A + 0x03003CED carries (CED = (CED & 0xF0) + 0x70 each frame in
  0x08094780); each step also takes 1 px off the anchor's y (slot 14, +0x628). Fits the
  recording exactly.
* Two cameras: BG1 (the hull = the level's top rows) follows 0x03003754; objects and the
  player 0x03003CE0 = 0x110. Port: camera() = (x, 0x110) and `Level::shift` draws the level
  0x110 - bgY lower. BG2 x = camera x / 4 (0x03003758), y fixed (port 0xE4, matched by eye).
* Anchor (type 0x09, init 0x0806EEC8 + (0xC, 8), main 0x0806EEE0): while +0x45 == 3 vy -0x0C.
  Draw: flukes 3x 8x16 tiles 0x102/0x104/0x102 at obj screen x + 0/8/16, y - 0x110 + 1;
  shaft 0x103 at x + 8, y - 0x110 - 0xF; chain 0x105 every 16 px up to the top; pal 6.

### Airship, level 0x205 (start kind 7) — landing and guns ported (`ship.rs`)
* 0x0809F43C: +0x45 = 4, frame x low byte 0x90, y = BG camera y + 0x80, vy -0x70 (0x90),
  +0x35 = 0x40. 0x080A7D94 only while the autoscroll runs (+0xCC4): y += vy, vy + 4, the
  player carried with the scroll; at vy >= 0 -> +0x45 = 0, 0x03003D0F = 0. Autoscroll
  type 0x1A7 row 0x0B (kind 0 script 0x0B), camera y 0x70.
* Sky: scene 2 (loader 0x080247C4: LZ77 0x08229378 512x256 for BG2 over char block 2, the
  dark clouds; BG2 x = camera x / 2, y 0x3F) and scene mode 3 (0x081378AC[3] = 0x08025E10:
  LZ77 0x0823A558 512x256 into BG3 over char block 0, white clouds in front, priority 0,
  x by 0x03003760, y 0x17). Extracted as `castle/sky_back.png` / `sky_front.png`.
* Sky (ported, `sma4_core::sky`; mGBA recordings from the deck's first frame): the scene
  loader calls 0x08024650(2), which enables the HBlank IRQ (IE shadow 0x03002D88 | 2,
  DISPSTAT 0x03002D86 | 0x10) with handler 0x080262E8 (BG2HOFS = table[VCOUNT], table
  0x030075E8, double-buffered 0x020033A0 / 0x020034E0 by 0x030075F0 bit 3, swapped in the
  VBlank 0x0800122C) and sets 0x03003DCF bits 1-2 = 2, so 0x08028C78 runs 0x0813F844[1] =
  0x080263C0 each frame (registered with `run_headless.sh --ptr-tables 0813f844 2`):
  0x03003BD4 += 0x40 (from mode 0x1A, 0 before); bands 0x03003BCA.. = BD4 >> 8, 12, 11,
  10, 9; table line i takes the current band and moves to the next after lines 0x87, 0x8D,
  0x94, 0xAA (0x08139DDC). Since the handler of line n sets line n + 1, screen line 0
  keeps the VBlank's BG2HOFS 0x03003758 (camera x / 2) and lines 1-0x88 have BD4 >> 8: the
  clouds drift 1/4 px a frame whatever the camera (recorded: BD4 3904 -> lines 15, 0, 1,
  3). The old port drew all of BG2 at camera / 2.
* Lightning 0x08008C5C (from 0x080263C0 when 0x03003BBF != 0x23 and 0x03003774 == 0x1A):
  with 0x03003BC9 = 0 it needs 0x03003879 <= 5 (else nothing; sound 0x18 when it starts);
  then each frame step BC9 & 7: backdrop 0x02000000 = 0x08007B5C(0x08132D9C[step], 0),
  palette 0 colours 8-15 = 0x08007B5C(0x08132DA8[step][i], 0) where nonzero, BC9 + 1,
  wrapping to 0 after 5. Step 5 is the dark sky: the deck starts in the level's own
  palette (0x462E.. for colours 8-15) and the first flash (frame 8 of mode 0x1A in the
  recording) leaves it dark (0x1400, 0x3D00, 0x2C60, ...). BG2 uses palette 0 only; BG3
  palette 1 (untouched). Extracted as `castle/sky_back_{0..5}.png` (through the colour
  curve's row 1, as on a GBA).
* The front clouds (BG3) move in the VBlank by 0x080008C8 (scene 2 with 0x03003A2F = 0):
  0x03003BC1 += (BC0 & 0xF) << 4, x 0x03003760 = 0x03003BC4 += carry + signed(BC0 >> 4).
  BC0 = 0 at the start; each speed step of the autoscroll (0x080925B4, every 4 frames while
  a command runs) adds 2, capped by 0x081711E8[world] (0x10 for World 1): 1 px a frame
  after 32 frames. They are alpha-blended (BLDCNT 0x1768: BG3 + backdrop over BG0-2 and
  OBJ; BLDALPHA 0x090A: 10/16 + 9/16); the extractor pre-mixes `sky_front.png` for
  ordinary alpha blending (exact for the brightest colour over black).
* List: 0x198 x3, 0x199 x2, 0x19A x2 (generator kinds 9/10/11: diagonal cannons, dirs
  10/11/12), 0x190 x3 (kind 1: Bullet Bill blaster), 0x193 (kind 4: rotating cannon), 0xAA
  x3 (the hull's propellers, not enemies). No Rocky Wrench in World 1.
* Generators (0x0804B460, slots 0x03007848 + 0xA54, +0x0A/+0x0B count down each frame,
  first +0x0A = 0x60): kinds 9-0x13 0x08090338: when +0x0A is 0 and the generator is on
  screen (x - camera < 0xF0): +0x0A = 0x87, fire dir kind + 1 (0x0809031C -> 0x0808FEF0).
  Kind 4 0x0808FF84: +0x0B 0x3D cycle; on screen -> +0x0A = 0x20, +0x0C + 1; at +0x0A 0x1D
  tile change 0x15 (the barrel turns, BG), at 1 two balls, dirs +0x0C & 7 and (+0x0C + 4) &
  7. Kind 1 0x0808FCF4: +0x0A 0 and on screen -> +0x0A = (rand & 0x1F) | 0x80; unless the
  player is within ~0x11 px: object 0x78 (kind 1; 0x79 kind 2) at (x, y - 1), +0x23 0x0C
  (drawn at prio 2 while it leaves the blaster), speed 0x08170C74[side] (0x18 / -0x18 toward
  the player), smoke dir side + 0x14.
* Rotating cannon's barrel (ported, `Ship::turn_barrel`): at +0x0A 0x1D 0x0808FF84 sets
  0x03003CF5 = 0x15 with its position in 0x03003CB8 / CBC (or, with a change pending,
  +0x0A = 0x1E to retry); 0x08028478 (after 0x0808C4EC, same frame) runs tile change 0x15
  = 0x08028174: if the top-left cell's low byte is not 0x96 the 2x2 cells get 0x96 0x97 /
  0x98 0x99, else 0x92 0x93 / 0x94 0x95 (0x0813ABFE, plane byte kept), with the BG entries
  0x0813ABE8[look] (4 rows of 4, palette 5) queued for the VBlank. mGBA: the VRAM diff over
  the turn shows exactly those 16 entries (0x09 0x28 0x36 0x49, 0xEC.., 0xE8.., 0xF8..).
* Cannonball = projectile 0x0B (slots 0x8EC + k*0x18, k 5..0 from 0x964): at generator +
  (0x08170C20[dir], 0x08170C36[dir]), +8 vy = 0x08170C60[dir], +0x0A vx = 0x08170C4C[dir]
  (1/16 px a frame). Handler 0x0808E42C: moves straight (gravity +2 cancelled while +0x14 is
  0); +autoscroll y. Draw 0x0808E0A8: 16x16 tile 0x106 pal 5 at (x - cam x, y - 0x03003CE0).
  Contact: dy = ball y - player y - 0x08170B26[big] < 0x08170B28[big], dx + 8 < 0x14; no
  star and ball y - BG cam y - 0x13 < player screen y -> hurt (0x0808CAEC), else 0x0808E05C:
  +0x14 = 1, speeds 0, player vy 0xD0, sound 0x7E, score 0x0808C8E0; then it falls (+2 a
  frame). Removed off screen (0x0808FB08). The stomp's score 0x0808C8E0 ->
  0x0808C850(ball, 5, 0x0809347C()): popup kind 5 + player +0x5A (the stomp chain, + 1),
  capped at 0xD, at screen (ball x, ball y - 0x03003CE0 - 6; above 0xBF -> 5), without
  0x08093560's +4 offsets or life bookkeeping (`Status::ball_popup`).
* 0x0808E3A4 (ball handler 0x0808E42C, after the move and draw, ball not stomped, ball
  within (-0x30..0x120, -0x30..0xD0) of the screen): objects from slot 14 down,
  0x0808E228 each, the first hit ends it. Only states 4 / 5 of types 0x6C / 0x6D (Koopa
  shells carried / sliding) and type 0x5C, on screen; box 0x080484F4 (the object's
  0x08169F44 box) against (ball screen x + 2, y + 2, 12, 12) by 0x08048718. Carried (4):
  sound 0x7F, state 6, +0x12 = 0xD0, score 0x08093654(obj, 0), +0x24 = 0x10. Sliding
  (5): sound 0x7F + min(+0x38 + 1, 7), score 0x08093654(obj, +0x38), +0x38 + 1, the hit
  star (0x03007848 + 0xC03 = 10 at the ball, the tail's star 0x0808C114,
  `wand::HitStar`). Either way the ball: +0x14 = 1, speeds 0 (it falls). Ported
  (`Ship::hit_shells`) from the decompile only (no shell on World 1's deck); type 0x5C is
  the grab block (`enemies::GRAB_BLOCK`).
* Debug starts: `--level 202` / `--level 205` skip the intro (start kind 6) and the landing
  (kind 7), which only run on entering through a junction (`Game::enter_area`); at the
  plain start point of 0x205 Mario stands where there is no deck and falls. The real path
  (`--map --map-at 12,7 --script "-300 A2 -1000 A2 -1500"`) plays the intro, lands him and
  keeps him alive on the deck.
* Smoke = effect type 1 (slots 0x7E0 + i*0x14 via 0x0808FC30, life +0x11 = 0x1F, sound 0x8A,
  screen coords): handler 0x0809054C, two 8x16 OBJs (second h+v flipped, x + 8), tile
  0x08170CD6[life >> 3] = 0x83..0x80, pal 1.
* Bullet Bill 0x78/0x79 main 0x0805440C: generic contact 0x080493AC, x += speed
  (0x08049DE0), 0x08054344 (only type 0x79 steers); OAM 2x 8x16 tiles 0x10E/0x10F pal 0.
  Last, 0x0805432C: with no floor probe (+0x13 bit 2) 0x080542D4 adds the autoscroll's y
  step (0x03003876 << 8) to y while the autoscroll runs (+0xCC4), 0x03003CB2 != 1 and the
  objects are not frozen. mGBA: the Bill's y follows each 1 px camera step in the same
  frame (ported in `Game::step`).
* Propeller 0xAA (init y + 3, main 0x0806F080): 2x 8x16 tiles 0x108/0x109 pal 6,
  flipping with 0x03003CF6 bits 1/2.
* End pipe at cols 88-89 row 12 -> junction 0x213 (exit page 5, x 104, y 0, dir 2).
* List 0xEF: 0x1A7 (0,0xB) autoscroll; 0x198 (0x13,0xD); 0xAA (0x16,0x13); 0x198 (0x18,
  0xD); 0x190 (0x1E,0xC); 0x198 (0x24,0x10); 0x19A (0x28,9); 0xAA (0x29,0x14); 0x190 (0x2C,
  0xD); 0x19A (0x2D,9); 0x193 (0x38,0xA); 0xAA (0x3D,0x14); 0x199 (0x47,0x12); 0x190 (0x4D,
  0x10); 0x199 (0x4F,0x12).
* Frame order (0x0808C4EC, after the objects' loop): effects 0x08091F6C (smoke, slots 5..0),
  projectiles 0x0808FBD0 (15 slots, 14..0), generators 0x08090448 (7..0). So nothing a
  generator makes moves or is drawn in its first frame; the port takes `Ship::sprites`
  before `step_guns`. 0x0808FB08 tests the ball's pre-move position: gone unless x - cam +
  8 and y + 0x14 - 0x03003CE0 are both in 0..0x100.
* 0x03003876 / 0x03003877 = the camera's y / x step this frame. The ball adds the y step
  while the autoscroll runs (0x0808E024); smoke, in screen coordinates, subtracts both only
  when there is no autoscroll, so on the airship it stays put on the screen; it goes when
  its y byte >= 0xD0 or x byte >= 0xF0. Smoke OBJs: tall 8x16 at (x, y) and (x + 8, y), pal
  1 prio 1, the first v-flipped by 0x03003CF6 bit 1, the second h-flipped and v-flipped the
  other way; tile by life after the decrement.
* Ball contact needs player +0x62 == 0 (set while dying) and the ball not stomped; "big" =
  +0x37 (form) != 0 and +0x48 (crouch) == 0; with the star (+0x3D) any touch is a stomp.
  Stomp: player +0x1D = 0xD0; the ball's speeds 0, then it falls (gravity 2 to 0x6E).
* The blaster's player test: (player frame x - x + 0x11) as u16 > 0x21; the Bill's object
  slot from 0x0804CB98 (4..0, shared with the Goomba pipes'); +0x23 = 0x0C counts down a
  frame (drawn at prio 2 while nonzero); OAM tall 8x16 0x10E at (x - cam, y - 0x03003CE0 +
  1) and 0x10F 8 px right (facing right: h-flipped, swapped).
* Object removal 0x0804A0C4 (only with +0x1B | +0x14 set): on frames with (slot +
  0x03003AE8) even, the right limit 0x08169DA8[0] = 0x120 when bit 1 is clear, the left
  -0x40 when set (byte compare of (cam + limit - x) >> 8, xor 0x80 for the left); runs
  before the move. Also y >= 0x200 removes. `Enemy::leaves` (Bullet Bills only; the Goomba
  pipes' Goombas still use the plain test).
* The list spawner (0x0804BC6C) only spawns the column it reaches while scrolling: a
  camera poked past a column never spawns it (the blaster at col 0x4D came at camera
  0x3D0).
* Checked (2026-11-07) with a temporary diff against six mGBA recordings (an idle run from
  the landing, 600 frames; camera poked to 0x260 for the rotating cannon and the vertical
  scroll, 649 frames; the right blaster with Mario right of it, 500 frames; Mario poked
  onto a ball and beside one): generator slots and timers, the 6 ball slots, the 6 smoke
  slots, Bullet Bill positions and the visible OAM entries identical every frame until
  the ROM's Mario died. Not seen on screen there: the propellers (below the view) and a
  knocked-out Bill (drawn v-flipped, a guess).
* Throne room: 0x03003D0F = 0x81 hides the clock and its icon (the digits, 300 from the
  throne's header, stay), and 0x0809F43C's landing clears it, so the deck starts at 300.
  Port: `Status::clock_hidden`.

### Larry Koopa (type 0x0E, cabin 0x213) — ported (`larry.rs`), checked
* List 0xF9: one record, type 0x0E at column 0x0D row 8: x 0xD0, y 0x80 (no offset).
  Init 0x08071C60: OBJ palette 15 from 0x0821E3C0 (+ world colours 0x0816F5D4..), hit
  points +0x1E = 3, fireballs +0x36 = 10 (both doubled with 0x03002D53 bit 5), +0x3C =
  0x40, 0x03003BBD = 1. His body uses OBJ palette 12 (PTR 0x081329EC[world]), already in
  the cabin's bank. Main 0x080735B4 -> 0x0816F89C[0x030038C6]: 0 0x080730F8 (-> 0x08072D60,
  World 6: 0x08072F90), 1 0x08073124, 2 0x0807320C (empty: not drawn), 3 0x08073210 Mario
  caught the wand (vx 0, +0xBEB 0x9E), 4 0x0807336C, 5 0x080733F8 (camera 0x18 / 0xEF), 6
  0x08073510, 7 0x08073548 -> level end (0x03003851 = 0); 3-7 in the next sections. Object
  slot 14.
* mGBA (wand caught at frame 0): states 3 at 7, 4 at 8, 5 at 430, 6 at 622, 7 at 877, level
  end at 1069. Shown: Mario raises the wand, "LEVEL CLEARED!" with clock x 200 tally,
  black, Mario falls through a sky with clouds, the throne room with the King changed back
  (message 7 "Oh, splendid!..."), the Princess's letter screen (item 8 into the inventory),
  "WORLD 1 CLEAR!" castle screen with the save prompt, then World 2's map.
* The object loop counts +0x23 / +0x24 / +0x25 down and sets the off-screen bits from where
  he is before his main: +0x14 by 0x08048138 (param 2: columns x + 0 / 8 / 0x10 - camera
  > 0xEF -> 0x80 / 0x40 / 0x20) and +0x1B by 0x080481B4 (param 1: rows (y - 0x03003CE0 +
  0x20) + 0x10 / + 0x20 > 0xEF -> bits 0 / 1); 0x0816A18E[0x0E] = 0x25.
* State 0, 0x08072D60 (World 1 paths; +0x1C's quake is Worlds 4 / 6 only):
  1. Draw 0x08072954 (below).
  2. Held (0x03007848 + 0xBD1, e.g. the player shrinking): stop.
  3. 0x0807244C: x += +0x10 * 16 (0x08049DE0), y += +0x12 * 16, probes 0x08045DF4 (class
     0x0816A2BB[0x0E] & 0xF8 = 0x30: feet (0x20, 0x0C), head (0, 0x0C), walls (0x11, 1) /
     (0x11, 0x17) as (dy, dx); the wall probe follows the speed's sign, standing odd frames
     right), then +0x12 += 2 (no cap), on the ground 0x08045384 (y & ~0xFFF, speed 0), a
     ceiling (bit 8) sets +0x12 = 8, a wall (bits 1 / 2) 0x0804A028 then 0x0804A01C: the
     speed reverses, the facing flips twice (stays).
  4. 0x08072248: +0x36 == 0 (ten fireballs) -> +0x3B = hp - 1 and 0x0807214C.
  5. 0x08048AC4 -> 0x08048960 (player contact, below) -> 0x080735DC.
  6. 0x0804A3AC: 0x03003AE3 = 0x40 when (his x - player x) >> 8 < 1 (toward the player).
  7. +0x24 (shell) set: above 0x3F nothing; at 1 frame 0, +0x1A = toward; else on the
     ground hop: +0x10 = 0x0816F844[player left (0x08049F48)] = 0x10 / 0xF0, +0x12 =
     0xB8. Else +0x23 (casting) set: on +0x23 & 7 == 0 frame 3 and a ring (0x08072268): at
     0x18, 0x10, 8, so three. Else on the ground: every 8 frames +0x1A = toward, +0x10 =
     +/-0x10; frame (counter >> 3) & 1; i = 0x0816F846[hits] + world (0, 7, 14): counter &
     0x0816F85E[i] (0xBF, 0xBF, 0xDF) == 0 -> jump +0x12 = 0x0816F873[i] (0xD0, 0xC0, 0xB0);
     else counter & 0x0816F849[i] (0x63, 0x63, 0x33) == 0 -> cast: +0x1A = toward, frame
     2, speed 0, the aim 0x0807254C, +0x23 = 0x20.
* Aim 0x0807254C: the player's y pixel low byte taken as at least 0x50 (the player struct
  +5 patched and restored), dy / dx = player - Larry (pixels; 0x08049FDC / 0x08049F48: the
  sign from bit 15, the magnitude from the low byte as signed). The longer axis gets 0x14,
  the other a count over 21 steps: s = (i8)acc + (i8)minor; if (i8)major <= (i8)s then
  major - 1 and count + 1; acc = s. The 8-bit wrap makes it coarse: from (0xD0, 0x80) to a
  player at (0x68, row 0x50) the rings fly (-0x14, -1). +0x3E = x, +0x3F = y.
* Ring 0x08072268: the first free projectile slot 5..0 (0x0808C8FC; none if his +0x14 |
  +0x1B is set, i.e. off the screen): type 8, x + 0x0816F626[facing right] (-14 / +30)
  px, y + 0x0A px, speeds +0xA = +0x3E, +8 = +0x3F, +0x15 = 0xFF; sound 0x4B. Handler
  0x0808DC68 (after the objects, slots 14..0): 0x0808FB08 first counts +0x15 down and frees
  the slot once (x - camera + 8) as u16 >= 0x100 or ((y + 0x14 - 0x03003CE0) & 0xFFFF) >> 8
  != 0; it moves (x += +0xA * 16, y += +8 * 16, not while held), one tall 8x16 OBJ at (x
  - camera, y - 0x03003CE0), tile 0x96 (+0x15 >= 0xE0), 0xD8 (>= 0xC0) else 0xD9, v-flip
  ((counter >> 2) & 1) ^ (slot & 1), palette 1, priority 1; then 0x0808CC9C (as the
  wand's player test; it hurts, 0x0808CAEC, and flies on).
* Contact 0x08048960 (not while player +0x62 / +0x55 / 0x03003D05 or his +0x28): his box
  0x08169F44[+0x64 & 0x3F = 0x32] = (6, 0x14, 4, 0x1A) from his screen position +0xC /
  +0xE (set by the draw, before the move); the player's 0x0804865C (Larry and type 0x114's
  own copy of 0x080485A4: index (+0x93 & 0xF) & 0xE, 0x10 for pose 0x17, +1 when big and
  flashing or not crouching) from his +0x14 / +0x18. 0x08048718 compares 8-bit screen
  coordinates: on each axis the distance from the box further left / up to the other, at
  most that box's size; above (bit 0 of 0x03003ADF) is a stomp unless (player box height -
  distance) > 9. Then |dx| >> 8 <= 0x7F, |dy| >> 8 < 0x80, and with the star off or +0x64
  bit 0x400 (Larry: 0x432) the handler 0x080735DC:
  * frame > 3 (in the shell): 0x0804A3D8, steps = (his y - player y) >> 10 as a byte:
    above 3 (player 16 px or more above, or below him) nothing; 1-3: the player is pushed
    (+0x1C = 0xD0 on even frames unless his +0x8C bit 2, 0x30 on odd unless bit 3, +0x70 =
    8) and bounces as below; 0: as out of the shell.
  * not above: hurt (0x0804A5F4; it skips while player +0x3C, the 0x71-frame flash after a
    hurt, or +0x52 / +0x3B / held... are set).
  * above: if the player is on the ground (+0x35 == 0) or falling faster than 7 (+0x1D):
    +0x1D = 0xD0 (bounce) and, with +0x24 at 0, sound 0x7E and 0x0807214C.
  * The player's next move goes by the speeds as set (mGBA, `target/mgba/larry/`, small
    Mario dropped on him: y 0x6860 -> 0x6560 with +0x1D 0xD0, then 0xD5; on the shell x
    0xE320 -> 0xE020 with Right held). The counter 0x03003AE8 is the port's frame + 1.
    Port against ROM, nothing held: the player's y, +0x70 and the hits equal on 230 frames
    through the stomp and the shell's push. Open: on arrival his main waits until
    the player is out of the ceiling's pipe (first run at counter 9); in the port's replay
    that came a frame or two earlier, so his first spell is out of phase.
* Hit 0x0807214C: speed 0, a rising speed 0; +0x3B + 1; below +0x1E: +0x24 = 0x80. The
  last: object slots 4..0 (but his own) with a state become puffs (state 8, +0x23 = 0x1F;
  speeds kept; port: `Enemy::larry_beaten`),
  0x030038C6 = 1, 0x03003D0F = 0x81 (the clock stops), +0x36 = 0x7F, +0x24 = 0xA0, palette
  12 reloaded.
* Fireballs 0x0808B2F0 (after the objects): box 0x32 (0x1E once beaten, below): (y -
  (box dy + y)) + 0xE < h + 0xE, (x - (box dx + x)) + 8 < w + 8 as u16; +0x36 - 1 and +0x25
  = 0x10 (0x0816A18E[0x0E] bit 0), sound 0x7F, the fireball bursts. Beaten he still takes
  them (to no effect).
* Draw 0x08072954:
  * State 0 with +0x25 set: (+0x25 & 3) == 0 writes 0x0821F300 + 0x0816F830[world] * 2
    (the flash) into palette 12, 1 the normal colours.
  * Not held, +0x24 set and +0x24 & 3 == 0: frame + 1, at 0x0816F633[state] (0x0A, 0x12)
    back to 0x0816F635[state] (4, 0x0A); +0x1A = 0x0816F637[frame]. Sound 0x8C every 10
    frames while 0x03003BB2 >= 0.
  * Frames 0-3: the wand in his hand (0x08072680): at (x + 0x0816F810[0x0816F828[world] +
    frame (+ 0xC facing right)], y + 0x0816F804[..]) ((-6, -6, 0xA, -8) / (0xE, 0xE, -2,
    0x10), y (0xA, 0xA, -1, 0xF)) the off-screen bits are recomputed (+0x14 / +0x1B, they
    then hide his body and stop his casts), two tall 8x16 OBJs (0x08046E94, unless row bit
    0 or the x off by 0x20) tiles 0x0816F7F4 + 0x0816F800[frame] (0x99 / 0x98, 0x98 / 0x99,
    0x9B / 0x9A; swapped facing right), the right one h-flipped, priority 1, palette 1 (2 >>
    1), or while casting (+0x23 & 6) >> 1 with 4 -> 15. Then the OAM index restarts after
    them.
  * Body 0x080727B0 twice (unless +0x1B bit 0 or +0x14 & 0xE): rows of three tall 8x16
    OBJs at (x - camera (+0x10 facing right), y - 0x03003CE0 + 1 (+0x10)), x step +8 (-8
    facing right, h-flipped), tiles 0x0816F650 + (row - 4) * 0xC (0xFFFF: none), row =
    frame, or 0x0816F649[world] + frame (frame 3 as 0) for frames 0-3; palette 12, priority
    1. Frames 0xC / 0x10: the middle column h-flipped. Frames 4-9: the top corners hidden
    while +0x24 < 0x60, else 6 px lower, the left unflipped, the right h-flipped.
* State 1 0x08073124: drawn; not landed (+0x44): 0x08049EC0 (gravity 3 up to 0x40, landing
  only within the tile's top 6 px, 0x08045E00), landed: +0x10 = (0x80 - x low byte) >> 1,
  +0x44 = 1. Then unless held: +0x24 == 8 sound 0x17, 0x03003BB2 = 0xFF; below 8 +0x24 =
  4 and with +0x1B == 3 and (x low byte - 0x78) < 0x10 (signed) state 2 and the wand
  (0x0807230C); else x += speed, +0x12 = 0xA0, y up. Frames above 9: +0x64 = 0x41E (box
  0x1E = (2, 0xC, 0x10, 0x10)).
* The camera stays at x 8, y 0x18 in the cabin wherever the player is: the level load
  0x08016434 (with 0x030037DC clear) sets 0x03003750 = 8, 0x03003758 = 4 and the player's
  camera limits +0x9E = +0xA0 = 8 (0x0809869C clamps the camera x between them) for level
  data 0x03003B0C in 0x081623FA..0x081624C6 or 0x08162611..0x08162691 or at 0x081625D9 /
  0x08161224 / 0x081626D1: levels 0x203, 0x213..0x218 (the boss cabins), 0x21A..0x21E.
  Data in 0x0815D87B..0x0815D96B (levels 0x15E..0x160) pins it 8 px right of where it
  starts (+= 8; not handled); 0x030037DC set pins it at (camera & 0xFFF0) + 8. Otherwise
  +0xA0 = 0 and +0x9E = last page * 0x100 + 0x10. mGBA in the cabin: +0x9E = +0xA0 = 8
  (1-1: 0xA10 / 0). Port: the extractor's `pinned_camera` (camera x limits (8, 8)).
* Checked against mGBA (headless driver, cabin save state): five recordings (4000 frames
  idle, a fight of three stomps through the shell and the flight to the wand at frame 780,
  ten fireballs, touches without invincibility, shell landings from 0-20 px above): his
  slot (position, speeds, frame, flags, timers, hits, fireballs, aim, state), the rings'
  slots and every OAM entry of his, his wand's and the rings' identical each frame; the
  hurts, bounces and pushes on the same frames.
* The push's +0x70 = 8 (counted down with the player timers by 0x08094780) is read by the
  wall push-out 0x0809E664 (called by both collision kinds, 0x0809A190 / 0x0809AE58): a
  side probe in a solid cell (0x0809A31C(2)) while the frame's probe column is off the
  cell edge pushes the frame 1 px a frame toward the nearer edge (speed 0 when it points
  into the wall, +0x28 slide = -(slide >> 1)); with +0x70 set it snaps the frame to the 16
  px grid instead (x & ~0xFFF, + 0x1000 pushing right) and clears +0x70. mGBA (cabin, speed
  0xD0 into the step at x 0x68): with +0x70 = 8 the frame lands on 0x7000, without it
  0x6D20. Port: `Player::push_timer` (`larry::PUSH_TIME`), `Player::pushed_snap` in the
  flat collision (which otherwise puts the frame at the edge at once, 0x6E here, where the
  ROM's 1 px push-out settles at 0x6D20) and in the slope pass.
* Not ported: World 2-8's variants (0x080723D4 / 0x0807235C, the quake, 0x08072F90). His
  sounds play (spin, thud, ring, flying off; see "Sound effects").

### The wand and LEVEL CLEARED (projectile 0x10, Larry states 3-4) — ported (`wand.rs`)
* Recorded in mGBA (2026-11-08) from a cabin save state: Larry's state poked to 1, the
  rings (projectile 8) cleared, Mario walked into the wand on the floor. Per-frame
  recordings of the wand's slot and of the 1150 frames after the catch.
* Spawn 0x0807230C: first free projectile slot 5..0 (0x03007848 + 0x964 down by 0x18):
  +0xE = 0x10, x 0x8000, y 0xA00 (level px 0x80, 0x0A), speeds 0, +0x13 = 0x50, +0xD = 0.
  Larry's main runs before the projectiles: the wand moves in the frame it appears.
* Handler 0x08170BB4[0x10] = 0x0808ED40 (unless +0xBD1): with +0x16 at 0 the player's
  fireballs (0x0808E9B0: slots 0xAE8 - k*0x14, k 1..0) and tail (0x0808EAA4: +0x6A,
  0x08169D88) bump it (0x0808E930: speed 0x08170B2E[+0xD] (-0x20, -0x24, ... -0x30, -0x40
  at 9), +0xD + 1 up to 9 (cleared whenever it touches the floor), +0x13 = 0xD0, +0x11 =
  1, 0xBEF/0xBF0 = 0, 0xBF1 = 1, sound 0x58). Fireballs: the first of slots 0xAE8, 0xAD4
  of type 1 or 2 whose top-left is within ((fx - (x + 6) + 8) as u16 <= 0xB, (fy - (y + 4)
  + 0xE) as u16 <= 0x15); type 1 (Fire Mario's) -> type 3 (bursts, sound 0x60), type 2 ->
  the hit star at it (0xC03 = 10). Tail: +0x15 == 0, 0x08169D88[+0x6A] (frames 8, 9, 12,
  13; form 7: +0x6A != 0 on even frames), (py - (y + 4 - 0x10) + 0xF) as u16 < 0x17 and
  (px + 0x08169D82[facing right] (17 / -12) - (x + 6) + 0xC) as u16 < 0x10 -> the hit star
  at (px + 0x08169D7E[..] (16 / -16), py + 0x10), +0x15 = 8 (counted down by 0x0808FB08
  before the handler). The projectiles run before the player's fireballs (0x0808C4EC:
  0x0808FBD0 then 0x0808BD64), so the wand sees a fireball where it was after the last
  frame; mGBA: the fireball's type is 4 (its own handler ran after) where the wand hit
  it. Sparkles 0x0809137C: while +0x11, on frames with (0x03003AE8 & 7) == 0 and the wand
  near the screen ((x - camera x + 0x20) up to 0x12F, (y - 0x03003CE0 + 0x20) < 0xE0),
  effect 6 at screen (x - camera x - 8, y - 0x03003CE0 - 8), +0x12 = 0x12 (0x080904FC: the
  first free effect slot 5..0, else 0). Effect 6, 0x08091420 (effects run first in
  0x0808C4EC: a sparkle shows from the frame after it appears): +0x12 == 0 -> freed after
  this frame's draw; else freed off the screen ((x + 0x30) as u16 > 0x14F or (y + 0x30) as
  u16 > 0xFF, x / y kept in screen pixels and moved by the camera's step 0x03003877 /
  0x03003876), else +0x12 - 1 (unless 0xBD1); draw pieces k = 4..0 when u = (+0x12 -
  0x08170D7E[k] (18, 16, 14, 12, 10) + 10) & 0xFF < 10: 8x8 at (x, y) + 0x08170D8E[k] ((4,
  8), (12, 0), (22, 6), (8, 4), (24, -2)), tile 0x08170D84[u >> 1] (0x6C .. 0x68), palette
  1, priority 0, OAM index 0x10 + 0xCCD. +0x12 (the wand touched by a Tanooki statue:
  0x0808CAEC with player +0x52, the statue timer of 0x08097FE0) sends the player up (vy
  0xF0, then 0xE0 and vx +-0x10 once +0x52 is 0), a smoke effect, sound 0x8A, +0x16 = 0x20
  (no fireball or tail tests meanwhile) and a bump; the wand is not drawn while +0x12 ==
  1. The statue's touch also starts the burst 0x03007848 + 0xC08 = 0x16 at the wand
  (0x08088EF4, after the projectiles: four tall 8x16 OBJs of tile 0x1F, palette 1,
  priority 1, at (x +- d, y -+ d / 2), d = 0x16 - timer, 0x13 below 3) and smoke effect 1
  (0x0808E8D0, life 0x1F). Port: `Wand::statue_touch` / `statue_bounce`,
  `wand::StatueBurst`, keyed on `Player::statue` (+0x52), which nothing sets until the
  Tanooki suit is ported; unit-tested only. The tail's hit star 0xC03 (0x0808C114, after the
  projectiles; also set by tail hits on objects, 0x080496B8): while the timer (10) runs,
  counted down before the draw, two tall 8x16 OBJs of tile 0x8B at OAM 0 / 1 at (0xC06 -
  camera x, 0xC04 - camera y) and x + 8, the second h-flipped, v-flips (counter >> 2) & 1
  and its opposite, palette counter & 3, priority 1, unless (y + 0x20) as u16 >= 0xE0.
  mGBA (tail run): OAM (0x7A, 0x80) / (0x82, 0x80) for 10 frames from the hit's. Port:
  `wand::HitStar`, `Game::hit_star`. Objects (0x08049970 -> 0x080496B8): every tail hit
  sets it at (player x + 0x08169D7E[facing], y + 0x10), timer 10, unless the scratch box
  height 0x03003AD7 is 0x0F (0x08049970 sets 0x0C, so a tail hit always does). mGBA (1-1,
  raccoon, a Goomba): timer 9..1 in the frames after the hit, OAM 2 / 3 there (0 / 1 hold
  other sprites in a level) = (0x80, 0x7E) / (0x80, 0x86), tile 0x8B, palettes 2, 3, 0 by
  the counter, as `HitStar::step` emits. Port: `Game::step`'s tail loop starts it; every
  level now has an OBJ bank (`castle/obj_XXX.bin`, written by the extractor after each
  level loads; tile 0x8B identical to mGBA's 1-1 VRAM; colours were off by the colour
  curve's row, now row 1 as mGBA's), so Bevy's OAM layer draws it anywhere; outside the scenes that rebuild the OBJ list
  each frame, `step_wand` clears it first. mGBA (cabin, Fire Mario at x 0x8E throwing left at the
  resting wand; Raccoon Mario at 0x73 whipping): bumped in frame 3 / 4 after the press,
  then a temporary replay of 233 frames (wand slot, spin, sparkles' effect slots and OAM)
  identical. Port: `Wand::fireball_hit` / `tail_hit` / `sparkle`, `wand::Sparkle`,
  `Game::wand_sparkles`, `PlayerFireball::seen_by_projectiles` / `burst_by_projectile`
  (the port's fireballs move in the frame they are thrown, a frame ahead), and
  `Player::tail_hitting_for_projectiles` (the ROM's +0x6A is set to 0x12 before its timer
  loop takes 1 off: 17 after the press frame, the port's `whip` one more). Then
  0x0808D0E4: x += +0xA * 16, y += +8 * 16, +8 + 2 below 0x6E; +8 - 1; 0xBEF += +0x13, a
  carry adds 1 to 0xBF0. 0x0808D108 probes (x + 4, y + 0x0C): a solid id (>= 0x030037D6)
  with the speed >= 0: below 0x20 it stops (+0x11 = 0, speed 0, 0xBF0/0xBF1 = 0, y =
  (y & ~0xF00) + 0x500), else speed -(speed >> 1), y - 0x200, sound 0x58 when 0xBF1 is
  0, 0xBF1 + 1, +0x13 - 0x80; +0xD = 0. Draw 0x0808EBB0 (unless off screen vertically,
  0x03003AE1, or +0x12 == 1): k = 0xBF0 & 7 (^ 7 when 0xBF1 is odd); tall 8x16 OBJs at
  (x - cam, y - 0x03003CE0 - 4) and x + 8 (h-flipped), tiles 0x08170B38[k] /
  0x08170B40[k], both v-flipped when 0x08170B48[k] bit 7, palette 1, priority 1; then,
  with +0x16 at 0, the player test 0x0808CC9C: big = form != 0 and not crouching, (y -
  frame y - 0x08170A9C[big] + 8) as u16 < 0x08170A9E[big] (tops 0x12 / 0x0A, heights
  0x10 / 0x16), (x - frame x + 6) as u16 < 0x10. 0x0808FB08 frees the slot off screen
  sideways ((x - cam + 8) as u16 >= 0x100) or below. Checked: 260 frames of the fall
  (two bounces, rest at y 0x95A0) identical in y, speed, spin frame, bounces and OAM.
* Catch 0x0808CAEC (player +0x3C (the flash after a hurt), 0xBD1, +0x62, 0x03003D05 and
  0x03003AE1 clear; player +0x52, the Tanooki statue, bounces off instead (above)):
  0x030038C6 + 1 (to 3), 0x03003BB0 = 1 and 0x03003771 = 1 (the clock stops), music
  0x21, 0x03003BB4 = 0x160, the slot freed, the clock digits copied to 0x03007848 +
  0xDC4/6/8, 0x080A6960, 0x0808CA90: object slots 14..0 in state 2, 3 or 5 whose
  0x0816AC24[type] bit 7 is clear (set for 0x0E Larry, 0x41, 0x52, ...; none of the
  port's enemies) become puffs (state 8, +0x23 = 0x1F, speeds 0, x + 8 px). Port:
  `Enemy::wand_caught`; the puffs fade during the tally (the object loop runs on).
* State 3 0x08073210: player +0x1C = 0, +0xBEB = 0x9E, +0xBEC = 2 (0x08089150: the
  backdrop colour cycles 0x081706BA[frame & 3] with BLDCNT 0x2044; the cabin's BGs cover
  it, nothing shows in mGBA: not ported), state 4.
* State 4 0x0807336C (Larry's +0x23, counted down by the object loop): at 0, text 0xAF
  (0x08067FD8) when 0x03003BB4 == 0x50, then 0x08066F08(obj, 4, 1): the delay - 1 until
  0x10, writing the tally line (0x08066C3C) once below 0x30; at 0x10 the drain: one step
  a frame (tens while 0x03003D0B/0C are not 0, else seconds) for 0x0816EE44[4 / 5] = 200
  / 20 tens of points; empty: 0x0806894C, sound 0x1F, the delay 0, returns 0 -> +0x23 =
  0x30. +0x23 == 1 -> 0xC0, state 5. mGBA, frames after the catch: state 4 at 1, the
  text set at 274, the line from 306, the drain 338-372 (287 s), state 5 at 420.
* Tally line 0x08066C3C(4): a write list at BG0 map + 0x0816EE78[4] (0x200) + 0x10, i.e.
  cell (8, 8), 15 cells: 0x29B (clock icon), the kept digits 0x0816EE64[d] (0x290 + d,
  palette 0), 0x29A ("x"), 0x0816EE86[4..6] (0xF292 0xF290: "20", palette 15), 0xF290,
  0x282 ("="), the current clock x 0x0816EE44[5] (20) as five digits | 0xF000, leading
  zeros 0xFF (blank), then 0xF290 (the trailing 0). The goal (0x08068004, param 0) and
  the fortress ball (0x0806DF60, param 2) call it too. By param: the row 0x0816EE78[param]
  (param 0 uses (0x03003B98 & 0x7F) * 2, and the goal's touch 0x080684D4 sets 0x03003B98
  = 0: 0x2C0, row 11; params 2 and 4: 0x200, row 8), the multiplier cells
  0x0816EE86[param], [param + 1] (0xF0FF blank / 0xF295 "5", 0xF291 0xF290 "10", 0xF292
  0xF290 "20") then 0xF290, the value clock x 0x0816EE44[param + 1] (5, 10, 20). The kept
  digits 0xDC4.. are copied by each touch (goal 0x080684D4, ball 0x0806DDD4, wand
  0x0808CAEC). (0x03002D53 bit 1, another mode, shifts the line and calls 0x08066BDC.)
  mGBA, World 1-1's goal with 290 s: row 11 "<clock>290x 50=  14500" from the frame the
  delay is 0x2E (written at 0x2F, shown after the VBlank copy), counting down to "     0";
  it stays until the level ends. The ball also writes "LEVEL CLEARED!" (text 0xAF) when
  its delay is 0x50 (it starts at 0x150). "LEVEL CLEARED!" sits at (9, 4) as the goal's.
  Extracted as `objects/tally_glyphs.png`. Port: `goal::TallyLine` (param, kept, points;
  `at`, `cells`), `Goal::line`, `ClockTally::text` / `line`, drawn by Bevy's `goal.rs`.
* The status bar's clock is redrawn only by the tick (0x080044B8 -> 0x08004434) and the
  level load (0x08016434): during any tally it keeps the stopped time while 0x03003D0B..
  drain (seen in mGBA). Port: `Status::bar_clock`.
* Held: 0x08094BD8 holds the player while 0x030038C6 > 2; 0x080A8000 then sets pose +0x38
  = 0x0813DEE8[form] (0xC2 for form 4; the jump pose of forms 0-3) and 0x080A83EC draws
  the wand: OAM 0x03002E18 / 0x03002E20, tall 8x16 tile 0x97 (the second h-flipped, x +
  8), x = player screen x (+0x14) + 0x081737C8[char + 2 * (+0x60 != 0)] (Mario -6 / +6),
  y = screen y (+0x18) + (form 0: 1, else Mario -9, Luigi -0x0D), drawn when (y + 0x10) as
  u16 < 0xB0 at y + 1; palette 0x08169594[(0x03003AE8 >> 1) & 3] = 0, 1, 2, 1 with 2 ->
  15 (Larry's palette, loaded by his init 0x08071C60), priority 1. Its position and palette
  cycle match the recorded OAM. The port puts these entries in front of the player (`Game::obj_front`).
* Port: `wand::Wand` (fall, draw, touch), `wand::Cleared` (states 3-7), `Game::drop_wand`
  (debug `--wand`), `step_wand` / `step_wand_clear`.

### Falling through the sky (Larry states 5-7) — ported (`wand::Cleared`)
* State 5 0x080733F8 (Larry's branch; +0x18 == 0x114 is another boss's), +0x23 from 0xC0
  (set by state 4 at 1): at 0x80 0x08073254 writes blank cells over BG0's text rows
  (both texts go); below 0x80 the BG camera y 0x03003754 = 0x0300375C = 0xEF when +0x23 &
  0x0816F898[+0x23 >> 5] (1, 2, 4, 8) is set, else 0x18. The objects' camera 0x03003CE0
  stays 0x18. At 0xEF the cabin's BG1/BG2 rows are empty: only the backdrop (0 in the
  cabin) shows, so the room flickers away every 8, 4, 2, 1 frames. At 0: music 0x26,
  0x08071E5C, +0x23 = 0xFF, state 6, the player made airborne (+0x1D = 1, +0x35 = 1,
  +0x85/86 = 0); the BG camera stays at 0xEF.
* Clouds 0x08071E5C: object slots 4..0 (0x03007848 + 0x1C0 down by 0x70), k = (0x03003AE8
  & 3) + i: x = 0x0816F60C[k] << 8, y = 0x0816F614[k] << 8 | 0x10000 (screen px, below
  the screen), +0x12 = 0xFF.
* State 6 0x08073510: 0x08071DBC while +0x23 < 0x9A; at 0 state 7; then 0x08072040:
  for slots 4..0 (i = 0..4, k = ((0x03003AE8 >> 5) & 3) + i): draw 0x08071EC4, move
  0x08049EA0 (positive speeds above 0x40 capped; y += speed * 16), speed = min(speed,
  0x0816F61C[slot] (-0x40, -0x2B, -0x37, -0x2D, -0x21), halved while Larry's +0x23 is
  not 0), y < -0x1000 -> x = 0x0816F60C[k] << 8, y = 0xC800.
* Cloud draw 0x08071EC4 (y < 0x1F000 and (y px as i16 + 0x20) as u16 < 0xE0): columns
  0x0816F621[slot] + 1 (4, 3, 3, 4, 4) of 8x8 OBJs at x low byte + 8c: top y tile 0x10B
  (palette left over, 0 in mGBA), bottom y + 8 tile 0x12B palette 6, priority 1; the
  first column 0x10A / 0x12A, the last the same h-flipped.
* 0x08071DBC: BG colour 0 toward 0x08007B5C(0x7EED, 0): green and blue + 1 when
  0x03003AE8 & 3 == 0, red + 1 when & 7 == 0, each capped. Row 0 of the curve (0x08132DE4)
  is the identity at these values; the recording's save uses row 2 (target 0x7F30).
* State 7 0x08073548: 0x08071DBC, 0x08072140 (= 0x08072040, returns 0); the level ends
  (0x0300386B[char] = 1, 0x03003851 = 0, 0x03003AE7 + 1, 0x03003CE0 = 0x20) once player
  +6 > 1 (frame y >= 0x200). The player's update (0x080A8000, before the objects) adds
  0x200 to his y each frame while 0x030038C6 >= 7: he falls 2 px a frame from the frame
  after state 7 begins, the held wand drawn with him until (y + 0x10) >= 0xB0.
* mGBA (frames after the catch): texts erased 484, flicker 485-611, state 6 612, backdrop
  changing from 716, state 7 867, level end 1059; then sub-states 0x1B (the palette fades
  out over 15 frames), 0x1C, 0x1F, 0x20 (the throne room, the King changed back: not
  ported). Checked: a temporary diff over all 1058 frames (frame counter offset found by
  search) — the clouds' OAM (as a set: the ROM rotates OAM slots), the backdrop (capped at
  row 0's target), the level hidden — identical; Mario's fall as recorded.
* Port: `Cleared::level_hidden` / `backdrop` / `clouds`, `Game::level_hidden` (Bevy hides
  the level's tilemaps and backgrounds), `Game::backdrop` (the clear colour),
  `Game::obj_front` now a count (the wand in front of Mario, the clouds behind). After the
  level's end comes the castle's end (next section); without its assets the port goes
  back to the map as cleared.

### After the castle (mode 1 sub-states 0x1B..0x22, 0x48/0x49) — ported (`ending.rs`)
* 0x08073548 (Larry state 7 done): 0x0300386B[player] = 1, 0x03003851 = 0, 0x03003AE7 + 1,
  0x03003CE0 = 0x20. Sub-states: 0x1B palette fade 0x0800373C (4 off each channel on
  frames 1, 3, .. 15, then + 1), 0x1C 0x080277EC (0x0300386B set: 0x08017170 loads the
  map node's level again, 0x1C5 list 0xCE), 0x1F 0x080297E4 (font and box chars into BG1,
  init 0x08029918: cameras BG y 0x108 / objects 0x20), 0x20 0x080298C4 (BLDY 16 -> 0 every
  other frame), 0x21 0x0802A98C (0x0300385C steps 1-4, see the module comment).
* Mario is the player object: 0x0802A8C0 sets +0 x 0x60, adds 0x400 to y (+4) until its
  byte 1 is 0x88 with the high half 0, pose 0x0813F9DF[form] falling / 0x0813F9E7[form]
  standing, then the ordinary player draw 0x080A6E0C.
* Step 3's end: 0x08029C14 puts 0x0813F8A8[world] (World 1: 8, the jewel) into the first
  free inventory slot of 0x03002C2E (35 tried; all full: slot 35), the letter
  (0x08007BD0, 0x0802F214). A/B on it: 0x22 = 0x0802AA34 (the same fade, then
  0x03002A69 + 1 and 0x48), 0x48 / 0x49 the save screen, then 0x0A: the next world's map
  ("WORLD 2" panel). The status bar keeps "WORLD 1" until the map.
* The bar in both throne rooms and on the save screen is the map's (bottom line only: WORLD,
  lives, coins, score, cards), not the level's.
* mGBA (forced from the throne room's first visit: poke 0x0300386B = 1, 0x03003AE7 + 1,
  0x03003CE0 = 0x20; frames after): 0x1B 1-15, 0x1C 16, 0x1F 51, 0x20 57, 0x21 88, text
  243, fade 658, letter 981. After A on the letter: 0x22 1-15, 0x48 16, 0x49 22, window
  steps 1 52 / 2 83 / 3 91, Yes at 400 -> 4, 5 407, 6 415, 7 523, 0x0B 531, sub-state 0x0A
  532, the map's 0x0F 533, 0x10 566, 0x11 584. Inventory slot 0 = 8 after the letter.
  (From the real fall the black part runs a little longer: 0x21 at 96, `ending::LOAD`.)
* Port: `Game::ending` (`ending::Ending`): `step_wand_clear` -> `Leaving` (the darkness
  overlay, `pending_level` 0x1C5 at `LOAD`), `enter_level` builds `Restored` instead of
  `Throne` (camera (0, 0x20), `level.shift` for the BGs at 0x108 from its first frame),
  the player placed and posed each frame (`Pose::EndFall` / `EndStand`, new sheet slots
  74 / 75), `Game::player_hidden`; the letter event fills the inventory and switches to
  `Screen::Ending` (`Letter`, `Closing` with its own palette fade, `Clear`), then
  `status.world` + 1 and `pending_world`. `Game::map_bar_shown` (Bevy: the map's bar, not
  the level's, in the throne rooms and on the save screen). Bevy draws the letter and the
  save screen with the title screen's GBA renderer, the restored box from
  `ending/box.png` / `text_XX.png`. The restored room's messages by form (8-0x0A) are in
  `castle/castle.bin` now. Debug: `--ending` starts the end (the throne room loads at
  once). Checked by screenshots against the mGBA run above; the scenes themselves were
  diffed frame by frame when `ending.rs` was written.

### mGBA recipe for this
* Boot to the map (see memory "mgba-oracle"), save state; poke map state (*0x03007824) +0/+1
  = 0x80, +4/+5 = 0xC0, idle 30 frames, A 2 frames -> throne. Idle ~600, A -> intro;
  through to 0x205. Cabin: in 0x205 put the player at x 0x588, y 0xA0 (and autoscroll x
  +0xBB0 / camera 0x500), hold Down. Larry is slot 14; a stomp works with the player dropped
  onto him while he stands (+0x13 & 4). The wand is projectile type 0x10.

### Next steps
1. Airship leftovers: done (the barrel, the Bills' y, balls against shells with the hit
   star, the stomp popup, the sky's bands, lightning and blended clouds, the intro's
   clouds), their sounds play (see "Sound effects"), and type 0x5C, the grab block, is
   ported (see "Grab block"; it never occurs in World 1).
2. The level's end after the fall, the ending screens and World 2's map: done ("After the
   castle"). Larry's sounds play (see "Sound effects"). The hit star for tail hits on
   objects in ordinary levels: done (see "the tail's hit star").
3. Death in the airship: done (the map airship's flight, "Airship on the map after a
   death"), and boarding it again from the map.

## Sound effects (driver at 0x080E7908..)
* Not MP2K: init 0x080E7908 -> 0x080E8204(0x083084BC): SOUNDCNT_L 0xFF77, SOUNDCNT_H
  0x000D then 0x9A in its high byte (Direct Sound A left, B right, both full, PSG 50%),
  timer 0 reload 0xF9C4 (1596 cycles: 10512 Hz, 176 samples a frame), PCM double buffers
  [A0, A1, B0, B1] at 0x03000118 (0xB0 bytes each; 0x080E8300), the mixer copied to IWRAM
  0x030013D8.
* Start 0x080E7D54(id, position): entry 0x08308564[id]: low 16 bits the data, bits 16-23
  the slot (0x030000A0[slot] = the id playing; a new sound replaces it), bit 24 pan
  (0x080E7C80 from the position's screen x: 0x40 with none) and volume (0x080E7CDC: 0x80
  on the screen, fading 0x80 px beyond its edges), bit 29 another volume (0x080E7D18).
  Commands go into the ring 0x03000160..0x03000388 (write 0x03000398, read 0x03000394);
  0x080EA274 commits the write pointer (0x0300039C), and only committed commands are seen.
* Frame 0x080E82DC: commands 0x080EA794 (handlers 0x083089A4[op >> 8]), sequencer
  0x080E9F4C, PSG 0x080E9070 (channels 0x03001A80, 0x78 bytes each), PCM mix 0x080E8E5C
  into the buffers of parity 0x0300012A; VBlank 0x080E82D0 -> 0x080E8394 points DMA 1 / 2 at
  them for FIFO A / B and flips the parity.
* Port: the extractor (`sma4-extract/src/sound.rs`) runs init, start(id, 0), commit, then
  frames, reading the two buffers of the current parity and flipping it, until the effect
  falls silent; `sounds/se_XX.bin` (`sma4_assets::sound`). The airship's effects (0x18
  thunder, 0x7E ball stomp, 0x7F-0x86 ball on a shell, 0x8A shot) are PCM only (the PSG
  registers never change), 9-157 frames. `Game::sounds` reports the ids started each frame;
  `sma4-bevy/src/audio.rs` plays them, a new one in a slot stopping the old. Not done:
  music.

## Sound pan and volume by position
* 0x080E7D54(id, pos): pos is `&0x03002D7C` (s16 screen x; +4 = 0x03002D80, the player's
  variant 0x03002D77, for the bit-27 ids' data offset) or null. With 0x08308564[id] bit 24
  it queues pan 0x080E7C80(pos) (command 0x101, 0x080EA44C) and volume 0x080E7CDC(pos)
  (command 0x102, 0x080EA3F4), else volume 0x80 only. Bit 29 (a y volume, 0x080E7D18 from
  +2: 0x80 for y 0..0xA0, fading 0x80 px above / below) is set on no id. 0x030000DC == 1
  forces volume 0x20: set only by 0x08074958 (with music 0x2B), not in the port.
* 0x080E7C80: null 0x40; x < -0x150: 0; < 0x3C: (x >> 3) + 0x2A; < 0xB4: ((x - 0x3C) >> 2)
  + 0x31; > 0x233: 0x7F; else ((x - 0xB4) >> 3) + 0x4F. 0x080E7CDC: null or x 0..0xF0:
  0x80; x -0x80..-1: x + 0x80; 0xF1..0x170: 0x170 - x; else 0. `sma4_core::sound::pan` /
  `volume` equal them for every x in -0x400..0x400 (run in Unicorn).
* The positioned ids: 0x14, 0x17, 0x29-0x31, 0x34, 0x35, 0x37-0x3B, 0x3E, 0x40-0x49,
  0x4A-0x4F, 0x51-0x66 but 0x5E / 0x67, 0x68-0x90 but 0x6B: all 96 are PCM only.
* The mix: the PCM mixer 0x080E849C weighs a channel's left by vol * (0x7F - pan) >> 8 and
  its right by vol * pan >> 8, the pan its own (+0x1C, when +0x1B is set) or the track's
  (+0x4B, set by command 0x101): 0x6A, 0x4C and 0x77 keep their own whatever the start's.
  The PSG (0x080E9070) plays a channel on both sides at pan 0x40, on the left below, the
  right above, with its volume doubled off the middle (0x080E8BBC) before the 4-bit clamp.
* Where callers take x (621 calls; the decompiled C names 0x03002D7C's last write before
  each): the player's +0x14 (frame x - camera x 0x03003750, checked in mGBA; its low
  byte only for the swim strokes 0x08096588 / 0x080974C8 and the 100th coin 0x08003E84),
  an object's x >> 8 - 0x03003750 (enemies, projectiles, the fortress, Larry, the wand, the
  airship's balls 0x0808E05C / 0x0808E228 and generators 0x0808FC30), the block coin's
  (probe x | 4) - camera (0x0808A62C), map Mario's x (0x03007824 +2 / +4) - scroll
  (0x0801112C, 0x0800ECFC, 0x080131EC) and the map objects' (0x08030978, 0x08031558),
  constants (0x78 in the title's menus 0x0802CB90 / 0x0802D1D4 / 0x0802DDEC, 0x80 for the
  clock 0x080044B8, 0 for Boom Boom's block 0x0806D280, the throne wand's x byte - 0x10
  0x0802A404), null (the crusher's thud 0x0809290C, 0x0806853C, 0x08011348). 240 calls
  write none and read the last value (the death 0x0804A474, most menus, the map's panel,
  Larry's thud 0x0807244C, the thunder): the port keeps it as `Game::sound_x`.
* Port: `SoundLog` / `Sounds` carry `SoundX::{At, Inherit, Null}` per start;
  `Game::sound_starts` resolves them in call order. The extractor renders each effect twice
  (null, and x 0 = pan 0x2A at full volume) and keeps PCM and PSG apart (`SMA4SE04`);
  `SoundAsset::mix` puts the PCM on the line through the two renderings (exact for both
  kinds of channel, the output being linear in the pan) and scales it by a gain.
  Checked in Unicorn against the driver started at x -0x70..0x150 for all 96: on the
  screen the median error is 2-4 % (0 in the middle and at x 0), at most 23 % for the
  quiet 0x2C / 0x48 (the driver's integer gains); off the screen a linear volume / 0x80
  is too loud (volume 0x40 plays at 0.41-0.49 of full, 0x10 at 0.03-0.11).
* Why: the start's volume (command 0x102) lands in the track (one of +0x4D / +0x4E, both
  0x80 from 0x080E98C4; which one not checked) and 0x080E8B54 makes a PCM channel's gain as env * (+0x4E * (+0x4D *
  (b3 * (b2 * (u6 * vel * 0x80 >> 8) >> 7) >> 8) >> 8) >> 15) >> 11 >> 8 (song, track,
  note velocity and the envelope 0x080E8A24 in between), and the mixer 0x080E849C takes
  ((g * (0x7F - pan)) & 0xFFFF) >> 8 per side before the per-sample products (IWRAM
  0x080EB358, not decompiled): each step truncates, so the ratio to full depends on the
  effect's own velocity and envelope, not on the volume alone. The extractor therefore
  measures it: each positioned effect is started at x volume - 0x80 and 0x170 - volume
  for volumes 0x10..0x70 (pan / volume from 0x080E7C80 / 0x080E7CDC called in Unicorn),
  and the least-squares gain per speaker against the full-volume rendering at that pan is
  stored (`SoundAsset::gains`, 0x4000 = 1); `gain` interpolates between them (0 at volume
  0, 1 at 0x80). Checked between the knots (0x08 / 0x28 / 0x48 / 0x68, both sides, all
  96): loudness median 0.99, 90th percentile 1.07, worst 1.75 (linear: 1.02 / 1.26 /
  6.4); what remains is the per-sample rounding, largest at volume 0x08.
* The effects are the ids the game passes to 0x080E7D54 (0x0B-0x90; 0x08308564[id] bits
  16-23 the slot: 0 also holds the music, 1-2 jingles, 3-9 effects). Most use the PSG:
  the extractor now synthesizes it (`sma4-extract/src/psg.rs`) from the registers after
  each driver frame (0x080E9070 writes them once a frame): the squares 131072 / (2048 - n)
  Hz with duty, envelope (n / 64 s steps), length ((64 - n) / 256 s) and channel 1's sweep
  (n / 128 s); the wave channel 2097152 / (2048 - n) samples a second over the 32 nibbles
  of wave RAM (as last written), 100 / 50 / 25 / 75 %; the noise 524288 / r / 2^(s+1) Hz
  with the 15- or 7-bit LFSR; SOUNDCNT_L / _H mix them (PSG 50 %) with the PCM (100 %, a
  sample counting 4 in the 10-bit DAC). The emulator keeps IO as plain memory, so the
  trigger bits (bit 15) are cleared after each frame to see the next write. Checked: the
  jump (0x49) recorded in mGBA (the difference between a run with and without the jump,
  `drv` with an `arec` command dumping the blip output): the same rising sweep
  (639 -> 879 Hz) and envelope as the rendering.
* The call sites (`sma4-core/src/sound.rs` lists each with its routine): the player's
  (jump 0x49, frog hop 0x42, swim 0x47, tail 0x4D, power-ups 0x4E + 0x40 / 0x38 kept /
  0x4B puff / 0x3A star, hurt 0x3E + 0x4C, a suit lost 0x4F, death 0x3D, pipe 0x4C, door
  0x62, out of the water 0x41, fireball 0x59), the level's (coin 0x5F, bump 0x60, item out
  0x2D, brick 0x5D, stomp 0x7E, kick / knock-out / star puff 0x7F, P-switch 0x67, 1-up 0x20, the 100th
  coin 0x20 + 0x37, hurry 0x23 at 100, course clear 0x3B + 0x5E, three cards 0x21, the
  goal's coins 0x12 / 0x5F), the map's (move 0x45, blocked 0x60, enter 0x3F + 0x0C, panel
  0x1E, cursor 0x45, refused 0x1A, the items' 0x0813ACD0[item], Mario carried back 0x4D,
  walkers 0x7D, stars 0x22, the airship 0x17, a puff / card flip 0x4B), text letters 0x1B,
  the title's (confirm 0x21, back 0x0E, cursor 0x45, buzzer 0x1A), the game-over menu's
  (window 0x10, cursor 0x45, choice 0x5F), the save prompt's (0x10, 0x0F / 0x0E, 0x45),
  the spade game's (ticking 0x26, a row stopping 0x1C, a prize 0x36), the Toad House's
  (0x1C, 0x11), the fortress's (Podoboo 0x8E, Boom Boom's block 0x57 / burst 0x5A, the
  chest 0x6D / 0x6E + 0x6F / 0x1D, the clock tally's end 0x1F, the crusher's thud 0x6B),
  Larry's (spin 0x8C every 10 frames, thud 0x6B, ring 0x4B, flying off 0x17), the wand's
  0x58, the Bros' throw 0x8D and the boomerang's whirr 0x8C. The Luigi-only flight flap
  0x48 (0x080981C4 with 0x03002D77 set) is not used.

## Grab block (object 0x5C)
* Pulled out (0x0809E40C's probe loop, probes 3..0 from 0x08172D77: index 0x26 small or
  crouching, 6 big, + 0x10 moving up, + 8 to the left (0x080A1D78: speed < 0, or standing
  still on even frames); (dy, dx) probe 0 (32, 4), 1 (32, 11), 2 (27, 13 / 14; 2 / 1 to the
  left), feet replaced by the head (16 / 6, 8) moving up): 0x0809A450 with the probed tile
  0x32, B pressed (0x03003AEC bit 1), nothing carried (+0x4F), probe != 3 and no tile
  change pending -> 0x0809A63C (nothing in 0x03007848 + 0xC91, no +0x50 / +0x52 / +0x3B):
  a free slot of 4..0 gets type 0x5C, state 4 (carried), +0x34 = 0x80, at the player's x
  -/+ 0xB px (by +0x60) and y + 0xE (small) / 0xD px; the cell takes tile change 2.
  0x08050428: a Buster Beetle's throw makes one in state 5 (+0x34 0xFF).
* Carried (0x08043F0C -> 0x08044720 for 0x5C): +0x34 is counted down by the object loop;
  at 0 state 8 (puff, +0x23 = 0x1F, 0x08044460) and the player lets go; below 0x60 +0x2C =
  life >> 1 (>> 2 below 0x30, >> 3 below 0x10) - its draw use is not decoded (OAM tiles
  0xCA / 0xCB, 0x08043060 / 0x08042D98). Thrown by 0x080436A0 like a shell (no
  0x08043630 test), then 0x080435CC: a wall right away breaks it too.
* Sliding: 0x08042FF0 bumps the wall's cell (0x08042EF8), sound 0x60, and for 0x5C state 6
  (0x08042EB4) instead of turning. State 6 of 0x5C (0x0816A89D[0x5C] & 0xF = 9 ->
  0x08044480 -> 0x08044AB4 -> 0x08168AB8[0x5C] = 0x08052034): the slot is emptied and, on
  the screen (+0x1B | +0x14 = 0), 0x080518A8 plays sound 0x5D and makes four projectiles
  0x13 (0x080517F8: dy 0x0816E4E7, vy 0x0816E4EC, vx 0x0816E4F1).
* Never in World 1: no metatile 0x32 in any of its 22 levels, no Buster Beetle.
* Port (`enemies::GRAB_BLOCK`, `Enemy::grab_block`, `Game::try_grab_block` /
  `shatter_grab_blocks`), from the decompile, with tests (pull-out, puff, wall break, a
  cannonball against it). Drawn with the level's metatile 0x32; its four pieces are drawn
  as a brick's (projectile 0x13 itself is not ported).

## Pile Driver Micro-Goomba (type 0x6B, World 2-1: level 0x189, list 0xC5)
* World 2-1 is map node (row 5, col 4) of World 2: level 0x189 (junction 0x18A), list 0xC5,
  with nine 0x6B, three Fire Snakes 0x59 (not ported), a red Koopa 0x6D, Goombas 0x72 and
  two Piranha Plants 0xA0. (0x18B, list 0xC6, is the unnumbered desert level.)
* Init 0x0804381C is an empty routine: speeds 0. Main 0x08051A08 (type table 0x08168AB8):
  state 2 and objects not paused (0x03007848 + 0xBD1): 0x0804A1C0 (off-screen removal);
  +0x3A == 0: with +0x23 == 0 and 0x08049F48's pixel difference ((player x - x) >> 8, low
  byte 0x03003AE3) + 0x30 < 0x60, +0x3A = 0x28; else +0x3A - 1, and at 0: speed byte +0x12 =
  0xA0, +0x23 = 0x70, +0x10 = 0x0816E4F6[side] (0x10 player right / 0xF0 left). Then
  0x08049DE0 (x) and 0x08049E80 (y) by the old speeds, then its own gravity: v < 0x70 ->
  v + |v| >> 4 + 1 (v < 0) or v + v >> 2 + 1, else 0x70. Probes 0x08045DF4 (+0x13): bit 3
  (ceiling) -> speed 1; bit 2 (floor) -> sound 0x6B at its screen x if speed > 0x1F,
  0x08045384 (snap, speed 0) and +0x10 = 0; bits 0-1 (wall) -> 0x0804A028. Draw 0x08051904.
  Paused: draw only. Any other state: 0x080518F8 -> 0x080518A8(obj, 4): sound 0x5D, state 0,
  four pieces 0x080517F8 (projectile 0x13, like the grab block).
* Tables: 0x0816A2BB[0x6B] = 9 (probe class 8, bit 0: a stomp knocks it out with sound 0x7F,
  state 6), 0x0816A89D = 9, 0x0816A516 = 0x020C (box 0x08169F44[0x0C] = dx 1, w 14, dy -2,
  h 13; bit 0x200: fireballs burst), 0x0816A770 = 0x20 (palette 0).
* Draw (run in Unicorn on 2-1's OBJ VRAM): the brick is two 8x16 OBJs side by side, tiles
  0xC6 / 0xC7 (0x0816B4A0[0x6B], frame 0, via 0x0804821C), palette 0, priority 1, 1 px
  below the object. While +0x3A != 0 or rising, both are raised by 0x0816E4F8[+0x3A >> 3]
  (1 0 2 4 5 2) / 0x0816E4F8[2], and an 8x8 OBJ after them (behind) shows the Micro-Goomba:
  tile 0x16F, palette 1, at (x + 4, y + 7), h-flipped while 0x03003CF6 bit 4 is set.
* Checked in Unicorn: each of 2-1's nine 0x6B run by the ROM's main next to `Enemy::step`
  for 700 frames with the player passing by: x, y (subpixels), both speed bytes and +0x3A equal on every frame.
* Port: `enemies::PILE_DRIVER`, `Enemy::step_pile_driver`, `Enemy::pile_driver_sprites`
  (drawn through `Game::obj_sprites` from the level's OBJ bank); knocked out it becomes
  `shattered` the next frame and `Game::shatter_grab_blocks` breaks it.

## Green Cheep Cheep (type 0x77, World 2-2: level 0x5B, list 0x6B)
* World 2-2 is map node (row 1, col 8) of World 2 (the "2" panel): level 0x5B (tileset 3,
  slopes, pools; goal room 0x192), list 0x6B: the coin quota 0x1A8, 0xCD, a Goomba 0x72,
  0xA4, 0xA6, 0x26 (a lift, see "Right-moving lift"), five 0x77 (cols 56, 72, 85, 95,
  103) and three 0x80 (see "Flying green Paratroopa"). 0x190 has one 0x77.
* Init 0x080533C4: +0x32 + 1 (it starts in the water), speed +0x10 = 0x0816E56A[side] (8
  with the player right, -8 left; side from 0x08049F48), +0x1C = 0, turn points +0x41 =
  pixel x low byte + 0x30, +0x42 = - 0x70.
* Main 0x0805455C, state 2: palette (0x08049CE8); objects not paused (+0xBD1): +0x3A + 1;
  when 0x03003AE8 & 7 == 0, speed byte +0x12 += 0x0816E5CE[+0x3B & 1] (1, -1) and at
  0x0816E5D0[+0x3B & 1] (4, -4) +0x3B + 1. x, y by the speeds (0x08049DE0, 0x08049E80).
  With +0x1C == 0: pixel x low byte at +0x41 or +0x42 -> 0x08054540 (speed negated,
  0x0804A01C flips +0x1A bit 6, x moved twice: two steps back); otherwise the probe
  0x08045E00 (0x08045ABC class 6) and +0x13 bits 0-1 -> 0x08054540. Then 0x080493AC
  (contact), 0x0804A1A8 (off screen), 0x08048198, draw 0x080544B8. Other states: draw only
  (+0x17 = 5 if +0x1C); the object loop moves the knocked-out body.
* The probe 0x08045ABC (also the Goomba's): wall point 0x0816A2BB[type] & 0xF8 | 4 (+2
  moving right), with slopes and last frame's floor bit (0x03007848 + 0xBE7) 0x68 instead;
  falling, the floor only sets +0x13 bit 2, the slope follow +0x33 and 0xBD9 (the landing
  snap is each main's own: 0x080453E8 / the slope branch never move y); with no floor,
  0x0804545C moves y down by +0x33 once. Rising (speed < 0) it takes the ceiling branch: no
  floor bit, no follow. The water flag (0x08046358 -> 0x080462A0, +0x32) as for any object.
* Tables: 0x0816A2BB[0x77] = 9 (class 8), 0x0816A516 = 0x1001 (box 1, the Goomba's; bit
  0x1000: it only hurts; no 0x200: fire knocks it out), 0x0816A770 = 2 (palette 2).
* Draw 0x080544B8 (Unicorn, level 0x5B): +0x17 = (+0x3A >> 3) & 1 (+3 with +0x1C); 0x0804A204
  sets +0x1A bit 6 from the speed's sign; two 8x16 OBJs at (x, y + 1) and (x + 8, y + 1),
  priority 1, palette 2: facing left head 0x143 then tail 0x144 / 0x145 by the frame,
  facing right both h-flipped and swapped. Knocked out: the same, v-flipped.
* Checked in Unicorn: the five 0x77 of 2-2 and the one of 0x190, the ROM's init and main
  next to `Enemy::step` for 1500 frames each with the player at four places: x, y with
  subpixels and both speeds equal on every frame (the harness must set 0x03003CF1, or the
  water flag reads dry and the first frame's splash zeroes the speed).
* Port: `enemies::GREEN_CHEEP`, `Enemy::step_green_cheep`, `Enemy::floor_bit`,
  `Enemy::green_cheep_sprites` (through `Game::obj_sprites` from the level's OBJ bank).

## Fire Snake (type 0x59, World 2-1 and 2-3: levels 0x189, 0x18D)
* World 2-3 is map node (row 3, col 12) of World 2 (the "3" panel): level 0x18D (tileset 9,
  no slopes; goal room 0x193), list 0xC7: four 0x59 (cols 15, 41, 41, 71), red Koopas 0x6C
  / 0x6D, five Pile Drivers 0x6B, camera bands 0xE0 / 0xE1 and 0xF4. 2-1 (0x189) has three
  0x59 (cols 71, 93, 131).
* Init 0x0807037C: 0x0806FBEC takes a free trail slot (0x03007848 + 0xBDA..0xBDD, number in
  +0x3D; none free: the object is deleted, 0x08049D14), stores the screen position in
  +0x0C / +0x0E (0x0804A038) and fills the slot's 32 trail entries (x 0x02003620, y
  0x02003760, 0x40 bytes a slot) with it; speed +0x10 = 0, +0x35 = 4 (sparks).
* Main 0x080706E0: i = (0x03003CF6 >> 1) & 3: +0x1A = 0x0816F550[i] (0 0 0x40 0x40, the
  flip), +0x17 = 0x0816F554[i] (0 1 0 1, the frame). The probe 0x08045E00 (0x08045ABC
  class 6) at the old position. 0x080702DC: +0x1C == 0 -> 0x08070218 (state 2: contact
  0x08049474: on tile 0xF3 (0xBDF) it is knocked out, else 0x080493AC; other states: +0x1C
  = 1, speeds 0); +0x1C != 0 -> a script 0x080EB34C(0x0816F52C[+0x1C]) (not ported). Not
  paused: 0x080705FC, 0x0804A1C0 (off screen), the trail 0x08070134; paused: draw only.
* 0x080705FC: +0x23 == 0: x, y by the speeds, speed byte y + 1 below 0x18; with the floor
  bit: in 0x189 (0x03003B08) at y >= 0x190 +0x34 = 0; +0x34 == 0 -> +0x23 = 0x15, snap
  0x08045384 (y to its tile + 0xBD9, speed 0). +0x23 == 1: speed byte y = 0x0816F558[r & 1]
  (0xE8 / 0xDC; r = 0x03003879[slot]); unless the player is above (0x08049FDC) +0x34 =
  0x0816F55A[r & 7] (0x50 0x70 0 0x70 0x50 0 0 0); +0x10 = 0x0816F54E[side] (8 / -8).
* The object loop 0x08044AF0 counts down +0x23..+0x28 (0x08044ACC) and, for slots below
  0xF with +0x31 < 0xFE, +0x2A (u16), +0x2E and +0x34 (from 0x60 up only every frame in
  state 2, every 2nd / 4th frame in other states / state 4). So +0x34 is a drop-through
  time: landing while it runs, the snake falls on through the floor.
* Floor (0x08045ABC, no slopes, falling only): the feet probe (x + 8, y + 16) on a tile at
  least top-solid, then 0x080453E8: floor bit if y & 15 < the main's parameter (6 here),
  0x03003D07 or +0x40. 0xBD9 stays 0 without slopes.
* Trail 0x08070134: entry 0 = head screen position + this frame's scroll (0x03003877 x,
  0x03003876 y), then entries 30..0 move up one, minus the scroll: entry k = the head k - 1
  frames ago, in this frame's screen coordinates.
* Sparks 0x0806FDC8 (after the head's OAM entries): for n = +0x35 down to 1 the entry
  (+0x3D >> 4 | slot << 5) + 7 + 8 (4 - n): entries 7, 15, 23, 31; on screen when x + 0x10 <
  0x100 and y + 0x10 < 0xB0: an 8x16 OBJ at (entry x + 4, entry y), tile 0x94 (type 0x4F..
  0x59; 0x117 / 0x118 for types >= 0x5A, 0x96 for 0x4F, 0x95 below), palette 5, priority 1,
  the head's flips; then 0x0806FD98 -> 0x0806FD64 when (n + 0x03003AE8) is even:
  0x0806FCD8 hurts (0x0806FCA4) unless the star runs (+0x3D) if the spark's y < 0xC3, (y -
  (player +0x18 - 8) - 0x0816F520[b]) < 0x0816F522[b] (b = big and not crouching: 0x12 /
  0x0E small, 4 / 0x18 big) and (x + 4 - player +0x14) < 0x10.
* Head (Unicorn, 0x18D): two 8x16 OBJs at (x, y + 1), (x + 8, y + 1), tiles 0xD0 0xD1
  (frame 0) / 0xD2 0xD3 (frame 1), swapped when flipped; priority 1; palette
  0x0816A770[0x59] & 7 = 5.
* Tables: 0x0816A2BB[0x59] = 9, 0x0816A516 = 0x1201 (box 1; fire-proof; only hurts).
* Checked in Unicorn: 2-3's four and 2-1's three 0x59, the ROM's init and main next to
  `Enemy::step` for 1500 frames each with the player at four places (random byte fed to
  both): x, y with subpixels and both speeds equal on every frame; the sparks' OAM
  positions equal the port's trail. (A snake that walks off the level's left edge and
  falls below it differs; the game removes it long before.)
* Port: `enemies::FIRE_SNAKE`, `Enemy::step_fire_snake`, `trail` (world px instead of the
  screen-relative buffer), `snake_sparks`, `spark_hits`, `fire_snake_sprites`. Not ported:
  the 4-slot limit, the 0xF3 knock-out, the knocked-out script (it falls like any enemy).

## Chain Chomp (type 0x89, World 2-5: level 0x18B)
* World 2-5 is map node 40 of World 2 (the "5" panel, map row 7, col 16): level 0x18B
  (tileset 9, 160x27; junction 0x18C), list 0xC6: four 0x89 (cols 9, 25, 52, 154, all row
  25, each on a wood block), six red Koopas 0x6D, four Goombas 0x72, goal 0x41. Its dark
  sand gaps (cols 41-44) are plain pits (metatile 0x80): in mGBA Mario falls in and stops
  at y 488 as in the port. No quicksand here.
* Init 0x08070B4C: the four links' x / y pixels live in the object block at 0xCD4, 0xCF2,
  0xD10, 0xD2E / 0xD4C, 0xD6A, 0xD88, 0xDA6 (+ slot * 2), all starting at the spawn pixel;
  +0x4A = x (the post), +0x46 / +0x48 = x -/+ 0x2C, +0x45 = y low byte, +0x35:+0x43 = y -
  0x38. +0x1A stays 0 (facing left).
* Main 0x08071600: draw 0x08071050 first (so last frame's state), then unless paused
  (0xBD1): contact 0x080493AC, off-screen 0x0804A1A8, facing from vx 0x0804A204, +0x3C + 1,
  +0x3B + 1, +0x17 = +0x3B >> 3 & 1, then phase 0x0816F590[+0x3A] (registered with
  `--ptr-tables 0816f590 3`):
  * 0 (0x080710F8) when +0x23 = 0: d = |player x - x| low byte (0x08049F48 -> 0x03003AE3);
    i = d >> 4 if d < 0x40, else random & 3; +0x3E = i; vy = 0x0816F584[i] (E0 C0 D0 B0),
    vx = 0x0816F588[i] (50 30 40 20) toward the player; +0x23 = 0x28; phase 1; +0x1C + 1,
    and at 0x32 0x08070BF8 frees it (type 0x4F; not ported).
  * 1 (0x08071340): while +0x23 runs and x in [+0x46, +0x48) and y below +0x35:+0x43:
    move 0x08070CC0; then 0x0807120C (+0x3B + 2; the links evenly spaced between it and
    the post: (post - x) / 4 and (post y - y) / 5 by 0x080711B0, truncated). Time up: +0x23
    = random & 0x3F | 0x20, phase 2, vy 0, vx 8 toward the post.
  * 2 (0x080713F0): near = (d + 0x60) & 0xFF < 0xC0: +0x3B + 1, and if +0x23 = 0 back to
    phase 0 (+0x3F = 0). Otherwise move, vy + 3; after the first landing (+0x3F) each
    link's y + 2 while below the post's y low byte. Landing (post y <= y low byte): snap
    0x08045384, vy 0, a landing faster than 0x27 bounces (vy 0xE8, +0x3C = 0); +0x3E = 0
    near / 3 far; unless +0x3C & 0x0816F58C[near] (1F / 0F), vx = 0x0816F58E[near] (10 /
    20) toward the post; random & 0xD5 == 0 stops it; at the box's edge (by +0x1A) it is
    turned back and moved once more.
* Move 0x08070CC0: y by vy, x by vx (0x08049E80 / 0x08049DE0, the pixel steps in 0xBD2);
  link k follows by the same step while it is more than 0x0816F580[+0x3E] (0C 0A 0A 08) px
  behind the one ahead in x (moving left: ahead <= link - gap), 0x0816F57C (03 0D 08 0D)
  in y; the first that does not stops the rest.
* Draw: head by 0x080484D4 (two 8x16 at (x, y + 1), tiles 0x90 0x91 / 0x92 0x93 by +0x17,
  swapped and h-flipped facing right, palette 5, priority 1); links 0x08070F60 while (y -
  camera + 0x40) < 0x100: each an 8x16 at (link + 4), tile 0x96, priority 1, palette 5,
  or (0x03003CF6 >> 1) & 3 from 0x2F lunges on, the post's link first (in front).
* Tables: 0x0816A2BB[0x89] = 9, 0x0816A516 = 0x1201 (box 1; fire-proof; only hurts),
  0x0816A770 = 5.
* Checked in Unicorn: all four of 2-5's 0x89, the ROM's init and main next to
  `Enemy::step` for 3000 frames each with the player at four paths (random byte fed to
  both): x, y with subpixels, speeds, +0x23, phase, the four links, and the six OAM entries
  equal on every frame.
* Port: `enemies::CHAIN_CHOMP`, `Chomp` (`Enemy::chain`), `step_chain_chomp`,
  `chomp_set_up` / `chomp_lunge` / `chomp_bounce` / `chomp_move`, `chain_chomp_sprites`.
  Not ported: breaking loose after 0x32 lunges (type 0x4F).

## Thwomp (type 0x8A, World 2's fortress: level 0x18E)
* Eight in 0x18E's list: cols 31 / 61 (row 0x11, alcoves over the lower route), 96 / 118
  (row 1), 122 (row 2), 126 / 134 (row 3) over the upper route. All ground-only.
* Init 0x0806E7F0: +0x3B = y's low byte (+9), x + 0x400 (4 px right of its column).
* Main 0x0806E8F0: draw 0x0806E6E4 first (last frame's place), then unless paused (0xBD1)
  and in state 2: off-screen 0x0804A1C0, contact 0x080493AC, phase 0x0816F458[+0x3A & 3]
  (registered with `--ptr-tables 0816f458 3`). The object loop 0x08044958 counts +0x23..
  +0x28 down and sets the off-screen masks before the main.
  * 0 (0x0806E804): if 0x08049D00 (+0x1B | +0x14) is 0 and the player's x (after his move,
    0x08049F48) less x, >> 8, low byte, + 0x24 is below 0x50 (dx in -0x24..0x2B): phase 1,
    speed byte +0x12 = 0.
  * 1 (0x0806E848): y += speed (0x08049E80), speed + 4 while below 0x70, probes 0x08045DF4
    (class 0x0816A2BB[0x8A] & 0xF8 = 0x10: feet (dy 0x20, dx 8)). Landed (+0x13 bit 2):
    0x08045384 snaps y to the tile (& ~0xFFF), speed 0; 0x03007820 + 0x0B = 0x18 (shake),
    sound 0x6B, rumble 0x080AAA64(0x20) if the player is on the floor (+0x8C bit 0), +0x24
    = 0x0C (dust), +0x23 = 0x40, phase 2.
  * 2 (0x0806E8C0): when +0x23 is 0: y's low byte = +0x3B -> phase 0; else speed 0xF0 and
    y += it (1 px up).
* Off-screen masks (0x08044958 -> 0x08048200 / 0x08048198, 0x0816A18E[0x8A] = 0x54):
  +0x14 (0x08048138, count (0x54 & 0x70) >> 4 = 5): bit 0x08169618[k] (80 40 20 10 08 04)
  for each k in 0..=5 whose x + 0x08169616[k] (0, 8, .., 0x28) - camera x (0x03003750),
  as u16, exceeds 0xEF; +0x1B (0x080481B4, count (0x54 & 0x0C) >> 2 = 1): y - 0x03003CE0
  + 0x20, + 0x10 per k in 0..=1, as u16 above 0xEF. mGBA: +0x14 = 0 at screen x 199, 4 at
  200, 0xFC past 240. The camera is the one already moved this frame.
* Draw: 0x08047340 two rows, each a 16x16 and (0x0806E6E4's fix-up) an h-flipped 8x16 of
  the same tile 16 px right: tiles 0xDA (top) / 0xDE (bottom), at screen (x, y + 1) and
  (x, y + 0x11), palette 5 (0x0816A770), priority 1; read from mGBA's OAM at rest. Dust
  0x0806E5FC while +0x24: two 16x16 at screen (x - 9, y + 0x18) and (x + 0x11, y + 0x18),
  OAM slot 0x0C or 0x0E (0x08088E88, whichever is free; in front of the body), tile
  0x0816F44C[min(+0x24, 0x0B) >> 2] (0x14, 0x216, 0x218), h-flip 0x0816F452 / 0x0816F455
  (left 1 1 0, right 0 0 0), palette 0, priority 1.
* Tables: 0x0816A516[0x8A] = 0x1234 (box 0x34 = (x + 4, 0x11 wide, y + 4, 0x13 high);
  bit 0x1000 only hurts; 0x200 fire-proof; no 0x400, so a hammer knocks it out),
  0x0816A3E8 = 0x85 (bit 7: the tail does nothing), 0x0816A2BB = 0x11, 0x0816AAF7 = 4.
* Checked in mGBA (0x18E from its node, the other objects removed each frame and the
  player's +0x3C held so he survives): six of the eight Thwomps (cols 31, 61, 118, 122,
  126, 134), 1,640 frames, replayed through `Enemy::step` with the recorded player and
  camera: x, y, speed, phase, +0x23 and +0x24 equal on every frame. Col 96 did not spawn
  after the teleport. A drop from row 0x11: 29 frames to the floor (y 0x11000 to 0x17000),
  rest 0x40, 0x60 frames up, phase 0 on the 160th frame after the landing.
* Port: `enemies::THWOMP`, `Thwomp` (`Enemy::thwomp`), `step_thwomp`, `thwomp_on_screen`,
  `thwomp_sprites`; the game sets the shake (`THWOMP_SHAKE`) and sound 0x6B on its `thud`.
  Not ported: the rumble.

## Boo (type 0x2F, World 2's fortress: levels 0x18E / 0x18F)
* Four: 0x18E cols 66 (row 0x12) and 109 (row 1); 0x18F cols 12 and 30 (row 0x12). Init
  0x0804381C does nothing (speed 0, +0x1A 0: facing left). Main 0x0804FC28 is shared with
  type 0x12A, which scales the speed targets by +0x1C (0x0816E415[side] * +0x1C) and only
  speeds up its y every other frame when the sign flips (not ported: no level here has it).
* 0x0804F354 first, every frame: 0x0804A3AC sets 0x03003AE3 = 0x40 when (x - player x) >> 8
  < 1 (the Boo at or left of him, subpixels included); if that equals the player's facing
  bit (+0x60 & 0x40) he looks away and +0x3A stays, else it is 0; then +0x3A + 1 while
  below 0x14. It moves when the old +0x3A was 0x14 or more (so 0x13 frames after he turns,
  +0x3A being 1 while faced) and its pixel x differs from his.
* Not moving: +0x10 = +0x12 = +0x17 = 0. Moving (unless objects are paused, +0xBD1): side =
  0x08049F48 (1 when the player is left); +0x10 heads for 0x0816E40F[side] (0x0B / 0xF5) by
  0x0816E411[side] (1 / 0xFF); +0x1A = 0x0816E413[side] (0x40 / 0); y: 0x0804A3D8, ((y -
  player y) >> 10) as a byte, - 4, not negative (16 px or more below him) picks index 1
  (up), else 0 (down); +0x12 heads the same way. Then x += speed (0x08049DE0), y += speed
  (0x08049EA0, capped at 0x40 falling). When +0x17 was 0: sound 0x8B at its screen x. +0x17
  = 1.
* Then the contact 0x08048AC4 -> 0x08048960(param 0): with the star knocked out
  (0x080488E4); else 0x08048B18 calls 0x081698C8[0x2F] = 0x08048AD4 -> 0x0804A5F4: hurts.
  No stomp, no slide case. The box is +0x0C / +0x0E (last frame's draw) + 0x08169F44[1].
  Off-screen 0x0804A1C0 (param 0: camera + 0x120 / - 0x40; mGBA: freed past + 0x120).
* Draw (0x08047400 -> 0x0804705C -> 0x08046C04, then 0x08046C50 -> 0x08046970 and
  0x08046C04 again): attributes 0x2A (0x6A with +0x1A set, 0xAA in state 6: v-flip),
  palette 5, priority 1; tile 0xD4 still (0x08046AD0, the body only) or 0xD6 moving
  (0x08046B2C: the body, then tile 0x98 at the trail points +0x46 / +0x4A unless +0x4E is 2
  or 5 and +0x48 / +0x4C unless it is 1 or 3), all 16x16 through 0x080469CC (shown while
  screen x + 0x10 < 0x100 and screen y + 0x10 < 0xB0; OBJ y = screen y + 1, from camera
  0x03003750 / 0x03003754). 0x08046970 between the two draws: when +0x4E - 1 (signed) < 1,
  the older point takes the newer and the newer the pixel position, +0x4E = 5; else +0x4E
  - 1. So each frame has two bodies and up to four trail pieces.
* Tables: 0x0816A516[0x2F] = 0x201 (box 1; fire-proof, no 0x400: a hammer knocks it out),
  0x0816A3E8 = 0x81 (bit 7: the tail does nothing), 0x0816A2BB = 8, 0x0816AAF7 = 0x0C.
* Checked in mGBA (0x18E, the col-66 Boo, `target/mgba/boo66.state`; other objects removed
  and the player's +0x3C held): 820 frames of turning, waiting, jumping and being caught up
  with, replayed through `Enemy::step` with the recorded player: x, y with subpixels, both
  speeds, +0x17, +0x1A, +0x3A and the OAM entries (bodies and trail) equal on every frame.
  Replay alignment: the ROM's row k + 1 player for step k, compared to row k + 1.
* Paused (0xBD1, e.g. in a pipe): 0x0804F354 still counts, so a Boo sets off the moment Mario
  comes out of a pipe looking away (`Enemy::pause`; mGBA, 0x18E's transit pipe).
* In 0x18F list entries' y is absolute: a Boo spawned while the ceiling is 3 px down sits 3 px
  lower against the floor (mGBA, col 30).
* Port: `enemies::BOO`, `Boo` (`Enemy::boo`), `step_boo`, `boo_sprites`; the game plays
  0x8B on `boo.started`.

## The sun's desert (level 0x59, World 2 map node 32)
* Not a numbered level: the sand-square panel at map row 3, col 16 (node 32: y 0x40, x
  0x100, tileset 3, list 0x69). 224x27, class 2 (0x08172BCC[3]), slopes. Its list: Angry Sun
  0xAF (col 2, row 17), Venus 0xA4 x3, red Paratroopa 0x6F, Koopa 0x6C, Paratroopas 0x6E x2,
  whirlwind 0x5D (col 81, row 18), goal 0x41. Entered in mGBA through the fortress node with
  0x59 / list 0x69 / tileset 3 poked in (the graphics load right).

### Quicksand (0x0809E230)
* Run last in 0x0809B598's tile handlers, for classes 2 and 13 (0x03003CF1). The four
  collision probes 0x03007820 + 0x0E..0x11 (filled by 0x0809B8E4 from 0x08172E7B[0x08172E6B[
  +0x93 & 0xF] (+0x40 small)]: frame + (4, 0x20), (0xB, 0x20), (1, 0x1B), (1, 0x0E big /
  0x14 small)) are tested for ids 0x49 / 0x4A (id + 0xB7 < 2).
* Rising (+0x1D < 0): any probe in it sets +0x58 only. Otherwise, any in it: +0x28 (slide)
  and +0x48 (crouch) = 0, +0x57 = (+0x57, or the y pixel's low byte when 0) & 0xF0, +0x58 =
  1; A pressed (0x03003AEC bit 0): sound 0x49 and speed 0xE0, or 0xD0 when y - +0x57 < 3;
  else +0x57 + 1 and speed 6. +0x7C / +0x7D = 0, +0x20 (flight) = 0 unless 0xFFFF; unless
  +0x8C bit 0 the speed across halves toward 0 (so walking in it does nothing: mGBA, Right
  held, speed 0). None in it while falling: +0x57 = 0.
* mGBA (0x59, x 0xEC..0xFB): landing at y 384 the speed is 6 at once, then y + 0x60 a
  frame; A: -0x20, -0x1B, ... -2, then 6 again; the probes read 0x49 below the level too:
  0x08099FB8 clamps a probe below +0xCA (0x1AF here) to it (0 if that id is top-solid-only).
* 0x080A6E0C draws the player at OBJ priority 2 (behind the level) while 0x03003D06, +0x57
  or +0x58 is set.
* Port: `Player::quicksand` (tested on the position before the port's move, which is the
  ROM's after its move), `in_quicksand` for the draw.

### Falling out (0x080952F0)
* The life ends when the player's screen y byte +0x18 (frame y - camera y) & 0xF8 = 0xD8
  (and +0x19 = 0, not in state 'R'): mGBA, 0x59's quicksand: frame y 485 with camera 269.
  The port used box y > level height + 32 (frame y 449 there); now `FALL_OUT_Y` = 0xD8 below
  the camera.

### Angry Sun (type 0xAF; init 0x08055F68, main 0x080564BC)
* Init: x - 0xC00 (12 px). Tables 0x0816A2BB = 0x0C, 0x0816A516 = 0x1213 (box 0x13 = (4,
  0x14, 6, 0x12); fire-proof; only hurts), 0x0816A770 = 1.
* Main, state 2: off-screen check 0x0804A1C0; contact 0x080493AC only once +0x35 != 0;
  unless paused (0xBD1): x += the camera's x step 0x03003877 << 8, draw 0x08055F78, +0x17
  = 1 while 0x03003AE8 & 0xC else 0, then phase 0x0816E63C[+0x35] (registered with
  `--ptr-tables 0816e63c 7`). Other states: +0x17 = 1, +0x31 = 0, draw.
* Phases: 0 (0x08056324) +0x17 = 0; x > 0x5AFFF -> 0x08056118 (phase 1, +0x3F = 1, +0x3E
  = 0, speeds 0 / 0xC0, +0x23 = 0x0816E636[random & 3] = 40 60 80 A0). 1 / 4 (0x08056344 /
  0x08056438): circle 0x080562A0 (move; each speed: if it equals 0x0816E632[turn & 1]
  (+0x40 / -0x40) the turn count + 1 and step 0x0816E62E[bit + 1], else [bit]: 08 F8 08);
  +0x23 = 0: next, speeds y 0x4E, x 0x13 / 0xED, +0x23 = 0x10. 2 / 5 (0x08056374): +0x23 =
  0: next, +0x23 = 0x20, +0x1E = 0. 3 / 6 (0x0805639C / 0x08056468): move, swoop 0x08056174
  (mirrored for 6); y's pixel low byte < 0x10: y = (y & ~0xFFFF) | 0x1000, x = camera x +
  0xB7 (phase 4, +0x3E = +0x3F = 1, speeds 0 / 0xC0, new wait) / + 0x14 (0x08056118).
* Swoop 0x08056174: speed y + 0x2E outside 0..0x5B: y - 2, x 0x0F. Else +0x1E from the
  player's speed (+0x1C in -8..7: 1, < 1: 3, else 2); 1: y - 1 (only on odd frames within
  -8..7, x 0x15), x 0x13; 2 / 3: "with" = speed y <= 0 (2) / > 0 (3), flipped while speed x
  < 0; within -8..7: y - 1 on odd frames, x 0x19 / 0x11, else y - 1, x 0x1B / 0x0B.
* Draw 0x08055F78: on screen while (sx + 0x20) <= 0x10F and (sy + 0x20) < 0xC0: one 32x32
  OBJ at (sx, sy), tile 0x0816E63A[+0x17] (0x9C / 0x98), palette 1, priority 2 while +0x35
  = 0 else 1; knocked out (state 6) a 16x16 tile 0xB9 (v-flipped) at (+8, +8) first.
* Checked in Unicorn: init and main next to `Enemy::step` for 6000 frames with camera steps
  1, 2, 3 and -1 and the player's speed cycling (random byte fed to both): x, y with
  subpixels, speeds, +0x23, +0x35, +0x17 and the OAM entry equal on every frame.
* Port: `enemies::ANGRY_SUN`, `Sun` (`Enemy::sun`), `step_angry_sun`, `sun_circle`,
  `sun_swoop`, `angry_sun_sprites`; `Enemy::camera` set by the game each frame.

### Whirlwind (type 0x5D; init 0x0806084C, main 0x08060870)
* Tables: 0x0816A2BB = 9, 0x0816A516 = 0x0501, 0x0816A770 = 2. No contact: nothing touches,
  stomps, burns or knocks it (the port's `reachable`).
* Init: speed x 0x0816EA1C[player left of it (0x08049F48)] = 8 / -8, life +0x3B = 0xA5.
* Main (not paused): move across (0x08049DE0); life 0: removed (0x08049D4C), and
  0x030038C5 back to 0xFF if it held the player. Else life - 1 on even frames; spin speed
  +0x52 = 3 under 0x40 left, else 0x0816EA9E[frame >> 4 & 7] (09 09 09 08 07 06 07 08);
  angle +0x50 += it.
* Pieces (0x08060B2C, i = 7..0): angle += 0x0816EAC8[i] (38 30 28 20 18 10 08 00); k = angle
  & 0xF, mirrored (~k) in the odd quarters for x, in the even ones for y; x offset
  0x0816EA1E[i << 4 | k], y offset that >> 2 (0x0816EAA6[frame >> 3 & 1] = 1) or >> 3;
  quarter 1 / 2 negate x, 2 / 3 negate y. Draw (0x08060BDC): piece i shown when
  (frame & m) == (i & m), m = 0x0816EAD0[spin >> 1 & 7] (0F 03 01 0...); y = 0x0816EAD8[i]
  (12 px apart) + (frame & 0xF) + screen y + y offset (< 0xC0), x = screen x + x offset +
  0x0816EAE0[i + (frame >> 3 & 7)] (+ 8 < 0xF8); one 8x8 OBJ, tile 0x223, palette 1 when
  angle & 0x3F > 0x1F else 3, priority 1.
* Wind (unless the player dies +0x62 or is hidden +0x55; a Tanooki statue +0x52 is let go):
  only within -0x70..0x1F px of its top in y. Not holding: d = |player x - its x| (px);
  pull 0x03007820 + 10 = 0x0816EAB0[d >> 5] (18 10 0A 06 0...) toward it; d < 16 and 0x50
  px or more below its top: caught (+0x3C = 1, y - 2 px, +0x3D and speed y 0xE0, 0x030038C5
  = its slot); d < 16: speed y += 0x0816EAB8[(y byte - (top - 0x20)) >> 4] (10 04 F8 x6 FE
  FE). Holding: +9 = frame & 0x1F | 0x20 (0x0809869C then turns the player by the push),
  +0x3D steps 0x0816EAAC (4 / -4) toward 0x0816EAAA (0x40 / -0x40) by whether he is 16 px
  below its top or more, speed y = +0x3D, speed x 0, push 0x0816EAAE (-8 / 8) toward it.
  The push is added to the next move (0x080A35A0) and cleared (0x0809869C).
* 0x030038C5 stops the vertical scroll (0x0809869C calls 0x080992A6 only while 0xFF), but
  something sets it back to 0xFF the frame after the catch (mGBA), so it never shows.
* mGBA (0x59, small Mario standing at x 0x4A4 as it drifts over): caught at y 382 with
  speed -40 (0xE0 + 0xF8), then -36, -40 ... -64, swinging between 16 px above its top and
  48 px below, x pushed 1 px a frame (its 1/2 against his 1/2) until under it, then kept
  there; let go when its life runs out (330 frames).
* Checked in Unicorn: init and main next to `Enemy::step` for its whole life with the
  player at 3 sides x 3 heights: x, life, holding, the speeds and push it gives, and every
  OBJ piece equal on every frame. The swing in `Game` equals the mGBA trace (test
  `a_whirlwind_drifts_over_catches_and_swings_the_player_as_in_the_rom`); across, the port
  leads by its usual frame.
* Port: `enemies::WHIRLWIND`, `Whirl` (`Enemy::whirl`), `step_whirlwind`, `wind_blow`,
  `whirlwind_sprites`; `Player::blow` (the speeds it sets go to the next move as set, the
  push into it). The wind reads the player's current position: in a level the whirlwind
  spawns with the camera, which leads the ROM's by the player's frame. Removed off screen
  like Bullet Bills (`Enemy::leaves`): left behind it would still blow, as 0x08060870
  measures the distance in a byte (mGBA: gone 0x40 px left of the camera).

### Checked: a whole run of level 0x59 in mGBA
* The same input (Right + B, A in bursts, then A tapped every 6 frames) from the level's
  start in mGBA (state 420 frames after the load) and in the port (`Game::play` of the
  extracted level, 27 idle frames to match the frame counter's phase; the ROM's speed
  dither 0x03003CED poked to 0xD0 to match the port's): without the star both die to a
  Venus fireball at the same frame, x equal to the subpixel and y within 1 px all the way
  (stomps included); with the star poked every frame (+0x3D = 0xE0) both cross the
  quicksand, the sun and the whirlwind's pull and reach the goal at the same frame, x
  equal to the subpixel for all 1458 frames, y equal but for one frame: a jump off a
  slope (col 0xB0). The ROM's A arrives on the frame whose collision (rising) skips the
  slope follow; the port reaches that position a frame earlier, before the press, and
  follows the slope 2 px; from the next frame on both are equal. This is the accepted
  one-frame input lead (take-off off a slope), not a difference in the level.
* Two more inputs (walking with short hops; running with long jumps and stops), star
  on, until both sink out of the quicksand: x equal to the subpixel all the way, the
  life lost at the same frame, y off only on the frame of a jump off a slope.
* Found on the way and fixed: the start x; the stomp bounce (below); the whirlwind's
  removal and position; the side probes below the level's bottom read its last row
  (0x08099FB8), so the quicksand pit's sides stop a sunk player (they did not in the
  port: `wall_probe`).
* A stomp's bounce (0x08048B3C, speed 0xC0) is set after the player's move, so the ROM's
  next move is by -0x40 itself, then the update: `Player::object_speed` makes the port's
  next move use it and keeps it (before, each bounce ended 5/16 px lower).

### Checked: a clear of level 0x59 without the star, enemies and camera too
* Input found by a search in the port (beam over 15-frame chunks), 1328 frames to the
  goal, replayed in mGBA with the same sync plus the frame counter 0x03003AE8 (the port's
  `frame` at step N is the ROM's counter on frame N + 1; the state's needed 2 less) and
  the generator 0x03003878 (19 bytes poked from the port's after 26 idle frames). Logged
  every frame: the player, every object slot (type, x, y) and the camera 0x03003750.
* Result: both reach the goal on the same frame; x equal to the subpixel on every frame;
  every enemy's type and position equal on every frame (the last frame the ROM's goal
  card is an object, the port's is not an enemy); the camera equal on every frame; y off
  on 4 frames, each an A press taking off from a slope (the accepted one-frame lead).
  The three earlier inputs (no star) replayed the same way: equal up to the ROM's death,
  camera included.
* Fixed on the way (each found as the first difference of a run):
  * Contact for the Goomba-like types (0x0816A2BB[type] bit 1: 0x72, 0x6C, 0x6D, 0x70) goes
    0x080493AC -> 0x08049224: with the player on the ground (+0x35 = 0) only an object in
    the air (+0x13 bit 2 clear) and slower than +0x12 = 0x0A gets the stomp test; else it is
    a touch from the side (0x08048E8C). Running down a slope into a Koopa hurts.
  * Spawn frame: 0x0804B768 makes the object; its main first runs the next frame (x, y,
    timers as the list gives them; a whirlwind's life 0xA5, spin 0). `Enemy::fresh`.
  * Touch boxes (0x08048960 -> 0x08048718): screen bytes, the player's box 0x08169624
    [0x080485A4: +0x93 & 0xE (0 unless riding), | 1 big and not crouching, + 1 statue]
    = (4, 8, 0x11, 0xD) small, (3, 0xA, 5, 0x19) big (x, w, y, h from the frame); the
    object's 0x08169F44[+0x64 & 0x3F] (+0x64 = 0x0816A516[type]; 1 = (1, 0xD, 2, 8) for
    the Goomba-like types, Paratroopas, Buzzy, Dry Bones, Chain Chomp, Fire Snake, green
    Cheep Cheep); they touch when the gap from the left (upper) box's start to the other's
    is at most the left (upper) box's width (height). The Goomba / Koopa mains 0x08053704
    and 0x080538FC draw first (0x08053664 -> 0x0804821C -> 0x0804A038 writes +0x0C / +0x0E),
    then move, then test contact (0x08049474): the object's box is where it was drawn.
    The port's box (12 x 16 against 12 x 14) touched a frame early.
  * +0x3B is the red Paratroopa's frame counter (0x08053CDC) and the red Koopa's "turned
    at this ledge" (0x080538FC): stomped in the air it keeps walking its way.
  * Objects in quicksand (0x08046358, from the object floor probe 0x08045ABC): in a
    tileset of class 2 (0x03003CF1) a floor probe (0x08169E78[class], (16, 8) falling)
    on 0x49 / 0x4A sets state 6, speed x 0 and +0x31 + 1 (0xFF instead when rising,
    carried or type 0xCF; types 0xC2 / 0xB5 stand on it). State 6 (0x0804448C -> 0x080442F8
    -> 0x08042A7C) with +0x31 in 1..0xFD sinks: +0x31 + 1, freed (0x08049D4C) the frame it
    was 0x90, else speed y 4, y += it, +0x1A bit 4 (behind the tiles); its contact handler
    0x081698C8[type] = 0x0804381C is empty (only the star knocks it out); 0x080437A8 frees it
    off screen (x outside camera - 0x80 .. + 0x16F).
  * The floor probe 0x08045ABC is one point, 0x08169E78[class]: (16, 8) for the 16 px kinds,
    (32, 8) for the Brothers and Thwomps, landing with the feet less than 6 px into the tile
    (0x08045E00; any depth through 0x08045DF4, the Pile Driver). A walker falls when its
    middle passes the edge (mGBA, 0x18E: three Dry Bones).
  * A camera band (0xE0 / 0xE1) holds one object slot while its ends are within camera - 0x40
    .. + 0x12F (0x08057FD8), which shifts the slots, and so the off-screen phase, of what
    spawns after it. The locks (0xC8, 0xF4) take one too: not ported.
  * Off screen (0x0804A0C4): on frames where (slot + 0x03003AE8) is even, bit 1 picks the
    right limit (gone when x > camera + limit) or the left (gone from x <= camera - limit,
    the sign of ((camera - limit - x) >> 8) as a byte flipped); limits 0x08169DA8[param]:
    0 (0x0804A1C0) 0x120 / 0x40, 4 (0x0804A1A8, the Goomba main) 0x140 / 0x60. The free
    0x08049D4C -> 0x08049D14 clears bit 7 of the record's flag 0x020038A0[+0x15], so the
    record spawns again when its column comes back. List objects take the highest free slot
    from 0xE down (0xF for 0x41 / 0x108). Each object reads the random byte 0x03003879[slot].
  * The horizontal scroll (player loop 0x080952F0 -> 0x0809869C, before the collision
    0x0809A190): it keeps the frame's screen x at 0x70: facing right (player +0x104 bit 6
    clear) the camera moves while the screen x is past 0x70 or before 0x6F, facing left
    while before 0x70 or past 0x71, toward that edge, by at most 0x08172D6F[|+0x1C +
    +0x47| >> 4] = 2, 2, 3, 4, 5, 6, 7, 7, plus 1 while last frame's screen x (+0x14) was
    off 0x6F..0x71. It turns (+0x104 bit 6) when the screen x is not 0x70 and the facing
    (+0x60 bit 6, right) equals last frame's (+0x23): by the speed's sign, at speed 0 by
    the facing. The x is the move's, before a wall's push-out. The ROM reads the speed
    this frame's update set; the port has last frame's (its position runs a frame ahead),
    which only matters on the frame the speed crosses a table step or turns. Not ported:
    the look-ahead (+0x104 bit 7 / 0x10), the offset +0xBE, a whirlwind's hold
    (0x03007820 + 9: turns by its push +0x0A) and catch (0x030038C5: steps by the
    whirlwind's speed).

### Start position
* Every level starts with the frame at x 0x18 (mGBA: 1-1, 2-1, 0x59), y from the header
  (0x08014F20). The port had x 0x20 (`start_point`).

### Pose in quicksand
* 0x08096374 skips the air pose while +0x57 and +0x58 are set, and the ground pose
  0x08097800 runs (mGBA, small: 0x3F / 0x3E as the speed halves away, 0x3E hopping out).
  (The pose byte is player +0x38.) Port: `Pose::Walk` while sunk.

### World 2's pyramid, the areas themselves (0x180, 0x040)
Checked in mGBA from the map node on (`target/mgba/pyr/`), except where a routine is named.
* Map: the player's place is *0x03007824 +0 y, +2 screen, +4 x (low byte). The pyramid, node
  42, is y 0x80, screen 1, x 0x40, and opens with A like any other panel.
* Camera limits at an area's start (0x080A4D4C, from the loader 0x08016434, before the camera
  is centred): the whole list is searched for 0xC7 / 0xEA in the 0x16 columns from camera -
  0x30 px on; a 0xC7 right of the player sets the max, a 0xEA left of him the min, wherever the
  camera is, and a later record replaces an earlier one. Out of a pipe or door the camera is
  first the pointer's x - 0x80 (0x08005290). So 0x180 starts with max 0x40 (col 19), and the
  coin room with 0x2D8 / 0x2D8.
* 0xC7 / 0xEA (0x0805D7C0 / 0x0805D808) add extra byte 1 to their x in px.
* Arriving in scroll mode 2, the loader's start (0x08014F20) also applies: 0x040's door has
  camera y 0xF0 in its pointer, but with the player at y 0x140 the camera is at 0x110.
* The first two frames in a new area (0x03003AE8 = 0, 1) move nothing: enemies by a door take
  their first step on the third, the way out of a pipe starts after them. The list's enemies are
  there from the first frame and stand still while Mario is in the pipe.
* Scroll modes 0 / 1: while he walks down a slope the camera follows the y from before the
  collision (a frame later than the slope's step). On the frame he lands it follows the floor's
  y, at the table speed of the fall that ended: step = min(table[speed >> 4], y - 80 - camera),
  equal on 20 landings (17 on slopes). Which routine makes the difference was not looked for.
* Up into a pipe on tileset class 2: the ceiling probe +0x72 with its cell +0x0F, which still
  touches on the first frames of the fall; the head is up to 3 px inside the pipe's cell.
* Bands 0xE0 / 0xE1 pair by the slot in extra byte 1. 0x040 has two starting on col 36, and
  each takes an object slot, so the enemies after them sit lower.
* The Buzzy Beetle's main 0x08053704 uses the wide off-screen limits 0x0804A1A8 (0x140 / 0x60),
  as the Goomba's.
* The ROM's random numbers run on through its load (some 65 frames more than the port's), so
  what they decide right after an arrival differs: 0x180's Boomerang Bro hops when 0x03003AE8
  is 0 and its random byte has bit 7.

### The hall lock 0xCA / 0xCB (0x040's last hall; also lists 0x80, 0xBA, 0xBB, 0xD5, 0xE5, 0xE7, 0xE9)
* Inits 0x080582E0 (left end) and 0x080583A0 (right end): each looks up the nearest end of the
  other type in the enemy list, +0x3F / +0x3E = the left / right column. +0x35 = its own record
  + 1, +0x3A = the partner's. If the partner's record is already in use (0x020038A0, bit 7) it
  removes itself, so one object, and one slot, stands for the pair.
* Target 0x08058874: y - extra byte 1, kept to +0xDA .. +0xCA - 0x9F; 0x040: 0x100 - 0x58 = 0xA8.
  Coming up with the player already inside, 0x08058790 puts the camera on it at once.
* Mains 0x0805846C / 0x080585FC: with nothing holding the camera (+0xA2 = 0) and the player's x in
  [left - 8 px, right + 8 px], compared in 1/256 px and at any height, +0xA2 = +0x35 | 0x80 and
  +0xAC = target; 0x0809C638 then moves the camera 3 px a frame, from the next frame on. Out of
  the range +0xA2 = 0 and 0x080581E8 runs the other triggers. Out past the far end, 0x080588C4
  turns the object into the other end's. A 0xC8 box (0x08058A04) takes the camera from it.
* Off screen (0x08057FD8): right end < camera - 0x40 or left end > camera + 0x12F, as the bands.
* 0xF5 / 0xF6 share the code: for a player on the floor (+0x8C bit 0), +0xA2 bit 6 meanwhile,
  which moves nothing. No enemy list (ids below 0x200) has them: not ported.
* mGBA, small Mario: in from the coin room's pipe, along the hall with jumps to the blocks in
  column 111, out past column 89 and in again: 1357 frames, his x and the camera's y equal on
  all of them (the port one frame ahead, as everywhere). The snap and columns 112-126, both ways, from a
  standing start at column 115 that brings column 127 up around him: 577 frames, all equal. (Dropped
  in by a teleport instead, 11 frames of the fall before the lock differ by up to 4 px: the
  teleport sets both cameras on one frame, so the port's has no lead there.) Not seen: several of these, or a 0xC8, in one
  level (lists 0x80, 0xE5, 0xE9), only unit tests.
* Off-screen test 0x0804A0C4 in levels less than 0x200 px tall (0x03007848 + 0xDEA = 0): a list
  enemy fallen to y 0x200 is removed and its record can spawn again. mGBA: two Buzzy Beetles
  that fell into 0x040's pit came back when Mario did. It runs while objects are paused too.
  Left of the level its x is divided by 0x100 toward 0, not down.

## Walkers meeting, shells and slopes

* Object loop 0x08044AF0: slots high to low; per slot +0x23.., +0x2E and the timer +0x34 count
  down (+0x34 at 0x60 and above only on every 2nd frame, 4th when carried), then 0x08044958:
  +0x6C = 0 unless state 5, the off-screen flags +0x1B / +0x14, the state's main. A higher slot
  that looks at a lower one's flags sees last frame's.
* 0x0805353C (from 0x08053704, 0x080538FC, 0x0806EDE8 ...): on even frames, for types with
  0x0816A9CA & 3 = 1, away from walls, not just turned (+0x27) and in view: each lower slot in
  state 2 or 3 whose box touches (0x08048718) turns this one away from it (+0x1A bit 6); in state
  2 it turns too, away from this one, and both slope follows +0x33 change sign (0x080534B0).
  0x08053704 calls it after its move, 0x080538FC before.
* Probes left of the level read column 0 (0x08045FE4; not in level 0x158).
* State 5, first frame (+0x6C = 0) with a wall: y - 0x300 and all probes again (0x080441A4). On a
  step in a slope tileset the grounded wall probe (2, 1 / 14) then clears the step's top.
* State 6 in a slope tileset: 0x08045ABC still runs on it, so a pending +0x33 moves it down once
  (0x0804545C) and is set again over a slope; nothing lands it, and 0x08045430 (feet in the fill
  under a slope) leaves states 4 and 6 where they are.
* Its removal 0x080437A8: y >= 0x200, or x - camera outside -0x80..0x16F: slot freed, record kept
  (no respawn), but for types with 0x0816A18E bit 1.
* A shell about to wake rocks: 0x08042A00, after the draw, sets +0x2E = timer & 7 while the timer
  is below 0x60; 0x08046D58 draws at x + (+0x2E & 1), and contacts use that place. A kick draws it
  twice in its frame. mGBA: read from the object's bytes over a whole run.
* B let go, 0x080436A0 from state 4: 0x08043434 does not run, so the shell keeps last frame's
  place; side by the player's facing +0x60 (not by where it is), speed 0x08169420[side] + half the
  player's if he goes that way. First 0x08043630 (not for 0x5C): the probes 0x08045DF4 facing
  that way, then 2 px lower; a wall in either: state 6, speed (0, 0xC0), 100 points (0x08093560
  kind 5). mGBA, 0x040: 12 of 12 at the stairs.
* 0x08043434 ends with 0x08045DF4 too: a follow +0x33 left from the slope it was picked up from
  puts it that much lower on the first held frame.
* Resting shell and ceiling (+0x13 bit 3): the speed byte y changes sign, never up again. From the
  code; no recorded shell met a ceiling that way on a slope.

## The ceiling Buzzy Beetle 0x68

* Init 0x080510C4: speed x 0x0816E4B4[side] = 8 / -8 toward the player, y 1 px up, +0x1A = 0x80
  (upside down). Main 0x08052084: off-screen test, draw, then with objects paused only a turn
  (0x0804A028) on each frame while +0x13 & 3 (wall) is set. No contact call.
* Each frame: picture (0x03003AE8 >> 3) & 1, across, +0x12 = 0xFF, probes 0x08045DF4. Head probe
  at (x + 8, y), index 8 in 0x08169E78; walls at y + 9, x + 0 / x + 15. In class 2 a top-solid
  cell counts as ceiling too.
* No ceiling: +0x35 + 1; the first frame turns it and steps back, a second in a row drops it.
* Near: (byte)(player x - x + 0x30) < 0x60, in px. Only the low byte counts, so 0x100 px away is
  near as well (from the code; in no run).
* The drop: state 5, type 0x70, speed x 0, +0x6B = 1. The shell falls from speed byte -1, takes
  0x08169457[side] = 0x18 / -0x18 toward the player on its first floor (0x080441A4). +0x6B does
  not spare other enemies: it only stops 0x08077C00 -> 0x08077AC0, the search for the special
  types 0xB5, 0xF9, 0xFA, 0x126 and 0xCC, until 0x08043F0C (carried) clears it. The hits on
  enemies are 0x08042C10's, which has no such test (mGBA: a dropped shell nobody touched
  knocks out a Buzzy).
* Hits on the walking one: none from stomps, touches or the star (no contact call); the tail
  knocks it out without a shell (0x0816A3E8[0x68] = 5, no bit 0x40), fireballs burst on it
  (0x0816A516[0x68] = 0x201), hammers knock it out.
* State 5 draws through 0x08042E2C, which starts with the off-screen test 0x0804A1C0: any sliding
  shell off screen is removed and its record can spawn again.
* Pictures: 0x0816B4A0[0x68] starts with 0x70's two walking pictures. 0x08046D58 draws 1 px low
  either way up, so a flipped sheet cell with that pixel in it needs 2 px more. Screenshots match
  the flipped Buzzy cells on every opaque pixel, both ways and spinning.
* mGBA: the hall's two beetles in eight scripts (columns 92-110), 2697 frames, x, y and type equal
  on all (the port one frame ahead). Ceiling ends, walls, a missing ceiling and a top-solid one
  come from cells poked into both: in the unchanged hall no recorded beetle turned. Not
  compared: the turns while objects are paused, a sloped ceiling.
