# Gate 0 — application shell and navigation

Date: 2026-11-30. Baseline: `1365ebc`, branch `codex/aerospace-workspace-redesign`. This document is a **proposed migration**, grounded in source inspection, not an implemented or runtime-verified interface. Only this report was changed; no application changes, tests, network requests or commits were performed. Read `AGENTS.md`, `docs/HANDOFF.md`, `CLEAN_ROOM.md`, `SHARED-INTERFACES.md` and reports 01–03. The shared ownership and authorization contracts govern this proposal.

## Existing constraints and recommendation

Keep the native egui/eframe workspace. Current window dimensions are already 1600 × 960 default and 960 × 600 minimum (`app/src/main.rs:25–26`). `VernonApp` owns one `AppState`, viewport state, backend, tools, dialogs, editor and Agent (`app/src/ui/mod.rs:117–171`). The frame currently allocates menu, toolbar, ribbon, three bottom regions, Explorer, Agent and Command Panel before the viewport (`app/src/ui/mod.rs:770–782`). Opening every side panel therefore reduces the main working area.

The recommendation is one shell arranging existing views and issuing existing commands. It must not introduce a second `AppState`, cooked graph, render backend, selection model, Agent session or operation runner. Retaining only a restyled existing panel arrangement would preserve crowding; replacing the shell with a browser would add input/render transport and permission boundaries without an established need. Freeform docking is deferred: constrained slots offer predictable minimum-window behavior without a dependency or arbitrary nested split trees.

## Proposed native layout

All dimensions below are logical points at the default font scale. Use token-driven padding and allow text growth; these are layout budgets, not fixed text clipping boxes.

| Region | Default placement and size | Contents and behavior |
|---|---|---|
| Command menu | Top, 28 high | Preserve File, Edit, Create, Modifiers, Pipeline, Views and Help, including all current entries. An application-menu overflow may house the same hierarchy at constrained widths |
| Project header | Below menu, 40 high | Actual document breadcrumbs, dirty/save state, command-search entry; no invented workspace/project name |
| Workflow stepper | Below header, 40 high | **Define / Prepare / Process / Review / Deliver**; current step and evidence state are separate |
| Navigation rail | Left, 56 wide | Project, Assets, Workspace, Operations, Review, Deliver; lower utility group Integrations, Diagnostics, Settings. Original icons plus focus/hover labels and optional expanded text mode |
| Explorer slot | Left of working canvas, 220 default | Existing Scene Explorer, including filter, sort, stack, visibility/lock, colors and context actions; collapsible, explicit reopen button |
| Context toolbar | Above working canvas, 40 high | Selection/Move/Rotate/Scale, snap, units, Fit, Quad/Single, Graph, Reports and task actions; priority actions remain visible, remaining commands enter labeled overflow |
| Intelligence slot | Right, 300 default | Selection / Evidence / Assistant context; existing Command Panel content remains accessible through tabs, with current inspected node and displayed end result labeled |
| Main workspace | Remaining central area | Existing viewport tiles and renderer. Other rail destinations show real task/evidence views; Workspace returns to unchanged cameras and selection |
| Floating composer | Bottom safe edge of viewport | Collapsed single-line input, maximum 560 wide; expand into existing Assistant content. Movable/collapsible and keyboard reachable; no duplicate conversation state |
| System status | Bottom, 28 high | Freshness, selection/tool prompt, actual active work and Stop, units/grid, Diagnostics and detailed status overflow; preserve numeric transform entry and navigation controls |

At 1600 × 960, the rail + Explorer + intelligence consume 576 points; the canvas receives approximately **1024 × 784** before separators. The composer is a bounded overlay, not a full-width panel. Legacy track/time controls consume their measured height only when shown; keep an explicit Study controls toggle, and retain every playback, sample and time-format operation. The default redesign may collapse Study controls, but must restore the user's prior preference and never pause playback as a side effect of hiding them.

