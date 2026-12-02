use super::*;

fn root(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "vernon-ops-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

#[test]
fn restart_interrupts_pending_and_running_without_replaying() {
    let dir = root("restart");
    let mut q = Queue::open(&dir).unwrap();
    let first = q
        .enqueue(4, "scene:4".into(), vec![], vec![2], None, false)
        .unwrap();
    q.start(&first).unwrap();
    let pending = q
        .enqueue(4, "scene:4".into(), vec![], vec![2], None, false)
        .unwrap();
    drop(q);
    let reopened = Queue::open(&dir).unwrap();
    assert!(reopened
        .records
        .iter()
        .all(|r| r.state == Status::Interrupted));
    assert!(reopened.next_pending().is_none());
    assert_eq!(reopened.records[0].run_id, first);
    assert_eq!(reopened.records[1].run_id, pending);
    assert!(reopened.records[0]
        .events
        .windows(2)
        .all(|w| w[0].sequence < w[1].sequence));
    drop(reopened);
    assert!(Queue::open(&dir)
        .unwrap()
        .records
        .iter()
        .all(|r| r.state == Status::Interrupted));
}

#[test]
fn cancellation_requires_join_observation_and_preserves_diagnostics() {
    let dir = root("cancel");
    let mut q = Queue::open(&dir).unwrap();
    let id = q
        .enqueue(8, "scene:8".into(), vec![], vec![3], None, true)
        .unwrap();
    q.start(&id).unwrap();
    q.request_cancel(&id, "user requested cancellation")
        .unwrap();
    assert_eq!(q.get(&id).unwrap().state, Status::CancellationRequested);
    q.stopping(&id).unwrap();
    assert_eq!(q.get(&id).unwrap().state, Status::Stopping);
    q.finish(
        &id,
        Status::Cancelled,
        "worker joined; external cleanup unverified",
        vec![],
        false,
    )
    .unwrap();
    assert_eq!(q.get(&id).unwrap().state, Status::Cancelled);
    assert!(!q.get(&id).unwrap().output.promotable);
    assert!(std::fs::read_to_string(q.get(&id).unwrap().log_path())
        .unwrap()
        .contains("cleanup unverified"));
    assert!(
        q.start(&id).is_err(),
        "terminal attempts cannot be restarted in place"
    );
}

#[test]
fn pending_cancellation_never_starts_a_worker() {
    let dir = root("pending");
    let mut q = Queue::open(&dir).unwrap();
    let id = q
        .enqueue(1, "scene:1".into(), vec![], vec![], None, false)
        .unwrap();
    q.request_cancel(&id, "cancel before start").unwrap();
    assert_eq!(q.get(&id).unwrap().state, Status::Cancelled);
    assert!(q.next_pending().is_none());
}

#[test]
fn observations_have_actual_counters_and_node_identity() {
    let dir = root("observe");
    let mut q = Queue::open(&dir).unwrap();
    let id = q
        .enqueue(3, "scene:3".into(), vec![], vec![7], None, false)
        .unwrap();
    q.start(&id).unwrap();
    q.observe(&id, 7, 1).unwrap();
    let last = q.get(&id).unwrap().events.last().unwrap();
    assert_eq!(last.node_id, Some(7));
    assert_eq!(last.entered_nodes, Some(1));
    assert_eq!(last.document_revision, 3);
    assert_eq!(last.run_id, id);
    assert!(last.timestamp_ms > 0);
}

#[test]
fn corrupt_manifest_is_preserved_and_never_overwritten() {
    let dir = root("corrupt");
    std::fs::create_dir_all(dir.join("operations")).unwrap();
    let manifest = dir.join("operations/queue.json");
    std::fs::write(&manifest, "incomplete").unwrap();
    assert!(Queue::open(&dir).is_err());
    assert_eq!(std::fs::read_to_string(manifest).unwrap(), "incomplete");
}

#[test]
fn source_guard_covers_lexical_paths_and_hardlinks() {
    let dir = root("alias");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("source.obj");
    std::fs::write(&source, "original").unwrap();
    assert!(reject_source_alias(&dir.join("./source.obj"), std::slice::from_ref(&source)).is_err());
    let alias = dir.join("hardlink.obj");
    std::fs::hard_link(&source, &alias).unwrap();
    assert!(reject_source_alias(&alias, std::slice::from_ref(&source)).is_err());
    assert!(reject_source_alias(&dir.join("new.obj"), std::slice::from_ref(&source)).is_ok());
    assert!(reject_source_alias(&dir.join("nested/out.obj"), std::slice::from_ref(&dir)).is_err());
    assert_eq!(std::fs::read_to_string(source).unwrap(), "original");
}

#[test]
fn second_process_cannot_reconcile_an_active_queue() {
    let dir = root("lock");
    let queue = Queue::open(&dir).unwrap();
    assert!(Queue::open(&dir).is_err());
    drop(queue);
    assert!(Queue::open(&dir).is_ok());
}

#[test]
fn queue_and_logs_never_persist_credentials_or_url_queries() {
    let dir = root("redact");
    let mut queue = Queue::open(&dir).unwrap();
    queue.set_secrets(vec!["sensitive-value".into()]);
    let id = queue
        .enqueue(1, "identity".into(), vec![], vec![], None, false)
        .unwrap();
    queue.start(&id).unwrap();
    queue
        .finish(
            &id,
            Status::Failed,
            "sensitive-value https://name:password@example.test/fail?token=hidden#fragment",
            vec![],
            false,
        )
        .unwrap();
    let json = fs::read_to_string(dir.join("operations/queue.json")).unwrap();
    let log = fs::read_to_string(queue.get(&id).unwrap().log_path()).unwrap();
    for text in [&json, &log] {
        for secret in ["sensitive-value", "password", "hidden", "fragment"] {
            assert!(
                !text.contains(secret),
                "credential leaked into durable diagnostic"
            );
        }
        assert!(text.contains("redacted"));
    }
}

#[test]
fn nonfinite_reports_cannot_corrupt_the_recoverable_manifest() {
    let dir = root("nonfinite");
    let mut queue = Queue::open(&dir).unwrap();
    let id = queue
        .enqueue(1, "identity".into(), vec![], vec![1], None, false)
        .unwrap();
    queue.start(&id).unwrap();
    let mut report = vernon_core::Report::new("Invalid numeric observation");
    report.metric("value", vernon_core::Metric::new(f64::INFINITY, "mm"));
    queue.attach_reports(&id, vec![(1, report)]).unwrap();
    queue
        .finish(&id, Status::Failed, "invalid report", vec![], false)
        .unwrap();
    drop(queue);
    let reopened = Queue::open(&dir).unwrap();
    assert!(reopened.get(&id).unwrap().output.reports.is_empty());
    assert!(reopened
        .get(&id)
        .unwrap()
        .events
        .iter()
        .any(|event| event.outcome.contains("non-finite")));
}

#[test]
fn oversized_journal_is_bounded_and_preserved() {
    let dir = root("oversized");
    std::fs::create_dir_all(dir.join("operations")).unwrap();
    let journal = dir.join("operations/queue.json");
    let file = std::fs::File::create(&journal).unwrap();
    file.set_len((JOURNAL_LIMIT + 1) as u64).unwrap();
    drop(file);
    assert!(Queue::open(&dir).unwrap_err().contains("32 MiB"));
    assert_eq!(
        std::fs::metadata(&journal).unwrap().len(),
        (JOURNAL_LIMIT + 1) as u64
    );
}

#[test]
fn imported_source_hardlinked_to_journal_is_never_opened_for_writes() {
    let dir = root("journal-link");
    std::fs::create_dir_all(dir.join("operations")).unwrap();
    let source = dir.join("original.json");
    let original = br#"{"schema_version":1,"records":[],"recovery_required":false}"#;
    std::fs::write(&source, original).unwrap();
    std::fs::hard_link(&source, dir.join("operations/queue.json")).unwrap();
    assert!(Queue::open_protected(&dir, vec![source.clone()]).is_err());
    assert_eq!(std::fs::read(source).unwrap(), original);
    assert!(!dir.join("operations/queue.lock").exists());
}
