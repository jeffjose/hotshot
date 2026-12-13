//! Pixels and the drawing done on them. A pixel is `0RGB` in a `u32`,
//! which is how the X server hands the screen over and takes it back.

use rayon::prelude::*;

/// A rectangle of the screen: its top-left corner and its size.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The rectangle with two points at opposite corners.
    pub fn spanning(a: (i32, i32), b: (i32, i32)) -> Rect {
        Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }

    #[inline(always)]
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    #[inline(always)]
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline(always)]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    #[inline(always)]
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    /// The part of this rectangle that is also in `other`; empty, with
    /// no width or height, when they do not meet.
    #[inline(always)]
    pub fn intersect(&self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        // Where they do not meet, nothing either way, at a corner no
        // further out than the other's far edges: a loop over its rows
        // has none to go through, and nothing is taken from past the end
        // of what it is in, however the two lie.
        if right <= x || bottom <= y {
            return Rect::new(x.min(other.right()), y.min(other.bottom()), 0, 0);
        }
        Rect::new(x, y, right - x, bottom - y)
    }

    pub fn intersects(&self, other: Rect) -> bool {
        !self.intersect(other).is_empty()
    }

    /// Grown by `by` on every side, or shrunk when it is negative.
    pub fn inflate(&self, by: i32) -> Rect {
        Rect::new(self.x - by, self.y - by, (self.w + 2 * by).max(0), (self.h + 2 * by).max(0))
    }

    pub fn moved(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// Moved, as little as it takes, to lie within `bounds`.
    pub fn kept_within(&self, bounds: Rect) -> Rect {
        let x = self.x.min(bounds.right() - self.w).max(bounds.x);
        let y = self.y.min(bounds.bottom() - self.h).max(bounds.y);
        Rect::new(x, y, self.w, self.h)
    }
}

/// How much of each pixel of a rectangle a shape covers, from 0 to 255:
/// a shape drawn once and laid down as often as the picture is redrawn.
pub struct Mask {
    pub bounds: Rect,
    pub alpha: Vec<u8>,
}

