use super::*;

const W: f32 = 400.0;

fn keyboard() -> Keyboard {
    let mut kb = Keyboard::default();
    let h = kb.preferred_height();
    kb.layout(W, h);
    kb
}

fn center(kb: &Keyboard, code: Code) -> (f32, f32) {
    let k = kb
        .rows()
        .iter()
        .flatten()
        .find(|k| k.code == code)
        .unwrap_or_else(|| panic!("no key {code:?}"));
    (k.rect.center_x(), k.rect.center_y())
}

fn tap_at(kb: &mut Keyboard, code: Code, now: u64) -> Vec<Output> {
    let (x, y) = center(kb, code);
    let mut out = kb.pointer_down(0, x, y, now);
    out.extend(kb.pointer_up(0, now + 50));
    out
}

fn tap(kb: &mut Keyboard, code: Code) -> Vec<Output> {
    tap_at(kb, code, 10_000)
}

fn key(keysym: u32) -> Output {
    Output::Key { keysym, state: 0 }
}

fn codes(row: &[Key]) -> Vec<Code> {
    row.iter().map(|k| k.code).collect()
}

#[test]
fn japanese_letters_follow_the_android_layout() {
    let kb = keyboard();
    let rows = kb.rows();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].len(), 10);
    assert_eq!(rows[0][0].hint, Some('1'));
    assert_eq!(rows[0][9].hint, Some('0'));
    assert_eq!(rows[1].last().unwrap().code, Code::Char('-'));
    assert_eq!(
        codes(&rows[3]),
        vec![
            Code::Symbols,
            Code::Char(','),
            Code::Mode,
            Code::Space,
            Code::Char('.'),
            Code::Left,
            Code::Right,
            Code::Enter
        ]
    );
    let units: f32 = rows[3].iter().map(|k| k.width).sum();
    assert_eq!(units, 10.0);
}

#[test]
fn english_letters_have_a_wider_space_and_no_arrows() {
    let mut kb = keyboard();
    kb.set_english(true);
    let rows = kb.rows();
    assert_eq!(rows[1].len(), 9);
    assert_eq!(
        codes(&rows[3]),
        vec![
            Code::Symbols,
            Code::Char(','),
            Code::Mode,
            Code::Space,
            Code::Char('.'),
            Code::Enter
        ]
    );
    let units: f32 = rows[3].iter().map(|k| k.width).sum();
    assert_eq!(units, 10.0);
}

#[test]
fn number_row_replaces_the_digit_hints() {
    let mut kb = Keyboard::new(Options {
        number_row: true,
        ..Options::default()
    });
    assert_eq!(kb.rows().len(), 5);
    assert_eq!(kb.rows()[1][0].hint, None);
    kb.set_options(Options::default());
    assert_eq!(kb.rows().len(), 4);
}

#[test]
fn ten_keys_fill_the_width_with_gaps() {
    let kb = keyboard();
    let q = &kb.rows()[0][0];
    let p = &kb.rows()[0][9];
    assert!((q.rect.left - 2.5).abs() < 1e-3);
    assert!((p.rect.right - (W - 2.5)).abs() < 1e-3);
    assert!((q.rect.width() - (W / 10.0 - 5.0)).abs() < 1e-3);
    // Nine keys are centered.
    let a = &kb.rows()[1][0];
    let units = kb.rows()[1].len() as f32;
    assert!((a.rect.left - ((W - W / 10.0 * units) / 2.0 + 2.5)).abs() < 1e-3);
}

#[test]
fn a_gap_between_keys_types_the_nearest_key() {
    let kb = keyboard();
    let q = kb.rows()[0][0].rect;
    let at = kb.key_at(q.right + 1.0, q.center_y()).unwrap();
    assert_eq!(kb.key(at).code, Code::Char('q'));
    let at = kb.key_at(q.right + 4.0, q.center_y()).unwrap();
    assert_eq!(kb.key(at).code, Code::Char('w'));
}

