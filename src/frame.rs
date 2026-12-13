//! The picture set on something: a backdrop of colors run into each
//! other, or a photograph, with room round it and a shadow under
//! it. This is the picture as it is shown off, where the plain one is
//! the picture as it is.

use std::process::Command;

use rayon::prelude::*;

use crate::canvas::mix;

/// How a backdrop is colored.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// A color with soft patches of others on it, each with where its
    /// middle is and how far it reaches, as parts of the whole: colors
    /// that run into each other every way at once.
    Mesh(u32, &'static [(f32, f32, f32, u32)]),
    /// Colors run one into the next along a line at an angle, in
    /// degrees: 0 is left to right, 90 top to bottom.
    Line(f32, &'static [u32]),
    /// One color.
    Plain(u32),
}

/// The backdrops there are, by what each is called: sixteen meshes,
/// sixteen that run along a line, and eight plain. The box of them
/// shows them eight to a row, so each kind has rows to itself.
pub const BACKDROPS: [(&str, Kind); 40] = [
    ("Aurora", Kind::Mesh(0x172554, &[(0.15, 0.2, 0.75, 0x3B82F6), (0.85, 0.15, 0.65, 0x8B5CF6), (0.6, 0.95, 0.7, 0x14B8A6)])),
    ("Orchid", Kind::Mesh(0x2E1065, &[(0.1, 0.1, 0.75, 0xEC4899), (0.9, 0.3, 0.7, 0x8B5CF6), (0.5, 1.0, 0.7, 0x6366F1)])),
    ("Ember", Kind::Mesh(0x7C2D12, &[(0.1, 0.9, 0.85, 0xF97316), (0.9, 0.1, 0.85, 0xE11D48), (0.65, 0.5, 0.45, 0xFBBF24)])),
    ("Lagoon", Kind::Mesh(0x115E59, &[(0.2, 0.2, 0.75, 0x06B6D4), (0.9, 0.8, 0.8, 0x10B981), (0.85, 0.1, 0.5, 0x3B82F6)])),
    ("Nebula", Kind::Mesh(0x1E1B4B, &[(0.2, 0.8, 0.75, 0x7C3AED), (0.8, 0.2, 0.65, 0xDB2777), (0.95, 0.95, 0.5, 0x2563EB)])),
    ("Peacock", Kind::Mesh(0x0C4A6E, &[(0.1, 0.9, 0.8, 0x0D9488), (0.9, 0.1, 0.7, 0x6D28D9), (0.5, 0.4, 0.5, 0x0EA5E9)])),
    ("Rosewood", Kind::Mesh(0x4C0519, &[(0.1, 0.1, 0.8, 0xBE123C), (0.9, 0.9, 0.8, 0x9D174D), (0.9, 0.1, 0.5, 0xFB923C)])),
    ("Midnight", Kind::Mesh(0x020617, &[(0.1, 0.1, 0.85, 0x1E3A8A), (0.9, 0.9, 0.8, 0x312E81), (0.9, 0.1, 0.5, 0x0F766E)])),
    ("Sorbet", Kind::Mesh(0xFFF1E6, &[(0.0, 0.0, 0.85, 0xFDBA74), (1.0, 0.2, 0.75, 0xF9A8D4), (0.5, 1.0, 0.7, 0xFDE68A)])),
    ("Candy", Kind::Mesh(0xFDE2F3, &[(0.1, 0.2, 0.75, 0xFDA4AF), (0.9, 0.1, 0.7, 0xC4B5FD), (0.6, 0.95, 0.7, 0x93C5FD)])),
    ("Glacier", Kind::Mesh(0xE0F2FE, &[(0.1, 0.1, 0.75, 0x7DD3FC), (0.9, 0.2, 0.7, 0xC7D2FE), (0.5, 1.0, 0.8, 0xA5F3FC)])),
    ("Meadow", Kind::Mesh(0xECFCCB, &[(0.1, 0.9, 0.75, 0x86EFAC), (0.9, 0.1, 0.7, 0xFDE68A), (0.9, 0.9, 0.6, 0x67E8F9)])),
    ("Sunrise", Kind::Mesh(0xFEF3C7, &[(0.0, 1.0, 0.9, 0xFB7185), (1.0, 0.0, 0.8, 0xFBBF24), (0.5, 0.5, 0.45, 0xFDBA74)])),
    ("Citrus", Kind::Mesh(0xFEF9C3, &[(0.0, 0.0, 0.8, 0xBEF264), (1.0, 1.0, 0.8, 0xFDBA74), (1.0, 0.0, 0.6, 0xFDE047)])),
    ("Dune", Kind::Mesh(0xF5E6D3, &[(0.1, 0.9, 0.8, 0xE7B98A), (0.9, 0.1, 0.7, 0xF3D9B1), (0.9, 0.9, 0.6, 0xD4A373)])),
    ("Pearl", Kind::Mesh(0xFAFAF9, &[(0.1, 0.1, 0.75, 0xE7E5E4), (0.9, 0.9, 0.8, 0xDDD6FE), (0.9, 0.1, 0.6, 0xFBCFE8)])),
    ("Dusk", Kind::Line(45.0, &[0x4F46E5, 0xEC4899])),
    ("Ocean", Kind::Line(45.0, &[0x06B6D4, 0x3B82F6])),
    ("Sunset", Kind::Line(45.0, &[0xF97316, 0xEC4899])),
    ("Mint", Kind::Line(45.0, &[0x34D399, 0x06B6D4])),
    ("Peach", Kind::Line(45.0, &[0xFDBA74, 0xF9A8D4])),
    ("Violet", Kind::Line(45.0, &[0x8E4EC6, 0x3E63DD])),
    ("Iris", Kind::Line(60.0, &[0x1E1B4B, 0x4338CA, 0x7C3AED])),
    ("Arctic", Kind::Line(30.0, &[0x0EA5E9, 0x6366F1, 0xA855F7])),
    ("Grape", Kind::Line(30.0, &[0x7E22CE, 0xDB2777, 0xF97316])),
    ("Flamingo", Kind::Line(60.0, &[0xFB7185, 0xFDBA74])),
    ("Lime", Kind::Line(60.0, &[0xA3E635, 0x22C55E, 0x0D9488])),
    ("Rose", Kind::Line(90.0, &[0xFFE4E6, 0xFECDD3, 0xFDA4AF])),
    ("Sky", Kind::Line(90.0, &[0xE0F2FE, 0x7DD3FC, 0x38BDF8])),
    ("Steel", Kind::Line(90.0, &[0x64748B, 0x1E293B])),
    ("Slate", Kind::Line(45.0, &[0x334155, 0x0F172A])),
    ("Paper", Kind::Line(45.0, &[0xF8FAFC, 0xE2E8F0])),
    ("White", Kind::Plain(0xFFFFFF)),
    ("Fog", Kind::Plain(0xF1F5F9)),
    ("Sand", Kind::Plain(0xF5F0E6)),
    ("Blush", Kind::Plain(0xFCE7F3)),
    ("Navy", Kind::Plain(0x172554)),
    ("Forest", Kind::Plain(0x14532D)),
    ("Graphite", Kind::Plain(0x27272A)),
    ("Ink", Kind::Plain(0x0B0B0F)),
];

/// The backdrops the box of them shows before it is asked for the rest.
pub const FIRST: [&str; 6] = ["Aurora", "Orchid", "Sorbet", "Glacier", "Dusk", "Graphite"];

/// Which of the backdrops one is, by what it is called, in whatever case.
pub fn named(name: &str) -> Option<usize> {
    BACKDROPS.iter().position(|(known, _)| known.eq_ignore_ascii_case(name))
}

/// The color of a backdrop at a place on it: so far across and so far
/// down, each as a part of the whole. `noise`, of 0 to 1 and different
/// from one pixel to the next, keeps the steps between colors from
/// showing as bands.
pub fn shade(which: usize, across: f32, down: f32, noise: f32) -> u32 {
    let parts = |color: u32| [(color >> 16 & 0xFF) as f32, (color >> 8 & 0xFF) as f32, (color & 0xFF) as f32];
    let between = |from: [f32; 3], to: [f32; 3], amount: f32| [0, 1, 2].map(|part| from[part] + (to[part] - from[part]) * amount);
    let color = match BACKDROPS[which.min(BACKDROPS.len() - 1)].1 {
        Kind::Plain(color) => return color,
        // Each patch laid over what is there, less of it the further
        // from its middle, and none past its reach.
        Kind::Mesh(under, patches) => patches.iter().fold(parts(under), |color, &(x, y, reach, patch)| {
            let (dx, dy) = (across - x, down - y);
            let near = (1.0 - (dx * dx + dy * dy).sqrt() / reach).clamp(0.0, 1.0);
            between(color, parts(patch), near * near * (3.0 - 2.0 * near))
        }),
        // How far along the line the place is, from one corner of the
        // whole to the one opposite; and between which two colors.
        Kind::Line(angle, colors) => {
            let (sine, cosine) = angle.to_radians().sin_cos();
            let along = (((across - 0.5) * cosine + (down - 0.5) * sine) / (cosine.abs() + sine.abs()) + 0.5).clamp(0.0, 1.0) * (colors.len() - 1) as f32;
            let from = (along as usize).min(colors.len() - 2);
            between(parts(colors[from]), parts(colors[from + 1]), along - from as f32)
        }
    };
    let whole = |part: f32| (part + noise - 0.5).round().clamp(0.0, 255.0) as u32;
    whole(color[0]) << 16 | whole(color[1]) << 8 | whole(color[2])
}

/// Precomputed backdrop parameters for fast per-pixel shading without
/// redundant `sin_cos` or color unpacking.
pub(crate) enum PreparedBackdrop {
    Plain(u32),
    Mesh([f32; 3], Vec<(f32, f32, f32, [f32; 3])>),
    Line(f32, f32, f32, Vec<[f32; 3]>),
}

impl PreparedBackdrop {
    pub(crate) fn new(which: usize) -> Self {
        let parts = |color: u32| [(color >> 16 & 0xFF) as f32, (color >> 8 & 0xFF) as f32, (color & 0xFF) as f32];
        match BACKDROPS[which.min(BACKDROPS.len() - 1)].1 {
            Kind::Plain(color) => PreparedBackdrop::Plain(color),
            Kind::Mesh(under, patches) => PreparedBackdrop::Mesh(
                parts(under),
                patches.iter().map(|&(x, y, reach, patch)| (x, y, 1.0 / reach, parts(patch))).collect(),
            ),
            Kind::Line(angle, colors) => {
                let (sine, cosine) = angle.to_radians().sin_cos();
                let inv = 1.0 / (cosine.abs() + sine.abs());
                PreparedBackdrop::Line(sine * inv, cosine * inv, (colors.len() - 1) as f32, colors.iter().map(|&c| parts(c)).collect())
            }
        }
    }

    #[inline(always)]
    pub(crate) fn shade(&self, across: f32, down: f32, noise: f32) -> u32 {
        let color = match self {
            PreparedBackdrop::Plain(color) => return *color,
            PreparedBackdrop::Mesh(under, patches) => {
                let mut color = *under;
                for &(x, y, inv_reach, patch) in patches {
                    let (dx, dy) = (across - x, down - y);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let near = 1.0 - dist * inv_reach;
                    if near > 0.0 {
                        let t = near * near * (3.0 - 2.0 * near);
                        color[0] += (patch[0] - color[0]) * t;
                        color[1] += (patch[1] - color[1]) * t;
                        color[2] += (patch[2] - color[2]) * t;
                    }
                }
                color
            }
            PreparedBackdrop::Line(s_inv, c_inv, span, colors) => {
                let along = (((across - 0.5) * *c_inv + (down - 0.5) * *s_inv) + 0.5).clamp(0.0, 1.0) * *span;
                let from = (along as usize).min(colors.len() - 2);
                let t = along - from as f32;
                let (a, b) = (colors[from], colors[from + 1]);
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
            }
        };
        let off = noise - 0.5;
        let r = (color[0] + off).round().clamp(0.0, 255.0) as u32;
        let g = (color[1] + off).round().clamp(0.0, 255.0) as u32;
        let b = (color[2] + off).round().clamp(0.0, 255.0) as u32;
        r << 16 | g << 8 | b
    }
}

/// How much room there is round the picture, in pixels of a screen 1080
/// high: none, and three widths of it.
pub const PADS: [i32; 4] = [0, 32, 64, 112];

/// One shadow of the several a picture may cast, as CSS's box-shadow
/// says one: so far across and down, so blurred, and grown by so much
/// all round, in pixels of a screen 1080 high; and its color, with how
/// opaque it is in the top byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Layer {
    pub x: i16,
    pub y: i16,
    pub blur: i16,
    pub spread: i16,
    pub color: u32,
}

