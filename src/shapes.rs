//! What is drawn on a screenshot: arrows, boxes, text and the rest. Each
//! is a few points and a color; its outline is worked out once, as how
//! much of every pixel it covers, and laid down from that whenever the
//! picture is redrawn.

use std::cell::RefCell;
use std::rc::Rc;

use rayon::prelude::*;

use crate::canvas::{Canvas, Mask, Rect};
use crate::text::{Look, Text};

thread_local! {
    /// What a shape being drawn can be seen in, which what it covers is
    /// worked out no further than: a shape on the canvas zoomed far in is
    /// many thousands of pixels across, a little of it in the window.
    static SEEN: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
}

/// A rectangle a mask is worked out over, kept to what can be seen while
/// a shape is drawn; and whether it was cut, which leaves it not to be
/// kept for another drawing that may see more.
fn seen_part(bounds: Rect) -> (Rect, bool) {
    match SEEN.with(std::cell::Cell::get) {
        Some(seen) if bounds.intersect(seen) != bounds => (bounds.intersect(seen), true),
        _ => (bounds, false),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Arrow,
    Line,
    Rect,
    Ellipse,
    Pen,
    Marker,
    Text,
    Counter,
    Blur,
    /// A rectangle left as it is while everything round it is darkened.
    Spotlight,
    /// A word or two on a pill of color: "Bug", "Fixed", "Before".
    Badge,
    /// A part of the picture shown again, larger, beside itself.
    Zoom,
}

/// How much of its brightness what is outside every spotlight keeps,
/// out of 256.
const SPOTLIGHT_KEEPS: u32 = 96;

/// Draws shapes on a picture, the first under the last, within an area
/// of it. The spotlights come before all the rest, whatever their place
/// among them: they darken the picture, and not what is drawn on it,
/// which is as often as not an arrow to what the spotlight is on.
pub fn paint(shapes: &[Shape], canvas: &mut Canvas, text: &mut Text, area: Rect) {
    let lit: Vec<(Rect, i32)> = shapes.iter().filter(|shape| shape.tool == Tool::Spotlight).map(|shape| (shape.frame_rect(), shape.radius.round() as i32)).collect();
    canvas.set_clip(area);
    if !lit.is_empty() {
        canvas.spotlight(area, &lit, SPOTLIGHT_KEEPS);
    }
    for shape in shapes {
        shape.draw(canvas, text);
    }
    canvas.reset_clip();
}

pub type Point = (f32, f32);

/// How opaque a marker's stroke is, out of 256: what is under it is
/// still to be read.
const MARKER_OPACITY: u32 = 104;
/// How strongly a board's highlighter is laid down, out of 256: over light
/// paper, deepening it; over dark, over it.
const HIGHLIGHTER_OPACITY: u32 = 230;
const HIGHLIGHTER_DARK: u32 = 96;
/// How near a click has to come to a shape to be on it, in pixels.
const REACH: i32 = 4;

#[derive(Clone)]
pub struct Shape {
    pub tool: Tool,
    pub color: u32,
    /// The width of its line; for a mosaic, what sets the size of its squares.
    pub stroke: f32,
    pub filled: bool,
    /// The radius of a rectangle's corners.
    pub radius: f32,
    /// The radius of each of its corners, when they are not all the same:
    /// top left, top right, bottom right and bottom left, as Figma has
    /// them. None when every corner is `radius`.
    pub corners: Option<[f32; 4]>,
    /// What a box or an oval is filled with, when it is filled with more
    /// than one color: a gradient from its `fill` to another. None for its
    /// `fill` alone.
    pub gradient: Option<Gradient>,
    /// Two for most: where the drag began and where it is. A pen stroke
    /// has as many as the pointer made; text has the top-left of its
    /// first line; a counter its middle and where it points.
    pub points: Vec<Point>,
    pub text: String,
    pub font_px: u32,
    /// On a board, the size its words are meant to be, which they are drawn
    /// smaller than to keep inside its box where they would not fit; none,
    /// where the user set the size of them, which the box grows to hold.
    pub nominal: u32,
    /// The color its words are drawn in, where a look sets one rather than
    /// as its line has them: none, as its line. Not kept in the file.
    pub words: u32,
    /// Whether a box is drawn as a section, as the Diagram look draws one
    /// holding others: white, a faint edge, its name a tag over its top
    /// left. Not kept in the file.
    pub section: bool,
    /// Which of the faces its text is in, counted from 0.
    pub face: usize,
    /// Whether a line has an arrow's head at its first end and at its
    /// last: an arrow is a line with one at its last.
    pub heads: [bool; 2],
    /// What the head at each end is, where there is one: one of the
    /// `HEADS`, counted from 0.
    pub ends: [u8; 2],
    /// Whether a line or an arrow is drawn in dashes; in dots; with an
    /// edge of white all round it, to show on a busy picture; and going
    /// across and then down, round a corner, rather than straight.
    pub dashed: bool,
    pub dotted: bool,
    pub halo: bool,
    pub elbow: bool,
    /// Whether a box, an oval, a line or an arrow is drawn by hand: a
    /// little uneven, in one stroke that breathes.
    pub sketch: bool,
    /// What a rectangle or an oval is filled with, when it is `filled`;
    /// its `color` is then that of its border, if it has one.
    pub fill: u32,
    /// Whether its fill is crossed by fine lines on a slant in its line's
    /// color, as a sketch marks a part planned or outside.
    pub hatch: bool,
    /// What a hatched fill is crossed by: lines on a slant, those and the
    /// other slant as well, or dots; one of the `PATTERN_` numbers.
    pub pattern: u8,
    /// How much a line drawn by hand wanders: nearly straight, as a hand
    /// does, or loosely and gone over twice; one of the `ROUGH_` numbers.
    pub rough: u8,
    /// Whether a marker is drawn as a board's highlighter: smooth, and
    /// laid over what it crosses as ink is, deepening it rather than
    /// covering it, so that words under it still read. Given it as it is
    /// drawn, never kept.
    pub highlighter: bool,
    /// Where an arrow round corners was pulled to go by its middle: the
    /// stretch between its turns slid there, within the room it has,
    /// rather than half way; none, half way.
    pub step: Option<Point>,
    /// Whether a rectangle or an oval has a border. One that has none is
    /// filled, or there would be nothing of it.
    pub border: bool,
    /// How opaque it is, out of 256; and how opaque the fill of a box or
    /// an oval is besides, for one seen through with its border solid.
    pub opacity: u32,
    pub fill_opacity: u32,
    /// How its text is set, as some of `BOLD`, `ITALIC`, `HIGHLIGHT`
    /// and `BULLETS` together.
    pub style: u8,
    pub number: u32,
    /// How far it is turned about its middle, clockwise, in radians:
    /// boxes, ovals, text and badges. Lines and strokes are turned by
    /// their points instead.
    pub angle: f32,
    /// What it is called among the shapes it is with, for an arrow to
    /// be stuck to it by, which stays when it moves and when the rest
    /// are put in another order.
    pub id: u32,
    /// What each end of a line or an arrow is stuck to, by its `id`, and
    /// where on it: across it and down it unturned, from -1 to 1; or at
    /// `WHOLE`, stuck to it as a whole, stopping at its edge on the way
    /// to the other end.
    pub stuck: [Option<(u32, f32, f32)>; 2],
    /// How the lines of text are set: from the left, in the middle, or to
    /// the right; 0, 1 or 2.
    pub align: u8,
    /// Where the border of a box or an oval lies on its edge: across the
    /// middle of it, inside it, or outside it; `CENTER`, `INSIDE` or
    /// `OUTSIDE`.
    pub edge: u8,
    /// The shadow it casts, if it casts one, in pixels of what it is on:
    /// how far across and down, how soft, how much larger, and its color
    /// with how opaque it is.
    pub shadow: Option<crate::frame::Layer>,
    /// Whether its text is being typed into, which shows the hashes a
    /// heading begins with; not kept in its file.
    pub editing: bool,
    /// What a box is drawn as on a board: a box, a diamond, a database, a
    /// person, a cloud, or a sticky note, which is drawn as a box; one of
    /// the `FORM_` numbers.
    pub form: u8,
    /// Whether the words of a box sit at its top left as a title, over
    /// what is put in it, rather than in its middle.
    pub titled: bool,
    /// Whether its words are a title always, as a lane's or a group's
    /// are, whether or not anything is in it yet.
    pub heading: bool,
    /// How a box lays out what is put in it: where it is put, in a row
    /// left to right, or as a tree top down; 0, 1 or 2.
    pub region: u8,
    /// A dot at a box's corner saying how it is: none, red, amber or green.
    pub status: u8,
    /// How many votes a sticky note has, each a dot along its top.
    pub votes: u8,
    /// The stamps a box has been given, each one of `STAMPS` by where it
    /// is among them, in the order they were put on: round badges side by
    /// side at its top right.
    pub stamps: Vec<u8>,
    /// Whether an arrow goes from the nearest side of what it is stuck to
    /// to the nearest side of the other, curving into it, as a board's do.
    pub routed: bool,
    /// The size a box was drawn at, which its words grow it from and it
    /// goes back to as they shrink; nothing for none.
    pub base: (f32, f32),
    /// How a board draws it, not kept with it but given it as it is drawn:
    /// by hand with rounded corners and looser lines; and the paper under
    /// its words, none for a light board's.
    pub rounded: bool,
    pub paper: u32,
    /// How many times its size it is being drawn at, for what is drawn by
    /// hand: its wobble is worked out at its own size and made larger with
    /// it, so that zoomed in it is the same drawing, not a coarser one.
    /// Never kept in a file.
    pub scale: f32,
    /// Where it links to, followed with Ctrl and a click: a web address;
    /// `#` and what another layer of the board is called; or `frame:` and
    /// a frame's name. Nothing for none.
    pub link: String,
    mask: RefCell<Option<Rc<Mask>>>,
    /// The same of what is inside the border of a rectangle or an oval
    /// that has both, which is drawn in its fill.
    inside: RefCell<Option<Rc<Mask>>>,
}

/// The ways text can be set, any of them together: heavier, slanted,
/// on a wash of yellow as if gone over with a marker, and each line
/// after a dot.
pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const HIGHLIGHT: u8 = 4;
pub const BULLETS: u8 = 8;
/// Lines under the words, lines through them, and the words in capitals.
pub const UNDERLINE: u8 = 32;
pub const STRIKE: u8 = 64;
pub const UPPER: u8 = 128;

/// How much larger than the rest of the text a line is that begins with
/// one, two or three hashes and a space: a heading, of the first, second
/// or third level.
pub const HEADINGS: [f32; 3] = [2.0, 1.5, 1.25];

/// A line of text as it is shown: its words, at what size, how far down
/// from the top of the text, how wide, and whether it is a heading.
pub struct TextLine {
    pub shown: String,
    pub px: u32,
    pub top: i32,
    pub width: i32,
    pub heading: bool,
}

/// What level of heading a line is, from the hashes it begins with, and
/// the rest of it after them.
pub fn heading_of(line: &str) -> Option<(usize, &str)> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if !(1..=3).contains(&hashes) {
        return None;
    }
    line[hashes..].strip_prefix(' ').map(|rest| (hashes, rest))
}

/// Where a border lies on the edge of a box or an oval.
pub const CENTER: u8 = 0;
pub const INSIDE: u8 = 1;
pub const OUTSIDE: u8 = 2;

/// A shadow as a word of a file: its numbers with colons between, or a
/// dash for none.
fn shadow_word(shadow: Option<crate::frame::Layer>) -> String {
    shadow.map_or("-".to_owned(), |drop| format!("{}:{}:{}:{}:{:08X}", drop.x, drop.y, drop.blur, drop.spread, drop.color))
}

fn shadow_read(word: &str) -> Option<crate::frame::Layer> {
    let parts: Vec<&str> = word.split(':').collect();
    let [x, y, blur, spread, color] = parts[..] else { return None };
    Some(crate::frame::Layer { x: x.parse().ok()?, y: y.parse().ok()?, blur: blur.parse::<i16>().ok()?.max(0), spread: spread.parse().ok()?, color: u32::from_str_radix(color, 16).ok()? })
}
/// The radius of each corner as a word of a file: the four with colons
/// between, or a dash when they are all the one radius.
pub fn corners_word(corners: Option<[f32; 4]>) -> String {
    corners.map_or("-".to_owned(), |[a, b, c, d]| format!("{a}:{b}:{c}:{d}"))
}

pub fn corners_read(word: &str) -> Option<[f32; 4]> {
    let parts: Vec<f32> = word.split(':').map(|part| part.parse::<f32>().ok().filter(|radius| radius.is_finite())).collect::<Option<_>>()?;
    let [a, b, c, d] = parts[..] else { return None };
    Some([a, b, c, d].map(|radius| radius.max(0.0)))
}

/// A box's stamps as a word of a file: the number of each, in the order
/// they were put on, or a dash for none.
fn stamps_word(stamps: &[u8]) -> String {
    match stamps.is_empty() {
        true => "-".to_owned(),
        false => stamps.iter().map(|&kind| char::from(b'0' + kind)).collect(),
    }
}

fn stamps_read(word: &str) -> Vec<u8> {
    let mut stamps: Vec<u8> = Vec::new();
    for kind in word.bytes().filter(|digit| digit.is_ascii_digit()).map(|digit| digit - b'0').filter(|&kind| usize::from(kind) < STAMPS.len()) {
        if !stamps.contains(&kind) {
            stamps.push(kind);
        }
    }
    stamps
}

/// A fill of more than one color, as Figma's are: from a shape's `fill` to
/// `to`, straight across it the way `angle` says in degrees, as CSS's
/// linear-gradient goes (0 up, 90 to the right); or `radial`, out from its
/// middle to its edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gradient {
    pub to: u32,
    pub angle: f32,
    pub radial: bool,
}

/// A gradient as a word of a file: its color, its angle, and l or r for
/// straight or round; or a dash for none.
pub fn gradient_word(gradient: Option<Gradient>) -> String {
    gradient.map_or("-".to_owned(), |gradient| format!("{:06X}:{}:{}", gradient.to, gradient.angle, if gradient.radial { "r" } else { "l" }))
}

pub fn gradient_read(word: &str) -> Option<Gradient> {
    let parts: Vec<&str> = word.split(':').collect();
    let [to, angle, kind] = parts[..] else { return None };
    let angle = angle.parse::<f32>().ok().filter(|angle| angle.is_finite())?;
    Some(Gradient { to: u32::from_str_radix(to, 16).ok()? & 0xFF_FFFF, angle, radial: kind == "r" })
}

/// A color part of the way from one to another, 0 to 1.
pub fn between(from: u32, to: u32, along: f32) -> u32 {
    let along = along.clamp(0.0, 1.0);
    let part = |shift: u32| {
        let (a, b) = ((from >> shift & 0xFF) as f32, (to >> shift & 0xFF) as f32);
        ((a + (b - a) * along).round() as u32).min(255) << shift
    };
    part(16) | part(8) | part(0)
}

