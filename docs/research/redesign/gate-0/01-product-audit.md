# Gate 0 — existing product and repository UI audit

Date: 2026-11-30. Scope: the existing desktop product in `app/src`, including its UI-facing state and rendering integration. Baseline supplied by the Director: branch `codex/aerospace-workspace-redesign`, commit `1365ebc`. This audit did not run the app, compile, execute tests, contact a model, or change implementation. Every capability below is **source-observed**, not runtime-verified. Test functions in the source are evidence of intended assertions only; their current results belong to the separate verification report.

Read before writing: `AGENTS.md`, `docs/HANDOFF.md`, `CLEAN_ROOM.md`. The handoff contains historical implementation and screenshot claims; these are not substituted for current runtime evidence. Source references are repository-relative `path:line` anchors. No proprietary installs or binary artifacts were inspected.

## 1. Product shape and document mental model

Vernon currently has one native desktop workspace, not a collection of routed pages. It opens a 1600 × 960 window with a 960 × 600 minimum (`app/src/main.rs:21`). The frontend is Rust egui/eframe 0.32 with accesskit enabled, wgpu 25, custom painter icons, and a fixed dark theme (`app/Cargo.toml:25`; `app/src/ui/icons.rs:56`; `app/src/theme.rs:31`). There is no HTML, CSS, browser frontend, or web routing in this app tree.

The frame lays out menu bar, main toolbar, stage ribbon, bottom status/track/time regions, left Scene Explorer, optional Agent panel, right Command Panel, central viewports, and floating windows in that order (`app/src/ui/mod.rs:738`, especially `:770`). This order is significant: showing Agent consumes more right-side width before the Command Panel and viewports. The shell owns document state, viewport state, tool mode, panel selections, dialogs, timeline, study, agent, filters, and temporary interaction state together (`app/src/ui/mod.rs:117`).

An “object” is a graph node with no consumers, not a separate scene entity; modifier stacks are views over graph connections. The primary selection is the last selected node. Resolving an upstream node to an object follows its first downstream consumer, which is meaningful for shared branches (`app/src/state.rs:369`, `:383`, `:396`). Selection, current stack entry, displayed end result, cooked results and persisted display metadata are separate fields (`app/src/state.rs:113`). Selecting an object normally edits/displays its top node; turning off Show end result can display the highlighted stack entry (`app/src/state.rs:408`, `:422`).

All registered stage nodes are exposed through generic creation and parameter interfaces. The app registry combines geometry, capture, cleanup, surfacing, printing, CFD, FEA, solar/flattening, performance and AI node crates; the demo is embedded from `examples/bodykit_pipeline.vrn` (`app/src/registry.rs:5`, `:21`). Stage buttons therefore select tool catalogs; they do not navigate to independently designed engineering workspaces.

## 2. Complete persistent workspace surface inventory

| Surface | Existing content and interaction | Source |
|---|---|---|
| Native title/window | Scene filename or Untitled, dirty `*`, application name; guarded close of modified scenes | `app/src/main.rs:21`; `app/src/ui/mod.rs:674`, `:741` |
| Menu bar | File, Edit, Create, Modifiers, Pipeline, Views, Help | `app/src/ui/top.rs:28` |
| Main toolbar | Undo/redo; Select/Move/Rotate/Scale; grid snap; 5° angle snap; millimetres readout; editor/gates/report toggles; worst pipeline gate button; ribbon collapse | `app/src/ui/top.rs:228` |
| Stage ribbon | Every stage, collapsible/wrapped node buttons generated from registry; italic white-box entries and explanatory hover text | `app/src/ui/top.rs:305` |
| Scene Explorer | Resizable left panel, default 220, range 160–420; name filter; scene/name/stage/last-run sort; expandable object stacks; visibility/lock, color, name, report glyph, stage and elapsed last run | `app/src/ui/explorer.rs:30`, `:115` |
| Command Panel | Resizable right panel, default 300, range 250–560; six tabs; vertically scrolling content with reusable collapsible rollouts | `app/src/ui/panel.rs:14`, `:41` |
| Central viewports | Four tiles by default: Top, Front, Left, Perspective; draggable horizontal/vertical splitters; active viewport, maximize/restore; tile view/shading menus and context menus | `app/src/ui/viewports.rs:28`, `:534`, `:612`, `:644`; `app/src/viewport/layout.rs:7` |
| Empty-scene start panel | Centered foreground panel within viewport area: open demo, import mesh/scan, open saved `.vrn`; basic pipeline and millimetre guidance | `app/src/ui/viewports.rs:578` |
| Study time slider | Click/drag a frame thumb; previous/next buttons; frame/time label and sample-state hover guidance | `app/src/ui/bottom.rs:20` |
| Track bar | Tick marks, current frame marker, solved/failed/stale study sample markers and counts in hover text | `app/src/ui/bottom.rs:68` |
| Status bar | Mini listener and last log line; selection count; cook spinner/progress/Stop and stale warning, otherwise error/gate/tool prompt; XYZ cursor/transform fields; grid spacing; playback and navigation buttons | `app/src/ui/bottom.rs:225` |
| Optional Agent side panel | Resizable right panel, default 340, range 260–640; connection settings, chat/tool/status stream, multiline prompt, Run/Cancel, Apply/Undo, close | `app/src/ui/agent_chat.rs:132` |

