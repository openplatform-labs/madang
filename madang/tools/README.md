# tools

`madang/`에서 실행한다. 모두 외부 패키지 없이 python3(3.9 이상)와 bash 3.2 이상으로 돈다.

```sh
tools/check-all.sh                # 전부. 하나라도 실패하면 종료 코드 1
tools/rattle-check.sh mbase mui   # 이 crate들만 Rattle의 reference front end로 검사
```

| 도구 | 하는 일 | 상태 |
|---|---|---|
| `check-all.sh` | 아래 다섯 검사를 동시에 실행하고 따로 보고한다 | 사용 중 |
| `postgres-tests.sh [PART]...` | docker로 PostgreSQL을 띄워 커널, 업무, 프로그램, 모듈 바꾸기의 시험을 거기서 돌리고, 연결을 끊고 서버를 죽여 본다. `running`은 켜 놓은 프로그램으로 옮기기, 백업, 끊김을 본다(node와 `target/release/madang`이 있어야 한다). `check-all.sh`에는 들어 있지 않다. docker가 없으면 건너뛰었다고 말하고 종료 코드 2로 끝난다 | 사용 중 |
| `rattle-check.sh [-v] [--workspace DIR] [CRATE]...` | 의존 순서대로 Rattle의 이름과 타입을 검사한다 | 사용 중 |
| `subset_lint.py LIBRARY SRC...` | 금지 표기와 Rattle에 없는 메서드 이름을 찾는다 | 사용 중 |
| `twin_check.py PROVED.rt PLAIN.rs` | `ledger_core`의 `.rt`와 cargo용 `.rs`의 본문이 같은지 본다 | 사용 중 |
| `api_index.py LIBRARY NAME...` | Rattle 라이브러리에서 함수의 선언 위치를 찾는다 | 사용 중 |
| `crates.py WORKSPACE [CRATE]...` | crate와 의존성을 순서대로 출력한다. 다른 도구가 쓴다 | 사용 중 |
| `rattle-remote.sh test\|build\|prove\|mutants` | Linux 서버의 진짜 컴파일러로 시험, 빌드, 증명한다 | 사용 중 |
| `rattle-program.sh` | 서버의 Rattle 실행 파일을 이 컴퓨터의 브라우저 시험에 연결한다 | 사용 중 |
| `rattle.py`, `rattle-prove.sh`, `rattle-mutants.sh`, `proof_mutants.py` | 위 명령이 서버에서 실행하는 것 | 사용 중 |

## check-all.sh

| 이름 | 명령 | 통과의 뜻 |
|---|---|---|
| `clippy` | `cargo clippy --workspace --all-targets -- -D warnings` | rustc와 workspace lint에 걸리는 것이 없다 |
| `tests` | `cargo test --workspace` | 테스트가 통과한다 |
| `subset_lint` | `subset_lint.py` | 금지 표기가 없다. 이름만 비교하므로 타입은 모른다 |
| `twin_check` | `twin_check.py` | 증명할 코드와 테스트한 코드의 본문이 같다 |
| `rattle_check` | `rattle-check.sh` | reference front end가 거부한 것이 없다 |

실패한 검사만 출력을 보여 준다. 두 cargo 명령은 target 폴더를 같이 쓰므로 서로 기다린다. 동시에 다른 빌드가 돌면 `CARGO_TARGET_DIR`를 따로 준다.

## rattle-check.sh

Rattle 컴파일러는 x86-64 Linux에서만 돌지만, 그 저장소에는 AnTT로 쓴 두 번째 front end가 있다. 이 도구는 그것을 이 Mac에서 우리 crate에 적용한다. crate 이름을 주면 그 아래 crate는 읽기만 하고, 본문은 요청한 crate만 검사한다. 의존성은 각 `Cargo.toml`에서 읽는다. `src/lib.rt`가 있으면(`ledger_core`) 그것이 root다.

**검사하는 것:** 문법, import, 이름과 공개 범위, crate 사이의 타입, trait 구현, 빠진 match 갈래, MIR로 낮추기.
**검사하지 못하는 것:** move, borrow, lifetime, 가변성, linear 값의 누락, 계약(`requires`, `ensures`), 증명. 앞의 넷은 cargo가 잡는다. 기계어 생성과 실행은 전혀 확인하지 않는다.

종료 코드는 0(거부 없음), 1(거부가 있거나 답을 얻지 못함), 2(사용법이나 도구 문제)다. `JOBS=n`은 동시 process 수(기본 4)다. 결과는 저장되어 바뀐 crate와 그 위의 crate만 다시 검사한다. 여섯 시간 동안 쓰지 않은 결과는 지운다.

