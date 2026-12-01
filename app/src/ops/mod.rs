//! Durable, single-worker operation intents and observed execution history.
//! Restart never replays effects. A rerun is a new attempt; checkpoint resume
//! stays unavailable until a backend supplies a verified continuation adapter.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

mod paths;
pub use paths::reject_source_alias;

/// Preserve oversized journals for manual archival; never truncate history.
pub const JOURNAL_LIMIT: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Running,
    CancellationRequested,
    Stopping,
    Succeeded,
    Failed,
    Cancelled,
    CleanupFailed,
    Interrupted,
}

impl Status {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Running | Self::CancellationRequested | Self::Stopping
        )
    }
    pub fn terminal(self) -> bool {
        !self.active() && self != Self::Pending
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Running => "Running",
            Self::CancellationRequested => "Cancellation requested",
            Self::Stopping => "Stopping",
            Self::Succeeded => "Done",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
            Self::CleanupFailed => "Cleanup failed",
            Self::Interrupted => "Interrupted",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceIdentity {
    pub path: PathBuf,
    pub length: Option<u64>,
    pub modified_ms: Option<u128>,
}

impl SourceIdentity {
    pub fn read(path: PathBuf) -> Self {
        let metadata = fs::metadata(&path).ok();
        Self {
            path,
            length: metadata.as_ref().filter(|m| m.is_file()).map(|m| m.len()),
            modified_ms: metadata
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub run_id: String,
    pub document_revision: u64,
    pub node_id: Option<u32>,
    pub sequence: u64,
    pub timestamp_ms: u128,
    pub phase: Status,
    /// The graph callback fires on entry, not on node completion.
    pub entered_nodes: Option<usize>,
    pub log_reference: PathBuf,
    pub outcome: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputRecord {
    pub sources: Vec<SourceIdentity>,
    /// Stable parameter/document fingerprint, never raw parameters or secrets.
    pub operation_identity: String,
    pub work_directory: PathBuf,
    pub actual_paths: Vec<PathBuf>,
    pub report_nodes: Vec<u32>,
    pub reports: Vec<(u32, vernon_core::Report)>,
    /// Promotion is deliberately separate from successful execution.
    pub promotable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub run_id: String,
    pub parent_run_id: Option<String>,
    pub document_revision: u64,
    pub identity: String,
    pub node_ids: Vec<u32>,
    pub state: Status,
    pub external_actions: bool,
    /// Freshness at completion; views must also compare the live document.
    pub fresh: bool,
    pub output: OutputRecord,
    pub events: Vec<Observation>,
}

impl Record {
    pub fn log_path(&self) -> PathBuf {
        self.output.work_directory.join("operation.log")
    }
    fn event(&mut self, node_id: Option<u32>, entered_nodes: Option<usize>, message: &str) {
        self.events.push(Observation {
            run_id: self.run_id.clone(),
            document_revision: self.document_revision,
            node_id,
            sequence: self.events.last().map_or(1, |e| e.sequence + 1),
            timestamp_ms: now_ms(),
            phase: self.state,
            entered_nodes,
            log_reference: self.log_path(),
            outcome: message.into(),
        });
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Queue {
    schema_version: u32,
    pub records: Vec<Record>,
    pub recovery_required: bool,
    #[serde(skip)]
    root: Option<PathBuf>,
    #[serde(skip)]
    locks: Vec<std::sync::Arc<fs::File>>,
    #[serde(skip)]
    secrets: Vec<String>,
    #[serde(skip)]
    protected_sources: Vec<PathBuf>,
    #[serde(skip)]
    log_sequences: std::collections::HashMap<String, u64>,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            schema_version: 1,
            records: Vec::new(),
            recovery_required: false,
            root: None,
            locks: Vec::new(),
            secrets: Vec::new(),
            protected_sources: Vec::new(),
            log_sequences: std::collections::HashMap::new(),
        }
    }
}

impl Queue {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    #[cfg(test)]
    pub fn open(work_root: &Path) -> Result<Self, String> {
        Self::open_protected(work_root, Vec::new())
    }

    pub fn open_protected(work_root: &Path, sources: Vec<PathBuf>) -> Result<Self, String> {
        let root = work_root.join("operations");
        Self::guard_root(&root, &sources)?;
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let lock = Self::lock(&root)?;
        let path = root.join("queue.json");
        let mut queue = match fs::File::open(&path) {
            Ok(file) => {
                use std::io::Read;
                let mut bytes = Vec::new();
                file.take((JOURNAL_LIMIT + 1) as u64)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > JOURNAL_LIMIT {
                    return Err("operation journal exceeds 32 MiB; preserve/archive it and choose a new scene work directory".into());
                }
                serde_json::from_slice::<Self>(&bytes)
                    .map_err(|e| format!("{}: {e}; existing queue was preserved", path.display()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if queue.schema_version != 1 {
            return Err(
                "operation queue version is unsupported; existing queue was preserved".into(),
            );
        }
        queue.root = Some(root);
        queue.protected_sources = sources;
        queue.log_sequences = queue
            .records
            .iter()
            .map(|record| {
                (
                    record.run_id.clone(),
                    record.events.last().map_or(0, |event| event.sequence),
                )
            })
            .collect();
        let protected = queue.protected_paths();
        Self::guard_root(queue.root.as_ref().unwrap(), &protected)?;
        queue.locks.push(lock);
        let mut recovered = false;
        for record in &mut queue.records {
            if !record.state.terminal() {
                record.state = Status::Interrupted;
                record.fresh = false;
                record.output.promotable = false;
                record.event(None, None, "application restarted; worker and external cleanup are unverified; explicitly rerun after inspecting logs");
                recovered = true;
            }
        }
        if recovered {
            queue.recovery_required = true;
            queue.persist()?;
        }
        Ok(queue)
    }

    fn protected_paths(&self) -> Vec<PathBuf> {
        self.protected_sources
            .iter()
            .cloned()
            .chain(self.records.iter().flat_map(|record| {
                record
                    .output
                    .sources
                    .iter()
                    .map(|source| source.path.clone())
            }))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn guard_root(root: &Path, sources: &[PathBuf]) -> Result<(), String> {
        reject_source_alias(root, sources)?;
        reject_source_alias(&root.join("queue.json"), sources)?;
        reject_source_alias(&root.join("queue.lock"), sources)
    }

    fn lock(root: &Path) -> Result<std::sync::Arc<fs::File>, String> {
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            // An exclusive sharing mode is a kernel-held lease, released on
            // crash, and available on the repository's minimum Rust version.
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let file = options
            .open(root.join("queue.lock"))
            .map_err(|e| format!("operation queue is in use or cannot be locked: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            extern "C" {
                fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
            }
            // LOCK_EX | LOCK_NB; the separate stable lock file is never renamed.
            // SAFETY: the borrowed live File owns this valid descriptor; flock
            // neither takes ownership nor retains a pointer into Rust memory.
            if unsafe { flock(file.as_raw_fd(), 2 | 4) } != 0 {
                return Err(format!(
                    "operation queue is in use or cannot be locked: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        #[cfg(not(any(windows, unix)))]
        return Err("operation queue locking is unsupported on this platform".into());
        Ok(std::sync::Arc::new(file))
    }

    /// Save As relocates the manifest; previous attempt directories stay intact.
    pub fn relocate(&mut self, work_root: &Path) -> Result<(), String> {
        let root = work_root.join("operations");
        if self.root.as_ref() == Some(&root) {
            return Ok(());
        }
        Self::guard_root(&root, &self.protected_paths())?;
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let lock = Self::lock(&root)?;
        if root.join("queue.json").exists() {
            return Err(
                "Save As destination already has operation history; choose another scene name"
                    .into(),
            );
        }
        self.change(|queue| {
            queue.root = Some(root);
            queue.locks.push(lock);
            Ok(())
        })
    }

    pub fn set_secrets(&mut self, values: Vec<String>) {
        self.secrets = values
            .into_iter()
            .filter(|value| !value.is_empty())
            .collect();
        self.secrets
            .sort_by_key(|value| std::cmp::Reverse(value.len()));
    }

    fn scrub(&self, text: &str) -> String {
        let mut result = text.to_string();
        for secret in &self.secrets {
            result = result.replace(secret, "[redacted]");
        }
        redact_urls(&result)
    }

    pub fn set_protected_sources(&mut self, sources: Vec<PathBuf>) {
        self.protected_sources = sources;
    }

    fn persist(&mut self) -> Result<(), String> {
        let root = self
            .root
            .as_ref()
            .ok_or("operation queue has no work directory")?;
        let protected = self.protected_paths();
        Self::guard_root(root, &protected)?;
        for record in &self.records {
            if record.output.work_directory == root.join(&record.run_id)
                && self.log_sequences.get(&record.run_id).copied()
                    != record.events.last().map(|event| event.sequence)
            {
                reject_source_alias(&record.log_path(), &protected)?;
            }
        }
        let mut value = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        self.scrub_value(&mut value);
        let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        if bytes.len() > JOURNAL_LIMIT {
            return Err("operation journal exceeds 32 MiB; preserve/archive it and choose a new scene work directory".into());
        }
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        // JSON is authoritative. Log files are derived diagnostic projections
        // rebuilt from events, so a crash never requires replaying an action.
        let mut projected = Vec::new();
        for record in &self.records {
            if record.output.work_directory != root.join(&record.run_id)
                || record.run_id.contains(['/', '\\', ':'])
                || record.run_id == ".."
                || self.log_sequences.get(&record.run_id).copied()
                    == record.events.last().map(|event| event.sequence)
            {
                continue; // relocated historical directories are read-only
            }
            fs::create_dir_all(&record.output.work_directory).map_err(|e| e.to_string())?;
            let lines = record
                .events
                .iter()
                .map(|e| {
                    format!(
                        "{} #{} {} node={:?} entered={:?}: {}\n",
                        e.timestamp_ms,
                        e.sequence,
                        e.phase.label(),
                        e.node_id,
                        e.entered_nodes,
                        e.outcome
                    )
                })
                .collect::<String>();
            super::write_atomic(&record.log_path(), self.scrub(&lines).as_bytes())?;
            projected.push((
                record.run_id.clone(),
                record.events.last().map_or(0, |event| event.sequence),
            ));
        }
        super::write_atomic(&root.join("queue.json"), &bytes)?;
        self.log_sequences.extend(projected);
        Ok(())
    }

    fn scrub_value(&self, value: &mut serde_json::Value) {
        match value {
            serde_json::Value::String(text) => *text = self.scrub(text),
            serde_json::Value::Array(values) => {
                values.iter_mut().for_each(|value| self.scrub_value(value))
            }
            serde_json::Value::Object(values) => values
                .values_mut()
                .for_each(|value| self.scrub_value(value)),
            _ => {}
        }
    }

    fn change<T>(
        &mut self,
        edit: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let before = self.clone();
        let result = edit(self).and_then(|value| self.persist().map(|()| value));
        if result.is_err() {
            *self = before;
        }
        result
    }

    pub fn get(&self, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.run_id == id)
    }
    fn get_mut(&mut self, id: &str) -> Result<&mut Record, String> {
        self.records
            .iter_mut()
            .find(|r| r.run_id == id)
            .ok_or_else(|| "operation no longer exists".into())
    }
    pub fn next_pending(&self) -> Option<&Record> {
        self.records.iter().find(|r| r.state == Status::Pending)
    }

    pub fn enqueue(
        &mut self,
        revision: u64,
        identity: String,
        sources: Vec<SourceIdentity>,
        node_ids: Vec<u32>,
        parent_run_id: Option<String>,
        external_actions: bool,
    ) -> Result<String, String> {
        self.change(|queue| {
            let root = queue
                .root
                .as_ref()
                .ok_or("operation queue has no work directory")?;
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let run_id = format!(
                "run-{}-{}-{}",
                now_ms(),
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            );
            let directory = root.join(&run_id);
            // Never reuse an existing attempt directory, even after a crash.
            let protected = queue
                .protected_paths()
                .into_iter()
                .chain(sources.iter().map(|source| source.path.clone()))
                .collect::<Vec<_>>();
            Self::guard_root(root, &protected)?;
            fs::create_dir_all(root).map_err(|e| e.to_string())?;
            fs::create_dir(&directory).map_err(|e| e.to_string())?;
            let mut record = Record {
                run_id: run_id.clone(),
                parent_run_id,
                document_revision: revision,
                identity: identity.clone(),
                node_ids,
                state: Status::Pending,
                external_actions,
                fresh: true,
                output: OutputRecord {
                    sources,
                    operation_identity: identity,
                    work_directory: directory,
                    actual_paths: Vec::new(),
                    report_nodes: Vec::new(),
                    reports: Vec::new(),
                    promotable: false,
                },
                events: Vec::new(),
            };
            record.event(
                None,
                None,
                "queued for the current document; no worker started",
            );
            queue.recovery_required = false;
            queue.records.push(record);
            Ok(run_id)
        })
    }

    pub fn start(&mut self, id: &str) -> Result<(), String> {
        self.change(|queue| {
            if queue.records.iter().any(|r| r.state.active()) {
                return Err("another operation still owns the worker".into());
            }
            let record = queue.get_mut(id)?;
            if record.state != Status::Pending {
                return Err(
                    "only pending operations can start; rerun creates a new attempt".into(),
                );
            }
            record.state = Status::Running;
            record.event(
                None,
                None,
                "cook worker dispatched; external process startup is not observed here",
            );
            Ok(())
        })
    }

    pub fn observe(&mut self, id: &str, node_id: u32, entered_nodes: usize) -> Result<(), String> {
        self.change(|queue| {
            let record = queue.get_mut(id)?;
            if !record.state.active() {
                return Err("cannot append progress to a terminal operation".into());
            }
            record.event(
                Some(node_id),
                Some(entered_nodes),
                "entered node (not completed)",
            );
            Ok(())
        })
    }

    pub fn request_cancel(&mut self, id: &str, reason: &str) -> Result<(), String> {
        self.change(|queue| {
            let record = queue.get_mut(id)?;
            if record.state.terminal()
                || matches!(
                    record.state,
                    Status::CancellationRequested | Status::Stopping
                )
            {
                return Ok(());
            }
            record.state = if record.state == Status::Pending {
                Status::Cancelled
            } else {
                Status::CancellationRequested
            };
            record.fresh = false;
            record.output.promotable = false;
            record.event(None, None, reason);
            Ok(())
        })
    }

    pub fn stopping(&mut self, id: &str) -> Result<(), String> {
        if self
            .get(id)
            .is_none_or(|r| r.state != Status::CancellationRequested)
        {
            return Ok(());
        }
        self.change(|queue| {
            let record = queue.get_mut(id)?;
            record.state = Status::Stopping;
            record.event(
                None,
                None,
                "cancellation flag sent; waiting for worker termination",
            );
            Ok(())
        })
    }

    pub fn attach_reports(
        &mut self,
        id: &str,
        reports: Vec<(u32, vernon_core::Report)>,
    ) -> Result<(), String> {
        let mut invalid = Vec::new();
        let reports = reports
            .into_iter()
            .filter(|(id, report)| {
                let valid = report.metrics.values().all(|metric| {
                    metric.value.is_finite() && metric.limit.is_none_or(f64::is_finite)
                });
                if !valid {
                    invalid.push(*id);
                }
                valid
            })
            .collect::<Vec<_>>();
        let mut value = serde_json::to_value(&reports).map_err(|e| e.to_string())?;
        self.scrub_value(&mut value);
        let reports: Vec<(u32, vernon_core::Report)> =
            serde_json::from_value(value).map_err(|e| e.to_string())?;
        self.change(|queue| {
            let record = queue.get_mut(id)?;
            record.output.report_nodes = reports.iter().map(|(id, _)| *id).collect();
            record.output.reports = reports;
            if !invalid.is_empty() {
                record.event(None, None, &format!("reports at nodes {invalid:?} contain non-finite metrics; no durable validation snapshot stored for them"));
            }
            Ok(())
        })
    }

    pub fn finish(
        &mut self,
        id: &str,
        state: Status,
        message: &str,
        paths: Vec<PathBuf>,
        fresh: bool,
    ) -> Result<(), String> {
        let message = self.scrub(message);
        self.change(|queue| {
            if !state.terminal() {
                return Err("completion needs a terminal state".into());
            }
            let record = queue.get_mut(id)?;
            if record.state.terminal() {
                return Err("operation already completed".into());
            }
            record.state = state;
            record.fresh = fresh;
            record.output.actual_paths = paths;
            record.output.promotable = false;
            record.event(None, None, &message);
            Ok(())
        })
    }
}

pub fn summary(queue: &Queue) -> String {
    let active = queue.records.iter().filter(|r| r.state.active()).count();
    let pending = queue
        .records
        .iter()
        .filter(|r| r.state == Status::Pending)
        .count();
    let interrupted = queue
        .records
        .iter()
        .filter(|r| r.state == Status::Interrupted)
        .count();
    let failed = queue
        .records
        .iter()
        .filter(|r| matches!(r.state, Status::Failed | Status::CleanupFailed))
        .count();
    format!(
        "Jobs: {active} active · {pending} pending · {failed} failed · {interrupted} interrupted"
    )
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// An identity fingerprint, not a cryptographic integrity or validation claim.
pub fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests;

/// URL userinfo and the entire query/fragment are excluded from durable logs.
fn redact_urls(text: &str) -> String {
    text.split_inclusive(char::is_whitespace)
        .map(|piece| {
            let Some(scheme) = piece.find("://") else {
                return piece.to_string();
            };
            let start = scheme + 3;
            let mut url = piece.to_string();
            let authority_end = url[start..]
                .find(['/', '?', '#', '\"', '\''])
                .map_or(url.trim_end().len(), |end| start + end);
            if let Some(at) = url[start..authority_end].rfind('@') {
                url.replace_range(start..start + at + 1, "[redacted]@");
            }
            if let Some(query) = url.find(['?', '#']) {
                let trailing = url[query..]
                    .find(['\"', '\'', ' ', '\n', '\r'])
                    .map_or(url.len(), |end| query + end);
                url.replace_range(query..trailing, "?[redacted]");
            }
            url
        })
        .collect()
}