/// Drawing primitives over a buffer of pixels. Everything is clipped to
/// the buffer, and to a rectangle of it when one is set.
pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    pub width: i32,
    pub height: i32,
    clip: Rect,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u32], width: i32, height: i32) -> Self {
        Canvas { pixels, width, height, clip: Rect::new(0, 0, width, height) }
    }

    /// Keeps what is drawn from here on to a rectangle.
    pub fn set_clip(&mut self, clip: Rect) {
        self.clip = clip.intersect(Rect::new(0, 0, self.width, self.height));
    }

    /// What may be drawn on: the buffer, or the rectangle of it set.
    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn reset_clip(&mut self) {
        self.clip = Rect::new(0, 0, self.width, self.height);
    }

    /// Rows of the part of a rectangle that may be drawn on.
    fn rows(&mut self, x: i32, y: i32, w: i32, h: i32) -> impl Iterator<Item = &mut [u32]> {
        let part = Rect::new(x, y, w.max(0), h.max(0)).intersect(self.clip);
        // Nothing of it in the clip, no rows: its corner may be past the
        // edge, which no row reaches to.
        let part = if part.is_empty() { Rect::new(0, 0, 0, 0) } else { part };
        let (x0, x1) = (part.x as usize, part.right() as usize);
        let rows = self.pixels.chunks_exact_mut(self.width.max(1) as usize);
        rows.skip(part.y.max(0) as usize).take(part.h as usize).map(move |row| &mut row[x0..x1])
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.rows(x, y, w, h).for_each(|row| row.fill(color));
    }

    /// Each pixel of a rectangle set to what `paint` says for where it
    /// is, opaque, the rows shared out among the cores.
    pub fn paint(&mut self, area: Rect, paint: impl Fn(i32, i32) -> u32 + Sync) {
        use rayon::prelude::*;
        let part = area.intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let width = self.width as usize;
        let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
        rows.par_chunks_mut(width).enumerate().for_each(|(down, row)| {
            let y = part.y + down as i32;
            for x in part.x..part.right() {
                row[x as usize] = paint(x, y);
            }
        });
    }

    /// An outline `thickness` wide with rounded corners, `radius` being
    /// that of its outer edge.
    #[allow(clippy::too_many_arguments)]
    pub fn round_outline(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32, thickness: i32, color: u32) {
        if w <= 0 || h <= 0 || thickness <= 0 {
            return;
        }
        let color = color & 0xFF_FFFF;
        if radius <= 0 {
            let t = thickness.min(w).min(h);
            self.fill(x, y, w, t, color);
            let bottom_y = (y + h - t).max(y + t);
            let bottom_h = (y + h) - bottom_y;
            if bottom_h > 0 {
                self.fill(x, bottom_y, w, bottom_h, color);
            }
            let mid_h = bottom_y - (y + t);
            if mid_h > 0 {
                self.fill(x, y + t, t, mid_h, color);
                let right_x = (x + w - t).max(x + t);
                let right_w = (x + w) - right_x;
                if right_w > 0 {
                    self.fill(right_x, y + t, right_w, mid_h, color);
                }
            }
            return;
        }
        let part = Rect::new(x, y, w, h).intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let band = radius.max(thickness);
        let top_end = (y + band).min(part.bottom());
        let bot_start = (y + h - band).max(part.y);
        let thick_f = f64::from(thickness);
        for py in part.y..part.bottom() {
            let full = py < top_end || py >= bot_start;
            let spans = if full {
                let left_end = (x + band).min(part.right());
                let right_start = (x + w - band).max(left_end);
                // Straight horizontal bar between the two rounded corners.
                if (py < y + thickness || py >= y + h - thickness) && left_end < right_start {
                    let s0 = left_end.max(part.x);
                    let s1 = right_start.min(part.right());
                    if s0 < s1 {
                        let row_off = (py * self.width) as usize;
                        self.pixels[row_off + s0 as usize..row_off + s1 as usize].fill(color);
                    }
                }
                [(part.x, left_end.min(part.right())), (right_start.max(part.x), part.right())]
            } else {
                [(part.x.max(x), part.right().min(x + thickness)), (part.x.max(x + w - thickness), part.right().min(x + w))]
            };
            for (from, to) in spans {
                for px in from..to {
                    let ring = rounded_cover(px, py, x, y, w, h, radius, 0.0) - rounded_cover(px, py, x, y, w, h, radius, thick_f);
                    let amount = (ring * 256.0) as u32;
                    if amount > 0 {
                        let pixel = &mut self.pixels[(py * self.width + px) as usize];
                        *pixel = mix(*pixel, color, amount.min(256));
                    }
                }
            }
        }
    }

    /// A filled rectangle with rounded corners, `amount`/256 opaque.
    #[allow(clippy::too_many_arguments)]
    pub fn round_fill(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, amount: u32) {
        if w <= 0 || h <= 0 || amount == 0 {
            return;
        }
        let color = color & 0xFF_FFFF;
        let radius = radius.clamp(0, w.min(h) / 2);
        let part = Rect::new(x, y, w, h).intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let width = self.width as usize;
        if radius == 0 {
            let (x0, x1) = (part.x as usize, part.right() as usize);
            let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
            if amount >= 256 {
                for row in rows.chunks_exact_mut(width) {
                    row[x0..x1].fill(color);
                }
            } else {
                for row in rows.chunks_exact_mut(width) {
                    for pixel in &mut row[x0..x1] {
                        *pixel = mix(*pixel, color, amount);
                    }
                }
            }
            return;
        }
        let amt_f = f64::from(amount);
        let solid = amount >= 256;
        for py in part.y..part.bottom() {
            let row = &mut self.pixels[py as usize * width..(py as usize + 1) * width];
            let curved = py < y + radius || py >= y + h - radius;
            let inset = if curved { radius } else { 0 };
            if inset > 0 {
                for px in part.x.max(x)..part.right().min(x + inset) {
                    let cover = rounded_cover(px, py, x, y, w, h, radius, 0.0);
                    let a = (cover * amt_f) as u32;
                    if a > 0 {
                        row[px as usize] = mix(row[px as usize], color, a.min(256));
                    }
                }
                for px in part.x.max(x + w - inset)..part.right().min(x + w) {
                    let cover = rounded_cover(px, py, x, y, w, h, radius, 0.0);
                    let a = (cover * amt_f) as u32;
                    if a > 0 {
                        row[px as usize] = mix(row[px as usize], color, a.min(256));
                    }
                }
            }
            let mid_x0 = part.x.max(x + inset);
            let mid_x1 = part.right().min(x + w - inset);
            if mid_x0 < mid_x1 {
                let span = &mut row[mid_x0 as usize..mid_x1 as usize];
                if solid {
                    span.fill(color);
                } else {
                    for pixel in span {
                        *pixel = mix(*pixel, color, amount);
                    }
                }
            }
        }
    }

    /// Rounds the corners of a rectangle off, by putting back outside
    /// the curve what is said to belong at each pixel there.
    pub fn round_off_with(&mut self, rect: Rect, radius: i32, under: impl Fn(i32, i32) -> u32) {
        let radius = radius.clamp(0, rect.w.min(rect.h) / 2);
        if radius <= 0 {
            return;
        }
        for (corner_x, corner_y) in [(rect.x, rect.y), (rect.right() - radius, rect.y), (rect.x, rect.bottom() - radius), (rect.right() - radius, rect.bottom() - radius)] {
            for py in corner_y.max(0)..(corner_y + radius).min(self.height) {
                for px in corner_x.max(0)..(corner_x + radius).min(self.width) {
                    let inside = rounded_cover(px, py, rect.x, rect.y, rect.w, rect.h, radius, 0.0);
                    self.cover(px, py, under(px, py), ((1.0 - inside) * 256.0) as u32);
                }
            }
        }
    }

    /// Darkens an area, keeping `keep`/256 of its brightness, but for
    /// some rectangles of it, each with corners of a radius, which are
    /// left as they are: spotlights on what is to be looked at.
    pub fn spotlight(&mut self, area: Rect, lit: &[(Rect, i32)], keep: u32) {
        let part = area.intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let mut sorted: Vec<(Rect, i32)> = lit.iter().copied().filter(|(rect, _)| rect.w > 0 && rect.h > 0).collect();
        sorted.sort_by_key(|(rect, _)| rect.x);
        let width = self.width as usize;
        let row = |(row, out): (usize, &mut [u32])| {
            let y = part.y + row as i32;
            let mut from = part.x;
            for &(rect, _) in &sorted {
                if y < rect.y || y >= rect.bottom() {
                    continue;
                }
                let upto = rect.x.clamp(from, part.right());
                for pixel in &mut out[from as usize..upto as usize] {
                    *pixel = darken_pixel(*pixel, keep);
                }
                from = rect.right().clamp(from, part.right());
            }
            for pixel in &mut out[from as usize..part.right() as usize] {
                *pixel = darken_pixel(*pixel, keep);
            }
            for &(rect, radius) in &sorted {
                if y < rect.y || y >= rect.bottom() {
                    continue;
                }
                let radius = radius.clamp(0, rect.w.min(rect.h) / 2);
                if radius == 0 || (y >= rect.y + radius && y < rect.bottom() - radius) {
                    continue;
                }
                for x in (rect.x.max(part.x)..(rect.x + radius).min(part.right())).chain((rect.right() - radius).max(part.x)..rect.right().min(part.right())) {
                    let inside = rounded_cover(x, y, rect.x, rect.y, rect.w, rect.h, radius, 0.0);
                    let pixel = &mut out[x as usize];
                    *pixel = mix(darken_pixel(*pixel, keep), *pixel, (inside * 256.0) as u32);
                }
            }
        };
        let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
        match part.w as usize * part.h as usize >= SHARE {
            true => rows.par_chunks_exact_mut(width).enumerate().for_each(row),
            false => rows.chunks_exact_mut(width).enumerate().for_each(row),
        }
    }

    /// Draws what is in one rectangle again in another, larger or
    /// smaller, each pixel a blend of the four it falls among.
    ///
    /// With `round`, only as much of the second as an oval set in it
    /// covers: a lens, not a window.
    pub fn magnify(&mut self, from: Rect, into: Rect, round: bool) {
        let source = from.intersect(Rect::new(0, 0, self.width, self.height));
        let part = into.intersect(self.clip);
        if source.is_empty() || part.is_empty() || into.is_empty() {
            return;
        }
        // Taken first: where the two overlap, it is the picture as it
        // was that is wanted, not as it is being made.
        let taken = crop(self.pixels, self.width, source);
        let at = |x: i32, y: i32| taken[((y.clamp(0, source.h - 1)) * source.w + x.clamp(0, source.w - 1)) as usize];
        for y in part.y..part.bottom() {
            let down = ((y - into.y) as i64 * 256 * from.h as i64 / into.h as i64) as i32 + (from.y - source.y) * 256;
            for x in part.x..part.right() {
                if round {
                    let (dx, dy) = ((x - into.x) as f32 + 0.5 - into.w as f32 / 2.0, (y - into.y) as f32 + 0.5 - into.h as f32 / 2.0);
                    if (dx / (into.w as f32 / 2.0)).powi(2) + (dy / (into.h as f32 / 2.0)).powi(2) > 1.0 {
                        continue;
                    }
                }
                let across = ((x - into.x) as i64 * 256 * from.w as i64 / into.w as i64) as i32 + (from.x - source.x) * 256;
                let (sx, sy, fx, fy) = (across >> 8, down >> 8, (across & 255) as u32, (down & 255) as u32);
                let (upper, lower) = (mix(at(sx, sy), at(sx + 1, sy), fx), mix(at(sx, sy + 1), at(sx + 1, sy + 1), fx));
                self.pixels[(y * self.width + x) as usize] = mix(upper, lower, fy);
            }
        }
    }

    /// A filled circle about a point.
    pub fn disc(&mut self, cx: i32, cy: i32, radius: i32, color: u32, amount: u32) {
        self.round_fill(cx - radius, cy - radius, 2 * radius, 2 * radius, radius, color, amount);
    }

    fn cover(&mut self, x: i32, y: i32, color: u32, amount: u32) {
        if amount > 0 && self.clip.contains(x, y) {
            let pixel = &mut self.pixels[(y * self.width + x) as usize];
            *pixel = mix(*pixel, color, amount.min(256));
        }
    }

    /// A stroke of a marker across, from `x0` to `x1`, its top and bottom at
    /// each column as `edge` says: laid over what is there as a marker's ink
    /// is, each pixel its color as light as the pixel was, so that letters
    /// under it stay as dark and a tint under it is the marker's color all
    /// the same; or, `dark`, what is dark under it the color and what is
    /// light, letters on dark, as it was. Its edges smooth.
    pub fn marker(&mut self, x0: f32, x1: f32, edge: impl Fn(f32) -> (f32, f32), color: u32, dark: bool) {
        let (left, right) = ((x0.floor() as i32).max(self.clip.x), (x1.ceil() as i32).min(self.clip.right()));
        for x in left..right {
            let across = ((x as f32 + 1.0).min(x1) - (x as f32).max(x0)).clamp(0.0, 1.0);
            let (top, bottom) = edge(x as f32 + 0.5);
            if across <= 0.0 || bottom <= top {
                continue;
            }
            for y in (top.floor() as i32).max(self.clip.y)..(bottom.ceil() as i32).min(self.clip.bottom()) {
                let down = ((y as f32 + 1.0).min(bottom) - (y as f32).max(top)).clamp(0.0, 1.0);
                let cover = (across * down * 256.0) as u32;
                if cover == 0 {
                    continue;
                }
                let pixel = &mut self.pixels[(y * self.width + x) as usize];
                let light = ((*pixel >> 16 & 0xFF) * 77 + (*pixel >> 8 & 0xFF) * 150 + (*pixel & 0xFF) * 29) >> 8;
                let inked = match dark {
                    // Dark, the color; light, as it was, letters and their
                    // soft edges between.
                    true => mix(color, *pixel, ((light as i32 - 52) * 256 / 40).clamp(0, 256) as u32),
                    false => {
                        let times = |shift: u32| ((color >> shift & 0xFF) * light / 255) << shift;
                        times(16) | times(8) | times(0)
                    }
                };
                *pixel = mix(*pixel, inked, cover.min(256));
            }
        }
    }

    /// Blends one pixel of a letter in.
    #[inline(always)]
    pub fn blend(&mut self, x: i32, y: i32, color: u32, coverage: u8) {
        if self.clip.contains(x, y) {
            let pixel = &mut self.pixels[(y * self.width + x) as usize];
            let amount = u32::from(coverage) + u32::from(coverage >> 7);
            *pixel = mix(*pixel, color, amount);
        }
    }

    /// Blends a horizontal row of glyph coverages starting at `(x, y)` in
    /// one clipped pass, avoiding a per-pixel bounds check.
    #[inline]
    pub fn blend_row(&mut self, x: i32, y: i32, color: u32, faint: u32, coverage: &[u8]) {
        if y < self.clip.y || y >= self.clip.bottom() || coverage.is_empty() {
            return;
        }
        let start = (self.clip.x - x).max(0) as usize;
        let end = (self.clip.right() - x).clamp(0, coverage.len() as i32) as usize;
        if start >= end {
            return;
        }
        let out_start = (y * self.width + x + start as i32) as usize;
        let pixels = &mut self.pixels[out_start..out_start + (end - start)];
        let cov = &coverage[start..end];
        let color = color & 0xFF_FFFF;
        if faint >= 256 {
            for (pixel, &amount) in pixels.iter_mut().zip(cov) {
                if amount == 255 {
                    *pixel = color;
                } else if amount > 0 {
                    *pixel = mix(*pixel, color, u32::from(amount) + u32::from(amount >> 7));
                }
            }
        } else {
            for (pixel, &amount) in pixels.iter_mut().zip(cov) {
                if amount > 0 {
                    let a = (u32::from(amount) * faint) >> 8;
                    if a > 0 {
                        *pixel = mix(*pixel, color, a + (a >> 7));
                    }
                }
            }
        }
    }

    /// Lays a shape down in a color, `amount`/256 opaque where the shape
    /// covers a pixel whole. A large one has its rows done each on its
    /// own core.
    pub fn mask(&mut self, mask: &Mask, color: u32, amount: u32) {
        let part = mask.bounds.intersect(self.clip);
        let amount = amount.min(256);
        if part.is_empty() || amount == 0 {
            return;
        }
        let color = color & 0xFF_FFFF;
        let (width, across) = (self.width as usize, mask.bounds.w as usize);
        let (left, skip) = (part.x as usize, (part.x - mask.bounds.x) as usize);
        let first = (part.y - mask.bounds.y) as usize;
        let span_w = part.w as usize;
        let draw = |(row, out): (usize, &mut [u32])| {
            let alpha = &mask.alpha[(first + row) * across + skip..][..span_w];
            let pixels = &mut out[left..left + span_w];
            let mut i = 0;
            if amount == 256 {
                while i + 8 <= span_w {
                    let word = u64::from_ne_bytes(alpha[i..i + 8].try_into().unwrap());
                    if word == 0 {
                        i += 8;
                        continue;
                    }
                    if word == u64::MAX {
                        pixels[i..i + 8].fill(color);
                        i += 8;
                        continue;
                    }
                    for j in 0..8 {
                        let cover = alpha[i + j];
                        if cover == 255 {
                            pixels[i + j] = color;
                        } else if cover > 0 {
                            pixels[i + j] = mix(pixels[i + j], color, u32::from(cover) + u32::from(cover >> 7));
                        }
                    }
                    i += 8;
                }
                while i < span_w {
                    let cover = alpha[i];
                    if cover == 255 {
                        pixels[i] = color;
                    } else if cover > 0 {
                        pixels[i] = mix(pixels[i], color, u32::from(cover) + u32::from(cover >> 7));
                    }
                    i += 1;
                }
            } else {
                while i + 8 <= span_w {
                    let word = u64::from_ne_bytes(alpha[i..i + 8].try_into().unwrap());
                    if word == 0 {
                        i += 8;
                        continue;
                    }
                    for j in 0..8 {
                        let cover = alpha[i + j];
                        if cover > 0 {
                            pixels[i + j] = mix(pixels[i + j], color, ((u32::from(cover) + u32::from(cover >> 7)) * amount) >> 8);
                        }
                    }
                    i += 8;
                }
                while i < span_w {
                    let cover = alpha[i];
                    if cover > 0 {
                        pixels[i] = mix(pixels[i], color, ((u32::from(cover) + u32::from(cover >> 7)) * amount) >> 8);
                    }
                    i += 1;
                }
            }
        };
        let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
        match span_w * part.h as usize >= SHARE {
            true => rows.par_chunks_exact_mut(width).enumerate().for_each(draw),
            false => rows.chunks_exact_mut(width).enumerate().for_each(draw),
        }
    }

    /// The same, the color laid over what is there as a highlighter's ink
    /// is, each channel of it deepening that of the pixel rather than
    /// covering it: dark words under it as dark, the paper its color.
    pub fn mask_multiply(&mut self, mask: &Mask, color: u32, amount: u32) {
        let part = mask.bounds.intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let (width, across) = (self.width as usize, mask.bounds.w as usize);
        let (left, skip) = (part.x as usize, (part.x - mask.bounds.x) as usize);
        let first = (part.y - mask.bounds.y) as usize;
        let amount = amount.min(256);
        let times = |a: u32, b: u32| {
            let channel = |shift: u32| (((a >> shift & 0xFF) * (b >> shift & 0xFF) + 127) / 255) << shift;
            channel(16) | channel(8) | channel(0)
        };
        let draw = |(row, out): (usize, &mut [u32])| {
            let alpha = &mask.alpha[(first + row) * across + skip..][..part.w as usize];
            for (pixel, &cover) in out[left..left + part.w as usize].iter_mut().zip(alpha) {
                if cover > 0 {
                    *pixel = mix(*pixel, times(*pixel, color), ((u32::from(cover) + u32::from(cover >> 7)) * amount) >> 8);
                }
            }
        };
        let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
        match part.w as usize * part.h as usize >= SHARE {
            true => rows.par_chunks_exact_mut(width).enumerate().for_each(draw),
            false => rows.chunks_exact_mut(width).enumerate().for_each(draw),
        }
    }

    /// The same, in a color that differs from pixel to pixel, as `paint`
    /// says for each, by where it is.
    pub fn mask_painted(&mut self, mask: &Mask, amount: u32, paint: impl Fn(i32, i32) -> u32 + Sync) {
        let part = mask.bounds.intersect(self.clip);
        if part.is_empty() {
            return;
        }
        let (width, across) = (self.width as usize, mask.bounds.w as usize);
        let (left, skip) = (part.x as usize, (part.x - mask.bounds.x) as usize);
        let first = (part.y - mask.bounds.y) as usize;
        let amount = amount.min(256);
        let draw = |(row, out): (usize, &mut [u32])| {
            let alpha = &mask.alpha[(first + row) * across + skip..][..part.w as usize];
            let y = part.y + row as i32;
            for (at, (pixel, &cover)) in out[left..left + part.w as usize].iter_mut().zip(alpha).enumerate() {
                if cover > 0 {
                    *pixel = mix(*pixel, paint(part.x + at as i32, y), ((u32::from(cover) + u32::from(cover >> 7)) * amount) >> 8);
                }
            }
        };
        let rows = &mut self.pixels[part.y as usize * width..part.bottom() as usize * width];
        match part.w as usize * part.h as usize >= SHARE {
            true => rows.par_chunks_exact_mut(width).enumerate().for_each(draw),
            false => rows.chunks_exact_mut(width).enumerate().for_each(draw),
        }
    }

    /// Turns what is in a rectangle into a mosaic of squares `cell`
    /// across, each the average of what was under it: what was there can
    /// no longer be read.
    pub fn pixelate(&mut self, area: Rect, cell: i32) {
        let part = area.intersect(self.clip);
        let cell = cell.max(2);
        if part.is_empty() {
            return;
        }
        // The squares are counted from the corner of the whole area, so
        // that they stay put when only a part of it is drawn.
        let width = self.width as usize;
        let mut top = area.y + (part.y - area.y) / cell * cell;
        while top < part.bottom() {
            let mut left = area.x + (part.x - area.x) / cell * cell;
            while left < part.right() {
                let square = Rect::new(left, top, cell, cell).intersect(area).intersect(Rect::new(0, 0, self.width, self.height));
                let (mut red, mut green, mut blue, mut count) = (0u32, 0u32, 0u32, 0u32);
                for y in square.y..square.bottom() {
                    for pixel in &self.pixels[y as usize * width + square.x as usize..][..square.w as usize] {
                        red += pixel >> 16 & 0xFF;
                        green += pixel >> 8 & 0xFF;
                        blue += pixel & 0xFF;
                        count += 1;
                    }
                }
                if count > 0 {
                    let color = ((red / count) << 16) | ((green / count) << 8) | (blue / count);
                    self.fill(square.x, square.y, square.w, square.h, color);
                }
                left += cell;
            }
            top += cell;
        }
    }

    /// Draws the pixels of `source` about `(cx, cy)` enlarged, each one a
    /// square `cell` across, `cells` of them each way, with the top-left
    /// of the whole at `(x, y)`. Off the edge of the source is black.
    #[allow(clippy::too_many_arguments)]
    pub fn enlarge(&mut self, source: &[u32], source_width: i32, cx: i32, cy: i32, x: i32, y: i32, cells: i32, cell: i32) {
        let source_height = source.len() as i32 / source_width.max(1);
        for row in 0..cells {
            for column in 0..cells {
                let (sx, sy) = (cx - cells / 2 + column, cy - cells / 2 + row);
                let inside = sx >= 0 && sy >= 0 && sx < source_width && sy < source_height;
                let color = if inside { source[(sy * source_width + sx) as usize] & 0xFFFFFF } else { 0 };
                self.fill(x + column * cell, y + row * cell, cell, cell, color);
            }
        }
    }
}