### Menus and primary actions

- **File:** New, Open, Save, Save As, Trust Scene, Import Mesh, Export Selected, Exit. Export enablement checks a primary selection; the actual export uses only that primary object's displayed geometry, not a combined multi-object export (`app/src/ui/top.rs:120`; `app/src/state.rs:1355`).
- **Edit:** scene undo/redo; Undo View Change; cut/copy/paste selected nodes; delete; select all/none/invert; hide selection; unhide all (`app/src/ui/top.rs:152`). View redo exists as a hotkey even though it is not listed here (`app/src/hotkeys.rs:111`).
- **Create:** every registered type grouped by stage. **Modifiers:** types whose first input is not a report, disabled without an object selection (`app/src/ui/top.rs:18`, `:37`, `:55`). The Modify panel uses a stricter compatibility filter against the selected entry's available outputs (`app/src/ui/panel.rs:141`).
- **Pipeline:** Cook All, Replace Scene with Demo, Add Demo Copy; Gate Dashboard, Report Viewer, Agent Chat, Node Editor (`app/src/ui/top.rs:76`). Replace is protected by the unsaved guard; Add Demo Copy mutates the current graph and fits the view (`app/src/ui/mod.rs:327`; `app/src/ui/top.rs:83`).
- **Views:** maximize/restore, fit selected/all/all viewports, wire/shaded, edged faces, grid, turntable/trackball orbit, ribbon visibility, reset layout (`app/src/ui/top.rs:200`).
- **Help:** shortcuts, clean-room notice, Listener utility, About (`app/src/ui/top.rs:100`). No separate documentation browser or help search is created here.

### Explorer interactions

The filter searches names in each object's entire stack; it is not command search. Sort headers toggle back to scene order when clicked again; Last run sorts newest first. Click selects, Ctrl/Command-click toggles, double-click opens Modify, and clicking a child stack row selects its containing object and highlighted entry. Context actions are hide/unhide, isolate, lock/unlock, select and delete. Locks prevent viewport picking/transforms but the Explorer remains an explicit selection path (`app/src/ui/explorer.rs:44`, `:75`, `:94`, `:115`, `:171`, `:191`). There are no user-created folders, collections, object parenting controls or multi-column spreadsheet editing in this surface.

## 3. Command Panel tabs and their components

### Create

Stage combo; two-column Object Type buttons; selected object's Name and Colour and Parameters rollouts. Source nodes create objects, while input-taking nodes add to the selection. White-box types are italicized (`app/src/ui/panel.rs:76`). Name edits commit on loss of focus and reject duplicate/invalid names through state; a color picker edits the persisted display color (`app/src/ui/panel.rs:47`).

### Modify

Pin Stack holds the inspected object while selection changes. A text filter and compatible Modifier List offer recent entries first, stage grouping, click-to-add and Enter-to-add the first match. The top-first stack shows bypass toggles (disabled for base entries), highlighted entry, errors, extra-input count, white-box marker and shared-consumer count. Controls: Show end result, Make Unique for a shared entry, Remove/reconnect, Reset parameters, Preserve stack position (`app/src/ui/panel.rs:117` through `:286`).

