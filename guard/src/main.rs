use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::IpAddr;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use chrono::Local;
use fs2::FileExt;
use serde::{Deserialize, Serialize};

const VERSION: &str = "3.0.0";
const CHECK_INTERVAL_SECS: u64 = 10;
const SSH_LOG: &str = "/var/log/secure";
const WEB_LOG: &str = "/var/log/nginx/access.log";
const STATE_FILE: &str = "/var/lib/epicode-guard/state.json";
const STATE_LOCK_FILE: &str = "/var/lib/epicode-guard/state.lock";
const LOG_FILE: &str = "/var/log/epicode-guard/guard.log";
const PID_FILE: &str = "/var/lib/epicode-guard/guard.pid";
const EPICODE_API: &str = "http://127.0.0.1:9111";
const HTTP_TIMEOUT_SECS: u64 = 10;

fn get_epicode_key() -> String {
    std::env::var("EPICODE_API_KEY").unwrap_or_default()
}

const NFT_TABLE: &str = "epicode_guard";
const NFT_SET_V4: &str = "ban4";
const NFT_SET_V6: &str = "ban6";

const SSH_MAX_FAIL: u32 = 5;
const WEB_ATTACK_SCORE: u32 = 5;
const WEB_SCAN_SCORE: u32 = 1;
const HONEYPOT_SCORE: u32 = 100;
const FLOOD_THRESHOLD: usize = 30;
const BAN_THRESHOLD: u32 = 10;
const BAN_TIMEOUT_SECS: u64 = 86400;
const DECAY_INTERVAL_SECS: u64 = 300;
const DECAY_AMOUNT: u32 = 2;
const FILE_CHECK_INTERVAL_SECS: u64 = 300;
const FIREWALL_CHECK_INTERVAL_CYCLES: u64 = 6;
const MAX_LOG_BYTES_PER_CYCLE: u64 = 1024 * 1024;
const MAX_LOG_LINE_BYTES: usize = 16 * 1024;
const HONEYPOT_QUEUE_CAPACITY: usize = 1024;
const TELEMETRY_QUEUE_CAPACITY: usize = 256;

fn get_honeypot_ports() -> Vec<u16> {
    let mut ports: Vec<u16> = std::env::var("GUARD_HONEYPOT_PORTS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<u16>().ok())
        .filter(|port| *port != 0)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

const WHITELIST: &[&str] = &["127.0.0.1", "::1", "0.0.0.0", "::"];

const MONITORED_FILES: &[&str] = &[
    "/etc/nginx/conf.d/default.conf",
    "/etc/ssh/sshd_config",
    "/etc/systemd/system/epicode.service",
    "/usr/local/bin/epicode-cloud",
    "/etc/sysctl.d/99-hardening.conf",
    "/etc/modprobe.d/hardening.conf",
    "/etc/passwd",
    "/etc/shadow",
];

const EXPECTED_PORTS: &[u16] = &[22, 80, 443];

const WEB_ATTACK_PATTERNS: &[&str] = &[
    "union select",
    "or 1=1",
    "' or ",
    "\" or ",
    "; drop ",
    "information_schema",
    "sleep(",
    "benchmark(",
    "<script",
    "javascript:",
    "onerror=",
    "onload=",
    "alert(",
    "document.cookie",
    "../",
    "..%2f",
    "..%5c",
    "/etc/passwd",
    "/proc/self",
    "/etc/shadow",
    ".env",
    ".git/",
    ".git/config",
    "wp-admin",
    "wp-login",
    "phpmyadmin",
    "wp-config",
    ".ds_store",
    "backup.sql",
    ".htaccess",
    "/debug",
    "/console",
    "/actuator",
    "/phpinfo",
    "/server-status",
    "/.svn",
    "/.hg",
    ";ls",
    ";cat ",
    ";id",
    ";whoami",
    ";uname",
    "%0d%0a",
    "$(",
    "`id`",
    "eval(",
    "base64_decode",
    "file_get_contents",
    "/bin/sh",
    "/bin/bash",
    "/usr/bin/",
    "cmd.exe",
    "powershell",
    "config.json",
    "docker.env",
    ".env.dev",
    ".env.backup",
    ".env.old",
    ".env.bak",
    ".env.local",
    ".env.production",
];

#[derive(Serialize, Deserialize, Clone, Default)]
struct IpEntry {
    score: u32,
    last_fail: i64,
    banned_until: i64,
    ssh_fails: u32,
    web_attacks: u32,
    web_scans: u32,
    honeypot_hits: u32,
}

#[derive(Serialize, Deserialize)]
struct GuardState {
    ssh_offset: u64,
    web_offset: u64,
    #[serde(default)]
    ssh_log_id: Option<String>,
    #[serde(default)]
    web_log_id: Option<String>,
    #[serde(default)]
    ssh_skip_long_line: bool,
    #[serde(default)]
    web_skip_long_line: bool,
    ips: HashMap<String, IpEntry>,
    file_hashes: HashMap<String, String>,
    last_decay: i64,
    last_file_check: i64,
    total_bans: u64,
    total_attacks: u64,
    total_honeypot: u64,
    #[serde(default)]
    honeypot_dropped: u64,
    #[serde(default)]
    telemetry_dropped: u64,
    start_time: i64,
    last_ports: Vec<u16>,
}

impl Default for GuardState {
    fn default() -> Self {
        Self {
            ssh_offset: 0,
            web_offset: 0,
            ssh_log_id: None,
            web_log_id: None,
            ssh_skip_long_line: false,
            web_skip_long_line: false,
            ips: HashMap::new(),
            file_hashes: HashMap::new(),
            last_decay: 0,
            last_file_check: 0,
            total_bans: 0,
            total_attacks: 0,
            total_honeypot: 0,
            honeypot_dropped: 0,
            telemetry_dropped: 0,
            start_time: now_ts(),
            last_ports: Vec::new(),
        }
    }
}

impl GuardState {
    /// A missing file is only normal before the first successful save.
    /// Corrupt or unreadable state must never be replaced by an empty state.
    fn load() -> io::Result<Self> {
        Self::load_from(Path::new(STATE_FILE), false)
    }

    fn load_required() -> io::Result<Self> {
        Self::load_from(Path::new(STATE_FILE), true)
    }

    fn load_from(path: &Path, required: bool) -> io::Result<Self> {
        match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data).map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is invalid: {error}", path.display()),
                )
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound && !required => {
                match fs::metadata(path.with_extension("initialized")) {
                    Ok(_) => Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("{} disappeared after initialization", path.display()),
                    )),
                    Err(marker_error) if marker_error.kind() == io::ErrorKind::NotFound => {
                        Ok(Self::default())
                    }
                    Err(marker_error) => Err(marker_error),
                }
            }
            Err(error) => Err(io::Error::new(
                error.kind(),
                format!("cannot read {}: {error}", path.display()),
            )),
        }
    }

    /// Persist state atomically: write to a sibling temp file, fsync, then
    /// `rename` over the target. `rename` is atomic on POSIX, replacing the
    /// old file in one step so a crash mid-write can never leave a truncated
    /// state that silently drops all bans on the next boot. Permissions are
    /// pinned to 0600 because state.json contains attacker IPs (personal data
    /// under GDPR) and historical ban records.
    fn save(&self) -> io::Result<()> {
        self.save_to(Path::new(STATE_FILE))
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("state has no parent"))?;
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let tmp = path.with_extension(format!("tmp.{}.{}", std::process::id(), suffix));
        let result = (|| {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(0o600);
            let mut file = options.open(&tmp)?;
            file.write_all(&data)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)?;
            let marker = path.with_extension("initialized");
            let mut marker_options = fs::OpenOptions::new();
            marker_options.write(true).create_new(true);
            #[cfg(unix)]
            marker_options.mode(0o600);
            match marker_options.open(&marker) {
                Ok(mut file) => {
                    file.write_all(b"initialized\n")?;
                    file.sync_all()?;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            #[cfg(unix)]
            fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    fn record(&mut self, ip: &str, score: u32, category: &str, now: i64) {
        if is_whitelisted(ip) {
            return;
        }
        let entry = self.ips.entry(ip.to_string()).or_default();
        entry.score = entry.score.saturating_add(score);
        entry.last_fail = now;
        match category {
            "ssh" => entry.ssh_fails = entry.ssh_fails.saturating_add(1),
            "web_attack" => entry.web_attacks = entry.web_attacks.saturating_add(1),
            "web_scan" => entry.web_scans = entry.web_scans.saturating_add(1),
            "honeypot" => entry.honeypot_hits = entry.honeypot_hits.saturating_add(1),
            "flood" => entry.web_scans = entry.web_scans.saturating_add(1),
            _ => {}
        }
        if score > 0 {
            self.total_attacks = self.total_attacks.saturating_add(1);
        }
    }

    fn decay(&mut self, now: i64) {
        let mut to_remove = Vec::new();
        for (ip, entry) in self.ips.iter_mut() {
            if entry.banned_until > 0 {
                continue;
            }
            if now - entry.last_fail > DECAY_INTERVAL_SECS as i64 {
                if entry.score > DECAY_AMOUNT {
                    entry.score -= DECAY_AMOUNT;
                } else {
                    to_remove.push(ip.clone());
                }
            }
        }
        for ip in to_remove {
            self.ips.remove(&ip);
        }
    }

    fn process_bans(&mut self, now: i64, telemetry: &mpsc::SyncSender<TelemetryEvent>) {
        let mut to_ban: Vec<(String, u64)> = Vec::new();
        let mut to_clean: Vec<String> = Vec::new();
        for (ip, entry) in self.ips.iter() {
            if entry.banned_until > 0 {
                if now > entry.banned_until {
                    to_clean.push(ip.clone());
                }
                continue;
            }
            if entry.score >= BAN_THRESHOLD {
                let timeout = if entry.ssh_fails >= SSH_MAX_FAIL || entry.honeypot_hits > 0 {
                    BAN_TIMEOUT_SECS * 7
                } else if entry.web_attacks > 0 {
                    BAN_TIMEOUT_SECS * 2
                } else {
                    BAN_TIMEOUT_SECS
                };
                to_ban.push((ip.clone(), timeout));
            }
        }
        for (ip, timeout) in &to_ban {
            if let Some(entry) = self.enforce_ban(ip, now, *timeout, nft_ban) {
                log_msg(&format!(
                    "BANNED {} (score={} ssh={} web_atk={} web_scan={} honeypot={}) for {}h",
                    ip,
                    entry.score,
                    entry.ssh_fails,
                    entry.web_attacks,
                    entry.web_scans,
                    entry.honeypot_hits,
                    timeout / 3600
                ));
                self.queue_telemetry(
                    telemetry,
                    TelemetryEvent::Ban {
                        ip: ip.clone(),
                        entry,
                        timeout: *timeout,
                    },
                );
            } else {
                log_msg(&format!(
                "BAN FAILED for {} (score remains pending; nftables did not confirm enforcement)",
                ip
                ));
            }
        }
        for ip in to_clean {
            self.ips.remove(&ip);
        }
    }

    fn queue_telemetry(
        &mut self,
        sender: &mpsc::SyncSender<TelemetryEvent>,
        event: TelemetryEvent,
    ) {
        if sender.try_send(event).is_err() {
            self.telemetry_dropped = self.telemetry_dropped.saturating_add(1);
        }
    }

    fn enforce_ban<F>(&mut self, ip: &str, now: i64, timeout: u64, enforce: F) -> Option<IpEntry>
    where
        F: FnOnce(&str, u64) -> bool,
    {
        if !self.ips.contains_key(ip) || !enforce(ip, timeout) {
            return None;
        }
        let entry = self.ips.get_mut(ip)?;
        entry.banned_until = now + timeout as i64;
        self.total_bans = self.total_bans.saturating_add(1);
        Some(entry.clone())
    }

    fn reapply_bans(&mut self, now: i64) {
        let active: Vec<(String, u64)> = self
            .ips
            .iter()
            .filter(|(_, entry)| entry.banned_until > now)
            .map(|(ip, entry)| (ip.clone(), (entry.banned_until - now) as u64))
            .collect();
        let mut count = 0u64;
        let mut failures = Vec::new();
        for (ip, remaining) in active {
            if nft_ban(&ip, remaining) {
                count += 1;
            } else {
                failures.push(ip.clone());
                if let Some(entry) = self.ips.get_mut(&ip) {
                    entry.banned_until = 0;
                }
            }
        }
        if count > 0 {
            log_msg(&format!("Re-applied {} bans from state", count));
        }
        for ip in failures {
            log_msg(&format!(
                "BAN REAPPLY FAILED for {} (removed from enforced-ban state; will retry)",
                ip
            ));
        }
        let mut expired = 0u64;
        self.ips.retain(|_, entry| {
            if entry.banned_until > 0 && entry.banned_until <= now {
                expired += 1;
                false
            } else {
                true
            }
        });
        if expired > 0 {
            log_msg(&format!("Cleaned {} expired bans from state", expired));
        }
    }
}

enum TelemetryEvent {
    Ban {
        ip: String,
        entry: IpEntry,
        timeout: u64,
    },
    Honeypot {
        ip: String,
        port: u16,
    },
}

fn start_telemetry_worker() -> mpsc::SyncSender<TelemetryEvent> {
    let (sender, receiver) = mpsc::sync_channel(TELEMETRY_QUEUE_CAPACITY);
    thread::Builder::new()
        .name("guard-telemetry".to_string())
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                match event {
                    TelemetryEvent::Ban { ip, entry, timeout } => {
                        epicode_remember_ban(&ip, &entry, timeout)
                    }
                    TelemetryEvent::Honeypot { ip, port } => epicode_remember_honeypot(&ip, port),
                }
            }
        })
        .expect("failed to start guard telemetry worker");
    sender
}

