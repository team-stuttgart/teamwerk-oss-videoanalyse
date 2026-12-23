//! HighGUI part of `internal/vision` (bridge.go: `NamedWindow`, `WaitKeyEx`, window
//! flags) together with the parts of `gocv.Window` the interactive tools use
//! (`NewWindow`, `ResizeWindow`, `SetMouseHandler`, `IMShow`,
//! `GetWindowProperty(WindowPropertyVisible)`). OpenCV's highgui is replaced by `minifb`
//! (Cocoa on macOS, Win32 on Windows; pure Rust apart from a small Objective-C file that is
//! compiled into the binary).
//!
//! Mapping of the Go calls:
//!
//! | Go | Rust |
//! |---|---|
//! | `vision.NamedWindow(name, flags)` + `gocv.NewWindow(name)` | [`Window::new`] |
//! | `win.ResizeWindow(w, h)` | [`Window::resize_window`] |
//! | `win.IMShow(img)` | [`Window::imshow`] |
//! | `vision.WaitKeyEx(ms)` + mouse handler | [`Window::wait_key_ex`] (handler passed per call) |
//! | `win.GetWindowProperty(WindowPropertyVisible) < 1` | `!`[`Window::is_visible`] |
//!
//! The mouse handler is called from inside `wait_key_ex`, as OpenCV calls it while
//! `waitKey` pumps the event loop. Coordinates are image pixels (the window may be resized;
//! the image is scaled with its aspect ratio kept, as with `WINDOW_NORMAL|WINDOW_KEEPRATIO`).
//!
//! Key codes are those of OpenCV's `waitKeyEx` on the platform's highgui backend, so the
//! key sets of the callers (`annotate.KeysPrev` etc., which list the codes of all backends)
//! work unchanged:
//!
//! | Key | macOS (Cocoa: `NS…FunctionKey`) | Windows (Win32: `VK_… << 16`) |
//! |---|---|---|
//! | printable characters (layout aware, e.g. `?`, `,`, `.`, space) | Unicode code point | Unicode code point |
//! | Esc / Enter / Tab | 27 / 13 / 9 | 27 / 13 / 9 |
//! | Backspace | 127 | 8 |
//! | Delete (forward) | 63272 | 3014656 |
//! | Left / Up / Right / Down | 63234 / 63232 / 63235 / 63233 | 2424832 / 2490368 / 2555904 / 2621440 |
//! | Insert / Home / End / PageUp / PageDown | 63271 / 63273 / 63275 / 63276 / 63277 | `VK << 16` (0x2D, 0x24, 0x23, 0x21, 0x22) |
//! | F1..F12 | 63236.. | `(0x70+i) << 16` |
//!
//! macOS allows windows only on the main thread (Go: `runtime.LockOSThread` in cmd/hb);
//! hb runs its sub commands on the main thread, so call these from there.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use hb_cv::MatU8;
use hb_usererr::user_err;
use minifb::{InputCallback, Key, KeyRepeat, MouseButton, MouseMode, Scale, ScaleMode, WindowOptions};

/// Window flags of `cv::namedWindow`. minifb windows are always resizable with the aspect
/// ratio kept and without toolbar, which is what the callers ask for.
pub const WINDOW_NORMAL: i32 = 0x0000_0000;
pub const WINDOW_KEEP_RATIO: i32 = 0x0000_0000;
pub const WINDOW_GUI_NORMAL: i32 = 0x0000_0010;

/// Mouse events of `cv::setMouseCallback` (annotate.EventMouseMove etc.).
pub const EVENT_MOUSE_MOVE: i32 = 0;
pub const EVENT_LBUTTON_DOWN: i32 = 1;
pub const EVENT_LBUTTON_UP: i32 = 4;

