//! Where the data is and how the server listens. A flag wins over its variable, and that over the default.

use mbase::{Error, Res};
use std::net::{IpAddr, Ipv4Addr};

pub const USAGE: &str = "\
사용법: madang [옵션]

  --data 폴더        자료를 두는 폴더. 없으면 만든다. (MADANG_DATA, 기본값 data)
  --assets 폴더      화면 파일이 있는 폴더. (MADANG_ASSETS, 기본값 assets)
  --bind 주소        접속을 받을 IP 주소. (MADANG_BIND, 기본값 127.0.0.1)
  --port 번호        접속을 받을 포트. 0이면 빈 포트를 고른다. (MADANG_PORT, 기본값 8900)
  --host 이름        브라우저에서 접속할 때 쓰는 이름. 여러 번 적을 수 있다. (MADANG_HOSTS, 쉼표로 구분)
  --demo             처음 시작할 때 지어낸 회사의 자료를 넣는다. 쓰던 자료에는 넣지 않는다.
  --stop-with-stdin  표준 입력이 끝나면 하던 요청을 마치고 멈춘다.
  --new-admin-password
                     관리자의 비밀번호를 잊었을 때 쓴다. 새로 만들어 자료 폴더의 admin-password에 적고 끝낸다.
                     서버를 먼저 멈춘다.
  --help             이 도움말을 보인다.

처음 시작할 때 관리자의 비밀번호를 MADANG_ADMIN_PASSWORD에서 읽는다. 없으면 만들어서 자료 폴더의 admin-password에 적는다.
";

const DATA: &str = "data";

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Serve(Config),
    /// A new password for the administrator of this data folder.
    NewPassword(String),
    Help,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub data: String,
    pub assets: String,
    pub bind: IpAddr,
    pub port: u16,
    /// Names of this server besides localhost and the address itself.
    pub hosts: Vec<String>,
    /// Whether a new installation begins with an invented company, to try the program out.
    pub wants_demo: bool,
    pub stops_with_stdin: bool,
}

/// `args` without the name of the program. `var` gives a variable of the environment.
pub fn read<F: Fn(&str) -> Res<Option<String>>>(args: &[String], var: F) -> Res<Wish> {
    let mut found = Texts {
        data: var("MADANG_DATA")?,
        assets: var("MADANG_ASSETS")?,
        bind: var("MADANG_BIND")?,
        port: var("MADANG_PORT")?,
        hosts: Vec::new(),
        wants_demo: false,
        stops_with_stdin: false,
    };
    let mut wants_password = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, joined) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        match (name, &joined) {
            ("--help" | "-h", None) => return Ok(Wish::Help),
            ("--demo", None) => {
                found.wants_demo = true;
                continue;
            }
            ("--stop-with-stdin", None) => {
                found.stops_with_stdin = true;
                continue;
            }
            ("--new-admin-password", None) => {
                wants_password = true;
                continue;
            }
            _ => {}
        }
        let place = found.place(name).ok_or_else(|| {
            refuse(&format!(
                "{arg}: 모르는 옵션입니다. --help로 옵션을 볼 수 있습니다."
            ))
        })?;
        let value = joined.or_else(|| rest.next().cloned());
        let value = value.ok_or_else(|| refuse(&format!("{name} 뒤에 값을 적으십시오.")))?;
        place.set(value);
    }
    if wants_password {
        return Ok(Wish::NewPassword(folder(found.data, DATA)?));
    }
    if found.hosts.is_empty() {
        let names = var("MADANG_HOSTS")?.unwrap_or_default();
        found.hosts = names
            .split(',')
            .map(|name| name.trim().to_string())
            .collect();
        found.hosts.retain(|name| !name.is_empty());
    }
    Ok(Wish::Serve(found.check()?))
}

struct Texts {
    data: Option<String>,
    assets: Option<String>,
    bind: Option<String>,
    port: Option<String>,
    hosts: Vec<String>,
    wants_demo: bool,
    stops_with_stdin: bool,
}

enum Place<'a> {
    One(&'a mut Option<String>),
    Many(&'a mut Vec<String>),
}

impl Place<'_> {
    fn set(self, value: String) {
        match self {
            Place::One(place) => *place = Some(value),
            Place::Many(places) => places.push(value),
        }
    }
}

impl Texts {
    fn place(&mut self, flag: &str) -> Option<Place<'_>> {
        Some(match flag {
            "--data" => Place::One(&mut self.data),
            "--assets" => Place::One(&mut self.assets),
            "--bind" => Place::One(&mut self.bind),
            "--port" => Place::One(&mut self.port),
            "--host" => Place::Many(&mut self.hosts),
            _ => return None,
        })
    }

    fn check(self) -> Res<Config> {
        let bind = match &self.bind {
            None => IpAddr::V4(Ipv4Addr::LOCALHOST),
            Some(text) => text
                .parse()
                .map_err(|_| refuse(&format!("{text}: IP 주소가 아닙니다.")))?,
        };
        let port = match &self.port {
            None => 8900,
            Some(text) => text
                .parse()
                .map_err(|_| refuse(&format!("{text}: 포트 번호가 아닙니다.")))?,
        };
        if let Some(name) = self.hosts.iter().find(|name| !is_name(name)) {
            return Err(refuse(&format!(
                "{name}: 접속할 이름만 적으십시오. http://나 포트는 쓰지 않습니다."
            )));
        }
        // Every name but these would be refused, and nobody could tell why.
        if bind.is_unspecified() && self.hosts.is_empty() {
            return Err(refuse(&format!(
                "{bind}(으)로 열 때에는 브라우저에서 쓸 이름이나 주소를 --host로 알려 주십시오."
            )));
        }
        Ok(Config {
            data: folder(self.data, DATA)?,
            assets: folder(self.assets, "assets")?,
            bind,
            port,
            hosts: self.hosts,
            wants_demo: self.wants_demo,
            stops_with_stdin: self.stops_with_stdin,
        })
    }
}

fn folder(text: Option<String>, usual: &str) -> Res<String> {
    match text {
        None => Ok(usual.to_string()),
        Some(text) if text.trim().is_empty() => Err(refuse("폴더 이름이 비어 있습니다.")),
        Some(text) => Ok(text),
    }
}

/// A host name, an IPv4 address, or an IPv6 address in brackets.
fn is_name(name: &str) -> bool {
    let address = name.strip_prefix('[').and_then(|it| it.strip_suffix(']'));
    if let Some(address) = address {
        return address.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let fits = |letter: char| letter.is_ascii_alphanumeric() || ".-_".contains(letter);
    !name.is_empty() && name.chars().all(fits)
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
