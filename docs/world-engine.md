# World engine

World settings live in `obsidian.toml`. A rules table changes behavior for a named world. Create the world separately in `[instances.NAME]` or from the server console.

```toml
[instances.training]
radius = 256
void = false

[worlds.training]
view_distance = 5
pvp = true
damage = true
fall_damage = false
environment_damage = true
hunger = false
natural_regeneration = true
block_breaking = true
block_placing = true
item_dropping = false
player_collision = false
physics = true
weather = "clear"
time = 6000
daylight_cycle = false
auto_restore = false

[[regions.training]]
min = [-10, 64, -10]
max = [10, 90, 10]
```

- View distance inherits the global value when omitted or zero. Explicit values are 2–12 chunks. Adaptive delivery may reduce effective distance under load.
- Global and instance PvP restrictions take precedence. With `damage = false` living players keep 20 HP. With `hunger = false` players keep 20 food, full saturation and zero exhaustion. Sprint still requires normal movement input. BuildUHC retains its own healing restrictions.
- Practice owns `lobby` when enabled. Its safety rules hold even with older configuration files. Practice arenas have separate rules from the lobby. The reserved lobby prevents building, dropping, collisions and damage.
- `weather` accepts `clear`, `rain` or `thunder`. `time` uses Minecraft ticks from 0 to 23999. Turn off `daylight_cycle` for fixed lighting.
- Protection boxes include both corners. Repeat `[[regions.NAME]]` for up to 128 boxes. They block terrain changes, including buckets and blast edits. The world border is configured separately via `radius`.
- Fireball terrain damage affects exposed wool, glass and planks within two blocks. Arena base protection still applies. Scheduled terrain updates include gravity, liquid depth, source renewal and water/lava reactions.

## Templates and copies

Run these commands in the server console. Replace example names with your own.

```text
obsidian template training training
obsidian clone training training2
obsidian reset training2 training
```

A template stores editable blocks in `worlds/template-training.json`. To restore a world to its own template at startup and when its final player leaves, set `auto_restore = true` in its rules and save a template under the world's exact name. Stop editing before saving that baseline. Templates omit inventory contents. A reset clears containers, so retain a full world backup when contents matter.

A clone needs a new world name. It copies blocks, containers, spawn, border and terrain type. Block columns and light sources share storage until edited. Configure rules and regions for the destination separately.

## Import and export

Move players out of the destination first. Import into a new test world before updating a live map.

```text
obsidian schematic training2 tower -12 64 -12
obsidian export training2 0 0
obsidian import training2 0 0
```

The first command reads `worlds/tower.schem`. Use a Sponge v2 or v3 file from WorldEdit, raw or gzip-compressed. Coordinates specify the minimum corner. The clipboard offset is ignored and air is skipped. Unsupported block names fail the import. The reader limits input and decompressed data to 16 MiB each and volume to 2,097,152 cells. Legacy numeric `.schematic` files are unsupported.

Region commands read and write `worlds/r.RX.RZ.mca`. Each region spans 512 × 512 blocks. The engine imports the editable range Y 64–319 and supports up to 262,144 non-air edits per world. Fluid levels, ladder orientation and supported chest and hopper states survive interchange. Unrecognized Anvil blocks may become stone. Terrain interchange omits entities, inventories, stored light, scheduled ticks and many block properties. Keep original files and full backups for lossless recovery.

## Fluids

Water updates every five ticks and lava every 30. A stream first falls. On solid ground it takes the shortest way to a ledge within four further blocks and spreads evenly if there is none, as in Java 1.7.10.
