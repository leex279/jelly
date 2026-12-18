# jelly internals

Contracts between the CLI, the daemon and the runtime. Read this when you change
jelly itself; to use jelly, read [`skill/SKILL.md`](../skill/SKILL.md).

## Startup

The first client command starts a detached daemon if needed, waits for it, and
prints one startup line on stderr. Data lives in `$JELLY_HOME` or `~/.jelly`, just
as with `jelly serve`; on Windows `~/.jelly` is `%USERPROFILE%\.jelly`. No login
service or extra install step is needed.

`jelly serve` still runs in the foreground for manual use and startup diagnostics.
Unreadable or malformed persisted jellies prevent startup rather than serving a
partial store. Run `jelly serve` to see the affected file and error.
For an isolated run: `jelly serve --temp` starts a throwaway daemon on a free port
with a fresh home, prints `jelly on URL` first, and removes the home when stopped;
then use `jelly --url URL ls`. On-demand startup applies only to the default
local endpoint, including `http://localhost:7878` and equivalent URL spellings;
other targets must already be running.

The CLI picks its daemon in `choose_daemon` (`src/main.rs`): `--url`, then
`JELLY_URL`, then the address `jelly use ADDRESS` saved in `use.json` in the
CLI's home (`src/address.rs`), then the default. `jelly use` saves only an
address where `/api/version` answers. A `use.json` that cannot be read fails
every command but `use` and `serve`, so a broken file never falls back to a
daemon on this machine.

## The trusted address

The daemon listens on 127.0.0.1 and has no login. `local_only` in
`src/server.rs` passes a request whose `Host` is a loopback address, or is the
one origin in `trust.json` in the home, which `jelly trust ADDRESS` writes
(`src/trust.rs`). A browser's `Origin` must be the same origin as the `Host` it
came by, and `Sec-Fetch-Site` must not be `cross-site` or `same-site`, at either
address. The file is read for each request that does not name this machine, so
a change needs no restart. No route writes it: the CLI does, on the daemon's
machine, in the home `/api/version` reports.

Nothing else changes: a proxy on that machine, such as `tailscale serve --bg
7878`, serves the address and passes requests on with their `Host`, and it
alone decides who gets in. On another machine, `jelly use ADDRESS` makes it
the CLI's daemon, which is never started on demand. Renders (`look`, `try`, where an
ask shows) open the daemon's own pages at 127.0.0.1 on the port it listens on,
whichever address the request came by. What the daemon runs, it runs on its own
machine: feeds and `hear --wake`'s `codex queue`. It saves the screenshots of
`look` and `try` in its home's `renders` too, and serves each by file name at
`/api/renders/FILE`: a CLI whose `--url` names another machine fetches the png
into its own home's `renders` and prints that path.

Each machine installs its own jelly. `jelly update` restarts only a daemon on
its own machine. When both installations use npm, release numbers determine
which side is behind. Source builds compare full commit IDs. A difference
alone is informational. The hook skips release hints for source builds,
including the npm update flag sent by older source daemons.

## Updating

`src/update.rs` holds what the daemon, `jelly update`, `jelly doctor` and
`jelly hear --hook` share. The daemon checks at start and once a day.
`JELLY_UPDATE_URL` overrides the repository API root for source builds or the
release endpoint for npm installations. Set it to `off` to disable the check.
Source builds read `git/ref/heads/development` from the GitHub API for
`leex279/jelly`. If the hashes differ, `compare/BUILD...HEAD` must return
`ahead` before an update is offered. An unknown revision, a diverged branch
or a network failure cannot establish that an update is available.
`GET /api/version` returns `{version, commit, started_ms, home, latest, development, newer, install,
commands, updating, failed}`. The sidebar shows the server version and the
first seven characters of the build commit. Builds without Git metadata can
set `JELLY_COMMIT` to the full Git hash at build time. Otherwise the commit
is null when unavailable. `install` is `npm` when the daemon's binary sits under
`node_modules/@getjellyware/`, else `source`. `latest` holds the npm release,
`development` holds the verified fork tip, and the unused field is null.
Source `commands` describe an installation with Cargo. Managed servers use
their deployment process. `JELLY_NPM` names another npm binary.
`.cargo/config.toml` sets `JELLY_UPDATE_URL=off` for `cargo test` and `cargo
run`, so tests never ask npm; `tests/update.rs` points it at a local stub.