/// Fast Euclidean distance `(x*x + y*y).sqrt()` for pixel-space coordinates,
/// avoiding the libm `hypotf` call so LLVM can emit `sqrtss`/`vsqrtps`.
#[inline(always)]
fn hypot_fast(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// How far along a gradient a point is, from 0 to 1, in a box `w` by `h`
/// with the point counted from its middle: straight across at `angle`
/// degrees as CSS has it, the line long enough to reach its corners; or
/// round, out from the middle to the edge of the oval it holds.
#[allow(dead_code)]
pub fn along_gradient(x: f32, y: f32, w: f32, h: f32, angle: f32, radial: bool) -> f32 {
    if radial {
        return hypot_fast(x / (w / 2.0).max(0.5), y / (h / 2.0).max(0.5));
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let length = (w * sin).abs() + (h * cos).abs();
    (x * sin - y * cos) / length.max(1.0) + 0.5
}

/// The radius of the corner of a box nearest a point, counted from its
/// middle: of the four, top left, top right, bottom right, bottom left.
pub fn corner_of(x: f32, y: f32, radii: [f32; 4]) -> f32 {
    match (x >= 0.0, y >= 0.0) {
        (true, false) => radii[1],
        (true, true) => radii[2],
        (false, true) => radii[3],
        (false, false) => radii[0],
    }
}

/// On a patch of its own color, its letters in whichever of white and
/// black reads on that.
pub const BOXED: u8 = 16;

/// What a box can be drawn as on a board.
pub const FORM_BOX: u8 = 0;
pub const FORM_DIAMOND: u8 = 1;
pub const FORM_CYLINDER: u8 = 2;
pub const FORM_PERSON: u8 = 3;
pub const FORM_CLOUD: u8 = 4;
pub const FORM_STICKY: u8 = 5;
/// And what a diagram's boxes are drawn as besides: a stick figure, its
/// words under it; a box with round ends; one with a line down inside
/// either end; a hexagon; a box leaning right and leaning left; a box
/// wider at the bottom and wider at the top; a flag, its left end cut in
/// to a point; two rings, one in the other; a table, its rows in
/// compartments between rules and its columns lined up; a slice of a
/// pie, from and to the angles its corners say; and a face, as happy as
/// its votes say.
pub const FORM_STICK: u8 = 6;
pub const FORM_STADIUM: u8 = 7;
pub const FORM_SUBROUTINE: u8 = 8;
pub const FORM_HEXAGON: u8 = 9;
pub const FORM_LEAN_RIGHT: u8 = 10;
pub const FORM_LEAN_LEFT: u8 = 11;
pub const FORM_TRAPEZOID: u8 = 12;
pub const FORM_TRAPEZOID_DOWN: u8 = 13;
pub const FORM_FLAG: u8 = 14;
pub const FORM_DOUBLE: u8 = 15;
pub const FORM_TABLE: u8 = 16;
pub const FORM_WEDGE: u8 = 17;
pub const FORM_FACE: u8 = 18;
/// And what a board's box holds besides words: a table of cells typed
/// into, its rows on lines of its words and its cells parted by tabs; and
/// a block of code, its first line the name of its file and the rest its
/// lines, in a monospaced face, colored by what each word is.
pub const FORM_GRID: u8 = 19;
pub const FORM_CODE: u8 = 20;
const FORM_LAST: u8 = FORM_CODE;

mod blocks;
mod elbows;
mod forms;
pub use blocks::{code_parts, draw_stamp, looks_like_code, looks_tabular, tabular_rows, MONO, STAMPS};
#[cfg(test)]
pub use blocks::code_runs;
pub use forms::PAPER;

/// The heads a line can have at either end, by what each is called: the
/// usual solid one, two strokes, an outline, a dot, a ring, a diamond
/// and a bar across, which says where a measure stops.
pub const HEADS: [&str; 7] = ["Filled", "Open", "Hollow", "Dot", "Ring", "Diamond", "Bar"];
pub const FILLED_HEAD: u8 = 0;
pub const OPEN_HEAD: u8 = 1;
pub const HOLLOW_HEAD: u8 = 2;
pub const DOT_HEAD: u8 = 3;
pub const RING_HEAD: u8 = 4;
pub const DIAMOND_HEAD: u8 = 5;
pub const BAR_HEAD: u8 = 6;
/// And the heads a diagram's lines end in, which are not offered in a
/// menu: a cross; a hollow diamond; and the crow's feet of a database's
/// relations, saying one, none or one, one or more, and none or more.
pub const CROSS_HEAD: u8 = 7;
pub const HOLLOW_DIAMOND_HEAD: u8 = 8;
pub const ONE_HEAD: u8 = 9;
pub const ZERO_ONE_HEAD: u8 = 10;
pub const ONE_MANY_HEAD: u8 = 11;
pub const ZERO_MANY_HEAD: u8 = 12;
const HEAD_KINDS: u8 = 13;

/// What a hatched fill is crossed by: fine lines up to the right, those
/// crossed by lines down to the right, or dots in rows.
pub const PATTERN_LINES: u8 = 0;
pub const PATTERN_CROSS: u8 = 1;
pub const PATTERN_DOTS: u8 = 2;

/// How loosely a line is drawn by hand: nearly straight; as it always
/// was; or loosely and gone over a second time, as a cartoonist does.
pub const ROUGH_NEAT: u8 = 0;
pub const ROUGH_NORMAL: u8 = 1;
pub const ROUGH_LOOSE: u8 = 2;

/// What a highlight is the color of, and how opaque out of 256.
const HIGHLIGHT_COLOR: (u32, u32) = (0xFFE629, 150);

/// How many times larger a zoom shows what it is of.
const ZOOM: i32 = 2;

/// A tool by the name it is kept under, or the move tool's own.
pub fn tool_named(name: &str) -> Option<Tool> {
    match name.to_ascii_lowercase().as_str() {
        "move" | "select" => Some(Tool::Select),
        "rectangle" => Some(Tool::Rect),
        "ellipse" => Some(Tool::Ellipse),
        name => TOOL_NAMES.iter().find(|(_, known)| *known == name).map(|(tool, _)| *tool),
    }
}

/// The names the tools are kept under, in a file of shapes.
const TOOL_NAMES: [(Tool, &str); 12] = [
    (Tool::Arrow, "arrow"),
    (Tool::Line, "line"),
    (Tool::Rect, "rect"),
    (Tool::Ellipse, "oval"),
    (Tool::Pen, "pen"),
    (Tool::Marker, "marker"),
    (Tool::Text, "text"),
    (Tool::Counter, "counter"),
    (Tool::Blur, "blur"),
    (Tool::Spotlight, "spotlight"),
    (Tool::Badge, "badge"),
    (Tool::Zoom, "zoom"),
];

impl Shape {
    pub fn new(tool: Tool, color: u32, stroke: f32, at: Point) -> Shape {
        let points = match tool {
            Tool::Pen | Tool::Marker | Tool::Text | Tool::Badge => vec![at],
            Tool::Zoom => vec![at, at, at, at],
            _ => vec![at, at],
        };
        Shape { tool, color, stroke, filled: false, radius: 0.0, corners: None, gradient: None, points, text: String::new(), font_px: 16, nominal: 0, words: 0, section: false, face: 0, heads: [false, tool == Tool::Arrow], ends: [FILLED_HEAD; 2], dashed: false, dotted: false, halo: false, elbow: false, sketch: false, fill: 0xFFFFFF, hatch: false, pattern: PATTERN_LINES, rough: ROUGH_NORMAL, highlighter: false, link: String::new(), stamps: Vec::new(), step: None, border: true, opacity: 256, fill_opacity: 256, style: 0, number: 0, angle: 0.0, id: fresh_id(), stuck: [None; 2], align: 0, edge: CENTER, shadow: None, editing: false, form: FORM_BOX, titled: false, heading: false, region: 0, status: 0, votes: 0, routed: false, base: (0.0, 0.0), rounded: false, paper: 0, scale: 1.0, mask: RefCell::new(None), inside: RefCell::new(None) }
    }

    /// The shape as a line of a file, to be read back by `read`: its
    /// fields with tabs between, its points last but for its text.
    pub fn write(&self) -> String {
        let name = TOOL_NAMES.iter().find(|(tool, _)| *tool == self.tool).map_or("", |(_, name)| name);
        let points: Vec<String> = self.points.iter().map(|point| format!("{},{}", point.0, point.1)).collect();
        // Its new lines and tabs said in two letters each, as the tabs of
        // a table's cells are what part them.
        let text = self.text.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
        format!(
            "{name}\t{:06X}\t{}\t{}\t{}\t{}\t{}\t{}{}\t{}\t{:06X}\t{}\t{}\t{text}",
            self.color,
            self.stroke,
            u8::from(self.filled),
            self.radius,
            self.font_px,
            self.face,
            u8::from(self.heads[0]),
            u8::from(self.heads[1]),
            format_args!(
                "{},{},{},{},{},{}{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}:{},{},{},{},{},{},{},{},{},{},{}",
                u8::from(self.dashed),
                self.opacity,
                self.style,
                self.angle,
                u8::from(self.border),
                char::from_digit(u32::from(self.ends[0]), 36).unwrap_or('0'),
                char::from_digit(u32::from(self.ends[1]), 36).unwrap_or('0'),
                u8::from(self.dotted),
                u8::from(self.halo),
                u8::from(self.elbow),
                u8::from(self.sketch),
                self.id,
                stuck_word(self.stuck[0]),
                stuck_word(self.stuck[1]),
                self.align,
                self.edge,
                shadow_word(self.shadow),
                corners_word(self.corners),
                gradient_word(self.gradient),
                self.form,
                u8::from(self.titled),
                self.status,
                self.votes,
                u8::from(self.routed),
                self.base.0,
                self.base.1,
                u8::from(self.heading),
                self.region,
                u8::from(self.hatch),
                self.nominal,
                self.step.map_or("-".to_owned(), |(x, y)| format!("{x}:{y}")),
                link_word(&self.link),
                self.pattern,
                self.rough,
                stamps_word(&self.stamps),
                self.fill_opacity
            ),
            self.fill,
            self.number,
            points.join(" ")
        )
    }

    /// A shape from a line `write` made, or nothing from any other.
    pub fn read(line: &str) -> Option<Shape> {
        let fields: Vec<&str> = line.splitn(12, '\t').collect();
        let [name, color, stroke, filled, radius, font_px, face, heads, dashed, fill, number, rest] = fields[..] else { return None };
        let (points, text) = rest.split_once('\t')?;
        let tool = TOOL_NAMES.iter().find(|(_, known)| *known == name)?.0;
        let points: Vec<Point> = points.split(' ').map(|point| point.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))).collect::<Option<_>>()?;
        let needed = Shape::new(tool, 0, 1.0, (0.0, 0.0)).points.len();
        if points.len() < needed || points.iter().any(|point: &Point| !point.0.is_finite() || !point.1.is_finite()) {
            return None;
        }
        let mut shape = Shape::new(tool, u32::from_str_radix(color, 16).ok()?, stroke.parse().ok()?, points[0]);
        shape.points = points;
        (shape.filled, shape.radius, shape.font_px, shape.face) = (filled == "1", radius.parse().ok()?, font_px.parse().ok()?, face.parse::<usize>().ok()?.min(crate::text::FACES.len() - 1));
        // With whether it is dashed go how opaque it is and how its
        // text is set, which a file from before either was has not.
        let mut more = dashed.split(',');
        (shape.heads, shape.dashed) = ([heads.starts_with('1'), heads.ends_with('1')], more.next() == Some("1"));
        shape.opacity = more.next().and_then(|opacity| opacity.parse().ok()).unwrap_or(256).min(256);
        shape.style = more.next().and_then(|style| style.parse().ok()).unwrap_or(0);
        shape.angle = more.next().and_then(|angle| angle.parse().ok()).filter(|angle: &f32| angle.is_finite()).unwrap_or(0.0);
        (shape.fill, shape.number) = (u32::from_str_radix(fill, 16).ok()?, number.parse().ok()?);
        // Whether it has a border, which a file from before borders and
        // fills had their own colors has not: a shape filled then was
        // filled in its one color, and had no border.
        match more.next() {
            Some(border) => shape.border = border == "1",
            None if shape.filled && matches!(tool, Tool::Rect | Tool::Ellipse) => (shape.fill, shape.border) = (shape.color, false),
            None => {}
        }
        // And what each head is, dots, a white edge, an elbow and a
        // hand-drawn look, which a file from before them has not.
        if let Some(ends) = more.next() {
            let mut digits = ends.chars().filter_map(|digit| digit.to_digit(36)).map(|digit| (digit as u8).min(HEAD_KINDS - 1));
            shape.ends = [digits.next().unwrap_or(FILLED_HEAD), digits.next().unwrap_or(FILLED_HEAD)];
        }
        let mut flag = || more.next() == Some("1");
        (shape.dotted, shape.halo, shape.elbow, shape.sketch) = (flag(), flag(), flag(), flag());
        // And what it is called, and what its ends are stuck to, which a
        // file from before arrows stuck has not: such a shape is given a
        // name of its own.
        if let Some(id) = more.next().and_then(|id| id.parse::<u32>().ok()).filter(|&id| id > 0) {
            shape.id = id;
            seen_id(id);
        }
        shape.stuck = [more.next().and_then(stuck_read), more.next().and_then(stuck_read)];
        shape.align = more.next().and_then(|align| align.parse::<u8>().ok()).unwrap_or(0).min(2);
        // And where its border lies and the shadow it casts, which a file
        // from before either has not.
        shape.edge = more.next().and_then(|edge| edge.parse::<u8>().ok()).unwrap_or(CENTER).min(OUTSIDE);
        shape.shadow = more.next().and_then(shadow_read);
        // And the radius of each corner, when they differ, which a file
        // from before has not: all of them are its one radius then.
        shape.corners = more.next().and_then(corners_read);
        // And what it is filled with besides one color, which a file from
        // before has not: it is filled in its one color.
        shape.gradient = more.next().and_then(gradient_read);
        // And what a board's box is drawn as, whether its words are a
        // title, its status, its votes, whether an arrow is routed, and
        // the size it was drawn at, which a file from before boards has
        // none of.
        let mut small = |most: u8| more.next().and_then(|word| word.parse::<u8>().ok()).unwrap_or(0).min(most);
        (shape.form, shape.titled, shape.status, shape.votes, shape.routed) = (small(FORM_LAST), small(1) == 1, small(3), small(255), small(1) == 1);
        shape.base = more.next().and_then(|word| word.split_once(':')).and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))).filter(|(w, h)| w.is_finite() && h.is_finite()).unwrap_or((0.0, 0.0));
        shape.heading = more.next() == Some("1");
        shape.region = more.next().and_then(|word| word.parse::<u8>().ok()).unwrap_or(0).min(15);
        // And whether its fill is hatched, which a file from before has not.
        shape.hatch = more.next() == Some("1");
        // And the size its words are meant to be, fitted to its box, which a
        // file from before has not: they are as large as they are.
        shape.nominal = more.next().and_then(|word| word.parse::<u32>().ok()).unwrap_or(0).min(999);
        // And where an arrow round corners was pulled to go, which a file
        // from before has not.
        shape.step = more.next().and_then(|word| word.split_once(':')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))).filter(|(x, y)| x.is_finite() && y.is_finite());
        // And where it links to, which a file from before has not.
        shape.link = more.next().map(link_read).unwrap_or_default();
        // And what a hatched fill is crossed by and how loosely it is drawn
        // by hand, which a file from before has not: lines, as it always
        // was, as loosely as it always was.
        shape.pattern = more.next().and_then(|word| word.parse::<u8>().ok()).unwrap_or(PATTERN_LINES).min(PATTERN_DOTS);
        shape.rough = more.next().and_then(|word| word.parse::<u8>().ok()).unwrap_or(ROUGH_NORMAL).min(ROUGH_LOOSE);
        // And the stamps it has been given, which a file from before has
        // none of.
        shape.stamps = more.next().map(stamps_read).unwrap_or_default();
        // And how opaque its fill is besides, which a file from before has
        // not: as opaque as the rest of it.
        shape.fill_opacity = more.next().and_then(|opacity| opacity.parse().ok()).unwrap_or(256).min(256);
        // The text has its new lines, its tabs and its backslashes said in
        // two letters each: put back one at a time, in order.
        let mut letters = text.chars();
        while let Some(letter) = letters.next() {
            shape.text.push(match (letter, letter == '\\').1.then(|| letters.next()).flatten() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(other) => other,
                None => letter,
            });
        }
        Some(shape)
    }

    /// How its letters are drawn: heavier, slanted and faint as it is.
    pub fn look(&self) -> Look {
        Look {
            heavy: if self.style & BOLD != 0 { (self.font_px as i32 / 14).max(1) } else { 0 },
            slant: if self.style & ITALIC != 0 { 0.2 } else { 0.0 },
            opacity: self.opacity,
        }
    }

    /// How the letters of a line at a size are drawn: a heading heavy
    /// whether or not the rest is.
    pub fn look_at(&self, px: u32, heading: bool) -> Look {
        Look { heavy: if self.style & BOLD != 0 || heading { (px as i32 / 14).max(1) } else { 0 }, ..self.look() }
    }

    /// The lines of its text as they are shown: a heading larger, its
    /// hashes left out unless it is being typed into; in capitals if it is
    /// set in them; each after its dot, with bullets.
    pub fn text_lines(&self, text: &mut Text) -> Vec<TextLine> {
        let mut lines = Vec::new();
        let mut top = 0;
        for line in self.text.split('\n') {
            let (px, words, heading) = match heading_of(line) {
                Some((level, rest)) => (((self.font_px as f32 * HEADINGS[level - 1]).round() as u32).max(1), if self.editing { line } else { rest }, true),
                None => (self.font_px, line, false),
            };
            let words = if self.style & UPPER != 0 { words.to_uppercase() } else { words.to_owned() };
            let shown = format!("{}{words}", self.lead());
            text.look = self.look_at(px, heading);
            let width = text.width_in(self.face, &shown, px);
            text.look = Look::default();
            lines.push(TextLine { shown, px, top, width, heading });
            top += Text::line_height(px);
        }
        lines
    }

    /// What each line of its text begins with: a dot, with bullets.
    pub fn lead(&self) -> &'static str {
        if self.tool == Tool::Text && self.style & BULLETS != 0 { "\u{2022} " } else { "" }
    }

    /// The rectangle a zoom is of, and the one it shows it in: from its
    /// third point, as many times larger as its fourth is across from
    /// that, and the same shape as what it is of.
    pub fn zoomed(&self) -> (Rect, Rect) {
        let (a, b) = (self.points[0], self.points[1]);
        let of = Rect::new(a.0.min(b.0).round() as i32, a.1.min(b.1).round() as i32, (a.0 - b.0).abs().round() as i32, (a.1 - b.1).abs().round() as i32);
        let times = ((self.points[3].0 - self.points[2].0) / of.w.max(1) as f32).clamp(1.25, 12.0);
        (of, Rect::new(self.points[2].0.round() as i32, self.points[2].1.round() as i32, (of.w as f32 * times).round() as i32, (of.h as f32 * times).round() as i32))
    }

    /// Puts a zoom's larger picture where it usually goes: to the right
    /// of what it is of, a little above the middle of it, and twice
    /// the size.
    pub fn place_zoom(&mut self) {
        let (of, _) = self.zoomed();
        self.points[2] = ((of.right() + of.w / 2 + 24) as f32, (of.y - of.h / 2) as f32);
        self.points[3] = (self.points[2].0 + (of.w * ZOOM) as f32, self.points[2].1 + (of.h * ZOOM) as f32);
    }

    /// Where a zoom's two handles are: in the middle of its larger
    /// picture, which moves it, and on its rim, down and to the right,
    /// which says how many times larger: on the ring of a round one, at
    /// the corner of a square one.
    pub fn zoom_handles(&self) -> [(i32, i32); 2] {
        let (_, shown) = self.zoomed();
        let middle = shown.center();
        let out = if self.filled { 0.5 } else { std::f32::consts::FRAC_1_SQRT_2 / 2.0 };
        [middle, (middle.0 + (shown.w as f32 * out).round() as i32, middle.1 + (shown.h as f32 * out).round() as i32)]
    }

    /// How many times larger a zoom shows what it is of.
    pub fn zoom_times(&self) -> f32 {
        let (of, shown) = self.zoomed();
        shown.w as f32 / of.w.max(1) as f32
    }

    /// One of a zoom's two handles taken to a point: the one in its
    /// middle takes the larger picture there, as large as it was; the
    /// one on its rim makes it as many times larger as puts the rim
    /// under the point, its middle staying where it is.
    pub fn zoom_to(&mut self, handle: usize, to: Point) {
        let (of, shown) = self.zoomed();
        // Its middle from its points, not from the pixels it was rounded
        // to, or it would creep as it was made larger.
        let (from, far) = (self.points[2], self.points[3]);
        let (mut middle, mut size) = (((from.0 + far.0) / 2.0, (from.1 + far.1) / 2.0), (shown.w as f32, shown.h as f32));
        if handle == 2 {
            middle = to;
        } else {
            let out = if self.filled { 0.5 } else { std::f32::consts::FRAC_1_SQRT_2 / 2.0 };
            let across = (to.0 - middle.0).abs() / out / of.w.max(1) as f32;
            let down = (to.1 - middle.1).abs() / out / of.h.max(1) as f32;
            let times = across.max(down).clamp(1.25, 12.0);
            size = (of.w as f32 * times, of.h as f32 * times);
        }
        self.points[2] = (middle.0 - size.0 / 2.0, middle.1 - size.1 / 2.0);
        self.points[3] = (middle.0 + size.0 / 2.0, middle.1 + size.1 / 2.0);
    }

    /// The face its words are drawn in: its own, but that some looks of a
    /// badge keep to one of their own.
    pub fn words_face(&self) -> usize {
        match self.tool {
            Tool::Badge => badge_face(self.number as usize, self.face),
            // A block of code is in the monospaced face, whatever the board's.
            Tool::Rect if self.form == FORM_CODE => blocks::MONO,
            _ => self.face,
        }
    }

    /// Where the first letter of a shape with words on it goes.
    pub fn text_origin(&self) -> (i32, i32) {
        let (x, y) = (self.points[0].0.round() as i32, self.points[0].1.round() as i32);
        match self.tool {
            // After the dot at the front of a badge.
            // A pin's words are in its middle, which takes their width to
            // know: put near enough for the caret.
            Tool::Badge => {
                let (lead, _, _, top) = badge_layout(self.number as usize, 0, self.font_px as i32, Text::line_height(self.font_px));
                (x + if self.number == 24 { self.font_px as i32 / 2 } else { lead }, y + top)
            }
            _ => (x, y),
        }
    }

    /// The radius of each of its corners: top left, top right, bottom
    /// right, bottom left.
    pub fn radii(&self) -> [f32; 4] {
        self.corners.unwrap_or([self.radius; 4])
    }

    /// Its corners made as round as these: one radius, if they are all
    /// the same, or each its own. Its `radius` is the first of them.
    pub fn set_radii(&mut self, radii: [f32; 4]) {
        let radii = radii.map(|radius| radius.max(0.0));
        self.radius = radii[0];
        self.corners = radii.iter().any(|&radius| radius != radii[0]).then_some(radii);
        self.touch();
    }

    /// To be called when anything about its outline has changed.
    pub fn touch(&mut self) {
        *self.mask.borrow_mut() = None;
        *self.inside.borrow_mut() = None;
    }

    /// Whether it is a rectangle or an oval with both a border and a
    /// fill, which are drawn one over the other in their own colors.
    fn bordered_fill(&self) -> bool {
        matches!(self.tool, Tool::Rect | Tool::Ellipse) && self.filled && self.border
    }

    /// Whether its fill is drawn apart from its line: with a border too,
    /// or drawn by hand, whose line is strokes and not an outline.
    fn fill_apart(&self) -> bool {
        matches!(self.tool, Tool::Rect | Tool::Ellipse) && self.filled && (self.border || self.sketch) && !self.placeholder()
    }

    /// Whether it is drawn by hand: what can be, a box, an oval, a line
    /// or an arrow, when it is said to be.
    fn sketched(&self) -> bool {
        self.sketch && matches!(self.tool, Tool::Rect | Tool::Ellipse | Tool::Line | Tool::Arrow) && !self.placeholder()
    }

    /// How wide the edge of white round a line is, when it has one.
    fn halo_width(&self) -> f32 {
        if self.halo && matches!(self.tool, Tool::Line | Tool::Arrow) { self.stroke * 0.8 + 2.0 } else { 0.0 }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        for point in &mut self.points {
            *point = (point.0 + dx, point.1 + dy);
        }
        self.touch();
    }

    /// The width a pen or a marker draws at.
    fn line_width(&self) -> f32 {
        if self.tool == Tool::Marker { self.stroke * 3.0 + 6.0 } else { self.stroke }
    }

    /// The radius of a counter's disc.
    fn disc(&self) -> f32 {
        self.font_px as f32 * 0.85
    }

    /// Too small to have been meant: a click where a drag was wanted.
    pub fn is_slight(&self) -> bool {
        match self.tool {
            Tool::Arrow | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Blur | Tool::Spotlight => {
                let (a, b) = (self.points[0], self.points[1]);
                (a.0 - b.0).hypot(a.1 - b.1) < 3.0
            }
            Tool::Text | Tool::Badge => self.text.trim().is_empty(),
            Tool::Zoom => {
                let (of, _) = self.zoomed();
                of.w < 4 || of.h < 4
            }
            _ => false,
        }
    }

    /// The rectangle between its two points.
    pub fn frame(&self) -> (f32, f32, f32, f32) {
        let (a, b) = (self.points[0], self.points[self.far()]);
        (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }

    pub fn frame_rect(&self) -> Rect {
        let (x, y, w, h) = self.frame();
        Rect::new(x.round() as i32, y.round() as i32, w.round() as i32, h.round() as i32)
    }

    /// Whether it turns by an angle of its own, rather than by its points.
    pub fn turnable(&self) -> bool {
        matches!(self.tool, Tool::Rect | Tool::Ellipse | Tool::Text | Tool::Badge)
    }

    /// Whether it can be turned at all: not a mosaic, a spotlight, a zoom
    /// or a counter, which are square to the picture or round.
    pub fn turns(&self) -> bool {
        self.turnable() || matches!(self.tool, Tool::Pen | Tool::Marker | Tool::Arrow | Tool::Line)
    }

    /// What it turns about: the middle of it as it is unturned.
    pub fn centre(&self, text: &mut Text) -> Point {
        match self.tool {
            Tool::Text | Tool::Badge => {
                let place = self.local_bounds(text);
                (place.x as f32 + place.w as f32 / 2.0, place.y as f32 + place.h as f32 / 2.0)
            }
            _ => self.centre_of_frame(),
        }
    }

    fn centre_of_frame(&self) -> Point {
        let (x, y, w, h) = self.frame();
        (x + w / 2.0, y + h / 2.0)
    }

    /// A point of the picture as it would be if it were not turned.
    pub fn unturn(&self, p: Point, text: &mut Text) -> Point {
        if self.angle == 0.0 {
            return p;
        }
        turn_point(p, self.centre(text), -self.angle)
    }

    /// A point of it as unturned, where it is with it turned.
    pub fn returned(&self, p: Point, text: &mut Text) -> Point {
        if self.angle == 0.0 {
            return p;
        }
        turn_point(p, self.centre(text), self.angle)
    }

    /// Turned by `by` about `about`: by its angle, its middle taken round
    /// with it; or by its points.
    pub fn turn(&mut self, by: f32, about: Point, text: &mut Text) {
        if self.turnable() {
            let from = self.centre(text);
            let to = turn_point(from, about, by);
            self.translate(to.0 - from.0, to.1 - from.1);
            self.angle = (self.angle + by).rem_euclid(std::f32::consts::TAU);
            // Near enough square is square, after a turn round and back.
            if self.angle.min(std::f32::consts::TAU - self.angle) < 1e-4 {
                self.angle = 0.0;
            }
        } else {
            for point in &mut self.points {
                *point = turn_point(*point, about, by);
            }
        }
        self.touch();
    }

    /// The rectangle that holds all of it, turned as it is.
    pub fn bounds(&self, text: &mut Text) -> Rect {
        let place = self.local_bounds(text);
        if self.angle == 0.0 || !self.turnable() {
            return place;
        }
        turned_around(place, self.centre(text), self.angle)
    }

    /// The rectangle that holds all of it as if it were not turned: and
    /// the stamps a box has over its top right.
    pub fn local_bounds(&self, text: &mut Text) -> Rect {
        let place = self.bare_bounds(text);
        match self.stamp_reach() {
            Some(stamps) => {
                let (x, y) = (place.x.min(stamps.x), place.y.min(stamps.y));
                Rect::new(x, y, place.right().max(stamps.right()) - x, place.bottom().max(stamps.bottom()) - y)
            }
            None => place,
        }
    }

    /// The same, but for its stamps.
    fn bare_bounds(&self, text: &mut Text) -> Rect {
        match self.tool {
            Tool::Text => {
                let lines = self.text_lines(text);
                let width = lines.iter().map(|line| line.width).max().unwrap_or(0);
                let height = lines.last().map_or(Text::line_height(self.font_px), |line| line.top + Text::line_height(line.px));
                Rect::new(self.points[0].0.round() as i32, self.points[0].1.round() as i32, width.max(self.font_px as i32 / 4), height)
            }
            Tool::Blur | Tool::Spotlight => self.frame_rect(),
            // A badge is as wide as its words, with a dot before them
            // and room at either end.
            Tool::Badge => {
                let style = self.number as usize;
                let words = text.width_in(badge_face(style, self.face), &self.text, self.font_px);
                let (_, width, height, _) = badge_layout(style, words, self.font_px as i32, Text::line_height(self.font_px));
                Rect::new(self.points[0].0.round() as i32, self.points[0].1.round() as i32, width, height)
            }
            Tool::Zoom => {
                let (of, shown) = self.zoomed();
                let (x, y) = (of.x.min(shown.x), of.y.min(shown.y));
                Rect::new(x, y, of.right().max(shown.right()) - x, of.bottom().max(shown.bottom()) - y)
            }
            // A box's words where they are past its edge, as they are drawn:
            // so that all of them are drawn again with it, as a picture of
            // the whole board has them.
            Tool::Rect | Tool::Ellipse if !self.text.is_empty() => {
                // And where its name would be as a section's tag, over its
                // top left, which the Diagram look draws a box holding
                // others with.
                let tag = match self.tool {
                    Tool::Rect => {
                        let (x, y, w, h) = self.section_tag_rect(text);
                        Rect::new(x.floor() as i32 - 1, y.floor() as i32 - 1, w.ceil() as i32 + 3, h.ceil() as i32 + 3)
                    }
                    _ => self.extent(),
                };
                let place = self.extent();
                let place = {
                    let (x, y) = (place.x.min(tag.x), place.y.min(tag.y));
                    Rect::new(x, y, place.right().max(tag.right()) - x, place.bottom().max(tag.bottom()) - y)
                };
                let (lines, high) = self.label_lines(text);
                lines.iter().fold(place, |place, (_, left, top, wide)| {
                    let line = Rect::new(left.floor() as i32 - 1, top.floor() as i32 - 1, wide + 3, high + 2);
                    let (x, y) = (place.x.min(line.x), place.y.min(line.y));
                    Rect::new(x, y, place.right().max(line.right()) - x, place.bottom().max(line.bottom()) - y)
                })
            }
            _ => self.extent(),
        }
    }

    /// The rectangle its outline is worked out over.
    fn extent(&self) -> Rect {
        let margin = match self.tool {
            Tool::Arrow | Tool::Line if self.heads != [false, false] => (if self.sketch { self.head().0.max(self.sketch_head(f32::MAX)) } else { self.head().0 }) + self.stroke + self.halo_width() + if self.sketch { 6.0 * self.scale.max(1e-3) } else { 0.0 },
            Tool::Arrow | Tool::Line => self.stroke / 2.0 + self.halo_width() + if self.sketch { 6.0 * self.scale.max(1e-3) } else { 0.0 },
            Tool::Rect | Tool::Ellipse if self.sketch => self.stroke + 6.0 * self.scale.max(1e-3) + 2.0,
            Tool::Rect | Tool::Ellipse if self.edge == OUTSIDE => self.stroke,
            Tool::Counter => self.disc(),
            Tool::Pen | Tool::Marker => self.line_width() / 2.0 + if self.sketch { 3.0 } else { 0.0 },
            _ => self.stroke / 2.0,
        } + 2.0;
        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        // A bent line goes where its curve goes, which may be a little
        // past the point it bends through.
        let curve = self.curve();
        for &(x, y) in self.points.iter().chain(curve.iter().flatten()) {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
        // An arrow's words across its middle, near enough how wide they
        // are wrapped, on their patch.
        if matches!(self.tool, Tool::Arrow | Tool::Line) && !self.text.is_empty() && self.points.len() >= 2 {
            let (mx, my) = self.middle();
            let px = self.font_px as f32;
            let longest = self.text.split('\n').map(|line| line.chars().count()).max().unwrap_or(0) as f32;
            let (half_w, half_h) = ((longest * px * 0.36).min(px * 6.5) + px, (self.text.split('\n').count() as f32 + 1.0) * px);
            (left, top, right, bottom) = (left.min(mx - half_w), top.min(my - half_h), right.max(mx + half_w), bottom.max(my + half_h));
        }
        // And the disc its number is on, where it is counted.
        if matches!(self.tool, Tool::Arrow | Tool::Line) && self.votes > 0 {
            let (at, radius) = (self.points[0], self.number_radius() + 1.0);
            (left, top, right, bottom) = (left.min(at.0 - radius), top.min(at.1 - radius), right.max(at.0 + radius), bottom.max(at.1 + radius));
        }
        let (x, y) = ((left - margin).floor() as i32, (top - margin).floor() as i32);
        Rect::new(x, y, (right + margin).ceil() as i32 - x, (bottom + margin).ceil() as i32 - y)
    }

    /// The length of an arrow's head and half its width.
    /// How long a hand-drawn arrow's head is along a line so long: five of
    /// its line's widths and twelve pixels more at its own size, and never
    /// less than fourteen pixels as it is drawn, so that zoomed far out it
    /// still reads; no more than a little of a short line.
    fn sketch_head(&self, along: f32) -> f32 {
        let scale = self.scale.max(1e-3);
        (self.stroke * 5.0 + 12.0 * scale).max(14.0).min((along * 0.45).max(self.stroke)).max(1.0)
    }

    fn head(&self) -> (f32, f32) {
        let (a, b) = (self.points[0], self.points[1]);
        // No longer than most of the line; or with a head at each end,
        // than a little under half of it, so that they do not meet.
        let most = if self.heads == [true, true] { 0.45 } else { 0.7 };
        let length = (self.stroke * 3.2 + 9.0).min((a.0 - b.0).hypot(a.1 - b.1) * most).max(1.0);
        (length, length * 0.46)
    }

    /// What its outline is worked out from.
    fn outline(&self) -> Outline {
        let (a, b) = (self.points[0], self.points[self.far()]);
        let (curve, head) = (self.curve(), self.head());
        let back = |points: &mut dyn Iterator<Item = Point>| {
            let (mut last, mut gone) = (None::<Point>, 0.0);
            for point in points {
                gone += last.map_or(0.0, |last| (point.0 - last.0).hypot(point.1 - last.1));
                last = Some(point);
                if gone >= head.0 {
                    break;
                }
            }
            last.unwrap_or(a)
        };
        let backs = curve.map_or([b, a], |curve| [back(&mut curve.into_iter()), back(&mut curve.into_iter().rev())]);
        // An elbow routed round things points its heads along the stretch
        // into each end, however short, not round the turn before it.
        let backs = self.elbow_ways().map_or(backs, |[first, last]| [(a.0 - first.0 * head.0, a.1 - first.1 * head.0), (b.0 - last.0 * head.0, b.1 - last.1 * head.0)]);
        let (x, y, w, h) = self.frame();
        let angle = if matches!(self.tool, Tool::Rect | Tool::Ellipse) { self.angle } else { 0.0 };
        // With a border as well as a fill, the outline is the border's:
        // what is inside it has a mask of its own.
        let filled = self.filled && !self.bordered_fill() && !self.placeholder();
        Outline { tool: self.tool, a, b, stroke: self.stroke, filled, radii: self.radii(), head, heads: self.heads, ends: self.ends, dashed: (self.dashed || self.placeholder()) && !self.dotted, dotted: self.dotted, disc: self.disc(), curve, backs, angle, about: (x + w / 2.0, y + h / 2.0), edge: self.edge }
    }

    /// Which of its points is the far one of the two it is between: the
    /// last, but that a line or an arrow may have a third it bends by.
    fn far(&self) -> usize {
        if matches!(self.tool, Tool::Line | Tool::Arrow) { 1 } else { self.points.len() - 1 }
    }

    /// The point a line or an arrow bends through, half way along it,
    /// if it bends: the middle one of the points it goes by, where it
    /// goes by more than one.
    pub fn bend(&self) -> Option<Point> {
        let middle = 2 + self.points.len().saturating_sub(3) / 2;
        self.points.get(middle).copied().filter(|_| matches!(self.tool, Tool::Line | Tool::Arrow))
    }

    /// Where the dot is that a line or an arrow is bent by: on its
    /// bend, or half way along it while it is straight.
    /// The way an elbow goes, as connectors in a diagram go: across from
    /// its first end, round a rounded corner, and down to its last; as
    /// points evenly along it, which is what a bent line is drawn by.
    fn elbow_path(&self) -> [Point; BENDS + 1] {
        let (a, b) = (self.points[0], self.points[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let radius = 16f32.min(dx.abs() / 2.0).min(dy.abs() / 2.0);
        let (sx, sy) = (dx.signum(), dy.signum());
        let first = dx.abs() - radius;
        // Most of the points go round the corner, which is where they are
        // needed: four along each straight part, the rest the curve.
        let (along, round) = (4, BENDS - 8);
        let (cx, cy) = (a.0 + sx * first, a.1 + sy * radius);
        let mut points = [a; BENDS + 1];
        for (step, point) in points.iter_mut().enumerate() {
            *point = if step <= along {
                (a.0 + sx * first * step as f32 / along as f32, a.1)
            } else if step < along + round {
                let angle = std::f32::consts::FRAC_PI_2 * (step - along) as f32 / round as f32;
                (cx + sx * radius * angle.sin(), cy - sy * radius * angle.cos())
            } else {
                let t = (step - along - round) as f32 / (BENDS - along - round) as f32;
                (b.0, a.1 + sy * (radius + (dy.abs() - radius) * t))
            };
        }
        points
    }

    /// The points an elbow routed round what is in its way turns at, from
    /// its first end to its last, those ends with them: where it has any,
    /// and each stretch between them is level or upright. None for an
    /// elbow that turns once, at the corner its two ends make.
    fn elbow_stops(&self) -> Option<Vec<Point>> {
        if !self.elbow || self.points.len() <= 2 {
            return None;
        }
        let mut stops = vec![self.points[0]];
        stops.extend_from_slice(&self.points[2..]);
        stops.push(self.points[1]);
        let square = stops.windows(2).all(|pair| (pair[0].0 - pair[1].0).abs() < 0.05 || (pair[0].1 - pair[1].1).abs() < 0.05);
        square.then_some(stops)
    }

    /// The way into each end of an elbow routed round things: along its
    /// first stretch and its last, square to the side it meets, which its
    /// heads point.
    fn elbow_ways(&self) -> Option<[(f32, f32); 2]> {
        let stops = self.elbow_stops()?;
        let way = |tip: Point, from: Point| {
            let long = (tip.0 - from.0).hypot(tip.1 - from.1).max(1e-3);
            ((tip.0 - from.0) / long, (tip.1 - from.1) / long)
        };
        Some([way(stops[0], stops[1]), way(stops[stops.len() - 1], stops[stops.len() - 2])])
    }

    /// An elbow through the points it turns at, as the short straight
    /// lines it is drawn as: straight between them and round each turn,
    /// as round as fifteen pixels at its own size, or half the shorter
    /// stretch either side where that is less. None with too many turns to
    /// draw each round.
    fn elbow_curve(&self, stops: &[Point]) -> Option<[Point; BENDS + 1]> {
        let turns = stops.len().saturating_sub(2);
        // As many points round each turn as there is room for, up to eight.
        let round = (BENDS - 1).checked_div(turns).map_or(0, |each| each.saturating_sub(1));
        if turns > 0 && round < 2 {
            return None;
        }
        let round = round.min(8);
        let radius = 15.0 * self.scale.max(1e-3);
        let mut points = vec![stops[0]];
        for at in 1..stops.len() - 1 {
            let (before, corner, after) = (stops[at - 1], stops[at], stops[at + 1]);
            let (back, on) = (distance(before, corner), distance(corner, after));
            let r = radius.min(back / 2.0).min(on / 2.0);
            let unit = |to: Point, long: f32| ((to.0 - corner.0) / long.max(1e-3), (to.1 - corner.1) / long.max(1e-3));
            let (u, w) = (unit(before, back), unit(after, on));
            // A quarter circle from a radius back along the way in to a
            // radius on along the way out, about the point a radius from
            // each.
            let middle = (corner.0 + (u.0 + w.0) * r, corner.1 + (u.1 + w.1) * r);
            for step in 0..=round {
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * step as f32 / round as f32).sin_cos();
                points.push((middle.0 - w.0 * r * cos - u.0 * r * sin, middle.1 - w.1 * r * cos - u.1 * r * sin));
            }
        }
        points.push(stops[stops.len() - 1]);
        // The rest of the points it is drawn by halving its longest pieces.
        while points.len() < BENDS + 1 {
            let longest = (0..points.len() - 1).max_by(|&i, &j| distance(points[i], points[i + 1]).total_cmp(&distance(points[j], points[j + 1])))?;
            let (a, b) = (points[longest], points[longest + 1]);
            points.insert(longest + 1, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
        }
        points.try_into().ok()
    }

    pub fn middle(&self) -> Point {
        let (a, b) = (self.points[0], self.points[1]);
        // An elbow's is half way along it, on its corner or by it, rather
        // than off it in the open.
        if self.elbow {
            let path = self.path();
            let long: f32 = path.windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).sum();
            let mut left = long / 2.0;
            for pair in path.windows(2) {
                let piece = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
                if piece >= left && piece > 0.0 {
                    let t = left / piece;
                    return (pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t);
                }
                left -= piece;
            }
        }
        self.bend().unwrap_or(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
    }

    /// Bends a line or an arrow through a point; or, taken back to
    /// within a few pixels of where it would be straight, straightens
    /// it again.
    pub fn bend_to(&mut self, to: Point) {
        let (a, b) = (self.points[0], self.points[1]);
        self.points.truncate(2);
        if segment(to, a, b) > 4.0 {
            self.points.push(to);
        }
        self.touch();
    }

    /// A bent line as the short straight ones it is drawn as: a curve
    /// from one end to the other, through its bend half way; or, with
    /// more points to go by than one, smoothly through each in turn.
    fn curve(&self) -> Option<[Point; BENDS + 1]> {
        if self.elbow && matches!(self.tool, Tool::Line | Tool::Arrow) && self.points.len() >= 2 {
            return Some(self.elbow_stops().and_then(|stops| self.elbow_curve(&stops)).unwrap_or_else(|| self.elbow_path()));
        }
        // Asked of every shape, which may have but one point: a pen's
        // as it is begun. Only a line or an arrow that bends has one.
        let through = self.bend()?;
        let (a, b) = (self.points[0], self.points[1]);
        if self.points.len() > 3 {
            return Some(self.through_all());
        }
        // What the curve is pulled towards, which is twice as far from
        // the straight line as the curve gets.
        let pull = (2.0 * through.0 - (a.0 + b.0) / 2.0, 2.0 * through.1 - (a.1 + b.1) / 2.0);
        let mut points = [a; BENDS + 1];
        for (step, point) in points.iter_mut().enumerate() {
            let (t, u) = (step as f32 / BENDS as f32, 1.0 - step as f32 / BENDS as f32);
            *point = (u * u * a.0 + 2.0 * u * t * pull.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * pull.1 + t * t * b.1);
        }
        Some(points)
    }

    /// A line through all the points it goes by, from its first end to
    /// its last: smooth through each, each stretch given points by how
    /// long it is, and a corner turned no wider than half the shorter of
    /// the two stretches it is between.
    fn through_all(&self) -> [Point; BENDS + 1] {
        let mut stops = vec![self.points[0]];
        stops.extend_from_slice(&self.points[2..]);
        stops.push(self.points[1]);
        let long = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
        let lengths: Vec<f32> = stops.windows(2).map(|pair| long(pair[0], pair[1]).max(1e-3)).collect();
        let whole: f32 = lengths.iter().sum();
        // The way through each stop: along the line from the one before
        // it to the one after, as far as half the shorter stretch.
        let ways: Vec<(f32, f32)> = (0..stops.len())
            .map(|at| {
                let (before, after) = (stops[at.saturating_sub(1)], stops[(at + 1).min(stops.len() - 1)]);
                let span = long(before, after).max(1e-3);
                let reach = match at {
                    0 => lengths[0],
                    _ if at == stops.len() - 1 => lengths[at - 1],
                    _ => lengths[at - 1].min(lengths[at]),
                } * 0.5;
                ((after.0 - before.0) / span * reach, (after.1 - before.1) / span * reach)
            })
            .collect();
        let mut points = [stops[0]; BENDS + 1];
        for (step, point) in points.iter_mut().enumerate() {
            // How far along the whole, and so which stretch and how far in.
            let mut gone = step as f32 / BENDS as f32 * whole;
            let mut at = 0;
            while at < lengths.len() - 1 && gone > lengths[at] {
                gone -= lengths[at];
                at += 1;
            }
            let t = (gone / lengths[at]).clamp(0.0, 1.0);
            let (p, q, m, n) = (stops[at], stops[at + 1], ways[at], ways[at + 1]);
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
            *point = (h00 * p.0 + h10 * m.0 + h01 * q.0 + h11 * n.0, h00 * p.1 + h10 * m.1 + h01 * q.1 + h11 * n.1);
        }
        points
    }

    /// The way it goes, as the points it is drawn through from its first
    /// end to its last: straight, bent or round its corners.
    pub fn path(&self) -> Vec<Point> {
        match self.curve() {
            Some(curve) => curve.to_vec(),
            None => vec![self.points[0], self.points[1]],
        }
    }
}

/// The next name a shape or a picture is given: one no other in this
/// run has, nor any read from a file.
static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub fn fresh_id() -> u32 {
    NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A name read from a file, which none given after is to be.
pub fn seen_id(id: u32) {
    NEXT_ID.fetch_max(id + 1, std::sync::atomic::Ordering::Relaxed);
}

/// Where on what it is stuck to an end stuck as a whole is.
pub const WHOLE: f32 = 9.0;
/// Down it, for an end stuck as a whole, when it is aimed at its middle,
/// meeting its outline on the way there, rather than at the middle of the
/// side facing the other end.
pub const AIMED: f32 = 8.0;

/// Where a shape links to as a word of a file: a dash for nowhere, and
/// otherwise with what would end the word or the line, and a percent sign,
/// said as a percent sign and two hex digits.
fn link_word(link: &str) -> String {
    if link.is_empty() {
        return "-".to_owned();
    }
    let mut word = String::new();
    for letter in link.chars() {
        match letter {
            '%' | ',' | '\t' | '\n' | '\r' => word.push_str(&format!("%{:02X}", letter as u32)),
            '-' if link == "-" => word.push_str("%2D"),
            _ => word.push(letter),
        }
    }
    word
}

/// Where a shape links to, from the word `link_word` made of it.
fn link_read(word: &str) -> String {
    if word == "-" {
        return String::new();
    }
    let mut link = String::new();
    let mut letters = word.chars();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            link.push(letter);
            continue;
        }
        let hex: String = letters.by_ref().take(2).collect();
        match u8::from_str_radix(&hex, 16) {
            Ok(byte) => link.push(char::from(byte)),
            Err(_) => {
                link.push('%');
                link.push_str(&hex);
            }
        }
    }
    link
}

fn stuck_word(stuck: Option<(u32, f32, f32)>) -> String {
    stuck.map_or("-".to_owned(), |(id, u, v)| format!("{id}:{u}:{v}"))
}

fn stuck_read(word: &str) -> Option<(u32, f32, f32)> {
    let mut parts = word.split(':');
    let (id, u, v) = (parts.next()?.parse().ok()?, parts.next()?.parse::<f32>().ok()?, parts.next()?.parse::<f32>().ok()?);
    (u.is_finite() && v.is_finite()).then_some((id, u, v))
}

/// Something an end of an arrow can be stuck to: a box of a size about a
/// middle, turned so far, and whether it is round, or a diamond.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub id: u32,
    pub middle: Point,
    pub half: (f32, f32),
    pub angle: f32,
    pub round: bool,
    pub pointed: bool,
}

impl Anchor {
    /// A point of it, from across and down it unturned, each -1 to 1.
    fn at(&self, u: f32, v: f32) -> Point {
        turn_point((self.middle.0 + u * self.half.0, self.middle.1 + v * self.half.1), self.middle, self.angle)
    }

    /// Where a line from its middle to a point leaves it, a little out
    /// from its edge.
    pub fn edge_towards(&self, to: Point) -> Point {
        self.out_towards(to, STUCK_GAP)
    }

    /// Where a line from its middle to a point crosses its outline, or
    /// so far beyond it, unless the point is inside it.
    fn out_towards(&self, to: Point, gap: f32) -> Point {
        let (lx, ly) = turn_point(to, self.middle, -self.angle);
        let (dx, dy) = (lx - self.middle.0, ly - self.middle.1);
        let long = (dx * dx + dy * dy).sqrt();
        if long < 1e-3 {
            return self.middle;
        }
        let (hw, hh) = (self.half.0.max(1e-3), self.half.1.max(1e-3));
        let reach = match (self.round, self.pointed) {
            (true, _) => 1.0 / ((dx / hw).powi(2) + (dy / hh).powi(2)).sqrt(),
            (_, true) => 1.0 / (dx.abs() / hw + dy.abs() / hh),
            _ => (hw / dx.abs().max(1e-6)).min(hh / dy.abs().max(1e-6)),
        };
        // Beyond its edge by a gap, unless the point is inside it.
        let out = (reach + gap / long).min(1.0);
        turn_point((self.middle.0 + dx * out, self.middle.1 + dy * out), self.middle, self.angle)
    }
}

/// How far short of what it is stuck to as a whole an arrow stops.
const STUCK_GAP: f32 = 6.0;

impl Shape {
    /// What an arrow can be stuck to of it: a box, an oval or text.
    pub fn anchor(&self, text: &mut Text) -> Option<Anchor> {
        let (x, y, w, h) = match self.tool {
            Tool::Rect | Tool::Ellipse => self.frame(),
            Tool::Text | Tool::Badge => {
                let place = self.local_bounds(text);
                (place.x as f32, place.y as f32, place.w as f32, place.h as f32)
            }
            _ => return None,
        };
        Some(Anchor { id: self.id, middle: (x + w / 2.0, y + h / 2.0), half: (w / 2.0, h / 2.0), angle: self.angle, round: self.tool == Tool::Ellipse, pointed: self.tool == Tool::Rect && self.form == FORM_DIAMOND })
    }

    /// A copy of it, called something of its own, with its ends stuck to
    /// nothing.
    pub fn copied(&self) -> Shape {
        Shape { id: fresh_id(), stuck: [None; 2], ..self.clone() }
    }

    /// Whether it is a line that can have its ends stuck.
    pub fn sticks(&self) -> bool {
        matches!(self.tool, Tool::Line | Tool::Arrow)
    }

    /// An end of a line put down at a point: stuck to the topmost of the
    /// anchors that the point is on or near, but itself; as a whole, if
    /// the point is well inside it, or at the point, kept to its edge;
    /// or to nothing.
    pub fn stick(&mut self, end: usize, at: Point, anchors: &[Anchor], reach: f32) {
        self.stuck[end] = None;
        if !self.sticks() {
            return;
        }
        for anchor in anchors.iter().rev().filter(|anchor| anchor.id != self.id) {
            let (lx, ly) = turn_point(at, anchor.middle, -anchor.angle);
            let (dx, dy) = (lx - anchor.middle.0, ly - anchor.middle.1);
            let (hw, hh) = (anchor.half.0.max(1.0), anchor.half.1.max(1.0));
            if dx.abs() > hw + reach || dy.abs() > hh + reach {
                continue;
            }
            let spot = |(x, y): Point| {
                let (lx, ly) = turn_point((x, y), anchor.middle, -anchor.angle);
                (anchor.id, ((lx - anchor.middle.0) / hw).clamp(-1.0, 1.0), ((ly - anchor.middle.1) / hh).clamp(-1.0, 1.0))
            };
            // Both ends on the same thing is a line drawn on it, as an
            // arrow is drawn on a picture: each end kept at its spot, to
            // go with it, and not pointed at its middle, which would
            // leave no line at all.
            let other = 1 - end.min(1);
            if self.stuck[other].is_some_and(|(id, ..)| id == anchor.id) {
                self.stuck[end] = Some(spot(at));
                self.stuck[other] = Some(spot(self.points[other]));
                break;
            }
            self.stuck[end] = Some(match dx.abs() < hw * 0.6 && dy.abs() < hh * 0.6 {
                true => (anchor.id, WHOLE, WHOLE),
                false => spot(at),
            });
            break;
        }
    }
}

/// The ends of the lines among some shapes moved to what they are stuck
/// to, where it now is; and an end stuck to something no longer there
/// let go. Says whether any moved.
pub fn follow<'a>(lines: impl Iterator<Item = &'a mut Shape>, anchors: &[Anchor]) -> bool {
    let find = |id: u32| anchors.iter().find(|anchor| anchor.id == id);
    let mut lines: Vec<&'a mut Shape> = lines.filter(|shape| shape.sticks() && shape.stuck.iter().any(Option::is_some)).collect();
    let before: Vec<Vec<Point>> = lines.iter().map(|shape| shape.points.clone()).collect();
    // The sides of what they are stuck to that the ends of each meet, for
    // those between two things that come square into a side.
    let mut meets: Vec<[Option<usize>; 2]> = vec![[None; 2]; lines.len()];
    for (line, shape) in lines.iter_mut().enumerate() {
        let shape: &mut Shape = shape;
        for _ in 0..2 {
            for end in 0..2 {
                let Some((id, u, v)) = shape.stuck[end] else { continue };
                let Some(anchor) = find(id) else {
                    shape.stuck[end] = None;
                    continue;
                };
                // The ends are the first two points; a third is where the
                // line is bent through, which an end stuck as a whole
                // points itself towards; with more than one, the first of
                // them from the first end and the last from the last.
                let near = match shape.points.len() {
                    len if len > 2 && !shape.elbow => if end == 0 { 2 } else { len - 1 },
                    _ => 1 - end,
                };
                let at = end;
                let to = match u == WHOLE {
                    // Towards the other end, or what that is stuck to as a
                    // whole; or towards a bend, where there is one.
                    true => {
                        // One aimed at its middle comes from where the
                        // other end is, unless that is aimed too.
                        let aimed = v == AIMED;
                        let other = match (shape.stuck[1 - end], shape.points.len()) {
                            (Some((other, whole, far)), 2) if whole == WHOLE && (!aimed || far == AIMED) => find(other).map_or(shape.points[near], |anchor| anchor.middle),
                            _ => shape.points[near],
                        };
                        // A board's arrow meets it at the middle of the
                        // side facing that, as its dots are; or, aimed,
                        // on its outline on the way to its middle.
                        match (shape.routed, aimed) {
                            (_, true) => anchor.out_towards(other, 0.0),
                            (true, false) => side_towards(anchor, other).0,
                            (false, false) => anchor.edge_towards(other),
                        }
                    }
                    false => anchor.at(u, v),
                };
                if (to.0 - shape.points[at].0).abs() + (to.1 - shape.points[at].1).abs() > 0.01 {
                    shape.points[at] = to;
                }
            }
        }
        // A board's arrow, both ends stuck to things as a whole or at the
        // middle of a side, goes from the side of one, the nearest the
        // other where it is stuck as a whole, curving into the other's;
        // one aimed at the middle of either goes straight.
        if shape.routed {
            if let (Some((first, fu, fv)), Some((last, lu, lv))) = (shape.stuck[0], shape.stuck[1]) {
                let side = |u: f32, v: f32| match u == WHOLE {
                    true if v == AIMED => None,
                    true => Some(None),
                    false => port_of(u, v).map(Some),
                };
                if let (Some(from), Some(to), Some(a), Some(b)) = (find(first), find(last), side(fu, fv), side(lu, lv)) {
                    match first == last {
                        // From a thing back to itself: a loop round it.
                        true => route_loop(shape, from, [a, b]),
                        false => route_sides(shape, from, to, [a, b]),
                    }
                }
                // Between two things, which side of each its ends came to the
                // middle of, as a whole or at that side's dot.
                if first != last && shape.points.len() <= 3 {
                    meets[line] = [0, 1].map(|end| {
                        let (id, u, v) = shape.stuck[end]?;
                        let anchor = find(id)?;
                        match u == WHOLE {
                            true if v == AIMED => None,
                            true => (0..4).find(|&side| distance(side_point(anchor, side).0, shape.points[end]) < 0.01),
                            false => port_of(u, v),
                        }
                    });
                }
            }
            // One end at the middle of a side, the other free: bowed so as
            // to come into that side square, rather than across the box.
            for end in 0..2 {
                let (Some((id, u, v)), None) = (shape.stuck[end], shape.stuck[1 - end]) else { continue };
                let (Some(anchor), Some(side)) = (find(id), port_of(u, v)) else { continue };
                if shape.elbow {
                    continue;
                }
                let (at, out) = side_point(anchor, side);
                let free = shape.points[1 - end];
                let reach = (free.0 - at.0).hypot(free.1 - at.1) * 0.4;
                let pull = (at.0 + out.0 * reach, at.1 + out.1 * reach);
                let through = ((at.0 + free.0 + 2.0 * pull.0) / 4.0, (at.1 + free.1 + 2.0 * pull.1) / 4.0);
                shape.points.truncate(2);
                shape.points[end] = at;
                if segment(through, at, free) > 2.0 {
                    shape.points.push(through);
                }
            }
        }
        // An elbow between two things goes square out of a side of one,
        // round what is in its way, and square into a side of the other.
        if shape.elbow && !shape.routed {
            meets[line] = route_elbow(shape, anchors, [None, None]).map_or([None, None], |sides| sides.map(Some));
        }
    }
    spread(&mut lines, &meets, anchors);
    let mut moved = false;
    for (shape, before) in lines.iter_mut().zip(before) {
        if shape.points != before {
            moved = true;
            shape.touch();
        }
    }
    moved
}

