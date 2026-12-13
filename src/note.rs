//! The note that says what became of a picture: saved, and where;
//! copied; or not, and why. A small window where the picture was taken,
//! once the frozen screen is down, gone by itself after a moment.
//!
//! It is a hotshot of its own, as a picture left on the screen is, so
//! that what was started ends at once and is no slower for it. What it is
//! to say is handed to it in memory and not in a file, so that a picture
//! there was no room on the disk for is still to be had from it. It never takes the keyboard, and a hotshot
//! started while it is up puts it away first, so that it is in no picture.

use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;

use crate::canvas::{self, Canvas, Rect};
use crate::text::{icons, Text};
use crate::x11::{self, Display, Result};

/// How long it is up, with the pointer not on it; and how long it takes
/// to go, where the display can show it fainter and fainter.
const STAYS: Duration = Duration::from_millis(3000);
const FADES: Duration = Duration::from_millis(180);

const TEXT_COLOR: u32 = 0xEEEEEE;
const DIM_TEXT_COLOR: u32 = 0xA8A8A8;
const PANEL_COLOR: u32 = 0x1E1E1E;
const EDGE_COLOR: u32 = 0x555555;
const WRONG_COLOR: u32 = 0xE5484D;
const DONE_COLOR: u32 = 0x7EE2A0;

/// What became of the picture.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    /// Saved, as this file; and put on the clipboard as well, or not.
    Saved(PathBuf, bool),
    Copied,
    /// Not saved, into this folder, or not copied: and why.
    Unsaved(PathBuf, String),
    Uncopied(String),
}

/// What can be done from it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Show,
    Path,
    Again,
    Copy,
    Close,
}

impl Said {
    fn wrong(&self) -> bool {
        matches!(self, Said::Unsaved(..) | Said::Uncopied(_))
    }

    /// What it says, and under that, fainter, the rest of it.
    fn words(&self, size: (i32, i32)) -> (String, String) {
        match self {
            Said::Saved(file, copied) => {
                let dir = file.parent().map(crate::editor::folder_label).unwrap_or_default();
                let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                (format!("Saved to {dir}{}", if *copied { " and copied" } else { "" }), name)
            }
            Said::Copied => ("Copied".to_owned(), format!("{} \u{d7} {} PNG", size.0, size.1)),
            // The reason alone: where it was to go is said already, and
            // the number of it means nothing to anybody.
            Said::Unsaved(dir, why) => {
                let reason = why.rsplit(": ").next().unwrap_or(why);
                (format!("Couldn\u{2019}t save to {}", crate::editor::folder_label(dir)), reason.split(" (os error").next().unwrap_or(reason).to_owned())
            }
            Said::Uncopied(why) => ("Couldn\u{2019}t copy".to_owned(), why.clone()),
        }
    }

    fn acts(&self) -> &'static [(Act, &'static str)] {
        match self {
            Said::Saved(..) => &[(Act::Show, "Show"), (Act::Path, "Copy path")],
            Said::Copied => &[],
            Said::Unsaved(..) => &[(Act::Again, "Try again"), (Act::Copy, "Copy"), (Act::Close, icons::CLOSE)],
            Said::Uncopied(_) => &[(Act::Copy, "Try again"), (Act::Close, icons::CLOSE)],
        }
    }
}

/// The picture it is about, small, and what there is to say: laid out and
/// drawn with no display, for a test to look at.
struct Note {
    said: Said,
    size: (i32, i32),
    thumb: Thumb,
    px: u32,
}

impl Note {
    fn new(said: Said, size: (i32, i32), picture: &Thumb, px: u32) -> Note {
        let (width, height, pixels) = picture;
        Note { said, size, thumb: thumb(*width, *height, pixels, (px as i32 * 7, px as i32 * 4)), px }
    }

