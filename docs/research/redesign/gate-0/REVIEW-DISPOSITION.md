# Independent review dispositions

Date: 2026-11-30. Report 12 is retained as a historical independent review. This record identifies documentary corrections and future work; it does not claim source fixes.

| Finding | Gate 0 disposition | Remaining implementation acceptance |
|---|---|---|
| IR-01 revision lineage | Shared contracts, migration and wizard now distinguish unrelated revisions from an approved operation's expected ordered revisions. Private-graph Apply still compares the unchanged live base. | Concrete IDs/schemas, concurrent-edit behavior and stale/cross-document/planned-edit tests before new execution modes. |
| IR-02 manual edits | Immediate reversible manual edits remain immediate/undoable. AI promotion and filesystem/process/network effects need concrete scope; existing explicit intent can supply authorization without repeated confirmations. Implicit cooks are included. | One enforced policy across desktop, guide, agent, MCP and CLI effect routes. |
| IR-03 gate order | Gate 2 is explicitly presentation/navigation only until Gate 3 enforcement. Moving legacy controls must not expand execution scope or claim source protection/bounded autonomy. | Disabled/unavailable new actions and permission rejection tests before enabling them. |
| IR-04 originals vs delivery | Shared contracts, migration and report 09 now protect imported originals and their aliases. Node products stay under `ctx.work_dir`; explicit delivery replacement applies to derived destinations through a separate app operation. | Identity/collision enforcement, versions and unchanged-source hash tests; a broader original-editing policy requires separate design. |
| IR-05 canonical interfaces | Ownership and adapter boundaries are written before implementation; app integration is serialized. The report sketches are explicitly proposals rather than frozen Rust APIs. | Gate-specific implementation addendum must fix exact types, files, error semantics and persistence ownership before related source work. |
| IR-06 editor preservation | Report 05 now preserves actual node-canvas pan and report selection; it explicitly identifies node-canvas zoom as absent. | Preserve arrange/reset and current interaction behavior; zoom is not implied scope. |
| IR-07 performance ceilings | Migration describes 10% limits as proposed, noise-aware design criteria. Exploratory Gate 0 samples are separate from later paired UI acceptance. | Instrumentation, controlled repeated paired traces, variance and design approval; missing timing never passes. |
| IR-08 durable recovery | Gate 3 must define operation/output persistence and failure behavior before offering recoverable history; see requirements below. | Crash, disk-full, partial write, same-volume promotion, cross-volume delivery and recovery-discovery tests. |
| IR-09 one QA matrix | Migration and report 11 now agree: minimum 960×600/default 1600×960 logical sizes at 100/150/200%; three warmups and at least five alternating paired samples; relative 10% criteria beyond noise. Extra sizes/16.7 ms/100 ms markers are supplementary diagnostics. | Actual native execution and explicit approved exceptions after evidence. |

The Director explicitly took ownership of completed reports 05, 08, 09 and 11 for these narrow corrections; agents did not overwrite one another's active work. Root aggregate documents remain authoritative when specialist proposals are alternatives.

## Gate 3 durability requirements to specify before code

Use per-operation/per-attempt owned directories and explicit manifest/event schema versions. Distinguish prepared, partial, complete, validated and promoted artifacts; missing completion records never imply success. Establish what is durably written before an action begins and after it finishes, how an interrupted atomic manifest update is recovered, and how recovery discovers incomplete operations without rerunning effects.

Promotion within a filesystem may use a validated atomic replacement of a derived destination. Cross-volume delivery is copy → validate → deliberate destination replacement, with partial destination handling and original protection; it is not an atomic rename transaction. Disk-full or interrupted writes preserve earlier valid outputs and diagnostics, mark the new artifact partial/unpromotable and offer a supported retry with new attempt identity.

Retention must have explicit user-visible ownership, size and cleanup rules. No automatic deletion of imported sources, active attempts, checkpoints or the last accepted output. Cleanup must identify what will be removed and honor any relevant authorization. Ordinary graph undo must never be presented as reversal of external effects. Detailed retention defaults and manifest layout remain a Gate 3 design deliverable, not a completed recovery service.

## Runtime reconciliation

The final Gate 0 summary and machine-readable baseline artifacts own executed outcomes. Independent review did not run those checks. Full workspace results do not close missing native accessibility, visual regression, frame-time, clean-machine or redesigned-workflow acceptance. The branch is a reviewable audit/migration package, not a production redesign release.
