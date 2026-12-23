#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        mpsc::{self, Receiver},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Networks, ProcessesToUpdate, System};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, State,
};

#[derive(Clone, Serialize, Deserialize)]
struct Server {
    name: String,
    kind: String,
    version: String,
    folder: String,
    ram_gb: u8,
    #[serde(default)]
    auto_restart: bool,
    #[serde(default)]
    backup_hours: u32,
    #[serde(default)]
    restart_hours: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct AppSettings {
    theme: String,
    default_servers_dir: String,
    low_ram_mode: bool,
    minimize_to_tray_on_close: bool,
    sound_enabled: bool,
    bgm_mode: String,
    bgm_volume: u8,
    #[serde(default)]
    cf_domain: String,
    #[serde(default)]
    cf_zone_id: String,
    #[serde(default)]
    cf_api_token: String,
    #[serde(default)]
    custom_prefix: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "liquid-glass".into(),
            default_servers_dir: String::new(),
            low_ram_mode: true,
            minimize_to_tray_on_close: false,
            sound_enabled: true,
            bgm_mode: "interstellar".into(),
            bgm_volume: 35,
            cf_domain: String::new(),
            cf_zone_id: String::new(),
            cf_api_token: String::new(),
            custom_prefix: String::new(),
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Config {
    servers: Vec<Server>,
    selected: usize,
    #[serde(default)]
    allow_full_ram: bool,
    #[serde(default)]
    background: Option<String>,
    #[serde(default)]
    settings: AppSettings,
    #[serde(default)]
    device_id: String,
}

struct RunningProc {
    child: Child,
    rx: Receiver<String>,
    started: Instant,
    manual_stop: bool,
}

struct AppData {
    config: Config,
    procs: HashMap<usize, RunningProc>,
    consoles: HashMap<usize, Vec<String>>,
    players: HashMap<usize, Vec<String>>,
    last_sched_backup: HashMap<usize, Instant>,
    last_sched_restart: HashMap<usize, Instant>,
    downloading: HashSet<usize>,
    sched_restarting: HashSet<usize>,
    last_ext_scan: HashMap<usize, (Instant, Option<(u32, f32, f64)>)>,
    crash_hints: HashMap<usize, String>,
    system: System,
    networks: Networks,
    last_net: Option<(u64, u64, Instant)>,
    tunnel_child: Option<Child>,
    tunnel_rx: Option<Receiver<String>>,
    tunnel_logs: Vec<String>,
    tunnel_address: String,
    tunnel_claim_url: String,
    tunnel_started: Option<Instant>,
    tunnel_is_pinggy: bool,
    tunnel_auto_reconnect: bool,
    tunnel_claim_opened: bool,
    cf_last_synced: String,
}

impl AppData {
    fn new() -> Self {
        let cfg_path = config_file();
        let mut config: Config = fs::read_to_string(cfg_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if config.device_id.is_empty() {
            let ns = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(123456);
            config.device_id = format!("gls_{:x}{:x}", ns, std::process::id());
            save_config(&config);
        }
        let mut system = System::new();
        system.refresh_memory();
        system.refresh_cpu_all();
        let networks = Networks::new_with_refreshed_list();
        Self {
            config,
            procs: HashMap::new(),
            consoles: HashMap::new(),
            players: HashMap::new(),
            last_sched_backup: HashMap::new(),
            last_sched_restart: HashMap::new(),
            downloading: HashSet::new(),
            sched_restarting: HashSet::new(),
            last_ext_scan: HashMap::new(),
            crash_hints: HashMap::new(),
            system,
            networks,
            last_net: None,
            tunnel_child: None,
            tunnel_rx: None,
            tunnel_logs: Vec::new(),
            tunnel_address: String::new(),
            tunnel_claim_url: String::new(),
            tunnel_started: None,
            tunnel_is_pinggy: false,
            tunnel_auto_reconnect: true,
            tunnel_claim_opened: false,
            cf_last_synced: String::new(),
        }
    }

    fn selected(&self) -> Option<&Server> {
        self.config.servers.get(self.config.selected)
    }

    fn poll_all(&mut self) {
        let keys: Vec<usize> = self.procs.keys().copied().collect();
        let mut to_restart: Vec<usize> = Vec::new();

        for idx in keys {
            let mut exited_code: Option<(bool, String)> = None;
            if let Some(rp) = self.procs.get_mut(&idx) {
                let log_buf = self.consoles.entry(idx).or_default();
                let plist = self.players.entry(idx).or_default();
                while let Ok(line) = rp.rx.try_recv() {
                    if let Some(pos) = line.find(" joined the game") {
                        let before = line[..pos].trim();
                        if let Some(name) = before.split_whitespace().last() {
                            let clean = name.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.');
                            if !clean.is_empty() && !plist.iter().any(|p| p == clean) {
                                plist.push(clean.to_string());
                            }
                        }
                    } else if let Some(pos) = line.find(" left the game") {
                        let before = line[..pos].trim();
                        if let Some(name) = before.split_whitespace().last() {
                            let clean = name.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.');
                            plist.retain(|p| p != clean);
                        }
                    }
                    log_buf.push(line);
                    if log_buf.len() > 500 {
                        log_buf.remove(0);
                    }
                }
                if let Ok(Some(status)) = rp.child.try_wait() {
                    std::thread::sleep(Duration::from_millis(80));
                    while let Ok(line) = rp.rx.try_recv() {
                        log_buf.push(line);
                        if log_buf.len() > 500 { log_buf.remove(0); }
                    }
                    exited_code = Some((rp.manual_stop, format!("{status}")));
                }
            }
            if let Some((manual, status_str)) = exited_code {
                self.procs.remove(&idx);
                self.players.remove(&idx);
                let log_buf = self.consoles.entry(idx).or_default();
                log_buf.push(format!("[GLS] Server exited ({status_str})."));
                if !manual {
                    let recent = log_buf.iter().rev().take(40).cloned().collect::<Vec<_>>().join("\n").to_lowercase();
                    let hint = if recent.contains("address already in use") || recent.contains("failed to bind to port") {
                        Some("Port is already in use by another server or app. Change port in Server Settings.")
                    } else if recent.contains("outofmemoryerror") || recent.contains("java heap space") {
                        Some("Server ran out of RAM! Increase RAM allocation in Server Settings.")
                    } else if recent.contains("unsupportedclassversionerror") || recent.contains("compiled by a more recent version") {
                        Some("Wrong Java version detected! Install Java 21+ to run this Minecraft version.")
                    } else if recent.contains("unknowndependencyexception") || recent.contains("missing dependency") {
                        Some("A plugin is missing a required dependency (check Plugins Manager).")
                    } else if recent.contains("eula.txt") && recent.contains("agree") {
                        Some("EULA was not accepted (GLS auto-accepts eula=true on next start).")
                    } else {
                        None
                    };
                    if let Some(h) = hint {
                        self.crash_hints.insert(idx, h.to_string());
                        log_buf.push(format!("[GLS Hint] {h}"));
                    }
                }
                let auto_r = self.config.servers.get(idx).map(|s| s.auto_restart).unwrap_or(false);
                let sched_r = self.sched_restarting.remove(&idx);
                if sched_r || (!manual && auto_r) {
                    log_buf.push(if sched_r {
                        "[GLS] Scheduled restart — starting server...".into()
                    } else {
                        "[GLS] Auto-Restart enabled — restarting server...".into()
                    });
                    to_restart.push(idx);
                }
            }
        }

        for idx in to_restart {
            let _ = spawn_server_idx(self, idx);
        }

        // Scheduled auto-backup & auto-restart checks for running servers
        let running_ids: Vec<usize> = self.procs.keys().copied().collect();
        for idx in running_ids {
            if let Some(srv) = self.config.servers.get(idx).cloned() {
                if srv.backup_hours > 0 {
                    let last = self.last_sched_backup.entry(idx).or_insert_with(Instant::now);
                    if last.elapsed().as_secs() >= (srv.backup_hours as u64) * 3600 {
                        *last = Instant::now();
                        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                        let dst = app_root().join("Backups").join(format!("{}-auto-{stamp}", srv.name));
                        let src = PathBuf::from(&srv.folder);
                        thread::spawn(move || { let _ = copy_dir_all(&src, &dst); });
                        self.consoles.entry(idx).or_default().push("[GLS] Scheduled auto-backup started in background.".into());
                    }
                }
                if srv.restart_hours > 0 {
                    let last_r = self.last_sched_restart.entry(idx).or_insert_with(Instant::now);
                    if last_r.elapsed().as_secs() >= (srv.restart_hours as u64) * 3600 {
                        *last_r = Instant::now();
                        let is_vel = srv.kind == "Velocity";
                        if let Some(rp) = self.procs.get_mut(&idx) {
                            rp.manual_stop = false;
                            self.sched_restarting.insert(idx);
                            if let Some(stdin) = &mut rp.child.stdin {
                                if !is_vel {
                                    let _ = writeln!(stdin, "say [GLS] Scheduled restart executing now!");
                                    let _ = writeln!(stdin, "save-all");
                                }
                                let _ = writeln!(stdin, "{}", if is_vel { "end" } else { "stop" });
                                let _ = stdin.flush();
                            }
                        }
                    }
                }
            }
        }

        if let Some(trx) = &self.tunnel_rx {
            while let Ok(line) = trx.try_recv() {
                if let Some(idx) = line.find("https://playit.gg/claim/") {
                    let rest = &line[idx..];
                    let claim = rest.split_whitespace().next().unwrap_or(rest).to_string();
                    self.tunnel_claim_url = claim.clone();
                    if !self.tunnel_claim_opened {
                        self.tunnel_claim_opened = true;
                        open_url(claim);
                    }
                }
                for word in line.split_whitespace() {
                    let w = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != ':' && c != '-');
                    if w.contains(".joinmc.link") || (w.contains(".playit.gg") && !w.starts_with("http")) || (w.contains("pinggy") && w.contains(':')) {
                        let addr = w.trim_start_matches("tcp://").to_string();
                        self.tunnel_address = addr.clone();
                        if w.contains("pinggy") {
                            let cp = self.config.settings.custom_prefix.trim().to_lowercase();
                            if !cp.is_empty() {
                                self.tunnel_address = format!("{cp}.galaxylocalserver.dpdns.org");
                            }
                            if self.cf_last_synced != addr {
                                if let Some((host, port_s)) = addr.rsplit_once(':') {
                                    if let Ok(port_u) = port_s.parse::<u16>() {
                                        let h = host.to_string();
                                        if !cp.is_empty() {
                                            self.cf_last_synced = addr.clone();
                                            let cp_c = cp.clone();
                                            let h_c = h.clone();
                                            let dev_c = self.config.device_id.clone();
                                            self.tunnel_logs.push(format!("[GLS] Routing {cp}.galaxylocalserver.dpdns.org -> {addr}..."));
                                            thread::spawn(move || { let _ = sync_gls_worker_srv(&cp_c, &h_c, port_u, &dev_c); });
                                        } else {
                                            let zone = self.config.settings.cf_zone_id.trim().to_string();
                                            let tok = self.config.settings.cf_api_token.trim().to_string();
                                            let dom = self.config.settings.cf_domain.trim().to_string();
                                            if !zone.is_empty() && !tok.is_empty() && !dom.is_empty() {
                                                self.cf_last_synced = addr.clone();
                                                self.tunnel_logs.push(format!("[GLS] Syncing Cloudflare SRV for {dom} -> {h}:{port_u}..."));
                                                thread::spawn(move || { let _ = sync_cloudflare_srv(&zone, &tok, &dom, &h, port_u); });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if line.contains("email_not_verified") || line.contains("SessionNotSetup") {
                    self.tunnel_logs.push("[GLS] Playit setup/verification needed — opening playit.gg in your browser...".into());
                    if !self.tunnel_claim_opened {
                        self.tunnel_claim_opened = true;
                        open_url("https://playit.gg/account/tunnels".into());
                    }
                }
                if line.contains("tunnels loaded") {
                    if self.tunnel_address.is_empty() {
                        self.tunnel_address = "Playit Connected (View IP on playit.gg)".into();
                    }
                    if self.tunnel_claim_url.is_empty() {
                        self.tunnel_claim_url = "https://playit.gg/account/tunnels".into();
                    }
                }
                self.tunnel_logs.push(line);
                if self.tunnel_logs.len() > 150 {
                    self.tunnel_logs.remove(0);
                }
            }
        }
        if let Some(tc) = &mut self.tunnel_child {
            if let Ok(Some(status)) = tc.try_wait() {
                self.tunnel_logs.push(format!("[Tunnel] Exited ({status})."));
                self.tunnel_child = None;
                self.tunnel_rx = None;
                self.tunnel_address.clear();
                self.tunnel_claim_url.clear();
                self.tunnel_started = None;
                if self.tunnel_is_pinggy && self.tunnel_auto_reconnect {
                    self.tunnel_logs.push("[GLS] Auto-Reconnecting Pinggy Instant IP...".into());
                    let _ = spawn_pinggy_tunnel(self);
                } else {
                    self.tunnel_is_pinggy = false;
                }
            }
        }
    }
}

struct SharedState(Mutex<AppData>);

#[derive(Serialize)]
struct UiState {
    servers: Vec<Server>,
    selected: usize,
    running: bool,
    running_indices: Vec<usize>,
    address: String,
    uptime: String,
    cpu_pct: f32,
    mem_used_gb: f64,
    physical_ram_gb: u8,
    free_ram_gb: f64,
    safe_ram_gb: u8,
    cpu_cores: usize,
    net_rx_text: String,
    net_tx_text: String,
    net_kbps: f32,
    console: Vec<String>,
    players: Vec<String>,
    tunnel_running: bool,
    tunnel_address: String,
    tunnel_claim_url: String,
    tunnel_logs: Vec<String>,
    tunnel_remaining_secs: i64,
    tunnel_auto_reconnect: bool,
    crash_hint: String,
    custom_prefix: String,
}

#[derive(Serialize)]
struct FileEntry {
    name: String,
    is_dir: bool,
    size: u64,
}

#[derive(Serialize)]
struct FileList {
    folder: String,
    rel_path: String,
    entries: Vec<FileEntry>,
}

#[derive(Serialize)]
struct PluginItem {
    name: String,
    enabled: bool,
    size: u64,
}

#[derive(Serialize)]
struct ServerPortInfo {
    name: String,
    kind: String,
    port: u16,
    running: bool,
}

#[tauri::command]
fn get_all_ports(state: State<SharedState>) -> Vec<ServerPortInfo> {
    let app = state.0.lock().unwrap();
    app.config.servers.iter().enumerate().map(|(i, s)| ServerPortInfo {
        name: s.name.clone(),
        kind: s.kind.clone(),
        port: read_server_port(&s.folder),
        running: app.procs.contains_key(&i),
    }).collect()
}

#[tauri::command]
async fn install_java21() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| -> Result<String, String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("GLS/1.0")
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())?;
        let url = "https://api.adoptium.net/v3/installer/latest/21/ga/windows/x64/jdk/hotspot/normal/eclipse";
        let bytes = client
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.bytes())
            .map_err(|e| format!("Java 21 download failed: {e}"))?;
        let msi = std::env::temp_dir().join("temurin21.msi");
        fs::write(&msi, &bytes).map_err(|e| format!("Failed to save installer: {e}"))?;
        #[cfg(target_os = "windows")]
        {
            let status = Command::new("msiexec")
                .args(["/i", &msi.to_string_lossy(), "/passive"])
                .status()
                .map_err(|e| format!("msiexec failed: {e}"))?;
            if status.success() {
                return Ok("Java 21 (Adoptium Temurin) installed successfully!".into());
            }
            return Err("Java 21 installer was cancelled or failed.".into());
        }
        #[cfg(not(target_os = "windows"))]
        Err("Only supported on Windows.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn fix_ping_lag(state: State<'_, SharedState>) -> Result<String, String> {
    let folder = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return Err("Select a server first.".into()); };
        s.folder.clone()
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let prop_path = Path::new(&folder).join("server.properties");
        let text = fs::read_to_string(&prop_path).unwrap_or_default();
        let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        for (k, v) in [
            ("network-compression-threshold", "256"),
            ("view-distance", "6"),
            ("simulation-distance", "4"),
        ] {
            let prefix = format!("{k}=");
            if let Some(line) = lines.iter_mut().find(|l| l.starts_with(&prefix)) {
                *line = format!("{k}={v}");
            } else {
                lines.push(format!("{k}={v}"));
            }
        }
        fs::write(&prop_path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("ipconfig").arg("/flushdns").creation_flags(0x08000000).status();
        }
        Ok("Ping & Lag optimized (compression=256, view=6, sim=4, DNS flushed)! Restart server to apply.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_app_update(url: String) -> Result<String, String> {
    let clean = url.trim().to_string();
    if !clean.starts_with("https://") {
        return Err("Invalid update URL.".into());
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("GLS/1.0")
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())?;
        let bytes = client
            .get(&clean)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.bytes())
            .map_err(|e| format!("Download failed: {e}"))?;
        if bytes.len() < 100_000 {
            return Err("Downloaded update installer looks invalid.".into());
        }
        let dst = std::env::temp_dir().join("GLS-Setup-update.exe");
        fs::write(&dst, &bytes).map_err(|e| format!("Failed to save update: {e}"))?;
        Ok(dst.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn apply_app_update(app_handle: tauri::AppHandle) -> Result<String, String> {
    let upd = std::env::temp_dir().join("GLS-Setup-update.exe");
    if !upd.exists() {
        return Err("Update file not found — download it first.".into());
    }
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(r"C:\Program Files\GLS\GLS.exe"));
    let u_esc = upd.display().to_string().replace('\'', "''");
    let e_esc = exe_path.display().to_string().replace('\'', "''");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = format!(
            "Start-Sleep -Milliseconds 1200; Start-Process '{u_esc}' -ArgumentList '/S' -Wait; if (Test-Path '{e_esc}') {{ Start-Process '{e_esc}' }}"
        );
        Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("Failed to launch updater: {e}"))?;
    }
    graceful_shutdown_all(app_handle);
    Ok("Installing update & restarting GLS...".into())
}

#[derive(Serialize, Deserialize)]
struct ServerProps {
    port: String,
    motd: String,
    max_players: String,
    gamemode: String,
    difficulty: String,
    online_mode: bool,
    pvp: bool,
    white_list: bool,
    #[serde(default)]
    resource_pack: String,
    #[serde(default)]
    resource_pack_sha1: String,
    #[serde(default)]
    require_resource_pack: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct ModHit {
    project_id: String,
    title: String,
    description: String,
    #[serde(default)]
    icon_url: Option<String>,
}

#[derive(Deserialize)]
struct ModSearchResp {
    hits: Vec<ModHit>,
}

fn app_root() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LOCALSERVER")
}

fn config_file() -> PathBuf {
    app_root().join("config.json")
}

fn save_config(cfg: &Config) {
    let p = config_file();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(p, json);
    }
}

fn read_server_port(folder: &str) -> u16 {
    let prop = Path::new(folder).join("server.properties");
    if let Ok(text) = fs::read_to_string(prop) {
        for line in text.lines() {
            if let Some(val) = line.strip_prefix("server-port=") {
                if let Ok(port) = val.trim().parse::<u16>() {
                    return port;
                }
            }
        }
    }
    25565
}

fn fmt_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB/s", bytes_per_sec / 1024.0)
    }
}

fn fmt_uptime(started: Option<Instant>) -> String {
    match started {
        Some(t) => {
            let s = t.elapsed().as_secs();
            format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
        }
        None => "00:00:00".into(),
    }
}

fn download_server_jar(folder: &Path, kind: &str, version: &str) -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("GLS/1.0")
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let dl_url = match kind {
        "Purpur" => format!("https://api.purpurmc.org/v2/purpur/{version}/latest/download"),
        "Fabric" => {
            #[derive(Deserialize)] struct FabLoader { loader: FabVer }
            #[derive(Deserialize)] struct FabVer { version: String }
            #[derive(Deserialize)] struct FabInst { version: String }
            let loaders: Vec<FabLoader> = client
                .get(format!("https://meta.fabricmc.net/v2/versions/loader/{version}"))
                .send().and_then(|r| r.json()).map_err(|_| format!("Fabric {version} not found."))?;
            let lver = loaders.first().ok_or_else(|| format!("No Fabric loader for {version}."))?.loader.version.clone();
            let insts: Vec<FabInst> = client
                .get("https://meta.fabricmc.net/v2/versions/installer")
                .send().and_then(|r| r.json()).map_err(|_| "Fabric installer list failed.".to_string())?;
            let iver = insts.first().ok_or("No Fabric installer found.")?.version.clone();
            format!("https://meta.fabricmc.net/v2/versions/loader/{version}/{lver}/{iver}/server/jar")
        }
        "Vanilla" => {
            #[derive(Deserialize)] struct VManifest { versions: Vec<VEntry> }
            #[derive(Deserialize)] struct VEntry { id: String, url: String }
            #[derive(Deserialize)] struct VMeta { downloads: VDownloads }
            #[derive(Deserialize)] struct VDownloads { server: Option<VDl> }
            #[derive(Deserialize)] struct VDl { url: String }
            let man: VManifest = client
                .get("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json")
                .send().and_then(|r| r.json()).map_err(|e| format!("Mojang manifest failed: {e}"))?;
            let entry = man.versions.into_iter().find(|v| v.id == version).ok_or_else(|| format!("Vanilla {version} not found."))?;
            let meta: VMeta = client.get(&entry.url).send().and_then(|r| r.json()).map_err(|e| format!("Version meta failed: {e}"))?;
            meta.downloads.server.ok_or_else(|| format!("No server jar for Vanilla {version}."))?.url
        }
        _ => {
            #[derive(Deserialize)] struct V3Build { downloads: HashMap<String, V3Dl> }
            #[derive(Deserialize)] struct V3Dl { url: String }
            let builds: Vec<V3Build> = client
                .get(format!("https://fill.papermc.io/v3/projects/paper/versions/{version}/builds"))
                .send().and_then(|r| r.json()).map_err(|_| format!("Paper {version} not found."))?;
            builds.first()
                .and_then(|b| b.downloads.get("server:default"))
                .map(|d| d.url.clone())
                .ok_or_else(|| format!("No builds for Paper {version}."))?
        }
    };

    let bytes = client
        .get(&dl_url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| format!("Download failed for {kind} {version}: {e}"))?;
    if bytes.len() < 10_000 {
        return Err(format!("Downloaded file for {kind} {version} was invalid."));
    }
    let part = folder.join("server.jar.part");
    fs::write(&part, &bytes).map_err(|e| format!("Write failed: {e}"))?;
    fs::rename(&part, folder.join("server.jar")).map_err(|e| format!("Rename failed: {e}"))?;
    let eula = folder.join("eula.txt");
    if !eula.exists() {
        let _ = fs::write(&eula, "eula=true\n");
    }
    Ok(format!("Downloaded {kind} {version} server.jar"))
}

fn resolve_java_exe() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        for base in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
            r"C:\Program Files\Microsoft",
        ] {
            if let Ok(entries) = fs::read_dir(base) {
                let mut candidates: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        name.contains("21") || name.contains("22") || name.contains("23") || name.contains("24") || name.contains("25")
                    })
                    .map(|p| p.join("bin").join("java.exe"))
                    .filter(|j| j.exists())
                    .collect();
                candidates.sort();
                if let Some(best) = candidates.pop() {
                    return best;
                }
            }
        }
    }
    PathBuf::from("java")
}

