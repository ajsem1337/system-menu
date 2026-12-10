//! A small, privacy-conscious system profile; never samples live usage.
//!
//! fastfetch identifies the host, CPU, GPUs and firmware; lsblk lists drives.
//! Both are fast (a few ms) and do work not worth duplicating here. They and
//! `noctalia --version` run in parallel; everything else is read directly.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::process;

const TIMEOUT: Duration = Duration::from_secs(3);
const FASTFETCH: &[&str] = &[
    "fastfetch",
    "--config",
    "none",
    "--structure",
    "OS:Host:CPU:Memory:GPU:Kernel:BIOS",
    "--format",
    "json",
];
const LSBLK: &[&str] = &[
    "lsblk",
    "--json",
    "--bytes",
    "--nodeps",
    "--output",
    "NAME,MODEL,SIZE,TYPE,TRAN,RM,ROTA",
];
const NOCTALIA: &[&str] = &["noctalia", "--version"];

#[derive(Debug, Serialize, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub detail: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Section {
    pub title: String,
    pub icon: String,
    pub rows: Vec<Row>,
}

impl Section {
    fn new(title: &str, icon: &str) -> Self {
        Self {
            title: title.into(),
            icon: icon.into(),
            rows: Vec::new(),
        }
    }

    fn add(&mut self, label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) {
        let value = value.into();
        if !value.is_empty() {
            self.rows.push(Row {
                label: label.into(),
                value,
                detail: detail.into(),
            });
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Profile {
    pub hostname: String,
    pub subtitle: String,
    pub logo: String,
    pub sections: Vec<Section>,
    pub details: Section,
    pub warnings: Vec<String>,
    pub report: String,
}

/// Everything the profile is built from, so tests can replace the system.
pub struct Inputs {
    pub fastfetch: Value,
    pub lsblk: Value,
    pub noctalia_version: String,
    pub hostname: String,
    pub kernel_release: String,
    pub machine: String,
    pub os_release: HashMap<String, String>,
    pub current_desktop: String,
    pub wayland_display: String,
    pub session_type: String,
    pub logo: String,
}

/// Contents of a file, trimmed; empty when it cannot be read as text.
pub fn read(path: &str) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Gather the inputs from this system.
pub fn gather() -> Inputs {
    let (fastfetch, lsblk, noctalia_version) = std::thread::scope(|scope| {
        let fastfetch = scope.spawn(|| json(&process::output(FASTFETCH, TIMEOUT), Value::Array(Vec::new())));
        let lsblk = scope.spawn(|| json(&process::output(LSBLK, TIMEOUT), Value::Object(Map::new())));
        let noctalia = process::output(NOCTALIA, TIMEOUT);
        (
            fastfetch.join().unwrap_or(Value::Null),
            lsblk.join().unwrap_or(Value::Null),
            noctalia,
        )
    });
    let uname = uname();
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    Inputs {
        fastfetch,
        lsblk,
        noctalia_version,
        hostname: uname.nodename,
        kernel_release: uname.release,
        machine: uname.machine,
        os_release: os_release(),
        current_desktop: env("XDG_CURRENT_DESKTOP"),
        wayland_display: env("WAYLAND_DISPLAY"),
        session_type: env("XDG_SESSION_TYPE"),
        logo: logo_path().to_string_lossy().into_owned(),
    }
}

fn json(text: &str, default: Value) -> Value {
    serde_json::from_str(text).unwrap_or(default)
}

struct Uname {
    nodename: String,
    release: String,
    machine: String,
}

fn uname() -> Uname {
    // SAFETY: utsname is plain data; uname fills it with NUL-terminated strings.
    let mut name: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut name) } != 0 {
        return Uname {
            nodename: String::new(),
            release: String::new(),
            machine: String::new(),
        };
    }
    let field = |chars: &[libc::c_char]| {
        let bytes: Vec<u8> = chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Uname {
        nodename: field(&name.nodename),
        release: field(&name.release),
        machine: field(&name.machine),
    }
}

/// The plugin directory holds plugin.toml; the helper lives in bin/<arch>/.
fn logo_path() -> PathBuf {
    let exe = std::env::current_exe().and_then(fs::canonicalize).unwrap_or_default();
    let dir = exe.parent().unwrap_or(Path::new("."));
    let plugin = dir
        .ancestors()
        .take(3)
        .find(|path| path.join("plugin.toml").is_file())
        .unwrap_or(dir);
    plugin.join("assets/system.svg")
}

/// os-release as data, with the same defaults and quoting rules as Python's
/// `platform.freedesktop_os_release`.
pub fn os_release() -> HashMap<String, String> {
    let text = fs::read_to_string("/etc/os-release").or_else(|_| fs::read_to_string("/usr/lib/os-release"));
    parse_os_release(&text.unwrap_or_default())
}

pub fn parse_os_release(text: &str) -> HashMap<String, String> {
    let mut info: HashMap<String, String> = [("NAME", "Linux"), ("ID", "linux"), ("PRETTY_NAME", "Linux")]
        .map(|(k, v)| (k.into(), v.into()))
        .into();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            continue;
        }
        let quoted = rest.len() >= 2
            && (rest.starts_with('"') && rest.ends_with('"') || rest.starts_with('\'') && rest.ends_with('\''));
        let value = if quoted { &rest[1..rest.len() - 1] } else { rest };
        info.insert(name.into(), unescape(value));
    }
    info
}