/// Several arrows stuck as a whole to the same side of the same thing,
/// spread out along it side by side, evenly, rather than meeting at its
/// middle: in the order of where each comes from along that side, so that
/// none crosses another on the way in; each routed again from where it now
/// meets it. Those stuck at a spot of their own are left where they are.
fn spread(lines: &mut [&mut Shape], meets: &[[Option<usize>; 2]], anchors: &[Anchor]) {
    let find = |id: u32| anchors.iter().find(|anchor| anchor.id == id);
    // Each end that meets a side of a thing, and which side of which.
    let mut meeting: Vec<(u32, usize, (usize, usize))> = Vec::new();
    for (line, shape) in lines.iter().enumerate() {
        for (end, &met) in meets[line].iter().enumerate() {
            let (Some((id, u, v)), Some(side)) = (shape.stuck[end], met) else { continue };
            // An elbow aimed at the middle of a thing comes to a side of it
            // as one stuck as a whole does; any other aimed one goes straight.
            if u != WHOLE || (v == AIMED && !shape.elbow) {
                continue;
            }
            meeting.push((id, side, (line, end)));
        }
    }
    meeting.sort_by_key(|&(id, side, end)| (id, side, end));
    let mut spots: Vec<[Option<Point>; 2]> = vec![[None; 2]; lines.len()];
    for group in meeting.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        let (id, side) = (group[0].0, group[0].1);
        let mut ends: Vec<(usize, usize)> = group.iter().map(|&(.., end)| end).collect();
        let Some(anchor) = find(id).filter(|_| ends.len() > 1) else { continue };
        // Along the side: across a top or a bottom, down a left or a right.
        let along = |p: Point| {
            let (x, y) = turn_point(p, anchor.middle, -anchor.angle);
            if side % 2 == 0 { x } else { y }
        };
        ends.sort_by(|&(a, ae), &(b, be)| along(lines[a].points[1 - ae]).total_cmp(&along(lines[b].points[1 - be])).then((a, ae).cmp(&(b, be))));
        let count = ends.len() as f32;
        for (at, &(line, end)) in ends.iter().enumerate() {
            let across = -1.0 + 2.0 * (at as f32 + 1.0) / (count + 1.0);
            let (u, v) = match side {
                0 => (across, -1.0),
                1 => (1.0, across),
                2 => (across, 1.0),
                _ => (-1.0, across),
            };
            spots[line][end] = Some(anchor.at(u, v));
        }
    }
    for (line, shape) in lines.iter_mut().enumerate() {
        let (met, spot) = (meets[line], spots[line]);
        if spot == [None, None] {
            continue;
        }
        // An elbow from where its ends now are, the side of an end not
        // spread as suits it from there.
        if shape.elbow && !shape.routed {
            route_elbow(shape, anchors, [0, 1].map(|end| Some((met[end]?, spot[end]?))));
            continue;
        }
        let mut at = [0, 1].map(|end| spot[end].unwrap_or(shape.points[end]));
        let way = |end: usize| Some(side_point(find(shape.stuck[end]?.0)?, met[end]?).1);
        match (way(0), way(1)) {
            (Some(out), Some(into)) => bow(shape, (at[0], out), (at[1], into)),
            // Straight on to the other, aimed at its middle from where it
            // now leaves.
            _ => {
                for end in 0..2 {
                    if let (Some((id, WHOLE, AIMED)), None) = (shape.stuck[end], spot[end]) {
                        at[end] = find(id).map_or(at[end], |anchor| anchor.out_towards(at[1 - end], 0.0));
                    }
                }
                shape.points = at.to_vec();
            }
        }
    }
}

/// How far an elbow goes straight out of a side before it turns, and how
/// far it keeps from what it goes round, at its own size.
const ELBOW_STUB: f32 = 16.0;

/// The left, top, right and bottom of what holds a thing, turned or not.
fn block_of(anchor: &Anchor) -> elbows::Block {
    let (sin, cos) = anchor.angle.sin_cos();
    let (hw, hh) = (anchor.half.0 * cos.abs() + anchor.half.1 * sin.abs(), anchor.half.0 * sin.abs() + anchor.half.1 * cos.abs());
    [anchor.middle.0 - hw, anchor.middle.1 - hh, anchor.middle.0 + hw, anchor.middle.1 + hh]
}

/// An elbow with both ends stuck to two things, each as a whole, aimed at
/// its middle, or at the middle of a side, routed from a side of one to a
/// side of the other, a stretch at a time level or upright, round the rest
/// of the things it could be stuck to: at either end out of or into the
/// side given, at the point given on it, or else whichever side makes the
/// fewest turns, at its middle; a side facing away from the other thing
/// counted as half a turn more, so as not to go round its own for nothing.
/// Its turns kept as the points after its ends. Gives the sides it goes
/// from and into; none where it cannot be routed so, which with nothing
/// given turns it once again, at the corner its ends make.
fn route_elbow(shape: &mut Shape, anchors: &[Anchor], given: [Option<(usize, Point)>; 2]) -> Option<[usize; 2]> {
    let find = |id: u32| anchors.iter().find(|anchor| anchor.id == id);
    let way = (|| {
        let (first, last) = (shape.stuck[0]?, shape.stuck[1]?);
        let (from, to) = (find(first.0)?, find(last.0)?);
        // Square to sides that are themselves square to the board.
        if first.0 == last.0 || from.angle != 0.0 || to.angle != 0.0 {
            return None;
        }
        // One aimed at the middle of a thing comes into whichever side
        // suits, as one stuck to it as a whole does.
        let sides = |(_, u, v): (u32, f32, f32), anchor: &Anchor, other: &Anchor, given: Option<(usize, Point)>| -> Option<Vec<elbows::End>> {
            if let Some((side, at)) = given {
                return Some(vec![(at, side, 0.0)]);
            }
            let sides = match u == WHOLE {
                true => vec![0, 1, 2, 3],
                false => vec![port_of(u, v)?],
            };
            let away = |side: usize| PORTS[side].0 * (other.middle.0 - anchor.middle.0) + PORTS[side].1 * (other.middle.1 - anchor.middle.1) < 0.0;
            // Where the two are well apart one way, across rather than
            // down, a side that faces that way rather than one square to
            // it, as a diagram's lines go: worth more than the turn it
            // saves, so that a step across beats a corner into a top.
            let (dx, dy) = ((other.middle.0 - anchor.middle.0).abs(), (other.middle.1 - anchor.middle.1).abs());
            let (gx, gy) = (dx - anchor.half.0 - other.half.0, dy - anchor.half.1 - other.half.1);
            let square = |side: usize| match side % 2 {
                // Up or down, where they are apart across.
                0 => gx > 0.0 && gx > 2.0 * gy.max(0.0),
                _ => gy > 0.0 && gy > 2.0 * gx.max(0.0),
            };
            let cost = |side: usize| if away(side) { elbows::TURN / 2.0 } else { 0.0 } + if square(side) { elbows::TURN * 1.5 } else { 0.0 };
            Some(sides.into_iter().map(|side| (side_point(anchor, side).0, side, cost(side))).collect())
        };
        let ends = (sides(first, from, to, given[0])?, sides(last, to, from, given[1])?);
        // Round everything else, but what overlaps either end's own thing,
        // as a lane they are both in does.
        let (a, b) = (block_of(from), block_of(to));
        let overlaps = |r: &elbows::Block, o: &elbows::Block| r[0] < o[2] && r[2] > o[0] && r[1] < o[3] && r[3] > o[1];
        let mut blocks = vec![a, b];
        blocks.extend(anchors.iter().filter(|anchor| anchor.id != first.0 && anchor.id != last.0).map(block_of).filter(|r| !overlaps(r, &a) && !overlaps(r, &b)));
        let stub = ELBOW_STUB * shape.scale.max(1e-3);
        // Round what is near the two first, which is quick and most often
        // enough; then, where that way runs into something farther off,
        // round everything; and where nothing gets past the rest, through
        // them, round only the two.
        let grow = 5.0 * stub;
        let room = [a[0].min(b[0]) - grow, a[1].min(b[1]) - grow, a[2].max(b[2]) + grow, a[3].max(b[3]) + grow];
        let near: Vec<elbows::Block> = blocks.iter().enumerate().filter(|&(index, r)| index < 2 || overlaps(r, &room)).map(|(_, &r)| r).collect();
        let clear = |path: &[Point]| path.windows(2).all(|pair| elbows::clear(pair[0], pair[1], &blocks[2..]));
        let (starts, goals) = &ends;
        let (start, goal, mut path) = elbows::orthogonal(starts, goals, &near, stub)
            .filter(|(.., path)| near.len() == blocks.len() || clear(path))
            .or_else(|| elbows::orthogonal(starts, goals, &blocks, stub).filter(|_| near.len() < blocks.len()))
            .or_else(|| elbows::orthogonal(starts, goals, &blocks[..2], stub))?;
        // Its middle where it was pulled to go, as far as that is clear.
        if let Some(to) = shape.step {
            elbows::slide_to(&mut path, to, &blocks, stub);
        }
        Some(([starts[start].1, goals[goal].1], path))
    })();
    match way {
        Some((sides, path)) => {
            let last = path.len() - 1;
            shape.points = vec![path[0], path[last]];
            shape.points.extend_from_slice(&path[1..last]);
            Some(sides)
        }
        None => {
            if given == [None, None] {
                shape.points.truncate(2);
            }
            None
        }
    }
}

/// Where on a thing an arrow to or from another meets it: the middle of
/// the side of it facing the other, touching it; and the way out of that
/// side.
pub fn side_towards(anchor: &Anchor, to: Point) -> (Point, (f32, f32)) {
    let (lx, ly) = turn_point(to, anchor.middle, -anchor.angle);
    let (dx, dy) = (lx - anchor.middle.0, ly - anchor.middle.1);
    let (hw, hh) = (anchor.half.0.max(1.0), anchor.half.1.max(1.0));
    let side = match dx.abs() / hw >= dy.abs() / hh {
        true if dx >= 0.0 => 1,
        true => 3,
        false if dy >= 0.0 => 2,
        false => 0,
    };
    side_point(anchor, side)
}

/// The middles of a thing's sides an arrow's end is put at, as its dots
/// are: top, right, bottom and left, across and down it from -1 to 1.
pub const PORTS: [(f32, f32); 4] = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];

/// Which side's middle an end stuck at a spot of a thing is at, if any.
pub fn port_of(u: f32, v: f32) -> Option<usize> {
    PORTS.iter().position(|&(pu, pv)| pu == u && pv == v)
}

/// The middle of a side of a thing, on its edge, and the way out of it.
pub fn side_point(anchor: &Anchor, side: usize) -> (Point, (f32, f32)) {
    let way = PORTS[side.min(3)];
    let (sin, cos) = anchor.angle.sin_cos();
    (anchor.at(way.0, way.1), (way.0 * cos - way.1 * sin, way.0 * sin + way.1 * cos))
}

/// An arrow from a thing back to itself: out of one side, round the
/// corner past the next, and into that one, as a state that stays itself
/// is drawn. Sides given in the order of `PORTS`, round the way it turns;
/// the second, if none, the same or across from the first, the one after
/// it.
pub fn route_loop(shape: &mut Shape, anchor: &Anchor, sides: [Option<usize>; 2]) {
    let first = sides[0].unwrap_or(1) % 4;
    let last = match sides[1] {
        Some(side) if side % 4 != first && side % 4 != (first + 2) % 4 => side % 4,
        _ => (first + 1) % 4,
    };
    let (start, out) = side_point(anchor, first);
    let (end, back) = side_point(anchor, last);
    // How far out it goes: some of how deep the box is, enough to be seen.
    let reach = (anchor.half.0.min(anchor.half.1) * 0.6).max(shape.stroke * 6.0 + 14.0);
    let leave = (start.0 + out.0 * reach, start.1 + out.1 * reach);
    let come = (end.0 + back.0 * reach, end.1 + back.1 * reach);
    // Round the corner between the two sides, as far out from it.
    let half = |way: (f32, f32)| way.0.abs() * anchor.half.0 + way.1.abs() * anchor.half.1;
    let corner = (
        anchor.middle.0 + out.0 * half(out) + back.0 * half(back) + (out.0 + back.0) * reach * 0.7,
        anchor.middle.1 + out.1 * half(out) + back.1 * half(back) + (out.1 + back.1) * reach * 0.7,
    );
    shape.points = vec![start, end, leave, corner, come];
    shape.elbow = false;
}

/// An arrow between the sides of two things, either side given or the
/// one facing the other: from the middle of one to the middle of the
/// other, bowed so as to leave and come into each square, as a curve
/// with its handles straight out of each side does.
pub fn route_sides(shape: &mut Shape, from: &Anchor, to: &Anchor, sides: [Option<usize>; 2]) {
    if sides == [None, None] {
        return route(shape, from, to);
    }
    let (start, out) = match sides[0] {
        Some(side) => side_point(from, side),
        None => side_towards(from, sides[1].map_or(to.middle, |side| side_point(to, side).0)),
    };
    let (end, into) = match sides[1] {
        Some(side) => side_point(to, side),
        None => side_towards(to, start),
    };
    bow(shape, (start, out), (end, into));
}

/// An arrow from one point to another, each on a side and with the way
/// out of that side, bowed so as to leave and come into each square.
fn bow(shape: &mut Shape, (start, out): (Point, (f32, f32)), (end, into): (Point, (f32, f32))) {
    let reach = (end.0 - start.0).hypot(end.1 - start.1) * 0.4;
    let through = ((start.0 + end.0) / 2.0 + 0.375 * reach * (out.0 + into.0), (start.1 + end.1) / 2.0 + 0.375 * reach * (out.1 + into.1));
    shape.points.truncate(2);
    shape.points[0] = start;
    shape.points[1] = end;
    shape.elbow = false;
    if segment(through, start, end) > 2.0 {
        shape.points.push(through);
    }
}

/// An arrow taken from the side of one thing nearest another to the side
/// of that nearest the first, bent so as to come into it square, as a
/// hand draws one between two boxes; straight where the two are in line.
pub fn route(shape: &mut Shape, from: &Anchor, to: &Anchor) {
    // Side to side where they are clear of each other across, as a map's
    // levels are, though one is well under the other; top to bottom where
    // they are clear down and not across; else the nearest sides.
    let gap = |a: f32, ha: f32, b: f32, hb: f32| (a - b).abs() - ha - hb;
    let (across, down) = (gap(from.middle.0, from.half.0, to.middle.0, to.half.0), gap(from.middle.1, from.half.1, to.middle.1, to.half.1));
    let toward = |anchor: &Anchor, other: Point| match (across > 8.0, down > 8.0) {
        (true, false) => (other.0, anchor.middle.1),
        (true, true) if across >= down * 0.6 => (other.0, anchor.middle.1),
        (false, true) => (anchor.middle.0, other.1),
        _ => other,
    };
    let (start, _) = side_towards(from, toward(from, to.middle));
    let (end, way) = side_towards(to, toward(to, from.middle));
    // What the curve is pulled towards: in line with its end, half way.
    let pull = match way.0.abs() >= way.1.abs() {
        true => ((start.0 + end.0) / 2.0, end.1),
        false => (end.0, (start.1 + end.1) / 2.0),
    };
    let through = ((start.0 + end.0 + 2.0 * pull.0) / 4.0, (start.1 + end.1 + 2.0 * pull.1) / 4.0);
    shape.points.truncate(2);
    shape.points[0] = start;
    shape.points[1] = end;
    shape.elbow = false;
    if segment(through, start, end) > 2.0 {
        shape.points.push(through);
    }
}

/// `p` turned by `by` radians, clockwise on the screen, about `about`.
pub fn turn_point(p: Point, about: Point, by: f32) -> Point {
    let (sin, cos) = by.sin_cos();
    let (dx, dy) = (p.0 - about.0, p.1 - about.1);
    (about.0 + dx * cos - dy * sin, about.1 + dx * sin + dy * cos)
}

/// The rectangle that holds another turned by `by` about `about`.
pub fn turned_around(place: Rect, about: Point, by: f32) -> Rect {
    let corners = [(place.x, place.y), (place.right(), place.y), (place.right(), place.bottom()), (place.x, place.bottom())].map(|(x, y)| turn_point((x as f32, y as f32), about, by));
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in corners {
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
    }
    let (x, y) = (left.floor() as i32, top.floor() as i32);
    Rect::new(x, y, right.ceil() as i32 - x, bottom.ceil() as i32 - y)
}

/// How many straight lines a bent one is drawn as.
const BENDS: usize = 48;

/// A self-contained, `Send + Sync` mask rasterization job for parallel batch
/// rendering of pure-mask shapes.
pub enum PureMaskJob {
    Outline { outline: Outline, bounds: Rect, grow: f32, color: u32, amount: u32, multiply: bool },
    Inks { bounds: Rect, inks: Vec<Ink>, color: u32, amount: u32, multiply: bool },
    FillPath { bounds: Rect, path: Vec<Point>, color: u32, amount: u32 },
    PenStrokes { bounds: Rect, strokes: Vec<(Point, Point, f32)>, color: u32, amount: u32 },
    PenPlain { bounds: Rect, points: Vec<Point>, half: f32, color: u32, amount: u32 },
}

impl PureMaskJob {
    #[inline]
    pub fn bounds(&self) -> Rect {
        match self {
            PureMaskJob::Outline { bounds, .. }
            | PureMaskJob::Inks { bounds, .. }
            | PureMaskJob::FillPath { bounds, .. }
            | PureMaskJob::PenStrokes { bounds, .. }
            | PureMaskJob::PenPlain { bounds, .. } => *bounds,
        }
    }

    pub fn run(&self) -> (Mask, u32, u32, bool) {
        match self {
            PureMaskJob::Outline { outline, bounds, grow, color, amount, multiply } => {
                (outline.rasterize(*bounds, *grow), *color, *amount, *multiply)
            }
            PureMaskJob::Inks { bounds, inks, color, amount, multiply } => {
                (lay_inks(*bounds, inks), *color, *amount, *multiply)
            }
            PureMaskJob::FillPath { bounds, path, color, amount } => {
                (fill_path(*bounds, path), *color, *amount, false)
            }
            PureMaskJob::PenStrokes { bounds, strokes, color, amount } => {
                let mut mask = Mask { bounds: *bounds, alpha: vec![0; bounds.w as usize * bounds.h as usize] };
                for &(a, b, half) in strokes {
                    stamp(&mut mask, a, b, half);
                }
                (mask, *color, *amount, false)
            }
            PureMaskJob::PenPlain { bounds, points, half, color, amount } => {
                let mut mask = Mask { bounds: *bounds, alpha: vec![0; bounds.w as usize * bounds.h as usize] };
                if points.len() == 1 {
                    stamp(&mut mask, points[0], points[0], *half);
                }
                for pair in points.windows(2) {
                    stamp(&mut mask, pair[0], pair[1], *half);
                }
                (mask, *color, *amount, false)
            }
        }
    }
}

/// The few numbers a shape's outline is worked out from, apart from the
/// shape, so that every core can be at it.
#[derive(Clone, Copy)]
pub struct Outline {
    tool: Tool,
    a: Point,
    b: Point,
    stroke: f32,
    filled: bool,
    /// The radius of each corner of a box: top left, top right, bottom
    /// right, bottom left.
    radii: [f32; 4],
    head: (f32, f32),
    heads: [bool; 2],
    ends: [u8; 2],
    dashed: bool,
    dotted: bool,
    disc: f32,
    curve: Option<[Point; BENDS + 1]>,
    /// Where a bent line is a head's length back from either end: the
    /// way it is going there is the way the head at that end points.
    backs: [Point; 2],
    /// How far a box or an oval is turned, and about where.
    angle: f32,
    about: Point,
    /// Where a box's or an oval's border lies on its edge.
    edge: u8,
}

impl Outline {
    /// How far a point is from a line, which if it is dashed is the
    /// dashes of it: each a little longer than the gap after it.
    fn shaft(&self, p: Point, from: Point, to: Point) -> f32 {
        let half = self.stroke / 2.0;
        let solid = segment(p, from, to) - half;
        let length = hypot_fast(to.0 - from.0, to.1 - from.1);
        if !(self.dashed || self.dotted) || length < 1.0 {
            return solid;
        }
        let along = ((p.0 - from.0) * (to.0 - from.0) + (p.1 - from.1) * (to.1 - from.1)) / length;
        if self.dotted {
            let across = ((p.0 - from.0) * (to.1 - from.1) - (p.1 - from.1) * (to.0 - from.0)).abs() / length;
            return self.dot(across, along, 0.0, length);
        }
        let (dash, gap) = (self.stroke * 2.5 + 4.0, self.stroke * 2.0 + 3.0);
        let into = along.rem_euclid(dash + gap);
        // Inside a gap, it is as far from the line as from the gap's
        // nearer end; inside a dash, the other way about.
        let outside = if into > dash { (into - dash).min(dash + gap - into) } else { -into.min(dash - into) };
        solid.max(outside)
    }

