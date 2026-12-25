# mbase API

모든 crate가 쓰는 공통 타입이다. `use mbase::{Clock, Date, DateTime, Dec, Error, Json, Res, Round, Zone, div_round};`
값 타입(`Dec`, `Date`, `DateTime`, `Zone`, `Round`)은 모두 `Copy`이고, 내부 정수는 비공개라서 범위를 벗어난 값은 만들 수 없다.
`parse` 함수는 정해진 형식만 받는다. 사용자 입력은 먼저 `text::trim`을 거친다.

## error

```rust
pub enum Error { Invalid(String), Access(String), NotFound(String), Conflict(String), Overflow, Storage(String), Bug(String) }
pub type Res<T> = Result<T, Error>;
fn user_message(&self) -> String      // 화면용. Storage, Bug는 일반 문구
impl Display for Error                // 로그용. 자세한 내용 포함, 화면에 쓰지 않는다
impl From<std::io::Error> for Error   // Storage
```

## dec, round

소수 6자리, 절댓값 10^15 미만. 벗어나면 `Overflow`, 0으로 나누면 `Invalid`.

```rust
Dec::ZERO, Dec::ONE;  Dec::from(i32)
Dec::from_int(i64) -> Res<Dec>;  Dec::from_raw(i128) -> Res<Dec>;  raw(&self) -> i128     // raw 1 = 0.000001
Dec::parse(&str) -> Res<Dec>          // "-1234.50", ".5". 공백, 쉼표, +, 지수, 7자리 이상 소수는 Invalid
add, sub, mul, div (&self, Dec) -> Res<Dec>;  neg, abs (&self) -> Res<Dec>
Dec::sum(&[Dec]) -> Res<Dec>
mul_div(&self, by: Dec, per: Dec) -> Res<Dec>    // self*by/per를 한 번만 반올림. 단위 환산, 비율. self*by는 약 1.7*10^26 미만
round_step(&self, step: Dec, mode: Round) -> Res<Dec>;  round_digits(&self, digits: usize) -> Res<Dec>   // HalfUp
is_zero, is_negative, is_positive (&self) -> bool
Display                               // "1234.5" (저장, 전송)
fixed(&self, digits: usize) -> String        // "1234.50"
grouped(&self, digits: usize) -> String      // "1,234.50" (화면 표시)
shown(&self) -> String                       // "1,234.5" (사람이 읽는 글 속의 수량과 단가. 자릿수를 버리지 않는다)
pub enum Round { HalfUp, HalfEven, HalfDown, Up, Down }   // 모두 크기 기준: Up은 0에서 먼 쪽, Down은 0 쪽
pub fn div_round(num: i128, den: i128, mode: Round) -> Res<i128>   // raw로 직접 계산할 때
```

## date, datetime

`Date`는 0001-01-01부터 9999-12-31까지, `DateTime`은 UTC 초이며 양 끝에서 하루씩 짧다.

```rust
Date::EPOCH;  Date::from_days(i32) -> Res<Date>;  days(&self) -> i32          // 1970-01-01부터의 일수
Date::from_ymd(year: i32, month: u32, day: u32) -> Res<Date>;  Date::parse(&str) -> Res<Date>;  Display   // "2026-12-24"
ymd(&self) -> (i32, u32, u32);  year(&self) -> i32;  month, day (&self) -> u32;  weekday(&self) -> u32    // 월=1 .. 일=7
add_days, add_months (&self, i32) -> Res<Date>       // add_months는 말일로 맞춤: 01-31 + 1 = 02-28
days_since(&self, earlier: Date) -> i32;  month_start, month_end (&self) -> Date
korean(&self) -> String                              // "2026년 12월 24일"
weekday_korean(&self) -> &'static str                // "목"
pub fn date::days_in_month(year: i32, month: u32) -> u32

Zone::UTC, Zone::KST;  Zone::from_minutes(i32) -> Res<Zone>;  minutes(&self) -> i32;  Zone::parse("+09:00") -> Res<Zone>;  Display

DateTime::EPOCH;  DateTime::from_secs(i64) -> Res<DateTime>;  secs(&self) -> i64;  Display    // "2026-12-24T09:05:00Z"
DateTime::parse(&str, zone: Zone) -> Res<DateTime>   // "2026-12-24T18:05[:07[.123]][Z|+09:00]". zone은 오프셋이 없을 때만 쓴다
DateTime::start_of(date: Date, zone: Zone) -> Res<DateTime>       // 그 지역의 0시
add_secs(&self, i64) -> Res<DateTime>;  secs_since(&self, earlier: DateTime) -> i64
date_in(&self, Zone) -> Date
iso_in(&self, Zone) -> String                        // "2026-12-24T18:05:00", DateTimeInput 값. 같은 zone으로 parse하면 되돌아온다
korean_in(&self, Zone) -> String                     // "2026년 12월 24일 18:05"
```

