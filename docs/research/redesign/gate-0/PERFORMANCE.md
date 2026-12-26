# Gate 0 exploratory kernel measurements

Measured 2026-11-30 on unchanged source 1365ebc. One sample per case, dev profile, no warmup or controlled power/thermal state. All 12 returned exit 0 without timeout. These are kernel timings, not UI frame times, geometry quality validation or later paired acceptance. Environment and exact binary hash are recorded in runtime-environment.json and performance-results.json. Historical bench/baseline.json is unchanged.

| Case | Requested size | Actual elements | Wall seconds | Peak MiB |
|---|---:|---:|---:|---:|
| icp | 10000 | 10082 | 0.1444 | 22.33 |
| icp | 100000 | 100352 | 0.5313 | 80.84 |
| deviation | 10000 | 10082 | 0.0550 | 19.06 |
| deviation | 100000 | 100352 | 0.3542 | 80.70 |
| decimate | 10000 | 9800 | 0.0732 | 19.07 |
| decimate | 100000 | 99224 | 0.5156 | 57.57 |
| flatten | 10000 | 10082 | 2.9520 | 31.04 |
| flatten | 100000 | 100352 | 180.2571 | 205.25 |
| quad_remesh | 10000 | 9800 | 3.0891 | 61.68 |
| quad_remesh | 100000 | 99224 | 8.3302 | 147.93 |
| fea_solve | 10000 | 12960 | 2.8073 | 34.49 |
| fea_solve | 100000 | 103680 | 26.4058 | 196.21 |

Actual elements are triangles except native FEA, which uses tetrahedra. The benchmark field named peak_mb divides bytes by 1,048,576, so this table labels it MiB. Timed regions exclude fixture generation; registry/cook behavior follows crates/vernon-bench/src/perf.rs. No wall target from a different profile is applied to these samples.

The 100k flatten sample took 180.2571 s in this dev build. This establishes a measured development-profile limitation; it does not prove a regression against historical release measurements. UI frame/input/pick/idle/upload traces, repeated startup/task timings, release-profile repetitions and old/new paired comparisons remain unmeasured. Follow the canonical protocol in MIGRATION.md before performance acceptance.