/// How much of the pixel at `(px, py)`, from 0 to 1, lies within a
/// rectangle with corners of `radius`, shrunk by `inset` on every side.
/// Fractions along the edge are what make the curve smooth.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn rounded_cover(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32, radius: i32, inset: f64) -> f64 {
    let (half_w, half_h) = (f64::from(w) / 2.0 - inset, f64::from(h) / 2.0 - inset);
    let radius = (f64::from(radius) - inset).clamp(0.0, half_w.min(half_h).max(0.0));
    // Distance from the middle, less the straight part of each side.
    let across = (f64::from(px) + 0.5 - f64::from(x) - f64::from(w) / 2.0).abs() - (half_w - radius);
    let down = (f64::from(py) + 0.5 - f64::from(y) - f64::from(h) / 2.0).abs() - (half_h - radius);
    let (ax, ay) = (across.max(0.0), down.max(0.0));
    let outside = (ax * ax + ay * ay).sqrt() + across.max(down).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

/// Says in the top byte of each pixel of a picture how opaque it is:
/// wholly, but for corners rounded to `radius`, which fade to nothing
/// outside the curve.
pub fn round_alpha(pixels: &mut [u32], width: i32, radius: i32) {
    let height = pixels.len() as i32 / width.max(1);
    let radius = radius.clamp(0, width.min(height) / 2);
    if pixels.len() >= SHARE {
        pixels.par_chunks_mut(SHARE).for_each(|chunk| {
            for pixel in chunk {
                *pixel |= 0xFF00_0000;
            }
        });
    } else {
        pixels.iter_mut().for_each(|pixel| *pixel |= 0xFF00_0000);
    }
    for (corner_x, corner_y) in [(0, 0), (width - radius, 0), (0, height - radius), (width - radius, height - radius)] {
        for py in corner_y..corner_y + radius {
            for px in corner_x..corner_x + radius {
                let inside = (rounded_cover(px, py, 0, 0, width, height, radius, 0.0) * 255.0).round() as u32;
                let pixel = &mut pixels[(py * width + px) as usize];
                *pixel = (*pixel & 0xFF_FFFF) | (inside << 24);
            }
        }
    }
}