`POST /api/restart` replaces the daemon process with the binary now at its
path, with the same arguments (Unix only; a `--temp` daemon comes back with a
new home and port). `started_ms` changes with every start: `jelly update` waits
for that, and the jelly page reloads on it. `POST /api/update` is the page's
"Update now": the daemon runs the same install as `jelly update` and restarts,
or keeps the reason in `failed`. `jelly hear --hook` remembers per session, in
`hook-told.json` in the home, which jelly's skill the session read and when it
was last checked.

## Output and closed pipes

When piping into `head` or `grep -q`, stdout BrokenPipe ends the command quietly.
Finite commands finish their changes before printing. `events` and `dev`
stop when an output write detects closure; while idle, they keep waiting. `hear
--wait` keeps its event selection and timeout behavior, detecting closure only when it
prints a qualifying event. `serve` continues serving when stdout closes.

## Inbox

`jelly hear --hook` starts the default daemon silently, suppresses startup
errors, and stays quiet when there is no news or pending ask. Outside a project it still
attempts startup, then exits successfully without inbox output. Once startup
succeeds, a daemon that does not answer the inbox request within a second, reader
identification, decoding and daemon read or progress-commit failures appear in
hook output as `jelly hear failed: ...`. Failed reads do not advance progress.

Claude's `CLAUDE_CODE_SESSION_ID` environment variable keeps one inbox reader
across commands and resumed conversations. JSON `session_id` identifies hook
invocations only. To share that progress with ordinary commands, supply the same
conversation ID through `hear --session-id` or `JELLY_SESSION_ID` (or use the
same explicit `--as` / `JELLY_AS` name for both).

Inbox identity uses explicit `--as` / `JELLY_AS` first, then
`hear --session-id` / `JELLY_SESSION_ID`, then `CLAUDE_CODE_SESSION_ID`, then
`session_id` from hook stdin. Other agents should export a stable, distinct
conversation token as `JELLY_SESSION_ID`. Without one, the invoking parent
process's PID and start time identify the reader for that process's lifetime;
a new parent starts a new reader. Shared names or conversation tokens intentionally
share progress. Event attribution still defaults to `agent`.

Progress is stored in the daemon's home (`inbox-readers.json`), per reader and
project, and survives daemon restarts. A new reader sees the last hour; later
reads use event positions. Upgrading leaves old client `inbox/` timestamps unused,
so each new reader can replay the recent hour. Use a matching CLI and daemon.
The non-consuming POST `/api/inbox` accepts `{ "project": "...", "reader": ... }`
with reader forms `{ "kind": "named", "name": "..." }`,
`{ "kind": "conversation", "id": "..." }`, or
`{ "kind": "parent", "pid": 123, "start_time": 456 }` (Unix seconds).
An optional `"mine": "<name>"` keeps only events on jellies that name owns (made,
or last shaped, under it); `jelly hear --mine` sends it. A filtered read keeps
its own progress, apart from the same reader's unfiltered one, so it never moves
an unfiltered read past events.
Omitting `project` or using an empty string reads all projects. The response is
`{ "events": [...], "through": 123 }`; events include `text`. The first read
returns every event from the oldest one stamped within the last hour (a stamp
after now does not count), and stores the position before it as the reader's, so
uncommitted events remain available on retry even after that hour passes. It
reads the whole log to find that event, because stamps are not in log order: a
change mirrored from a share keeps the relay's time, so a share that catches up
logs older stamps after newer ones. The scan holds the store lock, so on a full
log a verb sent during a reader's first read waits for it (tens of milliseconds).
After decoding and successfully writing and
flushing output, the CLI sends POST `/api/inbox/commit` with the same project and
reader plus the returned `through` position. Commits only move that reader's
progress forward and leave events newer than `through` unread. Lost or undecodable
read responses do not consume events. Ambiguous output, failed acknowledgements
or client crashes may replay events.

A reader's position only spares it a replay of the last hour, so the daemon
never refuses to start over one. An entry in `inbox-readers.json` that does not
parse, or a file that is not JSON, is dropped, and that reader is new on its next
read. A file that cannot be read at all (a directory, no permission) fails reads,
commits and startup. Each entry keeps `read_ms`, when its reader last started or
committed a read (an entry without it counts as read now). Whenever the file is
written, entries idle for 30 days are dropped, so it does not grow with every
conversation that ever ran `jelly hear`. A reader that is only behind keeps its
position: after a trim it hears every event still in the log after it.

