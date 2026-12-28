# Rattle Rust dialect ∩ 안정판 rustc 1.100: 공통 코딩 부분집합

같은 `.rs` 소스를 macOS에서는 cargo로 개발하고, 나중에 x86-64 Linux에서 Rattle로 빌드하기 위한 규칙이다.

**결론**

1. 서버 전체를 `.rs`(Rust dialect)로 쓴다. 플랫폼별 분기나 shim용 `.rt` 파일은 필요 없다. dialect 안의 `std::sync`, `std::thread`는 rustc와 같은 `Result` 반환형을 가진다(3.1절).
2. panic은 곧 서버 전체 종료다. 요청 처리 경로에는 panic 가능한 연산을 쓰지 않는다(4절).
3. 계약(contract)이 필요한 순수 함수는 작은 별도 crate `ledger_core`의 `.rt` 파일에 두고, cargo용으로 본문이 같은 `.rs` 쌍둥이를 둔다(6, 7절).

## 0. 확인 수준과 표기

| 표시 | 뜻 |
|---|---|
| **R** | rustc 1.100.1 (edition 2024, `-D warnings`)로 컴파일하고 실행해 확인했다. 대상은 aarch64 macOS다 |
| **S** | Rattle 소스에서 선언 또는 문서를 읽었다 |
| **T** | Rattle 저장소의 자체 테스트/예제가 같은 문법을 쓴다 |
| **?** | 확인하지 못했다 |

**이 문서는 진짜 컴파일러를 쓰기 전에 읽어서 정리한 규칙이다.** 그 뒤 x86-64 Linux 서버에서 이 규칙을 따른 crate 16개가 모두 실제로 컴파일되고 시험 1,407개가 통과했다(2026-12-27). 증명까지 통과한 것은 `ledger_core`의 함수 다섯 개뿐이다(7절). 명령과 그 뜻은 `madang/tools/README.md`에 있다. 아래의 ?와 "확인하지 않음" 표시는 처음 쓴 때의 상태다.

경로는 `github.com/anthropics/rattle` commit `3237c14` 기준이다.

- `L/` = `rattle/library/`
- `T/` = `rattle/tests/`
- `DR:n` = `rattle/tests/dialect/README.md`의 n행

`L/`에는 심볼릭 링크가 많다. 검색은 `grep -R`로 한다(`grep -r`은 링크를 건너뛴다).

## 1. 허용

### 언어

| 항목 | 근거 |
|---|---|
| struct, enum, 제네릭 함수, trait와 기본 메서드 | R(뒤의 것 제외), T `T/first_programs/shape_report/src/main.rt`, `T/dialect/unsized_paths/src/main.rs:61` |
| `derive`: Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default(enum의 `#[default]` 포함) | R, S `rattle/compiler/elaborate/src/derived.rt:181` |
| `let-else`, `if let` 체인, `matches!`, `?`, 레이블 루프, 범위 패턴 | R, T |
| 슬라이스 패턴 `[first, .., last]`, `["web", model, id]` | R, T `T/dialect/patterns/src/slices.rt:24` |
| `Box<dyn Trait>`, `Vec<Box<dyn Trait>>`, `&mut dyn Write` | R(`&mut dyn Write` 제외), T `T/dialect/objects`, `T/dialect/dyn_ids/src/main.rs:91` |
| 클로저, `Box<dyn Fn(..) -> .. + Send + Sync>`, `Vec`에 담은 클로저 | R, T `T/dialect/upcasts/src/main.rs:77` |
| 제네릭 클로저를 스레드로 넘기기 `F: FnOnce() + Send + 'static` | R, T `T/dialect/threads/src/main.rt:12` |
| 함수 포인터 표 `const X: &[(&str, fn(..) -> ..)]` | R, T `T/dialect/function_pointers` |
| `impl Display`, `impl Error`, `impl From`, `Box<dyn Error + Send + Sync>`, `Err("..".into())` | R, T `T/first_programs/bank/src/main.rt:14` |
| `macro_rules!` | R, T |
| `static X: AtomicU64 = AtomicU64::new(1)` | R, T `T/dialect/shared_statics`. upstream의 Bazel 규칙은 `const_eval = True`로 켠다. 우리 코드는 `static`을 쓰지 않아 `rattle.py`로는 확인하지 않았다 |
| `include_str!("리터럴 경로")` | R, S `L/core/src/macros.rt:185`, T `T/dialect/scopes/src/literals.rs:18` |
| `#[cfg(..)]`, `cfg!`, `#[path = ".."]`, `mod x;` | R(`#[path]`와 `cfg!` 제외), S `DR:9`, `DR:23` |