fn spawn_server_idx(app: &mut AppData, idx: usize) -> Result<String, String> {
    if app.procs.contains_key(&idx) {
        return Ok("Server is already running.".into());
    }
    if app.downloading.contains(&idx) {
        return Err("Server jar download is still in progress — please wait a few seconds.".into());
    }
    let server = app.config.servers.get(idx).cloned().ok_or("Server not found.")?;
    let eula = Path::new(&server.folder).join("eula.txt");
    if !eula.exists() {
        let _ = fs::write(&eula, "eula=true\n");
    }
    let jar = Path::new(&server.folder).join("server.jar");
    app.crash_hints.remove(&idx);
    if !jar.exists() {
        app.consoles.entry(idx).or_default().push(format!("[GLS] server.jar missing — auto-downloading {} {}...", server.kind, server.version));
        download_server_jar(Path::new(&server.folder), &server.kind, &server.version)?;
        app.consoles.entry(idx).or_default().push(format!("[GLS] Downloaded {} {} server.jar!", server.kind, server.version));
    }

    let mut cmd = Command::new(resolve_java_exe());
    cmd.current_dir(&server.folder)
        .arg(format!("-Xms{}G", server.ram_gb.max(1)))
        .arg(format!("-Xmx{}G", server.ram_gb.max(1)))
        .args(["-jar", "server.jar", "--nogui"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    match cmd.spawn() {
        Ok(mut child) => {
            let (tx, rx) = mpsc::channel();
            if let Some(out) = child.stdout.take() {
                let tx_o = tx.clone();
                thread::spawn(move || {
                    for line in BufReader::new(out).lines().map_while(Result::ok) {
                        let _ = tx_o.send(line);
                    }
                });
            }
            if let Some(err) = child.stderr.take() {
                thread::spawn(move || {
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        let _ = tx.send(line);
                    }
                });
            }
            let log_buf = app.consoles.entry(idx).or_default();
            log_buf.clear();
            log_buf.push(format!("[GLS] Starting {} ({} GB RAM)...", server.name, server.ram_gb));
            app.players.insert(idx, Vec::new());
            app.procs.insert(
                idx,
                RunningProc {
                    child,
                    rx,
                    started: Instant::now(),
                    manual_stop: false,
                },
            );
            Ok(format!("Starting {}...", server.name))
        }
        Err(e) => Err(format!("Failed to start Java: {e}")),
    }
}

fn find_external_server(system: &mut System, folder: &str, port: u16) -> Option<(sysinfo::Pid, f32, f64)> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(25)).is_err() {
        return None;
    }
    system.refresh_processes(ProcessesToUpdate::All, true);
    let target_norm = folder.trim_end_matches(['\\', '/']).to_lowercase();
    let cores = system.cpus().len().max(1) as f32;
    for (pid, proc_) in system.processes() {
        let pname = proc_.name().to_string_lossy().to_lowercase();
        if !pname.contains("java") { continue; }
        if let Some(cwd) = proc_.cwd() {
            let cwd_norm = cwd.to_string_lossy()
                .trim_start_matches(r"\\?\")
                .trim_end_matches(['\\', '/'])
                .to_lowercase();
            if cwd_norm == target_norm {
                return Some((
                    *pid,
                    (proc_.cpu_usage() / cores).clamp(0.0, 100.0),
                    proc_.memory() as f64 / 1024.0 / 1024.0 / 1024.0,
                ));
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile", "-Command",
            &format!("(Get-NetTCPConnection -LocalPort {port} -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1).OwningProcess")
        ]);
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        if let Ok(out) = cmd.output() {
            if let Ok(pid_num) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                let pid = sysinfo::Pid::from_u32(pid_num);
                if let Some(proc_) = system.process(pid) {
                    return Some((
                        pid,
                        (proc_.cpu_usage() / cores).clamp(0.0, 100.0),
                        proc_.memory() as f64 / 1024.0 / 1024.0 / 1024.0,
                    ));
                }
            }
        }
    }
    None
}