    /// The same of a bent line, less `trim` of it at either end, where
    /// an arrow's head is: the nearest of the short lines it is made of,
    /// and its dashes counted along all of them.
    fn bent(&self, p: Point, curve: &[Point; BENDS + 1], trim: (f32, f32)) -> f32 {
        let half = self.stroke / 2.0;
        let mut lengths = [0.0f32; BENDS];
        let mut whole = 0.0f32;
        for i in 0..BENDS {
            let l = hypot_fast(curve[i + 1].0 - curve[i].0, curve[i + 1].1 - curve[i].1);
            lengths[i] = l;
            whole += l;
        }
        let (first, last) = (trim.0.min(whole / 2.0), whole - trim.1.min(whole / 2.0));
        let (dash, gap) = (self.stroke * 2.5 + 4.0, self.stroke * 2.0 + 3.0);
        let (mut nearest, mut gone) = (f32::MAX, 0.0f32);
        for i in 0..BENDS {
            let length = lengths[i];
            let (begins, ends) = (gone, gone + length);
            gone = ends;
            if ends <= first || begins >= last || length <= 0.0 {
                continue;
            }
            let (p0, p1) = (curve[i], curve[i + 1]);
            let inv = 1.0 / length;
            let at = |along: f32| (p0.0 + (p1.0 - p0.0) * along * inv, p0.1 + (p1.1 - p0.1) * along * inv);
            let (from, to) = (at((first - begins).max(0.0)), at((last - begins).min(length)));
            let mut far = segment(p, from, to) - half;
            let run = hypot_fast(to.0 - from.0, to.1 - from.1).max(1e-3);
            if self.dotted {
                let along = ((p.0 - from.0) * (to.0 - from.0) + (p.1 - from.1) * (to.1 - from.1)) / run;
                let across = ((p.0 - from.0) * (to.1 - from.1) - (p.1 - from.1) * (to.0 - from.0)).abs() / run;
                far = self.dot(across, along, begins.max(first) - first, run);
            } else if self.dashed {
                let along = (((p.0 - from.0) * (to.0 - from.0) + (p.1 - from.1) * (to.1 - from.1)) / run).clamp(0.0, run);
                let into = (begins.max(first) - first + along).rem_euclid(dash + gap);
                far = far.max(if into > dash { (into - dash).min(dash + gap - into) } else { -into.min(dash - into) });
            }
            nearest = nearest.min(far);
        }
        nearest
    }

    /// How far a point is from the nearest of the dots a dotted line is
    /// drawn as: `across` the line from it and `along` a stretch of it
    /// `length` long, which begins `offset` along the whole line, so that
    /// the dots keep their spacing from one stretch to the next.
    fn dot(&self, across: f32, along: f32, offset: f32, length: f32) -> f32 {
        let gap = self.stroke * 2.2 + 2.0;
        let nearest = (((along + offset) / gap).round() * gap - offset).clamp(0.0, length);
        hypot_fast(across, along - nearest) - self.stroke / 2.0
    }

    /// How far a point is from the head at one end of a line, of the
    /// kind it is: its tip, and the way the line goes as it comes to it.
    /// And how much of the line to leave out at that end, under it.
    fn tip(&self, p: Point, style: u8, tip: Point, way: (f32, f32)) -> (f32, f32) {
        let (head, wide) = self.head;
        let half = self.stroke / 2.0;
        let (dx, dy) = way;
        let back = |by: f32| (tip.0 - dx * by, tip.1 - dy * by);
        let side = |at: Point, by: f32| (at.0 - dy * by, at.1 + dx * by);
        let base = back(head);
        match style {
            OPEN_HEAD => (segment(p, tip, side(base, wide)).min(segment(p, tip, side(base, -wide))) - half, half),
            HOLLOW_HEAD => (triangle(p, tip, side(base, wide), side(base, -wide)).abs() - half, head),
            DOT_HEAD => (hypot_fast(p.0 - tip.0, p.1 - tip.1) - wide * 0.75, 0.0),
            RING_HEAD => {
                let (radius, middle) = (wide * 0.75, back(wide * 0.75));
                ((hypot_fast(p.0 - middle.0, p.1 - middle.1) - radius).abs() - half, 2.0 * radius)
            }
            DIAMOND_HEAD => {
                let (middle, far) = (back(head * 0.55), back(head * 1.1));
                (triangle(p, tip, side(middle, wide * 0.8), far).min(triangle(p, tip, far, side(middle, -wide * 0.8))) - 0.6, head)
            }
            BAR_HEAD => (segment(p, side(tip, wide), side(tip, -wide)) - half, 0.0),
            CROSS_HEAD => {
                let (middle, arm) = (back(head * 0.5), wide * 0.75);
                let ends = |s: f32| ((middle.0 - dx * arm - dy * arm * s, middle.1 - dy * arm + dx * arm * s), (middle.0 + dx * arm + dy * arm * s, middle.1 + dy * arm - dx * arm * s));
                let ((a, b), (c, d)) = (ends(1.0), ends(-1.0));
                (segment(p, a, b).min(segment(p, c, d)) - half, head * 0.5)
            }
            HOLLOW_DIAMOND_HEAD => {
                let (middle, far) = (back(head * 0.55), back(head * 1.1));
                (triangle(p, tip, side(middle, wide * 0.8), far).min(triangle(p, tip, far, side(middle, -wide * 0.8))).abs() - half, head * 1.1)
            }
            // The crow's feet: a bar or two across near the end, a ring
            // further back with the line stopped either side of it, and
            // the foot itself spread out to the end.
            ONE_HEAD..=ZERO_MANY_HEAD => {
                let (long, spread) = (head * 1.3, wide * 1.4);
                let bar = |at: f32| segment(p, side(back(at), spread), side(back(at), -spread));
                let foot = matches!(style, ONE_MANY_HEAD | ZERO_MANY_HEAD);
                let ring = matches!(style, ZERO_ONE_HEAD | ZERO_MANY_HEAD);
                let mut near = match style {
                    ONE_HEAD => bar(long * 0.35).min(bar(long * 0.6)),
                    ZERO_ONE_HEAD => bar(long * 0.35),
                    ONE_MANY_HEAD => bar(long * 0.95),
                    _ => f32::MAX,
                };
                if foot {
                    let root = back(long * 0.7);
                    near = near.min(segment(p, root, side(tip, spread))).min(segment(p, root, side(tip, -spread)));
                }
                if ring {
                    let (radius, middle) = (spread * 0.55, back(long * 0.95 + spread * 0.55));
                    near = near.min((hypot_fast(p.0 - middle.0, p.1 - middle.1) - radius).abs());
                    // The line on to the end, the other side of the ring.
                    near = near.min(segment(p, tip, back(long * 0.95)));
                    return (near - half, long * 0.95 + spread * 1.1);
                }
                (near - half, 0.0)
            }
            // A head at an end: its point there, its barbs back along the
            // line. The line stops inside it, where its round end would
            // otherwise blunt the point.
            _ => (triangle(p, tip, side(base, wide), side(base, -wide)) - 0.6, head * 0.8),
        }
    }
}

impl Outline {
    /// How far a point is from the outline: negative inside, and nought
    /// on the edge. Not for pen strokes, which are too many lines to ask
    /// of every pixel.
    fn distance(&self, x: f32, y: f32) -> f32 {
        // Turned, the point is taken round the other way, onto it unturned.
        let (x, y) = if self.angle != 0.0 { turn_point((x, y), self.about, -self.angle) } else { (x, y) };
        let (a, b) = (self.a, self.b);
        let half = self.stroke / 2.0;
        match self.tool {
            Tool::Line | Tool::Arrow => {
                let p = (x, y);
                let way = |tip: Point, from: Point| {
                    let length = hypot_fast(tip.0 - from.0, tip.1 - from.1).max(1e-3);
                    ((tip.0 - from.0) / length, (tip.1 - from.1) / length)
                };
                let (to_b, to_a) = match self.curve {
                    Some(_) => (way(b, self.backs[1]), way(a, self.backs[0])),
                    None => (way(b, a), way(a, b)),
                };
                let length = hypot_fast(b.0 - a.0, b.1 - a.1);
                if self.curve.is_none() && length < 0.5 {
                    return self.shaft(p, a, b);
                }
                let (mut nearest, mut trim) = (f32::MAX, (0.0, 0.0));
                if self.heads[1] {
                    let (far, cut) = self.tip(p, self.ends[1], b, to_b);
                    (nearest, trim.1) = (nearest.min(far), cut);
                }
                if self.heads[0] {
                    let (far, cut) = self.tip(p, self.ends[0], a, to_a);
                    (nearest, trim.0) = (nearest.min(far), cut);
                }
                match &self.curve {
                    Some(curve) => nearest.min(self.bent(p, curve, trim)),
                    None => {
                        let (dx, dy) = to_b;
                        nearest.min(self.shaft(p, (a.0 + dx * trim.0, a.1 + dy * trim.0), (b.0 - dx * trim.1, b.1 - dy * trim.1)))
                    }
                }
            }
            Tool::Rect | Tool::Ellipse => {
                let (left, top, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                let (px, py, hw, hh) = (x - left - w / 2.0, y - top - h / 2.0, w / 2.0, h / 2.0);
                // Each corner no rounder than half the shorter side.
                let radii = self.radii.map(|radius| radius.min(hw).min(hh).max(0.0));
                let inside = match self.tool {
                    Tool::Rect => round_box(px, py, hw, hh, corner_of(px, py, radii)),
                    _ => ellipse(px, py, hw, hh),
                };
                if self.filled {
                    return inside - half;
                }
                // The border moved in or out by half its width, to lie
                // inside the edge or outside it.
                let band = match self.edge {
                    INSIDE => inside + half,
                    OUTSIDE => inside - half,
                    _ => inside,
                };
                let solid = band.abs() - half;
                if !(self.dashed || self.dotted) {
                    return solid;
                }
                // Dashes and dots counted along the edge, spaced to go
                // round it a whole number of times.
                let (along, whole) = match self.tool {
                    Tool::Rect => perimeter_along(px, py, hw, hh, radii),
                    _ => {
                        let turn = (py / hh.max(0.5)).atan2(px / hw.max(0.5)) + std::f32::consts::PI;
                        (turn * (hw + hh) / 2.0, std::f32::consts::TAU * (hw + hh) / 2.0)
                    }
                };
                if self.dotted {
                    let gap = self.stroke * 2.2 + 2.0;
                    let gap = whole / (whole / gap).round().max(1.0);
                    let nearest = (along / gap).round() * gap;
                    return band.abs().hypot(along - nearest) - half;
                }
                let period = self.stroke * 4.5 + 7.0;
                let period = whole / (whole / period).round().max(1.0);
                let dash = period * 0.55;
                let into = along.rem_euclid(period);
                let outside = if into > dash { (into - dash).min(period - into) } else { -into.min(dash - into) };
                solid.max(outside)
            }
            Tool::Counter => {
                let radius = self.disc;
                let disc = hypot_fast(x - a.0, y - a.1) - radius;
                let length = hypot_fast(b.0 - a.0, b.1 - a.1);
                if length < radius * 1.4 {
                    return disc;
                }
                // A tail from the disc to what it points at.
                let (dx, dy) = ((b.0 - a.0) / length, (b.1 - a.1) / length);
                let wide = radius * 0.55;
                disc.min(triangle((x, y), b, (a.0 - dy * wide, a.1 + dx * wide), (a.0 + dy * wide, a.1 - dx * wide)) - 0.6)
            }
            _ => f32::MAX,
        }
    }

    /// Rasterizes this outline (grown outward by `grow` pixels) over `bounds`.
    /// Uses exact scanline fast paths for common axis-aligned rects, ellipses,
    /// and solid straight/bent lines & arrows, falling back to `covered()`.
    fn rasterize(&self, bounds: Rect, grow: f32) -> Mask {
        let (w, h) = (bounds.w.max(0) as usize, bounds.h.max(0) as usize);
        if w == 0 || h == 0 {
            return Mask { bounds, alpha: Vec::new() };
        }
        if self.angle == 0.0 && !self.dashed && !self.dotted {
            match self.tool {
                Tool::Rect => return self.rasterize_rect(bounds, grow),
                Tool::Ellipse => return self.rasterize_ellipse(bounds, grow),
                Tool::Line | Tool::Arrow => return self.rasterize_line(bounds, grow),
                _ => {}
            }
        }
        if self.angle != 0.0 {
            let (sin, cos) = (-self.angle).sin_cos();
            let about = self.about;
            let flat = Outline { angle: 0.0, ..*self };
            return covered(bounds, move |x, y| {
                let (dx, dy) = (x - about.0, y - about.1);
                flat.distance(about.0 + dx * cos - dy * sin, about.1 + dx * sin + dy * cos) - grow
            });
        }
        let outline = *self;
        covered(bounds, move |x, y| outline.distance(x, y) - grow)
    }

    /// Exact fast rasterizer for axis-aligned solid rectangles (filled or stroked).
    fn rasterize_rect(&self, bounds: Rect, grow: f32) -> Mask {
        let width = bounds.w as usize;
        let height = bounds.h as usize;
        let mut alpha = vec![0u8; width * height];
        let (a, b) = (self.a, self.b);
        let (left, top, rw, rh) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
        let (hw, hh) = (rw * 0.5, rh * 0.5);
        let (cx, cy) = (left + hw, top + hh);
        let half = self.stroke * 0.5;
        let radii = self.radii.map(|r| r.min(hw).min(hh).max(0.0));
        let bx = bounds.x;
        let by = bounds.y;
        let wi = bounds.w;

        if self.filled {
            let pad = half + grow;
            let eff_hw = hw + pad;
            let eff_hh = hh + pad;
            let row_fn = |(row, line): (usize, &mut [u8])| {
                let py = (by + row as i32) as f32 + 0.5 - cy;
                let ay = py.abs();
                if ay > eff_hh + 0.5 {
                    return;
                }
                let (rl, rr) = if py < 0.0 { (radii[0], radii[1]) } else { (radii[3], radii[2]) };
                let x_out_l = ((cx - eff_hw - 1.0).floor() as i32 - bx).clamp(0, wi) as usize;
                let x_out_r = ((cx + eff_hw + 1.0).ceil() as i32 - bx).clamp(x_out_l as i32, wi) as usize;
                if x_out_l >= x_out_r {
                    return;
                }
                // Regions where corners curve (only when ay > hh - r).
                let left_end = if ay > hh - rl {
                    ((cx - (hw - rl)).ceil() as i32 - bx).clamp(x_out_l as i32, x_out_r as i32) as usize
                } else {
                    ((cx - eff_hw + 1.0).ceil() as i32 - bx).clamp(x_out_l as i32, x_out_r as i32) as usize
                };
                let right_start = if ay > hh - rr {
                    ((cx + (hw - rr)).floor() as i32 - bx).clamp(left_end as i32, x_out_r as i32) as usize
                } else {
                    ((cx + eff_hw - 1.0).floor() as i32 - bx).clamp(left_end as i32, x_out_r as i32) as usize
                };
                for col in x_out_l..left_end {
                    let px = (bx + col as i32) as f32 + 0.5 - cx;
                    let r = if px < 0.0 { rl } else { rr };
                    let far = round_box(px, py, hw, hh, r) - pad;
                    line[col] = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                }
                if left_end < right_start {
                    let far = ay - eff_hh;
                    let val = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                    if val > 0 {
                        line[left_end..right_start].fill(val);
                    }
                }
                for col in right_start..x_out_r {
                    let px = (bx + col as i32) as f32 + 0.5 - cx;
                    let r = if px < 0.0 { rl } else { rr };
                    let far = round_box(px, py, hw, hh, r) - pad;
                    line[col] = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                }
            };
            if alpha.len() >= 1 << 15 {
                alpha.par_chunks_mut(width).enumerate().for_each(row_fn);
            } else {
                alpha.chunks_mut(width).enumerate().for_each(row_fn);
            }
            return Mask { bounds, alpha };
        }

        // Stroked rectangle (solid border).
        let eff_half = half + grow;
        let shift = match self.edge {
            INSIDE => half,
            OUTSIDE => -half,
            _ => 0.0,
        };
        let out_reach = eff_half - shift + 0.5;
        let in_reach = eff_half + shift + 0.5;
        let eval = |px: f32, py: f32, r: f32| -> u8 {
            let inside = round_box(px, py, hw, hh, r);
            let far = (inside + shift).abs() - eff_half;
            ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8
        };
        let row_fn = |(row, line): (usize, &mut [u8])| {
            let py = (by + row as i32) as f32 + 0.5 - cy;
            let ay = py.abs();
            if ay > hh + out_reach + 0.5 {
                return;
            }
            let (rl, rr) = if py < 0.0 { (radii[0], radii[1]) } else { (radii[3], radii[2]) };
            let x_out_l = ((cx - hw - out_reach - 1.0).floor() as i32 - bx).clamp(0, wi) as usize;
            let x_out_r = ((cx + hw + out_reach + 1.0).ceil() as i32 - bx).clamp(x_out_l as i32, wi) as usize;
            if x_out_l >= x_out_r {
                return;
            }
            let corner_l = rl.max(in_reach + 1.0);
            let corner_r = rr.max(in_reach + 1.0);
            let mid_l = ((cx - (hw - corner_l)).ceil() as i32 - bx).clamp(x_out_l as i32, x_out_r as i32) as usize;
            let mid_r = ((cx + (hw - corner_r)).floor() as i32 - bx).clamp(mid_l as i32, x_out_r as i32) as usize;
            for col in x_out_l..mid_l {
                let px = (bx + col as i32) as f32 + 0.5 - cx;
                line[col] = eval(px, py, if px < 0.0 { rl } else { rr });
            }
            if mid_l < mid_r {
                // Strictly inside horizontal straight band: distance depends only on ay.
                if ay >= hh - in_reach - 0.5 {
                    let far = (ay - hh + shift).abs() - eff_half;
                    let val = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                    if val > 0 {
                        line[mid_l..mid_r].fill(val);
                    }
                }
                // Otherwise hollow interior: stays 0!
            }
            for col in mid_r..x_out_r {
                let px = (bx + col as i32) as f32 + 0.5 - cx;
                line[col] = eval(px, py, if px < 0.0 { rl } else { rr });
            }
        };
        if alpha.len() >= 1 << 15 {
            alpha.par_chunks_mut(width).enumerate().for_each(row_fn);
        } else {
            alpha.chunks_mut(width).enumerate().for_each(row_fn);
        }
        Mask { bounds, alpha }
    }

    /// Exact fast rasterizer for axis-aligned solid ellipses (filled or stroked).
    fn rasterize_ellipse(&self, bounds: Rect, grow: f32) -> Mask {
        let width = bounds.w as usize;
        let height = bounds.h as usize;
        let mut alpha = vec![0u8; width * height];
        let (a, b) = (self.a, self.b);
        let (left, top, rw, rh) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
        let (hw, hh) = (rw * 0.5, rh * 0.5);
        let (cx, cy) = (left + hw, top + hh);
        let (rx, ry) = (hw.max(0.5), hh.max(0.5));
        let (inv_rx, inv_ry) = (1.0 / rx, 1.0 / ry);
        let (inv_rx2, inv_ry2) = (inv_rx * inv_rx, inv_ry * inv_ry);
        let min_r = rx.min(ry);
        let half = self.stroke * 0.5;
        let eff_half = half + grow;
        let filled = self.filled;
        let shift = match self.edge {
            INSIDE => half,
            OUTSIDE => -half,
            _ => 0.0,
        };
        let pad_out = if filled { eff_half + 1.0 } else { (eff_half - shift).max(0.0) + 1.0 };
        let pad_in = if filled { (0.5 - eff_half).max(0.0) + 1.0 } else { eff_half + shift + 1.0 };
        let k_in = 1.0 - pad_in / min_r;
        let k_in2 = if k_in > 0.0 { k_in * k_in } else { -1.0 };
        let bx = bounds.x;
        let by = bounds.y;
        let wi = bounds.w;

        let eval = |px: f32, y_nr2: f32, y_sl2: f32| -> u8 {
            let x_nr = px * inv_rx;
            let outward = (x_nr * x_nr + y_nr2).sqrt();
            let x_sl = px * inv_rx2;
            let slope = (x_sl * x_sl + y_sl2).sqrt();
            let inside = if slope < 1e-6 { -min_r } else { outward * (outward - 1.0) / slope };
            let far = if filled { inside - eff_half } else { (inside + shift).abs() - eff_half };
            ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8
        };

        let row_fn = |(row, line): (usize, &mut [u8])| {
            let py = (by + row as i32) as f32 + 0.5 - cy;
            let ay = py.abs();
            if ay > ry + pad_out + 0.5 {
                return;
            }
            let y_clamped = (ay - pad_out).max(0.0) * inv_ry;
            let x_outer = if y_clamped >= 1.0 { pad_out } else { rx * (1.0 - y_clamped * y_clamped).sqrt() + pad_out };
            let x_out_l = ((cx - x_outer - 1.0).floor() as i32 - bx).clamp(0, wi) as usize;
            let x_out_r = ((cx + x_outer + 1.0).ceil() as i32 - bx).clamp(x_out_l as i32, wi) as usize;
            if x_out_l >= x_out_r {
                return;
            }
            let y_nr = py * inv_ry;
            let y_nr2 = y_nr * y_nr;
            let y_sl = py * inv_ry2;
            let y_sl2 = y_sl * y_sl;
            if k_in2 > 0.0 && y_nr2 < k_in2 {
                let x_in = rx * (k_in2 - y_nr2).sqrt();
                let in_l = ((cx - x_in).ceil() as i32 - bx).clamp(x_out_l as i32, x_out_r as i32) as usize;
                let in_r = ((cx + x_in).floor() as i32 - bx).clamp(in_l as i32, x_out_r as i32) as usize;
                for col in x_out_l..in_l {
                    line[col] = eval((bx + col as i32) as f32 + 0.5 - cx, y_nr2, y_sl2);
                }
                if filled && in_l < in_r {
                    line[in_l..in_r].fill(255);
                }
                for col in in_r..x_out_r {
                    line[col] = eval((bx + col as i32) as f32 + 0.5 - cx, y_nr2, y_sl2);
                }
            } else {
                for col in x_out_l..x_out_r {
                    line[col] = eval((bx + col as i32) as f32 + 0.5 - cx, y_nr2, y_sl2);
                }
            }
        };
        if alpha.len() >= 1 << 15 {
            alpha.par_chunks_mut(width).enumerate().for_each(row_fn);
        } else {
            alpha.chunks_mut(width).enumerate().for_each(row_fn);
        }
        Mask { bounds, alpha }
    }

    /// Exact fast rasterizer for solid straight or bent lines & arrows:
    /// stamps each shaft segment only over its tight capsule x-span and
    /// each active head only over its tight bounding box.
    fn rasterize_line(&self, bounds: Rect, grow: f32) -> Mask {
        let mut mask = Mask { bounds, alpha: vec![0u8; bounds.w as usize * bounds.h as usize] };
        let (a, b) = (self.a, self.b);
        let half = self.stroke * 0.5 + grow;
        let way = |tip: Point, from: Point| {
            let length = hypot_fast(tip.0 - from.0, tip.1 - from.1).max(1e-3);
            ((tip.0 - from.0) / length, (tip.1 - from.1) / length)
        };
        let (to_b, to_a) = match self.curve {
            Some(_) => (way(b, self.backs[1]), way(a, self.backs[0])),
            None => (way(b, a), way(a, b)),
        };
        if self.curve.is_none() && hypot_fast(b.0 - a.0, b.1 - a.1) < 0.5 {
            stamp_weighted(&mut mask, a, b, half, 1.0);
            return mask;
        }
        let mut trim = (0.0f32, 0.0f32);
        let (head_len, head_wide) = self.head;
        for (end, tip, dir) in [(1usize, b, to_b), (0usize, a, to_a)] {
            if !self.heads[end] {
                continue;
            }
            let style = self.ends[end];
            let (dx, dy) = dir;
            let back = |by: f32| (tip.0 - dx * by, tip.1 - dy * by);
            let side = |at: Point, by: f32| (at.0 - dy * by, at.1 + dx * by);
            // Fast tight bounding box + precomputed vertices for the common filled/open/hollow triangle heads.
            if matches!(style, FILLED_HEAD | OPEN_HEAD | HOLLOW_HEAD) {
                let base = back(head_len);
                let w1 = side(base, head_wide);
                let w2 = side(base, -head_wide);
                let cut = match style {
                    OPEN_HEAD => self.stroke * 0.5,
                    HOLLOW_HEAD => head_len,
                    _ => head_len * 0.8,
                };
                if end == 1 { trim.1 = cut } else { trim.0 = cut }
                let pad = match style {
                    FILLED_HEAD => 1.6 + grow,
                    _ => half + 1.5,
                };
                let min_x = tip.0.min(w1.0).min(w2.0) - pad;
                let max_x = tip.0.max(w1.0).max(w2.0) + pad;
                let min_y = tip.1.min(w1.1).min(w2.1) - pad;
                let max_y = tip.1.max(w1.1).max(w2.1) + pad;
                let box_rect = Rect::new(
                    min_x.floor() as i32,
                    min_y.floor() as i32,
                    (max_x.ceil() - min_x.floor()) as i32 + 1,
                    (max_y.ceil() - min_y.floor()) as i32 + 1,
                ).intersect(bounds);
                if box_rect.is_empty() {
                    continue;
                }
                if style == OPEN_HEAD {
                    stamp_weighted(&mut mask, tip, w1, half, 1.0);
                    stamp_weighted(&mut mask, tip, w2, half, 1.0);
                } else {
                    // Precompute triangle edge vectors and inverse lengths once per arrowhead.
                    let (e0x, e0y) = (w1.0 - tip.0, w1.1 - tip.1);
                    let (e1x, e1y) = (w2.0 - w1.0, w2.1 - w1.1);
                    let (e2x, e2y) = (tip.0 - w2.0, tip.1 - w2.1);
                    let inv0 = 1.0 / (e0x * e0x + e0y * e0y).max(1e-6);
                    let inv1 = 1.0 / (e1x * e1x + e1y * e1y).max(1e-6);
                    let inv2 = 1.0 / (e2x * e2x + e2y * e2y).max(1e-6);
                    let turn = ((w1.0 - tip.0) * (tip.1 - w2.1) - (w1.1 - tip.1) * (tip.0 - w2.0)).signum();
                    let hollow = style == HOLLOW_HEAD;
                    for y in box_rect.y..box_rect.bottom() {
                        let py = y as f32 + 0.5;
                        let row = &mut mask.alpha[((y - bounds.y) * bounds.w + box_rect.x - bounds.x) as usize..][..box_rect.w as usize];
                        for (col, cover) in row.iter_mut().enumerate() {
                            let px = (box_rect.x + col as i32) as f32 + 0.5;
                            let (v0x, v0y) = (px - tip.0, py - tip.1);
                            let a0 = ((v0x * e0x + v0y * e0y) * inv0).clamp(0.0, 1.0);
                            let (q0x, q0y) = (v0x - e0x * a0, v0y - e0y * a0);
                            let d0 = q0x * q0x + q0y * q0y;
                            let s0 = turn * (v0x * e0y - v0y * e0x);

                            let (v1x, v1y) = (px - w1.0, py - w1.1);
                            let a1 = ((v1x * e1x + v1y * e1y) * inv1).clamp(0.0, 1.0);
                            let (q1x, q1y) = (v1x - e1x * a1, v1y - e1y * a1);
                            let d1 = q1x * q1x + q1y * q1y;
                            let s1 = turn * (v1x * e1y - v1y * e1x);

                            let (v2x, v2y) = (px - w2.0, py - w2.1);
                            let a2 = ((v2x * e2x + v2y * e2y) * inv2).clamp(0.0, 1.0);
                            let (q2x, q2y) = (v2x - e2x * a2, v2y - e2y * a2);
                            let d2 = q2x * q2x + q2y * q2y;
                            let s2 = turn * (v2x * e2y - v2y * e2x);

                            let nearest = d0.min(d1).min(d2).sqrt();
                            let within = s0.min(s1).min(s2);
                            let tri = -nearest * within.signum();
                            let far = if hollow { tri.abs() - half } else { tri - 0.6 - grow };
                            let c = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                            if c > *cover {
                                *cover = c;
                            }
                        }
                    }
                }
                continue;
            }
            let (_, cut) = self.tip(tip, style, tip, dir);
            if end == 1 { trim.1 = cut } else { trim.0 = cut }
            let head_reach = head_len.max(head_wide) * 2.5 + half + 3.0;
            let box_rect = Rect::new(
                (tip.0 - head_reach).floor() as i32,
                (tip.1 - head_reach).floor() as i32,
                (head_reach * 2.0).ceil() as i32 + 1,
                (head_reach * 2.0).ceil() as i32 + 1,
            ).intersect(bounds);
            for y in box_rect.y..box_rect.bottom() {
                let py = y as f32 + 0.5;
                let row = &mut mask.alpha[((y - bounds.y) * bounds.w + box_rect.x - bounds.x) as usize..][..box_rect.w as usize];
                for (col, cover) in row.iter_mut().enumerate() {
                    let px = (box_rect.x + col as i32) as f32 + 0.5;
                    let (far, _) = self.tip((px, py), style, tip, dir);
                    let c = ((0.5 - (far - grow)).clamp(0.0, 1.0) * 255.0) as u8;
                    if c > *cover {
                        *cover = c;
                    }
                }
            }
        }
        match &self.curve {
            None => {
                let (dx, dy) = to_b;
                stamp_weighted(&mut mask, (a.0 + dx * trim.0, a.1 + dy * trim.0), (b.0 - dx * trim.1, b.1 - dy * trim.1), half, 1.0);
            }
            Some(curve) => {
                let mut lengths = [0.0f32; BENDS];
                let mut whole = 0.0f32;
                for i in 0..BENDS {
                    let l = hypot_fast(curve[i + 1].0 - curve[i].0, curve[i + 1].1 - curve[i].1);
                    lengths[i] = l;
                    whole += l;
                }
                let (first, last) = (trim.0.min(whole * 0.5), whole - trim.1.min(whole * 0.5));
                let mut gone = 0.0f32;
                for i in 0..BENDS {
                    let length = lengths[i];
                    let (begins, ends) = (gone, gone + length);
                    gone = ends;
                    if ends <= first || begins >= last || length <= 0.0 {
                        continue;
                    }
                    let (p0, p1) = (curve[i], curve[i + 1]);
                    let inv = 1.0 / length;
                    let at = |along: f32| (p0.0 + (p1.0 - p0.0) * along * inv, p0.1 + (p1.1 - p0.1) * along * inv);
                    stamp_weighted(&mut mask, at((first - begins).max(0.0)), at((last - begins).min(length)), half, 1.0);
                }
            }
        }
        mask
    }
}

impl Shape {
    /// How much of each pixel it covers, worked out the first time it is
    /// asked for and kept until the shape changes.
    fn mask(&self) -> Rc<Mask> {
        if let Some(mask) = self.mask.borrow().as_ref() {
            return mask.clone();
        }
        // A box or an oval turned covers what its corners turned do.
        let bounds = match self.tool {
            Tool::Rect | Tool::Ellipse if self.angle != 0.0 => turned_around(self.extent(), self.centre_of_frame(), self.angle),
            _ => self.extent(),
        };
        let (bounds, cut) = seen_part(bounds);
        let started = std::time::Instant::now();
        let mask = match self.tool {
            _ if self.has_form() => self.form_mask(bounds),
            _ if self.sketched() => self.sketch_mask(bounds),
            Tool::Pen if self.sketch => {
                let mut mask = Mask { bounds, alpha: vec![0; bounds.w as usize * bounds.h as usize] };
                for (a, b, half) in self.pen_strokes() {
                    stamp(&mut mask, a, b, half);
                }
                mask
            }
            Tool::Marker if self.highlighter => lay_inks(bounds, &[self.marker_ink()]),
            Tool::Pen | Tool::Marker => {
                let mut mask = Mask { bounds, alpha: vec![0; bounds.w as usize * bounds.h as usize] };
                let half = self.line_width() / 2.0;
                if self.points.len() == 1 {
                    stamp(&mut mask, self.points[0], self.points[0], half);
                }
                for pair in self.points.windows(2) {
                    stamp(&mut mask, pair[0], pair[1], half);
                }
                mask
            }
            _ => {
                let outline = self.outline();
                outline.rasterize(bounds, 0.0)
            }
        };
        made(started, &MASKS_MADE, bounds);
        let mask = Rc::new(mask);
        if !cut {
            *self.mask.borrow_mut() = Some(mask.clone());
        }
        mask
    }

