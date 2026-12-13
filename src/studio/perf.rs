//! How long the canvas takes to draw a frame of the window, for each kind
//! of thing done in it, on a large window full of layers: two large
//! pictures, two hundred shapes and text. Run by hand, with
//! `cargo test --release draw_timings -- --ignored --nocapture`.

use super::*;
use std::time::{Duration, Instant};

/// A picture with something in it all over, as a photograph has.
fn photo(width: i32, height: i32, seed: u32) -> Image {
    Image::new(width, height, (0..width * height).map(|at| {
        let (x, y) = ((at % width) as u32, (at / width) as u32);
        let wave = (x.wrapping_mul(7) ^ y.wrapping_mul(13)).wrapping_add(seed) & 0xFF;
        0xFF00_0000 | (x * 255 / width as u32) << 16 | (y * 255 / height as u32) << 8 | wave
    }).collect())
}

fn full(width: i32, height: i32) -> Studio {
    let mut studio = Studio::new(Doc::new(2400, 1600), Text::load(), width, height, std::env::temp_dir(), "perf-%Y.png".into());
    studio.add_picture(photo(2000, 1300, 1), "one");
    studio.add_picture(photo(1600, 1000, 2), "two");
    for at in 0..200 {
        let (x, y) = (60.0 + (at % 20) as f32 * 115.0, 60.0 + (at / 20) as f32 * 150.0);
        let tool = [Tool::Rect, Tool::Ellipse, Tool::Arrow, Tool::Rect, Tool::Text][at % 5];
        let mut shape = Shape::new(tool, 0xE5484D + at as u32 * 97, 3.5, (x, y));
        match tool {
            Tool::Text => shape.text = format!("Label {at}"),
            _ => shape.points[1] = (x + 90.0, y + 110.0),
        }
        if at % 3 == 0 && tool == Tool::Rect {
            (shape.filled, shape.fill) = (true, 0x3E63DD);
        }
        studio.doc.layers.push(Layer::shape(shape));
    }
    studio.changed();
    studio
}

fn figures(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |part: usize| times[(times.len() * part / 100).min(times.len() - 1)];
    println!("  {name:<28} median {:>8.2?}   90% {:>8.2?}   most {:>8.2?}", at(50), at(90), times[times.len() - 1]);
}

/// Each step done, then the window drawn, timed together, as the canvas
/// does for each run of events.
fn timed(studio: &mut Studio, out: &mut [u32], steps: i32, mut step: impl FnMut(&mut Studio, i32)) -> Vec<Duration> {
    (0..steps)
        .map(|at| {
            let began = Instant::now();
            step(studio, at);
            if studio.take_dirty() {
                studio.draw(out);
            }
            began.elapsed()
        })
        .collect()
}

/// The same canvas written to a file, to open in hotshot itself:
/// `PERF_CANVAS=/some/where.hotshot cargo test --release write_full_canvas -- --ignored`.
#[test]
#[ignore]
fn write_full_canvas() {
    let Some(path) = std::env::var_os("PERF_CANVAS") else { return };
    let mut studio = full(1400, 900);
    studio.path = Some(PathBuf::from(path));
    studio.save(false);
    studio.wait_saved();
}

/// How long drawing the frame of the full canvas takes at the size of a
/// 4K screen, all of it, and only its pictures or only its shapes.
#[test]
#[ignore]
fn render_timings() {
    let studio = full(3840, 2160);
    let mut text = Text::load();
    let times = 1.6;
    let part = Rect::new(0, 0, 3840, 2160);
    let pictures = Doc { layers: studio.doc.layers.iter().filter(|layer| matches!(layer.kind, Kind::Picture(_))).cloned().collect(), ..studio.doc.clone() };
    let shapes = Doc { layers: studio.doc.layers.iter().filter(|layer| matches!(layer.kind, Kind::Shape(_))).cloned().collect(), ..studio.doc.clone() };
    let empty = Doc { layers: Vec::new(), ..studio.doc.clone() };
    let only = |tool: Tool| Doc { layers: studio.doc.layers.iter().filter(|layer| matches!(&layer.kind, Kind::Shape(shape) if shape.tool == tool)).cloned().collect(), ..studio.doc.clone() };
    let (rects, ovals, arrows, words) = (only(Tool::Rect), only(Tool::Ellipse), only(Tool::Arrow), only(Tool::Text));
    for (name, doc) in [("everything", &studio.doc), ("pictures", &pictures), ("shapes", &shapes), ("80 boxes", &rects), ("40 ovals", &ovals), ("40 arrows", &arrows), ("40 texts", &words), ("nothing", &empty)] {
        figures(name, (0..5).map(|_| {
            let began = Instant::now();
            std::hint::black_box(doc.render_part(times, part, &mut text));
            began.elapsed()
        }).collect());
    }
}

