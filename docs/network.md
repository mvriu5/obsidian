# Connection management

Configure these values in the existing `[network]` section of `obsidian.toml`. Restart the server after changing them.

| Option | Default | Accepted values |
| --- | --- | --- |
| `login_queue` | 12 | 0–128 waiting connections, 0 rejects at capacity |
| `login_wait_seconds` | 8 | 1–15 seconds |
| `reconnect_grace_seconds` | 20 | 0–120 seconds, 0 disables priority |
| `outbound_kib_per_second` | 2048 | 64–65536 KiB/s per play connection |
| `adaptive_delivery` | true | true or false |

## Admission

Login waits happen after any required authentication and before configuration. The queue is first come, first served within each priority group. A previously verified account reconnecting inside the grace interval receives priority if the queue has room. No slot is reserved. The normal duplicate account and ban checks still apply. Disconnects retain existing match and forfeit rules. Offline UUID claims cannot qualify for priority.

Status queries bypass admission. Direct non-loopback clients have a limit of 12 login attempts per source IP per ten seconds and eight simultaneous sockets per IP. A shared connection behind NAT can hit this limit. Loopback and trusted proxy logins skip the attempt counter. Configure any additional client-specific limits on the proxy.

## Delivery and diagnostics

The play writer accounts for compressed frame bytes, including length headers. The bandwidth budget allows a quarter second of burst credit and one full batch before charging excess to subsequent writes. Login, registry transfer and TCP/IP overhead are excluded. Monitor the connection table before lowering the limit. Persistent backlog means the client or route cannot keep up.

The writer preserves FIFO ordering. It ends a batch on disconnects, hurt, velocity and keep-alive packets. During sustained bandwidth pressure, large uncached frames use zlib level 3. Repeated light and section updates use 64 shared cache slots with exact payload comparisons. Cached bytes are copied before per-connection encryption.

The dashboard reports client upload and download in bytes per second, backlog in packets and peak write time in milliseconds including pacing. Rates cover the last sample interval, approximately one second. Ping is the latest keep-alive round trip. Jitter smooths absolute differences between successive measurements. Until a response arrives, quality can still fall due to write delays or backlog.

Adaptive delivery reduces bulk terrain work under pressure and gradually restores it. Distant players beyond 32 blocks can receive fewer movement updates outside fights. The next delivered movement uses an absolute position after a skipped update. Rewind uses smoothed latency bounded to 30 ms below and 15 ms above the latest measurement. Disabling adaptation retains the configured bandwidth limit and server-wide terrain budget.