fn unescape(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('\\' | '$' | '"' | '\'' | '`')) {
            result.push(chars.next().expect("peeked"));
        } else {
            result.push(c);
        }
    }
    result
}

/// Python truthiness of a JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Python `str(value or "")` for the scalar values fastfetch and lsblk report.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(value) if truthy(value) => match value {
            Value::String(s) => s.clone(),
            Value::Bool(_) => "True".into(),
            other => other.to_string(),
        },
        _ => String::new(),
    }
}

/// The first truthy value among `keys` of `object`.
fn first<'a>(object: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .filter_map(|key| object.get(key))
        .find(|value| truthy(value))
}

fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

pub fn usable(value: &str) -> String {
    let value = value.trim();
    let lower = value.to_lowercase();
    const PLACEHOLDERS: [&str; 6] = [
        "to be filled",
        "o.e.m.",
        "default string",
        "not specified",
        "unknown",
        "system product name",
    ];
    if PLACEHOLDERS.iter().any(|item| lower.contains(item)) {
        String::new()
    } else {
        value.to_owned()
    }
}

pub fn size_label(size: f64, binary: bool) -> String {
    let (base, units) = if binary {
        (1024.0, ["B", "KiB", "MiB", "GiB", "TiB"])
    } else {
        (1000.0, ["B", "kB", "MB", "GB", "TB"])
    };
    let mut size = size;
    for (index, unit) in units.iter().enumerate() {
        if size < base || index == units.len() - 1 {
            let number = format!("{size:.1}");
            return format!("{} {unit}", number.trim_end_matches('0').trim_end_matches('.'));
        }
        size /= base;
    }
    unreachable!("the last unit always returns")
}

pub fn plural(count: &str, one: &str, many: &str) -> String {
    format!("{count} {}", if count == "1" { one } else { many })
}

pub fn make_report(hostname: &str, subtitle: &str, sections: &[Section], details: &Section) -> String {
    let mut lines = vec![
        "About This System".to_owned(),
        hostname.to_owned(),
        subtitle.to_owned(),
        String::new(),
    ];
    for section in sections.iter().chain([details]) {
        if section.rows.is_empty() {
            continue;
        }
        lines.push(section.title.clone());
        for row in &section.rows {
            let detail = if row.detail.is_empty() {
                String::new()
            } else {
                format!(" ({})", row.detail)
            };
            lines.push(format!("{}: {}{detail}", row.label, row.value));
        }
        lines.push(String::new());
    }
    lines.join("\n").trim().to_owned()
}

/// `cardN` as a whole word, like the regex `\bcard\d+\b`.
fn drm_card(api: &str) -> Option<&str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut search = 0;
    while let Some(found) = api[search..].find("card") {
        let start = search + found;
        let digits = api[start + 4..].chars().take_while(char::is_ascii_digit).count();
        let end = start + 4 + digits;
        let before_ok = api[..start].chars().next_back().is_none_or(|c| !word(c));
        let after_ok = api[end..].chars().next().is_none_or(|c| !word(c));
        if digits > 0 && before_ok && after_ok {
            return Some(&api[start..end]);
        }
        search = start + 4;
    }
    None
}