### 정수

정수형은 i128/u128까지 모두 있고 연산 규칙은 debug 빌드의 Rust와 같다. overflow, 0으로 나누기, 잘못된 shift는 panic이고 `as`는 잘라낸다. 다만 Rattle은 **release에서도** overflow에 panic하므로 cargo release에도 `overflow-checks = true`를 켠다.

금액은 최소 화폐 단위의 `i64`, 중간 곱은 `i128`로 계산하고 `i64::try_from`으로 되돌린다. f64는 금액에 쓰지 않는다.

### format

근거(T)가 있는 지정자만 쓴다: `{}`, `{x}`, `{0}`, `{:?}`, `{:#?}`, `{:>8}`, `{:<8}`, `{:^6}`, `{:05}`, `{:02}`, `{:.2}`, `{:>8.2}`, `{:x}`, `{:>width$}`.

`{:.*}`, `{:+}`, `{:#06x}`는 저장소의 테스트에서 찾지 못했으므로 쓰지 않는다(?).

## 2. 금지

| 금지 | 이유와 대안 | 근거 |
|---|---|---|
| `.rs` 안의 `requires`, `ensures`, `ghost`, `#[total]`, `#![dialect]` | 거부된다. `.rt`로 분리한다 | `DR:12` |
| `HashMap`, `HashSet` | `HashMap::new()`의 seed가 고정이라 공격자가 고른 키로 느려진다. **`BTreeMap`, `BTreeSet`을 쓴다**(순서도 결정적) | `DR:77`, `L/std/src/lang/rust/collections/hash_map.rt:17` |
| `thread::spawn` | 스레드 생성이 거부되면 프로세스가 죽는다. `thread::Builder`를 쓴다 | `L/std/src/lang/rust/thread.rt:24` |
| `println!`, `eprintln!` (서버 코드) | 쓰기 실패 시 panic. rustc는 닫힌 pipe에서도 panic하는 것을 직접 확인했다. Rattle은 닫힌 스트림만 무시한다 | R, `L/std/src/fmt/printing.rt:69` |
| `catch_unwind`로 요청 격리 | unwinding이 없다 | `L/std/README.md:97`, `rattle/docs/GUIDE.md` "Panics abort" |
| `std::process::Command`, 환경 변수 설정 | 없다 | `L/std/README.md:122`, `L/std/README.md:117` |
| `include_bytes!`, `include_str!(concat!(..))` | 앞은 없고, 뒤는 매크로 확장 전에 읽어서 거부된다. 이진 자산은 쓰지 않는다(SVG/텍스트만) | `DR:224` |
| `unsafe`, `static mut`, `union`, `asm!`, `extern`, 절차적 매크로, `build.rs`, 외부 crate | 없거나 증명 부담이 크다 | `DR:240` |
| `async`/`await`, GAT, associated type이 얽힌 trait, `T: ?Sized` | 제한이 많다 | `DR:160` 이하 |
| `impl MyTrait for str`, `for [T]`, `for dyn A` | bound를 만족하지 못하거나 거부된다. `String`이나 newtype에 구현한다 | `DR:60` |
| 자체 타입의 `Deref<Target = str>` | 다른 trait로 바뀐다. `as_str()` 메서드를 둔다 | `DR:62`, `DR:101` |
| `use std::io::*`, `std::fs::*`, `std::vec::*` | 이름 충돌, 특히 `std::vec::*`는 검사 없는 함수가 섞인다 | `DR:139`, `DR:140` |
| `let x = format_args!(..)` 보관 | 임시값이 먼저 죽는다 | `DR:168` |
| `io::Error::get_ref`, `into_inner`, `Backtrace`, `type_name`, `TypeId`, downcast | 결과가 다르거나 없다. 오류 구분은 자체 enum으로 한다 | `L/std/README.md:108`, `L/std/README.md:98`, `DR:264` |
| 자체 메서드 이름으로 `close`, `try_push`, `is`, `call`, `at` | Rattle std에 같은 이름의 추가 메서드가 있을 수 있고 그쪽이 먼저 잡힌다 | `DR:97` |
| 제네릭 매개변수에 의존하는 associated const, `impl Iterator`의 `fold`/`count`/`last` 재정의 | 거부된다 | `DR:160` 이하 |
| `thread_local!`, 자기 참조 `Arc`, 깊은 타입 중첩(128 초과) | 제한이 있다. 상태는 `Arc<App>` 하나로 전달한다 | `rattle/docs/GUIDE.md` "Monomorphization is optional" |

