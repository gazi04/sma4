# SMA4 port (Rust + Bevy)

A frame-accurate reimplementation of Super Mario Advance 4 in Rust, with Bevy as the host.
**No game data is included.** You need your own ROM dump: `sma4-extract` turns it into local
assets once (in `assets/extracted/`, git-ignored, never share it), and the game runs from those.

## Layout
| Path | Role |
|---|---|
| `crates/sma4-rom` | ROM access, BIOS decompressors (LZ77/Huffman/RLE), GBA tile/palette formats, level tables |
| `crates/sma4-extract` | **One-time extractor**: ROM → `assets/extracted/` (runs the ROM's own level loaders in Unicorn) |
| `crates/sma4-assets` | File formats shared by the extractor and the game |
| `crates/sma4-core` | Deterministic game logic, with no Bevy or floats. Stepped once per GBA frame |
| `crates/sma4-bevy` | The game: window, input, native rendering. **Reads only `assets/extracted/`, never the ROM** |
| `tools/ghidra` | Headless Ghidra import, analysis and export of decompiled C (output is git-ignored) |
| `tools/analysis` | Python reverse-engineering helpers (`emulate_levels.py` validates the level format) |
| `docs/re-notes.md` | Reverse-engineering findings |
| `docs/changes.md` | The work since `fbf9330`, grouped by feature and fix, and what is committed |

## Run
```sh
# Once: extract assets from your own ROM (writes assets/extracted/, git-ignored, never share it)
cargo run --release -p sma4-extract -- path/to/sma4.gba

cargo run --release -p sma4-bevy             # play World 1-1
cargo run -p sma4-bevy -- --viewer           # browse the extracted graphics
cargo run -p sma4-bevy -- --script "-20 R120 RA30 R15" --screenshot out.png   # automated check
```
Re-run the extractor when it learns new assets. More levels: `--level <hex id>:<tileset>`.
Debug: `--level <hex id>` starts in the world whose map has that level (`--level 18e`: the status
bar says WORLD 2, and World 2's map follows).

Colours are the GBA's: every palette goes through the game's own brightness curve with the
setting a GBA gets at boot (slightly brighter than a Game Boy Player's), so levels, the map,
sprites and the title look as on the handheld.

On a display near 60 Hz the game runs one GBA frame per screen refresh, so scrolling is smooth
(the GBA's 59.73 Hz against a 60 Hz screen would otherwise freeze a frame every few seconds);
at other refresh rates it keeps the GBA's speed. The log says which (`display ... Hz`).
Scripts run one frame per rendered frame.

Ghidra:
```sh
tools/ghidra/run_headless.sh path/to/sma4.gba    # re-import + export
tools/ghidra/run_headless.sh --export            # re-export only
```

Supported ROM: Europe AX4P rev 0 (SHA1 `b7f3d6dc014e2f0ddc996137bdefbb8167a77e66`).

Controls: arrows = move, X = jump (A), Z = run (B), Enter = Start, Backspace = Select, A/S = L/R.
Debug: H = take a hit, `--spawn-col <n>` = start at a column (`--spawn-row <n>`: standing
on that row, centred on the column's right edge).

Question blocks work as in the ROM: hit one from below and the growth item rises out, then
walks away; touching it makes the player big (HP 2: one hit shrinks instead of losing a life).
Enemies from the level's enemy list appear as in the ROM: those within 0x110 px of the camera's left edge at the start (on screen or just past it), then each one when the camera's leading edge (0x110 px ahead, or 0x30 px behind scrolling left) reaches its column; walk toward you
(ROM speed 0.5 px/frame) and turn at walls. Landing on top flattens them (16 frames) and
bounces you; touching them from the side hurts you. The enemy's walk and squished frames
are extracted from your ROM.

Koopa Troopas (green, red, and green Paratroopas) walk as in the ROM: red ones turn at
ledges, Paratroopas hop. Stomping a Koopa leaves its shell (it wakes up after ~7 s);
touching the shell kicks it, and a sliding shell knocks out enemies it hits and bumps
blocks it runs into (like the ? block sitting on the ground in 1-1). It hurts Mario unless he
is running after it. A resting shell turns enemies walking into it around, and walking enemies
that meet turn away from each other. A shell about to wake rocks from side to side. An enemy that
fell into a pit is back when you come by again. Holding B (Z) while
walking into a resting shell picks it up: Mario carries it in front of him with his
carrying poses (the shell swings round when he turns), and letting go of B kicks it the way he
faces (pressed into a wall it is knocked out instead, for 100 points), with
his kick pose. A carried shell knocks out the first enemy it touches and goes with it (100
points); held too long, the Koopa climbs out and walks at him. Landing on a shell still
kicks it. Paratroopas
lose their wings when stomped. All their frames are extracted from your ROM.
Debug: `--place 6c@12` adds an enemy (hex type) on the ground at a column; `--hit 15,19`
hits the block at that cell when the level starts (World 1-1's mushroom block);
`--form 3` starts as raccoon (0 small, 1 big); `--no-enemies` leaves the enemies out.

The red Paragoomba in 1-1 works as in the ROM: it walks toward you, hops three times low,
then once high with its wings beating faster, and walks for the rest of 0x50 frames before
hopping again; it turns toward you every 64 frames on the ground. Stomping it tears its
wings off: it becomes a (still red) Goomba, and only a second jump onto it flattens it (the
ROM ignores contact for 8 frames after a stomp, so one bounce never counts twice). Its frames are
extracted from your ROM.

Piranha Plants (green and red) live in pipes as in the ROM: they rise 1 px per frame (25 or
33 px), chomp, wait 48 frames, sink back and wait again; a hidden one stays in while you
stand within 27 px of it. Touching one hurts, even from above; the raccoon's tail turns it
into a puff of smoke (100 points). The Venus Fire Trap near the end of 1-1 (type 0xA4) works
as in the ROM: it waits 0x60 frames per phase, turns its head toward you (left/right,
up/down), and out of its pipe with its mouth shut it spits one fireball at you (two after
World 1): 11/16 px per frame each way when you are near, flatter and faster (14/16 across,
5/16 down) when you are 0x50 px or more away. Fireballs fly straight until they leave the
screen and hurt on touch. Plant poses and the spinning fireball are extracted from your ROM.
Debug: `--place a2@22` puts a plant in the pipe whose left column is 22.

Pipes into another area work as in the ROM. In 1-1, fly up as raccoon to the pipe hanging
in the sky near the end, stand on top of it and hold down: Mario sinks into it (half a pixel
a frame for 60 frames, behind the pipe) and shoots out of the ceiling of the coin room (the
"3" of coins). Jump into the room's other ceiling pipe while holding up (up may come just after the jump) and he rises out
of the short pipe just before the goal. The pipe ends 0xAD/0xAE are the ones that lead
somewhere, Mario has to be roughly centred on them, and the clock holds while he is in a
pipe. Where he comes out, and the room's camera limits, come from the level data in your
ROM (`sma4-extract` now also extracts the area behind each level's pipes; re-run it).
Debug: `--spawn-col 141 --spawn-row 7 --form 3` starts on top of the sky pipe;
`--level 23 --spawn-col 22 --spawn-row 19` under the room's exit pipe.

Some pipes lie on their side, like the one at the end of World 2-2 (`--level 5b`): walk into
its mouth on the ground, holding toward it, and Mario walks in half a pixel a frame and
disappears into it, then rises out of the pipe in the goal room. Everything else stops
while he goes in. After any pipe's way in the game holds for 16 frames, the time of the
ROM's fade out (the screen is not darkened yet), and the new area's frame count starts at 0
as in the ROM.

The level ends at the roulette card as in the ROM: it cycles mushroom, flower and star
every 8 frames; touching it stops the clock and the scroll, turns the enemies into coins
(1000, 2000, ... points), sends the card flying up and stores it. The player walks off to
the right on its own, "LEVEL CLEARED!" and "YOU GOT A PANEL" appear with the card, then the
line "(clock) 290 x 50 = 14500" (the time kept, and the points the time left is worth),
the time left is counted into the score (50 points a second, the line counting down) and
the game returns to the map.
Three matching cards give 2, 3 or 5 lives. Card, box and texts are extracted from your ROM.

Coins and question blocks in the level spin (the ROM's background tile animation: 4 frames,
8 frames each). Touching a coin collects it and leaves the ROM's sparkle effect.

Coin blocks pop a spinning coin out of the box and count coins. It rises from just above
Mario's head (a little lower the faster he jumped; level with the top of Mario's frame for
a raccoon tail hit, from the block's top for a kicked shell's), falls back and, where it stops, turns
into a small sparkle that bursts into a ring of dots while the "100" floats up, with the
ROM's timing, spin frames and sparkle tiles (checked against the real game in mGBA). The growth item (mushroom) is
extracted from your ROM.

Levels have the ROM's background scene behind them (BG2, 512x512, extracted from your ROM
into `levels/level_XXX_bg.png`): World 1-1's distant blocks and bushes, 1-2's tall hills.
It scrolls as in the ROM: half the camera's speed across, 3/4 down (+8). World 1-5's
sky area (through the hidden orange note block) has the ROM's clouds: the ROM unpacks that
scene's map from its own routine, so the port used to show one tile repeated over the whole
sky; the clouds scroll as in the ROM, 7/8 down (+0x20). Checked by playing into the room in
both the port and the real game (mGBA) through the hidden block at the top of the narrow
shaft (column 57). Re-run `sma4-extract` (the level files now carry the scene mode).

Behind that, levels whose scene mode draws a farther layer (BG3) have it too: World 1-5's
olive cave arches and dark fill behind the brown ones, the mini-fortress's dark green
pillars and arches, and 1-1's (and 1-2's, 1-3's, 1-6's, the Hammer Bro arenas') distant
clouds high in the sky, which the ROM draws over the hills layer. The far arches scroll at a
quarter of the camera's speed across and with the hills layer (+0x11) down; the clouds at
half speed across and 7/8 down (+0x20). Extracted from your ROM into
`levels/level_XXX_far.png` (re-run `sma4-extract`: the level files are now `SMA4LV1A`);
checked against the real game in mGBA, where the ROM's BG3 in 1-5, 1-1 and the fortress
matches the extracted images pixel for pixel.

Turning around at speed skids as in the ROM: holding the other way on the ground shows the
skid pose until the motion reverses, and puffs of dust come out at Mario's feet every 3-4
frames (they live 8 frames each). Pose and dust are extracted from your ROM (re-run
`sma4-extract`). (The ROM's skid routine starts no sound.)

Slopes work as in the ROM in the hills and underground tilesets (World 1-2): Mario's feet
follow the slope's height map (45-degree and gentle slopes, from your ROM), he walks up
and down hills without jumping, walks slower uphill (0x0D, running 0x16), and walls are
only checked 8 px and more above his feet. Re-run `sma4-extract` (the level files now carry
the slope tables).

Walls stop Mario as in the ROM: held against one, he edges in a pixel or two, is pushed back
1 px a frame, and his speed stays 0 for a frame after each push before it runs up again.

Holding Down on a slope makes Mario slide down it in the slide pose, faster every frame (the
slope's push, up to 0x40) and slowing by 1 a frame on flat ground; Left, Right or Up, or
leaving the ground, ends the slide. World 1-5 starts with him sliding down its hill. Sliding
into an enemy knocks it flying for the stomp's points, with no bounce. Underground, sloped
ceilings push his head down and stop a jump as in the ROM. Where 1-5's slopes run into the
pools he wades out (the ROM's water walking speeds, up to 0x10; the frog up to his own
walk, run and P-speed tops, 0x18 / 0x28 / 0x38). All of this was checked frame
by frame against the real game running in mGBA (1-2's hills, 1-5's slide, pools and cave roof,
small and big). Big, fire and raccoon Mario crouch with Down alone on flat ground (a small
box, so a crouch-jump fits under low ceilings), stay crouched through a jump and stand up on
landing without Down (on a lift under a low ceiling he stays down); on a slope Down
slides instead; a crouching raccoon wags its tail in the
air. Re-run `sma4-extract` for the crouch poses. At a level's left end Mario stops with his 16 px
frame 4 px in, as in the ROM, and holding Left no longer moves him.

World 1-2's Goombas and Paragoombas work as in the ROM, checked frame by frame against the
ROM's own routines run in an emulator. Enemies follow the hills: they step onto a slope
from the ground under it, follow it down, walk slower going left on a slope, and hop off a
slope for a moment when they turn round on it, as in the ROM. The brown Paragoomba near the
end (type 0x74) walks, flies up until it is 0x38 px above you, hovers for 0x80 frames
dropping a Micro-Goomba every 0x20 frames, comes back down and walks for 0x80 frames before
taking off again; stomped, it becomes a Goomba. Micro-Goombas sway down through everything;
one that touches you rides along on you and holds your speed down (0x16, one less per extra
Micro-Goomba, no running or P-meter) until you shake it off with five or more quick button
presses; it flies off up and to a random side (picked as in the ROM). The enemy-list reader now handles records with extra bytes, so all of 1-2's
enemies are read (re-run `sma4-extract`); its camera bands (types 0xE0 / 0xE1, see World
1-5) work, and so does its type 0xF4: landing on the floating pipe near the start pulls
the camera up to show the sky above it (3 px a frame), and it stays there while you are
over the pipe, even in the air, until you drop below it (checked frame by frame in mGBA).
Frames are extracted from your ROM.
Debug: `--level 4b --spawn-col 150` starts by the Micro-Goomba Paragoomba; `--level 4b
--spawn-col 39 --spawn-row 18` on the floating pipe.
In the last hall of World 2's pyramid (`--level 40 --spawn-col 84 --spawn-row 21`) the camera
rises to one height and stays there until you leave it. Two Buzzy Beetles walk upside down on
its ceiling; come within three tiles and one drops as a spinning shell, which slides at you once
it lands and, like any sliding shell, knocks out enemies in its way. On the ceiling neither
touching one nor the star does anything to it and fireballs burst on it; the raccoon tail or a
hammer knocks it out.

The Fire Flower and the Starman work as in the ROM. A big player hitting a flower block
gets a Fire Flower that rises out and stays on the block; touching it makes Fire Mario
(the player flashes for 0x1F frames). B throws a fireball (two at most): it bounces along
the floor and the slopes, bursts on walls, and knocks out Goombas, Koopas and Piranha
Plants (100 points). A hit makes Fire Mario big. The star rises out of its block and
bounces away; touching it makes the player invincible for 448 frames, flashing through the
ROM's star palettes (slower at the end): enemies touched are knocked out for 100, 200,
... points and hits don't count. A Venus Fire Trap's fireball, a Hammer Bro's hammer or a
Boomerang Bro's boomerang that touches a star-powered Mario turns into a puff of smoke on
the spot, with the kick sound (it stays 0x17 frames, shrinking, and keeps its projectile slot meanwhile, so the
plant or Bro cannot throw into it). World 1-2's star note block has one. All graphics are
extracted from your ROM (re-run `sma4-extract`). Not ported: the star's music and
somersault jump, Fire Mario's map sprite, and the flower's exact flash colours (drawn with
the star palettes).
Debug: `--form 2` starts as Fire Mario.

World 1-2's sideways Goomba pipes work as in the ROM (the enemy list's type 0x195 at each
pipe mouth): while you are to the right of a pipe, a Goomba slides out of it every 0x70
frames (skipping every fourth), 3 px above the mouth's row, behind the pipe for 0x28
frames, then drops down and walks; at most five at a time, and they vanish once well off
the screen (0x120 px right or 0x40 px left of it). Checked frame by frame against the ROM's
own generator code. Debug: `--level 4b --spawn-col 31` starts right of the first one.

Note blocks work as in the ROM (World 1-2 has a run of them): land on one and it dips
under you, then springs you up a little; press A while it bounces to be launched much
higher. Hit from below it bounces up and pushes you down. The ones holding an item give it
the first time (mushroom, or a leaf when big; the Starman in the last one of 1-2's run)
and stay note blocks. Landing on one, the item drops out under it as in the ROM: the
mushroom falls straight through the block and walks off once it lands, the Starman falls
through and bounces away, the leaf dips out for a few frames and sways. Hit from below the
item rises out of the top. A head hit on any block now pushes you down as in the ROM.
World 1-5's hidden orange note block sends you to the sky (see World 1-5); 1-2 has none.
Not ported: the fire flower of note blocks 0x2F (none in World 1). Re-run `sma4-extract`
(the level files carry the new feet-probe table).

World 1-2's secrets work as in the ROM (checked in mGBA). An invisible block high above the
Venus Fire Trap's pipe gives a green 1-Up mushroom, which walks off like a mushroom and
gives a life (with its 1-UP popup); the block stays used for the rest of the visit, even
after the pipe room. A brick on the ground under that pipe holds a P-switch: hit it and
the switch pops up on top with a puff; land on it and it flattens with a puff, the screen
shakes for 16 frames (the level and the sprites, not the far background or the status
bar), and for about 8.4 seconds (0x7F steps of 4 frames) every coin is a brick and every
brick a coin. Which part of Mario's feet presses it follows the ROM: the middle of them in
levels with slopes (1-2), either foot in flat levels (1-1's, under its brick pile); both
checked against the real game. The 1-Up's art is extracted from your ROM (re-run
`sma4-extract`). Not ported: the P-switch's music (no music yet; its sound plays).
Debug: `--level 4b --spawn-col 95 --spawn-row 17` starts on one; `--level 4b --spawn-col
118 --spawn-row 18` on the Starman's.

Levels are as wide as their header says (byte 4: the last screen page), as in the ROM: 1-2
and 1-4 to 1-6 used to come out 256 columns wide, because they fill every page with a
background tile. After the goal card the player keeps walking right even off the end of the
ground (1-2's ground stops before he is off the screen), so the course clear finishes and
returns to the map. Re-run `sma4-extract`.
Debug: `--level 4b` starts World 1-2.

World 1-3 works as in the ROM. Its two Boomerang Bros walk 0x40 frames and stand 0x10,
face you every 16 frames, hop now and then and throw twice per walk: the boomerang sits in
their hand for 15 frames, flies out, slows, turns and comes back to be caught. Checked frame
by frame against the ROM's own Bro and boomerang code (and its random generator). Stomping
one knocks it out (1000 points for the first). Bricks (in 1-1 too) bump under small Mario
and break for big Mario, the raccoon tail or a kicked shell (10 points, four pieces of
debris); a coin on top is knocked out, whether the brick breaks or only bumps, with a coin
popping from the hit as from a coin block (also during a P-switch, where it is the brick
shown as a coin that goes). The multi-coin brick pays coins for 200 frames after
the first hit. Hold Down on the white block for 240 frames and Mario drops through it,
behind the scenery: drawn under the level's tiles, and enemies and boomerangs can't touch
him while he is inside it. Reach the dark zone at the end still behind and keep going:
just before the goal card an invisible trigger warps him into the hidden Toad House, as in
the ROM. Toad's message box opens and the text prints letter by letter ("One toot on this
whistle will send you to a faraway land!"); Mario is held for the first 0x76 frames (about 2 s). Press B
(run) in front of the chest: it opens, the Warp Whistle rises out and blinks, and you are
back on the map (1-3 not cleared). The whistle goes into the inventory (see the item
panel below). Room, Toad, box, text, whistle and the open chest are extracted from your
ROM (re-run `sma4-extract`).

The map's Toad Houses work as in the ROM (checked in mGBA): A on one takes Mario into the
room with three chests, Toad says "Pick a box. Its contents will help you on your way.",
and the chest you open gives a mushroom, a fire flower or a leaf, picked by the random
byte as the ROM does; the opened chest can't be opened again. After the item has blinked,
the status bar slides down and the item panel rises with the cursor on the new item, holds
for about 2 s, and the screen fades out to the map (every Toad House ends this way;
checked frame by frame in mGBA). Back on the map the house is done. Debug: `--map --map-at 12,3`
puts Mario on World 1's first Toad House.

The item panel works as in the ROM (checked in mGBA): L on the map slides the status bar
away and raises the panel with your items (nine to a row); the pad moves the cursor (the
chosen item in colour), B or L closes it, A uses the item and closes it. Every item works
as in the ROM, and one that can't be used now is refused:
- A mushroom, fire flower, leaf, Frog, Tanooki or Hammer Suit changes Mario's form, on the
  map and into the next level, with a puff of smoke over him that holds the map for a
  moment.
- The cloud carries Mario past one level he hasn't cleared; the P-Wing makes him raccoon
  Mario with a P-meter that stays full for the next level. Both are gone once that level
  is over.
- The Starman makes the next level start with a star (refused if one is already waiting).
- The anchor is taken only while an airship waits on the map: it shows an anchor on it,
  and the airship no longer flies off when Mario loses a life in it.
- The hammer breaks a rock next to Mario (with a puff) and opens the path behind it;
  without a rock it is refused.
- The Warp Whistle calls the whirlwind: it flies across the map and takes Mario away, the
  map waves and World 9, the Warp Zone, comes in, waving, until the whirlwind drops Mario
  there (timings recorded in mGBA).
- The music box puts the world's Hammer Bros to sleep: they lie down where they stand,
  don't sway, don't walk after a lost life and can't be met, until Mario has come back
  from two levels (a map Toad House doesn't count); refused while they sleep and in World
  9 (checked in mGBA). Its music is not played. World 1 has no music box to find: try it
  with `--map --items d`.

The new forms play as in the ROM (checked frame by frame in mGBA): the Frog Suit hops on
land and swims freely in water (Up / Down / Left / Right, faster with A held), and hops
out of a pool up its slope gaining speed as he goes; the Tanooki
Suit has the raccoon's tail and flight, and Down + B turns him to stone (no harm can come to
him) until Down is let go; the Hammer Suit throws hammers in an arc that fly through walls
and knock out any enemy they touch, even fire-proof ones; a hammer brick (a block only the
hammer can break; none in World 1) in its way shatters and the hammer bursts. Losing a suit
to a hit makes Mario big, and a white outline of the suit floats up from where he stood and
drifts right off the screen (re-run `sma4-extract` for its art). World 9 shows its "WORLD 9
WARP ZONE!" sign and the world numbers over its pipes, and each pipe leads to its world's map (Worlds 2-8), which starts with its "WORLD n" panel;
maps wider than the screen scroll by half a screen when Mario stands near an edge. World
2's levels load and can be walked through (the desert's sand floor included), with
all the enemies of 2-1 to 2-5, the sun's desert, the fortress and the pyramid; the pipeways'
and the airship's are not ported yet (see `docs/world2.md`). In World 2-1 the Pile Driver
Micro-Goombas sit among the bricks looking like bricks: with Mario within three tiles
across, one lifts its brick (the Micro-Goomba's feet show), then hops at him with a thud
when it lands hard, and rests a while before the next hop. Stomped, or hit by the tail, a
shell or the star, it breaks into four pieces like a brick; fireballs only burst on it
(`--level 189`). In 2-1 and 2-3 (`--level 18d`) Fire Snakes rest on a ledge, then hop at
Mario. Sometimes one drops straight through the ledge it lands on, down to the next floor.
Four sparks trail behind it along the path its head took. The head and the sparks both
hurt, and fireballs only burst on it. In World 2-2 (`--level 5b`) Green Cheep Cheeps swim
to and fro across the pools, bobbing up and down, and turn at the ends of their stretch or
at a wall; touching one hurts, even from above, and a fireball knocks it out. Green
Paratroopas fly left and right over and through the pools, bobbing as they go; stomp one
and it walks on as a Koopa. A wooden lift over the first pool waits for Mario, then carries
him off to the right, speeding up to a steady glide. Running or jumping into the side of a
wood block bumps it: it slides out a little and back, knocks Mario back and lets out its
item, a mushroom that walks off the block and drops down the shaft below. A clear of 2-2
was checked against the ROM in mGBA frame by frame (Mario, the camera and every enemy;
before a jump Mario is a frame ahead, as everywhere). In a sand dip a red Venus Fire Trap
rises higher than the green one, watches Mario and spits fire at him, twice each time it
comes out. World 2-4 (`--level 190`) has every enemy in place.
In World 2-5 (`--level 18b`) Chain Chomps are chained to wood blocks: one lunges at
Mario when he comes close, its four links stretching behind it, then bounces about its
post until the next lunge. It only hurts, and fireballs burst on it. It never breaks loose
(not ported). The desert after 2-4 (the sand-square panel, `--level 59`) has quicksand:
land in it and Mario sinks slowly, out of sight behind the sand, and can no longer walk;
each A press hops him up a little (higher if he only just fell in), and if he sinks out of
the bottom the life is lost. The Angry Sun waits in the top corner of the screen and moves
along with it; once Mario is well into the level it wakes, circles, then swoops down at
him, curving with the way he runs, and climbs back to the top on the other side to circle
and swoop again. It only hurts and fireballs burst on it. Further on a whirlwind of sand
drifts toward Mario; it cannot be stomped or burned. Near it Mario is pulled in, and under
it he is caught: lifted, swung up and down beneath it and carried along, until it blows
itself out. Mario keeps his standing pose while sunk in quicksand. Every level now starts
with Mario where the GBA puts him (8 px further left than before), and bouncing off an
enemy rises exactly as on the GBA. Enemies that walk or fall into quicksand sink into it
and vanish. Spikes hurt Mario where he
stands on them (with one foot on safe ground he is spared) and munchers hurt in any
level; World 2's fortress (`--level 18e`) has its own spikes. Its door near the end (`--level 18e --spawn-col 140 --spawn-row 9`,
then Up) leads to a room of spiked blocks that come down a little and go back up (its own
door, back to the fortress, only opens while they are up). Landing on their spikes hurts, but right after
a hit Mario can stand on them and jump off. Caught under one he is pushed out sideways a
pixel at a time, as in any level where Mario ends up inside a block. Whenever Mario changes
form (a power-up, or a hit), everything around him stands still until he is done, as on the
GBA; a hit on Fire or Raccoon Mario stops things for half a second. The fortress's Thwomps wait
in their alcoves until Mario comes close underneath, then drop, landing with a thud that shakes
the screen and a puff of dust, rest a moment and climb back up. They only hurt: stomping, fire and
the tail do nothing to them, but a hammer knocks them out. Its Boos drift after Mario
while he looks away, speeding up with a laugh and a trail behind them, and freeze, hiding
their faces, the moment he turns toward them; they only hurt, and only a hammer or the star
gets rid of them. At its end Boom Boom closes his arena behind Mario
with three pairs of blocks; outside World 1 he crouches only half as long before his big
leap and runs faster once he has been stomped twice. In every level the camera now trails Mario as on the GBA (it scrolls
at most a few pixels a frame, so a strong push leaves him a little ahead of centre),
enemies touch Mario with the GBA's exact boxes, running down a slope into a Goomba or
Koopa hurts instead of stomping it, a newly appeared enemy waits a frame before moving,
and enemies left far behind disappear and come back when Mario returns. In any level,
falling below the screen now ends the life where the GBA does (a little further down than
before). In a window taller or wider than the GBA screen, the far
scenery lines up with the level as it does on the GBA, and continues past the screen's
edges. Worlds 3-8's levels are not
extracted: entering one leaves you on the map. After a life lost in
the airship, the map's airship flies to another spot; walk onto it to board it again (the
iris closes and you are thrown up onto its deck, without the throne room). Not ported: Worlds 5 and
8's own scrolling. Debug: `--map --map-airship 4,3` puts the waiting airship right of START;
`--world 2` starts on World 2's map; `--level 59` starts the desert with the Angry Sun. Debug: `--items
1,2,3,9,c` starts with items (hex ids; in scripts `Q` is the L button), `--form 0-6`.
Debug: `--level c` starts World 1-3; `--level c --spawn-col 104 --spawn-row 21` on the
white block; `--level c --spawn-col 140 --behind` starts behind the scenery near the
trigger.

World 1-4 works as in the ROM. The screen scrolls by itself: the ROM's autoscroll script
(extracted from your ROM) speeds the camera up to half a pixel a frame and stops it at the
end; standing still, Mario is pushed along by the screen's left edge, and he can't run
ahead of its right edge. The wooden lifts drift left until Mario stands on one; then it
stops and falls, faster and faster (up to 4 px a frame), carrying him. Hitting one from
below sends him back down; from the side it blocks him. The red Paratroopa flies up and
down in place (checked frame by frame against the ROM); stomped, it becomes a red Koopa.
The pipe at the end leads to the goal room with its Boomerang Bro. Lift, Paratroopa and
scroll scripts are extracted from your ROM (re-run `sma4-extract`).
The Advance Coin hangs in the air near the start, but only once the game has been beaten
(a new game never shows it). It is solid like a block: you can stand on it and it stops
you from the side. Jump into it from below (anywhere under it): everything stops while
it pops up, flies to the bottom-left corner and lands there in a sparkle, then it stays
as a counter framed by two coin edges with the number of coins still to collect in the
level (44 in World 1-4: coins, coin blocks, in all of the level's areas). Reaching 44
sparkles again and leaves the collected coin, blue, in the frame; if you die then, it
jumps out of the frame and falls away (at once when an enemy killed you, after the death
hop when the clock ran out). The first sparkle stands still while everything waits; the
second one flickers. Small Mario carrying a shell reaches it from lower down. Once hit it
does not come back until the level is started again. Checked frame by frame against the
real game in mGBA.
The game's other Advance Coin (type 0xFD, used outside World 1) carries its own coin
target; once that is met, a picture zooms in and rises from the corner, gives three lives
and ends in a sparkle, as the ROM's routines do frame by frame.
Clearing World 1-4 with 44 coins or more (coin or not, beaten game or not) leaves the
white Toad House on the map, on the spot Mario cleared before 1-4, with its own short jingle
as it appears (the game's sound 9, extracted from your ROM); it sways like the Hammer
Bro. Walking onto it closes the iris on Toad's shop ("Hello! You found my shop of strange
and wonderful things!") with one chest holding a P-Wing (item 8); afterwards the house is
gone and does not come back in that world (checked in mGBA). World 2-2 has a quota of 30
coins with the same reward; World 2's white house (like those of Worlds 4, 6 and 8) holds
an Anchor instead.
Its art is extracted from your ROM (re-run `sma4-extract` for Toad's shop message). Not
ported: the coin ship that other quotas leave.
Debug: `--level d2` starts World 1-4 (`--spawn-col` puts Mario ahead of the scroll);
`--white-house <col>,<row>` puts the white Toad House on a map cell (`--map --white-house
4,3`, then walk right). `--progress 1` makes the game count as beaten, so the Advance Coin
appears (`--level d2
--progress 1 --spawn-col 7`, jump).

World 1-5 works as in the ROM. Its pools are water: Mario swims in them. A strokes up
(speed -0x20 off the bottom, 0x20 more upward in the water, held within +/-0x20), the
water pulls him down slowly (+1 a frame rising, every other frame sinking) and pushes him
back once he rises over 0x14 px above the top of the screen, he swims across at up to 0x18
(8 walking on the bottom) with the ROM's water friction, and the stroke and paddling poses are extracted from
your ROM. Falling in stops the fall (and the motion across); at the surface he bobs and A
does nothing; Up + A jumps out. Going in or out splashes (six steps, extracted from your
ROM), diving in lets out three bubbles, and he breathes out a bubble every 0x80 frames
(0x40 while moving); bubbles rise, sway and pop at the surface. Buzzy Beetles and shells
that fall in splash too and sink slowly (gravity 1, at most 0x10, shells at half speed).
Swimming, the splash, the bubbles and the Buzzy Beetles and kicked shells in the pools
were checked frame by frame against the ROM's own routines run in an emulator.

The camera now scrolls up and down as in the ROM in every level (checked frame by frame
against the ROM's scroll routines over a run through World 1-5): it follows Mario only
when his frame's top leaves a band below the top of the view (0x10-0x30 px in World 1-5),
at a speed set by his vertical speed. In most levels, once it is down at the ground (y 0xF0
or below) it does not follow him up unless he flies; World 1-5's header picks the ROM's
free scroll instead, so the camera follows him back up onto the hills above the cave
(it used to stay down there with Mario off the top of the screen). The mini-fortress, 1-1's
coin room, the Hammer Bro arenas and the Toad Houses use the ROM's third mode: the camera
stays in a strip 0x20 px tall (from the ground line 0xF0, or from the top of the level when
it starts higher up) and moves at most 3 px a frame up and 4 down however fast Mario goes;
the Toad Houses keep it still. Each level's settings
are extracted from your ROM (the level files now carry the scroll mode: re-run
`sma4-extract`). Views taller than the GBA's
show more above, with the bottom of the level kept at the bottom. World 1-5's camera
triggers work on it: over the note-block stretch (two 0xC8 boxes) the camera heads for
the bottom of the level, and near the end (an 0xE0 / 0xE1 band) it stays up while Mario is
above the band's row. Sliding shells keep the ROM's floor speed (0x0C), so they leave
ledges and drop into one-tile gaps as in the ROM. The level files now carry the water
ids, the camera settings and each enemy-list record's extra bytes: re-run
`sma4-extract`.
Debug: `--level 82 --spawn-col 26` starts in the first pool.

World 1's mini-fortress works as in the ROM, from the lava pits to Boom Boom. Podoboos
drop into the lava, wait a random while, then leap back up to where they started, trailing
embers, with a splash going in and coming out; touching one hurts (the star knocks it out).
Roto-Discs circle their blocks, and only hurt. Dry Bones walks and turns at walls; stomped (rising past it does nothing),
it falls into a heap, shakes, and pulls itself together facing you; fireballs and the
raccoon tail do nothing to it. Lava is a pit: fall in and the life is lost. The screen stops
at the wall before the arena; the wooden door (Up in front of it) leads to the room where
the spiked ceiling comes down and goes back up, shaking at each end, with notches to hide
in; its door only opens while the ceiling is up, and leads into the arena. Flying up to the
dark door near the top leads to a secret room with a treasure chest: touch it and the Warp
Whistle rises out and goes into the inventory, and you are back on the map (the fortress not
cleared). In the arena the screen locks, blocks close it behind you one by one and the screen
slides a little; Boom Boom runs at you, leaps now and then, and after each stomp is dazed,
gets up and fights harder (crouching and jumping high, then running faster). Three stomps
(or five fireballs, or a touch with the star once the fight is on) beat him: he bursts in
sparks into a ball, which bounces, and the clock stops; touching the ball plays the
course-clear sequence: about four seconds later "LEVEL CLEARED!" appears, then the line
"(clock) x 100 = ...", and the clock counts into the score (100 points a
second; Mario stands still from the touch on) before the game returns to the map, where the
fortress crumbles to rubble under Mario's card, the map flashes and the fortress's lock opens
in a puff, clearing the path (`--world 2 --map-at 8,5 --map-return 1` shows it on World 2's
map). Podoboos,
Roto-Discs, Dry Bones, Boom Boom and his ball, and the crushing ceiling were checked frame
by frame against the ROM's own routines; all their graphics are extracted from your ROM
(`objects/fortress_*.png`; re-run `sma4-extract`: the level files now carry the tileset's
class).
Debug: `--level 1cb` starts the fortress; `--level 1cb --spawn-col 108` by the wooden door,
`--level 1cb --spawn-col 113 --spawn-row 7` by the dark door, `--level 1cb --spawn-col 130`
before the arena; `--level 1cc --spawn-col 30` in the crushing-ceiling room.

Current state: World 1-1 is drawn natively (Bevy `TilemapChunk`) from the ROM's tiles and
palettes. The player (small, big, raccoon) uses frames extracted from your ROM and the
ROM's movement: walk/run/P-speed, acceleration, jump and gravity, and the P-meter.

Status bar: drawn from the ROM's own status-bar map and tiles (extracted from your ROM):
WORLD, lives (M x n), the clock (300 s in 1-1, one tick per 41 frames, a little slower while the
screen scrolls sideways, as on the GBA; running out costs a life), coins (100 give a life) and the score, plus the P-meter at the bottom. Points
work as in the ROM: stomp chains 100, 200, 400 ... 8000 then 1-UPs, shell and tail
knockouts, 50 per coin, 100 per block coin, 1000 per power-up, with the floating
"100" popups and the zooming "1UP".
Debug: `--popup <1-15>` shows a popup over the player (13 = 1UP).

A game starts on the World 1 map, rebuilt from your ROM's own map data: the tile grid,
its animation (bushes sway, coins spin, flags wave, the water flows; 4 frames of 17), the
"WORLD 1 / MARIO x n" panel and the status bar. As in the ROM, a world start (a new game,
CONTINUE) then closes the panel's window and brings Mario in with eight spinning stars:
the circle grows out from the middle of the screen, then shrinks while flying to START,
and Mario appears where it closes (stars extracted from your ROM, `map/world1_stars.png`;
re-run `sma4-extract`). After a lost life only the panel shows. Walk Mario with
the arrows: each press moves him from spot to spot along the paths (2 px per frame, as in
the ROM; holding the pad stops at the next spot), and on a level he hasn't cleared he can
only go back the way he came. X (A) on a level closes the iris on him and starts it:
1-1 to 1-6 and the mini-fortress are extracted (`sma4-extract` now builds every course
level the map can enter). Clearing a level returns to the map with the panel replaced by
the ROM's "M" tile (fortress: rubble): Mario shows as an "M" card that flips over the
panel, the map's Hammer Bros take a walk, the status bar slides up from the bottom and,
after a short pause, the map takes input again (about 2.5 s, as in the ROM; the same
sequence follows a Toad House, the spade game, a won battle and a lost life); dying plays the ROM's death hop and returns to the
map with one life less and the panel shown again; losing the last life shows the sliding
GAME OVER screen, then the GAME OVER menu on the dimmed map: CONTINUE (5 lives, score kept)
or QUIT (the title screen, below). CONTINUE plays the
ROM's sequence: the panel's window closes (8 px a side per frame), the map lights up, and
Mario, spinning round (left, front, right, back, 2 frames each), flies in a straight line
from the level he died in back to the checkpoint in 32 frames: START, or the last level
he cleared. Then the map starts over with the "WORLD 1" panel; levels and the fortress
stay cleared, Toad houses and the spade panel come back. Debug: `--map-at <col>,<row>`
puts Mario on a map cell.

The King's castle (World 1, in progress): entering it shows the throne room, where Toad
hops in panic beside the King (turned into a creature) and the message box types out his
plea; the status bar hides the clock there. After about 7 seconds A leaves: "MARIO
START!", the iris, and the intro, where Mario runs, jumps onto the rising anchor and is
lifted to the airship, landing on its deck with the clock running from 300. In the intro
hazy clouds drift over the castle wall, behind the level. On the deck the storm clouds
drift left by themselves in bands, slower towards the bottom; lightning flashes the sky
at random (the first flash turns it from the level's colours to the dark night), and the
white clouds in front are see-through and speed up with the deck. The deck
scrolls by on its own. Its diagonal cannons fire cannonballs every 135 frames once on
screen, the rotating cannon fires two opposite balls every 61 frames, its barrel turning
between a + and an x three frames into each turn, and the blasters send Bullet Bills
toward Mario (not while he stands right next to one); each shot puffs smoke.
Cannonballs hurt from the side; landing on one bounces Mario, sends it falling and scores
the stomp chain just above it. A ball meeting a kicked shell stops and falls (the shell
scores and slides on), and knocks a carried shell out of Mario's hands. (Grab blocks, the white blocks Mario
pulls out with B, carries and throws, are ported too, though World 1 has none: they shatter
on a wall and go up in smoke if held too long.) A
Bullet Bill rides the deck's rise and fall, is knocked out by a stomp and shrugs off
fireballs. The propellers turn under the hull. At the end a pipe leads down into Larry Koopa's cabin. Larry walks toward
Mario, hops now and then, and every so often stops, raises his wand and casts three magic
rings that fly at where Mario is (aimed only roughly, as on the GBA; they hurt). Landing
on him counts a hit: he spins in his shell for about two seconds, then hops after Mario
until he climbs out; a spinning shell bounces Mario off sideways if he lands on it and
hurts if he walks into it. Ten fireballs also beat him, each one making him flash. After
three hits the clock stops: he lands, spins for a while, then flies up and off the top of
the screen, and the magic wand drops from the top of the room, spinning, and bounces
twice before it rests on the floor. A fireball or a swipe of the raccoon tail knocks it
back up (higher with each hit before it lands again), sparkling as it flies; the tail's
hit shows its little flashing star. Being pushed
into a wall by his spinning shell puts Mario right back out on the 16 px grid, as on the
GBA. Anything else still in the room when he is beaten, or when the wand is caught, goes
up in a puff of smoke. Mario catches the wand on
touch: the clock stops and he holds the wand (flashing) over his head; after about 4.5
seconds "LEVEL CLEARED!" appears, half a second later the line "(clock) 287 x 200 =
57400", and then the clock counts into the score at 200 points a second, the line
counting down to 0 while the status bar keeps the time it stopped at. Then the texts go
and the cabin flickers away, faster and faster, into black; clouds start rising past
Mario, the sky fades in to light blue, and Mario, still holding up the wand, falls out of
the bottom of the screen, which ends the level. Re-run `sma4-extract` for the sky's lightning pictures and the
intro's clouds.

After the fall the screen fades to black and the throne room comes back with the King
changed back: it fades in, the wand Mario sent flies in from the top, bounces off the
floor into the King's hand, Toad hops for joy, and Mario drops in from above and lands. A
ten-row box opens and the King thanks him ("Oh, splendid! Splendid! I am back to my old
self again..."; the message depends on Mario's form). After a pause the room fades out to
the Princess's letter, which fades in with her stamp blinking and the jewel she sends
blinking once it is in; the jewel goes into your items. A or B closes the letter (its
colours fade out) and "WORLD 1 CLEAR!" shows the castle with its flag waving and clouds
drifting by; the window asks whether to save (Yes shows "Saving...", but the port keeps no
saves). Then World 2's map starts with its "WORLD 2" panel. The throne rooms and the save
screen show the map's status bar, as in the ROM. All of it is drawn from your ROM (re-run
`sma4-extract`: new player poses, the King's messages for each form).
Debug: `--map --map-at 12,7` starts on the castle; `--level 213` starts in Larry's cabin
(`--wand` also drops the wand at once); `--ending` starts the castle's end (with any
`--level`, e.g. `--level 213 --ending`). During any clock tally (goal, fortress, wand) the status
bar's clock now holds the time it stopped at, as in the ROM.
Debug: `--map` starts on the map even with other debug options, `--lives <n>` sets the
lives, `--cleared <col>,<row>` marks a map spot cleared (e.g. `--cleared 4,1` for 1-1).

QUIT goes back to the title screen as in the ROM. The screen fades out (the ROM takes 4 off
each colour channel every other frame, 8 times; drawn here as a darkening overlay), then
the Super Mario Bros. 3 title comes up from black: the red curtain rises, Mario and Luigi
walk in place beneath it, and their scene plays on the stage: the logo drops in and shakes,
a Goomba, a mushroom and Koopa shells drop onto the stage, a Super Leaf turns Mario into a
raccoon, and the two kick and carry a shell back and forth. Then Koopas walk by under
"(c) 1988-2003 Nintendo" while the logo's colours cycle. A or Start skips the scene; on the
title it opens "Select a File" (three new files: the port keeps no saves, so Erase File
only buzzes), then "Select a Mode"; B goes back to the title. Choosing fades the screen out
into a new game on World 1's map. Left alone, the title times out after about 51 seconds
and the scene plays again. The port draws this screen the way the GBA would (text BGs,
sprites, the brightness fades) from the video state the ROM's own code sets, and it was
checked frame by frame against the ROM in an emulator: sprites, palettes, scroll,
brightness, BG maps and the players' tiles match for the whole scene, skipping, the menus
and the timeout (only the black frames while the ROM unpacks the screen differ). Graphics,
maps, palettes and tables come from your ROM (`screens/title.bin`; re-run `sma4-extract`).
Not ported: music, two players (MARIO & LUIGI starts a one-player game), saving,
B back to the SMA4 game select, the e-Reader. Colours use the same brightness curve as the
rest of the port (the GBA's). Debug: `--title` starts on the
title screen.

World 1's Hammer Bro works as in the ROM. On the map he stands by the bridge, stepping
from side to side, until you lose a life: then Mario goes back to the last level he cleared
(as after any death) and the Hammer Bro walks off: a step or two along the paths, picking
his way with the game's own random bytes, never stopping on a level panel, a Toad House or
START. Meeting him on a path junction starts a battle at once (no iris) in a one-screen
arena: he walks to and fro, jumps up through a row of bricks and hops down again, and
throws spinning hammers that fly in an arc. Knock him out (stomp, fire, tail, star) and once
his hammers are gone a chest drops in on the far side; it holds a Starman. Back on the map
the junction is the checkpoint and, after a short wait, the Hammer Bro vanishes in a puff of
smoke that shrinks away over Mario's spot (Mario shows as an "M" card meanwhile). Lose and he stays. His moves on the
map, the fight and the hammers were checked frame by frame against the real game in mGBA.
Graphics (the Bro, the hammer, the chest, his map sprite) are extracted from your ROM; the
two arenas (levels 0x4E / 0x4F) too: re-run `sma4-extract`.
Debug: `--map --map-bro 4,3` puts him on the junction right of START; `--level 4e` starts
the arena.

The spade panel's bonus game works as in the ROM. Entering it shows Toad's room: Mario
stands at the door, the message box opens a row a frame and Toad's message prints a letter
every 4 frames ("Line up the pictures and get a prize! You only get one try."). Once the
box is open, A starts the game: the room fades out, the screen comes back up on three
rows of pictures (mushroom, flower, star) sliding past at their own speeds, the middle one
the other way. A stops the top row, then the middle, then the bottom, each after a random
delay: a stopping row slows down, snaps onto a picture and wobbles there for a moment. If
the middle and bottom rows show the top row's picture (either of the two mushrooms), you
win its lives: 2 for the mushroom, 3 for the flower, 5 for the star (7, then 10, for the
star on a second and third win in a row). The "nUP" sprite rises over the pictures, the
icons behind sparkle, and the lives are counted in one every 0x20 frames; then the screen
fades out and the panel turns into the done tile. Three wins in a row bring a bonus round
whose rows all show the same picture (2, 3, 5, 7 or 10 lives, by the points the wins added
up), with Toad's message telling you so; a loss or a game over starts the streak over.
Checked frame by frame against the ROM's own room and slot routines (900 games, every
prize). Room, Toad, messages, pictures, icons, frame and prize sprites are extracted from
your ROM (re-run `sma4-extract`). The way in is the ROM's: after the map's iris the screen
stays black, then an iris opens on Toad's room from the middle of the screen (timings from
mGBA). The spade panel on the map shows the streak: a heart after one win, a club after
two, a diamond from three, as the ROM draws them. Not ported: the music.
Debug: `--spade` starts in Toad's room, `--streak <n>` sets the wins in a row so far (3-7:
the bonus rounds; also the map's suit, e.g. `--map --streak 1`).

Power-ups transform Mario as in the ROM: the mushroom plays the 12-step grow animation
(small, middle and big poses alternating, 4 frames each, extracted from your ROM), a hit
while big plays it backwards, and the Super Leaf turns Mario into a raccoon behind the
ROM's puff of smoke (23 frames). Mario and the clock stop meanwhile, and hits are ignored.

Raccoon: a big player hitting a ? block gets a Super Leaf, which pops up and sways down.
Run with Z held until the P-meter is full, jump with X and keep tapping X to fly (about
4 s); tapping X while falling glides. Z taps whip the tail: it knocks out Goombas, flips
Koopas over and bumps blocks in front of you; every enemy it hits flashes the small star by
the tail, as on the GBA (each level's OBJ graphics: re-run `sma4-extract`). A hit turns raccoon into big.
`sma4-extract` builds levels by running the ROM's own object generators and graphics
loader in an emulator; porting those routines to Rust will remove the Unicorn dependency.
Graphics browser: PgUp/PgDn to switch sheets. `SMA4_DUMP_OBJ=<dir>` makes `sma4-extract`
also dump OBJ VRAM (once per palette) for finding sprite tiles.

## Sound effects

The game's sound effects play as the ROM starts them: jumps, stomps, kicks, coins, blocks
(bump, an item coming out, bricks breaking), power-ups, hits, pipes and doors, fireballs,
the course clear and its cards, the clock's hurry, the extra lives; on the map Mario's
moves, a blocked way, entering a spot, the stars, the walkers, the airship, the card
flipping over a cleared panel, the item panel; the text letters of Toad and the King, the
title screen's and the menus' sounds, the spade game, the fortress (Podoboos, Boom Boom,
the chest), Larry and his wand, the airship's guns and its thunder. All 134 effects are
rendered from your ROM by its own sound driver, its PCM output mixed with the four PSG
channels (squares, wave, noise) synthesized from the registers the driver writes (the
jump's rendering checked against mGBA's audio). Re-run `sma4-extract`. Effects play from
where they happen, as in the ROM: a stomp on the left of the screen comes from the left
speaker, one on the right from the right, and things just off the screen fade out over
0x80 px, as quietly as the ROM's driver plays them (the menus' sounds stay in the middle);
checked against the ROM's own driver.
Not ported: the music.

