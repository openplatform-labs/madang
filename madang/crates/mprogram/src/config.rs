//! Where the data is and how the server listens. A flag wins over its variable, and that over the default.

use mbase::{Error, Res};
use mpackage::market::list::{Spot, is_word, version};
use mpackage::market::make;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// What follows the name of the program.
pub const USAGE: &str = " [옵션]

  --data 폴더        자료를 두는 폴더. 없으면 만든다. (MADANG_DATA, 기본값 data)
  --database 주소    자료를 폴더의 파일 대신 PostgreSQL에 둔다. postgres://사용자@127.0.0.1:5432/이름 (MADANG_DATABASE)
                     암호화하지 않으므로 이 컴퓨터의 주소만 쓸 수 있다. 자료 폴더도 여전히 있어야 한다.
  --database-password-file 파일
                     그 비밀번호가 적힌 파일. (MADANG_DATABASE_PASSWORD_FILE, 비밀번호 자체는 MADANG_DATABASE_PASSWORD)
  --move-to-postgres 파일에 있는 자료를 --database의 빈 데이터베이스로 옮기고 끝낸다. 서버를 먼저 멈춘다.
  --move-to-files    --database에 있는 자료를 자료 폴더의 파일로 옮기고 끝낸다. 서버를 먼저 멈춘다.
  --check-data       자료를 모두 읽어 계산과 제약이 맞는지 확인하고 끝낸다. 서버를 먼저 멈춘다.
  --after-restore    백업을 되돌린 뒤 처음 켜기 전에 한 번 한다. 모든 연결 프로그램의 토큰을 없애고, 백업 때 보내지 않았던 것이
                     저절로 나가지 않게 한 다음 끝낸다. 백업에는 그 뒤에 없앤 토큰이 살아 있다.
  --assets 폴더      화면 파일이 있는 폴더. (MADANG_ASSETS, 기본값 assets)
  --bind 주소        접속을 받을 IP 주소. (MADANG_BIND, 기본값 127.0.0.1)
  --port 번호        접속을 받을 포트. 0이면 빈 포트를 고른다. (MADANG_PORT, 기본값 8900)
  --host 이름        브라우저에서 접속할 때 쓰는 이름. 여러 번 적을 수 있다. (MADANG_HOSTS, 쉼표로 구분)
  --admin-bind 주소  관리 창구가 접속을 받을 IP 주소. (MADANG_ADMIN_BIND, 기본값 127.0.0.1)
  --admin-port 번호  관리 창구의 포트. (MADANG_ADMIN_PORT, 기본값 8901)
  --admin-host 이름  관리 창구에 접속할 때 쓰는 이름. (MADANG_ADMIN_HOSTS, 쉼표로 구분)
  --office-url 주소  브라우저에서 업무 창구를 여는 주소. 관리 창구의 사용자 메뉴에 나온다. (MADANG_OFFICE_URL)
  --admin-url 주소   브라우저에서 관리 창구를 여는 주소. 업무 창구에서 관리자의 사용자 메뉴에 나온다. (MADANG_ADMIN_URL)
  --no-admin         관리 창구를 열지 않는다.
  --api-port 번호    바깥 연결 프로그램이 부르는 포트를 연다. 적지 않으면 열지 않는다. 이 컴퓨터에서만 부를 수 있고, 다른
                     컴퓨터의 프로그램은 SSH 터널로 온다. (MADANG_API_PORT)
  --commerce-port 번호
                     고객 사이트의 프로그램이 부르는 포트를 연다. 적지 않으면 열지 않는다. 이 컴퓨터에서만 부를 수 있다.
                     (MADANG_COMMERCE_PORT)
  --demo             처음 시작할 때 지어낸 회사의 자료를 넣는다. 쓰던 자료에는 넣지 않는다.
  --approve-module 이름:SHA-256
                     자료 폴더의 modules/이름.mod나 이름.madang을 허락하고 시작한다. 여러 번 적을 수 있다. 허락하지 않은 파일은
                     쓰지 않고, 필요한 권한과 여기에 적을 값을 시작할 때 보인다.
  --bundle-module 폴더
                     폴더로 만든 모듈을 묶음 하나로 만들고 끝낸다. 먼저 넣을 때와 같은 검사를 한다.
  --output 파일      묶음을 적을 곳. 이름은 .madang으로 끝난다. 있던 파일은 바뀐다.
  --with-module 파일
                     묶을 모듈이 기대는 다른 모듈의 파일. 검사할 때만 쓴다. 여러 번 적을 수 있다.
  --make-store 폴더
                     폴더의 modules에 있는 모듈로 스토어의 목록 store.json을 만들거나 고치고 끝낸다.
  --check-store 폴더
                     store.json이 파일과 맞는지 보고 끝낸다. 아무것도 적지 않는다.
  --store-name 이름, --store-title 제목
                     새 스토어의 이름(영문 소문자)과 제목. 제목은 나중에 바꿀 수 있다.
  --from 소유자/저장소@커밋:경로=파일
                     다른 저장소에 있는 모듈. 파일은 거기서 받아 둔 것이다. 여러 번 적을 수 있다.
  --withdraw 제작자/이름@버전=까닭
                     낸 버전을 거둬들인다. 여러 번 적을 수 있다.
  --stop-with-stdin  표준 입력이 끝나면 하던 요청을 마치고 멈춘다.
  --new-admin-password
                     관리자의 비밀번호를 잊었을 때 쓴다. 새로 만들어 자료 폴더의 admin-password에 적고 끝낸다.
                     서버를 먼저 멈춘다.
  --help             이 도움말을 보인다.

