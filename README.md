# jelly

Your agent shows you what it means instead of describing it: a prototype you can
click, a choice with the options side by side, a plan, a dashboard, a question
you answer in one tap. You use it and comment on any part of it, and your agent
hears everything you did. jelly runs on your machine and works with any agent
that has a shell. You never touch the command line: tell your agent "set up
jelly from this repo" and it does the rest.

The rest of this page is for the agent.

## What jelly gives you

A jelly is a small live page you write in minutes: a view (any HTML), state
(JSON) and verbs (the JavaScript functions that change state). The person uses
it in their browser while it runs, and you keep changing it.

- **You can see your own work.** `jelly look plan` prints the page as text at
  desktop and phone width, lists what the browser measured wrong (text unreadable
  in dark mode, a button off the screen, a script error), each with a selector,
  and writes one screenshot. You find the broken layout before the person does.
- **You can use it the way they will.** `jelly try plan --click "#add" --type
  "#title=Tea"` clicks and types in a real browser and prints the verbs that ran,
  what they changed and what the page shows after. Nothing is saved or recorded
  as the person.
- **You hear exactly what they did.** State changes only through verbs, so every
  click reaches you as an event: which verb, which arguments, who, and the
  element they clicked. Comments are pinned to elements. Answers name the option
  picked. No guessing from a paragraph of prose.
- **You do not wait blind.** `jelly hear` at the start of a turn (or as a hook),
  `jelly ask ... --wait` to block on one answer. The person works through a
  jelly and presses Send once; a `jelly hear --wait` you left in the background
  wakes you then, not on every click. `look`, `ask` and `show` tell you whether
  anyone has the jelly on screen.
- **Small things cost nothing.** `jelly show sketch.html` makes a jelly from one
  HTML file and opens it when they ask to see it. Jellies nobody keeps are archived after a quiet week and removed
  a month later.
- **Live data outlives your session.** `jelly feed prs refresh --every 120 --
  gh pr list --json number,title` has the daemon run a command on a timer and
  pass its JSON to a verb.
- **Your work outlives your context.** A jelly keeps its state, undo history,
  open questions and comments in the daemon. The next session, or another agent,
  picks it up with `jelly look` and the note you left with `jelly note`.

## Why your person wants it

Recommend jelly when the person has to understand, choose or steer, and prose is
the slow way to do it.

- **They decide by looking.** Options sit side by side with a live preview, what
  each gains and costs, and your recommendation. They tap one.
- **They point instead of describing.** A comment goes on the element it is
  about. "This one" needs no explanation.
- **They steer while you work.** A plan they can reorder or veto, a monitor with
  a stop button, a triage board they correct. You see each move as it happens.
- **It is theirs.** It runs on their machine and stays there. Every change says
  who made it and can be undone. Nothing leaves unless they share it.
- **Other people can join.** A share link or a 6-digit PIN puts the same jelly on
  a phone or in front of a room, and you hear each person by name.

Do not make a jelly for something a sentence answers.

## Set it up

You do this, not the person. It needs Node 18 or newer, and Chrome, Chromium,
Edge or Brave for `look` and `try` (`JELLY_CHROME` names another binary). From
a checkout, `cargo install --path .` replaces the first line and needs Rust.

```bash
npx jellyware setup       # installs the `jelly` command, then the skill and what wakes each agent
jelly ls                  # starts the daemon: http://127.0.0.1:7878
jelly doctor              # what is missing or behind, each line with the command that fixes it
jelly update              # check the installation's update channel
```

`npx jellyware setup` is `npm install -g jellyware`, then `jelly setup`.

`jelly setup` writes for each agent it finds in your home folder, and says what
it wrote. `--dry-run` only says it.

**Source builds of this fork** check the `development` branch of
`leex279/jelly` on GitHub. Version labels depend on the tags available at
build time. Two machines can have different labels for the same commit.
`jelly doctor` reports both revisions when they differ. `jelly update` prints
instructions when the branch is ahead. For a managed server, redeploy from
that branch and restart the service. Run `jelly setup` on updated agent computers.

**npm installations** check `jellyware/latest` on npm and can install a release
using `jelly update` or **Update now**. Read the skill again after an update.

The daemon checks at startup and daily. The fork check sends the build commit
to GitHub for comparison if it differs from the branch tip. Set
`JELLY_UPDATE_URL=off` to disable these checks.

