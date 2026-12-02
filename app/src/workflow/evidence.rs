//! Evidence rules shared by wizard views. Navigation never completes a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Define,
    Prepare,
    Process,
    Review,
    Deliver,
}
impl Step {
    pub const ALL: [Self; 5] = [
        Self::Define,
        Self::Prepare,
        Self::Process,
        Self::Review,
        Self::Deliver,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Define => "Define",
            Self::Prepare => "Prepare",
            Self::Process => "Process",
            Self::Review => "Review",
            Self::Deliver => "Deliver",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Missing,
    Stale,
    Failed,
    NeedsReview,
    Complete,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Missing => "· No evidence",
            Self::Stale => "↻ Stale",
            Self::Failed => "✖ Failed",
            Self::NeedsReview => "! Needs review",
            Self::Complete => "✔ Complete",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Missing,
    NoLimits,
    Pass,
    ExpectedFailure,
    Estimate,
    Placeholder,
    Warning,
    Fail,
    Error,
}
/// Missing report nodes must not disappear into a passing rollup.
pub fn report_status(fresh: bool, verdicts: &[Verdict]) -> Status {
    if !fresh {
        return Status::Stale;
    }
    if verdicts.is_empty() {
        return Status::Missing;
    }
    if verdicts
        .iter()
        .any(|v| matches!(v, Verdict::Fail | Verdict::Error))
    {
        return Status::Failed;
    }
    if verdicts.contains(&Verdict::Missing) {
        return Status::Missing;
    }
    if verdicts.iter().any(|v| *v != Verdict::Pass) {
        return Status::NeedsReview;
    }
    Status::Complete
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_does_not_count_as_completion() {
        assert_eq!(report_status(true, &[]), Status::Missing);
    }
    #[test]
    fn one_missing_required_report_prevents_completion() {
        assert_eq!(
            report_status(true, &[Verdict::Pass, Verdict::Missing]),
            Status::Missing
        );
    }
    #[test]
    fn changed_inputs_invalidate_all_verdicts() {
        assert_eq!(report_status(false, &[Verdict::Pass]), Status::Stale);
    }
    #[test]
    fn warnings_expected_failures_and_unlimited_reports_stay_distinct_from_pass() {
        for verdict in [
            Verdict::NoLimits,
            Verdict::Warning,
            Verdict::ExpectedFailure,
        ] {
            assert_eq!(report_status(true, &[verdict]), Status::NeedsReview);
        }
    }
    #[test]
    fn errors_and_failed_limits_block() {
        for verdict in [Verdict::Fail, Verdict::Error] {
            assert_eq!(
                report_status(true, &[Verdict::Pass, verdict]),
                Status::Failed
            );
        }
    }
    #[test]
    fn current_passes_complete() {
        assert_eq!(
            report_status(true, &[Verdict::Pass, Verdict::Pass]),
            Status::Complete
        );
    }
}
