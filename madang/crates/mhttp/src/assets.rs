use crate::request::{Method, Request};
use crate::response::Response;
use mbase::crypto::{sha256, to_hex};
use mbase::platform::log;
use mbase::{Error, Res};
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

const MAX_DEPTH: usize = 8;

#[derive(Debug)]
struct Asset {
    content_type: &'static str,
    etag: String,
    bytes: Arc<Vec<u8>>,
}

/// The files of a folder, read once. A request can only name a file that is in this list, so no path reaches the disk.
#[derive(Debug, Default)]
pub struct Assets {
    by_path: BTreeMap<String, Asset>,
}

impl Assets {
    /// Without any file: everything goes to the application.
    pub fn none() -> Assets {
        Assets::default()
    }

    /// Hidden files and links are left out, and so are files of an unknown type, with a warning.
    pub fn load(folder: &str) -> Res<Assets> {
        let mut assets = Assets::default();
        assets.read_folder(folder, "/", 0)?;
        if !assets.by_path.contains_key("/index.html") {
            return Err(Error::Invalid(format!("{folder}에 index.html이 없습니다.")));
        }
        Ok(assets)
    }

    /// Makes the file `name` the page at `/`. Every other page is left out, so that a server shows only its own.
    pub fn with_page(mut self, name: &str) -> Res<Assets> {
        let page = self.by_path.remove(&format!("/{name}"));
        let page = page.ok_or_else(|| Error::Invalid(format!("화면 폴더에 {name}이 없습니다.")))?;
        self.by_path.retain(|path, _| !path.ends_with(".html"));
        self.by_path.insert("/index.html".to_string(), page);
        Ok(self)
    }

    fn read_folder(&mut self, folder: &str, prefix: &str, depth: usize) -> Res<()> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid(format!("{prefix} 폴더가 너무 깊습니다.")));
        }
        let failed = |error: std::io::Error| Error::Storage(format!("{folder}: {error}"));
        for entry in fs::read_dir(folder).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let kind = entry.file_type().map_err(failed)?;
            let Ok(name) = entry.file_name().into_string() else {
                log(
                    "warn",
                    &format!("an asset in {prefix} left out: its name is not UTF-8"),
                );
                continue;
            };
            let path = format!("{prefix}{name}");
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let deeper = depth.saturating_add(1);
                self.read_folder(&format!("{folder}/{name}"), &format!("{path}/"), deeper)?;
            } else if let Some(content_type) = content_type(&name) {
                let bytes = fs::read(entry.path()).map_err(failed)?;
                self.add(path, content_type, bytes);
            } else {
                log("warn", &format!("asset {path} left out: unknown type"));
            }
        }
        Ok(())
    }

    fn add(&mut self, path: String, content_type: &'static str, bytes: Vec<u8>) {
        let hash = to_hex(&sha256(&bytes));
        let asset = Asset {
            content_type,
            etag: format!("\"{}\"", hash.get(..32).unwrap_or(&hash)),
            bytes: Arc::new(bytes),
        };
        self.by_path.insert(path, asset);
    }

    /// `None` if no file has this path. `/` is `/index.html`.
    pub fn respond(&self, request: &Request) -> Option<Response> {
        if request.method != Method::Get {
            return None;
        }
        let path = if request.path == "/" {
            "/index.html"
        } else {
            request.path.as_str()
        };
        let asset = self.by_path.get(path)?;
        let response = if has_etag(request.header("if-none-match").unwrap_or(""), &asset.etag) {
            Response::not_modified()
        } else {
            Response::shared(asset.content_type, Arc::clone(&asset.bytes))
        };
        // `no-cache` lets the browser keep the file but ask each time, so an update shows at once.
        Some(
            response
                .header("ETag", &asset.etag)
                .header("Cache-Control", "no-cache"),
        )
    }
}

fn has_etag(wanted: &str, etag: &str) -> bool {
    wanted.split(',').any(|one: &str| {
        let one = one.trim();
        one == "*" || one.strip_prefix("W/").unwrap_or(one) == etag
    })
}

fn content_type(name: &str) -> Option<&'static str> {
    let (_, extension) = name.rsplit_once('.')?;
    match extension {
        "html" => Some("text/html; charset=utf-8"),
        "css" => Some("text/css; charset=utf-8"),
        "js" => Some("text/javascript; charset=utf-8"),
        "json" | "map" => Some("application/json"),
        "txt" => Some("text/plain; charset=utf-8"),
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "ico" => Some("image/x-icon"),
        "woff2" => Some("font/woff2"),
        _ => None,
    }
}