    /// How large it is, and where each thing to press is.
    fn layout(&self, text: &mut Text) -> ((i32, i32), Vec<(Rect, Act, &'static str)>) {
        let (px, pad) = (self.px, self.px as i32 * 3 / 4);
        let (first, second) = self.said.words(self.size);
        // A long reason is cut short, not the note made as wide as it.
        let words = text.width(&first, px).max(text.width(&second, px * 7 / 8)).min(px as i32 * 30);
        let high = (px as i32 * 4).max(2 * Text::line_height(px)) + 2 * pad;
        let mut x = pad + px as i32 * 7 + pad + words + pad;
        let mut acts = Vec::new();
        let side = px as i32 * 2;
        for &(act, label) in self.said.acts() {
            let wide = if act == Act::Close { side } else { text.width(label, px) + 2 * pad };
            acts.push((Rect::new(x, (high - side) / 2, wide, side), act, label));
            x += wide + pad / 2;
        }
        if self.said == Said::Copied {
            x += side;
        }
        ((x + pad / 2, high), acts)
    }

    /// Its pixels, each with how opaque it is in its top byte.
    fn draw(&self, text: &mut Text, over: Option<Act>) -> (i32, i32, Vec<u32>) {
        let ((wide, high), acts) = self.layout(text);
        let (px, pad) = (self.px, self.px as i32 * 3 / 4);
        let mut pixels = vec![PANEL_COLOR; (wide * high) as usize];
        let mut canvas = Canvas::new(&mut pixels, wide, high);
        let radius = px as i32 / 2;
        canvas.round_outline(0, 0, wide, high, radius, 1, if self.said.wrong() { WRONG_COLOR } else { EDGE_COLOR });
        // The picture, in the middle of the room there is for it. What is
        // see-through in it shows the note.
        let (tw, th, thumb) = &self.thumb;
        let (left, top) = (pad + (px as i32 * 7 - tw) / 2, (high - th) / 2);
        for (at, pixel) in thumb.iter().enumerate() {
            canvas.blend(left + at as i32 % tw, top + at as i32 / tw, pixel & 0xFF_FFFF, 255);
        }
        let (first, second) = self.said.words(self.size);
        let x = pad + px as i32 * 7 + pad;
        let (line, small) = (Text::line_height(px), px * 7 / 8);
        let y = (high - line - Text::line_height(small)) / 2;
        let room = px as i32 * 30;
        let first = short(text, &first, px, room);
        text.draw(&mut canvas, x, y, px, TEXT_COLOR, &first);
        let second = short(text, &second, small, room);
        text.draw(&mut canvas, x, y + line, small, DIM_TEXT_COLOR, &second);
        if self.said == Said::Copied {
            text.draw_centered(&mut canvas, wide - pad - px as i32, high / 2, px * 3 / 2, DONE_COLOR, icons::CHECK);
        }
        for (index, &(rect, act, label)) in acts.iter().enumerate() {
            let (cx, cy) = rect.center();
            // The first of them is the one most wanted.
            let (back, ink) = match (act, index, over == Some(act)) {
                (Act::Close, _, false) => (PANEL_COLOR, DIM_TEXT_COLOR),
                (Act::Close, _, true) => (0x3A3A3A, TEXT_COLOR),
                (_, 0, hot) => (if hot { 0xFFFFFF } else { TEXT_COLOR }, 0x161616),
                (_, _, hot) => (if hot { 0x4A4A4A } else { 0x3A3A3A }, TEXT_COLOR),
            };
            canvas.round_fill(rect.x, rect.y, rect.w, rect.h, px as i32 / 3, back, 256);
            text.draw_centered(&mut canvas, cx, cy, px, ink, label);
        }
        for pixel in &mut pixels {
            *pixel |= 0xFF00_0000;
        }
        canvas::round_alpha(&mut pixels, wide, radius);
        (wide, high, pixels)
    }
}

/// Words cut to the room there is for them, with dots where they were.
fn short(text: &mut Text, words: &str, px: u32, room: i32) -> String {
    if text.width(words, px) <= room {
        return words.to_owned();
    }
    let mut cut: String = words.to_owned();
    while !cut.is_empty() && text.width(&format!("{cut}\u{2026}"), px) > room {
        cut.pop();
    }
    format!("{cut}\u{2026}")
}

/// A picture made small: how wide and how high, and its pixels.
type Thumb = (i32, i32, Vec<u32>);

/// A picture made small enough for a note, its shape kept: no larger
/// than one is on the largest of displays.
fn thumb(width: i32, height: i32, pixels: &[u32], most: (i32, i32)) -> Thumb {
    let scale = (most.0 as f32 / width.max(1) as f32).min(most.1 as f32 / height.max(1) as f32).min(1.0);
    let (wide, high) = (((width as f32 * scale) as i32).max(1), ((height as f32 * scale) as i32).max(1));
    (wide, high, crate::pin::sized(pixels, width, height, wide, high))
}

/// What one that went wrong keeps, to try again with: the picture as a
/// PNG, to copy; and the file it was to be, what that was to be called,
/// and the ending of its name.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Kept {
    pub png: Vec<u8>,
    pub file: Vec<u8>,
    pub name: String,
    pub ending: String,
}

