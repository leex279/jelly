# Extension services

A package can declare a local worker and its jobs with `service.runtime`,
`service.entry` and `service.jobs` in the extension manifest. The permissions
`jobs.run` and `jellies.read` allow declared jobs and a snapshot of the named
jelly's state, respectively. All worker installations are explicit host CLI
operations. Installing an extension package alone does not run its code.

Services require Linux with systemd's system manager, sudo authorization, and
`/usr/bin/python3` or `/usr/bin/node`. Run the host service command as the same
ordinary user that runs the daemon. It installs root-owned systemd units and
read-only package files outside the user's home. An install after an extension
version change replaces its deployed code. Disabled extensions cannot be called.
Removal stops the service and leaves job history and private service data available.

The service runs with systemd DynamicUser isolation, no access to the person's
home, private temporary storage and device access, strict filesystem protection,
limits on memory and processes, and only Unix socket address families. systemd
owns the listening socket under `/run`, with mode `0600` and ownership granted
to the requesting daemon user. The worker receives the already-open descriptor
through systemd socket activation. Service data lives in the service's dedicated
StateDirectory, available as `JELLY_EXTENSION_DATA`.

## Worker protocol

The worker adopts systemd's listening descriptor 3 (Python `socket.socket(fileno=3)`
or Node `server.listen({fd: 3})`). `JELLY_EXTENSION_SOCKET` identifies the socket.
The worker must use `JELLY_EXTENSION_DATA` for persistent data.
Each connection gets one newline-delimited UTF-8 JSON request and responds with
one or more newline-delimited JSON messages, all limited to 1 MiB each. A health
request is `{"type":"health"}`. The response is `{"type":"health","ok":true}`.
A run request has fields `type: "run"`, `id`, `job`, `jelly`, `by`, and `state`
(the last is null unless the extension has `jellies.read`). The job emits
`{"type":"progress","progress":42,"message":"Working"}`, followed by
`{"type":"result","result":...}` or `{"type":"error","error":"message"}`.
The worker closes the connection after a terminal response. A Python example
helper is in `scripts/extension_worker.py`. Copy it into your package and
register functions with `serve({"some-job": handler})`. The handler receives
`request` and `job` and can call `job.progress()` and `job.cancelled()`.

## Job API

`GET /api/extensions/<name>/health` checks the worker (five-second deadline).
`POST /api/extensions/<name>/jobs` with `{"job":"some-job","jelly":"project:name","by":"agent"}`
starts a declared job. `GET /api/extensions/<name>/jobs` lists its durable records.
`GET /api/extensions/<name>/jobs/<id>` reads an individual record and `DELETE`
requests cancellation. A run's status is `queued`, `running`, `succeeded`,
`failed` or `cancelled`. A job's output is separate from the jelly's state; callers
may submit it through the ordinary jelly verbs to change state with attribution
and undo.

The daemon admits a maximum of four simultaneous jobs and one per extension;
when busy it returns a conflict. Each run has a ten-minute deadline. Cancellation,
expiration and disabling the extension close the worker connection. Workers must
check cancellation during long computations and avoid irreversible side effects
when cancelled. Jobs interrupted by a daemon restart are marked failed on the next
read. A failed or cancelled run can be retried by starting another job; the daemon
never replays a run automatically because the earlier worker might already have
performed external side effects. Durable records are in
`$JELLY_HOME/extension-jobs/<name>/`.