    /// The edge of white round a line that has one: its outline, grown
    /// all round. Kept as the inside of a box is, which a line has none of.
    fn halo_mask(&self) -> Rc<Mask> {
        if let Some(mask) = self.inside.borrow().as_ref() {
            return mask.clone();
        }
        let grow = self.halo_width();
        let (bounds, cut) = seen_part(self.extent());
        let mask = match self.sketched() {
            // Drawn by hand: its strokes, each made wider.
            true => {
                let mut wide = self.clone();
                (wide.stroke, wide.halo) = (self.stroke + 2.0 * grow, false);
                wide.sketch_mask(bounds)
            }
            false => {
                let outline = self.outline();
                outline.rasterize(bounds, grow)
            }
        };
        let mask = Rc::new(mask);
        if !cut {
            *self.inside.borrow_mut() = Some(mask.clone());
        }
        mask
    }

    /// The strokes of a box, an oval, a line or an arrow drawn by hand.
    fn sketch_mask(&self, bounds: Rect) -> Mask {
        lay_inks(bounds, &self.sketch_strokes())
    }

    /// A run of points drawn by hand in one go, as a pen does: its middle
    /// wanders a little either side on slow waves, its width swells and
    /// thins, and a closed one starts partway along, goes on a little past
    /// where it began and eases on and off the paper there, so that the
    /// join shows no lump. Worked out at its own size, larger as it is
    /// drawn larger, so that zoomed in it is the same drawing.
    pub(super) fn ink(&self, path: &[Point], closed: bool, half: f32, salt: u32) -> Ink {
        let scale = self.scale.max(1e-3);
        let mut wobble = self.wobbler(salt);
        // Slow waves, with phases from what it is called: a sum of three,
        // as smooth noise along it.
        let phases: [f32; 6] = std::array::from_fn(|_| wobble(std::f32::consts::PI));
        let wave = |at: f32, set: usize| {
            let d = at / scale;
            0.5 * (d / 47.0 + phases[set * 3]).sin() + 0.3 * (d / 23.0 + phases[set * 3 + 1]).sin() + 0.2 * (d / 11.0 + phases[set * 3 + 2]).sin()
        };
        let mut path: Vec<Point> = path.to_vec();
        if closed && path.len() > 2 {
            if path.first() == path.last() {
                path.pop();
            }
            // Begun a little way along, round, and on a little past it.
            let start = ((0.15 + wobble(0.1).abs()) * path.len() as f32) as usize % path.len();
            path.rotate_left(start);
            let round = length_of(&path) + distance(path[path.len() - 1], path[0]);
            let over = (half * 6.0).max(7.0 * scale).min(round * 0.12);
            let mut gone = 0.0;
            let mut more = vec![path[0]];
            for at in 1..path.len() {
                let (a, b) = (path[at - 1], path[at]);
                let long = distance(a, b);
                if gone + long >= over {
                    let t = (over - gone) / long.max(1e-6);
                    more.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                    break;
                }
                more.push(b);
                gone += long;
            }
            path.extend(more);
        }
        let line = resample(&path, 3.0 * scale);
        let (_, _, w, h) = self.frame();
        // So far either side: a couple of pixels at its own size, less for
        // a thin line or a small shape, more in the Sketchy look.
        // Neat, hardly at all; loose, twice as far.
        let most = if self.rounded { 1.5 } else { 2.2 };
        let amp = (half * 1.4).max(0.8 * scale).min(most * scale).min(w.max(h).max(1.0) * 0.03 + 0.3 * scale) * self.wander();
        let total = length_of(&line);
        let mut points = Vec::with_capacity(line.len());
        let mut halves = Vec::with_capacity(line.len());
        let mut gone = 0.0;
        for at in 0..line.len() {
            if at > 0 {
                gone += distance(line[at - 1], line[at]);
            }
            let (a, b) = (line[at.saturating_sub(1)], line[(at + 1).min(line.len() - 1)]);
            let long = distance(a, b).max(1e-6);
            let (nx, ny) = (-(b.1 - a.1) / long, (b.0 - a.0) / long);
            let off = wave(gone, 0) * amp;
            points.push((line[at].0 + nx * off, line[at].1 + ny * off));
            // The pen eases on and off the paper: at the join of a closed
            // one, and a little at either end of an open one.
            let ease = if closed { (half * 8.0).min(total / 4.0) } else { (half * 5.0).min(total / 5.0) }.max(1e-3);
            let k = (gone.min(total - gone) / ease).clamp(0.0, 1.0);
            let lift = if closed { 0.45 + 0.55 * k } else { 0.6 + 0.4 * k };
            halves.push((half * (1.0 + 0.22 * wave(gone * 1.7, 1)) * lift).max(0.55));
        }
        Ink { points, halves, filled: false }
    }

    /// Its wobble, from what it is called: a number from -1 to 1 times so
    /// much at a time, the same every time it is drawn.
    pub(super) fn wobbler(&self, salt: u32) -> impl FnMut(f32) -> f32 {
        let mut seed = self.seed() ^ salt;
        if seed == 0 {
            seed = 0x9E37_79B9;
        }
        move |amount: f32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * amount
        }
    }

    /// How far a hand drawing it is off at most, in pixels of what it is
    /// drawn on: a couple at its own size, less for a small one, so that a
    /// dot keeps its shape.
    pub(super) fn nudge(&self, most: f32) -> f32 {
        let scale = self.scale.max(1e-3);
        let (_, _, w, h) = self.frame();
        let wander = self.wander();
        (most * scale * wander).min(w.min(h) * 0.06 * wander.max(1.0)).max(0.0)
    }

    /// How far its hand wanders against the usual: a fraction of it neat,
    /// twice it loose.
    pub(super) fn wander(&self) -> f32 {
        match self.rough {
            ROUGH_NEAT => 0.3,
            ROUGH_LOOSE => 2.0,
            _ => 1.0,
        }
    }

    /// Whether it is drawn loosely, each line gone over a second time a
    /// little off the first, as a cartoonist does.
    pub(super) fn twice(&self) -> bool {
        self.rough == ROUGH_LOOSE
    }

    /// The corners a hand drawing a box goes through, each a little off
    /// where it is; and the corners rounded off by so much in the Rounded
    /// look.
    fn box_corners(&self) -> ([Point; 4], f32) {
        self.box_corners_by(0)
    }

    /// The same, the wobble from another salt: the corners a second time
    /// round goes through.
    fn box_corners_by(&self, salt: u32) -> ([Point; 4], f32) {
        let scale = self.scale.max(1e-3);
        let (left, top, width, height) = self.frame();
        let mut wobble = self.wobbler(salt);
        let nudge = self.nudge(if self.rounded { 1.2 } else { 2.0 });
        let corners = [(left, top), (left + width, top), (left + width, top + height), (left, top + height)];
        let set = corners.map(|(x, y)| (x + wobble(nudge), y + wobble(nudge)));
        let radius = if self.rounded { (7.0 * scale).min(width.min(height) * 0.3) } else { 0.0 };
        (set, radius)
    }

    /// The line round a box drawn by hand, before it is inked.
    fn box_path(&self) -> Vec<Point> {
        let (corners, radius) = self.box_corners();
        round_corners(&corners, radius)
    }

    /// What a box drawn by hand is filled in: the line its hand went round,
    /// its corners a little off, before the ink wanders either side of it;
    /// a little in from it, toward the middle of the box.
    pub fn sketch_fill(&self) -> Option<Vec<Point>> {
        if !(self.sketched() && self.tool == Tool::Rect && !self.has_form() && self.angle == 0.0) {
            return None;
        }
        let (x, y, w, h) = self.frame();
        let middle = (x + w / 2.0, y + h / 2.0);
        let inset = (0.5 * self.scale.max(1e-3)).min(w.min(h) * 0.1);
        let (corners, radius) = self.box_corners();
        let corners = corners.map(|(px, py)| (px + (middle.0 - px).signum() * inset, py + (middle.1 - py).signum() * inset));
        Some(round_corners(&corners, radius))
    }

    /// The strokes a hand draws it with, each a run of points with half
    /// the width of its line at each; what its mask and an SVG of it are
    /// made of. A box or an oval is gone round once, in one stroke that
    /// breathes; a line drawn once, a little curved, its head filled or
    /// two short strokes.
    pub fn sketch_strokes(&self) -> Vec<Ink> {
        let mut wobble = self.wobbler(0x2545_F491);
        // Worked out at its own size and made larger as it is drawn larger,
        // so that zoomed in it is the same drawing, and its runs of points
        // as many as keep each straight piece a few pixels long on screen.
        let scale = self.scale.max(1e-3);
        let pieces = |length: f32| ((length / 4.0).ceil() as usize).clamp(12, 4096);
        let half = self.stroke / 2.0;
        let mut strokes: Vec<Ink> = Vec::new();
        let (left, top, width, height) = self.frame();
        match self.tool {
            Tool::Rect => {
                strokes.extend(self.broken(self.ink(&self.box_path(), true, half, BOX_SALT)));
                // Loose: round again, its corners elsewhere, a little finer.
                if self.twice() {
                    let (corners, radius) = self.box_corners_by(AGAIN_SALT);
                    strokes.extend(self.broken(self.ink(&round_corners(&corners, radius), true, half * 0.8, BOX_SALT ^ AGAIN_SALT)));
                }
            }
            Tool::Ellipse => {
                let (cx, cy, rx, ry) = (left + width / 2.0, top + height / 2.0, width / 2.0, height / 2.0);
                let count = pieces(std::f32::consts::TAU * rx.max(ry)).max(48);
                // A little flatter or rounder than it is, and turned a
                // degree or two, as a hand going round is.
                let nudge = self.nudge(1.2);
                let radii = (rx + wobble(nudge * 0.5), (ry + wobble(nudge * 0.5)).max(1.0));
                let (sin, cos) = wobble(1.5).to_radians().sin_cos();
                let ring: Vec<Point> = (0..count)
                    .map(|step| {
                        let angle = std::f32::consts::TAU * step as f32 / count as f32;
                        let (x, y) = (radii.0 * angle.cos(), radii.1 * angle.sin());
                        (cx + x * cos - y * sin, cy + x * sin + y * cos)
                    })
                    .collect();
                strokes.extend(self.broken(self.ink(&ring, true, half, BOX_SALT)));
                // Loose: round again, a little rounder or flatter still and
                // turned another way.
                if self.twice() {
                    let mut again = self.wobbler(AGAIN_SALT);
                    let radii = (rx + again(nudge * 0.6), (ry + again(nudge * 0.6)).max(1.0));
                    let (sin, cos) = again(3.0).to_radians().sin_cos();
                    let ring: Vec<Point> = (0..count)
                        .map(|step| {
                            let angle = std::f32::consts::TAU * step as f32 / count as f32;
                            let (x, y) = (radii.0 * angle.cos(), radii.1 * angle.sin());
                            (cx + x * cos - y * sin, cy + x * sin + y * cos)
                        })
                        .collect();
                    strokes.extend(self.broken(self.ink(&ring, true, half * 0.8, BOX_SALT ^ AGAIN_SALT)));
                }
            }
            _ => {
                let (a, b) = (self.points[0], self.points[self.far()]);
                // Its way: through its bend, or a little curved, as a hand
                // drawing a line does.
                let path: Vec<Point> = match self.curve() {
                    Some(curve) => curve.to_vec(),
                    None => {
                        let length = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                        let (nx, ny) = (-(b.1 - a.1) / length, (b.0 - a.0) / length);
                        let bow = (0.8 * scale + length * 0.012).min(3.0 * scale) * self.wander() * if wobble(1.0) < 0.0 { -1.0 } else { 1.0 };
                        let count = pieces(length);
                        (0..=count)
                            .map(|step| {
                                let t = step as f32 / count as f32;
                                let lift = bow * 2.0 * t * (1.0 - t);
                                (a.0 + (b.0 - a.0) * t + nx * lift, a.1 + (b.1 - a.1) * t + ny * lift)
                            })
                            .collect()
                    }
                };
                let mut path = path;
                let along: f32 = path.windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).sum();
                for end in [1, 0] {
                    if !self.heads[end] {
                        continue;
                    }
                    let style = self.ends[end];
                    // The way it comes in to the tip: from a point a head's
                    // length back along it.
                    let chevron = matches!(style, FILLED_HEAD | OPEN_HEAD);
                    // As long as `sketch_head` says, larger with a heavier line.
                    let long = if chevron { self.sketch_head(along) } else { self.head().0 };
                    let tip = if end == 1 { path[path.len() - 1] } else { path[0] };
                    let mut from = tip;
                    let mut gone = 0.0;
                    let order: Vec<Point> = if end == 1 { path.iter().rev().copied().collect() } else { path.clone() };
                    for pair in order.windows(2) {
                        gone += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
                        from = pair[1];
                        if gone >= long {
                            break;
                        }
                    }
                    let length = (tip.0 - from.0).hypot(tip.1 - from.1).max(1e-3);
                    let way = self.elbow_ways().map_or(((tip.0 - from.0) / length, (tip.1 - from.1) / length), |ways| ways[end]);
                    let (dx, dy) = way;
                    if style == FILLED_HEAD {
                        // A filled head, notched a little at its back, as
                        // heavy as the line, which stops inside it.
                        let long = long * 0.95;
                        let base = (tip.0 - dx * long, tip.1 - dy * long);
                        let notch = (tip.0 - dx * long * 0.78, tip.1 - dy * long * 0.78);
                        let spread = long * 0.5;
                        let wing = |side: f32| (base.0 - dy * spread * side, base.1 + dx * spread * side);
                        let corners = vec![tip, wing(1.0), notch, wing(-1.0)];
                        strokes.push(Ink::even(round_corners(&corners, half * 0.6), (half * 0.55).max(0.5), true));
                        path = cut_end(path, end, long * 0.5);
                        continue;
                    }
                    if chevron {
                        // Two short strokes back from the tip, open, a
                        // little heavier than the line.
                        let base = (tip.0 - dx * long, tip.1 - dy * long);
                        let spread = long * 0.5;
                        for side in [1.0, -1.0] {
                            let wing = (base.0 - dy * spread * side, base.1 + dx * spread * side);
                            strokes.push(Ink::even(vec![wing, tip], half * 1.15, false));
                        }
                        continue;
                    }
                    let (head, wide) = self.head();
                    let (lines, cut) = head_strokes(style, tip, way, head, wide);
                    for line in lines {
                        strokes.push(Ink::even(line, half, false));
                    }
                    if cut > 0.0 {
                        path = cut_end(path, end, cut);
                    }
                }
                strokes.extend(self.broken(self.ink(&path, false, half, 0x51ED_270B)));
                // Loose: drawn along a second time, a little to one side,
                // wandering its own way.
                if self.twice() && path.len() > 1 {
                    let aside = (half * 0.8 + scale).min(2.5 * scale);
                    let again: Vec<Point> = (0..path.len()).map(|at| {
                        let (a, b) = (path[at.saturating_sub(1)], path[(at + 1).min(path.len() - 1)]);
                        let long = distance(a, b).max(1e-6);
                        let t = at as f32 / (path.len() - 1) as f32;
                        // Off to the side most in its middle, back on at its ends.
                        let off = aside * (std::f32::consts::PI * t).sin();
                        (path[at].0 - (b.1 - a.1) / long * off, path[at].1 + (b.0 - a.0) / long * off)
                    }).collect();
                    strokes.extend(self.broken(self.ink(&again, false, half * 0.8, 0x51ED_270B ^ AGAIN_SALT)));
                }
            }
        }
        strokes
    }

    /// A stroke drawn by hand as its line is: whole; cut into even dashes;
    /// or a dot every so far along it, the first at its start.
    fn broken(&self, ink: Ink) -> Vec<Ink> {
        let scale = self.scale.max(1e-3);
        let half = self.stroke / 2.0;
        let mut strokes = Vec::new();
        if self.dotted {
            let every = self.stroke * 2.0 + 4.0 * scale;
            let mut next = 0.0f32;
            let mut gone = 0.0f32;
            for at in 0..ink.points.len() {
                if at > 0 {
                    gone += distance(ink.points[at - 1], ink.points[at]);
                }
                if gone >= next {
                    let p = ink.points[at];
                    strokes.push(Ink::even(vec![p, p], (half * 1.15).max(0.9), false));
                    next = gone + every;
                }
            }
        } else if self.dashed {
            let (dash, gap) = (self.stroke * 2.0 + 6.0 * scale, self.stroke * 1.5 + 5.0 * scale);
            let mut run = Ink::default();
            let mut gone = 0.0f32;
            for at in 0..ink.points.len() {
                if at > 0 {
                    gone += distance(ink.points[at - 1], ink.points[at]);
                }
                if gone.rem_euclid(dash + gap) < dash {
                    run.points.push(ink.points[at]);
                    run.halves.push(ink.halves[at]);
                } else if !run.points.is_empty() {
                    strokes.push(std::mem::take(&mut run));
                }
            }
            if !run.points.is_empty() {
                strokes.push(run);
            }
        } else {
            strokes.push(ink);
        }
        strokes
    }

    /// A board's highlighter's stroke: smooth through the points it went
    /// by, as wide all along; by hand, its middle a little either side of
    /// where it went and its width swelling and thinning a little, on slow
    /// waves, as a felt tip pressed unevenly is.
    pub fn marker_ink(&self) -> Ink {
        let scale = self.scale.max(1e-3);
        let smooth = smooth_through(&self.points, 2.0 * scale);
        let half = self.line_width() / 2.0;
        if !self.sketch || smooth.len() < 2 {
            return Ink::even(smooth, half, false);
        }
        let line = resample(&smooth, 3.0 * scale);
        let mut wobble = self.wobbler(0x3C6E_F372);
        let phases: [f32; 4] = std::array::from_fn(|_| wobble(std::f32::consts::PI));
        let (mut points, mut halves, mut gone) = (Vec::with_capacity(line.len()), Vec::with_capacity(line.len()), 0.0);
        for at in 0..line.len() {
            if at > 0 {
                gone += distance(line[at - 1], line[at]);
            }
            let d = gone / scale;
            let (a, b) = (line[at.saturating_sub(1)], line[(at + 1).min(line.len() - 1)]);
            let long = distance(a, b).max(1e-6);
            let (nx, ny) = (-(b.1 - a.1) / long, (b.0 - a.0) / long);
            let off = (0.6 * (d / 53.0 + phases[0]).sin() + 0.4 * (d / 19.0 + phases[1]).sin()) * 0.7 * scale * self.wander();
            points.push((line[at].0 + nx * off, line[at].1 + ny * off));
            halves.push(half * (1.0 + 0.07 * self.wander().min(1.5) * ((d / 37.0 + phases[2]).sin() + 0.5 * (d / 13.0 + phases[3]).sin())));
        }
        Ink { points, halves, filled: false }
    }

    /// A pen's line drawn by hand: smooth through the points it went by,
    /// a little thinner at either end; each piece with half its width.
    pub fn pen_strokes(&self) -> Vec<(Point, Point, f32)> {
        let smooth = smooth_through(&self.points, 2.0 * self.scale.max(1e-3));
        let half = self.line_width() / 2.0;
        let total: f32 = smooth.windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).sum();
        let taper = (6.0 * self.scale.max(1e-3)).min(total * 0.3).max(1e-3);
        let mut gone = 0.0;
        let mut pieces = Vec::new();
        if smooth.len() == 1 {
            return vec![(smooth[0], smooth[0], half)];
        }
        for pair in smooth.windows(2) {
            let long = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            let middle = gone + long / 2.0;
            let thin = (middle.min(total - middle) / taper).clamp(0.0, 1.0);
            pieces.push((pair[0], pair[1], half * (0.55 + 0.45 * thin)));
            gone += long;
        }
        pieces
    }

    /// What is inside the border of a rectangle or an oval, as far as the
    /// middle of its line, which the border is drawn over: kept as its
    /// mask is. A box drawn by hand is filled as its hand fills it, a
    /// little off its line.
    fn inside_mask(&self) -> Rc<Mask> {
        if let Some(mask) = self.inside.borrow().as_ref() {
            return mask.clone();
        }
        let bounds = match self.angle {
            0.0 => self.extent(),
            angle => turned_around(self.extent(), self.centre_of_frame(), angle),
        };
        let (bounds, cut) = seen_part(bounds);
        let started = std::time::Instant::now();
        let mask = match (self.has_form(), self.sketch_fill()) {
            (true, _) => Rc::new(self.form_inside(bounds)),
            (false, Some(path)) => Rc::new(fill_path(bounds, &path)),
            (false, None) => {
                let outline = Outline { filled: true, stroke: 0.0, ..self.outline() };
                Rc::new(outline.rasterize(bounds, 0.0))
            }
        };
        made(started, &FILLS_MADE, bounds);
        if !cut {
            *self.inside.borrow_mut() = Some(mask.clone());
        }
        mask
    }

    /// What a box or an oval covers laid down in its fill: its one color,
    /// or its gradient, worked out where each pixel is in it as it is
    /// unturned, so that it turns with it and is as smooth at any size.
    fn lay_fill(&self, canvas: &mut Canvas, mask: &Mask) {
        let opacity = self.opacity * self.fill_opacity / 256;
        let Some(gradient) = self.gradient else { return canvas.mask(mask, self.fill, opacity) };
        let (x, y, w, h) = self.frame();
        let centre = (x + w / 2.0, y + h / 2.0);
        let (sin, cos) = (-self.angle).sin_cos();
        let (from, to) = (self.fill, gradient.to);
        let (gsin, gcos) = gradient.angle.to_radians().sin_cos();
        let glength = ((w * gsin).abs() + (h * gcos).abs()).max(1.0);
        let inv_hw = 1.0 / (w * 0.5).max(0.5);
        let inv_hh = 1.0 / (h * 0.5).max(0.5);
        let radial = gradient.radial;
        canvas.mask_painted(mask, opacity, move |px, py| {
            // The pixel's middle, from the box's, turned back square.
            let (dx, dy) = (px as f32 + 0.5 - centre.0, py as f32 + 0.5 - centre.1);
            let (lx, ly) = (dx * cos - dy * sin, dx * sin + dy * cos);
            // A little unevenness, less than a step of color, so that a
            // wide gradient shows no bands.
            let noise = (((px * 7 + py * 13).rem_euclid(16)) as f32 / 16.0 - 0.5) / 255.0;
            let along = if radial {
                hypot_fast(lx * inv_hw, ly * inv_hh)
            } else {
                (lx * gsin - ly * gcos) / glength + 0.5
            };
            between(from, to, along + noise)
        });
    }

    /// Whether this shape draws a label (text, status dot, or vote dots) after its body.
    pub fn has_label(&self) -> bool {
        matches!(self.tool, Tool::Rect | Tool::Ellipse | Tool::Arrow | Tool::Line)
            && (!self.text.is_empty() || (1..=3).contains(&self.status) || self.votes > 0)
    }

    /// Whether this shape's body can be rasterized purely into `(Mask, color, opacity, multiply)`
    /// jobs (possibly followed by `draw_label_only` if `has_label()` is true).
    pub fn is_pure_mask_body(&self) -> bool {
        self.shadow.is_none()
            && !self.has_form()
            && !self.hatch
            && self.gradient.is_none()
            && self.stamps.is_empty()
            && matches!(self.tool, Tool::Rect | Tool::Ellipse | Tool::Arrow | Tool::Line | Tool::Pen | Tool::Marker)
    }

    /// Whether this shape can be rasterized purely into `(Mask, color, opacity, multiply)`
    /// layers without needing `&mut Text`, gradients, hatching, shadows, or special forms:
    /// used by `Doc::render_between_into` to rasterize & composite batches in parallel.
    #[allow(dead_code)]
    pub fn is_pure_mask(&self) -> bool {
        self.is_pure_mask_body() && !self.has_label()
    }

    /// Collects `Send + Sync` rasterization jobs for this pure-mask shape
    /// clipped to `clip`, ready to run in parallel across cores.
    pub fn push_pure_mask_jobs(&self, clip: Rect, out: &mut Vec<PureMaskJob>) {
        let clip_pad = clip.inflate(2);
        let bounds_for = |raw: Rect| raw.intersect(clip_pad);
        let push_main = |out: &mut Vec<PureMaskJob>, color: u32, amount: u32, multiply: bool| {
            let amount = amount.min(256);
            if amount == 0 {
                return;
            }
            let raw = match self.tool {
                Tool::Rect | Tool::Ellipse if self.angle != 0.0 => turned_around(self.extent(), self.centre_of_frame(), self.angle),
                _ => self.extent(),
            };
            let bounds = bounds_for(raw);
            if bounds.is_empty() {
                return;
            }
            let job = match self.tool {
                _ if self.sketched() => PureMaskJob::Inks { bounds, inks: self.sketch_strokes(), color, amount, multiply },
                Tool::Pen if self.sketch => PureMaskJob::PenStrokes { bounds, strokes: self.pen_strokes(), color, amount },
                Tool::Marker if self.highlighter => PureMaskJob::Inks { bounds, inks: vec![self.marker_ink()], color, amount, multiply },
                Tool::Pen | Tool::Marker => PureMaskJob::PenPlain { bounds, points: self.points.clone(), half: self.line_width() / 2.0, color, amount },
                _ => PureMaskJob::Outline { outline: self.outline(), bounds, grow: 0.0, color, amount, multiply },
            };
            out.push(job);
        };
        let push_inside = |out: &mut Vec<PureMaskJob>, color: u32, amount: u32| {
            let amount = amount.min(256);
            if amount == 0 {
                return;
            }
            let raw = match self.angle {
                0.0 => self.extent(),
                angle => turned_around(self.extent(), self.centre_of_frame(), angle),
            };
            let bounds = bounds_for(raw);
            if bounds.is_empty() {
                return;
            }
            let job = match self.sketch_fill() {
                Some(path) => PureMaskJob::FillPath { bounds, path, color, amount },
                None => PureMaskJob::Outline { outline: Outline { filled: true, stroke: 0.0, ..self.outline() }, bounds, grow: 0.0, color, amount, multiply: false },
            };
            out.push(job);
        };
        let push_halo = |out: &mut Vec<PureMaskJob>, amount: u32| {
            let amount = amount.min(256);
            if amount == 0 {
                return;
            }
            let grow = self.halo_width();
            let bounds = bounds_for(self.extent());
            if bounds.is_empty() {
                return;
            }
            let job = match self.sketched() {
                true => {
                    let mut wide = self.clone();
                    (wide.stroke, wide.halo) = (self.stroke + 2.0 * grow, false);
                    PureMaskJob::Inks { bounds, inks: wide.sketch_strokes(), color: 0xFFFFFF, amount, multiply: false }
                }
                false => PureMaskJob::Outline { outline: self.outline(), bounds, grow, color: 0xFFFFFF, amount, multiply: false },
            };
            out.push(job);
        };
        match self.tool {
            Tool::Marker if self.highlighter && self.paper == 0 => push_main(out, self.color, HIGHLIGHTER_OPACITY * self.opacity / 256, true),
            Tool::Marker if self.highlighter => push_main(out, self.color, HIGHLIGHTER_DARK * self.opacity / 256, false),
            Tool::Marker => push_main(out, self.color, MARKER_OPACITY * self.opacity / 256, false),
            Tool::Rect | Tool::Ellipse => {
                let fill_op = self.opacity * self.fill_opacity / 256;
                if self.fill_apart() {
                    push_inside(out, self.fill, fill_op);
                }
                match self.border || self.placeholder() {
                    true => push_main(out, self.color, self.opacity, false),
                    false if !self.sketch => push_main(out, self.fill, fill_op, false),
                    false => {}
                }
            }
            Tool::Line | Tool::Arrow => {
                if self.halo {
                    push_halo(out, self.opacity);
                }
                push_main(out, self.color, self.opacity, false);
            }
            _ => push_main(out, self.color, self.opacity, false),
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, text: &mut Text) {
        // What it covers worked out only as far as the canvas, and a pixel
        // round it for its edges.
        let before = SEEN.with(|seen| seen.replace(Some(canvas.clip().inflate(2))));
        self.draw_seen(canvas, text);
        SEEN.with(|seen| seen.set(before));
    }

    fn draw_seen(&self, canvas: &mut Canvas, text: &mut Text) {
        match self.tool {
            // Words turned: drawn straight on a sheet of their own, and
            // the sheet laid down turned.
            Tool::Text | Tool::Badge if self.angle != 0.0 => self.draw_turned(canvas, text),
            // A spotlight is no mark of its own: `paint` sees to it.
            Tool::Select | Tool::Spotlight => {}
            Tool::Blur => canvas.pixelate(self.frame_rect(), (self.stroke * 3.0 + 4.0).round() as i32),
            Tool::Text => {
                let (x, y) = (self.points[0].0.round() as i32, self.points[0].1.round() as i32);
                let high = Text::line_height(self.font_px);
                // On a patch, the patch first: round all of its lines,
                // with a little room, and the letters in what reads on it.
                let mut ink = self.color;
                if self.style & BOXED != 0 && !self.text.is_empty() {
                    let (place, room) = (self.local_bounds(text), high / 4);
                    canvas.round_fill(place.x - room * 3 / 2, place.y - room / 2, place.w + room * 3, place.h + room, room, self.color, self.opacity);
                    ink = ink_on(self.color);
                }
                // Lines set from the left, in the middle, or to the right
                // of the widest of them.
                let lines = self.text_lines(text);
                let widest = lines.iter().map(|line| line.width).max().unwrap_or(0);
                for line in &lines {
                    let (px, high) = (line.px, Text::line_height(line.px));
                    text.look = self.look_at(px, line.heading);
                    let top = y + line.top;
                    let x = x + (widest - line.width) * i32::from(self.align.min(2)) / 2;
                    // Gone over with a marker first, as wide as the
                    // words of the line are.
                    if self.style & HIGHLIGHT != 0 && !line.shown.is_empty() {
                        canvas.round_fill(x - high / 8, top + high / 10, line.width + high / 4, high - high / 5, high / 8, HIGHLIGHT_COLOR.0, HIGHLIGHT_COLOR.1 * self.opacity / 256);
                    }
                    text.draw_in(self.face, canvas, x, top, px, ink, &line.shown);
                    // Lines under the words, or through them.
                    let thick = (px as i32 / 14).max(1);
                    for (bit, down) in [(UNDERLINE, 0.86), (STRIKE, 0.56)] {
                        if self.style & bit != 0 && line.width > 0 {
                            canvas.round_fill(x, top + (high as f32 * down) as i32, line.width, thick, 0, ink, self.opacity);
                        }
                    }
                }
                text.look = Look::default();
            }
            // A pill of the badge's own pale color, a dot and its words
            // in the strong one, and an edge between the two.
            Tool::Badge => {
                let place = self.local_bounds(text);
                draw_badge(canvas, text, place, self.number as usize, self.color, self.face, self.font_px, &self.text);
            }
            // What it is of, ringed; lines from that to the larger
            // picture of it; and the larger picture, ringed, over them.
            // Round, as a lens is, unless it is wanted square.
            Tool::Zoom => {
                let (of, shown) = self.zoomed();
                let thick = (self.stroke.round() as i32).max(1);
                let corners = |rect: Rect| [(rect.x, rect.y), (rect.right(), rect.y), (rect.x, rect.bottom()), (rect.right(), rect.bottom())].map(|(x, y)| (x as f32, y as f32));
                // Square, from each corner to the same corner; round,
                // the two lines that touch both rings on either side.
                let lines: Vec<(Point, Point)> = match self.filled {
                    true => corners(of).into_iter().zip(corners(shown)).collect(),
                    false => {
                        let (from, to) = (of.center(), shown.center());
                        let (dx, dy) = ((to.0 - from.0) as f32, (to.1 - from.1) as f32);
                        let far = dx.hypot(dy).max(1.0);
                        let (nx, ny) = (-dy / far, dx / far);
                        let edge = |rect: Rect, side: f32| ((rect.center().0 as f32) + nx * side * rect.w as f32 / 2.0, (rect.center().1 as f32) + ny * side * rect.h as f32 / 2.0);
                        vec![(edge(of, 1.0), edge(shown, 1.0)), (edge(of, -1.0), edge(shown, -1.0))]
                    }
                };
                for (from, to) in lines {
                    let (reach, _) = seen_part(Rect::spanning((from.0 as i32, from.1 as i32), (to.0 as i32, to.1 as i32)).inflate(thick + 2));
                    let mut line = Mask { bounds: reach, alpha: vec![0; reach.w as usize * reach.h as usize] };
                    stamp(&mut line, from, to, self.stroke / 4.0 + 0.5);
                    canvas.mask(&line, self.color, 256);
                }
                canvas.magnify(of, shown, !self.filled);
                for rect in [of, shown] {
                    match self.filled {
                        true => {
                            let around = rect.inflate(thick);
                            canvas.round_outline(around.x, around.y, around.w, around.h, thick + 3, thick, self.color);
                        }
                        false => {
                            let mut ring = Shape::new(Tool::Ellipse, self.color, thick as f32, (rect.x as f32, rect.y as f32));
                            ring.points[1] = (rect.right() as f32, rect.bottom() as f32);
                            canvas.mask(&ring.mask(), self.color, 256);
                        }
                    }
                }
            }
            // A board's highlighter deepens what it is over, on light paper;
            // on dark paper, where that would hide it, it is laid over it
            // faintly instead.
            Tool::Marker if self.highlighter && self.paper == 0 => canvas.mask_multiply(&self.mask(), self.color, HIGHLIGHTER_OPACITY * self.opacity / 256),
            Tool::Marker if self.highlighter => canvas.mask(&self.mask(), self.color, HIGHLIGHTER_DARK * self.opacity / 256),
            Tool::Marker => canvas.mask(&self.mask(), self.color, MARKER_OPACITY * self.opacity / 256),
            // A block of code and a table, each drawn its own way; and the
            // stamps over either.
            Tool::Rect if self.form == FORM_CODE => {
                self.draw_code(canvas, text);
                self.draw_stamps(canvas);
            }
            Tool::Rect if self.form == FORM_GRID => {
                self.draw_grid(canvas, text);
                self.draw_stamps(canvas);
            }
            // Its fill, and its border over that; or the one it has.
            Tool::Rect | Tool::Ellipse => {
                if self.fill_apart() {
                    let inside = self.inside_mask();
                    self.lay_fill(canvas, &inside);
                    if self.hatch {
                        let (x, y, _, _) = self.frame();
                        let hand = self.sketched().then(|| self.seed());
                        let mut lines = hatched(&inside, self.scale, (x, y), self.pattern, hand);
                        // Kept clear of its words, a little round each line
                        // of them, so that they read as on its tint alone.
                        if !self.text.is_empty() && self.form != FORM_TABLE && !self.section {
                            let (words, high) = self.label_lines(text);
                            let room = (high / 4) as f32;
                            for (_, left, top, wide) in words {
                                clear_round(&mut lines, (left - room, top, wide as f32 + 2.0 * room, high as f32), room);
                            }
                        }
                        canvas.mask(&lines, self.color, self.opacity * 150 / 256);
                    }
                }
                match self.border || self.placeholder() {
                    true => canvas.mask(&self.mask(), self.color, self.opacity),
                    false if !self.sketch => self.lay_fill(canvas, &self.mask()),
                    false => {}
                }
                // On a board, its words, what it stands for and its dots.
                self.draw_label(canvas, text);
                self.draw_stamps(canvas);
            }
            // An edge of white first, a little wider all round, and the
            // line over it.
            Tool::Line | Tool::Arrow if self.halo => {
                canvas.mask(&self.halo_mask(), 0xFFFFFF, self.opacity);
                canvas.mask(&self.mask(), self.color, self.opacity);
                self.draw_label(canvas, text);
            }
            Tool::Counter => {
                canvas.mask(&self.mask(), self.color, self.opacity);
                let (cx, cy) = (self.points[0].0.round() as i32, self.points[0].1.round() as i32);
                text.look = Look { opacity: self.opacity, ..Look::default() };
                text.draw_centered(canvas, cx, cy, self.font_px, ink_on(self.color), &self.number.to_string());
                text.look = Look::default();
            }
            Tool::Line | Tool::Arrow => {
                canvas.mask(&self.mask(), self.color, self.opacity);
                self.draw_label(canvas, text);
            }
            _ => canvas.mask(&self.mask(), self.color, self.opacity),
        }
    }

    /// Words that cannot be drawn turned where they are: drawn unturned on
    /// a sheet twice, over black and over white, which between them say
    /// how much of each pixel is covered and in what; and the sheet laid
    /// over the picture turned about their middle, each pixel a blend of
    /// the four under it.
    fn draw_turned(&self, canvas: &mut Canvas, text: &mut Text) {
        let mut flat = self.clone();
        flat.angle = 0.0;
        // Room for a patch, a highlight and slanted letters, which go a
        // little past the box the words are in.
        let room = Text::line_height(self.font_px) / 2 + 2;
        let sheet = flat.local_bounds(text).inflate(room);
        if sheet.is_empty() || i64::from(sheet.w) * i64::from(sheet.h) > 16_000_000 {
            return;
        }
        flat.translate(-sheet.x as f32, -sheet.y as f32);
        let (w, h) = (sheet.w, sheet.h);
        let (mut dark, mut light) = (vec![0u32; (w * h) as usize], vec![0xFFFFFFu32; (w * h) as usize]);
        flat.draw(&mut Canvas::new(&mut dark, w, h), text);
        flat.draw(&mut Canvas::new(&mut light, w, h), text);
        // Each pixel of the sheet as its color times how much is covered,
        // which is what is over black, and how much.
        let sample = |x: i32, y: i32| -> ([u32; 3], u32) {
            if x < 0 || y < 0 || x >= w || y >= h {
                return ([0; 3], 0);
            }
            let at = (y * w + x) as usize;
            let (over, under) = (dark[at], light[at]);
            let shown: u32 = [16, 8, 0].iter().map(|shift| 255 - ((under >> shift & 255) - (over >> shift & 255).min(under >> shift & 255))).sum::<u32>() / 3;
            ([16, 8, 0].map(|shift| over >> shift & 255), shown)
        };
        let centre = self.centre(text);
        let (sin, cos) = (-self.angle).sin_cos();
        let area = turned_around(sheet, centre, self.angle).intersect(Rect::new(0, 0, canvas.width, canvas.height));
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                // Where on the sheet this pixel's middle comes from.
                let (dx, dy) = (x as f32 + 0.5 - centre.0, y as f32 + 0.5 - centre.1);
                let (fx, fy) = (centre.0 + dx * cos - dy * sin - sheet.x as f32 - 0.5, centre.1 + dx * sin + dy * cos - sheet.y as f32 - 0.5);
                let (ax, ay) = (fx.floor() as i32, fy.floor() as i32);
                let (tx, ty) = (fx - ax as f32, fy - ay as f32);
                let corners = [(sample(ax, ay), (1.0 - tx) * (1.0 - ty)), (sample(ax + 1, ay), tx * (1.0 - ty)), (sample(ax, ay + 1), (1.0 - tx) * ty), (sample(ax + 1, ay + 1), tx * ty)];
                let (mut sum, mut shown) = ([0.0f32; 3], 0.0f32);
                for ((color, cover), weight) in corners {
                    (0..3).for_each(|channel| sum[channel] += color[channel] as f32 * weight);
                    shown += cover as f32 * weight;
                }
                if shown < 0.5 {
                    continue;
                }
                // The color as it is where it covers all of a pixel.
                let channel = |at: usize| ((sum[at] * 255.0 / shown).round() as u32).min(255);
                canvas.blend(x, y, channel(0) << 16 | channel(1) << 8 | channel(2), shown.round().min(255.0) as u8);
            }
        }
    }

    /// Whether a click at a point is on it.
    pub fn hit(&self, x: i32, y: i32, text: &mut Text) -> bool {
        // Words turned are hit where they are turned to: the point taken
        // round the other way, onto them unturned.
        if self.angle != 0.0 && matches!(self.tool, Tool::Text | Tool::Badge) {
            let (ux, uy) = self.unturn((x as f32, y as f32), text);
            return self.local_bounds(text).inflate(REACH).contains(ux.round() as i32, uy.round() as i32);
        }
        match self.tool {
            Tool::Text | Tool::Blur | Tool::Spotlight | Tool::Badge => self.bounds(text).inflate(REACH).contains(x, y),
            Tool::Zoom => {
                let (of, shown) = self.zoomed();
                of.inflate(REACH).contains(x, y) || shown.inflate(REACH).contains(x, y)
            }
            // On its line, or with a fill inside its border, there too.
            _ => {
                let mut masks = vec![self.mask()];
                masks.extend(self.fill_apart().then(|| self.inside_mask()));
                masks.iter().any(|mask| {
                    let near = Rect::new(x - REACH, y - REACH, 2 * REACH + 1, 2 * REACH + 1).intersect(mask.bounds);
                    !near.is_empty() && (near.y..near.bottom()).any(|py| {
                        let row = &mask.alpha[((py - mask.bounds.y) * mask.bounds.w + near.x - mask.bounds.x) as usize..][..near.w as usize];
                        row.iter().any(|&cover| cover > 64)
                    })
                })
            }
        }
    }
}

