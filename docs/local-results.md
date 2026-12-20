# Local network benchmark

Obsidian 0.30.0 on Windows x64, Ryzen 7 5700X, 16 logical processors and 32 GiB of installed memory. The release executable's SHA-256 is 543cc0bd93914887a4dff351a4e276bd58b6a2c6e320912e69b4f58de0179492.

Each run lasted three measured minutes after clients joined and warmed up. The Node.js driver sent approximately two orientation updates per client per second. Players stayed in one shared neutral world with view distance 3, compression threshold 256 and no Practice matches. Both complete runs provided 18 samples at roughly ten-second intervals.

| Clients | Mean TPS | Mean MSPT | Sampled peak tick (ms) | Mean CPU (%) | Mean RAM (MiB) | Sampled peak RAM (MiB) | Relay p95 (ms) | Traffic (KiB/s) | Disconnects | Corrections | Read retries |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 25 | 20.00 | 0.96 | 13.86 | 0.27 | 20.8 | 21.5 | 2.1 | 16.0 | 0 | 0 | 1 |
| 50 | 19.96 | 2.29 | 39.57 | 0.95 | 25.2 | 25.9 | 15.9 | 60.7 | 0 | 0 | 0 |

CPU is the server process share across all logical processors. RAM is the server working set. Client and driver resources are excluded. Relay latency times one receiving peer for each sender over loopback. Traffic combines bytes read and written by all clients. Short sampling windows can miss spikes.

An earlier 25-client attempt stopped after five samples because an HTTP metrics request failed. Its data is excluded. The repeat used bounded telemetry retries. The 50-client run used the same executable and workload with the original single-attempt reader. These figures do not predict duel capacity, internet latency or long-term memory growth. See the [reproduction instructions](load-test.md).
