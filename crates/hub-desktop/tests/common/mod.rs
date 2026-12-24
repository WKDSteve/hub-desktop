//! What the tests of the hub share: a machine in a folder, fake servers on loopback ports, and the fake
//! program that stands in for the apps the hub starts.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use appkit_core::registry::{self, HubRecord};
use appkit_scratch::Scratch;
use hub_desktop::catalog;
use hub_desktop::config::Env;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The fake program of `crates/fake-app`. Cargo builds the binaries of a package for its own tests only,
/// so the first test that needs it builds it (once, in the target folder that is in use): the tests then
/// do not depend on how they were started.
pub fn fake_app_exe() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let exe = std::env::current_exe().unwrap();
    let profile_dir = profile_dir_of(&exe);
    let file = profile_dir.join(format!("fake-app{}", std::env::consts::EXE_SUFFIX));
    BUILT.call_once(|| {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut build = std::process::Command::new(cargo);
        build.args(["build", "--locked", "--quiet", "-p", "fake-app"]);
        build.current_dir(env!("CARGO_MANIFEST_DIR"));
        // The same folder and profile as the tests that run, by the folder's name (`debug` is the
        // folder of the profile `dev`, the default).
        if let Some(name) = profile_dir.file_name().filter(|n| *n != "debug") {
            build.arg("--profile").arg(name);
        }
        let status = build.status().expect("cargo runs");
        assert!(status.success(), "cargo build -p fake-app failed");
    });
    assert!(file.is_file(), "{} is missing", file.display());
    file
}

/// The profile folder (`target/debug`, `target/release-test`, ...) a test program runs from, where `cargo build -p
/// fake-app` puts the fake program. Cargo has put test programs in `target/debug/deps/<test>.exe` and, newer,
/// in `target/debug/build/<package>/<hash>/<test>.exe` (cargo 1.100 on the hosted runner, run 46313356108):
/// the folder above the nearest `deps` or `build` is the answer in both, never a fixed number of levels, and
/// never a list of profile names (any profile of Cargo.toml, with or without a target triple, works).
pub fn profile_dir_of(exe: &Path) -> PathBuf {
    exe.ancestors()
        .skip(1)
        .find(|dir| dir.file_name().is_some_and(|n| n == "deps" || n == "build"))
        .and_then(Path::parent)
        .unwrap_or_else(|| panic!("{} is in no folder of a profile", exe.display()))
        .to_path_buf()
}

/// The lines the fake program wrote (one JSON document per start), if it ever ran. A line that is
/// still being written is not a start yet: the next look sees it whole.
pub fn starts_of(program: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(program.with_file_name("fake-app.log"))
        .map(|text| {
            text.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// A machine in a folder.
pub struct Machine {
    pub dir: Scratch,
}

impl Machine {
    pub fn new(name: &str) -> Self {
        Self {
            dir: Scratch::new(name),
        }
    }

    pub fn path(&self, below: &str) -> PathBuf {
        self.dir.path().join(below)
    }

    pub fn touch(&self, below: &str) -> PathBuf {
        let file = self.path(below);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"a program").unwrap();
        file
    }

    pub fn env(&self, extra: &[(&str, String)]) -> Env {
        let mut pairs: Vec<(String, String)> = vec![
            (
                "LOCALAPPDATA".into(),
                self.path("Local").display().to_string(),
            ),
            (
                "PROGRAMFILES".into(),
                self.path("Program Files").display().to_string(),
            ),
            (
                "USERPROFILE".into(),
                self.path("Home").display().to_string(),
            ),
            ("APPDATA".into(), self.path("Roaming").display().to_string()),
            (
                "TASKS_DESKTOP_CONFIG_DIR".into(),
                self.path("cfg-tasks").display().to_string(),
            ),
            (
                "RULES_DESKTOP_CONFIG_DIR".into(),
                self.path("cfg-rules").display().to_string(),
            ),
            (
                "TESTING_DESKTOP_CONFIG_DIR".into(),
                self.path("cfg-testing").display().to_string(),
            ),
            (
                "PULT_CONFIG_DIR".into(),
                self.path("cfg-pult").display().to_string(),
            ),
            // Never the port of a real ai-desktop on the machine that runs the test.
            ("AI_DESKTOP_PORT".into(), free_port().to_string()),
        ];
        for (k, v) in extra {
            pairs.retain(|(name, _)| name != k);
            pairs.push(((*k).to_owned(), v.clone()));
        }
        Env::from_pairs(pairs)
    }

    /// The program of tasks: the fake program, so that a start of it leaves a line in its log.
    pub fn tasks_program(&self) -> PathBuf {
        self.program(&format!(
            "Local/tasks-desktop/bin/{}",
            catalog::TASKS.program_file()
        ))
    }

    /// The fake program at `below`.
    pub fn program(&self, below: &str) -> PathBuf {
        let file = self.path(below);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::copy(fake_app_exe(), &file).unwrap();
        file
    }
}

/// A port nobody listens on right now. The one place that hands out ports: all modules of `it` run in one
/// process, and a second list beside this one could hand out the same number to two tests.
pub fn free_port() -> u16 {
    // The listener is dropped at once, so two calls can see the same number; a number is handed out once per process.
    static GIVEN: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());
    loop {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut given = GIVEN.lock().unwrap();
        if !given.contains(&port) {
            given.push(port);
            return port;
        }
    }
}

/// A server that answers every request with `status` and `body` and closes.
pub async fn fake_server(status: u16, body: String) -> u16 {
    fake_server_at(0, status, body).await
}

/// The same on `port` (0: a free one).
pub async fn fake_server_at(port: u16, status: u16, body: String) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf).await;
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            });
        }
    });
    port
}