The selected entry's rollout displays stage, node ID, help, external tool metadata, white-box badge, current error and matched “Next:” hint, generic parameters and optional report. A button opens the report in Report Viewer (`app/src/ui/panel.rs:289`). Extra inputs are explicitly delegated to the Node Editor (`:242`). No drag reorder of stack entries or direct editing of graph wires in this panel is implemented.

### Hierarchy

Upstream Pipeline tree, Parts tree derived from geometry attributes, and optional collapsed Seam datums. It shows face counts, labels/part IDs, parent hierarchy, seam/root pivots, cap/normal, unresolved parent and joint-feature counts. It is a readout; the UI does not offer reparenting, editable assembly constraints, joint authoring or movable pivots (`app/src/ui/panel.rs:359`, `:389`, `:420`, `:439`). Upstream tree leaves can change the current stack entry (`:372`).

### Motion

One Study sweep: enable driving from the slider, choose a graph node, choose a float/int parameter, set start/end values, see current frame/value. Frame range, 24/25/30/60 fps, 0.25/0.5/1/2/4 speed, Loop/Play once/Ping-pong, and four time formats are configurable (`app/src/ui/panel.rs:465`, `:534`; `app/src/timeline.rs:5`, `:24`).

This is a linear parameter sweep, not keyframe animation. `Study` stores only per-frame Solved/Failed/Stale status, not per-sample metric histories, geometry snapshots or comparison plots (`app/src/study.rs:24`, `:42`, `:80`). The frame driver writes one parameter and marks status when the current cook finishes (`app/src/ui/mod.rs:257`). It does not constitute a durable experiment/job database.

### Display

Active tile shaded/wire and edged faces; grid; view cube/compass visibility; compass north; four cube sizes. Color modes: object, deviation `dist`, temperature `temp_c`, RGB attribute `Cd`. Missing attributes retain object color. Hide selected/unselected and unhide all. Grid spacing/major interval/perspective extent/adaptive/subdivision controls; turntable/trackball navigation (`app/src/ui/panel.rs:599`; `app/src/viewport/mesh.rs:18`). View animation on/off is in the viewport View menu (`app/src/ui/viewports.rs:662`).

### Utilities

Seven utility selectors (`app/src/ui/panel.rs:668`):

- **Measure:** object bounds dimensions/center, area, points/primitives; distance between centers of the first two selected geometries. This is not point/edge/face snapping or an interactive dimension annotation tool (`:869`).
- **Reports:** all report-producing nodes with state and links to Report Viewer; Export all to CSV beside the scene or in untitled work folder (`:698`, `:779`).
- **Scene Statistics:** object/node/point/triangle counts, whether undo exists, renderer name (`:725`).
- **Listener:** command help, scrolling log, shared command input submitted with Enter (`:750`).
- **Units and Checks:** fixed units/up-axis information, node error count and first eight error links, failing-stage count, unknown types, Open Gate Dashboard (`:795`). This displays conventions rather than changing document units.
- **External Tools:** programs used by current scene, path drafts, mixed-path warning, Apply to all matching node parameters and per-node values (`:833`). It is not an installer, executable health probe, or global saved tool preferences page.
- **Clean-Room Notice:** same text used by the help window (`:770`).

## 4. Floating windows and transient dialogs

