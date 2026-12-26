# Gate 0 — guided workflow and orchestration

Date: 2026-11-30. Baseline: `1365ebc`, `codex/aerospace-workspace-redesign`. **Proposed design; no implementation or runtime verification.** Read the repository rules, handoff, clean-room policy, shared interfaces and reports 01/02/09. Only this report is owned here; no source, tests, models, network, installs or commits were used. Source anchors below describe observed code, not proof of installed tools or physical validity.

## Approach and boundaries

Recommend an optional task guide over existing document commands. A strictly linear modal wizard hides branches and recovery; a separate workflow engine duplicates graph ownership. The guide therefore records intent and evidence, while the graph remains executable truth. Preserve Graph access, exact parameters and quad view at every stage; opening a stage never marks it complete. This follows the shell direction in `02-ux-architecture.md:17` and preservation contracts in `SHARED-INTERFACES.md:29`.

**Existing:** `AppState` owns selection, graph and displayed results (`app/src/state.rs:113`); create/modifier/parameter commands already exist (`app/src/state.rs:562`, `:584`, `:707`). A displayed object is a terminal graph node, with shared branches possible (`app/src/state.rs:369`). **Proposed:** a workflow state/view module calls the shared document-command adapter; it must not edit graph fields or replace the graph directly. The Director owns integration into `state.rs` and persistence.

**Proposed task record:** task ID, objective, input node/asset references, input identity/revision, chosen branch/output port, unit/frame assertions, acceptance requirements, parameterized plan, operation attempt IDs, report references, export intent and review decisions. Persist only additive versioned UI/task metadata; preserve unknown legacy graph data. Missing/unsupported metadata opens an explanatory read-only task summary, leaving Graph usable. Existing `.vrn` saves graph and UI, disables saved actions and references external assets; it is not an asset bundle (`app/src/state.rs:1221`; `crates/vernon-graph/src/graph.rs:121`). Durable asset versions and operation history are new work.

## Five stages and transition rules

All stage completion is **proposed evidence-derived state**, separate from navigation selection. Each task has independent capability, prerequisite, execution, freshness and validation states; do not compress them into one green check.

| Stage | Required decisions and visible evidence | Forward condition / recovery |
|---|---|---|
| **Define** | Supported objective, source/derived assets, output scope, units/frame, intended use and explicit numerical acceptance limits where relevant; show partial/unavailable domains | Objective maps to a verified capability descriptor; unsupported goals remain editable, with supported alternatives |
| **Prepare** | Import/relink, dimensions/scale, required ports, exact parameters/material assumptions, tool configuration and evidence of availability | Inputs readable, types compatible, scale known and action prerequisites met; otherwise link directly to missing input/field/tool |
| **Process** | Review plan, assets, parameters, backend, paths, tool/network scope, budgets and validation requirements; explicitly approve consequential actions | Dispatch only matching current approved plan; show actual observations, never infer success from a prepared file |
| **Review** | Inspect geometry, raw reports/units/limits, expected failures, warnings, input/output identity and freshness; explicit accept/revise decision | Required evidence current and requirements satisfied; unresolved work remains visible; diagnostic export can remain available |
| **Deliver** | Primary displayed output/port, destination, format losses, attached reports and validation status | Writer confirms actual output; report output path and retained limitations; missing/failed writes return to destination selection |

| Event | Transition | Constraint |
|---|---|---|
| Input/parameter/material/branch edit | Any stage → Prepare needs attention | Invalidate affected downstream evidence and approval, not unrelated branches |
| Approve current plan | Prepare → Process ready | Revision, plan digest and scope must match at dispatch |
| Attempt produces usable output | Process → Review available | Keep succeeded execution separate from failed/unvalidated evidence |
| Failure or confirmed cancellation | Process → recovery in Prepare/Process | Preserve logs/earlier evidence; retry is a new attempt after plan review |
| Accepted current output + confirmed write | Review → Deliver complete | Completion describes that export, not general engineering certification |

## Domain coverage and capability limits

These are proposed task presentations over source-observed routes; there is no new backend in this report. The capability adapter must resolve exact node IDs, inputs, ports, supported schemas and limitations before enabling actions (`crates/vernon-graph/src/node.rs:92`, `:219`). Registry presence and `.implemented()` alone are insufficient evidence of useful or validated output (`09-backend-integration.md:21`).