The route returns every event. The CLI folds what it prints (`inbox_lines` in
`main.rs`): the calls of one verb by one person on one jelly become one line,
at the last call, with the count and that call's args (`Event::heard`).

## Event log

The daemon refuses startup if an existing event log cannot be read, contains
malformed events or is nonempty and missing its final newline. This prevents
reusing positions already passed by inbox readers or corrupting the final record
on the next append. A daemon that starts without the log numbers new events
after the highest position committed in `inbox-readers.json`, so readers still
hear them; it refuses startup if that file exists and cannot be read.

`~/.jelly/events.jsonl` is trimmed once it passes 8 MiB, to its newest 4 MiB plus up
to 1 MiB of your older events, so the inbox and `jelly look` still have them. A trim
keeps every event's position, and inbox reads go back only as far as the reader's
position. `jelly look` uses the last change and last eight person events per jelly,
kept in memory during startup validation and updated on append and trim; it does
not scan the log on each request. An inbox read starts at the end of the log and
stops at the reader's position, so it never parses the history before that; only a
new reader's first read parses the whole log.

## Verb calls

Every request that reads or changes a jelly takes the store lock, so nothing
slow runs under it. A verb can take up to its limit of 1 second, and runs
outside the lock (`App::do_verb` in `src/server.rs`):

1. Under the store lock, the daemon copies the jelly's verbs and state.
2. With the lock free, QuickJS runs the verb on that copy, on a thread of
   tokio's blocking pool, so no async thread waits for it either.
3. Under the store lock again, the new state is committed only if the jelly
   still has the state and the verbs the verb read. The commit is what it is
   for any change: version, undo step, file, event.

If a set, an undo, a shape or a replace changed the jelly while the verb ran,
nothing is committed and the verb runs again on what is there now. After three
runs the call fails with 409 and nothing changed. A jelly that was shared while
the verb ran also gets 409: its live copy is now on the relay, and the caller's
next call goes there.

One verb runs at a time in the daemon (the `verbs` lock of `App`), for every
jelly: a call waits for the verb before it, and reads wait for neither. A
verb's event is numbered when it commits, so events are in the order of the
commits. Verb calls of a `jelly try` run against the trial's own state and take
no part in this.

## Send and waiting

A jelly counts what people did since the last `send` in `unsent`: a person's
verb calls, comments, replies, resolves, answers and undos
(`store::counts_toward_send`). A person is `by` "person" or "person:<name>". A
verb call the view made with `jelly.do(verb, args, { quiet: true })` is left
out: its `do` event carries `quiet: true`. Nothing else about a quiet call
changes. While a jelly is shared its relay counts instead (`countsTowardSend`
in `relay/src/ops.ts`, the same rule), and the mirror takes the relay's count.
Every event a live listener gets carries the count after it (`unsent`, like
`state` never written to the log), and the runtime shows that number on its
Send button, or a view draws its own (`data-send`, `jelly.person.send()`). The
runtime counts nothing itself. `send`
sets the count to zero and is the only event that ends `GET /api/wait`, which is
all `jelly hear --wait` does, unless `every=true` (`--every`). The wait reads
`events.jsonl` after the `since` position, and the live bus only wakes it, so a
reader that falls behind still hears the Send. Without `since` (no `--since`)
the wait takes the daemon's newest event under the store lock, which every
event is numbered and logged under, and reads from the end of the log, so it
starts without reading history. `jelly` is a full name: the CLI resolves a
short one in its project before it asks.

Two other listeners wake an agent on Send, and read Sends the same way. The
daemon's `--wake` task (`server/wake.rs`) follows the log from its end, woken by
the live bus. The Pi extension (`assets/pi-extension.ts`) runs one
`jelly hear --wait --json` at a time, each `--since` the Send the last returned.

## Which jelly is open

