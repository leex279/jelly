// Each test binary uses a different subset of these helpers.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long a daemon may take to print its banner on a cold, loaded machine.
const START: Duration = Duration::from_secs(10);

/// `program` run as from a plain shell: nothing an agent session sets about who
/// is asking, from which project, or which daemon it uses reaches it or the
/// jelly it runs. `cargo test` inside such a session would otherwise answer as
/// that agent, or reach the person's own daemon. Its home is an empty folder of
/// this test binary's, never the person's `~/.jelly`, whose `use.json` would
/// send it to their daemon; a test's own `JELLY_HOME` or `--home` still wins.
pub fn plain(program: impl AsRef<std::ffi::OsStr>) -> Command {
    static HOME: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let home = HOME.get_or_init(|| tempfile::Builder::new().prefix("jelly-test-home").tempdir().unwrap().keep());
    let mut command = Command::new(program);
    for name in ["JELLY_URL", "JELLY_AS", "JELLY_PROJECT", "JELLY_SESSION_ID", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"] {
        command.env_remove(name);
    }
    command.env("JELLY_HOME", home);
    command
}

/// The jelly under test, run as from a plain shell.
pub fn jelly() -> Command {
    plain(env!("CARGO_BIN_EXE_jelly"))
}

/// `jelly serve` on a port it picks itself, with `home` as its home.
pub fn serve(home: &Path) -> Command {
    let mut command = jelly();
    command.args(["serve", "--port", "0", "--home"]).arg(home);
    command
}

/// A running daemon, killed when the test ends, whether it passed or panicked.
pub struct Daemon {
    pub child: Child,
    pub url: String,
    home: Option<tempfile::TempDir>,
}

impl Daemon {
    /// A daemon with a throwaway home of its own.
    pub fn start() -> Self {
        let home = tempfile::tempdir().unwrap();
        let mut daemon = Self::start_in(home.path());
        daemon.home = Some(home);
        daemon
    }

    /// A daemon on a home the test keeps, to put files beside it or start there again.
    pub fn start_in(home: &Path) -> Self {
        Self::spawn(&mut serve(home))
    }

    /// Any other `serve`: one with its own environment, or `serve --temp`.
    pub fn spawn(serve: &mut Command) -> Self {
        let mut child = spawn(serve.stdout(Stdio::null()).stderr(Stdio::piped()));
        let url = served_url(&mut child);
        Self { child, url, home: None }
    }

    /// The home of a daemon from `start`.
    pub fn home(&self) -> &Path {
        self.home.as_ref().expect("only a daemon from `start` owns its home").path()
    }

    /// `jelly --url <this daemon>`.
    pub fn jelly(&self) -> Command {
        let mut command = jelly();
        command.args(["--url", &self.url]);
        command
    }

    /// Posts `body` to `path` and returns the daemon's answer.
    pub fn post(&self, path: &str, body: serde_json::Value) -> serde_json::Value {
        ureq::post(&format!("{}{path}", self.url)).send_json(body).unwrap().into_json().unwrap()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// On macOS `std::io::pipe` and `Command::spawn` create pipes without atomic close-on-exec.
// A child spawned by a parallel test in that gap inherits the pipe: a "closed" stdout then
// has a live reader, and a piped stdout never reaches EOF. Create and spawn under one lock.
static SPAWN: Mutex<()> = Mutex::new(());

/// A stdout or stderr whose reader is gone, so every write to it fails.
pub fn closed_pipe() -> Stdio {
    let _spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

/// `Command::spawn`, never while a `closed_pipe` is being made. `Daemon` spawns
/// through it; a bare `spawn` or `output` elsewhere in the test binary does not wait.
pub fn spawn(command: &mut Command) -> Child {
    let _spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
    command.spawn().unwrap()
}

/// Waits for the `jelly on <url>` line `serve` prints once it is listening, then
/// closes the daemon's stderr pipe, so later writes to it fail.
pub fn served_url(child: &mut Child) -> String {
    let stderr = child.stderr.take().unwrap();
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        let mut stderr = BufReader::new(stderr);
        let mut line = String::new();
        let _ = stderr.read_line(&mut line);
        if !line.starts_with("jelly on ") {
            let _ = stderr.read_to_string(&mut line);
        }
        drop(stderr);
        let _ = sent.send(line);
    });
    let Ok(line) = received.recv_timeout(START) else {
        let _ = child.kill();
        panic!("daemon did not start");
    };
    match line.trim().strip_prefix("jelly on ") {
        Some(url) => url.to_string(),
        None => panic!("daemon exited ({}): {line}", child.wait().unwrap()),
    }
}

/// `served_url` for a daemon whose stderr is the file at `path`.
pub fn served_url_in(child: &mut Child, path: &Path) -> String {
    let deadline = Instant::now() + START;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let complete = &text[..text.rfind('\n').map_or(0, |end| end + 1)];
        if let Some(url) = complete.lines().find_map(|line| line.strip_prefix("jelly on ")) {
            return url.to_string();
        }
        if let Some(status) = child.try_wait().unwrap() {
            panic!("daemon exited ({status}): {text}");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("daemon did not start");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// A port nothing listens on, held so that no `bind` to port 0 and no outgoing connection
/// is handed it: it is the local end of an open loopback connection, so connecting to it is
/// refused at once. (A bound socket that never listens would not do: macOS drops
/// connections to it instead of refusing them.) Keep the streams alive while the port is used.
pub fn refused_port() -> ([TcpStream; 2], u16) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    let port = client.local_addr().unwrap().port();
    ([client, server], port)
}

/// A free port for a daemon that has to be started on a port chosen beforehand, such as
/// one `jelly` starts on its own. It lies below every ephemeral range (Linux starts at
/// 32768, macOS at 49152), so no `bind` to port 0 and no outgoing connection is handed
/// it after the probe releases it. Each process starts at a different point, so parallel
/// test processes do not try the same ports.
pub fn unassigned_port() -> u16 {
    unassigned_listener().local_addr().unwrap().port()
}

/// The probe behind `unassigned_port`, kept open for a test that needs the port taken.
pub fn unassigned_listener() -> TcpListener {
    const FIRST: u16 = 20_000;
    const COUNT: u16 = 12_000;
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let start = (std::process::id().wrapping_mul(97) % u32::from(COUNT)) as u16;
    loop {
        let port = FIRST + (start + NEXT.fetch_add(1, Ordering::Relaxed) % COUNT) % COUNT;
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            return listener;
        }
    }
}

/// A stand-in for the npm registry, for `JELLY_UPDATE_URL`: every request is
/// answered with `version` as the latest release.
pub fn registry(version: &str) -> String {
    use std::io::Write;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/jellyware/latest", listener.local_addr().unwrap());
    let body = format!("{{\"version\":\"{version}\"}}");
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    url
}