### 거부가 나왔을 때

reference는 컴파일러보다 좁다. `invalid`라고 해도 우리 코드가 틀렸다는 뜻이 아닐 수 있다. 먼저 표를 보고 대신 쓸 표기로 바꾼다. 표에 없으면 `api_index.py`로 시그니처를 확인한다.

| 쓴 것 | 메시지 | 대신 |
|---|---|---|
| closure를 `fn` 타입 자리에 넣기 | `mismatched types` | 이름 있는 `fn` |
| `Box::new(\|tx, id\| ..)`를 `Box<dyn Fn>` 자리에 넣기 | `a type has to be known here` | 매개변수 타입을 적는다: `\|tx: &mut Tx, id: i64\|` |
| `.map(str::trim)` | `nothing visible has this name` | `.map(\|s\| s.trim())` |
| `&path_buf`를 `&Path` 인자로 넘기기 | `mismatched types` | `path_buf.as_path()` |
| `PathBuf`, `OsString`에서 `Path`, `OsStr`의 메서드 호출 | `no such method` | `.as_path().join(..)`, `.into_string()` |
| `Arc<dyn T>`의 메서드 호출 | `no such method` | `Box<dyn T>`, `&dyn T` |
| `Box<str>`, `type X = dyn T` | `a slice or a dyn needs a pointer` 등 | `String`, `Box<dyn T>`를 그대로 적기 |
| `impl Trait` 인자와 반환 | `undecided: an impl Trait` | 이름 있는 타입 매개변수 |
| 인라인 `mod`의 `#[derive(Debug)]` | `no rule of a macro matches` | 모듈을 파일로 나누기 |

바꿀 수 없고 우리 코드가 맞다고 확인했으면 `rattle-check/known-faults`에 근거와 함께 그 줄을 적는다. 본문 검사의 거부만 적을 수 있다. 그 항목은 출력되지만 실패로 세지 않고, 더 나오지 않으면 지우라고 알려 준다.

`.rs` 파일은 검사 전에 `rattle-check/dialect.py`가 메모리에서만 고쳐 쓴다. reference가 모르는 Rust dialect의 규칙을 풀어 쓰는 것이다. `std::sync`, `std::thread`와 map, set은 `std::lang::rust`의 것이 되고(그래서 `lock()`과 `join()`이 `Result`를 준다), `&Path`와 `&OsStr`는 `RefPath`와 `RefOsStr`가 되며, `debug_assert!`, `concat!`, `env!`, `include_str!`는 타입이 같은 것으로 바뀐다.

### 설치

```sh
tools/rattle-check/setup.sh   # 결과: $RATTLE_CHECK_HOME
```

기본 위치는 `rattle-check/default-home`에 적힌 폴더(프로젝트 옆 `.work/rattle-tool`)다. 임시 폴더에 두면 재부팅할 때 지워진다. git, 안정판 Rust, 디스크 약 1 GB, 메모리 4 GB가 필요하다. 이미 끝난 단계는 건너뛴다.

이 Mac에서 새 폴더로 확인했다: 패치, antt 빌드(다른 작업과 겹쳐 7분), 라이브러리(5분)까지 끝났고, 라이브러리 결과가 처음 만든 것과 byte 단위로 같았다. 첫 단계인 GitHub에서 받기는 실행하지 않고, 이미 받은 사본으로 대신했다. 받기 명령은 작은 로컬 저장소로만 시험했고, `sources.list`가 필요한 파일을 모두 고르는지는 사본의 파일 목록과 비교했다.

### 얼마나 믿을 수 있나

upstream commit `3237c149` 기준으로 측정했다.

| 대상 | 결과 |
|---|---|
| upstream의 판정 예제 147개(`reference/tests/verdicts`, `STRICT=1`) | 147개 모두 기대한 메시지 |
| upstream의 완성 프로그램 27개(`.rt`) | 24개 통과. 3개는 위 표의 `str::trim`, `impl Trait`, `Debug` derive |
| upstream의 dialect 시험 71개(`.rs`) | 14개만 통과. 드문 표기만 모은 시험이라 `async`, `dyn` 별칭, `#[path]` 같은 우리가 쓰지 않는 것이 대부분이다 |
| crate 5개짜리 표본에 넣은 결함 11개(crate를 넘는 타입 오류 포함) | 11개 모두 맞는 crate와 항목에서 거부 |

