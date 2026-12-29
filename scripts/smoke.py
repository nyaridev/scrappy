"""Smoke test: runs the real app on data of its own and checks what unit tests can't: the window opens, a second start
brings back the running copy, closing keeps it in the tray or ends it as the settings say, starting at sign-in stays out
of the way, and the extension's listener is there. It runs on a desktop of its own, so nothing shows on the screen or
takes the focus, and never touches the user's settings, library or running copy. Windows only.

Usage: python -B scripts/smoke.py [path to scrappy.exe]   (default: the debug build)
"""

import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
USER32 = ctypes.WinDLL("user32", use_last_error=True)
KERNEL32 = ctypes.WinDLL("kernel32", use_last_error=True)
DESKTOP = f"scrappy-smoke-{os.getpid()}"
GENERIC_ALL = 0x10000000
WM_CLOSE = 0x0010
WM_SETFOCUS, WM_KILLFOCUS, WM_NCACTIVATE = 0x0007, 0x0008, 0x0086
WM_KEYDOWN = 0x0100
WM_SYSCOMMAND, SC_MINIMIZE = 0x0112, 0xF020
WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP = 0x0200, 0x0201, 0x0202
WM_RBUTTONUP = 0x0205
VK_ESCAPE = 0x1B
# How Windows tells Rune's tray icon about a click: its message, its icon's number and its window's class.
TRAY_CLICK, TRAY_ICON, TRAY_CLASS = 0x8001, 1, "RuneTray"

USER32.CreateDesktopW.restype = wintypes.HANDLE
USER32.CreateDesktopW.argtypes = [wintypes.LPCWSTR, wintypes.LPVOID, wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD,
                                  wintypes.LPVOID]
EACH_WINDOW = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
USER32.EnumDesktopWindows.argtypes = [wintypes.HANDLE, EACH_WINDOW, wintypes.LPARAM]
USER32.SetThreadDesktop.argtypes = [wintypes.HANDLE]
USER32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]


# ── The hidden desktop ────────────────────
class StartupInfo(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("lpReserved", wintypes.LPWSTR), ("lpDesktop", wintypes.LPWSTR),
                ("lpTitle", wintypes.LPWSTR), ("dwX", wintypes.DWORD), ("dwY", wintypes.DWORD),
                ("dwXSize", wintypes.DWORD), ("dwYSize", wintypes.DWORD), ("dwXCountChars", wintypes.DWORD),
                ("dwYCountChars", wintypes.DWORD), ("dwFillAttribute", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
                ("wShowWindow", wintypes.WORD), ("cbReserved2", wintypes.WORD), ("lpReserved2", wintypes.LPVOID),
                ("hStdInput", wintypes.HANDLE), ("hStdOutput", wintypes.HANDLE), ("hStdError", wintypes.HANDLE)]


class ProcessInfo(ctypes.Structure):
    _fields_ = [("hProcess", wintypes.HANDLE), ("hThread", wintypes.HANDLE), ("pid", wintypes.DWORD),
                ("tid", wintypes.DWORD)]


class Run:
    """One start of the app, on the hidden desktop."""

    def __init__(self, exe, *args):
        info, self.process = StartupInfo(), ProcessInfo()
        info.cb, info.lpDesktop = ctypes.sizeof(info), DESKTOP
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline([str(exe), *map(str, args)]))
        if not KERNEL32.CreateProcessW(None, line, None, None, False, 0, None, None, ctypes.byref(info),
                                       ctypes.byref(self.process)):
            raise ctypes.WinError(ctypes.get_last_error())

    def exited(self, seconds=0.0):
        handle = wintypes.HANDLE(self.process.hProcess)
        return KERNEL32.WaitForSingleObject(handle, int(seconds * 1000)) == 0

    def end(self):
        """Ends this run, and only this one."""
        if not self.exited():
            KERNEL32.TerminateProcess(wintypes.HANDLE(self.process.hProcess), 1)

    def window(self, title="Scrappy"):
        """Its main window, or the one with this title, while it's shown."""
        return self.find(lambda window: text(USER32.GetWindowTextW, window) == title and USER32.IsWindowVisible(window))

    def right_click_tray(self):
        tray = self.find(lambda window: text(USER32.GetClassNameW, window) == TRAY_CLASS)
        assert tray, "no tray icon"
        USER32.PostMessageW(tray, TRAY_CLICK, TRAY_ICON, WM_RBUTTONUP)

    def find(self, wanted):
        found = []

        def each(window, _):
            pid = wintypes.DWORD()
            USER32.GetWindowThreadProcessId(window, ctypes.byref(pid))
            if pid.value == self.process.pid and wanted(window):
                found.append(window)
            return True

        USER32.EnumDesktopWindows(HIDDEN, EACH_WINDOW(each), 0)
        return found[0] if found else None


