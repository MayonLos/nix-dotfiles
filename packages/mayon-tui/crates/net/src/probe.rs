//! Read-only probes for links, routes, DNS, Wi-Fi, listening ports and latency.
//!
//! Everything here is file parsing or one bounded command; no probe writes
//! configuration, changes an interface or needs root. The parsers are pure
//! functions so the unit tests feed them fixture text (and the integration tests
//! feed a fixture directory tree) without touching the real host or network.

use std::{
    collections::BTreeMap,
    fs,
    net::{Ipv4Addr, Ipv6Addr},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

use crate::{
    cli::Paths,
    model::{
        DefaultRoute, DnsConfig, Family, Interface, InterfaceKind, PortEntry, PortsReport,
        Snapshot, WifiState,
    },
    runner::Runner,
};

/// Upper bound for `mayon-tools ports --json`; the scan is local but the TUI
/// must not stall behind a wedged toolbox.
const PORTS_TIMEOUT: Duration = Duration::from_secs(3);
/// `iw dev <if> link` is a local netlink query; a timeout only protects against a
/// broken driver.
const IW_TIMEOUT: Duration = Duration::from_secs(1);
/// One packet with `-W 2` plus process overhead still fits well below this.
const PING_TIMEOUT: Duration = Duration::from_secs(5);

/// Seconds since the Unix epoch, for the snapshot timestamp.
pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

/// Collect the full file-based snapshot, including optional `iw` queries.
///
/// A missing or unreadable file becomes a warning (or a `dns.error`); it never
/// aborts the snapshot. Only `mayon-tools` and `ping` are executed elsewhere, so
/// this function is safe to call at startup: it reads local state and never
/// sends a packet.
pub fn collect(paths: &Paths, runner: &dyn Runner) -> Snapshot {
    let mut warnings = Vec::new();
    let hostname = read_hostname(&paths.proc_root);
    let route_entries = read_route_entries(&paths.proc_root, &mut warnings);
    let routes = default_routes(&paths.proc_root, &route_entries, &mut warnings);
    let ipv4 = read_ipv4_addresses(&paths.proc_root, &route_entries, &mut warnings);
    let ipv6 = read_ipv6_addresses(&paths.proc_root);
    let wireless = read_wireless(&paths.proc_root);
    let dns = read_dns(&paths.resolv_conf);
    let interfaces = read_interfaces(paths, &ipv4, &ipv6, &wireless, runner, &mut warnings);
    Snapshot {
        hostname,
        captured_at: now_epoch(),
        interfaces,
        routes,
        dns,
        warnings,
    }
}

// ---- links ---------------------------------------------------------------

struct LinkAttr {
    name: String,
    kind: InterfaceKind,
    up: bool,
    state: String,
    mac: Option<String>,
}

fn read_interfaces(
    paths: &Paths,
    ipv4: &[(String, String)],
    ipv6: &[(String, String)],
    wireless: &BTreeMap<String, WirelessSignal>,
    runner: &dyn Runner,
    warnings: &mut Vec<String>,
) -> Vec<Interface> {
    let directory = paths.sys_root.join("class/net");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!("读取 {} 失败：{error}", directory.display()));
            return Vec::new();
        }
    };
    let mut links: Vec<LinkAttr> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| read_link(&directory, &name))
        .collect();
    links.sort_by(|left, right| {
        kind_rank(left.kind)
            .cmp(&kind_rank(right.kind))
            .then_with(|| left.name.cmp(&right.name))
    });
    links
        .into_iter()
        .map(|link| {
            let mut addresses: Vec<String> = ipv4
                .iter()
                .chain(ipv6.iter())
                .filter(|(interface, _)| *interface == link.name)
                .map(|(_, address)| address.clone())
                .collect();
            addresses.sort_by_key(|address| address_key(address));
            addresses.dedup();
            let wifi = if link.kind == InterfaceKind::Wifi {
                Some(read_wifi_state(&link.name, wireless, runner))
            } else {
                None
            };
            Interface {
                name: link.name,
                kind: link.kind,
                up: link.up,
                state: link.state,
                mac: link.mac,
                addresses,
                wifi,
            }
        })
        .collect()
}

