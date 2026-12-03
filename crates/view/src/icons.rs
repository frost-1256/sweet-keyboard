//! Line icons on a 24-unit grid, from Sweet IME's Android `Icons.java`.

use egui::{Color32, Painter, Pos2, Shape, Stroke, pos2};
use sweet_keyboard_layout::Icon;

/// Icons drawn by the view only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Collapse,
    /// Switches between the phone and the PC layout.
    Keyboard,
}

/// An icon to draw: a key's or a view-only one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnyIcon {
    Key(Icon),
    Extra(Extra),
}

/// Maps the 24-unit grid onto the screen.
struct Grid {
    origin: Pos2,
    unit: f32,
    stroke: Stroke,
    color: Color32,
}

impl Grid {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.origin.x + x * self.unit, self.origin.y + y * self.unit)
    }

    fn line(&self, painter: &Painter, points: &[(f32, f32)]) {
        let pts = points.iter().map(|&(x, y)| self.p(x, y)).collect();
        painter.add(Shape::line(pts, self.stroke));
    }

    fn closed(&self, painter: &Painter, points: &[(f32, f32)]) {
        let pts = points.iter().map(|&(x, y)| self.p(x, y)).collect();
        painter.add(Shape::closed_line(pts, self.stroke));
    }

    /// A convex polygon, filled.
    fn fill(&self, painter: &Painter, points: &[(f32, f32)]) {
        let pts = points.iter().map(|&(x, y)| self.p(x, y)).collect();
        painter.add(Shape::convex_polygon(pts, self.color, Stroke::NONE));
    }

    fn circle(&self, painter: &Painter, x: f32, y: f32, r: f32) {
        painter.circle_stroke(self.p(x, y), r * self.unit, self.stroke);
    }

    fn dot(&self, painter: &Painter, x: f32, y: f32, r: f32) {
        painter.circle_filled(self.p(x, y), r * self.unit, self.color);
    }

    fn round_rect(&self, painter: &Painter, corners: [f32; 4], radius: f32) {
        let [l, t, r, b] = corners;
        let rect = egui::Rect::from_min_max(self.p(l, t), self.p(r, b));
        painter.rect_stroke(
            rect,
            egui::CornerRadius::from(radius * self.unit),
            self.stroke,
            egui::StrokeKind::Middle,
        );
    }

    /// An open arrow head at (x, y) pointing right (`dir` 1) or left (-1).
    fn arrow_head(&self, painter: &Painter, x: f32, y: f32, dir: f32) {
        self.line(
            painter,
            &[(x - 5.0 * dir, y - 5.0), (x, y), (x - 5.0 * dir, y + 5.0)],
        );
    }
}

/// A polyline with curves flattened.
#[derive(Default)]
struct Path(Vec<(f32, f32)>);

impl Path {
    fn to(mut self, x: f32, y: f32) -> Self {
        self.0.push((x, y));
        self
    }

    fn quad(mut self, cx: f32, cy: f32, x: f32, y: f32) -> Self {
        let (x0, y0) = *self.0.last().expect("path start");
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            self.0.push((
                u * u * x0 + 2.0 * u * t * cx + t * t * x,
                u * u * y0 + 2.0 * u * t * cy + t * t * y,
            ));
        }
        self
    }

    fn cubic(mut self, c1: (f32, f32), c2: (f32, f32), x: f32, y: f32) -> Self {
        let (x0, y0) = *self.0.last().expect("path start");
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.0.push((
                a * x0 + b * c1.0 + c * c2.0 + d * x,
                a * y0 + b * c1.1 + c * c2.1 + d * y,
            ));
        }
        self
    }
}

