//! `HUB_DESKTOP_RELEASES_ORIGIN` (the fake of GitHub's releases of the demo machine, `ui/e2e/demo.ts`) moves the
//! update badge of a debug build to the fake, and a release build ignores it: the program itself, started with the
//! variable, names the origin to the page (`releases` of `GET /api/hub/updates`) and allows it in the `connect-src`
//! of its page. Only a release profile proves the release half: `cargo test --profile release-test`, a step of the
//! CI beside `window_program`.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use appkit_scratch::Scratch;
use appkit_testkit::wire::{request, send};

mod common;

const PROGRAM: &str = env!("CARGO_BIN_EXE_hub-desktop");
/// The fake the variable names; nothing listens there, the hub never asks it.
const FAKE: &str = "http://127.0.0.1:4711";
const GITHUB: &str = "https://api.github.com";

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn command(config: &Path, port: u16, web_port: u16) -> Command {
    let mut cmd = Command::new(PROGRAM);
    cmd.env("HUB_DESKTOP_CONFIG_DIR", config)
        .env("HUB_DESKTOP_PORT", port.to_string())
        .env("HUB_DESKTOP_WEB_PORT", web_port.to_string())
        .env("HUB_DESKTOP_NO_LAUNCH", "1")
        .env("NVIM_MACHINE_ROLE", "workstation")
        .env("HUB_DESKTOP_RELEASES_ORIGIN", FAKE)
        .stdin(Stdio::null());
    cmd
}

/// The hub in the foreground (`serve`: a release build started without an argument would go to the background).
fn serve(config: &Path, port: u16, web_port: u16) -> Running {
    let out = std::fs::File::create(config.join("serve-out.txt")).unwrap();
    let child = command(config, port, web_port)
        .arg("serve")
        .stdout(Stdio::from(out))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let running = Running(child);
    // `serve` prints no link; the record of the hub is written once it answers.
    let end = Instant::now() + Duration::from_secs(20);
    while !config.join("hub.json").is_file() {
        assert!(Instant::now() < end, "the hub did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    running
}

#[test]
fn a_debug_build_names_the_fake_to_its_page_and_a_release_build_github() {
    let scratch = Scratch::new("hub-releases-origin");
    let config = scratch.path();
    let port = common::free_port();
    let web_port = common::free_port();
    let _hub = serve(config, port, web_port);
    let want = if cfg!(debug_assertions) { FAKE } else { GITHUB };

    let link = command(config, port, web_port)
        .arg("link")
        .output()
        .unwrap();
    let link = String::from_utf8_lossy(&link.stdout).into_owned();
    let code = link
        .trim()
        .split_once("#pair=")
        .expect("a pairing link")
        .1
        .to_owned();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let host = format!("127.0.0.1:{port}");
        let origin = format!("http://{host}");

        // The page: its connect-src allows the one origin the page asks, and not the other.
        let page = send(addr, request("GET", "/", &[("Host", host.as_str())], b"")).await;
        assert_eq!(page.status, 200, "{page:?}");
        let csp = page
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-security-policy"))
            .map(|(_, v)| v.clone())
            .expect("a content security policy");
        let connect = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("connect-src"))
            .expect("a connect-src")
            .to_owned();
        let allowed: Vec<&str> = connect.split_whitespace().skip(1).collect();
        assert!(allowed.contains(&want), "{connect}");
        let other = if want == FAKE { GITHUB } else { FAKE };
        assert!(!allowed.contains(&other), "{connect}");

        // The list of updates names the same origin to the paired page.
        let body = format!(r#"{{"code":"{code}"}}"#);
        let length = body.len().to_string();
        let exchange = send(
            addr,
            request(
                "POST",
                "/auth/exchange",
                &[
                    ("Host", host.as_str()),
                    ("Origin", origin.as_str()),
                    ("Content-Type", "application/json"),
                    ("Content-Length", length.as_str()),
                ],
                body.as_bytes(),
            ),
        )
        .await;
        assert_eq!(exchange.status, 200, "{exchange:?}");
        let token = exchange.json()["token"]
            .as_str()
            .expect("a token")
            .to_owned();
        let auth = format!("Bearer {token}");
        let updates = send(
            addr,
            request(
                "GET",
                "/api/hub/updates",
                &[("Host", host.as_str()), ("Authorization", auth.as_str())],
                b"",
            ),
        )
        .await;
        assert_eq!(updates.status, 200, "{updates:?}");
        assert_eq!(updates.json()["releases"], want, "{updates:?}");
    });
}