fn kind_rank(kind: InterfaceKind) -> u8 {
    match kind {
        InterfaceKind::Loopback => 0,
        InterfaceKind::Wifi => 1,
        InterfaceKind::Ethernet => 2,
        InterfaceKind::Other => 3,
    }
}

/// Sort key for addresses: IPv4 first, then global IPv6, then link-local IPv6.
fn address_key(address: &str) -> (u8, String) {
    let ip = address.split_once('/').map_or(address, |(ip, _prefix)| ip);
    let rank = if !ip.contains(':') {
        0
    } else if ip.to_ascii_lowercase().starts_with("fe80:") {
        2
    } else {
        1
    };
    (rank, address.to_owned())
}

fn read_link(directory: &Path, name: &str) -> LinkAttr {
    let base = directory.join(name);
    let state = read_trimmed(&base.join("operstate")).unwrap_or_else(|| "unknown".to_owned());
    let flags = read_trimmed(&base.join("flags"))
        .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok());
    let up = flags.map_or(state == "up", |flags| flags & 1 != 0);
    let mac = read_trimmed(&base.join("address")).filter(|address| !address.is_empty());
    LinkAttr {
        kind: detect_kind(&base, name),
        name: name.to_owned(),
        up,
        state,
        mac,
    }
}

fn detect_kind(base: &Path, name: &str) -> InterfaceKind {
    match read_trimmed(&base.join("type")).and_then(|value| value.parse::<u32>().ok()) {
        // ARPHRD_LOOPBACK.
        Some(772) => InterfaceKind::Loopback,
        // ARPHRD_ETHER also covers Wi-Fi; the cfg80211 marker tells them apart.
        Some(1) if base.join("wireless").exists() || name.starts_with("wl") => InterfaceKind::Wifi,
        Some(1) => InterfaceKind::Ethernet,
        Some(_) => InterfaceKind::Other,
        None if name == "lo" => InterfaceKind::Loopback,
        None if name.starts_with("wl") => InterfaceKind::Wifi,
        None if name.starts_with("eth") || name.starts_with("en") => InterfaceKind::Ethernet,
        None => InterfaceKind::Other,
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
}

/// Wi-Fi signal from `/proc/net/wireless`, plus the optional `iw` SSID query.
///
/// `iw` is queried only for wireless links and its absence is recorded in
/// `error` instead of failing the whole snapshot.
fn read_wifi_state(
    name: &str,
    wireless: &BTreeMap<String, WirelessSignal>,
    runner: &dyn Runner,
) -> WifiState {
    let signal = wireless.get(name).copied();
    let mut ssid = None;
    let mut iw_signal = None;
    let mut error = None;
    match runner.run("iw", &["dev", name, "link"], IW_TIMEOUT) {
        Ok(output) => {
            let (parsed_ssid, parsed_signal) = parse_iw_link(&output.stdout);
            ssid = parsed_ssid;
            iw_signal = parsed_signal;
            // An associated query that prints "Not connected" already answered
            // the question; only unexpected failures need a message.
            let not_connected =
                output.stdout.contains("Not connected") || output.stderr.contains("Not connected");
            if output.code != Some(0) && !not_connected {
                let detail = first_line(&output.stderr)
                    .or_else(|| first_line(&output.stdout))
                    .unwrap_or_default();
                error = Some(format!(
                    "iw dev {name} link 失败（退出码 {}）：{detail}",
                    output
                        .code
                        .map_or_else(|| "信号".to_owned(), |code| code.to_string())
                ));
            }
        }
        Err(message) => error = Some(message),
    }
    WifiState {
        ssid,
        signal_dbm: signal.and_then(|signal| signal.signal_dbm).or(iw_signal),
        link_quality: signal.and_then(|signal| signal.link_quality),
        error,
    }
}

fn parse_iw_link(text: &str) -> (Option<String>, Option<i32>) {
    let mut ssid = None;
    let mut signal = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("SSID:") {
            let value = value.trim();
            if !value.is_empty() && value != "--" {
                ssid = Some(value.to_owned());
            }
        } else if let Some(value) = line.strip_prefix("signal:") {
            signal = value
                .split_whitespace()
                .next()
                .and_then(|token| token.parse::<i32>().ok());
        }
    }
    (ssid, signal)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WirelessSignal {
    link_quality: Option<u8>,
    signal_dbm: Option<i32>,
}

fn read_wireless(proc_root: &Path) -> BTreeMap<String, WirelessSignal> {
    // cfg80211 hosts without wireless-extensions simply have no file; that is
    // not an error, the interfaces then show no signal.
    fs::read_to_string(proc_root.join("net/wireless"))
        .map_or_else(|_| BTreeMap::new(), |text| parse_wireless(&text))
}

fn parse_wireless(text: &str) -> BTreeMap<String, WirelessSignal> {
    let mut signals = BTreeMap::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || name.contains('|') {
            continue;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        signals.insert(
            name.to_owned(),
            WirelessSignal {
                link_quality: parse_dotted(fields[1]).and_then(|value| value.parse().ok()),
                // -256 (and similar sentinels) means "no measurement".
                signal_dbm: parse_dotted(fields[2])
                    .and_then(|value| value.parse::<i32>().ok())
                    .filter(|value| *value >= -200),
            },
        );
    }
    signals
}

/// `/proc/net/wireless` prints `59.` and `-51.`; the trailing dot is not part of
/// the number.
fn parse_dotted(value: &str) -> Option<&str> {
    let value = value.trim_end_matches('.');
    (!value.is_empty()).then_some(value)
}

// ---- routes --------------------------------------------------------------

struct RouteEntry {
    interface: String,
    destination: Ipv4Addr,
    prefix: u8,
    gateway: Option<Ipv4Addr>,
}

fn read_route_entries(proc_root: &Path, warnings: &mut Vec<String>) -> Vec<RouteEntry> {
    let path = proc_root.join("net/route");
    match fs::read_to_string(&path) {
        Ok(text) => parse_route_table(&text),
        Err(error) => {
            warnings.push(format!("读取 {} 失败：{error}", path.display()));
            Vec::new()
        }
    }
}

fn parse_route_table(text: &str) -> Vec<RouteEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        // Header row and short/malformed lines are skipped.
        if fields.len() < 8 || fields[0] == "Iface" {
            continue;
        }
        let (Some(destination), Some(mask)) = (ipv4_from_hex(fields[1]), ipv4_from_hex(fields[7]))
        else {
            continue;
        };
        let flags = u16::from_str_radix(fields[3], 16).unwrap_or(0);
        // RTF_GATEWAY; a zero gateway is a connected route even when the flag is
        // set in a fixture.
        let gateway = if flags & 0x2 != 0 {
            ipv4_from_hex(fields[2]).filter(|gateway| !gateway.is_unspecified())
        } else {
            None
        };
        entries.push(RouteEntry {
            interface: fields[0].to_owned(),
            destination,
            prefix: u32::from(mask).count_ones() as u8,
            gateway,
        });
    }
    entries
}