#[tauri::command]
fn get_state(state: State<SharedState>) -> UiState {
    let mut app = state.0.lock().unwrap();
    app.poll_all();
    app.system.refresh_memory();

    let sel = app.config.selected;
    let port = app.selected().map(|s| read_server_port(&s.folder)).unwrap_or(25565);
    let sel_folder = app.selected().map(|s| s.folder.clone()).unwrap_or_default();
    let mut is_running = app.procs.contains_key(&sel);
    let mut run_indices: Vec<usize> = app.procs.keys().copied().collect();

    let (cpu_pct, mem_used_gb, uptime) = if let Some(rp) = app.procs.get(&sel) {
        let pid = sysinfo::Pid::from_u32(rp.child.id());
        let up = fmt_uptime(Some(rp.started));
        app.system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        if let Some(proc_) = app.system.process(pid) {
            let cores = app.system.cpus().len().max(1) as f32;
            (
                (proc_.cpu_usage() / cores).clamp(0.0, 100.0),
                proc_.memory() as f64 / 1024.0 / 1024.0 / 1024.0,
                up,
            )
        } else {
            (0.0, 0.0, up)
        }
    } else if !sel_folder.is_empty() {
        let now_scan = Instant::now();
        let cached = app.last_ext_scan.get(&sel).and_then(|(t, res)| {
            if now_scan.duration_since(*t) < Duration::from_secs(4) { Some(res.clone()) } else { None }
        });
        let ext_res = match cached {
            Some(r) => r,
            None => {
                let r = find_external_server(&mut app.system, &sel_folder, port)
                    .map(|(pid, c, m)| (pid.as_u32(), c, m));
                app.last_ext_scan.insert(sel, (now_scan, r));
                r
            }
        };
        if let Some((_pid, c, m)) = ext_res {
            is_running = true;
            if !run_indices.contains(&sel) { run_indices.push(sel); }
            (c, m, "External (Running)".into())
        } else {
            (0.0, 0.0, "00:00:00".into())
        }
    } else {
        (0.0, 0.0, "00:00:00".into())
    };

    app.networks.refresh(true);
    let (mut rx_total, mut tx_total) = (0u64, 0u64);
    for (_, data) in &app.networks {
        rx_total = rx_total.saturating_add(data.total_received());
        tx_total = tx_total.saturating_add(data.total_transmitted());
    }
    let now = Instant::now();
    let (rx_rate, tx_rate) = if let Some((prx, ptx, prev_t)) = app.last_net {
        let dt = now.duration_since(prev_t).as_secs_f64().max(0.2);
        (
            rx_total.saturating_sub(prx) as f64 / dt,
            tx_total.saturating_sub(ptx) as f64 / dt,
        )
    } else {
        (0.0, 0.0)
    };
    app.last_net = Some((rx_total, tx_total, now));

    let physical_ram_gb = ((app.system.total_memory().saturating_add(512 * 1024 * 1024) / 1024 / 1024 / 1024).max(1)).min(256) as u8;
    let free_ram_gb = app.system.available_memory() as f64 / 1024.0 / 1024.0 / 1024.0;
    let safe_ram_gb = physical_ram_gb.saturating_sub(6).max(1);
    let cpu_cores = app.system.cpus().len().max(1);

    let tunnel_remaining_secs = if app.tunnel_is_pinggy && app.tunnel_child.is_some() {
        app.tunnel_started.map(|t| (3600i64 - t.elapsed().as_secs() as i64).max(0)).unwrap_or(3600)
    } else {
        -1
    };

    UiState {
        servers: app.config.servers.clone(),
        selected: sel,
        running: is_running,
        running_indices: run_indices,
        address: {
            let has_gls_host = fs::read_to_string(r"C:\Windows\System32\drivers\etc\hosts")
                .map(|t| t.lines().any(|l| !l.trim_start().starts_with('#') && l.split_whitespace().any(|w| w.eq_ignore_ascii_case("gls"))))
                .unwrap_or(false);
            if has_gls_host { format!("gls:{port}") } else { format!("localhost:{port}") }
        },
        uptime,
        cpu_pct,
        mem_used_gb,
        physical_ram_gb,
        free_ram_gb,
        safe_ram_gb,
        cpu_cores,
        net_rx_text: fmt_rate(rx_rate),
        net_tx_text: fmt_rate(tx_rate),
        net_kbps: ((rx_rate + tx_rate) / 1024.0) as f32,
        console: app.consoles.get(&sel).cloned().unwrap_or_default(),
        players: app.players.get(&sel).cloned().unwrap_or_default(),
        tunnel_running: app.tunnel_child.is_some(),
        tunnel_address: app.tunnel_address.clone(),
        tunnel_claim_url: app.tunnel_claim_url.clone(),
        tunnel_logs: app.tunnel_logs.clone(),
        tunnel_remaining_secs,
        tunnel_auto_reconnect: app.tunnel_auto_reconnect,
        crash_hint: app.crash_hints.get(&sel).cloned().unwrap_or_default(),
        custom_prefix: app.config.settings.custom_prefix.clone(),
    }
}

#[tauri::command]
fn select_server(state: State<SharedState>, index: usize) {
    let mut app = state.0.lock().unwrap();
    if index < app.config.servers.len() {
        app.config.selected = index;
        save_config(&app.config);
    }
}

fn shift_map_after_remove<T>(map: &mut HashMap<usize, T>, removed: usize) {
    let old = std::mem::take(map);
    for (k, v) in old {
        if k < removed {
            map.insert(k, v);
        } else if k > removed {
            map.insert(k - 1, v);
        }
    }
}

fn shift_set_after_remove(set: &mut HashSet<usize>, removed: usize) {
    let old = std::mem::take(set);
    for k in old {
        if k < removed {
            set.insert(k);
        } else if k > removed {
            set.insert(k - 1);
        }
    }
}

#[tauri::command]
fn remove_server(state: State<SharedState>, index: usize, delete_files: bool) -> String {
    let mut app = state.0.lock().unwrap();
    if index >= app.config.servers.len() {
        return "Server not found.".into();
    }
    if app.procs.contains_key(&index) {
        return "Stop the server first before deleting!".into();
    }
    if app.downloading.contains(&index) {
        return "Wait for server.jar download to finish first!".into();
    }
    let srv = app.config.servers.remove(index);
    shift_map_after_remove(&mut app.procs, index);
    shift_map_after_remove(&mut app.consoles, index);
    shift_map_after_remove(&mut app.players, index);
    shift_map_after_remove(&mut app.last_sched_backup, index);
    shift_map_after_remove(&mut app.last_sched_restart, index);
    shift_map_after_remove(&mut app.crash_hints, index);
    shift_map_after_remove(&mut app.last_ext_scan, index);
    shift_set_after_remove(&mut app.downloading, index);
    shift_set_after_remove(&mut app.sched_restarting, index);
    if app.config.selected == index && !app.config.servers.is_empty() {
        app.config.selected = index.min(app.config.servers.len() - 1);
    } else if app.config.selected > index {
        app.config.selected -= 1;
    } else if app.config.servers.is_empty() {
        app.config.selected = 0;
    }
    save_config(&app.config);
    if delete_files {
        let p = Path::new(&srv.folder);
        if p.exists() {
            if let Err(e) = fs::remove_dir_all(p) {
                return format!("Removed '{}' from list, but folder delete failed: {e}", srv.name);
            }
        }
        return format!("Permanently deleted '{}' and all its files!", srv.name);
    }
    format!("Removed '{}' from list (files kept).", srv.name)
}

#[tauri::command]
fn start_all_servers(state: State<SharedState>) -> String {
    let mut app = state.0.lock().unwrap();
    let count = app.config.servers.len();
    let mut started = 0usize;
    for i in 0..count {
        if !app.procs.contains_key(&i) && spawn_server_idx(&mut app, i).is_ok() {
            started += 1;
        }
    }
    format!("Started {started} server(s).")
}

#[tauri::command]
fn stop_all_servers(state: State<SharedState>) -> String {
    let mut app = state.0.lock().unwrap();
    let keys: Vec<usize> = app.procs.keys().copied().collect();
    let mut stopped = 0usize;
    for idx in keys {
        if let Some(rp) = app.procs.get_mut(&idx) {
            rp.manual_stop = true;
            if let Some(stdin) = &mut rp.child.stdin {
                let _ = writeln!(stdin, "stop");
                stopped += 1;
            }
        }
    }
    format!("Sent stop to {stopped} running server(s).")
}

#[tauri::command]
fn toggle_auto_restart(state: State<SharedState>, enabled: bool) -> String {
    let mut app = state.0.lock().unwrap();
    let idx = app.config.selected;
    if let Some(s) = app.config.servers.get_mut(idx) {
        s.auto_restart = enabled;
        save_config(&app.config);
        return if enabled { "Auto-Restart on Crash: ON".into() } else { "Auto-Restart on Crash: OFF".into() };
    }
    "No server selected.".into()
}

#[tauri::command]
fn read_server_props(state: State<SharedState>) -> Result<ServerProps, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let prop_path = Path::new(&server.folder).join("server.properties");
    let text = fs::read_to_string(&prop_path).unwrap_or_default();
    let mut map = HashMap::new();
    for line in text.lines() {
        if !line.starts_with('#') {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    Ok(ServerProps {
        port: map.get("server-port").cloned().unwrap_or_else(|| "25565".into()),
        motd: map.get("motd").cloned().unwrap_or_else(|| "A Minecraft Server".into()),
        max_players: map.get("max-players").cloned().unwrap_or_else(|| "20".into()),
        gamemode: map.get("gamemode").cloned().unwrap_or_else(|| "survival".into()),
        difficulty: map.get("difficulty").cloned().unwrap_or_else(|| "easy".into()),
        online_mode: map.get("online-mode").map(|v| v == "true").unwrap_or(true),
        pvp: map.get("pvp").map(|v| v == "true").unwrap_or(true),
        white_list: map.get("white-list").map(|v| v == "true").unwrap_or(false),
        resource_pack: map.get("resource-pack").cloned().unwrap_or_default(),
        resource_pack_sha1: map.get("resource-pack-sha1").cloned().unwrap_or_default(),
        require_resource_pack: map.get("require-resource-pack").map(|v| v == "true").unwrap_or(false),
    })
}

#[tauri::command]
fn write_server_props(state: State<SharedState>, props: ServerProps) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let prop_path = Path::new(&server.folder).join("server.properties");
    let text = fs::read_to_string(&prop_path).unwrap_or_default();
    let updates: Vec<(&str, String)> = vec![
        ("server-port", props.port),
        ("motd", props.motd),
        ("max-players", props.max_players),
        ("gamemode", props.gamemode),
        ("difficulty", props.difficulty),
        ("online-mode", props.online_mode.to_string()),
        ("pvp", props.pvp.to_string()),
        ("white-list", props.white_list.to_string()),
        ("resource-pack", props.resource_pack),
        ("resource-pack-sha1", props.resource_pack_sha1),
        ("require-resource-pack", props.require_resource_pack.to_string()),
    ];
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    for (k, v) in &updates {
        let prefix = format!("{k}=");
        if let Some(line) = lines.iter_mut().find(|l| l.starts_with(&prefix)) {
            *line = format!("{k}={v}");
        } else {
            lines.push(format!("{k}={v}"));
        }
    }
    fs::write(&prop_path, lines.join("\n")).map_err(|e| e.to_string())?;
    Ok("server.properties updated! Restart server to apply.".into())
}