def text(read, window):
    value = ctypes.create_unicode_buffer(64)
    read(window, value, 64)
    return value.value


def press(window, right, y):
    """A click `right` points in from the window's right edge and `y` down from its top."""
    box, scale = wintypes.RECT(), USER32.GetDpiForWindow(window) / 96
    USER32.GetClientRect(window, ctypes.byref(box))
    at = int(box.right - right * scale) | int(y * scale) << 16
    for message in (WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP):
        USER32.PostMessageW(window, message, 0, at)
    time.sleep(1)


def until(what, job, seconds=60.0):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = job()
        if found:
            return found
        time.sleep(0.05)
    raise AssertionError(f"no {what} within {seconds:.0f} s")


# ── A made-up library ─────────────────────
def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


def made_up(folder, close_to_tray=True):
    """A data folder without a library yet; nothing in it downloads or updates by itself."""
    data = folder / "data"
    write(data / "settings.json", {"preferences": {
        "checkUpdates": False, "updateYtDlp": False, "startWithSystem": False, "closeToTray": close_to_tray}})
    return data


# ── Checks ────────────────────────────────
def check_window_and_copies(exe, folder):
    data = made_up(folder)
    first = Run(exe, "--data-dir", data)
    try:
        window = until("window", first.window)
        # Minimize, in the header; a second start brings it back.
        # It takes no clicks until its opening effect is over.
        until("minimized window", lambda: USER32.IsIconic(window) or press(window, right=96, y=24))
        assert Run(exe, "--data-dir", data).exited(60)
        until("restored window", lambda: not USER32.IsIconic(window))
        # What a click on its taskbar button sends.
        USER32.PostMessageW(window, WM_SYSCOMMAND, SC_MINIMIZE, 0)
        until("window minimized from the taskbar", lambda: USER32.IsIconic(window))
        assert Run(exe, "--data-dir", data).exited(60)
        until("window restored again", lambda: not USER32.IsIconic(window))
        # A second start hands over and ends.
        second = Run(exe, "--data-dir", data)
        assert second.exited(60), "a second start keeps running"
        assert not first.exited(), "a second start ended the first"
        # Closing keeps it running, and a second start brings the window back.
        USER32.PostMessageW(window, WM_CLOSE, 0, 0)
        until("closed window", lambda: not first.window())
        assert not first.exited(1), "closing ended the app, though it closes to the tray"
        assert Run(exe, "--data-dir", data).exited(60)
        until("window after a second start", first.window)
        # What start-dev.bat asks of a copy that's running.
        assert Run(exe, "--data-dir", data, "--quit").exited(60)
        assert first.exited(60), "--quit left the app running"
        assert Run(exe, "--data-dir", data, "--quit").exited(60), "--quit started the app when none was running"
    finally:
        first.end()


def check_close_ends(exe, folder):
    data = made_up(folder, close_to_tray=False)
    run = Run(exe, "--data-dir", data)
    try:
        USER32.PostMessageW(until("window", run.window), WM_CLOSE, 0, 0)
        assert run.exited(60), "closing leaves the app running, though it doesn't close to the tray"
    finally:
        run.end()


