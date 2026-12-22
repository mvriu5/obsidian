# Operating the local dashboard

The HTTP listener binds to `127.0.0.1`. Open the address printed at startup. By default **every local client is an administrator**. Use this mode only on a trusted single-user computer. Keep this port off public proxies. Other local services such as a standalone Lab have separate access controls.

## Roles

Set `OBSIDIAN_DASHBOARD_ADMIN_KEY` in the server process environment before launch to require sign-in for changes. Optionally set `OBSIDIAN_DASHBOARD_MOD_KEY` for staff. Choose distinct random secrets of 16 to 256 bytes each and keep them out of source control. Invalid settings or a moderator key alone prevent the HTTP listener from starting. Restart the server to rotate keys and invalidate open sessions.

| Role | Access |
| --- | --- |
| Viewer | Live metrics and player information. This is the initial role when keys are configured. |
| Moderator | Viewer access plus logs, moderation records, access lists, replay downloads, kicking, messages, broadcasts, leaving queues or matches, ending matches, reviewing flags, temporary bans and mutes, penalty revocation and staff mode. |
| Admin | All dashboard actions, including console commands, Lab controls, scheduling and server settings. |

Sign in from the roles page. Sessions expire after eight hours. At most 32 sessions can coexist. Signing out revokes the current session. Each API request is checked on the server.

## Console

Use `help` for the supported commands. The dashboard routes commands through server actions. Inspect the player list with `list`, send announcements with `say TEXT` and check performance with `performance`. Admins can save and back up manually. A manual save waits for outstanding writes. A backup captures the current world and player state, then copies files and snapshots SQLite on a worker. Check the BACKUP or ERROR log for completion. Avoid changing configuration files during a backup.

## Scheduled maintenance

Tasks start disabled. Set a whole-minute interval from 1 to 10,080 in the dashboard or use 0 to disable the task. The scheduler stores intervals in `worlds/operations.json` in save, backup, restart order. Each timer starts again at server launch. Tasks keep running with the browser closed or the dashboard disabled. Check the TASK log entries for outcomes.

Launch with `Start.cmd` to support restarts. The launcher relaunches the server only after the dedicated restart exit code 75. Scheduled restarts wait for an empty server and recheck every 30 seconds. Manual restarts require all matches, post-match celebrations and queues to finish. **Idle visitors disconnect during a manual restart.** The server saves before requesting shutdown.

## Storage

The dashboard samples file sizes on a background worker about every 30 seconds while open. World size includes the database. Database size counts the main SQLite file alone. The scanner skips linked directories and reads profile, game and season counts using a read-only connection. Backup counts include directories with a manifest. Check the displayed scan time and errors before relying on counts.

## Dashboard updates

The dashboard polls instead of using WebSockets. With 50 fighting players one state reply measured 205 KiB and took 29 ms at the median. The listener only accepts loopback connections, so the traffic never leaves the machine. An open 3D camera fetches its match separately ten times per second. These replies are about 650 bytes and contain changed blocks only once per revision. The server prepares them only while a camera is open. Revisit this choice if the dashboard ever leaves loopback or one page needs updates faster than 100 ms.
