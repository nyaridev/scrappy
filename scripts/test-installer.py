"""Tries the Windows installer before it's built for real: installs, updates, installs over and uninstalls a stand-in,
under a name, id and folders of its own, so an installed Scrappy and the desktop stay as they are. Nothing shows. It
needs NSIS; build.bat runs it: test-installer.py <makensis.exe>"""
import ctypes
import os
import subprocess
import sys
import tempfile
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAME = f"ScrappyInstallerTest{os.getpid()}"
ID = f"com.example.{NAME.lower()}"
LICENSE = "LICENSE-nsfw-model.txt"
FOLDER_KEY = rf"Software\nyaridev\{NAME}"
UNINSTALL_KEY = rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}"
# SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX, which what it starts takes over: a crash opens no window.
ctypes.windll.kernel32.SetErrorMode(0x0001 | 0x0002)


def value(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as opened:
            return winreg.QueryValueEx(opened, name)[0]
    except FileNotFoundError:
        return None


def build(makensis, folder, version):
    setup = folder / f"setup-{version}.exe"
    # Any small program will do: it's never started.
    names = {"VERSION": version, "NAME": NAME, "BINARY": "standin", "ID": ID, "ENTRY": ID, "PROGRAM": sys.executable,
             "HOST": sys.executable, "OUTPUT": setup, "MENU": folder / "menu", "DESK": folder / "desk"}
    subprocess.run([makensis, "/V2", "/INPUTCHARSET", "UTF8", *(f"/D{name}={to}" for name, to in names.items()),
                    ROOT / "build/installer.nsi"], check=True)
    return setup


def run(what, *command):
    # As one line: NSIS takes the folder after /D= to the end, without quotes.
    code = subprocess.run(" ".join(map(str, command)), timeout=60).returncode
    assert code == 0, f"{what} ended with {code & 0xFFFFFFFF:#x}"


def check(makensis, folder):
    home, shortcuts = folder / "home", [folder / "menu" / f"{NAME}.lnk", folder / "desk" / f"{NAME}.lnk"]
    for shortcut in shortcuts:
        shortcut.parent.mkdir()
    old, new = build(makensis, folder, "1.0.0"), build(makensis, folder, "1.0.1")
    steps = [("a first install", old, "", "1.0.0"), ("an update", new, "/UPDATE", "1.0.1"),
             ("an install over it", old, "", "1.0.0")]
    try:
        for what, setup, switch, version in steps:
            before = [shortcut.read_bytes() for shortcut in shortcuts if shortcut.exists()]
            run(what, f'"{setup}"', "/S", switch, f"/D={home}")
            assert value(UNINSTALL_KEY, "DisplayVersion") == version, f"{what} didn't note its version"
            assert (home / LICENSE).exists(), f"{what} left out the model's license"
            for shortcut in shortcuts:
                assert shortcut.exists(), f"{what} made no {shortcut.parent.name} shortcut"
                # Windows gives the running app the id its Start shortcut has. A pinned one has it since 1.0.3.
                assert ID.encode("utf-16-le") in shortcut.read_bytes(), f"{what} left {shortcut.parent.name}'s without its id"
            if switch:
                assert before == [shortcut.read_bytes() for shortcut in shortcuts], "an update changed the shortcuts"
        # `_?=` keeps it from going on as a copy of itself, which nothing could wait for.
        run("uninstalling", f'"{home / "uninstall.exe"}"', "/S", f"_?={home}")
        assert not any(shortcut.exists() for shortcut in shortcuts), "uninstalling left a shortcut"
        assert not (home / LICENSE).exists(), "uninstalling left the model's license"
        assert value(UNINSTALL_KEY, "DisplayVersion") is None, "uninstalling left its entry"
    finally:
        for key in (UNINSTALL_KEY, FOLDER_KEY):
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
            except FileNotFoundError:
                pass


with tempfile.TemporaryDirectory(prefix="scrappy-installer-", ignore_cleanup_errors=True) as made:
    try:
        # Without spaces or short names, which /D= and the comparisons need.
        check(sys.argv[1], Path(made).resolve())
    except AssertionError as error:
        sys.exit(f"installer: {error}")
print("installer: it installs, updates and uninstalls")