#[test]
fn a_tap_types_the_letter() {
    let mut kb = keyboard();
    assert_eq!(tap(&mut kb, Code::Char('k')), vec![key('k' as u32)]);
    assert_eq!(tap(&mut kb, Code::Char(',')), vec![key(',' as u32)]);
    assert_eq!(tap(&mut kb, Code::Enter), vec![key(keysym::RETURN)]);
}

#[test]
fn shift_rides_on_one_letter() {
    let mut kb = keyboard();
    assert!(tap(&mut kb, Code::Shift).is_empty());
    assert!(kb.upper());
    assert_eq!(kb.face(&kb.rows()[0][0]), Face::Text("Q".into()));
    assert_eq!(
        tap(&mut kb, Code::Char('a')),
        vec![Output::Key {
            keysym: 'A' as u32,
            state: keysym::SHIFT_MASK
        }]
    );
    assert!(!kb.upper());
    assert_eq!(tap(&mut kb, Code::Char('a')), vec![key('a' as u32)]);
}

#[test]
fn double_tapping_shift_locks_caps() {
    let mut kb = keyboard();
    tap_at(&mut kb, Code::Shift, 1_000);
    tap_at(&mut kb, Code::Shift, 1_200);
    assert_eq!(kb.face(&kb.rows()[2][0]), Face::Icon(Icon::CapsLock));
    tap(&mut kb, Code::Char('a'));
    assert!(kb.upper(), "caps lock stays after a letter");
    tap(&mut kb, Code::Shift);
    assert!(!kb.upper());
}

#[test]
fn slow_shift_taps_toggle_without_locking() {
    let mut kb = keyboard();
    tap_at(&mut kb, Code::Shift, 1_000);
    tap_at(&mut kb, Code::Shift, 2_000);
    assert!(!kb.upper());
}

#[test]
fn shift_space_is_a_half_space_in_japanese() {
    let mut kb = keyboard();
    tap(&mut kb, Code::Shift);
    assert_eq!(tap(&mut kb, Code::Space), vec![Output::HalfSpace]);
    assert!(!kb.upper());
    kb.set_english(true);
    tap(&mut kb, Code::Shift);
    assert_eq!(tap(&mut kb, Code::Space), vec![key(keysym::SPACE)]);
}

#[test]
fn a_long_press_types_the_hint_and_the_release_nothing() {
    let mut kb = keyboard();
    let (x, y) = center(&kb, Code::Char('w'));
    assert!(kb.pointer_down(0, x, y, 0).is_empty());
    assert_eq!(kb.next_deadline(), Some(LONG_PRESS_MS));
    assert!(kb.tick(LONG_PRESS_MS - 1).is_empty());
    assert_eq!(kb.tick(LONG_PRESS_MS), vec![key('2' as u32)]);
    assert!(kb.long_pressed());
    assert!(kb.pointer_up(0, 500).is_empty());
}

#[test]
fn backspace_acts_on_press_and_repeats() {
    let mut kb = keyboard();
    let (x, y) = center(&kb, Code::Backspace);
    assert_eq!(kb.pointer_down(0, x, y, 0), vec![key(keysym::BACKSPACE)]);
    assert!(kb.tick(399).is_empty());
    assert_eq!(kb.tick(400), vec![key(keysym::BACKSPACE)]);
    assert_eq!(kb.next_deadline(), Some(450));
    assert_eq!(kb.tick(450), vec![key(keysym::BACKSPACE)]);
    assert!(kb.pointer_up(0, 460).is_empty());
    assert_eq!(kb.next_deadline(), None);
}

#[test]
fn swiping_the_space_bar_moves_the_caret() {
    let mut kb = keyboard();
    let (x, y) = center(&kb, Code::Space);
    kb.pointer_down(0, x, y, 0);
    assert_eq!(
        kb.pointer_move(0, x + 30.0, y),
        vec![key(keysym::RIGHT), key(keysym::RIGHT)]
    );
    assert_eq!(kb.pointer_move(0, x + 14.0, y), vec![key(keysym::LEFT)]);
    assert!(kb.pointer_up(0, 100).is_empty(), "a swipe types no space");
}