Use `TopBottomPanel` for outer horizontal bands, `SidePanel` for constrained rail/slots, and one `CentralPanel` for the existing central view. The current viewport creates its own CentralPanel (`app/src/ui/viewports.rs:534–568`); initially call it once after outer regions. Any later extraction into a `Ui`-based body belongs to the viewport owner, so the shell cannot silently nest CentralPanels or duplicate renderer work.

The shell selects containers, not data ownership. Draw application dialogs last, above nonmodal overlays. Keep `backend.begin_frame`, cook polling, study driving, close guard, autosave and repaint scheduling in their existing lifecycle order (`app/src/ui/mod.rs:741–768`, `:783–791`). No decorative frame loop, permanent animation or additional geometry upload is justified by chrome.

## Actual breadcrumbs and workflow navigation

For a saved document use **Project / actual filename / current task**, with a secondary full-path disclosure copied from `AppState.path`; Untitled is explicit for unsaved work. Project opens the document overview, the filename opens document actions and path details, and the task crumb opens the task chooser. Directory ancestors appear only if actually resolved and useful; they do not become fake project database entries. Selection is a separate labeled chip, not a fabricated assembly path. Source objects are terminal graph nodes (`app/src/state.rs:369`), and stack entry/displayed result are distinct (`app/src/state.rs:113–121`).

Stepper selection changes navigation only. It must not cook, export, authorize tools, change selected nodes or mark a step complete. Completion and blocked/stale states come from workflow evidence under the shared contracts. Distinguish rail **Review** (evidence destination) from workflow **Review** (task stage) using destination and current-task labels. Back/forward navigation stores UI routes only, independently of Ctrl+Z/Y document history. Changing tasks retains graph access and does not rewrite branches.

## Minimum-window and scaling priorities

At 960 × 600, preserve the 56-point rail and 28/40/40/40/28 horizontal budgets: **904 × 424** remains for the workspace with both side slots closed. Show the rail's main destinations and a labeled More menu for utility entries when vertical space is insufficient. Keep collapsed Explorer and Intelligence buttons in the toolbar; do not leave narrow unreadable panel slivers.

1. First shorten breadcrumbs in the middle, preserving filename, dirty marker and current task; disclose the complete path on focus/activation. Move secondary toolbar and status items into keyboard-operable overflow.
2. Below a proposed 1280-point content width, close the Explorer slot unless explicitly pinned. Below 1120, close the intelligence slot too. Apply collapse before the working area falls below 640 wide, regardless of numeric breakpoint; font/DPI growth may trigger this earlier.
3. At constrained sizes, Explorer and Intelligence open as one mutually exclusive edge drawer, at most 320 wide. Opening a drawer may temporarily cover the canvas but cannot resize its saved quad split ratios or camera state. Closing restores focus to the invoker. Keep the composer collapsed while a drawer is open.
4. If space is still insufficient, replace the five full step labels with current-step text and a five-item chooser, retaining every stage and state announcement. The rail stays reachable. Expanded rail labels are optional and collapse before working controls.
5. Never automatically change quad to single view. Quad remains usable at minimum size; offer explicit maximize active/restore quad. Existing Alt+W behavior and saved active tile remain unchanged. Timeline visibility is a user choice; constrained sizing puts detailed transport controls in an accessible drawer rather than removing commands.
6. At increased font scale, reduce simultaneous chrome and use scrolling within drawer content. Let header/control heights grow; prioritize readable controls and reachable actions over the illustrative canvas budget. Clamp restored panel/window geometry to the current content rectangle.

Avoid width oscillation by computing collapse decisions once per frame from available size and remembered explicit pins, with a small expansion hysteresis. Automatic collapse is a temporary layout result; it must not overwrite the user's preferred open state or widths.

## Focus, docking and overlays

