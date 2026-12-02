# Gate 0 — reusable Rust/egui components

Audit date: 2026-11-30. Branch: `codex/aerospace-workspace-redesign`.
Status: source audit and proposed presentation interfaces only. No implementation, runtime checks, dependency acquisition or external calls. Read alongside `01-product-audit.md`, `03-design-tokens.md` and `SHARED-INTERFACES.md`; their document-engine, token and authorization contracts govern this proposal.

## Existing helpers and preservation decisions

| Existing seam and evidence | Reuse / required improvement |
|---|---|
| `app/src/ui/params.rs:23–162` selects widgets from `ParamSpec.kind`, supports typed numeric ranges/units, actions, bools, vectors, strings, paths and enums. | Preserve metadata-driven forms and unit semantics. An action bool remains a one-shot action, never a persistent toggle (`:55–59`). Separate drawing from document changes. |
| Path text uses a temporary draft and commits after focus loss; browsing returns intent (`params.rs:109–138`). | Keep draft semantics; give draft IDs document/node/parameter scope. Do not introduce automatic per-keystroke file access. Explicit Enter/Escape behavior needs verification; the comment alone does not prove the complete interaction. |
| `params::rollout` owns a two-column grid, label help, reset context menu, direct `set_param` calls and file-dialog creation (`params.rs:166–214`). | Extract row rendering first; leave command/file dispatch with the document adapter. Add visible labels associated with controls, inline validation and a keyboard-reachable reset alternative. Existing empty-label checkbox (`:67`) needs an accessible name. |
| Local `rollout` wraps `CollapsingHeader` (`app/src/ui/panel.rs:41–44`). | Generalize into an explicitly ID-scoped section; retain egui collapse mechanics. Title text alone must not identify repeated sections. |
| `icons::paint` supplies original vector artwork (`app/src/ui/icons.rs:56`); `button_sized` allocates click sense and paints selected/hover/disabled (`:251–276`). | Reuse artwork. Replace button chrome with a common labeled action primitive; current helper has no explicit focus painting or widget metadata in this function. Tooltip text is insufficient as the only name. |
| Shared `report_grid` renders metrics, value/unit, limit, gate glyph/text and severity notes (`panel.rs:323–348`). | Extract one metric/report surface, preserving core formatting and numeric authority. Its grid ID currently uses report title (`:324`); add stable report/run identity for simultaneous views. |
| Dashboard handles expected failures and margins (`app/src/ui/windows.rs:275–295`), while Report Viewer uses raw `report_state` (`:339–344`). | Adapter must supply one expectation-aware state to every report view. Keep raw measurement, expected failure reason and freshness separately visible; never convert an expected failure into a pass. |
| Viewport menu overlays already use bounded `UiBuilder` rectangles (`app/src/ui/viewports.rs:644–707`); `CentralPanel` owns tiles, splitters and welcome (`:534–566`). | Preserve viewport rendering and navigation ownership. Reusable overlay framing may surround existing controls; it must not allocate an invisible full-viewport click area. |
| Agent input already has focused command+Enter, readiness, cancel and apply (`app/src/ui/agent_chat.rs:185–214`). | Preserve useful keyboard affordances; a mode picker, plan review and permission state are new work. Current Apply calls graph replacement (`:206–209`), which is not a revision-bound operation-plan component. |
| Trust findings and scene-level choice are rendered in an egui Window (`windows.rs:170–203`); autosave runs separately (`app/src/ui/mod.rs:750–755`). | Reuse evidence and unsaved-document guard. A new recovery sheet must not claim autosave is transactional output rollback. |
| App update sequences chrome, panels, viewport and windows (`ui/mod.rs:770–781`); status is a fixed 50-point panel (`app/src/ui/bottom.rs:225–238`). | Shell owner composes components and responsive priorities. Components do not create a competing app loop or mandate existing fixed heights. |

Evidence is static source behavior, not successful keyboard, screen-reader, DPI or graphics-device validation.

## Minimal ownership and API contract — proposed, not present code

Use ordinary egui functions and borrowed view models. No React-style runtime, browser DOM, CSS layer or new UI dependency. New `app/src/ui/components/` owns presentation primitives only. It never receives `&mut VernonApp`, invokes a tool, probes a backend, rewrites a graph, persists authorization or starts a cook. Return typed intents to the owning view; the host independently rechecks capability, revision, trust and authorization before dispatch.

The following signatures are **design sketches**, not compiling declarations or existing APIs. Referenced view models come from the designated adapter owners; components must not define duplicate capability/operation state machines.

