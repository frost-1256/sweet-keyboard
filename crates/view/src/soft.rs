//! Draws egui's output on the CPU into a 32-bit ARGB buffer (the layout of
//! Wayland's `wl_shm` ARGB8888 and of X11 32-bit images), so the keyboard
//! needs no GPU context. The keyboard redraws only on input, and its
//! meshes are flat rectangles and text, so this stays cheap.

use std::collections::HashMap;

use egui::epaint::textures::TexturesDelta;
use egui::epaint::{ClippedPrimitive, ClippedShape, ImageData, Mesh, Primitive, TextureId, Vertex};
use egui::{Color32, Pos2};

struct Texture {
    width: usize,
    height: usize,
    /// Premultiplied sRGBA.
    pixels: Vec<Color32>,
}

impl Texture {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        let c = self.pixels[y * self.width + x];
        [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
    }

    /// Bilinear sample at normalized `uv`.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = u * self.width as f32 - 0.5;
        let y = v * self.height as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let a = self.texel(x0, y0);
        let b = self.texel(x0 + 1, y0);
        let c = self.texel(x0, y0 + 1);
        let d = self.texel(x0 + 1, y0 + 1);
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }
}

/// Damaged rectangle in physical buffer pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Keeps egui's textures and previous frame's shapes to redraw only the
/// damaged region.
#[derive(Default)]
pub struct SoftRenderer {
    textures: HashMap<TextureId, Texture>,
    prev_shapes: Vec<ClippedShape>,
    prev_size: (usize, usize),
    prev_ppp_bits: u32,
    prev_clear: Color32,
}

/// A target buffer: `width` x `height` pixels of `0xAARRGGBB`, premultiplied.
pub struct Target<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

impl SoftRenderer {
    pub fn update_textures(&mut self, delta: &TexturesDelta) {
        for (id, d) in delta
            .set
            .iter()
            .flat_map(|(id, ds)| ds.iter().map(move |d| (id, d)))
        {
            let ImageData::Color(image) = &d.image;
            let [w, h] = image.size;
            match d.pos {
                None => {
                    self.textures.insert(
                        *id,
                        Texture {
                            width: w,
                            height: h,
                            pixels: image.pixels.clone(),
                        },
                    );
                }
                Some([px, py]) => {
                    let Some(t) = self.textures.get_mut(id) else {
                        continue;
                    };
                    for row in 0..h {
                        let dst = (py + row) * t.width + px;
                        t.pixels[dst..dst + w]
                            .copy_from_slice(&image.pixels[row * w..(row + 1) * w]);
                    }
                }
            }
        }
    }

