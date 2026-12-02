//! The keyboard model of Sweet Keyboard: pages, key geometry, touch
//! handling and the keys sent to Fcitx5. It knows nothing about drawing or
//! windows, so it is tested on any platform.
//!
//! Layouts, sizes and touch behavior follow the Android keyboard of Sweet
//! IME (`android/app/src/io/github/sweetime/KeyboardView.java`). Geometry is
//! in density-independent pixels (dp); the view scales it.

pub mod keysym;

/// A rectangle in dp.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn center_x(&self) -> f32 {
        (self.left + self.right) / 2.0
    }

    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    /// The squared distance from (x, y) to the rectangle, 0 inside it.
    fn distance2(&self, x: f32, y: f32) -> f32 {
        let dx = (self.left - x).max(x - self.right).max(0.0);
        let dy = (self.top - y).max(y - self.bottom).max(0.0);
        dx * dx + dy * dy
    }
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// A letter or punctuation of the letters page; Shift applies to letters.
    Char(char),
    /// A character of the symbol and number pages, typed as it is.
    Symbol(char),
    Shift,
    Backspace,
    Enter,
    Space,
    Left,
    Right,
    /// Switches between Japanese and English (the globe key).
    Mode,
    Symbols,
    MoreSymbols,
    Letters,
    Numpad,
}

/// One key on the current page.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub label: &'static str,
    pub code: Code,
    /// Width in key units; a row of ten letters is ten units.
    pub width: f32,
    /// Shown small in the corner and typed by a long press.
    pub hint: Option<char>,
    /// Drawn in the function key color.
    pub func: bool,
    /// Where the key is, after [`Keyboard::layout`].
    pub rect: Rect,
}

impl Key {
    fn new(label: &'static str, code: Code, width: f32) -> Self {
        Self {
            label,
            code,
            width,
            hint: None,
            func: false,
            rect: Rect::default(),
        }
    }

    fn func(mut self) -> Self {
        self.func = true;
        self
    }

    /// Shift, Backspace, the page keys and Enter, besides keys marked so.
    pub fn is_function(&self) -> bool {
        self.func
            || matches!(
                self.code,
                Code::Shift
                    | Code::Backspace
                    | Code::Symbols
                    | Code::MoreSymbols
                    | Code::Letters
                    | Code::Enter
            )
    }

    pub fn is_letter(&self) -> bool {
        matches!(self.code, Code::Char(c) if c.is_ascii_lowercase())
    }

    /// Shows the enlarged preview above the finger while pressed.
    pub fn previews(&self) -> bool {
        matches!(self.code, Code::Char(_) | Code::Symbol(_))
    }

    /// Backspace and the arrows act on press and repeat while held.
    pub fn repeats(&self) -> bool {
        matches!(self.code, Code::Backspace | Code::Left | Code::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Letters,
    Symbols,
    MoreSymbols,
    Numpad,
}

/// Keyboard settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// A row of digits above the letters (otherwise digits are long-press hints).
    pub number_row: bool,
    /// Row height in dp: 53, 58 or 64 on Android.
    pub row_height: f32,
    /// Width of the comma and period keys in key units (0.85, 1 or 1.35).
    pub punctuation_width: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            number_row: false,
            row_height: 58.0,
            punctuation_width: 1.0,
        }
    }
}

/// The icons drawn instead of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Shift,
    ShiftOn,
    CapsLock,
    Backspace,
    Return,
    Left,
    Right,
    Globe,
    Undo,
}

/// How a key looks now.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Text(String),
    Icon(Icon),
    /// "12 / 34" on two lines.
    Numpad,
}

/// What the keyboard asks the frontend to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// Press and release a key (`ProcessKeyEvent` twice).
    Key { keysym: u32, state: u32 },
    /// A half-width space in Japanese (Sweet IME's `HalfSpace`; Shift+Space elsewhere).
    HalfSpace,
    /// Switch between Japanese and English (`Zenkaku_Hankaku` for most engines).
    ToggleMode,
}

