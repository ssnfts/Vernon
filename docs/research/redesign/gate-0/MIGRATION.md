# Aerospace workspace migration proposal

Prepared for design review, 2026-11-30. This is a migration plan from the audited native application, not an implementation or release claim. See `README.md` for Gate 0 evidence and `SHARED-INTERFACES.md` for ownership and adapter contracts.

## Architecture decision

Recommended: incrementally evolve the existing Rust/egui application. Preserve `AppState`, graph serialization, registry, all ten computational stages, reports, background cooks, agent tool host and `ViewportBackend`. Add a small presentation layer for capability availability, workflow evidence and operation authorization before connecting new high-level actions. Retain expert graph and quad-view access throughout migration.

Alternatives considered:

| Approach | Benefit | Cost / decision |
|---|---|---|
| Native incremental presentation migration | Reuses the current renderer, tests, state, file formats and processing lifecycle; limits data migration | Recommended. Existing large UI/state modules need bounded extraction and explicit command seams. |
| Parallel native shell behind an opt-in workspace setting | Side-by-side task and visual comparison; easy rollback while the new shell matures | Useful for shell validation if it shares one document and one cook scheduler. Do not duplicate domain state or indefinitely maintain two UI implementations. |
| New web frontend and renderer | Different ecosystem for conventional component/accessibility tooling | Not recommended for this brief. Introduces transport, rendering and packaging boundaries before preserving current behavior; would require a separately approved project. |

The aerospace direction describes the workspace's visual language. It does not expand the numerical validity of the existing scan/body-kit tools into flight certification or aerospace simulation.

## Target experience

Use the exact requested dark palette: background `#0C0E10`, surface `#15181B`, elevated surface `#191D21`, acid green `#B7FF38`, text `#E8EDF0`. Space Grotesk serves compact headings, Inter serves controls/prose, and IBM Plex Mono serves numeric/technical content. Font files, licence notices, glyph coverage and fallback remain packaging work. Components consume semantic tokens rather than independent colors and spacing constants.

The compact rail selects workspace areas; the header shows actual project/document context and breadcrumbs; a five-stage stepper provides guidance without blocking expert tools. A central viewport is the largest region. A contextual toolbar exposes supported selection operations. A floating composer remains outside primary manipulation targets and docks on small windows. A collapsible intelligence panel hosts selection details, reports and AI plans. The status bar shows actual cook/backend/trust state. No continuous decorative animation, reticles, particle backgrounds or fabricated system indicators.

Stages are **Define → Prepare → Process → Review → Deliver**. A selected step is navigation, not evidence of completion. Define records objective, assets, units and relevant outputs. Prepare checks actual inputs and capabilities. Process executes an approved plan with real events. Review exposes geometry and measured report limits, provenance and stale state. Deliver validates the actual chosen outputs and records paths/versions. Changing inputs invalidates dependent completion evidence.

Preserve the existing menu commands, node registry, shortcut customization, graph editor, modifier stack, report viewer and all current process parameters. Advanced controls remain available through progressive disclosure rather than removal.

## Implementation gates

Every gate ends with a concrete evidence record: scope, files changed, old/new task comparison, relevant tests, full repository definition of done, screenshots where relevant, remaining risks and deviations. Do not start parallel implementation until exact files and interface ownership are assigned. This plan deliberately stops at proposed contracts; later detailed plans follow design approval.

| Gate | Work package and dependency | Acceptance evidence / exit condition |
|---|---|---|
| 0 Audit | Establish owning revision, full structure/surfaces/capabilities, specialist reports, tests and baselines; source remains unchanged | Reconciled evidence ledger and migration review. Any missing baseline is explicit; no production readiness claim. |
| 1 Foundations and compatibility | Semantic theme, fonts with notices, focused reusable components, capability descriptors, fixture compatibility and permission design | Contrast/focus checks, existing scenes load equivalently, catalog/ports unchanged, packaged fonts verified. Unknown capabilities remain non-executable. |
| 2 Native shell | Rail, breadcrumbs, stepper, viewport-first layout, contextual toolbar, dockable composer/intelligence panel and status bar | Presentation/navigation only until Gate 3 policy enforcement; no expanded AI/execution scope. Same document/cook scheduler; all original commands reachable; 960×600 minimum and 1600×960 default validated at multiple DPI scales; pointer and keyboard viewport input preserved; opt-in rollback tested. |
| 3 Operations and protection | Operation records, source/output collision prevention, versioned work roots, authorization enforcement and interruption semantics | Tests prove imported source hashes remain unchanged for both UI and tool-host routes; stale approvals rejected; cancellation/cleanup and partial outputs accurately represented. In-memory undo never promises filesystem rollback. |
| 4 AI modes | Conversation, contextual copilot and bounded autonomous execution share enforced policy | Conversation cannot invoke mutating or implicit-execution tools; copilot plan review binds revision/assets/parameters; autonomous scope/budget checked at each call; no unapproved external/model/network actions; streamed events and Apply conflicts tested. |
| 5 Guided production and domain surfaces | Five-stage orchestration and all requested screens/states consume verified capability adapter | End-to-end import → supported preparation → approved processing → review → versioned export; missing/failed tools, unsupported domains, stale evidence and recovery paths tested. Expert graph workflows remain operational. |
| 6 Quality and migration acceptance | Task-for-task comparison, accessibility, security, visual regression, packaging/recovery documentation | Critical functionality parity; agreed performance thresholds met with identical assets/build/backend/DPI; permission/source-protection/security findings resolved or explicitly accepted; no critical regressions; all gate evidence complete. |
| 7 Release review | Independent architecture and release review after candidate is frozen | Candidate revision, logs, package hashes, clean-machine test and rollback evidence; owner approves any publishing separately. Redesign is complete only when the user's full completion criteria hold. |