/// Blends `amount`/256 of `b` into `a`, two channels at a time.
#[inline(always)]
pub fn mix(a: u32, b: u32, amount: u32) -> u32 {
    let inv = 256 - amount;
    let rb = (((a & 0xFF00FF) * inv + (b & 0xFF00FF) * amount) >> 8) & 0xFF00FF;
    let g = (((a & 0x00FF00) * inv + (b & 0x00FF00) * amount) >> 8) & 0x00FF00;
    rb | g
}

#[inline(always)]
fn darken_pixel(from: u32, keep: u32) -> u32 {
    let rb = (((from & 0xFF00FF) * keep) >> 8) & 0xFF00FF;
    let g = (((from & 0x00FF00) * keep) >> 8) & 0x00FF00;
    rb | g
}

/// How many pixels each core is handed at a time when a whole picture is
/// worked over.
const SHARE: usize = 1 << 16;

/// Copies one whole picture over another of the same size, on every core:
/// at 4K that is 33 MB, which one core takes several milliseconds over.
pub fn copy_into(into: &mut [u32], from: &[u32]) {
    into.par_chunks_mut(SHARE).zip(from.par_chunks(SHARE)).for_each(|(into, from)| into.copy_from_slice(from));
}

/// Copies `dim` everywhere outside `area` and `lit` inside `area` in a single
/// parallel pass, avoiding writing the lit region twice.
pub fn copy_dim_with_lit(into: &mut [u32], dim: &[u32], lit: &[u32], width: i32, area: Rect) {
    let height = into.len() as i32 / width.max(1);
    let part = area.intersect(Rect::new(0, 0, width, height));
    if part.is_empty() {
        return copy_into(into, dim);
    }
    let w = width as usize;
    let (x0, x1) = (part.x as usize, part.right() as usize);
    let (y0, y1) = (part.y as usize, part.bottom() as usize);
    into.par_chunks_exact_mut(w)
        .zip(dim.par_chunks_exact(w))
        .zip(lit.par_chunks_exact(w))
        .enumerate()
        .for_each(|(y, ((dst, d), l))| {
            if y < y0 || y >= y1 {
                dst.copy_from_slice(d);
            } else {
                if x0 > 0 {
                    dst[..x0].copy_from_slice(&d[..x0]);
                }
                dst[x0..x1].copy_from_slice(&l[x0..x1]);
                if x1 < w {
                    dst[x1..].copy_from_slice(&d[x1..]);
                }
            }
        });
}