## 3. 이렇게 쓴다

### 3.1 전제 정정: lock과 join

Rattle 안내서의 "`lock()`과 `join()`에 `unwrap`이 필요 없다"는 **plain `.rt`에만** 해당한다. `.rs`에서는 이름이 `std::lang::rust::{sync,thread}`로 연결되어 rustc와 같이 `Result`를 반환한다. `lock`이 실제로 `Err`가 되는 일은 없다.

| 하려는 일 | 두 컴파일러에서 되는 표기 | Rattle 쪽 차이 |
|---|---|---|
| Mutex | `m.lock().unwrap_or_else(PoisonError::into_inner)` | 항상 `Ok`. `L/std/src/lang/rust/sync/mutex.rt:22`, `sync/errors.rt:18` |
| RwLock | `l.read()` / `l.write()`에 같은 처리 | `L/std/src/lang/rust/sync/rw_lock.rt:34`, `:44` |
| join | `let _ = handle.join();` 또는 `if let Ok(v) = handle.join()` | Err 타입이 다르다(rustc `Box<dyn Any + Send>`, Rattle `Infallible`). **Err 값을 이름으로 쓰지 않는다.** `L/std/src/lang/rust/thread.rt:21`, `:74` |
| 스레드 | `thread::Builder::new().name(..).stack_size(..).spawn(f)?` | `io::Result` 반환. `L/std/src/lang/rust/thread.rt:96-117` |

이 네 가지는 `platform.rs` 한 파일에 모은다. 아래는 R로 확인했다.

```rust
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn spawn_named<F>(name: &str, stack_bytes: usize, work: F) -> io::Result<thread::JoinHandle<()>>
where
    F: FnOnce() + Send + 'static,
{
    thread::Builder::new().name(name.to_string()).stack_size(stack_bytes).spawn(work)
}
```

### 3.2 나머지 표기

