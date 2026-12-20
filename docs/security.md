# Security and recovery

## Startup and shutdown

Use a separate working directory per server. The game holds an OS file lock on `worlds/.obsidian-session.tmp` while it runs. A second instance cannot take that lock. A normal shutdown clears the marker contents. The operating system releases the lock after a process crash. Never remove the marker to work around an active lock.

Before gameplay starts, the server opens each existing Practice, moderation and dashboard metrics database without creating missing files, runs SQLite integrity and foreign key checks and refuses startup on errors. SQLite can finish a pending journal during this check. Existing zero-byte databases are treated as damaged. Preserve the affected database and its journal or WAL files, stop all writers, and restore the corresponding data from a verified snapshot. Check the original file paths and available space before the next start. Keep access policies and secrets backed up separately.

An interrupted session generates a report under `crash-reports/` on the next startup. The storage layer handles pending save checkpoints. Reconnect after startup to load persisted player data. In-memory packets, partially processed clicks and TCP connections do not survive a process restart.

## Watchdog

A separate thread checks the simulation heartbeat every second. A gap of ten seconds generates a diagnostic report with the current phase, tick, elapsed time, player count and packet count. At sixty seconds it requests a clean shutdown. The watchdog never writes world data or forcibly kills a thread. A permanent deadlock can still require intervention. The panic report includes the heartbeat details and a backtrace. Keep these reports private.

## Delegation

Keep public servers in online mode. Use only a trusted local proxy for forwarded identities. Offline names can be impersonated, including in Lab, so never expose an offline listener through untrusted forwarding. The existing operator list and local administrator option grant broad access independently of roles.

An optional `permissions.toml` alongside `obsidian.toml` grants individual capabilities without promoting anyone to operator.

```toml
[roles.observer]
allow = ["performance", "worlds"]

[roles.moderator]
inherits = ["observer"]
allow = ["staff", "plugin.stage.use"]

[roles.trainer]
inherits = ["observer"]
allow = ["debug", "hitbox"]
deny = ["worlds"]

[players]
Alex = ["moderator", "trainer"]
```

Alex can use staff notifications, report review listings, performance, debug and hitbox commands. The inherited denial removes `worlds` across both roles. Multiple parents and multiple player roles are supported. Player names are case-insensitive, role names and capability strings are exact. Unknown nodes, duplicate player spellings, missing parents and cycles reject the policy. There are no wildcard grants. The policy supports up to 64 roles, 256 KiB of TOML and 65,536 resolved grants.

Core capabilities map to their `/obsidian` command of the same name. The available keys are `performance`, `worlds`, `entities`, `plugins`, `debug`, `combat`, `hitbox`, `staff` and `reload`. The `staff` grant also covers `reports` and `alerts`. The `reload` grant includes `rollback` and can activate changes to operator lists and plugins. Treat it as highly privileged. Plugin capabilities use `plugin.<id>.<key>`. A plugin's explicit `perm_<key>` setting takes precedence. Dashboard accounts and tokens are separate from in-game roles.

## Configuration changes

1. Keep a private copy of the current configuration. Finish live duels before reloading.
2. Edit the configuration and run `/obsidian reload` or console `reload`. Configuration, permissions, world changes, access rules and plugin loading are checked before the live settings are replaced. Rejected changes stay on disk for correction. Network, view distance and Practice activation changes require a restart.
3. To undo an accepted main configuration change during this process, use `/obsidian rollback` or console `rollback`. Rollback validates the previous accepted `obsidian.toml` and atomically replaces the main file. It refuses to overwrite subsequent manual edits. The previous version is kept in memory only. Access, role and plugin files are read again from disk. Rollback does not restore removed terrain, queues, plugin state or earlier permissions files.

## Inventory

The server validates the window, revision, prediction structure and available slots. It handles regular clicks by reconciling every changed stack, the cursor and any pending drop by exact item identity and quantity. A discrepancy restores the previous inventory and rejects the action. Crafting rechecks the recipe from the live input grid before granting output. A stale preview is replaced without yielding an item.
