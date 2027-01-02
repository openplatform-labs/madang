# 마당(Madang) 설계

Odoo 20.0의 구조와 동작을 분석해 Rattle로 새로 만든 ERP다. 소스, 화면 정의, 문구, 그림을 옮기지 않는다. 모델 구성과 업무 규칙은 `docs/analysis/*.md`를 근거로 우리 구조에 맞게 다시 설계한다. 화면은 A2UI v1.0 메시지로만 구성한다.

## 1. 범위

| 들어감 | 빠짐 |
|---|---|
| 플랫폼(모델 등록, 계산 필드, 도메인, 권한, 번호, 작업 이력), 거래처, 상품·단위·가격표, 기회(CRM), 판매, 구매, 재고와 원가, 회계(청구·수금·분개·보고서), 이들의 연결 | HR, 제조, POS, 웹사이트, 프로젝트, 국가별 회계, 메일 게이트웨이, PDF, 다국어, Studio, 모듈 런타임 설치 |

세부 범위와 제외 항목은 각 분석 문서의 권고를 따른다. "Phase 2"로 적힌 것은 이번 범위가 아니다. 사용자에게 없는 것의 목록은 `README.md`에 있다.

## 2. crate 구성

```
madang/
  Cargo.toml  clippy.toml
  crates/
    ledger_core/  증명 대상 순수 함수. src/lib.rt(계약) + rustc/lib.rs(쌍둥이). 의존성 없음
    mbase/        오류, Dec, 날짜, JSON, 암호, 텍스트, platform(잠금·스레드·시계)
    mcalc/        반올림 배분, 세금, 지급 조건, 단위 환산, 가격 규칙 (순수 함수)
    mpg/          PostgreSQL과 말하는 통신 코드 (`docs/POSTGRES.md`)
    mkernel/      모델 등록부, 저장소+WAL(또는 PostgreSQL), 트랜잭션, 도메인, 권한, 재계산, 초안
    mhttp/        HTTP/1.1 서버, 세션, 정적 파일
    mui/          화면 기술자 → A2UI 메시지, 행동(action) 분배
    app_base/     사용자·그룹·회사·통화·국가·거래처·단위·상품·가격표
    app_hr/  app_crm/  app_stock/  app_account/      서로를 모르는 업무 모듈
    app_sale/  app_purchase/  app_valuation/  그 위의 업무 모듈 (`docs/MODULES.md`)
    app_commerce/ 고객이 직접 주문하는 창구. 판매의 뒤 (`docs/COMMERCE.md`)
    app_job/      프로젝트. 위의 모든 업무 모듈 뒤 (`docs/PROJECTS.md`)
    app_segment/  부문. 프로젝트의 뒤 (`docs/SEGMENTS.md`)
    mpackage/     파일로 온 모듈: 읽기, 검사, 실행, 허락 (`docs/PACKAGES.md`)
    mprogram/     모듈을 프로그램으로: 표준 모듈 목록, 옵션, 첫 비밀번호, 지어낸 회사, HTTP 연결
    madang/       실행 파일. 위에 이름과 모듈 목록만 준다
    mshop/  madang_shop/  고객 사이트의 프로그램. 마당의 커머스 창구만 부른다 (`docs/COMMERCE.md`)
  web/            Angular와 IBM Carbon v12로 만든 화면(공식 @a2ui/angular) + 우리 catalog, 빌드 결과는 assets/
  shop/           고객 사이트의 화면. web/shop에서 만든다
  assets/         index.html, admin.html, app.js, app.css (서버가 시작할 때 읽는다)
  tools/          subset 검사, Rattle 프런트엔드 검사, 쌍둥이 검사, 실행 스크립트
```

의존 방향: `ledger_core ← mcalc`, `mbase ← 모두`, `mpg ← mkernel`, `mkernel ← mui ← app_*`, `app_base ← app_hr, app_stock, app_account, app_crm ← app_sale(← app_commerce), app_purchase, app_valuation ← app_job ← app_segment ← mprogram ← madang`, `mui ← mpackage ← mprogram`. 고객 사이트는 `mbase, mhttp ← mshop ← madang_shop`뿐이고 업무 모듈을 모른다. 밖의 프로그램은 `madang` 대신 `mprogram`에 붙는다(`extensions/`). 거꾸로 부르지 않는다. 아래 모듈이 위 모듈의 일을 알아야 하면 kernel의 확장(`extend`)과 hook으로 푼다.