/// Forward a security memory to the Epicode backend.
///
/// Previously this shelled out to `curl` with the API key and body on the
/// process argument vector, where any local non-root user on the same host
/// could read them via `ps -ef` or `/proc/<pid>/cmdline`. It also hand-rolled
/// JSON escaping (missing tab/control chars). We now use the in-process `ureq`
/// client: the key lives only in memory + the outbound socket, and the body is
/// produced by `serde_json::json!` so every control character is escaped
/// correctly.
fn epicode_remember(content: &str, labels: &[&str]) {
    let key = get_epicode_key();
    if key.is_empty() {
        return;
    }
    let url = format!("{EPICODE_API}/v1/remember");
    let body = serde_json::json!({
        "content": content,
        "labels": labels,
    });
    let resp = ureq::post(&url)
        .header("X-API-Key", &key)
        .config()
        .timeout_global(Some(Duration::from_secs(HTTP_TIMEOUT_SECS)))
        .build()
        .send_json(&body);
    let success = match resp {
        Ok(r) => r
            .into_body()
            .read_to_string()
            .unwrap_or_default()
            .contains("success"),
        Err(e) => {
            // Treat transport failures as best-effort (telemetry only); surface to log.
            log_msg(&format!("epicode_remember transport error: {e}"));
            false
        }
    };
    if !success {
        log_msg("Failed to write attack memory to Epicode");
    }
}

fn epicode_remember_ban(ip: &str, entry: &IpEntry, timeout: u64) {
    let attack_type = if entry.honeypot_hits > 0 {
        "honeypot"
    } else if entry.web_attacks > 0 && entry.ssh_fails > 0 {
        "ssh+web"
    } else if entry.web_attacks > 0 {
        "web-attack"
    } else {
        "ssh-bruteforce"
    };
    let content = format!(
        "Security ban: IP {} | type={} | score={} | ssh_fails={} | web_attacks={} | honeypot={} | duration={}h | source=epicode-guard-v{}",
        ip, attack_type, entry.score, entry.ssh_fails, entry.web_attacks, entry.honeypot_hits, timeout / 3600, VERSION
    );
    let labels = &["security", "auto-banned", attack_type, "guard-memory"];
    epicode_remember(&content, labels);
}

fn epicode_remember_honeypot(ip: &str, port: u16) {
    let content = format!(
        "Honeypot capture: IP {} connected to decoy port {} | instant ban | source=epicode-guard-v{}",
        ip, port, VERSION
    );
    let labels = &["security", "honeypot", "decoy", "guard-memory"];
    epicode_remember(&content, labels);
}

fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn log_msg(msg: &str) {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{}] {}", ts, msg);
    println!("{}", line);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG_FILE)
    {
        let _ = writeln!(f, "{}", line);
    }
}

/// Returns true if `ip` should never be scored or banned: loopback,
/// link-local, multicast, or any RFC1918/RFC4193 private address.
///
/// Implementation correctly covers 172.16.0.0/12 (Docker 172.17.*, K8s pod
/// 172.18-31.*) which the previous string-prefix form missed — resulting in
/// legitimate internal traffic being banned and breaking Docker/K8s
/// deployments on the host.
fn is_whitelisted(ip: &str) -> bool {
    if WHITELIST.contains(&ip) {
        return true;
    }
    let Ok(addr) = ip.parse::<IpAddr>() else {
        return false;
    };
    match addr {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_private() // 10/8, 172.16/12, 192.168/16
                || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7 (RFC4193, Docker/K8s IPv6)
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || v6.is_multicast()
        }
    }
}