| Window/dialog | Existing behavior | Source |
|---|---|---|
| Node Editor | Resizable/collapsible 780 × 440 default. Arrange by dependency depth, Home resets pan; dot-grid canvas; typed colored ports, wires, errors, selection, white-box outline. Drag nodes; background/middle drag pans; click/Ctrl click selection; double-click/Edit in Modify; bypass/delete context actions; drag output→input; right-click input disconnect | `app/src/ui/node_editor.rs:86`, `:116`, `:196`, `:287` |
| Gate Dashboard | 620 × 420 default; worst overall/stage state; stage/node/metric/value/limit/margin table; expected-failure explanations; error hints; node links select containing object and open Modify | `app/src/ui/windows.rs:207` |
| Report Viewer | 460 × 380 default; report-node picker, title/state, shared metric grid and notes; Copy as JSON | `app/src/ui/windows.rs:311`; `app/src/ui/panel.rs:323` |
| Transform Type-In | F12, tool-specific title, Absolute and Offset XYZ fields; no-selection/tool guidance; mm/degrees/uniform scale percent | `app/src/ui/bottom.rs:188`; `app/src/typein.rs:13`, `:67`, `:105` |
| File browser | Open Scene, Save Scene As, Import Mesh, Export Selected, Choose File modes; custom egui browser, Up, editable directory, extension list, directories/files, filename, double-click/open/save/cancel; inline Replace/Keep confirmation | `app/src/ui/windows.rs:22`, `:56`, `:90`, `:356` |
| Unsaved Changes | Centered Save / Don't Save / Cancel before New/Open/demo replacement/Close; Save As can suspend and resume the pending action | `app/src/ui/windows.rs:447`; `app/src/unsaved.rs:6`, `:48`; `app/src/ui/mod.rs:321` |
| Trust This Scene? | Lists external actions/uploads and chosen write paths; Trust this scene / Not now; closable; File menu can reopen | `app/src/ui/windows.rs:170`; `app/src/state.rs:1130` |
| Keyboard Shortcuts | Scrolling current effective keymap, plus pan/orbit/wheel/context mouse gestures | `app/src/ui/windows.rs:142` |
| About Vernon | Version, product description, licence/dependency/font notice; nonresizable, noncollapsible | `app/src/ui/windows.rs:123` |
| Clean-Room Notice | Read-only text, 420 default width | `app/src/ui/windows.rs:135` |

These prompts are implemented with `egui::Window`, not a modal framework that visibly establishes input blocking (`app/src/ui/windows.rs:178`, `:458`). Runtime focus and interaction behavior requires separate testing. The file browser hides dot-prefixed entries; cannot create folders in its UI; an inaccessible directory produces an empty list (`app/src/ui/windows.rs:90`). Save As appends `.vrn` to bare names; export does not add a default extension (`:43`). Import extensions come from the IO registry; export offers STL, OBJ, PLY, 3MF (`:58`). No node-canvas zoom, box-select, minimap, node creation search, groups or comments is implemented in the inspected canvas (`app/src/ui/node_editor.rs:116`).

## 5. Viewport interaction inventory and rendering boundary

The application renders geometry and point clouds through `ViewportBackend`, passing `ViewParams` (camera, shading, edges, grid, overlay segments) and `DrawItem` (ID, mesh, color, selection). It reuses camera and nav-cube math from `vernon-render`. GPU uses offscreen depth-tested multisampled textures displayed through egui; CPU uses depth-sorted painter meshes (`app/src/viewport/mod.rs:20`, `:43`, `:64`; `app/src/viewport/gpu.rs:1`, `:83`; `app/src/viewport/painter.rs:1`, `:93`). Startup selects GPU when available; `VERNON_RENDERER=cpu` forces fallback and logs the backend (`app/src/ui/mod.rs:202`). Detailed renderer accuracy/performance belongs to the viewport specialist.

Existing user interactions (`app/src/ui/viewports.rs:728`, `:950`, `:999`):

- Press within a tile activates it; accent border identifies it. MMB pan, Alt+MMB orbit, wheel zoom about cursor. Turntable keeps Z up; trackball available. Orbiting a fixed orthographic view changes it to User.
- Click object selection, Ctrl/Command toggles, Alt removes; rectangle selection uses projected display-mesh centers, not full containment/intersection of object silhouettes (`:1044`, `:1168`). Object locks and selection lock have distinct effects.
- Select/Move/Rotate/Scale tools. Move free-drag follows view plane or gizmo axis; rotation uses horizontal drag, defaults to Z unless a handle picks an axis; angle snap is 5°; scale remains uniform (`:1076`, `:1132`). One drag is grouped into one graph undo step.
- Navigation cube offers face/edge/corner orientation, home, roll, neighbors; drag orbit and snapping; compass letters/ring; custom Front/reset Front; optional animated view changes (`:778`; `:214`, `:258`).
- Per-tile menus choose view kind/shading/edges and reset/fit/layout/grid/cube/compass/animation. Right-click offers tools, hide/isolate, fit/zoom rectangle, current Front, Delete and Properties (`:644`, `:862`).
- Scalar legend appears in the active tile for deviation/temperature; display-decimation note reports simplified objects (`:906`). Display meshes have 200,000 triangle/point thresholds (`app/src/viewport/mesh.rs:12`).

