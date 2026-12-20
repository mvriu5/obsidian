# Player skins

Online sessions use the texture properties returned during session verification. Velocity connections keep the profile supplied by the proxy. The optional lookup below applies only to direct offline connections.

## Offline profile lookup

**Start.cmd enables public skin lookups by default.** Each uncached eligible name goes to Minecraft Services. If a matching profile exists, its public account UUID goes to Mojang's session server to request the signed texture property. The services can observe the server's IP address. See [Mojang API documentation](https://minecraft.wiki/w/Mojang_API) for the public profile endpoints.

To disable these requests, start from PowerShell with the following setting.

```powershell
$env:OBSIDIAN_OFFLINE_SKINS = '0'
.\Start.cmd
```

Running the executable directly leaves lookups off unless you set `OBSIDIAN_OFFLINE_SKINS=1`. The isolated Lab server skips these requests.

Only names of 3 to 16 ASCII letters, digits or underscores qualify. The server checks the returned name and UUID against the directory response, then forwards the texture value with its signature to the client. A skin is cosmetic. Anyone who picks the same name in offline mode could display that skin. The lookup never grants permissions, authenticates the connection or replaces the player's UUID.

## Troubleshooting

Reconnect after a skin change. Successful lookups remain in memory for up to 30 minutes and unsuccessful lookups for up to one minute. Restarting clears the cache. A single background worker limits uncached lookups to 240 per ten minutes and keeps at most eight waiting requests. If a lookup fails, the queue is full or the login waits more than 1.8 seconds, the player can still join with a default appearance. Clients must also be able to download the actual texture.
