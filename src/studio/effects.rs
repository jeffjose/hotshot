//! Blurs, spotlights and zoom lenses on the canvas: layers that change
//! what is under them in the frame rather than only draw over it. Each
//! works on what the frame shows beneath it at the size it is drawn at,
//! pictures and layers alike, so that a frame exported at twice the size
//! is blurred, darkened or enlarged from pixels drawn at twice the size
//! too, and a part of the frame drawn on its own comes out as it does in
//! the whole.

use super::*;

/// Whether a tool's layers change what is beneath them, rather than
/// draw over it.
pub(super) fn changes_beneath(tool: Tool) -> bool {
    matches!(tool, Tool::Blur | Tool::Spotlight | Tool::Zoom)
}

/// How a handle of a zoom's lens pulls: by its middle, which moves it,
/// as 2, or by its rim, which makes it larger, as 3.
pub(super) const LENS: i32 = 12;

/// A zoom made so many times larger, its lens's middle where it was.
pub(super) fn magnify(shape: &mut Shape, times: f32) {
    let (of, _) = shape.zoomed();
    let times = times.clamp(1.25, 12.0);
    let (from, far) = (shape.points[2], shape.points[3]);
    let middle = ((from.0 + far.0) / 2.0, (from.1 + far.1) / 2.0);
    let (w, h) = (of.w as f32 * times / 2.0, of.h as f32 * times / 2.0);
    (shape.points[2], shape.points[3]) = ((middle.0 - w, middle.1 - h), (middle.0 + w, middle.1 + h));
}

/// A zoom pulled by a handle, from as it was when it was taken hold of:
/// its lens moved by its middle or made larger by its rim, or what it is
/// of made larger or smaller by a corner, its lens as many times larger
/// as it was, about the same middle.
pub(super) fn pull_zoom(shape: &mut Shape, was: &Shape, pull: (i32, i32), from: (f32, f32), at: (f32, f32)) {
    let (dx, dy) = (at.0 - from.0, at.1 - from.1);
    match pull {
        (LENS, 2) => {
            for point in 2..4 {
                shape.points[point] = (was.points[point].0 + dx, was.points[point].1 + dy);
            }
        }
        (LENS, _) => shape.zoom_to(3, at),
        (px, py) => {
            let times = was.zoom_times();
            let (of, _) = was.zoomed();
            let (mut left, mut top, mut right, mut bottom) = (of.x as f32, of.y as f32, of.right() as f32, of.bottom() as f32);
            if px < 0 { left = (left + dx).min(right - 4.0) } else if px > 0 { right = (right + dx).max(left + 4.0) }
            if py < 0 { top = (top + dy).min(bottom - 4.0) } else if py > 0 { bottom = (bottom + dy).max(top + 4.0) }
            (shape.points[0], shape.points[1]) = ((left, top), (right, bottom));
            (shape.points[2], shape.points[3]) = (was.points[2], was.points[3]);
            magnify(shape, times);
        }
    }
    shape.touch();
}

/// The two ways a blur hides what is under it: a mosaic of squares, as
/// capture mode's does, or smoothly, as frosted glass does. Kept in the
/// shape's `style`, which a blur has no other use for.
pub(super) const MOSAIC: u8 = 0;
pub(super) const SMOOTH: u8 = 1;

/// How strong a blur is, in pixels of the frame: how large the squares
/// of a mosaic are, or how far a smooth blur reaches. Capture mode's,
/// from its width of line.
pub(super) fn strength(shape: &Shape) -> f32 {
    (shape.stroke * 3.0 + 4.0).max(4.0)
}

/// The width of line that gives a blur a strength.
pub(super) fn stroke_for(strength: f32) -> f32 {
    (strength.clamp(4.0, 244.0) - 4.0) / 3.0
}

/// How much a spotlight darkens what it is not on, in percent: kept in
/// its `number`, which a spotlight has no other use for, none there
/// meaning capture mode's, which keeps 96 of 256 of the brightness.
pub(super) fn dim(shape: &Shape) -> u32 {
    match shape.number {
        1..=100 => shape.number,
        _ => 63,
    }
}

/// What a spotlight is on: its box, how round its corners are, and
/// whether it is the oval in its box instead (kept in `filled`).
struct Lit {
    frame: (f32, f32, f32, f32),
    radius: f32,
    round: bool,
}