#[test]
#[ignore]
fn draw_timings() {
    for (width, height) in [(3840, 2160), (1776, 1540)] {
        println!("{width}x{height}:");
        let mut studio = full(width, height);
        let mut out = vec![0u32; (width * height) as usize];
        studio.draw(&mut out);
        let none = Mods::default();
        let middle = (width / 2, height / 2);
        let empty = studio.to_window((2350.0, 1580.0));
        figures("first draw", timed(&mut studio, &mut out, 1, |studio, _| studio.dirty = true));
        figures("hover over the page", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(empty.0 + at % 7, empty.1 + at % 5, none)));
        let shape = studio.to_window((60.0 + 45.0, 60.0 + 50.0));
        figures("hover over shapes", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(shape.0 + (at % 9) * 12, shape.1, none)));
        figures("hover over the panel", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(width - 150, 200 + at * 7, none)));
        studio.pointer_moved(shape.0, shape.1, none);
        studio.pressed(1, 1000);
        assert!(matches!(studio.drag, Drag::Move { .. }) && !studio.selected.is_empty());
        figures("drag a shape", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(shape.0 + at * 3, shape.1 + at * 2, none)));
        studio.released();
        studio.pointer_moved(empty.0, empty.1, none);
        studio.pressed(1, 5000);
        figures("marquee", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(empty.0 - at * 10, empty.1 - at * 6, none)));
        studio.released();
        let text = studio.doc.layers.iter().position(|layer| matches!(&layer.kind, Kind::Shape(shape) if shape.tool == Tool::Text)).unwrap_or(0);
        studio.selected = vec![text];
        studio.edit_text(text);
        figures("type text", timed(&mut studio, &mut out, 40, |studio, at| {
            studio.key(Key::Char((b'a' + (at % 26) as u8) as char), none, true);
        }));
        studio.key(Key::Escape, none, true);
        let ctrl = Mods { ctrl: true, ..none };
        studio.wheel_at(middle.0, middle.1, ctrl);
        figures("wheel zoom", timed(&mut studio, &mut out, 30, |studio, at| studio.scrolled(0.0, if at < 15 { -1.0 } else { 1.0 })));
        studio.moving = Some(Instant::now() - SETTLE);
        figures("sharp after zoom", timed(&mut studio, &mut out, 1, |studio, _| studio.settle()));
        studio.wheel_at(middle.0, middle.1, none);
        figures("wheel pan", timed(&mut studio, &mut out, 30, |studio, at| studio.scrolled(0.0, if at < 15 { 0.5 } else { -0.5 })));
    }
}

