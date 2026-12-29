use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const LATEST: &str = "https://api.github.com/repos/mdaffa48/nextshot/releases/latest";
const DOWNLOAD: &str = "https://github.com/mdaffa48/nextshot/releases/download";
const INSTALLER: &str = "nextshot-setup.exe";

#[derive(Clone)]
pub struct Release {
    url: String,
    digest: String,
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let numbers = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(numbers)
}

fn available(data: &Value, current: &str) -> Option<Release> {
    let tag = data["tag_name"].as_str()?;
    if data["draft"] != false
        || data["prerelease"] != false
        || version(tag.strip_prefix('v')?)? <= version(current)?
    {
        return None;
    }
    let url = format!("{DOWNLOAD}/{tag}/{INSTALLER}");
    let asset = data["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == INSTALLER && a["browser_download_url"] == url)?;
    let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Release {
        url,
        digest: digest.to_ascii_lowercase(),
    })
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    let curl = PathBuf::from(env::var_os("SystemRoot")?).join(r"System32\curl.exe");
    let output = Command::new(curl)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--max-time",
            "60",
            "--max-filesize",
            "16777216",
            "--user-agent",
            concat!("nextshot/", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

pub fn checks() -> Receiver<Option<Release>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || loop {
        if let Some(data) = fetch(LATEST).and_then(|bytes| serde_json::from_slice(&bytes).ok()) {
            if sender
                .send(available(&data, env!("CARGO_PKG_VERSION")))
                .is_err()
            {
                break;
            }
        }
        thread::sleep(Duration::from_secs(6 * 60 * 60));
    });
    receiver
}

impl Release {
    pub fn install(&self) -> Option<()> {
        let bytes = fetch(&self.url)?;
        if format!("{:x}", Sha256::digest(&bytes)) != self.digest {
            return None;
        }
        let dir = PathBuf::from(env::var_os("LOCALAPPDATA")?).join(r"nextshot\updates");
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join(INSTALLER);
        let _ = fs::remove_file(&path);
        File::create_new(&path).ok()?.write_all(&bytes).ok()?;
        Command::new(path).args(["/S", "/UPDATE"]).spawn().ok()?;
        Some(())
    }
}
