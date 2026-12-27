//! dashdot: server information and live load (CPU, memory, storage, network). dashdot has no
//! login. Its load endpoints answer in slightly different shapes between versions (a number, a
//! list of numbers, a list of `{load}` objects), so the readers below accept all of them.
use super::api::{ApiResult, explain, net, s};
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Transport},
};
use serde_json::Value;

const NAME: &str = "dashdot";

/// What the server is: shown once, refreshed rarely.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub os: String,
    /// What the server runs, as dashdot names them: for choosing a logo.
    pub platform: String,
    pub distro: String,
    pub arch: String,
    pub dash_version: String,
    pub cpu: String,
    pub cores: i64,
    pub threads: i64,
    /// Bytes.
    pub ram_total: f64,
    /// The memory modules' makers and types, each listed once ("Corsair", "DDR4").
    pub ram_brand: String,
    pub ram_type: String,
    pub storage_total: f64,
    /// Seconds the server has been up.
    pub uptime: i64,
    /// One entry per drive (or RAID array), in the order `/load/storage` reports them.
    pub drives: Vec<Drive>,
    /// What the network link can carry, in bytes per second. 0 when unknown.
    pub net_capacity: f64,
    /// "Wired" or "Wireless" as dashdot reports it.
    pub net_type: String,
    /// The last speed test, in bytes per second. 0 when there is none.
    pub net_up: f64,
    pub net_down: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    pub name: String,
    /// Bytes.
    pub size: f64,
}

/// The current load. Missing readings are `None` (the widget may be switched off in dashdot).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Load {
    /// Percent, averaged over the cores.
    pub cpu: Option<f64>,
    /// Bytes in use.
    pub ram: Option<f64>,
    /// Bytes in use, over all disks.
    pub storage: Option<f64>,
    /// Bytes per second.
    pub up: Option<f64>,
    pub down: Option<f64>,
    /// Degrees Celsius, averaged over the cores. `None` when dashdot has temperatures switched off.
    pub temp: Option<f64>,
    /// Bytes in use on each drive, in the same order as `Info::drives`.
    pub drives: Vec<f64>,
    /// Recent memory readings (bytes), oldest first, when dashdot sends its own history.
    pub ram_history: Vec<f64>,
    /// Recent network readings (up, down) in bytes per second, oldest first.
    pub net_history: Vec<(f64, f64)>,
}

fn get(t: &dyn Transport, c: &ServiceConfig, path: &str) -> ApiResult<Value> {
    let r = t.get(c, path, KeyAuth::None).map_err(net)?;
    if r.status / 100 != 2 || r.looks_like_html() {
        return Err(explain(&r, NAME));
    }
    r.json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))
}

/// A number, or the mean of a list, or the `load` of an object.
fn mean(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Array(items) => {
            let values: Vec<f64> = items.iter().filter_map(mean).collect();
            (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
        }
        Value::Object(o) => o.get("load").and_then(mean),
        _ => None,
    }
}

