# Gate 0 — viewport and interactions

Date: 2026-11-30. Baseline supplied by Director: `1365ebc`, branch `codex/aerospace-workspace-redesign`. Scope: source audit and proposed migration only. Read `AGENTS.md`, `docs/HANDOFF.md`, `CLEAN_ROOM.md`, `SHARED-INTERFACES.md`, reports 01 and 05. No app launch, tests, implementation, network/model calls or commits were performed. Runtime behavior and performance remain unmeasured by this report. Source anchors are repository-relative.

## Recommendation and preserved boundary

Keep the native viewport, existing `ViewportBackend` contract and `RenderMesh` representation while report 05 supplies the viewport-first shell. The rail, document breadcrumbs, workflow stepper and context toolbar should allocate outer layout; floating AI and collapsible intelligence should host existing state through bounded, explicit interaction rectangles. Do not create another renderer, graph, camera model, selection owner or event loop.

`ViewportBackend` accepts one frame lifecycle callback, tile rectangle, `ViewParams` and visible `DrawItem`s; optional picking falls back to application ray picking (`app/src/viewport/mod.rs:43`, `:56`, `:64`). `ViewParams` carries camera, shading, edges, grid and overlay lines; `DrawItem` carries stable node ID, shared mesh, color and selected state. Preserve signatures initially. The shell can change available canvas bounds without changing geometry, shader, cooked output or validation semantics.

The viewport currently creates its own `CentralPanel` (`app/src/ui/viewports.rs:534`). Initially call it once after outer shell panels. A later extraction into a body accepting `Ui`/bounds must be handed to this owner explicitly and preserve the single `items()` call and one paint per visible tile. Renderer internals remain separately owned; this audit does not authorize their modification.

## Source-observed inventory

| Area | Current contract and limitations | Evidence |
|---|---|---|
| Backend choice | GPU when eframe supplies wgpu; `VERNON_RENDERER=cpu` selects painter fallback. Backend name exposes adapter/backend/MSAA in GPU mode | `app/src/ui/mod.rs:202`; `app/src/viewport/gpu.rs:41` |
| GPU rendering | Per-tile offscreen depth-tested multisampled texture, physical-pixel sizing from logical bounds × pixels-per-point, clipped egui image; grid/ground depth-tested | `app/src/viewport/gpu.rs:1`, `:111`, `:174` |
| Painter rendering | Projects display vertices on CPU, flat-shades and depth-sorts triangles; grid behind all geometry; shaded edges disabled above 60,000 total displayed triangles. No depth buffer, so it is a fallback with different visual limits | `app/src/viewport/painter.rs:11`, `:98`, `:110`, `:197` |
| Shading/color | App exposes shaded/wireframe plus edged faces. Color modes are object, deviation `dist`, temperature `temp_c`, RGB `Cd`; available scalar range drives active-tile legend | `app/src/viewport/mod.rs:27`; `app/src/viewport/mesh.rs:18`; `app/src/ui/viewports.rs:906`, `:931` |
| Display geometry | `RenderMesh` contains f32 positions, triangles, lines, dots, bounds, source-triangle count and optional colors/range. Display triangles are clustered above 200,000; point-cloud dots thinned above 200,000, while the position array is initially copied in full | `app/src/viewport/mesh.rs:9`, `:51`, `:108`, `:125` |
| CPU mesh cache | One mesh per terminal object, reused when geometry Arc identity and `ColorBy` match; cache removes missing objects/results. Hidden objects are skipped after cache preparation | `app/src/ui/viewports.rs:102`, `:350` |
| GPU cache | Stable node key; buffers rebuilt only when shared mesh identity/color changes or renderer mesh is absent. Previous-frame unseen meshes and unused tile targets are released | `app/src/viewport/gpu.rs:61`, `:88` |
| Renderer API | Separate geometry/buffer upload, versioned uploads, upload counter, mesh removal, viewport targets, rendering and click ID picking | `crates/vernon-render/src/renderer.rs:336`, `:359`, `:440`, `:736` |
| Quad/single | Four persistent tile cameras: Top, Front, Left, Perspective. Quad split ratios, gutter, active tile and maximize flag; maximization returns only the active rectangle and preserves remaining tile state | `app/src/ui/viewports.rs:28`, `:30`; `app/src/viewport/layout.rs:7`, `:31` |
| Navigation | Cursor-centered wheel zoom; MMB pan; Alt+MMB orbit; turntable/arcball. Fit selected/all, region zoom, view undo/redo independent of scene undo; short optional view transitions | `app/src/ui/viewports.rs:185`, `:303`, `:335`, `:950`, `:1017` |
| Navigation cube | Face/edge/corner views, Home, roll, neighbors, compass heading/ring, orbit drag and release snap; stored Front orientation and cube size/visibility | `app/src/ui/viewports.rs:212`, `:387`, `:778` |
| Selection | Click backend pick or ray fallback; Ctrl toggles, Alt removes, background clears. Locked objects excluded; selection-lock preserves selection. Rubber band selects projected object centers, not all contained/intersecting geometry | `app/src/ui/viewports.rs:1042`, `:1168` |
| Transform gizmo | Move/rotate/scale over selected unlocked objects; axis hits/world-scale screen handles. Transform nodes ensured through state, one undo group per drag; grid move snap, 5° angle snap, uniform scale clamp | `app/src/ui/viewports.rs:713`, `:1080`, `:1113`; `app/src/viewport/gizmo.rs:30`, `:88`, `:114` |
| Numeric precision | Camera target/orientation and interaction math use doubles; display mesh and GPU matrices are f32. Projection uses reverse Z; no inspected floating-origin system | `crates/vernon-render/src/camera.rs:129`, `:332`; `app/src/viewport/mesh.rs:110` |
| Overlay/readout | Grid, world axes/cube, active-tile border, selection brackets, transform lines, band/zoom rectangles, color legend and decimation warning occupy canvas | `app/src/ui/viewports.rs:741`, `:778`, `:906`; `app/src/viewport/gpu.rs:141` |