#[tauri::command]
fn toggle_server_prop_bool(state: State<SharedState>, key: String, value: bool) -> Result<String, String> {
    let allowed = ["online-mode", "pvp", "white-list"];
    if !allowed.contains(&key.as_str()) {
        return Err("Unsupported property key.".into());
    }
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let prop_path = Path::new(&server.folder).join("server.properties");
    let text = fs::read_to_string(&prop_path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let v = if value { "true" } else { "false" };
    if let Some(line) = lines.iter_mut().find(|l| l.starts_with(&format!("{key}="))) {
        *line = format!("{key}={v}");
    } else {
        lines.push(format!("{key}={v}"));
    }
    fs::write(&prop_path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(format!("{key}={v} saved!"))
}

#[derive(Serialize, Deserialize, Clone)]
struct WhitelistEntry {
    uuid: String,
    name: String,
}

#[tauri::command]
fn list_whitelist(state: State<SharedState>) -> Vec<WhitelistEntry> {
    let app = state.0.lock().unwrap();
    let Some(s) = app.selected() else { return vec![]; };
    let path = Path::new(&s.folder).join("whitelist.json");
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[tauri::command]
fn add_whitelist(state: State<SharedState>, name: String) -> Result<String, String> {
    let clean = name.trim().to_string();
    if clean.is_empty() || clean.len() > 16 || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Invalid Minecraft username.".into());
    }
    let mut app = state.0.lock().unwrap();
    let idx = app.config.selected;
    if let Some(rp) = app.procs.get_mut(&idx) {
        if let Some(stdin) = &mut rp.child.stdin {
            let _ = writeln!(stdin, "whitelist add {clean}");
            let _ = stdin.flush();
        }
    }
    let server = app.selected().ok_or("No server selected.")?;
    let path = Path::new(&server.folder).join("whitelist.json");
    let mut list: Vec<WhitelistEntry> = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if !list.iter().any(|w| w.name.eq_ignore_ascii_case(&clean)) {
        list.push(WhitelistEntry { uuid: "00000000-0000-0000-0000-000000000000".into(), name: clean.clone() });
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())?;
    }
    Ok(format!("Added {clean} to whitelist!"))
}

#[tauri::command]
fn remove_whitelist(state: State<SharedState>, name: String) -> Result<String, String> {
    let clean = name.trim().to_string();
    let mut app = state.0.lock().unwrap();
    let idx = app.config.selected;
    if let Some(rp) = app.procs.get_mut(&idx) {
        if let Some(stdin) = &mut rp.child.stdin {
            let _ = writeln!(stdin, "whitelist remove {clean}");
            let _ = stdin.flush();
        }
    }
    let server = app.selected().ok_or("No server selected.")?;
    let path = Path::new(&server.folder).join("whitelist.json");
    let mut list: Vec<WhitelistEntry> = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    list.retain(|w| !w.name.eq_ignore_ascii_case(&clean));
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(format!("Removed {clean} from whitelist."))
}

#[tauri::command]
fn list_installed_plugins(state: State<SharedState>) -> Vec<PluginItem> {
    let app = state.0.lock().unwrap();
    let Some(server) = app.selected() else { return vec![]; };
    let base = Path::new(&server.folder).join(if server.kind == "Fabric" { "mods" } else { "plugins" });
    let mut out = Vec::new();
    for (dir, enabled) in [(base.clone(), true), (base.join("disabled"), false)] {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.to_lowercase().ends_with(".jar") {
                    let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                    out.push(PluginItem { name, enabled, size });
                }
            }
        }
    }
    out.sort_by(|a, b| b.enabled.cmp(&a.enabled).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[tauri::command]
fn toggle_plugin(state: State<SharedState>, name: String, enable: bool) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let base = Path::new(&server.folder).join(if server.kind == "Fabric" { "mods" } else { "plugins" });
    let dis = base.join("disabled");
    let _ = fs::create_dir_all(&dis);
    let (src, dst) = if enable { (dis.join(&name), base.join(&name)) } else { (base.join(&name), dis.join(&name)) };
    fs::rename(&src, &dst).map_err(|e| format!("Failed (stop server if locked): {e}"))?;
    Ok(if enable { format!("Enabled {name}") } else { format!("Disabled {name}") })
}

fn move_to_bin(server_name: &str, category: &str, target: &Path) -> Result<PathBuf, String> {
    if !target.exists() { return Err("Target does not exist.".into()); }
    let safe_srv: String = server_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let bin_dir = app_root().join("Bin").join(safe_srv).join(category);
    fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let fname = target.file_name().ok_or("Invalid filename.")?.to_string_lossy();
    let dest = bin_dir.join(format!("{stamp}_{fname}"));
    if fs::rename(target, &dest).is_ok() {
        return Ok(dest);
    }
    if target.is_dir() {
        copy_dir_all(target, &dest).map_err(|e| format!("Failed (stop server if locked): {e}"))?;
        fs::remove_dir_all(target).map_err(|e| format!("Failed to remove original (stop server if locked): {e}"))?;
    } else {
        fs::copy(target, &dest).map_err(|e| format!("Failed (stop server if locked): {e}"))?;
        fs::remove_file(target).map_err(|e| format!("Failed to remove original (stop server if locked): {e}"))?;
    }
    Ok(dest)
}

#[tauri::command]
fn open_bin_folder(state: State<SharedState>) {
    let app = state.0.lock().unwrap();
    if let Some(s) = app.selected() {
        let safe_srv: String = s.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let bin_dir = app_root().join("Bin").join(safe_srv);
        let _ = fs::create_dir_all(&bin_dir);
        let _ = Command::new("explorer").arg(&bin_dir).spawn();
    }
}

#[tauri::command]
fn delete_plugin(state: State<SharedState>, name: String, enabled: bool) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let base = Path::new(&server.folder).join(if server.kind == "Fabric" { "mods" } else { "plugins" });
    let target = if enabled { base.join(&name) } else { base.join("disabled").join(&name) };
    move_to_bin(&server.name, "plugins", &target)?;
    Ok(format!("Moved {name} to Bin"))
}

#[tauri::command]
async fn fetch_live_versions(kind: Option<String>) -> Vec<String> {
    let k = kind.unwrap_or_else(|| "Paper".into());
    tauri::async_runtime::spawn_blocking(move || {
        let fallback = || vec![
            "1.21.11","1.21.10","1.21.8","1.21.4","1.21.1",
            "1.20.6","1.20.4","1.19.4","1.18.2","1.17.1","1.16.5","1.12.2","1.8.8"
        ].into_iter().map(String::from).collect();

        let Ok(client) = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(8)).build() else {
            return fallback();
        };
        match k.as_str() {
            "Purpur" => {
                if let Ok(val) = client.get("https://api.purpurmc.org/v2/purpur").send().and_then(|r| r.json::<serde_json::Value>()) {
                    if let Some(arr) = val.get("versions").and_then(|v| v.as_array()) {
                        let mut out: Vec<String> = arr.iter().filter_map(|x| x.as_str().map(String::from)).collect();
                        out.reverse();
                        if !out.is_empty() { return out; }
                    }
                }
                fallback()
            }
            "Fabric" => {
                if let Ok(arr) = client.get("https://meta.fabricmc.net/v2/versions/game").send().and_then(|r| r.json::<Vec<serde_json::Value>>()) {
                    let out: Vec<String> = arr.iter()
                        .filter(|v| v.get("stable").and_then(|s| s.as_bool()).unwrap_or(false))
                        .filter_map(|v| v.get("version").and_then(|s| s.as_str()).map(String::from))
                        .collect();
                    if !out.is_empty() { return out; }
                }
                fallback()
            }
            "Vanilla" => {
                if let Ok(val) = client.get("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json").send().and_then(|r| r.json::<serde_json::Value>()) {
                    if let Some(arr) = val.get("versions").and_then(|v| v.as_array()) {
                        let out: Vec<String> = arr.iter()
                            .filter(|v| v.get("type").and_then(|t| t.as_str()) == Some("release"))
                            .filter_map(|v| v.get("id").and_then(|s| s.as_str()).map(String::from))
                            .collect();
                        if !out.is_empty() { return out; }
                    }
                }
                fallback()
            }
            _ => {
                let Ok(val) = client.get("https://fill.papermc.io/v3/projects/paper").send().and_then(|r| r.json::<serde_json::Value>()) else {
                    return fallback();
                };
                let Some(obj) = val.get("versions").and_then(|v| v.as_object()) else {
                    return fallback();
                };
                let mut all: Vec<String> = Vec::new();
                for (_group, arr) in obj {
                    if let Some(items) = arr.as_array() {
                        for it in items {
                            if let Some(s) = it.as_str() {
                                if !s.contains("-rc") && !s.contains("-pre") {
                                    all.push(s.to_string());
                                }
                            }
                        }
                    }
                }
                let parse_ver = |s: &str| -> (u32, u32, u32) {
                    let mut p = s.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
                    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
                };
                all.sort_by(|a, b| parse_ver(b).cmp(&parse_ver(a)));
                if all.is_empty() { fallback() } else { all }
            }
        }
    }).await.unwrap_or_default()
}

fn find_free_port(servers: &[Server]) -> u16 {
    let mut used: Vec<u16> = Vec::new();
    for s in servers {
        if let Ok(t) = fs::read_to_string(Path::new(&s.folder).join("server.properties")) {
            if let Some(p) = t.lines().find_map(|l| l.strip_prefix("server-port=").and_then(|v| v.trim().parse::<u16>().ok())) {
                used.push(p);
            }
        }
    }
    for p in std::iter::once(25565).chain(50000..=59999) {
        if !used.contains(&p) && std::net::TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return p;
        }
    }
    25565
}

fn call_gls_worker(payload: serde_json::Value) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(12)).build().map_err(|e| e.to_string())?;
    let resp: serde_json::Value = client
        .post("https://gls-dns.gaminggalaxyofficial121.workers.dev/")
        .json(&payload)
        .send()
        .map_err(|e| format!("Network error: {e}"))?
        .json()
        .map_err(|e| format!("Invalid server response: {e}"))?;
    if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        Ok(())
    } else {
        Err(resp.get("error").and_then(|v| v.as_str()).unwrap_or("Worker request failed.").to_string())
    }
}

fn sync_gls_worker_srv(prefix: &str, target_host: &str, port: u16, owner: &str) -> Result<(), String> {
    call_gls_worker(serde_json::json!({
        "action": "update",
        "prefix": prefix,
        "target": target_host,
        "port": port,
        "owner": owner
    }))
}

#[tauri::command]
async fn set_custom_prefix(state: State<'_, SharedState>, prefix: String) -> Result<String, String> {
    let clean = prefix.trim().to_lowercase();
    let valid = clean.len() >= 3 && clean.len() <= 20
        && clean.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !clean.starts_with('-') && !clean.ends_with('-')
        && !["www", "play", "admin", "api", "mail", "gls", "ns1", "ns2"].contains(&clean.as_str());
    if !valid {
        return Err("Use 3-20 lowercase letters, numbers, or hyphens (e.g. rahul, smp1).".into());
    }
    let owner = {
        let app = state.0.lock().unwrap();
        if !app.config.settings.custom_prefix.is_empty() {
            return Err("You already have a locked Custom IP! Click 'Unbind my IP' first.".into());
        }
        app.config.device_id.clone()
    };
    let c_clone = clean.clone();
    tauri::async_runtime::spawn_blocking(move || {
        call_gls_worker(serde_json::json!({
            "action": "claim",
            "prefix": c_clone,
            "owner": owner
        }))
    }).await.map_err(|e| e.to_string())??;

    let mut app = state.0.lock().unwrap();
    app.config.settings.custom_prefix = clean.clone();
    app.cf_last_synced.clear();
    save_config(&app.config);
    Ok(format!("Locked Custom IP: {clean}.galaxylocalserver.dpdns.org"))
}

#[tauri::command]
async fn unbind_custom_prefix(state: State<'_, SharedState>) -> Result<String, String> {
    let (cur, owner) = {
        let app = state.0.lock().unwrap();
        let cur = app.config.settings.custom_prefix.trim().to_lowercase();
        if cur.is_empty() {
            return Ok("No Custom IP is currently bound.".into());
        }
        (cur, app.config.device_id.clone())
    };
    let cur_c = cur.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        call_gls_worker(serde_json::json!({
            "action": "unbind",
            "prefix": cur_c,
            "owner": owner
        }))
    }).await;

    let mut app = state.0.lock().unwrap();
    app.config.settings.custom_prefix.clear();
    app.cf_last_synced.clear();
    if app.tunnel_address.ends_with(".galaxylocalserver.dpdns.org") {
        app.tunnel_address.clear();
    }
    save_config(&app.config);
    Ok(format!("Unbound '{cur}.galaxylocalserver.dpdns.org'! You can now claim a new IP."))
}

