//! A file that is there twice goes out with gzip to whoever takes it.

use mbase::Res;
use mhttp::{Assets, Method, Request};
use std::fs;

#[test]
fn whoever_takes_gzip_gets_it() -> Res<()> {
    let folder = std::env::temp_dir().join(format!("mhttp-packed-{}", std::process::id()));
    let more = folder.join("more");
    fs::create_dir_all(&more)?;
    for (name, text) in [
        ("index.html", "page"),
        ("app.js", "plain"),
        ("app.js.gz", "packed"),
        ("lone.js.gz", "x"),
    ] {
        fs::write(folder.join(name), text)?;
    }
    fs::write(more.join("app.css"), "own")?;
    let text = |path: &std::path::Path| path.to_string_lossy().to_string();
    let assets = Assets::load(&text(&folder))?.with_folder(&text(&more), "/face/")?;
    fs::remove_dir_all(&folder)?;
    let ask = |path: &str, takes: &str, etag: &str| {
        let mut request = Request::new(Method::Get, path, "");
        request.headers.add("Accept-Encoding", takes);
        request.headers.add("If-None-Match", etag);
        assets.respond(&request)
    };
    let tag = |takes: &str| {
        ask("/app.js", takes, "")
            .unwrap()
            .header_value("ETag")
            .unwrap()
            .to_string()
    };
    for (takes, body) in [
        ("gzip, deflate, br", "packed"),
        ("br;q=1, GZIP;q=0.5", "packed"),
        ("gzip;q=0", "plain"),
        ("gzip; q=0.000", "plain"),
        ("br", "plain"),
        ("", "plain"),
    ] {
        let response = ask("/app.js", takes, "").unwrap();
        assert_eq!(response.body(), body.as_bytes(), "{takes}");
        let encoding = (body == "packed").then_some("gzip");
        assert_eq!(response.header_value("Content-Encoding"), encoding);
        assert_eq!(response.header_value("Vary"), Some("Accept-Encoding"));
        assert_eq!(
            response.header_value("Content-Type"),
            Some("text/javascript; charset=utf-8")
        );
    }
    // One form is no proof of the other.
    assert_ne!(tag("gzip"), tag("br"));
    assert_eq!(ask("/app.js", "gzip", &tag("gzip")).unwrap().status(), 304);
    assert_eq!(ask("/app.js", "gzip", &tag("br")).unwrap().status(), 200);
    assert!(ask("/", "gzip", "").unwrap().header_value("Vary").is_none());
    assert_eq!(ask("/face/app.css", "", "").unwrap().body(), b"own");
    for path in ["/app.js.gz", "/lone.js", "/lone.js.gz"] {
        assert!(ask(path, "gzip", "").is_none(), "{path}");
    }
    Ok(())
}