There is no source-observed viewport drawing mode for editable vertices/edges/faces, sketch curves, feature dimensions, boundary-condition handles, result probes, section planes, clipping planes, streamlines, per-part exploded animation or aerospace-specific overlays. Existing nodes may emit relevant geometry; this audit does not equate backend output capability with a dedicated UI workflow.

## 6. Complete default keyboard interaction map

Effective bindings load once from user `keymap.json`; the Shortcuts window lists overrides rather than only defaults. Global shortcuts stop when egui wants keyboard text input (`app/src/hotkeys.rs:285`, `:449`; `app/src/ui/mod.rs:623`). Default table: `app/src/hotkeys.rs:107`.

| Group | Defaults |
|---|---|
| Document/history | Ctrl+N New; Ctrl+O Open; Ctrl+S Save; Ctrl+Z scene undo; Ctrl+Y scene redo; Shift+Z view undo; Shift+Y view redo |
| Selection/clipboard | Delete; Ctrl+A all; Ctrl+D none; Ctrl+I invert; Ctrl+Shift+A similar type; Ctrl+X/C/V cut/copy/paste; X focus Explorer find |
| Tools | Q Select; W Move; E Rotate; R Scale; S grid snap; A angle snap; F12 type-in; Ctrl+Shift+N selection lock |
| View framing | Z fit selected; Ctrl+Alt+Z fit all in active tile; Ctrl+Shift+Z fit all tiles; Alt+W maximize/restore; Ctrl+W zoom rectangle; Alt+Home home; [ zoom in; ] zoom out |
| View/display | T Top; B Bottom; F Front; L Left; P Perspective; U User; F3 wire/shaded; F4 edges; G grid; Ctrl+R turntable/trackball |
| Visibility | Alt+H hide selected; Alt+U unhide all; Alt+I hide unselected; Alt+Q isolate/end isolate; Shift+G geometry category hide/show |
| Panels | M Node Editor; Ctrl+Shift+J Agent; 7 Scene Statistics |
| Playback | / play/stop; , previous frame; . next; Home start; End end |

The 22 **reserved, unavailable** shortcuts are explicitly recorded separately (`app/src/hotkeys.rs:256`): Alt+S snap cycling; Insert pivot-only; F5–F8 axis/plane constraints; -/= gizmo sizing; Space quad set lock; C camera view; F2 selected-face shading; Shift+F safe frames; Alt+X see-through; O adaptive degradation; Alt+Z zoom mode; I pan mode; Shift+H/L/C/S/W/P category toggles. Pressing one logs “not available ... yet,” rather than activating a hidden feature (`app/src/ui/mod.rs:665`). Do not list them as shipped functionality.

Some captions embed default shortcuts directly, while menu actions use `shortcut_for`; captions can therefore disagree with user rebindings (`app/src/ui/top.rs:12`, `:249`; `app/src/ui/viewports.rs:655`). Agent prompt submission advertises Ctrl+Enter but tests `modifiers.command` (`app/src/ui/agent_chat.rs:188`); platform behavior is unverified.

## 7. State, persistence, background work and safety behavior