/// A board as one is drawn by hand: thirty boxes with words in them, in
/// rows of six, twenty arrows across the rows tied to them, and two down
/// between rows, one from the box near the middle, which has three; the
/// pointer in hand, nothing picked out. Gives the box with three arrows,
/// and one with none.
pub(super) fn busy_board(width: i32, height: i32, zoom: f32) -> (Studio, usize, usize) {
    use super::board::tests::{press_key, pull, type_in};
    let mut studio = Studio::with_pages(board::board_pages(), Text::load(), width, height, std::env::temp_dir(), "perf-%Y.png".into());
    (studio.zoom, studio.pan) = (zoom, (0.0, 0.0));
    let none = Mods::default();
    let corner = |at: usize| (120.0 + (at % 6) as f32 * 240.0, 120.0 + (at / 6) as f32 * 160.0);
    press_key(&mut studio, Key::Char('r'), none);
    for at in 0..30 {
        let (x, y) = corner(at);
        pull(&mut studio, (x, y), (x + 150.0, y + 72.0), none);
        type_in(&mut studio, &format!("Service {at}"));
        press_key(&mut studio, Key::Enter, none);
    }
    press_key(&mut studio, Key::Escape, none);
    let mut arrows = Vec::new();
    for row in 0..5 {
        for column in 0..4 {
            arrows.push((row * 6 + column, row * 6 + column + 1));
        }
    }
    arrows.push((8, 14));
    arrows.push((21, 27));
    for (from, to) in arrows {
        let (a, b) = (corner(from), corner(to));
        press_key(&mut studio, Key::Char('a'), none);
        let (start, end) = match b.1 > a.1 {
            true => ((a.0 + 75.0, a.1 + 80.0), (b.0 + 75.0, b.1 - 8.0)),
            false => ((a.0 + 158.0, a.1 + 36.0), (b.0 - 8.0, b.1 + 36.0)),
        };
        pull(&mut studio, start, end, none);
        press_key(&mut studio, Key::Escape, none);
    }
    press_key(&mut studio, Key::Escape, none);
    studio.selected.clear();
    let id = |studio: &Studio, at: usize| match &studio.doc.layers[at].kind {
        Kind::Shape(shape) => shape.id,
        Kind::Picture(_) => 0,
    };
    let tied = |studio: &Studio, at: usize| studio.doc.layers.iter().filter(|layer| matches!(&layer.kind, Kind::Shape(arrow) if arrow.stuck.iter().flatten().any(|s| s.0 == id(studio, at)))).count();
    let boxes = studio.doc.layers.iter().filter(|layer| matches!(&layer.kind, Kind::Shape(shape) if shape.tool == Tool::Rect)).count();
    let lines = studio.doc.layers.iter().filter(|layer| matches!(&layer.kind, Kind::Shape(shape) if shape.sticks())).count();
    assert!(boxes == 30 && lines == 22, "{boxes} boxes, {lines} arrows tied");
    assert_eq!(tied(&studio, 8), 3);
    (studio, 8, 29)
}

/// How long each step of a drag of a box on a busy board takes, the
/// pointer moved and the window drawn, apart and together, and with a
/// picture pasted on it: `cargo test --release board_timings -- --ignored
/// --nocapture`.
#[test]
#[ignore]
fn board_timings() {
    for (width, height, zoom) in [(1600, 1000, 1.0), (3840, 2160, 2.0)] {
        println!("{width}x{height}:");
        let (mut studio, three, lone) = busy_board(width, height, zoom);
        let mut out = vec![0u32; (width * height) as usize];
        studio.draw(&mut out);
        let none = Mods::default();
        figures("first draw", timed(&mut studio, &mut out, 3, |studio, _| studio.dirty = true));
        let empty = studio.to_window_page((60.0, 950.0));
        figures("hover over the board", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(empty.0 + at % 7, empty.1 + at % 5, none)));
        let at = into(&mut studio, lone);
        drag_timings(&mut studio, &mut out, "drag a lone box", at);
        let at = into(&mut studio, three);
        drag_timings(&mut studio, &mut out, "drag a box, 3 arrows", at);
        for source in [(1920, 1080), (3840, 2160)] {
            println!(" with a {}x{} picture:", source.0, source.1);
            let (mut studio, three, lone, picture, tied) = busy_board_with_picture(width, height, zoom, source);
            studio.draw(&mut out);
            figures("first draw", timed(&mut studio, &mut out, 3, |studio, _| studio.dirty = true));
            figures("hover over the board", timed(&mut studio, &mut out, 60, |studio, at| studio.pointer_moved(empty.0 + at % 7, empty.1 + at % 5, none)));
            let at = into(&mut studio, lone);
            drag_timings(&mut studio, &mut out, "drag a lone box", at);
            let at = into(&mut studio, three);
            drag_timings(&mut studio, &mut out, "drag a box, 3 arrows", at);
            let at = into(&mut studio, tied);
            drag_timings(&mut studio, &mut out, "drag a box tied to it", at);
            let at = into(&mut studio, picture);
            drag_timings(&mut studio, &mut out, "drag the picture", at);
            // A box drawn round it, under it, and it moved a little to be
            // in that; and that box dragged by its foot.
            let (mut studio, ..) = busy_board_with_picture(width, height, zoom, source);
            board::tests::press_key(&mut studio, Key::Char('r'), none);
            board::tests::pull(&mut studio, (40.0, 790.0), (780.0, 1240.0), none);
            board::tests::press_key(&mut studio, Key::Escape, none);
            board::tests::press_key(&mut studio, Key::Escape, none);
            let drawn = studio.doc.layers.pop().expect("a box drawn");
            studio.doc.layers.insert(picture, drawn);
            studio.changed();
            board::tests::pull(&mut studio, (400.0, 880.0), (410.0, 890.0), none);
            studio.key(Key::Escape, none, true);
            studio.selected.clear();
            let picture = picture + 1;
            let id = studio.id_of(picture);
            let holder = studio.holder_of(id).and_then(|holder| studio.index_of(holder)).expect("the picture is in a box");
            let (x, y, _, h) = studio.box_frame(holder);
            studio.draw(&mut out);
            drag_timings(&mut studio, &mut out, "drag a box it is in", (x + 20.0, y + h - 6.0));
        }
    }
}