impl Output {
    fn key(keysym: u32) -> Self {
        Output::Key { keysym, state: 0 }
    }
}

/// A long press types the hint after this long.
pub const LONG_PRESS_MS: u64 = 350;
/// Two Shift taps within this long turn on Caps Lock.
pub const DOUBLE_TAP_MS: u64 = 350;
/// The first repeat of a held key comes after this long.
pub const REPEAT_DELAY_MS: u64 = 400;
/// The space bar moves the caret one character per this many dp of swipe.
pub const SWIPE_STEP_DP: f32 = 14.0;

/// The pressed key and what the press has done so far.
#[derive(Clone, Debug)]
struct Press {
    pointer: u64,
    key: (usize, usize),
    swipe_x: f32,
    swiped: bool,
    long_pressed: bool,
    /// The key already acted (repeat, long press, swipe): releasing types nothing.
    used: bool,
    long_press_at: Option<u64>,
    repeat_at: Option<u64>,
}

/// The keyboard: its pages, state and the press in progress.
#[derive(Clone, Debug)]
pub struct Keyboard {
    rows: Vec<Vec<Key>>,
    options: Options,
    page: Page,
    english: bool,
    shift: bool,
    caps_lock: bool,
    last_shift_tap: Option<u64>,
    composing: bool,
    converting: bool,
    undo_available: bool,
    url_field: bool,
    password_field: bool,
    press: Option<Press>,
    size: (f32, f32),
}

impl Default for Keyboard {
    fn default() -> Self {
        Self::new(Options::default())
    }
}

impl Keyboard {
    pub fn new(options: Options) -> Self {
        let mut kb = Self {
            rows: Vec::new(),
            options,
            page: Page::Letters,
            english: false,
            shift: false,
            caps_lock: false,
            last_shift_tap: None,
            composing: false,
            converting: false,
            undo_available: false,
            url_field: false,
            password_field: false,
            press: None,
            size: (0.0, 0.0),
        };
        kb.build();
        kb
    }