/// Writes a darkened copy of a picture, keeping `keep`/256 of its
/// brightness, on every core.
pub fn darken_into(into: &mut [u32], from: &[u32], keep: u32) {
    into.par_chunks_mut(SHARE).zip(from.par_chunks(SHARE)).for_each(|(into, from)| {
        for (pixel, &from) in into.iter_mut().zip(from) {
            *pixel = darken_pixel(from, keep);
        }
    });
}

/// Copies a rectangle of one picture into the same place in another of
/// the same size.
pub fn copy_rect(into: &mut [u32], from: &[u32], width: i32, rect: Rect) {
    let height = into.len() as i32 / width.max(1);
    let part = rect.intersect(Rect::new(0, 0, width, height));
    if part.is_empty() {
        return;
    }
    let (width, left, across) = (width as usize, part.x as usize, part.w as usize);
    let rows = part.y as usize * width..part.bottom() as usize * width;
    let copy = |(into, from): (&mut [u32], &[u32])| into[left..left + across].copy_from_slice(&from[left..left + across]);
    match across * part.h as usize >= SHARE {
        true => into[rows.clone()].par_chunks_exact_mut(width).zip(from[rows].par_chunks_exact(width)).for_each(copy),
        false => into[rows.clone()].chunks_exact_mut(width).zip(from[rows].chunks_exact(width)).for_each(copy),
    }
}

