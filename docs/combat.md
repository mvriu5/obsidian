# Combat and movement

The server uses the same combat and reach settings for every kit and arena. Gear, enchantments and a mode’s win condition can change the outcome. At the global defaults, an unobstructed normal hit against a stationary target supplies 0.4 horizontal and 0.4 vertical velocity. A sprint hit in the same direction supplies 0.9 and 0.5. Input positions and animations still come from a modern Java client.

## What the simulation checks

- The melee ray first checks the current body. On a miss, the server can rewind the target by up to 200 ms. Historical poses retain crouch state. A missing bracket cannot grant extra rewind. A gap over 100 ms prevents interpolation. Both current and historical hits use current terrain for visibility.
- A displacement above five blocks horizontally or vertically starts a new pose history. Both interpolated and sampled hit positions must also pass this displacement check against the live target.
- A fresh sprint hit consumes sprint. Holding W and changing strafe input does not earn another bonus. Release W or press S while holding W, then resume forward movement with sprint held. Sneaking, blocking and insufficient food prevent the transition.
- The target has one shared immunity window. A stronger replacement hit deals the difference without granting another impulse. Sword blocking cannot increase a weak hit. A reciprocal lethal swing can qualify within 50 ms even when packet arrivals straddle a tick boundary.
- A server impulse sweeps the body vertically and then along its dominant horizontal axis before the other horizontal axis. A wall clips the normal component while a glancing blow can carry the target along the wall. A shared center gives opposite collision pushes keyed by entity ID. Crouching reduces the vertical overlap range.
- Client updates use a bounded displacement budget. An impulse reserves at most one initial horizontal displacement for a burst of packets. Server simulation normalizes forward and sideways input together. Ground acceleration, airborne drag, slippery blocks, steps and ceiling clearance are separate checks.
- Ordinary jumps use the takeoff height for fall damage. Launches above the ordinary jump envelope count from the peak. The three-block threshold uses the same contact tolerance as the collision sweep.
- Airborne projectiles sweep against movement of up to two blocks between consecutive target samples in the same world. New shots, longer gaps in position and world changes use the current target. Impact checks also trace through the projectile hitbox padding toward the target’s body. Fishing rods push away on contact. Reeling only removes the hook.
- Rod contact requires an unobstructed line from the angler to the target. At identical horizontal positions the cast supplies the push direction. A pearl requires an active owner in its launch world. Glancing hits first try to clear the contacted face without sliding sideways along it. A corner fallback checks up to two blocks along the incoming path and stops at intervening solids.

- Projectile constants were read from the local Java 1.7.10 client. The fishing hook loses 0.04 vertical speed and then 8% of its velocity every tick, so it drops much earlier than a snowball. Pearls, potions, arrows, eggs and snowballs start along the look vector and do not inherit the thrower's movement.
- A fully drawn bow is critical. It adds a random zero to half the arrow damage plus one, which gives 6 to 10 damage for a plain bow at point-blank range. Partial draws have no bonus. The rod push of 0.37 and 0.29 is a tuned value, not a legacy constant.
- A block, use or drop action received during a position correction, in a menu or after death is refused with an inventory update and an acknowledgement. The client then removes its predicted block.

## Reproducible sequences

Run `cargo test -p obsidian-combat legacy_combo` for the input and immunity sequence. Times are milliseconds relative to a fixed test clock. These checks pin Obsidian’s global defaults and do not claim a measured match to a particular historical server.

| Time | Input or event | Expected result |
| --- | --- | --- |
| 1000 | Sprint, diamond sword, stationary target | 8 damage, 0.9 horizontal and 0.5 vertical velocity |
| Before 1499 | Keep W held and strafe, then release and press W with sprint | Only the fresh forward edge rearms sprint |
| 1499 | Repeat the swing | No damage or impulse |
| 1500 | Target blocks the hit | 4.5 damage, fresh sprint impulse |
| 1600 | S tap, target drops block, same sword hits again | 3.5 additional damage, no extra impulse |
| 2000 | Next full hit | 8 damage and sprint impulse |

Run `cargo test --workspace rod_to_sword_combo` for one overlapping cast, two ticks, a reel and the melee calculation with the observed rod velocity. The test feeds that velocity directly to the calculation. Network delay and client countersteering can change the observed velocity in play.

## Visual reference

In [Painful’s 2016 Badlion Build UHC Ranked recording](https://www.youtube.com/watch?v=BhN0KU3_72Y&t=152s) the fight moves from bow pressure at 2:32 to close contact by 2:42. Around 2:52–2:53 the opponent lands and moves away, the player swings several times and switches to the fishing rod. This is a useful sequence for checking spacing and responsiveness. The recording cannot establish movement input, RTT, client build or server impulse constants. Its frame rate and unknown latency also rule out deriving knockback from it, so the constants come from the 1.7.10 client instead. Keep one global profile and compare server samples in the Combat view.

## Acceptance checks

Run the workspace unit tests without starting a match. For live verification use two consenting clients with the same equipment. Compare repeated forward input against a release and fresh press. Repeat diagonal sprint jumps near a wall and crouch under a low ceiling. Record attempted distance, rewind, sprint state, blocking, impulse and rejection reason from the Combat dashboard. Repeat at low and high latency. The trajectory preview assumes flat terrain and no countersteering.
