use crate::config::{Config, USAGE, Wish, read};
use mbase::{Error, Res};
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
        Ok(Wish::Serve(config)) => config,
        other => panic!("{other:?}"),
    }
}

#[test]
fn without_options_only_this_machine_can_connect() {
    let usual = config(&[], &[]);
    assert_eq!(usual.bind, IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(
        (usual.data.as_str(), usual.assets.as_str()),
        ("data", "assets")
    );
    assert!(!usual.stops_with_stdin && !usual.wants_demo);
    assert!(usual.hosts.is_empty() && usual.port > 1024);
    assert!(USAGE.contains(&usual.port.to_string()));
}

#[test]
fn a_flag_wins_over_its_variable() {
    let vars = [
        ("MADANG_DATA", "/a"),
        ("MADANG_PORT", "1111"),
        ("MADANG_HOSTS", "erp.local, ,10.0.0.5"),
    ];
    let from_vars = config(&[], &vars);
    assert_eq!((from_vars.data.as_str(), from_vars.port), ("/a", 1111));
    assert_eq!(from_vars.hosts, ["erp.local", "10.0.0.5"]);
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
    assert_eq!((both.data.as_str(), both.port), ("/a", 2222));
    assert_eq!(both.hosts, ["one", "[::1]"]);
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
    ] {
        match with(&args, &[]) {
            Err(Error::Invalid(text)) => assert!(text.contains(reason), "{args:?}: {text}"),
            other => panic!("{args:?}: {other:?}"),
        }
    }
    assert_eq!(with(&["--port", "x", "--help"], &[]).ok(), Some(Wish::Help));
    let reset = with(&["--new-admin-password", "--data", "/a"], &[]);
    assert_eq!(reset.ok(), Some(Wish::NewPassword("/a".to_string())));
    let open = config(&["--bind", "0.0.0.0", "--host", "10.0.0.5"], &[]);
    assert!(open.bind.is_unspecified());
}