/// The shadows a picture casts, the one over the rest first, as CSS
/// has them: none, or as many as four.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Shadow {
    pub layers: [Layer; 4],
    pub count: u8,
}

/// Black, so opaque out of 1.
const fn black(alpha: f32) -> u32 {
    ((alpha * 255.0 + 0.5) as u32) << 24
}

const fn layer(x: i16, y: i16, blur: i16, spread: i16, alpha: f32) -> Layer {
    Layer { x, y, blur, spread, color: black(alpha) }
}

/// Tailwind's shadows, by Tailwind's names for them, smallest first.
pub const SHADOWS: [(&str, &[Layer]); 7] = [
    ("2xs", &[layer(0, 1, 0, 0, 0.05)]),
    ("xs", &[layer(0, 1, 2, 0, 0.05)]),
    ("sm", &[layer(0, 1, 3, 0, 0.1), layer(0, 1, 2, -1, 0.1)]),
    ("md", &[layer(0, 4, 6, -1, 0.1), layer(0, 2, 4, -2, 0.1)]),
    ("lg", &[layer(0, 10, 15, -3, 0.1), layer(0, 4, 6, -4, 0.1)]),
    ("xl", &[layer(0, 20, 25, -5, 0.1), layer(0, 8, 10, -6, 0.1)]),
    ("2xl", &[layer(0, 25, 50, -12, 0.25)]),
];

