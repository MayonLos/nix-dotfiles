//! Stable data model shared by the probes, the `--json` document and the TUI.
//!
//! Every field that can be missing stays in the JSON document as `null` instead
//! of disappearing, so scripts can rely on one fixed shape. Addresses are
//! rendered as `address/prefix` strings (the same form `ip addr` prints) and
//! units are part of the field name (`signal_dbm`). Nothing here is ever
//! written back to the host: the model is a snapshot assembled from read-only
//! probes.

use serde::Serialize;

/// What a network interface is, for display grouping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InterfaceKind {
    Loopback,
    Wifi,
    Ethernet,
    Other,
}

impl InterfaceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Loopback => "回环",
            Self::Wifi => "Wi‑Fi",
            Self::Ethernet => "以太网",
            Self::Other => "其他",
        }
    }
}

/// Address family of a default route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Ipv4,
    Ipv6,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ipv4 => "IPv4",
            Self::Ipv6 => "IPv6",
        }
    }
}

/// Wi-Fi state of one wireless interface.
///
/// The signal comes from `/proc/net/wireless`; the SSID needs the optional `iw`
/// command. When both are unavailable the fields stay `null` and `error` names
/// the missing piece instead of aborting the snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WifiState {
    pub ssid: Option<String>,
    pub signal_dbm: Option<i32>,
    pub link_quality: Option<u8>,
    pub error: Option<String>,
}

/// One link with its addresses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Interface {
    pub name: String,
    pub kind: InterfaceKind,
    /// IFF_UP from `/sys/class/net/<if>/flags`; loopback reports `unknown`
    /// operstate even while it is up, so the flag is the reliable signal.
    pub up: bool,
    /// Raw `operstate` (`up`, `down`, `unknown`, `dormant`, …).
    pub state: String,
    pub mac: Option<String>,
    /// `address/prefix` strings, IPv4 first then IPv6 (global before link-local).
    pub addresses: Vec<String>,
    /// Only set for [`InterfaceKind::Wifi`].
    pub wifi: Option<WifiState>,
}

/// One default route (`0.0.0.0/0` or `::/0`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DefaultRoute {
    pub family: Family,
    /// `null` for an on-link default route or a blackhole route without a next hop.
    pub gateway: Option<String>,
    pub interface: String,
}

/// `/etc/resolv.conf` as seen by the resolver.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DnsConfig {
    pub path: String,
    pub nameservers: Vec<String>,
    pub search: Vec<String>,
    pub options: Vec<String>,
    /// Read error; the lists are empty when it is set.
    pub error: Option<String>,
}

/// One listening socket, reduced to the fields the TUI shows.
///
/// `mayon-tools ports --json` emits more fields; unknown fields are ignored so
/// this crate keeps working if that command grows new attributes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PortEntry {
    pub protocol: String,
    pub address: String,
    pub port: u16,
    pub pid: Option<i32>,
    pub process: String,
    pub user: String,
    pub command: String,
    pub docker: Option<String>,
}

/// Result of the listening-port probe.
///
/// A missing `mayon-tools` is data, not a crash: `available` is false and
/// `error` carries a Chinese explanation while the rest of the report stays
/// usable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PortsReport {
    pub available: bool,
    /// Where the listeners came from (`mayon-tools ports --json` or a fixture path).
    pub source: String,
    pub total: usize,
    pub listeners: Vec<PortEntry>,
    pub error: Option<String>,
}

impl PortsReport {
    /// Build a successful report; listeners are sorted by port for a stable table.
    pub fn ready(source: impl Into<String>, mut listeners: Vec<PortEntry>) -> Self {
        listeners.sort_by(|left, right| {
            left.port
                .cmp(&right.port)
                .then_with(|| left.protocol.cmp(&right.protocol))
                .then_with(|| left.address.cmp(&right.address))
                .then_with(|| left.pid.cmp(&right.pid))
        });
        let total = listeners.len();
        Self {
            available: true,
            source: source.into(),
            total,
            listeners,
            error: None,
        }
    }

    pub fn unavailable(source: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            available: false,
            source: source.into(),
            total: 0,
            listeners: Vec::new(),
            error: Some(error.into()),
        }
    }
}

/// Everything the file and command probes learned about the local host at one
/// instant. The TUI keeps this snapshot; `--json` flattens it into one report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub hostname: Option<String>,
    /// Unix epoch seconds at which the snapshot was collected.
    pub captured_at: i64,
    pub interfaces: Vec<Interface>,
    pub routes: Vec<DefaultRoute>,
    pub dns: DnsConfig,
    /// Non-fatal read problems, surfaced in the TUI and in the JSON document.
    pub warnings: Vec<String>,
}
