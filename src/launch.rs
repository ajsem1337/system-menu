//! Open a desktop entry with gtk-launch and report its exit status.
//!
//! Noctalia runs this helper as a captured job: its stdout and stderr are
//! pipes and it leads a process group that Noctalia kills on timeout. The GUI
//! that gtk-launch starts must outlive the helper, so gtk-launch gets its own
//! session and /dev/null instead of the capture pipes.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::process;

pub const TIMEOUT: Duration = Duration::from_secs(15);

/// Exit status for the plugin: gtk-launch's own on completion, 1 when it is
/// missing or times out, 2 for an invalid desktop entry ID.
pub fn main(args: &[String]) -> i32 {
    run(args, "gtk-launch", TIMEOUT)
}

pub fn run(args: &[String], program: &str, timeout: Duration) -> i32 {
    let [id] = args else { return 2 };
    if !valid_id(id) {
        return 2;
    }
    let mut command = Command::new(program);
    command
        .arg(id)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe and touches no memory of the parent.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let Ok(mut child) = command.spawn() else { return 1 };
    match process::wait_timeout(&mut child, timeout) {
        Some(status) => status.code().unwrap_or(1),
        None => 1,
    }
}

/// `[A-Za-z0-9_][A-Za-z0-9_.+-]*\.desktop`: an ID, never a path or option.
pub fn valid_id(id: &str) -> bool {
    let Some(stem) = id.strip_suffix(".desktop") else {
        return false;
    };
    let mut bytes = stem.bytes();
    let Some(first) = bytes.next() else { return false };
    (first.is_ascii_alphanumeric() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::Instant;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    /// A stand-in for gtk-launch that records what it was given.
    fn fake(name: &str, body: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("system-menu-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("gtk-launch");
        let log = dir.join("log");
        fs::write(&script, format!("#!/bin/sh\nlog='{}'\n{body}\n", log.display())).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        (script, log)
    }

    #[test]
    fn launch_is_detached_from_capture_pipes_and_process_group() {
        // Read the descriptors before redirecting this script's own output to the log.
        let (script, log) = fake(
            "detach",
            concat!(
                "fds=$(for fd in 0 1 2; do echo \"fd$fd=$(readlink /proc/$$/fd/$fd)\"; done)\n",
                "{ echo \"arg=$*\"; echo \"$fds\"; echo \"sid=$(cut -d' ' -f6 /proc/$$/stat)\"; echo \"pid=$$\"; } > \"$log\"\n",
                "exit 0",
            ),
        );
        assert_eq!(
            run(&args(&["org.example.App.desktop"]), script.to_str().unwrap(), TIMEOUT),
            0
        );
        let text = fs::read_to_string(log).unwrap();
        let field = |key: &str| text.lines().find_map(|line| line.strip_prefix(key)).unwrap().to_owned();
        assert_eq!(field("arg="), "org.example.App.desktop");
        for fd in ["fd0=", "fd1=", "fd2="] {
            assert_eq!(field(fd), "/dev/null", "{fd} is not /dev/null");
        }
        // A session leader's session ID is its own PID: it left our session and group.
        assert_eq!(field("sid="), field("pid="));
    }

    #[test]
    fn failure_is_reported_without_fallback() {
        let (script, log) = fake("fail", "echo ran >> \"$log\"; exit 1");
        assert_eq!(
            run(
                &args(&["org.example.Missing.desktop"]),
                script.to_str().unwrap(),
                TIMEOUT
            ),
            1
        );
        assert_eq!(fs::read_to_string(log).unwrap(), "ran\n");
        let (script, _) = fake("code", "exit 4");
        assert_eq!(run(&args(&["a.desktop"]), script.to_str().unwrap(), TIMEOUT), 4);
    }

    #[test]
    fn missing_tool_and_timeout_return_failure() {
        assert_eq!(
            run(&args(&["org.example.App.desktop"]), "/nonexistent/gtk-launch", TIMEOUT),
            1
        );
        let (script, _) = fake("slow", "exec sleep 5");
        let started = Instant::now();
        assert_eq!(
            run(
                &args(&["org.example.App.desktop"]),
                script.to_str().unwrap(),
                Duration::from_millis(200)
            ),
            1
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the timed-out launcher was not killed"
        );
    }

    #[test]
    fn invalid_ids_do_not_execute_anything() {
        let (script, log) = fake("invalid", "echo ran > \"$log\"");
        for argv in [
            &[][..],
            &["--help"],
            &["/tmp/app.desktop"],
            &["a desktop"],
            &["bad\n.desktop"],
            &["app.desktop", "extra"],
            &[".desktop"],
            &["-app.desktop"],
            &["app.desktop\n"],
            &["app"],
            &["zażółć.desktop"],
            &["../app.desktop"],
        ] {
            assert_eq!(run(&args(argv), script.to_str().unwrap(), TIMEOUT), 2, "{argv:?}");
        }
        assert!(!log.exists(), "an invalid ID reached gtk-launch");
    }

    #[test]
    fn valid_ids_match_the_desktop_entry_spec_subset() {
        for id in [
            "org.example.App.desktop",
            "_x.desktop",
            "a+b-c_d.e.desktop",
            "9.desktop",
        ] {
            assert!(valid_id(id), "{id}");
        }
    }
}