impl Lit {
    /// How much of a point it is on, with an edge a pixel soft.
    fn cover(&self, x: f32, y: f32) -> f32 {
        let (left, top, w, h) = self.frame;
        let (hw, hh) = (w / 2.0, h / 2.0);
        let (dx, dy) = ((x - left - hw).abs(), (y - top - hh).abs());
        if dx > hw + 1.0 || dy > hh + 1.0 {
            return 0.0;
        }
        let away = match self.round {
            true => {
                let (rx, ry) = (hw.max(0.5), hh.max(0.5));
                let (nx, ny) = (dx / rx, dy / ry);
                ((nx * nx + ny * ny).sqrt() - 1.0) * rx.min(ry)
            }
            false => {
                let radius = self.radius.clamp(0.0, hw.min(hh));
                let (qx, qy) = (dx - hw + radius, dy - hh + radius);
                let (ax, ay) = (qx.max(0.0), qy.max(0.0));
                (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - radius
            }
        };
        (0.5 - away).clamp(0.0, 1.0)
    }
}

/// A pixel with black laid over it, `amount` of it: what is see-through
/// becomes as dark as what is not.
fn darkened(pixel: u32, amount: f32) -> u32 {
    let alpha = (pixel >> 24) as f32 / 255.0;
    let shown = alpha + amount * (1.0 - alpha);
    if shown <= 0.0 {
        return pixel;
    }
    let keep = alpha * (1.0 - amount) / shown;
    let channel = |shift: u32| (((pixel >> shift & 255) as f32 * keep).round() as u32).min(255) << shift;
    ((shown * 255.0).round() as u32).min(255) << 24 | channel(16) | channel(8) | channel(0)
}

/// The largest a blur or a zoom is worked out at: zoomed further in, it
/// is worked out at this and shown larger, or what it takes from under it
/// would be millions of pixels at 25600%.
const EFFECT_TIMES: f32 = 8.0;

impl Doc {
    /// The same as `change_beneath`, but a blur or a zoom wanted larger
    /// than `EFFECT_TIMES` is worked out at that, over what is under it
    /// drawn at that, and where it changes that it is laid over the part,
    /// each pixel from the nearest of it. A spotlight, which takes nothing
    /// from under it, is worked out at any size.
    pub(super) fn change_beneath_at_most(&self, index: usize, out: &mut [u32], part: Rect, times: f32, text: &mut Text) {
        let large = matches!(self.layers.get(index).map(|layer| &layer.kind), Some(Kind::Shape(shape)) if shape.tool != Tool::Spotlight);
        if times <= EFFECT_TIMES || !large || part.is_empty() {
            return self.change_beneath(index, out, part, times, text);
        }
        let by = times / EFFECT_TIMES;
        let (left, top) = ((part.x as f32 / by).floor() as i32, (part.y as f32 / by).floor() as i32);
        let small = Rect::new(left, top, (part.right() as f32 / by).ceil() as i32 - left + 1, (part.bottom() as f32 / by).ceil() as i32 - top + 1);
        let before = self.render_under(index, EFFECT_TIMES, small, text);
        let mut after = before.clone();
        self.change_beneath(index, &mut after, small, EFFECT_TIMES, text);
        let columns: Vec<usize> = (part.x..part.right()).map(|x| ((((x as f32 + 0.5) / by).floor() as i32 - small.x).clamp(0, small.w - 1)) as usize).collect();
        out.par_chunks_mut(part.w as usize).enumerate().for_each(|(row, line)| {
            let from = ((((part.y + row as i32) as f32 + 0.5) / by).floor() as i32 - small.y).clamp(0, small.h - 1) as usize * small.w as usize;
            for (pixel, &column) in line.iter_mut().zip(&columns) {
                if after[from + column] != before[from + column] {
                    *pixel = after[from + column];
                }
            }
        });
    }

    /// A layer that changes what is under it, laid over the part of the
    /// frame drawn so far, `times` its size.
    pub(super) fn change_beneath(&self, index: usize, out: &mut [u32], part: Rect, times: f32, text: &mut Text) {
        let Some(Layer { kind: Kind::Shape(shape), .. }) = self.layers.get(index) else { return };
        let shape = if times == 1.0 { shape.clone() } else { scaled(shape, times) };
        let whole = self.whole(times);
        match shape.tool {
            Tool::Blur => self.blur(index, &shape, out, (part, whole, times), text),
            Tool::Spotlight => self.spotlight(index, out, part, times),
            Tool::Zoom => self.zoom(index, &shape, out, (part, whole, times), text),
            _ => {}
        }
    }

    /// A zoom, as capture mode draws it, on what is under it: what it is
    /// of and its lens are drawn on a sheet that holds both, from what is
    /// beneath there, and as much of the sheet as is in the part laid
    /// over it, so that the lens shows what it is of though that is far
    /// outside the part.
    fn zoom(&self, index: usize, shape: &Shape, out: &mut [u32], (part, whole, times): (Rect, Rect, f32), text: &mut Text) {
        let sheet = shape.bounds(text).inflate((shape.stroke * 3.0) as i32 + 10).intersect(whole);
        let shown = sheet.intersect(part);
        if shown.is_empty() || i64::from(sheet.w) * i64::from(sheet.h) > 64_000_000 {
            return;
        }
        let mut pixels = self.beneath(index, out, part, sheet, times, text);
        let mut flat = shape.clone();
        flat.translate(-sheet.x as f32, -sheet.y as f32);
        draw_shape(&mut pixels, sheet.w, sheet.h, &flat, text);
        for y in shown.y..shown.bottom() {
            let from = ((y - sheet.y) * sheet.w + shown.x - sheet.x) as usize;
            let into = ((y - part.y) * part.w + shown.x - part.x) as usize;
            out[into..into + shown.w as usize].copy_from_slice(&pixels[from..from + shown.w as usize]);
        }
    }