/// The busy board with a picture pasted on it, `source` pixels large and
/// shown 640 by 360 below its left boxes, and an arrow from the box
/// above it tied to it. Gives the box with three arrows, the lone one,
/// the picture and the box tied to it.
fn busy_board_with_picture(width: i32, height: i32, zoom: f32, source: (i32, i32)) -> (Studio, usize, usize, usize, usize) {
    use super::board::tests::{press_key, pull};
    let (mut studio, three, lone) = busy_board(width, height, zoom);
    let none = Mods::default();
    studio.drop_picture(photo(source.0, source.1, 3), "shot", None);
    let picture = studio.doc.layers.len() - 1;
    let Kind::Picture(at) = &mut studio.doc.layers[picture].kind else { unreachable!() };
    (at.cx, at.cy, at.w, at.h) = (400.0, 1000.0, 640.0, 360.0);
    let id = at.id;
    studio.changed();
    press_key(&mut studio, Key::Escape, none);
    // From the bottom of the second box of the fourth row to the top of
    // the picture.
    press_key(&mut studio, Key::Char('a'), none);
    pull(&mut studio, (435.0, 674.0), (430.0, 826.0), none);
    press_key(&mut studio, Key::Escape, none);
    press_key(&mut studio, Key::Escape, none);
    studio.selected.clear();
    let tied = studio.doc.layers.iter().any(|layer| matches!(&layer.kind, Kind::Shape(arrow) if arrow.stuck.iter().flatten().any(|s| s.0 == id)));
    assert!(tied, "no arrow tied to the picture");
    (studio, three, lone, picture, 19)
}

/// A point of the board a third of the way into a layer.
fn into(studio: &mut Studio, layer: usize) -> (f32, f32) {
    let (x, y, w, h) = studio.doc.layers[layer].bounds(&mut studio.text);
    (x + w * 0.3, y + h * 0.3)
}

/// Each step of a drag from a point of the board, the pointer moved and
/// the window drawn, timed apart and together; and how many of the steps
/// were drawn again only in part.
fn drag_timings(studio: &mut Studio, out: &mut [u32], name: &str, from: (f32, f32)) {
    let none = Mods::default();
    let start = studio.to_window_page(from);
    studio.pointer_moved(start.0, start.1, none);
    studio.last_press.0 = 0;
    studio.pressed(1, 100_000);
    let (mut moves, mut draws, mut partly) = (Vec::new(), Vec::new(), 0);
    for at in 0..80 {
        let began = Instant::now();
        studio.pointer_moved(start.0 + at * 3, start.1 - at * 2, none);
        moves.push(began.elapsed());
        partly += usize::from(studio.touched.is_some());
        let began = Instant::now();
        if studio.take_dirty() {
            studio.draw(out);
        }
        draws.push(began.elapsed());
    }
    studio.released();
    figures(name, moves.iter().zip(&draws).map(|(a, b)| *a + *b).collect());
    figures("  pointer moved", moves);
    figures(&format!("  drawn, {partly} of 80 in part"), draws);
    studio.key(Key::Escape, none, true);
    studio.selected.clear();
}

