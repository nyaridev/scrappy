//! Release: reads a release's `latest.json` for a newer version, and downloads this system's file from it. GitHub alone
//! isn't trusted: each file has a minisign signature by the owner (`scripts/sign-release.mjs`), whose signed comment names
//! the version, so neither a changed file nor an old one under a new number gets in.

// ── Imports ───────────────────────────────
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;

use super::Way;
use crate::net;

// ── Constants ─────────────────────────────
/// The owner's public key, the one every version has. The private half is the release workflow's secret and a file the
/// owner keeps. A build for trying the updater names a key and an address of its own; a released one never does.
const OWNER_KEY: &str = match option_env!("SCRAPPY_TEST_UPDATE_KEY") {
    Some(key) => key,
    None => "RWRhiEUO1zn0aUSuKxF8euNv/uipwU+1IXYt6PoRNV1zD12uvraq+ZnX",
};
const LATEST: &str = match option_env!("SCRAPPY_TEST_UPDATES") {
    Some(address) => address,
    None => "https://github.com/nyaridev/scrappy/releases/latest/download/latest.json",
};
/// How long GitHub may stay silent.
const SILENCE: Duration = Duration::from_secs(30);
/// Larger than any installer will be; a file that says nothing of its size still ends here.
const LARGEST: u64 = 1 << 30;

// ── Types ─────────────────────────────────
/// A newer version, and this system's file of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    file: File,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct File {
    url: String,
    /// The text of the file's minisign signature, in base64 once more.
    signature: String,
}

/// `latest.json`.
#[derive(Deserialize)]
struct Latest {
    version: String,
    /// By system, as `Way::platforms` names them.
    platforms: HashMap<String, File>,
}

// ── Private helpers ───────────────────────
/// A version's three numbers; `None` for anything else, a pre-release included.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let parts: Vec<u64> = version.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// The version a signature was made for, from the comment it covers: `timestamp:…\tfile:…\tversion:1.1.0`.
fn signed_version(signature: &Signature) -> Option<&str> {
    signature.trusted_comment().split('\t').find_map(|field| field.strip_prefix("version:"))
}

fn client() -> Result<reqwest::Client, String> {
    net::client().connect_timeout(SILENCE).read_timeout(SILENCE).build().map_err(|e| e.to_string())
}

async fn get(url: &str) -> Result<reqwest::Response, String> {
    let answer = client()?.get(url).send().await.map_err(|e| e.without_url().to_string())?;
    match answer.status() {
        status if status.is_success() => Ok(answer),
        status => Err(format!("GitHub answered {}", status.as_u16())),
    }
}

async fn latest(address: &str, current: &str, platforms: &[String]) -> Result<Option<Release>, String> {
    let text = get(address).await?.text().await.map_err(|e| e.without_url().to_string())?;
    let mut latest: Latest = serde_json::from_str(&text).map_err(|_| "its list of files can't be read")?;
    let version = numbers(&latest.version).ok_or("its version can't be read")?;
    if Some(version) <= numbers(current) {
        return Ok(None);
    }
    let file = platforms.iter().find_map(|platform| latest.platforms.remove(platform));
    let file = file.ok_or_else(|| format!("version {} has no file for this system", latest.version))?;
    Ok(Some(Release { version: latest.version, file }))
}

/// Downloads `release` into `to`, and leaves it there only when it's what `owner` signed for that version.
async fn fetch(release: &Release, owner: &str, to: &Path, mut report: impl FnMut(f64)) -> Result<(), String> {
    let owner = PublicKey::from_base64(owner).map_err(|e| e.to_string())?;
    let text = STANDARD.decode(&release.file.signature).ok().and_then(|text| String::from_utf8(text).ok());
    let signature = text.and_then(|text| Signature::decode(&text).ok()).ok_or("its signature can't be read")?;
    let mut check = owner.verify_stream(&signature).map_err(|_| "its signature isn't the owner's")?;

    let mut answer = get(&release.file.url).await?;
    let size = answer.content_length().filter(|size| *size > 0);
    let mut file = tokio::fs::File::create(to).await.map_err(|e| e.to_string())?;
    let mut done = 0;
    while let Some(chunk) = answer.chunk().await.map_err(|e| e.without_url().to_string())? {
        done += chunk.len() as u64;
        if done > LARGEST {
            return Err("the download is too large".into());
        }
        check.update(&chunk);
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        if let Some(size) = size {
            report((done as f64 / size as f64).min(1.0));
        }
    }
    file.sync_all().await.map_err(|e| e.to_string())?;
    // The comment with the version is part of what's signed, so it counts only once this has passed.
    check.finalize().map_err(|_| "the download isn't the file the owner signed")?;
    if signed_version(&signature) != Some(release.version.as_str()) {
        return Err("the download was signed for another version".into());
    }
    Ok(())
}

// ── Public API ────────────────────────────
/// Looks for a release newer than `current` for a copy that was installed this `way`.
pub async fn check(current: &str, way: &Way) -> Result<Option<Release>, String> {
    latest(LATEST, current, &way.platforms()).await.map_err(|e| format!("Couldn't check for updates: {e}"))
}