Use stable egui IDs derived from region/route identity, never translated labels or list position. Focus order is rail → document header → stepper → contextual toolbar → workspace → intelligence/composer → status links. Reserve visible focus-ring space using report 03 tokens. Existing shortcuts remain effective and displayed through the active keymap (`app/src/hotkeys.rs:285`, `:381`); global tool shortcuts remain suppressed while typing (`app/src/ui/mod.rs:623`). Do not claim new shortcut bindings until conflict checking and remapping exist.

Constrained docking means Explorer in the left slot, inspector/evidence/assistant tabs in the right slot and Graph/Report/Gates in their existing nonmodal windows initially. A view is rendered in exactly one host at a time. A future explicit Dock/Float command can move its presentation while retaining the same editor/report state and stable IDs; the shell must not draw a hidden second interactive copy. Preserve node-editor pan and report-node selection on relocation. The current node canvas has no zoom control; adding one is outside preservation scope. Multiple top-level OS windows and generic drag docking are outside this migration.

Menus and contextual popovers anchor to their invoker, clamp to the current viewport and scroll when necessary. Click-away closes only nonmodal popovers. Escape dismisses the top transient surface first; it does not stop a cook. File/overwrite/unsaved/trust dialogs require modal input blocking, focus containment and restoration; preserve the existing guard and file overwrite decisions (`app/src/ui/mod.rs:143–146`; `app/src/ui/windows.rs:49–53`). Do not claim these accessibility behaviors are already proven by current Window usage.

Composer hit testing is restricted to its visible rectangle. Empty overlay space must pass through camera/picking events. During viewport drag it must not steal capture or appear beneath the pointer. Start collapsed in a safe location clear of cube, axes, legends and splitter targets; remember position relative to the canvas and clamp after resize. If an overlay covers essential information, Collapse remains reachable. Run cancellation is an explicit labeled action with requested/confirmed states, independently of closing a panel.

## Command preservation and routing

The permanent command menu is the completeness fallback while contextual surfaces migrate. Use report 01's inventory as the acceptance ledger; no menu item, reserved implemented action, utility, viewport context action or listener command may disappear merely because a destination has a cleaner presentation.

| Current command family | Proposed direct access; preservation condition |
|---|---|
| New/Open/Save/Save As/Trust/Import/Export/Exit | Project/document menu and Deliver; reuse current file/guard paths (`app/src/ui/top.rs:120–149`). Export continues to mean the primary displayed object until a separately designed multi-object exporter exists (`app/src/state.rs:1355`) |
| Undo/redo/view history, clipboard, delete, selection and visibility | Edit menu, contextual toolbar and unchanged keymap (`app/src/ui/top.rs:152–197`); same enablement and history owner |
| Every registry Create/Modifier, ribbon stage/category | Create/Modifiers menu, task catalog and optional legacy ribbon (`app/src/ui/top.rs:37–74`, `:305`); preserve stage IDs, compatibility filters and placeholder warnings |
| Cook All, demo replacement/copy, gates, reports, Agent, Graph | Pipeline menu plus Process/Review/toolbar (`app/src/ui/top.rs:76–98`); demo replacement keeps unsaved guard; no navigation-triggered execution |
| Fit, all view modes, grid, orbit, ribbon visibility, layout reset | Views menu and viewport controls (`app/src/ui/top.rs:200–224`); retain per-tile menus, framing and view history |
| Create/Modify/Hierarchy/Motion/Display/Utilities | Intelligence tabs with named legacy access (`app/src/ui/panel.rs:14–38`); preserve pin, bypass, make unique, remove/reconnect, parameter/reset/end-result, color and extra-input Graph routes |
| Measure/Reports/Statistics/Listener/Units and Checks/External Tools/Clean-room | Named utility selector plus Diagnostics/Integrations/Review links (`app/src/ui/panel.rs:668–777`); links set the existing tab/utility rather than manufacture another model |
| Time slider, track bar, study/transport, transform type-in | Study controls and numeric-entry window; preserve current frame, loop/fps/speed/time formats and F12 (`app/src/ui/bottom.rs:20`, `:68`, `:202`, `:225`) |
| Help, keyboard list, notices and About | Help menu (`app/src/ui/top.rs:100–116`); command search supplements this hierarchy when implemented |

