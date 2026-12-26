//! Sound effects the game starts (the ROM's ids, 0x080E7D54's argument; the host plays the
//! renderings `sma4_assets::sound` holds). `Sounds` collects the ids a part of the game
//! (the player, the map) starts in a frame; `Game::step` gathers them into `Game::sounds`.

/// The player's (0x08096F9C on A, the jump's start).
pub const JUMP: u8 = 0x49;
/// The frog's hop on land (0x080964C4).
pub const FROG_HOP: u8 = 0x42;
/// A swimming stroke (0x080974C8 on A; the frog swimming 0x08096588 every 32 frames, 16
/// with A).
pub const SWIM: u8 = 0x47;
/// The raccoon's tail: a wag in the air (0x080981C4, A while the jump's sound is over) or
/// a whip (0x080984E8).
pub const TAIL: u8 = 0x4D;
/// A power-up taken (0x0806AF28: both).
pub const POWER_UP: [u8; 2] = [0x4E, 0x40];
/// A power-up taken in the form it gives (0x0806B158 / 0x0806B1E4 / 0x0806B254).
pub const POWER_KEPT: u8 = 0x38;
/// A puff of smoke round the player: a suit (0x0806B254, 0x0806B014), the Tanooki's
/// statue (0x08097FE0 / 0x0809811C); on the map, a map object leaving or a cleared panel
/// flipping (0x0800F8C8).
pub const PUFF: u8 = 0x4B;
/// The Starman taken (0x0806B058).
pub const STAR: u8 = 0x3A;
/// Hurt down a form (0x0804A5F4: both), or out of a suit (`SUIT_LOST`).
pub const HURT: [u8; 2] = [0x3E, 0x4C];
pub const SUIT_LOST: u8 = 0x4F;
/// A life lost (0x0804A474).
pub const DEATH: u8 = 0x3D;
/// Into a pipe (0x0809BCB8) and out of one (0x0809F2B8).
pub const PIPE: u8 = 0x4C;
/// Through a door (0x0809588C).
pub const DOOR: u8 = 0x62;
/// Out of the water, rising (0x0809F4C8 with the speed byte negative).
pub const SPLASH: u8 = 0x41;
/// A fireball or a hammer thrown (0x0808BFEC).
pub const FIREBALL: u8 = 0x59;
/// A coin: collected from a tile (0x0809A450), out of a block (0x0808A62C), the clock's
/// tally (0x080044B8), the goal's coins (0x0806833C).
pub const COIN: u8 = 0x5F;
/// A bump: a block hit from below (0x08084EB8), a shell or a fireball against a wall
/// (0x08042EB4, 0x0808E9B0); on the map, a way that is blocked (0x08010E20).
pub const BUMP: u8 = 0x60;
/// An item coming out of a block (0x080A077C, 0x080A1634).
pub const SPROUT: u8 = 0x2D;
/// A stomp (0x08048B3C).
pub const STOMP: u8 = 0x7E;
/// A kick or a knock-out (0x080436A0, 0x08043434, 0x0808B2F0); a projectile turning into a
/// puff on a star-powered player (0x0808CAEC).
pub const KICK: u8 = 0x7F;
/// An extra life from a popup (0x080684D4 adds the lives 0x08093B5C left in +0xE00).
pub const ONE_UP: u8 = 0x20;
/// The coin counter passing 99: a life (0x08003E84: both).
pub const COINS_100: [u8; 2] = [0x20, 0x37];
/// The P-switch pressed (0x0809A450).
pub const P_SWITCH: u8 = 0x67;
/// The clock reaching 100 (0x080044B8).
pub const HURRY: u8 = 0x23;
/// One of the goal's coins (the objects turned into coins) paid out (0x0808EFD4).
pub const GOAL_COIN: u8 = 0x12;
/// The goal touched: the course clear (0x080684D4: both), and a row of three alike cards.
pub const COURSE_CLEAR: [u8; 2] = [0x3B, 0x5E];
pub const CARDS_MATCH: u8 = 0x21;
/// On the map: a move starting (0x0801112C), entering a spot (0x0800E1C4: both), the item
/// panel (0x0800D5B4), Mario carried back (0x0800ECFC, every 4 frames), the walkers'
/// moves (0x08031558, every 4 frames), a refused spot (0x0801112C).
pub const MAP_MOVE: u8 = 0x45;
pub const MAP_ENTER: [u8; 2] = [0x3F, 0x0C];
pub const MAP_PANEL: u8 = 0x1E;
pub const MAP_FLY: u8 = 0x4D;
pub const MAP_WALKERS: u8 = 0x7D;
/// A coin quota's reward appearing on the map (0x08032CF4 / 0x08032EC0): a jingle in
/// slot 0, below the effects' ids.
pub const COIN_REWARD: u8 = 9;
/// A fortress lock opening on the map (0x08010628).
pub const LOCK_OPEN: u8 = 9;
/// A fortress crumbling to rubble on the map (0x0800F8C8).
pub const MAP_CRUMBLE: u8 = 0x19;
/// The stars bringing Mario in at a world's start (0x0802FF40).
pub const MAP_STARS: u8 = 0x22;
/// The map's airship setting off after a death in it (0x08030978).
pub const AIRSHIP: u8 = 0x17;
pub const REFUSED: u8 = 0x1A;

