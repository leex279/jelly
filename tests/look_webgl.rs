#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::json;

/// `jelly look` renders in headless Chrome. A 3D view must get a WebGL context
/// there, or the agent cannot check what it made.
#[test]
fn look_renders_webgl_views() {
    let daemon = Daemon::start();
    let url = daemon.url.clone();
    let view = r#"<p id="gl"></p><script>
        const gl = document.createElement("canvas").getContext("webgl");
        document.getElementById("gl").textContent = gl ? "webgl yes" : "webgl no";
    </script>"#;
    ureq::post(&format!("{url}/api/jellies"))
        .send_json(json!({"name": "t:gl", "view": view, "verbs": "const verbs = {};", "state": {}, "by": "test"}))
        .unwrap();
    let out = common::jelly().args(["--url", &url, "look", "t:gl", "--text"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(r#"text "webgl yes" #gl"#), "{text}{}", String::from_utf8_lossy(&out.stderr));
}
