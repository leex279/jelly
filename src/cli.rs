//! The command line: every command an agent can run, with its help text.

use crate::startup;
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "jelly", version = crate::update::VERSION, about = "Small live apps that agents and people shape while they run")]
pub struct Cli {
    /// Daemon address for client commands. Without it and JELLY_URL, the
    /// address saved with `jelly use`, else the daemon on this machine.
    #[arg(long, env = "JELLY_URL", default_value = startup::DEFAULT_URL, global = true)]
    pub url: String,
    /// Where `url` came from, set in `main` from the parsed arguments.
    #[arg(skip = crate::address::From::Default)]
    pub url_from: crate::address::From,
    /// Who this change is from, recorded on every event (default: agent).
    #[arg(long = "as", env = "JELLY_AS", global = true)]
    pub by: Option<String>,
    /// The project new jellies belong to. Defaults to the name of the git repo
    /// you run from; the jelly page shows each project on its own page.
    #[arg(long, env = "JELLY_PROJECT", global = true)]
    pub project: Option<String>,
    /// Print JSON instead of text, for scripts. Changes print the daemon's event
    /// (seq, version, changed paths, the item's id for asks); lists print
    /// an array. Commands with nothing to report as JSON refuse it.
    #[arg(long, global = true)]
    pub json: bool,
    /// One fresh label per household editing task. Reuse only within that request.
    #[arg(long, global = true)]
    pub task: Option<String>,
    /// Household confirmation code for this task and jelly. Repeat for a batch.
    #[arg(long, global = true, requires = "task")]
    pub confirm: Vec<String>,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Manage household extensions, local agent skills and background services.
    Extension { #[command(subcommand)] action: crate::extension_cli::Action },
    /// Select or register a household profile for this daemon on this computer.
    Identity { name: Option<String> },
    /// Show household attribution, transfer to a profile or mark as shared by the household.
    Owner {
        name: String,
        #[arg(long, conflicts_with = "household")]
        set: Option<String>,
        #[arg(long)]
        household: bool,
    },
    /// Make an independent copy including assets, without comments, history, feeds or shares.
    Duplicate { name: String, to: String },
    /// Run the daemon and the jelly page.
    Serve {
        /// Default: 7878, or a free port with --temp.
        #[arg(long)]
        port: Option<u16>,
        /// Where jellies are kept. Defaults to $JELLY_HOME or ~/.jelly.
        #[arg(long)]
        home: Option<PathBuf>,
        /// A throwaway daemon: a free port and a fresh home in the temp dir, removed
        /// when it stops (Ctrl-C or SIGTERM). The URL is on the first line.
        #[arg(long, conflicts_with = "home")]
        temp: bool,
    },
    /// Find jellies by words in their name or about line, in every project, archived
    /// ones included. Prints a short reference for each: what it is, who made it and
    /// when, and what waits on the person. Use it when someone names a jelly loosely.
    Find {
        #[arg(required = true)]
        words: Vec<String>,
    },
    /// List this project's jellies, one per line (all projects outside a repo).
    Ls {
        /// Every project, archived jellies included.
        #[arg(long)]
        all: bool,
    },
    /// Make a jelly from a view and verbs. Use - to read a file from stdin.
    /// With no source, make a linked copy of the project's default template.
    Make {
        name: String,
        /// An explicit source overrides the project default.
        /// Start from a folder with view.html, verbs.js, state.json and assets/,
        /// such as what `jelly pull` or `jelly recipes NAME --out` wrote.
        /// --view, --verbs and --state replace the folder's own.
        #[arg(long, conflicts_with_all = ["recipe", "template"])]
        from: Option<PathBuf>,
        /// Start from a built-in recipe (see `jelly recipes`). --view, --verbs and
        /// --state replace the recipe's own; its example assets come only with
        /// its example state.
        #[arg(long, conflicts_with = "template")]
        recipe: Option<String>,
        /// Make a copy of a saved template (see `jelly template`), T or T@N for
        /// version N: its view, verbs and assets, and its example state unless
        /// --state is given. The copy stays linked to that version until
        /// `jelly template T --upgrade` moves it. With --replace, an existing
        /// jelly is linked and keeps its state.
        #[arg(long, value_name = "T[@N]", conflicts_with_all = ["view", "verbs"])]
        template: Option<String>,
        #[arg(long)]
        view: Option<PathBuf>,
        #[arg(long)]
        verbs: Option<PathBuf>,
        /// Starting state as a JSON file.
        #[arg(long)]
        state: Option<PathBuf>,
        /// Replace an existing jelly of the same name, losing its state (with
        /// --template it keeps its state unless --state is given).
        #[arg(long)]
        replace: bool,
        /// One line on what this jelly is for, shown above it on the jelly page.
        #[arg(long, default_value = "")]
        about: String,
    },
    /// Set jelly up for the coding agents on this machine: Claude Code, Codex
    /// and Pi. Each gets the jelly skill; Claude Code also gets the hook that
    /// reports what the person did and the one that asks for a plan jelly when
    /// they approve a plan, and Pi the extension that starts a turn when they
    /// press Send. `jelly update` runs it for you. A skill folder that is a
    /// link (your own checkout) is left alone.
    Setup {
        /// Print what would be written, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Update jelly to the latest release. Installed with npm: installs it, runs
    /// `setup` again so every agent's skill is the new one, and restarts the
    /// daemon on the new build. Built from source: prints the commands to run.
    /// Already the latest: says so, and restarts a daemon that still runs an
    /// older build. Read the skill again afterwards.
    Update,
    /// Check this machine, one line per check: `ok`, `fix` with the command
    /// that fixes it, or `--` for what could not be told. Checks jelly against
    /// the latest release, the daemon's build, the browser for `look` and
    /// `try`, and each agent's skill, hook and extension. Exit 1 when a line
    /// says `fix`. --json prints [{ok, text, fix}].
    Doctor,
    /// What Claude Code's hook runs when the person approves a plan: it tells
    /// the agent to show the plan as a jelly. `jelly setup` writes the hook.
    #[command(hide = true)]
    PlanApproved,
    /// List built-in recipes and those on a reachable extension host.
    /// With a NAME, print its RECIPE.md. Use --out to write built-in files.
    Recipes {
        name: Option<String>,
        /// Write the recipe's files into this folder to edit, then `jelly make NAME --from DIR`.
        #[arg(long, requires = "name")]
        out: Option<PathBuf>,
    },
    /// Templates: a jelly's layout saved once and made in many projects, each
    /// copy with its own state. Without a NAME, list them; with one, print its
    /// TEMPLATE.md, its versions and its copies. A recipe is a starting point
    /// you copy; a template stays linked, and its copies move to a new version
    /// when you upgrade them.
    Template {
        name: Option<String>,
        /// Save a new version from a folder with view.html, verbs.js, state.json
        /// (the example state), TEMPLATE.md and assets/, such as `jelly pull`
        /// writes, and optionally SETUP.md with setup/ (subfolders too): how an agent sets
        /// up what feeds a copy, and the scripts for it. No copy changes.
        #[arg(long, requires = "name", conflicts_with_all = ["upgrade", "all", "out", "rm"])]
        set: Option<PathBuf>,
        /// What changed in this version, with --set.
        #[arg(long, requires = "set")]
        note: Option<String>,
        /// Move these copies to the newest version (or --to N); each keeps its state.
        /// `--upgrade --all` (or `--all`) moves every copy.
        #[arg(long, num_args = 0.., requires = "name", conflicts_with_all = ["out", "rm"])]
        upgrade: Vec<String>,
        /// Move every copy.
        #[arg(long, requires = "name", conflicts_with_all = ["out", "rm"])]
        all: bool,
        /// The version for --upgrade (an older one rolls back) or --out.
        #[arg(long)]
        to: Option<u64>,
        /// Write a version's files into this folder, SETUP.md and setup/ (with its subfolders) included.
        #[arg(long, requires = "name", conflicts_with = "rm")]
        out: Option<PathBuf>,
        /// Remove the template and all its versions; refused while a jelly is made from it.
        #[arg(long, requires = "name")]
        rm: bool,
    },
    /// Call a verb, exactly as a button in the view would.
    Do {
        name: String,
        verb: String,
        /// Arguments as JSON, @FILE to read a file, or - for stdin.
        #[arg(default_value = "{}")]
        args: String,
    },
    /// Write state directly, without a verb: fix your own content or start over.
    /// Undoable. `jelly set plan '{"items":[]}'` replaces the whole state.
    Set {
        name: String,
        /// JSON, @FILE to read a file, or - for stdin. Leave out with --rm.
        value: Option<String>,
        /// Where in the state, as a JSON pointer: /title, /items/0, /items/- (append).
        #[arg(long, default_value = "")]
        at: String,
        /// Remove what is at --at instead.
        #[arg(long)]
        rm: bool,
    },
    /// Print state, or the part at a JSON pointer such as /labels.
    State { name: String, pointer: Option<String> },
    /// Swap the view and/or verbs while the jelly runs. State is kept.
    Shape {
        name: String,
        #[arg(long)]
        view: Option<PathBuf>,
        #[arg(long)]
        verbs: Option<PathBuf>,
        /// New one-line description, shown above it on the jelly page.
        #[arg(long)]
        about: Option<String>,
    },
    /// Undo the last change to the view, verbs or state, by anyone. Comments,
    /// answers and keeps are not undone.
    Undo { name: String },
    /// Keep a jelly: it stays on the jelly page instead of being put away after a quiet week.
    Keep { name: String },
    /// Stop keeping a jelly.
    Unkeep { name: String },
    /// Remove a jelly, its history and its feed.
    Rm { name: String },
    /// Stream events as JSON lines, for one jelly or all.
    Events {
        name: Option<String>,
        /// Include the full state in each event.
        #[arg(long)]
        state: bool,
    },
    /// Open the jelly page (this project's, if any), or one jelly, in the browser.
    /// Always prints the address, even if the browser cannot be opened.
    Open { name: Option<String> },
    /// Ask the person something: one question on a jelly, or a set of them.
    ///
    /// Three forms:
    ///
    /// `jelly ask NAME "Which header?" --option a="Bold" --option b="Quiet" --recommend b --why "…" --at "#hero"`
    /// puts one ask on an existing jelly, next to what it is about. It shows on
    /// the jelly and under Waiting on you on the jelly page. With `--wait` it blocks
    /// until the person answers and prints `a1 answered: <option> · "<note>"`.
    /// With --json it prints the ask's event, or with --wait the answered item.
    ///
    /// `jelly ask NAME "Check the footer links" --seen --at "#footer"` asks the
    /// person to look at something; they answer "seen" or with a word back.
    ///
    /// `jelly ask NAME --spec spec.json` makes an ask page: one or more questions,
    /// each an ask with options (label, does, gains, costs, effort, a
    /// live HTML preview), a recommendation and why. Asking again with the same
    /// name starts a new round. On a jelly that has a view of its own the view
    /// stays, and draws the questions itself. Spec: {"title", "context", "questions": [{"id",
    /// "question", "context", "recommend", "why", "options": [...]}]}.
    Ask {
        name: String,
        /// The question, for an ask on an existing jelly.
        question: Option<String>,
        /// A spec file for an ask page.
        #[arg(long, conflicts_with = "question")]
        spec: Option<PathBuf>,
        /// An option as id=label, or id=label|what picking it does. Repeat it.
        #[arg(long = "option")]
        options: Vec<String>,
        /// No options: the person answers "seen", or with a word back.
        #[arg(long, conflicts_with_all = ["spec", "options", "recommend"])]
        seen: bool,
        /// The option you recommend. Needs --why and at least two options; three or more is better.
        #[arg(long)]
        recommend: Option<String>,
        /// Why you recommend it, in one sentence.
        #[arg(long, default_value = "")]
        why: String,
        /// The element it is about, as a CSS selector.
        #[arg(long)]
        at: Option<String>,
        /// More to read before answering, shown under the question.
        #[arg(long, default_value = "")]
        context: String,
        /// Block until the person answers or the ask is unasked, then print the answer.
        #[arg(long, conflicts_with = "spec")]
        wait: bool,
        /// With --wait: give up after this many seconds (exit 2).
        #[arg(long, requires = "wait")]
        timeout: Option<u64>,
    },
    /// Look at a jelly as the person will see it, before you show it or ask about it.
    ///
    /// `jelly look NAME` renders it at desktop and phone width, light and dark, in
    /// one call. It prints what the jelly is (its verbs and state, what waits on
    /// the person, what they did lately), the problems the browser measured, the
    /// desktop outline, what differs at phone width, and one png with desktop and
    /// phone side by side. --json prints {jelly, version, summary, problems, png,
    /// outline, phone: {width, height, added, removed, changed}}.
    ///
    /// `--text` renders one width and takes no screenshot. `--width`, `--full`
    /// and `--poster` also render one width, with a screenshot of it. --json
    /// prints {jelly, version, summary, problems, png, outline}.
    ///
    /// `--at "#chart"` is the close look: one width, and a png of that part
    /// alone at full size. A whole page of several screens is shown to you
    /// scaled down, so look at the part you are judging.
    ///
    /// The `reads` line says how much the page asks the person to read and how
    /// much it shows, on the first screen and on the whole page, and its
    /// smallest text.
    ///
    /// `--compare v12` shows what changed since version 12 (or since a version
    /// kept with `--save NAME`): the outline lines added, removed or changed, the
    /// problems that are new or fixed, and one png with before and after side by
    /// side. Its --json prints {jelly, version, against, against_version, summary,
    /// problems, new_problems, fixed_problems, png, added, removed, changed}.
    Look {
        name: String,
        /// One width, text only: no screenshot.
        #[arg(long, conflicts_with_all = ["full", "poster", "compare"])]
        text: bool,
        /// Render only this width (390 for a phone). With --compare, compare at it.
        #[arg(long)]
        width: Option<u32>,
        /// One width; screenshot the whole page, not just the first screen.
        #[arg(long)]
        full: bool,
        /// One width; the screenshot shows only the part this selector names, at
        /// full size, wherever it is on the page.
        #[arg(long, value_name = "SELECTOR", conflicts_with_all = ["text", "poster", "compare"])]
        at: Option<String>,
        /// Print only what needs fixing: errors the page threw and `!` warnings.
        #[arg(long, conflicts_with = "json")]
        problems: bool,
        /// One width; also save the screenshot as assets/poster.png, the jelly page's thumbnail.
        #[arg(long)]
        poster: bool,
        /// Compare with an earlier version, `v12`, or one kept with --save. Earlier
        /// versions come from the undo history, back to the last undo.
        #[arg(long, value_name = "VERSION", conflicts_with_all = ["full", "poster"])]
        compare: Option<String>,
        /// Keep this version under a name, to --compare with later. It is kept
        /// outside the jelly, so the jelly does not change.
        #[arg(long, value_name = "NAME")]
        save: Option<String>,
    },
    /// What is waiting: the asks that wait on the person, then their open comments,
    /// which wait on you. One line each. This project's jellies, or one jelly's.
    Waiting {
        name: Option<String>,
        /// Every project.
        #[arg(long, conflicts_with = "name")]
        all: bool,
        /// Only your jellies: ones made or last shaped under your --as / JELLY_AS name.
        #[arg(long)]
        mine: bool,
    },
    /// Use a jelly as the person would, without changing it: do the steps in
    /// order, then print what is on screen, the verbs that ran and what they
    /// changed. Nothing is saved, recorded or undoable.
    ///
    /// A dialog the page opens (alert, confirm, prompt) is printed as a `dialog`
    /// line and does not stop the steps: a confirm is answered OK, a prompt cancelled.
    ///
    /// --json prints {jelly, version, steps, calls, errors, dialogs, failed,
    /// problems, png, state, outline}; `failed.step` counts from 0.
    Try {
        name: String,
        /// Click the element this CSS selector matches. Repeatable.
        #[arg(long, value_name = "SELECTOR")]
        click: Vec<String>,
        /// Fill a field: `--type "#title=Buy milk"`. Repeatable.
        #[arg(long = "type", value_name = "SELECTOR=TEXT")]
        type_: Vec<String>,
        /// Press a key in an element: `--press "#title=Enter"`. Repeatable.
        #[arg(long, value_name = "SELECTOR=KEY")]
        press: Vec<String>,
        /// Render at this width (390 for a phone).
        #[arg(long)]
        width: Option<u32>,
        /// Also save a screenshot after the steps and print its path.
        #[arg(long)]
        png: bool,
        /// The steps in the order given, filled in from the flags above by `main`.
        #[arg(skip)]
        steps: Vec<Value>,
    },
    /// Leave a note for the next agent who picks this jelly up.
    Note { name: String, text: String },
    /// Write the full jelly into a folder: view.html, verbs.js, state.json and
    /// assets/, the files `jelly make --from` and `jelly dev` read.
    Pull {
        name: String,
        /// Default: ./<name>
        dir: Option<PathBuf>,
    },
    /// Watch a pulled folder and shape the jelly on every save.
    Dev {
        name: String,
        dir: Option<PathBuf>,
    },
    /// Print the design that applies to this project, or give it its own with
    /// --set FILE. Views in the project use its tokens as CSS variables:
    /// <link rel="stylesheet" href="assets/design.css">. A named design lives in
    /// the jelly home for any project to use: `jelly design NAME --set FILE`
    /// saves one, `jelly design --use NAME` makes this project use it, and a
    /// change to it reaches every project that uses it. `jelly make` from a repo
    /// gives the repo's DESIGN.md to the repo's own project only, and never to a
    /// project that uses a named design.
    Design {
        /// A named design: print it, or save it with --set, or remove it with --rm.
        name: Option<String>,
        /// A DESIGN.md: the project's own (it stops using a named design), or with
        /// NAME the named design's new text.
        #[arg(long, conflicts_with_all = ["rm", "list", "use_"])]
        set: Option<PathBuf>,
        /// Make this project use the named design; "" goes back to its own DESIGN.md.
        #[arg(long = "use", value_name = "NAME", conflicts_with_all = ["name", "rm", "list"])]
        use_: Option<String>,
        /// Remove the named design; refused while a project uses it.
        #[arg(long, requires = "name", conflicts_with = "list")]
        rm: bool,
        /// Every named design and the projects that use it.
        #[arg(long, conflicts_with = "name")]
        list: bool,
    },
    /// Catalogs: git repos (or folders) of templates and designs to install on any
    /// machine. `jelly catalog --add owner/repo` pins a commit and lists what is in
    /// it; `--install ITEM` puts an item in as the daemon's own template or design,
    /// and `jelly make NAME --template ITEM` uses it. ITEM is `[catalog/]kind:name`,
    /// and `template:` can be left out. Nothing a catalog holds runs when it is
    /// installed. Without options, list every catalog and how its items stand.
    Catalog {
        /// A catalog to list, update (NAME@TAG for another tag) or remove.
        name: Option<String>,
        /// Add a catalog: owner/repo (GitHub), a git URL, or a folder, each optionally
        /// with @TAG. A folder is used where it is.
        #[arg(long, value_name = "SOURCE", conflicts_with_all = ["update", "rm", "install", "check"])]
        add: Option<String>,
        /// Move the catalog (or every catalog) to its newest commit. Installed things
        /// stay as they are until `--install` brings in what changed.
        #[arg(long, conflicts_with_all = ["rm", "install", "check"])]
        update: bool,
        /// Remove the catalog; refused while something installed came from it.
        #[arg(long, requires = "name", conflicts_with_all = ["install", "check"])]
        rm: bool,
        /// Install these items. A new template version is saved only when the
        /// catalog's differs; no copy changes until `jelly template T --upgrade`.
        #[arg(long, num_args = 1.., value_name = "ITEM", conflicts_with = "check")]
        install: Vec<String>,
        /// Check a catalog folder before you push it: manifests, kinds, files, verbs.
        #[arg(long, value_name = "DIR")]
        check: Option<PathBuf>,
        /// Install what needs it: a design that is in use and differs, or a kind that
        /// sets up something that runs.
        #[arg(long)]
        yes: bool,
        /// With --rm: remove the catalog although something installed came from it.
        #[arg(long, requires = "rm")]
        force: bool,
    },
    /// Record the person's explicit chat decision on an open ask. Never guess.
    Answer {
        name: String,
        id: String,
        #[arg(long, required_unless_present_any = ["text", "seen"], conflicts_with = "seen")]
        option: Option<String>,
        #[arg(long, conflicts_with = "seen")]
        text: Option<String>,
        #[arg(long)]
        seen: bool,
    },
    /// Take back an ask that no longer applies.
    Unask { name: String, id: String },
    /// Open a jelly full size on the person's screen, when they ask to see it.
    ///
    /// It replaces the jelly they are reading, on every jelly page they have
    /// open, so run it only on their request: a new or changed jelly shows on
    /// their jelly page without it. No name closes the jelly that is open.
    ///
    /// Give an HTML file instead of a name (`jelly show sketch.html`) to make a
    /// jelly from that one file and show it: no verbs, no state, named after
    /// the file. The same file again changes its view in place.
    Show { name: Option<String> },
    /// Keep a jelly's data fresh after your session ends: the daemon runs COMMAND
    /// on a timer and passes what it prints, as JSON, to VERB.
    ///
    /// `jelly feed prs refresh --every 120 -- gh pr list --json number,title`
    ///
    /// The command runs without a shell, from the folder you ran `jelly feed`
    /// in; use `sh -c '...'` for a pipe. A jelly has one feed: a new one
    /// replaces it. `jelly look NAME` says when it last ran and why it failed.
    /// The feed rests while the jelly is archived, follows it through
    /// `jelly move` and `jelly project --move`, and goes with `jelly rm`.
    /// Without a NAME, list feeds.
    Feed {
        name: Option<String>,
        verb: Option<String>,
        /// Seconds between runs (5 or more).
        #[arg(long, default_value_t = 60)]
        every: u64,
        /// Remove NAME's feed.
        #[arg(long, requires = "name", conflicts_with_all = ["verb", "command"])]
        rm: bool,
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Say you are changing a jelly, so the person waits ("rebuilding the header").
    /// `--done` says you are finished.
    Working {
        name: String,
        #[arg(required_unless_present = "done")]
        what: Option<String>,
        #[arg(long, conflicts_with = "what")]
        done: bool,
    },
    /// Move a jelly to another project ("" for none). Its name becomes project:name.
    Move { name: String, to: String },
    /// Projects: the part before the colon in a jelly's name. Without a NAME,
    /// list them with how many jellies each holds. With a NAME, make an empty
    /// one to move jellies into; a project also appears when a jelly is made in
    /// it and goes when its last jelly does, unless it was made here.
    ///
    /// `--move NEW` renames it: every jelly in it becomes `NEW:name`, so use
    /// the new names afterwards. When NEW exists the two merge, unless a name is
    /// taken there. A shared jelly cannot move: `jelly unshare` it first.
    /// Agents in a git repo still make jellies in the project named after the
    /// repo's folder; `--project` says otherwise.
    Project {
        name: Option<String>,
        /// Rename NAME to NEW, or merge it into NEW.
        #[arg(long = "move", value_name = "NEW", requires = "name")]
        to: Option<String>,
        /// Remove NAME. It must hold no jelly, archived ones included.
        #[arg(long, requires = "name", conflicts_with = "to")]
        rm: bool,
    },
    /// Capture a page of the running product, to build a mock from the real
    /// screen. Writes two files into DIR: NAME.png, the whole page as the
    /// person sees it, and NAME.html, the same page as one file with its styles
    /// inline and nothing that runs. Change the HTML and use it as a preview or
    /// an exhibit, or add either to a jelly with `jelly asset`.
    ///
    /// The page is loaded by a fresh browser with no login, on this machine.
    /// Pictures and fonts stay at their addresses, so they show while the
    /// product is running.
    Capture {
        /// The page's address, http or https.
        #[arg(value_name = "ADDRESS")]
        page: String,
        /// The folder to write into; it is made if missing.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// The files' name. Defaults to one made from the address.
        #[arg(long)]
        name: Option<String>,
        /// The window's width, 500 or more.
        #[arg(long, default_value_t = 1280)]
        width: u32,
    },
    /// Add files (images, video, models, data) next to a jelly. A view refers
    /// to them as `assets/<file>`. They stay out of state and undo.
    Asset {
        name: String,
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Remove these assets (by name) instead of adding files.
        #[arg(long)]
        rm: bool,
    },
    /// Share a jelly. Without flags, write a read-only snapshot as one HTML file
    /// you can send anyone: state baked in, assets inlined.
    ///
    /// `--to ana@example.com` shares it live through your relay (`jelly relay`)
    /// and prints a link for Ana. She can use the jelly from any device: click,
    /// answer, comment. You hear her in `jelly hear` and `jelly hear --wait` as
    /// person:ana@example.com. Each person gets their own link; asking again
    /// prints the same one. jelly sends no email: pass the link on yourself.
    /// `--link` prints a view-only link: anyone with it watches the jelly change
    /// live, but cannot change it.
    ///
    /// `--pin` is for a room on a call: it prints a 6-digit PIN and the relay's
    /// join page. Each person opens the page and types the PIN with their email,
    /// and gets their own link, as with `--to`: you hear them as
    /// person:<email>, and `jelly unshare NAME --to <email>` stops them. The PIN
    /// works a few hours (`--hours`) and locks after a few wrong tries.
    /// One PIN covers a meeting: `--pin` on another jelly while it works puts
    /// that jelly in the same room, with no new PIN. People already in see it
    /// under their jelly and open it with one tap; people who type the PIN now
    /// land on it. To start a room for other people, end this one first
    /// (`jelly unshare NAME --pin`).
    ///
    /// While a jelly is shared, the relay holds the live copy: it keeps working
    /// while this machine sleeps, and your changes (do, set, shape, ask,
    /// unask, reply) go there. Undo, move, rm and a new ask round wait until
    /// `jelly unshare`.
    Share {
        name: String,
        /// Where to write the file (default: <temp dir>/jelly-share/<name>.html, so it never lands in a repo).
        #[arg(long, conflicts_with_all = ["link", "to", "pin"])]
        out: Option<PathBuf>,
        /// A view-only live link.
        #[arg(long, conflicts_with_all = ["to", "pin"])]
        link: bool,
        /// A live link for this person, who can use the jelly through it.
        #[arg(long, value_name = "EMAIL", conflicts_with = "pin")]
        to: Option<String>,
        /// A PIN people type with their email to join, for a room on a call.
        #[arg(long)]
        pin: bool,
        /// Hours until the PIN stops letting people join (default 3, at most 24).
        /// With a room open, it lasts at least this long from now. People
        /// already in keep their links.
        #[arg(long, requires = "pin", value_parser = clap::value_parser!(u64).range(1..=24))]
        hours: Option<u64>,
        /// Days until the share stops working (default 1, at most 365). A share
        /// lasts as long as its longest link.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..=365))]
        days: Option<u64>,
    },
    /// Put what people decided in a jelly on a pull request, as one comment:
    /// each answered ask with the option picked and by whom, the asks still
    /// open, the comments with their replies, the view-only share link if the
    /// jelly has one, and the page as text. It is posted through the GitHub
    /// CLI (`gh`), as the person `gh` is logged in as.
    ///
    /// Running it again replaces that comment instead of adding a second one.
    /// The comment has no screenshot: `gh` cannot upload an image.
    Pr {
        name: String,
        /// The pull request: a number, a URL or a branch. Default: the current branch's.
        #[arg(value_name = "PR")]
        pull: Option<String>,
        /// Print the comment and where it would go, and post nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Stop sharing a jelly. `--to ana@example.com` stops only Ana's links
    /// (from `--to` or from joining with the PIN), and her open pages close;
    /// `--link` stops the view-only link; `--pin` ends the PIN of the jelly's
    /// room for every jelly in it, so nobody new joins or moves between them,
    /// and everyone in keeps their links. With none, every link stops and the
    /// jelly's final state stays here.
    Unshare {
        name: String,
        #[arg(long, value_name = "EMAIL", conflicts_with_all = ["link", "pin"])]
        to: Option<String>,
        #[arg(long, conflicts_with = "pin")]
        link: bool,
        #[arg(long)]
        pin: bool,
    },
    /// Trust one address besides this machine's own, so another machine or a
    /// phone can use this daemon: `jelly trust https://mini.example.ts.net`.
    /// Run it on the daemon's machine. The daemon still listens on 127.0.0.1
    /// only and has no login: serve the address with a proxy on that machine,
    /// such as `tailscale serve --bg 7878`, and whoever the proxy lets in can
    /// use every jelly. On the other machines, run `jelly use` with the address.
    /// Without an address, prints the trusted one; "" trusts none.
    Trust {
        /// The address the proxy serves, with no path. (Not named `url`: that would collide with the global --url.)
        address: Option<String>,
    },
    /// Use the daemon on another machine from this one, for every shell and
    /// agent here: `jelly use https://mini.example.ts.net`. Saved in
    /// $JELLY_HOME/use.json; --url and JELLY_URL still win. While an address
    /// is saved, jelly never starts a daemon on this machine: when that one
    /// does not answer, commands fail and say so. Refuses an address where no
    /// jelly daemon answers. Without an address, prints the one in use and
    /// where it came from; "" goes back to the daemon on this machine.
    Use {
        /// The daemon's address, with no path, as `jelly trust` named it on that machine.
        address: Option<String>,
    },
    /// Use the relay you deployed (relay/ in the jelly repo) for share links.
    /// Saves the URL with a new publish secret in $JELLY_HOME/relay.json and
    /// prints the command that gives the relay the same secret.
    Relay {
        /// The relay's URL, e.g. https://jelly-relay.you.workers.dev. Without it, prints the current one.
        /// (Not named `url`: that would collide with the global --url.)
        address: Option<String>,
    },
    /// Take a share down on your relay, by its link or share id, when a shared
    /// page was reported. Unlike `jelly unshare` it needs no jelly here: it
    /// works on any share on the relay in $JELLY_HOME/relay.json, with that
    /// file's publish secret. Every link to the share stops at once, open
    /// pages close, and the relay deletes its copy. Nothing brings it back.
    Takedown {
        /// A link (https://<relay>/j/<44 characters>) or a share id (its first 22 characters after /j/).
        link: String,
    },
    /// What the person did in this project's jellies since you last listened.
    /// With --hook, starts silently and prints nothing when there is nothing new,
    /// so it can run at the start of every agent turn. Many calls of one verb
    /// by one person on one jelly print as one line: `pos ×212, last {...}`.
    ///
    /// `--wait` blocks instead, until the person presses Send in NAME (or in any
    /// jelly): they worked through it and hand the turn back. Then run `jelly
    /// hear` for what they did. `--every` returns on the first change by anyone
    /// but you. Exit 2 on --timeout. Run it in the background and it wakes you.
    ///
    /// `--wake` is for an agent that cannot keep a command running after its turn
    /// (Codex): it returns at once, and when the person presses Send in NAME (or
    /// in any jelly of this project) the daemon queues a message to your session,
    /// which starts your next turn.
    ///
    /// Who is listening: --as / JELLY_AS, then --session-id / JELLY_SESSION_ID,
    /// Claude's session, then the invoking parent process.
    Hear {
        /// With --wait or --wake: the jelly to listen to; leave out for any jelly.
        name: Option<String>,
        #[arg(long, conflicts_with_all = ["hook", "mine"])]
        wait: bool,
        #[arg(long, conflicts_with_all = ["wait", "hook", "mine"])]
        wake: bool,
        /// With --wait: start after this change (seq:N), replaying what was recorded since. Without it, start now.
        #[arg(long, requires = "wait")]
        since: Option<SequenceToken>,
        /// With --wait: give up after this many seconds (exit 2).
        #[arg(long, requires = "wait")]
        timeout: Option<u64>,
        /// With --wait: return on any change, not only when the person presses Send.
        #[arg(long, requires = "wait")]
        every: bool,
        #[arg(long)]
        hook: bool,
        /// Only your jellies: ones made or last shaped under your --as / JELLY_AS name.
        #[arg(long)]
        mine: bool,
        /// Stable conversation ID, shared by commands, hooks and resumed sessions.
        #[arg(long, env = "JELLY_SESSION_ID")]
        session_id: Option<String>,
    },
    /// Answer on a comment's thread. The person sees it on the pin.
    Reply {
        name: String,
        id: String,
        /// Leave out with --resolve to close the thread without a word.
        #[arg(required_unless_present = "resolve")]
        text: Option<String>,
        /// Close the thread: you dealt with it.
        #[arg(long)]
        resolve: bool,
        /// Change your last reply on this thread to TEXT instead of adding one.
        /// The person sees the new text, marked edited.
        #[arg(long, requires = "text")]
        edit: bool,
    },
    /// Take back your last reply on a comment's thread. The person no longer sees it.
    Unreply { name: String, id: String },
}


#[derive(Clone, Debug)]
pub struct SequenceToken(pub u64);

impl std::str::FromStr for SequenceToken {
    type Err = String;

    fn from_str(token: &str) -> Result<Self, Self::Err> {
        token.strip_prefix("seq:")
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .map(Self)
            .ok_or_else(|| "use seq:N from a mutation's output (N is an unsigned 64-bit sequence)".into())
    }
}
