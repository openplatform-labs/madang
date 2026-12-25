//! Sales teams. A document belongs to the team of the person who looks after it.

use crate::{MANAGER, OWN, SETUP, sellers};
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

pub const MODEL: &str = "crm.team";
/// What `of` reads. A computation that calls it adds them to its `reads`.
pub const READS: &[&str] = &[MODEL];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "영업팀")
        .field("name", text("이름").required())
        .field("sequence", integer("순서").default(10))
        .field("user_id", many2one("팀장", "res.users").limit_to(sellers()))
        .field(
            "member_ids",
            many2many("팀원", "res.users").limit_to(sellers()),
        )
        .field(
            "company_id",
            many2one("회사", "res.company").help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("active", boolean("사용").default(true))
        .order("sequence, name, id")
        .unique(
            &["name", "company_id"],
            "'이름'이 같은 영업팀이 이미 있습니다.",
        )
        .constraint(&["user_id", "member_ids", "company_id"], check_people)
        .permit(OWN, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("crm.team", make_first)
}

fn make_first(tx: &mut Tx) -> Res<()> {
    tx.create(MODEL, vals! { "name" => "영업팀" })?;
    Ok(())
}

/// The team for a document of this user: the one that the user is in, or leads, or else the only team of the company.
pub fn of(tx: &mut Tx, user: Option<i64>, company: Option<i64>) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        let theirs = field("company_id")
            .is_empty()
            .or(field("company_id").eq(company));
        let teams = tx.search(MODEL, theirs)?;
        if let Some(user) = user {
            for team in &teams {
                if tx.links(MODEL, *team, "member_ids")?.contains(&user) {
                    return Ok(Some(*team));
                }
            }
            for team in &teams {
                if tx.link(MODEL, *team, "user_id")? == Some(user) {
                    return Ok(Some(*team));
                }
            }
        }
        Ok(match teams.as_slice() {
            [only] => Some(*only),
            _ => None,
        })
    })
}

fn check_people(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(company) = tx.link(MODEL, *id, "company_id")? else {
            continue;
        };
        let mut people = tx.links(MODEL, *id, "member_ids")?;
        people.extend(tx.link(MODEL, *id, "user_id")?);
        for person in people {
            if !works_in(tx, person, company)? {
                let name = tx.label("res.users", person)?;
                return Err(Error::Invalid(format!(
                    "{name} 님은 이 팀의 회사에서 일하지 않습니다. 사용자의 '일하는 회사'를 먼저 확인하십시오."
                )));
            }
        }
    }
    Ok(())
}

/// Whether a person could open the documents of this company.
pub(crate) fn works_in(tx: &mut Tx, user: i64, company: i64) -> Res<bool> {
    Ok(tx
        .links("res.users", user, "company_ids")?
        .contains(&company))
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "영업팀")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "user_id", "member_ids"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 영업팀")
            .empty("영업팀이 없습니다."),
    );
    s.form(
        FormView::new(MODEL).section(
            Section::new("main", "영업팀")
                .fields(&["name", "user_id"])
                .item(Item::new("member_ids").wide())
                .fields(&["company_id", "sequence"]),
        ),
    );
}