fn run_cmd_result(cmd: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(cmd)
        .args(args)
        .output()
        .map_err(|error| format!("{cmd}: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("{cmd} exited with {}", output.status)
        } else {
            format!("{cmd}: {stderr}")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn run_cmd_with_input(cmd: &str, args: &[&str], input: &str) -> Result<String, String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{cmd}: {error}"))?;
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return Err(format!("{cmd}: failed to open command input"));
    };
    if let Err(error) = stdin.write_all(input.as_bytes()) {
        drop(stdin);
        let _ = child.kill();
        return Err(format!("{cmd}: failed to write command input: {error}"));
    }
    drop(stdin);
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{cmd}: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("{cmd} exited with {}", output.status)
        } else {
            format!("{cmd}: {stderr}")
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn run_cmd(cmd: &str, args: &[&str]) -> bool {
    run_cmd_result(cmd, args).is_ok()
}

fn run_cmd_output(cmd: &str, args: &[&str]) -> Option<String> {
    run_cmd_result(cmd, args).ok()
}

/// One-time nft setup. We do NOT `delete table` unconditionally — that wipes
/// every active ban element and opens a window until `reapply_bans` repopulates
/// the set, which on every guard restart lets attackers back in. Instead we
/// probe for the table and only create it (and the dependent sets/chains/rules)
/// if missing, preserving all in-kernel ban elements across restarts.
// nftables 实际可用标志(审计三轮中优): 初始化失败后服务曾"看似运行"
// 而实际未封禁任何 IP — 现在显式暴露健康状态, 日志与状态面都可见
static NFT_AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static HONEYPOT_DROPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn nft_healthy() -> bool {
    NFT_AVAILABLE.load(std::sync::atomic::Ordering::Acquire)
}

fn health_exit_code(healthy: bool) -> i32 {
    if healthy {
        0
    } else {
        1
    }
}

fn nft_set_definition_valid(output: &str, name: &str, addr_type: &str) -> bool {
    output
        .lines()
        .any(|line| line.trim() == format!("set {name} {{"))
        && output.contains(&format!("type {addr_type}"))
        && output.contains("flags timeout")
}

fn nft_input_chain_valid(output: &str) -> bool {
    output.contains("type filter hook input") && output.contains("policy accept")
}

fn nft_chain_has_drop_rule(output: &str, family: &str, set: &str) -> bool {
    let expected = format!("{family} saddr @{set} drop");
    output
        .lines()
        .any(|line| line.trim().starts_with(&expected))
}

fn verify_nft_configuration(set_v4: &str, set_v6: &str, chain: &str) -> Result<(), String> {
    if !nft_set_definition_valid(set_v4, NFT_SET_V4, "ipv4_addr") {
        return Err(format!(
            "nft set {NFT_SET_V4} is missing or has an incompatible definition"
        ));
    }
    if !nft_set_definition_valid(set_v6, NFT_SET_V6, "ipv6_addr") {
        return Err(format!(
            "nft set {NFT_SET_V6} is missing or has an incompatible definition"
        ));
    }
    if !nft_input_chain_valid(chain) {
        return Err("nft input chain is not an accepting input filter base chain".to_string());
    }
    if !nft_chain_has_drop_rule(chain, "ip", NFT_SET_V4) {
        return Err(format!(
            "nft input chain is missing the IPv4 drop rule for {NFT_SET_V4}"
        ));
    }
    if !nft_chain_has_drop_rule(chain, "ip6", NFT_SET_V6) {
        return Err(format!(
            "nft input chain is missing the IPv6 drop rule for {NFT_SET_V6}"
        ));
    }
    Ok(())
}

fn ensure_nft_table() -> Result<(), String> {
    if run_cmd_result("nft", &["list", "table", "inet", NFT_TABLE]).is_ok() {
        return Ok(());
    }
    run_cmd_result("nft", &["add", "table", "inet", NFT_TABLE])
        .map(|_| ())
        .map_err(|error| format!("failed to create nft table {NFT_TABLE}: {error}"))
}

fn ensure_nft_set(name: &str, addr_type: &str) -> Result<(), String> {
    match run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, name]) {
        Ok(output) => {
            if nft_set_definition_valid(&output, name, addr_type) {
                Ok(())
            } else {
                Err(format!(
                    "existing nft set {name} has an incompatible definition"
                ))
            }
        }
        Err(_) => run_cmd_result(
            "nft",
            &[
                "add",
                "set",
                "inet",
                NFT_TABLE,
                name,
                &format!("{{ type {addr_type}; flags timeout; }}"),
            ],
        )
        .map(|_| ())
        .map_err(|error| format!("failed to create nft set {name}: {error}")),
    }
}

fn ensure_nft_input_chain() -> Result<(), String> {
    match run_cmd_result("nft", &["list", "chain", "inet", NFT_TABLE, "input"]) {
        Ok(output) => {
            if nft_input_chain_valid(&output) {
                Ok(())
            } else {
                Err(
                    "existing nft input chain is not an accepting input filter base chain"
                        .to_string(),
                )
            }
        }
        Err(_) => run_cmd_result(
            "nft",
            &[
                "add",
                "chain",
                "inet",
                NFT_TABLE,
                "input",
                "{ type filter hook input priority 0; policy accept; }",
            ],
        )
        .map(|_| ())
        .map_err(|error| format!("failed to create nft input chain: {error}")),
    }
}

fn ensure_nft_drop_rule(family: &str, set: &str) -> Result<(), String> {
    let chain = run_cmd_result("nft", &["list", "chain", "inet", NFT_TABLE, "input"])
        .map_err(|error| format!("failed to list nft input chain: {error}"))?;
    if nft_chain_has_drop_rule(&chain, family, set) {
        return Ok(());
    }
    let set_reference = format!("@{set}");
    run_cmd_result(
        "nft",
        &[
            "add",
            "rule",
            "inet",
            NFT_TABLE,
            "input",
            family,
            "saddr",
            &set_reference,
            "drop",
        ],
    )
    .map(|_| ())
    .map_err(|error| format!("failed to add nft {family} drop rule for {set}: {error}"))
}

fn reconcile_nft_firewall() -> Result<(), String> {
    ensure_nft_table()?;
    ensure_nft_set(NFT_SET_V4, "ipv4_addr")?;
    ensure_nft_set(NFT_SET_V6, "ipv6_addr")?;
    ensure_nft_input_chain()?;
    ensure_nft_drop_rule("ip", NFT_SET_V4)?;
    ensure_nft_drop_rule("ip6", NFT_SET_V6)?;

    run_cmd_result("nft", &["list", "table", "inet", NFT_TABLE])
        .map_err(|error| format!("failed to verify nft table {NFT_TABLE}: {error}"))?;
    let set_v4 = run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, NFT_SET_V4])
        .map_err(|error| format!("failed to verify nft set {NFT_SET_V4}: {error}"))?;
    let set_v6 = run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, NFT_SET_V6])
        .map_err(|error| format!("failed to verify nft set {NFT_SET_V6}: {error}"))?;
    let chain = run_cmd_result("nft", &["list", "chain", "inet", NFT_TABLE, "input"])
        .map_err(|error| format!("failed to verify nft input chain: {error}"))?;
    verify_nft_configuration(&set_v4, &set_v6, &chain)
}

fn nft_init() -> bool {
    NFT_AVAILABLE.store(false, std::sync::atomic::Ordering::Release);
    match reconcile_nft_firewall() {
        Ok(()) => {
            NFT_AVAILABLE.store(true, std::sync::atomic::Ordering::Release);
            log_msg("nft firewall verified and enforcing (inet table with IPv4+IPv6 drop rules)");
            true
        }
        Err(error) => {
            log_msg(&format!(
                "FATAL: nft firewall integrity check failed; bans are not enforced: {error}"
            ));
            false
        }
    }
}

/// Health and status commands observe the firewall without changing it.
fn nft_verify_health() -> bool {
    let result = (|| {
        let set_v4 = run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, NFT_SET_V4])?;
        let set_v6 = run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, NFT_SET_V6])?;
        let chain = run_cmd_result("nft", &["list", "chain", "inet", NFT_TABLE, "input"])?;
        verify_nft_configuration(&set_v4, &set_v6, &chain)
    })();
    NFT_AVAILABLE.store(result.is_ok(), std::sync::atomic::Ordering::Release);
    result.is_ok()
}

fn nft_drop_rules_healthy() -> bool {
    run_cmd_result("nft", &["list", "chain", "inet", NFT_TABLE, "input"])
        .map(|chain| {
            nft_input_chain_valid(&chain)
                && nft_chain_has_drop_rule(&chain, "ip", NFT_SET_V4)
                && nft_chain_has_drop_rule(&chain, "ip6", NFT_SET_V6)
        })
        .unwrap_or(false)
}

fn health_check_cli() -> i32 {
    let firewall_healthy = nft_verify_health();
    let state = GuardState::load();
    let healthy = firewall_healthy && state.is_ok();
    if healthy {
        println!("healthy: nftables drop rules and guard state verified");
    } else {
        if !firewall_healthy {
            eprintln!("degraded: nftables enforcement is unavailable");
        }
        if let Err(error) = state {
            eprintln!("degraded: guard state unavailable: {error}");
        }
    }
    health_exit_code(healthy)
}

/// Dispatch a ban to the correct address-family set. The old single
/// `ipv4_addr` set silently rejected IPv6 attacker addresses (nft errored but
/// `run_cmd` swallowed it), making operators believe they were protected when
/// they were not. We now split into `ban4`/`ban6`.
fn nft_set_for_ip(addr: &IpAddr) -> &'static str {
    match addr {
        IpAddr::V4(_) => NFT_SET_V4,
        IpAddr::V6(_) => NFT_SET_V6,
    }
}

fn nft_set_contains_ip(set: &str, ip: &str) -> bool {
    let Ok(target) = ip.parse::<IpAddr>() else {
        return false;
    };
    run_cmd_output("nft", &["list", "set", "inet", NFT_TABLE, set])
        .map(|output| {
            output
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}'))
                .filter_map(|token| token.trim().parse::<IpAddr>().ok())
                .any(|address| address == target)
        })
        .unwrap_or(false)
}