    pub fn rows(&self) -> &[Vec<Key>] {
        &self.rows
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn options(&self) -> Options {
        self.options
    }

    pub fn english(&self) -> bool {
        self.english
    }

    pub fn composing(&self) -> bool {
        self.composing
    }

    pub fn undo_available(&self) -> bool {
        self.undo_available
    }

    /// Shift or Caps Lock is on.
    pub fn upper(&self) -> bool {
        self.shift || self.caps_lock
    }

    pub fn set_options(&mut self, options: Options) {
        if self.options != options {
            self.options = options;
            self.build();
        }
    }

    /// Follows the engine's mode.
    pub fn set_english(&mut self, english: bool) {
        if self.english != english {
            self.english = english;
            self.caps_lock = false;
            self.shift = false;
            self.build();
        }
    }

    /// What Space and Enter do now, for their labels.
    pub fn set_state(&mut self, composing: bool, converting: bool) {
        self.composing = composing;
        self.converting = converting;
    }

    pub fn set_undo_available(&mut self, available: bool) {
        self.undo_available = available;
    }

    pub fn set_field(&mut self, url: bool, password: bool) {
        if self.url_field != url || self.password_field != password {
            self.url_field = url;
            self.password_field = password;
            self.build();
        }
    }

    /// Back to the letters page.
    pub fn show_letters(&mut self) {
        if self.page != Page::Letters {
            self.page = Page::Letters;
            self.build();
        }
    }

    /// The height the keyboard wants in dp.
    pub fn preferred_height(&self) -> f32 {
        self.rows.len() as f32 * self.options.row_height + 8.0
    }

    fn build(&mut self) {
        self.press = None;
        let english = self.english;
        let pw = self.options.punctuation_width;
        let mut rows = Vec::new();
        let mut bottom = Vec::new();
        match self.page {
            Page::Letters => {
                if self.options.number_row {
                    rows.push(char_row("1234567890"));
                }
                let mut top = char_row("qwertyuiop");
                if !self.options.number_row {
                    for (i, k) in top.iter_mut().enumerate() {
                        k.hint = char::from_digit(((i + 1) % 10) as u32, 10);
                    }
                }
                rows.push(top);
                let mut r2 = char_row("asdfghjkl");
                if !english {
                    r2.push(Key::new("ー", Code::Char('-'), 1.0));
                }
                rows.push(r2);
                let mut r3 = vec![Key::new("⇧", Code::Shift, 1.5)];
                r3.extend(char_row("zxcvbnm"));
                r3.push(Key::new("⌫", Code::Backspace, 1.5));
                rows.push(r3);
                bottom.push(Key::new("?123", Code::Symbols, 1.5));
                if english && self.url_field {
                    bottom.push(Key::new("/", Code::Char('/'), pw).func());
                } else {
                    bottom.push(Key::new("、", Code::Char(','), pw).func());
                }
                if !self.password_field {
                    bottom.push(Key::new("", Code::Mode, 1.0));
                }
                if english {
                    let space = if self.password_field { 7.0 } else { 6.0 } - 2.0 * pw;
                    bottom.push(Key::new("", Code::Space, space));
                    bottom.push(Key::new("。", Code::Char('.'), pw).func());
                } else {
                    bottom.push(Key::new("", Code::Space, 4.0 - 2.0 * pw));
                    bottom.push(Key::new("。", Code::Char('.'), pw));
                    bottom.push(Key::new("◀", Code::Left, 1.0).func());
                    bottom.push(Key::new("▶", Code::Right, 1.0).func());
                }
                bottom.push(Key::new("⏎", Code::Enter, 1.5));
            }
            Page::Numpad => {
                const PAD: [[&str; 5]; 3] = [
                    ["+", "1", "2", "3", "%"],
                    ["-", "4", "5", "6", ","],
                    ["*", "7", "8", "9", ""],
                ];
                for (r, labels) in PAD.iter().enumerate() {
                    let mut row = Vec::new();
                    for (c, label) in labels.iter().enumerate() {
                        if r == 2 && c == 4 {
                            row.push(Key::new("⌫", Code::Backspace, 2.0));
                            continue;
                        }
                        let mut k = symbol_key(label, 2.0);
                        k.func = c == 0 || c == 4;
                        row.push(k);
                    }
                    rows.push(row);
                }
                bottom.push(Key::new(
                    if english { "ABC" } else { "あいう" },
                    Code::Letters,
                    2.0,
                ));
                bottom.push(Key::new("?123", Code::Symbols, 1.5));
                bottom.push(symbol_key("/", 1.5).func());
                bottom.push(symbol_key("0", 2.0));
                bottom.push(symbol_key(".", 1.0).func());
                bottom.push(Key::new("⏎", Code::Enter, 2.0));
            }
            Page::Symbols | Page::MoreSymbols => {
                let more = self.page == Page::MoreSymbols;
                let currency = if english { "$" } else { "¥" };
                let second = ["@", "#", currency, "%", "&", "-", "+", "(", ")", "/"];
                rows.push(symbol_row(if more {
                    &["~", "`", "|", "•", "√", "π", "÷", "×", "§", "∆"]
                } else {
                    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
                }));
                rows.push(symbol_row(if more {
                    &["£", "€", "$", "¢", "^", "°", "=", "{", "}", "\\"]
                } else {
                    &second
                }));
                let mut r3 = vec![Key::new(
                    if more { "?123" } else { "=\\<" },
                    Code::MoreSymbols,
                    1.5,
                )];
                r3.extend(symbol_row(if more {
                    &["_", "©", "®", "™", "✓", "[", "]"]
                } else {
                    &["*", "\"", "'", ":", ";", "!", "?"]
                }));
                r3.push(Key::new("⌫", Code::Backspace, 1.5));
                rows.push(r3);
                bottom.push(Key::new(
                    if english { "ABC" } else { "あいう" },
                    Code::Letters,
                    1.5,
                ));
                bottom.push(symbol_key(if more { "<" } else { "," }, 1.0).func());
                bottom.push(Key::new("1234", Code::Numpad, 1.0));
                bottom.push(Key::new("", Code::Space, 4.0));
                bottom.push(symbol_key(if more { ">" } else { "." }, 1.0).func());
                bottom.push(Key::new("⏎", Code::Enter, 1.5));
            }
        }
        rows.push(bottom);
        self.rows = rows;
        if self.size.0 > 0.0 {
            self.layout(self.size.0, self.size.1);
        }
    }

    /// Places the keys in a `width` x `height` dp area.
    pub fn layout(&mut self, width: f32, height: f32) {
        self.size = (width, height);
        // Narrower gaps between keys than between rows, so keys look wider.
        let pad_x = 2.5;
        let pad_y = 3.0;
        let row_h = (height - 8.0) / self.rows.len() as f32;
        let mut top = 4.0;
        for row in &mut self.rows {
            let units: f32 = row.iter().map(|k| k.width).sum();
            let unit = (width / 10.0).min(width / units);
            let mut x = (width - unit * units) / 2.0;
            for k in row.iter_mut() {
                k.rect = Rect {
                    left: x + pad_x,
                    top: top + pad_y,
                    right: x + k.width * unit - pad_x,
                    bottom: top + row_h - pad_y,
                };
                x += k.width * unit;
            }
            top += row_h;
        }
    }

    /// The key nearest to (x, y), so the gaps between keys type too.
    pub fn key_at(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let mut best = None;
        let mut best_d = f32::MAX;
        for (r, row) in self.rows.iter().enumerate() {
            for (c, k) in row.iter().enumerate() {
                let d = k.rect.distance2(x, y);
                if d < best_d {
                    best_d = d;
                    best = Some((r, c));
                }
            }
        }
        best
    }

    pub fn key(&self, at: (usize, usize)) -> &Key {
        &self.rows[at.0][at.1]
    }

    /// The pressed key, if any.
    pub fn pressed(&self) -> Option<(usize, usize)> {
        self.press.as_ref().map(|p| p.key)
    }

    /// The long press fired on the pressed key (the preview shows the hint).
    pub fn long_pressed(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.long_pressed)
    }

