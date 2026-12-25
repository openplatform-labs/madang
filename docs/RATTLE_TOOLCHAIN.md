# Rattle 툴체인: 이 Mac에서 소스를 검사할 수 있는가

기준: `github.com/anthropics/rattle` commit `3237c1496bb7`(2026-12-17). 실험일 2026-12-24, Apple M3 Pro, 18 GB RAM.

**실험 기록이다. 지금 쓰는 도구는 `madang/tools/rattle-check.sh`이고 사용법은 `madang/tools/README.md`에 있다.** 아래의 `check.sh`는 그 도구의 첫 판이다.

경로 표기: `TOOL`은 그때의 실험 폴더이고 지금은 프로젝트 옆 `.work/rattle-tool`이다. 나머지 경로는 `TOOL/repo/` 기준이다.

## 결론

- **된다(front end까지).** Rattle의 AnTT reference front end를 macOS arm64에서 네이티브로 돌려 우리 소스의 구문, import, 이름, 타입, impl, 패턴 완전성, MIR lowering을 검사한다. crate 하나에 보통 4~7초, 구문 오류는 1초 안쪽이다.
- **진짜 컴파일러는 Linux 서버에서 쓴다.** 이 Mac에서는 실행할 수 없다. x86-64 Linux 서버에서 bootstrap, 모든 crate의 빌드와 시험, `ledger_core`의 증명을 실행해 확인했다(`madang/tools/README.md`).
- `ok`는 "이름과 타입이 맞는다"는 뜻이다. move/borrow 오류는 잡지 못하므로 같은 `.rs`를 `cargo check`에도 통과시켜야 한다.
- `invalid`에도 오탐이 있다(5절). 틀렸다고 단정하기 전에 5절 표를 본다.

## 1. 사용법

```sh
TOOL/check.sh path/to/src/main.rs     # crate 전체: 폴더 아래 같은 확장자 파일이 모듈이다
TOOL/check.sh one_file.rt             # 단일 파일
JOBS=2 TOOL/check.sh -v ...           # antt 프로세스 수(기본 4), 단계별 시간
STRICT=1 TOOL/check.sh ...            # 엄격 규칙의 undecided도 보고
```

종료 코드: 0 거부 없음, 1 문제 있음 또는 판단 불가(`tool:`), 2 사용법/설치 문제. 여러 개를 동시에 실행해도 된다(4개 동시 실행 확인).
`.rs` root는 Rust dialect로, `.rt` root는 일반 Rattle로 읽는다(`.rt`도 `#![dialect(Rust)]`가 있으면 dialect).

실제 출력:

```
$ check.sh t/good.rt
t/good.rt: ok (5.7s)                                              exit 0
$ check.sh t/bad_type.rt          # self.fields.len() 을 self.fields.name 으로 바꾼 파일
app::_::count: body: invalid: no such field
t/bad_type.rt: 1 problem(s) (6.0s)                                exit 1
$ check.sh t/bad_syntax.rt        # 8행의 ':' 하나를 지운 파일
.../t/bad_syntax.rt:8: syntax: invalid: a syntax error (in the item that starts on this line)
$ check.sh t/rs_bad/main.rs       # 하위 모듈 sale.rs 의 인자 타입 오류
app::sale::install: body: invalid: mismatched types
```

위치는 구문 오류만 `파일:행`(item 시작 행)이고, 나머지는 item 경로다. impl은 이름이 없어 `_`로 나온다.

## 2. 네이티브 빌드: 성공

| 항목 | 결과 |
|---|---|
| 명령 | `RUSTUP_TOOLCHAIN=stable cargo build --release --locked -p antt -j 8`, LTO 끔, codegen-units 16 (`TOOL/build-antt.sh`) |
| toolchain | 이미 있던 stable 1.100.1. **새로 설치한 것은 없다.** 저장소는 nightly-2026-08-15를 고정하지만(`antt/rust-toolchain.toml:7`) stable도 될 것이라고 적고 있다(`antt/README.md:86`) |
| 시간, 메모리 | 205초. `antt-elab`의 rustc가 최대 약 3.9 GB |
| 산출물 | arm64 Mach-O 64 MB |

macOS 전용 문제 하나: antt가 자기 실행 파일을 `/proc/self/exe`로 찾기 때문에(`antt/crates/antt-elab/src/artifact.rs`, 원본 456행) macOS에서는 **캐시 없이** 동작한다. scratch 사본에서 Mach-O `LC_UUID`를 읽도록 고쳤다(`TOOL/antt-macos-cache.patch`). 캐시 키에만 쓰이는 코드이고 타입 규칙은 건드리지 않는다. 효과: front end 로드 2.9초 → 0.3초.

antt 문서는 x86-64 Linux 밖의 판정을 보증하지 않는다(`antt/docs/overview.md:57`). 우리는 증명이 아니라 lint로만 쓴다.

## 3. 검사기 구조

`rattle/reference/stage0/stage0.sh`의 앞부분(구문 → 이름 → 본문)을 Python으로 옮겼다. 원본은 GNU find/sed/xargs, bash 4.4, `/proc/meminfo`가 필요해 macOS에서 그대로 돌지 않는다.

