# Video Review

Watch a cut, leave timestamped notes and track changes across versions.

**Use when** someone wants to watch a rendered video and give timestamped feedback on the LAN.

Requires the optional media companion described in media/README.md. Create a review
with `jelly-media review final.mp4 --jelly youtube:demo --title "Demo"`.
Use that same Jelly ID for later cuts. Or make an empty Jelly with this recipe,
then use the upload link to add a cut. Keep the original render separately.

Watch on the home network. Choose a browser profile, pause at a time, add feedback
and use Send when finished. Approval belongs only to the selected cut.
Read `jelly state youtube:demo` for the versions, notes and decisions.
A reviewer can change their verdict. A new request for changes clears approval.
Do not treat review approval as permission to publish.

Use resolve with src, the original zero-based notes index and a resolved boolean. Resolving a change or question records who handled it without changing the verdict. The version picker shows remaining work per cut.