/// A letter of a message printed (the throne rooms 0x08094040 / 0x08029B44, Toad's
/// 0x0806E490, the spade room's 0x080330B8): not a skip, a new line or the end.
pub const LETTER: u8 = 0x1B;
pub fn is_letter(b: u8) -> bool {
    !matches!(b, 0xF0 | 0xFE | 0xFF)
}
/// The wand bouncing: Larry's (0x0808E930 bumped, 0x0808D108 its first bounce), the
/// restored throne room's off the floor (0x0802A404).
pub const WAND_BOUNCE: u8 = 0x58;
/// Menus: a window opening (0x08039C30's prompt, the game-over menu 0x08012458), the
/// cursor moving, Yes / No (the save prompt, 0x0803AE48).
pub const WINDOW: u8 = 0x10;
pub const CURSOR: u8 = 0x45;
pub const YES: u8 = 0x0F;
pub const NO: u8 = 0x0E;
/// The title screen's confirm (A / Start: 0x0802C0EC, 0x0802C72C, 0x0802CB90, 0x0802DDEC);
/// its back (B) is `NO`, its buzzer `REFUSED`.
pub const CONFIRM: u8 = 0x21;
/// The game-over menu's choice (0x08012FE4: A / Start).
pub const MENU_SELECT: u8 = 0x5F;

/// A clock tally emptied the clock (0x08066F08: the goal, the fortress's ball, the wand).
pub const TALLY_END: u8 = 0x1F;

/// The fortress: a Podoboo out of the lava (0x0805548C); Boom Boom's intro block
/// (0x0806D280) and his burst into the ball (0x0806C9FC); the chest appearing
/// (0x08069DBC), opened (0x08069C54: both), its item done rising (0x08069AC8).
pub const PODOBOO: u8 = 0x8E;
pub const BOOM_BOOM_BLOCK: u8 = 0x57;
pub const BOOM_BOOM_BURST: u8 = 0x5A;
pub const CHEST_APPEAR: u8 = 0x6D;
pub const CHEST_OPEN: [u8; 2] = [0x6E, 0x6F];
pub const CHEST_ITEM: u8 = 0x1D;

/// Larry: the spin in his shell (0x08072954, every 10 frames), landing hard
/// (0x0807244C: speed above 0x1F; also the crusher's thud). A ring cast plays `PUFF`
/// (0x08072268), flying off `AIRSHIP` (0x08073124).
pub const LARRY_SPIN: u8 = 0x8C;
pub const THUD: u8 = 0x6B;

/// A Toad House: the chest's item coming out (0x0804A9A0), got (0x0804FFFC).
pub const HOUSE_ITEM: u8 = 0x1C;
pub const HOUSE_GOT: u8 = 0x11;

/// The spade game: the rows ticking (0x08033B5C), a row stopping (0x08033D30), a prize of
/// more than one life (0x0803446C; each life then `ONE_UP`); no match is `REFUSED`.
pub const SPADE_TICK: u8 = 0x26;
pub const SPADE_STOP: u8 = 0x1C;
pub const SPADE_PRIZE: u8 = 0x36;

/// A Bro letting go of a hammer or a boomerang (0x0808C9AC); a boomerang's whirr is
/// `LARRY_SPIN` (0x0808D378).
pub const BRO_THROW: u8 = 0x8D;

