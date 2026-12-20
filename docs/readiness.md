# Operating a single server

## Before opening access

Build the release and run `node tools/readiness.mjs` from the repository root. Pass an alternate executable path as the last argument to check another build. The test starts an online-mode server twice on temporary loopback ports in a new directory. It sets independent dashboard keys, checks role restrictions, updates and rolls back a setting, restores a verified backup and simulates a previous interrupted session by writing the marker **only in that test directory**. It leaves the path in the console for inspection. This test never submits a login or sends Discord messages.

For an account acceptance test use a separate loopback installation with online mode on, local_admin off and no proxy secret. Join from a licensed client. In Players, check the UUID verification indicator and whether a textures property with a signature arrived. Check the actual skin from a second client when possible. Reconnect and verify that the same profile and inventory load. A default skin alone does not establish an authentication failure. Never submit account secrets to the dashboard. Keep network binding, authentication, local administrator and operator settings under direct file control.

## Dashboard

- Open the overview widget settings to hide sections or choose four metrics. The browser remembers those preferences locally.
- Worlds shows the lobby blueprint and live players, or an available spawn-area map. Drag a player to a world and confirm the transfer. Restricted destinations and busy players may reject it.
- Player inventory edits require an idle session. Close containers and clear the cursor first. An outdated edit is rejected.
- Configuration covers combat parameters, existing editable worlds and restart settings. Keep a copy of the TOML file. Adding settings may reformat comments. Startup changes can be undone before restart.
- Plugins switches installed modules on or off. A failed reload attempts to restore the previous filename. Install trusted modules from the filesystem.
- Backups verifies a snapshot and writes a new directory under `restores/`. Inspect the result, stop the original server and supply the matching executable and plugins before switching directories. Keep originals until verification is complete.

## Optional Discord notifications

Set `OBSIDIAN_DISCORD_WEBHOOK` in the server process environment to a private Discord incoming webhook URL. Leave it unset to disable delivery. A bounded worker sends fixed startup, restart, shutdown, runtime failure, watchdog and interrupted-session messages. Messages exclude player data and logs. Redirects and mentions are disabled. Delivery is best effort. A hard crash can prevent shutdown messages, so inspect the local reports on restart. Do not include webhook credentials in configuration, screenshots or commits. See the [Discord webhook reference](https://docs.discord.com/developers/resources/webhook).

## Release

Follow [Linux packaging and rollback](linux.md). Run the workflow manually to build artifacts without publishing. Pushing a matching version tag triggers publication. Verify a new release on a separate working directory and retain an independent world backup before deploying it.