The jelly page keeps the jelly it has open in its URL's fragment
(`/#project:name`), so it belongs to the tab: the browser's back button returns
to the list, a reload keeps it, and two tabs or two devices can show different
jellies. Nothing about it is saved in the daemon. `jelly show` runs the page's
`show` verb, which changes no state: its event is the message. Each open jelly
page opens the named jelly when the event arrives, or closes its jelly when no
name is given. A page opened later does not see it, so when no page is in
front the CLI prints the link that opens the page on that jelly.

## Who is looking

Each open page tells the daemon, over its WebSocket, which jelly it shows and
whether its tab is in front (`{"open": name, "visible": bool}`), on connect and
on `visibilitychange`. Agent renders (`look`, `try`) do not. The daemon keeps
this in memory by socket and drops it when the socket closes. `look`, `ask` and
`show` report it. The jelly page counts for every jelly. Its split preview
uses the same live frame as full size, so expanding it preserves form input
and does not open another connection. People on a share link are not counted.

On screens at least 1071 pixels wide, the split preview starts at 42% of
the window, bounded to 468–768 pixels. Drag its left edge or focus the divider
and use the left and right arrow keys to resize. The browser remembers the
preferred proportion, leaving at least 350 pixels for the list. Double-click
the divider or press Enter on it to restore the default.

Pulse filters the current project, search and owner selection locally. Each
counter counts matching jellies once. Unread follows the page's existing
shared seen versions. Favorites are local to the browser and selected profile,
keyed by jelly name. They do not change the daemon's retention policy.

The jelly page has a "Notify me" button while the browser has not been asked.
Once allowed, the page shows a browser notification for an agent's ask when its
tab is not in front; clicking it brings the tab forward on that jelly. The page
reports `notifies` with its presence, so `jelly ask` can tell the agent
"their browser showed a notification" instead of "tell the person". It works
only while a jelly page is open in some tab, and not on share links.

## The jelly stylesheet

`assets/jelly.css` holds jelly's tokens (`--jy-*`, each a `light-dark()` pair) and
a few parts (`jy-bar`, `jy-chip`, `jy-btn`, `jy-action`, `jy-tag`, `jy-dot`,
`jy-mark`). `server.rs` replaces the `"__JELLY_CSS__"` placeholder in
`runtime.js` with the file's text, and that composed runtime is what
`/runtime.js` and a share get, and does the same in `snapshot.js`, which an
export gets in the runtime's place. The runtime adds it to the page's head
before first paint. Tokens are set on `.jy` and `:host`: `<jelly-ui class="jy">`
always has them, a view has them with `<html class="jy">`, and a shadow root with
the text of `jelly.css` (`window.jelly.css`) in its own style element. The
runtime forces `jy-dark` or `jy-light` on its own parts from the view's
background, so they match the page they sit on.

## Project designs

A project's design is `projects/<project>/DESIGN.md` in the home: tokens in YAML
front matter (`design.rs` flattens them into CSS variables). A jelly reaches its
project's design as `assets/design.css`: the asset route answers that name with
the tokens when the jelly has no file of its own by it (`Store::design_asset`),
so a jelly's own `design.css` wins. Exports inline it and a share puts it on the
relay as an asset, as the design was at that moment; `jelly pull` and the asset
list leave it out, because it is not the jelly's file. `/p/<project>/design.css`
serves the same stylesheet. Reading a design logs nothing and bumps no version.