    pub fn free_textures(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    /// Forces the next [`render_osk`] call to redraw the entire buffer.
    pub fn invalidate(&mut self) {
        self.prev_shapes.clear();
    }

    /// Fills the target with `clear` and draws `primitives` at `pixels_per_point`.
    pub fn render(
        &self,
        target: &mut Target<'_>,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        clear: Color32,
    ) {
        self.render_region(
            target,
            primitives,
            pixels_per_point,
            clear,
            [0, 0, target.width as i64, target.height as i64],
        );
    }

    /// Clears and redraws only `region` (`[min_x, min_y, max_x, max_y]` in
    /// physical pixels).
    pub fn render_region(
        &self,
        target: &mut Target<'_>,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        clear: Color32,
        region: [i64; 4],
    ) {
        let rx0 = region[0].clamp(0, target.width as i64) as usize;
        let ry0 = region[1].clamp(0, target.height as i64) as usize;
        let rx1 = region[2].clamp(0, target.width as i64) as usize;
        let ry1 = region[3].clamp(0, target.height as i64) as usize;
        if rx0 >= rx1 || ry0 >= ry1 {
            return;
        }
        let bg = argb(clear);
        if rx0 == 0 && rx1 == target.width && ry0 == 0 && ry1 == target.height {
            target.pixels.fill(bg);
        } else {
            for y in ry0..ry1 {
                let row = y * target.width;
                target.pixels[row + rx0..row + rx1].fill(bg);
            }
        }
        for p in primitives {
            let Primitive::Mesh(mesh) = &p.primitive else {
                continue;
            };
            let Some(texture) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = [
                (p.clip_rect.min.x * pixels_per_point)
                    .round()
                    .max(0.0)
                    .max(rx0 as f32) as i64,
                (p.clip_rect.min.y * pixels_per_point)
                    .round()
                    .max(0.0)
                    .max(ry0 as f32) as i64,
                ((p.clip_rect.max.x * pixels_per_point).round() as i64).min(rx1 as i64),
                ((p.clip_rect.max.y * pixels_per_point).round() as i64).min(ry1 as i64),
            ];
            if clip[0] >= clip[2] || clip[1] >= clip[3] {
                continue;
            }
            draw_mesh(target, mesh, texture, pixels_per_point, clip);
        }
    }
}

fn argb(c: Color32) -> u32 {
    (c.a() as u32) << 24 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32
}

fn draw_mesh(target: &mut Target<'_>, mesh: &Mesh, texture: &Texture, ppp: f32, clip: [i64; 4]) {
    for tri in mesh.indices.as_chunks::<3>().0 {
        let v = [
            &mesh.vertices[tri[0] as usize],
            &mesh.vertices[tri[1] as usize],
            &mesh.vertices[tri[2] as usize],
        ];
        draw_triangle(target, v, texture, ppp, clip);
    }
}

fn edge(a: Pos2, b: Pos2, x: f32, y: f32) -> f32 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}

fn rgba(c: Color32) -> [f32; 4] {
    [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
}

fn draw_triangle(
    target: &mut Target<'_>,
    v: [&Vertex; 3],
    texture: &Texture,
    ppp: f32,
    clip: [i64; 4],
) {
    let p = [v[0].pos * ppp, v[1].pos * ppp, v[2].pos * ppp];
    let area = edge(p[0], p[1], p[2].x, p[2].y);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = (p[0].x.min(p[1].x).min(p[2].x).floor() as i64).max(clip[0]);
    let min_y = (p[0].y.min(p[1].y).min(p[2].y).floor() as i64).max(clip[1]);
    let max_x = (p[0].x.max(p[1].x).max(p[2].x).ceil() as i64).min(clip[2]);
    let max_y = (p[0].y.max(p[1].y).max(p[2].y).ceil() as i64).min(clip[3]);
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let colors = [rgba(v[0].color), rgba(v[1].color), rgba(v[2].color)];
    let same_color = v[0].color == v[1].color && v[1].color == v[2].color;
    // Untextured shapes all sample egui's white texel: sample it once.
    let flat_uv = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    let flat_texel = flat_uv.then(|| texture.sample(v[0].uv.x, v[0].uv.y));
    let inv = 1.0 / area;
    // A solid, opaque triangle (most of a key's fill) is a plain copy.
    let solid = match flat_texel {
        Some(t) if same_color => {
            let c = [
                colors[0][0] * t[0] / 255.0,
                colors[0][1] * t[1] / 255.0,
                colors[0][2] * t[2] / 255.0,
                colors[0][3] * t[3] / 255.0,
            ];
            (c[3] >= 254.5).then(|| {
                0xff00_0000
                    | (c[0].round() as u32) << 16
                    | (c[1].round() as u32) << 8
                    | c[2].round() as u32
            })
        }
        _ => None,
    };
    // The barycentric weights change by a constant step per pixel.
    let (dw0x, dw1x) = ((p[1].y - p[2].y) * inv, (p[2].y - p[0].y) * inv);
    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        let row = y as usize * target.width;
        let px0 = min_x as f32 + 0.5;
        let mut w0 = edge(p[1], p[2], px0, py) * inv;
        let mut w1 = edge(p[2], p[0], px0, py) * inv;
        for x in min_x..max_x {
            let (a, b) = (w0, w1);
            w0 += dw0x;
            w1 += dw1x;
            let (w0, w1) = (a, b);
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            if let Some(s) = solid {
                target.pixels[row + x as usize] = s;
                continue;
            }
            let color = if same_color {
                colors[0]
            } else {
                let mut c = [0.0; 4];
                for i in 0..4 {
                    c[i] = colors[0][i] * w0 + colors[1][i] * w1 + colors[2][i] * w2;
                }
                c
            };
            let texel = flat_texel.unwrap_or_else(|| {
                let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                let t = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                texture.sample(u, t)
            });
            let src = [
                color[0] * texel[0] / 255.0,
                color[1] * texel[1] / 255.0,
                color[2] * texel[2] / 255.0,
                color[3] * texel[3] / 255.0,
            ];
            if src[3] <= 0.0 {
                continue;
            }
            let i = row + x as usize;
            let d = target.pixels[i];
            let k = 1.0 - src[3] / 255.0;
            let blend = |s: f32, shift: u32| -> u32 {
                let dc = ((d >> shift) & 0xff) as f32;
                ((s + dc * k).round().clamp(0.0, 255.0) as u32) << shift
            };
            target.pixels[i] =
                blend(src[3], 24) | blend(src[0], 16) | blend(src[1], 8) | blend(src[2], 0);
        }
    }
}

