//! Draws Sweet Keyboard with egui and routes pointer input to it.
//!
//! The keyboard is painted directly with [`egui::Painter`], as the Android
//! keyboard draws on a canvas: no widgets and no layout pass per frame.
//! One egui point is one dp.

pub mod fonts;
pub mod icons;
pub mod soft;
pub mod theme;

use egui::{Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};
use icons::{AnyIcon, Extra};
pub use sweet_keyboard_layout as layout;
use sweet_keyboard_layout::{Code, Face, Icon, Key, Keyboard, Output};
pub use theme::Theme;

/// Height of the candidate bar above the keys.
pub const BAR_HEIGHT: f32 = 44.0;
/// Width of the buttons at the ends of the candidate bar.
const BAR_BUTTON: f32 = 44.0;
/// A press on the candidate bar that moves this far scrolls instead of selecting.
const DRAG_SLOP: f32 = 8.0;
const CANDIDATE_PAD: f32 = 14.0;
const CANDIDATE_TEXT: f32 = 17.0;

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Output(Output),
    /// Index into the candidates given to [`Osk::set_candidates`].
    SelectCandidate(usize),
    Undo,
    /// Hide the keyboard.
    Hide,
    /// Show the engine's previous or next page of candidates.
    PrevPage,
    NextPage,
    /// The keyboard switched to the PC layout (true) or the phone layout.
    LayoutSwitched(bool),
}

/// The candidates from the engine (Fcitx5's `UpdateCandidateArea`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidates {
    pub items: Vec<String>,
    pub cursor: Option<usize>,
    /// The engine pages its candidates (Mozc shows nine at a time).
    pub has_prev: bool,
    pub has_next: bool,
}

impl Candidates {
    fn paged(&self) -> bool {
        self.has_prev || self.has_next
    }
}

/// Width of each page button in the candidate bar.
const PAGE_BUTTON: f32 = 36.0;
const COMMENT_TEXT: f32 = 12.0;

