//! What a customer takes home: the bytes of their evidence with all signatures and keys. `connectors/evidence` checks it without
//! us and without a network.

use super::{MODEL, latest, sign, words};
use crate::key;
use mbase::{Json, Res};
use mkernel::*;

pub const FORMAT: &str = "madang-evidence-file/1";

/// Of these evidences. Whoever asks has made sure that the reader may see them.
pub(crate) fn bundle(tx: &mut Tx, evidence: &[i64]) -> Res<Json> {
    let mut wanted = evidence.to_vec();
    let mut keys: Vec<i64> = Vec::new();
    let mut index = 0;
    // The evidence of a key may be signed with another.
    while let Some(id) = wanted.get(index).copied() {
        for own in sign::told(tx, id)?.1 {
            if !keys.contains(&own) {
                keys.push(own);
                if let Some(of_key) = latest(tx, super::Kind::Key, own)?
                    && !wanted.contains(&of_key)
                {
                    wanted.push(of_key);
                }
            }
        }
        index = index.saturating_add(1);
    }
    let mut numbered = Vec::new();
    for id in wanted {
        numbered.push((tx.int(MODEL, id, "no")?, id));
    }
    numbered.sort_unstable();
    numbered.dedup();
    let mut all = Vec::new();
    for (_, id) in numbered {
        all.push(Json::obj(vec![
            ("text", words(&tx.text(MODEL, id, "text")?)),
            ("hash", words(&tx.text(MODEL, id, "hash")?)),
            ("signatures", sign::told(tx, id)?.0),
        ]));
    }
    let mut told = Vec::new();
    for own in keys {
        let mut one = Vec::new();
        for name in ["owner", "algorithm", "public", "print", "place"] {
            one.push((name, words(&tx.text(key::MODEL, own, name)?)));
        }
        told.push(Json::obj(one));
    }
    Ok(Json::obj(vec![
        ("format", words(FORMAT)),
        ("made", words(&super::utc(tx.now())?)),
        ("evidence", Json::Arr(all)),
        ("keys", Json::Arr(told)),
    ]))
}