/// `/proc/net/route` prints the address as a host-order u32 whose little-endian
/// bytes are the network-order address (`00005C64` → 100.92.0.0).
fn ipv4_from_hex(value: &str) -> Option<Ipv4Addr> {
    u32::from_str_radix(value, 16)
        .ok()
        .map(|value| Ipv4Addr::from(value.to_le_bytes()))
}

fn default_routes(
    proc_root: &Path,
    entries: &[RouteEntry],
    warnings: &mut Vec<String>,
) -> Vec<DefaultRoute> {
    let mut routes: Vec<DefaultRoute> = entries
        .iter()
        .filter(|entry| entry.destination.is_unspecified() && entry.prefix == 0)
        .map(|entry| DefaultRoute {
            family: Family::Ipv4,
            gateway: entry.gateway.map(|gateway| gateway.to_string()),
            interface: entry.interface.clone(),
        })
        .collect();
    routes.extend(read_ipv6_default_routes(proc_root, warnings));
    routes
}

fn read_ipv6_default_routes(proc_root: &Path, warnings: &mut Vec<String>) -> Vec<DefaultRoute> {
    let path = proc_root.join("net/ipv6_route");
    match fs::read_to_string(&path) {
        Ok(text) => parse_ipv6_default_routes(&text),
        // IPv6 can be disabled at boot; a missing table is not a failure.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            warnings.push(format!("读取 {} 失败：{error}", path.display()));
            Vec::new()
        }
    }
}

