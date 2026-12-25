//! JSON pointers, the paths of a data model.

use mbase::Json;

/// A key as one step of a path: `partner/id` becomes `partner~1id`.
pub fn token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Puts a value at a path and makes the objects on the way. `Json::Null` takes the key away, as `updateDataModel` does.
/// An item of an array can be replaced, but not added.
pub fn assign(target: &mut Json, path: &str, value: Json) {
    let steps: Vec<String> = path
        .split('/')
        .skip(1)
        .map(|step| step.replace("~1", "/").replace("~0", "~"))
        .collect();
    if value.is_null()
        && let Some((last, above)) = steps.split_last()
    {
        forget(target, above, last);
        return;
    }
    let mut place = target;
    for step in &steps {
        let next = match place {
            Json::Arr(items) => items.get_mut(step.parse::<usize>().unwrap_or(usize::MAX)),
            other => child(other, step),
        };
        match next {
            Some(next) => place = next,
            None => return,
        }
    }
    *place = value;
}

/// The value of a key, made if needed. What isn't an object becomes one.
fn child<'a>(place: &'a mut Json, key: &str) -> Option<&'a mut Json> {
    if place.as_obj().is_none() {
        *place = Json::Obj(Vec::new());
    }
    let Json::Obj(fields) = place else {
        return None;
    };
    let index = match fields.iter().position(|(name, _)| name == key) {
        Some(index) => index,
        None => {
            fields.push((key.to_string(), Json::Null));
            fields.len().saturating_sub(1)
        }
    };
    fields.get_mut(index).map(|(_, value)| value)
}

fn forget(target: &mut Json, above: &[String], last: &str) {
    let mut place = target;
    for step in above {
        let next = match place {
            Json::Obj(fields) => fields
                .iter_mut()
                .find(|(name, _)| name == step)
                .map(|(_, value)| value),
            Json::Arr(items) => items.get_mut(step.parse::<usize>().unwrap_or(usize::MAX)),
            _ => None,
        };
        match next {
            Some(next) => place = next,
            None => return,
        }
    }
    if let Json::Obj(fields) = place {
        fields.retain(|(name, _)| name != last);
    }
}
