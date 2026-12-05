# jelly relay

Live share links for jellies, on your own Cloudflare account. `jelly share plan
--to ana@example.com` puts the jelly on your relay and prints a link for Ana:
she opens it on any device and uses the jelly (clicks, answers, comments), and
you hear her in `jelly hear` as `person:ana@example.com`. Nobody else's relay
is involved: each person runs their own.

## Set up (once)

You need a Cloudflare account (the free plan is enough) and Node.

```bash
cd relay
npm install
npx wrangler login
npm run deploy                     # prints https://jelly-relay.<you>.workers.dev
jelly relay https://jelly-relay.<you>.workers.dev
# jelly relay prints one more command: run it to give the relay your publish secret
```

A custom domain is optional: add one to the `jelly-relay` Worker in the
Cloudflare dashboard (Workers → jelly-relay → Domains), then run `jelly relay`
again with that URL and set the new secret.

## Use

```bash
jelly share plan --to ana@example.com   # Ana's link; again prints the same one
jelly share plan --to bo@example.com    # Bo gets his own
jelly share plan --link                 # view only: anyone with it watches, nobody acts
jelly share board --pin                 # a PIN for a room on a call (below)
jelly share quiz --pin                  # the quiz joins the same room: same PIN
jelly unshare quiz --pin                # the PIN stops for the whole room; people already in stay
jelly unshare plan --to bo@example.com  # Bo's links stop; his open pages close
jelly unshare plan                      # every link stops; the final state is at home
jelly takedown <link or share id>       # a reported share, by its link: gone from the relay (below)
```

Shares last a day (`--days 1..365`); sharing again makes it last longer. jelly sends no email: pass the link on.

## PIN rooms

Nobody can type a 44-character link off a shared screen. `jelly share quiz
--pin` prints a 6-digit PIN and `https://<your relay>/pin`. Each person opens
that page and types the PIN with their email. They land in the jelly on their
own link, exactly as if you had run `--to` with their email: you hear them as
`person:<email>`, and `jelly unshare quiz --to <email>` stops them. The same
email on another device is the same person. Their link keeps working after the
PIN ends, until the share does.

One PIN covers a meeting. `jelly share race --pin` while the PIN works puts
the race in the same room and prints no new PIN. Everyone in the room sees
the race listed under their jelly, in the relay's strip, and opens it with
one tap: the relay gives them their own link on it, for the same email, with
no PIN to type (`POST /room`, with the link they are on as proof). Someone
who types the PIN now lands on the jelly added last; `--pin` again on an
older jelly makes it the one they land on.

- A relay has one PIN live at a time, since it has one sharer. To start a room
  for other people, end this one first (`jelly unshare NAME --pin`, any jelly
  in it); the next `--pin` makes a new PIN.
- A PIN lets people join for 3 hours (`--hours 1..24`). Adding a jelly keeps
  it open at least `--hours` from then. The room ends with its PIN: after
  that nobody new joins and nobody moves to another jelly, but every link
  made keeps working until its share ends.
- Anyone whose link on a jelly in the room can act moves around the room,
  including people you gave a link with `--to`. A view-only link cannot.
- An unshared jelly leaves the room; when the last one leaves, the PIN ends.
- 10 wrong PINs, from anyone, lock the PIN and end its room. That bounds a
  guesser's chance at 10 in a million. You hear the lock in `jelly hear` on
  each jelly in the room; run `--pin` again for a new one.
- One IP gets 5 wrong tries per 10 minutes. That is fewer than 10, so one
  person or script cannot lock a room alone. Right PINs never count.
- Expired, ended and locked PINs all answer the same "does not work", and
  every guess passes the throttle before any lookup.
- The email is whatever the person types; the PIN proves only that they were
  told it. Anyone with the PIN can join under any email, someone else's too.
  The join page refuses only addresses at `example.com`, `example.net` and
  `example.org`, so people who type an example do not all become one person.
  `--to` still accepts them.