/// A rectangle of a picture, as a picture of its own.
pub fn crop(from: &[u32], width: i32, rect: Rect) -> Vec<u32> {
    let mut out = Vec::with_capacity(rect.w as usize * rect.h as usize);
    for y in rect.y..rect.bottom() {
        out.extend_from_slice(&from[(y * width + rect.x) as usize..][..rect.w as usize]);
    }
    out
}

/// The mouse pointer as the server draws it: where on the screen its
/// top-left corner is, how wide and tall it is, and its pixels, each
/// with how opaque it is in its top byte and its colors already made
/// that much fainter.
#[derive(Clone, Debug, PartialEq)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
}

impl Pointer {
    /// Draws it into a picture so many pixels wide whose top-left corner
    /// is at `origin` on the screen. What the picture has in the top
    /// byte of each pixel is left as it is.
    pub fn stamp(&self, into: &mut [u32], width: i32, origin: (i32, i32)) {
        let height = into.len() as i32 / width.max(1);
        self.stamp_within(into, width, origin, Rect::new(0, 0, width, height));
    }

    /// The same, and no further than a rectangle of the picture.
    pub fn stamp_within(&self, into: &mut [u32], width: i32, origin: (i32, i32), within: Rect) {
        let height = into.len() as i32 / width.max(1);
        let part = Rect::new(self.x - origin.0, self.y - origin.1, self.w, self.h).intersect(Rect::new(0, 0, width, height)).intersect(within);
        for y in part.y..part.bottom() {
            for x in part.x..part.right() {
                let over = self.pixels[((y + origin.1 - self.y) * self.w + x + origin.0 - self.x) as usize];
                let under = &mut into[(y * width + x) as usize];
                let through = 255 - (over >> 24);
                let part = |shift: u32| (((over >> shift) & 0xFF) + ((*under >> shift) & 0xFF) * through / 255).min(255) << shift;
                *under = *under & 0xFF00_0000 | part(16) | part(8) | part(0);
            }
        }
    }
}