| Task family | Supported route and required disclosure |
|---|---|
| Import / capture | `geo.file_read` and registered capture scale/alignment/measurement nodes (`app/src/state.rs:1344`; `crates/vernon-nodes-capture/src/lib.rs:28`). Prepare shows source path, units, bounds and metric/arbitrary-scale status. General I/O formats are enumerated by `crates/vernon-io/src/lib.rs:66`; unsupported compression/formats show an explanation, not conversion success |
| Reconstruction | Registered photogrammetry steps and native ball-pivot route (`crates/vernon-nodes-capture/src/colmap.rs:659`, `:1034`). External routes require configured/probed executable and compatible workspace. Explicitly warned heightfield stand-ins remain stand-ins (`:1127`); transformed cloud scale does not certify external workspace scale (`:1133`) |
| Geometry optimization | Native cleanup, reduction, remesh/surface and print partition operations (`crates/vernon-nodes-clean/src/lib.rs:35`; `crates/vernon-nodes-surface/src/lib.rs:50`; `crates/vernon-nodes-print/src/lib.rs:41`). Show displacement/deviation and algorithm limits; no arbitrary solid-CAD editing promise |
| Materials / conditions | Existing engineering material, printed-axis/temperature and solar/heat nodes (`crates/vernon-nodes-fea/src/lib.rs:31`; `crates/vernon-nodes-solar/src/lib.rs:29`). Reveal actual table values, units and assumptions; viewport color is not engineering assignment. PBR editor/material authoring and general aerospace qualification are unavailable |
| Procedural generation / AI | Native primitives/graph plus optional image-to-parts process (`crates/vernon-nodes-geo/src/lib.rs:21`; `crates/vernon-nodes-ai/src/parts.rs:122`). AI node has image, seed, part count, scale, timeout and one-shot run (`:128`, `:136`, `:138`); output scale is user-assigned, not measured. Preview/prediction is unvalidated; model installation/version/weights and successful execution require separate evidence |
| Validation / engineering | Shared Report/gates, stage parsers and provenance guards (`crates/vernon-graph/src/gate.rs:59`; `crates/vernon-nodes-perf/src/nodes_calc.rs:314`; `crates/vernon-nodes-fea/src/nodes_load.rs:26`). External CFD/meshing/solve routes retain placeholder/estimate restrictions; prepared decks/cases are useful outputs, not successful simulations. No integrated transient runner or aircraft certification claim on this baseline |
| Export / handoff | Direct primary-object displayed-geometry export (`app/src/state.rs:1355`), plus stage-specific packages/decks/STEP. STEP is partial export, not general import (`crates/vernon-nodes-surface/src/step.rs:18`). No live DCC sync or arbitrary native-project, FBX/GLB/USD import on this baseline (`crates/vernon-io/src/lib.rs:66`). Show format loss and exact scope before writing |

## Prerequisites, evidence and approval

**Existing:** reports carry numerical values, units, limits/direction and severity (`crates/vernon-core/src/report.rs:4`, `:51`, `:57`); metric alias lookup is provided (`:88`). Use `report_state_expecting` as shared gate authority (`crates/vernon-graph/src/gate.rs:59`). An expected failed metric, warning/error note, unvalidated prediction and stale report must remain distinguishable. A report without task-specific limits does not establish suitability.

**Proposed evidence record:** node/output port, source/input identity, document revision, parameters, backend/version identity when known, attempt ID/time, actual files and report references. Unknown tool/model version says **Unknown**, never a guessed installed version. Freshness compares dependency identity, not last-open time. File cache signatures use metadata and bounded directory stamps, not universal content hashing (`crates/vernon-graph/src/graph.rs:177`, `:505`, `:567`). Strong immutable source/output identity requires implementation; do not label existing paths as protected snapshots.

**Proposed approval:** ordinary user-initiated reversible graph edits remain immediate and undoable. AI graph promotion, external execution, model calls, upload/print, overwrite and export need concrete reviewed scope showing affected assets/nodes, exact parameters, destinations, tool/network permissions, budget and validation. An explicit user command may provide that scope without a redundant confirmation. Approval binds immutable plan digest, base revision and ordered expected revision lineage. Authorized steps advance that lineage; unrelated edits or changed dependencies/scope invalidate remaining approval. Check at dispatch and each consequential call, including implicit cook/report/export. Private-graph Apply still checks the unchanged live base. Conversation cannot mutate/execute; copilot proposes for review; bounded agents stay within enforced scope. These modes are proposed, not current guarantees.

**Existing trust is necessary but broader:** `job_graph` consumes action booleans, refuses actions in untrusted scenes and holds scene-chosen external writes (`app/src/state.rs:1074`). Save/load clears action switches (`:1221`, `:1260`). Preserve this boundary; trusting a scene must not silently approve a new workflow plan. Preserve action-result caching when the switch resets (`crates/vernon-graph/src/param.rs:34`; `graph.rs:575`). Export itself cooks synchronously (`app/src/state.rs:1360`), so the adapter must authorize/check all resulting effects before invoking it.

## Async lifecycle and recovery

