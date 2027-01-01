# Torrents

Kobload can play a torrent, or download it, without a debrid service. What does that depends on the torrent:

- **Public torrents** use the built-in engine, `kobload-torrent`. It finds peers, fetches the pieces the player asks for first, then downloads the rest. Everything it sends for them goes through a WireGuard tunnel inside the engine.
- **Private torrents** use your Transmission. Private trackers approve clients by name, and the built-in engine is not one they know, so it refuses private torrents unless you [set their site to use it](#choosing-an-app-for-a-site). It never pretends to be another client.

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

In Settings, under VPN, paste a WireGuard file from your provider. Until there is one, and whenever the tunnel drops, the engine sends nothing at all, except for torrents of private sites you set to [skip the VPN](#skipping-the-vpn).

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

Settings, Torrents, "Play torrents with":

| Choice | Public torrents | Private torrents |
|---|---|---|
| Built-in engine, private on Transmission (default) | Engine | Transmission |
| Built-in engine only | Engine | Not offered |
| Always Transmission | Transmission, on its own connection | Transmission |

A site set to a download app of its own goes before this table, for streaming and for downloads.

Otherwise kobload goes by the site a torrent came from:

- A site definition says whether its site is public. MyAnonamouse and TorrentDay are private.
- A Torznab site is what its "Tracker" setting says. On Automatic, kobload goes by the feed, as Prowlarr and Jackett mark each result public or private, and takes the site as public if the feed doesn't say. Semi-private counts as private, and so does a feed that mixes both.
- Feeds synced from a connected Prowlarr use what Prowlarr says about each site. Results of searches made through that connection don't say, so those stay on Transmission.

If a private torrent does turn up on a site taken as public, the engine sees the torrent's private flag and refuses it. For a site reached by magnet links that is only known after asking its tracker, so set such a site to Private yourself.

## Downloads

Once a VPN is added, ordinary downloads from public sites use the engine too. It appears among the download apps as "Torrent engine", and kobload picks it by itself; there is no default to set.

- Which protocol goes first, and how long the other one waits, is decided before a client is picked. With usenet first and a delay, the engine only gets what usenet didn't have by then.
- A debrid download client, if you have one, still takes the releases of sites that are set to use it.
- kobload also keeps an index of public torrents. Once a debrid service or this engine is set up, kobload fills it by itself: with the new releases of the public sites you added, and with the lists of YTS, EZTV and The Pirate Bay, whether you added those or not. "Read public lists" under Settings, Streaming hash index (an advanced setting) turns those lists off. Bitmagnet adds to it if you run one. Streaming uses it unless you turn it off under Settings, Where we look, Stream sources, which is also where you choose what else is asked and when. Debrid downloads always use it. Ordinary downloads do only if you turn on "Download from the torrent index too", and then take only what trackers report at least three seeders for at that moment, as the counts stored in the index go stale.
- A private torrent never stays on the engine, unless its site is set to use the engine. If one turns up on a site that calls itself public, it goes to Transmission instead.
- While the VPN is down, or nobody shares the torrent yet, the download waits and is tried again. It never goes out on the server's own connection, unless it is from a private site set to [skip the VPN](#skipping-the-vpn).
- A download that gets nothing new for six hours fails, and kobload looks for another release.
- Once imported, a torrent seeds until its ratio or time is reached, and is then deleted.

To keep downloads on Transmission, set "Use the built-in engine for" to "Streaming only", or turn the "Torrent engine" app off.

Sites have a setting of their own: one marked "Streaming only" is never searched for downloads. Public sites added in one go start that way, so set those you also want to download from to "Both".

## Choosing an app for a site

Every site has "Download with" and its own seeding rules, under Settings, Where we look, in the site's Advanced block. "Automatic" works as described above. Pick an app and it takes everything from that site. If that app is turned off or removed, or is the engine and there is no VPN for it to use, the site is back on Automatic.

"Seed to ratio" and "Seed for" end seeding at whichever is reached first. With both empty, the download app's own rules apply; for the engine those are under Settings, Torrents. With only one set, the engine goes by that one alone, while Transmission still applies its own limit for the other.

### Private sites on the built-in engine

This is your risk to take, so read the site's rules first. Many only allow certain clients, and some don't allow VPNs. The engine announces itself as `kob-torrent`, with peer IDs starting `-KB0100-`, from your VPN's address unless you tell it otherwise. A site could turn it away or act against your account.

For a private site set to use it, the engine:

- finds peers only through the torrent's own tracker: no DHT, no peer exchange, and none of the extra trackers from settings
- tells one of the torrent's trackers at a time, so your traffic isn't counted twice
- keeps the torrent until its seeding rules are met, even if the disk runs low
- stops counting seeding time while the VPN it uses is down or the tracker turns it away
- needs the site's `.torrent` file. Looking up a magnet link would ask the public DHT, so magnets from private sites go to Transmission

If the tracker turns the engine away, a play says why at once, and a download fails with the tracker's reason after ten minutes.

Peers can only connect to the engine if your VPN forwards a port. Without one it can only share with peers it reaches itself, so a seeding time is easier to meet than a ratio.

### Skipping the VPN

A private site set to use the engine also has "Skip the VPN", off by default. Turned on, the engine fetches and seeds that site's torrents on the server's own connection. The site, and everyone sharing its torrents, then see your home address, as they do when Transmission runs without a VPN.

- It suits sites that don't allow VPNs, and makes a ratio easier to reach: forward `TORRENT_DIRECT_PORT` (51414, TCP) on your router to the server, and peers can connect to you. The port is only open while the engine has such a torrent. Give it a different one than Transmission's.
- It is only there for private sites. Anyone can watch a public torrent, so those always use the VPN, and kobload ignores the setting if a site turns out to be public.
- The two connections are kept apart. A torrent stays on the one it started on, so changing the setting only affects torrents added later, and a VPN that drops never moves a torrent to your own connection. Speed limits cover both together.
- If every site you use the engine for skips the VPN, you don't need to add one.
- Searching the site and fetching its `.torrent` files is separate: that follows "Searching sites" under VPN.

## Private torrents

Playing one is a real download, with its site's seeding rules. That has consequences on Transmission:

- Nothing is fetched until someone presses play. Kobload never opens a private torrent just to check it.
- The whole torrent is downloaded and stays in Transmission to seed, even if you stop watching.
- Season packs aren't offered for a single episode.
- A private site is searched for streams only if its Streaming setting is not "Never", and then, unless you move it under Settings, Where we look, Stream sources, only when quicker sources found nothing.
- If the start isn't here within a few seconds, the player shows how the download is going and starts by itself once it is. This is common with large pieces: Transmission asks several peers for parts of each piece, and one slow peer holds up the whole of it. Its settings can't hurry this: the peer limit drops fast peers as readily as slow ones, and a file's first and last pieces come first whatever the order.
- "Instant" means the start of the file is downloaded and checked, not just that the torrent is in Transmission.
- Seeking is slower than on the engine. Transmission can be told where to continue, but it already has requests queued with its peers.

## Seeding public torrents

The engine shares while it plays, then keeps seeding until the ratio or time in settings, or its site's own, whichever comes first. Streamed torrents are deleted a set number of days after they were last played.

## Limits

The engine reaches peers over TCP and uTP, encrypted if they insist on it. Peers can only connect to it over TCP, and only if the VPN forwards a port or, for sites that skip the VPN, your router does.

## How it reaches the engine

The engine's port carries signed stream URLs, which expire after six hours, and a control API and proxy that need `TORRENT_CONTROL_KEY`. Publish it on a LAN address only; the firewall advice in [usenet-engine.md](usenet-engine.md#3-exposure-and-firewall) applies to it as well.