/// The strokes a hand draws a head of a kind with, at a tip the line
/// comes to going `way`, a head `head` long and `wide` across half; and
/// how much of the line to leave out under it, for those it would show
/// through. Filled ones are hatched.
fn head_strokes(style: u8, tip: Point, way: (f32, f32), head: f32, wide: f32) -> (Vec<Vec<Point>>, f32) {
    let (dx, dy) = way;
    let back = |by: f32| (tip.0 - dx * by, tip.1 - dy * by);
    let side = |at: Point, by: f32| (at.0 - dy * by, at.1 + dx * by);
    let ring = |middle: Point, radius: f32| -> Vec<Point> { (0..=20).map(|step| {
        let angle = std::f32::consts::TAU * step as f32 / 20.0;
        (middle.0 + radius * angle.cos(), middle.1 + radius * angle.sin())
    }).collect() };
    let (head, wide) = (head * 1.15, wide * 1.3);
    match style {
        HOLLOW_HEAD => (vec![vec![tip, side(back(head), wide), side(back(head), -wide), tip]], head),
        DOT_HEAD => (vec![ring(tip, wide * 0.75), ring(tip, wide * 0.4), vec![tip, tip]], 0.0),
        RING_HEAD => (vec![ring(back(wide * 0.75), wide * 0.75)], wide * 1.5),
        DIAMOND_HEAD | HOLLOW_DIAMOND_HEAD => {
            let (middle, far) = (back(head * 0.55), back(head * 1.1));
            let mut lines = vec![vec![tip, side(middle, wide * 0.8), far, side(middle, -wide * 0.8), tip]];
            if style == DIAMOND_HEAD {
                for step in 1..6 {
                    let t = step as f32 / 6.0 * 2.0 - 1.0;
                    lines.push(vec![side(middle, wide * 0.8 * t), tip]);
                    lines.push(vec![side(middle, wide * 0.8 * t), far]);
                }
            }
            (lines, head * 1.1)
        }
        BAR_HEAD => (vec![vec![side(tip, wide), side(tip, -wide)]], 0.0),
        CROSS_HEAD => {
            let (middle, arm) = (back(head * 0.5), wide * 0.75);
            let ends = |s: f32| vec![(middle.0 - dx * arm - dy * arm * s, middle.1 - dy * arm + dx * arm * s), (middle.0 + dx * arm + dy * arm * s, middle.1 + dy * arm - dx * arm * s)];
            (vec![ends(1.0), ends(-1.0)], head * 0.5)
        }
        ONE_HEAD..=ZERO_MANY_HEAD => {
            let (long, spread) = (head * 1.15, wide * 1.1);
            let bar = |at: f32| vec![side(back(at), spread), side(back(at), -spread)];
            let mut lines = match style {
                ONE_HEAD => vec![bar(long * 0.35), bar(long * 0.6)],
                ZERO_ONE_HEAD => vec![bar(long * 0.35)],
                ONE_MANY_HEAD => vec![bar(long * 0.95)],
                _ => Vec::new(),
            };
            if matches!(style, ONE_MANY_HEAD | ZERO_MANY_HEAD) {
                let root = back(long * 0.7);
                lines.push(vec![root, side(tip, spread)]);
                lines.push(vec![root, side(tip, -spread)]);
            }
            if matches!(style, ZERO_ONE_HEAD | ZERO_MANY_HEAD) {
                let radius = spread * 0.55;
                lines.push(ring(back(long * 0.95 + radius), radius));
                lines.push(vec![tip, back(long * 0.95)]);
                return (lines, long * 0.95 + radius * 2.0);
            }
            (lines, 0.0)
        }
        // An arrow's, and an open one: two strokes back from the tip.
        _ => {
            let base = back(head * 1.1);
            (vec![vec![side(base, wide), tip], vec![side(base, -wide), tip]], 0.0)
        }
    }
}

impl Shape {
    /// A line's way and its heads, as runs of points a pen would draw
    /// them with, unsteadied by nothing: what an SVG of it is made of.
    pub fn line_strokes(&self) -> Vec<Vec<Point>> {
        let mut path = self.path();
        let (head, wide) = self.head();
        let mut heads = Vec::new();
        for (end, tip, from) in [(1, path[path.len() - 1], path[path.len().saturating_sub(4)]), (0, path[0], path[3.min(path.len() - 1)])] {
            if !self.heads[end] {
                continue;
            }
            let length = (tip.0 - from.0).hypot(tip.1 - from.1).max(1e-3);
            let way = self.elbow_ways().map_or(((tip.0 - from.0) / length, (tip.1 - from.1) / length), |ways| ways[end]);
            let (lines, cut) = head_strokes(self.ends[end], tip, way, head, wide);
            heads.extend(lines);
            if cut > 0.0 {
                path = cut_end(path, end, cut);
            }
        }
        let mut all = vec![path];
        all.extend(heads);
        all
    }
}

/// A run of points with so much of it taken off at its first end or its
/// last, along it.
fn cut_end(mut path: Vec<Point>, end: usize, by: f32) -> Vec<Point> {
    if end == 0 {
        path.reverse();
    }
    let mut left = by;
    while path.len() >= 2 {
        let (a, b) = (path[path.len() - 2], path[path.len() - 1]);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        if long > left {
            let t = (long - left) / long.max(1e-6);
            let last = path.len() - 1;
            path[last] = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            break;
        }
        left -= long;
        path.pop();
    }
    if path.len() < 2 {
        path = vec![path.first().copied().unwrap_or((0.0, 0.0)); 2];
    }
    if end == 0 {
        path.reverse();
    }
    path
}

/// A triangle filled with a color, its edges smoothed.
fn filled_triangle(canvas: &mut Canvas, a: Point, b: Point, c: Point, color: u32) {
    let (left, top) = (a.0.min(b.0).min(c.0).floor() as i32 - 1, a.1.min(b.1).min(c.1).floor() as i32 - 1);
    let (right, bottom) = (a.0.max(b.0).max(c.0).ceil() as i32 + 1, a.1.max(b.1).max(c.1).ceil() as i32 + 1);
    for y in top..bottom {
        for x in left..right {
            let away = triangle((x as f32 + 0.5, y as f32 + 0.5), a, b, c);
            let cover = ((0.5 - away).clamp(0.0, 1.0) * 255.0) as u8;
            if cover > 0 {
                canvas.blend(x, y, color, cover);
            }
        }
    }
}

/// How many ways a badge can look.
pub const BADGE_STYLES: usize = 26;

/// What each look of a badge is called. The first twelve are labels with
/// some finish to them; those after are plainer, borrowed from what
/// interfaces show: a status, a verdict, a reference, a key, a priority,
/// a tooltip, code, a card, a note, a bubble, a pin.
pub const BADGE_NAMES: [&str; BADGE_STYLES] = [
    "Soft", "Solid", "Outline", "Pill", "Dark", "Label", "Gloss", "Blend", "Glow", "Tag", "Marker", "Sticker", "Status", "Do", "Don't", "Chip", "Key", "Priority", "Tooltip", "Error", "Code", "Card", "Sticky note", "Bubble", "Pin", "Glass key",
];

/// The face some looks keep to whatever face is in hand: code and a
/// chip in mono, a sticky note in the hand-drawn face.
fn badge_face(style: usize, face: usize) -> usize {
    match style {
        15 | 20 => 3,
        22 => 2,
        _ => face,
    }
}

/// How a badge of a look is laid out round words `words` wide, in
/// letters `px` high on lines `line` high: its width and height, and
/// where its words go, from its top left.
fn badge_layout(style: usize, words: i32, px: i32, line: i32) -> (i32, i32, i32, i32) {
    let standard = line + line / 3;
    let (lead, trail, high, top) = match style {
        12 => (px * 5 / 4, px * 3 / 4, standard, (standard - line) / 2),
        13 | 14 => (px * 2, px * 3 / 4, standard, (standard - line) / 2),
        15 => (px / 2, px / 2, line + line / 6, line / 12),
        16 | 25 => (px * 3 / 5, px * 3 / 5, standard + line / 8, (standard - line) / 2),
        17 => (px / 3, px / 3, line, 0),
        // A tooltip has its point under it; an error, over it at the left.
        18 => (px * 3 / 4, px * 3 / 4, line * 3 / 2 + line / 3, line / 4),
        19 => (px * 3 / 4, px * 3 / 4, line * 3 / 2 + line / 3, line / 3 + line / 4),
        20 => (px * 3 / 2, px * 3 / 4, line + line * 2 / 3, line / 3),
        21 => (px, px, line * 2, line / 2),
        22 => (px * 3 / 4, px * 3 / 2, line * 5 / 2, line / 2),
        // A bubble has its tail under it.
        23 => (px, px, line * 3 / 2 + line / 2, line / 4),
        // A pin: a round head as wide as its words, and a point under it.
        24 => {
            let round = (words + px).max(line * 3 / 2);
            return ((round - words) / 2, round, round * 7 / 5, (round - line) / 2);
        }
        _ => (badge_lead(style, px), px * 3 / 4, standard, (standard - line) / 2),
    };
    (lead, words + lead + trail, high, top)
}

/// How far in from its left a badge's words begin, in one of its looks
/// and at a size of letter: after a dot, or a bar, or nothing.
fn badge_lead(style: usize, px: i32) -> i32 {
    match style {
        0 | 4 => px * 5 / 4,
        5 => px,
        9 => px * 3 / 2,
        10 => px / 2,
        _ => px * 3 / 4,
    }
}

/// A color turned so many degrees round the wheel of them, as light
/// and as strong as it was.
fn turned(color: u32, degrees: f32) -> u32 {
    let [r, g, b] = [16, 8, 0].map(|shift| (color >> shift & 0xFF) as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (light, spread) = ((most + least) / 2.0, most - least);
    if spread < 1e-4 {
        return color;
    }
    let strength = spread / (1.0 - (2.0 * light - 1.0).abs()).max(1e-4);
    let hue = if most == r { ((g - b) / spread).rem_euclid(6.0) } else if most == g { (b - r) / spread + 2.0 } else { (r - g) / spread + 4.0 };
    let hue = (hue * 60.0 + degrees).rem_euclid(360.0);
    let part = |turn: f32| {
        let at = (turn + hue / 30.0).rem_euclid(12.0);
        let value = light - strength * light.min(1.0 - light) * (at - 3.0).min(9.0 - at).clamp(-1.0, 1.0);
        (value.clamp(0.0, 1.0) * 255.0).round() as u32
    };
    part(0.0) << 16 | part(8.0) << 8 | part(4.0)
}

/// Fills a rectangle with rounded corners, each pixel in the color a
/// function gives for where in it the pixel is: so far across and so
/// far down, each of 0 to 1. `grown` makes it that much larger all
/// round, and `soft` fades its edge over that many pixels, as a shadow
/// or a glow has it; `amount` is how opaque, of 256.
fn patch(canvas: &mut Canvas, place: Rect, radius: i32, grown: i32, soft: f32, amount: u32, color: impl Fn(f32, f32) -> u32) {
    let (half_w, half_h) = (place.w as f32 / 2.0 + grown as f32, place.h as f32 / 2.0 + grown as f32);
    let (cx, cy) = (place.x as f32 + place.w as f32 / 2.0, place.y as f32 + place.h as f32 / 2.0);
    let radius = (radius + grown).min(half_w as i32).min(half_h as i32) as f32;
    let reach = grown + soft.ceil() as i32 + 1;
    for y in place.y - reach..place.bottom() + reach {
        for x in place.x - reach..place.right() + reach {
            let away = round_box(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, half_w, half_h, radius);
            let cover = if soft > 0.0 { (0.5 - away / soft).clamp(0.0, 1.0).powi(2) } else { (0.5 - away).clamp(0.0, 1.0) };
            if cover > 0.0 {
                let (across, down) = ((x - place.x) as f32 / place.w.max(1) as f32, (y - place.y) as f32 / place.h.max(1) as f32);
                canvas.blend(x, y, color(across.clamp(0.0, 1.0), down.clamp(0.0, 1.0)), (cover * amount.min(256) as f32 * 255.0 / 256.0) as u8);
            }
        }
    }
}

/// Draws a badge in a place: words on a patch, in one of twelve looks,
/// all of them made of the one color it is given. Which of that color,
/// the pale of it and the dark of it is under the words, and what the
/// words are in, is the look.
#[allow(clippy::too_many_arguments)]
pub fn draw_badge(canvas: &mut Canvas, text: &mut Text, place: Rect, style: usize, solid: u32, face: usize, px: u32, words: &str) {
    use crate::canvas::mix;
    let (high, size) = (place.h, px as i32);
    let soft = mix(solid, 0xFFFFFF, 216);
    let ink = mix(solid, 0x000000, 70);
    let dot = |canvas: &mut Canvas| canvas.disc(place.x + size * 5 / 8, place.y + high / 2, (size / 5).max(2), solid, 256);
    let color = match style {
        // Gloss: lighter at the top than the bottom, with a pale line
        // along its top edge, as a button has that is lit from above.
        6 => {
            let (top, bottom) = (mix(solid, 0xFFFFFF, 60), mix(solid, 0x000000, 50));
            patch(canvas, place, high / 3, 0, 0.0, 256, |_, _| mix(solid, 0x000000, 90));
            patch(canvas, place.inflate(-1), high / 3 - 1, 0, 0.0, 256, |_, down| mix(top, bottom, (down * 256.0) as u32));
            patch(canvas, Rect::new(place.x + high / 3, place.y + 1, place.w - 2 * (high / 3), 1), 0, 0, 0.0, 90, |_, _| 0xFFFFFF);
            ink_on(solid)
        }
        // Blend: from the color to the one a little round the wheel
        // from it, end to end, and ends as round as it is tall.
        7 => {
            let far = turned(solid, 50.0);
            patch(canvas, place, high / 2, 0, 0.0, 256, |across, down| mix(solid, far, ((across * 0.85 + down * 0.15) * 256.0) as u32));
            ink_on(solid)
        }
        // Glow: the color, with light of the same color round it.
        8 => {
            patch(canvas, Rect::new(place.x, place.y + size / 6, place.w, high), high / 2, size / 6, size as f32 * 0.6, 150, |_, _| solid);
            patch(canvas, place, high / 2, 0, 0.0, 256, |_, down| mix(mix(solid, 0xFFFFFF, 36), solid, (down * 256.0) as u32));
            ink_on(solid)
        }
        // A tag: pointed at its left end, with a hole to hang it by.
        9 => {
            let (point, middle) = (high / 2, place.y + high / 2);
            patch(canvas, Rect::new(place.x + point, place.y, place.w - point, high), high / 5, 0, 0.0, 256, |_, _| solid);
            for y in place.y..place.bottom() {
                for x in place.x..place.x + point + high / 5 + 1 {
                    let away = triangle((x as f32 + 0.5, y as f32 + 0.5), (place.x as f32, middle as f32), ((place.x + point + high / 5 + 1) as f32, place.y as f32), ((place.x + point + high / 5 + 1) as f32, place.bottom() as f32));
                    canvas.blend(x, y, solid, ((0.5 - away).clamp(0.0, 1.0) * 255.0) as u8);
                }
            }
            canvas.disc(place.x + point + size / 6, middle, (size / 6).max(2), ink_on(solid), 256);
            ink_on(solid)
        }
        // Marker: gone over with a wide pen, a little past the words
        // at either end and not quite as tall, the words as dark as
        // what a marker is used on.
        10 => {
            let swipe = Rect::new(place.x, place.y + high / 5, place.w, high - high * 2 / 5);
            patch(canvas, swipe, high / 6, 0, 0.0, 256, |across, _| mix(mix(solid, 0xFFFFFF, 110), mix(solid, 0xFFFFFF, 60), (across * 256.0) as u32));
            mix(solid, 0x000000, 190)
        }
        // A sticker: the color with white all round it, and a shadow
        // under that, as if it were stuck on.
        11 => {
            let edge = (size / 6).max(2);
            patch(canvas, Rect::new(place.x, place.y + edge, place.w, high), high / 3, edge, size as f32 * 0.5, 110, |_, _| 0x000000);
            patch(canvas, place, high / 3, edge, 0.0, 256, |_, _| 0xFFFFFF);
            patch(canvas, place, high / 3, 0, 0.0, 256, |_, down| mix(mix(solid, 0xFFFFFF, 30), mix(solid, 0x000000, 24), (down * 256.0) as u32));
            ink_on(solid)
        }
        // Soft: the pale under the dark, with a dot and a faint edge.
        0 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 3, crate::canvas::mix(soft, solid, 70), 256);
            canvas.round_fill(place.x + 1, place.y + 1, place.w - 2, high - 2, high / 3 - 1, soft, 256);
            dot(canvas);
            ink
        }
        // Solid: the hue itself, and whichever of white and black reads on it.
        // A shade lighter at its top than its bottom, as each of the
        // filled ones is: enough not to look cut out of paper.
        1 => {
            patch(canvas, place, high / 3, 0, 0.0, 256, |_, down| mix(mix(solid, 0xFFFFFF, 26), mix(solid, 0x000000, 20), (down * 256.0) as u32));
            ink_on(solid)
        }
        // Outlined: nothing under the words but what was there.
        2 => {
            canvas.round_outline(place.x, place.y, place.w, high, high / 3, (size / 8).max(2), solid);
            solid
        }
        // A pill: solid, with ends as round as it is tall.
        3 => {
            patch(canvas, place, high / 2, 0, 0.0, 256, |_, down| mix(mix(solid, 0xFFFFFF, 26), mix(solid, 0x000000, 20), (down * 256.0) as u32));
            ink_on(solid)
        }
        // A status: a dot of the color and the words, on a plain white
        // ground so they read on anything.
        12 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 2, 0xD9DBE0, 256);
            canvas.round_fill(place.x + 1, place.y + 1, place.w - 2, high - 2, high / 2 - 1, 0xFFFFFF, 256);
            canvas.disc(place.x + size * 5 / 8, place.y + high / 2, (size / 4).max(2), solid, 256);
            0x161616
        }
        // Do, and don't: a tick or a cross on a disc of the color, and
        // the words in a darker shade of it.
        13 | 14 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 2, 0xD9DBE0, 256);
            canvas.round_fill(place.x + 1, place.y + 1, place.w - 2, high - 2, high / 2 - 1, 0xFFFFFF, 256);
            let (cx, cy, radius) = (place.x + size, place.y + high / 2, size * 3 / 5);
            canvas.disc(cx, cy, radius, solid, 256);
            let reach = Rect::new(cx - radius, cy - radius, 2 * radius + 1, 2 * radius + 1);
            let mut mark = Mask { bounds: reach, alpha: vec![0; (reach.w * reach.h) as usize] };
            let (x, y, r, thick) = (cx as f32 + 0.5, cy as f32 + 0.5, radius as f32, (size as f32 / 9.0).max(1.2));
            if style == 13 {
                stamp(&mut mark, (x - r * 0.45, y + r * 0.02), (x - r * 0.12, y + r * 0.35), thick);
                stamp(&mut mark, (x - r * 0.12, y + r * 0.35), (x + r * 0.45, y - r * 0.3), thick);
            } else {
                stamp(&mut mark, (x - r * 0.35, y - r * 0.35), (x + r * 0.35, y + r * 0.35), thick);
                stamp(&mut mark, (x + r * 0.35, y - r * 0.35), (x - r * 0.35, y + r * 0.35), thick);
            }
            canvas.mask(&mark, 0xFFFFFF, 256);
            mix(solid, 0x000000, 110)
        }
        // A chip: a reference, in mono on a pale tint of the color.
        15 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 4, mix(solid, 0xFFFFFF, 215), 256);
            0x1C2024
        }
        // A key, as keyboards draw them: white, edged, deeper at the
        // bottom; and one of dark glass, as screencasts show them.
        16 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 4, 0xB9BBC6, 256);
            canvas.round_fill(place.x + 1, place.y + 1, place.w - 2, high - 4, high / 4 - 1, 0xFFFFFF, 256);
            0x1C2024
        }
        25 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 4, 0x141416, 230);
            canvas.round_outline(place.x, place.y, place.w, high, high / 4, 1, 0x4A4D57);
            0xFFFFFF
        }
        // A priority: the color, square, small.
        17 => {
            canvas.round_fill(place.x, place.y, place.w, high, (size / 6).max(2), solid, 256);
            ink_on(solid)
        }
        // A tooltip: the color, with a point under its middle; and one
        // with its point over it near its left, as a form shows an error.
        18 | 19 => {
            let point = Text::line_height(px) / 3;
            let (body, tip) = match style {
                18 => (Rect::new(place.x, place.y, place.w, high - point), (place.x + place.w / 2, place.bottom())),
                _ => (Rect::new(place.x, place.y + point, place.w, high - point), (place.x + size * 3 / 2, place.y)),
            };
            canvas.round_fill(body.x, body.y, body.w, body.h, size / 3, solid, 256);
            let base = if style == 18 { body.bottom() } else { body.y };
            filled_triangle(canvas, (tip.0 as f32, tip.1 as f32), ((tip.0 - point) as f32, base as f32), ((tip.0 + point) as f32, base as f32), solid);
            ink_on(solid)
        }
        // Code: light mono on near black, after a dim prompt.
        20 => {
            canvas.round_fill(place.x, place.y, place.w, high, size / 3, 0x1C2024, 256);
            let line = Text::line_height(px);
            text.draw_in(3, canvas, place.x + size / 2, place.y + line / 3, px, 0x8B8D98, "$");
            0xE6E8EC
        }
        // A card: white, softly shadowed, its words heavy.
        21 => {
            patch(canvas, Rect::new(place.x, place.y + size / 4, place.w, high), size / 2, size / 4, size as f32 * 0.8, 70, |_, _| 0x000000);
            canvas.round_fill(place.x, place.y, place.w, high, size / 2, 0xE1E3E8, 256);
            canvas.round_fill(place.x + 1, place.y + 1, place.w - 2, high - 2, size / 2 - 1, 0xFFFFFF, 256);
            0x161616
        }
        // A sticky note: a square of the color with a curl of shadow
        // under its lower edge, in the hand-drawn face.
        22 => {
            patch(canvas, Rect::new(place.x + size / 3, place.y + size / 2, place.w - size * 2 / 3, high), 2, size / 3, size as f32 * 0.7, 110, |_, _| 0x000000);
            canvas.round_fill(place.x, place.y, place.w, high, 2, solid, 256);
            mix(ink_on(solid), solid, 40)
        }
        // A bubble: the color, edged in dark, with a tail under its left.
        23 => {
            let tail = Text::line_height(px) / 2;
            let body = Rect::new(place.x, place.y, place.w, high - tail);
            let edge = (size / 8).max(2);
            let (tip, left, right) = ((place.x + size, place.bottom()), (place.x + size * 3 / 4, body.bottom() - edge), (place.x + size * 2, body.bottom() - edge));
            filled_triangle(canvas, (tip.0 as f32, tip.1 as f32), (left.0 as f32, left.1 as f32), (right.0 as f32, right.1 as f32), 0x161616);
            canvas.round_fill(body.x, body.y, body.w, body.h, body.h / 2, 0x161616, 256);
            canvas.round_fill(body.x + edge, body.y + edge, body.w - 2 * edge, body.h - 2 * edge, body.h / 2 - edge, solid, 256);
            let inset = edge as f32 * 1.8;
            filled_triangle(canvas, (tip.0 as f32 + inset * 0.3, tip.1 as f32 - inset * 1.6), (left.0 as f32 + inset, left.1 as f32 - 1.0), (right.0 as f32 - inset * 0.8, right.1 as f32 - 1.0), solid);
            ink_on(solid)
        }
        // A pin: a round head of the color over a point, its words in
        // the middle of the head.
        24 => {
            let round = place.w;
            let (cx, cy) = (place.x + round / 2, place.y + round / 2);
            filled_triangle(canvas, (cx as f32, place.bottom() as f32), (cx as f32 - round as f32 * 0.42, cy as f32 + round as f32 * 0.2), (cx as f32 + round as f32 * 0.42, cy as f32 + round as f32 * 0.2), solid);
            canvas.disc(cx, cy, round / 2, solid, 256);
            ink_on(solid)
        }
        // Dark: near black, with a dot of the hue.
        4 => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 3, 0x161616, 256);
            dot(canvas);
            0xEEEEEE
        }
        // A label: white, with a bar of the hue down its left side.
        _ => {
            canvas.round_fill(place.x, place.y, place.w, high, high / 5, solid, 256);
            canvas.fill(place.x + size * 2 / 5, place.y, place.w - size * 2 / 5 - high / 5, high, 0xFFFFFF);
            canvas.round_fill(place.x + place.w / 2, place.y, place.w - place.w / 2, high, high / 5, 0xFFFFFF, 256);
            0x161616
        }
    };
    let face = badge_face(style, face);
    let (lead, _, _, top) = badge_layout(style, text.width_in(face, words, px), size, Text::line_height(px));
    text.look.heavy = i32::from(style == 21);
    text.draw_in(face, canvas, place.x + lead, place.y + top, px, color, words);
    text.look.heavy = 0;
}