    /// On the QWERTY layout, the globe key types a question mark while composing.
    fn question_key(&self) -> bool {
        self.composing && !self.english && self.page == Page::Letters
    }

    /// The label or icon of `k` now.
    pub fn face(&self, k: &Key) -> Face {
        let text = |s: &str| Face::Text(s.to_owned());
        match k.code {
            Code::Mode if self.question_key() => text("？"),
            Code::Mode => Face::Icon(Icon::Globe),
            Code::Space => {
                if self.english || (self.page != Page::Letters && !self.composing) {
                    text(if self.english { "English" } else { "日本語" })
                } else if self.converting {
                    text("次候補")
                } else if self.composing {
                    text("変換")
                } else {
                    text("日本語")
                }
            }
            Code::Enter if self.composing => text("確定"),
            Code::Enter => Face::Icon(Icon::Return),
            Code::Char(',') => text(if self.english { "," } else { "、" }),
            Code::Char('.') => text(if self.english { "." } else { "。" }),
            Code::Char('-') => text(if self.english { "-" } else { "ー" }),
            Code::Shift if self.caps_lock => Face::Icon(Icon::CapsLock),
            Code::Shift if self.shift => Face::Icon(Icon::ShiftOn),
            Code::Shift => Face::Icon(Icon::Shift),
            Code::Backspace => Face::Icon(Icon::Backspace),
            Code::Left => Face::Icon(Icon::Left),
            Code::Right => Face::Icon(Icon::Right),
            Code::Numpad => Face::Numpad,
            _ if k.is_letter() && self.upper() => Face::Text(k.label.to_uppercase()),
            _ => text(k.label),
        }
    }