시간과 메모리는 이렇다. `mbase`, `mhttp`, `ledger_core`(본문 약 780개)는 함께 33초, 8,700줄짜리 crate는 100~150초 걸렸다. process 하나는 대개 1~2 GB를 쓰지만 긴 함수가 많으면 4.6 GB까지 썼다. 메모리가 모자라면 `JOBS=2`로 줄인다. process가 7 GB를 넘거나 남은 디스크가 3 GB보다 적으면 멈추고 `could not tell`이라고 답한다.

## 진짜 Rattle (Linux 서버)

```sh
export RATTLE_HOST=서버의_ssh_이름
tools/rattle-remote.sh test              # cargo 시험을 모두 Rattle로 컴파일하고 실행
tools/rattle-remote.sh build madang -O3  # 배포용 실행 파일. 결과는 서버의 $RATTLE_BASE/bin/madang
tools/rattle-remote.sh prove             # ledger_core의 증명 검사
tools/rattle-remote.sh mutants           # 일부러 망가뜨린 변형을 증명이 거부하는지 확인
```

두 명령 `test`와 `build`에는 다른 작업공간을 줄 수 있다: `tools/rattle-remote.sh --workspace ../extensions test`. 그 안의 `platform` 링크가 가리키는 마당 위에서 그 작업공간의 시험만 돌린다. `rattle-program.sh`는 `RATTLE_PROGRAM=이름`이면 그 프로그램을 띄운다(`extensions/test/rattle-example.sh`처럼).

서버에는 upstream commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`을 `$RATTLE_BASE/src`(기본 `/opt/rattle-build/src`)에 받아 `rattle/bootstrap.sh`를 끝내 두어야 한다. x86-64, AVX2, systemd, python3 3.11 이상이 필요하고 Bazel은 필요 없다. bootstrap은 12코어로 2시간 16분, 최대 메모리 17.8 GB가 들었다. 작업은 `$RATTLE_BASE`만 쓸 수 있고, 네트워크가 없으며, 메모리와 시간이 제한된다. 숨길 폴더는 `RATTLE_HIDDEN`에 적는다. 한 번에 하나씩만 실행한다.

**화면까지 Rattle로 시험**하려면 먼저 `build madang`을 실행하고, 대역 프로그램을 종단 시험에 준다. 서버의 127.0.0.1에서만 열리고 두 포트(업무와 관리)가 ssh로 이어진다. 설정은 `target/rattle-env`에 `RATTLE_HOST=이름`으로 적는다.

```sh
node web/test/e2e-base.mjs tools/rattle-program.sh assets
tools/rattle-program.sh --clean          # 서버에 남은 프로그램과 시험 자료를 지운다
```

서버에서는 프로그램이 하나만 돈다. `e2e-flow.mjs`는 둘을 함께 돌리므로 `node web/test/e2e-flow.mjs tools/rattle-program.sh assets sell`처럼 흐름을 하나씩 준다.

**시험**은 `#[test]`를 일반 함수로 바꾸고 시험마다 process를 따로 띄운다. Rattle의 panic은 process를 끝내기 때문이다. 그래서 `catch_unwind`를 쓰는 시험, 자기 소스를 읽는 시험, `#[ignore]` 시험은 빠진다. 떠 있는 실행 파일을 밖에서 보는 `crates/madang/tests/process.mjs`도 여기에 없다.

**빌드**는 증명을 검사하지 않는다. upstream은 이런 빌드에 아무것도 보장하지 않는다.

마지막으로 돌린 결과(2026-12-27 08시 50분의 소스): crate 16개의 시험 1,415개가 프로그램 42개로 컴파일되어 모두 통과했고, `-O3`로 만든 `madang`에서 `e2e-base.mjs`와 `e2e-flow.mjs`의 여덟 흐름이 모두 끝까지 됐다. 소스를 고치면 다시 돌리고 이 줄의 날짜와 수를 고친다.

**증명**이 통과하면 다음이 성립한다: 표준 라이브러리의 계약이 맞다면, `ledger_core`의 다섯 함수는 모든 입력에서 끝나고, panic하지 않으며, `src/lib.rt`의 `ensures`를 지킨다. 다음은 포함하지 않는다.

- 표준 라이브러리 자체의 증명(upstream이 배포한 것이며 여기서 다시 검사하지 않는다)
- 나머지 crate와, 증명 없이 만든 실행 파일
- 증명을 검사하는 `rattle` 실행 파일 자체(upstream도 검증되지 않았다고 밝힌다)