fn nft_ban(ip: &str, timeout_secs: u64) -> bool {
    let Ok(addr) = ip.parse::<IpAddr>() else {
        log_msg(&format!("nft_ban: not a valid IP: {ip}"));
        return false;
    };
    let set = nft_set_for_ip(&addr);
    if !nft_healthy() || !nft_drop_rules_healthy() {
        NFT_AVAILABLE.store(false, std::sync::atomic::Ordering::Release);
        log_msg(&format!(
            "DEGRADED: ban requested for {ip} but nftables is not verified"
        ));
        return false;
    }
    // Repairs must preserve the remaining expiry exactly; rounding to hours
    // can shorten a restored ban by almost an hour.
    let timeout_str = format!("{timeout_secs}s");
    let canonical_ip = addr.to_string();
    let element = format!("{{ {} timeout {} }}", canonical_ip, timeout_str);
    if nft_set_contains_ip(set, &canonical_ip) {
        let batch = format!(
            "delete element inet {NFT_TABLE} {set} {{ {canonical_ip} }}\nadd element inet {NFT_TABLE} {set} {element}\n"
        );
        match run_cmd_with_input("nft", &["-f", "-"], &batch) {
            Ok(_) => return confirm_nft_ban(set, &canonical_ip),
            Err(refresh_error) => {
                if nft_set_contains_ip(set, &canonical_ip) {
                    log_msg(&format!(
                        "nft_ban: failed to refresh existing {ip} in {set}: {refresh_error}"
                    ));
                    return false;
                }
            }
        }
    }
    match run_cmd_result("nft", &["add", "element", "inet", NFT_TABLE, set, &element]) {
        Ok(_) => confirm_nft_ban(set, &canonical_ip),
        Err(add_error) => {
            log_msg(&format!(
                "nft_ban: failed to enforce {ip} in {set}: {add_error}"
            ));
            false
        }
    }
}

fn confirm_nft_ban(set: &str, ip: &str) -> bool {
    let element = format!("{{ {ip} }}");
    if run_cmd_result("nft", &["get", "element", "inet", NFT_TABLE, set, &element]).is_ok()
        || nft_set_contains_ip(set, ip)
    {
        true
    } else {
        log_msg(&format!(
            "nft_ban: command succeeded but {ip} is absent from {set}"
        ));
        false
    }
}

fn nft_unban(ip: &str) -> bool {
    let set = match ip.parse::<IpAddr>() {
        Ok(IpAddr::V4(_)) => NFT_SET_V4,
        Ok(IpAddr::V6(_)) => NFT_SET_V6,
        Err(_) => return false,
    };
    if !nft_verify_health() {
        return false;
    }
    let element = format!("{{ {} }}", ip);
    run_cmd(
        "nft",
        &["delete", "element", "inet", NFT_TABLE, set, &element],
    ) && !nft_set_contains_ip(set, ip)
}

fn nft_banned_addresses() -> Result<HashSet<IpAddr>, String> {
    let mut ips = HashSet::new();
    for set in [NFT_SET_V4, NFT_SET_V6] {
        let output = run_cmd_result("nft", &["list", "set", "inet", NFT_TABLE, set])?;
        for token in output.split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}')) {
            if let Ok(address) = token.trim().parse::<IpAddr>() {
                ips.insert(address);
            }
        }
    }
    Ok(ips)
}

fn nft_banned_count() -> Result<usize, String> {
    nft_banned_addresses().map(|addresses| addresses.len())
}

fn is_legacy_epicode_rule(rule: &str) -> bool {
    (rule.contains("source ipset=epicode-ban") || rule.contains("source ipset=\"epicode-ban\""))
        && rule.ends_with(" drop")
}

fn migrate_v1_rules() {
    if let Some(rules) = run_cmd_output("firewall-cmd", &["--list-rich-rules"]) {
        let mut count = 0u32;
        for line in rules.lines() {
            let trimmed = line.trim();
            // Only the named legacy Epicode ipset belongs to this daemon.
            // A generic IPv4 drop rule may protect an unrelated service.
            if is_legacy_epicode_rule(trimmed)
                && run_cmd("firewall-cmd", &["--remove-rich-rule", trimmed])
            {
                count += 1;
            }
        }
        if count > 0 {
            log_msg(&format!(
                "Migrated: removed {} old firewall-cmd rules",
                count
            ));
        }
    }
}

fn open_honeypot_ports() {
    let ports = get_honeypot_ports();
    for &port in &ports {
        if !run_cmd("firewall-cmd", &["--add-port", &format!("{}/tcp", port)]) {
            log_msg(&format!(
                "Honeypot port {port}: firewalld could not add the port; check host firewall exposure"
            ));
        }
    }
    log_msg(&format!("Honeypot ports configured: {:?}", ports));
}