## Shared pages on their own domain

A view is HTML written by whoever shared the jelly. The relay shows it in a
sandboxed iframe, so it cannot read the link, the socket or anything stored
for the relay's host. But the address bar shows the relay's host, and the view
can draw anything, a fake login form included: it may submit forms and open
windows. Browsers' phishing lists flag what a page shows, by host and often by
the whole registered domain. So one bad view on `app.example.com` can get
`example.com` flagged, with the site, the docs and everything else on it.
Assets (`/a/<share id>/assets/<file>`) are files from the same person, served
from the same host.

Today that person is you: a relay has one publish secret, so only your daemon
can put a view on it. Once other people's jellies are on your relay, serve the
pages from a domain that holds nothing else. Use a separate registered domain,
not a subdomain of the one you care about.

1. Add the domain to the same Cloudflare account as the relay (Add a domain,
   then point its nameservers at Cloudflare).
2. Add it to the Worker: Workers → jelly-relay → Settings → Domains & Routes →
   Add → Custom domain. Cloudflare makes the DNS record and the certificate.
   Keep the domain the daemon publishes to; the Worker now answers on both.
3. Tell the relay, in `relay/`. It is stored on the Worker like the publish
   secret, so no domain name is in this repo and a later deploy keeps it:

   ```bash
   echo https://pages.example | npx wrangler secret put SHARE_ORIGIN
   ```

From then on:

- `jelly share plan --to ana@example.com` and `--link` print
  `https://pages.example/j/<44 characters>`, and `--pin` prints
  `https://pages.example/pin`. Nothing changes in `jelly relay` or
  `relay.json`: the daemon still publishes to the first domain, and the relay
  tells it where links live (`share_origin` in its answers).
- `/j/...`, `/pin`, `/room` and `/a/...` are served on `pages.example` only. On any
  other host of the relay they answer 308 to the same path there, so links
  sent before the change still open. A page that was open during the change
  needs a reload.
- `/api/...` works on either host, with the publish secret as before.

Without `SHARE_ORIGIN` nothing changes: pages are served on the relay's own
host. To go back, `npx wrangler secret delete SHARE_ORIGIN`.

## Reports and takedown

Give people a way to report a page, in `relay/`:

```bash
echo 'mailto:abuse@example.com?subject=Report%20share%20' | npx wrangler secret put REPORT_URL
```

Every link page then has a quiet "Report" link beside "Made with jelly", in
the relay's own strip under the view. The relay adds the share id to the end
of `REPORT_URL`, so end it where the id belongs: a mail subject as above, or
`https://example.com/report?share=`. The share id is the first 22 characters
after `/j/`. It names the share and opens nothing, so a report never carries a
working link. Without `REPORT_URL` there is no Report link. `/pin` has none:
it shows nothing a sharer wrote.

To take a share down, with the link or the share id from the report:

```bash
jelly takedown https://pages.example/j/<44 characters>
jelly takedown <share id>
```