/// A server that takes the connection and never says a word.
pub async fn hanging_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            held.push(stream);
        }
    });
    port
}

/// Like [`hanging_server`], but it reads what each connection sends first and counts those requests: a test
/// on tokio's paused clock waits for the count before it lets the clock move (see
/// `detect::hanging_ports_cost_one_budget_together_not_one_each`).
pub async fn hanging_server_that_reads() -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf).await;
            counter.fetch_add(1, Ordering::SeqCst);
            held.push(stream);
        }
    });
    (port, asked)
}

pub fn write_hub_json(dir: &Path, port: u16, instance: &str) {
    std::fs::create_dir_all(dir).unwrap();
    registry::write_record(
        dir,
        &HubRecord {
            app: "tasks-desktop".to_owned(),
            port,
            pid: 4242,
            version: "0.0.0".to_owned(),
            instance: instance.to_owned(),
        },
    )
    .unwrap();
}

pub fn hello(setup: Option<&str>) -> String {
    serde_json::json!({
        "app": "tasks-desktop",
        "instance": "abc123",
        "setup_required": setup.is_some(),
        "setup_reason": setup,
    })
    .to_string()
}

#[cfg(windows)]
pub fn link(target: &Path, at: &Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at.to_string_lossy().replace('/', "\\"))
        .arg(target.to_string_lossy().replace('/', "\\"))
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(unix)]
pub fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

/// Send the bytes and read the answer until the hub closes the connection (`request` asks it to). The `send` of the kit
/// stops reading after five seconds and hands back what came so far: on a loaded machine that is an empty answer with
/// the status 0, which looks like a wrong one. The hub ends every request by itself (`Limits::request_timeout`, 30 s),
/// so its end is the thing to wait for; a hub that does not is named instead of hanging the test.
pub async fn send(addr: std::net::SocketAddr, bytes: Vec<u8>) -> appkit_testkit::wire::Reply {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    // A hub that refuses early may close before all is sent; its answer is read all the same.
    let _ = stream.write_all(&bytes).await;
    let mut buf = Vec::new();
    let read = stream.read_to_end(&mut buf);
    if tokio::time::timeout(std::time::Duration::from_secs(60), read)
        .await
        .is_err()
    {
        panic!(
            "the hub did not end the request; so far: {:?}",
            String::from_utf8_lossy(&buf)
        );
    }
    appkit_testkit::wire::parse(&buf)
}

/// The pairing of a page: a code from the control secret, traded for a session token.
pub async fn session(server: &appkit_hub::RunningServer, control: &str) -> String {
    use appkit_testkit::wire::request;
    let host = format!("127.0.0.1:{}", server.addr().port());
    let origin = format!("http://{host}");
    let auth = format!("Bearer {control}");
    let pair = send(
        server.addr(),
        request(
            "POST",
            "/api/control/pair",
            &[
                ("Host", host.as_str()),
                ("Content-Type", "application/json"),
                ("Authorization", auth.as_str()),
                ("Content-Length", "2"),
            ],
            b"{}",
        ),
    )
    .await;
    assert_eq!(pair.status, 200, "{pair:?}");
    let code = pair.json()["code"].as_str().expect("a code").to_owned();
    let body = format!(r#"{{"code":"{code}"}}"#);
    let length = body.len().to_string();
    let exchange = send(
        server.addr(),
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
    exchange.json()["token"]
        .as_str()
        .expect("a token")
        .to_owned()
}