```rust
// Proposed app/src/ui/components/{actions,sections,navigation,forms,evidence}.rs
fn action(ui: &mut egui::Ui, id: egui::Id,
          tokens: &UiTokens, model: &ActionView) -> ActionResponse;
fn section<R>(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
              model: &SectionView, body: impl FnOnce(&mut egui::Ui) -> R)
              -> SectionResponse<R>;
fn navigation(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
              model: &NavigationView) -> Option<NavigationIntent>;
fn capability(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
              model: &CapabilityView) -> Option<CapabilityIntent>;
fn param_field(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
               spec: &ParamSpec, value: Option<&ParamValue>,
               draft: &mut FieldDraft) -> FieldResponse;
fn evidence(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
            model: &ReportView) -> Option<EvidenceIntent>;
fn operation(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
             model: &OperationView) -> Option<OperationIntent>;
fn recovery(ui: &mut egui::Ui, id: egui::Id, tokens: &UiTokens,
            model: &RecoveryView) -> Option<RecoveryIntent>;
```

`ActionResponse` wraps egui `Response` plus an optional action ID; no executable closure is carried in unavailable models. `FieldResponse` distinguishes draft changes, committed typed values, reset and browse requests. Draft state is presentation state owned by the form, keyed by document/node/parameter, and never authorizes execution. `ReportView` borrows `Report` plus adapter-derived expectations, source/run/revision and freshness; do not clone engineering truth into UI state. `OperationView` is a read-only plan/observation projection. The names above may change at coordinated implementation handoff.

| Primitive | Required reusable behavior | Owning integration |
|---|---|---|
| `action` | Text and original icon variants; primary, secondary, quiet and consequential visual roles; selected state independent of focus; disabled reason in readable supporting text. | Components owns painting/response. Shell, AI and wizard owners dispatch intents. |
| `section` | Stable collapse identity, heading, optional status, keyboard expansion, body padding and scroll ownership; expanded state exposed to session owner. | Components; shell chooses intelligence panel position/collapse persistence. |
| `navigation` | Compact rail item, breadcrumb segment and five-step item share selection/focus rules; overflow remains keyboard reachable. | Shell supplies items/routes; workflow owner supplies stage evidence. |
| `capability` | Classification, probe status/time, limitations and supported alternative; details/configuration intent may be enabled independently of execution. | Backend adapter owns classification and verified readiness. |
| `param_field` | Label/help/error/unit, typed editor, reset, pending draft; action parameters route through `action` and execution policy. | Existing params adapter calls document methods; components owns generic fields. |
| `evidence` | Metric rows, explicit unit/limit/margin/state, notes, expectation reason and stale/unvalidated labels; source/log links by typed intent. | Report adapter owns state derivation; report and intelligence views reuse. |
| `operation` | Plan summary/details, affected assets, parameters, paths/destinations, backend, budget, validation, approval state; observed phase/progress/log references. | AI/workflow supplies immutable plan; processing owner supplies ordered events. |
| `recovery` | What failed, preserved work, next supported action, retry scope and logs; safe default focus and return-focus target. | Processing owner determines retryability/output integrity; document owner opens recovered copies. |

Extract only these recurrent patterns initially. Avoid a universal card factory, generic schema renderer for all engineering workflows, or a second design-system crate before real reuse requires one.

## Shell composition and the three AI modes

Shell/navigation specialist owns panel allocation: compact left rail; top breadcrumbs and five-stage stepper; central viewport; context toolbar bounded to viewport; floating AI composer; collapsible intelligence panel; bottom system status. `navigation`, `action` and `section` supply consistent chrome, but the shell controls egui panel order and available viewport rectangle. Stage labels/mapping come from the UX report and do not rename registry stages. Selected stage is navigation, while complete/blocked/stale are evidence states; a click never completes a stage.

Viewport owner supplies overlay-safe rectangles and exclusions for navigation cube, existing tile labels, gizmos and legend. AI owner places the composer within that safe area, gives it a labeled collapse action and supports narrow-window reflow. Composer/toolbar only consume pointer input within their visible controls; outside hits reach the viewport. Reserve opaque tokenized backing for overlay text. On constrained widths, shell collapses intelligence and rail labels before reducing working viewport below its agreed minimum; reveal full names through accessible labels and an explicit expanded rail.

AI specialist owns a mode selector and composer/session state; shared primitives render the following distinctions. Mode changes preserve the draft and invalidate any incompatible approval. No mode is enabled merely because its UI exists.