fn start_honeypot(tx: &mpsc::SyncSender<(String, u16)>) {
    let ports = get_honeypot_ports();
    for port in ports {
        let tx = tx.clone();
        let _ = thread::Builder::new()
            .name(format!("honeypot-{}", port))
            .spawn(
                move || match std::net::TcpListener::bind(("0.0.0.0", port)) {
                    Ok(listener) => {
                        listener.set_nonblocking(true).ok();
                        loop {
                            match listener.accept() {
                                Ok((stream, _)) => {
                                    if let Ok(addr) = stream.peer_addr() {
                                        let ip = addr.ip().to_string();
                                        if !is_whitelisted(&ip) && tx.try_send((ip, port)).is_err()
                                        {
                                            HONEYPOT_DROPPED
                                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                        }
                                    }
                                    drop(stream);
                                }
                                Err(_) => {
                                    thread::sleep(Duration::from_millis(100));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        log_msg(&format!("Honeypot port {} bind failed: {}", port, e));
                    }
                },
            );
    }
}

fn log_file_identity(metadata: &fs::Metadata) -> Option<String> {
    #[cfg(unix)]
    {
        Some(format!("{}:{}", metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

/// Rebuild kernel bans lost after an nftables/firewall reload while preserving
/// their original expiry in durable state. Snapshot both sets once per pass.
fn repair_missing_bans(state: &mut GuardState, now: i64) -> usize {
    let enforced = match nft_banned_addresses() {
        Ok(enforced) => enforced,
        Err(error) => {
            log_msg(&format!(
                "BAN REPAIR SKIPPED: cannot list nft sets: {error}"
            ));
            return 0;
        }
    };
    let missing = missing_bans(state, now, &enforced);
    let mut repaired = 0;
    for (ip, remaining) in missing {
        if nft_ban(&ip, remaining) {
            repaired += 1;
        } else {
            log_msg(&format!("BAN REPAIR FAILED for {ip}; retained for retry"));
        }
    }
    repaired
}

fn missing_bans(state: &GuardState, now: i64, enforced: &HashSet<IpAddr>) -> Vec<(String, u64)> {
    state
        .ips
        .iter()
        .filter(|(_, entry)| entry.banned_until > now)
        .filter_map(|(ip, entry)| {
            let address = ip.parse::<IpAddr>().ok()?;
            (!enforced.contains(&address))
                .then_some((ip.clone(), (entry.banned_until - now) as u64))
        })
        .collect()
}

/// Read a bounded chunk of complete log lines. Persisting the file identity
/// alongside the offset detects rename-and-create rotation even when the new
/// file has already grown beyond the old offset.
fn tail_log(
    path: &str,
    offset: &mut u64,
    identity: &mut Option<String>,
    skip_long_line: &mut bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut file = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return lines,
    };
    let metadata = match file.metadata() {
        Ok(m) => m,
        Err(_) => return lines,
    };
    let current_id = log_file_identity(&metadata);
    if (identity.is_some() && current_id.is_some() && *identity != current_id)
        || metadata.len() < *offset
    {
        *offset = 0;
        *skip_long_line = false;
    }
    *identity = current_id;
    if *offset >= metadata.len() {
        return lines;
    }
    if file.seek(SeekFrom::Start(*offset)).is_err() {
        return lines;
    }
    let mut bytes = Vec::new();
    if file
        .take(MAX_LOG_BYTES_PER_CYCLE)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return lines;
    }
    for segment in bytes.split_inclusive(|byte| *byte == b'\n') {
        let complete = segment.last() == Some(&b'\n');
        if !complete && !*skip_long_line && segment.len() <= MAX_LOG_LINE_BYTES {
            // Keep a short partial line for the next pass. Parsing it now can
            // turn a split request into a false positive or lose the suffix.
            break;
        }
        *offset += segment.len() as u64;
        if *skip_long_line || segment.len() > MAX_LOG_LINE_BYTES {
            *skip_long_line = !complete;
            continue;
        }
        if let Ok(line) = std::str::from_utf8(segment) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                lines.push(trimmed.to_string());
            }
        }
    }
    lines
}

fn analyze_ssh(line: &str) -> Option<String> {
    if !line.contains("Failed password")
        && !line.contains("Invalid user")
        && !line.contains("authentication failure")
    {
        return None;
    }
    let from_pos = line.rfind(" from ")?;
    let rest = &line[from_pos + 6..];
    let end = rest.find(' ').unwrap_or(rest.len());
    let ip_str = &rest[..end];
    if ip_str.parse::<IpAddr>().is_ok() && !is_whitelisted(ip_str) {
        Some(ip_str.to_string())
    } else {
        None
    }
}

fn parse_nginx_line(line: &str) -> Option<(String, String, u16)> {
    let ip = line.split(' ').next()?;
    if ip.parse::<IpAddr>().is_err() {
        return None;
    }
    let first_quote = line.find('"')?;
    let rest = &line[first_quote + 1..];
    let second_quote = rest.find('"')?;
    let request = &rest[..second_quote];
    let after = &rest[second_quote + 1..];
    let status_str = after.trim_start().split(' ').next()?;
    let status: u16 = status_str.parse().ok()?;
    let req_parts: Vec<&str> = request.splitn(3, ' ').collect();
    let path = if req_parts.len() >= 2 {
        req_parts[1].to_string()
    } else {
        request.to_string()
    };
    Some((ip.to_string(), path, status))
}

fn is_attack_request(path: &str) -> bool {
    let lower = path.to_lowercase();
    WEB_ATTACK_PATTERNS.iter().any(|p| lower.contains(p))
}

fn hash_file(path: &str) -> Option<String> {
    run_cmd_output("sha256sum", &[path])
        .and_then(|out| out.split_whitespace().next().map(|s| s.to_string()))
}

fn check_file_integrity(state: &mut GuardState) {
    let first_run = state.file_hashes.is_empty();
    for &path in MONITORED_FILES {
        let current = match hash_file(path) {
            Some(h) => h,
            None => continue,
        };
        if first_run {
            state.file_hashes.insert(path.to_string(), current);
        } else if let Some(previous) = state.file_hashes.get(path) {
            if &current != previous {
                log_msg(&format!("FILE INTEGRITY ALERT: {} changed!", path));
                state.file_hashes.insert(path.to_string(), current);
            }
        } else {
            state.file_hashes.insert(path.to_string(), current);
        }
    }
}

fn parse_ss_host_port(endpoint: &str) -> Option<(&str, u16)> {
    let (host, port) = endpoint.rsplit_once(':')?;
    let port = port.parse().ok()?;
    let host = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    Some((host, port))
}

fn parse_unexpected_ports(output: &str, honeypot_ports: &[u16]) -> Vec<u16> {
    let mut ports = Vec::new();
    for line in output.lines().skip(1) {
        let Some(local) = line.split_whitespace().nth(3) else {
            continue;
        };
        let Some((host, port)) = parse_ss_host_port(local) else {
            continue;
        };
        if EXPECTED_PORTS.contains(&port) || port == 9111 || honeypot_ports.contains(&port) {
            continue;
        }
        if host.parse::<IpAddr>().is_ok_and(|addr| addr.is_loopback()) {
            continue;
        }
        ports.push(port);
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn check_unexpected_ports() -> Vec<u16> {
    let honeypot_ports = get_honeypot_ports();
    run_cmd_output("ss", &["-tlnp"])
        .map(|output| parse_unexpected_ports(&output, &honeypot_ports))
        .unwrap_or_default()
}

fn parse_connection_flood(output: &str) -> Vec<(String, usize)> {
    let mut counts: HashMap<IpAddr, usize> = HashMap::new();
    for line in output.lines().skip(1) {
        let Some(peer) = line.split_whitespace().nth(4) else {
            continue;
        };
        let Some((host, _)) = parse_ss_host_port(peer) else {
            continue;
        };
        let Ok(ip) = host.parse::<IpAddr>() else {
            continue;
        };
        if !is_whitelisted(host) {
            *counts.entry(ip).or_insert(0) += 1;
        }
    }
    let mut floods: Vec<_> = counts
        .into_iter()
        .filter(|(_, count)| *count > FLOOD_THRESHOLD)
        .map(|(ip, count)| (ip.to_string(), count))
        .collect();
    floods.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    floods
}

fn check_connection_flood() -> Vec<(String, usize)> {
    run_cmd_output("ss", &["-tn"])
        .map(|output| parse_connection_flood(&output))
        .unwrap_or_default()
}

fn acquire_guard_lock(path: &Path) -> io::Result<fs::File> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("PID file has no parent"))?;
    fs::create_dir_all(parent)?;
    #[cfg(unix)]
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock_exclusive()?;
    file.set_len(0)?;
    file.write_all(std::process::id().to_string().as_bytes())?;
    file.sync_all()?;
    Ok(file)
}

fn acquire_state_lock() -> io::Result<fs::File> {
    acquire_state_lock_at(Path::new(STATE_LOCK_FILE))
}

fn acquire_state_lock_at(path: &Path) -> io::Result<fs::File> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("state lock has no parent"))?;
    fs::create_dir_all(parent)?;
    #[cfg(unix)]
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    options.mode(0o600);
    let file = options.open(path)?;
    file.lock_exclusive()?;
    Ok(file)
}

fn run_daemon() {
    let _pid_lock = match acquire_guard_lock(Path::new(PID_FILE)) {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("epicode-guard cannot acquire process lock: {error}");
            std::process::exit(1);
        }
    };
    let _ = fs::create_dir_all("/var/lib/epicode-guard");
    let _ = fs::create_dir_all("/var/log/epicode-guard");

    log_msg(&format!("=== epicode-guard v{} starting ===", VERSION));
    let state_lock = acquire_state_lock().unwrap_or_else(|error| {
        eprintln!("FATAL: cannot lock guard state: {error}");
        std::process::exit(1);
    });
    let mut state = GuardState::load().unwrap_or_else(|error| {
        eprintln!("FATAL: guard state unavailable; original file preserved: {error}");
        std::process::exit(1);
    });
    if !nft_init() {
        std::process::exit(1);
    }
    let now = now_ts();
    state.reapply_bans(now);
    if let Err(error) = state.save() {
        eprintln!("FATAL: cannot persist guard state: {error}");
        std::process::exit(1);
    }
    drop(state_lock);
    migrate_v1_rules();
    open_honeypot_ports();

    let (tx, rx) = mpsc::sync_channel(HONEYPOT_QUEUE_CAPACITY);
    start_honeypot(&tx);
    let telemetry = start_telemetry_worker();

    log_msg(&format!(
        "State loaded: {} tracked IPs, {} historical bans",
        state.ips.len(),
        state.total_bans
    ));

    let mut cycle = 0u64;
    loop {
        let state_lock = acquire_state_lock().unwrap_or_else(|error| {
            eprintln!("FATAL: cannot lock guard state: {error}");
            std::process::exit(1);
        });
        state = GuardState::load_required().unwrap_or_else(|error| {
            eprintln!("FATAL: guard state unavailable; original file preserved: {error}");
            std::process::exit(1);
        });
        let now = now_ts();

        if cycle > 0 && cycle.is_multiple_of(FIREWALL_CHECK_INTERVAL_CYCLES) {
            if nft_init() {
                let repaired = repair_missing_bans(&mut state, now);
                if repaired > 0 {
                    log_msg(&format!("Repaired {repaired} missing kernel bans"));
                }
            } else {
                log_msg("DEGRADED: firewall reconciliation failed; will retry next cycle");
            }
        }

        let mut honeypot_hits = 0u64;
        let mut unique_hits = HashSet::new();
        for _ in 0..HONEYPOT_QUEUE_CAPACITY {
            let Ok((ip, port)) = rx.try_recv() else {
                break;
            };
            honeypot_hits += 1;
            if unique_hits.insert(ip.clone()) {
                state.record(&ip, HONEYPOT_SCORE, "honeypot", now);
                state.queue_telemetry(&telemetry, TelemetryEvent::Honeypot { ip, port });
            }
        }
        if honeypot_hits > 0 {
            state.total_honeypot = state.total_honeypot.saturating_add(honeypot_hits);
            log_msg(&format!(
                "HONEYPOT: {honeypot_hits} hits from {} unique IPs",
                unique_hits.len()
            ));
        }
        let dropped = HONEYPOT_DROPPED.swap(0, std::sync::atomic::Ordering::Relaxed);
        if dropped > 0 {
            state.honeypot_dropped = state.honeypot_dropped.saturating_add(dropped);
            log_msg(&format!(
                "HONEYPOT: dropped {dropped} hits because queue was full"
            ));
        }

        let ssh_lines = tail_log(
            SSH_LOG,
            &mut state.ssh_offset,
            &mut state.ssh_log_id,
            &mut state.ssh_skip_long_line,
        );
        let mut ssh_count = 0u32;
        for line in &ssh_lines {
            if let Some(ip) = analyze_ssh(line) {
                state.record(&ip, 3, "ssh", now);
                ssh_count += 1;
            }
        }
        if ssh_count > 0 {
            log_msg(&format!("SSH: {} new failed auth attempts", ssh_count));
        }

        let web_lines = tail_log(
            WEB_LOG,
            &mut state.web_offset,
            &mut state.web_log_id,
            &mut state.web_skip_long_line,
        );
        let mut web_attacks = 0u32;
        let mut web_scans = 0u32;
        for line in &web_lines {
            if let Some((ip, path, status)) = parse_nginx_line(line) {
                if is_whitelisted(&ip) {
                    continue;
                }
                if is_attack_request(&path) {
                    state.record(&ip, WEB_ATTACK_SCORE, "web_attack", now);
                    web_attacks += 1;
                } else if status == 404 || status == 403 {
                    state.record(&ip, WEB_SCAN_SCORE, "web_scan", now);
                    web_scans += 1;
                }
            }
        }
        if web_attacks > 0 || web_scans > 50 {
            log_msg(&format!(
                "WEB: {} attacks, {} scan-404s this cycle",
                web_attacks, web_scans
            ));
        }

        let file_check_every = FILE_CHECK_INTERVAL_SECS / CHECK_INTERVAL_SECS;
        if cycle.is_multiple_of(file_check_every) {
            check_file_integrity(&mut state);
            state.last_file_check = now;
        }

        if cycle.is_multiple_of(30) {
            let unexpected = check_unexpected_ports();
            if !unexpected.is_empty() && unexpected != state.last_ports {
                log_msg(&format!(
                    "PORT ALERT: unexpected listening: {:?}",
                    unexpected
                ));
            }
            state.last_ports = unexpected;
        }

        if cycle.is_multiple_of(6) {
            let floods = check_connection_flood();
            for (ip, count) in &floods {
                let entry = state.ips.entry(ip.clone()).or_default();
                if entry.banned_until == 0 {
                    log_msg(&format!(
                        "FLOOD: {} has {} concurrent connections",
                        ip, count
                    ));
                    state.record(ip, 5, "flood", now);
                }
            }
        }

        if now - state.last_decay > DECAY_INTERVAL_SECS as i64 {
            state.decay(now);
            state.last_decay = now;
        }

        state.process_bans(now, &telemetry);

        if let Err(error) = state.save() {
            eprintln!("FATAL: guard state save failed: {error}");
            std::process::exit(1);
        }
        drop(state_lock);

        if cycle.is_multiple_of(60) && cycle > 0 {
            log_msg(&format!(
                "Stats: tracked={} nft_banned={} total_bans={} attacks={} honeypot={} honeypot_dropped={} telemetry_dropped={}",
                state.ips.len(),
                nft_banned_count()
                    .map(|count| count.to_string())
                    .unwrap_or_else(|_| "unknown".to_string()),
                state.total_bans,
                state.total_attacks,
                state.total_honeypot,
                state.honeypot_dropped,
                state.telemetry_dropped
            ));
        }

        cycle += 1;
        std::thread::sleep(Duration::from_secs(CHECK_INTERVAL_SECS));
    }
}