/// How long keeping a board with a large picture on it in its file holds
/// up the window, and how long writing it takes:
/// `cargo test --release save_timings -- --ignored --nocapture`.
#[test]
#[ignore]
fn save_timings() {
    for source in [(1920, 1080), (3840, 2160)] {
        let (mut studio, _, _, picture, _) = busy_board_with_picture(1600, 1000, 1.0, source);
        // Grain all over, as a photograph has, for a PNG as large as one's.
        let mut seed = 0x9E37_79B9u32;
        let grainy = photo(source.0, source.1, 3).levels[0].2.iter().map(|&pixel| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            pixel ^ (seed & 0x0F0F0F)
        }).collect();
        if let Kind::Picture(at) = &mut studio.doc.layers[picture].kind {
            at.image = Arc::new(Image::new(source.0, source.1, grainy));
        }
        let path = std::env::temp_dir().join(format!("hotshot-save-timings-{}.hotshot", std::process::id()));
        studio.path = Some(path.clone());
        println!("with a {}x{} picture:", source.0, source.1);
        figures("gathered", (0..5).map(|_| {
            let began = Instant::now();
            std::hint::black_box(studio.gathered());
            began.elapsed()
        }).collect());
        let pages = studio.gathered();
        figures("written out", (0..5).map(|_| {
            let began = Instant::now();
            std::hint::black_box(write_pages(&pages));
            began.elapsed()
        }).collect());
        let mut waits = Vec::new();
        figures("saved, the window held", (0..5).map(|_| {
            let began = Instant::now();
            studio.save(false);
            let held = began.elapsed();
            let began = Instant::now();
            studio.wait_saved();
            waits.push(began.elapsed());
            held
        }).collect());
        figures("  then written meanwhile", waits);
        let _ = std::fs::remove_file(&path);
    }
}

