//! Edge: the window's edge on Windows, where the app draws all of it: the system's line, corners and shadow go. They follow
//! the window's rectangle, so they'd show past the round corners, and stand there alone while the window's effect plays.
//! Its border goes with them: Windows no longer knows it as unseen, and would leave its width free beside a snapped
//! window. A band inside the edge resizes the window instead. Moving and snapping stay the system's. Its minimizing is
//! the app's too, from the taskbar as well, so the window's effect plays in place of the system's. Elsewhere there's none
//! of that.

use iro_ui::rune::WindowHandle;

#[cfg(windows)]
mod native {
    use std::ffi::{c_char, c_void};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

    use iro_ui::rune::WindowHandle;

    /// What Windows draws around the window, by attribute, each set to nothing.
    static NOTHING: [(u32, u32); 3] = [
        // DWMWA_NCRENDERING_POLICY: DWMNCRP_DISABLED
        (2, 1),
        // DWMWA_WINDOW_CORNER_PREFERENCE: DWMWCP_DONOTROUND
        (33, 1),
        // DWMWA_BORDER_COLOR: DWMWA_COLOR_NONE
        (34, 0xffff_fffe),
    ];
    /// DWMWA_TRANSITIONS_FORCEDISABLED
    const STILL: u32 = 3;
    /// The window with a frame of the app's own; 0 for none.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);

