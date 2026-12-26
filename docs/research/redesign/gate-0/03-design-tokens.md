# Gate 0 — visual identity and semantic tokens

Audit date: 2026-11-30. Branch: `codex/aerospace-workspace-redesign`.
Status: proposed contract for review; no application implementation, font acquisition or performance measurement in this report. Scope is the app's own source and the supplied brief. No proprietary reference material was consulted.

## Existing evidence

- `app/src/theme.rs:5–26` already centralizes surfaces, text, accent, status and axis colors. Current surface is `#262626`, background chrome `#1E1E1E`, raised `#333333`, viewport `#3A3A3A`, text `#E6E6E6` and accent `#F2C14E`; these are **existing**, not the requested palette.
- `app/src/theme.rs:29–73` installs egui default fonts, adds Hack as proportional fallback, forces dark mode and assigns widget styling. It also embeds unnamed background, selection, border, hover and active values. No custom text-style scale is assigned there. Existing spacing is 6×4 points, button padding 6×2 points and interaction height 20 points.
- `app/Cargo.toml:25` enables eframe `default_fonts`. Requested Space Grotesk, Inter and IBM Plex Mono are not registered by `theme.rs:30–36`; they remain future assets, not an installed capability.
- Theme-only replacement is insufficient. Literal chrome colors occur in `app/src/ui/top.rs:309–311`, `bottom.rs:32–71`, `panel.rs:212–214`, `icons.rs:255–270` and `node_editor.rs:119–127,240–284`. The custom icon button paints hover and selected states but has no explicit focus paint in `icons.rs:251–276`; keyboard behavior and accessible naming require the components audit.
- Fixed font sizes include 9.5 in `bottom.rs:96`, 10/10.5 in `panel.rs:72` and `node_editor.rs:267,298`, and 7/8-point lower bounds on orientation text in `viewports.rs:471,495`. Fixed margins/spacing also occur in `top.rs:230,315`, `explorer.rs:54`, `panel.rs:22` and `bottom.rs:302,322,358`. Scaling must include custom painter text and geometry, not only egui standard labels.
- Keep rendering semantics separate from chrome: `viewport/grid.rs:151–153` has literal grid colors; `viewport/painter.rs:129–186` uses white selection and geometry attribute colors. Node port types use their own palette (`ui/node_editor.rs:26–32`), while object colors come from scene state (`node_editor.rs:250–254`). A broad color substitution could destroy information.
- Existing contrast arithmetic and tests are in `theme.rs:76–132`. Their golden values describe the old palette; they are not evidence for the redesign. Existing `FAIL` is intentionally non-text while `FAIL_TEXT` is the label color (`theme.rs:19–23`); preserve that distinction semantically.

## Recommended contract

Use a single semantic token source owned by the theme specialist. Components consume roles rather than RGB literals. Introduce a small typed palette/typography/density interface in the eventual implementation; retain compatibility aliases until callers migrate. Alternatives are a constants-only palette swap (small initial diff, leaves inconsistent custom widgets) or separate palettes per panel (quick local work, duplicated accessibility rules). A shared semantic contract offers consistent states without a new rendering framework.

All values below are **proposed**. The five brief colors are exact and immutable unless the owner changes the brief.

| Role | Value | Contract |
|---|---|---|
| `background` | `#0C0E10` | Shell/backdrop; dark only |
| `surface` | `#15181B` | Primary panels, menus, dialog body |
| `surface_raised` | `#191D21` | Fields, cards, raised controls |
| `accent` | `#B7FF38` | Primary action, selected marker, focused outline; restrained area |
| `text_primary` | `#E8EDF0` | Main copy, labels, values |
| `text_secondary` | `#AAB4BD` | Supporting copy; still readable |
| `text_disabled` | `#78848F` | Disabled controls only; never explanatory copy |
| `on_accent` | `#0C0E10` | Text/icons over solid accent |
| `surface_hover` | `#242C33` | Enabled pointer hover; never implies selection |
| `surface_selected` | `#273820` | Persistent selection/pressed toggle fill; primary text |
| `border_subtle` | `#303A43` | Decorative separators only; not the sole control boundary |
| `border_control` | `#AAB4BD` | Identifiable field/control edge when no other boundary exists |
| `focus_ring` | `#B7FF38` | 2-point external ring, 2-point background gap; clipped areas must reserve room |
| `status_pass` | `#76D69B` | Verified pass only; independent of accent |
| `status_warning` | `#FFD078` | Warning/expected failure with explicit state label |
| `status_error` | `#FF8D86` | Error text/icon/outline |
| `status_info` | `#8CC8FF` | Informational state, not a success signal |

Do not recolor every pass lime. A selected row can simultaneously contain an error; retain both its accent selection marker and status badge. Focus is separate from selection and hover, including disabled selections. On a solid accent button use a dark separating gap and an outer text-primary ring if the lime ring would merge into the fill. Selection in editable text uses the selected fill and primary text; selected navigation also has a persistent marker and accessible selected state. Disabled controls lose hover/activation but retain labels; explain the disabling reason using secondary text outside the disabled styling.