fn parse_ipv6_default_routes(text: &str) -> Vec<DefaultRoute> {
    let mut routes = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let default_destination = fields[0].chars().all(|character| character == '0');
        if !default_destination || fields[1] != "00" {
            continue;
        }
        let gateway = ipv6_from_hex(fields[4]).filter(|gateway| !gateway.is_unspecified());
        let interface = fields[9].to_owned();
        // The kernel keeps an on-link `::/0 dev lo` placeholder; showing it as
        // the IPv6 default route would be misleading.
        if gateway.is_none() && interface == "lo" {
            continue;
        }
        routes.push(DefaultRoute {
            family: Family::Ipv6,
            gateway: gateway.map(|gateway| gateway.to_string()),
            interface,
        });
    }
    routes
}

fn ipv6_from_hex(value: &str) -> Option<Ipv6Addr> {
    if value.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (index, chunk) in value.as_bytes().chunks(2).enumerate() {
        let chunk = std::str::from_utf8(chunk).ok()?;
        bytes[index] = u8::from_str_radix(chunk, 16).ok()?;
    }
    Some(Ipv6Addr::from(bytes))
}

// ---- addresses -----------------------------------------------------------

fn read_ipv4_addresses(
    proc_root: &Path,
    routes: &[RouteEntry],
    warnings: &mut Vec<String>,
) -> Vec<(String, String)> {
    let path = proc_root.join("net/fib_trie");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            warnings.push(format!("读取 {} 失败：{error}", path.display()));
            return Vec::new();
        }
    };
    if routes.is_empty() {
        warnings.push("没有 IPv4 路由表，无法把本机 IPv4 地址映射到接口".to_owned());
        return Vec::new();
    }
    let mut addresses: Vec<(String, String)> = parse_fib_trie(&text)
        .into_iter()
        .filter_map(|address| {
            let (interface, prefix) = map_ipv4(address, routes)?;
            Some((interface, format!("{address}/{prefix}")))
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses
}

/// Local IPv4 addresses from `/proc/net/fib_trie`.
///
/// Only `host LOCAL` entries are local addresses; the table also lists the
/// network address of each local route, which is not a host address and is
/// filtered out by the longest-prefix route match in [`map_ipv4`].
fn parse_fib_trie(text: &str) -> Vec<Ipv4Addr> {
    let mut addresses = Vec::new();
    let mut candidate: Option<Ipv4Addr> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("|-- ") {
            candidate = rest
                .split_whitespace()
                .next()
                .and_then(|ip| ip.parse().ok());
        } else if let Some(rest) = line.strip_prefix('/') {
            let mut parts = rest.split_whitespace();
            let _prefix = parts.next();
            let is_local_host = parts.next() == Some("host") && parts.next() == Some("LOCAL");
            if let Some(address) = candidate.take() {
                if is_local_host && !address.is_unspecified() && !address.is_broadcast() {
                    addresses.push(address);
                }
            }
        } else {
            candidate = None;
        }
    }
    addresses
}

/// Longest-prefix match of a local address against the connected routes.
///
/// Returns the interface and the route prefix, which is the prefix `ip addr`
/// prints for the address. The route's network address itself is skipped: the
/// kernel lists it as a local route without it being a host address.
fn map_ipv4(address: Ipv4Addr, routes: &[RouteEntry]) -> Option<(String, u8)> {
    let mut best: Option<&RouteEntry> = None;
    for route in routes {
        if route.prefix == 0 || route.destination.is_unspecified() {
            continue;
        }
        if !contains_ipv4(route.destination, route.prefix, address) {
            continue;
        }
        if address == route.destination {
            return None;
        }
        if best.is_none_or(|current| route.prefix > current.prefix) {
            best = Some(route);
        }
    }
    if let Some(route) = best {
        return Some((route.interface.clone(), route.prefix));
    }
    // The kernel local table is not exported by /proc/net/route on every host,
    // so the loopback address needs no route entry. The network address itself
    // is not a host address.
    (address.is_loopback() && address != Ipv4Addr::new(127, 0, 0, 0)).then(|| ("lo".to_owned(), 8))
}