처음 시작할 때 관리자의 비밀번호를 MADANG_ADMIN_PASSWORD에서 읽는다. 없으면 만들어서 자료 폴더의 admin-password에 적는다.
";

const DATA: &str = "data";
const PORT: u16 = 8900;
const ADMIN_PORT: u16 = 8901;

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Serve(Box<Config>),
    /// A new password for the administrator of this data folder.
    NewPassword(Data),
    /// Something with the data while nobody works with it.
    Tend(Data, Chore),
    Bundle(Bundle),
    /// The list of a store.
    Store(make::Wish),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Chore {
    MoveToPostgres,
    MoveToFiles,
    Check,
    /// Makes sure that nothing from before the backup opens or sends anything.
    AfterRestore,
}

/// The data folder, and where the records are if not in there.
#[derive(Debug, Clone, PartialEq)]
pub struct Data {
    pub folder: String,
    pub database: Option<Database>,
}

/// A database of PostgreSQL on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Database {
    pub address: SocketAddr,
    pub user: String,
    pub name: String,
    pub password_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub data: Data,
    pub assets: String,
    /// Where the daily work is done.
    pub office: Door,
    /// Where the administration is, unless it stays closed. It never follows the options of the office: whoever opens that
    /// to others hasn't opened this.
    pub admin: Option<Door>,
    /// Where connectors call, unless it stays closed. Only this computer reaches it.
    pub api: Option<Door>,
    /// Where the program in front of the customers calls, unless it stays closed. Only this computer reaches it, and no
    /// option changes that.
    pub commerce: Option<Door>,
    /// Whether a new installation begins with an invented company, to try the program out.
    pub wants_demo: bool,
    pub stops_with_stdin: bool,
    /// The modules that the administrator allows with this start: name and SHA-256 of the file.
    pub approved: Vec<(String, String)>,
}

/// A module to make one file of.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub folder: String,
    pub to: String,
    /// The files of the modules that it needs.
    pub others: Vec<String>,
}

/// An address to listen at.
#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    pub bind: IpAddr,
    pub port: u16,
    /// Names of this server besides localhost and the address itself.
    pub hosts: Vec<String>,
    /// What a browser opens to come here, for the link at the other channel. The program can't know it: a proxy or a tunnel
    /// may stand before it.
    pub url: Option<String>,
}

