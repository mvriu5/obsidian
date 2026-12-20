# syntax=docker/dockerfile:1
FROM node:22-bookworm-slim AS dashboard
WORKDIR /src/dashboard
COPY dashboard/package*.json ./
RUN npm ci --no-audit --no-fund
COPY dashboard/ ./
COPY tools/lab/public/ /src/tools/lab/public/
COPY tools/lab/rules.mjs /src/tools/lab/rules.mjs
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock server-icon.png ./
COPY src/ src/
COPY obsidian-combat/ obsidian-combat/
COPY plugins/practice/ plugins/practice/
COPY plugins/*.wat.example plugins/
COPY tools/lab/public/ tools/lab/public/
COPY --from=dashboard /src/dashboard/dist/ dashboard/dist/
COPY dashboard/index.html dashboard/index.html
RUN cargo build --locked --release --bin obsidian

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 obsidian \
    && useradd --no-create-home --uid 10001 --gid obsidian --home-dir /data obsidian \
    && install -d -m 0750 -o obsidian -g obsidian /data
COPY --from=build /src/target/release/obsidian /usr/local/bin/obsidian
COPY --from=dashboard /src/dashboard/dist/NOTICE.txt /usr/local/share/obsidian/NOTICE.txt
COPY deploy/container.toml /usr/local/share/obsidian/obsidian.toml
WORKDIR /data
USER 10001:10001
VOLUME ["/data"]
EXPOSE 25565/tcp
STOPSIGNAL SIGINT
ENTRYPOINT ["/bin/sh","-ec","umask 027; if [ ! -e obsidian.toml ]; then cp -n /usr/local/share/obsidian/obsidian.toml obsidian.toml; fi; exec /usr/local/bin/obsidian"]