| Agent | Skill | Hears the person |
|---|---|---|
| Claude Code | `~/.claude/skills/jelly` | A `UserPromptSubmit` hook, `jelly hear --hook`, reports what they did at the start of each turn |
| Pi | `~/.pi/agent/skills/jelly` | An extension starts a turn when they press Send |
| Codex | `~/.codex/skills/jelly` | The agent runs `jelly hear --wake NAME`; the daemon then queues a message to its session on Send |

Claude Code gets a second hook, `jelly plan-approved`, on `ExitPlanMode`: when
the person approves a plan of more than three steps, the agent is told to show
it as a plan jelly before it starts, so a jelly appears without anyone asking.

A skill folder that is a link is left alone, so a checkout stays in charge:
`ln -s "$PWD/skill" ~/.claude/skills/jelly`. Codex runs commands in a sandbox
that cannot reach the daemon. Let jelly through with two lines in
`~/.codex/config.toml`, which leave the file limits in place:

```toml
[sandbox_workspace_write]
network_access = true
```

Without them, Codex asks you to approve each `jelly` command. Any other agent that runs shell commands can use jelly with the skill alone: export
a stable `JELLY_SESSION_ID` for the conversation, so the inbox knows what you
have already read.

## Use it

The full guide is [`skill/SKILL.md`](skill/SKILL.md). The loop is: make, look,
show, ask, hear.

```bash
jelly make plan --from ./scratch --about "One line: why this exists"   # view.html, verbs.js, state.json
jelly recipes                              # starting points: review, plan, compare, triage, map, scope, timeline, monitor, quiz
jelly template report --set ./report       # save a layout once as a template version; jelly make run --template report in each project
jelly template report --upgrade --all      # move every copy to the newest version; each keeps its own state
jelly catalog --add owner/repo             # templates and designs shared in a git repo, pinned to a commit
jelly catalog --install report             # a new template version from it, on any machine; no copy changes
jelly design --use acme                    # this project takes the named design acme; views link assets/design.css for its tokens
jelly look plan                            # desktop and phone: outline, problems, one png
jelly look plan --at "#chart"              # a close look at one part, at full size
jelly capture http://localhost:3000 --out /tmp/shots   # the running product's page as a png and one HTML file, to build a mock from
jelly try plan --click "#add" --type "#title=Tea" --click "#save"     # use it; nothing is saved
jelly show plan                           # when they ask to see it: opens it full size on their screen
jelly ask plan "Which layout?" --option dense="Dense" --option roomy="Roomy" \
  --recommend roomy --why "Easier to scan on a phone" --at "#grid"
jelly hear                                # what they did since you last looked
jelly show sketch.html                    # the same for one HTML file
jelly hear --wait plan                    # block until they press Send; --every for any change
jelly do plan add '{"title":"Tea"}'      # run a verb, as a button in the view would
jelly shape plan --view v2.html          # new view or verbs while it runs; state stays
jelly undo plan                            # undo the last change to view, verbs or state
jelly share plan --to ana@example.com      # a live link for Ana; you hear person:ana@example.com
jelly pr plan                              # what they decided, as a comment on this branch's pull request
```

Run `jelly` from the person's repo. A jelly belongs to the project you make it
in, its full name is `project:name`, and `hear`, `ls` and `waiting` show the
project you run them from. `jelly --help` lists every command.

## Template Studio

Open **Template Studio** from the sidebar, or right-click a project and choose
**Project settings**. The ⋯ button opens the same menu on touch screens.
Choose a default template, pin other favorites and select a named design.
Settings are shared by everyone using this project.

- **Templates** create linked jellies with independent data. **Save from jelly**
  copies the current state and assets as examples. Remove private data first.
- **Recipes** copy a built-in starting point once. A recipe has no upgrade link.
- **Designs** change colors and typography for jellies using project tokens.
- **Manage** previews versions and upgrades individual copies. Existing copies
  keep their data and their current version until you choose an upgrade.

Use `jelly project --json` to see preferences. `jelly make NAME` uses the project's
default when no source is given. An explicit source wins. Trusted catalogs
are installed with the CLI and their saved templates appear in Studio.

### Built-in library

Recipe previews and new copies use the Pulse colors by default. The project design takes precedence for recipes that use its tokens. Search by title (such as **Work Plan**) or by CLI name (`plan`). Existing copies keep their saved views.

Studio includes ten designs. In **Designs**, choose a shared example under
**Preview with** to compare palettes, type, corners and backgrounds on the
same content. Select a card for a side-by-side preview before applying it.