| 쓰지 않는다 | 이렇게 쓴다 |
|---|---|
| `list[i]`, `&text[a..b]`, `map[&k]` | `list.get(i)`, `text.get(a..b)`, `map.get(&k)` |
| `a + b` (사용자 값) | `a.checked_add(b).ok_or(AppError::Overflow)?` |
| `iter().sum::<i64>()` | `iter().try_fold(0i64, \|s, x\| s.checked_add(*x))` |
| `a / b`, `a % b` | `checked_div`, `checked_rem`, `checked_div_euclid`, `checked_rem_euclid` |
| `x as i64` | `i64::try_from(x)`, 넓히기는 `i64::from(x)` |
| `v.remove(i)`, `v.insert(i, x)` | 먼저 `i < v.len()` 확인. 가능하면 `retain`이나 새 `Vec` |
| `v.chunks(n)`, `step_by(n)` | `n.max(1)` |
| `map.range::<str, _>(p..)` | `map.range(p.to_string()..).take_while(\|(k, _)\| k.starts_with(p))` |
| 복합 색인 조회 | `BTreeSet<(String, i64)>`에 `range((k.clone(), i64::MIN)..=(k, i64::MAX))` |
| `sort_by(\|a, b\| a.name.cmp(b.name))` | `a.name.cmp(&b.name)`. 저장소도 이렇게 쓴다(`T/first_programs/grades/src/main.rt:53`). clippy `needless_borrow`는 끈다 |
| `path_buf.join(name)` | `path_buf.as_path().join(name)`. `PathBuf`가 `Path`의 메서드를 물려받지 않는다. `subset_lint`는 이것을 찾지 못한다 |
| `arc_dyn.as_ref()`로 `&dyn T` 만들기 | `&Arc<dyn T>`를 그대로 넘기고 메서드를 바로 호출한다 (`DR:125`) |
| `\|w\| name == w` (w가 `&str`) | 클로저 매개변수에 타입을 쓴다: `\|w: &str\|` (`DR:160` 이하) |
| `println!(..)` | `let _ = writeln!(io::stderr(), ..);` |
| `BufWriter` drop에 의존 | `flush()?` 뒤 `get_ref().sync_all()?` |
| `io::Error` 문구 비교 | `error.kind()` 또는 `raw_os_error()` |
| 읽기 시간 초과 판정 | `matches!(e.kind(), ErrorKind::WouldBlock \| ErrorKind::TimedOut)` |

## 4. panic 금지 규칙 (요청 처리 경로)

Rattle에서 panic은 SIGILL로 **프로세스 전체**를 즉시 끝낸다. destructor도 실행되지 않고 다른 요청도 모두 끊긴다. cargo에서도 같은 조건으로 개발하도록 `panic = "abort"`를 켠다.

1. 금지: `unwrap`, `expect`, `panic!`, `todo!`, `unreachable!`, `assert!`. 핸들러는 `Result<_, AppError>`를 반환하고 최상위에서 HTTP 상태로 바꾼다.
2. 금지: 색인, 문자열 슬라이스, 사용자 값의 raw `+ - * / %`. 3.2절 표기를 쓴다.
3. **재귀 파서에는 깊이 제한을 둔다**(probe는 64). 스택 overflow는 Rattle에서 메시지 없이 SIGTRAP으로 끝난다. domain 식, JSON, 화면 트리, 부서 계층 순회가 모두 대상이다.
4. 입력 크기를 먼저 제한한다: 헤더 줄은 `reader.by_ref().take(8 KiB).read_until(b'\n', ..)`, 본문은 `Content-Length` 상한 확인 뒤 `read_exact`.
5. `RefCell`은 공유 상태에 쓰지 않는다(이중 borrow가 panic).
6. 인덱스를 받는 메서드는 범위를 먼저 확인한다: `Vec::{remove, insert, swap_remove, drain, split_off}`, `slice::{split_at, copy_from_slice, swap}`, `String::{insert, truncate, split_off, replace_range}`, 뒤집힌 `BTreeMap::range`.
7. `accept` 오류로 종료하지 않는다. 20 ms 쉬고 계속한다. `incoming()`은 끝나지 않는다(`L/std/src/net/tcp.rt:428`).
8. lock을 잡은 채 네트워크에 쓰지 않는다. 응답을 `Vec<u8>`로 만들고 guard를 놓은 다음 전송한다.
9. 언제든 죽을 수 있다고 가정한다. WAL은 응답 **전에** `write_all` + `sync_data`, 재시작 때는 마지막 불완전한 줄을 잘라낸다.
10. 인자는 시작할 때 한 번만 읽는다. `env::args()`는 UTF-8이 아닌 인자에 panic한다(`L/std/src/env.rt:41`).

