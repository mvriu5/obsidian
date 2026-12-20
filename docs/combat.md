# Combat and movement

The server uses the same combat and reach settings for every kit and arena. Gear, enchantments and a mode’s win condition can change the outcome. At the global defaults, an unobstructed normal hit against a stationary target supplies 0.4 horizontal and 0.4 vertical velocity. A sprint hit in the same direction supplies 0.9 and 0.5. Input positions and animations still come from a modern Java client.

## What the simulation checks

- The melee ray first checks the current body. On a miss, the server can rewind the target by up to 200 ms. Historical poses retain crouch state. A missing bracket cannot grant extra rewind. A gap over 100 ms prevents interpolation. Both current and historical hits use current terrain for visibility.
- The target has one shared immunity window. A stronger replacement hit deals the difference without granting another impulse. Sword blocking cannot increase a weak hit. A reciprocal lethal swing can qualify within 50 ms even when packet arrivals straddle a tick boundary.
- A server impulse sweeps the body vertically and then along its dominant horizontal axis before the other horizontal axis. A wall clips the normal component while a glancing blow can carry the target along the wall. A shared center gives opposite collision pushes keyed by entity ID. Crouching reduces the vertical overlap range.
- Client updates use a bounded displacement budget. An impulse reserves at most one initial horizontal displacement for a burst of packets. Server simulation normalizes forward and sideways input together. Ground acceleration, airborne drag, slippery blocks, steps and ceiling clearance are separate checks.
- Ordinary jumps use the takeoff height for fall damage. Launches above the ordinary jump envelope count from the peak. The three-block threshold uses the same contact tolerance as the collision sweep.
- Airborne projectiles sweep against movement of up to two blocks between consecutive target samples in the same world. New shots, longer gaps in position and world changes use the current target. Impact checks also trace through the projectile hitbox padding toward the target’s body. Fishing rods push away on contact. Reeling only removes the hook.

## Acceptance checks

Run the workspace unit tests without starting a match. For live verification use two consenting clients with the same equipment. Compare repeated forward input against a release and fresh press. Repeat diagonal sprint jumps near a wall and crouch under a low ceiling. Record attempted distance, rewind, sprint state, blocking, impulse and rejection reason from the Combat dashboard. Repeat at low and high latency. The trajectory preview assumes flat terrain and no countersteering.
