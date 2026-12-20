![Obsidian — Classic combat for modern Java clients](docs/images/obsidian.svg)

# Obsidian

Obsidian is a Minecraft Java Edition server written in Rust. Connect with a **Java 26.4.1** client to play with **1.7.10-inspired melee combat**. The server handles the protocol, physics, inventory and world simulation. WebAssembly plugins add game modes.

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
2. Walk around the flat starter world or connect a second player. You start empty-handed.
3. Use `/obsidian help` in chat to see your commands. Type `obsidian stop` in the server console to save and shut down.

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

## Worlds and player data

Use the console to create a separate practice world. Replace `Alex` with a connected player's name.

```text
obsidian create practice void
obsidian border practice 128
obsidian move Alex practice
obsidian save
```

Terrain edits and spawn points live in `worlds/obsidian.json`. Player profiles under `worlds/players/` retain inventory, equipment, item components, health, hunger and XP. Offline identities use the supplied UUID and player name. Online and proxy identities use the UUID in a separate namespace. Stop the server before backing up the entire `worlds/` directory.

Anvil region import and export cover a subset of block states above the protected base layer. Work on copies. Unsupported materials can become stone. Entity data and full block properties do not round-trip.

## Plugins

Copy [welcome.wat.example](plugins/welcome.wat.example) to `plugins/welcome.wat`, run `obsidian reload` in the console, then try `/obsidian welcome Alex`. The optional [duel example](plugins/duel.wat.example) follows the same convention. Files ending in `.example` stay disabled.

The [plugin API](plugins/API.md) documents event hooks, commands, timers, storage and player interfaces. The runtime accepts `.wat` and `.wasm` modules.

## Connections

- **Local testing** uses the default `127.0.0.1:25565` listener. Never forward a public port to an offline listener.
- **Direct authentication** uses `online_mode = true` under `[network]`. The separate [online test configuration](online-test/obsidian.toml) listens on `127.0.0.1:25566`. End-to-end authentication with a real account remains unverified.
- **Velocity** uses modern forwarding v1. Keep the backend on loopback, set `online_mode = false` and `local_admin = false`, and provide `OBSIDIAN_VELOCITY_SECRET` through the environment. The trusted proxy must authenticate players. Local tests used Velocity 4.4.1 with simulated clients.

## Testing

The Rust suites exercise protocol framing, movement, damage, inventory and storage. The integration scripts require a recent Node.js release and launch disposable local servers.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --locked
node tools/check.mjs target/debug/obsidian
node tools/persistence-test.mjs target/debug/obsidian
node tools/terrain-test.mjs target/debug/obsidian
node tools/plugin-test.mjs target/debug/obsidian
node tools/velocity-test.mjs target/debug/obsidian
node tools/verify-server.mjs target/debug/obsidian 10 45
```

On Windows use `target/debug/obsidian.exe`. To exercise a locally installed proxy, run `node tools/proxy-test.mjs target/debug/obsidian path/to/velocity.jar` with Java on your path.

Obsidian is an independent project. It is not affiliated with Mojang or Microsoft.
