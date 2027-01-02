# mhttp API

`use mhttp::{Assets, Config, Handler, Headers, LoginGuard, Method, Request, Response, Server, Session, SessionRules, Sessions, StopFlag};`

나머지 공개 모듈(`inbox`, `head`, `guard`, `target`, `cookie`, `steady`, `places`)은 시험이 쓰는 내부 부품이다.

## 서버

```rust
let stop = StopFlag::new();
stop.stop_at_end(std::io::stdin())?;                      // 선택. 부모 프로세스가 끝나면 함께 끝난다
let config = Config::new("127.0.0.1:8069".parse()?);
let server = Server::bind(config, Assets::load("assets")?)?;   // 여기서부터 접속을 받고 run까지 기다리게 한다
let address = server.address();                           // 포트 0으로 열었을 때 실제 포트
server.run(Box::new(move |request: Request| app.respond(request)), &stop)?;   // stop까지 돌아오지 않는다
```

```rust
pub type Handler = Box<dyn Fn(Request) -> Response + Send + Sync>;
Server::bind(Config, Assets) -> Res<Server>;  address(&self) -> SocketAddr;  run(self, Handler, &StopFlag) -> Res<()>
StopFlag::new(), stop(&self), is_stopped(&self) -> bool, stop_at_end<R: Read + Send + 'static>(&self, R) -> Res<()>    // Clone은 같은 깃발
Assets::load(folder: &str) -> Res<Assets>;  with_page(self, name: &str) -> Res<Assets>    // 그 파일을 `/`에 내고 다른 html은 뺀다
Assets::with_folder(self, folder: &str, prefix: &str) -> Res<Assets>    // 다른 폴더를 `/face/` 같은 곳에 더한다. 같은 이름은 나중 것이 이긴다
Assets::none();  respond(&self, &Request) -> Option<Response>
```

`Config`의 필드는 모두 공개다. `Config::new(bind)`의 기본값:

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `hosts` | `localhost`, `127.0.0.1`, `[::1]`, bind 주소 | 받아들일 `Host` 이름. 포트는 쓰지 않는다. **`0.0.0.0`으로 열거나 앞에 proxy를 두면 접속할 이름을 직접 넣어야 한다.** 없으면 421 |
| `workers`, `queue` | 8, 64 | 동시에 실행할 요청과 기다릴 요청. 넘치면 503. **한 주소는 둘을 합한 자리의 3/4(54)까지만 쓴다.** 모두 proxy를 거치면 그것이 전체 한도다 |
| `connections` | 192 | 넘치면 연결이 가장 많은 주소에서 가장 오래 기다린 것을 끊는다. 실행 중인 요청은 끊지 않는다. `ulimit -n`은 이보다 50 이상 커야 한다. 모자라면 새 연결이 끊기기도 한다 |
| `body_bytes` | 1 MiB | 넘으면 413 |
| `idle_ms`, `request_ms`, `write_ms` | 60초, 20초, 60초 | 요청 사이, 요청 하나를 받는 시간(넘으면 408), 응답 하나를 보내는 시간 |
| `access_log` | `platform::log("access", ..)` | 응답마다 한 줄 |

- handler는 여러 스레드에서 동시에 불린다. **panic은 프로세스를 끝낸다.** 오래 걸리면 worker 하나를 차지하지만 다른 연결의 송수신은 막지 않는다.
- 주소를 셀 때 IPv6는 /64를 하나로 본다(연결, 요청, 로그인 모두).
- `run`이 `Ok`로 돌아오면 worker가 모두 끝났고 handler도 사라졌다. 그 뒤에 저장소를 닫는다. 멈춘 뒤 10초가 지나도 끝나지 않은 요청이 있으면 `Err`다.
- `stop_at_end(stdin)`은 stdin이 `/dev/null`이면 바로 멈춘다. launchd나 nohup으로 띄울 때는 부르지 않는다. SIGTERM은 처리하지 않는다(받으면 즉시 끝난다).

### handler에 오기 전에 서버가 하는 일

- 정적 파일의 GET, HEAD는 서버가 답한다. `/`는 `/index.html`이다. ETag로 304를 돌려준다. 시작할 때 읽으므로 파일을 바꾸면 다시 시작해야 한다. 종류: html css js json map txt svg png ico woff2. 모르는 종류는 경고를 남기고 뺀다. `app.js.gz`처럼 `.gz`를 붙인 파일이 옆에 있으면 gzip을 받는 브라우저에는 그것을 보낸다. 서버가 압축하지는 않으므로 둘을 함께 만들어야 한다.
- HEAD는 GET으로 바꿔 부르고 본문만 뺀다. GET, HEAD, POST가 아니면 405다.
- **모든 POST에 `X-Madang: 1`과 `Content-Type: application/json`이 있어야 한다.** 없으면 403, 415다. `Origin`이 있으면 `Host`와 같아야 한다(403). handler가 다시 검사할 필요는 없다.
- 받지 않는 것: chunked 본문(501), 길이 없는 POST(411), 본문 있는 GET, `Expect`(417), 반복된 `Host`·`Content-Length`·`Content-Type`·`Cookie`·`Authorization`·`Origin`, 줄 끝이 CRLF가 아닌 요청, `http://..` 형태의 target, `..`나 `%2F`가 든 경로.
- 거부 응답은 `text/plain`이고 연결을 닫는다. 본문에 `messages`는 없다.

## 요청과 응답

