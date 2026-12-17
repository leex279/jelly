# Authoring extensions

Extensions let a local jelly installation discover packages of recipes,
templates, designs, custom pages, actions, panels, agent skills and optional
local services. Start with `jelly extension init NAME`, or browse the
[hello-jelly example](../examples/hello-jelly/). Each package has a
`jelly-item.json` at its root. The [manifest schema](extension.schema.json)
can help editors validate the JSON. `jelly extension check DIR` also checks
files, duplicate identifiers, action references and verb scripts.

## Package layout

```text
jelly-item.json
ui/dashboard.html
recipes/example/RECIPE.md
recipes/example/view.html
recipes/example/verbs.js
recipes/example/state.json
templates/example/view.html
templates/example/verbs.js
templates/example/state.json
designs/example/DESIGN.md
skills/example/SKILL.md
service/worker.py
```

A minimal manifest is:

```json
{
  "schemaVersion": 1,
  "kind": "extension",
  "name": "my-extension",
  "title": "My Extension",
  "version": "1.0.0",
  "extensionApi": 1,
  "permissions": [],
  "contributes": {
    "pages": [{"id": "dashboard", "title": "Dashboard", "entry": "ui/dashboard.html"}],
    "sidebar": [{"title": "Dashboard", "page": "dashboard"}]
  }
}
```

Use lower-case identifiers with digits, hyphens and underscores. Versions use
semantic versioning. Files and folders must have portable relative names;
symlinks and path traversal are refused. Bump the version whenever package
bytes change. Existing pinned versions cannot be overwritten.

`contributes.recipes`, `templates` and `designs` list folder names under their
respective package folders. Recipe folders require a `RECIPE.md`, `view.html`
and `verbs.js`. Templates follow the ordinary template format. Designs hold
`DESIGN.md`. Recipe and design names must not collide with built-in names or
unrelated installed content. Templates become ordinary template versions with
an `extension:NAME` author marker. Designs are imported as household designs.
Updates and rollbacks respect ownership and refuse unrelated modifications.

Template versions and imported designs remain available after disabling or
removing the extension so existing jelly and project references remain valid.
Recipes, pages, panel contributions and service access follow the active enabled
package. An extension removal erases its pinned package copies. A durable ownership record tracks the bytes of imported designs. Reinstalling the same extension can update its designs, while edited or unrelated designs are protected.

## UI contributions

Pages declare `id`, `title` and an `entry` HTML file under `ui/`. A sidebar link
references a declared page. Actions declare `id`, `title`, `location` and one
of `page` (a declared page ID) or `job` (a declared service job ID). Supported
locations are `jelly.toolbar`, `jelly.context` and `project.context`. Panels
use `id`, `title`, `entry` and `slot` (`jelly.panel` or a named subslot). Actions
and panels can specify `when: {"kind": "template-name"}` to match the current
jelly kind. All IDs are scoped to their extension.

HTML should be self-contained. It runs in a sandboxed frame with the host's
extension SDK injected; the frame uses that SDK to reach jelly operations.
The host checks declared permissions. Use `jellies.read`, `jellies.invoke`,
`jellies.create`, `extension.storage`, `jobs.run`, `media.read`, and `media.upload`
only for operations the package needs. UI permissions describe host bridge
capabilities. Workers use systemd DynamicUser isolation. The SDK has [TypeScript declarations](../assets/extension-sdk.d.ts). Use the ready promise before reading context. The injected bridge scopes panel calls to their jelly and project calls to their project. A sidebar page can read across the household if granted access.

Set the optional `category` field to group extension recipes in Studio.
Declare `"requires": ["media"]` to show the companion status in the
extension details and `jelly extension doctor`. The probe checks the
selected Jelly origin at `/files/status`. Use the LAN URL for this check
when nginx fronts the companion and daemon on separate loopback ports.
Other capabilities stay usable while media uploads are unavailable.

A package with both `media.upload` and `jellies.invoke` can set
`contributes.attachment` to an object such as
`{"kind":"lecture","verb":"attach","extensions":["mp4","webm"]}`.
After a browser upload, the media companion calls the declared verb on a
matching jelly with `{src,title}`. Each kind can have one enabled handler.
The SDK media operations use Jelly's own per-jelly assets.

Skills have `id` and `path` pointing to `skills/NAME/SKILL.md`. Skill export is
an explicit operation on each workstation. Preview with `jelly extension sync-skills --dry-run`,
then apply with `jelly extension sync-skills --yes`. Existing locally edited
skills are protected.

See [Extension services](extension-services.md) for workers, job requests,
progress, results, cancellation and service installation.

## Development and distribution

```sh
jelly extension check ./my-extension
jelly extension dev ./my-extension
jelly extension install ./my-extension --yes
jelly extension list
jelly extension info my-extension
jelly extension disable my-extension
jelly extension enable my-extension
jelly extension rollback my-extension 1.0.0
jelly extension remove my-extension
```

The development server uses an isolated home. The install copies a validated
version into `$JELLY_HOME/extensions/NAME/versions/VERSION/` and updates
`$JELLY_HOME/extensions/registry.json`. `--yes` explicitly authorizes installed
extension code. Installation and service management are host CLI operations.

A catalog can contain `extensions/my-extension/jelly-item.json` alongside
ordinary template and design items. Validate the catalog before publishing,
add it in the local CLI, then install from the pinned catalog:

```sh
jelly catalog --check ./catalog
jelly catalog --add ./catalog
jelly catalog --install extension:my-extension --yes
```

Update the catalog with `jelly catalog NAME --update`, then install the newer
extension version with the same install command. For ambiguous names, qualify
the spec with the catalog name, for example `NAME/extension:my-extension`.
