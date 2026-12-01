//! Guided presentation state; all graph edits remain AppState commands.
pub mod evidence;
pub mod probes;
use super::capabilities::Discovery;
use super::onboarding::Onboarding;
use super::settings::SettingsState;
use crate::gate::{report_state_expecting, GateState};
use crate::state::AppState;
pub use evidence::{Status, Step, Verdict};
use std::collections::BTreeMap;
use std::path::PathBuf;
use vernon_core::Severity;
use vernon_graph::{NodeId, Stage};

#[derive(Default)]
pub struct GuidedState {
    pub step: Step,
    pub page_open: bool,
    pub objective: String,
    pub units_confirmed: bool,
    pub definition_revision: Option<u64>,
    pub settings: SettingsState,
    pub onboarding: Onboarding,
    pub discoveries: BTreeMap<String, Discovery>,
    pub pending_scene: Option<SceneRequest>,
    pub delivery: Option<DeliveryEvidence>,
}
#[derive(Debug, Clone)]
pub struct SceneRequest {
    pub path: PathBuf,
    pub template: bool,
}
#[derive(Debug, Clone)]
pub struct DeliveryEvidence {
    pub revision: u64,
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: std::time::SystemTime,
}
/// Integration seam: replace with D's document_revision() after merging.
pub fn document_revision(st: &AppState) -> u64 {
    st.edit_count()
}

pub fn verdict(st: &AppState, node: NodeId) -> Verdict {
    if st.error_of(node).is_some() {
        return Verdict::Error;
    }
    let Some(report) = st.report(node) else {
        return Verdict::Missing;
    };
    for (flag, verdict) in [
        ("placeholder", Verdict::Placeholder),
        ("estimate_only", Verdict::Estimate),
    ] {
        if report.metrics.get(flag).is_some_and(|m| m.value != 0.0) {
            return verdict;
        }
    }
    let expected = st.graph.nodes.get(&node).map(|n| &n.expect_fail);
    let state = report_state_expecting(&report, |name| {
        expected.is_some_and(|e| e.contains_key(name))
    });
    if state == GateState::Fail {
        return Verdict::Fail;
    }
    if report.metrics.iter().any(|(name, m)| {
        m.passes() == Some(false) && expected.is_some_and(|e| e.contains_key(name))
    }) {
        return Verdict::ExpectedFailure;
    }
    if report
        .notes
        .iter()
        .any(|(severity, _)| *severity == Severity::Warning)
    {
        return Verdict::Warning;
    }
    if state == GateState::Pass {
        Verdict::Pass
    } else {
        Verdict::NoLimits
    }
}

pub fn is_prepare(stage: Stage) -> bool {
    matches!(stage, Stage::Capture | Stage::Clean)
}
pub fn report_nodes(st: &AppState, step: Step) -> Vec<NodeId> {
    st.graph
        .nodes
        .keys()
        .copied()
        .filter(|node| {
            st.info(*node).is_some_and(|info| {
                info.outputs
                    .iter()
                    .any(|port| port.kind == vernon_graph::DataKind::Report)
                    && match step {
                        Step::Prepare => is_prepare(info.stage),
                        Step::Process => !is_prepare(info.stage) && info.stage != Stage::Geometry,
                        Step::Review => true,
                        _ => false,
                    }
            })
        })
        .collect()
}

pub fn status(st: &AppState, guided: &GuidedState, step: Step) -> Status {
    let fresh = st.cooked() && st.cook_status().is_none();
    match step {
        Step::Define => {
            if guided.objective.trim().is_empty()
                || !guided.units_confirmed
                || st.graph.nodes.is_empty()
            {
                Status::Missing
            } else if guided.definition_revision != Some(document_revision(st)) {
                Status::Stale
            } else {
                Status::Complete
            }
        }
        Step::Deliver => {
            let Some(record) = &guided.delivery else {
                return Status::Missing;
            };
            if !fresh || record.revision != document_revision(st) {
                return Status::Stale;
            }
            if status(st, guided, Step::Review) != Status::Complete {
                return Status::NeedsReview;
            }
            match std::fs::metadata(&record.path) {
                Ok(meta)
                    if meta.is_file()
                        && meta.len() == record.bytes
                        && meta.modified().ok() == Some(record.modified) =>
                {
                    Status::Complete
                }
                _ => Status::Stale,
            }
        }
        _ => evidence::report_status(
            fresh,
            &report_nodes(st, step)
                .into_iter()
                .map(|n| verdict(st, n))
                .collect::<Vec<_>>(),
        ),
    }
}