/// The newest reading of a history list, or the value itself.
fn latest(v: &Value) -> Option<f64> {
    match v {
        Value::Array(items) => items.last().and_then(latest),
        Value::Object(o) => o.get("load").and_then(latest),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// Used bytes summed over disks.
fn total(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Array(items) => {
            let values: Vec<f64> = items.iter().filter_map(total).collect();
            (!values.is_empty()).then(|| values.iter().sum())
        }
        Value::Object(o) => o.get("load").and_then(total),
        _ => None,
    }
}

fn number(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// "Samsung SSD 860", or the RAID name, or the device, or "Drive 2".
fn drive(n: usize, d: &Value) -> Drive {
    let disk = d
        .get("disks")
        .and_then(Value::as_array)
        .and_then(|disks| disks.first())
        .unwrap_or(&Value::Null);
    let name = [
        s(d, "raidName"),
        s(d, "raidLabel"),
        s(disk, "brand"),
        s(disk, "device"),
    ]
    .into_iter()
    .find(|p| !p.is_empty())
    .unwrap_or_else(|| format!("Drive {}", n + 1));
    let size = number(d, "size").unwrap_or_else(|| {
        d.get("disks")
            .and_then(Value::as_array)
            .map(|parts| parts.iter().filter_map(|p| number(p, "size")).sum())
            .unwrap_or(0.)
    });
    Drive { name, size }
}

/// The mean of the CPU temperatures that are above zero (dashdot reports 0 when it has none).
fn temperature(v: &Value) -> Option<f64> {
    let temps: Vec<f64> = v
        .as_array()?
        .iter()
        .filter_map(|core| number(core, "temp"))
        .filter(|t| *t > 0.)
        .collect();
    (!temps.is_empty()).then(|| temps.iter().sum::<f64>() / temps.len() as f64)
}

/// Used bytes of each drive.
fn each(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(items) => items.iter().filter_map(total).collect(),
        other => total(other).into_iter().collect(),
    }
}

pub fn info(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Info> {
    let v = get(t, c, "/info")?;
    if !v.is_object() || (v.get("os").is_none() && v.get("cpu").is_none() && v.get("ram").is_none())
    {
        return Err("This address does not look like dashdot".into());
    }
    let os = v.get("os").unwrap_or(&Value::Null);
    let cpu = v.get("cpu").unwrap_or(&Value::Null);
    let distro = s(os, "distro");
    let release = s(os, "release");
    let storage = v
        .get("storage")
        .and_then(Value::as_array)
        .map(|disks| {
            disks
                .iter()
                .map(|d| {
                    number(d, "size").unwrap_or_else(|| {
                        d.get("disks")
                            .and_then(Value::as_array)
                            .map(|parts| parts.iter().filter_map(|p| number(p, "size")).sum())
                            .unwrap_or(0.)
                    })
                })
                .sum()
        })
        .unwrap_or(0.);
    let drives = v
        .get("storage")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .enumerate()
                .map(|(n, d)| drive(n, d))
                .collect()
        })
        .unwrap_or_default();
    let network = v.get("network").unwrap_or(&Value::Null);
    let brand = s(cpu, "brand");
    let model = s(cpu, "model");
    let (platform_name, distro_name) = (s(os, "platform"), distro.clone());
    Ok(Info {
        platform: platform_name,
        distro: distro_name,
        arch: s(os, "arch"),
        dash_version: Some(s(os, "dash_version"))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| s(&v, "dash_version")),
        os: [distro, release]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        cpu: [brand, model]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        cores: cpu.get("cores").and_then(Value::as_i64).unwrap_or(0),
        threads: cpu.get("threads").and_then(Value::as_i64).unwrap_or(0),
        ram_total: v
            .get("ram")
            .and_then(|r| number(r, "size"))
            .unwrap_or_default(),
        ram_brand: layout_values(v.get("ram"), "brand"),
        ram_type: layout_values(v.get("ram"), "type"),
        storage_total: storage,
        uptime: os.get("uptime").and_then(Value::as_f64).unwrap_or(0.) as i64,
        drives,
        // The interface speed is in megabits per second.
        net_capacity: number(network, "interfaceSpeed").unwrap_or(0.).max(0.) * 125_000.,
        net_type: s(network, "type"),
        // The speed test results are in bits per second.
        net_up: number(network, "speedUp").unwrap_or(0.).max(0.) / 8.,
        net_down: number(network, "speedDown").unwrap_or(0.).max(0.) / 8.,
    })
}