## 3. 코딩 규칙

`docs/RATTLE_SUBSET.md`가 기준이고 `docs/RATTLE_TOOLCHAIN.md` 5절의 표기 제한도 지킨다. 특히:

- `.rs`만 쓴다(`ledger_core/src/lib.rt` 제외). 외부 crate, unsafe, HashMap, async, `impl Trait` 인자·반환, `Arc<dyn T>`의 메서드 호출, 인라인 `mod`의 derive를 쓰지 않는다.
- 실행 경로에서 panic 가능한 연산을 쓰지 않는다. workspace clippy 설정이 `-D warnings`로 통과해야 한다. `#[allow]`로 피하지 않는다.
- 재귀에는 깊이 제한을 둔다. 출력 순서는 항상 결정적이어야 한다.
- 단위 테스트는 `crates/X/tests/*.rs`에 둔다. `src/`에는 `#[cfg(test)]`를 넣지 않는다.
- 주석은 코드로 알 수 없는 이유만 짧게 쓴다. 화면 문구는 한국어 합쇼체 또는 명사형, 식별자는 영어.

## 4. 공통 타입 (mbase)

```rust
pub enum Error { Invalid(String), Access(String), NotFound(String), Conflict(String), Overflow, Storage(String), Bug(String) }
pub type Res<T> = Result<T, Error>;
```

`Invalid`의 문구는 사용자에게 그대로 보인다. `Storage`와 `Bug`는 사용자에게 일반 문구로 보이고 서버 로그에만 자세히 남는다.

`Dec`: 소수 6자리 고정 십진수, 내부 `i128`(1 = 1_000_000). 금액, 수량, 단가, 세율, 비율에 모두 쓴다. f64는 어디에도 쓰지 않는다.

- 연산은 모두 `Res<Dec>`: `add sub mul div neg abs`. `mul`, `div`는 마지막에 half-away-from-zero로 6자리 반올림.
- `round_step(step, mode)`와 `round_digits(n)`. mode: HalfUp(0에서 먼 쪽), HalfEven, HalfDown, Up, Down.
- `parse("1234.50")`, `Display`는 불필요한 0 없이, `fixed(n)`은 자릿수 고정.
- 저장 가능한 크기는 절댓값 10^15 미만. 벗어나면 `Overflow`.

날짜: `Date(i32)` 1970-01-01부터의 일수, `DateTime(i64)` UTC 초. 표시는 회사 시간대(고정 오프셋, 기본 +09:00).

JSON: `enum Json { Null, Bool, Int(i64), Num(String), Str, Arr, Obj(Vec<(String, Json)>) }`. 객체 순서를 보존한다. 깊이 64, 크기 제한. 소수는 JSON 문자열로 주고받는다.

## 5. kernel

### 저장과 트랜잭션

- 전체 데이터는 메모리에 있고 WAL과 snapshot으로 보존한다. `Mutex<Db>` 하나로 모든 트랜잭션을 줄 세운다.
- 저장소(`mkernel/src/store`)는 작게 담는다. 한 레코드의 값은 한 줄로 이어 적고, 인덱스는 값 대신 32비트 해시나 번호를 담는다. 그래서 표 하나의 id는 4,294,967,294까지, 레코드 하나의 저장 필드는 65,535개까지다.
- `Tx<'a>`는 `&'a mut Db`와 호출자 문맥(`uid`, `su`, `company`, `now`)을 갖는다. 변경은 표에 바로 쓰고 되돌림 기록(undo)을 남긴다. `savepoint`/`rollback_to`로 부분 취소하며, 대기 중인 재계산도 함께 되돌린다.
- `commit`: 대기 재계산을 모두 끝냄 → 제약 검사 → WAL 한 레코드(길이+체크섬) 기록 → `sync_data` → 확정. 실패하면 전부 되돌리고 오류를 돌려준다. `commit` 없이 버려지면 되돌린다(명시적 `rollback`을 부르는 `Db::run(ctx, f)`가 유일한 진입점).
- WAL이 16 MiB와 앞 snapshot의 크기를 모두 넘으면 새 snapshot을 만든다. **일은 멈추지 않는다**: 그때부터의 거래는 `wal.next`에 적고, 다른 스레드가 그 순간의 자료를 `snapshot.new`에 써서 `snapshot`으로 바꾼 뒤 `wal.next`가 `wal`이 된다(파일마다 sync → rename → 폴더 sync). 어느 순간에 꺼져도 `snapshot`, `wal`, `wal.next`를 차례로 읽으면 거래마다 한 번씩이다.
- 시작할 때 불완전한 마지막 레코드는 잘라내고, 중간 손상은 시작을 거부한다. 데이터 폴더는 잠금 파일로 한 프로세스만 쓴다.
- 잰 값(전표 줄 696,000개, Apple M3 Pro): 메모리 0.80 GB, 시작할 때 최대 1.5 GB, 시작 2.5~3.0초, 보고서 0.25~0.85초, snapshot을 시작할 때 거래가 기다리는 시간 최대 48 ms.