기계 검사는 clippy로 한다. probe의 서버 코드 전체가 아래 설정과 `-D warnings`를 통과했다(R).

```toml
[profile.dev]
panic = "abort"
[profile.release]
panic = "abort"
overflow-checks = true

[lints.rust]
unsafe_code = "forbid"
[lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
unreachable = "deny"
todo = "deny"
indexing_slicing = "deny"
string_slice = "deny"
arithmetic_side_effects = "deny"
disallowed_types = "deny"    # clippy.toml: HashMap, HashSet, process::Command
disallowed_methods = "deny"  # clippy.toml: std::thread::spawn
needless_borrow = "allow"
```

`cargo test`의 테스트 빌드에는 `panic = "abort"`가 적용되지 않는다(`cargo test -v`로 확인, R). 테스트가 통과해도 실행 파일의 panic 동작까지 확인한 것은 아니다.

## 5. std API 표

별도 표시가 없으면 시그니처와 쓰임이 rustc와 같다. "probe"는 R로 실행한 항목이다.

### 네트워크

| API | Rattle 위치 | 차이와 주의 | probe |
|---|---|---|---|
| `TcpListener::bind` | `L/std/src/net/tcp.rt:332` | SO_REUSEADDR를 켠다 | O |
| `accept`, `incoming`, `local_addr` | `L/std/src/net/tcp.rt:357`, `:362`, `:369` | `incoming`은 `None`을 내지 않는다 | O |
| `TcpStream::connect`, `connect_timeout` | `L/std/src/net/tcp.rt:27`, `:50` | 0초 timeout은 `InvalidInput` | O |
| `set_read_timeout`, `set_write_timeout` | `L/std/src/net/tcp.rt:117`, `:131` | `Some(0)`은 오류. 만료 kind는 두 가지 모두 받는다(macOS에서는 `WouldBlock`이 나왔다) | O |
| `try_clone`, `shutdown(Shutdown::Write)`, `set_nodelay` | `L/std/src/net/tcp.rt:89`, `:81`, `:145` | 같음 | O |
| `impl Read/Write for &TcpStream` | `L/std/src/net/tcp.rt:245`, `:288` | `BufReader::new(&stream)`으로 읽고 `&stream`에 쓴다. `try_clone`이 필요 없다 | O |
| 끊긴 상대에게 쓰기 | `L/std/src/net/socket.rt:39` | SIGPIPE가 아니라 오류(`BrokenPipe`, `ConnectionReset`)로 돌아온다 | O |

### 스레드와 동기화

| API | Rattle 위치 | 차이와 주의 | probe |
|---|---|---|---|
| `Mutex`, `RwLock`, `JoinHandle`, `Builder` | 3.1절 | 3.1절 | O |
| `thread::scope` | `L/std/src/lang/rust/thread.rt:148` | 생성 거부 시 종료하므로 시작 단계에서만 | O |
| `mpsc::sync_channel`, `try_send`, `recv` | `L/std/src/lang/rust/sync/mpsc.rt:25`, `:64`, `:96` | receiver가 대기 중인 메시지를 한꺼번에 가져간다(`:87`). 실제 대기 수는 bound의 약 2배까지 늘 수 있다 | O |
| `Arc::{new, clone}` | `L/std/src/sync/arc.rt` | 같음 | O |
| `AtomicU64::fetch_add`, `AtomicBool` | `L/core/src/sync/atomic/plain.rt:135` | static이면 `const_eval = True` | O |
| `OnceLock::get_or_init` | `L/std/src/sync/once_lock.rt:85` | 되도록 `Arc<App>`으로 대신한다 | O |

### 파일과 입출력

