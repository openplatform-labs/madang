/// The value of the one cookie called `name` in a `Cookie` header. Only plain spaces are trimmed: to a browser any other
/// is part of the name, and then someone else could have set it.
pub fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    let mut found = None;
    for pair in header.split(';') {
        let Some((own, value)) = pair.trim_matches([' ', '\t']).split_once('=') else {
            continue;
        };
        if own != name {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(value);
    }
    found
}
