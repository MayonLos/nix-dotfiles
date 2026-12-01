use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind};
use mayon_ui::{
    self as ui,
    input::TextInput,
    modal,
    search::{Matcher, SearchCache},
    shell::{self, Shell, Tab},
    style::Tone,
    theme::*,
    widgets::{self, DataTable, TableGeometry},
};
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, IsTerminal},
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Listener {
    pub protocol: String,
    pub address: String,
    pub port: u16,
    pub pid: Option<i32>,
    pub process: String,
    pub command: String,
    pub user: String,
    pub age: String,
    pub inode: u64,
    pub start_ticks: Option<u64>,
    pub uid: Option<u32>,
    pub cwd: String,
    pub parent: Option<i32>,
    pub docker: String,
}
impl Listener {
    fn key(&self) -> (String, u16, Option<i32>, u64) {
        (self.protocol.clone(), self.port, self.pid, self.inode)
    }
    fn has_key(&self, key: &(String, u16, Option<i32>, u64)) -> bool {
        self.protocol == key.0 && self.port == key.1 && self.pid == key.2 && self.inode == key.3
    }
}
fn decode_addr(hex: &str, ipv6: bool) -> Option<String> {
    if ipv6 {
        if hex.len() != 32 {
            return None;
        }
        let mut bytes = [0u8; 16];
        for (i, chunk) in hex.as_bytes().chunks(8).enumerate() {
            let s = std::str::from_utf8(chunk).ok()?;
            let v = u32::from_str_radix(s, 16).ok()?.to_le_bytes();
            bytes[i * 4..i * 4 + 4].copy_from_slice(&v);
        }
        Some(std::net::Ipv6Addr::from(bytes).to_string())
    } else {
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some(std::net::Ipv4Addr::from(n.to_le_bytes()).to_string())
    }
}
fn socket_rows(
    path: &Path,
    proto: &str,
    ipv6: bool,
) -> io::Result<Vec<(String, String, u16, u64)>> {
    let src = fs::read_to_string(path)?;
    let mut out = vec![];
    for line in src.lines().skip(1) {
        // Walk the columns once; `/proc/net` rows are fixed field positions and
        // collecting them into a Vec per line dominates the scan cost.
        let mut fields = line.split_whitespace();
        let (Some(_slot), Some(local), Some(_remote), Some(state)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if fields.nth(4).is_none() {
            continue;
        }
        let Some(inode) = fields.next() else {
            continue;
        };
        if (proto == "TCP" && state != "0A") || (proto == "UDP" && state != "07") {
            continue;
        }
        let Some((addr, port)) = local.rsplit_once(':') else {
            continue;
        };
        let Some(ip) = decode_addr(addr, ipv6) else {
            continue;
        };
        let Ok(port) = u16::from_str_radix(port, 16) else {
            continue;
        };
        if port == 0 {
            continue;
        }
        let Ok(inode) = inode.parse() else { continue };
        out.push((proto.to_string(), ip, port, inode));
    }
    Ok(out)
}
type ProcDetails = (
    String,
    String,
    String,
    String,
    Option<i32>,
    u64,
    u32,
    String,
);
fn same_process(identity: &ProcDetails, uid: u32, start: u64) -> bool {
    identity.6 == uid && identity.5 == start
}
/// Per-scan system identity data. Reading `/etc/passwd`, `/proc/uptime` and
/// `_SC_CLK_TCK` once per scan instead of once per listener removes the
/// dominant per-row syscall cost of `scan_proc`.
struct ProcContext {
    users: HashMap<u32, String>,
    uptime: f64,
    ticks: f64,
}
impl ProcContext {
    /// `proc_root` is a `/proc`-like tree; taking it as a parameter keeps the
    /// scanner testable against a fixture without touching the live system.
    fn load_at(proc_root: &Path, passwd_path: &Path) -> Self {
        let users = fs::read_to_string(passwd_path)
            .map(|passwd| users_from_passwd(&passwd))
            .unwrap_or_default();
        let uptime = fs::read_to_string(proc_root.join("uptime"))
            .ok()
            .and_then(|x| x.split_whitespace().next()?.parse::<f64>().ok())
            .unwrap_or(0.0);
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        Self {
            users,
            uptime,
            ticks,
        }
    }
    fn load() -> Self {
        Self::load_at(Path::new("/proc"), Path::new("/etc/passwd"))
    }
    fn user(&self, uid: u32) -> String {
        self.users
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| uid.to_string())
    }
}
fn users_from_passwd(passwd: &str) -> HashMap<u32, String> {
    let mut users = HashMap::new();
    for line in passwd.lines() {
        let mut parts = line.split(':');
        let (Some(name), Some(_password), Some(uid)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // First entry per uid wins, matching the previous linear `/etc/passwd` scan.
        if let Ok(uid) = uid.parse::<u32>() {
            users.entry(uid).or_insert_with(|| name.to_owned());
        }
    }
    users
}
fn proc_details(proc_root: &Path, pid: i32, ctx: &ProcContext) -> Option<ProcDetails> {
    let root = proc_root.join(pid.to_string());
    let stat = fs::read_to_string(root.join("stat")).ok()?;
    let end = stat.rfind(')')?;
    let fields: Vec<_> = stat[end + 2..].split_whitespace().collect();
    let parent = fields.get(1)?.parse().ok();
    let start = fields.get(19)?.parse().ok()?;
    let status = fs::read_to_string(root.join("status")).ok()?;
    let uid = status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u32>().ok())?;
    let user = ctx.user(uid);
    let comm = fs::read_to_string(root.join("comm"))
        .ok()
        .unwrap_or_else(|| "?".into())
        .trim()
        .to_string();
    let raw = fs::read(root.join("cmdline")).ok().unwrap_or_default();
    let command = String::from_utf8_lossy(&raw)
        .split('\0')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let command = if command.is_empty() {
        comm.clone()
    } else {
        command
    };
    let cwd = fs::read_link(root.join("cwd"))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "系统 / 不可见".into());
    Some((comm, command, user, cwd, parent, start, uid, stat))
}
fn boot_age(start: u64, ctx: &ProcContext) -> String {
    let secs = (ctx.uptime - start as f64 / ctx.ticks).max(0.0) as u64;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        format!("{}h{}m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{}d{}h", secs / 86400, (secs % 86400) / 3600)
    }
}
/// Owner of a listening socket, remembered between refreshes.
#[derive(Clone, Copy, Debug)]
struct Owner {
    pid: i32,
    fd: i32,
}
/// How often a listener with no readable owner is re-resolved by a full walk.
/// Such a row cannot be validated with `readlink`, and only a full walk can see
/// ownership transferred later (for example through `SCM_RIGHTS`); everything a
/// user can inspect is re-validated on every refresh instead.
const OWNERLESS_RECHECK: Duration = Duration::from_secs(60);
/// Per-session cache for the reverse socket-inode lookup.
///
/// Reading `/proc/net/*` is proportional to the number of sockets in the kernel
/// tables, but mapping the listened inodes to owning processes needs a walk over
/// every readable `/proc/<pid>/fd` table (thousands of `readlink`s). That walk
/// only has to run when the listened inode set changes; between refreshes each
/// cached owner is re-validated with one `readlink` of its `/proc/<pid>/fd/<fd>`
/// path, which fails when the socket moved or the process exited. Details
/// (command, cwd, age, user) are always re-read, so only ownership is cached.
#[derive(Default)]
pub struct ScanCache {
    owners: HashMap<u64, Option<Owner>>,
    full_scan_at: Option<Instant>,
    #[cfg(test)]
    full_scans: usize,
}
impl ScanCache {
    pub fn scan_proc(&mut self) -> io::Result<Vec<Listener>> {
        self.scan_at(Path::new("/proc"), Path::new("/etc/passwd"))
    }
    /// Owners for the current listen set, or `None` when a full walk is needed.
    /// `None` (no owner readable by this user) entries are trusted for
    /// [`OWNERLESS_RECHECK`] because a full walk could not see the owner either.
    fn cached_owners(
        &self,
        proc_root: &Path,
        needed: &[u64],
    ) -> Option<HashMap<u64, Option<Owner>>> {
        let recheck_ownerless = self
            .full_scan_at
            .is_none_or(|at| at.elapsed() >= OWNERLESS_RECHECK);
        let mut owners = HashMap::with_capacity(needed.len());
        for inode in needed {
            let cached = *self.owners.get(inode)?;
            match cached {
                None if recheck_ownerless => return None,
                None => {
                    owners.insert(*inode, None);
                }
                Some(owner) if cached_owner_valid(proc_root, *inode, owner) => {
                    owners.insert(*inode, Some(owner));
                }
                Some(_) => return None,
            }
        }
        Some(owners)
    }
    /// Scan a `/proc`-like fixture. Fails only when none of the four
    /// `/proc/net/{tcp,tcp6,udp,udp6}` files can be read, so a missing procfs is
    /// reported instead of looking like "no listeners".
    fn scan_at(&mut self, proc_root: &Path, passwd: &Path) -> io::Result<Vec<Listener>> {
        let raw = listen_rows(proc_root)?;
        let needed: Vec<u64> = raw.iter().map(|row| row.3).collect();
        let owners = match self.cached_owners(proc_root, &needed) {
            Some(owners) => owners,
            None => {
                let found = full_owner_scan(proc_root, &needed);
                self.owners.clear();
                for inode in &needed {
                    self.owners.insert(*inode, found.get(inode).copied());
                }
                self.full_scan_at = Some(Instant::now());
                #[cfg(test)]
                {
                    self.full_scans += 1;
                }
                self.owners.clone()
            }
        };
        let ctx = ProcContext::load_at(proc_root, passwd);
        let own = unsafe { libc::geteuid() };
        let mut out = vec![];
        for (protocol, address, port, inode) in raw {
            let pid = owners.get(&inode).copied().flatten().map(|o| o.pid);
            let details = pid.and_then(|pid| proc_details(proc_root, pid, &ctx));
            let accessible = details.as_ref().is_some_and(|d| d.6 == own);
            let (process, command, user, cwd, parent, start_ticks, uid) = if let Some(d) = details {
                (
                    d.0,
                    d.1,
                    if accessible { d.2 } else { "系统".into() },
                    if accessible {
                        d.3
                    } else {
                        "系统 / 不可见".into()
                    },
                    if accessible { d.4 } else { None },
                    Some(d.5),
                    Some(d.6),
                )
            } else {
                (
                    "系统".into(),
                    "系统 / 不可见".into(),
                    "系统".into(),
                    "系统 / 不可见".into(),
                    None,
                    None,
                    None,
                )
            };
            let age = start_ticks
                .map(|start| boot_age(start, &ctx))
                .unwrap_or_else(|| "--".into());
            out.push(Listener {
                protocol,
                address,
                port,
                pid,
                process,
                command,
                user,
                age,
                inode,
                start_ticks,
                uid,
                cwd,
                parent,
                docker: String::new(),
            });
        }
        out.sort_by(|a, b| {
            a.port
                .cmp(&b.port)
                .then(a.protocol.cmp(&b.protocol))
                .then(a.address.cmp(&b.address))
        });
        Ok(out)
    }
}
/// Read the four kernel socket tables. A procfs where none of them can be read
/// is reported as an error instead of looking like "no listeners".
fn listen_rows(proc_root: &Path) -> io::Result<Vec<(String, String, u16, u64)>> {
    let mut raw = vec![];
    let mut read_any = false;
    let mut first_error: Option<(String, io::Error)> = None;
    for (file, p, ip6) in [
        ("tcp", "TCP", false),
        ("tcp6", "TCP", true),
        ("udp", "UDP", false),
        ("udp6", "UDP", true),
    ] {
        let path = proc_root.join("net").join(file);
        match socket_rows(&path, p, ip6) {
            Ok(mut rows) => {
                read_any = true;
                raw.append(&mut rows);
            }
            Err(error) => {
                first_error.get_or_insert((path.display().to_string(), error));
            }
        }
    }
    if !read_any {
        let (path, error) = match first_error {
            Some((path, error)) => (path, error),
            None => (
                proc_root.join("net").display().to_string(),
                io::Error::other("未知错误"),
            ),
        };
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("无法读取 {path}：{error}"),
        ));
    }
    Ok(raw)
}
/// Parse a `/proc/<pid>/fd/<n>` symlink target into its socket inode.
fn socket_inode(link: &Path) -> Option<u64> {
    link.to_str()?
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}
/// A cached owner is still current when its own fd points at the socket.
fn cached_owner_valid(proc_root: &Path, inode: u64, owner: Owner) -> bool {
    fs::read_link(
        proc_root
            .join(owner.pid.to_string())
            .join("fd")
            .join(owner.fd.to_string()),
    )
    .ok()
    .as_deref()
    .and_then(socket_inode)
        == Some(inode)
}
/// Walk every readable `/proc/<pid>/fd` table and record the first process seen
/// for each listened inode. Only the small listened set is tracked, so a scan
/// does not allocate an entry for every unrelated socket in the system.
fn full_owner_scan(proc_root: &Path, needed: &[u64]) -> HashMap<u64, Owner> {
    let wanted: HashSet<u64> = needed.iter().copied().collect();
    let mut found = HashMap::with_capacity(wanted.len());
    if let Ok(entries) = fs::read_dir(proc_root) {
        for ent in entries.flatten() {
            if found.len() == wanted.len() {
                break;
            }
            let Some(pid) = ent.file_name().to_str().and_then(|x| x.parse::<i32>().ok()) else {
                continue;
            };
            if let Ok(fds) = fs::read_dir(ent.path().join("fd")) {
                for fd in fds.flatten() {
                    let Ok(link) = fs::read_link(fd.path()) else {
                        continue;
                    };
                    let Some(inode) = socket_inode(&link) else {
                        continue;
                    };
                    if !wanted.contains(&inode) || found.contains_key(&inode) {
                        continue;
                    }
                    let Some(number) = fd.file_name().to_str().and_then(|x| x.parse::<i32>().ok())
                    else {
                        continue;
                    };
                    found.insert(inode, Owner { pid, fd: number });
                }
            }
        }
    }
    found
}
pub fn scan_proc() -> io::Result<Vec<Listener>> {
    ScanCache::default().scan_proc()
}
/// Scan a `/proc`-like fixture once, without cross-refresh caching.
fn scan_at(proc_root: &Path, passwd: &Path) -> io::Result<Vec<Listener>> {
    ScanCache::default().scan_at(proc_root, passwd)
}

