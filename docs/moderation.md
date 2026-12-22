# Moderation

## In game

- Players can use `/report <player> <reason>` for another connected player. Provide 1–160 characters without formatting. The server accepts one report per reporter name every 30 seconds, including across reconnects.
- Admins can use `/obsidian staff on` or `/obsidian staff off` to subscribe to Watch and report notifications for their session. The existing `/obsidian alerts` shortcut toggles the same subscription. This grants no extra permissions.
- Admins can use `/obsidian reports` to see the five newest unresolved cases. Notifications may be grouped or dropped when a client is congested.

## Reviewing cases

Open the moderation view and inspect the reason, network latency, movement, active effects and position corrections. For recorded matches, follow the replay ID if the recording is available. The ID can outlive the recording.

Watch checks for unusual packet rates, click cadence, attack distance, aim, movement, knockback response and pitch. Each check has a ten-second cooldown per player. Gameplay flags are suppressed during teleport confirmation, death, spectating, celebration and at 350 ms latency or more. A latency jump of 100 ms, queue delay of 200 ms or tick gap over 200 ms also pauses movement evaluation briefly. Aim misses are only judged up to 200 ms of latency because the server cannot rewind targets further than that. Watch looks for repeated targeting, switching, timing, flight, bridging and item-use anomalies. Traffic spikes can still be recorded during these periods. A lag spike, an edge collision or a client mod may explain an alert.

Every report or flag starts open. Confirming or dismissing it records a review decision. Neither action sanctions a player. Apply a timed ban or mute separately to a connected player, with a reason and a duration between 1 and 43,200 minutes. Bans disconnect the player. Active sanctions can be revoked while the player is offline. Expiration uses the server clock. A separate permanent ban remains effective after a timed ban expires.

## Storage and privacy

The server keeps cases in `worlds/moderation.sqlite3`. Back up this database with the server stopped. Restrict access to trusted staff. There is no automatic deletion of case history. The dashboard snapshot includes the latest 64 records, up to 16 additional older open cases, and all active penalties. Review and revocation add audit records. Dashboard actions use a shared Dashboard attribution in this database.

Online sanctions follow the authenticated UUID. Offline sanctions follow the case-insensitive name, which can be changed or impersonated. These identity domains are separate. A database lookup error blocks the affected join or chat attempt and logs an error.

A case includes the player name, reporter or source, time and details. Evidence includes a snapshot and up to 40 movement samples taken 100 ms apart leading up to capture. A case can include the last 12 involved attacks and a replay position. Selecting a linked clip opens two seconds before the event when possible. The dashboard's replay viewer shows flags and reports for the open clip as marks on its timeline. They are read from the moderation database for signed-in moderators and are never written into the clip, since anyone with a replay ID can open it. Sample times are milliseconds since server start. Travel or a movement reset can shorten the sample window. The ring buffer stays in memory unless a case is recorded. No full chat transcript is captured by this module.


Use `/obsidian staff watch <player>` to receive alerts and spectate an active match invisibly. Use `/leave` to return. The dashboard shows recent violation levels per check and player. Each non-dismissed automated flag in the preceding 15 minutes contributes one point. Review older history in pages of 40.