### 모델 등록

분석 문서 `orm.md`의 ModelDef/FieldDef를 따른다. 선언 모양:

```rust
pub fn register(b: &mut Builder) -> Res<()> {
    b.model("sale.order", "판매 주문")
        .field("name", text("번호").readonly().no_copy())
        .field("partner_id", many2one("고객", "res.partner").required())
        .field("line_ids", one2many("품목", "sale.order.line", "order_id").copy())
        .field("amount_total", money("합계", "currency_id").compute(compute_amounts, &["line_ids.subtotal", "line_ids.tax_ids"]).stored())
        .order("date_order desc, id desc")
        .constraint(&["line_ids"], check_lines)
        .action(Action::new("confirm", "주문 확정", confirm).visible_when(is_draft).groups(&["sale.user"]))
        .done()?;
    b.extend("stock.move").field("sale_line_id", many2one("판매 품목", "sale.order.line").on_delete_set_null()).done()
}
```

- 계산 함수는 `fn(&mut Tx, &[i64]) -> Res<()>`이고 결과를 `tx.assign(model, id, field, value)`로 쓴다. 쓰지 않으면 현재 값을 유지한다.
- 행동 함수는 `fn(&mut Tx, &[i64], &Vals) -> Res<Outcome>`. `Outcome`: `Done`, `Open { model, id }`, `OpenList { model, domain, title }`, `Dialog { name, args }`, `Notice(String)`.
- 시작할 때 전체를 검사한다: 없는 모델·필드·경로, 순환 의존(선언된 recursive 제외), inverse 불일치, 이름 중복. 오류는 모두 모아 보여주고 시작을 거부한다.

### 지켜야 할 의미

1. 재계산: 의존 경로의 각 단계가 유발 지점이다. 관계 필드가 바뀌면 바뀌기 전과 후의 대상 모두를 표시한다. 읽기·검색·정렬·commit 전에 해당 필드의 대기 계산을 끝낸다.
2. 권한: `ir.access` 한 모델. 허용 = superuser 또는 (내 그룹 허가의 OR) 그리고 (모든 제한의 AND). 허가가 없으면 거부. 생성은 만든 뒤 검사, 수정은 수정 전과 후를 모두 검사(Odoo보다 엄격).
3. 도메인: 하나의 AST를 검색·권한·필드 제한에 같이 쓴다. x2many 조건은 AND로 합치지 않는다. 외부 입력에서 온 도메인은 받지 않는다. 화면은 서버가 정한 조건 id만 보낸다.
4. 회사 일관성: `check_company` 필드가 가리키는 레코드의 회사는 비어 있거나 같아야 한다.
5. 삭제: restrict / set null / cascade를 kernel이 처리하고 cascade에도 guard와 재계산을 적용한다.
6. 번호: 같은 트랜잭션 안에서 발급하므로 빈 번호가 생기지 않는다.
7. 이력: `tracked()` 필드는 commit 직전에 처음 값과 마지막 값을 비교해 `mail.log`에 남긴다.
8. 이름: 읽을 수 없는 레코드도 그것을 가리키는 문서에서는 이름이 보인다. 그것도 감출 모델은 `private_names()`이고 "비공개"로 나온다.
9. 초안(draft): 저장 전 입력으로 기본값, 계산, onchange를 돌려 차이만 돌려준다. 저장소에 흔적을 남기지 않는다.