/// How many rows are looked at together when telling what has changed.
const BAND: usize = 32;
/// More rectangles than this are sent as the one that holds them all.
const MOST_PARTS: usize = 48;

/// First index where two unequal slices of equal length differ, scanning
/// 16 pixels at a time with slice equality (`memcmp`).
#[inline]
fn first_diff(a: &[u32], b: &[u32]) -> usize {
    const STEP: usize = 16;
    let mut i = 0;
    while i + STEP <= a.len() {
        if a[i..i + STEP] != b[i..i + STEP] {
            for j in 0..STEP {
                if a[i + j] != b[i + j] {
                    return i + j;
                }
            }
        }
        i += STEP;
    }
    while i < a.len() {
        if a[i] != b[i] {
            return i;
        }
        i += 1;
    }
    0
}

/// Last index (>= `first`) where two slices of equal length differ.
#[inline]
fn last_diff(a: &[u32], b: &[u32], first: usize) -> usize {
    const STEP: usize = 16;
    let mut end = a.len();
    while end >= first + STEP {
        let start = end - STEP;
        if a[start..end] != b[start..end] {
            for j in (start..end).rev() {
                if a[j] != b[j] {
                    return j;
                }
            }
        }
        end = start;
    }
    while end > first {
        end -= 1;
        if a[end] != b[end] {
            return end;
        }
    }
    first
}