/// Where a sound's position comes from: 0x080E7D54's second argument, `&0x03002D7C` (the
/// caller's screen x there, s16) or null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundX {
    /// The caller leaves 0x03002D7C as the last one set it (most menus, the map's panel,
    /// the death).
    #[default]
    Inherit,
    /// The caller writes this screen x first: the player's +0x14 (frame x - camera x
    /// 0x03003750), an object's x >> 8 - camera x, 0x78 (the screen's middle) in menus.
    At(i16),
    /// A null position (0x0806853C, 0x08011348, ...): the middle, full volume.
    Null,
}

impl SoundX {
    /// A screen x as the ROM stores it (a halfword).
    pub fn at(x: i32) -> Self {
        Self::At(x as i16)
    }
}

/// The screen x menus write before their sounds (0x0802CB90, 0x0802D1D4, 0x0802DDEC):
/// the middle, pan 0x40.
pub const MENU_X: i32 = 0x78;

/// A sound as the ROM starts it: its id and the position 0x080E7D54 reads (None: null).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundStart {
    pub id: u8,
    pub x: Option<i16>,
}

/// 0x080E7C80: the pan a positioned sound starts with (driver command 0x101), 0 (left)
/// to 0x7F (right) from the position's screen x; 0x40 (the middle) with none. The PCM
/// mixer (0x080E849C) weighs left by 0x7F - pan and right by pan; the PSG (0x080E9070)
/// plays on both sides at 0x40, else on the left below it or the right above it.
pub fn pan(x: Option<i16>) -> u8 {
    let Some(x) = x else { return 0x40 };
    let x = x as i32;
    if x < -0x150 {
        0
    } else if x < 0x3C {
        ((x >> 3) + 0x2A) as u8
    } else if x < 0xB4 {
        (((x - 0x3C) >> 2) + 0x31) as u8
    } else if x > 0x233 {
        0x7F
    } else {
        (((x - 0xB4) >> 3) + 0x4F) as u8
    }
}

/// 0x080E7CDC: the volume a positioned sound starts with (driver command 0x102), 0x80
/// (full) on the screen (x 0..0xF0), fading to 0 over 0x80 px beyond either edge; 0x80
/// with no position.
pub fn volume(x: Option<i16>) -> u8 {
    let Some(x) = x else { return 0x80 };
    let x = x as i32;
    if !(-0x80..=0x170).contains(&x) {
        0
    } else if x < 0 {
        (x + 0x80) as u8
    } else if x < 0xF1 {
        0x80
    } else {
        (0x170 - x) as u8
    }
}

/// The sounds a part of the game (the player, the map, a scene) starts in a frame, in
/// call order; a second start of an id in the same frame is the same sound (the first
/// one's position kept). A fixed array, so the parts that hold one stay `Copy`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sounds {
    started: [(u8, SoundX); SOUNDS_MAX],
    len: u8,
}

/// More than any part starts in one frame (the driver has 20 slots, 0x030000A0).
const SOUNDS_MAX: usize = 16;

impl Sounds {
    pub fn play(&mut self, id: u8) {
        self.play_x(id, SoundX::Inherit);
    }

    /// Started with the screen x `x` written to 0x03002D7C.
    pub fn play_at(&mut self, id: u8, x: i32) {
        self.play_x(id, SoundX::at(x));
    }

    pub fn play_x(&mut self, id: u8, x: SoundX) {
        let n = self.len as usize;
        if n < SOUNDS_MAX && !self.started[..n].iter().any(|&(i, _)| i == id) {
            self.started[n] = (id, x);
            self.len += 1;
        }
    }

    pub fn play_all(&mut self, ids: &[u8]) {
        for &id in ids {
            self.play(id);
        }
    }

    /// The ids, in call order, and the set emptied.
    pub fn take(&mut self) -> Vec<u8> {
        self.drain().into_iter().map(|(id, _)| id).collect()
    }

    /// The ids with their positions, and the set emptied.
    pub fn drain(&mut self) -> Vec<(u8, SoundX)> {
        let out = self.started[..self.len as usize].to_vec();
        *self = Self::default();
        out
    }
}

/// `Game::sounds`: the ids started this frame (it derefs to them) with their positions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundLog {
    ids: Vec<u8>,
    xs: Vec<SoundX>,
}

