# Local network benchmark

Obsidian 0.30.0 on Windows x64, Ryzen 7 5700X, 16 logical processors and 32 GiB of installed memory. The release executable's SHA-256 is 543cc0bd93914887a4dff351a4e276bd58b6a2c6e320912e69b4f58de0179492.

Each run lasted three measured minutes after clients joined and warmed up. The Node.js driver sent approximately two orientation updates per client per second. Players stayed in one shared neutral world with view distance 3, compression threshold 256 and no Practice matches. Both complete runs provided 18 samples at roughly ten-second intervals.

| Clients | Mean TPS | Mean MSPT | Sampled peak tick (ms) | Mean CPU (%) | Mean RAM (MiB) | Sampled peak RAM (MiB) | Relay p95 (ms) | Traffic (KiB/s) | Disconnects | Corrections | Read retries |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 25 | 20.00 | 0.96 | 13.86 | 0.27 | 20.8 | 21.5 | 2.1 | 16.0 | 0 | 0 | 1 |
| 50 | 19.96 | 2.29 | 39.57 | 0.95 | 25.2 | 25.9 | 15.9 | 60.7 | 0 | 0 | 0 |

CPU is the server process share across all logical processors. RAM is the server working set. Client and driver resources are excluded. Relay latency times one receiving peer for each sender over loopback. Traffic combines bytes read and written by all clients. Short sampling windows can miss spikes.

An earlier 25-client attempt stopped after five samples because an HTTP metrics request failed. Its data is excluded. The repeat used bounded telemetry retries. The 50-client run used the same executable and workload with the original single-attempt reader. These figures do not predict duel capacity, internet latency or long-term memory growth. See the [reproduction instructions](load-test.md).

## Combat load

Measured on 22 December 2026 on the same machine with `tools/combat-benchmark.mjs`. Players fight real duels across all 14 kits with mixed skills and styles. "Before" is commit fde327a. "After" is the working build with the dashboard and moderation changes. One-minute runs with 50 clients alternated between both builds, three each. All values are milliseconds.

| Build | Mean MSPT | Highest p95 per run | Peak tick per run | Dashboard stage |
| --- | --- | --- | --- | --- |
| Before | 3.05, 2.56, 2.56 | 7.34, 5.45, 7.61 | 8.28, 7.20, 10.64 | 0.76, 0.61, 0.65 |
| After | 2.59, 2.38, 2.23 | 4.64, 3.48, 3.86 | 5.20, 3.89, 5.04 | 0.41, 0.33, 0.36 |

One earlier pair outside this series showed the reverse, with 2.50 before and 3.79 after. Single runs are not enough to compare builds.

A one-minute run with 25 clients measured 1.85 MSPT, a peak of 4.8 ms, 0.7% CPU and 57 MiB at most. Over ten minutes, 50 clients completed 429 matches and 123 arena reuse checks at 20.00 TPS and 2.50 MSPT, with a 10.2 ms peak and about 1 MiB/s sent. Memory rose from 54 MiB to around 100 MiB in four minutes, then stayed between 95 and 110 MiB. This does not replace a test over several hours.

Two repeats of the ten-minute run are not used for performance. They peaked at 99.7 ms and 335 ms. During the second, total machine load was logged at 80 to 100% for most of the run while the server used 1.4%. The first showed similar slowdowns across all stages, but machine load was not recorded.

The first ten-minute run raised three Aim flags against one test player. The driver sent attacks while its crosshair was off the target, which a game client does not do. After fixing the driver, both repeats and a two-minute run with 150 ms latency, 60 ms jitter and 8% simulated loss raised no flags. The performance runs above used the driver before that fix.