/// The `waitKeyEx` code of a non-character key on this platform (see the module table);
/// None for keys that arrive as characters.
pub fn special_key_code(k: Key) -> Option<i32> {
    #[cfg(target_os = "windows")]
    fn vk(v: i32) -> i32 {
        v << 16
    }
    let code = match k {
        Key::Escape => 27,
        Key::Enter | Key::NumPadEnter => 13,
        Key::Tab => 9,
        #[cfg(not(target_os = "windows"))]
        k => match k {
            Key::Backspace => 127,
            Key::Delete => 63272,
            Key::Up => 63232,
            Key::Down => 63233,
            Key::Left => 63234,
            Key::Right => 63235,
            Key::Insert => 63271,
            Key::Home => 63273,
            Key::End => 63275,
            Key::PageUp => 63276,
            Key::PageDown => 63277,
            Key::F1 => 63236,
            Key::F2 => 63237,
            Key::F3 => 63238,
            Key::F4 => 63239,
            Key::F5 => 63240,
            Key::F6 => 63241,
            Key::F7 => 63242,
            Key::F8 => 63243,
            Key::F9 => 63244,
            Key::F10 => 63245,
            Key::F11 => 63246,
            Key::F12 => 63247,
            _ => return None,
        },
        #[cfg(target_os = "windows")]
        k => match k {
            Key::Backspace => 8,
            Key::Delete => vk(0x2E),
            Key::Up => vk(0x26),
            Key::Down => vk(0x28),
            Key::Left => vk(0x25),
            Key::Right => vk(0x27),
            Key::Insert => vk(0x2D),
            Key::Home => vk(0x24),
            Key::End => vk(0x23),
            Key::PageUp => vk(0x21),
            Key::PageDown => vk(0x22),
            Key::F1 => vk(0x70),
            Key::F2 => vk(0x71),
            Key::F3 => vk(0x72),
            Key::F4 => vk(0x73),
            Key::F5 => vk(0x74),
            Key::F6 => vk(0x75),
            Key::F7 => vk(0x76),
            Key::F8 => vk(0x77),
            Key::F9 => vk(0x78),
            Key::F10 => vk(0x79),
            Key::F11 => vk(0x7A),
            Key::F12 => vk(0x7B),
            _ => return None,
        },
    };
    Some(code)
}

/// Whether a character from the text input callback is reported as a key: control
/// characters come as special keys instead, and Cocoa also sends the private-use
/// `NS…FunctionKey` characters for arrows etc., which are already special keys.
pub fn char_is_key(c: u32) -> bool {
    !(c < 32 || (127..160).contains(&c) || (0xF700..=0xF8FF).contains(&c))
}

/// Maps a window point to image pixels when an image of size (iw, ih) is shown scaled into
/// a window of size (ww, wh) with its aspect ratio kept and centred (minifb
/// `ScaleMode::AspectRatioStretch`).
pub fn window_to_image(x: f32, y: f32, ww: usize, wh: usize, iw: usize, ih: usize) -> (i32, i32) {
    if ww == 0 || wh == 0 || iw == 0 || ih == 0 {
        return (x as i32, y as i32);
    }
    let s = (ww as f32 / iw as f32).min(wh as f32 / ih as f32);
    let ox = (ww as f32 - iw as f32 * s) / 2.0;
    let oy = (wh as f32 - ih as f32 * s) / 2.0;
    (((x - ox) / s).floor() as i32, ((y - oy) / s).floor() as i32)
}

struct Chars(Rc<RefCell<VecDeque<u32>>>);

impl InputCallback for Chars {
    fn add_char(&mut self, uni_char: u32) {
        if char_is_key(uni_char) {
            self.0.borrow_mut().push_back(uni_char);
        }
    }
}

/// A HighGUI window (gocv.Window). The native window opens with the first `imshow`.
pub struct Window {
    name: String,
    size: Option<(usize, usize)>,
    win: Option<minifb::Window>,
    buf: Vec<u32>,
    img: (usize, usize),
    chars: Rc<RefCell<VecDeque<u32>>>,
    keys: VecDeque<i32>,
    mouse: Option<(i32, i32)>,
    left: bool,
    closed: bool,
}

impl Window {
    /// `NamedWindow(name, flags)` + `gocv.NewWindow(name)`: the title is the name.
    pub fn new(name: &str, flags: i32) -> Result<Window> {
        let _ = flags;
        Ok(Window {
            name: name.to_string(),
            size: None,
            win: None,
            buf: Vec::new(),
            img: (0, 0),
            chars: Rc::new(RefCell::new(VecDeque::new())),
            keys: VecDeque::new(),
            mouse: None,
            left: false,
            closed: false,
        })
    }

    /// `ResizeWindow`: the size of the window's content area in screen points (the window
    /// system may make it smaller to fit the screen). Applies when the window opens.
    pub fn resize_window(&mut self, w: i64, h: i64) -> Result<()> {
        self.size = Some((w.max(1) as usize, h.max(1) as usize));
        Ok(())
    }

