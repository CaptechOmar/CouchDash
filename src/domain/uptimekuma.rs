//! Uptime Kuma over its Prometheus endpoint (`GET /metrics`): the state of every monitor.
//!
//! Read-only. Uptime Kuma's own API is Socket.IO, which BrewDash does not speak; `/metrics` is
//! its documented REST read. With API keys the login is HTTP Basic with an empty username and
//! the key as the password (created under Settings > API Keys). The key goes in the
//! `Authorization` header, never in the address.
use super::api::{ApiResult, net};
use super::connection::ConnState;
use crate::core::{
    config::{ServiceConfig, ServiceKind},
    http::{Body, Method, Response, Transport},
};
use base64::{Engine, engine::general_purpose::STANDARD};

const KIND: ServiceKind = ServiceKind::UptimeKuma;
const NAME: &str = "Uptime Kuma";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Down,
    Pending,
    Maintenance,
    Up,
    Unknown,
}

impl Status {
    fn from_value(v: f64) -> Self {
        match v.round() as i64 {
            0 => Self::Down,
            1 => Self::Up,
            2 => Self::Pending,
            3 => Self::Maintenance,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Down => "Down",
            Self::Up => "Up",
            Self::Pending => "Pending",
            Self::Maintenance => "Maintenance",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// `http`, `port`, `ping`, `keyword`, and so on.
    pub kind: String,
    /// The monitored address, host or host:port; empty for monitors without one.
    pub target: String,
    pub status: Status,
    /// Milliseconds of the last check; `None` when there was none.
    pub response_ms: Option<u64>,
    /// Days until the TLS certificate expires, when the monitor reads one.
    pub cert_days: Option<i64>,
    pub cert_valid: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub monitors: Vec<Monitor>,
}

impl Overview {
    pub fn count(&self, status: Status) -> usize {
        self.monitors.iter().filter(|m| m.status == status).count()
    }
}

type Labels = Vec<(String, String)>;

/// `name{a="x",b="y"} 1.5` → (name, labels, value). Comment and empty lines give `None`.
fn parse_line(line: &str) -> Option<(&str, Labels, f64)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (name, rest) = match line.find(['{', ' ']) {
        Some(p) => (&line[..p], &line[p..]),
        None => return None,
    };
    let mut labels = Vec::new();
    let value_part = if let Some(inner) = rest.strip_prefix('{') {
        let mut chars = inner.char_indices().peekable();
        let mut end = None;
        while let Some((idx, ch)) = chars.next() {
            match ch {
                '}' => {
                    end = Some(idx);
                    break;
                }
                ',' | ' ' => {}
                _ => {
                    // A label: name="value" with \" \\ \n escapes.
                    let mut key = String::from(ch);
                    for (_, k) in chars.by_ref() {
                        if k == '=' {
                            break;
                        }
                        key.push(k);
                    }
                    if chars.next().map(|(_, q)| q) != Some('"') {
                        return None;
                    }
                    let mut value = String::new();
                    loop {
                        match chars.next()?.1 {
                            '"' => break,
                            '\\' => match chars.next()?.1 {
                                'n' => value.push('\n'),
                                other => value.push(other),
                            },
                            c => value.push(c),
                        }
                    }
                    labels.push((key, value));
                }
            }
        }
        &inner[end? + 1..]
    } else {
        rest
    };
    let value = value_part.split_whitespace().next()?.parse::<f64>().ok()?;
    Some((name, labels, value))
}

fn label<'a>(labels: &'a [(String, String)], key: &str) -> &'a str {
    labels
        .iter()
        .find(|(k, _)| k == key)
        .map_or("", |(_, v)| v.as_str())
}

fn clean(value: &str) -> &str {
    if value == "null" { "" } else { value }
}