Status presentation always combines text and a shape/icon. Keep `running`, `queued`, `cancellation requested`, `cancelled`, `failed`, `stale`, `unvalidated`, `unavailable` and `expected failure` distinct in language even where they share a color. Bind gate states to the existing report authority; a brighter badge must not strengthen an underlying claim. Define separate namespace roles for `axis_x/y/z`, viewport grid, geometry selection and graph port kinds. Their eventual values require viewport-specific review against arbitrary geometry; preserve existing scene attribute colors and X/Y/Z labels.

## Calculated contrast, not a visual acceptance claim

Local sRGB linearization and `(lighter luminance + 0.05) / (darker + 0.05)` arithmetic produced these rounded ratios. No tests or app execution were performed for this document.

| Foreground | Background | Ratio |
|---|---|---:|
| Primary text | Background / surface / raised | 16.39 / 15.11 / 14.37 |
| Secondary text | Surface / hover / selected | 8.46 / 6.72 / 5.96 |
| Accent | Surface / raised / selected | 14.74 / 14.02 / 10.39 |
| On-accent dark text | Accent | 16.00 |
| Primary light text | Accent | **1.02 — prohibited** |
| Pass / warning / error / info | Raised | 9.57 / 11.74 / 7.59 / 9.54 |
| Pass / warning / error / info | Selected | 7.09 / 8.70 / 5.62 / 7.07 |
| Disabled text | Surface / raised | 4.66 / 4.44 |

Target at least 4.5:1 for ordinary enabled text and 3:1 for essential graphical controls/focus boundaries. Disabled text does not meet ordinary-text target everywhere and is deliberately restricted to disabled controls. These calculations do not establish complete accessibility compliance: composited alpha, geometry underneath overlays, actual glyph size, focus visibility, scaling and keyboard operation still need rendered review. The three base surfaces are intentionally close in luminance; use layout, spacing and explicit boundaries where distinction carries meaning. Never rely on surface elevation alone.

## Typography and asset packaging

| Role | Proposed family | Size in logical points |
|---|---|---|
| Workspace/page title | Space Grotesk, medium | 24 / 20 |
| Section title | Space Grotesk, medium | 16 |
| Body/control label | Inter, regular | 14 |
| Supporting label | Inter, regular | 12 |
| Parameter values, metrics, units, logs, paths | IBM Plex Mono, regular | 13; logs 12 |

Use sentence case, restrained weight and no decorative tracking on working controls. Keep units explicit and preserve precision/formatting supplied by the application. Do not assume a font supplies tabular figures or every mathematical glyph; verify actual bundled files and rendered columns. Avoid synthetic font weights; egui family registration must explicitly select available font data for each role.

Until fonts are approved and bundled, resolve heading/body to existing egui proportional defaults and metric/log roles to the existing monospace default. Append existing fallback fonts for arrows, geometric symbols and missing glyphs rather than replacing the family wholesale. Check units (`°`, `µ`, superscripts), mathematical symbols, Unicode filenames and non-Latin input with real text. Named family strings alone do not install fonts.

Acquisition is a later gate. Verify each exact font file's authoritative upstream provenance, version, licence and redistribution terms before bundling; do not infer licensing from the family name. Retain original licence/copyright files and any reserved-name requirements, record source/version/checksum, and update package notices and licence inventory. `CLEAN_ROOM.md:62–66` already acknowledges bundled font licence exceptions, but does not approve these new files. Avoid OS font-path assumptions, network font loading or installation. Prefer a minimal approved set of static files registered once at startup; measure binary size/startup/atlas behavior before accepting additional weights. No new crate is required by this proposal.

## Density, motion and migration acceptance

Use logical points and the existing DPI mechanism. Proposed spacing scale: 4, 8, 12, 16, 24, 32; small icon/text alignment may use 2. Standard control height 32, compact expert mode 28; consistent panel padding 16 standard/12 compact, row gap 8/4, corner radius 4 and 1-point ordinary strokes. These are proposed defaults, not permission to shrink existing hit targets. Keep visible labels at 12 points or above in standard UI; zoomed graph/viewport annotations need a legibility strategy rather than shrinking required information to 7 points. Allow font scaling without fixed row heights clipping text, and test 100/125/150/200% desktop scaling.

Dark only. No blur, glass, animated gradients, glow, moving grids, ambient particles or pulsing status. Hover/focus may change immediately. If later transitions are justified, cap simple state fades at approximately 100 ms and provide reduced-motion behavior that makes them instantaneous. Do not add periodic repaint for chrome: existing activity repaint paths (`ui/agent_chat.rs:138`, `ui/mod.rs:762–789`) serve actual application work and need separate performance assessment.

After design approval, migrate theme definitions first, standard widgets second and custom painter controls last through their designated owners. Audit literals by purpose; keep test fixtures, user geometry colors and numerical colormaps outside blanket replacement. Acceptance requires state-matrix screenshots (idle/hover/focus/selected/disabled/error), contrast on actual rendered combinations, font fallback/scale checks, keyboard-visible focus and idle repaint/performance comparison. Existing contrast tests must be deliberately updated and extended to state backgrounds; their current old-palette goldens cannot remain the redesign's acceptance evidence. Required repository verification and app launch remain later implementation work under `AGENTS.md`; none is claimed here.
