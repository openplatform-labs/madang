//! The kernel of Madang: modules declare models, and the kernel keeps their records, computes what follows from them,
//! and checks who may do what. `GUIDE.md` shows how to write a module.

mod build;
mod crew;
mod db;
mod def;
mod disk;
mod domain;
mod store;
mod system;
mod tx;
mod vals;
mod value;

pub use db::Db;
pub use def::automation::Automation;
pub use def::offer::{Arg, ArgKind, Gives, Offer, OfferFn};
pub use def::receiver::{Part, PartKind, ReceiveFn, Receiver};
pub use def::script;
pub use def::service::{Service, ServiceFn};
pub use def::tally::Tally;
pub use def::{
    Access, Action, Builder, Field, FieldDef, Kind, ModelBuilder, ModelDef, Outcome, Registry,
    Sequence, boolean, choice, date, datetime, decimal, integer, many2many, many2one, money,
    multiline, one2many, related, text,
};
pub use disk::{Fault, Home, Twin};
pub use domain::{
    Domain, Op, Operand, Path, field, in_my_companies, in_my_companies_or_shared, me, my_companies,
    my_company, now, this, today,
};
pub use mpg::Place as PostgresPlace;
pub use mpg::testing::Base as PostgresForTests;
pub use tx::{
    Activity, Channel, Close, Closed, Ctx, Decide, Doubt, Draft, DraftLine, DraftState, DraftText,
    End, Extra, ExtraKind, ExtraTest, Goods, Group, Held, Letter, LogChange, LogEntry, Message,
    News, Note, Order, Parcel, ParcelKind, Query, Received, Record, Savepoint, Sending, Sent,
    Settle, State, Task, Told, ToldLetter, Tx, Way, Written, claimed_connection,
};
pub use vals::{Cmd, Input, Vals};
pub use value::Value;