/// The shadow a picture is given when it is just given one.
pub const SHADOW: &str = "2xl";

impl Shadow {
    pub const NONE: Shadow = Shadow { layers: [Layer { x: 0, y: 0, blur: 0, spread: 0, color: 0 }; 4], count: 0 };

    pub fn on(&self) -> bool {
        self.count > 0
    }

    fn of(layers: &[Layer]) -> Shadow {
        let mut shadow = Shadow::NONE;
        for (at, layer) in layers.iter().take(4).enumerate() {
            shadow.layers[at] = *layer;
        }
        shadow.count = layers.len().min(4) as u8;
        shadow
    }

    /// One of Tailwind's, by its name.
    pub fn named(name: &str) -> Option<Shadow> {
        let name = name.trim().to_ascii_lowercase();
        let name = name.strip_prefix("shadow-").unwrap_or(&name);
        SHADOWS.iter().find(|(known, _)| *known == name).map(|(_, layers)| Shadow::of(layers))
    }

    /// One of Tailwind's, by where it is among them, smallest first.
    pub fn of_preset(which: usize) -> Shadow {
        Shadow::of(SHADOWS[which.min(SHADOWS.len() - 1)].1)
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers[..usize::from(self.count.min(4))]
    }

    /// What it is called, if it is one of Tailwind's.
    pub fn name(&self) -> Option<&'static str> {
        SHADOWS.iter().find(|(_, layers)| *layers == self.layers()).map(|(name, _)| *name)
    }

    /// As CSS says it, a layer after another.
    pub fn css(&self) -> String {
        let said: Vec<String> = self
            .layers()
            .iter()
            .map(|layer| {
                let (alpha, color) = ((layer.color >> 24) as f32 / 255.0, layer.color & 0xFF_FFFF);
                let alpha = format!("{alpha:.3}").trim_end_matches('0').trim_end_matches('.').to_owned();
                format!("{}px {}px {}px {}px rgb({} {} {} / {alpha})", layer.x, layer.y, layer.blur, layer.spread, color >> 16, color >> 8 & 0xFF, color & 0xFF)
            })
            .collect();
        if said.is_empty() { "none".into() } else { said.join(", ") }
    }

    /// From what it is called, Tailwind's way (`lg`, `shadow-lg`), or
    /// as CSS's box-shadow says it: `0 10px 15px -3px rgb(0 0 0 / 0.1),
    /// 0 4px 6px -4px rgb(0 0 0 / 0.1)`. `none` is none.
    pub fn parse(text: &str) -> Result<Shadow, String> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("none") {
            return Ok(Shadow::NONE);
        }
        if let Some(shadow) = Shadow::named(text) {
            return Ok(shadow);
        }
        // The layers, at the commas that are not inside a color.
        let (mut layers, mut depth, mut begun) = (Vec::new(), 0, 0);
        for (at, letter) in text.char_indices() {
            match letter {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    layers.push(&text[begun..at]);
                    begun = at + 1;
                }
                _ => {}
            }
        }
        layers.push(&text[begun..]);
        if layers.len() > 4 {
            return Err(format!("too many shadows in '{text}': four at most"));
        }
        let mut made = Vec::new();
        for layer in layers {
            made.push(read_layer(layer.trim()).ok_or_else(|| {
                let names: Vec<&str> = SHADOWS.iter().map(|(name, _)| *name).collect();
                format!("invalid shadow '{}', expected one of {} or none, or a CSS box-shadow such as '0 10px 15px -3px rgb(0 0 0 / 0.1)'", layer.trim(), names.join(", "))
            })?);
        }
        Ok(Shadow::of(&made))
    }

    /// How far past the picture it reaches, beside it and above and
    /// below it, in pixels of a screen 1080 high: where it is as good as
    /// gone, three times its blur's deviation out.
    fn reach(&self) -> (f32, f32) {
        self.layers().iter().fold((0.0, 0.0), |(across, down), layer| {
            let out = f32::from(layer.spread) + 1.5 * f32::from(layer.blur.max(0));
            (across.max(f32::from(layer.x).abs() + out), down.max(f32::from(layer.y).abs() + out))
        })
    }
}