/// A field of every entry in `ram.layout`, each different value once, joined with commas.
fn layout_values(ram: Option<&Value>, key: &str) -> String {
    let mut seen: Vec<String> = Vec::new();
    for entry in ram
        .and_then(|r| r.get("layout"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let value = s(entry, key);
        if !value.is_empty() && !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen.join(", ")
}

/// Connection test: what the server calls itself.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    info(t, c).map(|i| i.os)
}

/// Each reading is fetched on its own so one switched-off widget does not hide the others. Only
/// when nothing at all answers is that an error.
pub fn load(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Load> {
    let cpu = get(t, c, "/load/cpu");
    let ram = get(t, c, "/load/ram");
    let storage = get(t, c, "/load/storage");
    let network = get(t, c, "/load/network");
    if let (Err(e), Err(_), Err(_), Err(_)) = (&cpu, &ram, &storage, &network) {
        return Err(e.clone());
    }
    let net = network.ok();
    let net_history: Vec<(f64, f64)> = match &net {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|n| Some((number(n, "up")?, number(n, "down")?)))
            .collect(),
        _ => Vec::new(),
    };
    let ram = ram.ok();
    let ram_history: Vec<f64> = match &ram {
        Some(Value::Array(items)) => items.iter().filter_map(latest).collect(),
        _ => Vec::new(),
    };
    let net = net.as_ref().map(|n| match n {
        Value::Array(items) => items.last().unwrap_or(&Value::Null),
        other => other,
    });
    let cpu = cpu.ok();
    Ok(Load {
        temp: cpu.as_ref().and_then(temperature),
        drives: storage.as_ref().ok().map(each).unwrap_or_default(),
        ram_history,
        net_history,
        cpu: cpu.as_ref().and_then(mean),
        ram: ram.as_ref().and_then(latest),
        storage: storage.as_ref().ok().and_then(total),
        up: net.and_then(|n| number(n, "up")),
        down: net.and_then(|n| number(n, "down")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::Method;
    use crate::domain::api::fake::{Fake, config};

    #[test]
    fn reads_info() {
        let fake = Fake::new().on(
            Method::Get,
            "/info",
            200,
            r#"{"os":{"distro":"Ubuntu","release":"24.04","platform":"linux","arch":"x64","dash_version":"6.3.4","uptime":90061.5},
                "network":{"interfaceSpeed":1000,"type":"Wired","speedUp":4800000,"speedDown":35200000},
                "cpu":{"brand":"Intel","model":"i5-10500","cores":6,"threads":12},
                "ram":{"size":16000000000,"layout":[{"brand":"Corsair","type":"DDR4"},{"brand":"Corsair","type":"DDR4"}]},
                "storage":[{"size":1000,"disks":[{"device":"sda","brand":"Samsung SSD"}]},
                           {"raidName":"pool","disks":[{"size":500},{"size":250}]},
                           {"size":10}]}"#,
        );
        let i = info(&fake, &config()).unwrap();
        assert_eq!(i.os, "Ubuntu 24.04");
        assert_eq!((i.arch.as_str(), i.dash_version.as_str()), ("x64", "6.3.4"));
        assert_eq!(i.platform, "linux");
        assert_eq!(i.cpu, "Intel i5-10500");
        assert_eq!((i.cores, i.threads), (6, 12));
        assert_eq!(i.ram_total, 16e9);
        assert_eq!(
            (i.ram_brand.as_str(), i.ram_type.as_str()),
            ("Corsair", "DDR4")
        );
        assert_eq!(
            (i.net_type.as_str(), i.net_up, i.net_down),
            ("Wired", 600_000., 4_400_000.)
        );
        assert_eq!(i.storage_total, 1760.);
        assert_eq!(i.uptime, 90061);
        assert_eq!(i.net_capacity, 125e6);
        let names: Vec<&str> = i.drives.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Samsung SSD", "pool", "Drive 3"]);
        assert_eq!(i.drives[1].size, 750.);
    }

    #[test]
    fn load_accepts_the_different_shapes() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/load/cpu",
                200,
                r#"[{"core":0,"load":10,"temp":40},{"core":1,"load":30,"temp":50}]"#,
            )
            .on(Method::Get, "/load/ram", 200, "[100, 200, 300]")
            .on(Method::Get, "/load/storage", 200, "[1000, 500]")
            .on(Method::Get, "/load/network", 200, r#"{"up":10,"down":20}"#);
        let l = load(&fake, &config()).unwrap();
        assert_eq!(l.cpu, Some(20.));
        assert_eq!(l.ram, Some(300.));
        assert_eq!(l.storage, Some(1500.));
        assert_eq!(l.temp, Some(45.));
        assert_eq!(l.drives, [1000., 500.]);
        assert_eq!((l.up, l.down), (Some(10.), Some(20.)));
        assert_eq!(l.ram_history, [100., 200., 300.]);

        let other = Fake::new()
            .on(Method::Get, "/load/cpu", 200, "42.5")
            .on(Method::Get, "/load/ram", 200, r#"{"load":123}"#)
            .on(
                Method::Get,
                "/load/network",
                200,
                r#"[{"up":1,"down":2},{"up":3,"down":4}]"#,
            );
        let l = load(&other, &config()).unwrap();
        assert_eq!(l.cpu, Some(42.5));
        assert_eq!(l.ram, Some(123.));
        assert_eq!(l.storage, None, "a missing widget is not an error");
        assert_eq!(l.temp, None);
        assert!(l.drives.is_empty());
        assert_eq!((l.up, l.down), (Some(3.), Some(4.)));
    }

    #[test]
    fn nothing_answering_is_an_error_and_other_apps_are_recognised() {
        assert!(load(&Fake::new(), &config()).is_err());
        let fake = Fake::new().on(Method::Get, "/info", 200, r#"{"hello":1}"#);
        assert!(test(&fake, &config()).unwrap_err().contains("dashdot"));
    }
}
