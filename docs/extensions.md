# Household extensions

Install a package once on the computer running Jelly. Everyone who connects to
that daemon sees its contributions. Each person chooses when to synchronize
agent skills on their own computer.

## Try it locally

Run these commands from an empty working directory with the new Jelly binary.

```sh
jelly extension init hello-jelly
jelly extension check ./hello-jelly
jelly extension dev ./hello-jelly
```

Open the printed address. The isolated daemon has its own home and port.
Open **Hello Jelly** in the sidebar, then **Template Studio → Recipes** and
select **Extension: hello-jelly**. Make a jelly and expand its panel. The
example worker needs a separate Linux installation as described below.

## Install on the host

Run the CLI as the daemon's ordinary account. Set `JELLY_HOME` to the exact
directory the service uses and `JELLY_URL` to its loopback origin. Check
`/api/version` before proceeding. The install, version and service commands
always work on the local filesystem. Setting a remote URL does not deploy code.

Review the package source, requested permissions, skills and worker first.
Use one of these installation paths.

```sh
jelly extension check ./hello-jelly
jelly extension install ./hello-jelly --yes
```

For a catalog checkout, use the package's declared name.

```sh
jelly catalog --check ./catalog
jelly catalog --add ./catalog
jelly catalog --install extension:hello-jelly --yes
```

For packages that declare a service, install the worker separately on a Linux
host with systemd. The installer uses sudo for system configuration. Confirm
that your container supports systemd isolation and that the required runtime
is installed. The service uses a private Unix socket. It needs no public port.

```sh
jelly extension service install hello-jelly
jelly extension doctor
jelly extension service logs hello-jelly
```

Keep the existing reverse proxy for Jelly. If it only forwards selected
routes, include `/extensions/`, `/extensions.js` and `/api/extensions` with
its subpaths. Preserve the existing WebSocket route. Keep the instance on a
trusted household network. Anyone who can reach it can use household controls.

## Manage and update

Open **Extensions** in the sidebar. Enable or disable a trusted package for
everyone. Open **Details & settings** to check service health, save supported
settings, start a declared job for a jelly or inspect and cancel runs. Refresh
other open tabs after package changes. CLI inspection and jobs also work from
computers pointing at the server.

```sh
jelly extension list
jelly extension info hello-jelly
jelly extension run hello-jelly example-job --jelly demo:one
jelly extension jobs hello-jelly JOB_ID --wait
```

Install an updated version using the original installation method. Changed
bytes require a new version. To go back, run
`jelly extension rollback hello-jelly 1.0.0` on the host. Repeat
`jelly extension service install hello-jelly` after a version change before
using jobs. Disabling blocks new extension calls. It keeps existing jellies,
their histories, imported template versions and household designs usable.

For removal, first run `jelly extension service remove hello-jelly` if a
worker was installed. Then run `jelly extension remove hello-jelly`.
Settings, job history and existing jellies remain. Include the Jelly home,
the worker's StateDirectory and any separate media volume in backups.

## Connect Claude and Codex

On each workstation, check `jelly use` and preview the changes. Read the
skills in the trusted package. Apply once and repeat explicitly for updates.

```sh
jelly extension sync-skills --dry-run
jelly extension sync-skills --yes
```

Sync targets existing `~/.claude` and `~/.codex` directories, installs
versioned skills under `skills/jelly-EXTENSION-SKILL/`, protects edits and
removes unchanged managed files after disable or removal. Receipts under
`$JELLY_HOME/extension-skills.json` identify the source server. Restart the
agent session to pick up changes.

## Moving Video Review out of core

Existing reviews contain their own view, state and verbs. They stay readable.
The recipe for new reviews, dashboard, player panel, feedback worker and
`jelly-video-review upload` command now live in the separate
[Video Review package](https://github.com/leex279/jelly-video-review).
Install it before switching your render automation. Replace the former
`jelly-media review` command with `jelly-video-review upload`, keeping the
same project and jelly name. Update the [media companion](../media/README.md)
including its upload HTML for browser attachments. Keep the existing mount,
nginx media routes and cleanup timer.

## Trust and development

Installation runs through a trusted CLI. A web request cannot install
packages, change the executable, edit units or supply a shell command.
Custom pages and panels use sandboxed frames and a scoped SDK. Recipes
and templates create ordinary Jelly views with the same trust as other views.
Skills can instruct agents and a worker receives the declared job input.
Only install code you trust. Permissions describe the bridge capabilities
and do not add user accounts or authentication.

See [authoring](extension-authoring.md), [manifest schema](extension.schema.json),
[SDK types](../assets/extension-sdk.d.ts) and [services](extension-services.md).