    /// The spotlights: all that is under the topmost of them darkened but
    /// what any of them is on, once, as capture mode does, so that two
    /// spotlights do not each darken what the other is on. The topmost
    /// says how dark.
    fn spotlight(&self, index: usize, out: &mut [u32], part: Rect, times: f32) {
        let lit: Vec<(usize, Shape)> = self.layers.iter().enumerate().filter_map(|(at, layer)| match &layer.kind {
            Kind::Shape(shape) if shape.tool == Tool::Spotlight && !layer.hidden => Some((at, if times == 1.0 { shape.clone() } else { scaled(shape, times) })),
            _ => None,
        }).collect();
        let Some((top, shape)) = lit.last() else { return };
        // One of the page's own darkens all under it on the page, frames
        // and all, as the page is drawn: not here.
        if *top != index || self.page {
            return;
        }
        let dark = dim(shape) as f32 / 100.0;
        let shapes: Vec<Lit> = lit.iter().map(|(_, shape)| Lit { frame: shape.frame(), radius: shape.radius, round: shape.filled }).collect();
        out.par_chunks_mut(part.w.max(1) as usize).enumerate().for_each(|(row, pixels)| {
            let y = (part.y + row as i32) as f32 + 0.5;
            for (column, pixel) in pixels.iter_mut().enumerate() {
                let x = (part.x + column as i32) as f32 + 0.5;
                let inside = shapes.iter().map(|lit| lit.cover(x, y)).fold(0.0f32, f32::max);
                let amount = dark * (1.0 - inside);
                if amount > 0.0 {
                    *pixel = darkened(*pixel, amount);
                }
            }
        });
    }

    /// The page's own spotlights: everything drawn under the topmost of
    /// them in the window, the frames and the page round them, darkened
    /// but what any of them is on, once, within the view, as the topmost
    /// says; the page's points shown `zoom` times larger from `pan`.
    pub(super) fn light_page(&self, out: &mut [u32], width: i32, view: Rect, (zoom, pan): (f32, (f32, f32))) {
        let lit: Vec<&Shape> = self.layers.iter().filter_map(|layer| match &layer.kind {
            Kind::Shape(shape) if shape.tool == Tool::Spotlight && !layer.hidden => Some(shape),
            _ => None,
        }).collect();
        let Some(top) = lit.last() else { return };
        let dark = dim(top) as f32 / 100.0;
        let shapes: Vec<Lit> = lit.iter().map(|shape| {
            let (x, y, w, h) = shape.frame();
            Lit { frame: (x * zoom + pan.0, y * zoom + pan.1, w * zoom, h * zoom), radius: shape.radius * zoom, round: shape.filled }
        }).collect();
        let rows = &mut out[(view.y * width) as usize..(view.bottom() * width) as usize];
        rows.par_chunks_mut(width.max(1) as usize).enumerate().for_each(|(row, line)| {
            let y = (view.y + row as i32) as f32 + 0.5;
            for (column, pixel) in line.iter_mut().enumerate().take(view.right() as usize).skip(view.x as usize) {
                let inside = shapes.iter().map(|lit| lit.cover(column as f32 + 0.5, y)).fold(0.0f32, f32::max);
                let keep = 1.0 - dark * (1.0 - inside);
                if keep < 1.0 {
                    let channel = |shift: u32| (((*pixel >> shift & 255) as f32 * keep).round() as u32).min(255) << shift;
                    *pixel = channel(16) | channel(8) | channel(0);
                }
            }
        });
    }

    /// What is beneath a layer in a rectangle of the frame as drawn: from
    /// the part drawn so far, if it holds all of it, or drawn afresh.
    fn beneath(&self, index: usize, out: &[u32], part: Rect, want: Rect, times: f32, text: &mut Text) -> Vec<u32> {
        match part.intersect(want) == want {
            true => canvas::crop(out, part.w, want.moved(-part.x, -part.y)),
            false => self.render_under(index, times, want, text),
        }
    }