| State/data | Existing persistence boundary | Evidence |
|---|---|---|
| Scene graph | Pretty JSON `.vrn`: nodes, parameters, positions, wiring and graph fields serialized through Graph. Action/run switches are forced off before saving and when loading | `app/src/state.rs:1221`, `:1260` |
| Scene display metadata | `ui` member stores schema version, per-node colors, hidden and locked sets, remembered stack entry per base | `app/src/state.rs:24`, `:1232`, `:1240` |
| Save | Atomic write; updates scene path/work root/relative path base; clears dirty and removes stale autosave | `app/src/state.rs:1300`, `:1383` |
| Crash copy | Dirty scene copied every 120 seconds to `scene.vrn.autosave`; untitled uses temp `vernon-untitled.vrn.autosave`; does not change file path/dirty | `app/src/ui/mod.rs:174`, `:750`; `app/src/state.rs:1318` |
| Key overrides | External JSON loaded at startup, warnings logged; portable marker uses `data/config`, otherwise platform config dir | `app/src/hotkeys.rs:421`, `:449` |
| UI session | Cameras/view history/front, splitters, panel selections/toggles, filters/sorts/pins, study definition/statuses, playback/time config, listener and agent transcripts are in-memory fields; not included in SceneUi serialization | `app/src/ui/mod.rs:117`, `:211`; `app/src/ui/viewports.rs:122`; `app/src/state.rs:24`, `:1221` |
| Agent connection | URL/model/key initialized from environment and edited in session. Key is masked and never saved by this UI; chat/proposals are in memory | `app/src/ui/agent_chat.rs:31`, `:47`, `:170` |
| Results | Cooked data/reports, per-node last-run times and logs live in AppState; last-run explicitly session-only | `app/src/state.rs:130`, `:137`, `:166` |

No eframe storage/save implementation appears in the inspected `eframe::App` implementation (`app/src/ui/mod.rs:738`), and app Cargo features do not enable eframe persistence (`app/Cargo.toml:25`). No recent-files/project launcher, recovery picker, saved workspace presets, document tabs or multi-document model appears in this UI tree. Crash files exist, but a first-class recovery flow is absent from startup (`app/src/ui/mod.rs:178`).

Graph undo uses serialized graph snapshots, with a bounded history, grouped operations and repeated same-key parameter edits coalesced within 1.5 seconds (`app/src/state.rs:251`, `:266`, `:276`). These snapshots do **not** include SceneUi: display color/hidden state are marked dirty but are outside graph undo (`app/src/state.rs:852`, `:857`). Graph undo absorbs untouched cached outputs, avoiding unnecessary re-execution (`:315`). View undo is separate per-tile history (`app/src/ui/viewports.rs:303`).

Cooking runs on a worker; the UI collects results, reports stale data and provides cancellation. Parameter edits trigger cooking; writer nodes are deferred while editing settles (400 ms), and file readers are polled for changes (one second) (`app/src/state.rs:170`, `:893`, `:962`; `app/src/ui/mod.rs:757`, `:783`). This is one document's cook state, not a queue of named solver runs with durable progress/history.

Opened files normalize types/names/ranges, report unknown nodes, turn off action switches, and trigger trust findings before external actions/uploads/chosen file writes (`app/src/state.rs:1240`, `:1291`). Clipboard copying includes selected nodes and their internal wires, strips secrets, and pastes fresh IDs/unique names with active switches disabled and trust handling (`app/src/scene_ops.rs:34`, `:151`, `:189`, `:210`). The UI says external wires are left out; copying an Explorer object alone does not copy its entire upstream stack (`app/src/ui/mod.rs:603`; `app/src/state.rs:369`).

Agent UI takes a private graph copy on a worker, streams assistant/tool/status lines, then applies a finished proposal as one graph undo step; Cancel may still leave a partial proposal available (`app/src/ui/agent_chat.rs:71`, `:101`, `:185`). The existing UI exposes no proposal diff, per-tool approvals or object-level accept/reject. Backend/tool safety details belong to the AI audit.

## 8. Reusable seams and concrete gaps for redesign planning

These are findings and candidate integration points, **not implemented new screens**.