## Detailed preservation and rollback

1. Keep all existing graph IDs, ports, parameters, units, expected-failure semantics and output schemas. Add UI metadata with defaults, and test loading old `.vrn` fixtures. Keep legacy view/navigation paths during shell comparison. A saved UI layout must not mutate the computational graph.
2. Add source identity before claiming protected assets. Imported path references today are not immutable copies. Resolve source/output aliasing and links across UI exports, node writers and agent tools; default new products to unique operation/version directories under `ctx.work_dir`. Delivery elsewhere is a separate explicit app/export operation. Existing absolute exports require a reviewed compatibility policy; imported originals remain protected even when an existing derived delivery destination is explicitly replaced. Broader source editing requires a separately agreed policy and byte-preserving recovery.
3. Separate plan, authorization, execution, validation and publication. Ordinary reversible manual graph edits remain immediate and undoable. AI graph promotion, external processes, disk writes/replacement and upload/network calls require the appropriate concrete scope; do not repeat confirmation within unchanged authorization. Approval binds immutable parameters, assets, base revision, expected ordered revision lineage and destinations. The operation's own authorized steps may advance that lineage; unrelated edits, dependency changes or scope changes invalidate remaining approval. Private-graph Apply still requires an unchanged live base. Saving a graph or undoing edits cannot undo an upload or remove generated files.
4. Keep prepared inputs and diagnostic logs after failure. Retry creates a new operation; resume is offered only for backends with verified checkpoint identity and supported resume. Otherwise explain rerun requirements. Distinguish cancel requested, stopping, cancelled and cleanup failed.
5. Preserve access to current tools even where a new domain screen is unavailable. Example: supported preview/material attributes do not become a PBR material-authoring service; the study slider does not become a skeletal animation system. No fake environment library, scene intelligence score or connected-DCC indicator.
6. Roll back presentation through the dedicated branch/opt-in shell. Before any persisted schema or asset-layout migration, save a byte-preserving copy and provide a tested restore path. Do not change the old production branch, merge other worktrees or move source assets as part of Gate 0.

## Benchmark protocol

Freeze the Gate 0 source/lockfile/asset hashes and record build profile, compiler, GPU/driver/backend, window size, DPI, power state and concurrent load. Compare old and redesigned builds using the same machine/settings/tasks. Separate cold start, warm start, file import, cook duration, viewport CPU/frame time, GPU frame time where instrumented, geometry upload time and peak memory. A screenshot or process-survival check is not a frame-time measurement.

Use existing deterministic 10k/100k synthetic benchmark fixtures for kernel reuse, the shipped body-kit pipeline for critical integration, and native import/selection/transform/report/export tasks for UI performance. Record real asset sizes (`actual` from performance cases), geometry/attribute/report equivalence and source-file hashes, rather than only requested nominal triangle counts. Canonical later acceptance uses three warmups and at least five paired baseline/redesign repetitions in alternating order, with median/p95 and raw traces; record cold/warm startup separately. Required layout sizes are 960×600 and 1600×960 logical points at 100/150/200% scale; other sizes are supplementary. Gate 0 exploratory measurements are labelled single samples if not repeated. Never overwrite `bench/baseline.json` with redesign measurements. New measurements belong to a revisioned evidence directory.

Proposed performance acceptance for design review: no new continuous idle repaint or geometry re-upload attributable to chrome; no more than 10% median task latency/memory regression beyond measured run-to-run noise; no more than 10% p95 viewport-frame regression at fixed asset/backend/resolution. These are proposed criteria, not measured passes. Missing frame-time instrumentation blocks a performance acceptance claim until added and exercised.

## Quality strategy

- Reuse headless egui draws for component/layout checks, existing native app tests, graph/IO integration tests, agent scripted tasks, golden comparisons and GPU smoke tests. Use real missing/invalid/cancelled/stale paths, not success mocks presented as runtime truth.
- Add native UI workflow coverage and deterministic visual snapshots at minimum/default/large window sizes and multiple DPI scales. Use controlled renderer/font settings and image tolerances; retain human review of geometry and occlusion.
- Test Tab/Shift-Tab, activation/escape, visible focus, accessible names/roles, shortcut conflicts, screen-reader behavior, text scaling, contrast and reduced motion. AccessKit being enabled is not a completed accessibility audit. DOM-only test tools do not validate a native egui window.
- Security coverage includes path traversal/aliasing, untrusted scene actions, source overwrite, implicit cook permissions, stale plan/proposal application, remote endpoint/key handling, log redaction, process bounds, cleanup and installed-tool health. Do not call live model endpoints or external integrations merely to make an availability badge green.
- Maintain release dependency/licence checks and clean-room checks. Recheck the entire definition of done before any commit; do not commit if required checks fail. Publishing stays outside this task's authorization.

## Review boundary

Gate 0 may be reviewed with documented limitations. Application implementation requires the written design review specified by the brainstorming workflow. Before Gate 1, resolve the implementation scope and interface policy for source protection and AI approval; do not hide either problem behind a cosmetic shell. Numerical validation limits and absent runtime evidence remain visible throughout migration.