    /// A blur: what is under its box, as a mosaic or smoothly. A mosaic's
    /// squares are counted from the corner of its box, and a smooth blur
    /// takes in what is round the box too, so that any part of it drawn
    /// on its own is as it is in the whole.
    fn blur(&self, index: usize, shape: &Shape, out: &mut [u32], (part, whole, times): (Rect, Rect, f32), text: &mut Text) {
        let area = shape.frame_rect().intersect(whole);
        let seen = area.intersect(part);
        if seen.is_empty() {
            return;
        }
        let reach = strength(shape);
        match shape.style {
            SMOOTH => {
                // Three passes of a box each way are near enough a
                // gaussian, and each reaches its radius further.
                let radius = ((reach * 0.6).round() as i32).max(1);
                let want = seen.inflate(3 * radius).intersect(whole);
                let under = self.beneath(index, out, part, want, times, text);
                let mut planes = premultiplied_u32(&under);
                let (ww, wh, rad) = (want.w as usize, want.h as usize, radius as usize);
                planes.par_iter_mut().for_each(|plane| {
                    let mut tmp = vec![0u32; plane.len()];
                    for _ in 0..3 {
                        box_pass_horiz_u32(plane, &mut tmp, ww, wh, rad);
                        std::mem::swap(plane, &mut tmp);
                    }
                    for _ in 0..3 {
                        box_pass_vert_u32(plane, &mut tmp, ww, wh, rad);
                        std::mem::swap(plane, &mut tmp);
                    }
                });
                let (p0, p1, p2, p3) = (&planes[0], &planes[1], &planes[2], &planes[3]);
                let part_w = part.w as usize;
                let seen_w = seen.w as usize;
                let dst_x = (seen.x - part.x) as usize;
                let src_x = (seen.x - want.x) as usize;
                let rows = &mut out[((seen.y - part.y) * part.w) as usize..((seen.bottom() - part.y) * part.w) as usize];
                rows.par_chunks_mut(part_w).enumerate().for_each(|(row, line)| {
                    let y = seen.y + row as i32;
                    let src_base = (y - want.y) as usize * ww + src_x;
                    let dst = &mut line[dst_x..dst_x + seen_w];
                    for i in 0..seen_w {
                        let at = src_base + i;
                        dst[i] = unpremultiplied_u32([p0[at], p1[at], p2[at], p3[at]]);
                    }
                });
            }
            _ => {
                let cell = (reach.round() as i32).max(2);
                let left = area.x + (seen.x - area.x) / cell * cell;
                let top = area.y + (seen.y - area.y) / cell * cell;
                let right = (area.x + (seen.right() - area.x + cell - 1) / cell * cell).min(area.right());
                let bottom = (area.y + (seen.bottom() - area.y + cell - 1) / cell * cell).min(area.bottom());
                let want = Rect::new(left, top, right - left, bottom - top);
                let under = self.beneath(index, out, part, want, times, text);
                for square_y in (top..bottom).step_by(cell as usize) {
                    for square_x in (left..right).step_by(cell as usize) {
                        let square = Rect::new(square_x, square_y, cell, cell).intersect(want);
                        let mut sum = [0i64; 4];
                        for y in square.y..square.bottom() {
                            for x in square.x..square.right() {
                                let pixel = premultiply(under[((y - want.y) * want.w + x - want.x) as usize]);
                                (0..4).for_each(|channel| sum[channel] += pixel[channel]);
                            }
                        }
                        let count = i64::from((square.w * square.h).max(1));
                        let color = unpremultiplied(sum.map(|value| (value + count / 2) / count));
                        let shown = square.intersect(seen);
                        for y in shown.y..shown.bottom() {
                            let row = ((y - part.y) * part.w) as usize;
                            out[row + (shown.x - part.x) as usize..row + (shown.right() - part.x) as usize].fill(color);
                        }
                    }
                }
            }
        }
    }
}

impl Studio {
    /// The panel with a blur picked out: where it is and how large, and
    /// how it hides what is under it.
    pub(super) fn effect_sections(&mut self, rows: &mut panel::Rows, shape: &Shape) {
        let act = Control::Action;
        rows.section(tool_name(shape.tool), "over what is under it", None);
        rows.fields(&[Field::X, Field::Y], &[]);
        // A zoom is sized by the corners of what it is of.
        if shape.tool != Tool::Zoom {
            rows.fields(&[Field::W, Field::H], &[act(Action::LockRatio)]);
        }
        if shape.tool == Tool::Blur {
            rows.section("Style", "", None);
            rows.chips(&mut self.text, [MOSAIC, SMOOTH].map(|style| (Action::BlurStyle(style).says().to_owned(), act(Action::BlurStyle(style)))).to_vec());
            rows.fields(&[Field::Strength], &[]);
        }
        if shape.tool == Tool::Spotlight {
            rows.section("Shape", "", None);
            rows.chips(&mut self.text, [false, true].map(|round| (Action::Round(round).says().to_owned(), act(Action::Round(round)))).to_vec());
            match shape.filled {
                true => rows.fields(&[Field::Dim], &[]),
                false => rows.fields(&[Field::Dim, Field::Radius], &[]),
            }
            rows.note(if self.on_page() { "All under it on the page is darkened, in no export" } else { "The rest of the frame under it is darkened" });
        }
        if shape.tool == Tool::Zoom {
            rows.section("Lens", "drag it, or its rim", None);
            rows.chips(&mut self.text, [true, false].map(|round| (Action::Round(round).says().to_owned(), act(Action::Round(round)))).to_vec());
            rows.fields(&[Field::Magnify], &[]);
            rows.section("Stroke", "", None);
            rows.split(&[(Control::ColorField(Paint::Line), 0), (Control::Field(Field::Stroke), 76)]);
        }
    }

