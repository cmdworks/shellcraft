//! The install script and `shellcraft update` against local fixtures (no network): a release is
//! the running test binary packaged the way `scripts/release.sh` packages it.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

fn triple() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", _) => "x86_64-apple-darwin",
        (_, "aarch64") => "aarch64-unknown-linux-musl",
        _ => "x86_64-unknown-linux-musl",
    }
}

fn sha(path: &Path) -> String {
    let out = Command::new("sh")
        .args([
            "-c",
            &format!(
                "(sha256sum '{p}' 2>/dev/null || shasum -a 256 '{p}') | cut -d' ' -f1",
                p = path.display()
            ),
        ])
        .output()
        .expect("sha");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A release folder: `shellcraft-<triple>.tar.gz`, its `.sha256`, `version.txt`.
fn release(root: &Path, version: &str, bad_sum: bool, payload: Option<&str>) -> PathBuf {
    let dist = root.join("dist");
    fs::create_dir_all(&dist).expect("mkdir");
    let stage = root.join("stage");
    fs::create_dir_all(&stage).expect("mkdir");
    match payload {
        Some(script) => {
            use std::os::unix::fs::PermissionsExt;
            fs::write(stage.join("shellcraft"), script).expect("payload");
            fs::set_permissions(stage.join("shellcraft"), fs::Permissions::from_mode(0o755))
                .expect("chmod");
        }
        None => {
            fs::copy(env!("CARGO_BIN_EXE_shellcraft"), stage.join("shellcraft")).expect("copy");
        }
    }
    let tarball = dist.join(format!("shellcraft-{}.tar.gz", triple()));
    assert!(Command::new("tar")
        .arg("-C")
        .arg(&stage)
        .arg("-czf")
        .arg(&tarball)
        .arg("shellcraft")
        .status()
        .expect("tar")
        .success());
    let sum = if bad_sum {
        "0".repeat(64)
    } else {
        sha(&tarball)
    };
    fs::write(format!("{}.sha256", tarball.display()), format!("{sum}\n")).expect("sum");
    fs::write(dist.join("version.txt"), format!("{version}\n")).expect("version");
    dist
}

fn tools_present() -> bool {
    ["tar", "curl"]
        .iter()
        .all(|t| Command::new(t).arg("--version").output().is_ok())
}

#[test]
fn install_script_installs_wires_the_shell_and_refuses_a_bad_checksum() {
    if !tools_present() {
        return;
    }
    let root = std::env::temp_dir().join(format!("sc-install-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("home")).expect("mkdir");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../install.sh");
    let run = |dist: &Path, bindir: &Path| {
        Command::new("sh")
            .arg(&script)
            .env("HOME", root.join("home"))
            .env("XDG_CONFIG_HOME", root.join("home/cfg"))
            .env("XDG_CACHE_HOME", root.join("home/cache"))
            .env("XDG_DATA_HOME", root.join("home/data"))
            .env("SHELL", "/bin/zsh")
            .env("SHELLCRAFT_BASE_URL", format!("file://{}", dist.display()))
            .env("SHELLCRAFT_INSTALL_DIR", bindir)
            .output()
            .expect("run install.sh")
    };

    let bad = release(&root.join("bad"), "9.9.9", true, None);
    let out = run(&bad, &root.join("bin-bad"));
    assert!(!out.status.success(), "a wrong checksum must fail");
    assert!(String::from_utf8_lossy(&out.stderr).contains("checksum mismatch"));
    assert!(
        !root.join("bin-bad/shellcraft").exists(),
        "nothing is installed"
    );

    let good = release(&root.join("good"), "9.9.9", false, None);
    let bindir = root.join("bin");
    let out = run(&good, &bindir);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    let version = Command::new(bindir.join("shellcraft"))
        .arg("--version")
        .output()
        .expect("run");
    assert!(version.status.success(), "the installed binary runs");
    assert!(
        root.join("home/cfg/shellcraft/shellcraft.toml").exists(),
        "default config written: {text}"
    );
    let init = fs::read_to_string(root.join("home/cache/shellcraft/init.zsh")).expect("init");
    assert!(
        init.contains(&bindir.display().to_string()),
        "the init script puts the install folder on PATH"
    );
    // applying again from a shell that already has the folder on PATH must keep the PATH line,
    // otherwise the next new terminal cannot find shellcraft
    let again = Command::new(bindir.join("shellcraft"))
        .arg("apply")
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("home/cfg"))
        .env("XDG_CACHE_HOME", root.join("home/cache"))
        .env("XDG_DATA_HOME", root.join("home/data"))
        .env("SHELL", "/bin/zsh")
        .env("PATH", format!("{}:/usr/bin:/bin", bindir.display()))
        .output()
        .expect("apply");
    assert!(again.status.success());
    let init = fs::read_to_string(root.join("home/cache/shellcraft/init.zsh")).expect("init");
    assert!(
        init.contains(&bindir.display().to_string()),
        "the PATH line survives a re-apply"
    );
    let rc = fs::read_to_string(root.join("home/.zshrc")).expect("zshrc");
    assert!(rc.contains("shellcraft"), "the shell is wired: {rc}");
    // uninstall.sh finds the binary even when its install folder is not on PATH
    let uninst = Path::new(env!("CARGO_MANIFEST_DIR")).join("../uninstall.sh");
    let out = Command::new("sh")
        .arg(&uninst)
        .arg("--all")
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("home/cfg"))
        .env("XDG_CACHE_HOME", root.join("home/cache"))
        .env("XDG_DATA_HOME", root.join("home/data"))
        .env("SHELLCRAFT_INSTALL_DIR", &bindir)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("uninstall.sh");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!bindir.join("shellcraft").exists(), "binary removed");
    assert!(!root.join("home/cfg/shellcraft").exists(), "config removed");
    let rc_after = fs::read_to_string(root.join("home/.zshrc")).expect("zshrc");
    assert!(
        !rc_after.contains("shellcraft"),
        "rc block removed: {rc_after}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// Serve `routes` (path -> body) on a loopback port; returns the base URL.
fn serve(routes: Vec<(String, Vec<u8>)>, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(requests) {
            let mut s = stream.expect("conn");
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).expect("read");
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
            let body = routes
                .iter()
                .find(|(p, _)| *p == path)
                .map(|(_, b)| b.clone());
            let head = if body.is_some() {
                "200 OK"
            } else {
                "404 Not Found"
            };
            let body = body.unwrap_or_default();
            let _ = write!(
                s,
                "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
        }
    });
    format!("http://127.0.0.1:{port}")
}