| API | Rattle 위치 | 차이와 주의 | probe |
|---|---|---|---|
| `OpenOptions` read/write/append/create/truncate/open | `L/std/src/fs/options.rt:41-103` | 같음 | O |
| `File::open`, `create` | `L/std/src/fs/file.rt:58`, `:77` | 같음 | O |
| `sync_all`, `sync_data`, `set_len`, `try_lock` | `L/std/src/fs/control.rt:48`, `:56`, `:34`, `:88` | `try_lock`의 오류는 `fs::TryLockError`. `map_err(\|_\| ..)`로 바꾼다 | O |
| `fs::rename`, `create_dir_all`, `read_to_string` | `L/std/src/fs/rename.rt:12`, `L/std/src/fs.rt:61` | 교체 뒤 부모 디렉터리도 `sync_all` | O |
| `BufReader`, `read_until`, `read_line`, `lines` | `L/std/src/io/buf_reader.rt:44`, `L/std/src/io/buf_read.rt:35`, `:50`, `:67` | 외부 입력은 `read_until` + `take`. `read_line`은 UTF-8이 아니면 오류(`InvalidData`) | O |
| `Read::take`, `by_ref`, `read_exact` | `L/std/src/io/read.rt:81`, `:59` | `Take`는 `BufRead`도 구현(`L/std/src/io/adapters.rt:490`) | O |
| `BufWriter`, `get_ref`, `write_all`, `Write for Vec<u8>` | `L/std/src/io/buf_writer.rt:35`, `L/std/src/io/output.rt:42`, `:154` | panic으로 죽으면 버퍼가 사라진다 | O |
| `io::Error::{new, other, kind, raw_os_error}` | `L/std/src/io/error.rt:92`, `:113`, `:155`, `:166` | `new`는 문구만 보관 | O(raw_os_error 제외) |
| `Path::{join, parent, with_extension}`, `&Path` 인자 | `L/std/src/path.rt:236`, `:143`, `:255` | 같음 | O |

### 시간, 환경, 프로세스

| API | Rattle 위치 | 차이와 주의 | probe |
|---|---|---|---|
| `SystemTime::now`, `duration_since(UNIX_EPOCH)` | `L/std/src/time/system.rt:32`, `:64` | `platform.rs`에서만 호출 | O |
| `Instant::{now, elapsed}` | `L/std/src/time/instant.rt:18`, `:35` | `try_now`는 Rattle 전용이라 금지 | O |
| `thread::sleep` | `L/std/src/thread/sleeping.rt:15` | 같음 | O |
| `env::args`, `env::var` | `L/std/src/env.rt:41`, `:61` | 4절 규칙 10 | O |
| `process::exit`, `ExitCode` | `L/std/src/process.rt:15`, `:32` | `exit`는 stdout은 비우지만 drop은 하지 않는다. `main -> ExitCode`를 쓴다 | O(ExitCode) |

### 자료구조

| API | Rattle 위치 | probe |
|---|---|---|
| `BTreeMap` new/get/range/entry/insert/remove/retain | `L/std/src/lang/rust/collections/btree_map.rt:28`, `:92`, `:118`, `:278`, `:283`, `:293`, `:221` | O |
| `entry().or_insert`, `or_insert_with`, `and_modify`, `or_default` | `L/std/src/collections/btree_map/raw_entry.rt:69-132` | O |
| `BTreeSet` range/from | `L/std/src/lang/rust/collections/btree_set.rt:197` | O |
| `HashMap<K, V, RandomState>` + `with_hasher(RandomState::new())` | `L/std/src/lang/rust/collections/hash_map.rt:35`, `L/std/src/collections/hash_map/random_state.rt:24` | O. 꼭 필요할 때만 쓰고 타입 매개변수 셋을 모두 적는다 |
| `Vec` push/retain/dedup/drain/extend_from_slice | `L/alloc/src/vec.rt:199`, `L/alloc/src/vec/removing.rt:24`, `L/alloc/src/lang/rust.rt:16`, `L/alloc/src/vec/drain.rt:15` | O |
| `sort`, `sort_by_key`, `sort_by`, `binary_search_by` | `L/std/src/lang/rust/lists.rt:16`, `:23`, `L/std/src/slice/sort.rt:32`, `L/core/src/slice/search.rt:27` | O |

