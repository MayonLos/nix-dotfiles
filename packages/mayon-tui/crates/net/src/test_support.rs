//! Temporary-directory and fake-command fixtures for the unit tests.
//!
//! Every probe used by the tests reads a fixture tree below one temporary
//! directory and every command goes through [`FakeRunner`]; the tests never
//! touch the real host, the real network or a real `mayon-tools`.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};

use crate::{
    cli::{Options, Paths},
    runner::{CommandOutput, Runner},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Temporary directory removed on drop.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mayon-net-test-{}-{counter}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create fixture directory");
        Self { path }
    }

    pub fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub fn dir(&self, name: &str) -> PathBuf {
        let path = self.child(name);
        fs::create_dir_all(&path).expect("create fixture subdirectory");
        path
    }

    pub fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.child(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture file parent");
        }
        fs::write(&path, contents).expect("write fixture file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// One recorded [`Runner`] invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
}

/// In-memory command runner: tests decide what each program prints, and can
/// inspect the exact arguments (the ping bound is asserted this way).
#[derive(Default)]
pub struct FakeRunner {
    responses: Mutex<BTreeMap<String, Result<CommandOutput, String>>>,
    calls: Mutex<Vec<Call>>,
}

impl FakeRunner {
    /// Program output; unconfigured programs fail like a missing command.
    pub fn respond(&self, program: &str, result: Result<CommandOutput, String>) {
        self.responses
            .lock()
            .expect("fixture runner lock")
            .insert(program.to_owned(), result);
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().expect("fixture runner lock").clone()
    }
}

impl Runner for FakeRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, String> {
        self.calls.lock().expect("fixture runner lock").push(Call {
            program: program.to_owned(),
            args: args.iter().map(|argument| (*argument).to_owned()).collect(),
            timeout,
        });
        self.responses
            .lock()
            .expect("fixture runner lock")
            .get(program)
            .cloned()
            .unwrap_or_else(|| Err(format!("未找到命令 {program}（测试未配置）")))
    }
}

const HOSTNAME: &str = "fixture-host\n";

const ROUTE_TABLE: &str =
    "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
lo\t0000007F\t00000000\t0001\t0\t0\t0\t000000FF\t0\t0\t0\n\
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
enp0s31f6\t0000000A\t00000000\t0001\t0\t0\t100\t0000FFFF\t0\t0\t0\n";

const FIB_TRIE: &str = r#"Id 1:
  +-- 0.0.0.0/0 1 0 0
     |-- 0.0.0.0
        /1 universe UNICAST
Local:
  +-- 127.0.0.0/8 2 0 8388608 1
     |-- 127.0.0.0
        /8 host LOCAL
     |-- 127.0.0.1
        /32 host LOCAL
  +-- 192.168.1.0/24 2 0 16777216 1
     |-- 192.168.1.0
        /24 host LOCAL
     |-- 192.168.1.42
        /32 host LOCAL
"#;

const IF_INET6: &str = "\
00000000000000000000000000000001 01 80 10 80       lo
fe800000000000000000000000000042 02 40 20 80    wlan0
";

const WIRELESS: &str = r#"Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE
 face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22
wlan0: 0000   59.  -51.  -256        0      0      0      0      0        0
"#;

const RESOLV_CONF: &str = "# fixture resolver\n\
nameserver 192.168.1.1\n\
nameserver 1.1.1.1\n\
search lan\n\
options edns0 trust-ad\n";

const PORTS_JSON: &str = r#"[
  {"protocol":"TCP","address":"127.0.0.1","port":631,"pid":123,"process":"cupsd",
   "command":"/nix/store/x/cupsd","user":"root","age":"1m","inode":7,"docker":""},
  {"protocol":"TCP","address":"0.0.0.0","port":22,"pid":456,"process":"sshd",
   "command":"/nix/store/y/sshd","user":"root","age":"2m","inode":8,"docker":"web"}
]
"#;

const IW_LINK: &str = "Connected to aa:bb:cc:dd:ee:ff (on wlan0)\n\tSSID: FixtureNet\n\tfreq: 5180\n\tsignal: -50 dBm\n";

/// One fixture host: `/proc`-like and `/sys`-like trees plus a resolv.conf.
pub struct NetworkFixture {
    pub dir: TempDir,
    pub paths: Paths,
}

impl NetworkFixture {
    pub fn new() -> Self {
        let dir = TempDir::new("network");
        let proc_root = dir.dir("proc");
        dir.dir("proc/net");
        dir.dir("proc/sys/kernel");
        let sys_root = dir.dir("sys");
        dir.dir("sys/class/net");
        dir.file("proc/sys/kernel/hostname", HOSTNAME);
        dir.file("proc/net/route", ROUTE_TABLE);
        dir.file("proc/net/fib_trie", FIB_TRIE);
        dir.file("proc/net/if_inet6", IF_INET6);
        dir.file("proc/net/wireless", WIRELESS);
        let net = sys_root.join("class/net");
        write_link(
            &net,
            "lo",
            772,
            "unknown",
            "0x9",
            "00:00:00:00:00:00",
            false,
        );
        write_link(&net, "wlan0", 1, "up", "0x3", "aa:bb:cc:dd:ee:01", true);
        write_link(
            &net,
            "enp0s31f6",
            1,
            "down",
            "0x2",
            "aa:bb:cc:dd:ee:02",
            false,
        );
        let resolv_conf = dir.file("resolv.conf", RESOLV_CONF);
        Self {
            dir,
            paths: Paths {
                proc_root,
                sys_root,
                resolv_conf,
            },
        }
    }

    /// Options pointed at this fixture, without a ports source.
    pub fn options(&self) -> Options {
        Options {
            json: false,
            paths: self.paths.clone(),
            ports_json: None,
        }
    }

    /// Write the ports fixture and return its path (the caller puts it in
    /// `Options::ports_json`).
    pub fn write_ports_json(&self) -> PathBuf {
        self.dir.file("ports.json", PORTS_JSON)
    }

    /// Configure the fake `iw` query used by the Wi-Fi probe.
    pub fn install_iw(&self, runner: &FakeRunner) {
        runner.respond("iw", Ok(CommandOutput::success(IW_LINK)));
    }

    /// Configure the fake `mayon-tools ports --json` command.
    pub fn install_ports_command(&self, runner: &FakeRunner) {
        runner.respond("mayon-tools", Ok(CommandOutput::success(PORTS_JSON)));
    }
}

impl Default for NetworkFixture {
    fn default() -> Self {
        Self::new()
    }
}

/// Convenience constructor used by tests.
pub fn network_fixture() -> NetworkFixture {
    NetworkFixture::new()
}

fn write_link(
    net: &Path,
    name: &str,
    kind: u32,
    operstate: &str,
    flags: &str,
    mac: &str,
    wireless: bool,
) {
    let base = net.join(name);
    fs::create_dir_all(&base).expect("create fixture link");
    fs::write(base.join("type"), format!("{kind}\n")).expect("write fixture link type");
    fs::write(base.join("operstate"), format!("{operstate}\n")).expect("write fixture operstate");
    fs::write(base.join("flags"), format!("{flags}\n")).expect("write fixture flags");
    fs::write(base.join("address"), format!("{mac}\n")).expect("write fixture mac");
    if wireless {
        fs::create_dir_all(base.join("wireless")).expect("create fixture wireless marker");
    }
}
