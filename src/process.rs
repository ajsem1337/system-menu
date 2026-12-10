//! Child processes with a deadline. The standard library has no timed wait,
//! so the child is polled; the poll interval is far below the timeouts used.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(2);

/// Wait for `child`, killing it once `timeout` has passed. `None` means it
/// timed out or could not be waited on.
pub fn wait_timeout(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Trimmed stdout of a command that exits successfully within `timeout`;
/// empty when it is missing, fails, or times out.
pub fn output(argv: &[&str], timeout: Duration) -> String {
    let Some((program, args)) = argv.split_first() else {
        return String::new();
    };
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    // Read concurrently so a large output cannot block the child on a full pipe.
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let status = wait_timeout(&mut child, timeout);
    let bytes = reader.join().unwrap_or_default();
    match status {
        Some(status) if status.success() => String::from_utf8_lossy(&bytes).trim().to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_output_is_trimmed() {
        assert_eq!(
            output(&["sh", "-c", "printf '  hello \\n'"], Duration::from_secs(3)),
            "hello"
        );
    }

    #[test]
    fn failures_missing_programs_and_timeouts_are_empty() {
        assert_eq!(
            output(&["sh", "-c", "echo partial; exit 3"], Duration::from_secs(3)),
            ""
        );
        assert_eq!(output(&["/nonexistent/program"], Duration::from_secs(3)), "");
        assert_eq!(output(&[], Duration::from_secs(3)), "");
        let started = Instant::now();
        assert_eq!(output(&["sleep", "5"], Duration::from_millis(100)), "");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the timed-out child was not killed"
        );
    }

    #[test]
    fn large_output_does_not_deadlock() {
        let text = output(
            &["sh", "-c", "head -c 1000000 /dev/zero | tr '\\0' x"],
            Duration::from_secs(5),
        );
        assert_eq!(text.len(), 1_000_000);
    }
}