#[test]
fn sliding_off_a_key_types_the_key_it_ends_on() {
    let mut kb = keyboard();
    let (x, y) = center(&kb, Code::Char('q'));
    let (x2, y2) = center(&kb, Code::Char('w'));
    kb.pointer_down(0, x, y, 0);
    kb.pointer_move(0, x2, y2);
    assert_eq!(kb.pointer_up(0, 50), vec![key('w' as u32)]);
}

#[test]
fn a_second_finger_types_the_held_key() {
    let mut kb = keyboard();
    let (x, y) = center(&kb, Code::Char('q'));
    let (x2, y2) = center(&kb, Code::Char('p'));
    kb.pointer_down(0, x, y, 0);
    assert_eq!(kb.pointer_down(1, x2, y2, 30), vec![key('q' as u32)]);
    assert!(
        kb.pointer_up(0, 40).is_empty(),
        "the earlier finger lifting does nothing"
    );
    assert_eq!(kb.pointer_up(1, 50), vec![key('p' as u32)]);
}

#[test]
fn the_globe_key_toggles_the_mode() {
    let mut kb = keyboard();
    assert_eq!(tap(&mut kb, Code::Mode), vec![Output::ToggleMode]);
    assert!(kb.english());
    assert_eq!(kb.rows()[1].len(), 9);
}

#[test]
fn the_globe_key_types_a_question_mark_while_composing() {
    let mut kb = keyboard();
    kb.set_state(true, false);
    let mode = kb.rows()[3].iter().find(|k| k.code == Code::Mode).unwrap();
    assert_eq!(kb.face(mode), Face::Text("？".into()));
    assert_eq!(tap(&mut kb, Code::Mode), vec![key('?' as u32)]);
    assert!(!kb.english());
}

#[test]
fn space_and_enter_labels_follow_the_conversion() {
    let mut kb = keyboard();
    let label = |kb: &Keyboard, code| {
        let k = kb.rows().iter().flatten().find(|k| k.code == code).unwrap();
        kb.face(k)
    };
    assert_eq!(label(&kb, Code::Space), Face::Text("日本語".into()));
    assert_eq!(label(&kb, Code::Enter), Face::Icon(Icon::Return));
    kb.set_state(true, false);
    assert_eq!(label(&kb, Code::Space), Face::Text("変換".into()));
    assert_eq!(label(&kb, Code::Enter), Face::Text("確定".into()));
    kb.set_state(true, true);
    assert_eq!(label(&kb, Code::Space), Face::Text("次候補".into()));
}

#[test]
fn the_symbol_pages_switch_and_type_their_characters() {
    let mut kb = keyboard();
    tap(&mut kb, Code::Symbols);
    assert_eq!(kb.page(), Page::Symbols);
    assert_eq!(tap(&mut kb, Code::Symbol('¥')), vec![key(0xa5)]);
    tap(&mut kb, Code::MoreSymbols);
    assert_eq!(kb.page(), Page::MoreSymbols);
    assert_eq!(tap(&mut kb, Code::Symbol('€')), vec![key(0x0100_20ac)]);
    tap(&mut kb, Code::MoreSymbols);
    assert_eq!(kb.page(), Page::Symbols);
    tap(&mut kb, Code::Numpad);
    assert_eq!(kb.page(), Page::Numpad);
    assert_eq!(kb.rows().len(), 4);
    assert_eq!(tap(&mut kb, Code::Symbol('7')), vec![key('7' as u32)]);
    tap(&mut kb, Code::Letters);
    assert_eq!(kb.page(), Page::Letters);
}

