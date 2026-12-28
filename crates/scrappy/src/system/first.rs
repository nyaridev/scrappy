//! First: the window's thread goes before other programs' work, so a video stays smooth while something else (a build, an
//! encode) takes every core. It rests whenever nothing moves, so it takes nothing from them.

// ── Private helpers ───────────────────────
#[cfg(windows)]
mod windows {
    pub const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetCurrentThread() -> isize;
        pub fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
}

// ── Public API ────────────────────────────
/// Puts this thread before others. Called on the window's own.
pub fn go() {
    // SAFETY: plain calls on this thread's own handle, which needs no closing.
    #[cfg(windows)]
    unsafe {
        windows::SetThreadPriority(windows::GetCurrentThread(), windows::THREAD_PRIORITY_ABOVE_NORMAL);
    }
}
