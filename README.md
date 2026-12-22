![Obsidian — Classic combat for modern Java clients](docs/images/obsidian.svg)

# Obsidian

Obsidian is a Minecraft Java Edition server written in Rust. Connect with a **Java 26.4.1** client to play with **1.7.10-inspired melee combat**. The server handles the protocol, physics, inventory and world simulation. The native Practice plugin runs duels and party matches. WebAssembly modules can extend the server at runtime.

[Quick start](#quick-start) · [Practice](#practice) · [Practice Lab](#practice-lab) · [Combat](#combat) · [Plugins](#plugins) · [Testing](#testing) · [German guide](docs/guide-de.md)

> **Development build** for protocol 779. The default configuration listens on loopback and accepts unverified profiles for local testing. Keep it private. Modern clients still control first-person animation and camera movement.

## Quick start

Install a current stable Rust toolchain with Cargo. Run these commands from a terminal.

```sh
git clone https://github.com/mvriu5/obsidian.git
cd obsidian
cargo run --locked
```

On Windows, `Start.cmd` also works. It uses the matching prebuilt executable when available and falls back to Cargo. The repository contains source code.

1. Open **Multiplayer → Direct Connection** in Java Edition and enter `127.0.0.1:25565`.
2. Explore Astral Court. Right-click a lobby item or run `/menu` to choose a kit and queue.
3. Use `/obsidian help` in chat to see your commands. Type `obsidian stop` in the server console to save and shut down.

## Server dashboard

Start Obsidian and open [the local dashboard](http://127.0.0.1:8766/). The Rust executable serves the bundled React interface, maps and API. No Node installation is needed for normal administration.

- Inspect live matches, positions, combat stats, queues and player inventories. Cancel a match or moderate access.
- Manage worlds, broadcast messages, tune combat, save, back up or stop the server. Review recent events and two minutes of process and tick metrics.
- Use **Test starten** in the header to launch the optional isolated test environment with Node.js 22+. Close a standalone Lab first. Starting Obsidian alone does not launch test players.

The dashboard binds to IPv4 loopback only. Local users and processes can administer the server without a password. Do not expose it through a proxy or tunnel. Set `dashboard_port = 0` under `[network]` in obsidian.toml to disable it on restart.

For UI changes, run `npm ci` and `npm run build` in `dashboard/`, commit the updated dist files, then rebuild the Rust binary from the repository root. Frontend license notices are available at /NOTICE.txt.

See [roles, commands and scheduled tasks](docs/operations.md), [moderation](docs/moderation.md), [performance history](docs/profiler.md), [automatic match archives](docs/replays.md) and [skin lookup](docs/skins.md). Start.cmd enables public skin lookups by default. Set OBSIDIAN_OFFLINE_SKINS=0 to disable them. Performance history includes 7-day and 30-day comparisons.

### Operations

Use [Linux and Docker](docs/linux.md) for deployment, [operator checks](docs/readiness.md) for startup and recovery, and [the benchmark suite](docs/load-test.md) and [local 25/50-client measurements](docs/local-results.md) to compare builds. The dashboard includes live world maps, inventory and plugin administration, verified restore copies, configurable widgets and combat evidence.

### Server core

See [world rules and schematics](docs/world-engine.md), [combat and movement](docs/combat.md), [network scheduling](docs/network.md), [simulation and chunk caching](docs/scaling.md), [database writes](docs/database.md), [startup checks and recovery](docs/security.md) and the [plugin API](plugins/API.md).

## Practice Lab

[Practice Lab](tools/lab/README.md) lets you follow local test clients on the map, inspect a fight in 3D and schedule a finite series of duels. The camera reconstructs movement from network data. Use a Java client to check actual animations and input timing.

On Windows, install Node.js 22+ and place `obsidian-0.30.exe` in the project root. For a source checkout, build with `cargo build --release --locked` and copy `target/release/obsidian.exe` there under that name.

1. Run **Start-Lab.cmd** to start the dashboard at `http://127.0.0.1:8767` and an empty test server in a separate temporary directory.
2. Use **Test starten** to plan a series. A global banner shows progress and offers a stop button. Open a match and select **3D-Kamera** for the live view. Manage clients in **Spieler → Testspieler**. Use **Replays** to record, import and play clips. Export before closing or reloading the tab. To participate directly, connect to `127.0.0.1:25566`. The online authentication test uses the same port, so run these tools separately.
3. Press **Ctrl+C** in the Lab console to stop both processes.

Record a clip with the dashboard tab visible. Replay shows sampled positions, metrics and events. Hidden tabs can leave gaps, and live matches continue during playback. Exported clips contain player names and log excerpts.

## Practice

![Citadel, Oasis and Glacier rendered from their block layouts](docs/images/practice.svg)

Join with two Java clients. Both players can type `/queue classic` to play their first match. For a private duel, challenge a player by name.

| Command | What it does |
| --- | --- |
| `/practice` | Show help |
| `/kits` | List the kit names |
| `/queue [kit]` | Wait for the next player in the same kit queue |
| `/duel Alex nodebuff` | Send Alex a challenge valid for 30 seconds |
| `/accept [name]` or `/deny [name]` | Respond to a challenge |
| `/leave` | Leave the queue, cancel a challenge or forfeit a match |

Sakura, Reef and Eclipse are available through the map ballot. A win holds the arena for 50 ticks with three cosmetic rocket bursts around the winner. Use `/leave` to skip the celebration.

Fishing rods push away on impact only (0.37 horizontal, 0.29 vertical). Reeling in removes the hook without moving the opponent. From rest a straight sprint hit adds 0.90 horizontal and 0.50 vertical velocity with the global defaults.

**Classic** gives both players iron gear, a rod, a bow and three golden apples. **NoDebuff** uses enchanted diamond gear, healing and speed potions and pearls. **Combo** includes 32 golden apples. All kits use the same ten-tick base damage immunity window.

### Choosing a kit

Use the lowercase kit name in a queue or challenge. For example, `/duel Alex bridge` starts a private invitation.

| Kit | What to play for |
| --- | --- |
| `boxing` | Land 100 hits with your sword. |
| `sumo` · `stickfight` | Knock your opponent off Dohyo with bare hands or a knockback stick. |
| `soup` · `gapple` | Manage healing with mushroom stew or golden apples. |
| `archer` · `pearlfight` | Fight at range with a bow or close the distance with pearls. |
| `bedfight` · `fireballfight` | Break the opposing pink wool marker to disable respawns, then defeat the other team. FireballFight adds four fire charges. |
| `bridge` | Step onto the other team's three-by-three goal pad. Each point resets the players. First to five wins. |

**BuildUHC** enables building after the countdown. Use `/queue builduhc` or `/duel Alex builduhc`. Both players get Protection II diamond armor, a Sharpness III sword, a Power III bow, a rod, tools, 64 cobblestone, 64 planks, two water buckets and two lava buckets. Natural healing is disabled. The six golden apples heal four HP each. Three named golden apples act as Golden Heads and heal eight HP each over ten seconds. Building is limited to five layers above the arena floor. The original floor and walls are protected. The server discards all builds, liquid sources and pending flow on exit.

![Highlands, Zenith and Ember](docs/images/extra-maps.svg)

| Sakura | Reef | Eclipse |
| --- | --- | --- |
| ![Sakura](tools/lab/public/map-8.png) | ![Reef](tools/lab/public/map-9.png) | ![Eclipse](tools/lab/public/map-10.png) |

Up to 32 independent matches can run at once, subject to the configured player limit and available resources. Vote before pairing to influence the map. Ties are random. Sumo and StickFight always use Dohyo. BedFight, FireballFight and Bridge always use their Highlands layouts and require two sides. Each match has a three-second countdown and a ten-minute time limit. Players return to their previous location with their original inventory, health and XP. Disconnecting forfeits a match. Persistent saves use the pre-match profile.

The [Practice crate](plugins/practice) is compiled with the server. The shipped configuration enables it. Existing installations can add `[practice]` with `enabled = true` and restart. The world names `practice0` through `practice31` are reserved while enabled. Finish duels before reloading. The separate Wasm duel example changes server-wide join and combat rules and should stay inactive when using Practice.

### Astral Court

The shipped configuration sets `lobby = true` in `[practice]`. Players join on the central avenue facing the floating amethyst. The plaza, bridges and towers are generated from [the lobby layout](plugins/practice/src/lobby.rs) at startup. The lobby is protected against PvP, building and mining. Falling off the islands returns you to spawn. Players keep their saved inventory on login. A duel returns them to the position they left.

The lobby uses the reserved name `lobby` and leaves the original `world` terrain intact. Set `lobby = false` and restart to resume regular world and position loading.

## Practice commands in 0.30

In Astral Court, right-click a hotbar item or a lobby guide. The lobby hotbar shows Unranked, Ranked, Spectate, Kit Editor and Profile. Joining a queue replaces them with a single exit button. Personal inventory data stays separate. The older `/obsidian` prefix is still accepted.

| Command | Action |
| --- | --- |
| /menu | Open the Practice menu |
| /duel Alex | Pick a kit and send Alex an invitation |
| /duel accept Alex | Accept by name or click the invitation |
| /msg Alex Hello · /reply Hi | Send a private message or reply |
| /party chat Hello | Message your party |
| /tag star | Pick none, star, moon, gem or heart |
| /trend classic | View up to ten active days from the last 30 UTC days |
| /friends · /profile | View friends or personal statistics |
| /report Alex Reason | Send a report to staff |
| /replay last | Play your previous match |
| /editor classic | Press E, rearrange whole stacks, then move to save |
| /ranked classic | Join a rated 1v1 queue |
| /unranked combo | Join a casual queue |
| /vote Ember | Vote on the next map |
| /rematch | Invite the last opponent to a casual duel |
| /party invite Alex | Invite a party member |
| /party accept | Join the party |
| /party split classic | Split an even party into teams |
| /party ffa combo | Play a free-for-all |
| /party 2v2 nodebuff | Queue a pair or split four players |
| /spectate Alex | Watch a match until it ends or use /leave |
| /hide | Toggle other lobby players |
| /profile, /history, /top classic | Inspect your record and the kit leaderboard |
| /obsidian alerts | Toggle staff movement and combat alerts as an operator |

### Ranked queues and seasons

Each kit starts at 1,000 Elo. Only rated 1v1s change Elo. The first five rated matches in a kit are placements. The initial search range is ±100 Elo and widens by 100 every five seconds. The Elo restriction ends after a minute. Mixed placement and established pairs wait at least ten seconds. Repeat opponents from the last three ranked pairings in the current session wait at least twenty seconds.

| Command | What it changes |
| --- | --- |
| `/queue ping 120` | Limit the opposing player's ping to 120 ms in ranked queues. Use 0 to disable the cap. |
| `/queue region eu` | Prefer a shared queue label. Different explicit labels cannot match. Use `any` to match either. Labels do not change the server location. |
| `/queue status` | Show elapsed time and a wait estimate. |
| `/result` | Inspect the last result. |
| `/season` · `/rewards` | Check the current season and titles from completed seasons. |

Players who complete placements earn one title for their highest-rated eligible kit when the season closes. Two-player results and kit layouts live in `worlds/practice.sqlite3`. Games with more than two participants stay out of individual history.

To close a season, wait for all queues and arenas to empty, create a backup, then run `obsidian season next` in the server console. This archives the standings, awards titles and starts a fresh season at 1,000 Elo per kit.

### Friends and preferences

Send `/friend add Alex` while Alex is online. Alex can use `/friend accept <name>` or `/friend deny <name>`. Use `/friends` to review requests and friends, and `/friend remove Alex` to remove a connection.

Use `/settings particles off` to hide particle effects. The same syntax supports `scoreboard`, `requests` and `portals`, with `on` or `off`. Pick a kill effect with `/effect hearts`. Other choices are `spark`, `portal`, `cloud` and `none`.

### Preparing a private test

Operator alerts are diagnostic and never automatically ban anyone. The [beta readiness checklist](docs/beta-readiness.md) describes the checks still needed before public access, including authentication with real accounts, recovery from backups and live playtesting.

Run **obsidian backup** on the console. The command queues a background snapshot. Wait for the completion message in the server log before copying it. A clean stop also creates a snapshot. The last seven are retained. Run **node tools/restore.mjs --help** for verification and recovery into a new directory. Install the matching server and plugins separately. Keep an independent off-machine copy.

See the [local load test guide](docs/load-test.md) for reproducible measurements. Protocol simulations cannot establish exact legacy combat parity or public capacity.

## Server core

- **Movement** — Ground and air acceleration, momentum when turning, collision checks and ping-aware recovery. A normal jump off a three-block ledge is safe.
- **PvP** — Sprint resets, sword blocking, separate air knockback, directional hurt feedback and hit checks against recent target positions.
- **Survival** — Double chests, hopper automation, furnaces, anvils, equipment, crafting, milk, recoverable arrows and mergeable drops.
- **Networking** — Relative movement, batched writes and parallel chunk preparation. Aiming for 20 ticks per second, the server queues player feedback before terrain each tick.

## Combat

A sprint hit adds a push in the attacker's facing direction. The base impulse follows the line between the two players. Stronger hits inside the damage immunity window apply only the difference and do not trigger a second impulse.

| In-game command | What it does |
| --- | --- |
| `/obsidian combat debug` | Show hit distance, rewind time, damage and knockback |
| `/obsidian hitbox debug` | Outline nearby players with particles |
| `/obsidian combat profile legacy` | Apply the global legacy preset |
| `/obsidian combat knockback horizontal 0.4` | Tune horizontal impulse until reload |
| `/obsidian combat reach 3.0` | Set melee range in blocks |
| `/obsidian debug movement` | Inspect movement corrections |
| `/obsidian performance` | Check tick time and server load |

These controls require operator access. The first player joining an empty local offline server gets that access when `local_admin = true` and `operators` is empty. Set explicit operators for authenticated play. Store permanent tuning in [obsidian.toml](obsidian.toml).

### Global combat

Every world and kit uses the same combat and reach settings. Existing per-world combat sections are validated but ignored. Worlds can still disable PvP. Equipment, enchantments and victory conditions remain kit specific. Use the Combat dashboard to inspect the last 64 attempts and compare estimated free-flight paths. Tuning affects all fights immediately. Target rewind is limited to 200 ms.

The defaults use a 0.4 base impulse, 0.4 vertical cap, velocity divisor 2, sprint bonuses of 0.5 horizontally and 0.1 vertically and 0.6 attacker slowdown. These values were checked against the local Java 1.7.10 client constants. Protocol 779 animations, collision handling and network timing still require live playtesting.

## Worlds and player data

Full saves stage worlds, containers and player profiles before publishing a checkpoint. An interrupted published checkpoint finishes on the next launch. An incomplete staging pass leaves the prior save in place. Unfinished matches are not resumed.

Use the console to create a separate island. Replace `Alex` with a connected player's name.

```text
obsidian create island void
obsidian border island 128
obsidian move Alex island
obsidian save
```

Terrain edits and spawn points live in `worlds/obsidian.json`. Player profiles under `worlds/players/` retain inventory, equipment, item components, health, hunger, XP and the last safe world position and viewing angles. Players return to spawn after death or if their saved location is unsafe. Offline identities use the supplied UUID and player name. Online and proxy identities use the UUID in a separate namespace. Stop the server before backing up the entire `worlds/` directory.

Chest and furnace contents are stored separately in `worlds/containers.json`. Templates only capture blocks. Resetting a world or importing a region clears the affected containers. Back up the entire world directory first.

Place two chests side by side to open a shared 54-slot inventory. Each half saves its own contents. A hopper moves one item per transfer direction every eight ticks and picks up loose items. Place it against the side of another container to feed it horizontally. An adjacent redstone block pauses the hopper. General redstone circuits are still outside this simulation.

## Crafting and smelting

Obsidian looks for a local Java 26.4.1 client JAR at startup. Set `OBSIDIAN_JAVA_JAR` to an explicit path, place your copy at `data/26.4.1.jar`, or use the standard launcher installation. The JAR stays local. The startup log shows which recipes loaded. Without it, a smaller built-in selection remains available.

The 26.4.1 data provides **848 shaped recipes, 375 shapeless recipes and 73 furnace recipes**. Try mirrored layouts, different plank types or a cake recipe that returns the empty buckets. The item registry includes all 1,686 protocol IDs. Individual item effects, block placement, special crafting, other workstations and the client recipe book still have gaps. Anvils support renaming and selected repairs for one level.

Anvil region import and export cover a subset of block states above the protected base layer. Work on copies. Unsupported materials can become stone. Entity data and full block properties do not round-trip.

## Plugins

Copy [welcome.wat.example](plugins/welcome.wat.example) to `plugins/welcome.wat`, run `obsidian reload` in the console, then try `/obsidian welcome Alex`. The optional [duel example](plugins/duel.wat.example) follows the same convention. Files ending in `.example` stay disabled.

The [plugin API](plugins/API.md) documents event hooks, commands, timers, storage and player interfaces. The runtime accepts `.wat` and `.wasm` modules.

## Connections

- **Local testing** uses the default `127.0.0.1:25565` listener. Never forward a public port to an offline listener.
- **Direct authentication** uses `online_mode = true` under `[network]`. The separate [online test configuration](online-test/obsidian.toml) listens on `127.0.0.1:25566`. End-to-end authentication with a real account remains unverified.
- **Velocity** uses modern forwarding v1. Keep the backend on loopback, set `online_mode = false` and `local_admin = false`, and provide `OBSIDIAN_VELOCITY_SECRET` through the environment. The trusted proxy must authenticate players. Local tests used Velocity 4.4.1 with simulated clients.

## Testing

The Rust suites exercise protocol framing, movement, damage, inventory and storage. The integration scripts require a recent Node.js release. Most run disposable servers. The online challenge test uses the separate `online-test` folder on port 25566 and stops before account verification.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --locked
node tools/check.mjs target/debug/obsidian
node tools/persistence-test.mjs target/debug/obsidian
node tools/terrain-test.mjs target/debug/obsidian
node tools/container-test.mjs target/debug/obsidian
node tools/automation-test.mjs target/debug/obsidian
node tools/practice-test.mjs target/debug/obsidian
node tools/lobby-test.mjs target/debug/obsidian
node tools/social-test.mjs target/debug/obsidian
node tools/online-test.mjs target/debug/obsidian
node tools/plugin-test.mjs target/debug/obsidian
node tools/velocity-test.mjs target/debug/obsidian
node tools/verify-server.mjs target/debug/obsidian 10 45
node tools/combat-benchmark.mjs --run target/release/obsidian --clients 50 --minutes 3
```

On Windows use `target/debug/obsidian.exe`. To exercise a locally installed proxy, run `node tools/proxy-test.mjs target/debug/obsidian path/to/velocity.jar` with Java on your path.

Obsidian is an independent project. It is not affiliated with Mojang or Microsoft.
