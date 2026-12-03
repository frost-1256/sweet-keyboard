//! The PC page: the US layout of a compact (60%) desktop keyboard with an
//! inverted-T of arrows. Every row is 15 key units wide, and ↑ sits above
//! ↓. Fn, next to the arrows, reaches the keys that have no place of their
//! own (see [`with_fn`]).
//!
//! ```text
//! [Esc][1][2][3][4][5][6][7][8][9][0][-][=][  ⌫  ]
//! [Tab ][q][w][e][r][t][y][u][i][o][p][[][]][ \ ]
//! [Caps ][a][s][d][f][g][h][j][k][l][;]['][  ⏎   ]
//! [ ⇧    ][z][x][c][v][b][n][m][,][.][/][⇧][↑][Del]
//! [Ctrl][Sup][Alt][🌐][  space  ][Alt][Fn][←][↓][→]
//! ```

use crate::{Code, Key, Modifier, keysym};

/// Units in every row.
pub const WIDTH: f32 = 15.0;

/// The character Shift types on the US layout, for keys other than letters.
pub fn shifted(c: char) -> Option<char> {
    const PAIRS: &[(char, char)] = &[
        ('1', '!'),
        ('2', '@'),
        ('3', '#'),
        ('4', '$'),
        ('5', '%'),
        ('6', '^'),
        ('7', '&'),
        ('8', '*'),
        ('9', '('),
        ('0', ')'),
        ('-', '_'),
        ('=', '+'),
        ('[', '{'),
        (']', '}'),
        ('\\', '|'),
        (';', ':'),
        ('\'', '"'),
        (',', '<'),
        ('.', '>'),
        ('/', '?'),
        ('`', '~'),
    ];
    PAIRS.iter().find(|&&(k, _)| k == c).map(|&(_, s)| s)
}

/// What a key does while Fn is on: digits, `-` and `=` are F1 to F12, the
/// arrows Home, End, PgUp and PgDn, ⌫ Delete, Del Insert, and Esc the `
/// key it replaces.
pub fn with_fn(code: Code) -> Option<Code> {
    let f = |n: u32| Some(Code::Special(keysym::F1 + n - 1));
    match code {
        Code::Char(c @ '1'..='9') => f(c as u32 - '0' as u32),
        Code::Char('0') => f(10),
        Code::Char('-') => f(11),
        Code::Char('=') => f(12),
        Code::Backspace => Some(Code::Special(keysym::DELETE)),
        Code::Special(keysym::DELETE) => Some(Code::Special(keysym::INSERT)),
        Code::Special(keysym::ESCAPE) => Some(Code::Char('`')),
        Code::Left => Some(Code::Special(keysym::HOME)),
        Code::Right => Some(Code::Special(keysym::END)),
        Code::Special(keysym::UP) => Some(Code::Special(keysym::PAGE_UP)),
        Code::Special(keysym::DOWN) => Some(Code::Special(keysym::PAGE_DOWN)),
        _ => None,
    }
}

/// The label of a key reached with Fn.
pub fn fn_label(code: Code) -> Option<String> {
    let name = match code {
        Code::Special(k) if (keysym::F1..keysym::F1 + 12).contains(&k) => {
            return Some(format!("F{}", k - keysym::F1 + 1));
        }
        Code::Special(keysym::DELETE) => "Del",
        Code::Special(keysym::INSERT) => "Ins",
        Code::Special(keysym::HOME) => "Home",
        Code::Special(keysym::END) => "End",
        Code::Special(keysym::PAGE_UP) => "PgUp",
        Code::Special(keysym::PAGE_DOWN) => "PgDn",
        Code::Char(c) => return Some(c.to_string()),
        _ => return None,
    };
    Some(name.to_owned())
}

/// The label of a printable key on the PC page.
fn label(c: char) -> &'static str {
    const ALL: &str = "abcdefghijklmnopqrstuvwxyz0123456789-=[]\\;',./`";
    let i = ALL.find(c).expect("a PC key");
    &ALL[i..i + 1]
}

fn keys(chars: &str) -> impl Iterator<Item = Key> + '_ {
    chars
        .chars()
        .map(|c| Key::new(label(c), Code::Char(c), 1.0))
}

/// A key sent as `keysym`.
fn special(label: &'static str, keysym: u32, width: f32) -> Key {
    Key::new(label, Code::Special(keysym), width)
}

fn modifier(label: &'static str, m: Modifier, width: f32) -> Key {
    Key::new(label, Code::Modifier(m), width)
}

pub fn rows() -> Vec<Vec<Key>> {
    let mut r0 = vec![special("Esc", keysym::ESCAPE, 1.0).func()];
    r0.extend(keys("1234567890-="));
    r0.push(Key::new("⌫", Code::Backspace, 2.0));

    let mut r1 = vec![special("Tab", keysym::TAB, 1.5).func()];
    r1.extend(keys("qwertyuiop[]"));
    r1.push(Key::new(label('\\'), Code::Char('\\'), 1.5));

    let mut r2 = vec![Key::new("Caps", Code::CapsLock, 1.75)];
    r2.extend(keys("asdfghjkl;'"));
    r2.push(Key::new("⏎", Code::Enter, 2.25));

    let mut r3 = vec![Key::new("⇧", Code::Shift, 2.0)];
    r3.extend(keys("zxcvbnm,./"));
    r3.push(Key::new("⇧", Code::Shift, 1.0));
    r3.push(special("↑", keysym::UP, 1.0));
    r3.push(special("Del", keysym::DELETE, 1.0).func());

    let r4 = vec![
        modifier("Ctrl", Modifier::Ctrl, 1.25),
        modifier("Super", Modifier::Super, 1.25),
        modifier("Alt", Modifier::Alt, 1.25),
        Key::new("", Code::Mode, 1.0).func(),
        Key::new("", Code::Space, 5.25),
        modifier("Alt", Modifier::Alt, 1.0),
        Key::new("Fn", Code::Fn, 1.0),
        Key::new("◀", Code::Left, 1.0),
        special("↓", keysym::DOWN, 1.0),
        Key::new("▶", Code::Right, 1.0),
    ];
    vec![r0, r1, r2, r3, r4]
}