/// Where a drag from `from` should be taken to end, with Shift held:
/// a square, a circle, or a line at one of eight angles.
pub fn constrained(tool: Tool, from: Point, to: Point) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    match tool {
        Tool::Rect | Tool::Ellipse | Tool::Blur | Tool::Spotlight | Tool::Zoom => {
            let side = dx.abs().max(dy.abs());
            (from.0 + side.copysign(dx), from.1 + side.copysign(dy))
        }
        Tool::Arrow | Tool::Line => {
            let step = std::f32::consts::FRAC_PI_4;
            let angle = (dy.atan2(dx) / step).round() * step;
            let length = dx.hypot(dy);
            (from.0 + length * angle.cos(), from.1 + length * angle.sin())
        }
        _ => to,
    }
}

/// The color for a number on a disc of `color`: white, or near black
/// on one light enough that white would be lost on it.
pub fn ink_on(color: u32) -> u32 {
    let channel = |shift: u32| f64::from(color >> shift & 0xFF);
    let brightness = 0.299 * channel(16) + 0.587 * channel(8) + 0.114 * channel(0);
    if brightness > 160.0 { 0x161616 } else { 0xFFFFFF }
}

/// How much of each pixel of a rectangle is inside an outline, given how
/// far any point is from it. A large one has its rows done each on its
/// own core.
fn covered(bounds: Rect, distance: impl Fn(f32, f32) -> f32 + Sync) -> Mask {
    let mut alpha = vec![0u8; bounds.w.max(0) as usize * bounds.h.max(0) as usize];
    let row = |(row, line): (usize, &mut [u8])| {
        let y = (bounds.y + row as i32) as f32 + 0.5;
        for (column, cover) in line.iter_mut().enumerate() {
            let far = distance((bounds.x + column as i32) as f32 + 0.5, y);
            *cover = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
        }
    };
    let width = bounds.w.max(1) as usize;
    match alpha.len() >= 1 << 14 {
        true => alpha.par_chunks_mut(width).enumerate().for_each(row),
        false => alpha.chunks_mut(width).enumerate().for_each(row),
    }
    Mask { bounds, alpha }
}

/// How many times what a shape's line covers, and what its fill covers,
/// has been worked out afresh rather than taken from what was kept; how
/// long that took in all, in microseconds; and how many pixels it covered:
/// what the canvas's drawing debug says of each frame, and then sets back.
pub struct Made {
    pub count: std::sync::atomic::AtomicU32,
    pub micros: std::sync::atomic::AtomicU64,
    pub pixels: std::sync::atomic::AtomicU64,
}

pub static MASKS_MADE: Made = Made { count: std::sync::atomic::AtomicU32::new(0), micros: std::sync::atomic::AtomicU64::new(0), pixels: std::sync::atomic::AtomicU64::new(0) };
pub static FILLS_MADE: Made = Made { count: std::sync::atomic::AtomicU32::new(0), micros: std::sync::atomic::AtomicU64::new(0), pixels: std::sync::atomic::AtomicU64::new(0) };

impl Made {
    /// What has been counted since it was last asked, set back to none:
    /// how many, how long in milliseconds, how many pixels.
    pub fn take(&self) -> (u32, f32, u64) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.count.swap(0, Relaxed), self.micros.swap(0, Relaxed) as f32 / 1000.0, self.pixels.swap(0, Relaxed))
    }
}

/// One more worked out afresh, begun at `started`, over so much.
fn made(started: std::time::Instant, into: &Made, bounds: Rect) {
    use std::sync::atomic::Ordering::Relaxed;
    into.count.fetch_add(1, Relaxed);
    into.micros.fetch_add(started.elapsed().as_micros() as u64, Relaxed);
    into.pixels.fetch_add((bounds.w.max(0) as u64) * (bounds.h.max(0) as u64), Relaxed);
}

