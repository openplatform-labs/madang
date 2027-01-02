use mbase::{Error, Res};
use mprogram::config::{Chore, Config, Data, USAGE, Wish, read};
use std::net::{IpAddr, Ipv4Addr};

fn with(args: &[&str], vars: &[(&str, &str)]) -> Res<Wish> {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    read(&args, |name| {
        let found = vars.iter().find(|(known, _)| *known == name);
        Ok(found.map(|(_, value)| value.to_string()))
    })
}

fn config(args: &[&str], vars: &[(&str, &str)]) -> Config {
    match with(args, vars) {
        Ok(Wish::Serve(config)) => *config,
        other => panic!("{other:?}"),
    }
}

#[test]
fn without_options_only_this_machine_can_connect() {
    let usual = config(&[], &[]);
    assert_eq!(usual.office.bind, IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(
        (usual.data.folder.as_str(), usual.assets.as_str()),
        ("data", "assets")
    );
    assert!(!usual.stops_with_stdin && !usual.wants_demo);
    assert!(usual.office.hosts.is_empty() && usual.office.port > 1024);
    assert!(USAGE.contains(&usual.office.port.to_string()));
    let admin = usual.admin.unwrap();
    assert!(admin.bind.is_loopback() && admin.hosts.is_empty());
    assert_ne!(admin.port, usual.office.port);
    assert!(USAGE.contains(&admin.port.to_string()));
}

#[test]
fn a_flag_wins_over_its_variable() {
    let vars = [
        ("MADANG_DATA", "/a"),
        ("MADANG_PORT", "1111"),
        ("MADANG_HOSTS", "erp.local, ,10.0.0.5"),
    ];
    let from_vars = config(&[], &vars);
    assert_eq!(
        (from_vars.data.folder.as_str(), from_vars.office.port),
        ("/a", 1111)
    );
    assert_eq!(from_vars.office.hosts, ["erp.local", "10.0.0.5"]);
    let args = [
        "--port",
        "2222",
        "--host=one",
        "--host",
        "[::1]",
        "--stop-with-stdin",
        "--demo",
    ];
    let both = config(&args, &vars);
    assert_eq!((both.data.folder.as_str(), both.office.port), ("/a", 2222));
    assert_eq!(both.office.hosts, ["one", "[::1]"]);
    assert!(both.stops_with_stdin && both.wants_demo);
}

#[test]
fn what_makes_no_sense_is_refused_with_a_reason() {
    for (args, reason) in [
        (vec!["--prot", "1"], "--prot"),
        (vec!["data"], "data"),
        (vec!["--port"], "--port"),
        (vec!["--port", "70000"], "70000"),
        (vec!["--port", "-1"], "-1"),
        (vec!["--bind", "localhost"], "localhost"),
        (vec!["--data", " "], "폴더"),
        (vec!["--host", "http://erp"], "http://erp"),
        (vec!["--host", "erp:8900"], "erp:8900"),
        (vec!["--host="], "이름"),
        // Nobody could connect by any other name than localhost.
        (vec!["--bind", "0.0.0.0"], "--host"),
        (vec!["--stop-with-stdin=yes"], "--stop-with-stdin=yes"),
        // Without the sum nobody knows which file was meant.
        (vec!["--approve-module", "samples"], "SHA-256"),
        (vec!["--approve-module", "samples:12ab"], "SHA-256"),
    ] {
        match with(&args, &[]) {
            Err(Error::Invalid(text)) => assert!(text.contains(reason), "{args:?}: {text}"),
            other => panic!("{args:?}: {other:?}"),
        }
    }
    assert_eq!(with(&["--port", "x", "--help"], &[]).ok(), Some(Wish::Help));
    let reset = with(&["--new-admin-password", "--data", "/a"], &[]);
    assert_eq!(
        reset.ok(),
        Some(Wish::NewPassword(Data {
            folder: "/a".to_string(),
            database: None
        }))
    );
    let sum = "A".repeat(64);
    let approving = config(&["--approve-module", &format!("samples:{sum}")], &[]);
    let known = ("samples".to_string(), sum.to_lowercase());
    assert_eq!(approving.approved, [known]);
    let open = config(&["--bind", "0.0.0.0", "--host", "10.0.0.5"], &[]);
    assert!(open.office.bind.is_unspecified());
}

#[test]
fn opening_the_office_does_not_open_the_administration() {
    let vars = [
        ("MADANG_BIND", "0.0.0.0"),
        ("MADANG_HOSTS", "erp.local"),
        ("MADANG_ADMIN_PORT", "7001"),
    ];
    let admin = config(&[], &vars).admin.unwrap();
    assert!(admin.bind.is_loopback() && admin.hosts.is_empty());
    assert_eq!(admin.port, 7001);
    let args = [
        "--admin-bind=0.0.0.0",
        "--admin-host",
        "admin.erp.local",
        "--admin-port",
        "7002",
    ];
    let both = config(&args, &vars);
    let admin = both.admin.unwrap();
    assert!(admin.bind.is_unspecified());
    assert_eq!(admin.hosts, ["admin.erp.local"]);
    assert_eq!(admin.port, 7002);
    assert_eq!(both.office.hosts, ["erp.local"]);
    assert_eq!(config(&["--no-admin"], &vars).admin, None);
}

#[test]
fn the_two_channels_need_two_ports() {
    let same = |args: &[&str]| match with(args, &[]) {
        Err(Error::Invalid(text)) => text,
        other => panic!("{other:?}"),
    };
    assert!(same(&["--port", "8901"]).contains("--admin-port"));
    assert!(same(&["--admin-port", "8900"]).contains("--admin-port"));
    assert!(same(&["--admin-bind", "0.0.0.0"]).contains("--admin-host"));
    // Each takes a free one.
    config(&["--port", "0", "--admin-port", "0"], &[]);
    config(&["--port", "8901", "--no-admin"], &[]);
}

#[test]
fn connections_have_a_port_only_when_it_is_asked_for() {
    assert_eq!(config(&[], &[]).api, None);
    let vars = [("MADANG_API_PORT", "8902"), ("MADANG_BIND", "0.0.0.0")];
    let vars = [vars[0], vars[1], ("MADANG_HOSTS", "erp.local")];
    let api = config(&[], &vars).api.unwrap();
    assert!(api.bind.is_loopback() && api.hosts.is_empty());
    assert_eq!(api.port, 8902);
    assert_eq!(
        config(&["--api-port", "8903"], &vars).api.unwrap().port,
        8903
    );
    for port in ["8900", "8901", "x", "70000"] {
        assert!(with(&["--api-port", port], &[]).is_err(), "{port}");
    }
    config(&["--api-port", "8901", "--no-admin"], &[]);
    config(
        &["--port", "0", "--admin-port", "0", "--api-port", "0"],
        &[],
    );
}

#[test]
fn customers_have_a_port_only_when_it_is_asked_for() {
    assert_eq!(config(&[], &[]).commerce, None);
    let vars = [
        ("MADANG_COMMERCE_PORT", "8903"),
        ("MADANG_BIND", "0.0.0.0"),
        ("MADANG_HOSTS", "erp.local"),
    ];
    let door = config(&[], &vars).commerce.unwrap();
    assert!(door.bind.is_loopback() && door.hosts.is_empty());
    assert_eq!(door.port, 8903);
    for port in ["8900", "8901", "8902", "x"] {
        let args = ["--api-port", "8902", "--commerce-port", port];
        assert!(with(&args, &[]).is_err(), "{port}");
    }
    assert!(with(&["--commerce-bind", "0.0.0.0"], &[]).is_err());
}

#[test]
fn the_way_to_the_other_channel_is_an_address_and_nothing_else() {
    let vars = [("MADANG_ADMIN_URL", "https://admin.erp.local/")];
    let both = config(&["--office-url", "http://erp.local:8900/"], &vars);
    assert_eq!(both.office.url.as_deref(), Some("http://erp.local:8900/"));
    let admin = both.admin.unwrap();
    assert_eq!(admin.url.as_deref(), Some("https://admin.erp.local/"));
    assert_eq!(config(&[], &[]).office.url, None);
    for wrong in [
        "javascript:alert(1)",
        "admin.erp.local",
        "https://",
        "http:///x",
        "http://a b",
        "http://a\"b",
        "",
    ] {
        let refused = with(&["--admin-url", wrong], &[]);
        assert!(matches!(refused, Err(Error::Invalid(_))), "{wrong}");
    }
}

#[test]
fn a_bundle_needs_a_folder_and_a_place() {
    let all = [
        "--bundle-module",
        "a",
        "--output=a.madang",
        "--with-module",
        "b.mod",
    ];
    match with(&all, &[]) {
        Ok(Wish::Bundle(wish)) => {
            assert_eq!((wish.folder.as_str(), wish.to.as_str()), ("a", "a.madang"));
            assert_eq!(wish.others, ["b.mod"]);
        }
        other => panic!("{other:?}"),
    }
    for part in [&all[..2], &all[2..3], &all[3..]] {
        assert!(
            matches!(with(part, &[]), Err(Error::Invalid(_))),
            "{part:?}"
        );
    }
}

#[test]
fn a_store_is_made_or_looked_at() {
    let from = "--from=someone/else@76197d2f283a99c4c2e51650523d8ff1c5aab4f6:a/b.mod=copy/b.mod";
    let gone = "--withdraw=madang/note@1.0.0=글을 잃습니다.";
    let all = ["--make-store", "a", "--store-name=trial", from, gone];
    match with(&all, &[]) {
        Ok(Wish::Store(wish)) => {
            assert_eq!((wish.folder.as_str(), wish.only_looks), ("a", false));
            assert_eq!(wish.name.as_deref(), Some("trial"));
            assert_eq!(wish.from.len(), 1);
            assert_eq!(wish.from[0].1, "copy/b.mod");
            let (module, version, why) = &wish.withdraw[0];
            assert_eq!(
                (module.as_str(), version.as_str()),
                ("madang/note", "1.0.0")
            );
            assert_eq!(why, "글을 잃습니다.");
        }
        other => panic!("{other:?}"),
    }
    for wrong in [
        vec!["--make-store", "a", "--check-store", "a"],
        vec!["--check-store", "a", "--store-name", "b"],
        vec!["--check-store", "a", gone],
        vec!["--store-title", "b"],
        // A branch can be moved to another file.
        vec![
            "--make-store",
            "a",
            "--from=someone/else@main:a/b.mod=b.mod",
        ],
        vec!["--make-store", "a", "--from=someone/else"],
        vec!["--make-store", "a", "--withdraw=madang/note@1.0.0"],
    ] {
        let refused = with(&wrong, &[]);
        assert!(matches!(refused, Err(Error::Invalid(_))), "{wrong:?}");
    }
}

#[test]
fn a_database_is_one_of_this_computer_and_its_password_stays_out_of_the_address() {
    let found = |args: &[&str]| config(args, &[]).data.database;
    assert_eq!(found(&[]), None);
    let full = found(&["--database", "postgres://erp@127.0.0.1:6000/books"]).unwrap();
    assert_eq!(full.address.to_string(), "127.0.0.1:6000");
    assert_eq!((full.user.as_str(), full.name.as_str()), ("erp", "books"));
    let short = found(&["--database", "postgresql://erp@localhost/books"]).unwrap();
    assert_eq!(short.address.to_string(), "127.0.0.1:5432");
    let six = found(&["--database", "postgres://erp@[::1]:6000/books"]).unwrap();
    assert!(six.address.is_ipv6());
    for address in [
        "erp@127.0.0.1/books",
        "postgres://127.0.0.1/books",
        "postgres://erp@127.0.0.1",
        "postgres://erp:s3cret@127.0.0.1/books",
        "postgres://erp@10.0.0.5:5432/books",
        "postgres://erp@db.example/books",
        "postgres://erp@127.0.0.1/books?s3cret",
    ] {
        match with(&["--database", address], &[]) {
            Err(Error::Invalid(text)) => assert!(!text.contains("s3cret"), "{text}"),
            other => panic!("{address}: {other:?}"),
        }
    }
    let vars = [
        ("MADANG_DATABASE", "postgres://erp@127.0.0.1/books"),
        ("MADANG_DATABASE_PASSWORD_FILE", "/secret"),
    ];
    match with(&["--move-to-postgres", "--data=/a"], &vars) {
        Ok(Wish::Tend(data, Chore::MoveToPostgres)) => {
            let database = data.database.unwrap();
            assert_eq!(database.password_file.as_deref(), Some("/secret"));
        }
        other => panic!("{other:?}"),
    }
    assert!(with(&["--move-to-files"], &[]).is_err());
    assert!(with(&["--move-to-files", "--move-to-postgres"], &vars).is_err());
    assert!(matches!(
        with(&["--check-data"], &[]),
        Ok(Wish::Tend(_, Chore::Check))
    ));
    assert!(matches!(
        with(&["--after-restore"], &[]),
        Ok(Wish::Tend(_, Chore::AfterRestore))
    ));
    assert!(with(&["--after-restore", "--check-data"], &[]).is_err());
}
