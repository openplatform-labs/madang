# Madang web client

마당의 브라우저 쪽이다. 공식 A2UI v1.0 렌더러(`@a2ui/web_core`, `@a2ui/lit`)에 우리 catalog와 custom element를 붙이고, `POST /a2ui`로 서버와 주고받는다. 실행할 때 필요한 것은 `../assets`의 파일 네 개(`index.html`, `admin.html`, `app.js`, `app.css`)뿐이다. `admin.html`은 `index.html`에서 만드는 관리 창구의 첫 페이지다. 제목과 색만 다르고 나머지는 같다.

## 빌드와 시험

Node 26에서 만들고 시험했다(22 이상이면 된다). 패키지 버전은 `package.json`에 정확히 고정했고 `package-lock.json`이 하위 패키지까지 고정한다.

```
npm ci              # 처음 한 번. node_modules가 다른 폴더로 가는 링크이면 먼저 링크를 지운다. 그러지 않으면 그 폴더가 비워진다
npm run gen         # catalog 정의를 고쳤을 때: src/catalog.json과 docs/CATALOG.md를 다시 만든다
npm run build       # ../assets에 index.html, admin.html, app.js, app.css, THIRD_PARTY_NOTICES.txt를 만든다
npm test            # 단위 시험, schema 검증, headless Chrome 시험. assets를 쓰므로 먼저 build
npm run shots       # test/out에 화면 그림. 요소가 화면 밖으로 나가면 실패한다
npm run serve       # 진짜 서버 없이 써 보기: http://127.0.0.1:8930, 계정 admin / madang
npm run check -- 응답.json   # 서버가 만든 메시지를 검증한다
```

진짜 서버와 함께 돌리는 시험은 `madang/` 폴더에서 한다. 임시 폴더에 새 자료를 만들고, 사람이 하는 대로 누르고 적으며, 그림은
`web/test/out/`에 남긴다.

```
cargo build --release -p madang
node web/test/e2e-base.mjs target/release/madang                  # app_base의 모든 화면. 그림은 real/
node web/test/e2e-flow.mjs target/release/madang                  # 회사의 하루. 그림은 flow/
node web/test/e2e-flow.mjs target/release/madang assets sell buy  # 그 가운데 몇 가지만
cargo build --release -p madang --example trade
node web/test/e2e-trade.mjs target/release/examples/trade         # 업무 문서가 하는 일. 그림은 trade/
```

`e2e-flow.mjs`는 `test/flow/`의 시험을 둘씩 함께 돌린다. 저마다 서버와 자료가 따로 있고 1분이 안 걸린다. 사람마다 브라우저가
하나씩이고 자기 역할의 권한만 있다. 끝마다 시산표의 차변과 대변, 재고 계정과 재고 금액, 미수금과 미지급금 계정과 연령표, 부가세
계정과 집계가 맞는지 화면에서 본다.

| 시험 | 하는 일 |
|---|---|
| `sell` | 문의, 기회, 견적, 주문, 부분 출고와 나머지, 송장, 나누어 수금 |
| `buy` | 모자란 상품, 발주, 승인, 입고, 단가가 다른 청구서, 지급 |
| `back` | 반품과 환불 |
| `deposit` | 선급금 30%와 마지막 송장 |
| `dollar` | 달러 송장과 환차 |

새 업무 모듈의 시험은 `e2e-trade.mjs`나 `test/flow/`를 본떠 `test/real/office.mjs`(서버와 사람), `test/real/hands.mjs`(누르기, 적기, 줄
더하기, 읽기, 그림), `test/flow/team.mjs`(데모 회사의 사람들과 할 일, 장부 맞추기)로 만든다.

Chrome 시험은 설치된 Chrome을 임시 프로필로 띄우고 끝나면 지운다. 다른 위치의 Chrome은 환경 변수 `CHROME`으로 알려 준다. 부품 하나만 보려면 `npm run serve` 뒤 `/#/gallery/DataTable`처럼 연다. 이름은 `test/fixtures/examples.mjs`와 `variants.mjs`에 있다.

## 폴더

| 경로 | 내용 |
|---|---|
| `src/catalog.json` | catalog 원본(생성 파일). 고칠 곳은 `tools/catalog-defs.mjs`, `tools/catalog-shapes.mjs` |
| `src/host/` | 전송과 재시도, surface 연결, 주소와 방문 기록, 초점, 저장하지 않은 변경, 화면 밝기 |
| `src/elements/` | component마다 custom element 하나 |
| `src/kit/` | 여러 element가 함께 쓰는 것: 기본 class, 아이콘, 팝업, 레코드 입력, 끌기, 십진수 표시, 차트 좌표 |
| `src/styles/` | `tokens.css`의 색과 크기를 나머지가 쓴다. 밝은 화면과 어두운 화면은 `light-dark()`로 함께 정한다 |
| `test/mock/` | 진짜 서버와 같은 header를 검사하고 같은 CSP를 보내는 모의 서버 |
| `test/browser/` | 업무 흐름, 키보드, 접근성 시험 |
| `test/real/`, `test/flow/`, `test/e2e-*.mjs` | 진짜 서버와 함께 하는 시험 |

## 지키는 것