/// One layer of a CSS box-shadow: two to four lengths and a color, in
/// any order of the two, but never inset.
fn read_layer(text: &str) -> Option<Layer> {
    let (mut lengths, mut color, mut word, mut depth) = (Vec::new(), None, String::new(), 0);
    // Words, with what is inside a color's brackets kept with it.
    let mut words = Vec::new();
    for letter in text.chars() {
        match letter {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if letter.is_whitespace() && depth == 0 {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(letter);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    for word in words {
        let lower = word.to_ascii_lowercase();
        if let Some(length) = read_length(&lower) {
            lengths.push(length);
        } else if color.is_none() {
            color = Some(read_color(&lower)?);
        } else {
            return None;
        }
    }
    let [x, y] = lengths[..lengths.len().min(2)] else { return None };
    let (blur, spread) = (lengths.get(2).copied().unwrap_or(0), lengths.get(3).copied().unwrap_or(0));
    (lengths.len() <= 4 && blur >= 0).then_some(Layer { x, y, blur, spread, color: color.unwrap_or(black(1.0)) })
}

/// A length: so many pixels, or of the size text is in CSS, 16 of them.
fn read_length(word: &str) -> Option<i16> {
    let (number, times) = if let Some(number) = word.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = word.strip_suffix("rem").or_else(|| word.strip_suffix("em")) {
        (number, 16.0)
    } else {
        (word, 1.0)
    };
    let value = number.parse::<f32>().ok()?;
    // A bare number is only a length if it is nought, as CSS has it;
    // otherwise it is taken as pixels all the same.
    (value.is_finite() && value.abs() < 2000.0).then(|| (value * times).round() as i16)
}

/// A color as CSS says one: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`,
/// `rgb()` or `rgba()` with commas or without and how opaque after a
/// slash, or black, white or transparent. With how opaque in the top
/// byte.
fn read_color(word: &str) -> Option<u32> {
    match word {
        "black" => return Some(black(1.0)),
        "white" => return Some(0xFFFF_FFFF),
        "transparent" => return Some(0),
        _ => {}
    }
    if let Some(hex) = word.strip_prefix('#') {
        let digits: Vec<u32> = hex.chars().map(|digit| digit.to_digit(16)).collect::<Option<_>>()?;
        let [r, g, b, a] = match digits.len() {
            3 | 4 => [0, 1, 2, 3].map(|at| digits.get(at).map_or(255, |digit| digit * 17)),
            6 | 8 => [0, 2, 4, 6].map(|at| if at < digits.len() { digits[at] * 16 + digits[at + 1] } else { 255 }),
            _ => return None,
        };
        return Some(a << 24 | r << 16 | g << 8 | b);
    }
    let inside = word.strip_prefix("rgba(").or_else(|| word.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inside.split([',', ' ', '/']).filter(|part| !part.is_empty()).collect();
    let part = |text: &str, whole: f32| -> Option<f32> {
        match text.strip_suffix('%') {
            Some(percent) => Some(percent.parse::<f32>().ok()? / 100.0 * whole),
            None => text.parse::<f32>().ok(),
        }
    };
    let (r, g, b) = (part(parts.first()?, 255.0)?, part(parts.get(1)?, 255.0)?, part(parts.get(2)?, 255.0)?);
    let a = parts.get(3).map_or(Some(1.0), |alpha| part(alpha, 1.0))?;
    let byte = |value: f32| value.round().clamp(0.0, 255.0) as u32;
    (parts.len() <= 4).then(|| byte(a * 255.0) << 24 | byte(r) << 16 | byte(g) << 8 | byte(b))
}

/// The error function, near enough for a shadow's edge: Abramowitz and
/// Stegun's, to within a ten-thousandth.
#[inline(always)]
pub(crate) fn erf(x: f32) -> f32 {
    let ax = x.abs();
    if ax >= 4.0 {
        return 1.0f32.copysign(x);
    }
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-ax * ax).exp();
    y.copysign(x)
}

/// A picture to stand behind another: its size, and its pixels.
#[derive(Clone)]
pub struct Photo {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

/// What the picture is set on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Backdrop {
    /// Nothing: what is round the picture is see-through.
    #[default]
    None,
    /// One of `BACKDROPS`.
    Gradient(usize),
    /// A photograph, handed over with it.
    Photo,
}

/// The window a picture is shown in, within its frame: the bar such a
/// window has over what is in it, as `chrome` draws them.
pub use crate::chrome::Style as Window;

/// How the picture is set: on what, with how much room, whether with a
/// shadow, and in what window, light or dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Frame {
    pub backdrop: Backdrop,
    /// How much room there is beside the picture, and above and below
    /// it, in pixels of a screen 1080 high: any amount of each.
    pub pad: (i32, i32),
    /// How round the corners of the whole are, in the same pixels.
    pub radius: i32,
    pub shadow: Shadow,
    pub window: Window,
    pub theme: crate::chrome::Theme,
}

impl Frame {
    /// Whether it does anything at all to the picture.
    pub fn is_plain(&self) -> bool {
        self.backdrop == Backdrop::None && self.pad == (0, 0) && !self.shadow.on() && self.window == Window::None
    }

    /// How tall the bar of its window is, at a scale.
    pub fn bar(&self, scale: f32) -> i32 {
        (self.window.bar() * scale).round() as i32
    }

    /// The room beside the picture, and above and below it, in pixels
    /// at a scale. A shadow has to have somewhere to fall, whatever the
    /// room asked for; and a window's bar, which goes in the room over
    /// the picture, room to be in.
    pub fn room(&self, scale: f32) -> (i32, i32) {
        let reach = self.shadow.reach();
        let asked = |pad: i32, least: f32| ((pad.max(0) as f32 * scale).round() as i32).max((least * scale).ceil() as i32);
        let bar = self.bar(scale);
        let top = if bar > 0 { bar + (12.0 * scale).round() as i32 } else { 0 };
        (asked(self.pad.0, reach.0), asked(self.pad.1, reach.1).max(top))
    }

    /// Whether what it makes is see-through anywhere: with nothing
    /// behind the picture, or with the corners of the whole rounded.
    pub fn is_clear(&self) -> bool {
        self.backdrop == Backdrop::None || self.radius > 0
    }
}

/// How far a point, counted from the middle of a rectangle with rounded
/// corners, is from its edge.
#[inline(always)]
pub(crate) fn round_box(x: f32, y: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let (across, down) = (x.abs() - (half_w - radius), y.abs() - (half_h - radius));
    let (ax, ay) = (across.max(0.0), down.max(0.0));
    (ax * ax + ay * ay).sqrt() + across.max(down).min(0.0) - radius
}

/// Sets a picture in its frame. The picture has in the top byte of each
/// pixel how opaque it is; so has what comes back, which is see-through
/// round the picture where there is no backdrop. `round` is the radius
/// of the picture's corners, which its shadow has too. In a window, its
/// bar says `title`, where there is `text` to write it with.
#[allow(clippy::too_many_arguments)]
pub fn set(frame: Frame, picture: &[u32], width: i32, height: i32, round: i32, scale: f32, photo: Option<&Photo>, title: &str, text: Option<&mut crate::text::Text>) -> (i32, i32, Vec<u32>) {
    let room = frame.room(scale);
    let (wide, high) = (width + 2 * room.0, height + 2 * room.1);
    let outer = ((frame.radius.max(0) as f32 * scale).round()).min(wide.min(high) as f32 / 2.0);
    let len = (wide * high) as usize;
    let mut out: Vec<u32> = Vec::with_capacity(len);
    let radius = (round as f32).max(2.0 * scale);
    // In a window, its bar is over the picture, in the room there; and the
    // shadow and the rounding of the corners are the window's, bar and all.
    // Its bar is dark over a dark picture, as an app in dark mode has it.
    let bar = frame.bar(scale);
    let has_window = frame.window != Window::None;
    let corner = if has_window { radius.max(frame.window.radius() * scale) } else { radius };
    let (box_x, box_y, box_w, box_h) = (room.0 as f32, (room.1 - bar) as f32, width as f32, (height + bar) as f32);
    let (half_w, half_h) = (box_w / 2.0, box_h / 2.0);
    let (box_cx, box_cy) = (box_x + half_w, box_y + half_h);
    let dark = crate::chrome::is_dark(frame.window, frame.theme, picture, width, height);
    let drawn = crate::chrome::Bar { style: frame.window, dark, title, address: "" };
    let bar_pixels = if bar > 0 { crate::chrome::bar_pixels(width, bar, scale, drawn, text) } else { Vec::new() };

    let prepared_bg = match frame.backdrop {
        Backdrop::Gradient(which) => Some(PreparedBackdrop::new(which)),
        _ => None,
    };
    let photo_info = match frame.backdrop {
        Backdrop::Photo => photo.filter(|p| p.width > 0 && p.height > 0).map(|p| {
            let times = (wide as f32 / p.width as f32).max(high as f32 / p.height as f32);
            (p, 1.0 / times, wide as f32 * 0.5, high as f32 * 0.5, p.width as f32 * 0.5, p.height as f32 * 0.5)
        }),
        _ => None,
    };
    struct PreShadow {
        cx: f32,
        cy: f32,
        wide_half: f32,
        high_half: f32,
        rad: f32,
        deviation: f32,
        inv_dev_s2: f32,
        reach_cut: f32,
        rgb: [f32; 3],
        alpha_max: f32,
    }
    let pre_shadows: Vec<PreShadow> = frame.shadow.layers().iter().rev().map(|layer| {
        let (dx, dy, grow) = (f32::from(layer.x) * scale, f32::from(layer.y) * scale, f32::from(layer.spread) * scale);
        let (wide_half, high_half) = ((half_w + grow).max(0.0), (half_h + grow).max(0.0));
        let rad = (corner + grow).clamp(0.0, wide_half.min(high_half));
        let deviation = f32::from(layer.blur.max(0)) * scale / 2.0;
        let inv_dev_s2 = if deviation >= 0.5 { 1.0 / (deviation * std::f32::consts::SQRT_2) } else { 0.0 };
        PreShadow {
            cx: box_cx + dx,
            cy: box_cy + dy,
            wide_half,
            high_half,
            rad,
            deviation,
            inv_dev_s2,
            reach_cut: 4.0 * deviation * std::f32::consts::SQRT_2,
            rgb: [(layer.color >> 16 & 0xFF) as f32, (layer.color >> 8 & 0xFF) as f32, (layer.color & 0xFF) as f32],
            alpha_max: (layer.color >> 24) as f32 / 255.0,
        }
    }).collect();

    let (inv_wide, inv_high) = (1.0 / wide as f32, 1.0 / high as f32);
    let (outer_hw, outer_hh) = (wide as f32 * 0.5, high as f32 * 0.5);
    let corner_safe_w = half_w - corner - 1.0;
    let corner_safe_h = half_h - corner - 1.0;
    let outer_safe_w = outer_hw - outer - 1.0;
    let outer_safe_h = outer_hh - outer - 1.0;

    out.spare_capacity_mut()[..len].par_chunks_mut(wide as usize).enumerate().for_each(|(y, row)| {
        let y = y as i32;
        let py = y - room.1;
        let yf = y as f32 + 0.5;
        let down = yf * inv_high;
        let in_pic_y = py >= 0 && py < height;
        let in_bar_y = bar > 0 && py < 0 && py >= -bar;
        let win_safe_y = !has_window || (yf - box_cy).abs() <= corner_safe_h;
        let out_safe_y = outer <= 0.0 || (yf - outer_hh).abs() <= outer_safe_h;

        let photo_row = photo_info.map(|(p, inv_t, wh, hh, pw, ph)| {
            let sy = ((y as f32 - hh) * inv_t + ph).clamp(0.0, p.height as f32 - 1.0) as i32;
            (&p.pixels[(sy * p.width) as usize..][..p.width as usize], inv_t, wh, pw, p.width as f32 - 1.0)
        });

        for (x, pixel) in row.iter_mut().enumerate() {
            let x = x as i32;
            let px = x - room.0;
            let xf = x as f32 + 0.5;

            let shown = if in_pic_y && px >= 0 && px < width {
                Some(picture[(py * width + px) as usize])
            } else if in_bar_y && px >= 0 && px < width {
                Some(bar_pixels[((py + bar) * width + px) as usize] | 0xFF00_0000)
            } else {
                None
            };

            // Fast path: fully opaque picture/bar pixel strictly inside rounded
            // window and outer bounds completely occludes backdrop & shadow.
            if let Some(over) = shown {
                if over >> 24 == 255
                    && (win_safe_y || (xf - box_cx).abs() <= corner_safe_w)
                    && (out_safe_y || (xf - outer_hw).abs() <= outer_safe_w)
                {
                    pixel.write(over);
                    continue;
                }
            }

            let behind = if let Some(bg) = &prepared_bg {
                Some(bg.shade(xf * inv_wide, down, ((x * 7 + y * 13) & 15) as f32 * (1.0 / 16.0)))
            } else if let Some((prow, inv_t, wh, pw, max_x)) = photo_row {
                let sx = ((x as f32 - wh) * inv_t + pw).clamp(0.0, max_x) as i32;
                Some(prow[sx as usize] & 0xFF_FFFF)
            } else {
                None
            };

            let (mut cast, mut cover) = ([0.0f32; 3], 0.0f32);
            for s in &pre_shadows {
                let away = round_box(xf - s.cx, yf - s.cy, s.wide_half, s.high_half, s.rad);
                let near = if s.deviation < 0.5 {
                    (0.5 - away).clamp(0.0, 1.0)
                } else if away >= s.reach_cut {
                    0.0
                } else if away <= -s.reach_cut {
                    1.0
                } else {
                    0.5 * (1.0 - erf(away * s.inv_dev_s2))
                };
                if near > 0.0 {
                    let alpha = near * s.alpha_max;
                    let inv_a = 1.0 - alpha;
                    cast[0] = s.rgb[0] * alpha + cast[0] * inv_a;
                    cast[1] = s.rgb[1] * alpha + cast[1] * inv_a;
                    cast[2] = s.rgb[2] * alpha + cast[2] * inv_a;
                    cover = alpha + cover * inv_a;
                }
            }
            let (mut color, mut opaque) = match behind {
                Some(color) => (color, 255),
                None => (0, 0),
            };
            if cover > 0.0 {
                (color, opaque) = match behind {
                    Some(bg) => {
                        let inv_c = 1.0 - cover;
                        let r = (((bg >> 16 & 0xFF) as f32) * inv_c + cast[0]).round().clamp(0.0, 255.0) as u32;
                        let g = (((bg >> 8 & 0xFF) as f32) * inv_c + cast[1]).round().clamp(0.0, 255.0) as u32;
                        let b = (((bg & 0xFF) as f32) * inv_c + cast[2]).round().clamp(0.0, 255.0) as u32;
                        (r << 16 | g << 8 | b, 255)
                    }
                    None => {
                        let inv_c = 1.0 / cover;
                        let r = (cast[0] * inv_c).round().clamp(0.0, 255.0) as u32;
                        let g = (cast[1] * inv_c).round().clamp(0.0, 255.0) as u32;
                        let b = (cast[2] * inv_c).round().clamp(0.0, 255.0) as u32;
                        (r << 16 | g << 8 | b, (cover * 255.0).round() as u32)
                    }
                };
            }
            if let Some(over) = shown {
                let mut cov = over >> 24;
                if has_window && !(win_safe_y || (xf - box_cx).abs() <= corner_safe_w) {
                    let inside = round_box(xf - box_cx, yf - box_cy, half_w, half_h, corner);
                    cov = (cov as f32 * (0.5 - inside).clamp(0.0, 1.0)) as u32;
                }
                if cov == 255 {
                    color = over & 0xFF_FFFF;
                    opaque = 255;
                } else if cov > 0 {
                    color = mix(color, over & 0xFF_FFFF, cov + (cov >> 7));
                    opaque = opaque + (255 - opaque) * cov / 255;
                }
            }
            if outer > 0.0 && !(out_safe_y || (xf - outer_hw).abs() <= outer_safe_w) {
                let away = round_box(xf - outer_hw, yf - outer_hh, outer_hw, outer_hh, outer);
                opaque = (opaque as f32 * (0.5 - away).clamp(0.0, 1.0)) as u32;
            }
            pixel.write(opaque << 24 | color);
        }
    });
    // SAFETY: every element of `spare_capacity_mut()[..len]` was initialized above.
    unsafe { out.set_len(len); }
    (wide, high, out)
}

/// A photograph from a file: a PNG, a JPEG, a WebP, an AVIF or a JPEG XL.
pub fn open(bytes: &[u8]) -> Option<Photo> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let mut data = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut data).ok()?;
        // Made pixels of a row at a time on every core: a whole screen of
        // them, which a Wayland desktop hands over as a PNG, is a long
        // while on one.
        use rayon::prelude::*;
        let (each, wide) = (info.color_type.samples(), info.width as usize);
        let mut pixels = vec![0u32; wide * info.height as usize];
        if wide > 0 {
            let src = &data[..info.buffer_size()];
            match each {
                1 => pixels.par_chunks_mut(wide).zip(src.par_chunks(wide)).for_each(|(row, from)| {
                    for (pixel, &g) in row.iter_mut().zip(from) {
                        *pixel = u32::from(g) * 0x010101;
                    }
                }),
                2 => pixels.par_chunks_mut(wide).zip(src.par_chunks(wide * 2)).for_each(|(row, from)| {
                    for (pixel, s) in row.iter_mut().zip(from.chunks_exact(2)) {
                        *pixel = u32::from(s[0]) * 0x010101;
                    }
                }),
                3 => pixels.par_chunks_mut(wide).zip(src.par_chunks(wide * 3)).for_each(|(row, from)| {
                    for (pixel, s) in row.iter_mut().zip(from.chunks_exact(3)) {
                        *pixel = u32::from(s[0]) << 16 | u32::from(s[1]) << 8 | u32::from(s[2]);
                    }
                }),
                4 => pixels.par_chunks_mut(wide).zip(src.par_chunks(wide * 4)).for_each(|(row, from)| {
                    for (pixel, s) in row.iter_mut().zip(from.chunks_exact(4)) {
                        *pixel = u32::from(s[0]) << 16 | u32::from(s[1]) << 8 | u32::from(s[2]);
                    }
                }),
                _ => pixels.par_chunks_mut(wide).zip(src.par_chunks(wide * each)).for_each(|(row, from)| {
                    for (pixel, s) in row.iter_mut().zip(from.chunks_exact(each)) {
                        *pixel = u32::from(s[0]) << 16 | u32::from(s[1]) << 8 | u32::from(s[2]);
                    }
                }),
            }
        }
        return Some(Photo { width: info.width as i32, height: info.height as i32, pixels });
    }
    // The rest, a JPEG, a WebP, an AVIF or a JPEG XL, read as `convert`
    // reads them.
    let picture = crate::convert::decode(bytes)?;
    Some(Photo { width: picture.width, height: picture.height, pixels: picture.pixels.iter().map(|pixel| pixel & 0xFF_FFFF).collect() })
}