def check_sign_in(exe, folder):
    data = made_up(folder)
    hidden = Run(exe, "--data-dir", data, "--minimized")
    try:
        assert not hidden.exited(3), "the app ended when it started at sign-in"
        # Windows of a desktop without a taskbar can't hold a tray icon, so it waits minimized there.
        window = hidden.window()
        assert window is None or USER32.IsIconic(window), "starting at sign-in opened the window"
        assert Run(exe, "--data-dir", data).exited(60)
        window = until("window after a second start", hidden.window)
        until("restored window", lambda: not USER32.IsIconic(window))
    finally:
        hidden.end()


def check_extension_listener(exe, folder):
    """The app answers scrappy-host at a socket of its own, so it never takes the user's copy's."""
    before = set(sockets())
    run = Run(exe, "--data-dir", made_up(folder))
    try:
        until("window", run.window)
        new = until("socket", lambda: set(sockets()) - before)
        assert all("-t" in name for name in new), f"it listens at the user's own socket: {new}"
    finally:
        run.end()


def sockets():
    return [name for name in os.listdir(r"\\.\pipe") if name.startswith("scrappy-")]


def check_tray_menu(exe, folder):
    """A right click on the tray icon opens the app's own menu; Esc or losing the focus closes it, and
    its last row quits."""
    run = Run(exe, "--data-dir", made_up(folder))

    def menu():
        return run.window("tray-menu")

    try:
        USER32.PostMessageW(until("window", run.window), WM_CLOSE, 0, 0)
        until("closed window", lambda: not run.window())
        run.right_click_tray()
        USER32.PostMessageW(until("tray menu", menu), WM_KEYDOWN, VK_ESCAPE, 0)
        until("tray menu closed by Esc", lambda: not menu())
        assert not run.window(), "opening the tray menu opened the window"
        run.right_click_tray()
        window = until("tray menu again", menu)
        # What a click elsewhere sends; windows on a hidden desktop never get the focus themselves.
        for message, on in ((WM_NCACTIVATE, 1), (WM_SETFOCUS, 0), (WM_NCACTIVATE, 0), (WM_KILLFOCUS, 0)):
            USER32.PostMessageW(window, message, on, 0)
        until("tray menu closed by losing the focus", lambda: not menu())
        run.right_click_tray()
        window, box = until("tray menu a third time", menu), wintypes.RECT()
        USER32.GetClientRect(window, ctypes.byref(box))
        # Quit is the last row: its middle is this far above the shadow's room.
        scale = USER32.GetDpiForWindow(window) / 96
        at = box.right // 2 | int(box.bottom - (24 + 20) * scale) << 16
        time.sleep(0.3)
        for message in (WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP):
            USER32.PostMessageW(window, message, 0, at)
        assert run.exited(60), "Quit in the tray menu left the app running"
    finally:
        run.end()


# ── Main ──────────────────────────────────
if sys.platform != "win32":
    sys.exit("The smoke test runs on Windows only.")
program = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "target/debug/scrappy.exe"
if not program.exists():
    sys.exit(f"{program} isn't there: run `cargo build` first.")
HIDDEN = USER32.CreateDesktopW(DESKTOP, None, None, 0, GENERIC_ALL, None)
if not HIDDEN:
    raise ctypes.WinError(ctypes.get_last_error())

CHECKS = [check_window_and_copies, check_close_ends, check_sign_in, check_extension_listener, check_tray_menu]


def passes(check):
    try:
        with tempfile.TemporaryDirectory(prefix="scrappy-smoke-", ignore_cleanup_errors=True) as folder:
            check(program, Path(folder))
        return True
    except AssertionError as error:
        print(f"{check.__name__}: {error}")
        return False


# Each has data and a copy of the app of its own, so several run at the same time.
with ThreadPoolExecutor(max(2, (os.cpu_count() or 4) // 4)) as pool:
    failures = list(pool.map(passes, CHECKS)).count(False)
print(f"smoke: {len(CHECKS) - failures} of {len(CHECKS)} checks passed")
sys.exit(1 if failures else 0)