fn sync_cloudflare_srv(zone_id: &str, token: &str, domain: &str, target_host: &str, port: u16) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(12)).build().map_err(|e| e.to_string())?;
    let srv_name = format!("_minecraft._tcp.{domain}");
    let list_url = format!("https://api.cloudflare.com/client/v4/zones/{zone_id}/dns_records?type=SRV&name={srv_name}");
    let list_res: serde_json::Value = client
        .get(&list_url)
        .bearer_auth(token)
        .send()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;
    let existing_id = list_res
        .get("result")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .and_then(|x| x.get("id"))
        .and_then(|id| id.as_str())
        .map(String::from);
    let body = serde_json::json!({
        "type": "SRV",
        "name": srv_name,
        "data": {
            "service": "_minecraft",
            "proto": "_tcp",
            "name": domain,
            "priority": 0,
            "weight": 5,
            "port": port,
            "target": target_host
        },
        "ttl": 60
    });
    if let Some(rec_id) = existing_id {
        let put_url = format!("https://api.cloudflare.com/client/v4/zones/{zone_id}/dns_records/{rec_id}");
        client.put(&put_url).bearer_auth(token).json(&body).send().map_err(|e| e.to_string())?;
    } else {
        let post_url = format!("https://api.cloudflare.com/client/v4/zones/{zone_id}/dns_records");
        client.post(&post_url).bearer_auth(token).json(&body).send().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn spawn_pinggy_tunnel(app: &mut AppData) -> Result<String, String> {
    if let Some(mut tc) = app.tunnel_child.take() {
        let _ = tc.kill();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/IM", "playit.exe", "/F"]).creation_flags(0x08000000).status();
        let _ = Command::new("taskkill").args(["/IM", "playitd.exe", "/F"]).creation_flags(0x08000000).status();
    }
    app.tunnel_rx = None;
    app.cf_last_synced.clear();
    let port: String = app
        .selected()
        .and_then(|s| fs::read_to_string(Path::new(&s.folder).join("server.properties")).ok())
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("server-port=").map(|v| v.trim().to_string())))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "25565".into());

    let root = app_root();
    let _ = fs::create_dir_all(&root);
    let askpass = root.join("empty_askpass.bat");
    let _ = fs::write(&askpass, "@echo off\r\necho.\r\n");

    let sys_ssh = PathBuf::from(r"C:\Windows\System32\OpenSSH\ssh.exe");
    let ssh_bin = if sys_ssh.exists() { sys_ssh } else { PathBuf::from("ssh") };
    let mut cmd = Command::new(&ssh_bin);
    cmd.args([
        "-T",
        "-o", "StrictHostKeyChecking=no",
        "-o", "UserKnownHostsFile=NUL",
        "-o", "PubkeyAuthentication=no",
        "-o", "ConnectTimeout=15",
        "-o", "ServerAliveInterval=30",
        "-o", "ServerAliveCountMax=3",
        "-p", "443",
        &format!("-R0:127.0.0.1:{port}"),
        "tcp@free.pinggy.io",
    ])
    .env("SSH_ASKPASS", &askpass)
    .env("SSH_ASKPASS_REQUIRE", "force")
    .env("DISPLAY", "1")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let (tx, rx) = mpsc::channel();
            if let Some(out) = child.stdout.take() {
                let tx1 = tx.clone();
                thread::spawn(move || { for l in BufReader::new(out).lines().map_while(Result::ok) { let _ = tx1.send(l); } });
            }
            if let Some(err) = child.stderr.take() {
                thread::spawn(move || { for l in BufReader::new(err).lines().map_while(Result::ok) { let _ = tx.send(l); } });
            }
            app.tunnel_logs.clear();
            app.tunnel_address.clear();
            app.tunnel_claim_url.clear();
            app.tunnel_logs.push(format!("[GLS] Starting Defender-safe OpenSSH instant tunnel for localhost:{port}..."));
            app.tunnel_child = Some(child);
            app.tunnel_rx = Some(rx);
            app.tunnel_started = Some(Instant::now());
            app.tunnel_is_pinggy = true;
            Ok("Instant Public IP starting (no login needed)...".into())
        }
        Err(e) => Ok(format!("Failed to launch Windows OpenSSH (ssh.exe): {e}")),
    }
}

#[tauri::command]
async fn start_instant_tunnel(state: State<'_, SharedState>) -> Result<String, String> {
    let mut app = state.0.lock().unwrap();
    spawn_pinggy_tunnel(&mut app)
}

#[tauri::command]
fn toggle_tunnel_autoreconnect(state: State<SharedState>, enabled: bool) -> String {
    let mut app = state.0.lock().unwrap();
    app.tunnel_auto_reconnect = enabled;
    if enabled { "Pinggy Auto-Reconnect: ON".into() } else { "Pinggy Auto-Reconnect: OFF".into() }
}

#[tauri::command]
async fn start_tunnel(state: State<'_, SharedState>) -> Result<String, String> {
    {
        let mut app = state.0.lock().unwrap();
        if let Some(mut tc) = app.tunnel_child.take() {
            let _ = tc.kill();
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("taskkill").args(["/IM", "playit.exe", "/F"]).creation_flags(0x08000000).status();
            let _ = Command::new("taskkill").args(["/IM", "playitd.exe", "/F"]).creation_flags(0x08000000).status();
        }
        app.tunnel_rx = None;
        app.tunnel_address.clear();
        app.tunnel_claim_url.clear();
        app.tunnel_started = None;
        app.tunnel_is_pinggy = false;
        app.tunnel_claim_opened = false;
        app.tunnel_logs.clear();
        app.tunnel_logs.push("[Tunnel] Stopped previous tunnel. Preparing Playit.gg...".into());
    }
    let playit_exe = app_root().join("playit.exe");
    if !playit_exe.exists() {
        let pe = playit_exe.clone();
        let dl_err = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            let _ = fs::create_dir_all(app_root());
            let client = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(180)).build().map_err(|e| e.to_string())?;
            let url = "https://github.com/playit-cloud/playit-agent/releases/latest/download/playit-windows-x86_64-signed.exe";
            let bytes = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| format!("Failed to download playit.exe: {e}"))?;
            let part = app_root().join("playit.exe.part");
            fs::write(&part, &bytes).map_err(|e| format!("Failed to save playit.exe: {e}"))?;
            fs::rename(&part, &pe).map_err(|e| format!("Failed to finalize playit.exe: {e}"))?;
            Ok(())
        }).await.map_err(|e| e.to_string())?;
        if let Err(e) = dl_err {
            return Ok(e);
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/IM", "playit.exe", "/F"]).creation_flags(0x08000000).status();
        let _ = Command::new("taskkill").args(["/IM", "playitd.exe", "/F"]).creation_flags(0x08000000).status();
    }
    let mut cmd = Command::new(&playit_exe);
    cmd.current_dir(app_root())
        .arg("--stdout")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let (tx, rx) = mpsc::channel();
            if let Some(out) = child.stdout.take() {
                let tx_o = tx.clone();
                thread::spawn(move || {
                    for line in BufReader::new(out).lines().map_while(Result::ok) {
                        let _ = tx_o.send(line);
                    }
                });
            }
            if let Some(err) = child.stderr.take() {
                thread::spawn(move || {
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        let _ = tx.send(line);
                    }
                });
            }
            let mut app = state.0.lock().unwrap();
            app.tunnel_logs.clear();
            app.tunnel_logs.push("[Tunnel] Starting Playit.gg public tunnel...".into());
            app.tunnel_child = Some(child);
            app.tunnel_rx = Some(rx);
            app.tunnel_started = None;
            app.tunnel_is_pinggy = false;
            Ok("Public tunnel starting...".into())
        }
        Err(e) => Ok(format!("Failed to launch playit.exe: {e}")),
    }
}

#[tauri::command]
fn stop_tunnel(state: State<SharedState>) -> String {
    let mut app = state.0.lock().unwrap();
    let had_child = app.tunnel_child.is_some();
    if let Some(mut tc) = app.tunnel_child.take() {
        let _ = tc.kill();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/IM", "playit.exe", "/F"]).creation_flags(0x08000000).status();
    }
    if had_child {
        app.tunnel_rx = None;
        app.tunnel_address.clear();
        app.tunnel_claim_url.clear();
        app.tunnel_started = None;
        app.tunnel_is_pinggy = false;
        app.tunnel_logs.push("[Tunnel] Stopped.".into());
        "Public tunnel stopped.".into()
    } else {
        "Tunnel is not running.".into()
    }
}

#[tauri::command]
fn hide_to_tray(window: tauri::WebviewWindow) {
    let _ = window.hide();
}

#[derive(Serialize)]
struct UpdateCheckRes {
    current: String,
    latest: String,
    has_update: bool,
    download_url: String,
    message: String,
}

#[tauri::command]
async fn check_app_update() -> UpdateCheckRes {
    let current = env!("CARGO_PKG_VERSION").to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let repo = "gaminggalaxyofficial121-prog/GLS";
        let Ok(client) = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(8)).build() else {
            return UpdateCheckRes { current: current.clone(), latest: current, has_update: false, download_url: String::new(), message: "Network error.".into() };
        };
        #[derive(Deserialize)] struct GhAsset { name: String, browser_download_url: String }
        #[derive(Deserialize)] struct GhRel { tag_name: String, html_url: String, assets: Vec<GhAsset> }
        let Ok(resp) = client.get(format!("https://api.github.com/repos/{repo}/releases/latest")).send() else {
            return UpdateCheckRes { current: current.clone(), latest: current, has_update: false, download_url: String::new(), message: "Could not reach GitHub Releases.".into() };
        };
        if resp.status().as_u16() == 404 {
            return UpdateCheckRes { current: current.clone(), latest: current.clone(), has_update: false, download_url: String::new(), message: format!("No public release published yet (v{current}).") };
        }
        if !resp.status().is_success() {
            return UpdateCheckRes { current: current.clone(), latest: current.clone(), has_update: false, download_url: String::new(), message: format!("Update check failed (HTTP {}).", resp.status().as_u16()) };
        }
        let Ok(rel) = resp.json::<GhRel>() else {
            return UpdateCheckRes { current: current.clone(), latest: current.clone(), has_update: false, download_url: String::new(), message: format!("You are on v{current}.") };
        };
        let latest = rel.tag_name.trim_start_matches('v').to_string();
        let has_update = latest != current && !latest.is_empty();
        let dl = rel.assets.iter().find(|a| a.name.ends_with(".exe")).map(|a| a.browser_download_url.clone()).unwrap_or(rel.html_url);
        let message = if has_update { format!("Update v{latest} available!") } else { format!("Up to date (v{current}).") };
        UpdateCheckRes { current, latest, has_update, download_url: dl, message }
    }).await.unwrap_or_else(|_| UpdateCheckRes { current: "1.0.0".into(), latest: "1.0.0".into(), has_update: false, download_url: String::new(), message: "Check failed.".into() })
}

#[derive(Serialize, Deserialize)]
struct RemotePromo {
    enabled: bool,
    #[serde(default)]
    badge: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    cta_text: String,
    #[serde(default)]
    url: String,
}

#[tauri::command]
async fn fetch_remote_promo() -> Option<RemotePromo> {
    tauri::async_runtime::spawn_blocking(|| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("GLS/1.0")
            .timeout(Duration::from_secs(5))
            .build().ok()?;
        let promo: RemotePromo = client
            .get("https://raw.githubusercontent.com/gaminggalaxyofficial121-prog/GLS/main/ads.json")
            .send().ok()?
            .json().ok()?;
        if promo.enabled { Some(promo) } else { None }
    }).await.ok().flatten()
}

#[tauri::command]
fn open_playit_in_app(url: Option<String>) -> String {
    let target = url.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| "https://playit.gg/account/tunnels".into());
    open_url(target);
    "Opened Playit.gg in your browser (safe mode).".into()
}

#[tauri::command]
fn open_url(url: String) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
    }
}

#[tauri::command]
fn pick_wallpaper() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Wallpaper (Image / Video)", &["png", "jpg", "jpeg", "webp", "gif", "mp4", "webm"])
        .pick_file()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

#[derive(Serialize)]
struct WorldInfo {
    name: String,
    size_mb: f64,
}

fn dir_size(p: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                if m.is_dir() { total += dir_size(&e.path()); } else { total += m.len(); }
            }
        }
    }
    total
}

#[tauri::command]
fn list_worlds(state: State<SharedState>) -> Vec<WorldInfo> {
    let app = state.0.lock().unwrap();
    let Some(s) = app.selected() else { return vec![]; };
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&s.folder) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && p.join("level.dat").exists() {
                let name = e.file_name().to_string_lossy().to_string();
                let size_mb = dir_size(&p) as f64 / 1024.0 / 1024.0;
                out.push(WorldInfo { name, size_mb });
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[tauri::command]
fn import_world_zip(state: State<SharedState>, zip_path: Option<String>) -> String {
    let (folder, sname) = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return "Select a server first.".into(); };
        (s.folder.clone(), s.name.clone())
    };
    let picked = match zip_path {
        Some(p) => PathBuf::from(p),
        None => match rfd::FileDialog::new().add_filter("World ZIP", &["zip"]).pick_file() {
            Some(f) => f,
            None => return "Cancelled.".into(),
        },
    };
    let stem = picked.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "imported_world".into());
    let dest = Path::new(&folder).join(&stem);
    let mut moved_old = false;
    if dest.exists() {
        if let Err(e) = move_to_bin(&sname, "worlds", &dest) {
            return format!("Existing world '{stem}' could not be moved to Bin (stop server first): {e}");
        }
        moved_old = true;
    }
    let _ = fs::create_dir_all(&dest);
    #[cfg(target_os = "windows")]
    {
        let p_esc = picked.display().to_string().replace('\'', "''");
        let d_esc = dest.display().to_string().replace('\'', "''");
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile", "-Command",
            &format!("Expand-Archive -LiteralPath '{p_esc}' -DestinationPath '{d_esc}' -Force")
        ]);
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        return match cmd.status() {
            Ok(s) if s.success() => {
                // Flatten nested single world folder (e.g. zip containing MyWorld/level.dat)
                if !dest.join("level.dat").exists() {
                    if let Ok(entries) = fs::read_dir(&dest) {
                        let subdirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                        if subdirs.len() == 1 && subdirs[0].join("level.dat").exists() {
                            if let Ok(inner) = fs::read_dir(&subdirs[0]) {
                                for item in inner.flatten() {
                                    let _ = fs::rename(item.path(), dest.join(item.file_name()));
                                }
                            }
                            let _ = fs::remove_dir_all(&subdirs[0]);
                        }
                    }
                }
                if moved_old { format!("Imported '{stem}' (old world moved to Bin)") } else { format!("Imported world into {stem}") }
            }
            _ => "Failed to extract world ZIP.".into(),
        };
    }
    #[cfg(not(target_os = "windows"))]
    "ZIP extract only supported on Windows.".into()
}

