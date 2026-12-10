//! The plugin's manifest, git catalog, translations and README stay consistent.

use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn plugin() -> PathBuf {
    root().join("system-menu")
}

fn toml(path: &Path) -> Table {
    fs::read_to_string(path).unwrap().parse().unwrap()
}

fn manifest() -> Table {
    toml(&plugin().join("plugin.toml"))
}

fn settings() -> Vec<Table> {
    manifest()["setting"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_table().unwrap().clone())
        .collect()
}

fn setting(key: &str) -> Table {
    settings()
        .into_iter()
        .find(|item| item["key"].as_str() == Some(key))
        .unwrap()
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap())
        .collect()
}

fn visible_when(key: &str, values: &[&str]) -> Value {
    let mut table = Table::new();
    table.insert("key".into(), key.into());
    table.insert(
        "values".into(),
        Value::Array(values.iter().map(|&v| v.into()).collect()),
    );
    Value::Table(table)
}

#[test]
fn git_catalog_matches_plugin_manifest() {
    let catalog = toml(&root().join("catalog.toml"));
    let entries = catalog["plugin"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    let manifest = manifest();
    for (key, value) in entries[0].as_table().unwrap() {
        assert_eq!(Some(value), manifest.get(key), "catalog key {key}");
    }
}

#[test]
fn helper_version_matches_the_plugin() {
    let cargo = toml(&root().join("Cargo.toml"));
    assert_eq!(cargo["package"]["version"], manifest()["version"]);
}

#[test]
fn settings_translations_are_nested_and_documented() {
    let translations: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(plugin().join("translations/en.json")).unwrap()).unwrap();
    fn check_keys(node: &serde_json::Value) {
        for (key, value) in node.as_object().unwrap() {
            let mut bytes = key.bytes();
            let first = bytes.next().unwrap();
            assert!(first.is_ascii_lowercase() || first.is_ascii_digit(), "{key}");
            assert!(
                bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'),
                "{key}"
            );
            if value.is_object() {
                check_keys(value);
            }
        }
    }
    let translated = |key: &str| {
        let value = key.split('.').fold(&translations, |node, segment| &node[segment]);
        assert!(
            value.as_str().is_some_and(|text| !text.is_empty()),
            "missing translation {key}"
        );
    };
    check_keys(&translations);
    for setting in settings() {
        translated(setting["label_key"].as_str().unwrap());
        translated(setting["description_key"].as_str().unwrap());
        for option in setting.get("options").and_then(Value::as_array).into_iter().flatten() {
            translated(option["label_key"].as_str().unwrap());
        }
    }
    let readme = fs::read_to_string(plugin().join("README.md")).unwrap();
    assert!(readme.lines().any(|line| line == "## Settings"));
}

#[test]
fn launchers_do_not_require_a_specific_application_or_python() {
    assert_eq!(strings(&manifest()["dependencies"]), ["fastfetch"]);
    assert!(settings().iter().all(|item| item["key"].as_str() != Some("aur_helper")));
    for prefix in ["packages", "monitor"] {
        assert_eq!(setting(&format!("{prefix}_command"))["default"].as_str(), Some(""));
        assert_eq!(setting(&format!("{prefix}_args"))["default"], Value::Array(Vec::new()));
        let mode = setting(&format!("{prefix}_mode"));
        assert_eq!(mode["type"].as_str(), Some("select"));
        let mut values: Vec<&str> = mode["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| option["value"].as_str().unwrap())
            .collect();
        values.sort_unstable();
        assert_eq!(values, ["desktop", "direct", "terminal"]);
        assert_eq!(
            setting(&format!("{prefix}_args"))["visible_when"],
            visible_when(&format!("{prefix}_mode"), &["direct", "terminal"])
        );
    }
}

#[test]
fn terminal_argument_lists_keep_their_local_visibility_switch() {
    assert_eq!(setting("terminal")["default"].as_str(), Some("kitty"));
    assert_eq!(setting("show_terminal_arguments")["default"].as_bool(), Some(false));
    for (key, default) in [("terminal_args", &[][..]), ("terminal_exec_args", &["-e"][..])] {
        let item = setting(key);
        assert_eq!(item["type"].as_str(), Some("string_list"));
        assert_eq!(strings(&item["default"]), default);
        assert_eq!(item["visible_when"], visible_when("show_terminal_arguments", &["true"]));
    }
    let format = setting("terminal_command_format");
    assert_eq!(format["default"].as_str(), Some("argv"));
    let mut values: Vec<&str> = format["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["value"].as_str().unwrap())
        .collect();
    values.sort_unstable();
    assert_eq!(values, ["argv", "quoted"]);
    assert_eq!(
        format["visible_when"],
        visible_when("show_terminal_arguments", &["true"])
    );
}

#[test]
fn settings_are_grouped_terminal_packages_then_task_manager() {
    let keys: Vec<String> = settings()
        .iter()
        .map(|item| item["key"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        keys,
        [
            "terminal",
            "show_terminal_arguments",
            "terminal_args",
            "terminal_exec_args",
            "terminal_command_format",
            "packages_mode",
            "packages_command",
            "packages_args",
            "monitor_mode",
            "monitor_command",
            "monitor_args",
        ]
    );
}

#[test]
fn readme_documents_all_settings_and_entries() {
    let readme = fs::read_to_string(plugin().join("README.md")).unwrap();
    for item in settings() {
        assert!(readme.contains(&format!("`{}`", item["key"].as_str().unwrap())));
    }
    let manifest = manifest();
    for kind in ["widget", "panel"] {
        for entry in manifest[kind].as_array().unwrap() {
            assert!(readme.contains(&format!("`{}`", entry["id"].as_str().unwrap())));
        }
    }
}

#[test]
fn plugin_bundles_no_scripts_or_package_frontend() {
    let mut sources = String::new();
    for entry in fs::read_dir(plugin()).unwrap() {
        let path = entry.unwrap().path();
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        assert!(!matches!(extension, "py" | "sh"), "{} must not ship", path.display());
        if extension == "luau" {
            sources += &fs::read_to_string(&path).unwrap();
        }
    }
    assert!(!plugin().join("packages").exists());
    for old in ["packages/app.py", "--aur-helper", "pacman", "sudo", "python", ".py\""] {
        assert!(!sources.contains(old), "Luau still refers to {old}");
    }
    assert!(
        fs::read_to_string(plugin().join("about.luau"))
            .unwrap()
            .contains("\"/plugin.toml\"")
    );
}
