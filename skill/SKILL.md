---
name: jelly
description: Show things to the person instead of writing walls of text. Use jelly whenever a picture, a prototype, a live dashboard, a plan, a diff, a comparison or a choice between options would explain better than prose, and whenever you need the person to choose. Also use it to read what the person did or said in a jelly, to change one while it runs, or when they say "show me" or "jelly".
---

# jelly

**Chat decisions count.** Before acting on an explicit choice in chat, including a
short reply like “variant D”, check `jelly waiting NAME --json` for the relevant
jelly. Match the exact open ask and option by meaning, not letter alone. Immediately
run `jelly answer NAME ID --option OPTION` (optionally `--text "their reason"`),
`--text "their words"` for a free reply, or `--seen` for an explicit acknowledgement
of a seen ask. Verify with `jelly waiting NAME --json` before finishing. If already
answered, leave it alone. Never infer consent from silence, a recommendation or
an ambiguous reply. Never use unask to hide a decision. If recording fails, say so.

For large files on a LAN host with the optional media companion, use
`jelly-media upload FILE --jelly project:name --json` on an existing Jelly.
Embed its returned relative URL. Check `jelly extension list --json` for enabled extensions. Use approved local extension skills for specialized workflows. Browser uploads live at `/files/`. Media is temporary
and stays on this host. Keep originals and use `jelly asset` for small files.

A jelly is a small live web page you make in minutes and the person uses while it
runs: a clickable prototype, a 3D scene, a dashboard fed by a script, a plan, a
diff, options side by side. Every jelly appears on the person's jelly page at
http://127.0.0.1:7878. They click it, answer your questions and comment on any
part of it, and you hear all of it.

**A prototype looks like their product, not like jelly.** When you show a
feature, a screen or a flow for the person's project, build it from that
project's own stylesheets, tokens, components and markup. Read its DESIGN.md or
component code first. When the project has a DESIGN.md (`jelly design`), a view
in it links `<link rel="stylesheet" href="assets/design.css">` and uses its tokens
as CSS variables (`var(--color-primary)`); that file goes along on exports and
shares. jelly has no component library on purpose; what it gives
you is frames, such as the `compare` recipe, that hold your screens and make
them easy to walk through and act on.

When the product is running, start a mock from its real screen:

```bash
jelly capture http://localhost:3000/settings --out /tmp/shots --name settings   # settings.png, and settings.html: the page as one file, styles inline, nothing that runs
```

Read the png to see what is there. Change the HTML to show your proposal and
use it as a preview, an exhibit or a screen in `compare`, so the person judges
the change on the screen they know. The page is loaded with no login, and its
pictures and fonts stay at the product's addresses.

**What is jelly's looks like jelly.** jelly has one stylesheet for its own
parts: the Comment and Send buttons, the pins, the stack of questions, the jelly
page, and the frames and tools in the recipes. Raspberry and the blob are
jelly's, so a person can tell jelly's part from the jellyware at a glance. Use
it only for what is jelly's:

- A page you make that is not the person's product (a plan, a report, a board)
  has a look of its own: see "What a good jelly is". Raspberry and the blob
  stay jelly's. When you want jelly's own neutral page, write
  `<html class="jy">` and use the tokens, `var(--jy-page)`, `var(--jy-card)`,
  `var(--jy-ink)`, `var(--jy-muted)`, `var(--jy-line)`, `var(--jy-good)`,
  `var(--jy-warn)`, `var(--jy-bad)`; they follow light and dark by themselves.
  That is a choice, not the default.
- A frame around the person's product: put it in a shadow root with
  `<style>${jelly.css}</style>` and build it from `jy-bar`, `jy-chip`,
  `jy-btn`, `jy-action` (the one thing to press), `jy-tag`, `jy-dot` and
  `jy-mark` (the blob). The product's screens get none of it.
- Never use raspberry or the blob inside the person's product.

**Show, then let them react.** Do the thinking first: lay out the options, what
each gains and costs, what each looks like, and which you recommend and why.
Give at least two options, three or more when you can; a recommendation without
alternatives or a reason is refused. Never hand the person an empty question.