`jelly make` from a git repo with a DESIGN.md gives it to the repo's own project
(the repo folder's name). Made into any other project (`--project`), it leaves
that project's design alone and says how to apply the repo's with `jelly design
--set`, so a group made from several repos keeps the design it was given.

A named design is `designs/<name>.md` in the home, for several projects at once
(a customer's look). A project uses one by `projects/<project>/design.json`
(`{"uses": name}`), which `Store::design_of` reads before the project's own
DESIGN.md, so a change to the named design reaches every project that uses it,
live. `GET /api/projects/<p>/design` names it in `x-jelly-design`. Setting the
project's own DESIGN.md stops it using the named design; `--use ""` does too and
brings its own back. The repo sync never writes to a project that uses a named
design, and a named design cannot be removed while a project uses it.
`move_project` carries `design.json` as it carries DESIGN.md. None of this is an
event or bumps a version.

## Templates

Studio reads and writes `/api/projects/{project}/templates` (GET and PUT).
The default name and pinned names live in `projects/<project>/templates.json`
and follow project moves. Saving preferences validates installed names. Removing
a template referenced by a project is refused. Named designs use the existing
project design endpoint. A source-free CLI make resolves the default before
calling the ordinary linked-template creation path. Replacement requires an
explicit source.

GET `/api/recipes` lists embedded recipes. POST `/api/recipes/{name}` makes
an independent copy with example assets. GET `/api/preview/{kind}/{name}`
serves the example using a sandboxed snapshot runtime. It accepts a project,
design or version and never creates a jelly. Named design swatches use
GET `/api/designs/{name}/css`.

For chat decisions, the prompt hook performs a bounded read of open asks
even when the event cursor has caught up. The agent chooses the matching
ask after an explicit human decision. The CLI checks it is open and sends
the existing answer operation with `if_open: true`. The updated daemon and
relay reject racing answers. Browser changes without that flag retain their
existing behavior. Older servers only have the CLI preflight check.


A template is a jelly's layout saved once and made in many projects. Each version
is a folder in the daemon's home, `templates/<name>/<n>/` (`n` from 1): `view.html`,
`verbs.js`, `state.json` (the example state), `TEMPLATE.md`, `assets/` and
`version.json` (`{note, by, at_ms}`), and optionally `SETUP.md` with `setup/`: how
an agent sets up what feeds a copy, and its scripts, in subfolders too (a setup file's name is a relative path such
as `archon/x.yaml`; each segment follows the asset file-name rule, so `..`,
absolute paths, backslashes and colons are refused). Those stay in the version:
a copy gets `assets/` only, so a setup file is never served or shared, and
`jelly template T --out` is how an agent gets them. `setup/` without a
`SETUP.md` is refused. A save writes a hidden folder and renames it,
so a version is there whole or not at all, and never changes after (`template.rs`).
Saves take one lock, so two never get the same number; verbs that do not load are
refused before anything is written.

A copy is an ordinary jelly with `template: {name, version}` (`TemplateRef`), the
version whose view and verbs it shows. `Store::set_template` sets or clears it with
a `template` event and, like `keep`, no version bump and no undo step. Saving a
version touches no copy. `POST /api/templates/{name}/upgrade` reshapes each named
copy through `apply` with `Op::Shape`, as `jelly shape` does: its state stays, the
shape gets an event and an undo step, and a shared copy changes on its relay. Then
the version's assets go into the copy's folder (same names replaced, its data
assets kept) and the link moves. One copy failing does not stop the others.
`--to N` with an older version rolls a copy back the same way. No `op::Change` is
new, so the relay and `tests/ops.json` do not change.

A copy shows exactly the version it names, so anything else that replaces its view
or verbs unlinks it: the shape route by hand (`jelly shape`, `jelly dev`, `jelly
show FILE`), and an undo that takes back a view or verbs. `make --replace
--template` links an existing jelly again; without `--state` it keeps its state.
Removing a template is refused while a jelly is made from it.

## Catalogs

A catalog is a git repo, or a folder, of items that a person adds with `jelly
catalog --add`. All of it is on the CLI side (`catalog.rs`): the daemon runs no git
and gains no route, so "no request chooses a command" still holds. Installs go
through the routes that already save a template (`PUT /api/templates/{name}`) and
a named design (`PUT /api/designs/{name}`), with no new kind of change, so the
relay and `tests/ops.json` do not change.

State is in the CLI's home (the one `jelly use` saves to): the list in
`catalogs.json`, a clone per catalog in `catalogs/<name>/` (a folder is linked in
place and never copied or deleted), and a receipt per installed item in
`catalogs/installed/<kind>/<name>.json`: `{schemaVersion, catalog, source, commit,
tag?, item, installedAt, installed: {version}}`. A catalog cannot be named
`installed`. A clone is `git clone --depth 1` into a hidden staging folder and a
rename, so there is a catalog or nothing. `--update` fetches one commit and reads
the new manifest before it moves the checkout. git runs without prompts and
without a transport that runs a command, and a source that starts with `-` is
refused. The receipt is written last, after the daemon accepted the install, so it
always names something that is there. Removing a catalog is refused while a
receipt names it.

A repo has `jelly-catalog.json` and items, each a folder with `jelly-item.json`,
`{schemaVersion: 1, kind, name, description, compatibility: {jelly}}`; the item
names its kind, the folder is only where it was found. `compatibility.jelly` is a
strict range, `>=X[.Y[.Z]]` and `<X[.Y[.Z]]` joined by commas, compared with this
jelly's version without its `+N`; a range that does not parse is an error and never
matches everything. Unknown keys are dropped and `--check` warns about them. A
change that older jellies would misread bumps `schemaVersion`, and a manifest with
a newer one is listed, never installed. Before anything in an item is read, its
tree is checked: only regular files and folders, no symlink, nested repository,
`..`, `\` or `:` in a name.

The `KINDS` table is the one place that knows a kind: its name, its folder, its
`Safety` and three functions: `read` judges the files, `installed` says
missing, same or differs against the daemon, and `install` puts the item in
through a route. The commands, the listing, the receipts and `--check` loop over
the table, and a unit test runs them with a kind only the test has. A kind joins
with its entry and its tests. `Inert` kinds only store files. A kind that is
`Runs` (sets up something that runs, such as a feed) must show what will run,
needs `--yes`, and writes only through the CLI command that already exists for
it (`jelly feed` writes `feeds.json`), never through a daemon route. Templates
and designs ship; an unknown kind is reported as needing a newer jelly.

A template installs as a new version only when its files differ from the newest
version; its note is `from <catalog> @<sha>`. A design in use that differs is
refused without `--yes`, because a named design reaches every project that uses it
at once. `jelly template T --out` writes `jelly-item.json`, so a template is
published by `--out` into a clone; `--set` ignores that file except to check that
it names the same template.

## Shared jellies

While a jelly is shared, the copy on the relay (`relay/`) is the live one.
Every change the relay can make too is an `op::Change` (`src/op.rs`): `do`,
`set`, `shape`, `ask`, `unask`, `answer`, `comment`, `reply`, `unreply`,
`resolve` and `send`, with who makes it. A reply has no id: `reply` with `edit`
and `unreply` act on the last reply their `by` wrote on the comment's thread,
and are refused when it wrote none. Handlers build one and call `server::apply`, which
makes it in the store, or, for a shared jelly, sends it as it is to the
relay (`POST /api/live/<share>/op`, `share::forward`). The relay makes it
with `relay/src/ops.ts`, the same changes written again for the Worker. The
two are kept the same by `tests/ops.json`: sequences of changes with the event
and the jelly each must make, and the exact words of each refusal. `cargo
test` runs it against the store, `npm test` in `relay/` against `ops.ts`. A
new kind of change, or a change to what one does, goes into that file first.

The relay sends every change back over the daemon's WebSocket to the share,
and `Store::mirror` records it here as it happened there, with the relay's
count toward Send. A kind of change this daemon does not know is mirrored as
`unknown`, with the jelly as the relay sent it, so a relay deployed before the
daemon cannot stall the mirror. `jelly hear` shows it, the changes of one
person on one jelly folded into one line, with what to do (`jelly update`).
The kind's own name is not kept. A jelly binary older than the `unknown` kind
refuses to start on a log that holds one.

Both sides run verbs in strict mode (`'use strict'` in the wrapper script of
`src/verbs.rs` and `relay/src/verbs.ts`), so a verb that writes to state that is
not an object throws on both. The two QuickJS builds word some engine errors
differently (`stray is not defined` against `'stray' is not defined`), so the
fixtures hold only errors whose words match.

The share's record (`shares/<share>.json`, written to a new file and renamed
over the old) holds the relay's seq of the last change mirrored. After each
record is saved the socket sends `{"saved": seq}`. Of the events up to that
seq, the relay deletes those it made more than a week ago by its own clock,
and keeps the newest whatever its age (`relay/src/trim.ts`), at most once an
hour. A failed save sends nothing, so the relay keeps what a restart replays.
A daemon away for less than a week, a home restored from a backup that
recent, or a second home with a copy of the record, finds every event it
missed and mirrors each one, so the inbox hears them all.

A socket's first message, the catch-up, and the answer to an unshare carry
the whole jelly. When the events right after the record's seq are gone (a
daemon more than a week behind), the daemon mirrors the ones still there and
then takes the jelly as the relay has it, with one `missed` event by `relay`
that the inbox shows: how many changes it did not hear one by one, and to
read the jelly's state. It does the same, with none missed, when no event is
new but the relay's jelly differs from this home's in its version, view,
about, comments, asks or count toward Send: the jelly file is older than the
record, as after restoring only it. The version stands for the state, and
anchors are not compared, because the relay can write a number another way
(`1` for `1.0`). A `missed` event does not end `hear --wait`: a daemon that
far behind has been away, so no wait was listening while those changes came
in, and the next Send ends the wait as usual. Any later message with a gap
closes the socket, and the next catch-up settles it. The missed changes are
not in this home's log, so `look --compare` cannot rebuild their versions, and
undo has nothing to undo across them: a mirrored change keeps an undo step
only when it is one version on from a jelly this home had in full.

## Shares on the jelly page

`GET /api/shares` lists every shared jelly with its people, and when it ends as
the relay last said (`expires_at`), from the daemon's own record (`people_from`
is `record`), which is what the jelly page asks for
every 20 seconds. With `?here=true`, which the page sends only while a share's
people are showing (its Who button), the daemon asks the relay for each share
(`GET /api/live/<share>/people`) who holds a link, when each last opened one
(`opened_ms`, set when a link's page connects), how many of their pages are
open now (`here`) and when the share ends. If the relay does not answer, the
people come from the record. Links are made on
the relay's `share_origin` when its answer has one (the relay's `SHARE_ORIGIN`),
else on the relay's own URL. The jelly page shows
this under "Shared now", with the time each share has left, and stops a link or
a whole share with the same routes `jelly unshare` uses.

## The jelly page's list

The page draws every jelly as one line under its project, from
`GET /api/jellies`, `GET /api/projects` (empty projects too) and `GET /api/asks`.
What waits on the person (an open ask, or a reply to their comment) is first,
the newest change on top, and `n` opens the next one at its ask. Each jelly in
the list carries `archives_ms`: when `Store::sweep` will archive it, by the one
rule in `Jelly::archives_ms`, or null when it will not (kept, archived, or an
ask or comment still open). The page marks the last two days before that.
It asks again 120 ms after the last of a burst of events, and at least once a
second while events keep coming, so a jelly that never pauses cannot hold it back.

Remove on the page takes the row away at once and sends the `DELETE` ten
seconds later, so the person can undo it; a second remove, or leaving the page,
sends it at once. `jelly rm` deletes at once. Projects are made and removed
through `/api/projects`, the routes `jelly project` uses. The page has no
rename: agents in a repo use the project named after it, so a rename would cut
them off from their jellies. `jelly project OLD --move NEW` does it on purpose.

At startup the daemon replaces the stored jelly page with the bundled one when
they differ, so a home made by an older binary gets the new page.

## Feeds

`jelly feed` writes `feeds.json` in the home of the daemon it talks to, which
`/api/version` names; the daemon reads it every second and never writes it,
and no HTTP route touches it. A feed belongs to a jelly by its full name, so
`jelly move` and `jelly project --move` rewrite the file to take the feed
along, dropping a feed left under the new name, and `jelly rm` removes it.
They read the file before they change the jelly, so a file they cannot read
stops them first. A move or removal on the jelly page cannot touch the file:
`jelly feed` lists such a feed as not running. A due feed's command runs
without a shell in the folder the feed was made in, for at most 60 seconds,
one run at a time per jelly. Its standard output, parsed as JSON, becomes the
arguments of the verb, called as `feed`. How the last run went is kept in memory
and shown by `jelly look`. An archived jelly's feed does not run, and `jelly
look` says it rests.

## Pull requests

`jelly pr` runs in the CLI, not the daemon: `src/pr.rs` builds the comment from
the jelly as `GET /api/jellies/{name}` returns it (asks, answers, comments),
the view-only link from `GET /api/shares`, and the outline from the `look`
route, and leaves the outline out, with a line on stderr, when the page does
not render. It posts through the GitHub CLI; `JELLY_GH` names another binary.
`gh pr view [PR] --json url,comments` finds the pull request and its comments,
`gh pr comment URL --body-file -` adds one, and `gh api graphql` with
`updateIssueComment` replaces one. `--dry-run` runs only the first.

The comment's first line is `<!-- jelly project:name -->`. A comment that has
it and was written by the GitHub user `gh` is logged in as is the one to
replace, so a jelly has one comment per pull request and per user.

What a person wrote (an answer's words, a comment, a reply, a name) goes into a
code span, where GitHub reads no markdown or HTML and an `@name` notifies
nobody. What the agent wrote (the about line, questions, option labels) is
plain text with `<` and `&` escaped. A person is named by the name they set or
by the part of their email before the `@`: the full address stays off GitHub.
A person's own share link is never posted, because it lets its holder act as
them. There is no screenshot: GitHub has no API for uploading an image to a
comment.

## Pull

`jelly pull` gets asset names and bytes from the selected daemon, regardless of
its home or the client's home. GET `/api/jellies/{name}/assets` returns a sorted
JSON array of filenames, `[]` for an existing jelly without assets, or a JSON 404
error for an unknown jelly. Directory enumeration errors return a JSON 500 error.
Bytes come from `/j/{name}/assets/{file}`. Pull reports
success only after every listed file is written; inventory or download failures
return an error and may leave a partial destination folder.

## Snapshots

Browser snapshots belong to the current served view. The daemon supplies ownership
evidence in view boot data and the bundled runtime echoes it when posting a
snapshot. Missing evidence is rejected; stale evidence returns 409 and the runtime
reloads. After upgrading the daemon, reload older open pages and update tokenless
snapshot callers before they can contribute snapshots again. This is an internal
daemon/runtime protocol, not authentication.

## Agent renders

`look`, `try` and an ask's anchor check run headless Chrome and drive it over
the DevTools protocol (`run_browser_at` and `drive` in `src/server/look.rs`).
Each render loads the page, waits for its `load` event, then gives it 2.5 s of
virtual time, as `--virtual-time-budget` did: the clock stops while requests are
pending, so data the page fetches arrives before its timers run out. The page's
runtime posts its snapshot in that time, and with `png` the daemon takes the
screenshot after it.

A page that keeps a connection open (an EventSource, a streaming fetch, an app
in an iframe that does either) stops the clock for good, and a frame that
streams forever never fires `load`. So a render waits at most 3 s of real time
for `load` and 3 s for the budget. If the budget is not spent by then, it runs
the 2.5 s in 500 ms steps at about real speed, so the page's own requests still
get answers between steps, and then takes what is on screen.

Chrome uses the machine's GPU, or SwiftShader (its software GPU) where there is
none, so WebGL views get a context either way. Do not force SwiftShader with
`--use-angle=swiftshader`: on a machine with a GPU it holds the clock back a
second or more per render, and under load long enough for renders to hit
their 20 s limit.

`look` at one width runs a light and a dark render side by side, and takes the
png in the light one; only `--full` needs a third render, at the height the
light one measured. `try --png` takes its png in the render that does the
steps. A render that fails (no browser, a crash, the 20 s limit) prints a
`failed` line that names what was not checked, such as dark mode at 1280px,
with `problems` in `--json` holding it too. It is not a `!` line, because agents
change the page for those. A light render whose screenshot fails keeps the
snapshot the page sent; only the png is missing. `--compare` reports nothing
as new or fixed unless all four of its renders sent a snapshot, and its
`new_problems` and `fixed_problems` are then null.

## Capturing a page

`jelly capture ADDRESS --out DIR` is all on the CLI side: the CLI starts the
browser itself with the driver `jelly look` uses (`look::capture`), so the page
is loaded from the agent's machine, where the product runs, and the daemon
gains no route that fetches an address. It writes a png of the whole page (a
screenshot cut to the root element) and the page as one HTML file, made by
`assets/capture.js` in the loaded page: stylesheets inline, addresses whole,
and scripts, event attributes and `javascript:` links removed, so the file
runs nothing wherever it is opened. Only http and https addresses are loaded.

## Upgrading a home

jelly keeps no compatibility paths: a daemon reads only the current shape of a
home. A home from before the November 2026 rename (`attention`, `pinned`,
`jelly.call`, event kinds `call`, `new`, `reshape`) is brought up to date once,
with the daemon stopped and a copy of the home kept:

```bash
python3 scripts/migrate-home-2026-11.py ~/.jelly           # reports what it would change
python3 scripts/migrate-home-2026-11.py ~/.jelly --write
```

It renames the stored fields and event kinds, rewrites old runtime names in
views, gives the jelly page and ask pages the bundled view, and drops undo
history, which holds views written for the old runtime.