/// What is inside a shape crossed by fine lines on a slant, up to the
/// right, so far apart and so wide at a shape's own size, from its corner
/// so that they go with it as it moves: what a hatched fill lays in its
/// line's color.
///
/// Crossed, the lines down to the right as well; dotted, a dot in each
/// cell of a grid, every other row half a cell along. By hand, each line
/// wanders a little on a slow wave of its own and each dot is a little
/// off its place and its size, from `seed`, so that it moves with it.
pub(super) fn hatched(inside: &Mask, scale: f32, from: Point, pattern: u8, hand: Option<u32>) -> Mask {
    let scale = scale.max(1e-3);
    let (every, half) = (8.0 * scale, (0.8 * scale).max(0.5));
    let bounds = inside.bounds;
    let mut alpha = inside.alpha.clone();
    // A number from -1 to 1 for a line or a cell, the same each time.
    let jitter = |a: i32, b: i32, salt: u32| {
        let mut n = (a as u32).wrapping_mul(0x9E37_79B9) ^ (b as u32).wrapping_mul(0x85EB_CA6B) ^ salt ^ hand.unwrap_or(0);
        n ^= n >> 15;
        n = n.wrapping_mul(0x2C1B_3C6D);
        n ^= n >> 13;
        (n & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    // How far a point is from the nearest of the lines across `across`,
    // which run along `along`: wandering, by hand.
    let to_line = |across: f32, along: f32, salt: u32| {
        let line = (across / every).round();
        let wave = match hand {
            Some(_) => 0.55 * scale * (along / (13.0 * scale) + jitter(line as i32, 0, salt) * 3.1).sin() + 0.3 * scale * jitter(line as i32, 1, salt),
            None => 0.0,
        };
        (across - line * every - wave).abs()
    };
    let dot = (1.15 * scale).max(0.7);
    for (row, y) in alpha.chunks_mut(bounds.w.max(1) as usize).zip(bounds.y..) {
        for (cover, x) in row.iter_mut().zip(bounds.x..) {
            if *cover == 0 {
                continue;
            }
            let (px, py) = (x as f32 + 0.5 - from.0, y as f32 + 0.5 - from.1);
            let far = match pattern {
                // A dot in each cell, the nearest of those round it.
                PATTERN_DOTS => {
                    let step = every * 0.85;
                    let down = (py / step).floor() as i32;
                    let mut far = f32::MAX;
                    for row in down - 1..=down + 1 {
                        let shift = if row.rem_euclid(2) == 1 { step / 2.0 } else { 0.0 };
                        let across = ((px - shift) / step).floor() as i32;
                        for column in across - 1..=across + 1 {
                            let (mut cx, mut cy) = (column as f32 * step + shift + step / 2.0, row as f32 * step + step / 2.0);
                            let mut size = dot;
                            if hand.is_some() {
                                (cx, cy) = (cx + jitter(column, row, 0x51) * step * 0.12, cy + jitter(column, row, 0x52) * step * 0.12);
                                size *= 1.0 + 0.25 * jitter(column, row, 0x53);
                            }
                            far = far.min(hypot_fast(px - cx, py - cy) - size);
                        }
                    }
                    far
                }
                // Across the lines x + y = k, from the pixel's middle: how
                // far to the nearest of them; crossed, or to the nearest of
                // the lines x - y = k.
                _ => {
                    let (up, down) = ((px + py) / std::f32::consts::SQRT_2, (px - py) / std::f32::consts::SQRT_2);
                    let far = to_line(up, down, 0x0A);
                    let far = match pattern {
                        PATTERN_CROSS => far.min(to_line(down, up, 0x0B)),
                        _ => far,
                    };
                    far - half
                }
            };
            *cover = (f32::from(*cover) * (0.5 - far).clamp(0.0, 1.0)) as u8;
        }
    }
    Mask { bounds, alpha }
}

/// A rectangle with rounded corners taken out of a mask, its edge soft:
/// what of a pattern is kept off the words over it.
fn clear_round(mask: &mut Mask, (x, y, w, h): (f32, f32, f32, f32), radius: f32) {
    let part = Rect::new(x.floor() as i32 - 1, y.floor() as i32 - 1, w.ceil() as i32 + 3, h.ceil() as i32 + 3).intersect(mask.bounds);
    let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
    let radius = radius.min(hw).min(hh).max(0.0);
    for py in part.y..part.bottom() {
        for px in part.x..part.right() {
            // How far outside the rounded rectangle the pixel's middle is.
            let (dx, dy) = (((px as f32 + 0.5 - cx).abs() - (hw - radius)).max(0.0), ((py as f32 + 0.5 - cy).abs() - (hh - radius)).max(0.0));
            let out = hypot_fast(dx, dy) - radius;
            let cell = &mut mask.alpha[((py - mask.bounds.y) * mask.bounds.w + px - mask.bounds.x) as usize];
            *cell = (f32::from(*cell) * (out + 0.5).clamp(0.0, 1.0)) as u8;
        }
    }
}

/// What a hand-drawn line's wobble is worked out from, for a box or an
/// oval: the same each time, so that its fill follows its line.
const BOX_SALT: u32 = 0x2C1B_3C6D;
/// What the second time round a line drawn loosely wobbles from, against
/// the first.
pub(super) const AGAIN_SALT: u32 = 0x7F4A_7C15;

/// A stroke drawn by hand: a run of points, with half the width of the
/// line at each; and filled within, for a head.
#[derive(Clone, Debug, Default)]
pub struct Ink {
    pub points: Vec<Point>,
    pub halves: Vec<f32>,
    pub filled: bool,
}

impl Ink {
    /// A run as wide all along.
    pub fn even(points: Vec<Point>, half: f32, filled: bool) -> Ink {
        let halves = vec![half; points.len()];
        Ink { points, halves, filled }
    }

    /// The edge of the ink as one closed run, for an SVG to fill: down one
    /// side, round its end, back up the other, round its start.
    pub fn outline(&self) -> Vec<Point> {
        let (points, halves) = (&self.points, &self.halves);
        let count = points.len();
        if count < 2 || points.iter().all(|&p| p == points[0]) {
            let (c, r) = (points.first().copied().unwrap_or_default(), halves.first().copied().unwrap_or(1.0));
            return (0..16).map(|step| {
                let angle = std::f32::consts::TAU * step as f32 / 16.0;
                (c.0 + r * angle.cos(), c.1 + r * angle.sin())
            }).collect();
        }
        let normal = |at: usize| {
            let (a, b) = (points[at.saturating_sub(1)], points[(at + 1).min(count - 1)]);
            let long = distance(a, b).max(1e-6);
            (-(b.1 - a.1) / long, (b.0 - a.0) / long)
        };
        let side = |at: usize, by: f32| {
            let n = normal(at);
            (points[at].0 + n.0 * halves[at] * by, points[at].1 + n.1 * halves[at] * by)
        };
        // Half round an end, from one side to the other, through its tip.
        let cap = |at: usize, out: f32| -> Vec<Point> {
            let n = normal(at);
            let (c, r) = (points[at], halves[at]);
            (1..6).map(|step| {
                let angle = std::f32::consts::PI * step as f32 / 6.0;
                let (cos, sin) = (angle.cos(), angle.sin());
                // From +n round past the way it goes (or back) to -n.
                let way = (n.1 * out, -n.0 * out);
                (c.0 + r * (n.0 * cos + way.0 * sin), c.1 + r * (n.1 * cos + way.1 * sin))
            }).collect()
        };
        let mut out: Vec<Point> = (0..count).map(|at| side(at, 1.0)).collect();
        out.extend(cap(count - 1, 1.0));
        out.extend((0..count).rev().map(|at| side(at, -1.0)));
        out.extend(cap(0, -1.0).into_iter().rev());
        out
    }
}

/// How far apart two points are.
#[inline(always)]
fn distance(a: Point, b: Point) -> f32 {
    hypot_fast(b.0 - a.0, b.1 - a.1)
}

/// How long a run of points is, end to end.
fn length_of(points: &[Point]) -> f32 {
    points.windows(2).map(|pair| distance(pair[0], pair[1])).sum()
}

/// A run of points with more put in along it, none more than so far
/// apart, and every one of its own kept, so that its corners stay.
fn resample(points: &[Point], step: f32) -> Vec<Point> {
    let Some(&first) = points.first() else { return Vec::new() };
    let mut out = vec![first];
    for pair in points.windows(2) {
        let long = distance(pair[0], pair[1]);
        let pieces = (long / step.max(1e-3)).ceil().max(1.0) as usize;
        for piece in 1..=pieces {
            let t = piece as f32 / pieces as f32;
            out.push((pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t));
        }
    }
    out
}

/// The strokes drawn by hand laid into a mask: each pixel the most any of
/// them covers it, so that where one crosses itself or another it is no
/// darker; and a filled one's inside covered too.
pub(super) fn lay_inks(bounds: Rect, inks: &[Ink]) -> Mask {
    let mut mask = Mask { bounds, alpha: vec![0; bounds.w.max(0) as usize * bounds.h.max(0) as usize] };
    for ink in inks {
        if ink.filled && ink.points.len() > 2 {
            let inside = fill_path(bounds, &ink.points);
            for (cover, more) in mask.alpha.iter_mut().zip(&inside.alpha) {
                *cover = (*cover).max(*more);
            }
        }
        if ink.points.len() == 1 {
            stamp(&mut mask, ink.points[0], ink.points[0], ink.halves[0]);
        }
        for at in 1..ink.points.len() {
            stamp_tapered(&mut mask, ink.points[at - 1], ink.points[at], ink.halves[at - 1], ink.halves[at]);
        }
        if ink.filled && ink.points.len() > 2 {
            let (a, b) = (ink.points[ink.points.len() - 1], ink.points[0]);
            stamp_tapered(&mut mask, a, b, ink.halves[ink.points.len() - 1], ink.halves[0]);
        }
    }
    mask
}

/// A line with round ends, half so wide at one end and so wide at the
/// other, laid into a mask as `stamp` lays one.
fn stamp_tapered(mask: &mut Mask, a: Point, b: Point, half_a: f32, half_b: f32) {
    let max_half = half_a.max(half_b);
    let reach = max_half + 1.0;
    let (left, top) = ((a.0.min(b.0) - reach).floor() as i32, (a.1.min(b.1) - reach).floor() as i32);
    let (right, bottom) = ((a.0.max(b.0) + reach).ceil() as i32, (a.1.max(b.1) + reach).ceil() as i32);
    let part = Rect::new(left, top, right - left, bottom - top).intersect(mask.bounds);
    if part.is_empty() {
        return;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let inv_long = if long > 0.0 { 1.0 / long } else { 0.0 };
    let dh = half_b - half_a;
    let narrow = part.w > 24 && dy.abs() > 1e-3;
    let slope = if narrow { dx / dy } else { 0.0 };
    let hx = if narrow { reach * long.sqrt() / dy.abs() + 1.0 } else { 0.0 };
    let max_dist_sq = (max_half + 0.5) * (max_half + 0.5);
    for y in part.y..part.bottom() {
        let py = y as f32 + 0.5;
        let (x0, x1) = if narrow {
            let x_mid = a.0 + (py - a.1) * slope;
            (((x_mid - hx).floor() as i32).max(part.x), ((x_mid + hx).ceil() as i32).min(part.right()))
        } else {
            (part.x, part.right())
        };
        if x0 >= x1 {
            continue;
        }
        let row = &mut mask.alpha[((y - mask.bounds.y) * mask.bounds.w + x0 - mask.bounds.x) as usize..][..(x1 - x0) as usize];
        let py_a = py - a.1;
        let py_dy = py_a * dy;
        let mut px_a = x0 as f32 + 0.5 - a.0;
        for cover in row.iter_mut() {
            let t = ((px_a * dx + py_dy) * inv_long).clamp(0.0, 1.0);
            let ex = px_a - dx * t;
            let ey = py_a - dy * t;
            let d2 = ex * ex + ey * ey;
            if d2 < max_dist_sq {
                let far = d2.sqrt() - (half_a + dh * t);
                let c = ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8;
                if c > *cover {
                    *cover = c;
                }
            }
            px_a += 1.0;
        }
    }
}

/// Adds a line with round ends to a mask: each pixel takes the most it
/// has been covered by any line, so that where two of a stroke's lines
/// meet it is no darker than along them.
fn stamp(mask: &mut Mask, a: Point, b: Point, half: f32) {
    stamp_weighted(mask, a, b, half, 1.0);
}

/// The same, laid down only so strongly, from 0 to 1: a fainter line,
/// which what is laid down more strongly shows through.
fn stamp_weighted(mask: &mut Mask, a: Point, b: Point, half: f32, strength: f32) {
    let reach = half + 1.0;
    let strength = strength.clamp(0.0, 1.0) * 255.0;
    let (left, top) = ((a.0.min(b.0) - reach).floor() as i32, (a.1.min(b.1) - reach).floor() as i32);
    let (right, bottom) = ((a.0.max(b.0) + reach).ceil() as i32, (a.1.max(b.1) + reach).ceil() as i32);
    let part = Rect::new(left, top, right - left, bottom - top).intersect(mask.bounds);
    if part.is_empty() {
        return;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let inv_long = if long > 0.0 { 1.0 / long } else { 0.0 };
    let len = long.sqrt();
    let narrow = part.w > 24 && dy.abs() > 1e-3;
    let slope = if narrow { dx / dy } else { 0.0 };
    let hx = if narrow { reach * len / dy.abs() + 1.0 } else { 0.0 };
    let max_dist_sq = (half + 0.5) * (half + 0.5);
    for y in part.y..part.bottom() {
        let py = y as f32 + 0.5;
        let (x0, x1) = if narrow {
            let x_mid = a.0 + (py - a.1) * slope;
            (((x_mid - hx).floor() as i32).max(part.x), ((x_mid + hx).ceil() as i32).min(part.right()))
        } else {
            (part.x, part.right())
        };
        if x0 >= x1 {
            continue;
        }
        let row = &mut mask.alpha[((y - mask.bounds.y) * mask.bounds.w + x0 - mask.bounds.x) as usize..][..(x1 - x0) as usize];
        let py_a = py - a.1;
        let py_dy = py_a * dy;
        let mut px_a = x0 as f32 + 0.5 - a.0;
        for cover in row.iter_mut() {
            let t = ((px_a * dx + py_dy) * inv_long).clamp(0.0, 1.0);
            let ex = px_a - dx * t;
            let ey = py_a - dy * t;
            let d2 = ex * ex + ey * ey;
            if d2 < max_dist_sq {
                let far = d2.sqrt() - half;
                let c = ((0.5 - far).clamp(0.0, 1.0) * strength) as u8;
                if c > *cover {
                    *cover = c;
                }
            }
            px_a += 1.0;
        }
    }
}

/// A closed run of points through some corners, each rounded off by so
/// much: straight between them, and curved round each as a hand going
/// round it does; sharp with no rounding.
pub fn round_corners(corners: &[Point], radius: f32) -> Vec<Point> {
    let count = corners.len();
    let mut points = Vec::new();
    for at in 0..count {
        let (before, corner, after) = (corners[(at + count - 1) % count], corners[at], corners[(at + 1) % count]);
        if radius <= 0.0 {
            points.push(corner);
            continue;
        }
        let toward = |to: Point| {
            let long = (to.0 - corner.0).hypot(to.1 - corner.1).max(1e-3);
            let r = radius.min(long * 0.45);
            (corner.0 + (to.0 - corner.0) / long * r, corner.1 + (to.1 - corner.1) / long * r)
        };
        let (from, to) = (toward(before), toward(after));
        let steps = ((radius * 0.8).ceil() as usize).clamp(4, 64);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            // A cubic pulled toward the corner as far as a quarter circle
            // is, so that a square corner rounds as a circle would.
            let (pull_a, pull_b) = ((from.0 + (corner.0 - from.0) * 0.55, from.1 + (corner.1 - from.1) * 0.55), (to.0 + (corner.0 - to.0) * 0.55, to.1 + (corner.1 - to.1) * 0.55));
            let s = 1.0 - t;
            let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
            points.push((from.0 * a + pull_a.0 * b + pull_b.0 * c + to.0 * d, from.1 * a + pull_a.1 * b + pull_b.1 * c + to.1 * d));
        }
    }
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

/// A smooth line through points a hand went by, as a Catmull-Rom curve
/// through each, its pieces about `step` long; the points as they are
/// when there are too few to curve.
pub fn smooth_through(points: &[Point], step: f32) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let at = |index: isize| points[index.clamp(0, points.len() as isize - 1) as usize];
    let mut out = vec![points[0]];
    for index in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(index - 1), at(index), at(index + 1), at(index + 2));
        let long = (p2.0 - p1.0).hypot(p2.1 - p1.1);
        let count = ((long / step.max(0.25)).ceil() as usize).clamp(1, 64);
        for piece in 1..=count {
            let t = piece as f32 / count as f32;
            let (t2, t3) = (t * t, t * t * t);
            let blend = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            out.push((blend(p0.0, p1.0, p2.0, p3.0), blend(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    out
}

/// How much of each pixel of a rectangle is inside a closed run of
/// points, row by row: four lines across each row of pixels, each side
/// of what is inside it shared by the pixel it falls in; many rows at once
/// where there are many.
pub fn fill_path(bounds: Rect, path: &[Point]) -> Mask {
    let width = bounds.w.max(0) as usize;
    let height = bounds.h.max(0) as usize;
    let mut alpha = vec![0u8; width * height];
    if width == 0 || height == 0 || path.len() < 2 {
        return Mask { bounds, alpha };
    }
    // Precompute non-horizontal edges with y_min, y_max, x at a.1 (shifted by bounds.x),
    // and precomputed slope dx/dy so inner scanlines do zero divisions.
    let bx = bounds.x as f32;
    let by_min = bounds.y as f32;
    let by_max = (bounds.y + bounds.h) as f32;
    let mut edges: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(path.len());
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.1 == b.1 {
            continue;
        }
        let (y0, y1, x0) = if a.1 < b.1 { (a.1, b.1, a.0 - bx) } else { (b.1, a.1, b.0 - bx) };
        if y1 < by_min || y0 > by_max {
            continue;
        }
        let dx_dy = (b.0 - a.0) / (b.1 - a.1);
        edges.push((y0, y1, x0, dx_dy));
    }
    if edges.is_empty() {
        return Mask { bounds, alpha };
    }
    edges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    const ACROSS: usize = 4;
    const SHARE: f32 = 1.0 / ACROSS as f32;
    let wf = width as f32;
    let fill_row = |(row, crossings, active): &mut (Vec<f32>, Vec<f32>, Vec<(f32, f32, f32, f32)>), (y, out): (usize, &mut [u8])| {
        let y_base = (bounds.y + y as i32) as f32;
        let y_bot = y_base + 1.0;
        active.clear();
        for &e in &edges {
            if e.0 >= y_bot {
                break;
            }
            if e.1 > y_base {
                active.push(e);
            }
        }
        if active.is_empty() {
            return;
        }
        row.fill(0.0);
        for sub in 0..ACROSS {
            let line = y_base + (sub as f32 + 0.5) * SHARE;
            crossings.clear();
            for &(y0, y1, x0, dx_dy) in active.iter() {
                if line >= y0 && line < y1 {
                    crossings.push(x0 + (line - y0) * dx_dy);
                }
            }
            if crossings.len() == 2 {
                if crossings[0] > crossings[1] {
                    crossings.swap(0, 1);
                }
            } else if crossings.len() > 2 {
                crossings.sort_unstable_by(|a, b| a.total_cmp(b));
            }
            for span in crossings.chunks_exact(2) {
                let (from, to) = (span[0].clamp(0.0, wf), span[1].clamp(0.0, wf));
                if to <= from {
                    continue;
                }
                let (first, last) = (from as usize, to as usize);
                if first == last {
                    row[first] += (to - from) * SHARE;
                    continue;
                }
                row[first] += (first as f32 + 1.0 - from) * SHARE;
                for cover in &mut row[first + 1..last] {
                    *cover += SHARE;
                }
                row[last] += (to - last as f32) * SHARE;
            }
        }
        for (pixel, &cover) in out.iter_mut().zip(row.iter()) {
            *pixel = (cover.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    };
    let buffers = || (vec![0.0f32; width + 1], Vec::with_capacity(8), Vec::with_capacity(16));
    match alpha.len() >= 1 << 14 {
        true => alpha.par_chunks_mut(width).enumerate().for_each_init(buffers, fill_row),
        false => {
            let mut kept = buffers();
            alpha.chunks_mut(width).enumerate().for_each(|row| fill_row(&mut kept, row));
        }
    }
    Mask { bounds, alpha }
}

/// How far a point is from a line between two others.
#[inline(always)]
fn segment(p: Point, a: Point, b: Point) -> f32 {
    let (px, py, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - a.0, b.1 - a.1);
    let len_sq = bx * bx + by * by;
    let along = if len_sq == 0.0 { 0.0 } else { ((px * bx + py * by) / len_sq).clamp(0.0, 1.0) };
    hypot_fast(px - bx * along, py - by * along)
}

/// How far a point is from the edge of a triangle, negative inside.
#[inline(always)]
fn triangle(p: Point, a: Point, b: Point, c: Point) -> f32 {
    let edge = |from: Point, to: Point| {
        let (ex, ey, vx, vy) = (to.0 - from.0, to.1 - from.1, p.0 - from.0, p.1 - from.1);
        let along = ((vx * ex + vy * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
        let (qx, qy) = (vx - ex * along, vy - ey * along);
        (qx * qx + qy * qy, vx * ey - vy * ex)
    };
    let turn = ((b.0 - a.0) * (a.1 - c.1) - (b.1 - a.1) * (a.0 - c.0)).signum();
    let (first, second, third) = (edge(a, b), edge(b, c), edge(c, a));
    let nearest = first.0.min(second.0).min(third.0);
    let within = (turn * first.1).min(turn * second.1).min(turn * third.1);
    -nearest.sqrt() * within.signum()
}

/// How far a point, counted from the middle of a rectangle with rounded
/// corners, is from its edge.
#[inline(always)]
fn round_box(x: f32, y: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let (across, down) = (x.abs() - (half_w - radius), y.abs() - (half_h - radius));
    hypot_fast(across.max(0.0), down.max(0.0)) + across.max(down).min(0.0) - radius
}

/// How far round the edge of a box with round corners a point is, from
/// where its top edge begins at the left and going clockwise; and how
/// far it is all the way round. Counted from the middle of the box, whose
/// corners have each a radius of their own: top left, top right, bottom
/// right, bottom left.
fn perimeter_along(x: f32, y: f32, half_w: f32, half_h: f32, radii: [f32; 4]) -> (f32, f32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let [tl, tr, br, bl] = radii;
    // Each edge between its corners, and each corner, going round from
    // the top edge's left end: where each begins.
    let (top, right) = ((2.0 * half_w - tl - tr).max(0.0), (2.0 * half_h - tr - br).max(0.0));
    let (bottom, left) = ((2.0 * half_w - br - bl).max(0.0), (2.0 * half_h - bl - tl).max(0.0));
    let at_tr = top;
    let at_right = at_tr + tr * FRAC_PI_2;
    let at_br = at_right + right;
    let at_bottom = at_br + br * FRAC_PI_2;
    let at_bl = at_bottom + bottom;
    let at_left = at_bl + bl * FRAC_PI_2;
    let at_tl = at_left + left;
    let whole = at_tl + tl * FRAC_PI_2;
    let radius = corner_of(x, y, radii);
    let (inner_w, inner_h) = ((half_w - radius).max(0.0), (half_h - radius).max(0.0));
    let along = if x.abs() > inner_w && y.abs() > inner_h && radius > 0.0 {
        // On a corner: how far round it, about its middle.
        let (cx, cy) = (inner_w.copysign(x), inner_h.copysign(y));
        let angle = (y - cy).atan2(x - cx);
        match (x >= 0.0, y >= 0.0) {
            (true, false) => at_tr + (angle + FRAC_PI_2) * radius,
            (true, true) => at_br + angle * radius,
            (false, true) => at_bl + (angle - FRAC_PI_2) * radius,
            (false, false) => at_tl + (angle.rem_euclid(2.0 * PI) - PI) * radius,
        }
    } else if y.abs() - half_h >= x.abs() - half_w {
        match y < 0.0 {
            true => x + half_w - tl,
            false => at_bottom + (half_w - br - x),
        }
    } else {
        match x > 0.0 {
            true => at_right + (y + half_h - tr),
            false => at_left + (half_h - bl - y),
        }
    };
    (along.clamp(0.0, whole), whole.max(1.0))
}

/// How far a point, counted from the middle of an ellipse, is from its
/// edge: near enough for a line a few pixels wide.
#[inline(always)]
fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let (rx, ry) = (rx.max(0.5), ry.max(0.5));
    let (inv_rx, inv_ry) = (1.0 / rx, 1.0 / ry);
    let outward = hypot_fast(x * inv_rx, y * inv_ry);
    let slope = hypot_fast(x * inv_rx * inv_rx, y * inv_ry * inv_ry);
    if slope < 1e-6 { -rx.min(ry) } else { outward * (outward - 1.0) / slope }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_drawn_box_zoomed_in_is_the_same_drawing_larger_and_as_smooth() {
        for rounded in [false, true] {
            let mut shape = Shape::new(Tool::Rect, 0x1E1E1E, 2.0, (10.0, 10.0));
            (shape.points[1], shape.sketch, shape.rounded) = ((130.0, 70.0), true, rounded);
            let mut big = shape.clone();
            let times = 16.0;
            for point in &mut big.points {
                *point = (point.0 * times, point.1 * times);
            }
            (big.stroke, big.scale) = (shape.stroke * times, times);
            let reach = |strokes: Vec<Ink>| {
                let all: Vec<Point> = strokes.into_iter().flat_map(|ink| ink.points).collect();
                let edges = |pick: fn(&Point) -> f32| (all.iter().map(pick).fold(f32::MAX, f32::min), all.iter().map(pick).fold(f32::MIN, f32::max));
                (edges(|p| p.0), edges(|p| p.1))
            };
            // The same drawing, sixteen times as large.
            let ((x0, x1), (y0, y1)) = reach(shape.sketch_strokes());
            let ((bx0, bx1), (by0, by1)) = reach(big.sketch_strokes());
            for (small, large) in [(x0, bx0), (x1, bx1), (y0, by0), (y1, by1)] {
                assert!((small * times - large).abs() < 2.0 * times, "{rounded}: {small} × {times} against {large}");
            }
            // Its round corners in pieces turning so little each that none
            // shows as facets.
            if rounded {
                for Ink { points, .. } in big.sketch_strokes() {
                    for three in points.windows(3) {
                        let turn = |a: Point, b: Point| (b.1 - a.1).atan2(b.0 - a.0);
                        let by = (turn(three[1], three[2]) - turn(three[0], three[1])).rem_euclid(std::f32::consts::TAU);
                        let by = by.min(std::f32::consts::TAU - by);
                        assert!(by < 0.12, "a corner turned {by} at once");
                    }
                }
            }
        }
    }

    /// The pixels a shape covers on a dark canvas so large: where each is
    /// lit, and with what.
    fn drawn(shape: &Shape, wide: i32, high: i32) -> Vec<u32> {
        let mut text = Text::load();
        let mut pixels = vec![0u32; (wide * high) as usize];
        shape.draw(&mut Canvas::new(&mut pixels, wide, high), &mut text);
        pixels
    }

    #[test]
    fn each_end_of_an_arrow_has_the_head_it_is_given() {
        let mut arrow = Shape::new(Tool::Arrow, 0xFF0000, 4.0, (20.0, 40.0));
        arrow.points[1] = (180.0, 40.0);
        // The middle of a head is solid, or empty where it is an outline;
        // a dot sits on the end; a bar stands across it.
        assert_eq!(drawn(&arrow, 200, 80)[40 * 200 + 168], 0xFF0000);
        arrow.ends[1] = HOLLOW_HEAD;
        arrow.touch();
        assert_eq!(drawn(&arrow, 200, 80)[40 * 200 + 168], 0);
        arrow.ends[1] = DOT_HEAD;
        arrow.touch();
        assert_eq!(drawn(&arrow, 200, 80)[40 * 200 + 180], 0xFF0000);
        arrow.ends[1] = BAR_HEAD;
        arrow.touch();
        let pixels = drawn(&arrow, 200, 80);
        assert!(pixels[32 * 200 + 180] != 0 && pixels[32 * 200 + 160] == 0);
        // Both ends, each its own.
        (arrow.heads, arrow.ends) = ([true, true], [RING_HEAD, OPEN_HEAD]);
        arrow.touch();
        let pixels = drawn(&arrow, 200, 80);
        assert!(pixels[40 * 200 + 20] != 0 && pixels[40 * 200 + 28] == 0, "a ring is hollow");
    }

    #[test]
    fn an_elbow_routed_round_things_is_drawn_through_each_turn_rounded_its_head_along_its_last_stretch() {
        // Across, down, across and back up a little into its end.
        let mut arrow = Shape::new(Tool::Arrow, 0xFFFFFF, 4.0, (20.0, 40.0));
        arrow.points[1] = (200.0, 120.0);
        arrow.points.extend([(120.0, 40.0), (120.0, 160.0), (200.0, 160.0)]);
        arrow.elbow = true;
        let stops = [(20.0, 40.0), (120.0, 40.0), (120.0, 160.0), (200.0, 160.0), (200.0, 120.0)];
        let off = |p: Point| stops.windows(2).map(|pair| segment(p, pair[0], pair[1])).fold(f32::MAX, f32::min);
        let pixels = drawn(&arrow, 240, 200);
        // Along each stretch, and not the way a single turn would go.
        for (x, y) in [(70, 40), (120, 100), (160, 160)] {
            assert!(pixels[y * 240 + x] != 0, "on its way at {x}, {y}");
        }
        assert!(pixels[40 * 240 + 170] == 0 && pixels[80 * 240 + 200] == 0, "not across and down once");
        // Each turn rounded: off the very corner, on the curve in from it.
        assert!(pixels[40 * 240 + 120] == 0 && pixels[160 * 240 + 120] == 0, "corners rounded");
        let curve = arrow.path();
        assert!(curve.iter().all(|&p| off(p) < 4.5), "close by its stretches");
        assert!(curve.iter().any(|&p| (p.0 - 120.0).abs() > 1.0 && (p.1 - 40.0).abs() > 1.0 && off(p) > 2.0 && distance(p, (120.0, 40.0)) < 15.0), "round the turn");
        // The head points up its last stretch, short as it is: square about it.
        let head: Vec<Point> = arrow.line_strokes()[1..].concat();
        let (left, right) = head.iter().fold((f32::MAX, f32::MIN), |(l, r), p| (l.min(p.0), r.max(p.0)));
        assert!(head.iter().all(|p| p.1 >= 119.5) && ((right - 200.0) - (200.0 - left)).abs() < 0.5, "head along the last stretch: {head:?}");
        // Drawn by hand, the same way.
        arrow.sketch = true;
        arrow.touch();
        let inks = arrow.sketch_strokes();
        let (left, right) = inks[0].points.iter().fold((f32::MAX, f32::MIN), |(l, r), p| (l.min(p.0), r.max(p.0)));
        assert!(inks[0].points.iter().all(|p| p.1 >= 119.0) && ((right - 200.0) - (200.0 - left)).abs() < 0.5, "a hand's head up the last stretch: {:?}", inks[0].points);
        let line = inks.last().unwrap();
        // As near as the round of a turn is, and a hand wanders off it.
        assert!(line.points.iter().all(|&p| off(p) < 7.0), "ink along its stretches");
        assert!(line.points.iter().any(|&p| (p.1 - 160.0).abs() < 3.0 && (p.0 - 160.0).abs() < 3.0), "ink along the bottom");
        // What it covers holds all of it.
        let extent = arrow.extent();
        assert!(stops.iter().all(|&(x, y)| extent.contains(x as i32, y as i32)), "{extent:?}");
    }

    #[test]
    fn an_elbow_goes_across_then_down_and_a_dotted_line_is_dots() {
        let mut line = Shape::new(Tool::Line, 0xFFFFFF, 4.0, (20.0, 20.0));
        (line.points[1], line.elbow) = ((120.0, 100.0), true);
        let pixels = drawn(&line, 140, 120);
        // Along the top, down the right, and nothing across the middle.
        assert!(pixels[20 * 140 + 60] != 0 && pixels[70 * 140 + 120] != 0 && pixels[60 * 140 + 70] == 0);
        let mut dots = Shape::new(Tool::Line, 0xFFFFFF, 4.0, (10.0, 10.0));
        (dots.points[1], dots.dotted) = ((110.0, 10.0), true);
        let row: Vec<bool> = drawn(&dots, 120, 20)[10 * 120..11 * 120].iter().map(|&pixel| pixel != 0).collect();
        let runs = row.windows(2).filter(|pair| pair[0] && !pair[1]).count();
        assert!(runs >= 8, "{runs} dots");
    }

    #[test]
    fn a_box_border_lies_inside_or_outside_and_is_dashed_or_dotted_round_it() {
        let mut boxed = Shape::new(Tool::Rect, 0xFFFFFF, 8.0, (20.0, 20.0));
        boxed.points[1] = (120.0, 100.0);
        // Across the edge, half in and half out; then all inside; then out.
        let row = |shape: &Shape| drawn(shape, 140, 120)[60 * 140..61 * 140].to_vec();
        let lit = |row: &[u32], x: usize| row[x] != 0;
        let middle = row(&boxed);
        assert!(lit(&middle, 17) && lit(&middle, 22) && !lit(&middle, 27));
        boxed.edge = INSIDE;
        boxed.touch();
        let inside = row(&boxed);
        assert!(!lit(&inside, 17) && lit(&inside, 22) && lit(&inside, 26));
        boxed.edge = OUTSIDE;
        boxed.touch();
        let outside = row(&boxed);
        assert!(lit(&outside, 13) && lit(&outside, 18) && !lit(&outside, 22));
        // Dashed, the top edge goes on and off; dotted, more often.
        (boxed.edge, boxed.dashed) = (CENTER, true);
        boxed.touch();
        let runs = |shape: &Shape| {
            let top: Vec<bool> = drawn(shape, 140, 120)[20 * 140..21 * 140].iter().map(|&pixel| pixel != 0).collect();
            top.windows(2).filter(|pair| pair[0] && !pair[1]).count()
        };
        let dashes = runs(&boxed);
        boxed.dotted = true;
        boxed.touch();
        let dots = runs(&boxed);
        assert!(dashes >= 3 && dots > dashes, "{dashes} dashes, {dots} dots");
        // Round the corners too, evenly, with a round box or an oval.
        assert!((perimeter_along(0.0, -10.0, 20.0, 10.0, [0.0; 4]).0 - 20.0).abs() < 0.01);
        assert!((perimeter_along(20.0, 0.0, 20.0, 10.0, [0.0; 4]).0 - 50.0).abs() < 0.01);
        assert!((perimeter_along(0.0, 10.0, 20.0, 10.0, [0.0; 4]).0 - 80.0).abs() < 0.01);
        assert!((perimeter_along(-20.0, 0.0, 20.0, 10.0, [0.0; 4]).0 - 110.0).abs() < 0.01);
        assert!((perimeter_along(0.0, 0.0, 20.0, 10.0, [4.0; 4]).1 - (2.0 * 32.0 + 2.0 * 12.0 + std::f32::consts::TAU * 4.0)).abs() < 0.01);
    }

    #[test]
    fn lines_after_hashes_are_headings_and_text_can_be_underlined_or_in_capitals() {
        let mut text = Text::load();
        assert_eq!(heading_of("## Two"), Some((2, "Two")));
        assert_eq!((heading_of("#no"), heading_of("#### four"), heading_of("plain")), (None, None, None));
        let mut words = Shape::new(Tool::Text, 0xFFFFFF, 2.0, (10.0, 10.0));
        (words.text, words.font_px) = ("# Big\nsmall".into(), 20);
        let lines = words.text_lines(&mut text);
        assert_eq!((lines[0].px, lines[0].shown.as_str(), lines[0].heading, lines[1].px), (40, "Big", true, 20));
        assert_eq!(lines[1].top, Text::line_height(40));
        assert_eq!(words.local_bounds(&mut text).h, Text::line_height(40) + Text::line_height(20));
        // Typed into, the hashes show; kept as typed either way.
        words.editing = true;
        assert_eq!(words.text_lines(&mut text)[0].shown, "# Big");
        assert_eq!(Shape::read(&words.write()).unwrap().text, "# Big\nsmall");
        words.editing = false;
        let narrow = words.text_lines(&mut text)[1].width;
        words.style |= UPPER | UNDERLINE;
        let lines = words.text_lines(&mut text);
        assert!(lines[1].shown == "SMALL" && lines[1].width > narrow);
        // The line under it is drawn below the words.
        words.text = "small".into();
        let pixels = drawn(&words, 200, 60);
        let under = 10 + (Text::line_height(20) as f32 * 0.86) as i32;
        assert!(pixels[(under * 200 + 20) as usize] != 0);
    }

    #[test]
    fn where_a_border_lies_and_a_shadow_are_kept_in_its_line() {
        let mut boxed = Shape::new(Tool::Rect, 0x123456, 3.0, (1.0, 2.0));
        boxed.points[1] = (50.0, 60.0);
        (boxed.edge, boxed.shadow) = (OUTSIDE, Some(crate::frame::Layer { x: 2, y: 8, blur: 20, spread: -3, color: 0x4011_2233 }));
        let back = Shape::read(&boxed.write()).unwrap();
        assert_eq!((back.edge, back.shadow, back.align), (OUTSIDE, boxed.shadow, boxed.align));
        // A hatched fill is kept too.
        boxed.hatch = true;
        assert!(Shape::read(&boxed.write()).unwrap().hatch);
        // And the size its words are meant to be, fitted to it.
        boxed.nominal = 22;
        assert_eq!(Shape::read(&boxed.write()).unwrap().nominal, 22);
        // And where it links to, whatever is in the address.
        for link in ["https://example.com/a,b?c=50%25&d=1", "#42", "frame:Hero, v2", "-"] {
            boxed.link = link.into();
            assert_eq!(Shape::read(&boxed.write()).unwrap().link, link);
        }
        // And what its hatch is crossed by, and how loosely it is drawn.
        (boxed.pattern, boxed.rough) = (PATTERN_DOTS, ROUGH_LOOSE);
        let back = Shape::read(&boxed.write()).unwrap();
        assert_eq!((back.pattern, back.rough), (PATTERN_DOTS, ROUGH_LOOSE));
        // And one from before any of them has none of them: no link, lines,
        // drawn as loosely as ever.
        let plain = Shape::new(Tool::Rect, 0x123456, 3.0, (1.0, 2.0)).write();
        let older = plain.replacen(",0,-,-,-,0,0,0,0,0,0:0,0,0,0,0,-,-,0,1,-,256\t", "\t", 1);
        assert_ne!(older, plain);
        let back = Shape::read(&older).unwrap();
        assert_eq!((back.edge, back.shadow, back.link.as_str(), back.pattern, back.rough), (CENTER, None, "", PATTERN_LINES, ROUGH_NORMAL));
    }

    #[test]
    fn a_hatched_fill_is_crossed_one_way_or_both_or_dotted_and_wanders_a_little_by_hand() {
        let inside = Mask { bounds: Rect::new(0, 0, 96, 96), alpha: vec![255; 96 * 96] };
        let covered = |mask: &Mask| mask.alpha.iter().filter(|&&cover| cover > 128).count();
        let (lines, cross, dots) = [PATTERN_LINES, PATTERN_CROSS, PATTERN_DOTS].map(|pattern| hatched(&inside, 1.0, (0.0, 0.0), pattern, None)).into();
        // Lines up to the right: about a fifth of it. Crossed: those and
        // as many more down to the right, every line of the first kept.
        let share = |count: usize| count as f32 / (96.0 * 96.0);
        assert!((0.15..0.25).contains(&share(covered(&lines))), "{}", share(covered(&lines)));
        assert!(share(covered(&cross)) > share(covered(&lines)) * 1.7);
        assert!(lines.alpha.iter().zip(&cross.alpha).all(|(line, both)| both >= line));
        // Down to the right as well: along x - y = 0 crossed, not along it
        // for lines alone.
        assert!((10..80).all(|at| cross.alpha[at * 96 + at] > 128) && (10..80).filter(|&at| lines.alpha[at * 96 + at] > 128).count() < 30);
        // Dots: a few in a hundred, none wider than a dot.
        assert!((0.04..0.14).contains(&share(covered(&dots))), "{}", share(covered(&dots)));
        let widest = dots.alpha.chunks(96).map(|row| row.split(|&cover| cover <= 128).map(<[u8]>::len).max().unwrap_or(0)).max().unwrap_or(0);
        assert!((1..=3).contains(&widest), "{widest}");
        // By hand, each a little off where it would be, about as much ink.
        for (pattern, clean) in [(PATTERN_LINES, &lines), (PATTERN_CROSS, &cross), (PATTERN_DOTS, &dots)] {
            let hand = hatched(&inside, 1.0, (0.0, 0.0), pattern, Some(0x1234_5678));
            assert!(hand.alpha != clean.alpha, "pattern {pattern} wanders by hand");
            assert!((covered(&hand) as f32 / covered(clean) as f32 - 1.0).abs() < 0.3, "pattern {pattern}: as much ink");
        }
        // Kept in the file: crossed, by hand, loosely.
        let mut boxed = Shape::new(Tool::Rect, 0x1971C2, 2.0, (10.0, 10.0));
        (boxed.points[1], boxed.filled, boxed.hatch, boxed.pattern) = ((90.0, 70.0), true, true, PATTERN_CROSS);
        assert_eq!(Shape::read(&boxed.write()).unwrap().pattern, PATTERN_CROSS);
    }

    #[test]
    fn neat_hardly_wanders_and_loose_wanders_further_and_goes_over_each_line_twice() {
        // How far its ink strays either side of a straight line, and how
        // many strokes it is, at each roughness.
        let mut line = Shape::new(Tool::Line, 0x1E1E1E, 2.0, (20.0, 50.0));
        (line.points[1], line.sketch) = ((420.0, 50.0), true);
        let stray = |shape: &Shape| shape.sketch_strokes().iter().flat_map(|ink| ink.points.iter().map(|p| (p.1 - 50.0).abs())).fold(0.0f32, f32::max);
        let strokes = |shape: &Shape| shape.sketch_strokes().len();
        let mut at = |rough: u8| {
            line.rough = rough;
            line.touch();
            (stray(&line), strokes(&line))
        };
        let (neat, normal, loose) = (at(ROUGH_NEAT), at(ROUGH_NORMAL), at(ROUGH_LOOSE));
        assert!(neat.0 < normal.0 * 0.5, "neat {} against {}", neat.0, normal.0);
        assert!(loose.0 > normal.0 * 1.5, "loose {} against {}", loose.0, normal.0);
        assert_eq!((neat.1, normal.1, loose.1), (1, 1, 2), "loose, gone over twice");
        // A box and an oval too, and a diamond, gone round twice loose.
        for (tool, form) in [(Tool::Rect, FORM_BOX), (Tool::Ellipse, FORM_BOX), (Tool::Rect, FORM_DIAMOND)] {
            let mut boxed = Shape::new(tool, 0x1E1E1E, 2.0, (20.0, 20.0));
            (boxed.points[1], boxed.sketch, boxed.form) = ((220.0, 120.0), true, form);
            let count = |shape: &Shape| if shape.has_form() { shape.form_strokes().len() } else { shape.sketch_strokes().len() };
            let once = count(&boxed);
            boxed.rough = ROUGH_LOOSE;
            assert_eq!(count(&boxed), once * 2, "{tool:?} {form}");
        }
    }

    #[test]
    fn a_tables_tabs_and_a_boxs_stamps_are_kept_in_its_line() {
        let mut table = Shape::new(Tool::Rect, 0x1971C2, 2.0, (0.0, 0.0));
        table.points[1] = (300.0, 90.0);
        (table.form, table.text) = (FORM_GRID, "Name\tRole\nAda\tEngineer\\n\nGrace\t".into());
        table.stamps = vec![3, 0, 4];
        let back = Shape::read(&table.write()).unwrap();
        assert_eq!((back.form, back.text.as_str(), back.stamps.clone()), (FORM_GRID, "Name\tRole\nAda\tEngineer\\n\nGrace\t", vec![3, 0, 4]));
        // None is a dash, and one from before stamps has none.
        table.stamps.clear();
        let line = table.write();
        assert!(Shape::read(&line).unwrap().stamps.is_empty());
        let older = line.replacen(",-,256\t", "\t", 1);
        assert_ne!(older, line);
        assert!(Shape::read(&older).unwrap().stamps.is_empty());
    }

    #[test]
    fn a_white_edge_goes_round_a_line_and_a_sketch_is_drawn_by_hand() {
        let mut line = Shape::new(Tool::Line, 0xFF0000, 4.0, (10.0, 30.0));
        (line.points[1], line.halo) = ((110.0, 30.0), true);
        let pixels = drawn(&line, 120, 60);
        assert_eq!((pixels[30 * 120 + 60], pixels[34 * 120 + 60]), (0xFF0000, 0xFFFFFF));
        // Sketched, a box is still where it was drawn, each time the same.
        let mut boxed = Shape::new(Tool::Rect, 0xFF0000, 3.0, (30.0, 30.0));
        (boxed.points[1], boxed.sketch) = ((130.0, 90.0), true);
        let once = drawn(&boxed, 160, 120);
        assert!(once.iter().filter(|&&pixel| pixel != 0).count() > 400);
        assert!(once[60 * 160 + 80] == 0 && once == drawn(&boxed, 160, 120));
        assert!(boxed.hit(30, 60, &mut Text::load()));
    }

    #[test]
    fn heads_lines_elbows_and_sketches_are_written_down_and_read_back() {
        let mut arrow = Shape::new(Tool::Arrow, 0x0090FF, 3.5, (10.0, 20.0));
        arrow.points[1] = (90.0, 70.0);
        (arrow.heads, arrow.ends, arrow.dotted, arrow.halo, arrow.elbow, arrow.sketch) = ([true, true], [DIAMOND_HEAD, BAR_HEAD], true, true, true, true);
        let back = Shape::read(&arrow.write()).expect("read back");
        assert_eq!((back.ends, back.dotted, back.halo, back.elbow, back.sketch), ([DIAMOND_HEAD, BAR_HEAD], true, true, true, true));
    }

    #[test]
    fn distances_are_negative_inside_and_grow_outside() {
        assert!((segment((0.0, 3.0), (-5.0, 0.0), (5.0, 0.0)) - 3.0).abs() < 1e-4);
        assert!((segment((8.0, 4.0), (-5.0, 0.0), (5.0, 0.0)) - 5.0).abs() < 1e-4);
        let (a, b, c) = ((0.0, 0.0), (10.0, 0.0), (0.0, 10.0));
        assert!(triangle((2.0, 2.0), a, b, c) < 0.0);
        assert!((triangle((5.0, -3.0), a, b, c) - 3.0).abs() < 1e-4);
        // The same whichever way round its corners are given.
        assert!(triangle((2.0, 2.0), a, c, b) < 0.0);
        assert!((round_box(12.0, 0.0, 10.0, 5.0, 2.0) - 2.0).abs() < 1e-4);
        assert!(round_box(0.0, 0.0, 10.0, 5.0, 2.0) < 0.0);
        assert!(ellipse(0.0, 0.0, 10.0, 5.0) < 0.0);
        assert!(ellipse(10.0, 0.0, 10.0, 5.0).abs() < 1e-4);
        assert!((ellipse(12.0, 0.0, 10.0, 5.0) - 2.0).abs() < 0.5);
    }

    #[test]
    fn every_shape_as_it_is_begun_is_drawn_and_hit_and_bounded() {
        // As each is when the pointer has only just been pressed: a pen
        // and a marker with one point, the rest with their points all in
        // one place. None of them is to fall over.
        let mut text = Text::load();
        let mut pixels = vec![0u32; 200 * 200];
        for (tool, _) in TOOL_NAMES {
            let shape = Shape::new(tool, 0xFF0000, 4.0, (100.0, 100.0));
            shape.draw(&mut Canvas::new(&mut pixels, 200, 200), &mut text);
            let _ = (shape.bounds(&mut text), shape.hit(100, 100, &mut text), shape.is_slight());
        }
    }

    #[test]
    fn a_line_covers_the_pixels_along_it_and_is_hit_near_it() {
        let mut text = Text::load();
        let mut line = Shape::new(Tool::Line, 0xFF0000, 4.0, (10.0, 10.0));
        line.points[1] = (50.0, 10.0);
        let mut pixels = vec![0u32; 60 * 20];
        line.draw(&mut Canvas::new(&mut pixels, 60, 20), &mut text);
        assert_eq!(pixels[10 * 60 + 30], 0xFF0000);
        assert_eq!(pixels[2 * 60 + 30], 0);
        assert!(line.hit(30, 12, &mut text));
        assert!(!line.hit(30, 19, &mut text));
        // Moved, it is drawn where it now is.
        line.translate(0.0, 5.0);
        let mut pixels = vec![0u32; 60 * 20];
        line.draw(&mut Canvas::new(&mut pixels, 60, 20), &mut text);
        assert_eq!(pixels[15 * 60 + 30], 0xFF0000);
        assert_eq!(pixels[9 * 60 + 30], 0);
    }

    #[test]
    fn a_shape_written_down_is_read_back_the_same() {
        let mut arrow = Shape::new(Tool::Arrow, 0x0090FF, 3.5, (10.5, 20.0));
        (arrow.points[1], arrow.heads, arrow.dashed) = ((-4.0, 99.25), [true, true], true);
        let mut badge = Shape::new(Tool::Badge, 0xE54D2E, 2.0, (5.0, 6.0));
        (badge.text, badge.fill, badge.number, badge.face, badge.font_px, badge.angle) = ("two\nlines \\ and a slash".to_owned(), 0xFEEBE7, 4, 2, 26, 0.75);
        for shape in [arrow, badge] {
            let back = Shape::read(&shape.write()).expect("read back");
            assert_eq!((back.tool, back.color, back.points.clone(), back.text.as_str(), back.angle), (shape.tool, shape.color, shape.points.clone(), shape.text.as_str(), shape.angle));
            assert_eq!((back.heads, back.dashed, back.fill, back.number, back.face, back.font_px, back.stroke), (shape.heads, shape.dashed, shape.fill, shape.number, shape.face, shape.font_px, shape.stroke));
        }
        let mut boxed = Shape::new(Tool::Rect, 0x161616, 3.5, (1.0, 2.0));
        (boxed.points[1], boxed.filled, boxed.fill) = ((40.0, 30.0), true, 0xFFE629);
        let back = Shape::read(&boxed.write()).expect("read back");
        assert_eq!((back.filled, back.border, back.fill, back.color), (true, true, 0xFFE629, 0x161616));
        assert!(Shape::read("nonsense").is_none());
        assert!(Shape::read("arrow\tzz\t1\t0\t0\t16\t0\t01\t0\tFFFFFF\t0\t1,2 3,4\t").is_none());
    }

    #[test]
    fn a_box_filled_before_fills_had_their_own_color_is_filled_in_its_color_with_no_border() {
        let old = "rect\tE5484D\t3.5\t1\t6\t18\t0\t01\t0,256,0,0\tFFFFFF\t0\t10,10 50,40\t";
        let shape = Shape::read(old).expect("read");
        assert_eq!((shape.filled, shape.border, shape.fill), (true, false, 0xE5484D));
        let outlined = Shape::read(&old.replacen("\t1\t6\t", "\t0\t6\t", 1)).expect("read");
        assert_eq!((outlined.filled, outlined.border), (false, true));
    }

    #[test]
    fn a_box_with_a_border_and_a_fill_has_each_in_its_own_color_and_is_hit_inside() {
        let mut text = Text::load();
        let mut boxed = Shape::new(Tool::Rect, 0xFF0000, 4.0, (10.0, 10.0));
        (boxed.points[1], boxed.filled, boxed.fill) = ((70.0, 50.0), true, 0x00FF00);
        let mut pixels = vec![0u32; 80 * 60];
        boxed.draw(&mut Canvas::new(&mut pixels, 80, 60), &mut text);
        assert_eq!((pixels[30 * 80 + 40], pixels[30 * 80 + 10], pixels[5 * 80 + 40]), (0x00FF00, 0xFF0000, 0));
        assert!(boxed.hit(40, 30, &mut text));
        boxed.filled = false;
        boxed.touch();
        assert!(!boxed.hit(40, 30, &mut text) && boxed.hit(10, 30, &mut text));
    }

    #[test]
    fn a_turned_box_is_drawn_and_hit_where_it_is_turned_to() {
        // A wide, low bar about (60, 50), turned a quarter: tall and narrow.
        let mut text = Text::load();
        let mut bar = Shape::new(Tool::Rect, 0xFF0000, 2.0, (20.0, 45.0));
        (bar.points[1], bar.filled, bar.border, bar.fill, bar.angle) = ((100.0, 55.0), true, false, 0xFF0000, std::f32::consts::FRAC_PI_2);
        assert!(bar.hit(60, 20, &mut text));
        assert!(!bar.hit(25, 50, &mut text));
        let mut pixels = vec![0u32; 120 * 100];
        bar.draw(&mut Canvas::new(&mut pixels, 120, 100), &mut text);
        assert_eq!((pixels[20 * 120 + 60], pixels[50 * 120 + 25]), (0xFF0000, 0));
        let place = bar.bounds(&mut text);
        assert!(place.w < 20 && place.h > 70, "{place:?}");
    }

    #[test]
    fn turned_words_are_drawn_turned_and_a_line_turns_by_its_points() {
        let mut text = Text::load();
        let mut words = Shape::new(Tool::Text, 0xFFFFFF, 2.0, (40.0, 110.0));
        (words.text, words.font_px) = ("Hello world".to_owned(), 20);
        let extent = |words: &Shape, text: &mut Text| {
            let mut pixels = vec![0u32; 240 * 240];
            words.draw(&mut Canvas::new(&mut pixels, 240, 240), text);
            let lit: Vec<(usize, usize)> = pixels.iter().enumerate().filter(|(_, p)| **p != 0).map(|(at, _)| (at % 240, at / 240)).collect();
            let span = |pick: fn(&(usize, usize)) -> usize| lit.iter().map(pick).max().unwrap_or(0) - lit.iter().map(pick).min().unwrap_or(0);
            (span(|p| p.0), span(|p| p.1))
        };
        let (wide, high) = extent(&words, &mut text);
        assert!(wide > high * 2);
        let middle = words.centre(&mut text);
        words.turn(std::f32::consts::FRAC_PI_2, middle, &mut text);
        let (wide, high) = extent(&words, &mut text);
        assert!(high > wide * 2, "{wide} \u{d7} {high}");
        // Hit where the turned words are, and not where they were.
        let (x, y) = (middle.0.round() as i32, middle.1.round() as i32);
        assert!(words.hit(x, y - 40, &mut text) && !words.hit(x - 50, y, &mut text));

        let mut line = Shape::new(Tool::Line, 0, 2.0, (0.0, 0.0));
        line.points[1] = (100.0, 0.0);
        line.turn(std::f32::consts::FRAC_PI_2, (50.0, 0.0), &mut text);
        assert_eq!(line.angle, 0.0);
        assert!((line.points[0].0 - 50.0).abs() < 0.01 && (line.points[0].1 + 50.0).abs() < 0.01);
    }

    #[test]
    fn shift_makes_squares_and_straight_lines() {
        assert_eq!(constrained(Tool::Rect, (0.0, 0.0), (30.0, -10.0)), (30.0, -30.0));
        let (x, y) = constrained(Tool::Line, (0.0, 0.0), (100.0, 8.0));
        assert!((x - 100.32).abs() < 0.1 && y.abs() < 1e-3);
    }

    #[test]
    fn an_arrow_stuck_to_a_box_goes_with_it_and_stops_at_its_edge() {
        let mut text = Text::load();
        let mut boxed = Shape::new(Tool::Rect, 0, 2.0, (100.0, 100.0));
        boxed.points[1] = (200.0, 160.0);
        let mut arrow = Shape::new(Tool::Arrow, 0, 2.0, (0.0, 130.0));
        arrow.points[1] = (150.0, 130.0);
        // Put down well inside it, it is stuck to it as a whole, and stops
        // short of its left side on the way from the other end.
        let anchors = [boxed.anchor(&mut text).unwrap()];
        arrow.stick(1, arrow.points[1], &anchors, 8.0);
        assert_eq!(arrow.stuck[1], Some((boxed.id, WHOLE, WHOLE)));
        assert!(follow(std::iter::once(&mut arrow), &anchors));
        assert!((arrow.points[1].0 - (100.0 - STUCK_GAP)).abs() < 0.01 && (arrow.points[1].1 - 130.0).abs() < 0.01, "{:?}", arrow.points[1]);
        // The box moved, the arrow goes with it.
        boxed.translate(300.0, 0.0);
        follow(std::iter::once(&mut arrow), &[boxed.anchor(&mut text).unwrap()]);
        assert!((arrow.points[1].0 - (400.0 - STUCK_GAP)).abs() < 0.01, "{:?}", arrow.points[1]);
        // Put down at its edge, at that spot of it.
        arrow.stick(0, (400.0, 100.0), &[boxed.anchor(&mut text).unwrap()], 8.0);
        assert_eq!(arrow.stuck[0], Some((boxed.id, -1.0, -1.0)));
        // Saved and read back, it is still stuck, and the box is still
        // what it is stuck to; and with the box gone, it lets go.
        let back = Shape::read(&arrow.write()).unwrap();
        assert_eq!((back.id, back.stuck), (arrow.id, arrow.stuck));
        assert_eq!(Shape::read(&boxed.write()).unwrap().id, boxed.id);
        follow(std::iter::once(&mut arrow), &[]);
        assert_eq!(arrow.stuck, [None, None]);
        assert_ne!(boxed.copied().id, boxed.id);
    }
}