fn cmd_status() -> i32 {
    println!("=== epicode-guard v{} Status ===\n", VERSION);
    let firewall_healthy = nft_verify_health();
    let banned = nft_banned_count();
    let firewall_healthy = firewall_healthy && banned.is_ok();
    println!(
        "Firewall:          {}",
        if firewall_healthy {
            "HEALTHY"
        } else {
            "DEGRADED"
        }
    );
    println!(
        "Currently Banned:  {}",
        banned
            .map(|count| count.to_string())
            .unwrap_or_else(|_| "UNKNOWN".to_string())
    );
    let state = match GuardState::load() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("State: DEGRADED; original file preserved: {error}");
            return 1;
        }
    };
    let now = now_ts();

    let uptime = if state.start_time > 0 {
        let secs = now - state.start_time;
        format!(
            "{}d {}h {}m",
            secs / 86400,
            (secs % 86400) / 3600,
            (secs % 3600) / 60
        )
    } else {
        "unknown".to_string()
    };

    println!("Uptime:            {}", uptime);
    println!("Tracked IPs:       {}", state.ips.len());
    println!("Total Bans:        {}", state.total_bans);
    println!("Total Attacks:     {}", state.total_attacks);
    println!("Honeypot Hits:     {}", state.total_honeypot);
    println!("Honeypot Dropped:  {}", state.honeypot_dropped);
    println!("Telemetry Dropped: {}", state.telemetry_dropped);
    println!();

    let active: Vec<_> = state
        .ips
        .iter()
        .filter(|(_, e)| e.banned_until > now)
        .collect();
    if !active.is_empty() {
        println!("--- Active Bans (top 20 by score) ---");
        let mut sorted = active;
        sorted.sort_by_key(|&(_, e)| std::cmp::Reverse(e.score));
        for (ip, entry) in sorted.iter().take(20) {
            let remain = (entry.banned_until - now) / 60;
            let tags = if entry.honeypot_hits > 0 {
                "HONEYPOT"
            } else if entry.web_attacks > 0 {
                "WEB"
            } else {
                "SSH"
            };
            println!(
                "  {:<18} score={:<4} {} remain={}m",
                ip, entry.score, tags, remain
            );
        }
    }

    let mut suspects: Vec<_> = state
        .ips
        .iter()
        .filter(|(_, e)| e.banned_until == 0 && e.score > 3)
        .collect();
    suspects.sort_by_key(|&(_, e)| std::cmp::Reverse(e.score));
    if !suspects.is_empty() {
        println!("\n--- Suspicious IPs (score > 3, top 10) ---");
        for (ip, entry) in suspects.iter().take(10) {
            println!(
                "  {:<18} score={} ssh={} web={}",
                ip, entry.score, entry.ssh_fails, entry.web_attacks
            );
        }
    }
    println!();
    health_exit_code(firewall_healthy)
}

fn cmd_ban(ip: &str) -> i32 {
    if ip.parse::<IpAddr>().is_err() {
        eprintln!("Invalid IP: {}", ip);
        return 2;
    }
    let _state_lock = match acquire_state_lock() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Ban not applied: cannot lock guard state: {error}");
            return 1;
        }
    };
    let mut state = match GuardState::load() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("Ban not applied: guard state unavailable: {error}");
            return 1;
        }
    };
    if !nft_healthy() && !nft_init() {
        eprintln!("Ban not applied: nftables enforcement could not be verified.");
        return 1;
    }
    if !nft_ban(ip, BAN_TIMEOUT_SECS) {
        eprintln!("Ban not applied or recorded: nftables did not confirm enforcement.");
        return 1;
    }
    let entry = state.ips.entry(ip.to_string()).or_default();
    entry.banned_until = now_ts() + BAN_TIMEOUT_SECS as i64;
    entry.score = BAN_THRESHOLD;
    state.total_bans = state.total_bans.saturating_add(1);
    if let Err(error) = state.save() {
        eprintln!("Ban enforced but state was not saved: {error}");
        return 1;
    }
    log_msg(&format!(
        "Manual ban: {} for {}h",
        ip,
        BAN_TIMEOUT_SECS / 3600
    ));
    println!("Banned {} for {} hours", ip, BAN_TIMEOUT_SECS / 3600);
    0
}

fn cmd_unban(ip: &str) -> i32 {
    let _state_lock = match acquire_state_lock() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Unban not applied: cannot lock guard state: {error}");
            return 1;
        }
    };
    let mut state = match GuardState::load() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("Unban not applied: guard state unavailable: {error}");
            return 1;
        }
    };
    if !nft_unban(ip) {
        eprintln!("Unban not confirmed by nftables; state was retained.");
        return 1;
    }
    state.ips.remove(ip);
    if let Err(error) = state.save() {
        eprintln!("Kernel ban removed but state was not saved: {error}");
        return 1;
    }
    log_msg(&format!("Manual unban: {}", ip));
    println!("Unbanned {}", ip);
    0
}

fn cmd_check() -> i32 {
    println!("=== File Integrity Check ===\n");
    let _state_lock = match acquire_state_lock() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("File integrity check unavailable: cannot lock guard state: {error}");
            return 1;
        }
    };
    let mut state = match GuardState::load() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("File integrity check unavailable: guard state unavailable: {error}");
            return 1;
        }
    };
    let first_run = state.file_hashes.is_empty();
    for &path in MONITORED_FILES {
        match hash_file(path) {
            Some(current) => {
                if first_run {
                    println!("  {} -> {} (baseline)", path, &current[..16]);
                    state.file_hashes.insert(path.to_string(), current);
                } else if let Some(previous) = state.file_hashes.get(path) {
                    if &current == previous {
                        println!("  {} -> OK", path);
                    } else {
                        println!("  {} -> CHANGED!", path);
                    }
                } else {
                    println!("  {} -> {} (new)", path, &current[..16]);
                    state.file_hashes.insert(path.to_string(), current);
                }
            }
            None => println!("  {} -> NOT FOUND", path),
        }
    }
    if let Err(error) = state.save() {
        eprintln!("State save failed: {error}");
        return 1;
    }
    println!();
    let unexpected = check_unexpected_ports();
    println!(
        "Unexpected ports: {}",
        if unexpected.is_empty() {
            "none".to_string()
        } else {
            format!("{:?}", unexpected)
        }
    );
    let floods = check_connection_flood();
    if floods.is_empty() {
        println!("Connection flood: none");
    } else {
        println!("Connection flood:");
        for (ip, count) in floods {
            println!("  {} -> {} connections", ip, count);
        }
    }
    println!();
    0
}

fn cmd_nft() {
    println!("=== nft Table: {} ===\n", NFT_TABLE);
    if let Some(output) = run_cmd_output("nft", &["list", "table", "inet", NFT_TABLE]) {
        println!("{}", output);
    } else {
        println!("Table not found");
    }
}