/// Called only by a successful explicit export command, after its source-protection checks.
/// This records observed output metadata; it never writes or promotes a file.
#[allow(dead_code)] // C wires this observation adapter after package integration.
pub fn record_delivery(
    st: &AppState,
    guided: &mut GuidedState,
    path: &std::path::Path,
) -> Result<(), String> {
    if !st.cooked() {
        return Err("Results changed; cook and review the scene before recording delivery".into());
    }
    let path = std::fs::canonicalize(path).map_err(|_| "Export output does not exist")?;
    let meta = std::fs::metadata(&path).map_err(|_| "Export output cannot be inspected")?;
    if !meta.is_file() || meta.len() == 0 {
        return Err("Export output is empty or is not a regular file".into());
    }
    guided.delivery = Some(DeliveryEvidence {
        revision: document_revision(st),
        path,
        bytes: meta.len(),
        modified: meta
            .modified()
            .map_err(|_| "Export modification time is unavailable")?,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::build_registry;
    #[test]
    fn navigation_and_scene_edits_do_not_supply_definition_evidence() {
        let mut st = AppState::new(build_registry());
        let mut guided = GuidedState {
            objective: "Check fit".into(),
            units_confirmed: true,
            ..Default::default()
        };
        guided.step = Step::Deliver;
        assert_eq!(status(&st, &guided, Step::Define), Status::Missing);
        st.create("geo.box").unwrap();
        guided.definition_revision = Some(document_revision(&st));
        assert_eq!(status(&st, &guided, Step::Define), Status::Complete);
        st.create("geo.box").unwrap();
        assert_eq!(status(&st, &guided, Step::Define), Status::Stale);
        assert_eq!(status(&st, &guided, Step::Deliver), Status::Missing);
    }
    #[test]
    fn failed_report_and_stale_results_never_complete_review() {
        let mut st = AppState::new(build_registry());
        st.create("geo.box").unwrap();
        st.create("print.build_fit").unwrap();
        st.cook_all();
        assert_eq!(
            status(&st, &GuidedState::default(), Step::Review),
            Status::Complete
        );
        st.create("geo.box").unwrap();
        assert_eq!(
            status(&st, &GuidedState::default(), Step::Review),
            Status::Stale
        );
    }
    #[test]
    fn estimate_and_placeholder_evidence_are_explicit_even_when_expected() {
        use std::sync::Arc;
        use vernon_core::{Metric, Report};
        use vernon_graph::Data;
        let mut st = AppState::new(build_registry());
        let node = st.create("print.build_fit").unwrap();
        for (flag, expected) in [
            ("estimate_only", Verdict::Estimate),
            ("placeholder", Verdict::Placeholder),
        ] {
            let mut report = Report::new("flagged report");
            report.metric(flag, Metric::new(1.0, "flag").with_limit(0.0, true));
            st.graph
                .nodes
                .get_mut(&node)
                .unwrap()
                .expect_fail
                .insert(flag.into(), "fixture".into());
            st.results.insert(
                node,
                crate::state::NodeResult::Ok(vec![Data::Report(Arc::new(report))]),
            );
            assert_eq!(verdict(&st, node), expected);
        }
    }
    #[test]
    fn recorded_delivery_requires_nonempty_output_and_current_review() {
        let mut st = AppState::new(build_registry());
        st.create("geo.box").unwrap();
        st.create("print.build_fit").unwrap();
        st.cook_all();
        let path = std::env::temp_dir().join(format!("vernon-delivery-{}.out", std::process::id()));
        std::fs::write(&path, []).unwrap();
        let mut guided = GuidedState::default();
        assert!(record_delivery(&st, &mut guided, &path).is_err());
        std::fs::write(&path, b"export fixture").unwrap();
        record_delivery(&st, &mut guided, &path).unwrap();
        assert_eq!(status(&st, &guided, Step::Deliver), Status::Complete);
        std::fs::write(&path, b"changed export fixture size").unwrap();
        assert_eq!(status(&st, &guided, Step::Deliver), Status::Stale);
        st.create("geo.box").unwrap();
        assert!(record_delivery(&st, &mut guided, &path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
