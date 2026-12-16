# Host Jelly media on a private LAN

This guide assumes a working Jelly daemon and a Debian-style container with
systemd. Run the Proxmox commands on the hypervisor. Run the remaining
administrative commands as root **inside the container** from the fork's
repository root. Replace `http://jelly.home.arpa` with the exact origin used
by browsers, including any nonstandard port. No public DNS is required.

| Request | Destination | Role |
| --- | --- | --- |
| `/`, `/j/`, `/api/`, `/api/ws` | Jelly on `127.0.0.1:7878` | Jelly content, state and live updates |
| `/files/`, `/files/status`, `/files/upload`, `/files/link` | Companion on `127.0.0.1:7880` | Browser and CLI uploads, capacity and references |
| `/media/<id>` | nginx reads `/srv/jelly-media/objects/` | Playback, byte ranges and downloads |

Keep both daemons on loopback. Restrict **all** routes to trusted devices at
the firewall or nginx server level. The companion has no login. Anyone with
access can upload and read media. A profile identifies a reviewer. It does
not restrict access. See [Jelly's trust model](../docs/internals.md#the-trusted-address).

## 1. Provision the volume on Proxmox

Back up Jelly's home, nginx configuration and container configuration.
Inspect the container's existing mount slots and storage first.

```sh
# Proxmox host only. Example ID, storage pool and mount slot.
CT=123
pct config "$CT"
pvesm status
```

If `/srv/jelly-media` already has a dedicated volume, reuse it and skip
allocation. Otherwise choose a **free** mount slot and a pool that supports
container volumes. The example uses `mp0` and `local-lvm`. Never replace
an occupied slot. Check the target folder for existing content before mounting.

```sh
# Proxmox host only, after verifying the example values above.
pct set "$CT" -mp0 local-lvm:5,mp=/srv/jelly-media,backup=0
pct config "$CT"
pct exec "$CT" -- findmnt --mountpoint /srv/jelly-media
```

If the mount is pending, schedule a container restart and repeat the check.
`backup=0` excludes this temporary volume from Proxmox container backups.
A restored Jelly home can therefore contain links to missing media. Keep
original renders separately. On another Linux host, mount a dedicated
persistent 5 GiB filesystem at the same path before proceeding.

## 2. Prepare accounts and storage inside the container

The supplied units assume the nginx worker group is `www-data`. Check with
`nginx -T`. If different, use the actual worker group in these commands
and in `SupplementaryGroups` for both services. Keep the primary group
private to `jelly-media`.

```sh
set -eu
mountpoint -q /srv/jelly-media
findmnt --mountpoint /srv/jelly-media
df -h /srv/jelly-media
# Install missing packages on Debian or Ubuntu.
apt-get install nginx python3 curl util-linux
python3 -c 'import sqlite3, sys; assert sys.version_info >= (3, 10); print(sqlite3.sqlite_version)'
getent group jelly-media >/dev/null || groupadd --system jelly-media
id jelly-media >/dev/null 2>&1 || useradd --system -g jelly-media \
  --home-dir /nonexistent --no-create-home --shell /usr/sbin/nologin jelly-media
id jelly-media
getent group www-data
```

Confirm this is the dedicated mount and the account is the intended
non-login service account before setting permissions. The commands
change the directories only. Do not recursively change the entire volume.

```sh
set -eu
root=/srv/jelly-media
mountpoint -q "$root"
chown jelly-media:www-data "$root"
chmod 0750 "$root"
install -d -o jelly-media -g www-data -m 2750 "$root/objects"
install -d -o jelly-media -g jelly-media -m 0700 "$root/staging"
stat -c '%U:%G %a %n' "$root" "$root/objects" "$root/staging"
```

| Path under the mount | Owner and mode | Purpose |
| --- | --- | --- |
| Volume root | `jelly-media:www-data 0750` | Traversal for nginx |
| `objects/` | `jelly-media:www-data 2750` | Only this directory is served |
| `objects/<id>` | `jelly-media:www-data 0640` | Completed uploads |
| `staging/` | `jelly-media:jelly-media 0700` | Private partial uploads |
| `library.sqlite` | Service account, private group | References and grace-period timestamps |

Keep staging and objects on the same filesystem for atomic renames.
The service explicitly sets the destination group before renaming.
Filesystem overhead and reserves reduce usable space below 5 GiB.
The application also caps completed objects at 5 GiB.

## 3. Install and check the companion

Use the repository files from the same revision. The unit runs from
`/opt/jelly-media` because `ProtectHome=yes` blocks access to `/root`.
The supplied units require the dedicated mount.

```sh
set -eu
mountpoint -q /srv/jelly-media
install -d -m 0755 /opt/jelly-media
install -m 0644 media/jelly_media.py media/upload.html /opt/jelly-media/
install -m 0644 media/jelly-media*.service media/jelly-media*.timer /etc/systemd/system/
systemctl daemon-reload
```

The default local Jelly URL is `http://127.0.0.1:7878`. If different, add
`JELLY_URL=http://127.0.0.1:YOUR_PORT` to `/etc/default/jelly-media` and
adjust `DAEMON` below. Both systemd services read this file. Keep the
mount path, nginx alias and unit paths consistent.

```sh
set -eu
DAEMON=http://127.0.0.1:7878
curl -fsS "$DAEMON/api/version"
curl -fsS "$DAEMON/api/jellies" >/dev/null
systemctl enable --now jelly-media.service
systemctl is-active jelly-media.service
curl -fsS --retry 5 --retry-connrefused http://127.0.0.1:7880/files/status
runuser -u jelly-media -- env JELLY_URL="$DAEMON" \
  /usr/bin/python3 /opt/jelly-media/jelly_media.py cleanup --dry-run
```

Expect JSON with `service` set to `jelly-media`, a limit of 5368709120
bytes and an available byte count. Check the dry run's `expired` list
before enabling cleanup. Verify the daemon is serving the intended home.
An empty inventory is valid and can eventually expire all media.

## 4. Connect nginx

For an existing working Jelly site, keep the current daemon and WebSocket
routes. Inspect `nginx -T` for conflicting locations, access controls and
inherited headers. Rules in a sibling `location /` do not cover the new
locations. The snippet sets response headers for media, so repeat any
required parent [add_header rules](https://nginx.org/en/docs/http/ngx_http_headers_module.html#add_header)
there if necessary. Review any existing snippet before replacing it.

```sh
install -d -m 0755 /etc/nginx/snippets
install -m 0644 media/nginx/jelly-media.conf /etc/nginx/snippets/jelly-media.conf
```

Include the [versioned snippet](nginx/jelly-media.conf) **once** in the
existing LAN `server` block, outside all other locations.

```nginx
include /etc/nginx/snippets/jelly-media.conf;
```

For a new proxy, first run `jelly trust http://jelly.home.arpa` **as the
Jelly daemon user with the daemon's JELLY_HOME**. This changes its single
trusted origin. Skip this step if the current LAN origin already works.
Here is a minimal alternative server block for a firewall-restricted LAN.
Adapt the hostname and listener. Do not install a second copy of the include.

```nginx
server {
    listen 80;
    server_name jelly.home.arpa;

    include /etc/nginx/snippets/jelly-media.conf;

    location / {
        proxy_set_header Host $http_host;
        proxy_pass http://127.0.0.1:7878;
    }

    location = /api/ws {
        proxy_http_version 1.1;
        proxy_set_header Host $http_host;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 3600s;
        proxy_pass http://127.0.0.1:7878;
    }
}
```

Keep the original Host and [WebSocket upgrade headers](https://nginx.org/en/docs/http/websocket.html).
The upload route alone raises the body limit. It uses HTTP/1.1 with
[request buffering disabled](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_request_buffering)
to avoid staging another large copy on the container root disk. Preserve
the full `/files/` path upstream. Serve only completed objects at `/media/`.

```sh
nginx -t && systemctl reload nginx
```

## 5. Verify the LAN path before enabling cleanup

From a workstation with the [media CLI](README.md#upload-from-a-workstation)
and its Jelly profile configured, choose a **new disposable ID** and an MP4
larger than 25 MiB. Use a short test clip first and repeat with a 1 GiB
file when space allows. Set the origin and filename for your environment.

```sh
set -eu
ORIGIN=http://jelly.home.arpa
FILE=sample.mp4
ID="media-test:check-$(date +%s)"
curl -fsS "$ORIGIN/files/status"
curl -fsS "$ORIGIN/files/" >/dev/null
jelly-media review "$FILE" --url "$ORIGIN" --jelly "$ID" --title "Playback check" --json
```

Open the returned `link`. For the next commands set `KEY` to the returned
`id` (the hash **including** the extension). The upload JSON's `url`
is the relative media path. Run these checks from the same workstation.

```sh
set -eu
KEY=replace-with-returned-media-id.mp4
MEDIA_URL="$ORIGIN/media/$KEY"
CHECK=$(mktemp -d)
curl -fsS -D "$CHECK/headers" -r 0-1023 "$MEDIA_URL" -o "$CHECK/range"
grep ' 206 ' "$CHECK/headers"
grep -i '^Content-Range: bytes 0-1023/' "$CHECK/headers"
test "$(wc -c <"$CHECK/range")" -eq 1024
curl -fsS -r 1048576-1049599 "$MEDIA_URL" -o "$CHECK/middle"
test "$(wc -c <"$CHECK/middle")" -eq 1024
curl -fsS "$MEDIA_URL" -o "$CHECK/download"
cmp "$FILE" "$CHECK/download"
echo "Verified download in $CHECK"
```

Remove the temporary workstation copy after checking it. In the container,
set `KEY` to the same completed object ID and check the worker account.

```sh
set -eu
KEY=replace-with-returned-media-id.mp4
runuser -u www-data -- test -r "/srv/jelly-media/objects/$KEY"
runuser -u www-data -- test ! -x /srv/jelly-media/staging
runuser -u www-data -- test ! -r /srv/jelly-media/library.sqlite
```

Confirm `/media/` does not list files and `/media/library.sqlite` returns
404. On a phone, use **Upload media** or **+ Version** to upload a different
cut. Check playback and seeking. Save a timed note, click it on a second
device, and verify that approval applies only to the selected cut.
Archive the disposable Jelly when finished. Leave household content alone.

After reviewing the dry run in step 3, enable the timer in the container.

```sh
systemctl enable --now jelly-media-cleanup.timer
systemctl list-timers jelly-media-cleanup.timer
journalctl -u jelly-media.service -u jelly-media-cleanup.service -n 50 --no-pager
```

The persistent hourly timer can run after a missed schedule. The seven days
start when cleanup first observes no active references. A restore must be
observed by cleanup to reset that clock. See [retention](README.md#retention-and-storage).

## Diagnose failures

| Symptom | Checks |
| --- | --- |
| Service refuses to start | Verify the mount with `findmnt --mountpoint /srv/jelly-media`, the installed files and service logs. Never bypass the mount check to write on the root disk. |
| No upload action or 404 | Check `/files/status` locally on 7880 and through nginx. Check the include and upstream path. Reload the Jelly page after enabling the service. Older servers can use `/files/` directly. |
| HTTP 413 | Confirm the upload goes to `/files/upload` and every proxy permits its size. The ordinary Jelly asset endpoint still has a 25 MiB limit. |
| HTTP 502 or broken pipe | Check service health and nginx error logs. With streaming, an early refusal can appear as 502 if nginx is still sending the body. Check the target exists, is active, fits and no other upload or cleanup holds the write lock before retrying. |
| HTTP 503 or 507 | Check the journal, `df -h`, available bytes and concurrent uploads. Reusing an existing ID with `jelly-media link` avoids a second upload. |
| HTTP 403, missing video or no seeking | Check the object ID, group, directory traversal, alias and byte-range tests. Verify the browser supports the codec. The service does not transcode. |
| Live notes do not arrive | Verify the exact trusted origin, forwarded Host and WebSocket upgrade. Check that both browsers opened the same Jelly and cut. |

## Upgrades, backup and rollback

- **Upgrade** from a reviewed revision. Reinstall step 3's files, run
  `systemctl daemon-reload` and `systemctl restart jelly-media.service`.
  Restart the timer if its unit changed. Diff the nginx snippet against local
  settings before applying changes. Repeat the status, dry run and range checks.
  A Jelly binary update alone does not update files in `/opt/jelly-media`.
- **Backup and restore** the Jelly home and media as a consistent set if you
  need recoverable reviews. Pause writes, stop the timer and both media
  services before copying the volume. Preserve object ownership and SQLite
  metadata. Restore the correct home and mount before starting the service,
  then verify the inventory and dry run before restarting the timer.
- **Roll back** by removing the include, testing and reloading nginx, then
  disabling the timer and service with `systemctl disable --now jelly-media-cleanup.timer jelly-media.service`.
  Stop any active cleanup job. Keep the mounted data and Jelly home intact.
