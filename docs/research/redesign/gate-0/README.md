# Vernon aerospace workspace — Gate 0

Date: 2026-11-30. **Gate 0 audit package is ready for design review, with explicit baseline limits.** It covers the repository/capability audit and proposed migration. The redesign itself is **not complete**. Application implementation has not started.

## Starting point and preservation

- Dedicated branch: `codex/aerospace-workspace-redesign`, created locally from `1365ebcd5784fe6852a292866cda5a41458ba0e7` (`claude/wp9-solve-stages`). No push or publication.
- Initial tracked working tree was clean; unrelated untracked `.codex/` was preserved and not inspected. Other linked worktrees were identified but not merged or modified.
- Baseline contains 491 tracked files, 18 crates plus the native desktop app. `repository-files.txt` and `structure-summary.json` cover the full tracked tree; generated build output and private agent state are deliberately outside the content inventory.
- `source-manifest.json` records 395 app/crate/example/script/package/configuration files with SHA-256. Application source, engines, examples, dependencies and project data remain unchanged. Revalidate the manifest at gate close.
- Read local `AGENTS.md`, `docs/HANDOFF.md`, `CLEAN_ROOM.md`, continuation, roadmap, specs, AI integration plans, validation and release-readiness records. Historical plan statements were checked against owning code. No proprietary install folders or binaries were opened, and no source/logs were sent to an external model.

## Architecture and reusable foundations

This is a Rust native application, not a website. The frontend is egui/eframe 0.32, with AccessKit enabled. The renderer is wgpu 25 with a GPU offscreen viewport backend and CPU painter fallback. `VernonApp` owns one `AppState`, one renderer, the graph/document, command tabs, quad viewports, dialogs, study controls and agent session. There are no HTTP frontend routes to migrate.

Preserve the ten computational stages, registry, typed ports/parameters, graph caching, reports/metric aliases, one-shot action semantics, file formats, background cooks/cancellation, undo and trust behaviors. Reuse existing controls, report/gate views, viewport navigation, generic parameter editing and agent/tool APIs through bounded adapters. Reports 01, 04, 06 and 09 identify exact seams and source anchors.

The stored catalogue declares **201 node types, 199 implemented flags and two CFD white-box flags**. This is capability metadata, not proof every runtime path is complete or validated. Optional installed processes, fallback placeholders, restricted algorithms, output provenance and numerical validation are separate dimensions. Fresh catalogue comparison is part of baseline verification.

## Audit deliverables and specialists

Twelve independent specialists own one report each; their assignments run in bounded waves under the repository concurrency rule. `SHARED-INTERFACES.md` fixes ownership before any parallel implementation. App source integration remains serialized under one owner per file/crate. No specialist wrote application source.

| Report | Responsibility |
|---|---|
| [01 Product/repository](01-product-audit.md) | Every existing surface, menu, command tab, dialog, shortcut, interaction, state and persistence boundary |
| [02 UX architecture](02-ux-architecture.md) | All 18 requested domains; novice/expert journeys; five-stage workflow and unavailable states |
| [03 Design tokens](03-design-tokens.md) | Exact target palette, typography, semantic roles, measured contrast and reduced motion |
| [04 Components](04-components.md) | Existing helper reuse and proposed native component API/ownership |
| [05 Shell/navigation](05-shell-navigation.md) | Required shell regions, layout budgets, focus/collapse and legacy command reachability |
| [06 Viewport](06-viewport.md) | GPU/CPU backend, interaction/input/cache contracts and measurement gaps |
| [07 AI interfaces](07-ai-interfaces.md) | Existing tools/models and proposed conversation/copilot/bounded-agent enforcement |
| [08 Guided workflow](08-guided-workflow.md) | Define/Prepare/Process/Review/Deliver evidence, freshness and orchestration |
| [09 Backend/integrations](09-backend-integration.md) | All stages, formats, process adapters, capability classification and source protection |
| [10 Processing/recovery](10-processing-recovery.md) | Actual progress, cancellation, queues, diagnostics, history and recovery limits |
| [11 Quality/baselines](11-quality-baselines.md) | Test inventory, accessibility/security/usability coverage and verification gaps |
| [12 Independent review](12-independent-review.md) | Architecture, gate evidence, migration/release readiness and stop conditions |

Read the [migration proposal](MIGRATION.md), [shared interfaces](SHARED-INTERFACES.md), [brief-to-evidence checklist](REQUEST-TRACEABILITY.md) and [independent review dispositions](REVIEW-DISPOSITION.md) for the combined plan. Specialist proposals are inputs to that single migration, not twelve independently approved architectures. The shared manual-edit, authorization and expected-revision-lineage rules govern all specialist sketches.

## Material findings

1. **Source protection is incomplete.** Imports reference source paths; normal graph transformations reuse/copy geometry in memory, but absolute file writes and direct export can replace chosen destinations without source/output collision protection. Atomic replacement prevents partial files, not loss of the original. Versioned disk products and source identity need explicit implementation.
2. **AI approval needs backend enforcement.** The current panel runs tools on a private graph and offers Apply/Undo. That is not an authorization boundary for filesystem, external process or network effects. Plan scope, affected assets, permissions and stale-revision handling must be enforced before expanding autonomy. Implicit cook paths require the same policy as explicit cook.
3. **Undo is narrower than recoverable history.** Graph snapshots omit some display metadata and cannot roll back disk/network side effects. Autosave exists but there is no first-class recovery picker, durable operation ledger or full source/version system.
4. **Success presentation needs one authority.** Expected failures, error notes, stale results, run-off prepared inputs and unvalidated predictions must stay distinct. Some existing views present expected-failure details inconsistently; reuse the shared gate evaluation rather than inventing new badge logic.
5. **Requested domains exceed present functionality.** Existing geometry, scan processing, native surfacing, print preparation, physics calculations/reports and file handoffs are substantial. General animation authoring, PBR material editing, environment libraries, calibrated scene intelligence, live DCC synchronization and persistent queues are unavailable or limited. Their proposed screens must explain support honestly.
6. **The new design is not a theme swap alone.** Hardcoded custom drawing requires a semantic-token migration beyond `theme.rs`. Lime-filled actions need dark text: requested light text against acid green is approximately 1.02:1. The requested fonts are not bundled. Native focus/screen-reader, frame-time and visual-regression evidence remain necessary.
7. **Current progress is coarse.** The cook callback counts nodes entered before execution, despite a comment describing cooked nodes. There is no reliable finished-node total or solver stream in the app progress object. New progress views must not reinterpret that count as completed work or a percentage; see report 10.