GPU selection is a synchronous click path: ID render followed by copy/map, device wait and receive (`crates/vernon-render/src/renderer.rs:736`, `:852`, `:894`). Preserve click-only use; hover-driven readback would introduce a new latency cost. Application ray picking uses the display mesh, including simplified geometry, with a four-logical-point tolerance converted to world units (`app/src/ui/viewports.rs:1049`). Do not present this as exact source-surface metrology or component selection.

## Input routing and overlays

The whole tile registers `Sense::click_and_drag`; any press inside activates it. Cube handling precedes tools, navigation runs before tools, and menus/legends are drawn later (`app/src/ui/viewports.rs:728`, `:736`, `:778`, `:859`, `:904`). Existing ordering is a preservation concern, not proof that a new overlay is safe. Wheel navigation checks `contains_pointer()` and reads smooth scroll (`:950`); a visually transparent overlay can still block or leak events.

Proposed routing requirements:

- Give toolbar, composer, intelligence drawer, menus and dialogs explicit hit rectangles and stable IDs. Invisible/empty overlay extent must pass through. Actual controls consume their input; scrolling Assistant or a drawer must not zoom the model.
- Route top modal → open popover/drawer → captured drag → viewport navigation/tools. Preserve drag ownership until release/cancel even when the pointer crosses chrome. Do not spawn an AI surface beneath a drag or change active tile from an overlay press.
- Suppress tool shortcuts during text/numeric editing using the existing shortcut path; restore focus to the invoker after closing overlays. Escape must dismiss the top transient context without silently canceling background work or discarding graph changes.
- Reserve safe positions for top tile menus/cube, lower-right legend, lower decimation notice and splitter gutters. Composer defaults to a bounded bottom safe area and can collapse/move; do not cover precision fields or Stop. Compute safe bounds from actual tile/canvas sizes and font/DPI, not screen constants.
- Keep read-only warnings noninteractive unless an explicit Details action exists. Show status with words/icons as well as color. Preserve the optional view-animation setting; add no permanent decorative motion or repaint timer.

Verify primary/middle/right press, wheel, modifier clicks, keyboard navigation and drag crossing each overlay edge in quad and single view. Include minimum window and increased font scaling, all four tiles, active cook, menus and dialogs. No current runtime result is claimed.

## Freshness, precision and task context

Existing results may be displayed while newer parameters cook. `cook_status()` derives stale from cooked/document revision; an older noncancelled job can apply results while only a matching revision becomes current (`app/src/state.rs:987`, `:1022`). `items()` reads the current display-node geometry without embedding a freshness field (`app/src/ui/viewports.rs:350`). New chrome must label displayed results as stale/updating using authoritative state; never imply that visible geometry validates the current parameters. Stopped, failed, missing output and stale output need distinct wording. Do not blank useful older geometry solely for visual tidiness.

A stepper change must not implicitly choose a different display node, fit cameras, recook or change selection. If a deliberate task action changes inspection/display, show the object, stack entry and end-result state and preserve expert access. Returning from Review/Assistant must retain cameras, active tile, split ratios, shading, selection and view history. AI geometry proposals require explicit document commands and revisions; a suggestion overlay is not a cooked output.