```rust
pub struct Request { pub method: Method, pub path: String, pub query: String, pub headers: Headers, pub body: Vec<u8>, pub peer: IpAddr }
pub enum Method { Get, Post }
header(&self, name: &str) -> Option<&str>          // name은 소문자
cookie(&self, name: &str) -> Option<&str>          // 같은 이름이 둘 이상이면 None
json(&self) -> Res<Json>                           // 값이 약 100,000개를 넘으면 Invalid. 1 MiB 본문이 메모리 수십 MB가 되는 것을 막는다
Request::new(Method, path: &str, body: &str)       // 시험용. headers.add("Cookie", "..")로 헤더를 더한다. 위의 검사는 거치지 않는다

Response::json(status: u16, String);  Response::text(status, &str);  Response::new(status, content_type: &'static str, Vec<u8>)
header(self, name: &'static str, value: &str) -> Response     // 값에서 출력 가능한 ASCII만 남긴다
status(&self) -> u16;  body(&self) -> &[u8];  header_value(&self, name: &str) -> Option<&str>    // 시험용
```

`path`는 해독한 값이고 `query`는 온 그대로다. 보안 헤더, `Date`, `Content-Length`, `Cache-Control: no-store`는 서버가 붙인다. 200~599가 아닌 상태는 500으로 나간다. 모르는 경로는 handler가 404로 답해야 한다.

## 세션

```rust
pub struct Session { pub id: u64, pub user: i64, pub place: i64 }    // place: 로그인한 곳. 쿠키로 만든 것은 0
pub struct SessionRules { pub cookie: &'static str, pub idle_secs: i64, pub total_secs: i64, pub is_https: bool }    // 기본 madang_session, 8시간, 24시간, false
Sessions::new(Arc<Clock>, SessionRules) -> Sessions
create(&self, &Request, user: i64) -> Res<(Session, String)>    // 로그인 성공 뒤. 요청에 딸려 온 이전 세션은 끝낸다
open(&self, user: i64, place: i64) -> Res<(Session, String)>    // 쿠키 없이 token만. 부른 쪽이 place를 견준다
find(&self, &Request) -> Option<Session>                        // 사용 시각도 갱신한다
rotate(&self, id: u64) -> Res<Option<String>>                   // 새 token. 이전 것은 바로 무효
revoke(&self, id: u64);  revoke_user(&self, user: i64, keep: Option<u64>)
is_live(&self, id: u64) -> bool;  clear_cookie(&self) -> String
```

돌려받은 문자열은 `response.header("Set-Cookie", &cookie)`로 보낸다. 로그아웃은 `revoke`와 `clear_cookie`를 함께 쓴다. 비밀번호를 바꾸거나 사용자를 막으면 `revoke_user`를 부른다.
`id`는 비밀이 아니고 다시 쓰이지 않으므로 세션별 상태의 키로 쓸 수 있다. 끝난 세션의 상태는 `is_live`로 가려 지운다. 로그인을 다시 하면 `id`가 바뀐다.
메모리에만 있어서 다시 시작하면 모두 로그아웃된다. 한 사용자는 10개까지다. 브라우저는 쿠키를 포트로 나누지 않으므로, 한 컴퓨터의 서버 둘은 `cookie`를 다르게 준다. 브라우저가 https로 접속하면(TLS proxy) `is_https`를 켠다. 그러면 쿠키가 `Secure`이고 이름이 `madang_session` 대신 `__Host-madang_session`이 되어, 같은 도메인의 다른 사이트가 심은 쿠키를 받지 않는다.

## 로그인 제한

```rust
LoginGuard::new(Arc<Clock>) -> LoginGuard
attempt(&self, account: &str, peer: IpAddr) -> Res<()>     // 비밀번호를 확인하기 전에. Err는 "n초 뒤에"라는 사용자용 Invalid
succeeded(&self, account: &str, peer: IpAddr)              // 비밀번호가 맞았을 때
```

`attempt`는 미리 실패로 세므로 틀렸을 때 부를 것은 없다. `account`는 매번 같은 표기(정리한 로그인 이름)로 넘긴다. 없는 계정에도 똑같이 부른다.

| 단위 | 바로 할 수 있는 횟수 | 그 뒤 |
|---|---|---|
| 주소 + 계정 | 5 | 60초에 1번 |
| 주소(IPv6는 /64) | 20 | 15초에 1번 |
| 계정 | 50 | 10초에 1번. 그 계정으로 로그인한 적이 있는 주소에는 적용하지 않는다 |

마지막 예외 덕분에 여러 주소에서 한 계정을 공격해도 주인은 늘 쓰던 곳에서 로그인할 수 있다. 이 기억도 메모리에만 있으므로, 다시 시작한 뒤 공격이 이어지면 주인도 기다릴 수 있다.
표마다 10,000개까지만 기억하고, 넘치면 실패가 가장 적은 것부터 잊는다. proxy 뒤에서는 모든 사용자의 주소가 proxy 하나로 보인다(`X-Forwarded-For`는 읽지 않는다).

## 기록

`POST /a2ui 200 5120B 14ms`, 거부는 `- - 421 unknown host`. 주소, query, 헤더, 본문은 남기지 않고, 404면 경로도 `-`로 적는다. 별도 스레드가 쓰며 1,024줄 넘게 밀리면 새 줄을 버린다. 끝날 때 남은 줄은 2초까지만 기다린다.

## 구조

소켓은 스레드 하나(`front.rs`)가 모두 non-blocking으로 돌보고, worker는 다 받은 요청만 실행한다. 그래서 느린 클라이언트는 연결 자리만 차지한다. std에는 여러 소켓을 한꺼번에 기다리는 방법이 없어 이 스레드가 주기적으로 확인한다: 일이 있으면 바로, 조용하면 1 ms, 5 ms, 20 ms 간격. 쉬던 서버의 첫 응답은 최대 20 ms쯤 늦다.
시간 제한은 벽시계를 바꿔도 튀지 않는 `Steady`로 잰다.
