//! Taskbar icon: on Windows the running window's picture on the taskbar and in Alt+Tab, black on a light taskbar and white
//! on a dark one. While the app is closed Windows shows the program's own icon, which is made for both.

use iro_ui::rune::WindowHandle;

#[cfg(windows)]
pub mod native {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    /// What a light taskbar shows, and a dark one: 128 px, which Windows scales to the size it needs.
    const PICTURES: [&[u8]; 2] =
        [include_bytes!("../../../../build/taskbar-black.png"), include_bytes!("../../../../build/taskbar-white.png")];
    const SIZE: i32 = 128;
    /// The version every icon has.
    const ICON_VERSION: u32 = 0x0003_0000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_BIG: usize = 1;
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    /// RRF_RT_REG_DWORD
    const NUMBER: u32 = 0x10;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateIconFromResourceEx(
            bits: *const u8,
            length: u32,
            icon: i32,
            version: u32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> isize;
        fn SendMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: isize,
            path: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            value: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }

    /// Whether the taskbar is dark. It has a setting of its own, apart from the apps'; without one it's dark.
    fn is_dark() -> bool {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("SystemUsesLightTheme");
        let (mut light, mut size) = (0_u32, 4);
        // SAFETY: both texts end in a zero, and `light` has the four bytes `size` says and the flag asks for.
        let read = unsafe {
            let value = (&raw mut light).cast();
            RegGetValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                name.as_ptr(),
                NUMBER,
                std::ptr::null_mut(),
                value,
                &mut size,
            )
        };
        read != 0 || light == 0
    }

    /// Gives `window` the picture for the taskbar as it is now.
    pub fn show(window: isize) {
        // Kept for as long as the app runs: a window doesn't take over the icon it's given.
        static ICONS: OnceLock<[isize; 2]> = OnceLock::new();
        let icons = ICONS.get_or_init(|| {
            // SAFETY: each picture is a whole PNG of the length given; one Windows can't read gives 0.
            PICTURES.map(|png| unsafe {
                CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, ICON_VERSION, SIZE, SIZE, 0)
            })
        });
        let icon = icons[usize::from(is_dark())];
        if icon != 0 {
            // SAFETY: the icon lives on, and a window that closed meanwhile only doesn't answer.
            unsafe { SendMessageW(window, WM_SETICON, ICON_BIG, icon) };
        }
    }
}

/// Gives a window that just opened its picture. `edge` has it change with the taskbar.
// shortcut: with the system's title bar it changes only once the window opens again; follow WM_SETTINGCHANGE there too
// if that's missed.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn attach(window: &WindowHandle) {
    #[cfg(windows)]
    native::show(super::hwnd(window));
}