/// All a note is told: what to say, where the picture was taken, how
/// large it is, how it looks, and what is kept of it.
#[derive(Clone, PartialEq, Debug)]
struct Told {
    said: Said,
    at: Rect,
    size: (i32, i32),
    thumb: Thumb,
    kept: Kept,
}

impl Told {
    /// As bytes: each part of it after how long it is.
    fn write(&self) -> Vec<u8> {
        use std::os::unix::ffi::OsStrExt;
        let (kind, path, why) = match &self.said {
            Said::Saved(file, false) => ("saved", file.as_path(), ""),
            Said::Saved(file, true) => ("both", file.as_path(), ""),
            Said::Copied => ("copied", Path::new(""), ""),
            Said::Unsaved(dir, why) => ("unsaved", dir.as_path(), why.as_str()),
            Said::Uncopied(why) => ("uncopied", Path::new(""), why.as_str()),
        };
        let numbers: Vec<u8> = [self.at.x, self.at.y, self.at.w, self.at.h, self.size.0, self.size.1, self.thumb.0, self.thumb.1].iter().flat_map(|number| number.to_le_bytes()).collect();
        let pixels: Vec<u8> = self.thumb.2.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
        let parts: [&[u8]; 9] = [kind.as_bytes(), path.as_os_str().as_bytes(), why.as_bytes(), &numbers, &pixels, &self.kept.png, &self.kept.file, self.kept.name.as_bytes(), self.kept.ending.as_bytes()];
        parts.iter().flat_map(|part| [&(part.len() as u64).to_le_bytes()[..], part].concat()).collect()
    }

    /// What `write` wrote, or nothing from anything else.
    fn read(mut bytes: &[u8]) -> Option<Told> {
        use std::os::unix::ffi::OsStrExt;
        let mut next = || {
            let (long, rest) = bytes.split_first_chunk::<8>()?;
            let part = rest.get(..usize::try_from(u64::from_le_bytes(*long)).ok()?)?;
            bytes = &rest[part.len()..];
            Some(part)
        };
        let word = |part: &[u8]| String::from_utf8_lossy(part).into_owned();
        let (kind, path, why) = (word(next()?), PathBuf::from(std::ffi::OsStr::from_bytes(next()?)), word(next()?));
        let numbers: Vec<i32> = next()?.chunks_exact(4).map(|part| i32::from_le_bytes([part[0], part[1], part[2], part[3]])).collect();
        let &[x, y, w, h, wide, high, across, down] = &numbers[..] else { return None };
        let pixels: Vec<u32> = next()?.chunks_exact(4).map(|part| u32::from_le_bytes([part[0], part[1], part[2], part[3]])).collect();
        let kept = Kept { png: next()?.to_vec(), file: next()?.to_vec(), name: word(next()?), ending: word(next()?) };
        let said = match kind.as_str() {
            "saved" => Said::Saved(path, false),
            "both" => Said::Saved(path, true),
            "copied" => Said::Copied,
            "unsaved" => Said::Unsaved(path, why),
            "uncopied" => Said::Uncopied(why),
            _ => return None,
        };
        (across > 0 && down > 0 && pixels.len() == across as usize * down as usize).then_some(Told { said, at: Rect::new(x, y, w, h), size: (wide, high), thumb: (across, down, pixels), kept })
    }
}