/// Draws `icon` `size` points wide, centered at `center`.
pub fn draw(painter: &Painter, icon: AnyIcon, center: Pos2, size: f32, color: Color32) {
    let unit = size / 24.0;
    let g = Grid {
        origin: pos2(center.x - size / 2.0, center.y - size / 2.0),
        unit,
        stroke: Stroke::new(1.9 * unit, color),
        color,
    };
    match icon {
        AnyIcon::Key(Icon::Shift | Icon::ShiftOn | Icon::CapsLock) => {
            let caps = icon == AnyIcon::Key(Icon::CapsLock);
            let bottom = if caps { 16.5 } else { 19.5 };
            let outline = [
                (12.0, 3.5),
                (20.0, 12.0),
                (15.5, 12.0),
                (15.5, bottom),
                (8.5, bottom),
                (8.5, 12.0),
                (4.0, 12.0),
            ];
            if icon != AnyIcon::Key(Icon::Shift) {
                // Not convex: fill the head and the stem apart.
                g.fill(painter, &[(12.0, 3.5), (20.0, 12.0), (4.0, 12.0)]);
                g.fill(
                    painter,
                    &[(8.5, 11.5), (15.5, 11.5), (15.5, bottom), (8.5, bottom)],
                );
            }
            g.closed(painter, &outline);
            if caps {
                g.line(painter, &[(8.5, 20.0), (15.5, 20.0)]);
            }
        }
        AnyIcon::Key(Icon::Backspace) => {
            let p = Path::default()
                .to(8.5, 5.5)
                .to(19.0, 5.5)
                .quad(21.5, 5.5, 21.5, 8.0)
                .to(21.5, 16.0)
                .quad(21.5, 18.5, 19.0, 18.5)
                .to(8.5, 18.5)
                .to(2.5, 12.0);
            g.closed(painter, &p.0);
            g.line(painter, &[(11.5, 9.0), (17.5, 15.0)]);
            g.line(painter, &[(17.5, 9.0), (11.5, 15.0)]);
        }
        AnyIcon::Key(Icon::Return) => {
            let p = Path::default()
                .to(19.0, 5.0)
                .to(19.0, 10.5)
                .quad(19.0, 13.5, 16.0, 13.5)
                .to(5.0, 13.5);
            g.line(painter, &p.0);
            g.arrow_head(painter, 5.0, 13.5, -1.0);
        }
        AnyIcon::Key(Icon::Left) => g.fill(painter, &[(15.5, 6.5), (7.5, 12.0), (15.5, 17.5)]),
        AnyIcon::Key(Icon::Right) => g.fill(painter, &[(8.5, 6.5), (16.5, 12.0), (8.5, 17.5)]),
        AnyIcon::Key(Icon::Up) => g.fill(painter, &[(6.5, 15.5), (12.0, 7.5), (17.5, 15.5)]),
        AnyIcon::Key(Icon::Down) => g.fill(painter, &[(6.5, 8.5), (12.0, 16.5), (17.5, 8.5)]),
        AnyIcon::Key(Icon::Globe) => {
            g.circle(painter, 12.0, 12.0, 9.0);
            let oval: Vec<(f32, f32)> = (0..32)
                .map(|i| {
                    let t = i as f32 / 32.0 * std::f32::consts::TAU;
                    (12.0 + 4.0 * t.cos(), 12.0 + 9.0 * t.sin())
                })
                .collect();
            g.closed(painter, &oval);
            g.line(painter, &[(3.0, 12.0), (21.0, 12.0)]);
            let thin = Grid {
                stroke: Stroke::new(1.5 * unit, color),
                ..g
            };
            thin.line(painter, &[(4.3, 7.5), (19.7, 7.5)]);
            thin.line(painter, &[(4.3, 16.5), (19.7, 16.5)]);
        }
        AnyIcon::Key(Icon::Undo) => {
            let p = Path::default()
                .to(5.0, 9.0)
                .to(14.5, 9.0)
                .cubic((17.8, 9.0), (20.5, 11.7), 20.5, 15.0)
                .cubic((20.5, 18.3), (17.8, 21.0), 14.5, 21.0)
                .to(9.0, 21.0);
            g.line(painter, &p.0);
            g.arrow_head(painter, 5.0, 9.0, -1.0);
        }
        AnyIcon::Extra(Extra::Collapse) => {
            g.line(painter, &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)])
        }
        AnyIcon::Extra(Extra::Keyboard) => {
            g.round_rect(painter, [2.5, 5.5, 21.5, 18.5], 2.5);
            for i in 0..4 {
                let x = 6.5 + i as f32 * 3.7;
                g.dot(painter, x, 9.5, 0.9);
                g.dot(painter, x, 12.3, 0.9);
            }
            g.line(painter, &[(8.0, 15.3), (16.0, 15.3)]);
        }
    }
}
