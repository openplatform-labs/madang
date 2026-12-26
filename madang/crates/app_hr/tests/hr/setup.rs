use app_hr::{HR, MANAGER, department, employee};
use mbase::{Error, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, user};

/// One who only works here, one who looks after the people, their manager, and an administrator without rights in HR.
pub struct Office {
    pub app: App,
    /// The administration of the same office. Only `admin` works there, and only there.
    pub admin_app: App,
    pub ann: i64,
    pub hr: i64,
    pub boss: i64,
    pub admin: i64,
}

impl Office {
    pub fn new() -> Res<Office> {
        let app = mui::testing::open(&[app_base::MODULE, app_hr::MODULE])?;
        let ann = user(&app, "ann", &["base.user"])?;
        let hr = user(&app, "hr", &[HR])?;
        let boss = user(&app, "boss", &[MANAGER])?;
        let admin = user(&app, "root", &["base.user", "base.system"])?;
        Ok(Office {
            admin_app: app.admin(),
            app,
            ann,
            hr,
            boss,
            admin,
        })
    }

    pub fn browser(&self, user: i64) -> Res<Browser<'_>> {
        if self.is_admin(user)? {
            return Browser::of(&self.admin_app, user);
        }
        Browser::of(&self.app, user)
    }

    /// Whether the user is one who sits at the administration in these tests.
    fn is_admin(&self, user: i64) -> Res<bool> {
        Ok(user == self.admin || user == self.system(|tx| tx.xid("base.admin"))?)
    }

    /// Runs as this user, as a request does.
    pub fn as_user<T, F: Fn(&mut Tx) -> Res<T>>(&self, user: i64, work: F) -> Res<T> {
        let ctx = if self.is_admin(user)? {
            Ctx::admin(user)
        } else {
            Ctx::user(user)
        };
        self.app.run(&ctx, work)
    }

    pub fn system<T, F: Fn(&mut Tx) -> Res<T>>(&self, work: F) -> Res<T> {
        self.app.run(&Ctx::system(), work)
    }

    pub fn person(&self, name: &str) -> Res<i64> {
        self.as_user(self.boss, |tx| {
            tx.create(employee::MODEL, vals! { "name" => name })
        })
    }

    pub fn department(&self, name: &str, above: Option<i64>) -> Res<i64> {
        self.as_user(self.boss, |tx| {
            let vals = vals! { "name" => name, "parent_id" => above };
            tx.create(department::MODEL, vals)
        })
    }

    /// An employee with this account.
    pub fn with_account(&self, name: &str, user: i64) -> Res<i64> {
        let id = self.person(name)?;
        self.act(self.admin, id, "link_account", vals! { "user" => user })?;
        Ok(id)
    }

    pub fn act(&self, user: i64, id: i64, action: &str, args: Vals) -> Res<String> {
        self.as_user(user, |tx| {
            match tx.run_action(employee::MODEL, action, &[id], &args)? {
                Outcome::Notice(text) => Ok(text),
                other => Ok(format!("{other:?}")),
            }
        })
    }

    pub fn leave_today(&self, user: i64, id: i64) -> Res<String> {
        let today = self.system(|tx| Ok(tx.today()))?;
        self.act(user, id, "leave", vals! { "date" => today })
    }

    pub fn is_active(&self, user: i64) -> Res<bool> {
        self.system(|tx| tx.flag("res.users", user, "active"))
    }

    pub fn second_company(&self) -> Res<i64> {
        self.system(|tx| {
            let currency = tx.find("res.currency", Domain::All)?;
            let vals = vals! { "name" => "다른 회사", "currency_id" => currency };
            tx.create("res.company", vals)
        })
    }
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
}

pub fn is_denied<T: std::fmt::Debug>(result: Res<T>) -> bool {
    matches!(result, Err(Error::Access(_)))
}
