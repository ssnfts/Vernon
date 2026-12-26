//! Bounded local discovery. No solver input, shell interpolation or network calls.
pub mod spec;
use super::super::capabilities::{Discovery, DiscoveryState};
pub use spec::Tool;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
fn observation(state: DiscoveryState, identity: &str, evidence: &str) -> Discovery {
    Discovery {
        state,
        checked_unix_ms: Some(now_ms()),
        identity: identity.into(),
        evidence: evidence.into(),
    }
}
/// Read at most 4 KiB; never include arbitrary tool text in the UI or logs.
fn output_reader(reader: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.take(4096).read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}
mod output_evidence;
use output_evidence::version_evidence;

pub fn probe(tool: Tool, configured: &str) -> Discovery {
    let identity = configured.trim();
    let executable = if identity.is_empty() {
        tool.program()
    } else {
        identity
    };
    if executable.contains(['\r', '\n', '\0']) {
        return observation(
            DiscoveryState::ProbeFailed,
            identity,
            "Executable path contains invalid characters",
        );
    }
    let mut command = Command::new(executable);
    command
        .args(tool.args())
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Do not pass model keys, endpoint variables or other application secrets.
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "HOME",
        "USERPROFILE",
        "LOCALAPPDATA",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return observation(
                DiscoveryState::Missing,
                identity,
                "Executable was not found; configure its path in Settings",
            )
        }
        Err(_) => {
            return observation(
                DiscoveryState::ProbeFailed,
                identity,
                "Executable could not be started",
            )
        }
    };
    let stdout = child.stdout.take().map(output_reader);
    let stderr = child.stderr.take().map(output_reader);
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return observation(DiscoveryState::ProbeFailed, identity, &format!("Read-only probe exited with code {:?}; solver execution was not tested", status.code()));
                }
                let mut bytes = stdout
                    .and_then(|rx| rx.recv_timeout(Duration::from_millis(100)).ok())
                    .unwrap_or_default();
                bytes.extend(
                    stderr
                        .and_then(|rx| rx.recv_timeout(Duration::from_millis(100)).ok())
                        .unwrap_or_default(),
                );
                if bytes.iter().all(u8::is_ascii_whitespace) {
                    return observation(
                        DiscoveryState::ProbeFailed,
                        identity,
                        "Probe exited 0 without help/version output; availability is unverified",
                    );
                }
                return observation(
                    DiscoveryState::Verified,
                    identity,
                    &version_evidence(&bytes),
                );
            }
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(25))
            }
            _ => {
                vernon_core::process::kill_tree(&mut child);
                return observation(DiscoveryState::ProbeFailed, identity, "Read-only probe exceeded its five-second deadline or could not be observed; termination was requested");
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_executable_is_missing_not_healthy() {
        let result = probe(
            Tool::Capture,
            "vernon-intentionally-missing-discovery-executable",
        );
        assert_eq!(result.state, DiscoveryState::Missing);
        assert!(result.checked_unix_ms.is_some());
    }
}