## Baseline evidence and verification

Static inventory: `static-test-inventory.json` records 213 Rust test source files, 1,883 `#[test]` attributes and 51 ignore attributes. These are source counts, not executed outcomes. `test-source-files.txt` is the file index. Existing suites cover native app state/math, graph/IO/nodes, agents/tools, integration/goldens and optional GPU/external cases. The quality report separates those from missing native E2E/accessibility/visual coverage.

Execution attempts retained under `scratch/continuation/`:

- `redesign-gate0-baseline-20261130`: sandboxed background launcher did not publish status before its launcher deadline. No pass claimed.
- `redesign-gate0-baseline-20261130-direct`: same bounded full profile run in a foreground tool session; build passed, then app demo test failed when Windows denied canonicalizing the checkout's work path. It stopped before Clippy/demo/catalogue. This is recorded as an environment-restricted attempt, not silently dropped.
- `redesign-gate0-baseline-20261130-host`: approved local execution of the unchanged bounded full profile outside that filesystem restriction. **Completed, exit 0**, source fingerprint unchanged at `9999c98f3bf8fc5fd62dbc7faa9e45f7cf9e34d8f6519d353248c0f9d5ecc8d3`. See [baseline-results.json](baseline-results.json): build, workspace tests, strict all-target Clippy, demo and catalogue passed. **1,862 passed, 0 failed, 54 ignored**; demo **40 nodes, 0 failed, 36 reports, 0 unexpected failing gates, 5 expected**. Generated catalogue matches committed `docs/NODES.md`; main README stage counts already match, so no node/count churn was needed.

The existing banned-build-script check passed offline for supported targets ([dependency-check.json](dependency-check.json)). Installed `cargo deny --offline check licenses bans sources` also passed ([cargo-deny-check.json](cargo-deny-check.json)). This does not include a vulnerability-advisory scan or penetration test. All twelve reports and the independent review are present; review dispositions distinguish corrected wording from later implementation obligations.

All **12 exploratory kernel samples** completed, exit 0 without timeout, after the workspace checks. See [PERFORMANCE.md](PERFORMANCE.md), [raw sample records](performance-results.json) and [runtime environment](runtime-environment.json). They cover six existing kernels at nominal 10k/100k sizes, record actual element counts and per-process peak memory, and identify the exact debug binary hash. These are one sample each in the dev profile, with no controlled power/thermal state or warmups. In particular, 100k flatten took **180.2571 s**. Do not compare these directly to historical release timings or treat them as paired UI acceptance. `bench/baseline.json` stays unchanged.

The native app was launched with `cargo run -p vernon -- --demo` using the matching build settings after sampling. Computer Use observed rendered geometry in all four viewports, Explorer, Command Panel, stage ribbon, timeline/status and the Pipeline PASS indicator. The actual backend is **Vulkan, 4× MSAA, RTX 4090 Laptop GPU**. See [launch/observation record](app-launch.json), [unaltered baseline capture](baseline-workspace.jpg) and [observed accessibility tree](baseline-accessibility.txt). The JPEG is a documentary capture, not a pixel-perfect visual regression golden. Its 1602×991 captured frame includes native window chrome. The timeline's 30 fps label is not measured viewport frame rate.

Still unmeasured: UI/GPU frame intervals, input/pick latency, idle/upload traces, controlled repeated cold/warm startup and user-task timing, paired old/new comparisons, native screen-reader/keyboard-only/DPI testing and visual regression. One observed default-size window and an available accessibility tree do not close those checks. GPU tests that skip when no adapter exists are not independent rendering acceptance; the observed app backend is recorded separately. No external integration/model health or aerospace numerical validity was established by this audit.

## Gate status and next decision

**Documentary audit delivered; design review pending.** All twelve reports, independent reconciliation, full workspace verification, dependency policy checks, measured kernel samples, native app observation, source manifest and migration proposal are present. See [closeout evidence](closeout.json) for final file/hash/link checks. Files changed are confined to this dedicated research directory; no application source, dependencies, examples or project assets changed. Original README stage counts and generated node documentation already match the fresh catalogue. No push/publication or other-worktree integration occurred.

The main limitations are the missing UI/repeated performance baseline and native quality evidence listed above, plus source protection, AI effect policy, stale Apply, coarse progress and durable recovery work identified in the audit. Those remain visible in the migration gates. Missing measurements are not passes; this package does not claim the full requested production-quality baseline or completion criteria have been satisfied. The independent reviewer accepted documentary delivery with those disclosed limits; IR-05/07/08 require concrete implementation design and later evidence before related functionality is enabled.

The recommended migration is native and incremental, preserving one document/renderer and all current capabilities. The next gate implements foundations and compatibility, followed by the shell, source/output protection and operation policy, AI modes, guided/domain workflows, and final quality/release review. The written design must be reviewed before application implementation. Gate 0 does not authorize publication, new tool installations or external model transmission.
