//! Update check against GitHub Releases and in-place Linux updater.
//!
//! Adapted from Sweet IME's `update.rs`: uses the system `curl` binary (no
//! heavy HTTP stack), verifies the downloaded tarball against `SHA256SUMS`,
//! and invokes the bundled `install.sh --prefix <PREFIX>` from `install.conf`.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use sha2::{Digest, Sha256};
use sweet_keyboard_config::UpdateChannel;

const REPO: &str = "frost-1256/sweet-keyboard";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const MANIFEST: &str = "SHA256SUMS";

/// The release archive asset name for this architecture.
pub fn installer_name() -> String {
    format!("SweetKeyboard-Linux-{}.tar.gz", std::env::consts::ARCH)
}

/// The running version. Debug and pre-release builds can override this with
/// `SWEET_KEYBOARD_UPDATE_CURRENT` to test the update flow.
pub fn current() -> String {
    if (cfg!(debug_assertions) || is_prerelease(env!("CARGO_PKG_VERSION")))
        && let Ok(v) = std::env::var("SWEET_KEYBOARD_UPDATE_CURRENT")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    env!("CARGO_PKG_VERSION").to_string()
}

fn is_prerelease(version: &str) -> bool {
    version.split('+').next().unwrap_or_default().contains('-')
}

/// A published GitHub release.
#[derive(Clone, Debug)]
pub struct Release {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub tag: String,
    pub version: String,
    pub notes: String,
    pub page: String,
    pub installer: Option<Asset>,
}

#[derive(Clone, Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Asset {
    pub url: String,
    pub name: String,
    pub size: u64,
    pub sha256: Option<String>,
}

fn parse_core(v: &str) -> Vec<u64> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next().unwrap_or("");
    core.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Semantic Versioning precedence (`0.1.0-alpha.2` < `0.1.0-alpha.10` < `0.1.0`).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn split(v: &str) -> (Vec<u64>, Option<&str>) {
        let v = v.trim().trim_start_matches('v');
        let v = v.split('+').next().unwrap_or("");
        match v.split_once('-') {
            Some((core, pre)) => (parse_core(core), Some(pre)),
            None => (parse_core(v), None),
        }
    }
    let ((mut x, pa), (mut y, pb)) = (split(a), split(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x.cmp(&y).then_with(|| match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(p), Some(q)) => compare_prerelease(p, q),
    })
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let (mut ia, mut ib) = (a.split('.'), b.split('.'));
    loop {
        let ord = match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(m), Ok(n)) => m.cmp(&n),
                (Ok(_), Err(_)) => Ordering::Less,
                (Err(_), Ok(_)) => Ordering::Greater,
                (Err(_), Err(_)) => x.cmp(y),
            },
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

#[cfg(target_os = "linux")]
fn system_command(name: &str) -> std::process::Command {
    for dir in ["/usr/bin", "/bin"] {
        let path = Path::new(dir).join(name);
        if path.exists() {
            return std::process::Command::new(path);
        }
    }
    std::process::Command::new(name)
}

fn curl() -> std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\Windows".into());
        let mut c = std::process::Command::new(root.join(r"System32\curl.exe"));
        c.creation_flags(0x0800_0000);
        c
    }
    #[cfg(target_os = "linux")]
    {
        system_command("curl")
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        std::process::Command::new("/usr/bin/curl")
    }
}

fn run_curl(c: &mut std::process::Command) -> Result<Vec<u8>, String> {
    let out = c
        .output()
        .map_err(|e| format!("curl を実行できません: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("通信に失敗しました: {}", err.trim()));
    }
    Ok(out.stdout)
}

fn get_https(url: &str) -> Result<Vec<u8>, String> {
    run_curl(curl().args([
        "-q",
        "-fsSL",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "20",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: sweet-keyboard-updater",
        url,
    ]))
}

fn release_from(v: &serde_json::Value) -> Result<Release, String> {
    let tag = v["tag_name"]
        .as_str()
        .ok_or("応答にバージョンがありません")?;
    let name = installer_name();
    let expected_url = format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
    let installer = v["assets"].as_array().into_iter().flatten().find_map(|a| {
        let url = a["browser_download_url"].as_str()?;
        if a["name"].as_str()? != name || url != expected_url {
            return None;
        }
        Some(Asset {
            url: url.to_string(),
            name: name.clone(),
            size: a["size"].as_u64().unwrap_or(0),
            sha256: a["digest"]
                .as_str()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(str::to_ascii_lowercase),
        })
    });
    Ok(Release {
        tag: tag.to_string(),
        version: tag.trim_start_matches('v').to_string(),
        notes: v["body"].as_str().unwrap_or("").trim().to_string(),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        installer,
    })
}

fn parse_release(json: &[u8]) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| format!("応答を読めません: {e}"))?;
    release_from(&v)
}