#[test]
fn update_checks_and_replaces_the_running_binary() {
    if !tools_present() {
        return;
    }
    let root = std::env::temp_dir().join(format!("sc-selfupdate-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bin")).expect("mkdir");
    // the program that updates itself is a copy, never the test binary
    let me = root.join("bin/shellcraft");
    fs::copy(env!("CARGO_BIN_EXE_shellcraft"), &me).expect("copy");
    let before = sha(&me);
    let dist = release(&root, "99.0.0", false, Some("#!/bin/sh\necho updated-99\n"));
    let routes = |version: &str| {
        let t = triple();
        vec![
            ("/version.txt".to_string(), version.as_bytes().to_vec()),
            (
                format!("/shellcraft-{t}.tar.gz"),
                fs::read(dist.join(format!("shellcraft-{t}.tar.gz"))).expect("tar"),
            ),
            (
                format!("/shellcraft-{t}.tar.gz.sha256"),
                fs::read(dist.join(format!("shellcraft-{t}.tar.gz.sha256"))).expect("sum"),
            ),
        ]
    };
    let run = |url: &str, args: &[&str]| {
        let out = Command::new(&me)
            .env("HOME", root.join("home"))
            .env("XDG_CONFIG_HOME", root.join("home/cfg"))
            .env("XDG_CACHE_HOME", root.join("home/cache"))
            .env("XDG_DATA_HOME", root.join("home/data"))
            .env("SHELLCRAFT_UPDATE_URL", url)
            .arg("update")
            .args(args)
            .output()
            .expect("update");
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    // already the latest: nothing changes
    let url = serve(routes("0.0.1\n"), 1);
    let out = run(&url, &["--check"]);
    assert!(out.contains("is the latest"), "{out}");

    // a newer version exists: --check only says so
    let url = serve(routes("99.0.0\n"), 1);
    let out = run(&url, &["--check"]);
    assert!(out.contains("99.0.0 is available"), "{out}");
    assert_eq!(sha(&me), before, "--check changes nothing");

    // update: the binary is replaced by the downloaded, verified one
    let url = serve(routes("99.0.0\n"), 3);
    let out = run(&url, &[]);
    assert!(
        out.contains(&format!("{} -> 99.0.0", env!("CARGO_PKG_VERSION"))),
        "{out}"
    );
    assert!(
        me.exists()
            && Command::new(&me)
                .arg("--version")
                .output()
                .expect("run")
                .status
                .success()
    );

    // back to the real program for the failure cases
    fs::copy(env!("CARGO_BIN_EXE_shellcraft"), &me).expect("restore");
    // a corrupt download is refused and the binary stays
    let mut broken = routes("99.0.0\n");
    broken[2].1 = "0".repeat(64).into_bytes();
    let before = sha(&me);
    let url = serve(broken, 3);
    let out = run(&url, &[]);
    assert!(
        out.contains("checksum mismatch") && sha(&me) == before,
        "{out}"
    );

    // an unreachable site is a note, not a failure
    let out = run("http://127.0.0.1:9", &["--check"]);
    assert!(
        out.contains("could not check for a newer shellcraft"),
        "{out}"
    );
    // signed release check: trusted key accepts a signed release and rejects an unsigned/tampered one
    fs::copy(env!("CARGO_BIN_EXE_shellcraft"), &me).expect("restore");
    let key_file = root.join("release.key");
    let kg = Command::new(&me)
        .args(["registry", "keygen"])
        .arg(&key_file)
        .output()
        .expect("keygen");
    assert!(kg.status.success());
    let pubkey = String::from_utf8_lossy(&kg.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("public key: "))
        .expect("pubkey")
        .trim()
        .to_string();
    let sign_file = |f: &Path| {
        assert!(Command::new(&me)
            .args(["registry", "sign"])
            .arg(f)
            .arg("--key")
            .arg(&key_file)
            .status()
            .expect("sign")
            .success());
    };
    let t = triple();
    sign_file(&dist.join("version.txt"));
    sign_file(&dist.join(format!("shellcraft-{t}.tar.gz")));
    // unsigned server fails when SHELLCRAFT_RELEASE_PUBKEY is set
    let url_unsigned = serve(routes("99.0.0\n"), 2);
    let out = Command::new(&me)
        .env("HOME", root.join("home"))
        .env("SHELLCRAFT_UPDATE_URL", &url_unsigned)
        .env("SHELLCRAFT_RELEASE_PUBKEY", &pubkey)
        .arg("update")
        .output()
        .expect("update");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("release signature missing"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    // signed server succeeds when SHELLCRAFT_RELEASE_PUBKEY matches
    let mut signed_routes = routes("99.0.0\n");
    signed_routes.push((
        "/version.txt.sig".to_string(),
        fs::read(dist.join("version.txt.sig")).expect("ver sig"),
    ));
    signed_routes.push((
        format!("/shellcraft-{t}.tar.gz.sig"),
        fs::read(dist.join(format!("shellcraft-{t}.tar.gz.sig"))).expect("tar sig"),
    ));
    let url_signed = serve(signed_routes, 5);
    let out = Command::new(&me)
        .env("HOME", root.join("home"))
        .env("SHELLCRAFT_UPDATE_URL", &url_signed)
        .env("SHELLCRAFT_RELEASE_PUBKEY", &pubkey)
        .arg("update")
        .output()
        .expect("update");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("-> 99.0.0"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );

    let _ = fs::remove_dir_all(&root);
}
