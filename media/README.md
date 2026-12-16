# Jelly media

Optional LAN companion for large temporary files. Requires Python 3.10+ and SQLite.
The Jelly daemon remains unchanged. Keep your original renders elsewhere.

## Container deployment

Use the LAN nginx configuration and mount layout in the [#22 handoff](https://github.com/leex279/jelly/issues/22#issuecomment-7785929278).
The prepared service account is jelly-media, the nginx group is www-data.
The service binds to loopback only. Restrict access to trusted household devices
at the proxy or network boundary. This is shared storage with no user authentication.
Do not expose it on a public host. Keep /files/ and /media/ on the same origin as Jelly.

From the repo root on the server, as root, check the volume before installing.
Do not run the service from /root. Leave the existing Jelly service intact.

```sh
set -eu
mountpoint -q /srv/jelly-media
stat -c '%U:%G %a %n' /srv/jelly-media /srv/jelly-media/objects /srv/jelly-media/staging
# Expected jelly-media:www-data 750, jelly-media:www-data 2750, jelly-media:jelly-media 700
install -d -m 755 /opt/jelly-media
install -m 644 media/jelly_media.py media/upload.html /opt/jelly-media/
install -m 644 media/jelly-media*.service media/jelly-media*.timer /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now jelly-media.service
curl -fsS http://127.0.0.1:7880/files/status
curl -fsS http://127.0.0.1:7878/api/jellies >/dev/null
runuser -u jelly-media -- /usr/bin/python3 /opt/jelly-media/jelly_media.py cleanup --dry-run
```

If the local daemon port differs, set JELLY_URL in /etc/default/jelly-media,
restart the service, and supply the same variable to the dry run.
Enable the staged nginx snippet in the existing Jelly server block only once.
Check nginx -t before reload. Verify /files/ and /files/status through the LAN URL.
Upload a disposable MP4 to a test Jelly and use its returned /media/ URL below.

```sh
curl -fsS -D /tmp/jelly-range.headers -r 0-1023 "$MEDIA_URL" -o /tmp/jelly-range.bin
grep ' 206 ' /tmp/jelly-range.headers
test "$(wc -c </tmp/jelly-range.bin)" -eq 1024
systemctl enable --now jelly-media-cleanup.timer
journalctl -u jelly-media.service -u jelly-media-cleanup.service
```

Test playback, seeking and a 1 GB phone upload. On upgrades reinstall the files,
daemon-reload and restart jelly-media.service. Roll back by disabling the timer
and service and removing the snippet include, testing nginx before reload. Leave
the mounted volume intact. No file manager or additional cleanup job is needed.

## Upload from a workstation

Use your fork CLI and set the public LAN origin with jelly use.
Run directly from this checkout with Python, or install the console command
from the repo root with `uv tool install .`. The package includes the video-review
recipe, so the existing Jelly CLI can create reviews before its next upgrade.

```sh
python3 media/jelly_media.py review final.mp4 --jelly youtube:archon-v6 --title "Archon v6"
jelly-media review revised.mp4 --jelly youtube:archon-v6 --title "Archon v6"
jelly-media upload slides.pdf --jelly youtube:archon-v6 --json
jelly-media link MEDIA_ID --jelly youtube:second
jelly state youtube:archon-v6
```

Pass --url on the client to override the saved URL. Use --json to get id,
url, link, bytes and filename for automation. Use a stable project:name across
renders. The review command creates the Jelly once and appends later versions.
MP4 with H.264 and AAC is recommended for phones. Files are not transcoded.
For other Jellies, use the returned relative URL in the view. Non-video files
are served as binary downloads. These URLs only work on this host. Media
does not travel with exports, relay shares or jelly pull.

Browse to /files/ to upload to an active Jelly. For a video-review Jelly,
the browser also appends a version. The browser uses its existing Jelly profile.
All other uploads return a link for use in a view. For an empty review,
create it first with `jelly make youtube:example --recipe video-review`.

## Retention and storage

Only a completed upload becomes visible to nginx. SQLite and partial uploads
are private. Uploads are serialized with cleanup. Retry if busy. A failed
upload can leave a partial file after a crash. The next upload removes it.
Available space is the lower of the 5 GiB cap and usable filesystem space
with a safety margin. Re-uploading identical bytes with the same extension
shares an object but still requires temporary room. Use link to reuse without copying.

Each object has one or more Jelly associations. A move preserves creation time.
Matching timestamps conservatively retain files. The hourly timer starts a
seven-day clock after observing no live association or embedded reference in
a current view or state. A restore observed by the timer cancels expiry. An
unavailable or malformed inventory aborts cleanup. Historical versions in a
review remain referenced while the review is active. Undo cannot recover
expired files. Use Keep on reviews needed longer than Jelly's auto-archive
period. Service metadata and originals must stay together when restoring a volume.

Run `python3 -B media/test_media.py` for the isolated storage and HTTP tests.