/// `args` without the name of the program. `var` gives a variable of the environment.
pub fn read<F: Fn(&str) -> Res<Option<String>>>(args: &[String], var: F) -> Res<Wish> {
    let mut found = Texts {
        data: var("MADANG_DATA")?,
        database: var("MADANG_DATABASE")?,
        password_file: var("MADANG_DATABASE_PASSWORD_FILE")?,
        assets: var("MADANG_ASSETS")?,
        office: DoorTexts {
            bind: var("MADANG_BIND")?,
            port: var("MADANG_PORT")?,
            url: var("MADANG_OFFICE_URL")?,
            hosts: Vec::new(),
        },
        admin: DoorTexts {
            bind: var("MADANG_ADMIN_BIND")?,
            port: var("MADANG_ADMIN_PORT")?,
            url: var("MADANG_ADMIN_URL")?,
            hosts: Vec::new(),
        },
        api_port: var("MADANG_API_PORT")?,
        commerce_port: var("MADANG_COMMERCE_PORT")?,
        has_admin: true,
        wants_demo: false,
        stops_with_stdin: false,
        approved: Vec::new(),
        bundle: None,
        output: None,
        others: Vec::new(),
        store: StoreTexts::default(),
    };
    let mut wants_password = false;
    let mut chore = None;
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
            ("--no-admin", None) => {
                found.has_admin = false;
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
            (
                "--move-to-postgres" | "--move-to-files" | "--check-data" | "--after-restore",
                None,
            ) => {
                let wanted = match name {
                    "--move-to-postgres" => Chore::MoveToPostgres,
                    "--move-to-files" => Chore::MoveToFiles,
                    "--after-restore" => Chore::AfterRestore,
                    _ => Chore::Check,
                };
                if chore.is_some_and(|other| other != wanted) {
                    return Err(refuse(&format!("{name}: 한 번에 한 가지만 하십시오.")));
                }
                chore = Some(wanted);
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
        return Ok(Wish::NewPassword(found.data()?));
    }
    if let Some(chore) = chore {
        let data = found.data()?;
        let is_move = matches!(chore, Chore::MoveToPostgres | Chore::MoveToFiles);
        if is_move && data.database.is_none() {
            return Err(refuse("옮길 때에는 --database를 함께 적으십시오."));
        }
        return Ok(Wish::Tend(data, chore));
    }
    if let Some(wish) = found.store.check()? {
        return Ok(Wish::Store(wish));
    }
    match (found.bundle.take(), found.output.take()) {
        (Some(folder), Some(to)) => {
            let others = found.others;
            return Ok(Wish::Bundle(Bundle { folder, to, others }));
        }
        (None, None) if found.others.is_empty() => {}
        _ => {
            return Err(refuse(
                "--bundle-module과 --output을 함께 적으십시오. --with-module은 그때만 씁니다.",
            ));
        }
    }
    if found.office.hosts.is_empty() {
        found.office.hosts = names(var("MADANG_HOSTS")?);
    }
    if found.admin.hosts.is_empty() {
        found.admin.hosts = names(var("MADANG_ADMIN_HOSTS")?);
    }
    Ok(Wish::Serve(Box::new(found.check()?)))
}

fn names(list: Option<String>) -> Vec<String> {
    let list = list.unwrap_or_default();
    let names = list.split(',').map(|name| name.trim().to_string());
    names.filter(|name| !name.is_empty()).collect()
}

struct Texts {
    data: Option<String>,
    database: Option<String>,
    password_file: Option<String>,
    assets: Option<String>,
    office: DoorTexts,
    admin: DoorTexts,
    api_port: Option<String>,
    commerce_port: Option<String>,
    has_admin: bool,
    wants_demo: bool,
    stops_with_stdin: bool,
    approved: Vec<String>,
    bundle: Option<String>,
    output: Option<String>,
    others: Vec<String>,
    store: StoreTexts,
}

#[derive(Default)]
struct StoreTexts {
    make: Option<String>,
    look: Option<String>,
    name: Option<String>,
    title: Option<String>,
    from: Vec<String>,
    withdraw: Vec<String>,
}

struct DoorTexts {
    bind: Option<String>,
    port: Option<String>,
    url: Option<String>,
    hosts: Vec<String>,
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
            "--database" => Place::One(&mut self.database),
            "--database-password-file" => Place::One(&mut self.password_file),
            "--assets" => Place::One(&mut self.assets),
            "--bind" => Place::One(&mut self.office.bind),
            "--approve-module" => Place::Many(&mut self.approved),
            "--bundle-module" => Place::One(&mut self.bundle),
            "--output" => Place::One(&mut self.output),
            "--with-module" => Place::Many(&mut self.others),
            "--make-store" => Place::One(&mut self.store.make),
            "--check-store" => Place::One(&mut self.store.look),
            "--store-name" => Place::One(&mut self.store.name),
            "--store-title" => Place::One(&mut self.store.title),
            "--from" => Place::Many(&mut self.store.from),
            "--withdraw" => Place::Many(&mut self.store.withdraw),
            "--port" => Place::One(&mut self.office.port),
            "--host" => Place::Many(&mut self.office.hosts),
            "--office-url" => Place::One(&mut self.office.url),
            "--admin-url" => Place::One(&mut self.admin.url),
            "--admin-bind" => Place::One(&mut self.admin.bind),
            "--admin-port" => Place::One(&mut self.admin.port),
            "--api-port" => Place::One(&mut self.api_port),
            "--commerce-port" => Place::One(&mut self.commerce_port),
            "--admin-host" => Place::Many(&mut self.admin.hosts),
            _ => return None,
        })
    }

    fn data(&mut self) -> Res<Data> {
        let file = self.password_file.take();
        let database = self.database.take();
        let database = database.filter(|text| !text.trim().is_empty());
        Ok(Data {
            folder: folder(self.data.take(), DATA)?,
            database: database.map(|text| server(&text, file)).transpose()?,
        })
    }

    fn check(mut self) -> Res<Config> {
        let data = self.data()?;
        let office = self.office.check(PORT, "--host")?;
        let admin = if self.has_admin {
            Some(self.admin.check(ADMIN_PORT, "--admin-host")?)
        } else {
            None
        };
        // With different addresses the system might even allow it, and which one answers would be a matter of luck.
        if let Some(admin) = &admin
            && admin.port == office.port
            && admin.port != 0
        {
            return Err(refuse(&format!(
                "{}: 업무 창구와 관리 창구의 포트가 같습니다. --port나 --admin-port를 바꾸십시오.",
                admin.port
            )));
        }
        let api = match self.api_port.take() {
            Some(port) => Some(DoorTexts::own(port).check(0, "")?),
            None => None,
        };
        if let Some(api) = &api
            && api.port != 0
            && (api.port == office.port || admin.as_ref().is_some_and(|it| it.port == api.port))
        {
            return Err(refuse(&format!(
                "{}: 바깥 연결의 포트가 다른 창구와 같습니다. --api-port를 바꾸십시오.",
                api.port
            )));
        }
        let commerce = match self.commerce_port.take() {
            Some(port) => Some(DoorTexts::own(port).check(0, "")?),
            None => None,
        };
        let others = [Some(&office), admin.as_ref(), api.as_ref()];
        if let Some(commerce) = &commerce
            && commerce.port != 0
            && others.iter().flatten().any(|it| it.port == commerce.port)
        {
            return Err(refuse(&format!(
                "{}: 커머스 창구의 포트가 다른 창구와 같습니다. --commerce-port를 바꾸십시오.",
                commerce.port
            )));
        }
        let mut approved = Vec::new();
        for text in &self.approved {
            approved.push(approval(text)?);
        }
        Ok(Config {
            data,
            assets: folder(self.assets, "assets")?,
            office,
            admin,
            api,
            commerce,
            wants_demo: self.wants_demo,
            stops_with_stdin: self.stops_with_stdin,
            approved,
        })
    }
}