    /// `IMShow`: shows a BGR (or grey) 8-bit image.
    pub fn imshow(&mut self, img: &MatU8) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        let (w, h, cn) = (img.cols(), img.rows(), img.channels());
        self.buf.resize(w * h, 0);
        for (i, px) in img.data().chunks_exact(cn).enumerate() {
            self.buf[i] = match cn {
                1 => (px[0] as u32) * 0x010101,
                _ => ((px[2] as u32) << 16) | ((px[1] as u32) << 8) | px[0] as u32,
            };
        }
        self.img = (w, h);
        if self.win.is_none() {
            let (ww, wh) = self.size.unwrap_or((w, h));
            let opts = WindowOptions {
                resize: true,
                scale: Scale::X1,
                scale_mode: ScaleMode::AspectRatioStretch,
                ..WindowOptions::default()
            };
            let mut win = minifb::Window::new(&self.name, ww, wh, opts)
                .map_err(|e| user_err!("Fenster konnte nicht geöffnet werden: {}", e))?;
            win.set_input_callback(Box::new(Chars(self.chars.clone())));
            win.set_target_fps(0);
            self.win = Some(win);
        }
        let win = self.win.as_mut().unwrap();
        win.update_with_buffer(&self.buf, w, h)
            .map_err(|e| user_err!("Fenster konnte nicht gezeichnet werden: {}", e))?;
        self.poll_input(&mut |_, _, _| {});
        Ok(())
    }

    /// Pumps the window's events: queues keys, calls on_mouse(event, x, y) for moves and
    /// left button changes.
    fn poll_input(&mut self, on_mouse: &mut dyn FnMut(i32, i32, i32)) {
        let Some(win) = self.win.as_mut() else { return };
        if !win.is_open() {
            self.closed = true;
            return;
        }
        for k in win.get_keys_pressed(KeyRepeat::Yes) {
            if let Some(c) = special_key_code(k) {
                self.keys.push_back(c);
            }
        }
        self.keys.extend(self.chars.borrow_mut().drain(..).map(|c| c as i32));
        let (ww, wh) = win.get_size();
        if let Some((x, y)) = win.get_unscaled_mouse_pos(MouseMode::Pass) {
            let p = window_to_image(x, y, ww, wh, self.img.0, self.img.1);
            if self.mouse != Some(p) {
                self.mouse = Some(p);
                on_mouse(EVENT_MOUSE_MOVE, p.0, p.1);
            }
            let left = win.get_mouse_down(MouseButton::Left);
            if left != self.left {
                self.left = left;
                on_mouse(if left { EVENT_LBUTTON_DOWN } else { EVENT_LBUTTON_UP }, p.0, p.1);
            }
        }
    }

    /// `WaitKeyEx(delay_ms)` with the window's mouse handler: waits up to delay_ms (forever
    /// if <= 0) for a key and returns its full code (see the module table), -1 if none.
    /// Returns -1 at once when the window has been closed.
    pub fn wait_key_ex(&mut self, delay_ms: i32, on_mouse: &mut dyn FnMut(i32, i32, i32)) -> i32 {
        let deadline = (delay_ms > 0).then(|| Instant::now() + Duration::from_millis(delay_ms as u64));
        loop {
            if let Some(k) = self.keys.pop_front() {
                return k;
            }
            if self.closed || self.win.is_none() {
                return -1;
            }
            if let Some(win) = self.win.as_mut() {
                win.update();
            }
            self.poll_input(on_mouse);
            if let Some(k) = self.keys.pop_front() {
                return k;
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return -1;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// `GetWindowProperty(WindowPropertyVisible) >= 1`: false once the user closed the
    /// window.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.win.as_ref().is_none_or(|w| w.is_open())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_codes_match_go_key_sets() {
        // annotate.KeysPrev / KeysNext / KeysDelete / KeysConfirm list the codes of every
        // highgui backend; ours must be among them.
        let prev = [81, 2424832, 63234, 65361, 'a' as i32];
        let next = [83, 2555904, 63235, 65363, 'd' as i32];
        let del = [8, 127, 3014656, 63272, 65535];
        assert!(prev.contains(&special_key_code(Key::Left).unwrap()));
        assert!(next.contains(&special_key_code(Key::Right).unwrap()));
        assert!(del.contains(&special_key_code(Key::Backspace).unwrap()));
        assert!(del.contains(&special_key_code(Key::Delete).unwrap()));
        assert_eq!(special_key_code(Key::Escape), Some(27));
        assert_eq!(special_key_code(Key::Enter), Some(13));
        assert_eq!(special_key_code(Key::A), None);
        assert_eq!(special_key_code(Key::Space), None);
    }

    #[test]
    fn chars() {
        assert!(char_is_key('?' as u32) && char_is_key(' ' as u32) && char_is_key('ä' as u32));
        assert!(!char_is_key(27) && !char_is_key(13) && !char_is_key(127) && !char_is_key(0xF702));
    }

    #[test]
    fn mouse_mapping() {
        // image 200x100 in a 400x400 window: scale 2, letterboxed by 100 above and below
        assert_eq!(window_to_image(0.0, 100.0, 400, 400, 200, 100), (0, 0));
        assert_eq!(window_to_image(399.0, 299.0, 400, 400, 200, 100), (199, 99));
        assert_eq!(window_to_image(10.0, 10.0, 200, 100, 200, 100), (10, 10));
        assert_eq!(window_to_image(10.0, 50.0, 400, 400, 200, 100), (5, -25));
    }

    #[test]
    fn closed_window_without_native_window() {
        let mut w = Window::new("x", WINDOW_GUI_NORMAL).unwrap();
        assert!(w.is_visible());
        assert_eq!(w.wait_key_ex(1, &mut |_, _, _| {}), -1);
    }
}
