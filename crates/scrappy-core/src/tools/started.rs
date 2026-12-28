//! Started: a tool that runs, together with whatever it starts itself. yt-dlp's and gallery-dl's programs only start the
//! real one: ending just the first leaves the other at work, with the file it writes locked. On Windows each run is a job
//! object, which the system ends with everything in it, also when Scrappy itself is ended.
// shortcut: elsewhere only the program itself is ended, and one it started goes on until it next prints; give each run a
// process group of its own if that ever leaves files behind there.

// ── Imports ───────────────────────────────
use std::io;
#[cfg(windows)]
use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};
use std::process::{Output, Stdio};
#[cfg(windows)]
use std::ptr::null;

use tokio::process::{Child, Command};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};

// ── Types ─────────────────────────────────
/// A running tool; dropping this ends it.
pub struct Started {
    pub child: Child,
    #[cfg(windows)]
    tree: Option<OwnedHandle>,
}

// ── Private helpers ───────────────────────
/// Holds `process` and what it starts from now on, until the handle is dropped: that ends them all. The process has only
/// just been made: these programs take far longer to get to starting another.
#[cfg(windows)]
fn hold(process: RawHandle) -> io::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let size = size_of_val(&limits) as u32;
    // SAFETY: plain calls, with a handle this owns and a struct of the size given.
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let owned = OwnedHandle::from_raw_handle(job);
        let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
        if set == 0 || AssignProcessToJobObject(job, process) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(owned)
    }
}

// ── Public API ────────────────────────────
/// Starts `command`.
pub fn start(command: &mut Command) -> io::Result<Started> {
    let child = command.spawn()?;
    #[cfg(windows)]
    let tree = child
        .raw_handle()
        .and_then(|process| hold(process).inspect_err(|error| tracing::warn!("A tool runs on its own: {error}")).ok());
    Ok(Started {
        child,
        #[cfg(windows)]
        tree,
    })
}

/// Runs `command` to its end and returns what it printed. Dropping this ends it.
pub async fn output(command: &mut Command) -> io::Result<Output> {
    let started = start(command.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    #[cfg(windows)]
    let _tree = started.tree;
    started.child.wait_with_output().await
}

impl Started {
    /// Ends the tool and what it started. The files those had open are free a moment later.
    pub async fn end(&mut self) {
        #[cfg(windows)]
        drop(self.tree.take());
        let _ = self.child.kill().await;
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::time::Duration;

    use crate::tools;

    /// Runs a program that starts another one, which holds a file open, and returns the file once it's held.
    async fn held(dir: &std::path::Path) -> (super::Started, std::path::PathBuf) {
        let file = dir.join("video.part");
        let inner = "$f = [IO.File]::Open($env:HELD, 'Create', 'Write', 'None'); Start-Sleep 60";
        let mut command = tools::command(std::path::Path::new("cmd.exe"));
        command.env("HELD", &file).args(["/c", "powershell", "-NoProfile", "-Command", inner]);
        let started = super::start(&mut command).unwrap();
        for _ in 0..1000 {
            if file.exists() {
                return (started, file);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the second program never opened the file");
    }

    #[tokio::test]
    async fn ending_a_tool_ends_what_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let (mut started, file) = held(dir.path()).await;
        assert!(std::fs::remove_file(&file).is_err(), "it's in use");
        started.end().await;
        for _ in 0..200 {
            if std::fs::remove_file(&file).is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("it still runs");
    }
}