#[tauri::command]
fn upload_world_folder(state: State<SharedState>) -> String {
    let (folder, sname) = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return "Select a server first.".into(); };
        (s.folder.clone(), s.name.clone())
    };
    let Some(picked) = rfd::FileDialog::new().pick_folder() else { return "Cancelled.".into(); };
    let stem = picked.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "uploaded_world".into());
    let dest = Path::new(&folder).join(&stem);
    let mut moved_old = false;
    if dest.exists() {
        if let Err(e) = move_to_bin(&sname, "worlds", &dest) {
            return format!("Existing world '{stem}' could not be moved to Bin (stop server first): {e}");
        }
        moved_old = true;
    }
    match copy_dir_all(&picked, &dest) {
        Ok(_) => if moved_old { format!("Uploaded '{stem}' (old world moved to Bin)") } else { format!("Uploaded world '{stem}'!") },
        Err(e) => format!("Upload failed: {e}"),
    }
}

#[tauri::command]
fn backup_world(state: State<SharedState>, world_name: String) -> String {
    let server = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected().cloned() else { return "Select a server first.".into(); };
        s
    };
    let src = Path::new(&server.folder).join(&world_name);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dst = app_root().join("Backups").join(format!("{}-{world_name}-{stamp}", server.name));
    match copy_dir_all(&src, &dst) {
        Ok(_) => format!("World '{world_name}' backed up!"),
        Err(e) => format!("Backup failed: {e}"),
    }
}

#[tauri::command]
fn replace_world_from_folder(state: State<SharedState>, world_name: String) -> String {
    let (folder, sname) = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return "Select a server first.".into(); };
        (s.folder.clone(), s.name.clone())
    };
    let Some(picked) = rfd::FileDialog::new().pick_folder() else { return "Cancelled.".into(); };
    let dest = Path::new(&folder).join(&world_name);
    if dest.exists() {
        if let Err(e) = move_to_bin(&sname, "worlds", &dest) {
            return format!("Could not move old '{world_name}' to Bin (stop server first): {e}");
        }
    }
    match copy_dir_all(&picked, &dest) {
        Ok(_) => format!("Replaced '{world_name}' (old world moved to Bin)!"),
        Err(e) => format!("Upload failed: {e}"),
    }
}

#[tauri::command]
fn delete_world(state: State<SharedState>, world_name: String) -> String {
    let app = state.0.lock().unwrap();
    let Some(s) = app.selected() else { return "Select a server first.".into(); };
    let target = Path::new(&s.folder).join(&world_name);
    match move_to_bin(&s.name, "worlds", &target) {
        Ok(_) => format!("Moved world '{world_name}' to Bin."),
        Err(e) => format!("Move to Bin failed (stop server first): {e}"),
    }
}

#[tauri::command]
fn list_logs(state: State<SharedState>) -> Vec<String> {
    let app = state.0.lock().unwrap();
    let Some(s) = app.selected() else { return vec![]; };
    let mut out = Vec::new();
    for sub in ["logs", "crash-reports"] {
        let dir = Path::new(&s.folder).join(sub);
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.ends_with(".log") || name.ends_with(".txt") {
                    out.push(format!("{sub}/{name}"));
                }
            }
        }
    }
    out.sort();
    out.reverse();
    out
}

#[tauri::command]
fn save_schedules(state: State<SharedState>, backup_hours: u32, restart_hours: u32) -> String {
    let mut app = state.0.lock().unwrap();
    let idx = app.config.selected;
    if let Some(s) = app.config.servers.get_mut(idx) {
        s.backup_hours = backup_hours;
        s.restart_hours = restart_hours;
        save_config(&app.config);
        return "Schedules saved.".into();
    }
    "No server selected.".into()
}

#[tauri::command]
fn import_server(state: State<SharedState>, name: String, kind: String, version: String, folder: String, ram_gb: u8) -> String {
    let mut app = state.0.lock().unwrap();
    app.config.servers.push(Server { name, kind, version, folder, ram_gb: ram_gb.max(1), auto_restart: false, backup_hours: 0, restart_hours: 0 });
    app.config.selected = app.config.servers.len() - 1;
    save_config(&app.config);
    "Server imported.".into()
}

#[tauri::command]
fn get_app_settings(state: State<SharedState>) -> AppSettings {
    state.0.lock().unwrap().config.settings.clone()
}

#[tauri::command]
fn save_app_settings(state: State<SharedState>, settings: AppSettings) -> String {
    let mut app = state.0.lock().unwrap();
    app.config.settings = settings;
    save_config(&app.config);
    "App settings saved!".into()
}

#[tauri::command]
fn reset_app_settings(state: State<SharedState>) -> AppSettings {
    let mut app = state.0.lock().unwrap();
    app.config.settings = AppSettings::default();
    save_config(&app.config);
    app.config.settings.clone()
}

#[tauri::command]
fn open_app_data_dir() {
    let root = app_root();
    let _ = fs::create_dir_all(&root);
    let _ = Command::new("explorer").arg(&root).spawn();
}

fn graceful_shutdown_all(app_handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        let has_procs = {
            let st = app_handle.state::<SharedState>();
            let mut app = st.0.lock().unwrap();
            let kinds: HashMap<usize, bool> = app
                .config
                .servers
                .iter()
                .enumerate()
                .map(|(i, s)| (i, s.kind == "Velocity"))
                .collect();
            for (idx, rp) in app.procs.iter_mut() {
                rp.manual_stop = true;
                let is_vel = kinds.get(idx).copied().unwrap_or(false);
                if let Some(stdin) = &mut rp.child.stdin {
                    if !is_vel {
                        let _ = writeln!(stdin, "save-all");
                    }
                    let _ = writeln!(stdin, "{}", if is_vel { "end" } else { "stop" });
                    let _ = stdin.flush();
                }
            }
            if let Some(mut tc) = app.tunnel_child.take() {
                let _ = tc.kill();
            }
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                let _ = Command::new("taskkill").args(["/IM", "playit.exe", "/F"]).creation_flags(0x08000000).status();
            }
            !app.procs.is_empty()
        };
        if has_procs {
            for _ in 0..24 {
                std::thread::sleep(Duration::from_millis(250));
                let st = app_handle.state::<SharedState>();
                let mut app = st.0.lock().unwrap();
                app.poll_all();
                if app.procs.is_empty() {
                    break;
                }
            }
        }
        app_handle.exit(0);
    });
}

#[tauri::command]
fn quit_app(app_handle: tauri::AppHandle, _state: State<SharedState>) {
    graceful_shutdown_all(app_handle);
}

#[tauri::command]
fn create_server(app_handle: tauri::AppHandle, state: State<SharedState>, name: String, kind: String, version: String, ram_gb: u8) -> Result<String, String> {
    let safe = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>();
    let base_dir = {
        let app = state.0.lock().unwrap();
        let custom = app.config.settings.default_servers_dir.trim().to_string();
        if custom.is_empty() { app_root().join("Servers") } else { PathBuf::from(custom) }
    };
    let folder = base_dir.join(if safe.is_empty() { "Server".into() } else { safe });
    fs::create_dir_all(&folder).map_err(|e| format!("Failed to create folder: {e}"))?;

    let (idx, assigned_port) = {
        let mut app = state.0.lock().unwrap();
        let port = find_free_port(&app.config.servers);
        let prop_path = folder.join("server.properties");
        if !prop_path.exists() {
            let _ = fs::write(&prop_path, format!("server-port={port}\n"));
        }
        app.config.servers.push(Server {
            name: name.clone(),
            kind: kind.clone(),
            version: version.clone(),
            folder: folder.to_string_lossy().to_string(),
            ram_gb: ram_gb.max(1),
            auto_restart: false,
            backup_hours: 0,
            restart_hours: 0,
        });
        let idx = app.config.servers.len() - 1;
        app.config.selected = idx;
        app.downloading.insert(idx);
        save_config(&app.config);
        app.consoles.entry(idx).or_default().push(format!("[GLS] Created '{name}' on free port {port}. Downloading {kind} {version} server.jar..."));
        (idx, port)
    };

    let ret_msg = format!("Created '{name}' (port {assigned_port}) — downloading {kind} {version}...");
    std::thread::spawn(move || {
        let msg = match download_server_jar(&folder, &kind, &version) {
            Ok(m) => format!("[GLS] {m} — Click ▶ Play to start your server!"),
            Err(e) => format!("[GLS] Download failed: {e}"),
        };
        let st = app_handle.state::<SharedState>();
        let mut app = st.0.lock().unwrap();
        app.downloading.remove(&idx);
        app.consoles.entry(idx).or_default().push(msg);
    });

    Ok(ret_msg)
}

#[tauri::command]
async fn start_server(state: State<'_, SharedState>) -> Result<String, String> {
    let (idx, missing_info) = {
        let mut app = state.0.lock().unwrap();
        let idx = app.config.selected;
        if app.procs.contains_key(&idx) {
            return Ok("Server is already running.".into());
        }
        if app.downloading.contains(&idx) {
            return Ok("Server jar download is still in progress — please wait a few seconds.".into());
        }
        let Some(s) = app.config.servers.get(idx).cloned() else {
            return Ok("Server not found.".into());
        };
        let jar = Path::new(&s.folder).join("server.jar");
        if !jar.exists() {
            app.consoles.entry(idx).or_default().push(format!("[GLS] server.jar missing — downloading {} {}...", s.kind, s.version));
            (idx, Some((PathBuf::from(s.folder), s.kind, s.version)))
        } else {
            (idx, None)
        }
    };
    if let Some((folder, kind, version)) = missing_info {
        let dl_res = tauri::async_runtime::spawn_blocking(move || download_server_jar(&folder, &kind, &version))
            .await
            .map_err(|e| e.to_string())?;
        if let Err(e) = dl_res {
            return Ok(e);
        }
    }
    let mut app = state.0.lock().unwrap();
    Ok(match spawn_server_idx(&mut app, idx) {
        Ok(m) | Err(m) => m,
    })
}

fn spawn_graceful_stop(app_handle: tauri::AppHandle, idx: usize) -> String {
    use tauri::Manager;
    let is_velocity = {
        let state = app_handle.state::<SharedState>();
        let mut app = state.0.lock().unwrap();
        let Some(rp) = app.procs.get_mut(&idx) else {
            return "Server is not running.".into();
        };
        if rp.manual_stop {
            return "Graceful shutdown already in progress...".into();
        }
        rp.manual_stop = true;
        app.config.servers.get(idx).map(|s| s.kind == "Velocity").unwrap_or(false)
    };

    std::thread::spawn(move || {
        let send_line = |handle: &tauri::AppHandle, cmd: Option<&str>, log_msg: &str| {
            let state = handle.state::<SharedState>();
            let mut app = state.0.lock().unwrap();
            app.consoles.entry(idx).or_default().push(log_msg.into());
            if let Some(c) = cmd {
                if let Some(rp) = app.procs.get_mut(&idx) {
                    if let Some(stdin) = &mut rp.child.stdin {
                        let _ = writeln!(stdin, "{c}");
                        let _ = stdin.flush();
                    }
                }
            }
        };

        send_line(
            &app_handle,
            if is_velocity { None } else { Some("say [Server] Shutting down & saving all data...") },
            "[GLS] [Step 1/4] Notifying players & starting graceful shutdown...",
        );
        std::thread::sleep(Duration::from_millis(500));

        send_line(
            &app_handle,
            if is_velocity { None } else { Some("save-all") },
            "[GLS] [Step 2/4] Saving all worlds, chunks & playerdata (save-all)...",
        );
        std::thread::sleep(Duration::from_millis(1200));

        {
            let state = app_handle.state::<SharedState>();
            let mut app = state.0.lock().unwrap();
            save_config(&app.config);
            app.consoles.entry(idx).or_default().push("[GLS] [Step 3/4] Saved GLS configuration & flushing buffers...".into());
        }
        std::thread::sleep(Duration::from_millis(500));

        let final_cmd = if is_velocity { "end" } else { "stop" };
        send_line(
            &app_handle,
            Some(final_cmd),
            &format!("[GLS] [Step 4/4] Sending final '{final_cmd}' command to server..."),
        );
    });

    "Graceful shutdown started (saving all data)...".into()
}