    /// The buttons of the panel for a blur and the like.
    pub(super) fn act_effect(&mut self, action: Action) {
        match action {
            Action::BlurStyle(style) => self.restyle(|layer| {
                if let Kind::Shape(shape) = &mut layer.kind {
                    if shape.tool == Tool::Blur {
                        shape.style = style;
                    }
                }
            }),
            // A round spotlight is filled; a round zoom is not, as capture
            // mode has them.
            Action::Round(round) => self.restyle(|layer| {
                if let Kind::Shape(shape) = &mut layer.kind {
                    match shape.tool {
                        Tool::Spotlight => shape.filled = round,
                        Tool::Zoom => shape.filled = !round,
                        _ => {}
                    }
                }
            }),
            _ => {}
        }
    }
}

/// A pixel as how opaque it is, out of 65535, and its colors times how
/// opaque it is out of 255. In whole numbers, so that sums of them come
/// out the same whichever pixel they were begun from.
fn premultiply(pixel: u32) -> [i64; 4] {
    let alpha = i64::from((pixel >> 24) as u8);
    [alpha * 257, i64::from((pixel >> 16) as u8) * alpha, i64::from((pixel >> 8) as u8) * alpha, i64::from(pixel as u8) * alpha]
}

/// A picture as four `u32` planes: alpha (`0..=65535`) and premultiplied R, G, B.
fn premultiplied_u32(pixels: &[u32]) -> [Vec<u32>; 4] {
    let n = pixels.len();
    let (mut p0, mut p1, mut p2, mut p3) = (vec![0u32; n], vec![0u32; n], vec![0u32; n], vec![0u32; n]);
    if n >= 1 << 15 {
        const CHUNK: usize = 1 << 14;
        p0.par_chunks_mut(CHUNK)
            .zip(p1.par_chunks_mut(CHUNK))
            .zip(p2.par_chunks_mut(CHUNK))
            .zip(p3.par_chunks_mut(CHUNK))
            .zip(pixels.par_chunks(CHUNK))
            .for_each(|((((c0, c1), c2), c3), src)| {
                for i in 0..src.len() {
                    let pixel = src[i];
                    let alpha = pixel >> 24;
                    c0[i] = alpha * 257;
                    c1[i] = ((pixel >> 16) & 0xFF) * alpha;
                    c2[i] = ((pixel >> 8) & 0xFF) * alpha;
                    c3[i] = (pixel & 0xFF) * alpha;
                }
            });
    } else {
        for (i, &pixel) in pixels.iter().enumerate() {
            let alpha = pixel >> 24;
            p0[i] = alpha * 257;
            p1[i] = ((pixel >> 16) & 0xFF) * alpha;
            p2[i] = ((pixel >> 8) & 0xFF) * alpha;
            p3[i] = (pixel & 0xFF) * alpha;
        }
    }
    [p0, p1, p2, p3]
}

/// A pixel back from `u32` alpha and premultiplied channels.
#[inline(always)]
fn unpremultiplied_u32([alpha, red, green, blue]: [u32; 4]) -> u32 {
    if alpha < 129 {
        return 0;
    }
    if alpha == 65535 {
        return 0xFF00_0000 | (((red + 127) / 255).min(255) << 16) | (((green + 127) / 255).min(255) << 8) | ((blue + 127) / 255).min(255);
    }
    let half = alpha >> 1;
    let r = ((red * 257 + half) / alpha).min(255);
    let g = ((green * 257 + half) / alpha).min(255);
    let b = ((blue * 257 + half) / alpha).min(255);
    (((alpha + 128) / 257).min(255)) << 24 | r << 16 | g << 8 | b
}

/// A pixel back from how opaque it is and its colors times that.
fn unpremultiplied([alpha, red, green, blue]: [i64; 4]) -> u32 {
    if alpha < 129 {
        return 0;
    }
    let channel = |value: i64| ((value * 257 + alpha / 2) / alpha).clamp(0, 255) as u32;
    (((alpha + 128) / 257).clamp(0, 255) as u32) << 24 | channel(red) << 16 | channel(green) << 8 | channel(blue)
}

/// Horizontal box-blur pass with edge clamping, parallelized across rows and
/// using exact 64-bit reciprocal multiplication instead of integer division.
fn box_pass_horiz_u32(values: &[u32], out: &mut [u32], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 {
        return;
    }
    let span = (2 * radius + 1) as u64;
    let half = span >> 1;
    let exact_fast = span <= 2047;
    let mult = if exact_fast { ((1u64 << 38) + span - 1) / span } else { 0 };
    let div_span = |sum: u64| -> u32 {
        if exact_fast {
            (((sum + half) * mult) >> 38) as u32
        } else {
            ((sum + half) / span) as u32
        }
    };
    let max_x = w - 1;
    let r = radius as isize;
    let row_fn = |(src, dst): (&[u32], &mut [u32])| {
        let mut sum: u64 = u64::from(src[0]) * (radius as u64 + 1);
        for i in 1..=radius {
            sum += u64::from(src[i.min(max_x)]);
        }
        if w > 2 * radius + 1 {
            let s0 = u64::from(src[0]);
            for i in 0..radius {
                dst[i] = div_span(sum);
                sum = sum + u64::from(src[i + radius + 1]) - s0;
            }
            for i in radius..w - radius - 1 {
                dst[i] = div_span(sum);
                sum = sum + u64::from(src[i + radius + 1]) - u64::from(src[i - radius]);
            }
            let slast = u64::from(src[max_x]);
            for i in w - radius - 1..w {
                dst[i] = div_span(sum);
                sum = sum + slast - u64::from(src[i - radius]);
            }
        } else {
            let wi = max_x as isize;
            for i in 0..w {
                dst[i] = div_span(sum);
                let add = (i as isize + r + 1).clamp(0, wi) as usize;
                let sub = (i as isize - r).clamp(0, wi) as usize;
                sum = sum + u64::from(src[add]) - u64::from(src[sub]);
            }
        }
    };
    if w * h >= 1 << 14 {
        values.par_chunks_exact(w).zip(out.par_chunks_exact_mut(w)).for_each(row_fn);
    } else {
        values.chunks_exact(w).zip(out.chunks_exact_mut(w)).for_each(row_fn);
    }
}

/// Vertical box-blur pass with edge clamping, streaming row-by-row over
/// disjoint vertical tiles in parallel across all cores with exact reciprocal
/// multiplication.
fn box_pass_vert_u32(values: &[u32], out: &mut [u32], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 {
        return;
    }
    let span = (2 * radius + 1) as u64;
    let half = span >> 1;
    let exact_fast = span <= 2047;
    let mult = if exact_fast { ((1u64 << 38) + span - 1) / span } else { 0 };
    let max_y = h - 1;
    let init_mult = radius as u64 + 1;
    let r = radius as isize;
    let hi = max_y as isize;
    let tile_w = 64usize;
    let tiles = w.div_ceil(tile_w);
    if w * h >= 1 << 14 && tiles >= 2 {
        // Each tile writes to disjoint column ranges `[x0..x1)` across every row.
        let out_ptr = out.as_mut_ptr() as usize;
        (0..tiles).into_par_iter().for_each(|tile| {
            let x0 = tile * tile_w;
            let x1 = (x0 + tile_w).min(w);
            let tw = x1 - x0;
            let mut col_sums = [0u64; 64];
            let sums = &mut col_sums[..tw];
            let first = &values[x0..x1];
            for (s, &v) in sums.iter_mut().zip(first) {
                *s = u64::from(v) * init_mult;
            }
            for y in 1..=radius {
                let row = &values[y.min(max_y) * w + x0..y.min(max_y) * w + x1];
                for (s, &v) in sums.iter_mut().zip(row) {
                    *s += u64::from(v);
                }
            }
            let base = out_ptr as *mut u32;
            for y in 0..h {
                // SAFETY: each tile owns the exclusive column range `[x0..x1)` in every row `y`.
                let dst = unsafe { std::slice::from_raw_parts_mut(base.add(y * w + x0), tw) };
                if exact_fast {
                    for (d, &s) in dst.iter_mut().zip(sums.iter()) {
                        *d = (((s + half) * mult) >> 38) as u32;
                    }
                } else {
                    for (d, &s) in dst.iter_mut().zip(sums.iter()) {
                        *d = ((s + half) / span) as u32;
                    }
                }
                let add_y = (y as isize + r + 1).clamp(0, hi) as usize;
                let sub_y = (y as isize - r).clamp(0, hi) as usize;
                let add_row = &values[add_y * w + x0..add_y * w + x1];
                let sub_row = &values[sub_y * w + x0..sub_y * w + x1];
                for ((s, &a), &b) in sums.iter_mut().zip(add_row).zip(sub_row) {
                    *s = *s + u64::from(a) - u64::from(b);
                }
            }
        });
        return;
    }
    let mut col_sums = vec![0u64; w];
    let first_row = &values[0..w];
    for (s, &v) in col_sums.iter_mut().zip(first_row) {
        *s = u64::from(v) * init_mult;
    }
    for y in 1..=radius {
        let row = &values[y.min(max_y) * w..(y.min(max_y) + 1) * w];
        for (s, &v) in col_sums.iter_mut().zip(row) {
            *s += u64::from(v);
        }
    }
    for y in 0..h {
        let dst = &mut out[y * w..(y + 1) * w];
        if exact_fast {
            for (d, &s) in dst.iter_mut().zip(&col_sums) {
                *d = (((s + half) * mult) >> 38) as u32;
            }
        } else {
            for (d, &s) in dst.iter_mut().zip(&col_sums) {
                *d = ((s + half) / span) as u32;
            }
        }
        let add_y = (y as isize + r + 1).clamp(0, hi) as usize;
        let sub_y = (y as isize - r).clamp(0, hi) as usize;
        let add_row = &values[add_y * w..(add_y + 1) * w];
        let sub_row = &values[sub_y * w..(sub_y + 1) * w];
        for ((s, &a), &b) in col_sums.iter_mut().zip(add_row).zip(sub_row) {
            *s = *s + u64::from(a) - u64::from(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn studio() -> Studio {
        Studio::new(Doc::new(800, 600), Text::load(), 1400, 900, std::env::temp_dir(), "test-%Y.png".into())
    }

    /// Red and blue squares ten pixels across.
    fn checker(width: i32, height: i32) -> Image {
        Image::new(width, height, (0..width * height).map(|at| if (at % width / 10 + at / width / 10) % 2 == 0 { 0xFFFF0000 } else { 0xFF0000FF }).collect())
    }

    /// A frame of red and blue squares with a blur over part of it.
    fn blurred(style: u8) -> Doc {
        let mut doc = Doc::new(200, 200);
        doc.layers.push(Layer::picture(Picture::new(Arc::new(checker(200, 200)), "squares".into(), (100.0, 100.0))));
        let mut blur = Shape::new(Tool::Blur, 0, stroke_for(20.0), (40.0, 40.0));
        (blur.points[1], blur.style) = ((160.0, 160.0), style);
        doc.layers.push(Layer::shape(blur));
        doc
    }

    /// A press, a drag and a let go on the artboard.
    fn drag(studio: &mut Studio, from: (f32, f32), to: (f32, f32)) {
        let (a, b) = (studio.to_window(from), studio.to_window(to));
        studio.pointer_moved(a.0, a.1, Mods::default());
        studio.last_press.0 = 0;
        studio.pressed(1, 100_000);
        studio.pointer_moved(b.0, b.1, Mods::default());
        studio.released();
    }

    /// A click on a control.
    fn press(studio: &mut Studio, control: Control) {
        let at = studio.control_rect(control).unwrap_or_else(|| panic!("no {control:?}")).center();
        studio.pointer_moved(at.0, at.1, Mods::default());
        studio.last_press.0 = 0;
        studio.pressed(1, 100_000);
        studio.released();
    }

    #[test]
    fn a_blur_makes_a_mosaic_or_a_smooth_wash_of_what_is_under_it_and_nothing_else() {
        let mut text = Text::load();
        let (_, _, mosaic) = blurred(MOSAIC).render(1.0, &mut text);
        // Outside it, the squares as they were; inside, squares of twenty
        // each one color, the red and blue under it averaged.
        assert_eq!((mosaic[10 * 200 + 10], mosaic[10 * 200 + 25]), (0xFFFF0000, 0xFF0000FF));
        let cell = mosaic[45 * 200 + 45];
        assert!((40..60).all(|y| (40..60).all(|x| mosaic[y * 200 + x] == cell)), "one square is one color");
        assert!((cell >> 16 & 255).abs_diff(cell & 255) < 8 && cell >> 24 == 255, "{cell:08X}");
        let (_, _, smooth) = blurred(SMOOTH).render(1.0, &mut text);
        assert_eq!(smooth[10 * 200 + 10], 0xFFFF0000);
        let middle = smooth[100 * 200 + 104];
        assert!((60..200).contains(&(middle >> 16 & 255)) && (60..200).contains(&(middle & 255)), "red and blue run together: {middle:08X}");
    }

    #[test]
    fn a_blur_drawn_a_part_at_a_time_and_larger_is_as_it_is_whole() {
        let mut text = Text::load();
        for style in [MOSAIC, SMOOTH] {
            let doc = blurred(style);
            let (wide, _, whole) = doc.render(2.0, &mut text);
            assert_eq!(wide, 400);
            // A part cut through the middle of the blur, as the window
            // draws only what it shows.
            let part = Rect::new(150, 130, 120, 90);
            let drawn = doc.render_part(2.0, part, &mut text);
            for y in 0..part.h {
                for x in 0..part.w {
                    assert_eq!(drawn[(y * part.w + x) as usize], whole[((part.y + y) * 400 + part.x + x) as usize], "style {style} at {x},{y}");
                }
            }
            // At twice the size, a mosaic's squares are twice as large.
            if style == MOSAIC {
                assert_eq!(whole[81 * 400 + 81], whole[119 * 400 + 119]);
            }
        }
    }

    #[test]
    fn b_or_the_more_tools_button_takes_up_the_blur_and_the_panel_sets_it() {
        let mut studio = studio();
        studio.add_picture(checker(200, 200), "squares");
        // The button opens its list, which has the blur.
        press(&mut studio, Control::Group(MORE));
        assert_eq!(studio.flyout, Some(MORE));
        press(&mut studio, Control::Pick(Tool::Blur));
        assert_eq!((studio.tool, studio.flyout, studio.groups), (Tool::Blur, None, [Tool::Rect, Tool::Pen]));
        // V puts it down, and B takes it up again without the list.
        studio.key(Key::Char('v'), Mods::default(), true);
        studio.key(Key::Char('b'), Mods::default(), true);
        assert_eq!(studio.tool, Tool::Blur);
        let middle = (studio.doc.width as f32 / 2.0, studio.doc.height as f32 / 2.0);
        drag(&mut studio, (middle.0 - 50.0, middle.1 - 40.0), (middle.0 + 50.0, middle.1 + 40.0));
        assert_eq!((studio.doc.layers.len(), studio.selected.clone(), studio.tool), (2, vec![1], Tool::Select));
        assert_eq!(studio.doc.layers[1].name(), "Blur");
        assert_eq!(studio.handles().len(), 8);
        // Smooth, from its chip; and stronger, from its number.
        press(&mut studio, Control::Action(Action::BlurStyle(SMOOTH)));
        studio.set_field(Field::Strength, 40.0);
        let Kind::Shape(shape) = &studio.doc.layers[1].kind else { panic!() };
        assert_eq!((shape.style, strength(shape).round()), (SMOOTH, 40.0));
        assert!(studio.colors_of(1).is_empty());
        // And it is kept in the file.
        let back = read_pages(&write_pages(&studio.gathered())).expect("it reads back");
        let Kind::Shape(kept) = &back[0].frames[0].layers[1].kind else { panic!() };
        assert_eq!((kept.tool, kept.style), (Tool::Blur, SMOOTH));
    }

    /// A spotlight from one corner of the frame to another.
    fn spotlight(from: (f32, f32), to: (f32, f32)) -> Shape {
        let mut lit = Shape::new(Tool::Spotlight, 0, 2.0, from);
        (lit.points[1], lit.number) = (to, 50);
        lit
    }

    #[test]
    fn spotlights_darken_the_rest_of_the_frame_once_and_not_what_is_over_them() {
        let mut text = Text::load();
        let mut doc = Doc::new(200, 200);
        doc.layers.push(Layer::shape(spotlight((20.0, 20.0), (80.0, 80.0))));
        let mut round = spotlight((120.0, 120.0), (180.0, 180.0));
        round.filled = true;
        doc.layers.push(Layer::shape(round));
        // A box over them, which they leave as it is.
        let mut boxed = Shape::new(Tool::Rect, 0xE5484D, 2.0, (150.0, 10.0));
        (boxed.points[1], boxed.filled, boxed.fill) = ((190.0, 50.0), true, 0xE5484D);
        doc.layers.push(Layer::shape(boxed));
        let (_, _, out) = doc.render(1.0, &mut text);
        // The white frame half as bright outside both, and white in each.
        assert_eq!(out[100 * 200 + 5], 0xFF808080);
        assert_eq!((out[50 * 200 + 50], out[150 * 200 + 150]), (0xFFFFFFFF, 0xFFFFFFFF));
        // The corner of the round one's box is outside its oval.
        assert_eq!(out[122 * 200 + 122], 0xFF808080);
        assert_eq!(out[30 * 200 + 170], 0xFFE5484D);
        // And at twice the size, a part as the whole.
        let (_, _, whole) = doc.render(2.0, &mut text);
        let part = Rect::new(100, 100, 200, 150);
        let drawn = doc.render_part(2.0, part, &mut text);
        assert!((0..part.h).all(|y| (0..part.w).all(|x| drawn[(y * part.w + x) as usize] == whole[((part.y + y) * 400 + part.x + x) as usize])));
    }

    #[test]
    fn a_zoom_lens_shows_what_it_is_of_larger_though_that_is_outside_the_part_drawn() {
        let mut text = Text::load();
        let mut doc = Doc::new(200, 200);
        doc.layers.push(Layer::picture(Picture::new(Arc::new(checker(200, 200)), "squares".into(), (100.0, 100.0))));
        let mut zoom = Shape::new(Tool::Zoom, 0xFFFFFF, 2.0, (20.0, 20.0));
        (zoom.points[1], zoom.points[2], zoom.points[3], zoom.filled) = ((40.0, 40.0), (100.0, 100.0), (140.0, 140.0), true);
        doc.layers.push(Layer::shape(zoom));
        let (_, _, whole) = doc.render(1.0, &mut text);
        // Twice as large: the square of red at 20,20 and the blue beside it,
        // away from the lines across what it is of.
        assert_eq!((whole[116 * 200 + 104], whole[108 * 200 + 124]), (0xFFFF0000, 0xFF0000FF));
        assert_eq!(whole[115 * 200 + 160], 0xFF0000FF, "beside the lens, the squares as they were");
        // A part with the lens and nothing of what it is of.
        let part = Rect::new(180, 180, 120, 120);
        let drawn = doc.render_part(2.0, part, &mut text);
        let (_, _, larger) = doc.render(2.0, &mut text);
        assert!((0..part.h).all(|y| (0..part.w).all(|x| drawn[(y * part.w + x) as usize] == larger[((part.y + y) * 400 + part.x + x) as usize])));
    }

    #[test]
    fn z_draws_a_zoom_whose_lens_is_dragged_and_sized_on_its_own() {
        let mut studio = studio();
        studio.add_picture(checker(400, 300), "squares");
        studio.key(Key::Char('z'), Mods::default(), true);
        assert_eq!(studio.tool, Tool::Zoom);
        drag(&mut studio, (200.0, 200.0), (260.0, 240.0));
        let index = studio.doc.layers.len() - 1;
        assert_eq!((studio.selected.clone(), studio.doc.layers[index].name()), (vec![index], "Zoom".to_owned()));
        let shape = |studio: &Studio| match &studio.doc.layers[index].kind {
            Kind::Shape(shape) => shape.clone(),
            _ => panic!(),
        };
        let (of, lens) = shape(&studio).zoomed();
        assert!((of.x - 200).abs() <= 1 && (of.w - 60).abs() <= 2 && (of.h - 40).abs() <= 2, "{of:?}");
        assert_eq!((lens.w, lens.h), (of.w * 2, of.h * 2));
        assert_eq!(studio.handles().len(), 6);
        // The lens dragged from inside it moves, and what it is of stays.
        let inside = (lens.x as f32 + 30.0, lens.y as f32 + 20.0);
        drag(&mut studio, inside, (inside.0 + 50.0, inside.1 + 70.0));
        let (of_now, moved) = shape(&studio).zoomed();
        assert!(of_now == of && (moved.x - lens.x - 50).abs() <= 1 && (moved.y - lens.y - 70).abs() <= 1 && moved.w == lens.w, "{moved:?}");
        // Three times larger from the panel; a corner of what it is of keeps that.
        studio.set_field(Field::Magnify, 3.0);
        assert_eq!(shape(&studio).zoomed().1.w, of.w * 3);
        studio.held = vec![studio.doc.layers[index].clone()];
        studio.drag = Drag::Scale { pull: (1, 1), from: studio.to_doc(studio.to_window((260.0, 240.0))) };
        studio.pointer_moved(studio.to_window((280.0, 250.0)).0, studio.to_window((280.0, 250.0)).1, Mods::default());
        studio.released();
        let (grown, lens) = shape(&studio).zoomed();
        assert!((grown.w - of.w - 20).abs() <= 1 && (grown.h - of.h - 10).abs() <= 1 && grown.x == of.x, "{grown:?}");
        assert!((lens.w - grown.w * 3).abs() <= 1);
        // Square, from its chip.
        press(&mut studio, Control::Action(Action::Round(false)));
        assert!(shape(&studio).filled);
    }

    #[test]
    fn d_draws_a_spotlight_the_panel_rounds_and_dims_and_one_from_capture_mode_goes_under_the_rest() {
        let mut studio = studio();
        studio.key(Key::Char('d'), Mods::default(), true);
        assert_eq!(studio.tool, Tool::Spotlight);
        drag(&mut studio, (100.0, 100.0), (300.0, 250.0));
        assert_eq!((studio.selected.clone(), studio.doc.layers[0].name()), (vec![0], "Spotlight".to_owned()));
        assert_eq!(studio.field(Field::Dim), Some(63.0));
        press(&mut studio, Control::Action(Action::Round(true)));
        studio.set_field(Field::Dim, 80.0);
        let Kind::Shape(shape) = &studio.doc.layers[0].kind else { panic!() };
        assert_eq!((shape.filled, dim(shape)), (true, 80));
        let (_, _, out) = studio.doc.render(1.0, &mut studio.text);
        assert_eq!((out[10 * 800 + 10], out[175 * 800 + 200]), (0xFF333333, 0xFFFFFFFF));
        // From capture mode, a spotlight drawn after an arrow is put under it.
        let mut arrow = Shape::new(Tool::Arrow, 0xE5484D, 3.5, (10.0, 10.0));
        arrow.points[1] = (60.0, 60.0);
        let lit = spotlight((20.0, 20.0), (50.0, 50.0));
        let doc = from_markup(Rect::new(0, 0, 100, 100), &vec![0x123456; 100 * 100], &format!("{}\n{}", arrow.write(), lit.write()), &chrome::Notes::default());
        let names: Vec<String> = doc.layers.iter().map(Layer::name).collect();
        assert_eq!(names, ["Screenshot", "Spotlight", "Arrow"]);
    }
}