/// Runs egui for one frame of `osk` and draws only the changed region into
/// `target`, whose size is the keyboard's size times `pixels_per_point`.
/// Returns `None` when nothing visually changed since the previous frame.
pub fn render_osk(
    ctx: &egui::Context,
    renderer: &mut SoftRenderer,
    osk: &mut crate::Osk,
    target: &mut Target<'_>,
    pixels_per_point: f32,
) -> Option<Damage> {
    let size = egui::vec2(target.width as f32, target.height as f32) / pixels_per_point;
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    raw.viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(pixels_per_point);
    let mut full = ctx.run_ui(raw, |ui| {
        let painter = ui.ctx().layer_painter(egui::LayerId::background());
        osk.paint(&painter, Pos2::ZERO, size.x);
    });
    renderer.update_textures(&full.textures_delta);

    let clear = osk.theme.background;
    let ppp = full.pixels_per_point;
    let full_rect = [0, 0, target.width as i64, target.height as i64];
    let texture_replaced = full
        .textures_delta
        .set
        .values()
        .flatten()
        .any(|d| d.pos.is_none());
    let need_full = renderer.prev_shapes.is_empty()
        || texture_replaced
        || renderer.prev_size != (target.width, target.height)
        || renderer.prev_ppp_bits != ppp.to_bits()
        || renderer.prev_clear != clear;

    let dirty = if need_full {
        Some(full_rect)
    } else {
        diff_shapes(
            &renderer.prev_shapes,
            &full.shapes,
            ppp,
            target.width as i64,
            target.height as i64,
        )
    };

    let Some(region) = dirty else {
        renderer.free_textures(&full.textures_delta);
        full.textures_delta.clear();
        return None;
    };

    renderer.prev_shapes = full.shapes.clone();
    renderer.prev_size = (target.width, target.height);
    renderer.prev_ppp_bits = ppp.to_bits();
    renderer.prev_clear = clear;

    let primitives = ctx.tessellate(full.shapes, ppp);
    renderer.render_region(target, &primitives, ppp, clear, region);
    renderer.free_textures(&full.textures_delta);
    full.textures_delta.clear();

    Some(Damage {
        x: region[0] as i32,
        y: region[1] as i32,
        width: (region[2] - region[0]) as i32,
        height: (region[3] - region[1]) as i32,
    })
}