    /// How far in from its edge the window is resized by, and how far along it a corner reaches, at 100%.
    const BAND: i32 = 5;
    const CORNER: i32 = 14;
    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_GETDPISCALEDSIZE: u32 = 0x02E4;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_MINIMIZE: usize = 0xF020;
    const GWLP_WNDPROC: i32 = -4;
    /// SWP_NOZORDER, SWP_NOACTIVATE and SWP_FRAMECHANGED
    const REFRAMED: u32 = 0x0004 | 0x0010 | 0x0020;
    /// Rune's window procedure, which gets every message `procedure` doesn't answer; 0 before the first window.
    static RUNE: AtomicIsize = AtomicIsize::new(0);
    /// Minimizes the window the app's way.
    static MINIMIZE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    /// The window as Windows names it; 0 for none.
    fn hwnd(window: &WindowHandle) -> isize {
        use iro_ui::rune::raw_window_handle::RawWindowHandle;
        let handle = window.with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => 0,
        });
        handle.unwrap_or(0)
    }

    type IsWindowArranged = unsafe extern "system" fn(isize) -> i32;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CallWindowProcW(procedure: isize, window: isize, message: u32, wparam: usize, lparam: isize) -> isize;
        fn ClientToScreen(window: isize, point: *mut [i32; 2]) -> i32;
        fn GetClientRect(window: isize, rect: *mut Rect) -> i32;
        fn GetDpiForWindow(window: isize) -> u32;
        fn GetWindowLongPtrW(window: isize, index: i32) -> isize;
        fn GetWindowRect(window: isize, rect: *mut Rect) -> i32;
        fn IsZoomed(window: isize) -> i32;
        fn SetWindowLongPtrW(window: isize, index: i32, value: isize) -> isize;
        fn SetWindowPos(window: isize, after: isize, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(window: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleA(name: *const c_char) -> isize;
        fn GetProcAddress(module: isize, name: *const c_char) -> *const c_void;
    }

    /// Windows has it in user32 and in no import library.
    fn is_window_arranged() -> Option<IsWindowArranged> {
        static FOUND: OnceLock<Option<IsWindowArranged>> = OnceLock::new();
        *FOUND.get_or_init(|| {
            // SAFETY: both names end in a zero, and user32 stays loaded for as long as the app runs.
            let found = unsafe { GetProcAddress(GetModuleHandleA(c"user32".as_ptr()), c"IsWindowArranged".as_ptr()) };
            // SAFETY: the documented signature, `BOOL IsWindowArranged(HWND)`.
            (!found.is_null()).then(|| unsafe { std::mem::transmute::<*const c_void, IsWindowArranged>(found) })
        })
    }

    /// Which edge or corner of `window` a point resizes, as Windows' hit-test answers it; `None` further in.
    pub fn resized_by([x, y]: [i32; 2], window: Rect, band: i32, corner: i32) -> Option<isize> {
        let (left, right) = (x - window.left, window.right - 1 - x);
        let (top, bottom) = (y - window.top, window.bottom - 1 - y);
        if left.min(right).min(top).min(bottom) >= band {
            return None;
        }
        // HTLEFT is 10, then right, top, top left, top right, bottom, bottom left, bottom right.
        Some(match (left < corner, right < corner, top < corner, bottom < corner) {
            (true, _, true, _) => 13,
            (_, true, true, _) => 14,
            (true, _, _, true) => 16,
            (_, true, _, true) => 17,
            _ if left < band => 10,
            _ if right < band => 11,
            _ if top < band => 12,
            _ => 15,
        })
    }

    /// The window's procedure: all of the window is the app's to draw, and a band inside its edge resizes it. Maximized,
    /// Rune fits it to the screen.
    unsafe extern "system" fn procedure(window: isize, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: `window` is the live window the message is for, and each pointer is to a local that outlives its call
        // or, for WM_GETDPISCALEDSIZE, the SIZE that message documents. RUNE was stored before this was put in place.
        unsafe {
            // A click on its taskbar button; Windows keeps the lowest four bits for itself.
            if message == WM_SYSCOMMAND
                && wparam & 0xFFF0 == SC_MINIMIZE
                && let Some(minimize) = MINIMIZE.get()
            {
                minimize();
                return 0;
            }
            if IsZoomed(window) == 0 {
                let mut place = Rect::default();
                match message {
                    WM_NCCALCSIZE if wparam != 0 => return 0,
                    WM_NCHITTEST if GetWindowRect(window, &mut place) != 0 => {
                        let at = [i32::from(lparam as i16), i32::from((lparam >> 16) as i16)];
                        let scaled = |points: i32| points * GetDpiForWindow(window) as i32 / 96;
                        if let Some(edge) = resized_by(at, place, scaled(BAND), scaled(CORNER)) {
                            return edge;
                        }
                    }
                    // Rune adds the border this window doesn't have.
                    WM_GETDPISCALEDSIZE if GetWindowRect(window, &mut place) != 0 => {
                        let scaled =
                            |length: i32| (length as f64 * wparam as f64 / f64::from(GetDpiForWindow(window))) as i32;
                        let size = [scaled(place.right - place.left), scaled(place.bottom - place.top)];
                        std::ptr::with_exposed_provenance_mut::<[i32; 2]>(lparam as usize).write(size);
                        return 1;
                    }
                    _ => {}
                }
            }
            CallWindowProcW(RUNE.load(Relaxed), window, message, wparam, lparam)
        }
    }

    /// Puts `procedure` in place, and the window where what's drawn in it was.
    fn unframe(window: isize) {
        let (mut inside, mut at) = (Rect::default(), [0; 2]);
        let ours = procedure as *const () as isize;
        // SAFETY: `window` is live and this thread's, and each pointer is to a local that outlives its call. Every
        // window of Rune's has the same procedure, so the one stored holds for a message that comes meanwhile too.
        unsafe {
            if GetClientRect(window, &mut inside) == 0 || ClientToScreen(window, &mut at) == 0 {
                return;
            }
            let before = GetWindowLongPtrW(window, GWLP_WNDPROC);
            if before != ours {
                RUNE.store(before, Relaxed);
                SetWindowLongPtrW(window, GWLP_WNDPROC, ours);
            }
            SetWindowPos(window, 0, at[0], at[1], inside.right, inside.bottom, REFRAMED);
        }
    }

    pub fn attach(window: &WindowHandle, minimize: impl Fn() + Send + Sync + 'static) {
        MINIMIZE.get_or_init(|| Box::new(minimize));
        let window = hwnd(window);
        WINDOW.store(window, Relaxed);
        if window == 0 {
            return;
        }
        for (attribute, value) in NOTHING {
            set(window, attribute, value);
        }
        unframe(window);
    }

    fn set(window: isize, attribute: u32, value: u32) {
        // SAFETY: each attribute here takes four bytes, which `value` holds for the length of the call. A Windows 10,
        // which has no such corners or edge, only answers with an error, as does a window that closed meanwhile.
        unsafe { DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4) };
    }

    pub fn still(on: bool) {
        set(WINDOW.load(Relaxed), STILL, on.into());
    }

    pub fn snapped() -> bool {
        let window = WINDOW.load(Relaxed);
        // SAFETY: a window that closed meanwhile only answers no.
        window != 0 && is_window_arranged().is_some_and(|ask| unsafe { ask(window) } != 0)
    }
}

/// Has the system draw nothing around `window`, and the window be all the app's. `minimize` is called when the system
/// asks the window to minimize.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn attach(window: &WindowHandle, minimize: impl Fn() + Send + Sync + 'static) {
    #[cfg(windows)]
    native::attach(window, minimize);
}

/// Whether the system leaves out its own animations of the window, as it minimizes, comes back or maximizes.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn still(on: bool) {
    #[cfg(windows)]
    native::still(on);
}

/// Whether the window is snapped to a part of the screen, where it has no round corners.
pub fn snapped() -> bool {
    #[cfg(windows)]
    return native::snapped();
    #[cfg(not(windows))]
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::native::{Rect, resized_by};

    #[test]
    fn a_band_inside_the_edge_resizes_the_window() {
        let window = Rect { left: 100, top: 50, right: 900, bottom: 650 };
        let at = |x, y| resized_by([x, y], window, 5, 14);
        assert_eq!([at(100, 300), at(899, 300), at(500, 50), at(500, 649)], [10, 11, 12, 15].map(Some));
        assert_eq!([at(102, 60), at(890, 52), at(110, 648), at(897, 640)], [13, 14, 16, 17].map(Some));
        assert_eq!([at(105, 300), at(894, 300), at(500, 55), at(108, 58)], [None; 4]);
    }
}