fn contains_ipv4(network: Ipv4Addr, prefix: u8, address: Ipv4Addr) -> bool {
    if prefix == 0 {
        return true;
    }
    if prefix >= 32 {
        return network == address;
    }
    let mask = u32::MAX << (32 - u32::from(prefix));
    (u32::from(network) & mask) == (u32::from(address) & mask)
}

fn read_ipv6_addresses(proc_root: &Path) -> Vec<(String, String)> {
    // `/proc/net/if_inet6` is absent when IPv6 is disabled; that is normal.
    fs::read_to_string(proc_root.join("net/if_inet6")).map_or_else(
        |_| Vec::new(),
        |text| {
            let mut addresses: Vec<(String, String)> = parse_if_inet6(&text);
            addresses.sort();
            addresses.dedup();
            addresses
        },
    )
}

fn parse_if_inet6(text: &str) -> Vec<(String, String)> {
    let mut addresses = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        // address, ifindex, prefix length, scope, flags, interface name
        if fields.len() < 6 {
            continue;
        }
        let Some(address) = ipv6_from_hex(fields[0]) else {
            continue;
        };
        let Ok(prefix) = u8::from_str_radix(fields[2], 16) else {
            continue;
        };
        addresses.push((fields[5].to_owned(), format!("{address}/{prefix}")));
    }
    addresses
}

// ---- DNS -----------------------------------------------------------------

fn read_hostname(proc_root: &Path) -> Option<String> {
    read_trimmed(&proc_root.join("sys/kernel/hostname")).filter(|name| !name.is_empty())
}

fn read_dns(path: &Path) -> DnsConfig {
    let label = path.display().to_string();
    match fs::read_to_string(path) {
        Ok(text) => {
            let (nameservers, search, options) = parse_resolv_conf(&text);
            DnsConfig {
                path: label,
                nameservers,
                search,
                options,
                error: None,
            }
        }
        Err(error) => {
            let message = format!("读取 {label} 失败：{error}");
            DnsConfig {
                path: label,
                nameservers: Vec::new(),
                search: Vec::new(),
                options: Vec::new(),
                error: Some(message),
            }
        }
    }
}

fn parse_resolv_conf(text: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut nameservers = Vec::new();
    let mut search = Vec::new();
    let mut options = Vec::new();
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        let mut fields = line.split_whitespace();
        let Some(keyword) = fields.next() else {
            continue;
        };
        match keyword {
            "nameserver" => {
                if let Some(value) = fields.next() {
                    nameservers.push(value.to_owned());
                }
            }
            "search" | "domain" => search.extend(fields.map(str::to_owned)),
            "options" => options.extend(fields.map(str::to_owned)),
            _ => {}
        }
    }
    (nameservers, search, options)
}

// ---- listening ports -----------------------------------------------------

/// Read the listener summary from `mayon-tools ports --json`, or from a fixture
/// file when `ports_json` is set (tests and offline overrides).
///
/// A missing command, a non-zero exit or invalid JSON all become a
/// [`PortsReport`] with `available: false` and a Chinese `error`; the caller
/// keeps showing links, routes and DNS.
pub fn read_ports(ports_json: Option<&Path>, runner: &dyn Runner) -> PortsReport {
    if let Some(path) = ports_json {
        let source = path.display().to_string();
        return match fs::read_to_string(path) {
            Ok(text) => parse_ports_report(&source, &text),
            Err(error) => {
                PortsReport::unavailable(source, format!("读取监听端口 JSON 失败：{error}"))
            }
        };
    }
    let source = "mayon-tools ports --json";
    match runner.run("mayon-tools", &["ports", "--json"], PORTS_TIMEOUT) {
        Err(error) => PortsReport::unavailable(source, error),
        Ok(output) => match output.code {
            Some(0) => parse_ports_report(source, &output.stdout),
            Some(code) => {
                let detail = first_line(&output.stderr)
                    .or_else(|| first_line(&output.stdout))
                    .unwrap_or_default();
                PortsReport::unavailable(
                    source,
                    format!("mayon-tools ports --json 退出码 {code}：{detail}"),
                )
            }
            None => PortsReport::unavailable(source, "mayon-tools ports --json 被信号终止"),
        },
    }
}