## 6. A2UI 서버 (mui)

규격은 `docs/A2UI_NOTES.md`에, 우리 component의 모양은 `docs/CATALOG.md`에 있다.

- `POST /a2ui`: 요청 `{messages:[...], metadata:{...}}`, 응답 `{messages:[...]}`. 빈 `messages`는 앱 시작이다. `Content-Type: application/json`과 `X-Madang: 1` 헤더를 요구한다(CSRF 방어). 로그인 화면도 A2UI surface다.
- surface: `shell`, `main`, `dialog`. 화면 전환은 `deleteSurface` + `createSurface`.
- 행동 이름은 고정 목록이다: `nav.open`, `list.query`, `list.open`, `list.view`, `form.edit`, `form.change`, `form.save`, `form.discard`, `form.new`, `record.action`, `board.move`, `dialog.submit`, `dialog.close`, `command.run`, `log.post`, `auth.login`, `auth.logout`. `context`에는 식별자만 넣는다. 서버가 권한, 상태, 필드 편집 가능 여부를 다시 검사한다. 한 요청에 `dialog.submit`은 하나만 받는다(둘이면 400).
- 숨김·읽기 전용·필수 판정은 서버가 계산해 결과만 보낸다. 사용자 입력 텍스트는 데이터 모델에만 넣는다.
- 저장은 읽은 시점의 `write_seq`를 함께 보내고, 그 사이 바뀌었으면 `Conflict`로 거부한다. 행동은 한 번만 실행되도록 요청 번호(`rid`)로 중복을 거른다.
- 금액·수량은 십진 문자열로 보내고 표시용 문자열은 서버가 만든다.

### 화면 기술자

앱은 A2UI JSON을 직접 만들지 않고 기술자를 등록한다.

- `ListView`: 열, 조건 칩(facet), 기본 정렬, 묶기 기준, 합계 열, 표/보드/차트 전환
- `FormView`: 제목 식, 상태 필드, 구역(필드 묶음), 품목 표, 합계, 문서 흐름, 이력
- `BoardView`: 묶음 필드, 카드 필드, 이동 규칙
- `DialogView`: 입력 필드와 실행할 행동
- `ReportView`: 조건, 계산하는 함수, 줄에서 근거로 가는 길
- `Queue`와 `Stat`: 홈의 할 일 묶음(조건, 건수, 바로 실행할 행동)과 지표

쓰는 방법은 `madang/crates/mui/GUIDE.md`에 있다.

## 7. 화면 구성

앱 아이콘 격자와 상단 메뉴를 쓰지 않는다. 일이 흘러가는 순서가 곧 메뉴다.

1. **왼쪽 레일 = 업무 흐름**: 오늘 / 기회 / 판매 / 구매 / 창고 / 장부 / 기준 정보. 각 단계에 처리할 건수가 붙는다.
2. **오늘(홈)**: 모듈별 메뉴가 아니라 "지금 할 일" 묶음. 확정할 견적, 출고할 건, 받을 물건, 청구할 주문, 지난 미수금. 항목마다 다음 행동을 바로 실행한다.
3. **명령줄**: 상단 하나의 입력창에서 레코드 검색, 화면 이동, 새 문서 만들기를 모두 한다.
4. **문서 화면**: 머리말(번호·상대·금액·다음 행동 하나를 강조) → 상태 선 → **문서 흐름**(기회 → 견적 → 출고 → 청구 → 수금을 카드로 잇고 각 상태와 금액 표시) → 본문과 품목 → 오른쪽에 이력.
5. **목록 화면**: 조건 칩, 표/보드/차트 전환, 선택 시 하단에 일괄 행동.

### catalog

기본 18종에 우리 component를 더한 catalog 하나를 쓴다. id는 `urn:madang:catalog:1`.

우리 것은 이렇다: `AppShell`(레일, 명령줄, 사용자), `LoginCard`, `PageHeader`, `StageTrack`, `RelatedLine`(딸린 문서의 건수), `FlowStrip`, `FilterBar`, `PeriodBar`(보고서의 기간), `DataTable`, `Board`, `Section`(반응형 필드 격자), `Split`(본문과 이력), `Field`(읽기 값), `InputField`, `RecordPicker`, `LineItems`, `Totals`, `Chart`, `WorkQueue`, `StatTile`, `Timeline`, `Badge`, `Notice`, `ActionBar`, `ActionButton`, `Dialog`.

