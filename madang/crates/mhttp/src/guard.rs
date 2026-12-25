use crate::head::{Head, Reject};
use crate::request::Method;

/// Refuses requests that a foreign page could make a browser send: a name that only pretends to be ours (DNS rebinding)
/// and a POST without the marks that need our own script (CSRF).
pub fn check(head: &Head, hosts: &[String]) -> Result<(), Reject> {
    let Some(host) = head.headers.get("host") else {
        return Err(Reject::new(400, "no host"));
    };
    let name = host_name(host).ok_or(Reject::new(400, "bad host"))?;
    if !hosts.iter().any(|own| own.eq_ignore_ascii_case(name)) {
        return Err(Reject::new(421, "unknown host"));
    }
    if head.method != Method::Post {
        return Ok(());
    }
    if head.headers.get("x-madang") != Some("1") {
        return Err(Reject::new(403, "no x-madang"));
    }
    if let Some(origin) = head.headers.get("origin")
        && !is_same_origin(origin, host)
    {
        return Err(Reject::new(403, "foreign origin"));
    }
    if !is_json(head.headers.get("content-type").unwrap_or("")) {
        return Err(Reject::new(415, "not json"));
    }
    Ok(())
}

/// `name`, `1.2.3.4` or `[::1]` without the port. The port says nothing about who is asking.
fn host_name(host: &str) -> Option<&str> {
    let split_at_port = if host.ends_with(']') {
        None
    } else {
        host.rsplit_once(':')
    };
    let Some((name, port)) = split_at_port else {
        return Some(host);
    };
    let is_port =
        !port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit());
    is_port.then_some(name)
}

/// The scheme may differ, because a proxy in front may add TLS.
fn is_same_origin(origin: &str, host: &str) -> bool {
    let place = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    place.is_some_and(|place: &str| place.eq_ignore_ascii_case(host))
}

fn is_json(content_type: &str) -> bool {
    let kind = content_type.split(';').next().unwrap_or("");
    kind.trim().eq_ignore_ascii_case("application/json")
}
