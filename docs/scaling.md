# Scaling the simulation

## Tick ownership

The game thread remains authoritative for movement validation, inventory, combat, world edits, event order and outbound packets. After container updates, each tick rebuilds a compact roster of occupied worlds and a lookup from entity ID to player slot. Projectile broadcasts visit that world's subscribers. Temporary player swaps must be reversed before the next indexed lookup.

Player separation runs every fourth simulation interval and debug hitboxes every fifth. Each active world builds a snapshot of eligible bodies. Sorting by X and checking the Z interval narrows candidates before the exact vertical, sneaking and contact tests. Coincident centers use the player IDs for opposite impulses. A dense crowd in the same position can still require quadratic work. Combat reach checks are independent of this optimization.

With at least two worlds of 64 or more eligible bodies and multiple available logical cores, one additional scoped thread computes the largest world's contact results while the game thread processes the remaining worlds. Both operate only on owned snapshots. The game thread applies results after the join and clips motion against blocks. Smaller workloads avoid the thread launch. Per-world roster, contact and occupant vectors reuse capacity until the last player leaves.

## View and scheduled physics

The view starts at the configured per-world radius, bounded to 2–12 chunks. Each five-second server window at or above 42 MSPT adds one chunk of reduction, up to ten. Three consecutive windows below 28 MSPT remove one chunk of reduction. Intermediate windows reset the recovery streak. This leaves tick frequency, player input and melee processing unchanged.

Empty worlds skip scheduled block updates. Only occupied worlds with physics enabled and work due share the block budget. Fluid and gravity updates outside all current views return to the queue with a 20-tick delay. A player returning to such an area may see a short delay before the next update, especially with a backlog. A spectator can keep terrain active without acting as a physical obstacle.

## Chunk jobs

Arena templates use copy-on-write columns. The chunk workers prepare the section packets for an immutable column once across concurrent requests. A weak index allows active arenas that share the same column allocation to reuse the preparation. The index is capped at 4,096 entries and the per-world cache covers only the lobby center and managed arena centers. World transitions invalidate outstanding jobs. Before delivery, the simulation compares the prepared column with the current allocation and regenerates changed data. Removed overlays are discarded. Light revisions are checked independently.

## Verification

Run the Rust unit tests for the spatial sweep, radius hysteresis, deferred block updates and changes during chunk preparation. Compare identical release builds with the [local workload](load-test.md) and [profiler](profiler.md). Compare p95 tick duration, throughput, memory growth and the actual client update rate. A shared-spawn run primarily measures broadcast fan-out. To measure concurrent world simulation, use populated separate instances and examine the simulation stage. These mechanisms alone imply no specific player capacity.