**Existing:** background cook runs on a graph copy with revision/epoch and cancel flag (`app/src/state.rs:84`). Progress contains current node and a count incremented before node work, excluding cache hits and without a total (`:63`, `:930`; `crates/vernon-graph/src/graph.rs:595`). It measures nodes entered, not completed; see report 10. Show current node, that accurately labelled count and elapsed time with indeterminate progress. Never invent percent, ETA, confidence or quality. Existing result collection may display older results while keeping freshness stale (`:1019`, `:1023`); proposed workflow promotion must require matching task/dependency identity and must never overwrite a current document with an old proposal.

**Proposed operation states:** ready → running → succeeded/failed, with cancel requested → termination confirmed or cleanup incomplete. Persistent queued/retry/history views are new features, not inferred from one background cook. Stop requests set a flag; `stop_cook` does not prove immediate termination (`app/src/state.rs:977`). Native nodes may finish before cancellation is observed; shared external process execution supports timeout/cancel/tree cleanup (`crates/vernon-core/src/process.rs:119`, `:132`). Preserve runner-specific cleanup and logs. Mark output unpromotable while termination/cleanup is unresolved.

Failures retain node/parameter links, actual error, attempt/log path, valid earlier outputs and one concrete next action. No automatic retry of uploads/print/model/process actions. Inspect partial output before reuse; retry receives a new attempt ID and current approval. In-memory undo is not disk rollback. Source-path collision rejection, owned versioned output directories and atomic promotion are proposed protections; current file writer permits absolute paths and app export accepts the selected destination (`crates/vernon-nodes-geo/src/file.rs:153`; `app/src/state.rs:1355`).

## Complete supported journey and exceptions

**Supported task: import a triangle mesh, smooth it and export a reviewed PLY.** This is a proposed guided sequence using existing nodes, not an executed test or assurance of production fit.

1. **Define:** choose “Smooth mesh for inspection”; identify one imported source and derived output, mm/Z-up, intended inspection use and user-set displacement limit. Explain that smoothing does not certify fit or print readiness.
2. **Prepare:** import supported STL/PLY through `AppState::import`; confirm dimensions and file unit. Retain the import node and add `clean.smooth_mesh` on the chosen branch. Show exact settings: 10 passes, Taubin, lambda 0.5, mu -0.53, borders locked, hard edges unlocked, crease 30°, weld tolerance 0 (`crates/vernon-nodes-clean/src/meshfix.rs:523`). Geometry must have triangles and metric scale (`:548`, `:560`).
3. **Process:** review/approve the selected-branch plan and parameters; call document commands and existing cook. Show actual node/count/time. Changing settings invalidates this attempt's task acceptance.
4. **Review:** inspect original and derived graph entries without rewriting the source. Show actual max/mean displacement in mm; volume change appears only when available, otherwise show the open-mesh note (`:581`). Compare max displacement to the stated limit as a visible task criterion; do not pretend the existing smoothing report defines that threshold. User accepts only current evidence or revises.
5. **Deliver:** show that only the primary selected object's displayed geometry exports; choose a distinct derived `.ply` destination, confirm format/scope and authorize write. Wait for writer success before showing the path (`app/src/state.rs:1355`). Save `.vrn` separately with its external-source dependency disclosed. A manifest linking output, settings and report is proposed, not an existing package feature.

**Missing-tool journey:** requested external reconstruction → Prepare shows **Unknown/Missing**, no enabled execution → configure explicit executable/workspace and perform authorized probe, or select a supported native route where inputs fit → review changed plan before Process. Generated command files remain labeled prepared; no synthetic reconstruction preview or success.

**Failed journey:** point-only input to Smooth Mesh → existing “input has no triangles” error (`crates/vernon-nodes-clean/src/meshfix.rs:560`) → retain imported cloud, link to input node → choose an available reconstruction route or another triangle mesh → new plan/attempt. Never treat the old displayed mesh as the failed attempt's output.

**Stale journey:** source file, scale, material or upstream branch changes after Review → downstream badge **Stale**, prior report remains inspectable with its identity → invalidate acceptance/approval and return affected requirements to Prepare → recook/review new evidence before ordinary delivery. A deliberately requested diagnostic export must label stale evidence and its actual revision; it cannot claim validation of current inputs.

## Acceptance before later implementation

Each enabled action must resolve a real capability and the same command/permission path from guide, Graph and AI. Require source/derived visibility, exact plan preview, shared gate semantics, invalidated approvals on edits, stale-result rejection, cancellation/cleanup distinctions, accessible prerequisite links and successful-writer evidence. Keep Graph, existing shortcuts and expert branches reachable. Validate those behaviors during later implementation; this document claims no runtime pass and authorizes no next-gate source work.
