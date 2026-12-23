# Torrent streaming

Kobload can play a torrent without a debrid service. What plays it depends on the torrent:

- **Public torrents** play on the built-in engine, `kobload-torrent`. It finds peers, fetches the pieces the player asks for first, then downloads the rest. Everything it sends goes through a WireGuard tunnel inside the engine.
- **Private torrents** play on your Transmission. Private trackers approve clients by name, and the built-in engine is not one they know, so it refuses private torrents outright and never pretends to be another client.

Search results show both beside debrid and usenet, under one provider called "Torrents". Cached debrid copies rank first; public torrents are ranked by how many people the trackers say are sharing them right now.

## Setup

### 1. The engine

The engine is the `torrent` service in `docker-compose.yml`, behind the `torrent` profile. In `.env`:

```bash
COMPOSE_PROFILES=torrent            # or usenet,torrent
TORRENT_CONTROL_KEY=<openssl rand -hex 32>
TORRENT_STREAM_SECRET=<openssl rand -hex 32>
TORRENT_ENGINE_URL=http://torrent:7091
# Where Kobbler reaches the engine: normally this host's LAN IP.
TORRENT_STREAM_BASE_URL=http://192.168.1.20:7091
TORRENT_BIND=192.168.1.20
```

The API refuses to start with only some of these set. Torrents are stored under `TORRENT_DOWNLOAD_DIR` (`/downloads/torrents`), and the engine stops fetching when less than `TORRENT_FREE_SPACE_FLOOR_GB` is free.

### 2. The VPN

In Settings, How we download, VPN, paste a WireGuard file from your provider. Until there is one, and whenever the tunnel drops, the engine sends nothing at all.

The nearest location is usually the fastest. The tunnel lives inside the engine, so it needs no extra container permissions and leaves the rest of the server's traffic alone. Two switches send more through it, both off by default:

| Switch | Worth knowing |
|---|---|
| Searching sites | A private site may object to a login from a new address |
| Debrid services | Some block or limit VPN addresses |

If the VPN goes down, traffic you switched on fails rather than going out directly. If your provider forwards a port, enter it under Advanced: more peers can then connect to you.

The tunnel asks the system for 4 MiB socket buffers. If `sysctl net.core.rmem_max` on the host is lower, raising it to `4194304` keeps bursts from many peers from being dropped.

### 3. Transmission

Streaming needs Transmission 4.1 or later as a download app, and its download folder (and incomplete folder, if it has one) mounted in the API container at the same path. Kobbler reads these streams from the API, so `KOBLOAD_PUBLIC_URL` must be an address Kobbler can open.

## What plays what

Settings, How we download, Torrent streaming, "Play torrents with":

| Choice | Public torrents | Private torrents |
|---|---|---|
| Built-in engine, private on Transmission (default) | Engine | Transmission |
| Built-in engine only | Engine | Not offered |
| Always Transmission | Transmission, on its own connection | Transmission |

Kobload only treats a torrent as public or private when its source says so: a site definition's type, or a built-in handler such as MyAnonamouse. Torznab feeds (Prowlarr, Jackett) don't say, so their torrents are not offered here; debrid can still play them.

## Private torrents

Playing one is a real download, with its site's seeding rules. That has consequences:

- Nothing is fetched until someone presses play. Kobload never opens a private torrent just to check it.
- The whole torrent is downloaded and stays in Transmission to seed, even if you stop watching.
- Season packs aren't offered for a single episode.
- Private sites are only searched when quicker sources found nothing.
- Seeking is slower than on the engine. Transmission can be told where to continue, but it already has requests queued with its peers.

## Seeding public torrents

The engine shares while it plays, then keeps seeding until the ratio or time in settings, whichever comes first. Streamed torrents are deleted a set number of days after they were last played.

## Limits

The engine speaks plain BitTorrent over TCP. It has no uTP and no protocol encryption, so peers that insist on either are out of reach.

## How it reaches the engine

The engine's port carries signed stream URLs, which expire after six hours, and a control API and proxy that need `TORRENT_CONTROL_KEY`. Publish it on a LAN address only; the firewall advice in [usenet-engine.md](usenet-engine.md#3-exposure-and-firewall) applies to it as well.
