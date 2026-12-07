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

/// The ids started in a frame, as a set (a second start of an id in the same frame is the
/// same sound).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sounds([u64; 4]);

impl Sounds {
    pub fn play(&mut self, id: u8) {
        self.0[id as usize >> 6] |= 1 << (id & 63);
    }

    pub fn play_all(&mut self, ids: &[u8]) {
        for &id in ids {
            self.play(id);
        }
    }

    /// The ids, lowest first, and the set emptied.
    pub fn take(&mut self) -> Vec<u8> {
        let out = (0..=255u8).filter(|&id| self.0[id as usize >> 6] >> (id & 63) & 1 != 0).collect();
        *self = Self::default();
        out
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
        assert_eq!(s.take(), vec![0x3E, 0x49, 0x4C]);
        assert!(s.take().is_empty());
    }
}