impl StoreTexts {
    fn check(&mut self) -> Res<Option<make::Wish>> {
        let only_looks = self.look.is_some();
        let has_more = self.name.is_some() || self.title.is_some() || !self.withdraw.is_empty();
        let folder = match (self.make.take(), self.look.take()) {
            (Some(folder), None) => folder,
            (None, Some(folder)) if !has_more => folder,
            (None, None) if !has_more && self.from.is_empty() => return Ok(None),
            _ => {
                return Err(refuse(
                    "--make-store나 --check-store 하나만 적으십시오. 이름, 제목, 거둬들임은 --make-store에만 씁니다.",
                ));
            }
        };
        let mut wish = make::Wish {
            folder,
            name: self.name.take(),
            title: self.title.take(),
            only_looks,
            ..make::Wish::default()
        };
        if let Some(name) = wish.name.as_ref().filter(|name| !is_word(name)) {
            return Err(refuse(&format!(
                "{name}: 스토어의 이름은 영문 소문자, 숫자, _로 적으십시오."
            )));
        }
        for text in &self.from {
            wish.from.push(origin(text)?);
        }
        for text in &self.withdraw {
            wish.withdraw.push(withdrawal(text)?);
        }
        Ok(Some(wish))
    }
}

fn origin(text: &str) -> Res<(Spot, String)> {
    let parts = text.split_once('@').and_then(|(repository, rest)| {
        let (commit, rest) = rest.split_once(':')?;
        let (path, file) = rest.split_once('=')?;
        Some((repository, commit, path, file))
    });
    let Some((repository, commit, path, file)) = parts else {
        return Err(refuse(&format!(
            "{text}: --from에는 소유자/저장소@커밋:경로=파일을 적으십시오."
        )));
    };
    Ok((Spot::other(repository, commit, path)?, file.to_string()))
}