#[test]
fn every_row_fits_ten_units() {
    let mut kb = keyboard();
    for page in [
        Code::Symbols,
        Code::MoreSymbols,
        Code::Numpad,
        Code::Letters,
    ] {
        tap(&mut kb, page);
        for row in kb.rows() {
            let units: f32 = row.iter().map(|k| k.width).sum();
            assert!(units <= 10.0 + 1e-3, "{:?}: {units}", kb.page());
        }
    }
}

#[test]
fn password_fields_drop_the_globe_key() {
    let mut kb = keyboard();
    kb.set_english(true);
    kb.set_field(false, true);
    assert!(kb.rows()[3].iter().all(|k| k.code != Code::Mode));
    let units: f32 = kb.rows()[3].iter().map(|k| k.width).sum();
    assert_eq!(units, 10.0);
}

// ---- PC layout ------------------------------------------------------

fn pc_keyboard() -> Keyboard {
    let mut kb = keyboard();
    kb.set_pc(true);
    kb
}

fn key_with(keysym: u32, state: u32) -> Output {
    Output::Key { keysym, state }
}

fn pc_key(kb: &Keyboard, code: Code) -> &Key {
    kb.rows().iter().flatten().find(|k| k.code == code).unwrap()
}

#[test]
fn pc_rows_follow_the_us_layout() {
    let kb = pc_keyboard();
    assert_eq!(kb.page(), Page::Pc);
    let rows: Vec<Vec<Code>> = kb
        .rows()
        .iter()
        .map(|r| r.iter().map(|k| k.code).collect())
        .collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0][0], Code::Special(keysym::ESCAPE));
    assert_eq!(rows[0][1], Code::Char('1'));
    assert_eq!(rows[1][0], Code::Special(keysym::TAB));
    assert_eq!(rows[2][0], Code::CapsLock);
    assert_eq!(rows[2].last(), Some(&Code::Enter));
    assert_eq!(rows[3][0], Code::Shift);
    assert_eq!(rows[4][0], Code::Modifier(Modifier::Ctrl));
    for row in kb.rows() {
        let units: f32 = row.iter().map(|k| k.width).sum();
        assert!((units - pc::WIDTH).abs() < 1e-3, "{units}");
    }
}

#[test]
fn up_sits_above_down_and_fn_beside_the_arrows() {
    let kb = pc_keyboard();
    let up = pc_key(&kb, Code::Special(keysym::UP)).rect;
    let down = pc_key(&kb, Code::Special(keysym::DOWN)).rect;
    assert!((up.center_x() - down.center_x()).abs() < 1e-3);
    let bottom: Vec<Code> = kb.rows()[4].iter().map(|k| k.code).collect();
    let fn_at = bottom.iter().position(|&c| c == Code::Fn).unwrap();
    assert_eq!(bottom[fn_at + 1], Code::Left);
}

#[test]
fn pc_rows_are_lower_than_phone_rows() {
    let phone = keyboard();
    let pc = pc_keyboard();
    assert!(pc.preferred_height() < phone.preferred_height() * 1.2);
}

#[test]
fn switching_layouts_goes_home() {
    let mut kb = keyboard();
    tap(&mut kb, Code::Symbols);
    kb.set_pc(true);
    assert_eq!(kb.page(), Page::Pc);
    kb.set_pc(false);
    assert_eq!(kb.page(), Page::Letters);
}

#[test]
fn ctrl_rides_on_the_next_key_only() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::Modifier(Modifier::Ctrl));
    assert_eq!(kb.modifier(Modifier::Ctrl), Latch::Once);
    assert_eq!(
        tap(&mut kb, Code::Char('c')),
        [key_with('c' as u32, keysym::CONTROL_MASK)]
    );
    assert_eq!(kb.modifier(Modifier::Ctrl), Latch::Off);
    assert_eq!(tap(&mut kb, Code::Char('c')), [key('c' as u32)]);
}

