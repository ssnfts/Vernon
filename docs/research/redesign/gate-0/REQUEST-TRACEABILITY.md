# Brief-to-evidence checklist

Date: 2026-11-30. A report records an audit or proposal; it does not mean a feature has shipped. Runtime outcomes belong to `baseline-results.json` and the gate summary. This directory is the Gate 0 deliverable only.

## Mandatory Gate 0 work

| Requirement | Evidence artifact / owning specialist | Acceptance boundary |
|---|---|---|
| Complete repository structure | `repository-files.txt`, `structure-summary.json`, `source-manifest.json`, 01 | All Git-tracked files at the baseline; generated build trees, proprietary installs and private agent state are not recursively exposed |
| Frontend/rendering framework | 01, 06 | Native egui/eframe and wgpu; no web route inventory invented |
| Every screen/component/route/interaction | 01, 04, 05, 06 | Existing one-workspace app, tabs/windows/menus/hotkeys and proposed destinations clearly distinguished |
| Backend/AI/integrations/pipelines | 07, 09, generated catalogue | Registry and owning code, including optional process and fallback paths |
| Implemented/partial/planned/unavailable | 02, 07, 09 | UI readiness, runtime health and numerical validation separate from registry flag |
| Dependencies/architecture/security | 07, 09, 10, 11, 12; shared contracts | Path/side-effect/permission findings tied to source; no claim of full penetration testing |
| Tests/performance baseline | `static-test-inventory.json`, `test-source-files.txt`, 06, 11, runtime evidence | Static attributes are not executed pass counts; missing UI timing/accessibility evidence remains explicit |
| Component/service reuse | 01, 04, 05, 06, 09 | Preserve one document, cook scheduler and renderer with bounded adapters |
| Local plans/specifications | 01, 02, 07, 09, 12 | Owning code prevails over historical plan status; no proprietary install inspection or unrequested remote transmission |
| Migration plan | `MIGRATION.md`, `SHARED-INTERFACES.md`, 12 | Incremental gates, rollback, compatibility and approval boundary |
| Dedicated local branch | Manifest and gate summary | `codex/aerospace-workspace-redesign` based on `1365ebc`; no push/publish/production overwrite |
| Twelve independent specialists | Reports 01–12 | Separate report ownership; bounded scheduling; no concurrent source writers |

## Product and quality requirements mapped to later gates

| Brief requirement | Planned gate / evidence owner |
|---|---|
| Exact graphite/acid green palette, dark-only, three requested fonts | Gate 1; 03 token roles/contrast, 04 components; actual fonts/licences and visual QA still required |
| Minimal viewport-first shell with all specified regions | Gate 2; 05 layout budgets, 06 viewport input/performance; keep expert graph and quad access |
| Balanced density and progressive disclosure | Gates 1–2, 5; 02/04/05; validate at native minimum size and DPI scales |
| All requested domain screens and states | Gate 5; 02 maps all 18 domains; unsupported capabilities remain explanatory states |
| Conversation, contextual copilot, bounded agents | Gate 4; 07 permission design; enforce at backend dispatch, not only presentation |
| Plans/assets/parameters/authorization/status/results | Gates 3–4; 07/10 and operation contract |
| Five stages Define/Prepare/Process/Review/Deliver | Gate 5; 08 evidence/freshness and orchestration; opening a step never certifies it |
| Only verified executable capabilities | Gates 1, 3–5; 09 capability preconditions and installation/run/validation distinction |
| Protected originals/versioned outputs/recoverable history | Gate 3; 09/10; prove source hashes unchanged; explicit filesystem rollback limits |
| Real processing events, no fake metrics/confidence/health | Gates 3–5; 06/07/08/10; use indeterminate state when totals are unavailable |
| Failure/interruption recovery | Gates 3, 5; 10; new run vs supported checkpoint resume made explicit |
| Keyboard/contrast/focus/custom shortcuts/reduced motion | Gates 1–2, 6; 03/04/05/11; native accessibility audit required |
| Identical asset/task benchmarks against baseline | Gate 6; 06/11 and migration protocol; no frame-rate claim from process survival |
| Component/integration/E2E/accessibility/security/visual testing | Gate 6; 11; existing coverage vs proposed harnesses separated |
| Critical parity, validated inspectable outputs and complete docs | Gates 6–7; 12 independent review; owner's completion criteria remain the release boundary |

## Non-deviations and recorded limits

The native architecture, computational engines, integrations, node IDs, examples and project data are preserved in Gate 0. No application, dependency, font or engine source changes are part of this evidence package. No other worktree was merged. The audit creates documentation and runs local verification only. Design approval is still required before the implementation phase; publishing is separately outside scope.

The request's full completion criteria apply to the redesigned application. They cannot be satisfied by this audit alone. In particular, source immutability, all three AI modes, durable operation/version records, the new shell, requested fonts, new domain screens and full native visual/accessibility/performance acceptance remain implementation work.
