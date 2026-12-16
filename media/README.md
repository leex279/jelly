# Jelly media

Optional LAN companion for large temporary files. Requires Python 3.10+ and SQLite.
The Jelly daemon remains unchanged. Keep your original renders elsewhere.

## Container deployment

Follow the [host and nginx setup guide](HOST.md) to provision the volume,
install the service, enable the [nginx snippet](nginx/jelly-media.conf),
verify playback and enable cleanup. It also covers upgrades and recovery.
Keep this service on a trusted LAN. Anyone with access can upload files
and read media URLs. Jelly profiles identify reviewers and confer no access control.

## Upload from a workstation

Use your fork CLI and set the same LAN origin you open in the browser.
Run `jelly use http://jelly.home.arpa` with your actual address, then
`jelly identity` to check your name. Select your profile separately in the browser.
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

Choose **Upload media** from an active Jelly's actions menu or browse to
`/files/` and select the Jelly. The menu appears when the page detects
the companion at `/files/status`. For a video-review Jelly,
the browser also appends a version. The browser uses its existing Jelly profile.
All other uploads return a link for use in a view. For an empty review,
create it first with `jelly make youtube:example --recipe video-review`.

Send the returned review link to the reviewer on the LAN. Select a cut,
pause at a specific time, save feedback and click a note to seek back.
Each distinct cut has its own notes and verdict. Approving a cut does
not publish it. Read [the review workflow](../skill/recipes/video-review/RECIPE.md)
for the agent handoff.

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
expired files. Use **Prevent auto-archive** on reviews needed longer than Jelly's auto-archive
period. Service metadata and originals must stay together when restoring a volume.

Run `python3 -B media/test_media.py` for the isolated storage and HTTP tests.