/// Downloads the release into `folder`, reporting the share done. A file that isn't the one the owner signed is refused.
pub async fn download(release: &Release, way: &Way, folder: &Path, report: impl FnMut(f64)) -> Result<PathBuf, String> {
    let run = async {
        tokio::fs::create_dir_all(folder).await.map_err(|e| e.to_string())?;
        // Under its own name, which can be started, only once it's known to be the right one.
        let (part, whole) = (folder.join("download.part"), folder.join(way.file_name(&release.version)));
        let fetched = fetch(release, OWNER_KEY, &part, report).await;
        if fetched.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        fetched?;
        tokio::fs::rename(&part, &whole).await.map_err(|e| e.to_string())?;
        Ok(whole)
    };
    run.await.map_err(|e: String| format!("Couldn't update: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::AsyncReadExt;

    // The first test key of RFC 8032, which is public, and "an installer" as `scripts/sign-release.mjs` signs it with
    // that key for version 9.1.0.
    const KEY: &str = include_str!("testing/owner.pub");
    const SIGNATURE: &str = include_str!("testing/installer.sig");
    const INSTALLER: &str = "an installer";

    /// Serves `files` by path on a port of its own, for as long as the test runs.
    async fn serve(files: impl Fn(&str) -> HashMap<String, String>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let files = Arc::new(files(&base));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let files = files.clone();
                tokio::spawn(async move {
                    let mut asked = vec![0; 4096];
                    let n = socket.read(&mut asked).await.unwrap_or(0);
                    let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                    let path = asked.split(' ').nth(1).unwrap_or_default();
                    let answer = match files.get(path) {
                        Some(body) => format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}", body.len()),
                        None => "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".into(),
                    };
                    let _ = socket.write_all(answer.as_bytes()).await;
                });
            }
        });
        base
    }

    fn files(base: &str) -> HashMap<String, String> {
        let file = |version: &str, name: &str| {
            let platform = format!(r#"{{"url":"{base}/{name}","signature":"{}"}}"#, SIGNATURE.trim());
            format!(r#"{{"version":"{version}","notes":"","platforms":{{"test-x86_64":{platform}}}}}"#)
        };
        HashMap::from([
            ("/latest.json".into(), file("9.1.0", "setup.exe")),
            ("/changed.json".into(), file("9.1.0", "changed.exe")),
            ("/renumbered.json".into(), file("9.2.0", "setup.exe")),
            ("/setup.exe".into(), INSTALLER.into()),
            ("/changed.exe".into(), "another installer".into()),
        ])
    }

    #[tokio::test]
    async fn only_what_the_owner_signed_for_that_version_is_kept() {
        let base = serve(files).await;
        let folder = tempfile::tempdir().unwrap();
        let platforms = ["test-x86_64-setup".to_string(), "test-x86_64".to_string()];
        let find = async |name: &str| latest(&format!("{base}/{name}"), "1.0.3", &platforms).await.unwrap().unwrap();
        let to = folder.path().join("file");

        let mut told = Vec::new();
        let release = find("latest.json").await;
        fetch(&release, KEY.trim(), &to, |done| told.push(done)).await.unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), INSTALLER);
        assert_eq!(told.last(), Some(&1.0));

        let changed = fetch(&find("changed.json").await, KEY.trim(), &to, |_| {}).await.unwrap_err();
        assert!(changed.contains("isn't the file"), "{changed}");
        let renumbered = fetch(&find("renumbered.json").await, KEY.trim(), &to, |_| {}).await.unwrap_err();
        assert!(renumbered.contains("another version"), "{renumbered}");
        let stranger = fetch(&release, OWNER_KEY, &to, |_| {}).await.unwrap_err();
        assert!(stranger.contains("isn't the owner's"), "{stranger}");
    }

    #[tokio::test]
    async fn only_a_higher_version_for_this_system_is_found() {
        let base = serve(files).await;
        let address = format!("{base}/latest.json");
        let ours = ["test-x86_64".to_string()];
        assert_eq!(latest(&address, "9.1.0", &ours).await, Ok(None));
        assert_eq!(latest(&address, "10.0.0", &ours).await, Ok(None));
        assert_eq!(latest(&address, "9.0.9", &ours).await.unwrap().unwrap().version, "9.1.0");
        assert!(latest(&address, "1.0.3", &["test-arm".into()]).await.unwrap_err().contains("no file"));
        assert_eq!(latest(&format!("{base}/none"), "1.0.3", &ours).await, Err("GitHub answered 404".into()));
    }

    #[test]
    fn reads_only_plain_versions() {
        assert_eq!(numbers("1.10.2"), Some([1, 10, 2]));
        assert_eq!(numbers("1.1"), None);
        assert_eq!(numbers("1.1.0-beta"), None);
    }

    /// The signatures 1.0.3's release has, made by the tool that made it.
    #[test]
    fn the_released_signatures_are_the_owners() {
        let text = STANDARD.decode(include_str!("testing/released.sig").trim()).unwrap();
        let signature = Signature::decode(std::str::from_utf8(&text).unwrap()).unwrap();
        assert_eq!(signed_version(&signature), Some("1.0.3"));
        assert!(PublicKey::from_base64(OWNER_KEY).unwrap().verify_stream(&signature).is_ok(), "the same key's id");
    }
}
