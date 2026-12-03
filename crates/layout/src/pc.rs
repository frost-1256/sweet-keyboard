//! The PC page: a desktop keyboard (US layout) with Esc, Tab, Ctrl, Alt,
//! Super, Fn and arrows. Every row is 14.5 key units wide, and ↑ sits
//! above ↓.
//!
//! ```text
//! [Esc][1][2][3][4][5][6][7][8][9][0][-][=][ ⌫ ]
//! [Tab ][q][w][e][r][t][y][u][i][o][p][[][]][\]
//! [Ctrl ][a][s][d][f][g][h][j][k][l][;]['][ ⏎ ]
//! [ ⇧    ][z][x][c][v][b][n][m][,][.][/][↑][`]
//! [Fn][Sup][Alt][🌐][     space     ][Del][←][↓][→]
//! ```

use crate::{Code, Key, Modifier, keysym};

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

/// What a key types while Fn is on: its label and keysym.
pub fn with_fn(code: Code) -> Option<(String, u32)> {
    let f = |n: u32| Some((format!("F{n}"), keysym::F1 + n - 1));
    match code {
        Code::Char(c @ '1'..='9') => f(c as u32 - '0' as u32),
        Code::Char('0') => f(10),
        Code::Char('-') => f(11),
        Code::Char('=') => f(12),
        Code::Backspace => Some(("Del".into(), keysym::DELETE)),
        Code::Left => Some(("Home".into(), keysym::HOME)),
        Code::Right => Some(("End".into(), keysym::END)),
        Code::Special(keysym::UP) => Some(("PgUp".into(), keysym::PAGE_UP)),
        Code::Special(keysym::DOWN) => Some(("PgDn".into(), keysym::PAGE_DOWN)),
        _ => None,
    }
}

/// The label of a printable key on the PC page.
fn label(c: char) -> &'static str {
    const ALL: &str = "abcdefghijklmnopqrstuvwxyz0123456789-=[]\\;',./`";
    let i = ALL.find(c).expect("a PC key");
    &ALL[i..i + 1]
}

fn keys(chars: &str) -> impl Iterator<Item = Key> + '_ {
    chars.chars().map(|c| {
        let mut k = Key::new(label(c), Code::Char(c), 1.0);
        k.hint = shifted(c);
        k
    })
}

fn special(label: &'static str, keysym: u32, width: f32) -> Key {
    Key::new(label, Code::Special(keysym), width).func()
}

pub fn rows() -> Vec<Vec<Key>> {
    let mut r0 = vec![special("Esc", keysym::ESCAPE, 1.0)];
    r0.extend(keys("1234567890-="));
    r0.push(Key::new("⌫", Code::Backspace, 1.5));

    let mut r1 = vec![special("Tab", keysym::TAB, 1.5)];
    r1.extend(keys("qwertyuiop[]\\"));

    let mut r2 = vec![Key::new("Ctrl", Code::Modifier(Modifier::Ctrl), 1.75)];
    r2.extend(keys("asdfghjkl;'"));
    r2.push(Key::new("⏎", Code::Enter, 1.75));

    let mut r3 = vec![Key::new("⇧", Code::Shift, 2.5)];
    r3.extend(keys("zxcvbnm,./"));
    r3.push(special("↑", keysym::UP, 1.0));
    r3.extend(keys("`"));

    let r4 = vec![
        Key::new("Fn", Code::Fn, 1.0),
        Key::new("Super", Code::Modifier(Modifier::Super), 1.0),
        Key::new("Alt", Code::Modifier(Modifier::Alt), 1.0),
        Key::new("", Code::Mode, 1.0).func(),
        Key::new("", Code::Space, 6.5),
        special("Del", keysym::DELETE, 1.0),
        Key::new("◀", Code::Left, 1.0).func(),
        special("↓", keysym::DOWN, 1.0),
        Key::new("▶", Code::Right, 1.0).func(),
    ];
    vec![r0, r1, r2, r3, r4]
}