| Mode | Reused components | Required boundary |
|---|---|---|
| Conversation | Labeled mode selection, composer, evidence links and capability explanation. | No mutation/execution tools. Send means conversation only; explicit scope text remains visible. |
| Copilot | Composer, immutable plan, parameter diff, evidence and approve/reject actions. | Review identifies actual changes and side effects; approval binds plan digest and scene revision. Stale proposals return to review. |
| Bounded agent | Same plan plus scope/budget summary, observed operation rows and cancel control. | Host enforces tool/assets/paths/network/budget at each consequential call. Cancellation requested remains distinct from stopped. |

Operation rendering uses actual counters when supplied and indeterminate activity otherwise. Never fabricate percentages, ETA or confidence. Missing authorization, planned/unavailable classification, unknown/failed probe, absent prerequisites or stale revision produce explanatory blocked states, with **no execution intent** returned. Partial capabilities expose only their verified supported subset. Navigation to information/configuration remains possible. UI disabling is defense in depth; it cannot substitute for host checks.

## Shared semantic, focus and accessibility rules

Every component consumes the roles, typography, spacing and density in `03-design-tokens.md`; no literal RGB or per-panel font scale. Role groups: shell/sections use background/surface/border; fields and plans use raised surface/control border; actions use accent/on-accent or primary/secondary text; statuses use explicit pass/warning/error/info plus text and icon. No component invents a success color. Custom icon drawing uses inherited text/status tokens. Focus ring, hover and selection remain independent, including selected rows containing errors.

Use stable IDs derived from component kind, document identity, asset/node/run identity and field key, never display text or list index alone. Honor egui keyboard navigation and native widget semantics first. For custom painted actions, expose accessible name, button/toggle role, enabled/selected state and keyboard activation, and paint the tokenized focus ring. Exact egui/AccessKit APIs must be checked against the locked dependency at implementation; no API support is claimed by these sketches.

Labels are visible for forms and mode selection; icons receive accessible names and supporting tooltips. Associate field help/error/unit with its control and expose X/Y/Z names independently. Do not rely on tooltip, color, glyph or placeholder alone. Read-only values remain selectable where useful; logs/paths support copy without executing anything. Disabled explanations use secondary text outside disabled styling. No periodic decorative repaint, pulse, glow or automatic focus movement on streaming messages.

Proposed focus order follows visible reading order: rail → breadcrumbs/stepper → context tools → viewport → composer → intelligence → status details. Preserve existing shortcut routing and suppress global text-sensitive shortcuts while editing. Opening a blocking review/recovery surface moves focus to a safe labeled control; closing returns to the invoking control. Escape closes transient UI or abandons an uncommitted field draft; it never accepts a plan or silently requests cancellation. Modal trapping/restoration must be implemented and verified rather than assumed from `egui::Window`.

All dimensions use logical points and adapt to font scaling. Adopt token target heights/padding, allow multiline labels/errors and scroll long plans without hiding approve/reject context. At compact sizes, overflow menus retain every action and accessible name. Reduced motion is immediate state change. Live status announcements should report meaningful phase/outcome changes without narrating every log token; verify this with the eventual platform accessibility harness.

## Migration and acceptance handoff

1. Director freezes adapter/view-model ownership and theme contract before source edits. Components specialist owns only new `app/src/ui/components/`; Director integrates module declarations. Theme, existing params/icons/reports, shell, viewport and AI files stay with their designated owners; transfers are explicit and app-crate edits are serialized.
2. Build labeled actions and sections first, then fields and evidence, then plan/recovery projections. Existing helpers migrate through adapters in small steps; preserve original command/undo/trust semantics and all registry parameter kinds.
3. Compose the shell from those primitives without engine changes. Enable new capabilities only after backend and authorization evidence exists. A future aerospace form is not an executable feature merely because generic fields render it.
4. Later implementation acceptance requires state-matrix rendering (idle/hover/focus/selected/disabled/error/stale), keyboard-only paths, accessible names, focus restoration, repeated-ID isolation, scaling, overlay hit routing, narrow layouts, real report expectations and host rejection of unavailable/stale/unauthorized actions. Verify draft fields do not trigger file access and cancel requests do not claim termination.

No tests or application launch were run for this documentation-only specialist audit, as directed. Required repository checks and runtime accessibility/performance evidence remain the implementation owners' later responsibility; this report establishes neither current test counts nor aerospace validation.