fn newest_release(json: &[u8], channel: UpdateChannel) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| format!("応答を読めません: {e}"))?;
    let releases: Vec<Release> = v
        .as_array()
        .ok_or("応答にリリースの一覧がありません")?
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter_map(|r| release_from(r).ok())
        .filter(|r| channel.offers(&r.version))
        .collect();
    let newest = |with_installer: bool| {
        releases
            .iter()
            .filter(|r| !with_installer || r.installer.is_some())
            .max_by(|a, b| compare_versions(&a.version, &b.version))
            .cloned()
    };
    newest(true)
        .or_else(|| newest(false))
        .ok_or_else(|| "公開されているリリースがありません".into())
}

pub fn fetch_latest(channel: UpdateChannel) -> Result<Release, String> {
    match channel {
        UpdateChannel::Stable => parse_release(&get_https(&format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))?),
        _ => newest_release(
            &get_https(&format!(
                "https://api.github.com/repos/{REPO}/releases?per_page=30"
            ))?,
            channel,
        ),
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let hash = fields.next()?.to_ascii_lowercase();
            let name = fields.next()?.trim_start_matches('*').to_string();
            (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
                .then_some((name, hash))
        })
        .collect()
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks whether this Linux installation can be updated in-place via `install.sh`.
/// Returns `Ok(prefix)` if managed by the release tarball installer, or `Err(reason)`.
pub fn linux_install_prefix() -> Result<PathBuf, String> {
    if option_env!("SWEET_KEYBOARD_PACKAGE") == Some("nix") {
        return Err("Nix で導入されているため、Nix のコマンドで更新してください。".into());
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("アプリ内アップデートは Linux リリースアーカイブ版でのみ利用できます。".into())
    }
    #[cfg(target_os = "linux")]
    {
        let exe = std::env::current_exe()
            .map_err(|_| "実行ファイルの場所を特定できません。".to_string())?;
        let prefix = exe
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| "インストール先を特定できません。".to_string())?;
        let conf = prefix.join("share/sweet-keyboard/install.conf");
        let text = std::fs::read_to_string(&conf).map_err(|_| {
            "リリースアーカイブ（install.sh）経由の導入ではないため、導入元の方法で更新してください。"
                .to_string()
        })?;
        for line in text.lines() {
            if let Some(val) = line.strip_prefix("PREFIX=") {
                let p = val.trim();
                if !p.is_empty() {
                    return Ok(PathBuf::from(p));
                }
            }
        }
        Ok(prefix.to_path_buf())
    }
}