/// A photograph nobody chose: a different one each time, of about a
/// size, from Lorem Picsum, which hands them out without being asked
/// who is asking. Fetched by `curl`, which is nearly everywhere, where
/// a program that spoke to the network itself would be several times
/// the size of this one. Nothing, where there is no network or no curl.
pub fn random(width: i32, height: i32) -> Option<Photo> {
    // Asked for with the time in it, so that nothing between here and
    // there takes it for the one it handed over last.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis());
    let from = format!("https://picsum.photos/{}/{}.jpg?random={now}", width.clamp(64, 2560), height.clamp(64, 2560));
    let fetched = Command::new("curl").args(["-sL", "--max-time", "12", &from]).output().ok()?;
    if !fetched.status.success() {
        return None;
    }
    open(&fetched.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_has_its_bar_over_the_picture_light_or_dark_by_the_picture() {
        let (width, height) = (300, 200);
        let light = vec![0xFFF0F0F0u32; (width * height) as usize];
        let frame = Frame { pad: (40, 50), window: Window::Browser, ..Frame::default() };
        let (wide, high, out) = set(frame, &light, width, height, 0, 1.0, None, "", None);
        // A browser's bar is 56 high, and makes room for itself over the
        // room asked for.
        assert_eq!((wide, high), (width + 80, height + 2 * 68));
        // The bar is right over the picture: its ground, its lights at
        // the left, and the row of the address under its tab.
        let at = |x: i32, y: i32| out[(y * wide + x) as usize] & 0xFF_FFFF;
        assert_eq!(at(40 + 200, 12 + 3), 0xDEE1E6);
        assert_eq!(at(40 + 14, 12 + 14), 0xFF5F57);
        assert_eq!(at(40 + 200, 12 + 30), 0xFFFFFF);
        assert_eq!(out[(5 * wide + 10) as usize] >> 24, 0, "nothing behind it but the window");
        // Over a dark picture, a dark bar; and a terminal is dark anyway.
        let dark = vec![0xFF101010u32; (width * height) as usize];
        let (_, _, out) = set(frame, &dark, width, height, 0, 1.0, None, "", None);
        assert_eq!(out[((12 + 3) * wide + 240) as usize] & 0xFF_FFFF, 0x202124);
        let terminal = Frame { window: Window::Terminal, ..frame };
        let (wide_t, _, out) = set(terminal, &light, width, height, 0, 1.0, None, "", None);
        assert_eq!(out[((50 - 12) * wide_t + 240) as usize] & 0xFF_FFFF, 0x2D2D2D);
        // Said to be light, a window is light over a dark picture.
        let (_, _, out) = set(Frame { theme: crate::chrome::Theme::Light, ..frame }, &dark, width, height, 0, 1.0, None, "", None);
        assert_eq!(out[((12 + 3) * wide + 240) as usize] & 0xFF_FFFF, 0xDEE1E6);
        // With no room asked for, the bar makes its own.
        assert!(Frame { window: Window::Mac, ..Frame::default() }.room(1.0).1 >= 28);
        // What the window is called, in the middle of a Mac window's bar,
        // in ink on its ground, the bar still wholly opaque.
        let mac = Frame { window: Window::Mac, ..frame };
        let bar = |out: &[u32], wide: i32| (130..170).flat_map(|x| (26..46).map(move |y| (x, y))).filter(|&(x, y)| out[(y * wide + 40 + x) as usize] & 0xFF_FFFF != 0xECECEE).count();
        let (wide, _, out) = set(mac, &light, width, height, 0, 1.0, None, "", None);
        assert_eq!(bar(&out, wide), 0);
        let (wide, _, out) = set(mac, &light, width, height, 0, 1.0, None, "Notes", Some(&mut crate::text::Text::load()));
        assert!(bar(&out, wide) > 20 && out[(36 * wide + 190) as usize] >> 24 == 255);
    }

    #[test]
    fn a_plain_frame_is_the_picture_and_a_backdrop_is_all_round_it() {
        let picture = vec![0xFF11_2233u32; 4 * 2];
        let (wide, high, plain) = set(Frame::default(), &picture, 4, 2, 0, 1.0, None, "", None);
        assert_eq!((wide, high, plain[0]), (4, 2, 0xFF11_2233));
        assert!(Frame::default().is_plain());

        let slate = named("slate").unwrap();
        let frame = Frame { backdrop: Backdrop::Gradient(slate), pad: (PADS[1], PADS[1]), radius: 0, shadow: Shadow::NONE, window: Window::None, theme: crate::chrome::Theme::Auto };
        let (wide, high, framed) = set(frame, &picture, 4, 2, 0, 1.0, None, "", None);
        assert_eq!((wide, high), (4 + 64, 2 + 64));
        // Opaque everywhere; the picture in the middle of it, and at
        // the two far corners the two colors, near enough.
        assert!(framed.iter().all(|pixel| pixel >> 24 == 255));
        assert_eq!(framed[(32 * wide + 32) as usize], 0xFF11_2233);
        let near = |pixel: u32, color: u32| (0..3).all(|channel| ((pixel >> (channel * 8) & 0xFF) as i32 - (color >> (channel * 8) & 0xFF) as i32).abs() < 8);
        assert!(near(framed[0], 0x334155) && near(framed[framed.len() - 1], 0x0F172A));
        // Every backdrop is called something no other is, and is a
        // color everywhere; a mesh is its patches' colors near them.
        for (which, (name, _)) in BACKDROPS.iter().enumerate() {
            assert_eq!(named(&name.to_uppercase()), Some(which));
        }
        assert!(FIRST.iter().all(|name| named(name).is_some()));
        assert!(near(shade(named("aurora").unwrap(), 0.15, 0.2, 0.5), 0x3B82F6));
        assert_eq!(shade(named("ink").unwrap(), 0.3, 0.7, 0.9), 0x0B0B0F);
    }

    #[test]
    fn a_shadow_makes_its_own_room_and_is_darkest_under_the_picture() {
        let mut picture = vec![0x00FF_FFFFu32; 200 * 100];
        crate::canvas::round_alpha(&mut picture, 200, 8);
        // Tailwind's 2xl: 25 down, 50 blurred, 12 drawn in all round,
        // so that beside the picture it is all but gone, and under it
        // reaches 25 - 12 + 75 out.
        let frame = Frame { backdrop: Backdrop::None, pad: (0, 0), radius: 0, shadow: Shadow::named("2xl").unwrap(), window: Window::None, theme: crate::chrome::Theme::Auto };
        let (wide, high, framed) = set(frame, &picture, 200, 100, 8, 1.0, None, "", None);
        let room = frame.room(1.0);
        assert_eq!((room, wide, high), ((63, 88), 200 + 2 * 63, 100 + 2 * 88));
        let alpha = |x: i32, y: i32| framed[(y * wide + x) as usize] >> 24;
        // Nothing at the far corner; something just under the bottom
        // edge, more than at the same distance above the top one, and
        // no more than a quarter of the way to black; and the picture
        // itself whole.
        let (under, over) = (alpha(wide / 2, room.1 + 100 + 6), alpha(wide / 2, room.1 - 6));
        assert_eq!(alpha(0, 0), 0);
        assert!(under > over && under > 20 && under <= 64, "{under} {over}");
        assert_eq!(framed[((room.1 + 50) * wide + room.0 + 100) as usize], 0xFFFF_FFFF);
        // Rounded corners of the picture are still see-through to the
        // shadow, not to nothing; and on a backdrop it darkens it.
        assert!(alpha(room.0, room.1 + 99) > 0 && alpha(room.0, room.1 + 99) < 255);
        let on = Frame { backdrop: Backdrop::Gradient(named("white").unwrap()), ..frame };
        let (wide, _, framed) = set(on, &picture, 200, 100, 8, 1.0, None, "", None);
        let pixel = framed[((room.1 + 100 + 6) * wide + wide / 2) as usize];
        assert!(pixel >> 24 == 255 && pixel & 0xFF < 0xF8 && framed[0] & 0xFF_FFFF == 0xFF_FFFF);
    }

    #[test]
    fn a_shadow_is_one_of_tailwinds_by_its_name_or_as_css_says_it() {
        let lg = Shadow::named("lg").unwrap();
        assert_eq!((lg.count, lg.name(), Shadow::named("shadow-LG"), Shadow::named("huge")), (2, Some("lg"), Some(lg), None));
        // Said as CSS, it is what Tailwind's is, with commas inside its
        // colors and without.
        assert_eq!(Shadow::parse("0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgba(0, 0, 0, 0.1)").unwrap(), lg);
        assert_eq!(Shadow::parse(&lg.css()).unwrap(), lg);
        let colored = Shadow::parse("2px -4px 0.5rem #3E63DD80").unwrap();
        assert_eq!(colored.layers(), [Layer { x: 2, y: -4, blur: 8, spread: 0, color: 0x803E63DD }]);
        assert_eq!(Shadow::parse("0 0 12px white").unwrap().layers()[0].color, 0xFFFF_FFFF);
        assert_eq!(Shadow::parse("none").unwrap(), Shadow::NONE);
        for wrong in ["5px", "0 0 12px inset", "0 0 -3px black", "1 2 3 4 5", "0 0 1px blue", "a, b, c, d, e"] {
            assert!(Shadow::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_png_is_read_as_a_photograph() {
        let png = crate::output::encode(2, 1, &[0xFF0000, 0x0000FF], false).unwrap();
        let photo = open(&png).unwrap();
        assert_eq!((photo.width, photo.height, photo.pixels), (2, 1, vec![0xFF0000, 0x0000FF]));
        assert!(open(b"not a picture").is_none());
    }

    /// Read a row at a time on every core, as a screen handed over by a
    /// Wayland desktop is: each pixel where it was, with and without a
    /// byte of how opaque.
    #[test]
    fn a_screen_sized_png_comes_back_pixel_for_pixel() {
        let (wide, high) = (641, 37);
        let pixels: Vec<u32> = (0..wide * high).map(|at| (at as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        for alpha in [false, true] {
            let png = crate::output::encode(wide, high, &pixels.iter().map(|pixel| pixel | 0xFF00_0000).collect::<Vec<u32>>(), alpha).unwrap();
            let photo = open(&png).unwrap();
            assert_eq!((photo.width, photo.height), (wide as i32, high as i32));
            assert!(photo.pixels == pixels, "with alpha {alpha}, the pixels came back changed");
        }
    }
}