#[test]
#[ignore]
fn extra_timings() {
    let (w, h) = (3840, 2160);
    let img = photo(w, h, 7);
    let src = img.levels[0].2.clone();
    let mut dst = vec![0u32; (w * h) as usize];

    figures("canvas::copy_into 4K", (0..15).map(|_| {
        let t = Instant::now();
        canvas::copy_into(&mut dst, &src);
        std::hint::black_box(dst[0]);
        t.elapsed()
    }).collect());

    figures("canvas::darken_into 4K", (0..15).map(|_| {
        let t = Instant::now();
        canvas::darken_into(&mut dst, &src, 128);
        std::hint::black_box(dst[0]);
        t.elapsed()
    }).collect());

    // changed: no diff, small diff (cursor/box), large diff (selection drag)
    canvas::copy_into(&mut dst, &src);
    figures("canvas::changed 4K (none)", (0..15).map(|_| {
        let t = Instant::now();
        std::hint::black_box(canvas::changed(&src, &mut dst, w as usize));
        t.elapsed()
    }).collect());

    figures("canvas::changed 4K (small)", (0..15).map(|at| {
        let mut now = src.clone();
        for y in 500..650 {
            for x in 800..1000 {
                now[(y * w + x) as usize] ^= (at as u32) + 1;
            }
        }
        canvas::copy_into(&mut dst, &src);
        let t = Instant::now();
        std::hint::black_box(canvas::changed(&now, &mut dst, w as usize));
        t.elapsed()
    }).collect());

    // canvas::spotlight 4K
    figures("canvas::spotlight 4K", (0..11).map(|_| {
        canvas::copy_into(&mut dst, &src);
        let t = Instant::now();
        Canvas::new(&mut dst, w, h).spotlight(Rect::new(0, 0, w, h), &[(Rect::new(600, 400, 1200, 800), 16), (Rect::new(2200, 900, 900, 700), 16)], 96);
        std::hint::black_box(dst[0]);
        t.elapsed()
    }).collect());

    // output::encode PNG 4K RGB & RGBA
    figures("output::encode PNG 4K RGB", (0..5).map(|_| {
        let t = Instant::now();
        std::hint::black_box(crate::output::encode(w as u32, h as u32, &src, false).unwrap());
        t.elapsed()
    }).collect());

    let png_bytes = crate::output::encode(w as u32, h as u32, &src, false).unwrap();
    figures("frame::open PNG 4K", (0..7).map(|_| {
        let t = Instant::now();
        std::hint::black_box(crate::frame::open(&png_bytes).unwrap());
        t.elapsed()
    }).collect());

    // pin::sized mipmap 4K -> 1080p
    figures("pin::sized 4K->1080p", (0..9).map(|_| {
        let t = Instant::now();
        std::hint::black_box(crate::pin::sized(&src, w, h, w / 2, h / 2));
        t.elapsed()
    }).collect());

    // frame::set 1080p with Aurora mesh + 2xl shadow + rounded corners
    let small = photo(1920, 1080, 9).levels[0].2.clone();
    let frame = crate::frame::Frame {
        backdrop: crate::frame::Backdrop::Gradient(crate::frame::named("aurora").unwrap()),
        pad: (64, 64),
        radius: 16,
        shadow: crate::frame::Shadow::named("2xl").unwrap(),
        ..Default::default()
    };
    figures("frame::set 1080p+mesh+2xl", (0..7).map(|_| {
        let t = Instant::now();
        std::hint::black_box(crate::frame::set(frame, &small, 1920, 1080, 12, 1.0, None, "", None));
        t.elapsed()
    }).collect());

    // studio::effects smooth blur on 1200x800
    let mut blur_doc = Doc::new(1200, 800);
    blur_doc.layers.push(Layer::picture(Picture::new(Arc::new(photo(1200, 800, 5)), "p".into(), (600.0, 400.0))));
    let mut blur = Shape::new(Tool::Blur, 0, effects::stroke_for(24.0), (100.0, 100.0));
    (blur.points[1], blur.style) = ((1100.0, 700.0), effects::SMOOTH);
    blur_doc.layers.push(Layer::shape(blur));
    let mut text = Text::load();
    figures("effects::blur SMOOTH 1000x600", (0..7).map(|_| {
        let t = Instant::now();
        std::hint::black_box(blur_doc.render(1.0, &mut text));
        t.elapsed()
    }).collect());

    // capture-mode Editor::draw 4K (dragging arrow / rect / oval)
    let mut dim = vec![0u32; (w * h) as usize];
    canvas::darken_into(&mut dim, &src, 128);
    let shot = crate::editor::Shot { width: w, height: h, pixels: Box::new(src.clone()) };
    let mut ed = crate::editor::Editor::new(shot, dim, vec![Rect::new(0, 0, w, h)], Vec::new(), crate::editor::Settings::default(), Text::load());
    let plain = crate::editor::Mods::default();
    ed.pointer_moved(w / 5, h / 5, plain);
    ed.pressed(0);
    ed.pointer_moved(w * 4 / 5, h * 4 / 5, plain);
    ed.released();
    for (key, name) in [('a', "editor: draw arrow 4K"), ('r', "editor: draw rect 4K"), ('o', "editor: draw oval 4K"), ('p', "editor: draw pen 4K")] {
        ed.key(crate::editor::Key::Char(key), plain);
        let (from, to) = ((w / 4, h / 4), (w * 3 / 4, h * 3 / 4));
        ed.pointer_moved(from.0, from.1, plain);
        ed.pressed(3000);
        let mut times = Vec::new();
        for step in 1..=30 {
            let wobble = if key == 'p' { ((step as f32 * 0.4).sin() * h as f32 / 10.0) as i32 } else { 0 };
            ed.pointer_moved(from.0 + (to.0 - from.0) * step / 30, from.1 + (to.1 - from.1) * step / 30 + wobble, plain);
            let t = Instant::now();
            ed.draw(&mut dst);
            times.push(t.elapsed());
        }
        ed.released();
        figures(name, times);
    }
}