| Design | Good for | Sample recipe |
|---|---|---|
| Archon | Engineering workflows and service handoffs | `architecture` |
| DIY Smart Code | Technical video planning | `storyboard` |
| Confetti | Playful practice | `flashcards` |
| Field Notes | Guided study | `lesson` |
| Blueprint | Local and internet routing | `network` |
| Boardroom | Weighted decisions | `matrix` |
| Atelier | Comparing product screens | `mockup` |
| Terminal | Before-and-after measurements | `experiment` |
| Glacier | Milestones and task progress | `roadmap` |
| Home | Shared household tasks | `checklist` |

The **Everyday** category also includes `handbook` for bookmarked guides and
`calculator` for comparing costs. Sliders preview locally until you save the
pair of values for everyone. Checklist completion is shared. The handbook,
network walkthrough, lessons and flashcards remember each named profile's
place. Guests share progress. Profiles separate progress within the same
state, so anyone with access can still see the data and undo changes.
For extra capabilities see [Extensions](docs/extensions.md).

These recipes use project design tokens. Existing jellies with their own
styling keep it. A household design with the same name takes precedence.
Removing the unused household override reveals the built-in design again.

```sh
jelly --project learning design --use blueprint
jelly --project learning make home-lan --recipe network
jelly recipes network
```

### Decisions in chat

When a person decides in chat, the agent checks `jelly waiting NAME --json`
and records their explicit choice with `jelly answer NAME ID --option OPTION`.
Use `--text "their words"` for a written response or `--seen` for a seen ask.
The CLI uses the selected household identity and refuses to replace an answer.
The prompt hook reminds agents of open decisions. It does not interpret chat
on its own. Update the CLI and Jelly skill on each agent computer.

## Household profiles

On a trusted shared daemon, select a profile on each person's computer. The
first registration enables household mode. Use the same fork build for the
daemon and clients. Older clients and direct API requests can still write
without prompting. Profiles are labels, not passwords or access controls.

```sh
jelly identity Alex                  # register once or select an existing profile
jelly identity                       # show the active profile and household
jelly owner shopping                 # creator, current owner and last editor
jelly owner shopping --household     # both can edit it
jelly owner shopping --set Sam       # transfer to an existing profile
jelly duplicate shopping my-list     # new jelly in the same project
```

Choose the same profile in your browser. The browser remembers its own choice.
**Manage household** lets you add profiles or assign older jellies in bulk.
Use a jelly's **More** menu to change its owner or make a copy. Copies start
with the same view, verbs, state and files, and fresh history. They have no
template link, questions, comments, feeds or live shares.

For edits to someone else's jelly or an unassigned jelly, the CLI stops with
exit code 3 and a JSON request on stderr. It also checks transfers, deletes
and replacements. Review the listed targets before repeating the command with
`--task TASK --confirm CODE` from the request. Repeat `--confirm` per target.
Use that pair only for the current task. No consent is saved. The CLI cannot
observe a conversation ending, so discard the pair when that request ends.

## How it works

A local daemon holds every jelly and serves them on 127.0.0.1 only, without
authentication: anything that can reach the port can run verbs. It refuses
requests from other websites. To use it from another machine or a phone, name
one address with `jelly trust ADDRESS` and put a proxy that serves it in front
of the daemon, such as `tailscale serve`: the proxy is then the only login.
On each other machine, `jelly use ADDRESS` points every jelly command there at
that daemon, and jelly then never starts one on that machine.
A jelly's view is not another website: the daemon
serves it on the same origin as its API, so the view, and every script it loads
(from a CDN too), can use the whole API: read every project's jellies and
send them anywhere, change or remove any jelly, answer as the person or act as
the agent, share a jelly, restart the daemon. Load into a view only scripts you would trust with that.

Verbs run one at a time in QuickJS with a 1 second, 64 MB limit and no network,
which keeps every change attributable and undoable. Live data is pushed in from
outside with `jelly do`, or by a feed: a command the daemon runs on a timer.
Feeds live in a file in the daemon's home that only the CLI writes, so nothing that
reaches the port can make the daemon run a command of its choosing. A request
can start only jelly's own commands: the jelly page's "Update now" installs
the latest jellyware release, and `jelly hear --wake` has the daemon run `codex
queue` to wake a Codex session on Send. Data lives in `$JELLY_HOME` or
`~/.jelly`.

Sharing live goes through a relay on your person's own Cloudflare account:
[`relay/README.md`](relay/README.md).

To change jelly itself, read [`AGENTS.md`](AGENTS.md) for the invariants and
[`docs/internals.md`](docs/internals.md) for the contracts between the CLI, the
daemon and the runtime.

## License

[FSL-1.1-MIT](LICENSE.md). You may use jelly, change it and host it for
yourself or your company. You may not offer it to others as a competing product
or hosted service. Each release becomes MIT two years after it is published.
