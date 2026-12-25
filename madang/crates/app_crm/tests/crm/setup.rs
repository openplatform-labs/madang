use app_crm::{ALL, MANAGER, OWN, lead};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use mui::testing::{Browser, user};
use mui::{App, Module};

/// The office of most tests: two who see their own chances, one who sees all, and their manager.
pub struct Office {
    pub app: App,
    pub ann: i64,
    pub ben: i64,
    pub all: i64,
    pub boss: i64,
}

impl Office {
    pub fn new() -> Res<Office> {
        Office::with(&[])
    }

    /// The same with modules of a test on top.
    pub fn with(more: &[Module]) -> Res<Office> {
        let mut modules = vec![app_base::MODULE, app_crm::MODULE];
        modules.extend_from_slice(more);
        let app = mui::testing::open(&modules)?;
        let ann = user(&app, "ann", &[OWN])?;
        let ben = user(&app, "ben", &[OWN])?;
        let all = user(&app, "all", &[ALL])?;
        let boss = user(&app, "boss", &[MANAGER])?;
        Ok(Office {
            app,
            ann,
            ben,
            all,
            boss,
        })
    }

    pub fn browser(&self, user: i64) -> Res<Browser<'_>> {
        Browser::of(&self.app, user)
    }

    /// Runs as this user, as a request does.
    pub fn as_user<T, F: Fn(&mut Tx) -> Res<T>>(&self, user: i64, work: F) -> Res<T> {
        self.app.run(&Ctx::user(user), work)
    }

    pub fn system<T, F: Fn(&mut Tx) -> Res<T>>(&self, work: F) -> Res<T> {
        self.app.run(&Ctx::system(), work)
    }

    /// A chance of this user with a new partner.
    pub fn chance(&self, user: i64, name: &str, amount: i64) -> Res<i64> {
        self.system(|tx| {
            let partner = partner(tx, &format!("{name} 상회"))?;
            let vals = vals! {
                "name" => name,
                "partner_id" => partner,
                "user_id" => user,
                "expected_revenue" => Dec::from_int(amount)?,
            };
            tx.create(lead::MODEL, vals)
        })
    }

    pub fn stage(&self, name: &str) -> Res<i64> {
        self.system(|tx| Ok(tx.find("crm.stage", field("name").eq(name))?.unwrap_or(0)))
    }

    pub fn reason(&self) -> Res<i64> {
        self.system(|tx| Ok(tx.find("crm.lost_reason", Domain::All)?.unwrap_or(0)))
    }
}

/// The program with the demo.
pub fn demo() -> Res<App> {
    let app = mui::testing::open(&[app_base::MODULE, app_crm::MODULE])?;
    app.run(&Ctx::system(), app_crm::demo::load)?;
    Ok(app)
}

pub fn partner(tx: &mut Tx, name: &str) -> Res<i64> {
    tx.create("res.partner", vals! { "name" => name })
}

pub fn day(text: &str) -> Res<Date> {
    Date::parse(text)
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
}