/// Where one picture differs from another of the same size, as a few
/// rectangles, bringing the other up to date as it goes. Handing the
/// display only these is what keeps a small change cheap on a large
/// screen: the whole of a 4K frame is 33 MB.
pub fn changed(now: &[u32], was: &mut [u32], width: usize) -> Vec<Rect> {
    if width == 0 || now.len() != was.len() {
        return Vec::new();
    }
    // For each band of rows, the columns between which something changed.
    let bands: Vec<Option<(usize, usize)>> = now
        .par_chunks(width * BAND)
        .zip(was.par_chunks_mut(width * BAND))
        .map(|(now, was)| {
            if now == was {
                return None;
            }
            let mut span: Option<(usize, usize)> = None;
            for (now_row, was_row) in now.chunks(width).zip(was.chunks_mut(width)) {
                if now_row == was_row {
                    continue;
                }
                let first = first_diff(now_row, was_row);
                let last = last_diff(now_row, was_row, first);
                was_row[first..=last].copy_from_slice(&now_row[first..=last]);
                span = Some(span.map_or((first, last), |(left, right)| (left.min(first), right.max(last))));
            }
            span
        })
        .collect();
    let height = now.len() / width;
    let mut parts: Vec<Rect> = Vec::new();
    let mut open: Option<(usize, usize, usize)> = None;
    let mut close = |open: &mut Option<(usize, usize, usize)>, end: usize| {
        if let Some((top, left, right)) = open.take() {
            let bottom = (end * BAND).min(height);
            parts.push(Rect::new(left as i32, (top * BAND) as i32, (right - left + 1) as i32, (bottom - top * BAND) as i32));
        }
    };
    for (band, span) in bands.iter().enumerate() {
        match (span, &mut open) {
            // Bands one under another are one rectangle, as wide as the
            // widest, unless that would take in far more than changed.
            (Some((first, last)), Some((_, left, right))) if first.abs_diff(*left) < 64 && last.abs_diff(*right) < 64 => {
                (*left, *right) = ((*left).min(*first), (*right).max(*last));
            }
            (Some((first, last)), _) => {
                close(&mut open, band);
                open = Some((band, *first, *last));
            }
            (None, _) => close(&mut open, band),
        }
    }
    close(&mut open, bands.len());
    if parts.len() > MOST_PARTS {
        let left = parts.iter().map(|part| part.x).min().unwrap_or(0);
        let right = parts.iter().map(Rect::right).max().unwrap_or(0);
        let (top, bottom) = (parts[0].y, parts[parts.len() - 1].bottom());
        parts = vec![Rect::new(left, top, right - left, bottom - top)];
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_drawn_past_the_edge_is_left_out() {
        let mut pixels = vec![0u32; 10 * 10];
        let mut canvas = Canvas::new(&mut pixels, 10, 10);
        canvas.set_clip(Rect::new(0, 0, 10, 10));
        canvas.fill(11, 2, 4, 4, 0xFF0000);
        canvas.fill(-8, 2, 4, 4, 0xFF0000);
        canvas.fill(2, 12, 4, 4, 0xFF0000);
        assert!(pixels.iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn a_pointer_is_drawn_where_it_was_and_no_further_than_the_picture() {
        // Two pixels: one all white, one half black; half off the top.
        let pointer = Pointer { x: 5, y: -1, w: 1, h: 2, pixels: vec![0xFFFF_FFFF, 0x8000_0000] };
        let mut picture = vec![0xAB20_4060u32; 4 * 2];
        pointer.stamp(&mut picture, 4, (3, 0));
        assert_eq!(picture[2], 0xAB0F_1F2F);
        assert_eq!(picture.iter().filter(|&&pixel| pixel == 0xAB20_4060).count(), 7);
    }

    #[test]
    fn only_what_differs_is_reported_and_then_nothing() {
        let (width, height) = (200, 100);
        let mut was = vec![0u32; width * height];
        let mut now = was.clone();
        assert!(changed(&now, &mut was, width).is_empty());
        // A dot near the top and a bar lower down, in different bands.
        now[3 * width + 10] = 1;
        now[70 * width + 50..70 * width + 90].fill(2);
        assert_eq!(changed(&now, &mut was, width), [Rect::new(10, 0, 1, 32), Rect::new(50, 64, 40, 32)]);
        assert_eq!(was, now);
        assert!(changed(&now, &mut was, width).is_empty());
        // Rows of a last band that is short of full are counted as they are.
        now[99 * width + 199] = 3;
        assert_eq!(changed(&now, &mut was, width), [Rect::new(199, 96, 1, 4)]);
    }

    #[test]
    fn drawing_stays_inside_the_clip() {
        let mut pixels = vec![0u32; 10 * 10];
        let mut canvas = Canvas::new(&mut pixels, 10, 10);
        canvas.set_clip(Rect::new(2, 2, 3, 3));
        canvas.fill(-5, -5, 30, 30, 7);
        canvas.round_fill(0, 0, 10, 10, 0, 7, 256);
        assert_eq!(pixels.iter().filter(|&&pixel| pixel == 7).count(), 9);
        assert_eq!(pixels[2 * 10 + 2], 7);
        assert_eq!(pixels[5 * 10 + 5], 0);
    }

    #[test]
    fn a_mosaic_is_the_average_of_what_was_under_each_square() {
        let mut pixels = vec![0u32; 4 * 2];
        pixels[..4].copy_from_slice(&[0x000000, 0x202020, 0xFF0000, 0xFF0000]);
        pixels[4..].copy_from_slice(&[0x202020, 0x000000, 0xFF0000, 0xFF0000]);
        Canvas::new(&mut pixels, 4, 2).pixelate(Rect::new(0, 0, 4, 2), 2);
        assert_eq!(pixels, [0x101010, 0x101010, 0xFF0000, 0xFF0000, 0x101010, 0x101010, 0xFF0000, 0xFF0000]);
    }

    #[test]
    fn rectangles_meet_and_stay_within_bounds() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.intersect(Rect::new(5, 5, 10, 10)), Rect::new(5, 5, 5, 5));
        assert!(a.intersect(Rect::new(20, 0, 5, 5)).is_empty());
        // Where two do not meet, beside each other level or above each
        // other in line, nothing either way and a corner within the far
        // edges of the second: a loop over its rows slicing a buffer the
        // second's size takes nothing and goes nowhere past its end.
        let screen = Rect::new(0, 0, 10, 10);
        let buffer = vec![0u32; 100];
        for other in [Rect::new(20, 0, 5, 5), Rect::new(-30, 2, 5, 5), Rect::new(2, 40, 5, 5), Rect::new(10, 10, 4, 4), Rect::new(3, 3, 0, 5), Rect::new(3, 3, 5, 0)] {
            for meet in [other.intersect(screen), screen.intersect(other).intersect(screen)] {
                assert!(meet.w == 0 && meet.h == 0 && meet.x <= screen.right() && meet.y <= screen.bottom(), "{other:?} {meet:?}");
                for y in meet.y..meet.bottom() {
                    let _ = &buffer[(y * 10 + meet.x) as usize..][..meet.w as usize];
                }
            }
        }
        assert_eq!(Rect::spanning((8, 2), (3, 9)), Rect::new(3, 2, 5, 7));
        assert_eq!(Rect::new(95, -4, 10, 10).kept_within(Rect::new(0, 0, 100, 100)), Rect::new(90, 0, 10, 10));
    }
}