/// Computes the physical-pixel bounding box of all shapes that changed between
/// `prev` and `curr`, tolerating small insertions/deletions (e.g. a pressed
/// key dropping its shadow or adding a key preview popup).
fn diff_shapes(
    prev: &[ClippedShape],
    curr: &[ClippedShape],
    ppp: f32,
    width: i64,
    height: i64,
) -> Option<[i64; 4]> {
    const WINDOW: usize = 8;
    let mut dirty: Option<[i64; 4]> = None;
    let mut union = |s: &ClippedShape| {
        let r = s.shape.visual_bounding_rect().intersect(s.clip_rect);
        if !r.is_positive() {
            return;
        }
        // Expand by 2 dp for anti-aliased edges and stroke rounding.
        let pad = 2.0;
        let x0 = ((r.min.x - pad) * ppp).floor().max(0.0) as i64;
        let y0 = ((r.min.y - pad) * ppp).floor().max(0.0) as i64;
        let x1 = (((r.max.x + pad) * ppp).ceil() as i64).min(width);
        let y1 = (((r.max.y + pad) * ppp).ceil() as i64).min(height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        dirty = Some(match dirty {
            None => [x0, y0, x1, y1],
            Some([ax0, ay0, ax1, ay1]) => [ax0.min(x0), ay0.min(y0), ax1.max(x1), ay1.max(y1)],
        });
    };

    let (mut i, mut j) = (0, 0);
    while i < prev.len() && j < curr.len() {
        if prev[i] == curr[j] {
            i += 1;
            j += 1;
            continue;
        }
        // Look ahead in a small window to resynchronize after insertions/deletions.
        let mut matched = false;
        'search: for dist in 1..=WINDOW {
            if j + dist < curr.len() && prev[i] == curr[j + dist] {
                for s in &curr[j..j + dist] {
                    union(s);
                }
                j += dist;
                matched = true;
                break 'search;
            }
            if i + dist < prev.len() && prev[i + dist] == curr[j] {
                for s in &prev[i..i + dist] {
                    union(s);
                }
                i += dist;
                matched = true;
                break 'search;
            }
        }
        if !matched {
            union(&prev[i]);
            union(&curr[j]);
            i += 1;
            j += 1;
        }
    }
    for s in &prev[i..] {
        union(s);
    }
    for s in &curr[j..] {
        union(s);
    }
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Osk, Theme};
    use sweet_keyboard_layout::Keyboard;

    #[test]
    fn dirty_rect_matches_full_render_byte_for_byte() {
        let ctx = egui::Context::default();
        let mut osk = Osk::new(Keyboard::default(), Theme::sweet(false));
        let ppp = 1.5_f32;
        let w = (400.0 * ppp).round() as usize;
        let h = (osk.preferred_height() * ppp).round() as usize;

        let mut renderer = SoftRenderer::default();
        let mut pixels = vec![0u32; w * h];
        let mut target = Target {
            pixels: &mut pixels,
            width: w,
            height: h,
        };

        // 1. First frame is a full render.
        let d1 = render_osk(&ctx, &mut renderer, &mut osk, &mut target, ppp).unwrap();
        assert_eq!(
            d1,
            Damage {
                x: 0,
                y: 0,
                width: w as i32,
                height: h as i32
            }
        );

        // 2. Second identical frame reports no damage.
        assert_eq!(
            render_osk(&ctx, &mut renderer, &mut osk, &mut target, ppp),
            None
        );

        // 3. Pressing a key damages only a small region and matches a fresh full render.
        let _ = osk.pointer_down(0, egui::pos2(200.0, 140.0), 100);
        let d3 = render_osk(&ctx, &mut renderer, &mut osk, &mut target, ppp).unwrap();
        assert!(d3.width < w as i32 && d3.height < h as i32, "damage={d3:?}");

        let fresh_ctx = egui::Context::default();
        let mut fresh_renderer = SoftRenderer::default();
        let mut expected = vec![0u32; w * h];
        let mut expected_target = Target {
            pixels: &mut expected,
            width: w,
            height: h,
        };
        render_osk(
            &fresh_ctx,
            &mut fresh_renderer,
            &mut osk,
            &mut expected_target,
            ppp,
        );
        assert_eq!(pixels, expected);
    }
}
