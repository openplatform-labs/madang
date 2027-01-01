# 밖에서 만드는 모듈

여기는 마당과 따로 있는 Cargo 작업공간이다. **마당의 파일을 하나도 고치지 않고** 모듈을 더해 자기 프로그램을 만든다. 마당은 여기에 무엇이 있는지 모른다. 이 폴더는 다른 저장소로 옮겨도 된다.

왜 이렇게 하는지는 [확장 전략](../docs/PLATFORM.md)에 있다.

## 먼저 돌려 보기

```sh
cd extensions
cargo test                                  # 예제의 시험. 처음에는 플랫폼까지 컴파일한다
cargo build --release
target/release/example --data /tmp/example --assets platform/assets --demo --port 8910 --admin-port 8911
```

예제 `delivery_hint`는 거래처에 "배송 안내"를 적으면 출고 화면에 보여 준다. 거래처 "푸른고래섬 문구점"에 이미 하나가 적혀 있다.

## 어디에 무엇이 있나

| | |
|---|---|
| `platform` | 쓰는 마당의 `madang` 폴더를 가리키는 링크. **플랫폼의 버전은 이 링크가 정한다** |
| `crates/delivery_hint` | 모듈 하나: 필드, 화면, 시험 셋 |
| `crates/example` | 표준 모듈에 그 모듈을 더한 실행 프로그램. 파일 하나다 |
| `requests/` | 플랫폼에 바라는 것. [양식](requests/TEMPLATE.md) |
| `crates/approval`, `crates/approval_program` | [주문 확정 승인](crates/approval/README.md): 정한 거래처의 견적은 승인받아야 확정된다. 규칙과 버튼, 대화상자가 있는 예 |
| `approval/ACCEPTANCE.md` | 그 모듈의 인수시험. `crates/approval/tests`와 `test/approval.mjs`가 번호대로 돌린다 |
| `crates/manufacturing`, `crates/manufacturing_program` | [아주 작은 제조](crates/manufacturing/README.md): 재료를 쓰고 그 금액으로 제품을 들인다. 자기 문서, 메뉴, 권한이 있고 재고와 장부에 이어지는 예 |
| `manufacturing/ACCEPTANCE.md` | 그 모듈의 인수시험. `crates/manufacturing/tests`와 `test/manufacturing.mjs`가 돌린다 |
| `packages/manufacturing.mod`, `crates/manufacturing_file` | 같은 제조를 [파일 하나](packages/manufacturing.mod)로 쓴 것과 그 시험. crate에는 시험만 있고, `test/manufacturing-file.mjs`는 표준 실행 파일에 파일을 넣어 브라우저에서 완료해 본다. [검토](packages/manufacturing.review.md) |
| `project/ACCEPTANCE.md`, `packages/project.madang`, `crates/project_file` | [프로젝트와 작업](packages/project/): 플랫폼을 얼린 뒤에 정한 업무를 문서만 보고 파일로 만든 것. 폴더로 나누어 쓰고 [묶음](packages/project.madang)으로 넣는다. 폴더를 고치면 [다시 묶는다](../docs/MODULE_LANGUAGE.md#9-폴더로-나누기). `test/project-file.mjs`가 표준 실행 파일에서 아홉 가지를 브라우저로 본다. [검토](packages/project.review.md) |
| `packages/inquiry.mod`, `crates/inquiry_file` | [메일 문의](packages/inquiry.mod)와 규칙·회사 권한·대화·화면 시험. `기회` 메뉴의 `메일 문의`에서 연다. 메일은 [연결 프로그램](../connectors/mail/README.md)이 맡는다. [검토](packages/inquiry.review.md) |
| `test/mail.mjs` | 표준 실행 파일, `inquiry.mod`, [메일 연결 프로그램](../connectors/mail/README.md), 가짜 메일 서버를 이어 메일에서 문의, 견적 메일, 답장까지 브라우저로 해 본다. 끝에 양쪽을 번갈아 24번 멈춘다 |
| `service/ACCEPTANCE.md`, `packages/service.mod`, `crates/service_file` | [수리 접수](packages/service.mod): 앞을 만들지 않은 쪽이 [인수시험](service/ACCEPTANCE.md)과 공개 문서만 보고 만든 파일 모듈. crate에는 판정하는 쪽이 쓴 시험만 있다. [검토](packages/service.review.md) |
| `service/portal.mjs`, `test/service.mjs` | 지어낸 [고객 창구](service/PORTAL.md)와, 표준 실행 파일에 `service.mod`와 [연결 프로그램](../connectors/portal/README.md)을 이어 브라우저로 끝까지 가는 시험. 24번 강제로 끄고 옛 백업도 되돌린다. 실행 파일과 `assets`를 한 벌 더 주면, 끝에 같은 자료를 그 버전으로 열어 이어 간다 |
| `chat-ai/`, `test/chat-ai.mjs` | 채팅 알림과 AI 초안의 [인수시험](chat-ai/ACCEPTANCE.md), 흉내 낸 [채팅과 AI](chat-ai/SERVICES.md). 시험은 표준 실행 파일에 [채팅](../connectors/chat/README.md)과 [AI](../connectors/ai/README.md) 연결 프로그램을 이어, 권한과 방을 잃게 하고, 숨은 지시를 그대로 따르는 AI를 붙이고, 양쪽을 번갈아 48번 끈다. `python3.11`이 있어야 한다(다른 것은 `PYTHON`으로) |
| `test/module-page.mjs` | 관리 창구에서 제조 파일을 올려 허락하고, 쓰고, 중지하고, 다시 켜고, 지워 본다. 끝에 `bundle`을 붙이면 제조를 묶음으로 올리고, 프로젝트의 묶음도 본다 |
| `test/store-page.mjs` | 스토어를 더하고 목록을 읽어, 모듈과 그것이 기대는 모듈을 한 번 허락해 넣어 본다. GitHub 대신 시험이 답한다. 끝에 `live`를 붙이면 진짜 스토어에서 제조를 받아 생산까지 완료한다. 인터넷이 있어야 한다 |
| `test/project-job.mjs` | 1.0.0으로 쓰던 프로젝트를 관리 창구에서 지금 버전으로 바꾸고, 팀이 끝낸 작업이 수주 프로젝트의 진척이 되는지 브라우저로 본다([기준](../docs/PROJECTS.md#15-5-1의-결과)) |
| `test/project-views.mjs` | 작업 1,000개를 표, 보드, 간트, 달력으로 열어 견주고, 맡은 사람과 맡지 않은 사람이 끌어 보고, 휴대전화의 폭으로 본다([기준](../docs/PROJECTS.md#16-5-2의-결과)) |
| `test/project-automation.mjs` | 책임자가 화면에서 규칙을 적고, 맡은 사람이 할 일을 받고, 끝내면 책임자가 알림을 받는다. 볼 수 없는 사람에게는 가지 않고 규칙에 문제가 남는다([기준](../docs/PROJECTS.md#17-5-3의-결과)) |
| `test/project-extras.mjs` | 관리자가 작업에 항목 넷을 더하고, 팀이 적고 찾고 거르고 보드에서 옮긴다. 이름을 바꾸고, 숨기고, 되살리고, 완전히 지운다([5-4](../docs/PROJECTS.md#18-5-4의-결과)) |
| `updates/`, `test/update-page.mjs` | [제조와 프로젝트의 다음 버전](updates/ACCEPTANCE.md)과 일부러 틀린 버전 다섯. 시험에 쓰는 옛 판은 `updates/old/`에 있다. 시험은 쓰는 중인 1.0.0을 관리 창구에서 바꾸고, 바꾸는 도중에 40번 죽여 본다 |
| `check.sh` | 이 컴퓨터에서 할 수 있는 검사 모두 |

## 새 모듈

1. `crates/delivery_hint`를 복사해 이름을 바꾼다. crate 이름은 플랫폼의 것과 겹치면 안 된다. 의존성은 `../../platform/crates/…`로 적는다.
2. `src/lib.rs`에 `MODULE`을 만든다. 모델과 행동은 [mkernel GUIDE](../madang/crates/mkernel/GUIDE.md), 화면은 [mui GUIDE](../madang/crates/mui/GUIDE.md), 각 업무의 필드는 그 crate의 `API.md`에 있다.
3. 실행 프로그램의 목록에 넣는다. **기대는 모듈보다 뒤에** 온다.

```rust
let mut modules = standard::MODULES.to_vec();
modules.push(my_module::MODULE);
Program { name: "my_program", modules, demo: standard::load_demo }.main()
```

지킬 것:

- 반드시 지켜야 하는 규칙은 버튼이 아니라 상태에 건다: `.on_change(&["state"], f)`. `before`는 `order::confirm`을 바로 부르면 지나친다.
- 기대도 되는 이름은 [약속 목록](../madang/crates/mprogram/tests/PROMISES.md)에 있는 것뿐이다. 없는 이름이 필요하면 쓰되 요청 파일로 알린다. 약속하지 않은 이름은 다음 버전에서 없어질 수 있다.
- 모델과 필드의 이름은 자료에 남는다. 다른 모듈과 겹치지 않는 이름을 고른다. 한번 값을 적은 필드는 지우거나 형식을 바꾸지 못한다.
- crate 하나에 `src/lib.rs`나 `src/main.rs` 중 하나만 둔다. 외부 crate는 쓰지 않는다. 쓸 수 없는 표기는 [RATTLE_SUBSET](../docs/RATTLE_SUBSET.md)에 있다.
- 시험은 `crates/이름/tests/이름.rs`에 둔다.

## 시험

| 무엇을 | 어떻게 |
|---|---|
| 규칙, 권한, 화면의 행동 | `mui::testing::open(&modules)`: 메모리 안, 2026-12-24 09:00 |
| 설치, 업그레이드, 제거 | `mui::testing::open_in(&modules, 폴더)`: 닫고(`drop`) 다른 모듈 목록으로 다시 연다 |
| 실제 화면 | `node test/hint.mjs target/release/example platform/assets`. Chrome이 있어야 하고, 먼저 `platform/web`에서 `npm ci`를 한다 |
| 모듈을 넣어도 나머지가 전과 같은가 | `node platform/web/test/e2e-flow.mjs target/release/example platform/assets`: 문의에서 수금까지, 부족에서 지급까지. 같은 저장소에서는 한 번에 하나만 돌린다 |

예제의 [tests/hint.rs](crates/delivery_hint/tests/hint.rs)가 앞의 두 가지를 모두 한다. 두 회사의 자료를 만들고, 주문을 만들어 확정하고, 거절의 앞뒤를 비교하는 방법은 플랫폼의 [promises.rs](../madang/crates/mprogram/tests/promises.rs)에 있다.

### 브라우저 시험 쓰기

[test/approval.mjs](test/approval.mjs)의 `session`을 본떠 쓴다. 자료 폴더, 서버, 사용자마다 브라우저 하나를 만들고 끝나면 모두 닫는다. `hands(page, 주소, 폴더)`가 사람이 하는 일을 한다.

| | |
|---|---|
| `visit('form/모델/번호')`, `visit('list/목록')` | 그 화면으로. 이미 그 화면이면 다시 읽지 않는다. 새로 읽으려면 다른 화면에 들른다 |
| `press('new')`, `press('edit')`, `press('run_행동')` | 버튼. "더 보기" 안에 있어도 누른다 |
| `fill({필드: 값})`, `addLine('line_ids', {필드: 값})`, `save()` | 연결은 이름의 글로 찾는다. 대화상자가 열려 있으면 그 안에 적는다 |
| `click('dialog[open] .m-button-primary')` | 대화상자의 강조된 버튼 |
| `reads({필드: 글})`, `toast()`, `errors()`, `saved('모델')` | 보이는 것. `saved`는 저장된 번호를 준다 |

`page`는 `hands`에 없으므로 따로 가지고 있는다(`page.js('...')`). 이 도우미는 써도 되지만 약속은 아니다.

```sh
./check.sh
```

`rattle_check`에는 Rattle 검사 도구가 있어야 한다([설치](../madang/tools/README.md)). 없으면 그 줄만 실패한다.

### 실제 Rattle로

준비된 Linux 서버가 있어야 한다([준비](../madang/tools/README.md)). `platform`이 가리키는 마당과 이 폴더를 함께 보내, 여기의 시험만 돌린다.

```sh
platform/tools/rattle-remote.sh --workspace . test
```

```sh
platform/tools/rattle-remote.sh --workspace . build example -O3
```

만든 프로그램을 브라우저로 시험하려면:

```sh
node test/hint.mjs test/rattle-example.sh platform/assets
```

증명은 없다. "Rattle로 컴파일되고 시험이 통과한다"까지만 말할 수 있다.

## 쓰던 자료에 넣기

새 필드는 처음 시작할 때 스스로 생긴다. **모듈이 값을 하나라도 적은 뒤에는 그 모듈이 없는 프로그램으로 열 수 없다.** 그래서 늘 이 순서로 한다.

1. 프로그램을 멈춘다.
2. 자료 폴더를 통째로 복사하고, **그때의 실행 파일과 `assets`도 함께** 보관한다. 되돌릴 때 셋이 모두 필요하다.
3. 복사본을 새 프로그램으로 연다. 포트를 다르게 준다.

   ```sh
   target/release/example --data 복사본 --assets platform/assets --port 8910 --admin-port 8911
   ```
4. 복사본에서 확인한 뒤 진짜 폴더를 새 프로그램으로 연다.

되돌리기: 멈추고, 보관한 폴더를 보관한 실행 파일로 연다. 그 사이에 적은 것은 없어진다.

모듈을 빼면 `delivery_hint`처럼 값이 남은 필드의 이름을 대며 시작을 거부하고, 파일은 그대로 둔다. 값을 옮기거나 버리고 빼는 절차는 아직 없다.

## 플랫폼의 버전 바꾸기

버전은 커밋이다. 모듈의 소스는 그대로 두고 링크만 바꾼다. 원래 것은 `../madang`이다.

```sh
git worktree add ../../madang-next 커밋
ln -sfn ../../madang-next/madang platform
./check.sh
```

이 폴더가 생긴 커밋보다 앞의 마당에는 `mprogram`이 없어 붙일 수 없다.

## 바라는 것이 있을 때

플랫폼을 고치거나 돌아가는 길을 만들지 않는다. `requests/날짜-제목.md`를 [양식](requests/TEMPLATE.md)대로 하나 쓴다. 문서에 없어서 플랫폼의 소스를 읽었다면 그것도 요청이다. 답은 같은 파일에 적힌다.