It needs only `relay.json` (the relay's URL and publish secret), not the jelly
and not a running daemon, so it works for a share another machine made. It
calls `DELETE /api/live/<share id>`, the route `jelly unshare NAME` uses. The
relay deletes the share: every link and asset answers 404 at once, open pages
close with "This jelly is no longer shared", and its PIN stops. The daemon
that shared it hears that the share ended and keeps the jelly as a local one.
The share stays down: its id is random and nothing can publish to it again
without the publish secret.

What is not here: blocking the person who shared it from sharing again. A
relay has one publish secret, so there is nobody to block but you. That
belongs with per-person publishing, before a relay hosts strangers.

## What the relay counts

The relay counts its own use, by day (UTC), so you can see whether sharing is
used. No client is involved, and it keeps no IP, no email and nothing from a
jelly. `GET /api/counts` with the publish secret returns the last 30 days that
had anything, oldest first, and the sum of every day counted:

```bash
curl -fsS -H "Authorization: Bearer $(jq -r .secret ~/.jelly/relay.json)" "$(jq -r .url ~/.jelly/relay.json)/api/counts"
```

```json
{
  "days": [{ "day": "2026-11-23", "shares": 2, "returning_shares": 1, "opens": 4, "rooms": { "1": 1, "3": 1 } }],
  "total": { "shares": 2, "returning_shares": 1, "opens": 4, "rooms": { "1": 1, "3": 1 }, "sharers": 1, "came_back": 0 }
}
```

- `shares`: jellies shared that day. Another link to a jelly that is already
  shared is not a new share.
- `returning_shares`: the shares made with a publish secret that had shared
  before. The relay tells sharers apart by a hash of that secret, and a relay
  has one secret, so `sharers` is 1 until you run `jelly relay URL` again: the
  new secret counts as a new sharer.
- `opens`: links opened that day. A link opened again the same day counts once,
  so a page that reconnects does not add to it. A link preview that only
  fetches the page does not count: the page has to connect.
- `rooms`: how many shares had that many people connected at once, at their
  peak that day. `{"1": 1, "3": 1}` is one share one person looked at and one
  where three were in together; rooms of 3 or more is the sum from `"3"` up. A
  person with two pages open is one person. You are not counted, only the
  people on links, and each page on the view-only link is one person.
- `came_back` (in `total` only): shares that had three or more people in on
  two different days. This is the number jelly steers by. A meeting that makes
  a fresh share each week does not count yet: the relay only knows a share, not
  the team behind it.

Besides the daily numbers the relay stores the hash of the secret, and for
each share its id with its peak for each day.

### See them in a jelly

The `monitor` recipe charts numbers that are pushed to it, and a feed pushes the
totals every hour (it needs `curl` and `jq`):

```bash
cat > counts.json <<'EOF'
{"title": "Relay counts", "about": "What my relay has seen.", "status": "ready", "headline": "rooms3", "control": {"seq": 0},
 "metrics": [{"id": "rooms3", "label": "Rooms of 3 or more", "better": "higher"}, {"id": "shares", "label": "Shares made", "better": "higher"},
             {"id": "returning", "label": "Shares by a returning sharer", "better": "higher"}, {"id": "opens", "label": "Links opened", "better": "higher"}]}
EOF
jelly make relay-counts --recipe monitor --state counts.json --about "What my relay has seen"
jelly feed relay-counts push --every 3600 -- sh -c '
  curl -fsS -H "Authorization: Bearer $(jq -r .secret ~/.jelly/relay.json)" "$(jq -r .url ~/.jelly/relay.json)/api/counts" |
  jq "{points: [.total | {m: \"shares\", v: .shares}, {m: \"returning\", v: .returning_shares}, {m: \"opens\", v: .opens},
       {m: \"rooms3\", v: ([.rooms | to_entries[] | select((.key | tonumber) >= 3) | .value] | add // 0)}]}"'
```

Each chart is a total over time, so a line that climbs is the trend. `rooms3`
counts a share once for every day three or more people were in it. The
recipe's Pause and Stop buttons do nothing here: no run is listening.

## How it works

- Each shared jelly is one Durable Object. It holds the view, verbs, state,
  comments and asks, runs verbs in QuickJS (the daemon's engine, as
  WebAssembly), and keeps an event log.
- The changes themselves are in `src/ops.ts`, which touches no storage: the
  object loads the jelly, `ops.apply` changes it, the object saves and sends
  the result. The daemon's store makes the same changes to a jelly that is not
  shared, and `../tests/ops.json` holds what each must do; `npm test` runs it
  against `ops.ts` and `cargo test` against the store.
- The daemon stops a verb after 1 s. A Worker's clock stands still while code
  runs, so the relay counts work instead: a verb gets 5,000 calls of QuickJS's
  interrupt handler, roughly 25 million turns of an empty loop. That bounds
  work, not time. Work inside a builtin such as `JSON.stringify` does not
  count, so a loop that does a lot of it each turn runs until Cloudflare's CPU
  limit (30 s) resets the jelly's object; its pages and the daemon reconnect.
  Both say "verb ran too long and was stopped" when they stop one, and both
  run verbs in strict mode.
- What a link sends is limited, so one person cannot fill the jelly: a
  comment, reply or answer holds at most 10,000 characters, one change at most
  64 KB (a verb's args, say), and a change from a link that would take the
  jelly past 4 MB is refused ("This jelly is full"). The jelly is one SQLite
  row, which holds 8 MB, so the rest stays for you: changes from your daemon
  are not limited. Each change from a link stores up to 64 KB in the event
  log, even when the verb ignores its args, until your daemon has saved it
  and it is a week old.
- While shared, the relay's copy is the live one. The daemon forwards local
  changes (`do`, `set`, `shape`, `ask`, `unask`, `answer`, `comment`, `reply`,
  `unreply`, `resolve`, `send`) to it, and mirrors every change back over a WebSocket,
  so `hear`, `hear --wait` and `look` work as before. Each change carries the
  jelly's count toward Send, which the relay keeps for a shared jelly, so the
  Send button says the same on every link and at home. It keeps working while
  your laptop sleeps; the daemon catches up when it reconnects.
- The daemon tells the relay, over that socket (`{"saved": seq}`), the last
  event its share record has on disk. Of the events up to it, the relay
  deletes those older than a week by its own clock, and always keeps the
  newest, which the object numbers on from when it wakes (`src/trim.ts`). A
  daemon away for less than a week (a laptop that slept, a home restored from
  a recent backup, a second machine with a copy of the home) finds every
  event it missed and hears each one. One away longer finds some gone: it
  mirrors the events still there, takes the whole jelly the catch-up
  carries, and the agent hears one line saying how many changes it did not
  hear one by one. Events no daemon has reported saved are never deleted.
  With two daemons on one share record, what one reports saved goes after a
  week while the other is away.
- `undo`, `move`, `rm` and a new `ask --spec` round are refused while shared.
- Every page the relay serves (a link, `/pin`, a link that no longer works)
  says "Made with jelly", linking to getjellyware.com. On a link it is a strip
  under the view, in the relay's page: the view cannot remove or restyle it,
  and it covers nothing in the view. Pages on your own daemon do not have it.

`npm test` runs the relay locally and checks it; `npm run check`
typechecks it. Neither deploys anything.

## What it guarantees

- A link is 44 random characters: the share's id, then a secret of about 131
  bits. The relay stores only a SHA-256 hash of each secret, so its storage
  never holds a working link. A PIN is stored as an HMAC keyed with the relay's
  secret, since a plain hash of 6 digits is reversed in a moment.
- Only the holder of the publish secret (in `$JELLY_HOME/relay.json`) can
  publish, shape, mint or revoke. Links can call verbs, answer and comment,
  and in a PIN's room get their holder a link on another jelly in it, nothing
  else; view-only links can do none of that.
- The view runs in a sandboxed iframe with an opaque origin and reaches the
  jelly only through `postMessage`, so it cannot read the link, the socket or
  another jelly. Pages send no referrer, are marked `noindex` and are not cached;
  `robots.txt` disallows everything.
- A revoked link stops at once, and its open pages close. A share that was
  unshared or taken down is deleted from the relay, and its id never works again.
- Anyone with a link can read everything in that jelly's state.

## Not on a share

`jelly.other()` (other jellies), the jelly page around it, the agent's
"working" banner, and `/p/<project>/design.css`. A view that links
`assets/design.css` has its project's design on a share too, as it was when
the jelly was shared: the daemon puts it there as an asset. Assets are served by share
id, so someone who kept a revoked link's page source can still fetch them.
