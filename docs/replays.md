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

Each viewer has a private copy of the arena template. Entering playback cancels open duel invitations. Client-only figures wear the default kit and swing on recorded hits. The server samples motion, aim, crouch, health and hit totals at 20 ticks per second. It keeps up to 48 markers, prioritizing kills and combos. Follow mode updates on acknowledged position corrections, so latency affects smoothness. Playback omits terrain changes, projectiles, individual equipment changes, chat, skin properties, account IDs and credentials.

## Operations

The archive worker writes `worlds/replays/<id>.json.gz` and a matching `.meta` summary. The newest 80 summaries populate the dashboard and in-game lists. Older IDs keep working. Monitor disk usage and archive both files together when retiring old clips. Anyone on the server who has the ID can view a clip including recorded names. Personal lists use display names.

The dashboard uses `GET /api/replay?id=<id>`. The response contains the summary plus `frames` in tick order. Each frame has a tick and one entry per participant in the summary's order. An entry is either null or `[x,y,z,yaw,pitch,hp,sneaking,hits]`. The reader rejects clips larger than 24 MiB compressed or expanded.

There are eight concurrent in-game viewing or loading slots and a bounded queue of 40 archive jobs. Disk failures and a full save queue are logged. A displayed ID may be temporarily unavailable while saving. A failed write or a crash before saving can leave an ID unavailable.