/// Splits Fcitx5's "text [comment]" (Mozc's "カンジ [[全] カタカナ]") so the
/// comment can be drawn smaller.
fn split_comment(s: &str) -> (&str, Option<&str>) {
    match s.find(" [") {
        Some(i) if i > 0 && s.ends_with(']') => (&s[..i], Some(&s[i + 1..])),
        _ => (s, None),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BarTarget {
    Candidate(usize),
    Undo,
    Hide,
    PrevPage,
    NextPage,
    SwitchLayout,
}

#[derive(Clone, Debug)]
struct BarPress {
    pointer: u64,
    start_x: f32,
    start_scroll: f32,
    dragged: bool,
    target: Option<BarTarget>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Region {
    Bar,
    Keys,
}

/// The on-screen keyboard: candidate bar and keys.
pub struct Osk {
    pub keyboard: Keyboard,
    pub theme: Theme,
    candidates: Candidates,
    /// Each candidate's left and right edge, before scrolling.
    candidate_spans: Vec<(f32, f32)>,
    bar_scroll: f32,
    scroll_to_cursor: bool,
    bar_press: Option<BarPress>,
    routes: Vec<(u64, Region)>,
    width: f32,
    laid_out: (f32, f32),
}

impl Osk {
    pub fn new(keyboard: Keyboard, theme: Theme) -> Self {
        Self {
            keyboard,
            theme,
            candidates: Candidates::default(),
            candidate_spans: Vec::new(),
            bar_scroll: 0.0,
            scroll_to_cursor: false,
            bar_press: None,
            routes: Vec::new(),
            width: 0.0,
            laid_out: (0.0, 0.0),
        }
    }

    /// The height the keyboard wants in dp.
    pub fn preferred_height(&self) -> f32 {
        BAR_HEIGHT + self.keyboard.preferred_height()
    }

    pub fn set_candidates(&mut self, candidates: Candidates) {
        if candidates.items != self.candidates.items {
            self.bar_scroll = 0.0;
            self.candidate_spans.clear();
        }
        if candidates.cursor.is_some() && candidates.cursor != self.candidates.cursor {
            self.scroll_to_cursor = true;
        }
        self.candidates = candidates;
        self.bar_press = None;
    }

    pub fn candidates(&self) -> &Candidates {
        &self.candidates
    }

    /// Lays the keys out for `width` dp, again whenever the page changes height.
    fn ensure_layout(&mut self, width: f32) {
        self.width = width;
        let size = (width, self.keyboard.preferred_height());
        if self.laid_out != size {
            self.keyboard.layout(size.0, size.1);
            self.laid_out = size;
        }
    }

    // ---- Input -------------------------------------------------------

    /// Feeds this frame's pointer and touch events, with the keyboard's top
    /// left at `origin` and `now` in ms on a monotonic clock.
    pub fn handle_input(
        &mut self,
        ctx: &egui::Context,
        origin: Pos2,
        width: f32,
        now: u64,
    ) -> Vec<Event> {
        self.ensure_layout(width);
        let events = ctx.input(|i| i.events.clone());
        // Touch screens also get emulated mouse events; use the touches.
        let touch = events
            .iter()
            .any(|e| matches!(e, egui::Event::Touch { .. }));
        let mut out = Vec::new();
        for e in events {
            match e {
                egui::Event::Touch { id, phase, pos, .. } => {
                    let id = id.0.wrapping_add(1);
                    let p = pos - origin.to_vec2();
                    match phase {
                        egui::TouchPhase::Start => out.extend(self.pointer_down(id, p, now)),
                        egui::TouchPhase::Move => out.extend(self.pointer_move(id, p)),
                        egui::TouchPhase::End => out.extend(self.pointer_up(id, now)),
                        egui::TouchPhase::Cancel => self.pointer_cancel(id),
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } if !touch => {
                    if pressed {
                        out.extend(self.pointer_down(0, pos - origin.to_vec2(), now));
                    } else {
                        out.extend(self.pointer_up(0, now));
                    }
                }
                egui::Event::PointerMoved(pos) if !touch => {
                    out.extend(self.pointer_move(0, pos - origin.to_vec2()))
                }
                egui::Event::PointerGone if !touch => self.pointer_cancel(0),
                _ => {}
            }
        }
        out.extend(self.tick(now));
        out
    }

    /// A pointer goes down at `p`, relative to the keyboard's top left.
    pub fn pointer_down(&mut self, pointer: u64, p: Pos2, now: u64) -> Vec<Event> {
        self.routes.retain(|&(id, _)| id != pointer);
        if p.y < BAR_HEIGHT {
            self.routes.push((pointer, Region::Bar));
            self.bar_press = Some(BarPress {
                pointer,
                start_x: p.x,
                start_scroll: self.bar_scroll,
                dragged: false,
                target: self.bar_target(p.x),
            });
            Vec::new()
        } else {
            self.routes.push((pointer, Region::Keys));
            wrap(
                self.keyboard
                    .pointer_down(pointer, p.x, p.y - BAR_HEIGHT, now),
            )
        }
    }

    pub fn pointer_move(&mut self, pointer: u64, p: Pos2) -> Vec<Event> {
        match self.route(pointer) {
            Some(Region::Keys) => wrap(self.keyboard.pointer_move(pointer, p.x, p.y - BAR_HEIGHT)),
            Some(Region::Bar) => {
                let max = self.max_scroll();
                if let Some(b) = self.bar_press.as_mut().filter(|b| b.pointer == pointer) {
                    let dx = p.x - b.start_x;
                    if dx.abs() > DRAG_SLOP {
                        b.dragged = true;
                    }
                    if b.dragged {
                        self.bar_scroll = (b.start_scroll - dx).clamp(0.0, max);
                    }
                }
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    pub fn pointer_up(&mut self, pointer: u64, now: u64) -> Vec<Event> {
        let route = self.route(pointer);
        self.routes.retain(|&(id, _)| id != pointer);
        match route {
            Some(Region::Keys) => wrap(self.keyboard.pointer_up(pointer, now)),
            Some(Region::Bar) => match self.bar_press.take() {
                Some(b) if b.pointer == pointer && !b.dragged => match b.target {
                    Some(BarTarget::Candidate(i)) => vec![Event::SelectCandidate(i)],
                    Some(BarTarget::Undo) => vec![Event::Undo],
                    Some(BarTarget::Hide) => vec![Event::Hide],
                    Some(BarTarget::PrevPage) => vec![Event::PrevPage],
                    Some(BarTarget::NextPage) => vec![Event::NextPage],
                    Some(BarTarget::SwitchLayout) => {
                        let pc = !self.keyboard.pc();
                        self.keyboard.set_pc(pc);
                        vec![Event::LayoutSwitched(pc)]
                    }
                    None => Vec::new(),
                },
                _ => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    pub fn pointer_cancel(&mut self, pointer: u64) {
        match self.route(pointer) {
            Some(Region::Keys) => self.keyboard.pointer_cancel(),
            Some(Region::Bar) => self.bar_press = None,
            None => {}
        }
        self.routes.retain(|&(id, _)| id != pointer);
    }

    /// Long presses and key repeats due at `now`.
    pub fn tick(&mut self, now: u64) -> Vec<Event> {
        wrap(self.keyboard.tick(now))
    }

    /// When [`Osk::tick`] has work, in ms; schedule a repaint for then.
    pub fn next_deadline(&self) -> Option<u64> {
        self.keyboard.next_deadline()
    }

    /// Something is pressed, so the next frames should be drawn.
    pub fn is_pressed(&self) -> bool {
        self.keyboard.pressed().is_some() || self.bar_press.is_some()
    }

    fn route(&self, pointer: u64) -> Option<Region> {
        self.routes
            .iter()
            .find(|&&(id, _)| id == pointer)
            .map(|&(_, r)| r)
    }

    fn candidate_area(&self) -> (f32, f32) {
        let pages = if self.candidates.paged() {
            2.0 * PAGE_BUTTON
        } else {
            0.0
        };
        (0.0, (self.width - BAR_BUTTON - pages).max(0.0))
    }

    fn max_scroll(&self) -> f32 {
        let (left, right) = self.candidate_area();
        let total = self.candidate_spans.last().map_or(0.0, |s| s.1);
        (total - (right - left)).max(0.0)
    }

    fn bar_target(&self, x: f32) -> Option<BarTarget> {
        if x >= self.width - BAR_BUTTON {
            return Some(BarTarget::Hide);
        }
        if self.candidates.items.is_empty() {
            // The toolbar: Undo, then the layout switch.
            return if x < BAR_BUTTON {
                self.keyboard.undo_available().then_some(BarTarget::Undo)
            } else if x < 2.0 * BAR_BUTTON {
                Some(BarTarget::SwitchLayout)
            } else {
                None
            };
        }
        let (_, right) = self.candidate_area();
        if self.candidates.paged() && x >= right {
            return if x < right + PAGE_BUTTON {
                self.candidates.has_prev.then_some(BarTarget::PrevPage)
            } else {
                self.candidates.has_next.then_some(BarTarget::NextPage)
            };
        }
        let x = x + self.bar_scroll;
        self.candidate_spans
            .iter()
            .position(|&(l, r)| x >= l && x < r)
            .map(BarTarget::Candidate)
    }

    // ---- Drawing -----------------------------------------------------

    /// Draws the keyboard with its top left at `origin`, `width` dp wide.
    pub fn paint(&mut self, painter: &Painter, origin: Pos2, width: f32) {
        self.ensure_layout(width);
        let height = self.preferred_height();
        let t = &self.theme;
        painter.rect_filled(
            Rect::from_min_size(origin, vec2(width, height)),
            0.0,
            t.background,
        );
        self.paint_bar(painter, origin);
        let keys = origin + vec2(0.0, BAR_HEIGHT);
        self.paint_keys(painter, keys);
        // The preview may cover the candidate bar, but stays on the surface.
        self.paint_preview(painter, keys, origin.y);
    }

    fn paint_bar(&mut self, painter: &Painter, origin: Pos2) {
        let t = self.theme.clone();
        let center_y = origin.y + BAR_HEIGHT / 2.0;
        let hide = pos2(origin.x + self.width - BAR_BUTTON / 2.0, center_y);
        icons::draw(
            painter,
            AnyIcon::Extra(Extra::Collapse),
            hide,
            22.0,
            t.sub_text,
        );

        if self.candidates.items.is_empty() {
            let ink = if self.keyboard.undo_available() {
                t.text
            } else {
                t.sub_text
            };
            let undo = pos2(origin.x + BAR_BUTTON / 2.0, center_y);
            icons::draw(painter, AnyIcon::Key(Icon::Undo), undo, 22.0, ink);
            // The layout switch shows in the accent color on the PC layout.
            let switch = pos2(origin.x + BAR_BUTTON * 1.5, center_y);
            let ink = if self.keyboard.pc() { t.accent } else { t.text };
            icons::draw(painter, AnyIcon::Extra(Extra::Keyboard), switch, 22.0, ink);
            return;
        }

        if self.candidates.paged() {
            let (_, right) = self.candidate_area();
            for (i, (icon, on)) in [
                (Icon::Left, self.candidates.has_prev),
                (Icon::Right, self.candidates.has_next),
            ]
            .into_iter()
            .enumerate()
            {
                let x = origin.x + right + PAGE_BUTTON * (i as f32 + 0.5);
                let ink = if on {
                    t.text
                } else {
                    t.sub_text.gamma_multiply(0.4)
                };
                icons::draw(painter, AnyIcon::Key(icon), pos2(x, center_y), 20.0, ink);
            }
        }

        let galleys: Vec<_> = self
            .candidates
            .items
            .iter()
            .map(|s| {
                let (text, comment) = split_comment(s);
                let mut job = egui::text::LayoutJob::default();
                let format = |size, color| egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color,
                    valign: egui::Align::Center,
                    ..Default::default()
                };
                job.append(text, 0.0, format(CANDIDATE_TEXT, t.text));
                if let Some(c) = comment {
                    job.append(c, 4.0, format(COMMENT_TEXT, t.sub_text));
                }
                painter.layout_job(job)
            })
            .collect();
        self.candidate_spans.clear();
        let mut x = 0.0;
        for g in &galleys {
            let w = g.rect.width() + 2.0 * CANDIDATE_PAD;
            self.candidate_spans.push((x, x + w));
            x += w;
        }
        let (left, right) = self.candidate_area();
        if self.scroll_to_cursor {
            self.scroll_to_cursor = false;
            if let Some(&(l, r)) = self
                .candidates
                .cursor
                .and_then(|c| self.candidate_spans.get(c))
            {
                let view = right - left;
                if l < self.bar_scroll {
                    self.bar_scroll = l;
                } else if r > self.bar_scroll + view {
                    self.bar_scroll = r - view;
                }
            }
        }
        self.bar_scroll = self.bar_scroll.clamp(0.0, self.max_scroll());

        let clip = Rect::from_min_max(
            pos2(origin.x + left, origin.y),
            pos2(origin.x + right, origin.y + BAR_HEIGHT),
        );
        let p = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
        let pressed = match self.bar_press {
            Some(BarPress {
                dragged: false,
                target: Some(BarTarget::Candidate(i)),
                ..
            }) => Some(i),
            _ => None,
        };
        let active = pressed.or(self.candidates.cursor);
        for (i, (g, &(l, r))) in galleys.into_iter().zip(&self.candidate_spans).enumerate() {
            let x0 = origin.x + left + l - self.bar_scroll;
            let x1 = origin.x + left + r - self.bar_scroll;
            if x1 < clip.left() || x0 > clip.right() {
                continue;
            }
            let pill = Rect::from_min_max(
                pos2(x0 + 3.0, origin.y + 5.0),
                pos2(x1 - 3.0, origin.y + BAR_HEIGHT - 5.0),
            );
            if pressed == Some(i) {
                p.rect_filled(pill, CornerRadius::from(t.radius), t.pressed);
            } else if self.candidates.cursor == Some(i) {
                p.rect_filled(pill, CornerRadius::from(t.radius), t.focus);
            }
            let pos = pos2(
                (x0 + x1) * 0.5 - g.rect.width() / 2.0,
                center_y - g.rect.height() / 2.0,
            );
            p.galley(pos, g, t.text);
            if i + 1 < self.candidate_spans.len() && active != Some(i) && active != Some(i + 1) {
                let sep = Stroke::new(1.0, t.sub_text.gamma_multiply(0.35));
                p.line_segment(
                    [
                        pos2(x1, origin.y + 14.0),
                        pos2(x1, origin.y + BAR_HEIGHT - 14.0),
                    ],
                    sep,
                );
            }
        }
    }

    fn paint_keys(&self, painter: &Painter, origin: Pos2) {
        let t = &self.theme;
        let kb = &self.keyboard;
        let pressed = kb.pressed();
        for (r, row) in kb.rows().iter().enumerate() {
            for (c, k) in row.iter().enumerate() {
                if k.code == Code::Gap {
                    continue;
                }
                let is_pressed = pressed == Some((r, c));
                let on = kb.is_on(k);
                let rect = key_rect(origin, k);
                let color = if is_pressed {
                    t.pressed
                } else if on {
                    t.accent
                } else if k.is_function() {
                    t.special_key
                } else {
                    t.key
                };
                let radius = if is_pressed {
                    t.pressed_radius
                } else if kb.is_pill(k) {
                    rect.height() / 2.0
                } else {
                    t.radius
                }
                .min(rect.width().min(rect.height()) / 2.0);
                if let Some(shadow) = t.shadow {
                    painter.rect_filled(
                        rect.translate(vec2(0.0, 1.0)),
                        CornerRadius::from(radius),
                        shadow,
                    );
                }
                painter.rect_filled(rect, CornerRadius::from(radius), color);

                if let Some(h) = k.hint {
                    let corner = t.radius.min(rect.width().min(rect.height()) / 2.0);
                    let inset = (0.6 * (corner - 8.0)).max(0.0);
                    let hx = rect.right() - 7.0 - inset;
                    let hy = rect.top() + 8.5 + inset;
                    draw_centered(painter, &h.to_string(), 10.0, t.sub_text, pos2(hx, hy));
                }
                let ink = if on { t.on_accent } else { t.text };
                // The PC layout has smaller keys: smaller labels.
                let scale = if kb.page() == layout::Page::Pc {
                    0.8
                } else {
                    1.0
                };
                match kb.face(k) {
                    Face::Icon(icon) => icons::draw(
                        painter,
                        AnyIcon::Key(icon),
                        rect.center(),
                        22.0 * scale,
                        ink,
                    ),
                    Face::Numpad => {
                        draw_centered(
                            painter,
                            "12",
                            13.0,
                            ink,
                            pos2(rect.center().x, rect.center().y - 6.5),
                        );
                        draw_centered(
                            painter,
                            "34",
                            13.0,
                            ink,
                            pos2(rect.center().x, rect.center().y + 7.5),
                        );
                    }
                    Face::Text(label) => {
                        let n = label.chars().count();
                        let mut size = if n > 2 {
                            14.0
                        } else if n == 2 {
                            15.0
                        } else {
                            22.0
                        };
                        if n > 1 && matches!(k.code, Code::Symbol(_)) {
                            size = 18.0;
                        }
                        draw_centered(painter, &label, size * scale, ink, rect.center());
                    }
                }
                // A locked Ctrl, Alt, Super or Fn gets a bar under its label.
                if kb.is_locked(k) {
                    let y = rect.bottom() - 7.0;
                    let x = rect.center().x;
                    painter
                        .line_segment([pos2(x - 9.0, y), pos2(x + 9.0, y)], Stroke::new(2.0, ink));
                }
            }
        }
    }

    fn paint_preview(&self, painter: &Painter, origin: Pos2, min_top: f32) {
        let t = &self.theme;
        let kb = &self.keyboard;
        let Some(at) = kb.pressed() else {
            return;
        };
        let k = kb.key(at);
        if !k.previews() {
            return;
        }
        let r = key_rect(origin, k);
        let w = r.width() * 1.3;
        let h = r.height() * 1.15;
        let cx = r
            .center()
            .x
            .clamp(origin.x + w / 2.0, origin.x + self.width - w / 2.0);
        let top = (r.top() - h - 4.0).max(min_top);
        let p = Rect::from_min_size(pos2(cx - w / 2.0, top), vec2(w, h));
        let radius = CornerRadius::from(t.radius * 1.5);
        if let Some(shadow) = t.shadow {
            painter.rect_filled(p.translate(vec2(0.0, 2.0)), radius, shadow);
        }
        painter.rect_filled(p, radius, t.preview);
        let label = match (kb.long_pressed(), k.hint) {
            (true, Some(h)) => h.to_string(),
            _ => match kb.face(k) {
                Face::Text(s) => s,
                _ => return,
            },
        };
        draw_centered(painter, &label, 28.0, t.text, p.center());
    }
}

fn wrap(outputs: Vec<Output>) -> Vec<Event> {
    outputs.into_iter().map(Event::Output).collect()
}

fn key_rect(origin: Pos2, k: &Key) -> Rect {
    Rect::from_min_max(
        pos2(origin.x + k.rect.left, origin.y + k.rect.top),
        pos2(origin.x + k.rect.right, origin.y + k.rect.bottom),
    )
}

/// Draws `label` so that it looks centered at `center`: Latin letters and
/// digits by their x-height or cap height (descenders hang below), anything
/// else by its own ink, so 、 and 。 (drawn low and left in their em box)
/// and symbols such as `*` sit in the middle. Quotes keep their raised place.
fn draw_centered(painter: &Painter, label: &str, size: f32, color: Color32, center: Pos2) {
    let Some(first) = label.chars().next() else {
        return;
    };
    let font = FontId::proportional(size);
    let galley = painter.layout_no_wrap(label.to_owned(), font.clone(), color);
    let ascii = label.chars().all(|c| (c as u32) <= 0x7e);
    let single = label.chars().count() == 1;
    let ink = !ascii || (single && !first.is_alphanumeric() && !"'\"`".contains(first));
    let (x, y) = if ink {
        let b = galley.mesh_bounds;
        (center.x - b.center().x, center.y - b.center().y)
    } else {
        let lower = single && first.is_lowercase();
        let reference =
            painter.layout_no_wrap(if lower { "x" } else { "H" }.to_owned(), font, color);
        let b = reference.mesh_bounds;
        (
            center.x - galley.rect.width() / 2.0,
            center.y - b.center().y,
        )
    };
    painter.galley(pos2(x, y), galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osk_with(candidates: Candidates) -> Osk {
        let mut osk = Osk::new(Keyboard::default(), Theme::sweet(false));
        osk.ensure_layout(400.0);
        osk.set_candidates(candidates);
        osk
    }

    #[test]
    fn comments_split_off_the_candidate() {
        assert_eq!(
            split_comment("カンジ [[全] カタカナ]"),
            ("カンジ", Some("[[全] カタカナ]"))
        );
        assert_eq!(
            split_comment("かん [ひらがな]"),
            ("かん", Some("[ひらがな]"))
        );
        assert_eq!(split_comment("[a]"), ("[a]", None));
        assert_eq!(split_comment("漢字"), ("漢字", None));
    }

    #[test]
    fn page_buttons_sit_left_of_the_hide_button() {
        let mut osk = osk_with(Candidates {
            items: vec!["感じ".into(), "漢字".into()],
            cursor: Some(0),
            has_prev: false,
            has_next: true,
        });
        let next = 400.0 - BAR_BUTTON - PAGE_BUTTON / 2.0;
        let prev = next - PAGE_BUTTON;
        let tap = |osk: &mut Osk, x: f32| {
            osk.pointer_down(0, pos2(x, 20.0), 0);
            osk.pointer_up(0, 50)
        };
        assert_eq!(tap(&mut osk, next), [Event::NextPage]);
        assert!(tap(&mut osk, prev).is_empty(), "no previous page");
        assert_eq!(tap(&mut osk, 390.0), [Event::Hide]);
    }

    #[test]
    fn unpaged_candidates_have_no_page_buttons() {
        let osk = osk_with(Candidates {
            items: vec!["感じ".into()],
            ..Default::default()
        });
        assert_eq!(osk.candidate_area(), (0.0, 400.0 - BAR_BUTTON));
    }
}