    /// Drawn in the accent color: Enter, and Shift while on.
    pub fn is_on(&self, k: &Key) -> bool {
        k.code == Code::Enter || (k.code == Code::Shift && self.upper())
    }

    /// Drawn as a pill: Enter and the page keys.
    pub fn is_pill(&self, k: &Key) -> bool {
        k.code == Code::Enter
            || k.code == Code::Letters
            || (k.code == Code::Symbols && self.page == Page::Letters)
    }

    // ---- Touch -------------------------------------------------------

    /// A finger (or the mouse) goes down at (x, y) dp at time `now` ms.
    pub fn pointer_down(&mut self, pointer: u64, x: f32, y: f32, now: u64) -> Vec<Output> {
        let mut out = Vec::new();
        // Another finger while a key is held: type the held key now and
        // follow the new one (rollover, as on common keyboards).
        if self.press.is_some() {
            self.release(now, &mut out);
        }
        let Some(at) = self.key_at(x, y) else {
            return out;
        };
        let key = self.key(at).clone();
        let mut press = Press {
            pointer,
            key: at,
            swipe_x: x,
            swiped: false,
            long_pressed: false,
            used: false,
            long_press_at: key.hint.map(|_| now + LONG_PRESS_MS),
            repeat_at: None,
        };
        if key.repeats() {
            press.used = true;
            press.repeat_at = Some(now + REPEAT_DELAY_MS);
            self.press = Some(press);
            self.fire(&key, now, &mut out);
        } else {
            self.press = Some(press);
        }
        out
    }

    pub fn pointer_move(&mut self, pointer: u64, x: f32, y: f32) -> Vec<Output> {
        let mut out = Vec::new();
        let Some(press) = self.press.as_mut().filter(|p| p.pointer == pointer) else {
            return out;
        };
        let code = self.rows[press.key.0][press.key.1].code;
        if code == Code::Space {
            while (x - press.swipe_x).abs() >= SWIPE_STEP_DP {
                let right = x > press.swipe_x;
                press.swipe_x += if right { SWIPE_STEP_DP } else { -SWIPE_STEP_DP };
                press.swiped = true;
                out.push(Output::key(if right {
                    keysym::RIGHT
                } else {
                    keysym::LEFT
                }));
            }
            return out;
        }
        // A finger sliding off a key types the key it ends on; keys that
        // already acted stay pressed.
        if press.long_pressed || press.used {
            return out;
        }
        let at = self.key_at(x, y);
        let press = self.press.as_mut().expect("checked above");
        if let Some(at) = at.filter(|&at| at != press.key) {
            press.key = at;
            press.long_press_at = None;
            press.swipe_x = x;
        }
        out
    }

    pub fn pointer_up(&mut self, pointer: u64, now: u64) -> Vec<Output> {
        let mut out = Vec::new();
        // Only the finger holding the key types it.
        if self.press.as_ref().is_some_and(|p| p.pointer == pointer) {
            self.release(now, &mut out);
        }
        out
    }

    /// The touch was cancelled (the window lost the pointer).
    pub fn pointer_cancel(&mut self) {
        self.press = None;
    }