#[test]
fn a_double_tap_locks_a_modifier() {
    let mut kb = pc_keyboard();
    tap_at(&mut kb, Code::Modifier(Modifier::Alt), 1_000);
    tap_at(&mut kb, Code::Modifier(Modifier::Alt), 1_200);
    assert_eq!(kb.modifier(Modifier::Alt), Latch::Locked);
    let alt = pc_key(&kb, Code::Modifier(Modifier::Alt));
    assert!(kb.is_locked(alt) && kb.is_on(alt));
    tap(&mut kb, Code::Special(keysym::TAB));
    assert_eq!(
        tap(&mut kb, Code::Special(keysym::TAB)),
        [key_with(keysym::TAB, keysym::MOD1_MASK)]
    );
    tap(&mut kb, Code::Modifier(Modifier::Alt));
    assert_eq!(kb.modifier(Modifier::Alt), Latch::Off);
}

#[test]
fn modifiers_combine() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::Modifier(Modifier::Ctrl));
    tap(&mut kb, Code::Shift);
    assert_eq!(
        tap(&mut kb, Code::Char('t')),
        [key_with(
            'T' as u32,
            keysym::CONTROL_MASK | keysym::SHIFT_MASK
        )]
    );
    tap(&mut kb, Code::Modifier(Modifier::Super));
    let (x, y) = center(&kb, Code::Left);
    assert_eq!(
        kb.pointer_down(0, x, y, 20_000),
        [key_with(keysym::LEFT, keysym::MOD4_MASK)]
    );
}

#[test]
fn shift_types_the_upper_character_of_pc_keys() {
    let mut kb = pc_keyboard();
    assert_eq!(pc_key(&kb, Code::Char('1')).hint, None, "no corner hints");
    tap(&mut kb, Code::Shift);
    assert_eq!(
        kb.face(pc_key(&kb, Code::Char('1'))),
        Face::Text("!".into())
    );
    assert_eq!(
        tap(&mut kb, Code::Char('1')),
        [key_with('!' as u32, keysym::SHIFT_MASK)]
    );
    assert!(!kb.upper());
    // Shift also rides on Tab and the arrows (Shift+Tab, selecting text).
    tap(&mut kb, Code::Shift);
    assert_eq!(
        tap(&mut kb, Code::Special(keysym::TAB)),
        [key_with(keysym::TAB, keysym::SHIFT_MASK)]
    );
}

#[test]
fn caps_lock_capitalizes_letters_only() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::CapsLock);
    assert!(kb.is_on(pc_key(&kb, Code::CapsLock)));
    assert_eq!(
        tap(&mut kb, Code::Char('a')),
        [key_with('A' as u32, keysym::SHIFT_MASK)]
    );
    assert_eq!(tap(&mut kb, Code::Char('1')), [key('1' as u32)]);
    // Shift with Caps Lock types a lower-case letter.
    tap(&mut kb, Code::Shift);
    assert_eq!(tap(&mut kb, Code::Char('a')), [key('a' as u32)]);
    tap(&mut kb, Code::CapsLock);
    assert_eq!(tap(&mut kb, Code::Char('a')), [key('a' as u32)]);
}

#[test]
fn pc_punctuation_is_ascii_even_in_japanese() {
    let kb = pc_keyboard();
    assert_eq!(
        kb.face(pc_key(&kb, Code::Char(','))),
        Face::Text(",".into())
    );
}

#[test]
fn fn_turns_digits_into_function_keys() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::Fn);
    assert_eq!(
        kb.face(pc_key(&kb, Code::Char('1'))),
        Face::Text("F1".into())
    );
    assert_eq!(tap(&mut kb, Code::Char('5')), [key(keysym::F1 + 4)]);
    assert_eq!(kb.fn_key(), Latch::Off);
    tap(&mut kb, Code::Fn);
    assert_eq!(tap(&mut kb, Code::Char('=')), [key(keysym::F1 + 11)]);
}