HashMap은 반복 순서도 컴파일러마다 다르다. A2UI 메시지와 WAL은 순서가 고정되어야 하므로 `BTreeMap`으로 통일한다.

### 문자열, 문자, 숫자, 반복자

| API | Rattle 위치 | probe |
|---|---|---|
| `chars`, `char_indices`, `bytes`, `lines`, `split_whitespace` | `L/core/src/str/chars.rt:27`, `:45`, `:20`, `L/core/src/str/split.rt:45`, `:38` | O |
| `split`(char, `&str`, `[char; N]`), `split_once`, `starts_with`, `trim`, `parse` | `L/core/src/str/search.rt:113`, `:23`, `:140`, `L/core/src/str/parse.rt:23`, `L/core/src/str/pattern.rt:61-231` | O |
| `String::from_utf8`, `from_utf8_lossy`, `push_str`, `to_lowercase` | `L/std/src/string.rt:87`, `L/std/src/string/decoding.rt:16` | O |
| `char::to_digit`, `is_ascii_digit`, `u32::from(char)`, `char::from(u8)` | `L/core/src/char.rt:82`, `L/core/src/convert.rt:76` | O |
| `checked_{add,sub,mul}` i8..i128 | `L/core/src/num/signed/arithmetic.rt:82`, `:101`, `:120` | O(i64, i128, u8 일부) |
| `checked_{div,rem,div_euclid,rem_euclid}` | `L/core/src/num/signed/dividing.rt:11`, `:20`, `:59`, `:78` | O |
| `try_from`/`from` 정수 변환 | `L/core/src/convert/fallible.rt`, `L/core/src/convert.rt:76` | O |
| `map`, `filter`, `enumerate`, `skip`, `take_while`, `find`, `any`, `count`, `max`, `try_fold`, `collect` | `L/core/src/iter/iterator.rt:86-733` | O |
| `Option::{ok_or, ok_or_else, map, and_then, filter, unwrap_or, copied, cloned}` | `L/core/src/option.rt:290` | O |
| `From<E: Error> for Box<dyn Error + Send + Sync>` | `L/std/src/error.rt:191`, `:197`, `:211` | O. 이 두 dyn 형태에만 있다 |

목록에 없는 API는 아래로 확인한 뒤 쓴다.

```sh
cd madang
L=${RATTLE_CHECK_HOME:-$(cat tools/rattle-check/default-home)}/repo/rattle/library
python3 -I tools/api_index.py $L split_once retain   # 선언 위치
python3 -I tools/subset_lint.py $L crates/*/src      # 금지 표기와 없는 메서드
tools/rattle-check.sh mbase                          # 실제 시그니처와 타입
```

`subset_lint.py`는 이름만 비교한다. 다른 타입에 같은 이름이 있으면 놓치므로 `rattle-check.sh`로 확인한다.

## 6. 모듈과 빌드 배치

빌드는 Bazel 없이 `madang/tools/rattle.py`(증명 없는 컴파일)와 `madang/tools/rattle-prove.sh`(증명 검사)로 한다. 실제로 돌려 본 방법이다(`madang/tools/README.md`).

```
madang/crates/
  X/            Cargo.toml  src/lib.rs
  ledger_core/  Cargo.toml  src/lib.rt  specs/Lib.antt  proofs/{Invariants,Lib}.antt
                rustc/lib.rs        # cargo용 쌍둥이, src/ 밖
```