#[derive(Clone, Copy)]
enum Sort {
    Port,
    Protocol,
    Pid,
    Process,
    Address,
}
type SelectionKey = (String, u16, Option<i32>, u64);
type FilterSnapshot = (String, Option<SelectionKey>);
struct App {
    rows: Vec<Listener>,
    selected: usize,
    filter: TextInput,
    filtering: bool,
    filter_snapshot: Option<FilterSnapshot>,
    search_cache: SearchCache,
    sort: Sort,
    message: String,
    help: bool,
    detail: bool,
    confirm: Option<(i32, u64, bool)>,
    detail_scroll: u16,
    /// Card and row geometry from the last frame, used for mouse hit testing.
    last_table: TableGeometry,
}
fn search_text(row: &Listener, out: &mut String) {
    use std::fmt::Write as _;
    out.clear();
    let _ = write!(
        out,
        "{} {} {} {} {} ",
        row.protocol, row.address, row.port, row.process, row.command
    );
    match row.pid {
        Some(pid) => {
            let _ = write!(out, "{pid} ");
        }
        None => out.push(' '),
    }
    out.push_str(&row.user);
}

impl App {
    fn visible(&self) -> Vec<usize> {
        if self.filter.is_empty() {
            return (0..self.rows.len()).collect();
        }
        let matcher = Matcher::new(self.filter.as_str());
        let mut search = String::with_capacity(128);
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                search_text(row, &mut search);
                self.search_cache.matches(&matcher, &search)
            })
            .map(|(index, _)| index)
            .collect()
    }
    fn resort(&mut self) {
        let key = self.selected_row().map(Listener::key);
        match self.sort {
            Sort::Port => self.rows.sort_by_key(|r| r.port),
            Sort::Protocol => self.rows.sort_by(|a, b| a.protocol.cmp(&b.protocol)),
            Sort::Pid => self.rows.sort_by_key(|r| r.pid),
            Sort::Process => self.rows.sort_by(|a, b| a.process.cmp(&b.process)),
            Sort::Address => self.rows.sort_by(|a, b| a.address.cmp(&b.address)),
        }
        self.keep_selection(key);
    }
    fn selected_row(&self) -> Option<&Listener> {
        let ids = self.visible();
        ids.get(self.selected).and_then(|i| self.rows.get(*i))
    }
    fn notice(&self) -> Option<(Tone, String)> {
        (!self.message.is_empty()).then(|| (tone_for(&self.message), self.message.clone()))
    }
    fn keep_selection(&mut self, key: Option<SelectionKey>) {
        let visible = self.visible();
        self.selected = key
            .and_then(|key| {
                visible
                    .iter()
                    .position(|index| self.rows[*index].has_key(&key))
            })
            .unwrap_or(0);
        if !visible.is_empty() {
            self.selected = self.selected.min(visible.len() - 1);
        }
    }
    fn merge(&mut self, mut rows: Vec<Listener>) {
        let key = self.selected_row().map(Listener::key);
        rows.sort_by(|a, b| match self.sort {
            Sort::Port => a.port.cmp(&b.port),
            Sort::Protocol => a.protocol.cmp(&b.protocol),
            Sort::Pid => a.pid.cmp(&b.pid),
            Sort::Process => a.process.cmp(&b.process),
            Sort::Address => a.address.cmp(&b.address),
        });
        self.rows = rows;
        self.keep_selection(key);
    }
    fn move_by(&mut self, n: isize) {
        let len = self.visible().len();
        if len > 0 {
            self.selected = (self.selected as isize + n).clamp(0, len as isize - 1) as usize;
        }
    }
    fn begin_filter(&mut self) {
        self.filter_snapshot = Some((
            self.filter.to_string(),
            self.selected_row().map(Listener::key),
        ));
        self.filtering = true;
    }
    fn cancel_filter(&mut self) {
        if let Some((filter, key)) = self.filter_snapshot.take() {
            self.filter.set(filter);
            self.keep_selection(key);
        }
        self.filtering = false;
    }
    fn finish_filter(&mut self) {
        self.filtering = false;
        self.filter_snapshot = None;
    }
    fn filter_changed(&mut self, selected: Option<(String, u16, Option<i32>, u64)>) {
        self.keep_selection(selected);
    }
    fn signal(&mut self) {
        let Some(r) = self.selected_row().cloned() else {
            return;
        };
        let Some(pid) = r.pid else {
            self.message = "没有可见的属主进程".into();
            return;
        };
        if r.uid != Some(unsafe { libc::geteuid() }) {
            self.message = "只允许结束当前用户的进程".into();
            return;
        }
        let Some(start) = r.start_ticks else {
            self.message = "无法验证进程启动时间".into();
            return;
        };
        self.confirm = Some((pid, start, false));
    }
    fn send_signal(&mut self, pid: i32, start: u64, hard: bool) {
        let own = unsafe { libc::geteuid() };
        let ctx = ProcContext::load();
        let Some(d) = proc_details(Path::new("/proc"), pid, &ctx) else {
            self.message = "进程已退出或不可见".into();
            return;
        };
        if !same_process(&d, own, start) {
            self.message = "进程身份已变化，已取消信号".into();
            return;
        };
        let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
        if pidfd < 0 {
            self.message = "pidfd_open 失败；为避免 PID 重用，没有发送信号".into();
            return;
        };
        let same = proc_details(Path::new("/proc"), pid, &ctx)
            .is_some_and(|p| same_process(&p, own, start));
        if !same {
            unsafe { libc::close(pidfd) };
            self.message = "pidfd 复核发现进程身份变化，已取消信号".into();
            return;
        }
        let sig = if hard { libc::SIGKILL } else { libc::SIGTERM };
        let rc = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                pidfd,
                sig,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            )
        };
        unsafe { libc::close(pidfd) };
        self.message = if rc == 0 {
            format!("已发送 SIG{} 给 {pid}", if hard { "KILL" } else { "TERM" })
        } else {
            format!("发送信号失败：{}", io::Error::last_os_error())
        };
    }
    #[cfg(test)]
    fn key(&mut self, k: KeyCode) {
        self.handle_key(KeyEvent::new(k, KeyModifiers::NONE));
    }
    fn handle_key(&mut self, key: KeyEvent) {
        let k = key.code;
        if self.filtering {
            match k {
                KeyCode::Esc => self.cancel_filter(),
                KeyCode::Enter => self.finish_filter(),
                KeyCode::Up if key.modifiers.is_empty() => self.move_by(-1),
                KeyCode::Down if key.modifiers.is_empty() => self.move_by(1),
                _ => {
                    let selected = self.selected_row().map(Listener::key);
                    if self.filter.handle_key(key) {
                        self.filter_changed(selected);
                    }
                }
            }
            return;
        }
        if matches!(k, KeyCode::Char(_))
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            return;
        }
        if self.help {
            if matches!(k, KeyCode::Esc | KeyCode::Char('?')) {
                self.help = false
            }
            return;
        }
        if self.detail {
            match k {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('d') => self.detail = false,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.detail_scroll = self.detail_scroll.saturating_add(1)
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.detail_scroll = self.detail_scroll.saturating_sub(1)
                }
                KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(20),
                KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(8),
                KeyCode::Home => self.detail_scroll = 0,
                _ => {}
            }
            return;
        }
        if let Some((pid, start, hard)) = self.confirm {
            match k {
                KeyCode::Esc | KeyCode::Char('n') => self.confirm = None,
                KeyCode::Char('y') | KeyCode::Enter => {
                    self.confirm = None;
                    self.send_signal(pid, start, hard)
                }
                KeyCode::Char('k') if !hard => self.confirm = Some((pid, start, true)),
                _ => {}
            }
            return;
        }
        match k {
            KeyCode::Char('q') => {}
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('/') => self.begin_filter(),
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::PageUp => self.move_by(-(self.last_table.rows.max(1) as isize)),
            KeyCode::PageDown => self.move_by(self.last_table.rows.max(1) as isize),
            KeyCode::Char('g') => self.selected = 0,
            KeyCode::Char('G') => self.selected = self.visible().len().saturating_sub(1),
            KeyCode::Char('d') | KeyCode::Enter => {
                self.detail = true;
                self.detail_scroll = 0;
            }
            KeyCode::Char('o') => {
                if let Some(r) = self.selected_row() {
                    let status = std::process::Command::new("xdg-open")
                        .arg(format!("http://localhost:{}", r.port))
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    self.message = if status.is_ok() {
                        format!("已打开 localhost:{}", r.port)
                    } else {
                        "无法启动 xdg-open".into()
                    }
                }
            }
            KeyCode::Char('c') => {
                if let Some(r) = self.selected_row() {
                    let txt = r.port.to_string();
                    let ok = std::process::Command::new("wl-copy")
                        .arg(txt)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success());
                    self.message = if ok {
                        "端口已复制".into()
                    } else {
                        "wl-copy 不可用".into()
                    }
                }
            }
            KeyCode::Char('x') => self.signal(),
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Port => Sort::Protocol,
                    Sort::Protocol => Sort::Pid,
                    Sort::Pid => Sort::Process,
                    Sort::Process => Sort::Address,
                    Sort::Address => Sort::Port,
                };
                self.resort()
            }
            KeyCode::Esc if !self.filter.is_empty() => {
                let selected = self.selected_row().map(Listener::key);
                self.filter.clear();
                self.keep_selection(selected);
            }
            _ => {}
        }
    }
}
/// Semantic tone of a transient message; the tone symbol carries the meaning.
fn tone_for(message: &str) -> Tone {
    if message.contains("失败")
        || message.contains("无法")
        || message.contains("错误")
        || message.contains("不可")
        || message.contains("不允许")
    {
        Tone::Error
    } else if message.starts_with('已') || message.contains("完成") {
        Tone::Success
    } else {
        Tone::Info
    }
}
fn scope(address: &str) -> &'static str {
    match address.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) if ip.is_unspecified() => "对外",
        Ok(std::net::IpAddr::V4(ip)) if ip.octets()[0] == 127 => "本机",
        Ok(std::net::IpAddr::V6(ip)) if ip.is_unspecified() => "对外",
        Ok(std::net::IpAddr::V6(ip)) if ip.is_loopback() => "本机",
        _ => "指定接口",
    }
}
fn docker_socket_path(
    docker_host: Option<&str>,
    runtime: Option<&Path>,
    force: bool,
) -> Option<std::path::PathBuf> {
    match docker_host {
        Some(host) => {
            let path = std::path::PathBuf::from(host.strip_prefix("unix://")?);
            if let Some(runtime) = runtime {
                if path == runtime.join("docker.sock")
                    && !force
                    && !runtime.join("docker-private.sock").exists()
                {
                    return None;
                }
            }
            Some(path)
        }
        None => {
            let runtime = runtime?;
            if !force && !runtime.join("docker-private.sock").exists() {
                return None;
            }
            Some(runtime.join("docker.sock"))
        }
    }
}
fn detail_text(r: &Listener) -> String {
    format!(
        "{} {}:{}\nPID：{}  用户：{}  运行：{}\n进程：{}\n工作目录：{}\n父 PID：{}\nDocker：{}\n\n完整命令行：\n{}",
        r.protocol,
        r.address,
        r.port,
        r.pid
            .map(|x| x.to_string())
            .unwrap_or_else(|| "系统".into()),
        r.user,
        r.age,
        r.process,
        r.cwd,
        r.parent
            .map(|x| x.to_string())
            .unwrap_or_else(|| "--".into()),
        if r.docker.is_empty() { "--" } else { &r.docker },
        r.command
    )
}
#[cfg(test)]
fn render(f: &mut ratatui::Frame, app: &mut App) {
    let area = f.area();
    render_in(f, app, area);
}
/// Below this width the listener table drops the user and duration columns so
/// address, PID, process and exposure stay readable.
const WIDE_LAYOUT: u16 = 100;
static TABS: [Tab<'static>; 1] = [Tab::new("监听")];
static WIDE_HEADERS: [(&str, Alignment); 7] = [
    ("协议", Alignment::Left),
    ("监听地址", Alignment::Left),
    ("PID", Alignment::Right),
    ("进程", Alignment::Left),
    ("用户", Alignment::Left),
    ("时长", Alignment::Right),
    ("范围", Alignment::Left),
];
static WIDE_WIDTHS: [Constraint; 7] = [
    Constraint::Fill(7),
    Constraint::Fill(25),
    Constraint::Fill(7),
    Constraint::Fill(22),
    Constraint::Fill(10),
    Constraint::Fill(9),
    Constraint::Fill(20),
];
static COMPACT_HEADERS: [(&str, Alignment); 5] = [
    ("协议", Alignment::Left),
    ("监听地址", Alignment::Left),
    ("PID", Alignment::Right),
    ("进程", Alignment::Left),
    ("范围", Alignment::Left),
];
static COMPACT_WIDTHS: [Constraint; 5] = [
    Constraint::Fill(8),
    Constraint::Fill(30),
    Constraint::Fill(8),
    Constraint::Fill(26),
    Constraint::Fill(28),
];
const HELP: &str = "j/k 或 ↑↓ 选择；滚轮滚动。/ 输入过滤；输入中的 ↑↓ 仍可移动选中项，Enter 保留过滤，Esc 取消本次输入。列表 Esc 清除过滤。s 循环按端口/协议/PID/进程/地址排序。d/Enter 查看完整命令、cwd 与父进程。o 打开 localhost:<port>，c 复制端口。x 进入确认；确认中 y 发 SIGTERM，k 再确认后才能发 SIGKILL。系统进程显示为“系统”，不发送信号。\nIPv4/IPv6 TCP 与 UDP 来自 /proc/net；每 2 秒刷新并按 socket 保留选择。0.0.0.0/:: 标为对外，127/8 与 ::1 标为本机，其他绑定标为指定接口。";
fn render_in(f: &mut ratatui::Frame, app: &mut App, viewport: Rect) {
    let ids = app.visible();
    let chrome = Shell::new("Ports")
        .tabs(&TABS, 0)
        .context(vec![
            ui::muted(format!("{}/{} 匹配", ids.len(), app.rows.len())),
            ui::muted(format!(" · 排序 {}", sort_label(app.sort))),
        ])
        .hint("j/k 选择  / 过滤  s 排序  d 详情  o 浏览器  c 复制  x 确认结束  ? 帮助  q 退出")
        .notice(app.notice());
    let layout = shell::shell(f, viewport, &chrome);
    if layout.too_small {
        return;
    }
    let wide = layout.body.width >= WIDE_LAYOUT;
    let (headers, widths): (&[(&str, Alignment)], &[Constraint]) = if wide {
        (&WIDE_HEADERS, &WIDE_WIDTHS)
    } else {
        (&COMPACT_HEADERS, &COMPACT_WIDTHS)
    };
    let matcher = Matcher::new(app.filter.as_str());
    let unfiltered = app.filter.is_empty();
    let mut rows = Vec::with_capacity(ids.len());
    for index in &ids {
        let row = &app.rows[*index];
        let dev = is_dev_port(row.port);
        let endpoint = format!("{}:{}", row.address, row.port);
        let process = if row.docker.is_empty() {
            row.process.clone()
        } else {
            format!("{} · {}", row.process, row.docker)
        };
        let pid = row
            .pid
            .map(|x| x.to_string())
            .unwrap_or_else(|| "系统".into());
        let label = scope(&row.address);
        // Exposure is a status word: a dim tone symbol carries the hue and the
        // word stays in neutral ink, so the scope column reads as a quiet label
        // instead of a red/green text stripe.
        // The 1-cell symbol keeps the strong tone so exposure is scannable;
        // the word itself stays neutral ink.
        let (scope_symbol, scope_tone) = match label {
            "对外" => ("!", RED),
            "本机" => ("○", GREEN),
            _ => ("◌", YELLOW),
        };
        let cell = |text: &str| -> Line<'static> {
            if unfiltered {
                Line::raw(text.to_owned())
            } else {
                app.search_cache.highlight(&matcher, text)
            }
        };
        let address_line = if dev {
            let mut line = if unfiltered {
                Line::styled(endpoint.clone(), Style::default().fg(FG))
            } else {
                app.search_cache.highlight(&matcher, &endpoint)
            };
            line.spans
                .push(Span::styled(" · DEV", Style::default().fg(dim(CYAN))));
            line
        } else if unfiltered {
            Line::styled(endpoint, Style::default().fg(FG))
        } else {
            app.search_cache.highlight(&matcher, &endpoint)
        };
        let scope_line = if unfiltered {
            Line::from(vec![
                Span::styled(format!("{scope_symbol} "), Style::default().fg(scope_tone)),
                Span::styled(label, Style::default().fg(FG)),
            ])
        } else {
            let mut line = app.search_cache.highlight(&matcher, label);
            line.spans.insert(
                0,
                Span::styled(format!("{scope_symbol} "), Style::default().fg(scope_tone)),
            );
            line
        };
        let mut cells = vec![
            cell(&row.protocol),
            address_line,
            cell(&pid),
            cell(&process),
            cell(&row.user),
            cell(&row.age),
            scope_line,
        ];
        if !wide {
            // Compact keeps protocol/address/PID/process/scope: ownership and
            // exposure are safety-relevant, user and age are supplementary.
            cells = vec![
                cells.remove(0),
                cells.remove(0),
                cells.remove(0),
                cells.remove(0),
                cells.remove(2),
            ];
        }
        rows.push(cells);
    }
    let count = if unfiltered {
        format!("{} 项", ids.len())
    } else {
        format!("{}/{}", ids.len(), app.rows.len())
    };
    let title = if unfiltered {
        "监听".to_owned()
    } else {
        format!("监听 · /{}", app.filter.as_str())
    };
    let geometry = DataTable::new(&title, headers, widths, rows)
        .count(Some(ui::muted(count)))
        .selected(Some(app.selected))
        .sort(Some((sort_column(app.sort), true)))
        // Single panel: the table owns the keyboard focus but no other panel can
        // take it, so keep the bright selection and draw no frame.
        .outline(false)
        .draw(f, layout.body);
    app.last_table = geometry;
    if ids.is_empty() {
        let (symbol, title, hint, tone) = if app.message.starts_with("读取监听失败：") {
            (
                "×",
                "读取监听失败".to_owned(),
                format!("{} · r 重试", app.message),
                Tone::Error,
            )
        } else if unfiltered {
            (
                "◌",
                "没有监听项".to_owned(),
                "r 刷新 · 检查进程是否监听".to_owned(),
                Tone::Info,
            )
        } else {
            (
                "·",
                "没有匹配的监听项".to_owned(),
                "Esc 清除过滤 · r 刷新".to_owned(),
                Tone::Info,
            )
        };
        widgets::empty_state(f, geometry.body, symbol, &title, &hint, tone);
    }
    if app.filtering {
        widgets::filter_bar(
            f,
            layout.footer,
            "过滤",
            &app.filter,
            "输入后 Enter 保留 · Esc 取消",
        );
    }
    if app.help {
        modal::help(f, HELP);
    }
    if app.detail {
        if let Some(body) = app.selected_row().map(detail_text) {
            let scroll = app.detail_scroll.min(SCROLL_CAP);
            let max = modal::scroll_dialog(
                f,
                "监听详情",
                &body,
                Tone::Action,
                scroll,
                "j/k 滚动  PgUp/PgDn 翻页  Esc 返回",
            );
            app.detail_scroll = scroll.min(max);
        }
    }
    if let Some((pid, _, hard)) = app.confirm {
        let title = if hard {
            "二次确认 · SIGKILL"
        } else {
            "确认结束进程"
        };
        // The hint row already names the keys; the body only carries the
        // consequence so the warning dialog stays as tight as its content.
        let body = format!(
            "PID {pid}\n{}",
            if hard {
                "发送 SIGKILL，进程将立即终止。"
            } else {
                "向当前用户的进程发送 SIGTERM。按 k 可进入 SIGKILL 二次确认。"
            }
        );
        modal::dialog(f, title, &body, Tone::Warning, "y 确认 · Esc 取消");
    }
}
/// Ratatui's `Paragraph` adds the scroll offset to its content row counter in a
/// `u16`; cap the offset before the dialog is built so a stale overshoot can
/// never overflow. The dialog then reports the exact maximum to clamp to.
const SCROLL_CAP: u16 = 32_000;
fn is_dev_port(port: u16) -> bool {
    matches!(port, 3000 | 5173 | 8000 | 8080 | 8081 | 4200 | 5000 | 9000)
}
fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::Port => "端口",
        Sort::Protocol => "协议",
        Sort::Pid => "PID",
        Sort::Process => "进程",
        Sort::Address => "地址",
    }
}
fn sort_column(sort: Sort) -> usize {
    match sort {
        Sort::Protocol => 0,
        Sort::Port | Sort::Address => 1,
        Sort::Pid => 2,
        Sort::Process => 3,
    }
}
/// Parse the arguments accepted together with `--json`. Unlike the TUI path,
/// the machine-readable path is strict: an unknown flag must fail instead of
/// silently opening an interactive view a consumer cannot use.
fn json_options(args: &[String]) -> Result<bool, String> {
    let mut docker_map = false;
    for arg in args {
        match arg.as_str() {
            "--json" => {}
            "--docker-map" => docker_map = true,
            other => {
                return Err(format!(
                    "--json 模式不支持参数 {other}；可用：--json [--docker-map]"
                ))
            }
        }
    }
    Ok(docker_map)
}
/// A TUI needs both: stdin to read keys and stdout to draw. Explicitly check
/// instead of letting the ratatui backend fail with an opaque OS error, and at
/// the same time guarantee that a piped invocation never enters the TUI.
fn interactive(stdin_tty: bool, stdout_tty: bool) -> bool {
    stdin_tty && stdout_tty
}
/// `--docker-map` reuses the same on-demand socket gate and one-second timeout
/// as the TUI. `command` is synchronous, so run that one async query on its own
/// thread rather than blocking the caller's runtime.
fn docker_bindings() -> DockerBindings {
    std::thread::spawn(|| {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return HashMap::new();
        };
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(1), docker_names(true))
                .await
                .unwrap_or_default()
        })
    })
    .join()
    .unwrap_or_default()
}
fn json_at(proc_root: &Path, passwd: &Path, docker_map: bool) -> Result<String, String> {
    let mut rows = scan_at(proc_root, passwd).map_err(|error| format!("读取监听失败：{error}"))?;
    if docker_map {
        let bindings = docker_bindings();
        for row in &mut rows {
            let kind = if row.protocol == "UDP" { "udp" } else { "tcp" };
            row.docker = docker_for_listener(&bindings, kind, row.port, &row.address);
        }
    }
    // Serialize the model directly: the TUI clips and colors for display, the
    // JSON view must keep every field complete and never emit ANSI escapes.
    serde_json::to_string_pretty(&rows)
        .map_err(|error| format!("监听数据无法序列化为 JSON：{error}"))
}
pub fn command(args: &[String]) -> bool {
    if args.iter().any(|x| x == "--help" || x == "-h") {
        println!(
            "mayon-tools ports [--docker-map] [--json]\n监听端口；--json 输出机器可读的监听数组（不启动 TUI，不裁剪），--docker-map 显式请求 Docker 端口映射。"
        );
        return true;
    }
    if args.iter().any(|x| x == "--version") {
        println!("mayon-tools ports 0.2.0");
        return true;
    }
    if args.iter().any(|x| x == "--json") {
        let docker_map = match json_options(args) {
            Ok(docker_map) => docker_map,
            Err(error) => {
                eprintln!("mayon-tools ports：{error}");
                std::process::exit(2);
            }
        };
        match json_at(Path::new("/proc"), Path::new("/etc/passwd"), docker_map) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("mayon-tools ports：{error}");
                std::process::exit(1);
            }
        }
        return true;
    }
    if !interactive(
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    ) {
        eprintln!(
            "mayon-tools ports：非交互环境不能打开 TUI；机器可读输出请使用 mayon-tools ports --json"
        );
        std::process::exit(1);
    }
    false
}
pub struct Screen {
    app: App,
    cache: ScanCache,
    force_docker: bool,
    last: Instant,
    job: Option<tokio::task::JoinHandle<()>>,
    message_until: Option<Instant>,
    tx: tokio::sync::mpsc::Sender<(ScanCache, io::Result<Vec<Listener>>)>,
    rx: tokio::sync::mpsc::Receiver<(ScanCache, io::Result<Vec<Listener>>)>,
}
/// Message shown until the first background scan lands. Startup must not block
/// on the `/proc` walk: the shell paints first and the rows follow a few
/// milliseconds later through the normal refresh channel.
const SCANNING: &str = "正在扫描监听…";
impl Screen {
    pub fn new(args: &[String]) -> Self {
        let app = App {
            rows: Vec::new(),
            selected: 0,
            filter: TextInput::default(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: SCANNING.into(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: 0,
            last_table: TableGeometry::default(),
        };
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let mut screen = Self {
            app,
            cache: ScanCache::default(),
            force_docker: args.iter().any(|x| x == "--docker-map"),
            // The first tick starts the scan; the deadline is already past so
            // opening the ports page does not wait two seconds for rows.
            last: Instant::now() - Duration::from_secs(3),
            job: None,
            message_until: None,
            tx,
            rx,
        };
        // Start the walk before the caller sets up the terminal so its result
        // overlaps terminal setup; outside a Tokio runtime the first tick
        // starts it instead. Startup never blocks on the scan either way.
        if tokio::runtime::Handle::try_current().is_ok() {
            screen.tick();
        }
        screen
    }
    pub fn deadline(&self) -> Instant {
        let next = if self.job.is_none() {
            self.last + Duration::from_secs(2)
        } else {
            Instant::now() + Duration::from_secs(3600)
        };
        self.message_until.map_or(next, |until| next.min(until))
    }
    pub fn tick(&mut self) -> bool {
        let expired = self
            .message_until
            .is_some_and(|until| Instant::now() >= until);
        if expired {
            self.message_until = None;
            self.app.message.clear();
        }
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.job = None;
        }
        if self.last.elapsed() < Duration::from_secs(2) || self.job.is_some() {
            return expired;
        }
        self.last = Instant::now();
        let mut cache = std::mem::take(&mut self.cache);
        let tx = self.tx.clone();
        let map = self.force_docker;
        self.job = Some(tokio::spawn(async move {
            let (cache, result) = tokio::task::spawn_blocking(move || {
                let result = cache.scan_proc();
                (cache, result)
            })
            .await
            .unwrap_or_else(|e| (ScanCache::default(), Err(io::Error::other(e))));
            let result = if map {
                match result {
                    Ok(mut rows) => {
                        let names =
                            tokio::time::timeout(Duration::from_secs(1), docker_names(true))
                                .await
                                .unwrap_or_default();
                        for r in &mut rows {
                            let kind = if r.protocol == "UDP" { "udp" } else { "tcp" };
                            r.docker = docker_for_listener(&names, kind, r.port, &r.address);
                        }
                        Ok(rows)
                    }
                    other => other,
                }
            } else {
                result
            };
            let _ = tx.send((cache, result)).await;
        }));
        expired
    }
    pub async fn changed(&mut self) {
        if let Some((cache, result)) = self.rx.recv().await {
            self.cache = cache;
            match result {
                Ok(rows) => {
                    self.app.merge(rows);
                    if self.app.message == SCANNING
                        || self.app.message.starts_with("读取监听失败：")
                    {
                        self.app.message.clear();
                    }
                }
                Err(error) => {
                    self.app.message = format!("读取监听失败：{error}");
                    self.message_until = Some(Instant::now() + Duration::from_secs(5));
                }
            }
        }
    }
    pub fn suspend(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
    }
    pub fn resume(&mut self) {
        self.last = Instant::now() - Duration::from_secs(3);
    }
    pub fn draw(&mut self, f: &mut ratatui::Frame, area: Rect) {
        render_in(f, &mut self.app, area);
    }
    pub fn event(&mut self, event: Event, _size: ratatui::layout::Size) -> bool {
        let app = &mut self.app;
        let before = app.message.clone();
        match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if k.code == KeyCode::Char('r')
                    && k.modifiers.is_empty()
                    && !app.help
                    && !app.detail
                    && app.confirm.is_none()
                    && !app.filtering
                {
                    self.last = Instant::now() - Duration::from_secs(3);
                }
                if k.code == KeyCode::Char('q')
                    && k.modifiers.is_empty()
                    && !app.help
                    && !app.detail
                    && app.confirm.is_none()
                    && !app.filtering
                {
                    return true;
                } else {
                    app.handle_key(k)
                }
            }
            Event::Paste(text)
                if app.filtering && !app.help && !app.detail && app.confirm.is_none() =>
            {
                let selected = app.selected_row().map(Listener::key);
                if app.filter.paste(&text) {
                    app.filter_changed(selected);
                }
            }
            Event::Mouse(m)
                if !app.help && !app.detail && app.confirm.is_none() && !app.filtering =>
            {
                match m.kind {
                    MouseEventKind::ScrollDown
                        if app.last_table.area.contains((m.column, m.row).into()) =>
                    {
                        app.move_by(3)
                    }
                    MouseEventKind::ScrollUp
                        if app.last_table.area.contains((m.column, m.row).into()) =>
                    {
                        app.move_by(-3)
                    }
                    MouseEventKind::Down(_) => {
                        if let Some(index) = app.last_table.row_at(m.column, m.row) {
                            app.selected = index;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if app.message != before {
            self.message_until = Some(Instant::now() + Duration::from_secs(5));
        }
        false
    }
    pub fn editing(&self) -> bool {
        self.app.filtering || self.app.confirm.is_some()
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        self.suspend();
    }
}

#[derive(serde::Deserialize)]
struct DockerContainer {
    #[serde(default, rename = "Names")]
    names: Vec<String>,
    #[serde(default, rename = "Ports")]
    ports: Vec<DockerPort>,
}
#[allow(non_snake_case)]
#[derive(serde::Deserialize)]
struct DockerPort {
    PublicPort: Option<u16>,
    #[serde(default)]
    IP: Option<String>,
    #[serde(default)]
    Type: String,
}
type DockerBindings = HashMap<(String, u16), Vec<(Option<std::net::IpAddr>, String)>>;
fn docker_for_listener(
    bindings: &DockerBindings,
    protocol: &str,
    port: u16,
    address: &str,
) -> String {
    let Ok(listener) = address.parse::<std::net::IpAddr>() else {
        return String::new();
    };
    let mut names = Vec::new();
    if let Some(entries) = bindings.get(&(protocol.to_owned(), port)) {
        for (published, name) in entries {
            let compatible = match published {
                Some(ip) if ip.is_unspecified() => ip.is_ipv4() == listener.is_ipv4(),
                Some(ip) => *ip == listener,
                None => listener.is_unspecified(),
            };
            if compatible && !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names.join(", ")
}
async fn docker_names(force: bool) -> DockerBindings {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixStream,
    };
    let docker_host = env::var("DOCKER_HOST").ok();
    let runtime = env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    let Some(path) = docker_socket_path(docker_host.as_deref(), runtime.as_deref(), force) else {
        return HashMap::new();
    };
    if !path.exists() {
        return HashMap::new();
    };
    let Ok(mut stream) = UnixStream::connect(path).await else {
        return HashMap::new();
    };
    let _ = stream
        .write_all(
            b"GET /containers/json?all=1 HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n",
        )
        .await;
    let mut bytes = Vec::new();
    if stream.read_to_end(&mut bytes).await.is_err() {
        return HashMap::new();
    };
    let Some(split) = bytes.windows(4).position(|x| x == b"\r\n\r\n") else {
        return HashMap::new();
    };
    let mut body = &bytes[split + 4..];
    let headers = String::from_utf8_lossy(&bytes[..split]).to_lowercase();
    let decoded;
    if headers.contains("transfer-encoding: chunked") {
        let mut out = Vec::new();
        let mut rest = body;
        while let Some(end) = rest.windows(2).position(|x| x == b"\r\n") {
            let Ok(n) = usize::from_str_radix(
                std::str::from_utf8(&rest[..end])
                    .unwrap_or("0")
                    .split(';')
                    .next()
                    .unwrap_or("0"),
                16,
            ) else {
                break;
            };
            rest = &rest[end + 2..];
            if n == 0 || rest.len() < n + 2 {
                break;
            }
            out.extend_from_slice(&rest[..n]);
            rest = &rest[n + 2..]
        }
        decoded = out;
        body = &decoded;
    }
    let containers: Vec<DockerContainer> = serde_json::from_slice(body).unwrap_or_default();
    let mut map: DockerBindings = HashMap::new();
    for c in containers {
        let name = c
            .names
            .first()
            .map(|s| s.trim_start_matches('/').to_owned())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        for p in c.ports {
            if let Some(port) = p.PublicPort {
                let ip =
                    p.IP.as_deref()
                        .and_then(|raw| raw.parse::<std::net::IpAddr>().ok());
                map.entry((p.Type, port))
                    .or_default()
                    .push((ip, name.clone()));
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_keeps_selection_cancel_restores_and_empty_state_is_safe() {
        use ratatui::{backend::TestBackend, Terminal as TestTerminal};
        let make = |port, process: &str| Listener {
            protocol: "TCP".into(),
            address: "127.0.0.1".into(),
            port,
            pid: Some(port as i32),
            process: process.into(),
            command: process.into(),
            user: "me".into(),
            age: "1s".into(),
            inode: port as u64,
            start_ticks: Some(1),
            uid: Some(1000),
            cwd: "/tmp".into(),
            parent: None,
            docker: String::new(),
        };
        let mut app = App {
            rows: vec![make(1001, "alpha"), make(1002, "apple"), make(1003, "beta")],
            selected: 1,
            filter: TextInput::default(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: String::new(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: 0,
            last_table: TableGeometry::default(),
        };
        app.handle_key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT));
        assert_eq!(app.selected_row().unwrap().process, "beta");
        app.handle_key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(app.visible().len(), 1);
        assert_eq!(app.selected_row().unwrap().process, "apple");
        app.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.filter.as_str(), "");
        assert_eq!(app.selected_row().unwrap().process, "apple");

        app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        app.filter.paste("no-such-listener");
        let selected_key = app.selected_row().map(Listener::key);
        app.filter_changed(selected_key);
        let mut term = TestTerminal::new(TestBackend::new(90, 20)).unwrap();
        term.draw(|frame| render(frame, &mut app)).unwrap();
        let text = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
            .replace(' ', "");
        assert!(app.visible().is_empty());
        assert!(
            text.contains("没有匹配的监听项"),
            "empty state missing: {text:?}"
        );
        assert!(text.contains("Esc"));
        assert!(text.contains("清除过滤"));
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        term.draw(|frame| render(frame, &mut app)).unwrap();
        let committed = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
            .replace(' ', "");
        assert!(
            committed.contains("no-such-listener"),
            "committed filter disappeared: {committed:?}"
        );
    }

    #[test]
    fn ipv4_and_ipv6_proc_hex_decode() {
        assert_eq!(decode_addr("0100007F", false).as_deref(), Some("127.0.0.1"));
        assert_eq!(
            decode_addr("00000000000000000000000001000000", true).as_deref(),
            Some("::1")
        );
    }
    #[test]
    fn parses_only_listening_tcp() {
        let p = std::env::temp_dir().join(format!("ports-fixture-{}", std::process::id()));
        fs::write(&p,"sl local_address rem_address st tx_queue tr tm->when retrnsmt uid timeout inode\n 0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 42\n 1: 0100007F:1F91 00000000:0000 01 00000000:00000000 00:00000000 00000000 1000 0 43\n").unwrap();
        let rows = socket_rows(&p, "TCP", false).unwrap();
        let _ = fs::remove_file(p);
        assert_eq!(rows, vec![("TCP".into(), "127.0.0.1".into(), 8080, 42)]);
    }
    #[test]
    fn parses_only_unconnected_udp_bindings() {
        let p = std::env::temp_dir().join(format!("ports-udp-fixture-{}", std::process::id()));
        fs::write(
            &p,
            "sl local_address rem_address st tx_queue tr tm->when retrnsmt uid timeout inode\n 0: 0100007F:1F90 00000000:0000 07 00000000:00000000 00:00000000 00000000 1000 0 42\n 1: 0100007F:1F91 00000000:0000 01 00000000:00000000 00:00000000 00000000 1000 0 43\n",
        )
        .unwrap();
        let rows = socket_rows(&p, "UDP", false).unwrap();
        let _ = fs::remove_file(p);
        assert_eq!(rows, vec![("UDP".into(), "127.0.0.1".into(), 8080, 42)]);
    }
    #[test]
    fn refuses_uid_or_start_time_mismatch() {
        let d = (
            "x".into(),
            "x".into(),
            "x".into(),
            "x".into(),
            None,
            123,
            1000,
            String::new(),
        );
        assert!(same_process(&d, 1000, 123));
        assert!(!same_process(&d, 1001, 123));
        assert!(!same_process(&d, 1000, 124));
    }
    #[test]
    fn exposure_scope_distinguishes_loopback_wildcard_and_interface() {
        assert_eq!(scope("0.0.0.0"), "对外");
        assert_eq!(scope("::"), "对外");
        assert_eq!(scope("127.0.0.1"), "本机");
        assert_eq!(scope("127.42.0.7"), "本机");
        assert_eq!(scope("::1"), "本机");
        assert_eq!(scope("192.168.1.8"), "指定接口");
        assert_eq!(scope("2001:db8::8"), "指定接口");
    }
    #[test]
    fn docker_default_does_not_activate_demand_socket() {
        let runtime = std::env::temp_dir().join(format!("ports-docker-{}", std::process::id()));
        fs::create_dir_all(&runtime).unwrap();
        let public = runtime.join("docker.sock");
        assert_eq!(docker_socket_path(None, Some(&runtime), false), None);
        assert_eq!(
            docker_socket_path(
                Some(&format!("unix://{}", public.display())),
                Some(&runtime),
                false
            ),
            None
        );
        assert_eq!(
            docker_socket_path(Some("tcp://127.0.0.1:2375"), Some(&runtime), true),
            None
        );
        assert_eq!(
            docker_socket_path(None, Some(&runtime), true),
            Some(public.clone())
        );
        let private = runtime.join("docker-private.sock");
        fs::write(&private, b"fixture").unwrap();
        assert_eq!(
            docker_socket_path(None, Some(&runtime), false),
            Some(public.clone())
        );
        assert_eq!(
            docker_socket_path(
                Some(&format!("unix://{}", public.display())),
                Some(&runtime),
                false
            ),
            Some(public)
        );
        let custom = runtime.join("custom.sock");
        assert_eq!(
            docker_socket_path(
                Some(&format!("unix://{}", custom.display())),
                Some(&runtime),
                false
            ),
            Some(custom)
        );
        let _ = fs::remove_file(private);
        let _ = fs::remove_dir(runtime);
    }
    #[test]
    fn kill_requires_explicit_escalation_and_cancellable_second_confirmation() {
        let mut app = App {
            rows: vec![Listener {
                protocol: "TCP".into(),
                address: "127.0.0.1".into(),
                port: 32001,
                pid: Some(1),
                process: "test".into(),
                command: "fixture".into(),
                user: "me".into(),
                age: "1s".into(),
                inode: 1,
                start_ticks: Some(1),
                uid: Some(unsafe { libc::geteuid() }),
                cwd: "/tmp".into(),
                parent: None,
                docker: String::new(),
            }],
            selected: 0,
            filter: TextInput::default(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: String::new(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: 0,
            last_table: TableGeometry::default(),
        };
        app.key(KeyCode::Char('x'));
        assert_eq!(app.confirm, Some((1, 1, false)));
        app.key(KeyCode::Char('k'));
        assert_eq!(app.confirm, Some((1, 1, true)));
        app.key(KeyCode::Esc);
        assert_eq!(app.confirm, None);
    }
    #[test]
    fn compact_and_wide_tables_keep_address_pid_process_and_scope_visible() {
        use ratatui::{backend::TestBackend, Terminal as TestTerminal};
        for width in [90, 120] {
            let mut app = App {
                rows: vec![Listener {
                    protocol: "TCP".into(),
                    address: "0.0.0.0".into(),
                    port: 5173,
                    pid: Some(4242),
                    process: "vite".into(),
                    command: format!("node {} tail_marker", "argument ".repeat(250)),
                    user: "mayon".into(),
                    age: "2m".into(),
                    inode: 7,
                    start_ticks: Some(1),
                    uid: Some(unsafe { libc::geteuid() }),
                    cwd: "/project".into(),
                    parent: Some(123),
                    docker: String::new(),
                }],
                selected: 0,
                filter: TextInput::default(),
                filtering: false,
                filter_snapshot: None,
                search_cache: SearchCache::default(),
                sort: Sort::Port,
                message: String::new(),
                help: false,
                detail: false,
                confirm: None,
                detail_scroll: 0,
                last_table: TableGeometry::default(),
            };
            let mut term = TestTerminal::new(TestBackend::new(width, 32)).unwrap();
            term.draw(|f| render(f, &mut app)).unwrap();
            let buffer = term.backend().buffer();
            let text = buffer
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .replace(' ', "");
            for expected in ["0.0.0.0:5173", "4242", "vite", "对外"] {
                assert!(
                    text.contains(expected),
                    "{expected} missing at width {width}"
                );
            }
            // The exposure symbol keeps the strong tone; its word stays neutral.
            let red = buffer
                .content()
                .iter()
                .any(|cell| cell.symbol() == "!" && cell.fg == RED);
            let scope_word = buffer
                .content()
                .iter()
                .any(|cell| cell.symbol() == "对" && cell.fg == FG);
            let cyan = buffer
                .content()
                .iter()
                .any(|cell| cell.symbol() == "D" && cell.fg == dim(CYAN));
            assert!(red, "external binding is not highlighted at width {width}");
            assert!(scope_word, "scope word should stay neutral ink");
            assert!(cyan, "development port is not highlighted at width {width}");
            app.detail = true;
            term.draw(|f| render(f, &mut app)).unwrap();
            let details = term
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .replace(' ', "");
            assert!(details.contains("完整命令行"));
            assert!(details.contains("/project"), "cwd is missing: {details:?}");
            assert!(
                !details.contains("tail_marker"),
                "long command unexpectedly fits without scrolling"
            );
            // The modal is 22 rows tall, so two page-downs (clamped to the
            // reported maximum on draw) reach the command tail.
            app.key(KeyCode::PageDown);
            app.key(KeyCode::PageDown);
            term.draw(|f| render(f, &mut app)).unwrap();
            let tail = term
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .replace(' ', "");
            assert!(
                tail.contains("tail_marker"),
                "scroll did not expose command tail at width {width}"
            );
        }
    }
    #[test]
    fn detail_help_confirm_and_filter_overlays_render_without_panics() {
        use ratatui::{backend::TestBackend, Terminal as TestTerminal};
        let listener = Listener {
            protocol: "TCP".into(),
            address: "127.0.0.1".into(),
            port: 8080,
            pid: Some(4321),
            process: "vite".into(),
            command: "node --port 8080 ".repeat(60),
            user: "mayon".into(),
            age: "2m".into(),
            inode: 9,
            start_ticks: Some(1),
            uid: Some(unsafe { libc::geteuid() }),
            cwd: "/project".into(),
            parent: Some(123),
            docker: String::new(),
        };
        let mut app = App {
            rows: vec![listener],
            selected: 0,
            filter: TextInput::default(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: String::new(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: u16::MAX,
            last_table: TableGeometry::default(),
        };
        let mut term = TestTerminal::new(TestBackend::new(90, 20)).unwrap();
        app.detail = true;
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(app.detail_scroll <= SCROLL_CAP);
        app.detail = false;
        app.help = true;
        term.draw(|f| render(f, &mut app)).unwrap();
        app.help = false;
        app.confirm = Some((4321, 1, false));
        term.draw(|f| render(f, &mut app)).unwrap();
        app.confirm = Some((4321, 1, true));
        term.draw(|f| render(f, &mut app)).unwrap();
        app.confirm = None;
        app.filtering = true;
        app.filter = "tcp".into();
        app.message = "已发送 SIGTERM 给 4321".into();
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(app.last_table.row_at(10, app.last_table.body.y).is_some());
    }
    #[test]
    fn filtered_first_row_gets_blue_selected_marker() {
        use ratatui::{backend::TestBackend, Terminal as TestTerminal};
        let make = |port, process: &str| Listener {
            protocol: "TCP".into(),
            address: "127.0.0.1".into(),
            port,
            pid: Some(port as i32),
            process: process.into(),
            command: process.into(),
            user: "me".into(),
            age: "1s".into(),
            inode: port as u64,
            start_ticks: Some(1),
            uid: Some(unsafe { libc::geteuid() }),
            cwd: "/tmp".into(),
            parent: None,
            docker: String::new(),
        };
        let mut app = App {
            rows: vec![make(1001, "other"), make(1002, "unique-filter")],
            selected: 0,
            filter: "unique-filter".into(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: String::new(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: 0,
            last_table: TableGeometry::default(),
        };
        let mut term = TestTerminal::new(TestBackend::new(90, 20)).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let geometry = app.last_table;
        let data_y = geometry.body.y;
        let marker_cell = term
            .backend()
            .buffer()
            .cell((geometry.area.x + 2, data_y))
            .unwrap();
        assert_eq!(marker_cell.symbol(), "▎");
        assert_eq!(marker_cell.fg, BLUE);
        let selected_text = term
            .backend()
            .buffer()
            .cell((geometry.area.x + 4, data_y))
            .unwrap();
        // Frameless selection: no filled band, bright bold text on the canvas.
        assert_eq!(selected_text.bg, ratatui::style::Color::Reset);
        assert!(selected_text
            .modifier
            .contains(ratatui::style::Modifier::BOLD));
    }
    #[test]
    fn mouse_click_maps_to_visible_rows_through_rendered_geometry() {
        use ratatui::{backend::TestBackend, Terminal as TestTerminal};
        let rows = (0..40u16)
            .map(|port| Listener {
                protocol: "TCP".into(),
                address: "127.0.0.1".into(),
                port: 1000 + port,
                pid: Some(i32::from(port)),
                process: format!("proc{port}"),
                command: "fixture".into(),
                user: "me".into(),
                age: "1s".into(),
                inode: u64::from(port),
                start_ticks: Some(1),
                uid: Some(unsafe { libc::geteuid() }),
                cwd: "/tmp".into(),
                parent: None,
                docker: String::new(),
            })
            .collect();
        let mut app = App {
            rows,
            selected: 30,
            filter: TextInput::default(),
            filtering: false,
            filter_snapshot: None,
            search_cache: SearchCache::default(),
            sort: Sort::Port,
            message: String::new(),
            help: false,
            detail: false,
            confirm: None,
            detail_scroll: 0,
            last_table: TableGeometry::default(),
        };
        let mut term = TestTerminal::new(TestBackend::new(90, 20)).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let geometry = app.last_table;
        assert_eq!(geometry.len, 40);
        assert!(geometry.offset > 0);
        let first = (geometry.area.x + 5, geometry.body.y);
        assert_eq!(geometry.row_at(first.0, first.1), Some(geometry.offset));
        // Header and rule rows are not clickable.
        assert_eq!(
            geometry.row_at(geometry.area.x + 5, geometry.body.y - 1),
            None
        );
    }
    #[test]
    fn docker_mapping_respects_protocol_and_published_address() {
        use std::net::IpAddr;
        let mut bindings = DockerBindings::new();
        bindings.insert(
            ("tcp".into(), 8080),
            vec![
                (
                    Some("127.0.0.1".parse::<IpAddr>().unwrap()),
                    "web-local".into(),
                ),
                (
                    Some("192.0.2.10".parse::<IpAddr>().unwrap()),
                    "web-public".into(),
                ),
            ],
        );
        bindings.insert(
            ("udp".into(), 8080),
            vec![(Some("127.0.0.1".parse::<IpAddr>().unwrap()), "dns".into())],
        );
        assert_eq!(
            docker_for_listener(&bindings, "tcp", 8080, "127.0.0.1"),
            "web-local"
        );
        assert_eq!(
            docker_for_listener(&bindings, "tcp", 8080, "192.0.2.10"),
            "web-public"
        );
        assert_eq!(docker_for_listener(&bindings, "tcp", 8080, "127.0.0.2"), "");
        assert_eq!(
            docker_for_listener(&bindings, "udp", 8080, "127.0.0.1"),
            "dns"
        );
        assert_eq!(docker_for_listener(&bindings, "tcp", 8080, "::1"), "");
        bindings.insert(
            ("tcp".into(), 9000),
            vec![(Some("0.0.0.0".parse().unwrap()), "web-wildcard".into())],
        );
        assert_eq!(
            docker_for_listener(&bindings, "tcp", 9000, "192.0.2.10"),
            "web-wildcard"
        );
    }
    #[test]
    fn selected_socket_key_is_stable() {
        let a = Listener {
            protocol: "TCP".into(),
            address: "127.0.0.1".into(),
            port: 3000,
            pid: Some(10),
            process: "fixture".into(),
            command: "fixture".into(),
            user: "me".into(),
            age: "1s".into(),
            inode: 77,
            start_ticks: Some(1),
            uid: Some(1000),
            cwd: "/tmp".into(),
            parent: None,
            docker: String::new(),
        };
        let b = a.clone();
        assert_eq!(a.key(), b.key());
    }

    #[test]
    fn passwd_lookup_is_first_entry_wins_and_falls_back_to_uid() {
        let users = users_from_passwd(
            "root:x:0:0::/root:/bin/sh
first:x:1000:1000::/home/first:/bin/sh
second:x:1000:1000::/home/second:/bin/sh
broken
",
        );
        let ctx = ProcContext {
            users,
            uptime: 120.0,
            ticks: 100.0,
        };
        assert_eq!(ctx.user(1000), "first");
        assert_eq!(ctx.user(424242), "424242");
        assert_eq!(boot_age(0, &ctx), "2m");
        assert_eq!(boot_age(12_000, &ctx), "0s");
    }

    /// Column header shared by the four synthetic socket tables.
    const SOCKET_TABLE_HEADER: &str =
        "sl local_address rem_address st tx_queue tr tm->when retrnsmt uid timeout inode\n";
    /// A `/proc`-like fixture: socket tables, port-to-inode ownership and the
    /// per-process metadata files a real scanner reads, all under one temp dir.
    struct ProcFixture {
        root: std::path::PathBuf,
        passwd: std::path::PathBuf,
    }
    impl ProcFixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root =
                std::env::temp_dir().join(format!("ports-fixture-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("net")).unwrap();
            let euid = unsafe { libc::geteuid() };
            let passwd = root.join("passwd");
            fs::write(
                &passwd,
                format!("fixture-user:x:{euid}:1000::/home/fixture:/bin/sh\n"),
            )
            .unwrap();
            fs::write(root.join("uptime"), "1000.00 900.00\n").unwrap();
            let header = SOCKET_TABLE_HEADER;
            // Listening TCP 8080 (owned by pid 4242), a non-listening TCP entry
            // that must be ignored, and listening UDP 5353 (pid 4343).
            fs::write(
                root.join("net/tcp"),
                format!(
                    "{header} 0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 42\n 1: 0100007F:1F91 00000000:0000 01 00000000:00000000 00:00000000 00000000 1000 0 43\n 2: 00000000:2329 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 45\n"
                ),
            )
            .unwrap();
            fs::write(
                root.join("net/udp"),
                format!(
                    "{header} 0: 0100007F:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000 1000 0 44\n"
                ),
            )
            .unwrap();
            fs::write(root.join("net/tcp6"), header).unwrap();
            fs::write(root.join("net/udp6"), header).unwrap();
            let long_arg = "x".repeat(300);
            Self::process(
                &root,
                euid,
                4242,
                "fixture-tcp",
                &["fixture-tcp", "--serve", long_arg.as_str()],
                500,
                42,
            );
            Self::process(&root, euid, 4343, "fixture-udp", &["fixture-udp"], 600, 44);
            // Owns the non-listening socket only; it must not appear in JSON.
            Self::process(
                &root,
                euid,
                4444,
                "fixture-idle",
                &["fixture-idle"],
                700,
                43,
            );
            Self { root, passwd }
        }
        fn process(
            root: &Path,
            uid: u32,
            pid: i32,
            comm: &str,
            argv: &[&str],
            start: u64,
            inode: u64,
        ) {
            let dir = root.join(pid.to_string());
            fs::create_dir_all(dir.join("fd")).unwrap();
            // After the `)` the fields are state, ppid, ..., starttime at index 19.
            fs::write(
                dir.join("stat"),
                format!(
                    "{pid} ({comm}) S 1 {pid} {pid} 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 {start} 0\n"
                ),
            )
            .unwrap();
            fs::write(
                dir.join("status"),
                format!("Name:\t{comm}\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n"),
            )
            .unwrap();
            fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
            fs::write(
                dir.join("cmdline"),
                argv.iter().fold(Vec::new(), |mut bytes, arg| {
                    bytes.extend_from_slice(arg.as_bytes());
                    bytes.push(0);
                    bytes
                }),
            )
            .unwrap();
            std::os::unix::fs::symlink(root, dir.join("cwd")).unwrap();
            std::os::unix::fs::symlink(format!("socket:[{inode}]"), dir.join("fd/3")).unwrap();
        }
    }
    impl Drop for ProcFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn cached_scan_skips_the_fd_walk_but_reads_details_every_refresh() {
        let fixture = ProcFixture::new();
        let mut cache = ScanCache::default();
        let first = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        let tcp = |rows: &[Listener]| rows.iter().find(|row| row.port == 8080).unwrap().clone();
        assert_eq!(tcp(&first).process, "fixture-tcp");
        // The listened set is unchanged, so the second refresh must reuse the
        // validated owner, while process details are re-read from /proc.
        fs::write(fixture.root.join("4242/comm"), "fixture-renamed\n").unwrap();
        fs::write(
            fixture.root.join("4242/cmdline"),
            b"fixture-renamed\0--new\0",
        )
        .unwrap();
        let second = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(
            cache.full_scans, 1,
            "unchanged listen set rescanned fd tables"
        );
        assert_eq!(tcp(&second).process, "fixture-renamed");
        assert_eq!(tcp(&second).command, "fixture-renamed --new");
        assert_eq!(tcp(&second).pid, Some(4242));
    }

    #[test]
    fn cached_scan_falls_back_when_the_owner_fd_moves() {
        let fixture = ProcFixture::new();
        let mut cache = ScanCache::default();
        cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        // Same process, same socket, different fd number: the cached
        // `/proc/<pid>/fd/3` no longer resolves, so a full walk must run.
        fs::remove_file(fixture.root.join("4242/fd/3")).unwrap();
        std::os::unix::fs::symlink("socket:[42]", fixture.root.join("4242/fd/7")).unwrap();
        let rows = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 2);
        assert!(rows
            .iter()
            .any(|row| row.port == 8080 && row.pid == Some(4242)));
        match cache.owners.get(&42) {
            Some(Some(owner)) => {
                assert_eq!(owner.pid, 4242);
                assert_eq!(owner.fd, 7);
            }
            other => panic!("cached owner not refreshed: {other:?}"),
        }
        cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 2, "refreshed owner must be reusable");
    }

    #[test]
    fn cached_scan_rescans_only_when_the_listen_set_changes() {
        let fixture = ProcFixture::new();
        let mut cache = ScanCache::default();
        cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        // A listener disappears: every remaining inode is still cached, so no
        // fd walk is needed, and the row must be gone from the result.
        fs::write(fixture.root.join("net/udp"), SOCKET_TABLE_HEADER).unwrap();
        let rows = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        assert!(!rows.iter().any(|row| row.port == 5353));
        // A new listener inode was never seen: one full walk resolves it.
        let mut tcp = fs::read_to_string(fixture.root.join("net/tcp")).unwrap();
        tcp.push_str(
            " 3: 0100007F:2382 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 99\n",
        );
        fs::write(fixture.root.join("net/tcp"), tcp).unwrap();
        let euid = unsafe { libc::geteuid() };
        ProcFixture::process(
            &fixture.root,
            euid,
            4545,
            "new-listener",
            &["new-listener"],
            900,
            99,
        );
        let rows = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 2);
        assert!(rows
            .iter()
            .any(|row| row.port == 9090 && row.pid == Some(4545)));
    }

    #[test]
    fn ownerless_listeners_are_rechecked_periodically_not_every_refresh() {
        if unsafe { libc::geteuid() } == 0 {
            return; // root ignores the permission used to hide the owner
        }
        let fixture = ProcFixture::new();
        let mut cache = ScanCache::default();
        let fd_dir = fixture.root.join("4242/fd");
        let mut perms = fs::metadata(&fd_dir).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o000);
        fs::set_permissions(&fd_dir, perms).unwrap();
        let rows = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        assert!(rows
            .iter()
            .any(|row| row.port == 8080 && row.pid.is_none() && row.process == "系统"));
        // The owner is unreadable, so no readlink can revalidate it; the cached
        // "no visible owner" answer is trusted until the periodic full walk.
        cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 1);
        let mut perms = fs::metadata(&fd_dir).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        fs::set_permissions(&fd_dir, perms).unwrap();
        cache.full_scan_at = Some(Instant::now() - OWNERLESS_RECHECK);
        let rows = cache.scan_at(&fixture.root, &fixture.passwd).unwrap();
        assert_eq!(cache.full_scans, 2);
        assert!(rows
            .iter()
            .any(|row| row.port == 8080 && row.pid == Some(4242)));
    }

    #[test]
    fn json_fixture_keeps_contract_fields_and_never_clips() {
        let fixture = ProcFixture::new();
        let text = json_at(&fixture.root, &fixture.passwd, false).unwrap();
        assert!(!text.contains('\u{1b}'), "JSON must not be colored");
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let items = value.as_array().expect("top-level array");
        assert_eq!(items.len(), 3, "non-listening sockets must be skipped");
        // Sorted by port: UDP 5353, TCP 8080, TCP 9001 (no owning process).
        let udp = &items[0];
        assert_eq!(udp["protocol"], "UDP");
        assert_eq!(udp["address"], "127.0.0.1");
        assert_eq!(udp["port"], 5353);
        assert_eq!(udp["pid"], 4343);
        assert_eq!(udp["process"], "fixture-udp");
        assert_eq!(udp["docker"], "");
        let tcp = &items[1];
        assert_eq!(tcp["protocol"], "TCP");
        assert_eq!(tcp["address"], "127.0.0.1");
        assert_eq!(tcp["port"], 8080);
        assert_eq!(tcp["pid"], 4242);
        assert_eq!(tcp["process"], "fixture-tcp");
        assert_eq!(tcp["user"], "fixture-user");
        let command = tcp["command"].as_str().unwrap();
        assert!(command.starts_with("fixture-tcp --serve "));
        assert!(
            command.ends_with(&"x".repeat(300)),
            "command must not be clipped"
        );
        assert_eq!(tcp["cwd"], fixture.root.display().to_string());
        assert_eq!(tcp["inode"], 42);
        let ownerless = &items[2];
        assert_eq!(ownerless["port"], 9001);
        assert!(ownerless["pid"].is_null());
        assert_eq!(ownerless["process"], "系统");
    }
    #[test]
    fn json_reports_a_missing_procfs_as_an_error() {
        let root = std::env::temp_dir().join(format!("ports-missing-proc-{}", std::process::id()));
        let error = json_at(&root, &root.join("passwd"), false).unwrap_err();
        assert!(error.contains("读取监听失败"), "{error}");
        assert!(error.contains("无法读取"), "{error}");
    }
    #[test]
    fn json_mode_rejects_undocumented_flags() {
        let args = |line: &str| {
            line.split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        };
        assert_eq!(json_options(&args("--json")), Ok(false));
        assert_eq!(json_options(&args("--json --docker-map")), Ok(true));
        assert!(json_options(&args("--json --bogus")).is_err());
        assert!(json_options(&[]).is_ok());
    }
    #[test]
    fn tui_requires_both_terminal_streams() {
        assert!(interactive(true, true));
        assert!(!interactive(false, true));
        assert!(!interactive(true, false));
        assert!(!interactive(false, false));
    }
    fn listener(port: u16) -> Listener {
        Listener {
            protocol: "TCP".into(),
            address: "127.0.0.1".into(),
            port,
            pid: Some(i32::from(port)),
            process: "fixture".into(),
            command: "fixture".into(),
            user: "me".into(),
            age: "1s".into(),
            inode: u64::from(port),
            start_ticks: Some(1),
            uid: Some(unsafe { libc::geteuid() }),
            cwd: "/tmp".into(),
            parent: None,
            docker: String::new(),
        }
    }

    #[tokio::test]
    async fn opening_ports_paints_before_the_first_scan_lands() {
        let mut screen = Screen::new(&[]);
        // The constructor returns before the /proc walk finishes: the shell can
        // paint immediately and rows arrive over the refresh channel.
        assert!(screen.app.rows.is_empty());
        assert_eq!(screen.app.message, SCANNING);
        assert!(
            screen.job.is_some(),
            "the first scan must run in the background"
        );
        screen.suspend();
    }

    #[tokio::test]
    async fn scan_result_clears_the_scanning_notice_and_returns_the_cache() {
        let mut screen = Screen::new(&[]);
        let cache = ScanCache {
            full_scans: 7,
            ..ScanCache::default()
        };
        screen
            .tx
            .send((cache, Ok(vec![listener(8080)])))
            .await
            .unwrap();
        screen.changed().await;
        assert!(screen.app.message.is_empty());
        assert_eq!(screen.app.rows.len(), 1);
        assert_eq!(screen.cache.full_scans, 7, "cache must survive a scan");
    }
}