fn parse_ports_report(source: &str, text: &str) -> PortsReport {
    match parse_listeners(text) {
        Ok(listeners) => PortsReport::ready(source, listeners),
        Err(error) => PortsReport::unavailable(source, error),
    }
}

#[derive(Deserialize)]
struct RawListener {
    protocol: String,
    address: String,
    port: u16,
    #[serde(default)]
    pid: Option<i32>,
    #[serde(default)]
    process: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    command: String,
    #[serde(default)]
    docker: String,
}

/// Parse the JSON array emitted by `mayon-tools ports --json`.
///
/// Unknown fields are ignored on purpose: the port tool may add attributes and
/// this crate must keep reading it.
fn parse_listeners(text: &str) -> Result<Vec<PortEntry>, String> {
    let raw: Vec<RawListener> =
        serde_json::from_str(text).map_err(|error| format!("监听端口 JSON 无法解析：{error}"))?;
    Ok(raw
        .into_iter()
        .map(|listener| PortEntry {
            protocol: listener.protocol,
            address: listener.address,
            port: listener.port,
            pid: listener.pid,
            process: listener.process,
            user: listener.user,
            command: listener.command,
            docker: (!listener.docker.is_empty()).then_some(listener.docker),
        })
        .collect())
}

// ---- latency -------------------------------------------------------------

/// Send exactly one bounded ICMP echo to the default gateway.
///
/// This is the only probe that touches the network, and the TUI calls it only
/// when the user presses `p`. `-c 1 -W 2` bounds the packet work; the runner's
/// timeout bounds a stuck process on top of that.
pub fn ping_gateway(runner: &dyn Runner, route: &DefaultRoute) -> Result<u64, String> {
    let Some(gateway) = route.gateway.as_deref() else {
        return Err("默认路由没有网关，无法探测延迟".to_owned());
    };
    let mut arguments: Vec<&str> = Vec::new();
    if route.family == Family::Ipv6 {
        arguments.push("-6");
    }
    arguments.extend_from_slice(&["-c", "1", "-W", "2", "-n"]);
    arguments.push(gateway);
    let output = runner.run("ping", &arguments, PING_TIMEOUT)?;
    match output.code {
        Some(0) => parse_ping_latency(&output.stdout)
            .map(round_millis)
            .ok_or_else(|| "无法从 ping 输出解析延迟".to_owned()),
        Some(code) => {
            let detail = first_line(&output.stderr)
                .or_else(|| first_line(&output.stdout))
                .unwrap_or_default();
            if detail.is_empty() {
                Err(format!("ping 失败（退出码 {code}）"))
            } else {
                Err(format!("ping 失败（退出码 {code}）：{detail}"))
            }
        }
        None => Err("ping 被信号终止".to_owned()),
    }
}

fn parse_ping_latency(text: &str) -> Option<f64> {
    for marker in ["time=", "time "] {
        if let Some(index) = text.find(marker) {
            let rest = &text[index + marker.len()..];
            let number: String = rest
                .chars()
                .take_while(|character| character.is_ascii_digit() || *character == '.')
                .collect();
            if let Ok(value) = number.parse::<f64>() {
                return Some(value);
            }
        }
    }
    None
}