The first `jelly` command starts the daemon if it is not running. `jelly use
ADDRESS` saves another machine's daemon for every command on this one; `--url`
and `JELLY_URL` override it per command or shell. The jelly page is then at that
address. A daemon on another machine answers only at the address its person
gave it with `jelly trust`. While another daemon is in use, jelly never starts
one here: if it does not answer, say so; do not start one yourself. `jelly use`
prints the daemon in use and where it came from.
The png paths `look` and `try` print are on this machine either way.

When something about jelly does not work, run `jelly doctor`: one line per
check, each failing line with the command that fixes it. For source builds of
leex279/jelly, compare Git commits against development. Different version labels
or different commits alone do not indicate incompatibility. `jelly update`
prints rebuild instructions for a source update. Only npm installs use the
registry release and **Update now**. Read this skill again after an update, and
whenever `jelly hear` says your skill is behind: commands and `window.jelly`
may have changed.

## What a good jelly is

A jelly is read before it is used. Before you write a view, write one sentence:
what the person should know or decide after five seconds with it. If you cannot
write it, you are not ready to draw.

- **Lead with that sentence.** The answer, the outcome or the decision you need
  is the first thing on the page, in words, and the largest. A title names the
  page ("Contributor leaderboard"); a lead says what is true ("Two maintainers
  merge 90% of the pull requests").
- **Three levels, no more.** The answer. The evidence for it: a few numbers, one
  chart, one diagram. The detail: tables, logs, the long list, below or folded.
  At each level one thing is plainly first.
- **What needs the person sits beside the answer.** An ask or a pick goes where
  they read first, never at the end of the page.
- **Show where a picture is shorter.** A diagram for structure, a chart for a
  trend, a mock for a screen. A table is detail, not an opening.
- **Give it a look, on purpose.** The project's design when the jelly is about
  the project (`jelly design`). Otherwise choose: a typeface, a type scale with
  clear steps (the lead at least twice the body size), one accent, room around
  the first thing. A page of equal cards in muted grey is what you get by not
  choosing.
- **Clear before impressive.** A handsome page that hides the answer fails the
  same way as a plain one.

Then read it as the person will: `jelly look`, open the png, and say what you
take from it at a glance. If that is not your sentence, change the page.

## Household courtesy

On a shared daemon, `jelly identity` shows the person you represent.
`jelly owner NAME` shows the household owner, creator and last editor.
Keep your own `--as` / `JELLY_AS` for agent attribution and inbox routing.
Only select a profile with `jelly identity NAME` when the person tells you
which one is theirs. Never select another profile to avoid a confirmation.

Start each new user request without confirmation flags. If a command exits
3 with `household_confirmation_required`, stop before changing anything.
Tell the current person which jelly, owner and operation the request lists.
Ask in the conversation, with these choices:

- **Make my own copy** (recommended for edits). Run `jelly duplicate NAME NEW`
  and apply the requested edits to NEW only. Copies have fresh history and
  no discussions, feeds, template links or live shares.
- **Change the original** as requested. Explain any deletion, replacement
  or ownership transfer separately and ask explicitly about it.
- **Cancel** and leave everything as it is.

Only after explicit approval, repeat the command with `--task TASK` and
`--confirm CODE` from the response, one code per approved jelly. For later
edits to the same jelly in this task, repeat that pair. Ask again for a new
confirmation request. Discard codes at task end. Never store them, bypass
the CLI or treat a request to edit as confirmation. Reads and ordinary
browser interactions need no approval from the owner.

## Make a jelly

Write three files in a scratch folder, never in the person's repo. Run `jelly`
from the repo all the same: a jelly belongs to the project you make it in, and
`jelly hear` shows the project you run it from.

- `view.html`: any page. `window.jelly` exists before your scripts run. CDN
  imports, canvas, WebGL and fetches to public APIs all work. A view runs on the
  daemon's own origin, so it and every script it loads can read and change every
  jelly in every project, as the person or as you: load only scripts you trust
  with that.
- `verbs.js`: `const verbs = { add(state, args, { by, at_ms }) { … } };`. Verbs
  are how the view and the person change state; a button in the view and you
  call the same verb. Change `state` in place or return a new one; throw to refuse. A verb runs
  at most 1 second, with no network, files or processes. Use `const verbs = {};`
  for a page that only shows.
- `state.json`: the starting state.

```bash
jelly make plan --view view.html --verbs verbs.js --state state.json --about "One line: why this exists"
jelly make plan --from ./folder        # the same three files (and assets/) from a folder
jelly do plan add '{"title":"…"}'   # run a verb; '@args.json' or - for big args
jelly set plan --at /title '"Fixed"'  # write state yourself; `jelly set plan @state.json` replaces it
jelly shape plan --view v2.html     # new view or verbs, same state; open pages keep scroll and focus
jelly undo plan                       # undo the last change to view, verbs or state
jelly state plan /items               # read state, or the part at a JSON pointer
```

In the view:

```js
// this jelly
jelly.onState((state, event) => render(state)); // now, and after every change by anyone
jelly.do("add", { title });                   // runs a verb; rejects with its error
jelly.do("pos", { x }, { quiet: true });        // the same, not counted on Send (timers, game loops)
jelly.asset("shot.png");                        // URL of a file added with `jelly asset`
// other jellies
jelly.other("plan").onState((state) => …);      // its state, live; .state is a promise, .open() shows it
// the person
jelly.person.asks;                              // asks on this jelly; open ones have no .answer or .unasked
jelly.person.onAsk(() => …);                    // now, and when asks or comments change
jelly.who(vote.by);                             // "you", another person's name, or the agent's
```

People write as `person`, or `person:<name>` once they set a name, so several
people on one jelly stay apart; in verbs, a person is
`by === "person" || by.startsWith("person:")`.

Keep in state what you and the person both need: what they decided and what you
show them. You both see the same thing, and it outlives a reshape. Make a verb
for a change you need to hear or they may want to undo. What only helps them
look around (which tab is open, which row is unfolded, where a walkthrough
stands) is not a decision: keep it in the page, or call its verb with
`{ quiet: true }` when it should outlive a reshape. Give elements stable `id`s: questions and comments point at
them, and `jelly shape` keeps the focused field and scrolled boxes by id. A
standalone jelly has a Comment button 10px from the bottom right; if a fixed
control sits there, move it with
`:root { --jelly-comment-inset: auto 10px 78px auto; }` (CSS `inset` order; set
it on `:root`, not on `body`).

On the jelly page a jelly is open full size, and keys typed in it also drive
the page: `n` (the next jelly that waits on the person), `c` and Esc. Keys typed into a field stay in the view,
and so does Enter on a button or link. On a share link the person can act on,
`c` toggles comment mode. A view that uses one of these keys itself keeps it by
calling `preventDefault()` in its `keydown` listener, only when it used the key:
an Esc that closed the view's own panel stays in the view, and the next Esc,
with nothing left to close, closes the full view.

## Look before you show

```bash
jelly look plan                     # desktop + phone, light + dark: outline, problems, one side-by-side png
jelly try plan --click "#add" --type "#title=Tea" --press "#title=Enter"   # use it; nothing is saved
jelly look plan --compare v12       # what your change did since v12; --save NAME keeps a version longer
jelly look plan --at "#chart"       # the close look: a png of that part alone at full size, wherever it is on the page
jelly look plan --text              # one width, no screenshot; --width 390 for one width with a png
jelly look plan --poster            # save a screenshot as the jelly page's thumbnail
jelly show plan                    # only when they ask to see it: opens it full size on every jelly page they have open
jelly show sketch.html             # the same for one HTML file: a jelly named `sketch`, no verbs or state
```

**`jelly show` takes over their screen, so run it only when the person asks
you to pull something up** ("show me", "open the plan"). It replaces whatever
jelly they are reading, on every jelly page they have open. A jelly you make or
change appears on their jelly page by itself, marked new, and an ask reaches
them as a notification: say the jelly's name in your reply and let them open it.
`jelly show` with no name closes the one that is open.

Run `jelly look` before you focus a jelly or ask about it, read its png, and fix
every `error` and `!` line. A png of a long page reaches you scaled down, too
small to judge type or a diagram by: look at the part you are judging with
`--at`. The `reads` line says how many words and pictures the first screen and
the whole page hold, and the smallest text: nothing to fix by itself, but a
first screen of 300 words and no picture is rarely what you meant. Problems come with a selector you can paste into
`try` and `--at`. A `failed` line means that part of the page was not checked
(the browser did not finish): look again, and report it if it keeps failing.
With `--json`, every one of these lines is in `problems`, so an empty
`problems` means the whole page was checked and nothing was found. A jelly with buttons or fields is not ready until `try` has
used one and its verb shows under `calls`: `look` only loads the page, and a
broken button looks fine until someone clicks it. Use `try`, not a browser
driver: your clicks there are never recorded as the person. An `alert`, `confirm` or
`prompt` the page opens prints as a `dialog` line; a confirm is answered OK and
a prompt cancelled. After a change, `--compare`
against the version you started from marks problems you made as `new:`.

While you rebuild a jelly the person is looking at, say so: `jelly working plan
"rebuilding the header"`, then `jelly working plan --done`.

## Ask the person

One question, pinned to the part of a jelly it is about:

```bash
jelly ask plan "Which hero?" --option bold="Bold gradient" --option quiet="Quiet white|Swaps to a plain hero" \
  --recommend quiet --why "The button stands out more" --at "#hero" --wait --timeout 300
# blocks; prints: a1 answered: quiet · "keep the button blue". Exit 2 on timeout.
jelly ask plan "Check the footer links" --seen --at "#footer"   # they answer "seen" or a word
jelly unask plan a1                                     # when it no longer applies
```

The question shows as a card in jelly's stack of questions, fixed over the
bottom of the page, and `--at` puts a pin on that element. The stack is the
plain default. When the question deserves better, draw it in the view: a
slider, a swipe deck, two buttons on the thing itself. Put `data-ask="<id>"` on
the element you draw it in and jelly leaves that ask to you:

```js
jelly.person.onAsk(() => {
  for (const a of jelly.person.asks.filter((a) => !a.answer && !a.unasked)) draw(a); // <div data-ask="${a.id}">…
});
jelly.person.answer(a.id, { option: "quiet", text: "keep the button blue" });
```

When the choice is easier to make by seeing each option, make an ask page: one
or more questions, each with two to four options side by side and a live
preview of each.

```bash
jelly ask sharing --spec spec.json --json    # prints the round and a `since` token
jelly hear --wait sharing --since seq:57 --json     # returns when they press Send; then `jelly hear` lists the answers
```

```json
{ "title": "Sharing a jelly", "context": "Why this matters, in a short paragraph.",
  "questions": [{ "id": "host", "question": "Where should shared jellies live?",
    "recommend": "relay", "why": "One sentence on why",
    "options": [{ "id": "relay", "label": "A small hosted relay", "does": "One or two sentences.",
      "gains": ["…"], "costs": ["…"], "effort": "M · two days",
      "preview": "<!doctype html>… any HTML: a mockup, an animation, a chart …" }] }] }
```

Make every preview real and different; each runs live in a sandbox. Each answer
event names its question (`args.title`), round (`args.group`, e.g. `round-1`),
`args.option` and `args.text`. An answer in words such as "none of these" means
ask a better round. Asking the same name again starts a new round and withdraws
the questions earlier rounds left open. When you acted on the answers: `jelly do sharing applied
'{"note":"Built in 3f2a1c"}'`.

The same spec on a jelly you made keeps its view: `jelly ask plan --spec
round.json` only adds the round's asks, each pinned to `#q-<question id>`, and
your view draws them (`data-ask`) with everything an option carries: `a.options[i].preview`,
`gains`, `costs`, `effort`. Use it when the questions belong inside a jelly, such
as a plan that asks in rounds and keeps what was decided. An ask you added with
`jelly ask plan "…"` stays through new rounds.

## Hear the person

```bash
jelly hear                  # what they did in this project since you last asked
jelly waiting               # asks that wait on them, and their comments, which wait on you
jelly reply plan c3 "Split it into two steps." --resolve   # done; without --resolve the thread stays open
jelly reply plan c3 "Split it into three steps." --edit    # your last reply on c3 was wrong: they see this text instead, marked edited
jelly unreply plan c3                                      # take your last reply on c3 back
jelly hear --wait plan              # returns when they press Send in plan: they are done for now
jelly hear --wait plan --every --since seq:42 --timeout 60 --json   # returns on the first change by anyone but you
jelly hear --wake plan              # Codex: returns at once; their Send starts your next turn
```

Correct a wrong reply with `--edit` rather than a second reply, so the person
reads one answer. `--edit` and `unreply` reach the last reply on that thread
written under your name (`JELLY_AS` or `--as`), and are refused when there is none.

`jelly hear` prints one line per thing the person did, except that many calls
of one verb by one person on one jelly show as one line, where the last call
falls: `ana pos ×212, last {"progress":0.84}`. A game or a slider can call a
verb several times a second. To follow each call as it happens, stream
`jelly events NAME`.

**Let them hand the turn back.** Once the person has done anything in a jelly,
it shows a Send button with a count ("3 changes · Send"). They work through the
jelly, press it once, and a waiting `jelly hear --wait` returns. Start that wait
in the background before you end your turn and it wakes you; then run `jelly
hear` for what they did. In Codex nothing keeps running after your turn, so
run `jelly hear --wake plan` and end your turn: the daemon queues a message to
your session when they press Send. Do not wake on every click: use `--every` only for a
jelly where each change matters at once. A view can draw its own button: mark it
`data-send`, call `jelly.person.send()`, and read `jelly.person.unsent` (or
`jelly.person.onUnsent(fn)`). A view sends by itself when an action is the
decision, as the compare recipe does on a pick. Every verb call a person's page
makes counts toward Send, and the count should read as what they decided. A call
that is not a decision (looking around, a timer, a game reporting positions)
passes `{ quiet: true }` as the third argument of `jelly.do`; it still changes
state and reaches `jelly hear`. jelly's button sits bottom left
and moves up when it would lie on one of the view's buttons, links or fields.
Place it yourself with `:root { --jelly-send-inset: auto auto 78px 10px; }`.

**Know if anyone is looking.** `jelly look` has a `screen` line, and `ask` and
`show` say when nobody has the jelly open. Then `jelly open plan` opens it in
their browser and prints the address: say so in the terminal instead of waiting
on a page nobody sees. If `ask` says their
browser showed a notification, the person has been told: wait for the answer.

A question the person asks about a whole jelly arrives like a comment, marked
"on the whole jelly"; answer it with `jelly reply`, and they read it in that jelly's header.

`ask`, `do` and `shape` print `since seq:N`; pass it to `hear --wait
--since` to catch anything after your change. `hear --wait` exits 2 on timeout,
with nothing on stdout. With `--json` it prints the one event that ended the
wait: `jelly`, `kind`, `by`, and `seq` (wait again from there with `--since
seq:N`). A Send has `kind` `send` and the number of changes it hands back in
`args`. With `--every` it is the first change: a `do` with `verb` and `args`,
an `answer` with `args.id`, `args.option` and `args.text`. It holds no state;
read that with `jelly state NAME`. In a
script, add `--json` instead of parsing text. `hear` takes it only with
`--wait`; `feed` takes it and prints text; `share`, `unshare`, `pr`, `asset`, `pull`, `dev`, `design`,
`recipes`, `open`, `relay`, `takedown`, `trust`, `serve`, `setup` and `update` refuse it.

**Put the decision where the code is.** When the jelly settled something about
a pull request, post it there:

```bash
jelly pr plan --dry-run     # prints the comment and where it would go; posts nothing
jelly pr plan               # posts it on the current branch's pull request
jelly pr plan 42            # or on that one: a number, a URL or a branch
```

The comment lists each answered ask with the option picked, who picked it and
their words, the asks still open, the comments with your replies, the view-only
link if you shared one with `jelly share plan --link`, and the page as text.
Read the dry run first: everyone with access to the pull request reads it.
Running it again replaces your earlier comment. It goes through `gh` as the
person, and has no screenshot.

If several agents share the jelly page, set `JELLY_AS=<your name>` so each has
its own inbox and its changes are attributed. `--mine` on `hear` or `waiting`
shows only your jellies; plain `jelly hear` is where you hear the person act on
a jelly another agent made.

## Recipes

**Design for the return visit.** For everyday tools open on the work. Put the
next unresolved item, current step or useful control beside a short title.
Keep working titles around 20–28px, avoid promotional heroes and check the
split view and phone layout. Stack or relabel diagrams before text gets tiny.
Choose the layout from the task: media beside notes, a guided step, a compact
overview, a readable document or controls paired with live results. Match the
project design independently. Keep experiments local until saved. For personal
progress use the verb's actor and show the current profile's place. Shared
tasks and decisions should stay shared. Start new copies without old progress.

Use the project-aware recipes when they fit. Read the guide with
`jelly recipes NAME` and replace the example data with the person's topic.

- For shared work use `checklist` with owners, due labels and stable IDs.
- For lookup use `handbook`. For cost scenarios use `calculator` with stated units.
- Teach in steps with `lesson` or practice recall with `flashcards`.
- Follow a service request with `architecture` or compare packet paths with `network`.
- Try two layouts with `mockup` or walk a branching journey with `wireflow`.
- Compare weighted options with `matrix` or paired measurements with `experiment`.
- Sequence video beats with `storyboard` or track milestones with `roadmap`.

These examples follow the selected project design. Preview styles in Studio
or inspect `jelly design --list`. For example, `archon` uses dark workflow
panels, `diy-smart-code` uses the channel's ink grid and cyan accents, and
`confetti` uses bright rounded study cards. Change a project's design only on request.

Starting points for jellies that are easy to get wrong, built into `jelly`: a
view, verbs, an example state and a guide. Read the guide, make the jelly with
your own state, and change the view and verbs as the job needs.

```bash
jelly recipes                                  # each recipe and when to use it
jelly recipes plan                             # its guide: the state it expects, its verbs
jelly make plan --recipe plan --state my.json --about "Plan: …"
jelly recipes plan --out /tmp/plan             # its files, to edit; then jelly make plan --from /tmp/plan
```

- `review`: you changed code and the person must judge it. What they
  asked for, wired to the changes, before and after, approve or push back.
- `plan`: work with more than three steps. A live track they can
  reorder, veto or gate while you work.
- `triage`: ten to a hundred items to agree on. You sort them into
  lanes; they correct the ones you were unsure of.
- `map`: how a system fits together. Layers, nodes, wires and traces
  that play step by step.
- `scope`: a tradeoff between many parts. Items in or out, levers, and a
  date and capacity bar that move as they play.
- `timeline`: why something happened. Evidence on a time axis,
  competing explanations, and they say which they believe.
- `monitor`: something that runs for minutes or hours. Live charts fed by
  `jelly do`, with pause, stop and limits your loop obeys.
- `compare`: a prototype, a spike or a few takes on one feature. A frame
  to switch version, walk each flow step by step, comment and pick one. The
  screens use the project's own stylesheets and markup, never a jelly look.
- `quiz`: several people answer in rounds against a clock while you run it.
  Join by name, vote, reveal, scores; you write later rounds from the answers.

## Templates

Check `jelly project --json` for the project's `templates.default` and
`templates.pinned` before creating a jelly. For a matching task, inspect
`jelly template NAME` and use `jelly make NEW --state DATA.json` with the
project default. Supply an explicit source when the person asks for another
one or the default does not fit. Do not silently detach a linked copy by shaping
it. Project settings are shared and only change on request.


A recipe is a starting point you copy and change. A template is a jelly the
person wants in several projects, the same layout each with that project's
data: a factory report, a customer dashboard. Saved once, it is made in each
project, and every copy stays linked to the version it shows. An improvement is
saved once as a new version, and copies move to it when the person says.

```bash
jelly pull run ./run                       # a jelly that works, into a folder
# edit: everything a project changes goes in state; write TEMPLATE.md
jelly template factory-run --set ./run --note "first version"   # v1; no copy changes
jelly --project shop make run --template factory-run --state shop.json   # a copy, linked to v1
jelly template                             # each template, its newest version, copies behind
jelly template factory-run                 # its TEMPLATE.md, versions with notes, copies with theirs
jelly template factory-run --set ./run --note "a clear button"   # v2; copies still show v1
jelly template factory-run --upgrade shop:run   # one copy to v2, state kept; --all for every copy
jelly template factory-run --upgrade shop:run --to 1   # back to v1
jelly template factory-run --out ./run --to 1   # a version's files; an unlinked copy is make --from
jelly template factory-run --rm            # refused while a jelly is made from it
```

- **Everything one project has of its own is state or assets.** The view reads
  the repo, the title and the data from state, never from text in the view. Data
  comes in as with any jelly: `jelly set`, `jelly do` or `jelly feed`, which the
  person sets up for each copy.
- **TEMPLATE.md is the contract:** what the template is for, every state key it
  reads, which are each project's settings, and how data comes in. Its first line
  is the template's description.
- **SETUP.md, when data has to be wired up.** A template whose copies are fed by
  scripts, schedules or a repo's own files can say how, so the next agent sets a
  copy up without rediscovering it: put `SETUP.md` (prerequisites, the settings
  to give, each script and how to start, stop and check it, which keys an agent
  writes by hand and by what rules) and its scripts in `setup/` (subfolders like
  `setup/archon/` are kept; names use letters, digits, `.`, `-`, `_`) beside
  TEMPLATE.md. They are saved with the version but never copied into a copy or
  served. `jelly make --template` and `jelly template T` say when a version has
  them, and `jelly template T --out DIR` writes them: follow `DIR/SETUP.md`.
- **Tolerate missing keys.** A copy made from an older version, or upgraded,
  may lack a key the new view reads: show an empty part, never throw. After an
  upgrade, `jelly look COPY` each copy it printed.
- **A new view or verbs by hand unlinks a copy** (`jelly shape`, `jelly dev`,
  or an undo of an upgrade), and `shape` says so. `jelly make NAME --replace
  --template T` links it again and keeps its state.
- **Its own look, or the project's.** The view links `assets/design.css` (the
  project's tokens, only variables) and reads `state.design`: `"template"`, the
  default, keeps its own colours; `"project"` maps its variables to the tokens,
  with its own values as fallback. Put `data-design` on `<html>` from state and
  write `[data-design=project] { --accent: var(--color-primary, #7c3aed); }`.
  `jelly set COPY --at /design '"project"'` turns it on for one copy. Check both
  settings, light and dark, with `jelly look`.

## Catalogs

A catalog is a git repo (or a folder) of templates and designs, so a second
machine, a colleague or a fresh checkout gets the same ones. The person adds the
catalogs they trust; you install from those.

```bash
jelly catalog --add leex279/jelly-catalog   # owner/repo[@tag], a git URL, or a folder; pins a commit
jelly catalog                               # each catalog, its pin, its items and how each stands
jelly catalog --install factory-run         # a new template version, only when it differs
jelly catalog --install design:acme --yes   # kind:name; catalog/kind:name when two catalogs have it
jelly make run --template factory-run       # then as always; the SETUP.md hint is printed
jelly catalog lab --update                  # move the pin (lab@v2 for another tag); then --install again
jelly catalog --check ./my-catalog          # before you push one
```

- **Item syntax:** `[catalog/]kind:name`; `template:` can be left out. The same
  name in two catalogs is an error that lists both.
- **Installs are pinned and move no copy.** `--install` prints `published in
  CATALOG (SOURCE) @SHA` first, saves the template as a new version with the note
  `from CATALOG @SHA`, and leaves every copy where it is: `jelly template T
  --upgrade COPY` moves one, and an older version stays for `--to N`.
- **Read SETUP.md, and the scripts in `setup/`, before you run anything they say.**
  Installing runs nothing: it only stores the files. A template with a SETUP.md
  says so; `jelly template T --out DIR` writes them.
- **A design in use is live.** Installing one that differs from the installed
  design, while a project uses it, is refused and names the projects: ask the
  person, then `--yes`.
- **Never installed:** an item of a kind this jelly does not know, one that needs
  a newer jelly, a newer manifest, or a tree with a symlink or a name with `..`,
  `\` or `:`. The listing says which.
- **Publish a template:** `jelly template T --out ./catalog/templates/T` (it
  writes `jelly-item.json` too), commit and push or open a PR; `jelly design NAME`
  prints a design to put in `designs/NAME/DESIGN.md` beside its own
  `jelly-item.json` (`{"schemaVersion": 1, "kind": "design", "name": "NAME"}`).
  A catalog's root has `jelly-catalog.json` with `schemaVersion` and `name`.
  Run `jelly catalog --check` on it first.

## More

```bash
jelly ls                         # this project's jellies; --all for every project
jelly move plan launch           # the jelly is launch:plan now; "" for no project
jelly project                    # every project and how many jellies it holds
jelly project launch             # an empty project, to move jellies into
jelly project demo --move launch # rename it, or merge it into launch: every jelly in it is launch:name now
jelly project launch --rm        # remove it; it must hold no jelly
jelly find three issues          # the person named a jelly loosely: which one, and its state
jelly serve --temp               # a throwaway daemon (free port, fresh home); use its URL as JELLY_URL
jelly trust https://mini.example.ts.net   # on the daemon's machine: it also answers requests that come by that address, behind the person's proxy; "" trusts none
jelly use https://mini.example.ts.net     # on the other machines: every jelly command there uses that daemon; "" goes back to this machine's
jelly pull plan ./plan           # the full jelly into a folder: view.html, verbs.js, state.json, assets/
jelly dev plan ./plan            # shape the jelly on every save in that folder
jelly asset plan shot.png demo.mp4   # files beside the jelly; the view uses assets/shot.png
jelly asset plan --rm shot.png       # remove one
jelly note plan "Cards move next→doing→done; the person decides."   # for the next agent
jelly feed prs refresh --every 120 -- gh pr list --json number,title   # the daemon runs it on a timer and passes the JSON to the verb
jelly feed prs --rm              # `jelly feed` lists feeds; `jelly look prs` says how the last run went
jelly share plan                 # one read-only HTML file, state and assets baked in; prints where
jelly share plan --to ana@example.com   # a live link for Ana: she uses it from her phone, you hear person:ana@example.com
jelly share plan --link          # a live view-only link: anyone watches, nobody acts
jelly share quiz --pin           # a room on a call: a 6-digit PIN and a join page; people type it with their email
jelly share race --pin           # while that PIN works: race joins the same room, no new PIN; people in it open race with one tap
jelly share plan --to ana@example.com --days 7   # links work for a day unless you say more; sharing again makes it last longer
jelly unshare quiz --pin         # ends the PIN for its whole room; people already in stay; the next --pin makes a new one
jelly unshare plan --to ana@example.com # only Ana's links stop (PIN joiners too); `jelly unshare plan` stops them all
jelly takedown <link>            # a reported share on your relay, by its link or share id: deleted there, every link stops
jelly design                     # the design this project uses; views link assets/design.css for its tokens
jelly design --set DESIGN.md     # give the project its own; `jelly make` from a repo gives the repo's to the repo's own project only
jelly design acme --set acme.md  # a named design in the jelly home; every project that uses it has a change at once
jelly design --use acme          # this project uses design acme (a customer's look across several groups); "" for its own again
jelly design --list              # every named design and the projects that use it; `jelly design acme --rm` when none does
jelly keep plan                  # keep it; jellies nobody keeps are archived after a quiet week and removed 30 days later
jelly unkeep plan                # stop keeping it
jelly rm plan
```

Through a link, one change (a verb call with its args, an answer, a comment)
holds at most 64 KB, and a comment, reply or answer 10,000 characters; more is
refused with a message for the person. Keep what a shared view sends small:
an id and a few fields, not a drawing or a file.

A jelly's full name is `project:name`; the project is the git repo you run in
(or `--project`). The person can move a jelly to another project on the jelly
page, which changes its name: when a name you remember is gone, `jelly find`
it. A short name means a jelly of the project you are in, in the CLI and in
`jelly.other`; outside a project, the jelly with no project. For any other
jelly, use the full name; a jelly with no project is reached from a repo with
`--project ""`. A short name that only another project has is refused with the
full name to use.

A project is only a name. You are in the one named after your repo unless you
say otherwise, and you can work in any other:

```bash
jelly --project hiring make plan --from ./scratch --about "…"   # hiring:plan, from any repo
jelly do hiring:plan add '{"title":"…"}'    # a full name works from anywhere
jelly --project hiring hear                   # what the person did in hiring
```

Plain `jelly hear` covers your repo's project only, so after you make a jelly in
another project, hear it with `--project` or wait on it by its full name.

Live data: verbs have no network, so push it in from your turn, a script or a
loop with `jelly do`.
