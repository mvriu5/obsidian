![Obsidian — Classic combat for modern Java clients](docs/images/obsidian.svg)

# Obsidian

Obsidian is a Minecraft Java Edition server written in Rust. Connect with a **Java 26.4.1** client to play with **1.7.10-inspired melee combat**. The server handles the protocol, physics, inventory and world simulation. The native Practice plugin runs duels and party matches. WebAssembly modules can extend the server at runtime.

[Quick start](#quick-start) · [Combat](#combat) · [Worlds and player data](#worlds-and-player-data) · [Plugins](#plugins) · [Testing](#testing) · [German guide](docs/guide-de.md)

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
2. Explore Astral Court or connect a second player to start a duel. New profiles start empty-handed.
3. Use `/obsidian help` in chat to see your commands. Type `obsidian stop` in the server console to save and shut down.

## Practice Lab

Use [Practice Lab](tools/lab/README.md) to play against a local test client or schedule a finite series of duels. On Windows, run **Start-Lab.cmd** with Node.js 22+ and the local obsidian-0.16.exe build. The dashboard opens on 127.0.0.1:8765 and a separate empty test server on 127.0.0.1:25566. Players and matches require explicit actions. The normal server and its data stay separate.

## Practice

![Citadel, Oasis and Glacier rendered from their block layouts](docs/images/practice.svg)

Join with two Java clients. Both players can type `/obsidian queue classic` to play their first match. For a private duel, challenge a player by name.

| Command | What it does |
| --- | --- |
| `/obsidian practice` | Show help |
| `/obsidian kits` | List the kit names |
| `/obsidian queue [kit]` | Wait for the next player in the same kit queue |
| `/obsidian duel Alex nodebuff` | Send Alex a challenge valid for 30 seconds |
| `/obsidian accept [name]` or `/obsidian deny [name]` | Respond to a challenge |
| `/obsidian leave` | Leave the queue, cancel a challenge or forfeit a match |

**Classic** gives both players iron gear, a rod, a bow and three golden apples. **NoDebuff** uses enchanted diamond gear, healing and speed potions and pearls. **Combo** shortens the damage immunity window to five ticks and includes 32 golden apples.

**BuildUHC** enables building after the countdown. Use `/obsidian queue builduhc` or `/obsidian duel Alex builduhc`. Both players get Protection II diamond armor, a Sharpness III sword, a Power III bow, a rod, tools, 64 cobblestone, 64 planks, two water buckets and two lava buckets. Natural healing is disabled. The six golden apples heal four HP each. Three named golden apples act as Golden Heads and heal eight HP each over ten seconds. Building is limited to five layers above the arena floor. The original floor and walls are protected. The server discards all builds, liquid sources and pending flow on exit.

![Highlands, Zenith and Ember](docs/images/extra-maps.svg)

Up to 32 independent matches can run at once, subject to the configured player limit and available resources. Classic draws from Citadel, Oasis and Glacier. BuildUHC defaults to Highlands. NoDebuff and Combo draw from Zenith and Ember. Vote before the pairing to override the default. Each match has a three-second countdown and a ten-minute time limit. Players return to their previous location with their original inventory, health and XP. Disconnecting forfeits a match. Persistent saves always use the pre-match profile.

The [Practice crate](plugins/practice) is compiled with the server. The shipped configuration enables it. Existing installations can add `[practice]` with `enabled = true` and restart. The world names `practice0` through `practice31` are reserved while enabled. Finish duels before reloading. The separate Wasm duel example changes server-wide join and combat rules and should stay inactive when using Practice.

### Astral Court

The shipped configuration sets `lobby = true` in `[practice]`. Players join on the central avenue facing the floating amethyst. The plaza, bridges and towers are generated from [the lobby layout](plugins/practice/src/lobby.rs) at startup. The lobby is protected against PvP, building and mining. Falling off the islands returns you to spawn. Players keep their saved inventory on login. A duel returns them to the position they left.

The lobby uses the reserved name `lobby` and leaves the original `world` terrain intact. Set `lobby = false` and restart to resume regular world and position loading.

## What's in 0.16

In Astral Court, right-click a hotbar item or a lobby guide. The menu uses empty slots only. Your own items stay in place.

| Command | Action |
| --- | --- |
| /obsidian menu | Open the Practice menu |
| /obsidian editor classic | Swap two kit slots and save the layout |
| /obsidian ranked classic | Join a rated 1v1 queue |
| /obsidian unranked combo | Join a casual queue |
| /obsidian vote Ember | Vote on the next map |
| /obsidian rematch | Invite the last opponent to a casual duel |
| /obsidian party invite Alex | Invite a party member |
| /obsidian party accept | Join the party |
| /obsidian party split classic | Split an even party into teams |
| /obsidian party ffa combo | Play a free-for-all |
| /obsidian party 2v2 nodebuff | Queue a pair or split four players |
| /obsidian spectate Alex | Watch a match until it ends or use /obsidian leave |
| /obsidian hide | Toggle other lobby players |
| /obsidian profile, /obsidian history, /obsidian top classic | Inspect your record and the kit leaderboard |
| /obsidian alerts | Toggle staff movement and combat alerts as an operator |

Each kit starts at 1000 Elo. Only rated 1v1s change Elo. Two-player results and kit layouts live in worlds/practice.sqlite3. Matches with more than two participants do not enter individual history. Operator alerts are diagnostic and never automatically ban anyone.

Run **obsidian backup** on the console. A clean stop also creates a snapshot. The last seven are retained. Run **node tools/restore.mjs --help** for verification and recovery into a new directory. Install the matching server and plugins separately. Keep an independent off-machine copy.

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
| `/obsidian combat profile legacy` | Apply the classic combat preset in this world |
| `/obsidian combat knockback horizontal 0.4` | Tune horizontal impulse until reload |
| `/obsidian combat reach 3.0` | Set melee range in blocks |
| `/obsidian debug movement` | Inspect movement corrections |
| `/obsidian performance` | Check tick time and server load |

These controls require operator access. The first player joining an empty local offline server gets that access when `local_admin = true` and `operators` is empty. Set explicit operators for authenticated play. Store permanent tuning in [obsidian.toml](obsidian.toml).

### Tune one world

The example below adds a world named `training`. Put it at the end of `obsidian.toml`, reload, then run `obsidian move Alex training` in the console. A world with its own combat table uses built-in defaults for unspecified combat values. The numbers below are starting points for playtesting.

```toml
[instances.training]
radius = 128
reach = 3.0

[instances.training.combat]
hurt_resistance_ticks = 10

[instances.training.combat.knockback]
horizontal = 0.40
vertical = 0.40
vertical_limit = 0.40
sprint_horizontal = 0.50
sprint_vertical = 0.10
friction_horizontal = 2.0
friction_vertical = 2.0
air_horizontal = 0.40
air_vertical = 0.35
attacker_slowdown = 0.60
sprint_reset = true
```

For the global profile, the same fields work in `[combat.knockback]`. Move existing flat fields there before using the same keys. Duplicates are rejected. Air values inherit the ground settings when omitted.

Try `/obsidian combat knockback air_vertical 0.35` while a second player jumps. Toggle `/obsidian combat debug` to see whether a miss came from aim, range or a blocked line of sight. The server caps target rewind at 200 ms.

## Worlds and player data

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
```

On Windows use `target/debug/obsidian.exe`. To exercise a locally installed proxy, run `node tools/proxy-test.mjs target/debug/obsidian path/to/velocity.jar` with Java on your path.

Obsidian is an independent project. It is not affiliated with Mojang or Microsoft.