/// The monitors and the version out of a Prometheus text page.
pub fn parse_metrics(text: &str) -> Overview {
    let mut out = Overview::default();
    let mut order: Vec<String> = Vec::new();
    let mut monitors: std::collections::HashMap<String, Monitor> = Default::default();
    for line in text.lines() {
        let Some((name, labels, value)) = parse_line(line) else {
            continue;
        };
        if name == "app_version" {
            out.version = label(&labels, "version").to_owned();
            continue;
        }
        if !name.starts_with("monitor_") || !labels.iter().any(|(k, _)| k == "monitor_name") {
            continue;
        }
        let host = clean(label(&labels, "monitor_hostname"));
        let port = clean(label(&labels, "monitor_port"));
        let url = clean(label(&labels, "monitor_url"));
        let id = format!(
            "{}|{}|{url}|{host}|{port}",
            label(&labels, "monitor_name"),
            label(&labels, "monitor_type")
        );
        let entry = monitors.entry(id.clone()).or_insert_with(|| {
            order.push(id.clone());
            Monitor {
                name: label(&labels, "monitor_name").to_owned(),
                kind: label(&labels, "monitor_type").to_owned(),
                target: if !url.is_empty() && url != "https://" {
                    url.to_owned()
                } else if !host.is_empty() && !port.is_empty() {
                    format!("{host}:{port}")
                } else {
                    host.to_owned()
                },
                status: Status::Unknown,
                response_ms: None,
                cert_days: None,
                cert_valid: None,
            }
        });
        match name {
            "monitor_status" => entry.status = Status::from_value(value),
            "monitor_response_time" => entry.response_ms = (value >= 0.).then_some(value as u64),
            "monitor_cert_days_remaining" => entry.cert_days = Some(value as i64),
            "monitor_cert_is_valid" => entry.cert_valid = Some(value >= 1.),
            _ => {}
        }
    }
    let mut list: Vec<Monitor> = order
        .into_iter()
        .filter_map(|id| monitors.remove(&id))
        .collect();
    list.sort_by(|a, b| {
        a.status
            .cmp(&b.status)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.monitors = list;
    out
}

fn explain(response: &Response) -> String {
    match response.status {
        401 | 403 if response.basic_challenge => {
            "The server asks for a login: check the API key (Uptime Kuma > Settings > API Keys)"
                .into()
        }
        401 | 403 => "API key rejected: create one in Uptime Kuma > Settings > API Keys".into(),
        404 => format!("{NAME} not found here: check the base URL"),
        200..=299 => "Got a web page instead of the metrics: check the base URL".into(),
        301 | 302 | 307 | 308 => match &response.location {
            Some(to) if to.starts_with("https://") => {
                "The server redirects to HTTPS: switch HTTPS on".into()
            }
            _ => "The server redirected: check the base URL".into(),
        },
        502..=504 => "The reverse proxy could not reach the app".into(),
        code => format!("Unexpected answer from the server (HTTP {code})"),
    }
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    if !c.configured_for(KIND) {
        return Err(format!("{NAME} is not set up"));
    }
    // No key: the metrics are open ("Disable Auth" in Uptime Kuma), so no Authorization.
    let mut headers = vec![("Accept".to_owned(), "text/plain".to_owned())];
    if !c.api_key.is_empty() {
        let auth = format!("Basic {}", STANDARD.encode(format!(":{}", c.api_key)));
        headers.insert(0, ("Authorization".to_owned(), auth));
    }
    let response = t
        .send_with(Method::Get, c, "/metrics", &headers, Body::None)
        .map_err(net)?;
    if matches!(response.status, 401 | 403) && c.api_key.is_empty() {
        return Err(
            "Uptime Kuma wants an API key: create one in Settings > API Keys and enter it".into(),
        );
    }
    if !(200..=299).contains(&response.status) || response.looks_like_html() {
        return Err(explain(&response));
    }
    let text = String::from_utf8_lossy(&response.body);
    let o = parse_metrics(&text);
    if o.monitors.is_empty() && o.version.is_empty() {
        return Err("Not Uptime Kuma's metrics: check the base URL".into());
    }
    Ok(o)
}

/// Connection test: one read of the metrics.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<ConnState> {
    let o = overview(t, c)?;
    Ok(ConnState::Connected {
        version: if o.version.is_empty() {
            format!("{} monitors", o.monitors.len())
        } else {
            o.version
        },
        api: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    const PAGE: &str = r#"# HELP monitor_status Monitor Status (1 = UP, 0= DOWN, 2= PENDING, 3= MAINTENANCE)
# TYPE monitor_status gauge
app_version{version="2.0.2",major="2",minor="0",patch="2"} 1
monitor_status{monitor_name="NAS \"main\"",monitor_type="http",monitor_url="https://nas.local/",monitor_hostname="null",monitor_port="null"} 1
monitor_response_time{monitor_name="NAS \"main\"",monitor_type="http",monitor_url="https://nas.local/",monitor_hostname="null",monitor_port="null"} 42
monitor_cert_days_remaining{monitor_name="NAS \"main\"",monitor_type="http",monitor_url="https://nas.local/",monitor_hostname="null",monitor_port="null"} 61
monitor_cert_is_valid{monitor_name="NAS \"main\"",monitor_type="http",monitor_url="https://nas.local/",monitor_hostname="null",monitor_port="null"} 1
monitor_status{monitor_name="DNS, primary",monitor_type="port",monitor_url="null",monitor_hostname="192.168.1.2",monitor_port="53"} 0
monitor_response_time{monitor_name="DNS, primary",monitor_type="port",monitor_url="null",monitor_hostname="192.168.1.2",monitor_port="53"} -1
monitor_status{monitor_name="Backup",monitor_type="ping",monitor_url="null",monitor_hostname="nas.local",monitor_port="null"} 3
"#;

    #[test]
    fn metrics_become_monitors_worst_first() {
        let o = parse_metrics(PAGE);
        assert_eq!(o.version, "2.0.2");
        let names: Vec<_> = o.monitors.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["DNS, primary", "Backup", "NAS \"main\""]);
        let dns = &o.monitors[0];
        assert_eq!(dns.status, Status::Down);
        assert_eq!(dns.response_ms, None, "-1 means no check");
        assert_eq!(dns.target, "192.168.1.2:53");
        let nas = &o.monitors[2];
        assert_eq!(nas.response_ms, Some(42));
        assert_eq!(nas.cert_days, Some(61));
        assert_eq!(nas.cert_valid, Some(true));
        assert_eq!(nas.target, "https://nas.local/");
        assert_eq!(o.monitors[1].target, "nas.local");
        assert_eq!(o.count(Status::Maintenance), 1);
    }

    #[test]
    fn junk_lines_are_skipped() {
        let o = parse_metrics("garbage\nmonitor_status{broken 1\n\nnode_cpu 3\n");
        assert!(o.monitors.is_empty());
    }

    #[test]
    fn the_key_travels_as_basic_auth_never_in_the_path() {
        let fake = Fake::new().on(Method::Get, "/metrics", 200, PAGE);
        let c = config();
        let state = test(&fake, &c).unwrap();
        assert_eq!(
            state,
            ConnState::Connected {
                version: "2.0.2".into(),
                api: None
            }
        );
        let sent = fake.sent_headers.lock().unwrap();
        let auth = sent[0].iter().find(|(k, _)| k == "Authorization").unwrap();
        assert_eq!(
            auth.1,
            format!("Basic {}", STANDARD.encode(format!(":{}", c.api_key)))
        );
        assert!(
            fake.calls
                .lock()
                .unwrap()
                .iter()
                .all(|call| !call.1.contains(&c.api_key))
        );
    }

    #[test]
    fn wrong_key_and_wrong_address_are_readable() {
        let fake = Fake::new().on(Method::Get, "/metrics", 401, "");
        assert!(test(&fake, &config()).unwrap_err().contains("API key"));
        let fake = Fake::new().on(Method::Get, "/metrics", 404, "");
        assert!(test(&fake, &config()).unwrap_err().contains("base URL"));
        let fake = Fake::new().on(Method::Get, "/metrics", 200, "<html>Uptime</html>");
        assert!(test(&fake, &config()).unwrap_err().contains("web page"));
        let fake = Fake::new().on(Method::Get, "/metrics", 200, "node_cpu 1\n");
        assert!(test(&fake, &config()).unwrap_err().contains("base URL"));
    }

    #[test]
    fn without_a_key_no_authorization_is_sent() {
        // "Disable Auth" in Uptime Kuma leaves the metrics open.
        let mut c = config();
        c.api_key.clear();
        let fake = Fake::new().on(Method::Get, "/metrics", 200, PAGE);
        assert!(overview(&fake, &c).is_ok());
        let sent = fake.sent_headers.lock().unwrap();
        assert!(sent[0].iter().all(|(k, _)| k != "Authorization"));
        drop(sent);
        let refused = Fake::new().on(Method::Get, "/metrics", 401, "");
        assert!(
            overview(&refused, &c)
                .unwrap_err()
                .contains("wants an API key")
        );
    }
}
