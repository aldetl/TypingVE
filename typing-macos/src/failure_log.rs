//! Bounded failure-only persistence; capture callbacks only try to enqueue metadata.
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 64 * 1024;
static SENDER: OnceLock<SyncSender<Event>> = OnceLock::new();
static DROPPED: AtomicU64 = AtomicU64::new(0);
static PAUSES: AtomicUsize = AtomicUsize::new(0);
static LAST_WAKE: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
pub struct CapsDiagnostic {
    pub stage: u32,
    pub open_status: u32,
    pub write_status: u32,
    pub read_status: u32,
}
#[derive(Debug, Clone, Copy)]
struct Record {
    time_ms: u64,
    operation: &'static str,
    result: u32,
    diagnostic: CapsDiagnostic,
    pauses: usize,
    last_wake_ms: u64,
    cause: &'static str,
}
enum Event {
    Failure(Record),
    Stop,
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn observe(reason: crate::lifecycle::PauseReason, unavailable: bool, new_cycle: bool) {
    use crate::lifecycle::PauseReason;
    let mask = match reason {
        PauseReason::Sleep => 1,
        PauseReason::Session => 4,
        PauseReason::SecureInput => 8,
    };
    if unavailable {
        PAUSES.fetch_or(mask, Ordering::Relaxed);
    } else {
        PAUSES.fetch_and(!mask, Ordering::Relaxed);
    }
    if !unavailable && (matches!(reason, PauseReason::Sleep) || new_cycle) {
        wake();
    }
}
pub fn wake() {
    LAST_WAKE.store(now_ms(), Ordering::Relaxed);
}
pub fn caps(operation: &'static str, result: u32, diagnostic: CapsDiagnostic) {
    enqueue(operation, result, diagnostic, "caps_native");
}
fn enqueue(operation: &'static str, result: u32, diagnostic: CapsDiagnostic, cause: &'static str) {
    if let Some(sender) = SENDER.get() {
        let record = Record {
            time_ms: now_ms(),
            operation,
            result,
            diagnostic,
            pauses: PAUSES.load(Ordering::Relaxed),
            last_wake_ms: LAST_WAKE.load(Ordering::Relaxed),
            cause,
        };
        if sender.try_send(Event::Failure(record)).is_err() {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn recovery(outcome: &'static str) {
    enqueue(outcome, 0, CapsDiagnostic::default(), "none");
}
pub fn recovery_started(error: &typing_core::Message) {
    // Retain only the compiled message ID, never arguments or formatted error text.
    let cause = match error {
        typing_core::Message::Template { id, .. } => *id,
        _ => "unknown",
    };
    enqueue("recovery_started", 0, CapsDiagnostic::default(), cause);
}

pub struct Logger(Option<JoinHandle<()>>);
impl Logger {
    pub fn start(root: PathBuf) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(64);
        let worker = std::thread::Builder::new().name("caps-failure-log".into()).spawn(move || {
            for event in receiver {
                let Event::Failure(record) = event else { break; };
                let sampled_ms = now_ms();
                // These nonprompting queries and all filesystem work run off capture threads.
                let (accessibility, posting, listening) = unsafe {
                    (crate::native::AXIsProcessTrusted(), crate::native::CGPreflightPostEventAccess(), IOHIDCheckAccess(1))
                };
                let d = record.diagnostic;
                let dropped = DROPPED.swap(0, Ordering::Relaxed);
                let line = format!("time_ms={} pid={} version={} operation={} result={} stage={} open=0x{:08x} write=0x{:08x} read=0x{:08x} pauses={} last_wake_ms={} permission_sample_ms={} accessibility={} posting={} input_access={} dropped={} cause={}\n",
                    record.time_ms, std::process::id(), env!("CARGO_PKG_VERSION"), record.operation, record.result,
                    stage_name(d.stage), d.open_status, d.write_status, d.read_status, record.pauses,
                    record.last_wake_ms, sampled_ms, accessibility, posting, listening, dropped, record.cause);
                if let Err(error) = append(&root, line.as_bytes(), LIMIT) {
                    eprintln!("TypingVE Caps diagnostic storage failed: {error}");
                    // Storage failure never feeds back into input or triggers retries.
                    break;
                }
            }
        })?;
        if SENDER.set(sender).is_err() {
            let _ = worker.join();
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Caps logger already initialized",
            ));
        }
        Ok(Self(Some(worker)))
    }
}
impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sender) = SENDER.get() {
            let _ = sender.send(Event::Stop);
        }
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
}
fn stage_name(stage: u32) -> &'static str {
    match stage {
        0 => "none",
        1 => "posting_access",
        2 => "service_lookup",
        3 => "service_open",
        4 => "native_write",
        5 => "native_read",
        6 => "readback_mismatch",
        _ => "unknown",
    }
}
fn append(root: &Path, record: &[u8], limit: u64) -> io::Result<()> {
    if record.len() as u64 > limit {
        return Err(io::Error::other("diagnostic record exceeds limit"));
    }
    fs::create_dir_all(root)?;
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    let current = root.join("caps-failures.log");
    let previous = root.join("caps-failures.previous.log");
    let size = match fs::metadata(&current) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e),
    };
    if size + record.len() as u64 > limit {
        fs::rename(&current, &previous)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(current)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(record)?;
    file.sync_data()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_survive_reopen_rotate_and_storage_errors_are_returned() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-caps-diagnostics/logger-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let logs = root.join("logs");
        append(&logs, b"first\n", 16).unwrap();
        append(&logs, b"second\n", 16).unwrap();
        assert_eq!(
            fs::read(logs.join("caps-failures.log")).unwrap(),
            b"first\nsecond\n"
        );
        append(&logs, b"third\n", 16).unwrap();
        assert_eq!(
            fs::read(logs.join("caps-failures.previous.log")).unwrap(),
            b"first\nsecond\n"
        );
        append(&logs, b"fourth\n", 16).unwrap();
        append(&logs, b"fifth\n", 16).unwrap();
        assert_eq!(
            fs::read(logs.join("caps-failures.previous.log")).unwrap(),
            b"third\nfourth\n"
        );
        assert_eq!(fs::read_dir(&logs).unwrap().count(), 2);
        assert_eq!(
            fs::metadata(&logs).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(logs.join("caps-failures.log"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        let blocked = root.join("file");
        fs::write(&blocked, b"keep").unwrap();
        assert!(append(&blocked, b"failure\n", LIMIT).is_err());
        assert!(append(&logs, &[0; 17], 16).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failure_handoff_is_persisted_and_drained_on_shutdown() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-caps-diagnostics/handoff-test-{}",
            std::process::id()
        ));
        let logger = Logger::start(root.clone()).unwrap();
        wake();
        caps(
            "get",
            3,
            CapsDiagnostic {
                stage: 3,
                open_status: 0xe00002e2,
                ..Default::default()
            },
        );
        recovery_started(&typing_core::msg!(
            "mac.caps.control",
            "{secret}",
            secret = "never_persist_this_input"
        ));
        recovery("recovered");
        drop(logger);
        let data = fs::read_to_string(root.join("caps-failures.log")).unwrap();
        assert!(data.contains("cause=mac.caps.control"));
        assert!(data.contains("operation=recovered"));
        assert!(!data.contains("never_persist_this_input"));
        // Other parallel runtime tests may also emit episode metadata into this writer.
        assert_eq!(
            data.lines()
                .filter(|line| line
                    .contains("operation=get result=3 stage=service_open open=0xe00002e2"))
                .count(),
            1
        );
        assert!(data.contains("permission_sample_ms="));
        assert!(!data.contains("last_wake_ms=0 "));
        fs::remove_dir_all(root).unwrap();
    }
}