fn round_millis(value: f64) -> u64 {
    if value.is_finite() && value >= 0.0 {
        value.round() as u64
    } else {
        0
    }
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolv_conf_lists_servers_search_and_options() {
        let (nameservers, search, options) = parse_resolv_conf(
            "# managed by systemd-resolved\n\
             nameserver 127.0.0.53\n\
             nameserver 1.1.1.1 ; secondary\n\
             search lan example.com\n\
             domain fallback\n\
             options edns0 trust-ad\n",
        );
        assert_eq!(nameservers, ["127.0.0.53", "1.1.1.1"]);
        assert_eq!(search, ["lan", "example.com", "fallback"]);
        assert_eq!(options, ["edns0", "trust-ad"]);
    }

    #[test]
    fn route_table_decodes_little_endian_addresses_and_prefixes() {
        let entries = parse_route_table(
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
             wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
             wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].destination, Ipv4Addr::UNSPECIFIED);
        assert_eq!(entries[0].prefix, 0);
        assert_eq!(entries[0].gateway, Some(Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(entries[1].prefix, 24);
        assert_eq!(entries[1].gateway, None);
    }

    #[test]
    fn fib_trie_keeps_only_local_host_addresses() {
        let addresses = parse_fib_trie(
            "Id 1:\n\
             Local:\n\
             \x20 +-- 127.0.0.0/8 2 0 8388608 1\n\
             \x20    |-- 127.0.0.0\n\
             \x20       /8 host LOCAL\n\
             \x20    |-- 127.0.0.1\n\
             \x20       /32 host LOCAL\n\
             \x20 +-- 192.168.1.0/24 2 0 16777216 1\n\
             \x20    |-- 192.168.1.42\n\
             \x20       /32 host LOCAL\n\
             \x20    |-- 192.168.1.255\n\
             \x20       /32 link BROADCAST\n",
        );
        assert_eq!(
            addresses,
            [
                Ipv4Addr::new(127, 0, 0, 0),
                Ipv4Addr::new(127, 0, 0, 1),
                Ipv4Addr::new(192, 168, 1, 42)
            ]
        );
    }

    #[test]
    fn local_addresses_map_to_the_connected_interface_and_skip_network_addresses() {
        let entries = parse_route_table(
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
             lo\t0000007F\t00000000\t0001\t0\t0\t0\t000000FF\t0\t0\t0\n\
             wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n",
        );
        assert_eq!(
            map_ipv4(Ipv4Addr::new(127, 0, 0, 1), &entries),
            Some(("lo".to_owned(), 8))
        );
        assert_eq!(
            map_ipv4(Ipv4Addr::new(192, 168, 1, 42), &entries),
            Some(("wlan0".to_owned(), 24))
        );
        // The network address of the loopback route is listed as local by the
        // kernel but is not a host address.
        assert_eq!(map_ipv4(Ipv4Addr::new(127, 0, 0, 0), &entries), None);
    }

    #[test]
    fn loopback_maps_without_a_route_entry() {
        // Real hosts often export only the default table in /proc/net/route;
        // 127.0.0.1 must still map to lo with the /8 prefix `ip addr` prints.
        let entries = parse_route_table(
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
             wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n",
        );
        assert_eq!(
            map_ipv4(Ipv4Addr::new(127, 0, 0, 1), &entries),
            Some(("lo".to_owned(), 8))
        );
        assert_eq!(map_ipv4(Ipv4Addr::new(127, 0, 0, 0), &entries), None);
    }

    #[test]
    fn ipv6_tables_decode_addresses_and_defaults() {
        assert_eq!(
            ipv6_from_hex("fe800000000000000000000000000042"),
            Some("fe80::42".parse().unwrap())
        );
        assert_eq!(ipv6_from_hex("not-hex"), None);
        let addresses = parse_if_inet6(
            "00000000000000000000000000000001 01 80 10 80       lo\n\
             fe800000000000000000000000000042 02 40 20 80    wlan0\n",
        );
        assert_eq!(
            addresses,
            [
                ("lo".to_owned(), "::1/128".to_owned()),
                ("wlan0".to_owned(), "fe80::42/64".to_owned())
            ]
        );
        let routes = parse_ipv6_default_routes(
            "00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
             00000000000000000000000000000000 00000100 00000001 00000000 00000001 lo\n\
             00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
             fe800000000000000000000000000001 00000100 00000001 00000000 00000001 wlan0\n",
        );
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].family, Family::Ipv6);
        assert_eq!(routes[0].gateway.as_deref(), Some("fe80::1"));
        assert_eq!(routes[0].interface, "wlan0");
    }

    #[test]
    fn wireless_headers_are_ignored_and_trailing_dots_parsed() {
        let signals = parse_wireless(
            "Inter-| sta-|   Quality        |   Discarded packets\n\
             \x20face | tus | link level noise |  nwid  crypt   frag  retry   misc\n\
             wlp0s20f3: 0000   59.  -51.  -256        0      0      0      0      0        0\n",
        );
        assert_eq!(
            signals.get("wlp0s20f3"),
            Some(&WirelessSignal {
                link_quality: Some(59),
                signal_dbm: Some(-51)
            })
        );
    }

    #[test]
    fn iw_link_output_yields_ssid_and_signal() {
        let (ssid, signal) = parse_iw_link(
            "Connected to aa:bb:cc:dd:ee:ff (on wlan0)\n\tSSID: FixtureNet\n\tfreq: 5180\n\tsignal: -50 dBm\n",
        );
        assert_eq!(ssid.as_deref(), Some("FixtureNet"));
        assert_eq!(signal, Some(-50));
        assert_eq!(parse_iw_link("Not connected.\n"), (None, None));
    }

    #[test]
    fn ping_latency_parses_iputils_and_busybox_output() {
        assert_eq!(
            parse_ping_latency("64 bytes from 192.168.1.1: icmp_seq=1 ttl=64 time=3.42 ms"),
            Some(3.42)
        );
        assert_eq!(parse_ping_latency("seq=0 time 12.5 ms"), Some(12.5));
        assert_eq!(parse_ping_latency("no timing here"), None);
    }

    #[test]
    fn listeners_parse_unknown_fields_and_flag_docker() {
        let listeners = parse_listeners(
            r#"[{"protocol":"TCP","address":"127.0.0.1","port":631,"pid":123,
                 "process":"cupsd","user":"root","command":"/nix/store/x/cupsd",
                 "docker":"","age":"1m","inode":7},
                {"protocol":"UDP","address":"0.0.0.0","port":53,"process":"dnsmasq"}]"#,
        )
        .expect("fixture JSON must parse");
        assert_eq!(listeners.len(), 2);
        assert_eq!(listeners[0].pid, Some(123));
        assert_eq!(listeners[0].docker, None);
        assert_eq!(listeners[1].docker, None);
        assert_eq!(listeners[1].pid, None);
    }

    #[test]
    fn invalid_listener_json_is_an_error_not_a_panic() {
        let error = parse_listeners("not json").unwrap_err();
        assert!(error.contains("无法解析"), "unexpected error: {error}");
    }

    #[test]
    fn ping_arguments_are_bounded_to_one_packet() {
        use crate::runner::CommandOutput;
        use crate::test_support::FakeRunner;
        let runner = FakeRunner::default();
        runner.respond(
            "ping",
            Ok(CommandOutput::success(
                "64 bytes from 192.168.1.1: icmp_seq=1 ttl=64 time=7.4 ms\n",
            )),
        );
        let route = DefaultRoute {
            family: Family::Ipv4,
            gateway: Some("192.168.1.1".to_owned()),
            interface: "wlan0".to_owned(),
        };
        assert_eq!(ping_gateway(&runner, &route), Ok(7));
        let calls = runner.calls();
        assert_eq!(calls[0].program, "ping");
        assert_eq!(calls[0].args, ["-c", "1", "-W", "2", "-n", "192.168.1.1"]);
        assert_eq!(calls[0].timeout, PING_TIMEOUT);
    }

    #[test]
    fn ping_failures_are_chinese_and_keep_the_detail() {
        use crate::runner::CommandOutput;
        use crate::test_support::FakeRunner;
        let runner = FakeRunner::default();
        runner.respond(
            "ping",
            Ok(CommandOutput {
                code: Some(1),
                stdout: String::new(),
                stderr: "From 192.168.1.42: Destination Host Unreachable\n".to_owned(),
            }),
        );
        let route = DefaultRoute {
            family: Family::Ipv4,
            gateway: Some("192.168.1.1".to_owned()),
            interface: "wlan0".to_owned(),
        };
        let error = ping_gateway(&runner, &route).unwrap_err();
        assert!(error.contains("ping 失败"), "unexpected error: {error}");
        assert!(error.contains("Destination Host Unreachable"));
    }

    #[test]
    fn ping_without_a_gateway_is_explained() {
        let runner = crate::test_support::FakeRunner::default();
        let route = DefaultRoute {
            family: Family::Ipv6,
            gateway: None,
            interface: "wlan0".to_owned(),
        };
        let error = ping_gateway(&runner, &route).unwrap_err();
        assert!(error.contains("没有网关"), "unexpected error: {error}");
    }
}