| 파일(TOOL 아래) | 역할 |
|---|---|
| `check.sh`, `check.py` | 진입점, crate별 검사 |
| `Check.antt` | 문제마다 item 경로를 붙이는 래퍼. reference의 공개 함수만 호출한다 |
| `stage0.py`, `setup.py` | 라이브러리 준비. 호출표 20개 파일은 `model.lock`의 SHA-256과 일치 |
| `strip.py` | 라이브러리에서 주석, 계약, 함수 본문을 제거 |
| `mini/` | backend에서 stage 0이 쓰는 `Source.antt`만 노출 |

**본문 제거가 핵심이다.** 문서상 `std` 이름 해석에 17 GB가 든다(`reference/stage0/README.md:21`). 서명, 타입, 매크로, `const fn`, `-> impl ..` 함수만 남기니(4.6 MB → 2.1 MB) 최대 3.1 GB, 93초에 끝났다. header가 거부된 `std` item은 저장소가 이미 알려진 것으로 적은 두 개(`rattle/bootstrap/skipped`의 `from_abstract_name`)뿐이라, 제거 때문에 새로 생긴 거부는 보이지 않았다.

## 4. 얼마나 믿을 수 있나 (측정)

| 대상 | 결과 |
|---|---|
| 저장소의 verdict 사례(`reference/tests/verdicts`), `STRICT=1` | **147/147 일치**. `externs` 24개는 도우미 crate `declared`를 함께 올렸을 때(`EXTRA=declared`) |
| 저장소의 완성 프로그램(`tests/first_programs`, `tests/programs/cat`) | **25/28 통과**. 셋은 오탐 |
| 저장소의 dialect 모서리 테스트(`tests/dialect/*/src/main.rs`) | **17/95만 통과**. 일부러 드문 기능을 쓰는 시험이다 |
| 결함 하나씩 넣은 자체 probe | 이름/타입 결함 10/10 검출, 아래 "못 잡는 것" 7/7 미검출 |

147개 전체는 마지막 두 수정(동시 실행 안전성, `.rs` 지원) 전에 돌렸다. 최종 코드로는 표본만 다시 돌렸고 모두 일치했다(25개). 28개 프로그램은 `.rs` 지원 직전 코드로 돌렸다.

**잡는 것(확인):** 없는 이름/필드/메서드/import, 인자 수, 정수 폭 불일치, 빠진 필드, impl 누락과 서명 불일치, 불완전한 `match`, 불충족 trait bound, private 필드, 잘못된 `?`.

**못 잡는 것(확인):** 이동 후 사용, borrow 충돌, `mut` 없는 대입, dangling 참조, `unsafe` 없는 역참조, linear 값 누수, 거짓 계약. 문서와도 일치한다(`reference/README.md:49-60`, `reference/stage0/README.md:37`).

## 5. 오탐을 피하는 작성 규칙

| 쓰지 말 것 | 메시지 | 대신 |
|---|---|---|
| 인자/반환의 `impl Trait` | `undecided: an impl Trait` | `fn f<F: Fn(u32) -> u32>(..)`, `Box<dyn ..>` |
| 인라인 `mod m { #[derive(Debug)] .. }` | `no rule of a macro matches` | 모듈을 별도 파일로(`Clone`, `PartialEq`만이면 인라인도 통과) |
| `.map(str::trim)` | `nothing visible has this name` | `.map(\|s\| s.trim())` |
| `Arc<dyn T>`의 메서드 호출 | `no such method` | `Box<dyn T>`, `&dyn T` (`Arc<Struct>`는 통과) |
| `Box<str>` | `nothing visible has this name` | `String` |

`mutex.lock()`과 `handle.join()`은 rustc처럼 `Result`를 준다. `madang/tools/rattle-check.sh`가 dialect의 이름을 풀어 쓰므로 오탐이 나지 않는다.

통과를 확인한 것: `BTreeMap`/`HashMap`, `TcpListener`/`TcpStream`, `OpenOptions`+`sync_data`, `println!`/`format!`/`write!`/`vec!`/`matches!`, `Vec<Box<dyn T>>`, `Box<dyn Fn>` 필드, `let-else`, slice 패턴, `?`+`From`, 모든 표준 derive, iterator adapter와 closure.

일반 `.rt`에서는 `#[derive(Drop)]`이 없는 struct를 `BTreeMap`에 넣을 수 없다(`library/std/src/collections/btree_map.rt:329`). `insert`가 `no such method`로 나오며, 이것은 오탐이 아니다. dialect에서는 자동으로 붙는다.

## 6. 진짜 컴파일러에 필요한 기계

upstream의 요구는 x86-64 Linux + AVX2, 메모리 32 GiB, 12코어에서 4~6시간, 디스크 약 10 GB다(`rattle/README.md:31`, `:55`). 우리 서버에서는 12코어로 2시간 16분, 최대 메모리 17.8 GB, 디스크 9.2 GB가 들었고, 마지막 두 단계의 결과가 byte 단위로 같았다.

## 7. 도구의 위치

프로젝트의 도구는 `madang/tools/`에 있고 사용법은 그 폴더의 README에 있다. front end 검사기의 빌드 결과(약 1 GB)는 프로젝트 옆 `.work/rattle-tool`에 있다. 지워지면 `madang/tools/rattle-check/setup.sh`로 다시 만든다(약 10분).
