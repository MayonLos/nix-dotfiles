//! The stable `--json` document.
//!
//! The shape is fixed: every nullable field is present as `null` instead of
//! being omitted, so scripts can read one schema regardless of which probes
//! succeeded. There is deliberately no latency field — `--json` is
//! non-interactive and never sends a packet.

use serde::Serialize;

use crate::model::{DefaultRoute, DnsConfig, Interface, PortsReport, Snapshot};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One JSON object for scripts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    pub version: &'static str,
    pub hostname: Option<String>,
    /// Unix epoch seconds at which the snapshot was captured.
    pub generated_at: i64,
    pub interfaces: Vec<Interface>,
    pub routes: Vec<DefaultRoute>,
    pub dns: DnsConfig,
    pub ports: PortsReport,
    pub warnings: Vec<String>,
}

impl Report {
    pub fn new(snapshot: Snapshot, ports: PortsReport) -> Self {
        Self {
            version: VERSION,
            hostname: snapshot.hostname,
            generated_at: snapshot.captured_at,
            interfaces: snapshot.interfaces,
            routes: snapshot.routes,
            dns: snapshot.dns,
            ports,
            warnings: snapshot.warnings,
        }
    }
}

/// Serialize the report as one pretty-printed JSON object (newline added by the
/// caller).
pub fn render_json(snapshot: &Snapshot, ports: PortsReport) -> Result<String, String> {
    let report = Report::new(snapshot.clone(), ports);
    serde_json::to_string_pretty(&report).map_err(|error| format!("报告无法编码为 JSON：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_snapshot() -> Snapshot {
        Snapshot {
            hostname: None,
            captured_at: 1_797_000_000,
            interfaces: Vec::new(),
            routes: Vec::new(),
            dns: DnsConfig::default(),
            warnings: vec!["读取 /proc/net/route 失败：假装".to_owned()],
        }
    }

    #[test]
    fn json_keeps_one_stable_shape_with_nulls_for_missing_data() {
        let document = render_json(
            &empty_snapshot(),
            PortsReport::unavailable("mayon-tools ports --json", "未找到命令 mayon-tools"),
        )
        .expect("serialization cannot fail");
        let value: serde_json::Value = serde_json::from_str(&document).expect("valid JSON");
        assert_eq!(value["version"], VERSION);
        assert!(value["hostname"].is_null());
        assert_eq!(value["generated_at"], 1_797_000_000_i64);
        assert_eq!(value["interfaces"].as_array().map(Vec::len), Some(0));
        assert_eq!(value["routes"].as_array().map(Vec::len), Some(0));
        assert!(value["dns"]["error"].is_null());
        assert_eq!(
            value["dns"]["nameservers"].as_array().map(Vec::len),
            Some(0)
        );
        assert_eq!(value["ports"]["available"], false);
        assert_eq!(value["ports"]["total"], 0);
        assert_eq!(value["ports"]["error"], "未找到命令 mayon-tools");
        assert_eq!(value["warnings"][0], "读取 /proc/net/route 失败：假装");
    }

    #[test]
    fn interface_wifi_and_port_fields_serialize_as_documented() {
        let fixture = crate::test_support::network_fixture();
        let runner = crate::test_support::FakeRunner::default();
        fixture.install_iw(&runner);
        let snapshot = crate::probe::collect(&fixture.paths, &runner);
        let ports = crate::probe::read_ports(Some(&fixture.write_ports_json()), &runner);
        let document = render_json(&snapshot, ports).expect("serialization cannot fail");
        let value: serde_json::Value = serde_json::from_str(&document).expect("valid JSON");
        let interfaces = value["interfaces"].as_array().expect("interfaces array");
        assert_eq!(interfaces.len(), 3);
        assert_eq!(interfaces[0]["name"], "lo");
        assert_eq!(interfaces[0]["kind"], "loopback");
        assert_eq!(interfaces[0]["up"], true);
        assert_eq!(interfaces[0]["state"], "unknown");
        assert_eq!(interfaces[0]["addresses"][0], "127.0.0.1/8");
        assert!(interfaces[0]["wifi"].is_null());
        assert_eq!(interfaces[1]["kind"], "wifi");
        assert_eq!(interfaces[1]["wifi"]["ssid"], "FixtureNet");
        assert_eq!(interfaces[1]["wifi"]["signal_dbm"], -51);
        assert_eq!(interfaces[1]["wifi"]["link_quality"], 59);
        assert!(interfaces[1]["wifi"]["error"].is_null());
        assert_eq!(value["routes"][0]["family"], "ipv4");
        assert_eq!(value["routes"][0]["gateway"], "192.168.1.1");
        assert_eq!(value["routes"][0]["interface"], "wlan0");
        assert_eq!(value["dns"]["nameservers"][0], "192.168.1.1");
        assert_eq!(value["ports"]["available"], true);
        assert_eq!(value["ports"]["total"], 2);
        assert_eq!(value["ports"]["listeners"][0]["port"], 22);
        assert_eq!(value["ports"]["listeners"][0]["docker"], "web");
        assert_eq!(
            value["ports"]["listeners"][1]["docker"],
            serde_json::Value::Null
        );
    }
}
