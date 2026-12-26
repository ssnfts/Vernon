//! Agent presentation support. Execution permissions live in the tool host.
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
const TOOLS: &[&str] = &[
    "list_nodes",
    "describe_node",
    "get_graph",
    "add_node",
    "set_param",
    "connect",
    "disconnect",
    "delete_node",
    "move_node",
    "rename_node",
    "cook",
    "read_report",
    "get_metric",
    "list_gates",
    "measure_geometry",
    "undo",
    "redo",
    "begin_group",
    "end_group",
    "load_graph",
    "save_graph",
];
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    records: Vec<Record>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    kind: Kind,
    tool: Option<String>,
    ok: bool,
    epoch_seconds: u64,
}
#[derive(Serialize, Deserialize)]
enum Kind {
    User,
    Assistant,
    Tool,
    Status,
}
impl History {
    pub fn record(&mut self, kind: &str, body: &str, ok: bool) {
        let kind = match kind {
            "user" => Kind::User,
            "assistant" => Kind::Assistant,
            "tool" => Kind::Tool,
            _ => Kind::Status,
        };
        let tool = if matches!(kind, Kind::Tool) && TOOLS.contains(&body) {
            Some(body.to_string())
        } else {
            None
        };
        self.records.push(Record {
            kind,
            tool,
            ok,
            epoch_seconds: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        });
        if self.records.len() > 200 {
            self.records.drain(..self.records.len() - 200);
        }
    }
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = history_path(root)?;
        if !path.exists() {
            return Ok(Self::default());
        }
        if std::fs::metadata(&path)
            .map_err(|_| "History unavailable")?
            .len()
            > 65_536
        {
            return Err("History exceeds storage budget".into());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|_| "History unavailable")?
            .take(65_537)
            .read_to_end(&mut bytes)
            .map_err(|_| "History unavailable")?;
        if bytes.len() > 65_536 {
            return Err("History exceeds storage budget".into());
        }
        let mut history: Self =
            serde_json::from_slice(&bytes).map_err(|_| "History format unavailable")?;
        history.records.retain(|r| match r.tool.as_deref() { Some(tool) => TOOLS.contains(&tool), None => true });
        if history.records.len() > 200 {
            history.records.drain(..history.records.len() - 200);
        }
        Ok(history)
    }
    pub fn save(&self, root: &Path, protected: &[PathBuf]) -> Result<(), String> {
        let path = history_path(root)?;
        let directory = path.parent().ok_or("History directory unavailable")?;
        std::fs::create_dir_all(directory).map_err(|_| "History directory unavailable")?;
        let bytes = serde_json::to_vec(self).map_err(|_| "History serialization failed")?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = directory.join(format!("history-{}-{nonce}.tmp", std::process::id()));
        reject_links(&temporary)?;
        reject_source_alias(&path, protected)?;
        reject_source_alias(&temporary, protected)?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|_| "History temporary file unavailable")?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "History write failed")?;
        drop(file);
        std::fs::rename(&temporary, &path).map_err(|_| "History promotion failed".to_string())
    }
    pub fn summaries(&self) -> Vec<String> {
        self.records
            .iter()
            .map(|r| match &r.kind {
                Kind::User => "Earlier user message (text kept only in memory)".into(),
                Kind::Assistant => "Earlier assistant reply (text kept only in memory)".into(),
                Kind::Tool => format!(
                    "Earlier tool: {} — {}",
                    r.tool.as_deref().unwrap_or("unrecorded"),
                    if r.ok { "ok" } else { "error" }
                ),
                Kind::Status => "Earlier session status (details kept only in memory)".into(),
            })
            .collect()
    }
}
fn reject_source_alias(output: &Path, sources: &[PathBuf]) -> Result<(), String> {
    let normalized = |p: &Path| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    let existing = output.canonicalize().ok();
    for source in sources {
        if normalized(output) == normalized(source)
            || existing
                .as_ref()
                .is_some_and(|path| source.canonicalize().ok().as_ref() == Some(path))
        {
            return Err("History refuses imported-source aliases".into());
        }
        if let (Ok(a), Ok(b)) = (std::fs::metadata(output), std::fs::metadata(source)) {
            if a.len() == b.len() && a.len() <= 65_536 && a.is_file() && b.is_file() {
                let read = |p: &Path| -> Result<Vec<u8>, String> {
                    let mut bytes = Vec::new();
                    std::fs::File::open(p)
                        .map_err(|_| "History alias check failed")?
                        .take(65_537)
                        .read_to_end(&mut bytes)
                        .map_err(|_| "History alias check failed")?;
                    Ok(bytes)
                };
                if read(output)? == read(source)? {
                    return Err("History refuses a possible imported-source alias".into());
                }
            }
        }
    }
    Ok(())
}
fn reject_links(path: &Path) -> Result<(), String> {
    for ancestor in path.ancestors().filter(|p| p.exists()) {
        let meta = std::fs::symlink_metadata(ancestor).map_err(|_| "History path unavailable")?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err("History refuses linked directories".into());
            }
        }
        if meta.file_type().is_symlink() {
            return Err("History refuses linked directories".into());
        }
    }
    Ok(())
}
fn history_path(root: &Path) -> Result<PathBuf, String> {
    let path = root.join(".agent-activity").join("history-v1.json");
    reject_links(&path)?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    #[test]
    fn saved_history_contains_no_untrusted_text() {
        let mut history = super::History::default();
        history.record(
            "user",
            "api_key=secret http://user:secret@host C:/private/scan.stl",
            false,
        );
        history.record("tool", "set_param", true);
        let json = serde_json::to_string(&history).unwrap();
        for forbidden in ["secret", "http://", "C:/", "api_key"] {
            assert!(!json.contains(forbidden));
        }
        assert!(json.contains("set_param"));
    }
}