Lengths remain mm and Z up; temperature and deviation legends retain °C/mm. Transform numeric entry remains the accurate path, while cursor status reports a construction-plane point (`app/src/ui/viewports.rs:771`), not a measured surface point. Display simplification, object-center band selection and f32 rendering must be disclosed wherever task precision depends on them. Large-offset/small-feature cases need baseline checks before precision claims or a floating-origin change. No unit conversion or source resampling belongs in the shell.

## Performance evidence and proposed identical-asset protocol

Current instrumentation is limited: renderer `upload_count()` is a cumulative cache-test counter (`crates/vernon-render/src/renderer.rs:359`); GPU smoke source asserts versioned upload behavior (`crates/vernon-render/tests/gpu_smoke.rs:124`). Cook status exposes elapsed job seconds/progress (`app/src/state.rs:993`), not viewport latency. The inspected viewport paths have no recorded p50/p95 frame times, CPU/GPU timing split, pick latency, memory baseline, task timings or app-level upload dashboard. No FPS or acceleration claim follows from these source structures.

The frame already repaints during playback, brief view transitions and scheduled cook/file checks (`app/src/ui/mod.rs:761`, `:785`; `app/src/ui/viewports.rs:550`). On every painted tile it rebuilds grid geometry and calls backend paint (`:744`, `:769`); GPU mesh caching does not mean static frames avoid drawing. Preserve these costs initially. Shell-only interactions must not create a new mesh Arc, change geometry/color, trigger a cook, duplicate tile rendering or add continuous decorative repaint. Some target reallocations on genuine resize/maximize are expected; distinguish them from mesh uploads.

Proposed benchmark, executed later by the Director/quality owner with approval for instrumentation:

1. Freeze baseline/redesign commits, release profile, GPU/driver/backend/MSAA, power mode, display resolution/DPI/font scale, window size and background load. Record all settings and raw traces. Separate cold start from warmed interactive runs.
2. Use the exact same input bytes and `.vrn` documents on each revision; record hashes, units, bounds, source/display triangle/point/object counts, attribute/color mode and camera poses. Include shipped demo; small mesh; representative dense scan; >200k triangles; >200k cloud points; multi-object/branch scene; colored scalar result; large-offset small feature. Use only approved local/generated assets and no external solver/model/network.
3. Run both GPU and forced CPU, quad and single, 1600×960 and 960×600, normal/increased DPI. Control tile pixel dimensions for renderer comparisons; separately compare actual usable canvas area under each shell. Do not attribute a smaller viewport's lower cost to renderer optimization.
4. Warm caches, then repeat a fixed script: 30 s idle; 10 s orbit/pan/zoom; 20 fixed clicks including thin geometry/cloud; box select; fit/undo view; gizmo drag plus numeric correction/undo; shading/color change; maximize/restore; open/close intelligence and composer; edit one parameter and observe stale→current; cancel only a bounded local task. Run at least five paired repetitions in alternating order.
5. Capture frame interval p50/p95/p99 and stalls, event-to-visible-response latency, click/readback latency, CPU/RAM/GPU allocation where available, upload/mesh-build/render/target-reallocation counts, cook counts, idle frame count and actual canvas area. Record cold load and first-result latency separately. Mark unavailable metrics explicitly; do not invent GPU timings from CPU submit duration.
6. Time identical user tasks: import/frame/inspect, find/select object, transform exact mm/degrees, inspect warning/report, recover after wrong action, return to quad and export through existing commands. Record success, wrong picks, accidental camera/graph actions, clicks/keystrokes, undo/recovery and median completion time; compare first-use and practiced users separately.
7. Acceptance: zero lost commands/wrong-unit edits/input leakage/new shell-only mesh uploads or cooks; same geometry/report/selection outcomes; no unexplained idle repaint increase. Set numeric frame/latency budgets from measured baseline before implementation approval. Treat repeated p95 regressions beyond measured run variance as a stop condition pending investigation, not a reason to lower fidelity or change assets.

This report establishes a protocol, not a passed baseline. Required workspace checks and observed app launch remain Director-owned Gate evidence; no performance numbers were measured here.

## Migration and rollback

First relocate outer chrome with the same backend and viewport body. Then introduce bounded overlays and safe-area layout under coordinated owner handoff. Only after measured parity consider renderer optimizations or richer selection as separately scoped changes. Keep the legacy/new shell switch on the same `VernonApp`/`AppState`; reverting presentation must retain graph/results, running work, cameras, caches, undo and permissions. Stop promotion on stale-as-current presentation, hidden precision controls, pointer leakage, lost quad parity, duplicate rendering, cache churn, or unmeasured performance claims.