#[tauri::command]
fn restart_server(app_handle: tauri::AppHandle, state: State<SharedState>) -> String {
    let (idx, was_running, ext_info) = {
        let app = state.0.lock().unwrap();
        let idx = app.config.selected;
        let managed = app.procs.contains_key(&idx);
        let ext = if !managed {
            app.selected().map(|s| (s.folder.clone(), read_server_port(&s.folder)))
        } else { None };
        (idx, managed, ext)
    };
    if !was_running {
        let mut app = state.0.lock().unwrap();
        if let Some((folder, port)) = ext_info {
            if let Some((pid, _, _)) = find_external_server(&mut app.system, &folder, port) {
                if let Some(p) = app.system.process(pid) {
                    p.kill();
                    app.last_ext_scan.remove(&idx);
                    app.consoles.entry(idx).or_default().push(format!("[GLS] Stopped external server (PID {}) for restart...", pid.as_u32()));
                    std::thread::sleep(Duration::from_millis(800));
                }
            }
        }
        return match spawn_server_idx(&mut app, idx) {
            Ok(m) | Err(m) => m,
        };
    }
    let msg = spawn_graceful_stop(app_handle.clone(), idx);
    std::thread::spawn(move || {
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(300));
            let st = app_handle.state::<SharedState>();
            let mut app = st.0.lock().unwrap();
            if !app.procs.contains_key(&idx) {
                app.consoles.entry(idx).or_default().push("[GLS] Restarting server now...".into());
                let _ = spawn_server_idx(&mut app, idx);
                break;
            }
        }
    });
    if msg.contains("already") { "Restarting after current shutdown...".into() } else { "Graceful restart started...".into() }
}

#[tauri::command]
fn stop_server(app_handle: tauri::AppHandle, state: State<SharedState>) -> String {
    let (idx, is_managed, ext_info) = {
        let app = state.0.lock().unwrap();
        let idx = app.config.selected;
        let managed = app.procs.contains_key(&idx);
        let ext = if !managed {
            app.selected().map(|s| (s.folder.clone(), read_server_port(&s.folder)))
        } else { None };
        (idx, managed, ext)
    };
    if is_managed {
        return spawn_graceful_stop(app_handle, idx);
    }
    if let Some((folder, port)) = ext_info {
        let mut app = state.0.lock().unwrap();
        if let Some((pid, _, _)) = find_external_server(&mut app.system, &folder, port) {
            if let Some(p) = app.system.process(pid) {
                p.kill();
                app.consoles.entry(idx).or_default().push(format!("[GLS] Stopped external server process (PID {}).", pid.as_u32()));
                return format!("Stopped external server (PID {})!", pid.as_u32());
            }
        }
    }
    "Server is not running.".into()
}

#[tauri::command]
fn send_command(app_handle: tauri::AppHandle, state: State<SharedState>, command: String) {
    let clean = command.trim().to_string();
    let (idx, is_running, is_velocity) = {
        let mut app = state.0.lock().unwrap();
        let idx = app.config.selected;
        app.consoles.entry(idx).or_default().push(format!("> {command}"));
        let running = app.procs.contains_key(&idx);
        let vel = app.config.servers.get(idx).map(|s| s.kind == "Velocity").unwrap_or(false);
        (idx, running, vel)
    };
    if !is_running {
        state.0.lock().unwrap().consoles.entry(idx).or_default().push("[GLS] Server is not running.".into());
        return;
    }
    if clean.eq_ignore_ascii_case("stop") || (is_velocity && clean.eq_ignore_ascii_case("end")) {
        spawn_graceful_stop(app_handle, idx);
        return;
    }
    let mut app = state.0.lock().unwrap();
    if let Some(rp) = app.procs.get_mut(&idx) {
        if let Some(stdin) = &mut rp.child.stdin {
            let _ = writeln!(stdin, "{command}");
            let _ = stdin.flush();
        }
    }
}

#[tauri::command]
fn save_settings(state: State<SharedState>, name: String, ram_gb: u8) -> String {
    let mut app = state.0.lock().unwrap();
    let idx = app.config.selected;
    if let Some(s) = app.config.servers.get_mut(idx) {
        if !name.is_empty() { s.name = name; }
        s.ram_gb = ram_gb.max(1);
    }
    save_config(&app.config);
    "Settings saved.".into()
}

fn resolve_safe_path(base: &str, rel: &str) -> Result<PathBuf, String> {
    let base_p = Path::new(base).canonicalize().map_err(|e| e.to_string())?;
    let clean_rel = rel.trim_start_matches(['/', '\\']);
    let target = if clean_rel.is_empty() { base_p.clone() } else { base_p.join(clean_rel) };
    if target.exists() {
        let canon = target.canonicalize().map_err(|e| e.to_string())?;
        if !canon.starts_with(&base_p) { return Err("Access denied outside server folder.".into()); }
        Ok(canon)
    } else {
        if target.components().any(|c| matches!(c, std::path::Component::ParentDir)) { return Err("Invalid path.".into()); }
        Ok(target)
    }
}

#[tauri::command]
fn list_files(state: State<SharedState>, rel_path: Option<String>) -> FileList {
    let app = state.0.lock().unwrap();
    let Some(server) = app.selected() else { return FileList { folder: String::new(), rel_path: String::new(), entries: vec![] }; };
    let rel = rel_path.unwrap_or_default().replace('\\', "/");
    let Ok(dir) = resolve_safe_path(&server.folder, &rel) else { return FileList { folder: server.folder.clone(), rel_path: String::new(), entries: vec![] }; };
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let meta = e.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = if is_dir { 0 } else { meta.map(|m| m.len()).unwrap_or(0) };
            entries.push(FileEntry { name, is_dir, size });
        }
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    FileList { folder: server.folder.clone(), rel_path: rel, entries }
}

#[tauri::command]
fn read_file_text(state: State<SharedState>, rel_path: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let path = resolve_safe_path(&server.folder, &rel_path)?;
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.is_dir() { return Err("Cannot open a directory as text.".into()); }
    if meta.len() > 2 * 1024 * 1024 { return Err("File is larger than 2 MB.".into()); }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ["jar", "zip", "png", "jpg", "jpeg", "webp", "gz", "mca", "dat", "nbt", "exe", "dll", "sqlite", "db"].contains(&ext.as_str()) {
        return Err("Binary file cannot be edited as text.".into());
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    Ok(text)
}

#[tauri::command]
fn write_file_text(state: State<SharedState>, rel_path: String, content: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let path = resolve_safe_path(&server.folder, &rel_path)?;
    fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(format!("Saved {}", rel_path))
}

#[tauri::command]
fn create_fs_item(state: State<SharedState>, rel_path: String, is_dir: bool) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let path = resolve_safe_path(&server.folder, &rel_path)?;
    if is_dir { fs::create_dir_all(&path).map_err(|e| e.to_string())?; Ok(format!("Created folder {}", rel_path)) }
    else { if let Some(p) = path.parent() { let _ = fs::create_dir_all(p); } fs::write(&path, "").map_err(|e| e.to_string())?; Ok(format!("Created file {}", rel_path)) }
}

#[tauri::command]
fn delete_fs_item(state: State<SharedState>, rel_path: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let path = resolve_safe_path(&server.folder, &rel_path)?;
    if path.is_dir() { fs::remove_dir_all(&path).map_err(|e| e.to_string())?; } else { fs::remove_file(&path).map_err(|e| e.to_string())?; }
    Ok(format!("Deleted {}", rel_path))
}

#[tauri::command]
fn rename_fs_item(state: State<SharedState>, rel_path: String, new_name: String) -> Result<String, String> {
    let clean = new_name.trim();
    if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.contains("..") {
        return Err("Invalid name.".into());
    }
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let src = resolve_safe_path(&server.folder, &rel_path)?;
    let parent = src.parent().ok_or("Invalid parent path.")?;
    let dest = parent.join(clean);
    if dest.exists() { return Err(format!("{clean} already exists.")); }
    fs::rename(&src, &dest).map_err(|e| e.to_string())?;
    Ok(format!("Renamed to {clean}"))
}

#[tauri::command]
fn move_fs_item(state: State<SharedState>, rel_path: String, dest_dir: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let src = resolve_safe_path(&server.folder, &rel_path)?;
    let fname = src.file_name().ok_or("Invalid item.")?.to_os_string();
    let trimmed = dest_dir.trim().trim_matches('/').trim_matches('\\');
    let target_dir = if trimmed.is_empty() { PathBuf::from(&server.folder) } else { resolve_safe_path(&server.folder, trimmed)? };
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let dest = target_dir.join(fname);
    if dest.exists() { return Err("Target already exists in destination.".into()); }
    fs::rename(&src, &dest).map_err(|e| e.to_string())?;
    Ok(format!("Moved to /{}", trimmed))
}

#[tauri::command]
fn toggle_fs_readonly(state: State<SharedState>, rel_path: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let path = resolve_safe_path(&server.folder, &rel_path)?;
    let mut perms = fs::metadata(&path).map_err(|e| e.to_string())?.permissions();
    let next = !perms.readonly();
    perms.set_readonly(next);
    fs::set_permissions(&path, perms).map_err(|e| e.to_string())?;
    Ok(if next { "Permissions: Read-Only ON".into() } else { "Permissions: Read-Write (Normal)".into() })
}

#[tauri::command]
fn archive_fs_item(state: State<SharedState>, rel_path: String) -> Result<String, String> {
    let server_folder = {
        let app = state.0.lock().unwrap();
        app.selected().ok_or("No server selected.")?.folder.clone()
    };
    let src = resolve_safe_path(&server_folder, &rel_path)?;
    let name = src.file_name().ok_or("Invalid item.")?.to_string_lossy().to_string();
    let parent = src.parent().ok_or("Invalid parent.")?;
    let zip_path = parent.join(format!("{name}.zip"));
    let src_s = src.to_string_lossy().replace('\'', "''");
    let dst_s = zip_path.to_string_lossy().replace('\'', "''");
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", &format!("Compress-Archive -LiteralPath '{}' -DestinationPath '{}' -Force", src_s, dst_s)]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("Archived to {name}.zip"))
}

#[tauri::command]
fn open_folder(state: State<SharedState>) {
    let app = state.0.lock().unwrap();
    if let Some(s) = app.selected() { let _ = Command::new("explorer").arg(&s.folder).spawn(); }
}

#[tauri::command]
fn import_jar(state: State<SharedState>) -> String {
    let app = state.0.lock().unwrap();
    let Some(server) = app.selected() else { return "Select a server first.".into(); };
    let target_dir = Path::new(&server.folder).join(if server.kind == "Fabric" { "mods" } else { "plugins" });
    let _ = fs::create_dir_all(&target_dir);
    let Some(file) = rfd::FileDialog::new().add_filter("JAR", &["jar"]).pick_file() else { return "Cancelled.".into(); };
    let Some(fname) = file.file_name() else { return "Invalid file.".into(); };
    match fs::copy(&file, target_dir.join(fname)) {
        Ok(_) => format!("Imported {}", fname.to_string_lossy()),
        Err(e) => format!("Import failed: {e}"),
    }
}

fn url_encode_q(s: &str) -> String {
    let mut out = String::new();
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[tauri::command]
async fn search_modrinth(state: State<'_, SharedState>, query: String) -> Result<Vec<ModHit>, String> {
    let kind = {
        let app = state.0.lock().unwrap();
        app.selected().map(|s| s.kind.clone()).unwrap_or_else(|| "Paper".into())
    };
    if kind == "Vanilla" { return Ok(vec![]); }
    let facets = match kind.as_str() {
        "Fabric" => r#"[["categories:fabric"],["project_type:mod"]]"#,
        "Velocity" => r#"[["categories:velocity"],["project_type:plugin"]]"#,
        _ => r#"[["categories:paper","categories:purpur","categories:spigot","categories:bukkit"],["project_type:plugin"]]"#,
    };
    let q_enc = url_encode_q(&query);
    let url = format!("https://api.modrinth.com/v2/search?query={q_enc}&facets={facets}&limit=15");
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let Ok(client) = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(12)).build() else { return vec![]; };
        client.get(url).send().ok().and_then(|r| r.json::<ModSearchResp>().ok()).map(|r| r.hits).unwrap_or_default()
    }).await.unwrap_or_default())
}

#[derive(Deserialize)] struct ModVersion { files: Vec<ModFile> }
#[derive(Deserialize)] struct ModFile { url: String, filename: String }

fn install_modrinth_sync(folder: &Path, kind: &str, version: &str, project_id: &str, title: &str) -> String {
    let _ = fs::create_dir_all(folder);
    let Ok(client) = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(30)).build() else {
        return "HTTP client error.".into();
    };
    let loader_param = match kind {
        "Fabric" => r#"["fabric"]"#,
        "Velocity" => r#"["velocity"]"#,
        _ => r#"["paper","purpur","spigot","bukkit"]"#,
    };
    let url_exact = format!(
        "https://api.modrinth.com/v2/project/{project_id}/version?loaders={loader_param}&game_versions=[\"{version}\"]"
    );
    let mut versions: Vec<ModVersion> = client.get(&url_exact).send().ok().and_then(|r| r.json().ok()).unwrap_or_default();
    if versions.is_empty() {
        let url_loader = format!("https://api.modrinth.com/v2/project/{project_id}/version?loaders={loader_param}");
        versions = client.get(&url_loader).send().ok().and_then(|r| r.json().ok()).unwrap_or_default();
    }
    let Some(file) = versions.first().and_then(|v| v.files.first()) else {
        return format!("No compatible {kind} file found for {title} ({version}).");
    };
    match client.get(&file.url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()) {
        Ok(bytes) => match fs::write(folder.join(&file.filename), &bytes) {
            Ok(_) => format!("Installed {} ({kind} {version})", file.filename),
            Err(e) => format!("Write error: {e}"),
        },
        Err(e) => format!("Download failed: {e}"),
    }
}