/// Leaves a note where the picture was taken, and comes back at once. One
/// that cannot be shown is nothing lost: what it would have said was
/// done, or is said to the terminal, whether or not it is up.
pub fn leave(said: Said, at: Rect, (width, height, pixels): (i32, i32, &[u32]), kept: Kept) {
    let told = Told { said, at, size: (width, height), thumb: thumb(width, height, pixels, (240, 140)), kept };
    let left = || -> Result<()> {
        // A file that is nowhere but in memory, and goes with the last
        // that has it open: the note has it by being started with it.
        // SAFETY: a name that ends as C's do, and no flags, so that it is
        // still open in what is started.
        let fd = unsafe { libc::memfd_create(c"hotshot-note".as_ptr(), 0) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: just opened, and nobody else's.
        let mut file = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
        std::io::Write::write_all(&mut file, &told.write())?;
        crate::pin::again(&["--note".as_ref(), format!("/proc/self/fd/{fd}").as_ref()])
    };
    if let Err(error) = left() {
        debug!("no note was left: {error}");
    }
}

/// Shows the note `leave` left, until it goes.
pub fn run(file: &Path) -> Result<()> {
    let told = Told::read(&std::fs::read(file)?).ok_or("that is not a note hotshot left")?;
    show(told)
}

/// Puts away the note that is up, if one is, and waits for the screen to
/// be without it. Where there is none, which is nearly always, it is one
/// question to the display.
pub fn dismiss(display: &Display) -> Result<()> {
    let conn = &display.conn;
    let mark = conn.intern_atom(false, b"_HOTSHOT_NOTE")?.reply()?.atom;
    let up = conn.get_selection_owner(mark)?.reply()?.owner;
    if up != x11rb::NONE {
        conn.destroy_window(up)?.ignore_error();
        conn.get_input_focus()?.reply()?;
        // What was under it is drawn again by whoever it belongs to, and
        // put together by the compositor.
        std::thread::sleep(Duration::from_millis(60));
    }
    Ok(())
}

fn show(Told { mut said, at, size, thumb, kept }: Told) -> Result<()> {
    let mut text = Text::load();
    let display = Display::open()?;
    let conn = &display.conn;
    let monitor = display.monitors().into_iter().max_by_key(|monitor| {
        let shared = monitor.intersect(at);
        i64::from(shared.w.max(0)) * i64::from(shared.h.max(0))
    });
    let monitor = monitor.unwrap_or(Rect::new(0, 0, display.width, display.height));
    let px = crate::editor::ui_px(monitor.h);

    // One that nobody manages: over everything, with nothing round it, and
    // given no keys. And one that keeps how opaque each pixel is, where
    // there can be one, for its corners.
    let deep = x11::deep_visual(conn, display.screen);
    let (depth, visual) = deep.map_or((x11rb::COPY_FROM_PARENT as u8, x11rb::COPY_FROM_PARENT), |visual| (32, visual));
    let events = EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::ENTER_WINDOW | EventMask::LEAVE_WINDOW | EventMask::STRUCTURE_NOTIFY;
    let mut look = CreateWindowAux::new().background_pixel(0).border_pixel(0).override_redirect(1).event_mask(events);
    if let Some(visual) = deep {
        let colors = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, colors, display.root, visual)?;
        look = look.colormap(colors);
    }
    let mut note = Note::new(said.clone(), size, &thumb, px);
    let (mut wide, mut high, mut pixels) = note.draw(&mut text, None);
    // At the bottom left of where the picture was taken, on the inside.
    let put = |wide: i32, high: i32| {
        let gap = px as i32 / 2;
        Rect::new(at.x, at.bottom() - high - gap, wide, high).kept_within(monitor.inflate(-gap))
    };
    let place = put(wide, high);
    let window = conn.generate_id()?;
    conn.create_window(depth, window, display.root, place.x as i16, place.y as i16, wide as u16, high as u16, 0, WindowClass::INPUT_OUTPUT, visual, &look)?;
    conn.change_property(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 8, 16, b"hotshot\0Hotshot\0")?;
    // Whose the note is: the last one up takes it, and the one before
    // goes; and a hotshot started finds it by this, to put it away.
    let mark = conn.intern_atom(false, b"_HOTSHOT_NOTE")?.reply()?.atom;
    conn.set_selection_owner(window, mark, x11rb::CURRENT_TIME)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0))?;
    conn.map_window(window)?;
    conn.flush()?;

    let mut until = Instant::now() + STAYS;
    let (mut inside, mut over) = (false, None);
    let mut attend = || -> Result<()> {
        loop {
            let Some(event) = conn.poll_for_event()? else {
                // One that says something went wrong stays until it is put
                // away; any other while the pointer is on it.
                let stays = said.wrong() || inside;
                let left = until.saturating_duration_since(Instant::now());
                if !stays && left.is_zero() {
                    break;
                }
                let wait = if stays { -1 } else { left.as_millis() as i32 + 1 };
                let mut ready = libc::pollfd { fd: conn.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: one valid descriptor.
                unsafe { libc::poll(&mut ready, 1, wait) };
                if ready.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                    return Ok(());
                }
                continue;
            };
            let hit = |text: &mut Text, note: &Note, x: i16, y: i16| note.layout(text).1.into_iter().find(|(rect, ..)| rect.contains(i32::from(x), i32::from(y))).map(|(_, act, _)| act);
            match event {
                Event::Expose(expose) if expose.count == 0 => x11::put(conn, window, gc, deep.is_some(), wide, high, &pixels)?,
                // Put away by another hotshot, or another note up.
                Event::DestroyNotify(gone) if gone.window == window => return Ok(()),
                Event::SelectionClear(_) => break,
                Event::EnterNotify(_) => inside = true,
                Event::LeaveNotify(_) => {
                    (inside, until) = (false, Instant::now() + STAYS / 2);
                    if over.take().is_some() {
                        pixels = note.draw(&mut text, None).2;
                        x11::put(conn, window, gc, deep.is_some(), wide, high, &pixels)?;
                    }
                }
                Event::MotionNotify(motion) => {
                    let now = hit(&mut text, &note, motion.event_x, motion.event_y);
                    if now != over {
                        over = now;
                        pixels = note.draw(&mut text, over).2;
                        x11::put(conn, window, gc, deep.is_some(), wide, high, &pixels)?;
                    }
                }
                Event::ButtonPress(press) if press.detail <= 3 => {
                    // A press anywhere else on it puts it away.
                    let next = match hit(&mut text, &note, press.event_x, press.event_y) {
                        Some(act) if press.detail == 1 => done(act, &said, &kept),
                        _ => None,
                    };
                    let Some(next) = next else { return Ok(()) };
                    said = next;
                    note = Note::new(said.clone(), size, &thumb, px);
                    (wide, high, pixels) = note.draw(&mut text, None);
                    let place = put(wide, high);
                    conn.configure_window(window, &ConfigureWindowAux::new().x(place.x).y(place.y).width(wide as u32).height(high as u32))?;
                    x11::put(conn, window, gc, deep.is_some(), wide, high, &pixels)?;
                    (until, over) = (Instant::now() + STAYS, None);
                }
                _ => {}
            }
        }
        // Fainter, and gone.
        let began = Instant::now();
        while deep.is_some() && began.elapsed() < FADES {
            let keep = 255 - (began.elapsed().as_millis() * 255 / FADES.as_millis()).min(255) as u32;
            let faint: Vec<u32> = pixels.iter().map(|pixel| ((pixel >> 24) * keep / 255) << 24 | pixel & 0xFF_FFFF).collect();
            x11::put(conn, window, gc, true, wide, high, &faint)?;
            std::thread::sleep(Duration::from_millis(16));
        }
        Ok(())
    };
    let gone = attend();
    // Done away with, not left to go with the connection: where something
    // was copied from it, the one left handing that over has that open too,
    // and the window would stay, unseen and in the way of the pointer.
    conn.destroy_window(window)?.ignore_error();
    conn.flush()?;
    gone
}

