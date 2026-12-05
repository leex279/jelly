#![cfg(unix)]

mod common;
use common::Daemon;


/// The status the daemon gives a request that a proxy passed on with these headers.
fn status(url: &str, headers: &[(&str, &str)]) -> u16 {
    let request = headers.iter().fold(ureq::get(&format!("{url}/api/version")), |r, (name, value)| r.set(name, value));
    match request.call() {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r.status(),
        Err(e) => panic!("{e}"),
    }
}

/// `jelly trust` lets requests for one named address in, at once and with no
/// restart, and nothing else: not another host, not another site's page on that
/// address, and not the address itself once it is removed.
#[test]
fn the_daemon_answers_at_the_trusted_address_and_no_other() {
    let d = Daemon::start();
    let trust = |address: &str| {
        let out = d.jelly().args(["trust", address]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let mini = ("Host", "mini.example.ts.net");

    assert_eq!(status(&d.url, &[mini]), 403);

    assert!(trust("https://mini.example.ts.net/").contains("jelly trusts https://mini.example.ts.net\n"));
    assert_eq!(status(&d.url, &[mini]), 200);
    assert_eq!(status(&d.url, &[mini, ("Origin", "https://mini.example.ts.net")]), 200);
    assert_eq!(status(&d.url, &[mini, ("Origin", "https://evil.example")]), 403);
    assert_eq!(status(&d.url, &[mini, ("Sec-Fetch-Site", "cross-site")]), 403);
    assert_eq!(status(&d.url, &[("Host", "evil.example")]), 403);
    // This machine's own address still works, and a page at the trusted address
    // cannot use it to pass as local.
    assert_eq!(status(&d.url, &[]), 200);
    assert_eq!(status(&d.url, &[("Origin", "https://mini.example.ts.net")]), 403);

    assert!(trust("").contains("this machine only"));
    assert_eq!(status(&d.url, &[mini]), 403);
}