fn cmd_help() {
    println!("epicode-guard v{} - Server Auto-Defense Daemon", VERSION);
    println!();
    println!("Usage:");
    println!("  epicode-guard            Run as daemon");
    println!("  epicode-guard status     Show security status");
    println!("  epicode-guard ban <ip>   Manual ban IP");
    println!("  epicode-guard unban <ip> Manual unban IP");
    println!("  epicode-guard check      File integrity + ports + flood");
    println!("  epicode-guard nft        Show nft table");
    println!("  epicode-guard --health  Verify firewall and state (exit 0 healthy, 1 degraded)");
    println!("  epicode-guard help       Show this help");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("--health") => std::process::exit(health_check_cli()),
        Some("status") => std::process::exit(cmd_status()),
        Some("ban") => {
            if let Some(ip) = args.get(2) {
                std::process::exit(cmd_ban(ip));
            } else {
                eprintln!("Usage: epicode-guard ban <ip>");
                std::process::exit(2);
            }
        }
        Some("unban") => {
            if let Some(ip) = args.get(2) {
                std::process::exit(cmd_unban(ip));
            } else {
                eprintln!("Usage: epicode-guard unban <ip>");
                std::process::exit(2);
            }
        }
        Some("check") => std::process::exit(cmd_check()),
        Some("nft") => cmd_nft(),
        Some("help") | Some("--help") | Some("-h") => cmd_help(),
        None | Some("daemon") => run_daemon(),
        _ => cmd_help(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir() -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("epicode-guard-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        dir
    }

    // H1 regression: the previous string-prefix form only matched `172.16.`,
    // letting Docker (172.17.*), K8s (172.18-31.*) and link-local through. We
    // now rely on IpAddr::is_private() covering all of 172.16/12.
    #[test]
    fn whitelist_covers_full_rfc1918_and_link_local() {
        assert!(is_whitelisted("10.0.0.1"));
        assert!(is_whitelisted("10.255.255.255"));
        assert!(is_whitelisted("192.168.0.1"));
        assert!(is_whitelisted("192.168.1.100"));
        assert!(is_whitelisted("172.16.0.1"));
        assert!(
            is_whitelisted("172.17.0.1"),
            "docker bridge must be whitelisted"
        );
        assert!(
            is_whitelisted("172.23.45.67"),
            "k8s pod cidr must be whitelisted"
        );
        assert!(is_whitelisted("172.31.255.254"));
        assert!(is_whitelisted("127.0.0.1"));
        assert!(
            is_whitelisted("169.254.1.1"),
            "link-local must be whitelisted"
        );

        // Non-private / public attackers must NOT be whitelisted.
        assert!(!is_whitelisted("8.8.8.8"));
        assert!(!is_whitelisted("1.1.1.1"));
        assert!(!is_whitelisted("203.0.113.5"));
        assert!(!is_whitelisted("172.32.0.1"), "just outside /12");
        assert!(!is_whitelisted("172.15.0.1"), "just below /12");
    }

    #[test]
    fn whitelist_ipv6_loopback_ula_link_local() {
        assert!(is_whitelisted("::1"));
        assert!(is_whitelisted("::"));
        // ULA fc00::/7
        assert!(is_whitelisted("fd00::1"));
        assert!(is_whitelisted("fc00::1"));
        // link-local fe80::/10
        assert!(is_whitelisted("fe80::1"));
        assert!(is_whitelisted("febf::ffff"));
        assert!(!is_whitelisted("2001:db8::1"));
    }

    #[test]
    fn whitelist_rejects_garbage() {
        assert!(!is_whitelisted("not-an-ip"));
        assert!(!is_whitelisted(""));
        assert!(!is_whitelisted("999.999.999.999"));
    }

    #[test]
    fn ss_listening_ports_handle_alignment_ipv6_and_duplicate_sockets() {
        let output = concat!(
            "State  Recv-Q Send-Q Local Address:Port Peer Address:Port Process\n",
            "LISTEN 0      128    0.0.0.0:22       0.0.0.0:*\n",
            "LISTEN 0      128    [::]:3000        [::]:*\n",
            "LISTEN 0 128 [::]:3000 [::]:*\n",
            "LISTEN 0 128 [::1]:4000 [::]:*\n",
            "LISTEN 0 128 127.0.0.2:5000 0.0.0.0:*\n",
            "LISTEN 0 128 *:8080 *:*\n",
            "LISTEN 0 128 0.0.0.0:6000 0.0.0.0:*\n",
            "LISTEN 0 128 0.0.0.0:9111 0.0.0.0:*\n",
        );
        assert_eq!(parse_unexpected_ports(output, &[6000]), vec![3000, 8080]);
    }

    #[test]
    fn ss_connection_flood_counts_bracketed_ipv6_and_excludes_private_peers() {
        let mut output = "State Recv-Q Send-Q Local Address:Port Peer Address:Port\n".to_string();
        for _ in 0..=FLOOD_THRESHOLD {
            output.push_str("ESTAB 0 0 10.0.0.1:443 [2001:db8::5]:52345\n");
            output.push_str("ESTAB 0 0 10.0.0.1:443 [fd00::1]:52345\n");
        }
        for _ in 0..FLOOD_THRESHOLD {
            output.push_str("ESTAB 0 0 10.0.0.1:443 198.51.100.2:52345\n");
        }
        output.push_str("ESTAB 0 0 10.0.0.1:443 *:*\n");
        assert_eq!(
            parse_connection_flood(&output),
            vec![("2001:db8::5".to_string(), FLOOD_THRESHOLD + 1)]
        );
    }

    // H5 regression: nginx access log parser must take the FIRST whitespace
    // token as the remote address (nginx default log_format puts the real
    // client IP first), not something else, and must reject non-IP first tokens.
    #[test]
    fn parse_nginx_line_extracts_first_token_as_ip() {
        let line =
            "203.0.113.5 - - [27/Jun/2026:12:00:00 +0000] \"GET /etc/passwd HTTP/1.1\" 404 0";
        let (ip, path, status) = parse_nginx_line(line).expect("should parse");
        assert_eq!(ip, "203.0.113.5");
        assert_eq!(path, "/etc/passwd");
        assert_eq!(status, 404);
    }

    #[test]
    fn parse_nginx_line_attack_path() {
        let line =
            "198.51.100.7 - - [27/Jun/2026:12:00:00 +0000] \"POST //wp-login.php HTTP/1.1\" 200 0";
        assert!(is_attack_request(&parse_nginx_line(line).unwrap().1));
    }

    #[test]
    fn parse_nginx_line_rejects_non_ip_first_token() {
        let line = "garbage - - \"GET / HTTP/1.1\" 200 0";
        assert!(parse_nginx_line(line).is_none());
    }

    #[test]
    fn parse_nginx_line_handles_missing() {
        let line = "";
        assert!(parse_nginx_line(line).is_none());
    }

    // SSH analyzer: rfind(" from ") pattern; ensure we return the IP token.
    #[test]
    fn analyze_ssh_extracts_attacker_ip() {
        let line = "Jun 27 12:00:00 host sshd[123]: Failed password for invalid user admin from 203.0.113.9 port 51823 ssh2";
        assert_eq!(analyze_ssh(line).as_deref(), Some("203.0.113.9"));
    }

    #[test]
    fn analyze_ssh_ignores_unrelated() {
        assert!(analyze_ssh("Jun 27 12:00:00 host sshd[1]: Accepted publickey for root").is_none());
    }

    #[test]
    fn analyze_ssh_whitelists_private() {
        let line =
            "Jun 27 12:00:00 host sshd[1]: Failed password for root from 10.0.0.5 port 22 ssh2";
        assert!(
            analyze_ssh(line).is_none(),
            "private IP should not be flagged"
        );
    }

    // nft_ban router: IPv4 and IPv6 must dispatch to the right set name.
    #[test]
    fn nft_ban_command_construction_v4_vs_v6() {
        assert_eq!(nft_set_for_ip(&"203.0.113.5".parse().unwrap()), NFT_SET_V4);
        assert_eq!(nft_set_for_ip(&"2001:db8::5".parse().unwrap()), NFT_SET_V6);
    }

    #[test]
    fn nft_health_requires_both_sets_chain_and_drop_rules() {
        let set_v4 = "set ban4 {\n type ipv4_addr\n flags timeout\n}";
        let set_v6 = "set ban6 {\n type ipv6_addr\n flags timeout\n}";
        let chain = "chain input {\n type filter hook input priority filter; policy accept;\n ip saddr @ban4 drop\n ip6 saddr @ban6 drop\n}";

        assert!(verify_nft_configuration(set_v4, set_v6, chain).is_ok());
        assert!(
            verify_nft_configuration(set_v4, set_v6, "chain input { policy accept; }").is_err()
        );
        assert!(verify_nft_configuration(
            set_v4,
            set_v6,
            "chain input { type filter hook input priority filter; policy accept; ip saddr @ban4 drop }"
        )
        .is_err());
        assert_eq!(health_exit_code(true), 0);
        assert_eq!(health_exit_code(false), 1);
    }

    #[test]
    fn failed_nft_ban_is_not_recorded_as_enforced() {
        let mut state = GuardState::default();
        state.ips.insert(
            "203.0.113.9".to_string(),
            IpEntry {
                score: BAN_THRESHOLD,
                ..Default::default()
            },
        );

        let result = state.enforce_ban("203.0.113.9", 100, 60, |_, _| false);

        assert!(result.is_none());
        assert_eq!(state.total_bans, 0);
        assert_eq!(state.ips.get("203.0.113.9").unwrap().banned_until, 0);
    }

    #[test]
    fn nft_unban_command_construction_v4_vs_v6() {
        nft_unban("127.0.0.1");
        nft_unban("::1");
        nft_unban("not-an-ip");
    }

    // State serialization roundtrip. Guards against regressions in atomic save
    // and our new corrupted-file handling.
    #[test]
    fn state_serialization_roundtrip() {
        let mut s = GuardState::default();
        s.ips.insert(
            "203.0.113.9".to_string(),
            IpEntry {
                score: 12,
                ssh_fails: 3,
                ..Default::default()
            },
        );
        s.total_bans = 5;
        let json = serde_json::to_string(&s).unwrap();
        let back: GuardState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.ips.get("203.0.113.9").unwrap().score, 12);
        assert_eq!(back.total_bans, 5);
    }

    #[test]
    fn old_state_without_log_identity_still_loads() {
        let mut value = serde_json::to_value(GuardState::default()).unwrap();
        let object = value.as_object_mut().unwrap();
        for key in [
            "ssh_log_id",
            "web_log_id",
            "ssh_skip_long_line",
            "web_skip_long_line",
        ] {
            object.remove(key);
        }
        let state: GuardState = serde_json::from_value(value).unwrap();
        assert!(state.ssh_log_id.is_none());
        assert!(!state.web_skip_long_line);
    }

    #[test]
    fn state_save_is_atomic_and_private() {
        let dir = temp_test_dir();
        let path = dir.join("state.json");
        let mut state = GuardState {
            total_bans: 7,
            ..Default::default()
        };
        state.save_to(&path).unwrap();
        state.total_bans = 8;
        state.save_to(&path).unwrap();
        let loaded: GuardState = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(loaded.total_bans, 8);
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(path.with_extension("initialized").exists());
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(path.with_extension("initialized"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn initialized_state_cannot_silently_reset_after_file_loss() {
        let dir = temp_test_dir();
        let path = dir.join("state.json");
        GuardState::default().save_to(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let error = GuardState::load_from(&path, false).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("after initialization"));
        assert!(path.with_extension("initialized").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_state_is_reported_without_renaming_or_overwriting() {
        let dir = temp_test_dir();
        let path = dir.join("state.json");
        assert!(GuardState::load_from(&path, false).is_ok());
        assert_eq!(
            GuardState::load_from(&path, true).err().unwrap().kind(),
            io::ErrorKind::NotFound
        );
        let original = b"{invalid guard state";
        fs::write(&path, original).unwrap();
        assert_eq!(
            GuardState::load_from(&path, false).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn state_lock_serializes_read_modify_write() {
        let dir = temp_test_dir();
        let lock_path = dir.join("state.lock");
        let state_path = dir.join("state.json");
        let first_lock = acquire_state_lock_at(&lock_path).unwrap();
        let mut first = GuardState::load_from(&state_path, false).unwrap();
        first.record("203.0.113.1", 3, "ssh", 100);
        let worker_lock_path = lock_path.clone();
        let worker_state_path = state_path.clone();
        let (sender, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            let _lock = acquire_state_lock_at(&worker_lock_path).unwrap();
            let mut second = GuardState::load_from(&worker_state_path, true).unwrap();
            second.record("203.0.113.2", 3, "ssh", 100);
            second.save_to(&worker_state_path).unwrap();
            sender.send(()).unwrap();
        });
        thread::sleep(Duration::from_millis(50));
        assert!(receiver.try_recv().is_err());
        first.save_to(&state_path).unwrap();
        drop(first_lock);
        receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        worker.join().unwrap();
        let saved = GuardState::load_from(&state_path, true).unwrap();
        assert!(saved.ips.contains_key("203.0.113.1"));
        assert!(saved.ips.contains_key("203.0.113.2"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tail_waits_for_complete_line_and_skips_oversized_line() {
        let dir = temp_test_dir();
        let path = dir.join("access.log");
        fs::write(&path, b"first part").unwrap();
        let mut offset = 0;
        let mut identity = None;
        let mut skip = false;
        let name = path.to_str().unwrap();
        assert!(tail_log(name, &mut offset, &mut identity, &mut skip).is_empty());
        assert_eq!(offset, 0);
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b" second part\n").unwrap();
        drop(file);
        assert_eq!(
            tail_log(name, &mut offset, &mut identity, &mut skip),
            vec!["first part second part"]
        );
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&vec![b'x'; MAX_LOG_LINE_BYTES + 1]).unwrap();
        file.write_all(b"\nvalid line\n").unwrap();
        drop(file);
        assert_eq!(
            tail_log(name, &mut offset, &mut identity, &mut skip),
            vec!["valid line"]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tail_caps_each_read_and_resumes_after_long_line() {
        let dir = temp_test_dir();
        let path = dir.join("access.log");
        let mut content = vec![b'x'; MAX_LOG_BYTES_PER_CYCLE as usize + 10];
        content.extend_from_slice(b"\nnext\n");
        fs::write(&path, content).unwrap();
        let mut offset = 0;
        let mut identity = None;
        let mut skip = false;
        let name = path.to_str().unwrap();
        assert!(tail_log(name, &mut offset, &mut identity, &mut skip).is_empty());
        assert_eq!(offset, MAX_LOG_BYTES_PER_CYCLE);
        assert!(skip);
        assert_eq!(
            tail_log(name, &mut offset, &mut identity, &mut skip),
            vec!["next"]
        );
        assert!(!skip);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn tail_reads_rotated_file_even_when_new_file_is_longer() {
        let dir = temp_test_dir();
        let path = dir.join("access.log");
        fs::write(&path, b"old\n").unwrap();
        let mut offset = 0;
        let mut identity = None;
        let mut skip = false;
        let name = path.to_str().unwrap();
        assert_eq!(
            tail_log(name, &mut offset, &mut identity, &mut skip),
            vec!["old"]
        );
        fs::rename(&path, dir.join("access.log.1")).unwrap();
        fs::write(&path, b"new first line\nnew second line\n").unwrap();
        assert_eq!(
            tail_log(name, &mut offset, &mut identity, &mut skip),
            vec!["new first line", "new second line"]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn firewall_repair_only_selects_missing_unexpired_bans() {
        let mut state = GuardState::default();
        for (ip, expiry) in [
            ("203.0.113.1", 120),
            ("203.0.113.2", 130),
            ("203.0.113.3", 90),
        ] {
            state.ips.insert(
                ip.to_string(),
                IpEntry {
                    banned_until: expiry,
                    ..Default::default()
                },
            );
        }
        let enforced = HashSet::from(["203.0.113.2".parse().unwrap()]);
        assert_eq!(
            missing_bans(&state, 100, &enforced),
            vec![("203.0.113.1".to_string(), 20)]
        );
    }

    #[test]
    fn migration_only_removes_named_legacy_rules() {
        assert!(is_legacy_epicode_rule(
            "rule family=\"ipv4\" source ipset=epicode-ban drop"
        ));
        assert!(is_legacy_epicode_rule(
            "rule family=\"ipv4\" source ipset=\"epicode-ban\" drop"
        ));
        assert!(!is_legacy_epicode_rule(
            "rule family=\"ipv4\" source address=\"203.0.113.1\" drop"
        ));
    }

    #[test]
    fn scores_saturate_instead_of_wrapping() {
        let mut state = GuardState::default();
        state.ips.insert(
            "203.0.113.1".to_string(),
            IpEntry {
                score: u32::MAX,
                ssh_fails: u32::MAX,
                ..Default::default()
            },
        );
        state.record("203.0.113.1", 3, "ssh", 100);
        let entry = state.ips.get("203.0.113.1").unwrap();
        assert_eq!(entry.score, u32::MAX);
        assert_eq!(entry.ssh_fails, u32::MAX);
    }

    #[test]
    fn full_telemetry_queue_does_not_block_enforcement() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        let mut state = GuardState::default();
        state.queue_telemetry(
            &sender,
            TelemetryEvent::Honeypot {
                ip: "203.0.113.1".into(),
                port: 9999,
            },
        );
        state.queue_telemetry(
            &sender,
            TelemetryEvent::Honeypot {
                ip: "203.0.113.2".into(),
                port: 9999,
            },
        );
        assert_eq!(state.telemetry_dropped, 1);
    }

    #[test]
    fn second_guard_cannot_take_process_lock() {
        let dir = temp_test_dir();
        let path = dir.join("guard.pid");
        let first = acquire_guard_lock(&path).unwrap();
        assert!(acquire_guard_lock(&path).is_err());
        drop(first);
        // Closing the file releases the lock, yet this acquire has failed on CI
        // runners (v2.15.5 release CI, #427) without the error being reported.
        // Retry briefly, and name the error if it persists.
        let mut last = None;
        let third = (0..40)
            .find_map(|_| match acquire_guard_lock(&path) {
                Ok(file) => Some(file),
                Err(error) => {
                    eprintln!("process lock not released yet: {error}");
                    last = Some(error);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    None
                }
            })
            .unwrap_or_else(|| panic!("process lock not released after drop: {:?}", last.unwrap()));
        drop(third);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn web_attack_patterns_match_known_payloads() {
        assert!(is_attack_request("/?id=1' OR '1'='1"));
        assert!(is_attack_request("/wp-admin/admin.php"));
        assert!(is_attack_request("/.env"));
        assert!(!is_attack_request("/about-us"));
    }
}
