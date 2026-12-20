# Linux and container operations

## Linux x86-64

Use a normal service account with a private writable working directory. Releases target Debian 12 x86-64 or compatible systems. Download the matching tarball and SHA256SUMS from the [release page](https://github.com/mvriu5/obsidian/releases). Verify the checksum against a trusted copy. In a clean directory containing only those downloads, run the following commands.

```sh
sha256sum --check --ignore-missing SHA256SUMS
mkdir -m 750 server
tar -xzf obsidian-v*-linux-x86_64.tar.gz -C server
cd server
./obsidian
```

The packaged configuration enables Practice and online authentication. Both the game and dashboard listen on loopback. Keep the dashboard private. Set the game bind address under `[network]` in `obsidian.toml` if you need remote connections. Set operators explicitly. Stop with Ctrl+C or the console command `obsidian stop`. A process supervisor should send SIGINT and can restart on exit status 75. Allow time for backups.

## Binary updates

Python 3.11+ is needed only for the updater. Keep the hidden `.obsidian-update` directory alongside `obsidian`. Run the following in the installation directory.

```sh
python3 update.py check
# Back up the entire installation and stop Obsidian before continuing.
python3 update.py upgrade
# Start the server and verify the update.
./obsidian
```

The updater requests the latest stable release from GitHub over HTTPS. It checks the fixed asset name, version, length, GitHub SHA-256 digest and ELF architecture. Use `python3 update.py upgrade --sha256 HASH` to require an additional independently obtained digest for the standalone binary. A checksum from the same GitHub account relies on that account's trust. A missing digest aborts installation. The updater does not execute a downloaded installer or start the server.

The updater takes the same Linux session lock as the server. It keeps the old binary under its SHA-256 digest, stages the new file locally and replaces the executable atomically. It leaves the configuration, worlds, plugins and updater untouched. After stopping the server, use `python3 update.py rollback` to restore the previous verified binary offline. Rollback does not reverse database or world migrations. Restore the matching data backup separately when required. Keep backups off the host and budget disk space for retained binaries.

## Docker

Build from the repository root or pull a published tag such as `ghcr.io/mvriu5/obsidian:v0.30.0` once available.

```sh
docker build --platform linux/amd64 -t obsidian:local .
docker run -d --name obsidian --stop-timeout 120 --restart on-failure \
  -v obsidian-data:/data -p 127.0.0.1:25565:25565 obsidian:local
docker logs -f obsidian
docker stop -t 120 obsidian
```

The runtime uses UID and GID 10001, a persistent `/data` working directory and SIGINT for shutdown. Grant that account write access when using a bind mount. The first launch seeds an authenticated game listener on the container network. The example publishes it only to localhost. Local automatic administrator rights and the dashboard are disabled. Keep online mode on for any non-loopback listener.

To upgrade, back up the stopped data volume, remove the stopped container without deleting the volume and recreate it with the new image tag. To roll back, reuse the previous tag and a compatible backup. The binary updater is for native installations only.

## Release automation

The GitHub Actions workflow builds the React dashboard and Rust executable from locked dependencies inside Docker. It runs offline packaging and updater tests and extracts the server binary from the runtime image without starting the game. A manual workflow run only creates temporary build artifacts. A pushed stable tag matching the root Cargo version, for example `v0.30.0`, also publishes a versioned GHCR image and GitHub release. Protect release tags and grant the publication job repository contents and package write access. Set package visibility in GHCR as needed.

Run offline release tests with `python3 -B -m unittest discover -s deploy -p 'test_*.py'`.
