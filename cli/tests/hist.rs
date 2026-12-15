use std::process::{Command, Output};

fn run(data: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shellcraft"))
        .env("XDG_DATA_HOME", data)
        .env("HOME", data)
        .args(args)
        .output()
        .expect("spawn shellcraft")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn add_search_list_stats() {
    let data = std::env::temp_dir().join(format!("sc-hist-cli-{}", std::process::id()));
    let add = |exit: &str, cwd: &str, cmd: &[&str]| {
        let mut a = vec![
            "hist",
            "add",
            "--exit",
            exit,
            "--cwd",
            cwd,
            "--duration",
            "12",
            "--",
        ];
        a.extend_from_slice(cmd);
        assert!(run(&data, &a).status.success());
    };
    add("0", "/a", &["git", "status"]);
    add("1", "/a", &["git", "push", "--force"]);
    add("0", "/b", &["git", "status"]);
    add("0", "/a", &[" secret"]);
    add("0", "/a", &["echo", "multi\nline"]);

    assert_eq!(
        out(&run(&data, &["hist", "search", "git"])),
        "git status\ngit push --force\n"
    );
    assert_eq!(
        out(&run(&data, &["hist", "search", "git", "--all"]))
            .lines()
            .count(),
        3
    );
    assert_eq!(
        out(&run(&data, &["hist", "search", "git", "--ok"])),
        "git status\n"
    );
    assert_eq!(
        out(&run(&data, &["hist", "search", "-n", "1"])),
        "echo multi line\n"
    );
    assert!(!out(&run(&data, &["hist", "search", "secret"])).contains("secret"));

    let list = out(&run(&data, &["hist", "list", "push"]));
    assert!(list.contains("/a") && list.contains("12ms"), "{list}");
    let stats = out(&run(&data, &["hist", "stats"]));
    assert!(stats.starts_with("commands: 4  failed: 1"), "{stats}");
    assert!(stats.contains("2  git status"), "{stats}");

    // inline credential tokens and env secrets are skipped automatically
    add("0", "/a", &["curl", "ghp_1234567890abcdef"]);
    add("0", "/a", &["DB_PASSWORD=hunter2", "psql"]);
    assert!(!out(&run(&data, &["hist", "search", "ghp_"])).contains("ghp_"));
    assert!(!out(&run(&data, &["hist", "search", "hunter2"])).contains("hunter2"));
    // --with-meta appends exit/duration/cwd metadata
    let meta = out(&run(&data, &["hist", "search", "git", "--with-meta"]));
    assert!(meta.contains("\t[exit 0 · 12ms · /b]"), "{meta}");
    assert!(out(&run(&data, &["hist", "scrub"])).contains("scrubbed 0"));

    // import from zsh, bash and fish history files (idempotent on re-run)
    std::fs::write(
        data.join(".zsh_history"),
        ": 1700000100:2;cargo clippy\n: 1700000101:0; private_zsh\n",
    )
    .expect("zsh_history");
    std::fs::write(data.join(".bash_history"), "#1700000200\ncargo fmt\n").expect("bash_history");
    std::fs::create_dir_all(data.join("fish")).expect("fish dir");
    std::fs::write(
        data.join("fish/fish_history"),
        "- cmd: cargo bench\n  when: 1700000300\n",
    )
    .expect("fish_history");
    assert_eq!(
        out(&run(&data, &["hist", "import"])).trim(),
        "imported 3 commands"
    );
    assert_eq!(
        out(&run(&data, &["hist", "import"])).trim(),
        "imported 0 commands"
    );
    assert!(out(&run(&data, &["hist", "search", "cargo"])).contains("cargo bench"));

    // prune failed, matching and excess commands
    assert_eq!(
        out(&run(&data, &["hist", "prune", "--failed"])).trim(),
        "removed 1 commands"
    );
    assert_eq!(
        out(&run(&data, &["hist", "prune", "--matching", "multi"])).trim(),
        "removed 1 commands"
    );
    assert_eq!(
        out(&run(&data, &["hist", "prune", "--keep", "2"])).trim(),
        "removed 3 commands"
    );
    assert_eq!(
        out(&run(&data, &["hist", "search", "--all"]))
            .lines()
            .count(),
        2
    );
    let _ = std::fs::remove_dir_all(&data);
}
