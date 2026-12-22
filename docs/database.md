# Practice database worker

Practice opens two SQLite connections to `worlds/practice.sqlite3` in WAL mode. The arena migrates the schema once at startup. A dedicated thread named `practice-db` then owns the second connection.

- The arena captures both inventories and combat stats before releasing the match. The worker commits both players, Elo changes, history and the optional replay reference together. A single FIFO keeps rating calculations in submission order.
- Chat requests for profiles, friends, history, leaderboards, trends, seasons and rewards share that queue. A profile query submitted after a match observes its committed result. The arena admits one pending query per session and up to 64 at once.
- On each Practice tick, the arena applies completed results, checks the session ID and profile key before sending messages, and invalidates the HUD cache after a successful commit. Players with pending results must wait before entering the queue again.
- Immediate kit layout operations, matchmaking lookups, menus and HUD cache misses still use the arena connection. SQLite lock waits are configured for 25 ms there and 2 seconds on the worker.

## Overload and shutdown

The queue holds 128 jobs. Excess queries receive a busy message. If the queue fills with writes, match submission waits for capacity. A failed transaction is logged, reported to connected participants and surfaced by the next flush. An unsuccessful write is not replayed automatically.

Save barriers, direct SQLite backups and season changes wait for earlier jobs. Shutdown joins the worker. A forced process exit can lose jobs still in memory. Do not copy the main SQLite file alone while the server is running as committed data can still be in the WAL.

## Crash test

`node tools/crash-test.mjs [exe]` kills a disposable server without warning during a match, right after an announced result, at five moments of a save and after a ban. The next start must keep the personal inventory, the result, a complete old or new profile, the ban and the replay up to its last five-second checkpoint. Changes since the last save are lost. The test cannot simulate a power failure.
