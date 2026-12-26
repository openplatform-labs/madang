use app_base::user::SYSTEM_LOGIN;
use mbase::{Error, Res};
use mkernel::*;
use mprogram::first_start::{FILE, prepare, replace};
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// An empty folder for one test.
fn folder(name: &str) -> Res<PathBuf> {
    let folder = PathBuf::from(format!("{}/start-{name}", env!("CARGO_TARGET_TMPDIR")));
    let _ = fs::remove_dir_all(folder.as_path());
    fs::create_dir_all(folder.as_path())?;
    Ok(folder)
}

/// Whether the administrator gets in with this password.
fn fits(app: &App, password: &str) -> Res<bool> {
    lets_in(app, "admin", password)
}

fn lets_in(app: &App, login: &str, password: &str) -> Res<bool> {
    let mut browser = Browser::new(app);
    browser.start()?;
    let typed = [("login", login), ("password", password)];
    browser.press("main", "root", "onLogin", &typed)?;
    Ok(browser.has("shell"))
}

#[test]
fn a_new_program_has_a_company_and_an_administrator_with_a_random_password() -> Res<()> {
    let app = open(standard::MODULES)?;
    let folder = folder("random")?;
    let file = folder.as_path().join(FILE);
    // A file that somebody has put there and may read.
    fs::write(file.as_path(), "known")?;
    fs::set_permissions(file.as_path(), fs::Permissions::from_mode(0o644))?;
    assert!(!fits(&app, "")? && !fits(&app, "admin")? && !fits(&app, "known")?);

    prepare(&app, folder.as_path(), None, None)?;
    let password = fs::read_to_string(file.as_path())?;
    let password = password.trim();
    assert_eq!(password.len(), 24);
    let mode = fs::metadata(file.as_path())?.permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(fits(&app, password)?);
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count("res.company", Domain::All)?, 1);
        Ok(())
    })?;

    // The next start changes nothing, also if the file was deleted as it should be.
    fs::remove_file(file.as_path())?;
    prepare(&app, folder.as_path(), None, None)?;
    prepare(&app, folder.as_path(), Some("something else"), None)?;
    assert!(!file.as_path().exists());
    assert!(fits(&app, password)?);
    assert!(!fits(&app, "something else")?);
    Ok(())
}

#[test]
fn two_programs_never_share_a_random_password() -> Res<()> {
    let folder = folder("two")?;
    let mut found = Vec::new();
    for _ in 0..2 {
        prepare(&open(standard::MODULES)?, folder.as_path(), None, None)?;
        found.push(fs::read_to_string(folder.as_path().join(FILE).as_path())?);
    }
    assert_ne!(found[0], found[1]);
    Ok(())
}

#[test]
fn a_chosen_password_is_written_nowhere() -> Res<()> {
    let app = open(standard::MODULES)?;
    let folder = folder("chosen")?;
    let short = prepare(&app, folder.as_path(), Some("short"), None);
    assert!(matches!(short, Err(Error::Invalid(_))));
    prepare(&app, folder.as_path(), Some("chosen-password"), None)?;
    assert!(fits(&app, "chosen-password")?);
    assert_eq!(fs::read_dir(folder.as_path())?.count(), 0);
    Ok(())
}

#[test]
fn a_forgotten_password_is_replaced_and_the_administrator_let_in_again() -> Res<()> {
    let app = open(standard::MODULES)?;
    let folder = folder("forgotten")?;
    prepare(&app, folder.as_path(), Some("forgotten-password"), None)?;
    // Another one manages the users since, and has put him away.
    app.run(&Ctx::system(), |tx| {
        let admin = tx.xid("base.admin")?;
        let rights = tx.links("res.users", admin, "group_ids")?;
        let vals = vals! { "name" => "새 관리자", "login" => "boss", "group_ids" => rights };
        tx.create("res.users", vals)?;
        let vals = vals! { "active" => false, "group_ids" => Vec::<i64>::new() };
        tx.write("res.users", &[admin], vals)
    })?;

    replace(&app, folder.as_path())?;
    let password = fs::read_to_string(folder.as_path().join(FILE).as_path())?;
    assert!(!fits(&app, "forgotten-password")?);
    assert!(fits(&app, password.trim())?);
    app.run(&Ctx::system(), |tx| {
        let admin = tx.xid("base.admin")?;
        assert!(app_base::user::members(tx, app_base::SYSTEM)?.contains(&admin));
        Ok(())
    })
}

fn products(app: &App) -> Res<usize> {
    app.run(&Ctx::system(), |tx| {
        tx.count("product.product", Domain::All)
    })
}

#[test]
fn the_demo_goes_only_into_a_new_installation() -> Res<()> {
    let folder = folder("demo")?;
    let app = open(standard::MODULES)?;
    let before = products(&app)?;
    // The first start was cut off by a bad password, and goes on with the next one.
    assert!(
        prepare(
            &app,
            folder.as_path(),
            Some("short"),
            Some(standard::load_demo)
        )
        .is_err()
    );
    prepare(
        &app,
        folder.as_path(),
        Some("long enough"),
        Some(standard::load_demo),
    )?;
    let after = products(&app)?;
    assert!(after > before + 10, "{before} {after}");
    prepare(&app, folder.as_path(), None, Some(standard::load_demo))?;
    assert_eq!(products(&app)?, after);

    let app = open(standard::MODULES)?;
    prepare(&app, folder.as_path(), Some("long enough"), None)?;
    prepare(&app, folder.as_path(), None, Some(standard::load_demo))?;
    assert_eq!(products(&app)?, before);
    Ok(())
}

#[test]
fn the_people_of_the_demo_get_in_with_the_password_of_the_administrator() -> Res<()> {
    let folder = folder("people")?;
    let app = open(standard::MODULES)?;
    prepare(
        &app,
        folder.as_path(),
        Some("long enough"),
        Some(standard::load_demo),
    )?;
    let logins = app.run(&Ctx::system(), |tx| {
        let internal = tx.find("res.users", field("login").eq(SYSTEM_LOGIN))?;
        let internal = internal.ok_or_else(|| Error::NotFound(SYSTEM_LOGIN.to_string()))?;
        assert_eq!(tx.text("res.users", internal, "password")?, "");
        let users = tx.search("res.users", field("id").ne(internal))?;
        let mut logins = Vec::new();
        for user in users {
            logins.push(tx.text("res.users", user, "login")?);
        }
        Ok(logins)
    })?;
    assert!(logins.len() > 5, "{logins:?}");
    for login in &logins {
        assert!(lets_in(&app, login, "long enough")?, "{login}");
        assert!(!lets_in(&app, login, "")?, "{login}");
    }
    Ok(())
}