impl std::ops::Deref for SoundLog {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.ids
    }
}

impl SoundLog {
    pub fn push(&mut self, id: u8) {
        self.push_x(id, SoundX::Inherit);
    }

    /// Started with the screen x `x` written to 0x03002D7C.
    pub fn push_at(&mut self, id: u8, x: i32) {
        self.push_x(id, SoundX::at(x));
    }

    pub fn push_x(&mut self, id: u8, x: SoundX) {
        self.ids.push(id);
        self.xs.push(x);
    }

    pub fn clear(&mut self) {
        self.ids.clear();
        self.xs.clear();
    }

    /// The starts in call order, each with the position 0x080E7D54 reads: `x` (0x03002D7C)
    /// takes every written one in turn and keeps the last for the next frame.
    pub fn resolve(&self, x: &mut i16) -> Vec<SoundStart> {
        self.ids
            .iter()
            .zip(&self.xs)
            .map(|(&id, &sx)| {
                let pos = match sx {
                    SoundX::Inherit => Some(*x),
                    SoundX::At(v) => {
                        *x = v;
                        Some(v)
                    }
                    SoundX::Null => None,
                };
                SoundStart { id, x: pos }
            })
            .collect()
    }
}

impl Extend<u8> for SoundLog {
    fn extend<I: IntoIterator<Item = u8>>(&mut self, iter: I) {
        for id in iter {
            self.push(id);
        }
    }
}

impl Extend<(u8, SoundX)> for SoundLog {
    fn extend<I: IntoIterator<Item = (u8, SoundX)>>(&mut self, iter: I) {
        for (id, x) in iter {
            self.push_x(id, x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_collect_once_and_empty() {
        let mut s = Sounds::default();
        s.play(JUMP);
        s.play_all(&HURT);
        s.play(JUMP);
        assert_eq!(s.take(), vec![0x49, 0x3E, 0x4C]);
        assert!(s.take().is_empty());
    }

    #[test]
    fn a_second_start_keeps_the_first_position() {
        let mut s = Sounds::default();
        s.play_at(JUMP, 0x30);
        s.play_at(JUMP, 0x90);
        s.play(COIN);
        assert_eq!(s.drain(), vec![(JUMP, SoundX::At(0x30)), (COIN, SoundX::Inherit)]);
    }

    /// 0x080E7C80 / 0x080E7CDC at their edges (the decompiled bounds).
    #[test]
    fn pan_and_volume_follow_the_screen_x() {
        let p = |x: i16| pan(Some(x));
        let v = |x: i16| volume(Some(x));
        assert_eq!((pan(None), volume(None)), (0x40, 0x80));
        assert_eq!((p(-0x151), p(-0x150), p(-1), p(0), p(0x3B)), (0, 0, 0x29, 0x2A, 0x31));
        assert_eq!((p(0x3C), p(0x78), p(0xB3), p(0xB4)), (0x31, 0x40, 0x4E, 0x4F));
        assert_eq!((p(0x233), p(0x234), p(i16::MAX)), (0x7E, 0x7F, 0x7F));
        assert_eq!((v(-0x81), v(-0x80), v(-1), v(0), v(0xF0)), (0, 0, 0x7F, 0x80, 0x80));
        assert_eq!((v(0xF1), v(0x16F), v(0x170), v(0x171)), (0x7F, 1, 0, 0));
    }

    /// 0x03002D7C keeps the last position written, across frames; a null one is the
    /// middle and does not change it.
    #[test]
    fn an_inherited_position_is_the_last_one_written() {
        let mut x = 0x50;
        let mut log = SoundLog::default();
        log.push(COIN);
        log.push_at(JUMP, 0x20);
        log.push_x(DEATH, SoundX::Null);
        log.push(BUMP);
        let s = log.resolve(&mut x);
        let xs: Vec<_> = s.iter().map(|s| s.x).collect();
        assert_eq!(xs, vec![Some(0x50), Some(0x20), None, Some(0x20)]);
        assert_eq!(x, 0x20);
        assert_eq!(&*log, &[COIN, JUMP, DEATH, BUMP]);
        log.clear();
        log.push(KICK);
        assert_eq!(log.resolve(&mut x)[0].x, Some(0x20), "next frame");
    }
}