- **CSP** `script-src 'self'; style-src 'self'`를 완화하지 않는다. 템플릿에 `style="..."`을 쓰지 않는다. 위치 계산은 `element.style`로 한다(CSSOM은 허용된다).
- **알림은 위쪽 막대 안에 뜬다.** 문서의 합계나 버튼을 가리지 않는다. 잘된 일의 짧은 알림만 6초 뒤에 저절로 사라진다. 막대가 높아질 만큼 긴 글과 잘못을 알리는 글은 닫거나 다음 화면이 올 때까지 남는다. 새 화면과 함께 온 알림은 그 화면에 남고, 그 전의 알림은 사라진다. 같은 문서를 다시 그릴 때도 같다.
- **서버가 정한 값만 보인다.** 화면은 금액을 계산하지 않는다. 편집 중인 숫자에 자릿수 구분을 넣고, 차트의 픽셀 위치를 구할 때만 숫자로 바꾼다. 축 눈금의 "만", "억" 표기도 화면이 만든다.
- **입력을 잃지 않는다.** 응답이 오면 보낼 때의 값, 지금 값, 서버 값을 행 `id`로 맞춰 합친다(`src/host/merge.js`). 연결이 끊기면 요청을 같은 `rid`로 붙들고 있다가 다시 보낸다.
- **금액은 통화의 자릿수를 모두 적는다**(품목 표의 `103.50`). 수량과 단가는 가진 자릿수만 적는다. 날짜는 줄을 바꾸지 않는다.
- **오늘 화면은 돌아왔을 때 새로 읽는다.** 다른 창에 있다가 돌아오면 그 사이에 남이 한 일이 보인다(`src/host/page.js`).
- **초점은 다음 일이 있는 곳에 있다.** 편집 화면과 대화상자는 첫 칸에서 시작하고, 대화상자가 닫히면 그것을 연 단추로, 거절되면
  적던 칸으로 돌아간다(`src/host/focus.js`, `src/elements/dialog.js`). Ctrl/⌘+S로 저장해도 적던 자리를 잃지 않는다.
- **돌아온 화면은 떠난 자리에서 시작한다**(`src/host/history.js`). 뒤로 가기도, 방금 온 화면으로 가는 링크도 같다. 보고서의 숫자에서
  전표로 갔다가 돌아오면 그 줄에 초점이 있고 조건도 그대로다.
- **표는 두 가지다**(`data-shape`, `src/elements/data-table.js`). 첫 열 말고는 모두 숫자인 `statement`는 휴대전화에서도 표로 남고, 이름은
  서 있고 숫자만 옆으로 민다. 나머지 `records`는 줄마다 작은 카드가 된다. 카드에는 어느 금액인지 이름이 붙고 마지막 금액은 오른쪽 끝에
  선다. 숫자는 모두 같은 너비의 글꼴(`--figures`)로 오른쪽을 맞추고, 음수는 빼기표와 색으로 함께 알린다.
- **인쇄는 문서만 찍는다**(`src/styles/print.css`). 레일, 버튼, 조건, 이력, 고르는 네모는 빠지고 회사 이름과 `letterhead`가 붙는다.
  `screenOnly`가 있는 부분은 우리만 보는 것이라 찍지 않는다. 표의 머리글은 쪽마다 되풀이된다.
- **레코드를 고르는 칸은 열둘까지 보이고**(`src/kit/record-input.js`), 더 있으면 그렇다고 알린다. 보이기 전에 누른 Enter는 후보가 하나이거나
  적은 글과 이름이 똑같은 것이 하나일 때만 고른다.
- **품목 표의 Enter는 빠진 것으로 간다.** 그 줄의 빈 수량, 다음 줄, 새 줄의 차례다. 줄을 더할 수 없는 대화상자에서는 마지막 줄 다음에
  강조된 단추로 가고, 한 번 더 눌러야 보낸다.
- **바코드 스캐너는 빠른 자판이다**(`src/kit/scan.js`). 표의 칸에서 찍은 코드는 값이 되지 않고 그 코드의 줄로 커서를 옮긴다. 커서가
  어디에도 없으면 명령줄이 받는다. 단추에 초점이 있어도 스캐너의 Enter는 그것을 누르지 않는다.
- **한글 입력 상태에서 찍은 코드도 알아본다**(`src/host/scans.js`). `PCK`가 `ㅔㅊㅏ`로 들어오면 `event.code`로 눌린 키를 되짚어 바꾼다. 표의 칸,
  레코드를 고르는 칸, 명령줄에서 한 키에서 다음 키까지 50ms 안에 이어지고 Enter로 끝난 네 글자 이상이며, 숫자나 `-`가 든 것만 코드로 본다.
  글자뿐인 코드(`ABCD`)와 더 느린 스캐너는 한글로 남으므로 그때는 한/영 키로 영문을 켜야 한다. 크롬에서 만든 입력으로만 시험했고, 실제 스캐너와
  Windows·macOS의 한글 입력기로는 아직 확인하지 못했다. `event.code`를 주지 않는 화면 자판과 일부 휴대기기에서는 바꾸지 않는다.
- 단축키는 글자가 아니라 자판의 자리로 알아본다(`src/kit/keys.js`). 한글 자판에서도 Ctrl/⌘+S가 저장한다.
- 반응 속성은 `static properties`와 constructor로 선언한다. class field로 선언하면 Lit의 accessor를 가린다.

## 새 component

1. `tools/catalog-defs.mjs`에 property, 자료 모양, 행동을 적고 `npm run gen`
2. `test/fixtures/examples.mjs`에 예시 하나. 없으면 시험이 실패한다
3. `src/elements/`에 class를 만들어 `index.js`에 등록
4. `npm run build && npm test && npm run shots`, 그리고 그림을 직접 본다

## 다른 사람의 소프트웨어

`app.js`에 묶이는 패키지의 이름, 버전, 사용 조건은 build가 `../assets/THIRD_PARTY_NOTICES.txt`에 모은다. `test/schema/`와 `tools/basic-catalog.json`은 A2UI v1.0 규격의 파일이다(Apache-2.0, a2ui.org). 아이콘, 글자표(wordmark), 색, 차트는 직접 만들었다. 글꼴은 내려받지 않고 시스템 글꼴을 쓴다.