pub fn build(inputs: &Inputs, read: &dyn Fn(&str) -> String) -> Profile {
    let empty = Value::Object(Map::new());
    let mut modules: HashMap<String, &Value> = HashMap::new();
    if let Value::Array(items) = &inputs.fastfetch {
        for item in items {
            if let (Some(kind), Some(result)) = (item.get("type").and_then(Value::as_str), item.get("result")) {
                modules.insert(kind.to_owned(), result);
            }
        }
    }
    let module = |name: &str| {
        modules
            .get(name)
            .copied()
            .filter(|value| value.is_object())
            .unwrap_or(&empty)
    };

    let release = |key: &str| inputs.os_release.get(key).cloned().unwrap_or_default();
    let os = module("OS");
    let mut distro = text(os.get("prettyName"));
    if distro.is_empty() {
        distro = inputs
            .os_release
            .get("PRETTY_NAME")
            .cloned()
            .unwrap_or_else(|| "Linux".into());
    }
    let mut version = text(os.get("version"));
    for key in ["VERSION_ID", "BUILD_ID"] {
        if version.is_empty() {
            version = release(key);
        }
    }
    let subtitle = if !version.is_empty() && !distro.to_lowercase().contains(&version.to_lowercase()) {
        format!("{distro} · {version}")
    } else {
        distro.clone()
    };

    let mut hardware = Section::new("Hardware", "cpu");
    let mut software = Section::new("Software", "apps");
    let mut disks = Section::new("Storage", "storage");
    let mut details = Section::new("Technical Details", "settings");
    let mut warnings = Vec::new();

    hardware.add("Model", usable(&text(module("Host").get("name"))), "");
    hardware.add(
        "Motherboard",
        usable(&read("/sys/class/dmi/id/board_name")),
        usable(&read("/sys/class/dmi/id/board_vendor")),
    );

    let cpu = module("CPU");
    let mut cpu_name = text(first(cpu, &["cpu", "name"]));
    if cpu_name.is_empty() {
        cpu_name = read("/proc/cpuinfo")
            .lines()
            .find(|line| line.starts_with("model name"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, name)| name.trim().to_owned())
            .unwrap_or_default();
    }
    let cores = cpu.get("cores").unwrap_or(&empty);
    let mut topology = Vec::new();
    for (key, one, many) in [("physical", "core", "cores"), ("logical", "thread", "threads")] {
        let count = text(cores.get(key));
        if !count.is_empty() {
            topology.push(plural(&count, one, many));
        }
    }
    hardware.add("Processor", cpu_name, topology.join(" · "));

    let mut memory = number(module("Memory").get("total"));
    if memory == 0.0 {
        memory = read("/proc/meminfo")
            .lines()
            .find_map(|line| line.strip_prefix("MemTotal:"))
            .and_then(|rest| rest.split_whitespace().next())
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<f64>().ok())
            .map_or(0.0, |kib| kib * 1024.0);
    }
    let memory = if memory != 0.0 {
        size_label(memory, true)
    } else {
        String::new()
    };
    hardware.add("Memory", memory, "Available to the operating system");

    let gpus = modules
        .get("GPU")
        .and_then(|value| value.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default();
    for (index, gpu) in gpus.iter().enumerate().map(|(i, gpu)| (i + 1, gpu)) {
        let mut notes = Vec::new();
        if let Some(card) = drm_card(gpu.get("platformApi").and_then(Value::as_str).unwrap_or_default()) {
            let vram = read(&format!("/sys/class/drm/{card}/device/mem_info_vram_total"));
            if !vram.is_empty() && vram.bytes().all(|b| b.is_ascii_digit()) {
                let bytes: f64 = vram.parse().unwrap_or(0.0);
                if bytes > 0.0 {
                    notes.push(size_label(bytes, true) + " VRAM");
                }
            }
        }
        let label = if index == 1 {
            "Graphics".to_owned()
        } else {
            format!("Graphics {index}")
        };
        hardware.add(label, text(gpu.get("name")), notes.join(" · "));
        details.add(format!("GPU {index} Driver"), text(gpu.get("driver")), "");
    }

    let mut devices: Vec<&Value> = inputs
        .lsblk
        .get("blockdevices")
        .and_then(Value::as_array)
        .map(|devices| {
            devices
                .iter()
                .filter(|device| {
                    let name = device.get("name").and_then(Value::as_str).unwrap_or_default();
                    device.get("type").and_then(Value::as_str) == Some("disk")
                        && !["zram", "loop", "ram"].iter().any(|prefix| name.starts_with(prefix))
                        && number(device.get("size")).trunc() > 0.0
                })
                .collect()
        })
        .unwrap_or_default();
    devices.sort_by_key(|device| {
        device
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    });
    for (index, device) in devices.iter().enumerate().map(|(i, device)| (i + 1, device)) {
        let name = device.get("name").and_then(Value::as_str).unwrap_or_default();
        let connection = text(device.get("tran")).to_uppercase();
        let kind = if device.get("rota").is_some_and(truthy) {
            "HDD"
        } else if ["NVME", "SATA", "SAS"].contains(&connection.as_str()) {
            "SSD"
        } else {
            "Drive"
        };
        let mut note = format!("{} · {kind}", size_label(number(device.get("size")), false));
        if !connection.is_empty() {
            note += " ";
            note += if connection == "NVME" { "NVMe" } else { &connection };
        }
        let model = usable(&text(device.get("model")));
        disks.add(
            format!("Drive {index}"),
            if model.is_empty() { name.to_owned() } else { model },
            note,
        );
    }

    let kernel = module("Kernel");
    software.add("Operating System", subtitle.replace(" · ", " — "), "");
    let kernel_release = text(kernel.get("release"));
    software.add(
        "Linux Kernel",
        if kernel_release.is_empty() {
            inputs.kernel_release.clone()
        } else {
            kernel_release
        },
        "",
    );
    software.add("Desktop Session", inputs.current_desktop.clone(), "");
    let shell = inputs.noctalia_version.split(" (").next().unwrap_or_default();
    software.add("Desktop Shell", shell, "");
    let session = if inputs.wayland_display.is_empty() {
        inputs.session_type.clone()
    } else {
        "Wayland".into()
    };
    software.add("Display Protocol", session, "");
    let architecture = text(kernel.get("architecture"));
    details.add(
        "Architecture",
        if architecture.is_empty() {
            inputs.machine.clone()
        } else {
            architecture
        },
        "",
    );
    let firmware = module("BIOS");
    let firmware_name: Vec<String> = ["vendor", "version"]
        .iter()
        .map(|key| text(firmware.get(key)))
        .filter(|part| !part.is_empty())
        .collect();
    details.add("Firmware", firmware_name.join(" "), text(firmware.get("type")));

    let mut sections = vec![hardware];
    if disks.rows.is_empty() {
        warnings.push("Could not read the list of physical drives.".to_owned());
    } else {
        sections.push(disks);
    }
    sections.push(software);
    if modules.is_empty() {
        warnings.push("Some hardware information is unavailable. Check that fastfetch is installed.".to_owned());
    }
    let report = make_report(&inputs.hostname, &subtitle, &sections, &details);
    Profile {
        hostname: inputs.hostname.clone(),
        subtitle,
        logo: inputs.logo.clone(),
        sections,
        details,
        warnings,
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn inputs(fastfetch: Value, lsblk: Value) -> Inputs {
        Inputs {
            fastfetch,
            lsblk,
            noctalia_version: String::new(),
            hostname: "desktop".into(),
            kernel_release: "6.0.0".into(),
            machine: "x86_64".into(),
            os_release: parse_os_release(""),
            current_desktop: String::new(),
            wayland_display: String::new(),
            session_type: String::new(),
            logo: "logo.svg".into(),
        }
    }

    fn nothing(_: &str) -> String {
        String::new()
    }

    #[test]
    fn sizes_are_explicit_about_units() {
        assert_eq!(size_label(16.0 * 1024f64.powi(3), true), "16 GiB");
        assert_eq!(size_label(1_000_204_886_016.0, false), "1 TB");
        assert_eq!(size_label(33_540_079_616.0, true), "31.2 GiB");
    }

    #[test]
    fn sizes_round_and_trim_like_python() {
        // Expected values printed by Python's f"{size:.1f}".rstrip("0").rstrip(".").
        let cases: &[(f64, bool, &str)] = &[
            (0.0, false, "0 B"),
            (999.0, false, "999 B"),
            (1000.0, false, "1 kB"),
            (1023.0, true, "1023 B"),
            (1024.0, true, "1 KiB"),
            (1536.0, true, "1.5 KiB"),
            (1_250_000.0, false, "1.2 MB"),
            (1_350_000.0, false, "1.4 MB"),
            (1_050_000.0, false, "1.1 MB"),
            (2_000_398_934_016.0, false, "2 TB"),
            (5e15, false, "5000 TB"),
            (17_163_091_968.0, true, "16 GiB"),
            (1_342_177_280.0, true, "1.2 GiB"),
            (1_395_864_371.0, true, "1.3 GiB"),
            (10_240.0, true, "10 KiB"),
            (102_400.0, true, "100 KiB"),
        ];
        for &(size, binary, expected) in cases {
            assert_eq!(size_label(size, binary), expected, "{size} binary={binary}");
        }
    }

    #[test]
    fn english_cpu_topology() {
        for (count, expected) in [
            ("1", "1 thread"),
            ("4", "4 threads"),
            ("12", "12 threads"),
            ("32", "32 threads"),
        ] {
            assert_eq!(plural(count, "thread", "threads"), expected);
        }
    }

    #[test]
    fn oem_placeholders_are_not_computer_models() {
        assert_eq!(usable("To Be Filled By O.E.M."), "");
        assert_eq!(usable("System Product Name"), "");
        assert_eq!(usable("  Useful model "), "Useful model");
    }

    #[test]
    fn missing_collectors_degrade_without_crashing() {
        let profile = build(&inputs(json!([]), json!({})), &nothing);
        assert!(!profile.hostname.is_empty());
        assert_eq!(
            profile.warnings,
            [
                "Could not read the list of physical drives.",
                "Some hardware information is unavailable. Check that fastfetch is installed.",
            ]
        );
        assert!(!profile.sections.iter().any(|section| section.title == "Storage"));
        assert!(profile.report.contains("Linux Kernel: 6.0.0"));
        // Unexpected shapes are treated as missing instead of failing the panel.
        let odd = build(&inputs(json!({"OS": 1}), json!([1, 2])), &nothing);
        assert_eq!(odd.subtitle, "Linux");
    }

    #[test]
    fn physical_disks_not_zram_or_partitions() {
        let devices = json!({"blockdevices": [
            {"name": "zram0", "type": "disk", "size": 32000000000u64},
            {"name": "loop0", "type": "loop", "size": 1000000000},
            {"name": "nvme0n1p1", "type": "part", "size": 1000000000},
            {"name": "sdb", "type": "disk", "size": 0},
            {"name": "nvme0n1", "type": "disk", "size": 1000000000000u64, "model": "Example SSD", "tran": "nvme", "rota": false},
            {"name": "sda", "type": "disk", "size": "4000000000000", "model": "Default string", "tran": "sata", "rota": true},
            {"name": "mmcblk0", "type": "disk", "size": 64000000000u64, "model": null, "tran": null, "rota": false},
        ]});
        let profile = build(&inputs(json!([]), devices), &nothing);
        let disks = profile
            .sections
            .iter()
            .find(|section| section.title == "Storage")
            .unwrap();
        assert_eq!(disks.icon, "storage");
        let rows: Vec<_> = disks
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.value.as_str(), row.detail.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Drive 1", "mmcblk0", "64 GB · Drive"),
                ("Drive 2", "Example SSD", "1 TB · SSD NVMe"),
                ("Drive 3", "sda", "4 TB · HDD SATA"),
            ]
        );
    }

    #[test]
    fn report_uses_only_curated_fields() {
        let mut hardware = Section::new("Hardware", "cpu");
        hardware.add("Processor", "CPU", "8 cores");
        let report = make_report("desktop", "Linux", &[hardware], &Section::new("Details", "settings"));
        assert_eq!(
            report,
            "About This System\ndesktop\nLinux\n\nHardware\nProcessor: CPU (8 cores)"
        );
    }

    #[test]
    fn fastfetch_modules_fill_every_section() {
        let fastfetch = json!([
            {"type": "OS", "result": {"prettyName": "CachyOS", "version": "rolling"}},
            {"type": "Host", "result": {"name": "System Product Name"}},
            {"type": "CPU", "result": {"cpu": "AMD Ryzen 9 5950X", "cores": {"physical": 16, "logical": 32}}},
            {"type": "Memory", "result": {"total": 33540079616u64}},
            {"type": "GPU", "result": [
                {"name": "AMD Radeon RX 7900 GRE", "driver": "amdgpu", "platformApi": "DRM (/dev/dri/card1)"},
                {"name": "Integrated", "driver": "i915", "platformApi": "scard1x"}
            ]},
            {"type": "Kernel", "result": {"release": "7.3.8", "architecture": "x86_64"}},
            {"type": "BIOS", "result": {"vendor": "AMI", "version": "3636", "type": "UEFI"}},
            {"type": "Broken"},
        ]);
        let read = |path: &str| match path {
            "/sys/class/drm/card1/device/mem_info_vram_total" => "17163091968".to_owned(),
            "/sys/class/dmi/id/board_name" => "ROG STRIX".to_owned(),
            "/sys/class/dmi/id/board_vendor" => "ASUSTeK".to_owned(),
            _ => String::new(),
        };
        let mut input = inputs(fastfetch, json!({}));
        input.noctalia_version = "noctalia v5.7.0 (v5.7.0)".into();
        input.wayland_display = "wayland-1".into();
        input.current_desktop = "umbriel".into();
        let profile = build(&input, &read);
        assert_eq!(profile.subtitle, "CachyOS · rolling");
        let rows = |section: &Section| {
            section
                .rows
                .iter()
                .map(|r| format!("{}={}|{}", r.label, r.value, r.detail))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rows(&profile.sections[0]),
            [
                "Motherboard=ROG STRIX|ASUSTeK",
                "Processor=AMD Ryzen 9 5950X|16 cores · 32 threads",
                "Memory=31.2 GiB|Available to the operating system",
                "Graphics=AMD Radeon RX 7900 GRE|16 GiB VRAM",
                "Graphics 2=Integrated|",
            ]
        );
        assert_eq!(
            rows(&profile.sections[1]),
            [
                "Operating System=CachyOS — rolling|",
                "Linux Kernel=7.3.8|",
                "Desktop Session=umbriel|",
                "Desktop Shell=noctalia v5.7.0|",
                "Display Protocol=Wayland|",
            ]
        );
        assert_eq!(
            rows(&profile.details),
            [
                "GPU 1 Driver=amdgpu|",
                "GPU 2 Driver=i915|",
                "Architecture=x86_64|",
                "Firmware=AMI 3636|UEFI",
            ]
        );
        assert_eq!(profile.warnings, ["Could not read the list of physical drives."]);
    }

    #[test]
    fn version_already_in_the_name_is_not_repeated() {
        let mut input = inputs(json!([]), json!({}));
        input.os_release = parse_os_release("PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nVERSION_ID=\"13\"\n");
        assert_eq!(build(&input, &nothing).subtitle, "Debian GNU/Linux 13 (trixie)");
        input.os_release = parse_os_release("PRETTY_NAME=Arch Linux\nBUILD_ID=rolling\n");
        assert_eq!(build(&input, &nothing).subtitle, "Arch Linux · rolling");
    }

    #[test]
    fn os_release_matches_python_quoting() {
        let info = parse_os_release(concat!(
            "NAME=\"Cachy\\\"OS\\\\\"\n",
            "ID='cachyos'\n",
            "PRETTY_NAME=Plain value\n",
            "BAD-KEY=x\n",
            "UNBALANCED=\"open\n",
            "EMPTY=\n",
            "SINGLE=\"\n",
            "ESC=a\\$b\\nc\n",
        ));
        assert_eq!(info["NAME"], "Cachy\"OS\\");
        assert_eq!(info["ID"], "cachyos");
        assert_eq!(info["PRETTY_NAME"], "Plain value");
        assert!(!info.contains_key("BAD-KEY"));
        assert_eq!(info["UNBALANCED"], "\"open");
        assert_eq!(info["EMPTY"], "");
        assert_eq!(info["SINGLE"], "\"");
        assert_eq!(info["ESC"], "a$b\\nc");
        assert_eq!(parse_os_release("")["PRETTY_NAME"], "Linux");
    }

    #[test]
    fn drm_card_is_a_whole_word() {
        assert_eq!(drm_card("DRM (/dev/dri/card1)"), Some("card1"));
        assert_eq!(drm_card("card12"), Some("card12"));
        assert_eq!(drm_card("scard1 card"), None);
        assert_eq!(drm_card("cardx card2_"), None);
        assert_eq!(drm_card("x card3"), Some("card3"));
    }
}