#[test]
fn fn_reaches_navigation_keys() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::Fn);
    let (x, y) = center(&kb, Code::Left);
    assert_eq!(kb.pointer_down(0, x, y, 30_000), [key(keysym::HOME)]);
    kb.pointer_up(0, 30_050);
    tap(&mut kb, Code::Fn);
    assert_eq!(
        tap(&mut kb, Code::Special(keysym::UP)),
        [key(keysym::PAGE_UP)]
    );
    tap(&mut kb, Code::Fn);
    assert_eq!(tap(&mut kb, Code::Backspace), [key(keysym::DELETE)]);
    assert_eq!(tap(&mut kb, Code::Backspace), [key(keysym::BACKSPACE)]);
}

#[test]
fn delete_is_fn_backspace_and_repeats() {
    let mut kb = pc_keyboard();
    assert!(
        kb.rows()
            .iter()
            .flatten()
            .all(|k| k.code != Code::Special(keysym::DELETE)),
        "no Delete key of its own"
    );
    tap(&mut kb, Code::Fn);
    let (x, y) = center(&kb, Code::Backspace);
    assert_eq!(kb.pointer_down(0, x, y, 1_000), [key(keysym::DELETE)]);
    assert_eq!(kb.fn_key(), Latch::Off);
    // Holding it keeps deleting forward, though Fn let go.
    assert_eq!(kb.tick(1_400), [key(keysym::DELETE)]);
    assert_eq!(kb.tick(1_450), [key(keysym::DELETE)]);
    assert!(kb.pointer_up(0, 1_460).is_empty());
}

#[test]
fn the_gap_right_of_up_is_not_a_key() {
    let kb = pc_keyboard();
    let gap = kb.rows()[3].last().unwrap();
    assert_eq!(gap.code, Code::Gap);
    let at = kb.key_at(gap.rect.center_x(), gap.rect.center_y()).unwrap();
    assert_ne!(kb.key(at).code, Code::Gap);
}

#[test]
fn fn_esc_is_the_backquote_key() {
    let mut kb = pc_keyboard();
    tap(&mut kb, Code::Fn);
    let esc = pc_key(&kb, Code::Special(keysym::ESCAPE));
    assert_eq!(kb.face(esc), Face::Text("`".into()));
    assert_eq!(
        tap(&mut kb, Code::Special(keysym::ESCAPE)),
        [key('`' as u32)]
    );
    tap(&mut kb, Code::Fn);
    tap(&mut kb, Code::Shift);
    assert_eq!(
        tap(&mut kb, Code::Special(keysym::ESCAPE)),
        [key_with('~' as u32, keysym::SHIFT_MASK)]
    );
}

#[test]
fn a_locked_fn_stays_on() {
    let mut kb = pc_keyboard();
    tap_at(&mut kb, Code::Fn, 1_000);
    tap_at(&mut kb, Code::Fn, 1_100);
    assert_eq!(kb.fn_key(), Latch::Locked);
    assert_eq!(tap(&mut kb, Code::Char('1')), [key(keysym::F1)]);
    assert_eq!(tap(&mut kb, Code::Char('2')), [key(keysym::F1 + 1)]);
}

#[test]
fn arrows_repeat() {
    let mut kb = pc_keyboard();
    let (x, y) = center(&kb, Code::Special(keysym::DOWN));
    assert_eq!(kb.pointer_down(0, x, y, 0), [key(keysym::DOWN)]);
    assert_eq!(kb.tick(400), [key(keysym::DOWN)]);
    kb.pointer_up(0, 410);
}

#[test]
fn the_globe_key_keeps_the_pc_layout() {
    let mut kb = pc_keyboard();
    assert_eq!(tap(&mut kb, Code::Mode), [Output::ToggleMode]);
    assert_eq!(kb.page(), Page::Pc);
}

#[test]
fn leaving_the_pc_layout_releases_modifiers() {
    let mut kb = pc_keyboard();
    tap_at(&mut kb, Code::Modifier(Modifier::Ctrl), 1_000);
    tap_at(&mut kb, Code::Modifier(Modifier::Ctrl), 1_100);
    kb.set_pc(false);
    assert_eq!(tap(&mut kb, Code::Char('a')), [key('a' as u32)]);
}
