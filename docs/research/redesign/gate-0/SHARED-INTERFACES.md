# Gate 0 ownership and preservation contracts

Status: audit and proposed migration contracts, 2026-11-30. No application implementation authorized by this document alone. The user's design brief governs the target experience. Existing numeric acceptance contracts remain unchanged.

## Coordination

Director owns this file, `README.md`, `MIGRATION.md`, manifests and executed baseline evidence in this directory. Twelve independently dispatched specialists own the numbered reports below. Specialists may read shared source; they may write only their report during Gate 0. No source changes, shared manifests, dependency changes, commits, installs or external model calls by specialists. At most two specialists run concurrently, in accordance with the repository handoff. A completed audit does not imply permission to implement the next gate.

| Specialist | Gate 0 report | Proposed implementation ownership after design review |
|---|---|---|
| 1 Existing product/repository | `01-product-audit.md` | Inventory and preservation checklist; no product source |
| 2 UX architecture/journeys | `02-ux-architecture.md` | Navigation/workflow specification; no shared state edits |
| 3 Visual identity/tokens | `03-design-tokens.md` | `app/src/theme.rs`, new token/font assets with licence notices |
| 4 Reusable components | `04-components.md` | New `app/src/ui/components/` module only |
| 5 Application shell/navigation | `05-shell-navigation.md` | `app/src/ui/mod.rs`, new shell module and navigation adapter |
| 6 3D viewport/interactions | `06-viewport.md` | `app/src/viewport/`, `app/src/ui/viewports.rs`; renderer only by explicit coordinated handoff |
| 7 AI interaction modes | `07-ai-interfaces.md` | `app/src/ui/agent_chat.rs`, new AI presentation modules |
| 8 Guided wizard/orchestration | `08-guided-workflow.md` | New workflow state/view module; use document commands |
| 9 Backend/DCC integration | `09-backend-integration.md` | New capability/integration adapter; existing engine changes separately scoped |
| 10 Queues/diagnostics/recovery | `10-processing-recovery.md` | New operation model/view; integration into `state.rs` through designated owner |
| 11 Tests/accessibility/usability | `11-quality-baselines.md` | Test harnesses/fixtures; no feature source edits |
| 12 Independent architecture/release | `12-independent-review.md` | Read-only review, release evidence and stop conditions |

These are responsibility boundaries, not permission for concurrent writes to a crate. Handoff forbids concurrent work in one crate: serialize app implementation even when presentation modules are disjoint. A source file has exactly one active owner. Director integrates module declarations, Cargo manifests, `state.rs`, persistence and shared schemas, or explicitly transfers that ownership. Announce a transfer before editing. Never reset, checkout over, or discard another writer's changes. Do not touch unrelated `.codex/` data or other worktrees.

## Existing interfaces to preserve

- `NodeOp::info()` and `cook()`, registry IDs/ports/parameter semantics and one `Data` per declared output; no relabeling a placeholder as executable.
- `.vrn` graph serialization and additive UI metadata, original units (mm, Z up), input-file resolution and source data. No destructive scene migration or changes to shipped fixtures for visual convenience.
- `AppState` remains the owner of graph edits, dirty state, undo/redo, selection, background cook results and trust. New views call a document-command adapter; they do not mutate engine data directly.
- `ViewportBackend`, `RenderMesh` and the existing GPU/painter fallback remain usable. Chrome must not add a second render loop, continuous decorative repaint, geometry re-upload, or hit target that intercepts viewport input unintentionally.
- `Report`, metric aliases and `report_state_expecting` remain the authority for validation. Expected failures, warnings, stale results and unvalidated predictions stay distinct from passes.
- Existing `AgentEvent` and cook progress are observations, not estimates of completion. Unavailable totals use indeterminate progress. Timeouts, cancellation requests and confirmed termination are separate states.

## Proposed adapter contracts (not implemented)

1. **Capability descriptor:** stable ID, classification (`implemented`, `partial`, `planned`, `unavailable`), backend entry point, supported inputs/outputs, preconditions, side effects, limitations and evidence reference. Integration discovery records `unknown`, `missing`, `configured`, `probe_failed` or `verified` plus timestamp and probe evidence. A configured path alone never means healthy.
2. **Document command:** input document revision, selected asset/node IDs, typed arguments, undo grouping and result revision. Retain existing methods first; introduce a dispatcher only when two views need the same command. No direct graph replacement by a stale AI proposal.
3. **Operation plan:** immutable plan ID/digest, base scene revision, affected assets, ordered node edits, explicit parameters, execution backend, read/write paths, network destinations, tool allowlist, time/resource budget and validation requirements. A changed plan or unrelated document revision invalidates approval. The plan's own ordered commands advance an expected revision lineage: each step checks its predecessor, records its resulting revision and preserves the immutable scope. An unexpected edit, changed dependency or conflict stops the remaining steps for review. A private-graph proposal still checks the unchanged live base before Apply.
4. **Authorization:** mode (`conversation`, `copilot`, `bounded_agent`), permitted tools, asset/path scope, external execution scope, network scope and budget. Validate at dispatch and at each consequential call, including implicit cook/read-report paths. Conversation has no mutation or execution tools. UI approval alone is insufficient without enforcement in the host.
5. **Operation observation:** run ID, document revision, node/asset ID, event sequence, event timestamp, phase, actual progress counters if supplied, log reference, outcome and output provenance. No invented percent, ETA, confidence or geometry score. Stale revisions must not overwrite the document.
6. **Output record:** source identity, operation/parameter identity, immutable versioned work directory, actual output paths, validation reports and promotable status. Existing in-memory undo is not disk rollback. Copy-on-write output and atomic promotion need explicit implementation before claiming recoverable side effects.

## Cross-cutting acceptance

Every actionable control resolves to a verified capability and the same permission path. Unavailable requested domains have an explanatory state and supported alternative where one exists; no enabled mock actions. Wizard completion is derived from evidence and freshness, not the step selected. Preserve expert graph access and existing shortcuts. Keyboard focus, readable text, visible focus indicators, reduced motion, error recovery and absence of color-only meaning apply to every new component.

Ordinary user-initiated reversible graph edits, selection, navigation and inspection remain immediate and undoable; they do not require a new confirmation per click. AI-proposed graph promotion and filesystem/process/network effects require the appropriate reviewed scope. Existing explicit user commands can supply that scope when parameters and destinations are concrete; the workflow must not ask repeatedly within an unchanged authorization. Automatic cooking must not convert an innocent edit or read into unapproved side effects. Before Gate 3 enforcement, new Gate 2 controls are presentation/navigation adapters only and must not expand execution scope or expose new AI modes as usable.

Node-generated products stay under `ctx.work_dir`. Delivery to a user-chosen external destination is a separate explicit app/export operation. Reject imported-source aliases/collisions by default; explicit replacement of an existing derived delivery artifact must not relax protection of imported originals. A broader source-editing policy would need its own agreed design and byte-preserving recovery.

No new dependency, font, external program, telemetry, DCC connection or remote service is approved by this audit. Use permissive dependencies, check licence provenance, preserve clean-room restrictions and keep secrets out of persistence and logs.
