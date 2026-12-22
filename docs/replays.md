# Practice replays

Practice starts recording at the countdown. At the end of each round the server queues a compressed clip and displays its ID to participants and spectators. Give a friend the complete command `/replay <id>` to watch the same match independently. The older `/obsidian replay` alias also works.

| Command after `/replay` | Action |
|---|---|
| `list`, `last` | Show up to five recent personal clips or open the newest one |
| `<id>` | Open a clip by its 16 lowercase hex digits from outside a match or queue |
| `pause`, `play` | Freeze, resume or restart from the end |
| `step -1`, `step 1` | Step backward or forward by ticks and pause |
| `seek 12.5` | Jump to 12.5 seconds from countdown start |
| `speed 0.25`, `0.5`, `1`, `2`, `4` | Set playback rate |
| `camera One`, `camera overview` | Follow a participant's position and viewing angles or return to the elevated camera |
| `next`, `prev` | Pause at a highlight |
| `share` | Print the active or latest personal replay command |
| `stop` | Cancel a load or leave playback. During playback `/leave` works too |

Each viewer has a private copy of the arena template. Entering playback cancels open duel invitations. The server samples motion, aim, crouch, health and hit totals at 20 ticks per second. It keeps up to 48 markers, prioritizing kills and combos. Follow mode updates on acknowledged position corrections, so latency affects smoothness.

Version 2 clips include the following details.

* Confirmed block changes, including water and lava levels, are applied to the original arena type without running a second fluid simulation.
* The server tracks projectiles and drops by entity ID. Spawns, movement, fishing hook targets and removal are replayed in the viewer's world.
* Player inventory snapshots preserve the selected slot, armor, stack counts, durability and enchantments. The followed player's inventory is presented to the client without overwriting the viewer's saved items.
* Combat events include damage, impulses, swings, hurt animation, item use and blocking. Potion effects, impacts, particles and sounds use their recorded gameplay data.

The archive contains game state sampled on server ticks. A projectile that spawns and disappears between samples has launch and removal events in the same tick. Visuals and sounds may vary by client. Old clips still use the original motion track, default kit and hit-based swings. No clip includes account IDs, authentication properties, chat or lobby inventory.

## Operations

The archive worker writes `worlds/replays/<id>.json.gz` and a matching `.meta` summary. The newest 80 summaries populate the dashboard and in-game lists. Older IDs keep working. Monitor disk usage and archive both files together when retiring old clips. Anyone on the server who has the ID can view a clip including recorded names. Personal lists use display names.

The dashboard uses `GET /api/replay?id=<id>`. The response contains the summary plus `frames` in tick order. Each frame has a tick and one entry per participant in the summary's order. An entry is either null or `[x,y,z,yaw,pitch,hp,sneaking,hits]`. `GET /api/cases?replay=<id>` returns the moderation marks for a clip and requires at least the moderator role. The reader rejects clips larger than 64 MiB compressed or expanded.

Version 2 adds `events` with `tick`, `kind` and `data`, plus `keyframes` every 100 ticks. Each keyframe contains persistent state through its tick, relative to the map template. To seek, select the last keyframe at or before the destination, apply only subsequent state changes through that tick and read its player frame. This skips earlier one-shot sounds and animations. Archives are server-owned files and should remain writable only by trusted operators.

There are eight concurrent in-game viewing or loading slots and a bounded queue of 40 archive jobs. Disk failures and a full save queue are logged. A displayed ID may be temporarily unavailable while saving. While a game is running, the worker appends incremental checkpoints to `<id>.partial` every five seconds. At startup, complete journal entries can recover an interrupted match as a clip with `partial: true`. The tail after the last successful checkpoint can be lost. A normal save removes the journal.