#[tauri::command]
async fn install_modrinth(state: State<'_, SharedState>, project_id: String, title: String) -> Result<String, String> {
    let (folder, kind, version) = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return Ok("Select a server first.".into()); };
        if s.kind == "Vanilla" { return Ok("Vanilla servers do not support plugins or mods.".into()); }
        let sub = if s.kind == "Fabric" { "mods" } else { "plugins" };
        (Path::new(&s.folder).join(sub), s.kind.clone(), s.version.clone())
    };
    Ok(tauri::async_runtime::spawn_blocking(move || install_modrinth_sync(&folder, &kind, &version, &project_id, &title))
        .await
        .unwrap_or_else(|e| format!("Install error: {e}")))
}

#[tauri::command]
async fn install_starter_pack(state: State<'_, SharedState>, pack: String) -> Result<String, String> {
    let (folder, kind, version) = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected() else { return Ok("Select a server first.".into()); };
        if s.kind == "Vanilla" { return Ok("Vanilla servers do not support plugins or mods.".into()); }
        let sub = if s.kind == "Fabric" { "mods" } else { "plugins" };
        (Path::new(&s.folder).join(sub), s.kind.clone(), s.version.clone())
    };
    let items: Vec<(&str, &str)> = match pack.as_str() {
        "smp" => vec![
            ("essentialsx", "EssentialsX"),
            ("luckperms", "LuckPerms"),
            ("vault", "Vault"),
            ("viaversion", "ViaVersion"),
        ],
        "voice" => vec![("simple-voice-chat", "Simple Voice Chat")],
        "lag" => vec![("spark", "Spark"), ("chunky", "Chunky")],
        _ => return Ok("Unknown pack.".into()),
    };
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let mut ok_cnt = 0usize;
        for (pid, title) in &items {
            let res = install_modrinth_sync(&folder, &kind, &version, pid, title);
            if res.starts_with("Installed ") {
                ok_cnt += 1;
            }
        }
        format!("Installed {ok_cnt}/{} items from {pack} pack!", items.len())
    }).await.unwrap_or_else(|e| format!("Pack install error: {e}")))
}

#[tauri::command]
async fn compute_url_sha1(url: String) -> Result<String, String> {
    let clean = url.trim().to_string();
    if clean.is_empty() { return Err("Enter a Resource Pack URL first.".into()); }
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let client = reqwest::blocking::Client::builder().user_agent("GLS/1.0").timeout(Duration::from_secs(45)).build().map_err(|e| e.to_string())?;
        let bytes = client.get(&clean).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| format!("Download failed: {e}"))?;
        let tmp = app_root().join("tmp_rp.zip");
        let _ = fs::create_dir_all(app_root());
        fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let t_esc = tmp.display().to_string().replace('\'', "''");
            let out = Command::new("powershell")
                .args(["-NoProfile", "-Command", &format!("(Get-FileHash -LiteralPath '{t_esc}' -Algorithm SHA1).Hash.ToLower()")])
                .creation_flags(0x08000000)
                .output()
                .map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
            let hash = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if hash.len() == 40 { return Ok(hash); }
            return Err("Could not compute SHA-1.".into());
        }
        #[cfg(not(target_os = "windows"))]
        Err("SHA-1 helper only supported on Windows.".into())
    }).await.map_err(|e| e.to_string())?
}

fn encode_b64(data: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn decode_b64(s: &str) -> Result<Vec<u8>, String> {
    let clean = s.split(',').last().unwrap_or(s).trim();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in clean.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("Invalid base64 character.".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
struct MotdState {
    motd: String,
    max_players: String,
    server_name: String,
    server_kind: String,
    server_version: String,
    current_icon: Option<String>,
    history_icons: Vec<String>,
    motd_plugin_installed: bool,
}

fn motd_history_dir(server_name: &str) -> PathBuf {
    let safe: String = server_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    app_root().join("motd-icons").join(safe)
}

#[tauri::command]
fn get_motd_state(state: State<SharedState>) -> Result<MotdState, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let prop_text = fs::read_to_string(Path::new(&server.folder).join("server.properties")).unwrap_or_default();
    let mut motd = "A Minecraft Server".to_string();
    let mut max_players = "20".to_string();
    for line in prop_text.lines() {
        if let Some(v) = line.strip_prefix("motd=") { motd = v.replace("\\n", "\n"); }
        else if let Some(v) = line.strip_prefix("max-players=") { max_players = v.trim().to_string(); }
    }
    let icon_path = Path::new(&server.folder).join("server-icon.png");
    let current_icon = fs::read(&icon_path).ok().map(|b| format!("data:image/png;base64,{}", encode_b64(&b)));

    let hdir = motd_history_dir(&server.name);
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(&hdir).into_iter().flatten().flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("png") {
                Some((e.file_name().to_string_lossy().to_string(), p))
            } else { None }
        }).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let history_icons: Vec<String> = files.into_iter().take(5)
        .filter_map(|(_, p)| fs::read(p).ok().map(|b| format!("data:image/png;base64,{}", encode_b64(&b))))
        .collect();

    let pl_dir = Path::new(&server.folder).join(if server.kind == "Fabric" { "mods" } else { "plugins" });
    let motd_plugin_installed = fs::read_dir(&pl_dir).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.ends_with(".jar") && (n.contains("minimotd") || n.contains("motd") || n.contains("serverlistplus"))
    });

    Ok(MotdState {
        motd,
        max_players,
        server_name: server.name.clone(),
        server_kind: server.kind.clone(),
        server_version: server.version.clone(),
        current_icon,
        history_icons,
        motd_plugin_installed,
    })
}

#[tauri::command]
fn save_motd_only(state: State<SharedState>, motd: String) -> Result<String, String> {
    let app = state.0.lock().unwrap();
    let server = app.selected().ok_or("No server selected.")?;
    let prop_path = Path::new(&server.folder).join("server.properties");
    let text = fs::read_to_string(&prop_path).unwrap_or_default();
    let escaped = motd.replace('\r', "").replace('\n', "\\n");
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    if let Some(line) = lines.iter_mut().find(|l| l.starts_with("motd=")) {
        *line = format!("motd={escaped}");
    } else {
        lines.push(format!("motd={escaped}"));
    }
    fs::write(&prop_path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok("MOTD saved to server.properties!".into())
}

#[tauri::command]
fn save_server_icon(state: State<SharedState>, data_url: String, save_to_history: bool) -> Result<String, String> {
    let (folder, sname) = {
        let app = state.0.lock().unwrap();
        let s = app.selected().ok_or("No server selected.")?;
        (s.folder.clone(), s.name.clone())
    };
    let bytes = decode_b64(&data_url)?;
    fs::write(Path::new(&folder).join("server-icon.png"), &bytes).map_err(|e| e.to_string())?;
    if save_to_history {
        let hdir = motd_history_dir(&sname);
        let _ = fs::create_dir_all(&hdir);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = fs::write(hdir.join(format!("icon_{stamp}.png")), &bytes);
        let mut files: Vec<(String, PathBuf)> = fs::read_dir(&hdir).into_iter().flatten().flatten()
            .map(|e| (e.file_name().to_string_lossy().to_string(), e.path())).collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, old_p) in files.into_iter().skip(5) {
            let _ = fs::remove_file(old_p);
        }
    }
    Ok("Server icon (64x64) saved as server-icon.png!".into())
}

#[tauri::command]
async fn install_motd_plugin(state: State<'_, SharedState>) -> Result<String, String> {
    install_modrinth(state, "minimotd".into(), "MiniMOTD".into()).await
}

#[tauri::command]
async fn install_paper_version(state: State<'_, SharedState>, version: String) -> Result<String, String> {
    let (folder, kind) = {
        let mut app = state.0.lock().unwrap();
        let idx = app.config.selected;
        if app.procs.contains_key(&idx) { return Ok("Stop the server first.".into()); }
        let Some(s) = app.config.servers.get_mut(idx) else { return Ok("Select a server first.".into()); };
        s.version = version.clone();
        let f = s.folder.clone();
        let k = s.kind.clone();
        save_config(&app.config);
        (PathBuf::from(f), k)
    };
    let res = tauri::async_runtime::spawn_blocking(move || download_server_jar(&folder, &kind, &version))
        .await
        .map_err(|e| e.to_string())?;
    Ok(match res {
        Ok(m) => m,
        Err(e) => e,
    })
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() { copy_dir_all(&entry.path(), &target)?; } else { fs::copy(entry.path(), target)?; }
    }
    Ok(())
}

#[derive(Serialize)]
struct BackupItem {
    name: String,
    created: u64,
}

#[tauri::command]
fn list_backups() -> Vec<BackupItem> {
    let dir = app_root().join("Backups");
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                let created = e.metadata().ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                out.push(BackupItem { name, created });
            }
        }
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    out
}

#[tauri::command]
async fn create_backup(state: State<'_, SharedState>) -> Result<String, String> {
    let server = {
        let app = state.0.lock().unwrap();
        let Some(s) = app.selected().cloned() else { return Ok("Select a server first.".into()); };
        s
    };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let safe_name: String = server.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let dst = app_root().join("Backups").join(format!("{safe_name}-{stamp}"));
    let src = PathBuf::from(&server.folder);
    Ok(tauri::async_runtime::spawn_blocking(move || {
        match copy_dir_all(&src, &dst) {
            Ok(_) => format!("Backup saved: {}", dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            Err(e) => format!("Backup failed: {e}"),
        }
    }).await.unwrap_or_else(|e| format!("Backup error: {e}")))
}

#[tauri::command]
async fn restore_backup(state: State<'_, SharedState>, backup_name: String) -> Result<String, String> {
    let (folder, sname, running) = {
        let app = state.0.lock().unwrap();
        let idx = app.config.selected;
        let Some(s) = app.selected() else { return Ok("Select a server first.".into()); };
        (s.folder.clone(), s.name.clone(), app.procs.contains_key(&idx))
    };
    if running { return Ok("Stop the server first before restoring a backup!".into()); }
    if backup_name.contains("..") || backup_name.contains('/') || backup_name.contains('\\') {
        return Ok("Invalid backup name.".into());
    }
    let src = app_root().join("Backups").join(&backup_name);
    if !src.is_dir() { return Ok("Backup not found.".into()); }
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let dst = PathBuf::from(&folder);
        if dst.exists() {
            let _ = move_to_bin(&sname, "pre-restore", &dst);
        }
        match copy_dir_all(&src, &dst) {
            Ok(_) => format!("Restored backup '{backup_name}' into {sname}!"),
            Err(e) => format!("Restore failed: {e}"),
        }
    }).await.unwrap_or_else(|e| format!("Restore error: {e}")))
}

#[tauri::command]
fn delete_backup(backup_name: String) -> String {
    if backup_name.contains("..") || backup_name.contains('/') || backup_name.contains('\\') {
        return "Invalid backup name.".into();
    }
    let dir = app_root().join("Backups").join(&backup_name);
    match fs::remove_dir_all(dir) {
        Ok(_) => format!("Deleted backup '{backup_name}'."),
        Err(e) => format!("Delete failed: {e}"),
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                #[cfg(target_os = "windows")]
                {
                    let _ = window_vibrancy::apply_acrylic(&win, Some((18, 22, 32, 90)));
                }
            }
            let show_i = MenuItem::with_id(app, "show", "Show GLS", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit GLS", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("GLS - GalaxyLocalServer");
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, event| match event.id.as_ref() {
                "show" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "quit" => graceful_shutdown_all(app.clone()),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                    if let Some(w) = tray.app_handle().get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
            })
            .build(app)?;
            Ok(())
        })
        .manage(SharedState(Mutex::new(AppData::new())))
        .invoke_handler(tauri::generate_handler![
            get_state,
            select_server,
            remove_server,
            start_all_servers,
            stop_all_servers,
            toggle_auto_restart,
            read_server_props,
            write_server_props,
            toggle_server_prop_bool,
            list_whitelist,
            add_whitelist,
            remove_whitelist,
            list_installed_plugins,
            toggle_plugin,
            delete_plugin,
            open_url,
            open_playit_in_app,
            check_app_update,
            get_all_ports,
            install_java21,
            fix_ping_lag,
            download_app_update,
            apply_app_update,
            fetch_remote_promo,
            fetch_live_versions,
            start_instant_tunnel,
            set_custom_prefix,
            unbind_custom_prefix,
            toggle_tunnel_autoreconnect,
            restart_server,
            start_tunnel,
            stop_tunnel,
            hide_to_tray,
            pick_wallpaper,
            pick_folder,
            list_worlds,
            import_world_zip,
            upload_world_folder,
            replace_world_from_folder,
            open_bin_folder,
            get_app_settings,
            save_app_settings,
            reset_app_settings,
            open_app_data_dir,
            quit_app,
            backup_world,
            delete_world,
            list_logs,
            save_schedules,
            get_motd_state,
            save_motd_only,
            save_server_icon,
            install_motd_plugin,
            import_server,
            create_server,
            start_server,
            stop_server,
            send_command,
            save_settings,
            list_files,
            read_file_text,
            write_file_text,
            create_fs_item,
            delete_fs_item,
            rename_fs_item,
            move_fs_item,
            toggle_fs_readonly,
            archive_fs_item,
            open_folder,
            import_jar,
            search_modrinth,
            install_modrinth,
            install_starter_pack,
            compute_url_sha1,
            install_paper_version,
            list_backups,
            create_backup,
            restore_backup,
            delete_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