/// Does what was pressed, and gives what there is to say now; or nothing,
/// when that is the end of it.
fn done(act: Act, said: &Said, kept: &Kept) -> Option<Said> {
    match (act, said) {
        (Act::Show, Said::Saved(file, _)) => {
            crate::home::show_folder(file.parent().unwrap_or(Path::new(".")));
            None
        }
        (Act::Path, Said::Saved(file, _)) => {
            let _ = crate::clipboard::copy_text(&file.to_string_lossy());
            None
        }
        (Act::Again, Said::Unsaved(dir, _)) => {
            Some(match crate::output::save(dir, &kept.name, &kept.ending, &kept.file) {
                Ok(file) => Said::Saved(file, false),
                Err(why) => Said::Unsaved(dir.clone(), why),
            })
        }
        (Act::Copy, _) => {
            let me = std::process::id();
            let copied = Display::open().and_then(|display| crate::clipboard::offer(display, kept.png.clone()));
            // The one left handing it over comes back here when something
            // else has been copied, and has nothing more to say.
            if std::process::id() != me {
                // SAFETY: ends the clipboard's keeper, as it was to end.
                unsafe { libc::_exit(0) }
            }
            Some(match copied {
                Ok(()) => Said::Copied,
                Err(why) => Said::Uncopied(why.to_string()),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_where_a_picture_went_or_why_it_did_not() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        let saved = Said::Saved(home.join("Pictures/one.png"), false);
        assert_eq!(saved.words((10, 10)), ("Saved to ~/Pictures".to_owned(), "one.png".to_owned()));
        assert_eq!(Said::Saved(home.join("Pictures/one.png"), true).words((10, 10)).0, "Saved to ~/Pictures and copied");
        assert_eq!(Said::Copied.words((1401, 801)).1, "1401 \u{d7} 801 PNG");
        let unsaved = Said::Unsaved("/no/such".into(), "cannot write /no/such/one.png: No space left on device (os error 28)".into());
        assert_eq!(unsaved.words((10, 10)), ("Couldn\u{2019}t save to /no/such".to_owned(), "No space left on device".to_owned()));
        // Only what went wrong waits to be put away.
        assert!(unsaved.wrong() && !saved.wrong() && !Said::Copied.wrong());
        assert!(unsaved.acts().iter().any(|(act, _)| *act == Act::Close));
    }

    #[test]
    fn a_picture_that_could_not_be_saved_is_saved_by_trying_again() {
        let root = std::env::temp_dir().join(format!("hotshot-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // A file where its folder should be: nothing can be put in it.
        let dir = root.join("shots");
        std::fs::write(&dir, "in the way").unwrap();
        let kept = Kept { file: b"the picture".to_vec(), name: "one".into(), ending: "png".into(), ..Kept::default() };
        let said = Said::Unsaved(dir.clone(), String::new());
        let Some(Said::Unsaved(_, why)) = done(Act::Again, &said, &kept) else { panic!("still not saved") };
        assert!(!why.is_empty());
        std::fs::remove_file(&dir).unwrap();
        assert_eq!(done(Act::Again, &said, &kept),Some(Said::Saved(dir.join("one.png"), false)));
        assert_eq!(std::fs::read(dir.join("one.png")).unwrap(), b"the picture");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_a_note_is_told_is_read_back_as_it_was() {
        let kept = Kept { png: vec![1, 2, 3], file: vec![0; 70_000], name: "one two".into(), ending: "jxl".into() };
        for said in [Said::Saved("/tmp/a b\n\u{e9}.png".into(), false), Said::Saved("/x".into(), true), Said::Copied, Said::Unsaved("/y".into(), "no\nroom".into()), Said::Uncopied(String::new())] {
            let told = Told { said, at: Rect::new(-5, 10, 300, 200), size: (300, 200), thumb: (2, 1, vec![0xFF00_0001, 7]), kept: kept.clone() };
            assert_eq!(Told::read(&told.write()), Some(told.clone()));
            assert_eq!(Told::read(&told.write()[..100]), None);
        }
        assert_eq!(Told::read(b"not a note at all"), None);
    }

    #[test]
    fn all_of_it_is_inside_it_however_long_the_reason() {
        let mut text = Text::load();
        for said in [Said::Saved("/tmp/one.png".into(), true), Said::Copied, Said::Unsaved("/tmp".into(), "why ".repeat(90)), Said::Uncopied("no".into())] {
            let note = Note::new(said, (1400, 800), &(1400, 800, vec![0xFF80_8080; 1400 * 800]), 13);
            let ((wide, high), acts) = note.layout(&mut text);
            assert!(wide < 13 * 70, "{wide}");
            assert!(acts.iter().all(|(rect, ..)| rect.x > 0 && rect.right() < wide && rect.y > 0 && rect.bottom() < high));
            assert!(acts.windows(2).all(|pair| pair[0].0.right() < pair[1].0.x));
            let (w, h, pixels) = note.draw(&mut text, None);
            assert_eq!(((w, h), pixels.len()), ((wide, high), (wide * high) as usize));
            // Its corners are round, and the rest of it is solid.
            assert_eq!((pixels[0] >> 24, pixels[(h / 2 * w + w / 2) as usize] >> 24), (0, 255));
        }
    }

    /// Each kind of note, as a PNG into `$HOTSHOT_SNAPSHOTS`.
    #[test]
    #[ignore]
    fn note_snapshots() {
        let Some(dir) = std::env::var_os("HOTSHOT_SNAPSHOTS").map(PathBuf::from) else { return };
        let mut text = Text::load();
        let file = PathBuf::from(std::env::var("HOME").unwrap()).join("Pictures/screenshot-2026-12-13-095512.png");
        let shot: Vec<u32> = (0..1400 * 800).map(|at| 0xFF00_0000 | crate::canvas::mix(0x6E56CF, 0x12A594, (at % 1400 * 256 / 1400) as u32)).collect();
        for (name, said) in [("saved", Said::Saved(file.clone(), false)), ("copied", Said::Copied), ("failed", Said::Unsaved(file.parent().unwrap().into(), "cannot write screenshot.png: No space left on device".into()))] {
            let (w, h, pixels) = Note::new(said, (1400, 800), &(1400, 800, shot.clone()), 24).draw(&mut text, None);
            std::fs::write(dir.join(format!("note-{name}.png")), crate::output::encode(w as u32, h as u32, &pixels, true).unwrap()).unwrap();
        }
    }
}
