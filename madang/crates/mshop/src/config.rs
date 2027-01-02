//! How the program is started.

use mbase::{Error, Res};
use std::path::Path;

pub const USAGE: &str = "사용법: madang_shop [옵션]

  --port 번호        고객의 브라우저를 받을 포트. 이 컴퓨터에서만 부를 수 있다. 0이면 빈 포트를 고른다. (기본값 8910)
  --madang-port 번호 마당의 --commerce-port. 마당이 다른 컴퓨터에 있으면 SSH 터널의 이쪽 포트를 적는다. (기본값 8903)
  --code 표          마당의 '고객 사이트' 화면에 적힌 사이트의 표. 꼭 적는다. 그 사이트의 판매 채널만 열린다.
  --web 폴더         화면 파일이 있는 폴더. (기본값 shop)
  --face 폴더        회사의 모양이 있는 폴더. 안의 face/와 screens/에 있는 것만 바뀐다.
  --site 주소        앞에 HTTPS 프록시를 둘 때 고객이 여는 주소. 예: https://shop.example.com
                     이때만 X-Forwarded-For의 마지막 주소를 고객의 주소로 믿는다.
  --stop-with-stdin  표준 입력이 끝나면 하던 요청을 마치고 멈춘다.
  --help             이 도움말을 보인다.
";

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Serve(Config),
    Help,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub port: u16,
    /// Where the port for customers of Madang is.
    pub madang: u16,
    /// Which site of Madang this is.
    pub code: String,
    pub web: String,
    pub face: Option<String>,
    /// The name in `--site`. Then there is a proxy in front.
    pub host: Option<String>,
    pub is_https: bool,
    pub stops_with_stdin: bool,
}

impl Config {
    /// A folder inside that of the company, if it is there.
    pub fn face_part(&self, name: &str) -> Option<String> {
        let folder = format!("{}/{name}", self.face.as_deref()?);
        Path::new(&folder).is_dir().then_some(folder)
    }
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// `args` without the name of the program.
pub fn read(args: &[String]) -> Res<Wish> {
    let mut config = Config {
        port: 8910,
        madang: 8903,
        code: String::new(),
        web: "shop".to_string(),
        face: None,
        host: None,
        is_https: false,
        stops_with_stdin: false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, joined) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        match (name, &joined) {
            ("--help" | "-h", None) => return Ok(Wish::Help),
            ("--stop-with-stdin", None) => {
                config.stops_with_stdin = true;
                continue;
            }
            ("--port" | "--madang-port" | "--code" | "--web" | "--face" | "--site", _) => {}
            _ => {
                return Err(refuse(&format!(
                    "{arg}: 모르는 옵션입니다. --help로 옵션을 볼 수 있습니다."
                )));
            }
        }
        let value = joined.or_else(|| rest.next().cloned());
        let value = value.ok_or_else(|| refuse(&format!("{name} 뒤에 값을 적으십시오.")))?;
        match name {
            "--port" => config.port = port(name, &value)?,
            "--madang-port" => config.madang = port(name, &value)?,
            "--code" => config.code = code(&value)?,
            "--web" => config.web = value,
            "--face" => {
                if !Path::new(&value).is_dir() {
                    return Err(refuse(&format!("{value}: 폴더가 없습니다.")));
                }
                config.face = Some(value);
            }
            _ => (config.host, config.is_https) = site(&value)?,
        }
    }
    if config.code.is_empty() {
        return Err(refuse(
            "--code 뒤에 사이트의 표를 적으십시오. 마당의 '고객 사이트' 화면에 있습니다.",
        ));
    }
    Ok(Wish::Serve(config))
}

/// It goes into a header.
fn code(text: &str) -> Res<String> {
    if text.is_empty() || text.len() > 64 || !text.chars().all(|it| it.is_ascii_alphanumeric()) {
        return Err(refuse(&format!("--code {text}: 사이트의 표가 아닙니다.")));
    }
    Ok(text.to_string())
}

fn port(name: &str, text: &str) -> Res<u16> {
    text.parse()
        .map_err(|_| refuse(&format!("{name} {text}: 포트 번호가 아닙니다.")))
}

/// The name in an address, and whether it is one with HTTPS.
fn site(text: &str) -> Res<(Option<String>, bool)> {
    let bad = || refuse(&format!("--site {text}: https://이름 처럼 적으십시오."));
    let (is_https, rest) = match text.split_once("://") {
        Some(("https", rest)) => (true, rest),
        Some(("http", rest)) => (false, rest),
        _ => return Err(bad()),
    };
    let place = rest.strip_suffix('/').unwrap_or(rest);
    let name = place.split_once(':').map_or(place, |(name, _)| name);
    let is_plain = |it: char| it.is_ascii_alphanumeric() || matches!(it, '.' | '-');
    if name.is_empty() || !name.chars().all(is_plain) {
        return Err(bad());
    }
    Ok((Some(name.to_ascii_lowercase()), is_https))
}