## json

```rust
pub enum Json { Null, Bool(bool), Int(i64), Num(String), Str(String), Arr(Vec<Json>), Obj(Vec<(String, Json)>) }
Json::parse(&str) -> Res<Json>        // 깊이 json::MAX_DEPTH(64), 크기 json::MAX_BYTES(16 MiB). 중복 키는 거부
Display                               // 공백 없는 JSON. to_string()으로 쓴다
Json::obj(Vec<(&str, Json)>) -> Json;  From<bool, i64, &str, String, Vec<Json>, Dec, Date, DateTime>    // 뒤의 셋은 문자열
get(&self, key: &str) -> Option<&Json>               // 앞에서부터 찾으므로 작은 객체용
path(&self, pointer: &str) -> Option<&Json>          // JSON Pointer "/rec/lines/0/qty", A2UI data model 경로와 같은 표기
is_null(&self) -> bool;  as_bool, as_int, as_str, as_arr, as_obj, as_dec (&self) -> Option<..>    // as_obj는 &[(String, Json)]
// 필수 필드. 없거나 타입이 다르면 Invalid
bool(&self, key) -> Res<bool>;  int -> Res<i64>;  str -> Res<&str>;  arr -> Res<&[Json]>;  dec -> Res<Dec>
```

`Num`은 `i64`가 아닌 수의 원문이다(소수, 지수, 큰 정수). 정수 리터럴은 `Json::Int(3)`으로 쓴다. `==`는 필드 순서까지 비교한다.
HTTP 본문 크기는 mhttp가 먼저 제한한다. `[0,0,..]` 같은 입력은 파싱하면 원문의 수십 배 메모리를 쓴다.

## text

```rust
pub fn trim(&str) -> &str                            // 폭 없는 문자와 한글 채움 문자(U+3164)도 제거
pub fn truncate(&str, max_chars: usize) -> String    // 글자 수 기준, 잘리면 끝이 "…"
pub fn contains(text: &str, wanted: &str) -> bool
Needle::new(&str) -> Needle;  is_in(&self, text: &str) -> bool;  is_empty(&self) -> bool    // 여러 건을 찾을 때
```

대소문자를 무시하고 초성으로도 찾는다: `ㄴㄹ`, `누ㄹ`, `누리` → `누리상사`. 빈 검색어는 모두에 맞는다. 자모로 분해된 한글(NFD)은 합치지 않는다.

## crypto

```rust
pub fn sha256(&[u8]) -> [u8; 32];  Sha256::new(), update(&mut self, &[u8]), finish(self) -> [u8; 32]
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32]
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Res<Vec<u8>>
pub fn same_bytes(&[u8], &[u8]) -> bool              // 상수 시간 비교. 비밀 값에는 ==를 쓰지 않는다
pub fn random_bytes(count: usize) -> Res<Vec<u8>>    // /dev/urandom
pub fn to_hex(&[u8]) -> String;  from_hex(&str) -> Res<Vec<u8>>
```

PBKDF2 600,000회는 release에서 약 0.25초(Apple M3 Pro)다. debug에서는 약 6초이므로 시험에서는 횟수를 줄인다.

## platform

```rust
pub fn lock(&Mutex<T>) -> MutexGuard<'_, T>;  read(&RwLock<T>) -> RwLockReadGuard<'_, T>;  write(&RwLock<T>) -> RwLockWriteGuard<'_, T>
pub fn spawn_named(name: &str, stack_bytes: usize, work: F) -> io::Result<thread::JoinHandle<()>>   // F: FnOnce() + Send + 'static
pub fn now_millis() -> i64
Clock::system() -> Clock;  Clock::fixed(at: DateTime) -> Clock;  now(&self) -> DateTime;  set(&self, at: DateTime)   // set은 fixed에만
pub fn log(level: &str, message: &str)               // stderr 한 줄. 제어 문자를 이스케이프한다
```

업무 코드는 시각을 `Clock`이나 `Tx`의 `now`에서만 얻는다.