Command search indexes stable action IDs, labels and effective shortcuts plus registry node IDs. It invokes the same adapter and disabled-reason logic as menus. It cannot execute arbitrary listener text as a substitute for a typed action. Retain the existing listener independently. Navigation adapters initially call `VernonApp::do_action`, file methods, create/modifier methods or set existing window/tab fields; broader dispatch is introduced only where multiple views need it. Revision-sensitive mutation uses the shared document-command contract; shell navigation needs no approval.

## State storage and ownership

Proposed `ShellState` contains route/current task stage, preferred slot visibility/widths, temporary collapsed layout, selected intelligence tab, composer placement and focus-return IDs only. It lives under the existing `VernonApp`; it holds node IDs/references, never graph/result copies. Existing `AppState` remains authoritative for graph, selection, dirty/history, results, trust and path (`app/src/state.rs:113`; `app/src/ui/mod.rs:118`). No UI-owned cache may override freshness/report authority.

Current `.vrn` additive `ui` metadata contains colors, hidden/locked nodes and stack positions (`app/src/state.rs:20–33`); it does not establish shell persistence. Director owns any new versioned persistence schema and `state.rs` changes. Put device-specific panel geometry, density and rail preference in user UI preferences using derived config paths; use additive optional document metadata only for approved document-specific task context. Unknown fields/defaults must remain safe, missing node references clear gracefully, and imported documents must not inject offscreen windows or execution permissions. Do not persist credentials, conversation secrets or authorization grants in layout settings.

Shell owner: `ui/mod.rs`, proposed `ui/shell.rs` and navigation adapter only. Theme owner supplies exact tokens; components owner supplies reusable controls; viewport owner controls tile/render extraction; AI owner controls composer/session content; workflow owner supplies stage evidence; operations owner supplies observed status. Director integrates module declarations, shared schemas, persistence and `state.rs`. App implementation remains serialized under `SHARED-INTERFACES.md`; these boundaries do not authorize simultaneous crate edits.

## Visual contract, rollout and rollback

Consume report 03 semantic tokens verbatim: background `#0C0E10`, surface `#15181B`, raised `#191D21`, accent `#B7FF38`, primary text `#E8EDF0`. Use `on_accent` dark text, secondary text/focus/status tokens and the shared spacing/type scale; no shell-specific near-match palette. Lime marks selected navigation, focus and a restrained primary action; pass/fail/stale retain separate text and status roles. No glass, blur, glow, ambient motion or periodic chrome repaint.

Proposed staged rollout after approval:

1. Wrap the current views with shell routes/header/rail behind a local legacy/new-shell preference; keep the complete command menu and legacy panel entry points. Validate route changes leave graph serialization, selection, dirty state and cook behavior unchanged.
2. Move presentation into constrained slots; add adaptive collapse, toolbar overflow and composer host through owner handoffs. Compare the preservation ledger at default/minimum sizes, quad/single and increased font scale, with keyboard-only operation and an active cook.
3. Add read-only stage/evidence/status adapters; enable guided actions only after capability and authorization contracts are implemented. Never infer a pass from stage navigation or tool configuration.
4. Promote the new default only after required repository checks, app launch and observed interaction/accessibility/performance acceptance. Keep legacy fallback for one stabilization interval, with its removal a separate reviewed change.

Rollback switches presentation to the legacy shell on the **same** `VernonApp` and `AppState`, keeping document, run, undo and renderer alive. Ignore/reset only invalid new UI preferences; retain graph and existing `SceneUi`. Never reload the document, cancel work, delete outputs or downgrade a scene schema merely to recover layout. Stop rollout on lost commands, viewport input interception, inaccessible modal/focus paths, minimum-size clipping, changed trust/dirty semantics or extra render/cook work. These are proposed acceptance criteria; this audit has not executed them.
