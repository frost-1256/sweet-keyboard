//! Guesses whether the engine is composing or converting, for engines that
//! do not report it (everything but Sweet IME). Apps that draw the preedit
//! themselves leave `UpdatePreeditArea` empty, so the keys the keyboard sent
//! are the main clue.

use sweet_keyboard_layout::keysym;

#[derive(Clone, Debug, Default)]
pub struct Guess {
    /// Letters were typed since the last commit.
    typed: bool,
    /// Space was pressed while composing.
    converting: bool,
    candidates: bool,
    preedit: bool,
}

impl Guess {
    /// The keyboard sent `keysym` (press and release).
    pub fn key(&mut self, keysym: u32) {
        match keysym {
            keysym::SPACE if self.composing() => self.converting = true,
            keysym::RETURN => self.reset(),
            // Letters, digits and punctuation join the reading.
            0x21..=0x7e => {
                self.typed = true;
                self.converting = false;
            }
            _ => {}
        }
    }

    /// A candidate was picked, which commits it.
    pub fn selected(&mut self) {
        self.reset();
    }

    /// The input method or its mode changed.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn candidates(&mut self, shown: bool) {
        self.candidates = shown;
    }

    pub fn preedit(&mut self, shown: bool) {
        self.preedit = shown;
    }

    pub fn composing(&self) -> bool {
        self.typed || self.candidates || self.preedit
    }

    /// (composing, converting) for the Space and Enter labels.
    pub fn state(&self) -> (bool, bool) {
        let composing = self.composing();
        (composing, composing && self.converting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_then_space_then_enter() {
        let mut g = Guess::default();
        assert_eq!(g.state(), (false, false));
        g.key('k' as u32);
        g.key('a' as u32);
        assert_eq!(g.state(), (true, false));
        g.key(keysym::SPACE);
        // Mozc closes its candidate list on the first conversion.
        g.candidates(false);
        assert_eq!(g.state(), (true, true));
        g.key(keysym::RETURN);
        assert_eq!(g.state(), (false, false));
    }

    #[test]
    fn a_space_without_a_reading_is_a_space() {
        let mut g = Guess::default();
        g.key(keysym::SPACE);
        assert_eq!(g.state(), (false, false));
    }

    #[test]
    fn typing_after_converting_starts_a_new_reading() {
        let mut g = Guess::default();
        g.key('a' as u32);
        g.key(keysym::SPACE);
        g.key('i' as u32);
        assert_eq!(g.state(), (true, false));
    }

    #[test]
    fn picking_a_candidate_commits() {
        let mut g = Guess::default();
        g.key('a' as u32);
        g.candidates(true);
        g.selected();
        g.candidates(false);
        assert_eq!(g.state(), (false, false));
    }

    #[test]
    fn suggestions_count_as_composing() {
        let mut g = Guess::default();
        g.candidates(true);
        assert_eq!(g.state(), (true, false));
    }
}
