//! Install: how this copy of Scrappy was installed, and putting a downloaded version in its place: the Windows installer
//! waits for Scrappy to quit and opens the new one, an AppImage and a Mac app are swapped, a Debian package goes through
//! the system's own question for the administrator's password.

// ── Imports ───────────────────────────────
use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

use flate2::read::GzDecoder;

// ── Types ─────────────────────────────────
/// How this copy was installed, which decides the file it updates from.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// By the Windows installer.
    Setup,
    /// The AppImage file it runs from.
    AppImage(PathBuf),
    /// By the Debian package, with the program it installs.
    Package(PathBuf),
    /// The Mac app's folder.
    Bundle(PathBuf),
}

/// What's left to do once a version is installed.
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    /// Quit: the installer waits for that, then opens the new version.
    Quit,
    /// Start again.
    Relaunch,
    /// Start this program and quit; the running one's own file is gone.
    Start(PathBuf),
}

// ── Private helpers ───────────────────────
fn way(os: &str, app_image: Option<PathBuf>, exe: &Path) -> Option<Way> {
    match os {
        "windows" => Some(Way::Setup),
        "macos" => {
            let bundle = exe.ancestors().find(|folder| folder.extension() == Some(OsStr::new("app")))?;
            Some(Way::Bundle(bundle.into()))
        }
        "linux" => match app_image {
            Some(file) => Some(Way::AppImage(file)),
            None => exe.starts_with("/usr/bin").then(|| Way::Package(exe.into())),
        },
        _ => None,
    }
}

/// Puts the app in the archive `fresh` where the app `old` is. Both stand in the same folder for a moment, so each step is
/// a rename, and a failure puts the old one back.
fn swap_bundle(old: &Path, fresh: &Path) -> io::Result<()> {
    let folder = old.parent().ok_or(io::ErrorKind::NotFound)?;
    let work = tempfile::Builder::new().prefix(".scrappy-update-").tempdir_in(folder)?;
    let unpacked = work.path().join("new");
    tar::Archive::new(GzDecoder::new(File::open(fresh)?)).unpack(&unpacked)?;
    let is_app = |path: &PathBuf| path.extension() == Some(OsStr::new("app"));
    let app = fs::read_dir(&unpacked)?.flatten().map(|entry| entry.path()).find(is_app);
    let app = app.ok_or_else(|| io::Error::other("there's no app in the download"))?;
    let aside = work.path().join("old");
    fs::rename(old, &aside)?;
    if let Err(error) = fs::rename(&app, old) {
        fs::rename(&aside, old)?;
        return Err(error);
    }
    Ok(())
}

/// Puts the file `fresh` where the running `old` is, in one step, with its permissions.
fn swap_file(old: &Path, fresh: &Path) -> io::Result<()> {
    let beside = old.with_extension("new");
    fs::copy(fresh, &beside)?;
    fs::set_permissions(&beside, fs::metadata(old)?.permissions())?;
    fs::rename(&beside, old)
}

// ── Public API ────────────────────────────
impl Way {
    /// How the running copy was installed; `None` for a program that just lies somewhere, which can't update.
    pub fn find() -> Option<Way> {
        let app_image = env::var_os("APPIMAGE").map(PathBuf::from).filter(|file| file.is_absolute());
        way(env::consts::OS, app_image, &env::current_exe().ok()?)
    }

    /// What `latest.json` calls this system's file, the closest name first.
    pub(super) fn platforms(&self) -> Vec<String> {
        let (os, kind) = match self {
            Way::Setup => ("windows", "nsis"),
            Way::AppImage(_) => ("linux", "appimage"),
            Way::Package(_) => ("linux", "deb"),
            Way::Bundle(_) => ("darwin", "app"),
        };
        let system = format!("{os}-{}", env::consts::ARCH);
        let mut names = vec![format!("{system}-{kind}")];
        // `linux-x86_64` is the AppImage: it can't take a package's place.
        if !matches!(self, Way::Package(_)) {
            names.push(system);
        }
        names
    }

    pub(super) fn file_name(&self, version: &str) -> String {
        let ending = match self {
            Way::Setup => "-setup.exe",
            Way::AppImage(_) => ".AppImage",
            Way::Package(_) => ".deb",
            Way::Bundle(_) => ".app.tar.gz",
        };
        format!("Scrappy-{version}{ending}")
    }
}

/// Puts the downloaded `file` in place of this version, and says what the app has to do next. May block for as long as the
/// user takes to answer the system.
pub fn install(file: &Path, way: &Way) -> Result<After, String> {
    let done = match way {
        Way::Setup => Command::new(file).args(["/P", "/R", "/UPDATE"]).spawn().map(|_| After::Quit),
        Way::AppImage(old) => swap_file(old, file).map(|()| After::Relaunch),
        Way::Bundle(old) => swap_bundle(old, file).map(|()| After::Relaunch),
        Way::Package(program) => match Command::new("pkexec").args(["dpkg", "-i"]).arg(file).status() {
            Ok(status) if status.success() => Ok(After::Start(program.clone())),
            Ok(_) => Err(io::Error::other("the package wasn't installed")),
            Err(error) => Err(error),
        },
    };
    done.map_err(|error| format!("Couldn't update: {error}"))
}

/// Removes what an earlier update downloaded.
pub fn clean(folder: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        // One that's still in use goes at the next start.
        let _ = fs::remove_file(file.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_install_updates_from_its_own_kind_of_file() {
        let app = Path::new("/Applications/Scrappy.app/Contents/MacOS/scrappy");
        assert_eq!(way("macos", None, app), Some(Way::Bundle("/Applications/Scrappy.app".into())));
        let package = way("linux", None, Path::new("/usr/bin/scrappy")).unwrap();
        assert!(package.platforms().iter().all(|name| name.ends_with("-deb")), "never the AppImage");
        let image = way("linux", Some("/home/me/Scrappy.AppImage".into()), Path::new("/tmp/.mount/usr/bin/scrappy"));
        assert_eq!(image, Some(Way::AppImage("/home/me/Scrappy.AppImage".into())));
        // A build somebody made themself.
        assert_eq!(way("linux", None, Path::new("/home/me/target/release/scrappy")), None);
        assert_eq!(way("macos", None, Path::new("/Users/me/target/release/scrappy")), None);
    }

    #[test]
    fn a_mac_app_is_swapped_whole() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("Scrappy.app");
        fs::create_dir_all(old.join("Contents")).unwrap();
        fs::write(old.join("Contents/old"), "old").unwrap();
        let archive = folder.path().join("new.tar.gz");
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(3);
        header.set_mode(0o755);
        tar.append_data(&mut header, "Scrappy.app/Contents/MacOS/scrappy", "new".as_bytes()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();

        swap_bundle(&old, &archive).unwrap();
        assert_eq!(fs::read_to_string(old.join("Contents/MacOS/scrappy")).unwrap(), "new");
        assert!(!old.join("Contents/old").exists());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2, "nothing is left beside it");

        fs::write(&archive, "not an archive").unwrap();
        assert!(swap_bundle(&old, &archive).is_err());
        assert!(old.join("Contents/MacOS/scrappy").exists(), "the app stays when the update can't be read");
    }

    #[test]
    fn an_app_image_is_swapped() {
        let folder = tempfile::tempdir().unwrap();
        let (old, fresh) = (folder.path().join("Scrappy.AppImage"), folder.path().join("download"));
        fs::write(&old, "old").unwrap();
        fs::write(&fresh, "new").unwrap();
        swap_file(&old, &fresh).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "new");
        clean(folder.path());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