- **파일 이름**: `mod x;`는 `x.rt`, `x.rs`, `x/mod.rs` 중 하나만 있어야 한다. 둘이면 오류다(`DR:9`). 루트도 `src/lib.rs`와 `src/lib.rt`가 함께 있으면 실패한다. 그래서 쌍둥이를 `rustc/`에 둔다.
- **자산**: `include_str!` 대상은 `src/` 아래에 둔다.
- **Cargo**: `ledger_core/Cargo.toml`에 `[lib] path = "rustc/lib.rs"`.
- **쌍둥이 검사**: `python3 -I tools/twin_check.py crates/ledger_core/src/lib.rt crates/ledger_core/rustc/lib.rs`. 계약과 주석을 뺀 토큰을 비교한다.
- **별도 crate로 두는 이유**: 증명 없이 컴파일하는 crate 안의 `.rt`는 증명이 검사되지 않는다. 또 crate는 고칠 때마다 통째로 재검증되므로 작아야 한다.

증명 없는 컴파일은 Rattle이 어떤 보장도 하지 않는 빌드다. 증명된 것은 `ledger_core`의 계약뿐이다.

## 7. `ledger_core`의 계약

**증명된 것은 이 다섯 함수뿐이다.** 원본은 `crates/ledger_core/src/lib.rt`이고 아래는 그 계약을 말로 옮긴 것이다. 다르면 원본이 맞다. 증명은 표준 라이브러리의 계약을 믿는다.

| 함수 | 모든 입력에서 지키는 것 |
|---|---|
| `next_number(last)` | 결과는 `last + 1`이다. `u64`에 더 들어가지 않을 때만 `None`이다 |
| `is_balanced(lines)` | 차변의 합과 대변의 합이 같을 때, 그때만 `Some(true)`이다. 합이 `u128`을 넘을 때만 `None`이다 |
| `split_half_up(amount, per)` | `amount / per`를 가장 가까운 정수로, .5는 위로 반올림한다. `per`가 0일 때, 그때만 `None`이다 |
| `allocate(total, weights)` | 나눈 것의 합은 정확히 `total`이고, 저마다 제 몫과의 차이가 1보다 작다. 비중의 합이 0이거나 계산이 `u128`을 넘을 때만 `None`이다 |
| `can_move(document, from, to)` | 제자리는 움직임이 아니다. 완료(`Done`)는 끝이다. 전기는 전표만 한다. 전기된 것은 초안으로만, 확정된 것은 취소로만 간다 |

다섯 모두 `#[total]`이라 언제나 끝나고 panic하지 않는다. 증명하지 않은 것도 분명하다: 이 함수를 옳은 값으로 부르는지, 그 결과를 따르는지, 부호와 통화 자릿수, 나머지 crate 전부. 그것은 시험이 본다.

새 계약을 쓸 때:

- 부호, 통화 자릿수, 화면 문구 처리는 `.rs`에 둔다. `.rt`에는 부호 없는 정수만 넘긴다(명세에서 `u64`와 `u128`은 ℕ이라 증명이 쉽다).
- `requires`는 쓰지 않는다. 증명하지 않는 호출자에게는 검사되지 않기 때문이다. 모든 입력을 받는 `#[total]` 함수로 만들고 실패는 `None`으로 돌려준다.
- 명세에 쓰는 정의는 `specs/Lib.antt`, 루프 불변식은 `proofs/Invariants.antt`, 나머지 증명은 `proofs/`의 다른 파일에 둔다. 본문을 고치면 `rustc/lib.rs`도 똑같이 고치고 `twin_check.py`를 돌린다.
- 계약이 정말 무언가를 막는지는 `tools/rattle-remote.sh mutants`로 본다. 본문을 일부러 망가뜨린 변형을 증명이 거부해야 한다.

## 8. 확인하지 못한 것

1. `Module: Send + Sync` supertrait를 통한 `Arc<dyn Module>`의 `Send` 판정. 우리는 trait 객체 대신 함수 포인터를 쓴다.
2. 표준 라이브러리 자체의 증명. upstream이 배포한 것을 그대로 믿는다.
3. 부하가 큰 상태에서 Rattle 실행 파일의 성능과 메모리 사용량.