fn withdrawal(text: &str) -> Res<(String, String, String)> {
    let parts = text.split_once('=').and_then(|(which, why)| {
        let (name, version) = which.split_once('@')?;
        Some((name, version, why.trim()))
    });
    match parts {
        Some((name, number, why)) if !why.is_empty() => {
            Ok((name.to_string(), version(number)?, why.to_string()))
        }
        _ => Err(refuse(&format!(
            "{text}: --withdraw에는 제작자/이름@버전=까닭을 적으십시오."
        ))),
    }
}

impl DoorTexts {
    /// A port on this computer alone.
    fn own(port: String) -> DoorTexts {
        DoorTexts {
            bind: None,
            port: Some(port),
            url: None,
            hosts: Vec::new(),
        }
    }

    /// `flag` is the option for its names.
    fn check(self, usual_port: u16, flag: &str) -> Res<Door> {
        let bind = match &self.bind {
            None => IpAddr::V4(Ipv4Addr::LOCALHOST),
            Some(text) => text
                .parse()
                .map_err(|_| refuse(&format!("{text}: IP 주소가 아닙니다.")))?,
        };
        let port = match &self.port {
            None => usual_port,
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
                "{bind}(으)로 열 때에는 브라우저에서 쓸 이름이나 주소를 {flag}로 알려 주십시오."
            )));
        }
        if let Some(url) = self.url.as_ref().filter(|url| !is_url(url)) {
            return Err(refuse(&format!(
                "{url}: http://나 https://로 시작하는 주소를 적으십시오."
            )));
        }
        Ok(Door {
            bind,
            port,
            url: self.url,
            hosts: self.hosts,
        })
    }
}

fn server(text: &str, password_file: Option<String>) -> Res<Database> {
    // The text isn't repeated: there may be a password in it.
    let wrong = || {
        refuse(
            "--database에는 postgres://사용자@127.0.0.1:5432/이름을 적으십시오. 비밀번호는 여기에 적지 않습니다. \
             이름은 영문, 숫자, _, -로 되어 있어야 합니다.",
        )
    };
    let rest = text.strip_prefix("postgres://");
    let rest = rest.or_else(|| text.strip_prefix("postgresql://"));
    let (user, rest) = rest.and_then(|it| it.split_once('@')).ok_or_else(wrong)?;
    let (server, name) = rest.split_once('/').ok_or_else(wrong)?;
    let is_plain = |word: &str| {
        let fits = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
        !word.is_empty() && word.chars().all(fits)
    };
    if !is_plain(user) || !is_plain(name) {
        return Err(wrong());
    }
    let server = server.replacen("localhost", "127.0.0.1", 1);
    let address: SocketAddr = match server.parse() {
        Ok(address) => address,
        Err(_) => format!("{server}:5432").parse().map_err(|_| wrong())?,
    };
    if !address.ip().is_loopback() {
        return Err(refuse(&format!(
            "{address}: 암호화하지 않으므로 이 컴퓨터의 PostgreSQL에만 연결합니다. 다른 컴퓨터에 있으면 SSH 터널로 이으십시오."
        )));
    }
    Ok(Database {
        address,
        user: user.to_string(),
        name: name.to_string(),
        password_file,
    })
}

fn folder(text: Option<String>, usual: &str) -> Res<String> {
    match text {
        None => Ok(usual.to_string()),
        Some(text) if text.trim().is_empty() => Err(refuse("폴더 이름이 비어 있습니다.")),
        Some(text) => Ok(text),
    }
}

/// The SHA-256 stands there so that the file that is allowed is the one whose permissions were shown.
fn approval(text: &str) -> Res<(String, String)> {
    let is_sum = |sum: &str| sum.len() == 64 && sum.chars().all(|it: char| it.is_ascii_hexdigit());
    match text.split_once(':') {
        Some((name, sum)) if !name.is_empty() && is_sum(sum) => {
            Ok((name.to_string(), sum.to_ascii_lowercase()))
        }
        _ => Err(refuse(&format!(
            "{text}: --approve-module에는 이름:SHA-256을 적으십시오. 허락 없이 시작하면 적을 값이 보입니다."
        ))),
    }
}

/// It becomes a link, so nothing else may pass, such as a script.
fn is_url(url: &str) -> bool {
    let rest = url.strip_prefix("https://");
    let rest = rest.or_else(|| url.strip_prefix("http://")).unwrap_or("");
    let is_plain = |letter: char| letter.is_ascii_graphic() && !"\"'<>\\".contains(letter);
    !rest.is_empty() && !rest.starts_with('/') && rest.chars().all(is_plain)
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