JSON Schema는 `web/src/catalog.json`이고 `web/tools/`의 정의에서 만든다(`npm run gen`). 서버는 여기에 없는 component를 내보내지 않는다. 시험이 저장한 화면을 `crates/mui/tests/validate.mjs`가 공식 schema와 이 catalog로 검증하고, 종단 시험은 렌더러의 엄격한 검사를 켜고 돈다.

## 8. 보안

- 기본 bind는 127.0.0.1. 비밀번호는 PBKDF2-HMAC-SHA256(RFC 시험 벡터로 확인), 세션 토큰은 `/dev/urandom` 32바이트, 저장은 해시로. 쿠키는 HttpOnly, SameSite=Strict. 로그인 실패는 계정과 주소별로 지연시킨다.
- 창구가 둘이다: 업무(8900)와 관리(8901). 자료와 규칙과 로그인 지연은 하나이고 세션과 쿠키는 따로다. `Ctx`가 창구를 알고, kernel이 업무에서는 `base.system`을 빼고 관리에서는 `base.system`과 `base.user`만 남긴다. 화면 묶음도 따로여서, 관리 화면의 주소는 업무 창구에 없는 화면이다. 다른 프로그램은 관리 창구의 `/api/`를 토큰으로 부른다. 토큰은 무작위 32바이트이고 해시만 두며, 틀리면 로그인처럼 늦춘다. [관리 창구](ADMIN.md)
- 비밀번호는 8자 이상이고 PBKDF2를 600,000번 돌린다. 원가처럼 감출 필드는 `groups`로 막고, 사용자는 막힌 필드로 정렬하거나 조건을 걸 수도 없다. 프로그램이 스스로 정한 조건은 예외다.
- 응답 헤더: CSP `default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`. 렌더러 때문에 완화가 필요하면 이유를 문서에 남긴다.
- **완화 하나:** 관리 창구의 `connect-src`에만 `https://raw.githubusercontent.com`이 더 있다. 서버에 HTTPS가 없어 [모듈 스토어](PACKAGES.md#7-스토어)의 목록과 파일을 관리자의 브라우저가 받기 때문이다. 읽기만 되는 주소이고, 스크립트와 그림은 거기서 받지 않는다. 쿠키와 `Referer`를 보내지 않는다. 받은 글은 마당이 모두 검사한다. 업무 창구는 그대로다.
- 첫 실행 때 관리자 비밀번호는 `MADANG_ADMIN_PASSWORD`로 받거나 무작위로 만들어 데이터 폴더의 권한 0600 파일에 쓴다. 기본 비밀번호를 두지 않는다.

## 9. 검증

| 무엇 | 어떻게 |
|---|---|
| 업무 규칙 | cargo test. 분석 문서의 invariant마다 시험 하나 이상 |
| PostgreSQL 저장소 | `tools/postgres-tests.sh`: 커널과 업무의 시험을 PostgreSQL에서 한 번 더, 연결 끊기와 서버 죽이기, 자료 옮기기와 모듈 되돌리기, 실제로 켠 프로그램의 백업과 끊김 |
| 부분집합 준수 | clippy + `tools/subset_lint.py` |
| Rattle 이름·타입 | `tools/rattle-check.sh` (reference front end) |
| Rattle 실제 컴파일 | x86-64 Linux 서버에서 모든 crate의 시험과 실행 파일을 증명 없이 컴파일하고, 그 실행 파일로 같은 종단 시험 (`tools/rattle-remote.sh`) |
| 증명 | `ledger_core`의 함수 다섯 개만. 표준 라이브러리의 계약을 믿고, 라이브러리와 나머지 crate는 증명하지 않는다 |
| A2UI 메시지 | 공식 JSON Schema + 우리 catalog로 Ajv 검증 |
| 화면 | headless Chrome으로 업무 흐름 열 가지를 처음부터 끝까지 실행(`web/test/e2e-flow.mjs`) |

문서와 보고에서 구분해 쓴다: "rustc 시험 통과", "Rattle 프런트엔드 통과", "Rattle 컴파일됨", "증명됨"은 서로 다른 말이다.