    /// When [`Keyboard::tick`] has something to do, in ms.
    pub fn next_deadline(&self) -> Option<u64> {
        let p = self.press.as_ref()?;
        match (p.long_press_at, p.repeat_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Runs the long press and key repeat that are due at `now` ms.
    pub fn tick(&mut self, now: u64) -> Vec<Output> {
        let mut out = Vec::new();
        let Some(press) = self.press.as_mut() else {
            return out;
        };
        let key = self.rows[press.key.0][press.key.1].clone();
        if press.long_press_at.is_some_and(|t| t <= now) {
            press.long_press_at = None;
            press.long_pressed = true;
            if let Some(h) = key.hint {
                // Digits join the reading (1じ converts to 1時).
                out.push(Output::key(keysym::from_char(h)));
            }
        }
        if let Some(t) = press.repeat_at.filter(|&t| t <= now) {
            let interval = if key.code == Code::Backspace { 50 } else { 70 };
            press.repeat_at = Some(t.max(now.saturating_sub(interval)) + interval);
            self.fire(&key, now, &mut out);
        }
        out
    }

    fn release(&mut self, now: u64, out: &mut Vec<Output>) {
        let Some(p) = self.press.take() else {
            return;
        };
        if !p.used && !p.swiped && !p.long_pressed {
            let key = self.key(p.key).clone();
            self.fire(&key, now, out);
        }
    }

    fn fire(&mut self, k: &Key, now: u64, out: &mut Vec<Output>) {
        match k.code {
            Code::Shift => {
                if self.caps_lock {
                    self.caps_lock = false;
                    self.shift = false;
                } else if self.shift
                    && self
                        .last_shift_tap
                        .is_some_and(|t| now.saturating_sub(t) < DOUBLE_TAP_MS)
                {
                    self.caps_lock = true;
                    self.shift = false;
                } else {
                    self.shift = !self.shift;
                }
                self.last_shift_tap = Some(now);
            }
            Code::Mode => {
                if self.question_key() {
                    out.push(Output::key(keysym::from_char('?')));
                    return;
                }
                self.page = Page::Letters;
                // Optimistic: the frontend corrects it from the engine's state.
                self.english = !self.english;
                self.shift = false;
                self.caps_lock = false;
                self.build();
                out.push(Output::ToggleMode);
            }
            Code::Symbols => {
                self.page = Page::Symbols;
                self.build();
            }
            Code::MoreSymbols => {
                self.page = if self.page == Page::Symbols {
                    Page::MoreSymbols
                } else {
                    Page::Symbols
                };
                self.build();
            }
            Code::Letters => {
                self.page = Page::Letters;
                self.build();
            }
            Code::Numpad => {
                self.page = Page::Numpad;
                self.build();
            }
            Code::Symbol(c) => out.push(Output::key(keysym::from_char(c))),
            // Japanese only: English Shift may come from automatic capitals.
            Code::Space if self.shift && !self.english => {
                self.shift = false;
                out.push(Output::HalfSpace);
            }
            Code::Space => out.push(Output::key(keysym::SPACE)),
            Code::Backspace => out.push(Output::key(keysym::BACKSPACE)),
            Code::Enter => out.push(Output::key(keysym::RETURN)),
            Code::Left => out.push(Output::key(keysym::LEFT)),
            Code::Right => out.push(Output::key(keysym::RIGHT)),
            Code::Char(c) if k.is_letter() && self.upper() => {
                // Shift rides on the letter: Sweet IME starts an English
                // word, and a lone Shift press is never sent.
                out.push(Output::Key {
                    keysym: keysym::from_char(c.to_ascii_uppercase()),
                    state: keysym::SHIFT_MASK,
                });
                if !self.caps_lock {
                    self.shift = false;
                }
            }
            Code::Char(c) => out.push(Output::key(keysym::from_char(c))),
        }
    }
}

/// The label of an ASCII letter or digit key.
fn ascii_label(c: char) -> &'static str {
    const ALL: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
    let i = ALL.find(c).expect("letters and digits only");
    &ALL[i..i + 1]
}

fn char_row(keys: &str) -> Vec<Key> {
    keys.chars()
        .map(|c| Key::new(ascii_label(c), Code::Char(c), 1.0))
        .collect()
}

fn symbol_key(label: &'static str, width: f32) -> Key {
    let c = label.chars().next().unwrap_or(' ');
    Key::new(label, Code::Symbol(c), width)
}

fn symbol_row(labels: &[&'static str]) -> Vec<Key> {
    labels.iter().map(|l| symbol_key(l, 1.0)).collect()
}

#[cfg(test)]
mod tests;
