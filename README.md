# <img src="assets/icons/logo.svg" alt="oxarr logo" width="36" height="36" valign="middle"> oxarr

[![CI](https://github.com/bubuntux/oxarr/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/bubuntux/oxarr/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/bubuntux/oxarr?include_prereleases)](https://github.com/bubuntux/oxarr/releases)
[![GHCR](https://img.shields.io/badge/ghcr.io-oxarr-blue?logo=docker&logoColor=white)](https://github.com/bubuntux/oxarr/pkgs/container/oxarr)
[![License](https://img.shields.io/github/license/bubuntux/oxarr)](LICENSE)

> High-performance, unified media acquisition and streaming daemon written in Rust.

Oxarr consolidates the multi-service `*Arr` ecosystem (Sonarr, Radarr, Prowlarr) and streaming server capabilities (Jellyfin client compatibility) into a single, resource-efficient binary designed to idle in tens of megabytes on local NAS storage.

## Key Features

- **Resource Efficient:** Single binary running on an embedded SQLite database (WAL mode).
- **Hybrid Typed Catalog:** Shared `UUIDv7` entity identity paired with dedicated per-medium tables for movies, movie collections, TV/anime series, music, books, and custom Wasm media types.
- **Dual Plugin System:** Fast native providers for standard protocols (TMDB, TVMaze, Torznab) and sandboxed WebAssembly (Wasm via Extism) for community plugins.
- **Unified Release Engine:** Single parser and scoring pipeline for torrent/Usenet releases.
- **Modern Management UI:** Server-rendered hypermedia dashboard using Axum, Maud, and htmx.

## Deployment

### Docker Compose

Create a `compose.yaml` and start the container with `docker compose up -d` (use `:edge` instead of `:latest` to track `main`):

```yaml
services:
  oxarr:
    image: ghcr.io/bubuntux/oxarr:latest
    container_name: oxarr
    restart: unless-stopped
    user: "1000:1000"
    ports:
      - "8080:8080"
    environment:
      OXARR_DATA_DIR: /data
      RUST_LOG: oxarr=info,tower_http=info,warn
      # Optional: enable TMDB metadata lookups
      # TMDB_API_KEY: your_api_key_here
    volumes:
      - oxarr-data:/data
      # Mount your media library read-only
      - /path/to/media:/media:ro

volumes:
  oxarr-data:
```

To build and load the OCI image locally via Nix:

```bash
nix run .#dockerImage.copyToDockerDaemon
```

### Nix / NixOS

Run directly without installing:

```bash
nix run github:bubuntux/oxarr
```

Or enable the NixOS module in your system flake:

```nix
{
  inputs.oxarr.url = "github:bubuntux/oxarr";

  outputs = { nixpkgs, oxarr, ... }: {
    nixosConfigurations.nas = nixpkgs.lib.nixosSystem {
      modules = [
        oxarr.nixosModules.default
        {
          services.oxarr = {
            enable = true;
            host = "0.0.0.0";
            port = 8080;
            openFirewall = true;
            # environmentFiles = [ "/run/secrets/oxarr.env" ]; # TMDB_API_KEY=...
          };
        }
      ];
    };
  };
}
```

### Prebuilt Binaries

Download the latest archive for Linux (`x86_64`, `aarch64`) or macOS (`aarch64`) from [GitHub Releases](https://github.com/bubuntux/oxarr/releases). Ensure `ffprobe` (from `ffmpeg`) is installed on your `PATH`, then run `./oxarr-server`.

## Development

Oxarr uses a Nix flake (`flake.nix`) to provide a pinned Rust toolchain, the WebAssembly target, `ffmpeg`/`ffprobe`, and SQLite tools.

```bash
# Enter development shell
nix develop

# Check workspace crates
cargo check --workspace

# Run test suite
cargo nextest run --workspace

# Run daemon
server-run
```

## Documentation

- [Architecture & Design Principles](docs/architecture.md)
- [Roadmap & Milestones](https://github.com/bubuntux/oxarr/milestones)