#[cfg(target_os = "linux")]
fn download_and_install(
    release: &Release,
    downloaded: Arc<AtomicU64>,
    ctx: egui::Context,
) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let prefix = linux_install_prefix()?;
    let asset = release
        .installer
        .as_ref()
        .ok_or("この環境用のアーカイブが見つかりません")?;

    // Fetch SHA256SUMS for integrity verification.
    let sums_url = format!(
        "https://github.com/{REPO}/releases/download/{}/{MANIFEST}",
        release.tag
    );
    let sums_bytes = get_https(&sums_url)?;
    let sums = parse_sha256sums(&String::from_utf8_lossy(&sums_bytes));
    let expected_hash = sums
        .get(&asset.name)
        .cloned()
        .or_else(|| asset.sha256.clone())
        .ok_or_else(|| format!("{MANIFEST} に {} のハッシュがありません", asset.name))?;
    if let Some(api_hash) = &asset.sha256
        && api_hash != &expected_hash
    {
        return Err("リリース API と SHA256SUMS のハッシュが一致しません。".into());
    }

    // Create a private temp directory.
    let tmp = create_temp_dir()?;
    let _cleanup = TempGuard(tmp.clone());
    let archive_path = tmp.join(&asset.name);

    // Stream download via curl stdout so we can track progress.
    let mut child = curl()
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "300",
            "-H",
            "User-Agent: sweet-keyboard-updater",
            &asset.url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ダウンロードを開始できません: {e}"))?;

    let mut out_file = std::fs::File::create(&archive_path)
        .map_err(|e| format!("一時ファイルを作成できません: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("curl の出力を読めません")?;
    let mut buf = [0u8; 32 * 1024];
    let mut total = 0u64;
    loop {
        let n = stdout
            .read(&mut buf)
            .map_err(|e| format!("ダウンロード中に失敗しました: {e}"))?;
        if n == 0 {
            break;
        }
        out_file
            .write_all(&buf[..n])
            .map_err(|e| format!("書き込みに失敗しました: {e}"))?;
        total += n as u64;
        downloaded.store(total, AtomicOrdering::Relaxed);
        ctx.request_repaint();
    }
    drop(out_file);

    let status = child
        .wait()
        .map_err(|e| format!("curl の終了待ちに失敗しました: {e}"))?;
    if !status.success() {
        return Err("アーカイブのダウンロードに失敗しました。".into());
    }

    // Verify SHA-256 before extraction.
    let actual_hash =
        sha256_file(&archive_path).map_err(|e| format!("ハッシュ計算に失敗しました: {e}"))?;
    if actual_hash != expected_hash {
        return Err("ダウンロードしたファイルの SHA-256 検証に失敗しました。".into());
    }

    // Extract archive.
    let extract_dir = tmp.join("extract");
    std::fs::create_dir_all(&extract_dir).map_err(|e| format!("展開先を作成できません: {e}"))?;
    let tar_out = system_command("tar")
        .args([
            "-xzf",
            &archive_path.to_string_lossy(),
            "-C",
            &extract_dir.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("tar を実行できません: {e}"))?;
    if !tar_out.status.success() {
        return Err(format!(
            "アーカイブの展開に失敗しました: {}",
            String::from_utf8_lossy(&tar_out.stderr).trim()
        ));
    }

    let install_sh =
        find_install_script(&extract_dir).ok_or("アーカイブ内に install.sh が見つかりません。")?;

    // Run install.sh (directly if prefix is writable, else via pkexec).
    let writable = is_dir_writable(&prefix.join("bin"));
    let prefix_str = prefix.to_string_lossy().to_string();
    let script_str = install_sh.to_string_lossy().to_string();
    let mut cmd = if writable {
        let mut c = system_command("bash");
        c.args([&script_str, "--prefix", &prefix_str]);
        c
    } else {
        let mut c = system_command("pkexec");
        c.args(["bash", &script_str, "--prefix", &prefix_str]);
        c
    };
    let inst_out = cmd
        .output()
        .map_err(|e| format!("install.sh を実行できません: {e}"))?;
    if !inst_out.status.success() {
        let err = String::from_utf8_lossy(&inst_out.stderr);
        return Err(format!("インストールに失敗しました: {}", err.trim()));
    }

    // Restart running sweet-keyboard daemon if present.
    restart_osk(&prefix);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn download_and_install(
    _release: &Release,
    _downloaded: Arc<AtomicU64>,
    _ctx: egui::Context,
) -> Result<(), String> {
    Err("アプリ内アップデートは Linux 環境でのみ利用できます。".into())
}

#[cfg(target_os = "linux")]
fn create_temp_dir() -> Result<PathBuf, String> {
    let out = system_command("mktemp")
        .args(["-d", "-t", "sweet-keyboard-update.XXXXXX"])
        .output()
        .map_err(|e| format!("一時ディレクトリを作成できません: {e}"))?;
    if !out.status.success() {
        return Err("一時ディレクトリを作成できません。".into());
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

#[cfg(target_os = "linux")]
struct TempGuard(PathBuf);

#[cfg(target_os = "linux")]
impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "linux")]
fn find_install_script(extract_dir: &Path) -> Option<PathBuf> {
    let direct = extract_dir.join("install.sh");
    if direct.is_file() {
        return Some(direct);
    }
    for entry in std::fs::read_dir(extract_dir).ok()?.flatten() {
        let candidate = entry.path().join("install.sh");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".sweet-kb-probe-{}", std::process::id()));
    if std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&probe)
        .is_ok()
    {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}

#[cfg(target_os = "linux")]
fn restart_osk(prefix: &Path) {
    if let Ok(out) = system_command("pidof").arg("sweet-keyboard").output()
        && out.status.success()
    {
        let pids = String::from_utf8_lossy(&out.stdout);
        for pid in pids.split_whitespace() {
            let _ = system_command("kill").arg(pid).status();
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        let _ = std::process::Command::new(prefix.join("bin/sweet-keyboard")).spawn();
    }
}

/// UI state of the in-app updater.
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release),
    Installed,
    Failed(String),
}

enum Msg {
    Checked(UpdateChannel, Result<Release, String>),
    Installed(Result<(), String>),
}

pub struct Updater {
    pub state: State,
    pub channel: UpdateChannel,
    rx: Option<Receiver<Msg>>,
    downloaded: Arc<AtomicU64>,
    total_bytes: u64,
}

impl Updater {
    pub fn new(channel: UpdateChannel) -> Self {
        Self {
            state: State::Idle,
            channel,
            rx: None,
            downloaded: Arc::new(AtomicU64::new(0)),
            total_bytes: 0,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.state, State::Checking | State::Downloading(_))
    }

    pub fn progress(&self) -> Option<f32> {
        if self.total_bytes == 0 {
            return None;
        }
        let got = self.downloaded.load(AtomicOrdering::Relaxed);
        Some((got as f32 / self.total_bytes as f32).clamp(0.0, 1.0))
    }

    pub fn set_channel(&mut self, channel: UpdateChannel, ctx: &egui::Context) {
        if self.channel != channel && !matches!(self.state, State::Downloading(_)) {
            self.channel = channel;
            // Drop any in-flight check from the previous channel and start a fresh one.
            self.rx = None;
            self.state = State::Idle;
            self.check(ctx);
        }
    }

    pub fn check(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        self.state = State::Checking;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let ch = self.channel;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = fetch_latest(ch);
            let _ = tx.send(Msg::Checked(ch, res));
            ctx.request_repaint();
        });
    }

    pub fn install(&mut self, ctx: &egui::Context) {
        let State::Available(rel) = &self.state else {
            return;
        };
        let rel = rel.clone();
        self.total_bytes = rel.installer.as_ref().map(|a| a.size).unwrap_or(0);
        self.downloaded.store(0, AtomicOrdering::Relaxed);
        self.state = State::Downloading(rel.clone());
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let downloaded = Arc::clone(&self.downloaded);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = download_and_install(&rel, downloaded, ctx.clone());
            let _ = tx.send(Msg::Installed(res));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let Ok(msg) = rx.try_recv() else { return };
        self.rx = None;
        match msg {
            Msg::Checked(ch, _) if ch != self.channel => {}
            Msg::Checked(_, Ok(rel)) => {
                if is_newer(&rel.version, &current()) {
                    self.state = State::Available(rel);
                } else {
                    self.state = State::UpToDate;
                }
            }
            Msg::Checked(_, Err(e)) => self.state = State::Failed(e),
            Msg::Installed(Ok(())) => self.state = State::Installed,
            Msg::Installed(Err(e)) => self.state = State::Failed(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.1.0", "0.1.0-beta.2"));
        assert!(is_newer("0.1.0-beta.10", "0.1.0-beta.2"));
        assert!(is_newer("0.1.0-beta.1", "0.1.0-alpha.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-alpha.1", "0.1.0"));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let text = "\
# comment
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  SweetKeyboard-Linux-x86_64.tar.gz
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *SweetKeyboard-Linux-aarch64.tar.gz
";
        let map = parse_sha256sums(text);
        assert_eq!(map.len(), 2);
        assert_eq!(
            map["SweetKeyboard-Linux-x86_64.tar.gz"],
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );
        assert_eq!(
            map["SweetKeyboard-Linux-aarch64.tar.gz"],
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
        );
    }

    #[test]
    fn parses_github_release_json() {
        let arch = std::env::consts::ARCH;
        let name = format!("SweetKeyboard-Linux-{arch}.tar.gz");
        let json = format!(
            r####"{{
                "tag_name": "v0.2.0",
                "body": "### What's New\n- Settings updater",
                "html_url": "https://github.com/{REPO}/releases/tag/v0.2.0",
                "assets": [{{
                    "name": "{name}",
                    "size": 12345,
                    "browser_download_url": "https://github.com/{REPO}/releases/download/v0.2.0/{name}",
                    "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                }}]
            }}"####
        );
        let rel = parse_release(json.as_bytes()).unwrap();
        assert_eq!(rel.tag, "v0.2.0");
        assert_eq!(rel.version, "0.2.0");
        assert!(rel.installer.is_some());
        assert_eq!(rel.installer.unwrap().size, 12345);
    }
}
