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

The server keeps the latest 1,440 complete minute aggregates in `dashboard-metrics.sqlite3` in the working directory. Compare windows with similar player counts and activity. Each timestamp marks the end of one interval in Unix seconds. CPU, RAM, traffic rates, player count, TPS and MSPT are sample means. Tick p95 uses all recorded ticks within that interval. Offline gaps are preserved. No names, chat, addresses or packet contents are stored in this database.

An unavailable database or overloaded writer leaves live metrics available. The storage indicator reflects the latest load or write result. The current partial minute is lost on shutdown. Delete the database only while the server is stopped if you want to reset history.
