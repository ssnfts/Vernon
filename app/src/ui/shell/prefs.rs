//! The `workspace = aerospace | legacy` setting. It lives in
//! `workspace.json` in the config directory (`{"workspace": "legacy"}`), and
//! the `VERNON_WORKSPACE` environment variable overrides it for one run. A
//! missing or unreadable file means the default (aerospace); a bad value is
//! reported and ignored. Only the layout is stored: never document data,
//! keys or permissions. The file is shared with the other user preferences
//! (UI scale, tool paths, ...): saving replaces only the `workspace` field and
//! keeps every other field as it was.

use std::path::{Path, PathBuf};

use super::Workspace;

pub const FILE_NAME: &str = "workspace.json";
pub const ENV_VAR: &str = "VERNON_WORKSPACE";

impl Workspace {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "aerospace" | "new" => Some(Self::Aerospace),
            "legacy" | "classic" => Some(Self::Legacy),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Aerospace => "aerospace",
            Self::Legacy => "legacy",
        }
    }
}

/// The setting from a `workspace.json` text: the value, or a warning.
pub fn from_json(text: &str) -> Result<Workspace, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{FILE_NAME} ignored: {e}"))?;
    let s = v
        .get("workspace")
        .and_then(|w| w.as_str())
        .ok_or_else(|| format!("{FILE_NAME} ignored: expected {{\"workspace\": \"aerospace\" or \"legacy\"}}"))?;
    Workspace::parse(s).ok_or_else(|| format!("{FILE_NAME}: unknown workspace '{s}' (aerospace or legacy)"))
}

pub fn to_json(w: Workspace) -> String {
    format!("{{\n  \"workspace\": \"{}\"\n}}\n", w.name())
}

fn path() -> Option<PathBuf> {
    crate::hotkeys::config_dir().map(|d| d.join(FILE_NAME))
}

/// Read the setting from `file` with an optional override; returns the
/// workspace and any warnings.
pub fn resolve(file: Option<&Path>, env: Option<&str>) -> (Workspace, Vec<String>) {
    let mut warnings = Vec::new();
    let mut w = Workspace::default();
    if let Some(p) = file {
        match std::fs::read_to_string(p) {
            Ok(text) => match from_json(&text) {
                Ok(v) => w = v,
                Err(e) => warnings.push(e),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warnings.push(format!("{FILE_NAME} ignored: cannot read {}: {e}", p.display())),
        }
    }
    if let Some(v) = env.filter(|v| !v.trim().is_empty()) {
        match Workspace::parse(v) {
            Some(v) => w = v,
            None => warnings.push(format!("{ENV_VAR}={v} ignored (aerospace or legacy)")),
        }
    }
    (w, warnings)
}

/// The setting for this run.
pub fn load() -> (Workspace, Vec<String>) {
    let env = std::env::var(ENV_VAR).ok();
    resolve(path().as_deref(), env.as_deref())
}

/// Remember the choice for the next start.
pub fn save(w: Workspace) -> Result<PathBuf, String> {
    let p = path().ok_or("no config directory to save the workspace setting in")?;
    save_to(&p, w)?;
    Ok(p)
}

/// `existing` with its `workspace` field set to `w`; other fields are kept.
/// A missing, unreadable or non-object file starts from scratch.
pub fn merge_json(existing: Option<&str>, w: Workspace) -> String {
    let mut v = existing
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    v["workspace"] = serde_json::Value::from(w.name());
    serde_json::to_string_pretty(&v).map(|t| t + "
").unwrap_or_else(|_| to_json(w))
}

fn save_to(p: &Path, w: Workspace) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    let existing = std::fs::read_to_string(p).ok();
    std::fs::write(p, merge_json(existing.as_deref(), w)).map_err(|e| format!("cannot write {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_round_trip_and_default() {
        assert_eq!(Workspace::default(), Workspace::Aerospace);
        for w in [Workspace::Aerospace, Workspace::Legacy] {
            assert_eq!(from_json(&to_json(w)), Ok(w));
            assert_eq!(Workspace::parse(w.name()), Some(w));
        }
        assert_eq!(Workspace::parse(" Classic "), Some(Workspace::Legacy));
        assert!(from_json("{\"workspace\": \"max\"}").unwrap_err().contains("unknown workspace 'max'"));
        assert!(from_json("[]").is_err());
        assert!(from_json("not json").is_err());
    }

    #[test]
    fn saving_keeps_the_other_preferences() {
        let merged = merge_json(Some(r#"{"ui_scale": 1.25, "workspace": "aerospace", "tools": {"a": "b"}}"#), Workspace::Legacy);
        let v: serde_json::Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(v["workspace"], "legacy");
        assert_eq!(v["ui_scale"], 1.25);
        assert_eq!(v["tools"]["a"], "b");
        assert_eq!(from_json(&merge_json(Some("not json"), Workspace::Legacy)), Ok(Workspace::Legacy));
        assert_eq!(from_json(&merge_json(None, Workspace::Aerospace)), Ok(Workspace::Aerospace));
    }

    #[test]
    fn file_then_environment_with_warnings() {
        let dir = std::env::temp_dir().join(format!("vernon_ws_{}", std::process::id()));
        let p = dir.join(FILE_NAME);
        assert_eq!(resolve(Some(&p), None), (Workspace::Aerospace, vec![]), "missing file is the default, silently");
        save_to(&p, Workspace::Legacy).unwrap();
        assert_eq!(resolve(Some(&p), None).0, Workspace::Legacy);
        assert_eq!(resolve(Some(&p), Some("aerospace")).0, Workspace::Aerospace, "the variable wins");
        let (w, warn) = resolve(Some(&p), Some("bogus"));
        assert_eq!(w, Workspace::Legacy);
        assert_eq!(warn.len(), 1);
        std::fs::write(&p, "{").unwrap();
        let (w, warn) = resolve(Some(&p), None);
        assert_eq!((w, warn.len()), (Workspace::Aerospace, 1));
        assert_eq!(resolve(Some(&dir), None).1.len(), 1, "a directory cannot be read");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
