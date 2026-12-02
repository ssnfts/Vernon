//! Conservative capability contracts. Registry metadata is not runtime health.
use std::collections::BTreeMap;
use vernon_graph::{DataKind, NodeTypeInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classification {
    Implemented,
    Partial,
    Planned,
    Unavailable,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryState {
    Unknown,
    Missing,
    Configured,
    ProbeFailed,
    Verified,
}
#[derive(Debug, Clone)]
pub struct Discovery {
    pub state: DiscoveryState,
    pub checked_unix_ms: Option<u64>,
    pub evidence: String,
    pub identity: String,
}
#[derive(Debug, Clone)]
pub struct Capability {
    pub id: String,
    pub classification: Classification,
    pub backend_entry: String,
    pub inputs: Vec<DataKind>,
    pub outputs: Vec<DataKind>,
    pub preconditions: Vec<String>,
    pub side_effects: Vec<String>,
    pub limitations: Vec<String>,
    pub evidence_reference: Option<String>,
    pub integration: Option<String>,
}
impl Capability {
    pub fn from_node(info: &NodeTypeInfo) -> Self {
        let classification = if info.id.is_empty() {
            Classification::Unavailable
        } else if info.whitebox {
            Classification::Planned
        } else if info.external_tool.is_some() {
            Classification::Partial
        } else {
            Classification::Implemented
        };
        let mut preconditions: Vec<_> = info
            .inputs
            .iter()
            .filter(|p| p.required)
            .map(|p| format!("Connect {} ({:?})", p.name, p.kind))
            .collect();
        let mut side_effects = Vec::new();
        if vernon_graph::writes_files(info) {
            side_effects.push(
                "Writes prepared inputs or outputs; inspect destinations and scene trust".into(),
            );
        }
        if info.external_tool.is_some() {
            preconditions.push("Local help/version discovery must succeed; configure the node's runner before execution".into());
            side_effects.push(
                "May start a separate program only through the node's explicit action parameters"
                    .into(),
            );
        }
        let limitations = if info.whitebox {
            vec![
                "Placeholder backend: preparation and navigation only; no executable capability"
                    .into(),
            ]
        } else {
            vec!["Registry implementation is not numerical validation; inspect current reports and documented limits".into()]
        };
        Self {
            id: info.id.clone(),
            classification,
            backend_entry: info.id.clone(),
            inputs: info.inputs.iter().map(|p| p.kind).collect(),
            outputs: info.outputs.iter().map(|p| p.kind).collect(),
            preconditions,
            side_effects,
            limitations,
            evidence_reference: info.spec.clone(),
            integration: info.external_tool.clone(),
        }
    }
    pub fn disabled_reason(&self, discoveries: &BTreeMap<String, Discovery>) -> Option<String> {
        match self.classification {
            Classification::Planned => {
                return Some("Placeholder backend; no executable capability is available".into())
            }
            Classification::Unavailable => {
                return Some("No backend entry is available for this capability".into())
            }
            _ => {}
        }
        if let Some(integration) = &self.integration {
            match discoveries.get(integration) {
                Some(d)
                    if d.state == DiscoveryState::Verified
                        && d.checked_unix_ms.is_some()
                        && !d.evidence.is_empty() => {}
                Some(d) => {
                    return Some(format!(
                        "External integration is unverified: {}",
                        d.evidence
                    ))
                }
                None => {
                    return Some(
                        "External integration has not been checked; run local discovery in Setup"
                            .into(),
                    )
                }
            }
        }
        None
    }
    pub fn summary(&self) -> String {
        format!(
            "{} · {:?}\nBackend: {}\nInputs: {:?}\nOutputs: {:?}\n{}\n{}\n{}\nEvidence: {}",
            self.id,
            self.classification,
            self.backend_entry,
            self.inputs,
            self.outputs,
            self.preconditions.join("; "),
            self.side_effects.join("; "),
            self.limitations.join("; "),
            if self.evidence_reference.is_some() {
                "Clean-room specification recorded"
            } else {
                "No specification reference recorded"
            }
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::build_registry;
    #[test]
    fn placeholder_never_becomes_available_from_a_configured_path() {
        let info = build_registry().get("cfd.mesh_build").unwrap().info();
        let cap = Capability::from_node(&info);
        assert_ne!(cap.classification, Classification::Implemented);
        assert!(cap.disabled_reason(&BTreeMap::new()).is_some());
    }
    #[test]
    fn native_geometry_has_real_backend_and_ports() {
        let info = build_registry().get("geo.box").unwrap().info();
        let cap = Capability::from_node(&info);
        assert_eq!(cap.backend_entry, "geo.box");
        assert_eq!(
            cap.outputs,
            info.outputs.iter().map(|p| p.kind).collect::<Vec<_>>()
        );
        assert!(cap.disabled_reason(&BTreeMap::new()).is_none());
    }
    #[test]
    fn external_tool_requires_actual_probe_not_configuration() {
        let mut info = build_registry().get("geo.box").unwrap().info();
        info.external_tool = Some("test-tool".into());
        let cap = Capability::from_node(&info);
        let mut found = BTreeMap::new();
        for state in [
            DiscoveryState::Unknown,
            DiscoveryState::Missing,
            DiscoveryState::Configured,
            DiscoveryState::ProbeFailed,
        ] {
            found.insert(
                "test-tool".into(),
                Discovery {
                    state,
                    checked_unix_ms: None,
                    evidence: "not verified".into(),
                    identity: "tool".into(),
                },
            );
            assert!(cap.disabled_reason(&found).is_some());
        }
        found.get_mut("test-tool").unwrap().state = DiscoveryState::Verified;
        found.get_mut("test-tool").unwrap().checked_unix_ms = Some(1);
        assert!(cap.disabled_reason(&found).is_none());
    }
}
