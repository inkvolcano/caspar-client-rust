# Performance history

Written by `perf-gates history` on every push to main and every nightly run (`.github/workflows/perf.yml`). Medians; see `docs/performance-gates.md`.

| When (UTC) | Run | Commit | `startup_first_frame_ms` | `startup_rundown_2000_ms` | `coldstart_first_frame_ms` | `coldstart_servers_ms` | `coldstart_library_ms` | `rundown_open_2000_ms` | `library_load_10k_ms` | `library_read_10k_ms` | `osc_50hz_dropped` | `osc_50hz_cpu_ms_per_s` | `idle_cpu_percent` | `idle_rss_mb` | `idle_rss_growth_mb` | `idle_long_frames` | `frame_allocs_idle` | `frame_allocs_scroll` | `frame_allocs_osc` | `client_binary_mib` |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2026-12-24 10:24 | nightly | 94bc201 | 129 | 214 | 161 | 155 | 265 | 49.7 | 47.8 | 8.67 | 0.00 | 15.0 | 34.9 | 217 | 11.1 | 0.00 | 6240 | 7097 | 8710 | 62.1 |
| 2026-12-23 15:11 | main | 94bc201 | 156 | 257 | 196 | 189 | 357 | 55.6 | 56.7 | 10.9 | 0.00 | 18.0 | 44.2 | 206 | 0.01 | 0.00 | 6166 | 7014 | 8608 | 62.1 |
| 2026-12-23 15:01 | main | 5e7b078 | 110 | 189 | 135 | 129 | 245 | 38.0 | 33.8 | 6.60 | 0.00 | 8.01 | 30.0 | 211 | 0.03 | 0.00 | 6229 | 7086 | 8697 | 62.1 |
| 2026-12-23 10:15 | nightly | c397cbb | 146 | 239 | 186 | 182 | 340 | 46.0 | 54.1 | 11.5 | 0.00 | 15.0 | 43.0 | 216 | 9.91 | 0.00 | 6167 | 7018 | 8616 | 62.1 |
| 2026-12-22 13:45 | main | c397cbb | 95.7 | 162 | 120 | 116 | 210 | 29.8 | 35.6 | 7.53 | 0.00 | 10.0 | 31.7 | 209 | 0.03 | 0.00 | 6226 | 7081 | 8688 | 62.1 |
| 2026-12-22 10:41 | nightly | ebc19d5 | 150 | 253 | 194 | 190 | 356 | 54.6 | 59.0 | 11.0 | 0.00 | 17.0 | 43.3 | 217 | 9.97 | 0.00 | 6204 | 7060 | 8649 | 62.1 |
| 2026-12-22 10:27 | main | f1d8759 | 149 | 249 | 187 | 183 | 320 | 52.0 | 58.3 | 11.7 | 0.00 | 18.0 | 43.1 | 208 | 0.01 | 0.00 | 6168 | 7017 | 8617 | 62.1 |
| 2026-12-22 04:57 | main | ebc19d5 | 119 | 209 | 139 | 134 | 253 | 45.0 | 35.3 | 6.72 | 0.00 | 12.0 | 30.3 | 209 | 0.03 | 0.00 | 6234 | 7094 | 8704 | 62.1 |