1. **Preserve the document engine under a new layout.** AppState already concentrates selection, graph editing, modifier insertion, file operations, trust, undo and cooking. UI functions call these methods rather than reimplementing geometry. A shell redesign can retain these operations (`app/src/state.rs:113`, `:562`, `:584`, `:688`, `:707`; `app/src/scene_ops.rs:63`). The present monolithic `VernonApp` mixes document/session/presentation state; a persisted workspace model would require an explicit new schema.
2. **Reuse registry metadata for a contextual tool browser.** Type ID, stage, labels/help, ports, parameters, implemented/white-box/external-tool metadata already drive ribbon, Create, compatible modifiers and parameter widgets (`app/src/ui/top.rs:305`; `app/src/ui/panel.rs:141`, `:289`; `app/src/ui/params.rs:166`). Generic metadata does not yet describe workflow prerequisites, task completion or domain-specific operating modes.
3. **Reuse parameter widgets, strengthen composition.** ParamSpec supports float/int/unit drag values, bool action buttons, bool toggles, XYZ vectors, strings, paths with draft/commit and browse, enums; labels have help and Reset to default (`app/src/ui/params.rs:23`, `:109`, `:166`). No semantic grouping beyond one rollout, conditional visibility, rich curve/table editor, linked expression field or material/section editor is present.
4. **Reuse renderer contract and math.** ViewportBackend is an explicit seam; shared camera/nav-cube and app-independent layout/gizmo/grid/display-mesh modules can survive workspace restyling (`app/src/viewport/mod.rs:64`). Domain overlays, result probes and multi-result comparisons would need new data/UI contracts, not color changes alone.
5. **Reuse gate and report presentation.** `report_grid` is shared across Modify and Report Viewer; Gate Dashboard already links diagnostics to the edited node (`app/src/ui/panel.rs:323`; `app/src/ui/windows.rs:251`). Metric/gate margin/state exist, but report UI has no plotting, comparison, filtering/search, attachments, provenance browsing or validated-versus-advisory badge system.
6. **Audit state semantics while changing chrome.** Dashboard honors expected metric failures, while Explorer glyph and Report Viewer call raw `report_state`; these surfaces can display differing states for the same expected-failure report (`app/src/ui/windows.rs:276`; `app/src/ui/explorer.rs:16`; `app/src/ui/windows.rs:339`). This is a source-observed consistency risk, not a newly reproduced runtime bug.
7. **Keep command and shortcut foundations.** Action/chord table, config overrides, shortcut inspection and small listener language already exist (`app/src/hotkeys.rs:20`, `:304`; `app/src/listener.rs:6`, `:10`). The listener supports add/create, cook, select, delete, bypass, undo/redo, types/objects/help. It is not a command palette or general console, and X searches names only.
8. **Add engineering product structures deliberately.** No source-observed project overview, aircraft/assembly browser, material library UI, analysis setup wizard, boundary-condition editor, meshing workspace, durable run manager, result-comparison workspace, plot dashboard, export package workflow or collaborative review screen exists. These would be new product capabilities. The existing stage ribbon and generic nodes do not prove any of them already exist.
9. **Protect layout and accessibility during expansion.** Panel minima plus optional Agent and fixed-height/mostly horizontal status region can compete with central content at the minimum native window size (`app/src/main.rs:26`; `app/src/ui/agent_chat.rs:140`; `app/src/ui/panel.rs:18`; `app/src/ui/bottom.rs:225`). Accesskit is enabled and theme token contrast assertions exist, but no runtime keyboard-only/screen-reader/DPI success is claimed here (`app/Cargo.toml:25`; `app/src/theme.rs:140`).

## 9. Inspection coverage

The audit covered every app UI module: `ui/mod.rs`, `top.rs`, `explorer.rs`, `panel.rs`, `params.rs`, `node_editor.rs`, `viewports.rs`, `bottom.rs`, `windows.rs`, `agent_chat.rs`, `icons.rs`. Supporting state/interaction modules inspected: `state.rs`, `scene_ops.rs`, `hotkeys.rs`, `listener.rs`, `timeline.rs`, `study.rs`, `typein.rs`, `unsaved.rs`, `hints.rs`, `theme.rs`, `registry.rs`, `main.rs` and `app/Cargo.toml`. Rendering integration inspected at product/interface level: `viewport/mod.rs`, `layout.rs`, `gizmo.rs`, `grid.rs`, `mesh.rs`, `gpu.rs`, `painter.rs`. Backend algorithms, deep renderer internals, live AI, tests and visual design quality are intentionally owned by the other Gate 0 reports.

Evidence limit: this inventory establishes what code draws and connects. It does not establish visual quality at a particular DPI, successful graphics-device startup, correct mouse/focus behavior, current test pass counts, actual solver/model success, or aerospace engineering validity.
