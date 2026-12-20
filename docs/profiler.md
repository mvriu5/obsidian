# Dashboard profiler

The local dashboard samples performance about once a second. SQLite writes and process queries run on background threads with bounded channels. Time measurements use the simulation thread's monotonic clock.

## Reading the numbers

- **Tick** measures the scheduled update from dashboard work through chunk streaming. Mean, nearest-rank p95 and maximum use the completed ticks in the sample window. A p95 over 50 ms raises an alert. The main loop's five-second MSPT includes other work such as inputs and saves, so the two measures can differ.
- **Stages** show wall time per tick and peak call time. Input events run outside the scheduled tick. Their total is divided by the tick count and their peak measures a single event.
- **CPU and RAM** describe the server process. CPU is normalized by available logical parallelism. Memory is the resident working set in MiB. Missing readings remain null. The growth estimate compares five-reading means near the beginning and end of approximately one minute, requiring 55 to 61 recent readings. Growth above both 64 MiB and 10% of current usage triggers a warning. A larger player population, map loads or allocator retention may explain this signal.
- **Player costs** measure elapsed time handling inputs, individual simulation steps and chunk streaming per tick. Other players affected by an input can contribute to the sender's time. This measures a subset of work and cannot attribute OS CPU cycles. Memory estimates include the inline player struct, name, world, profile and menu allocations and saved pre-match state. Network queues, allocator overhead and other nested allocations are excluded.
- **Arenas** aggregate players by current world at sample time, including spectators. Memory also includes the round struct and the coordinate and state payload of each edited cell. Cells may share cached storage. Do not sum estimates to infer process RAM.
- **Network** counts gameplay inputs and attempted player emissions. Rates measure packets and payload KiB per second before framing, compression and transport. Login, HTTP and disconnected sockets may produce different wire counts.

## History

The server stores complete minutes in `dashboard-metrics.sqlite3` in the working directory. Each insert expires samples older than 60 days. The dashboard receives at most 1,440 recent minutes and UTC daily aggregates. Historical comparisons cover the last seven or 30 UTC dates with the preceding equal window. The latest available date may be incomplete. Each series weights daily means by the count of valid minutes for that metric. Compare windows with similar player counts and activity.

Each timestamp marks the end of one interval in Unix seconds. CPU, RAM, traffic rates, player count, TPS and MSPT are sample means. Tick p95 uses all recorded ticks within each minute. Longer comparisons show the mean of minute p95 values. Offline gaps are preserved. No names, chat, addresses or packet contents are stored in this database.

An unavailable database or overloaded writer leaves live metrics available. The storage indicator reflects the latest load or write result. The current partial minute is lost on shutdown. Delete the database only while the server is stopped if you want to reset history.

## Diagnostics

- The tick list identifies the longest instrumented section in each of the latest 40 completed ticks. It measures elapsed time and can include OS scheduling delays. For individual functions within these sections, inspect a sampled profile.
- CPU flamegraphs accept a UTF-8 folded stack file. Each line contains semicolon-separated frames from caller to callee, one space and the integer sample count. For example, `obsidian;arena;simulation 245`. Use a CPU sampler on the target process, such as Linux perf with call graphs followed by stackcollapse-perf.pl. Build with symbols for meaningful names. Open the file in Profiler → CPU-Flamegraph. Parsing stays in the browser and the server never starts an external recorder. The file limit is 8 MiB, 256 frames per stack and 50,000 distinct paths. Click a frame to zoom.
- Subsystem estimates cover selected owned buffers and inline structures only. Edited arena cells count payload bytes. Profiler storage counts selected vector capacities, excluding nested JSON allocations. These values cannot be reconciled directly with resident process memory.
- A possible leak alert requires eleven contiguous minutes at the same mean population, nine increasing intervals, and growth above both 64 MiB and 10% of the starting value. Check cache warmup before investigating retained objects. The TPS warning uses the main loop's five-second rate below 18 TPS.
- Plugin callback durations on the simulation thread accumulate across calls between tick completions. A warning indicates a budget overrun. It does not terminate a callback. Peak and overrun counts use completed ticks. The displayed average divides total callback time in the sampling interval by completed ticks.
- Play traffic is grouped by direction and numeric packet ID. IDs outside 0–255 share one catch-all bucket. No payloads are captured.

## Version regression gate

`node tools/regression.mjs --self-test` tests the evaluator offline. To compare two completed runs with the same configuration use `node tools/regression.mjs baseline.jsonl candidate.jsonl`. A regression or invalid input exits nonzero. No arguments print help.

Only the explicit `node tools/regression.mjs --run path/to/baseline path/to/candidate` starts two sequential [loopback soak runs](load-test.md). It prints executable hashes, host information and report filenames. Use the same build settings, machine, Node version and background load. Each executable must support the current soak protocol. Each run uses 10 clients, two updates per second and three measured minutes. Retain the output together with both reports and repeat borderline results.

The gate compares sample medians. A drop in TPS above the larger of 3% and 0.5 TPS fails. Increases above the larger of the following relative and absolute tolerances also fail.

| Metric | Relative | Absolute |
|---|---:|---:|
| MSPT or sampled tick p95 | 20% | 0.5 ms |
| CPU | 25% | 2 percentage points |
| RAM | 15% | 32 MiB |
