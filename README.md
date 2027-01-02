# 마당

견적에서 수금까지, 발주에서 지급까지 한 회사의 일을 잇는 ERP다. 서버는 Rattle 언어로, 화면은 A2UI v1.0으로 만들었다. 판매, 구매, 재고, 회계가 한 프로그램에 있고, 데이터베이스나 다른 서비스를 따로 깔지 않는다.

## 1분 만에 써 보기

Rust만 있으면 된다(1.90 이상, 1.100.1에서 확인). 처음 한 번은 빌드에 1분쯤 걸린다.

```
cd madang
cargo run --release -p madang -- --data ~/madang-demo --demo
```

`ready at http://127.0.0.1:8900/`이 나오면 그 주소를 연다. 일은 여기서 하고, 회사와 사용자와 권한은 **관리 창구** http://127.0.0.1:8901/ 에서 정한다. 지어낸 사무용품 회사의 두 달이 들어 있다. 비밀번호는 모두 같고, 다음 파일에 있다.

```
cat ~/madang-demo/admin-password
```

| 로그인 | 하는 일 |
|---|---|
| `director` | 대표. 승인하고 모두의 일과 장부를 본다 |
| `sales` | 영업. 자기 기회, 견적, 주문 |
| `purchase` | 구매. 발주와 공급처 청구서 |
| `stock` | 창고. 입고와 출고, 실사 |
| `account` | 회계. 전기, 수금과 지급, 보고서 |
| `project` | 수주 프로젝트. 작업 나누기, 일정과 진척, 작업마다의 원가와 예상 손익 |
| `admin` | 8901에서 회사, 사용자, 권한, 사원 동기화. 8900에서는 업무만 |

`sales`로 견적을 확정하고, `stock`으로 출고하고, `account`로 전기하면 한 바퀴가 돈다. `manager`와 `sales2`도 있다.

## 우리 회사로 시작하기

자료 폴더를 새로 정하고 `--demo`를 뺀다. 회사 하나와 `admin`만 있는 빈 장부가 생긴다.

```
cargo run --release -p madang -- --data ~/madang-data
```

회사, 사용자, 상품, 지금 있는 재고와 잔액, 첫 판매와 첫 매입의 순서는 [빈 회사로 시작하기](docs/FIRST_DAY.md)에 있다. 로그인한 뒤에는 `admin-password`를 지운다.

## 멈추기와 자료

- **멈추기**: 띄운 터미널에서 Ctrl+C. 저장했다고 화면에 나온 것은 남는다. 같은 명령으로 다시 시작한다.
- **자료**: `--data`에 적은 폴더가 전부다.
- **백업**: 멈추고 폴더를 통째로 복사한다. 되돌릴 때도 멈추고 폴더를 통째로 바꾼다. 저절로 되는 백업은 없다.
- 이 컴퓨터의 브라우저에서만 열린다. 다른 컴퓨터에서 쓰는 방법과 그 위험은 [프로그램 설명서](madang/crates/madang/README.md)에 있다. **HTTPS가 없다.**

## 들어 있는 것과 없는 것

| 있다 | 없다 |
|---|---|
| 기회(CRM), 견적과 주문, 메일로 견적 보내기(연결 프로그램이 따로 돈다), 가격표, 선급금 | 급여와 근태, 제조, POS, 프로젝트, 웹사이트와 일반 소비자 쇼핑몰 |
| 견적 요청, 발주와 승인, 보충 제안 | 전자세금계산서, 부가세 신고서, 은행 연결 |
| 입고와 출고, 로트와 일련번호, 실사, 반품, 이동평균 원가 | 메일에 파일 붙이기, PDF 만들기(브라우저의 인쇄를 쓴다), 첨부 파일 |
| 송장, 수금과 지급, 외화, 부가세 집계, 재무제표 | 엑셀 가져오기와 내보내기 |
| 사원과 부서, 입사와 퇴사 처리, AD/LDAP에서 사원과 권한 받기(Samba AD로 시험했고, Microsoft AD에는 아직 붙여 보지 않았다), 역할별 권한, 여러 회사, 바뀐 이력 | 회사 계정으로 로그인(SSO), 한국어가 아닌 화면, 멈추지 않고 모듈 더하기 |

자료는 모두 메모리에 올려 두고 쓴다. 전표 줄 약 70만 개로 재어 보니 메모리는 0.8 GB, 시작은 3초였다.

## Rattle, A2UI, Odoo와의 관계

- **Rattle**: 증명을 쓸 수 있는, Rust와 비슷한 언어다. 서버의 소스는 Rattle과 Rust 컴파일러가 모두 받아들이는 표기로만 썼다. Rattle 컴파일러는 x86-64 Linux에서만 돌아서, 이 Mac에서는 Rust로 빌드한다. 외부 Rust 패키지는 없다.
- **A2UI**: 서버가 화면을 메시지로 보내는 공개 규격이다. 브라우저는 공식 렌더러에 우리 부품 28개를 더해 그린다.
- **Odoo**: Odoo 20.0이 하는 일을 읽고 정리해([docs/analysis](docs/analysis)) 업무 규칙의 근거로 삼았다. 소스, 화면, 글, 계정과목표는 옮기지 않고 새로 만들었다. Odoo의 모듈이나 자료를 넣어 쓸 수는 없다. 분석에 쓴 Odoo 원본은 이 저장소에 없고 실행에도 필요 없다.

## Rattle로 확인한 것

| 무엇 | 결과 |
|---|---|
| 컴파일 | 서버의 crate와 실행 파일을 진짜 Rattle 컴파일러로 만들었다. **이 빌드는 증명을 검사하지 않는다** |
| 시험 | Rattle로 컴파일한 시험 1,951개가 모두 통과했다. 일부러 죽여 보는 시험처럼 Rattle로 돌릴 수 없는 몇 개는 빠진다 |
| 화면 | Rattle로 만든 프로그램에서 기본 화면 시험과 업무 흐름 여덟 가지(판매, 구매, 반품과 환불, 선급금, 외화, 입사와 퇴사, 사원 동기화, LDAP 서버에서 로그인까지)가 끝까지 됐다 |
| **증명** | `ledger_core`의 함수 **다섯 개뿐이다**: 다음 번호(`next_number`), 차변과 대변이 같은가(`is_balanced`), 반올림(`split_half_up`), 남김없는 배분(`allocate`), 허용된 상태 변화(`can_move`) |

증명의 뜻은 이렇다: 표준 라이브러리의 계약이 맞다면, 이 다섯 함수는 어떤 입력에서도 답을 내고 끝나며 `src/lib.rt`에 적은 조건을 지킨다. 이 함수를 쓰는 나머지 프로그램과 표준 라이브러리는 증명하지 않았다. 나머지는 시험으로 확인한 것이다.

시험은 2027년 1월 3일의 소스로, 실행 파일 `madang`의 컴파일은 12월 27일, 고객 사이트 `madang_shop`의 컴파일은 1월 3일의 소스로 확인했다. Rattle로 만든 프로그램의 화면은 12월 26일 11시 44분의 소스로 확인했다. 그 뒤의 소스로는 모듈 화면만 Rattle로 만든 프로그램에서 확인했다. 소스를 고치면 다시 돌려야 한다. 돌리는 방법은 [도구 설명서](madang/tools/README.md)에 있다.

## 검사 돌리기

`madang/`에서 실행한다. 둘째 줄에는 python3와 Rattle 검사 도구가 있어야 한다. 없으면 `tools/rattle-check/setup.sh`가 `.work/`에 만든다. 셋째 줄부터는 Node 22 이상과 Chrome이 있어야 한다.

```
cargo test --workspace                         # 업무 규칙과 화면
tools/check-all.sh                             # 위의 시험, clippy, Rattle 표기와 타입
tools/postgres-tests.sh                        # 같은 시험을 PostgreSQL에서. docker로 시험용 서버를 띄우고 지운다
(cd web && npm ci && npm test)                 # 브라우저 쪽
cargo build --release -p madang && node web/test/e2e-flow.mjs   # 문의에서 수금, 부족에서 지급까지
(cd ../connectors/mail && python3 -m unittest)  # 메일 연결 프로그램. 가짜 메일 서버로
(cd ../connectors/portal && node --test connector.test.mjs connector.socket.mjs)  # 고객 창구 연결 프로그램
(cd ../connectors/evidence && node --test evidence.test.mjs)  # 거래 증거의 프로그램과 확인 도구
(cd ../connectors/chat && python3.11 -m unittest)  # 채팅 연결 프로그램
(cd ../connectors/ai && python3.11 -m unittest)    # AI 연결 프로그램
(cd ../connectors/ldap && python3 -m unittest)  # AD/LDAP 연결 프로그램. slapd가 있으면 진짜 서버로
```

## 어디에 무엇이 있나

| 문서 | 내용 |
|---|---|
| [docs/FIRST_DAY.md](docs/FIRST_DAY.md) | 빈 회사로 시작하기 |
| [madang/crates/madang/README.md](madang/crates/madang/README.md) | 옵션, 접속, 자료 폴더, 시작하지 못할 때 |
| [docs/EMPLOYEES.md](docs/EMPLOYEES.md) | 사원 모듈과 AD/LDAP 동기화 설계 |
| [connectors/ldap/README.md](connectors/ldap/README.md) | AD/LDAP의 사원을 마당에 보내는 프로그램 |
| [docs/ADMIN.md](docs/ADMIN.md) | 관리 창구: 다른 포트, 로그인, 권한, 화면, 다른 프로그램이 부르는 관리 API |
| [docs/PLATFORM.md](docs/PLATFORM.md) | 확장 전략: 무엇을 어디서 더하고, 무엇을 하지 않으며, 어떤 차례로 확인하는가 |
| [docs/PACKAGES.md](docs/PACKAGES.md) | 파일 모듈 설계: 다시 빌드하지 않고 모듈을 넣는 실험, 모듈 관리, GitHub 저장소를 쓰는 스토어. 관리 창구에서 스토어나 파일로 넣고, 중지하고, 지울 수 있다 |
| [docs/BUNDLES.md](docs/BUNDLES.md) | 모듈을 폴더로 만들고 묶음 하나로 나눠 주기. 관리 화면에서 올린다 |
| [docs/UPDATES.md](docs/UPDATES.md) | 쓰는 중인 모듈을 자료를 둔 채 새 버전으로 바꾸고 되돌리는 규칙. 관리 화면에서 바꿀 수 있고, 바꾼 뒤에 돌아가는 화면은 아직 없다 |
| [docs/MODULE_LANGUAGE.md](docs/MODULE_LANGUAGE.md) | 모듈 파일 쓰기: 선언, 규칙, A2UI 자기소개. 이 언어로 제조와 프로젝트를 만들었다 |
| [extensions/README.md](extensions/README.md) | 마당을 고치지 않고 밖에서 모듈을 만들어 붙이기. 작은 예제가 있다 |
| [docs/CONNECTIONS.md](docs/CONNECTIONS.md) | 문서의 대화와 메일, 채팅, AI, API로 바깥과 잇는 설계. 대화의 모델, 수신함과 발신함, 연결용 API, 모듈 파일로 받고 보내기, 대화 화면, 할 일, 알림, 메일, 채팅 알림, AI 초안까지 만들었다. **메일, 채팅, AI는 모두 가짜 서버로만 시험했다** |
| [docs/CONNECTORS.md](docs/CONNECTORS.md) | 연결 프로그램 쓰기: 바깥의 시스템을 마당에 잇는 프로그램을 만드는 사람이 읽는 API의 약속 |
| [connectors/mail/README.md](connectors/mail/README.md) | 메일함 하나를 마당에 잇는 프로그램: 메일을 문의로, 견적을 메일로, 답장을 견적의 대화로 |
| [connectors/portal/README.md](connectors/portal/README.md) | 지어낸 고객 창구를 마당에 잇는 예: 수리 접수를 받고 답을 올린다. Node.js이고, 공개 문서만 보고 만들었다 |
| [connectors/chat/README.md](connectors/chat/README.md), [connectors/ai/README.md](connectors/ai/README.md) | 새 소식을 Slack의 1:1 대화로 알리는 프로그램과, 부탁받은 초안을 Claude에 물어 오는 프로그램. 둘 다 Python 3.11 이상 |
| [docs/PROJECTS.md](docs/PROJECTS.md) | 수주한 프로젝트가 예산, 발주, 기성, 손익을 이끄는 설계. 예산 통제, 기성 청구, 진척과 일정, 예상 손익까지 만들었다 |
| [docs/SEGMENTS.md](docs/SEGMENTS.md) | 장부의 줄에 부문을 더해 사업부마다의 손익을 보는 설계. 부문을 저절로 적고, 부문별 손익계산서로 보고, 빠진 줄을 찾거나 막고, 책임자에게 자기 부문만 보인다. 공통비 나누기와 부문의 예산은 아직 없다 |
| [docs/COMMERCE.md](docs/COMMERCE.md) | 고객사가 직접 들어와 주문하는 B2B 커머스의 설계. 별도 포트의 고객 사이트, 대외 API, 바뀌지 않았음을 보이는 거래 증거와 이더리움 등록. 고객 사이트에서 주문하고 출고와 청구를 보는 것, 거래 증거, 고객사 안의 승인과 견적 요청, 여신 한도까지 만들었다. **인터넷에는 아직 열지 않는다** |
| [madang/crates/mshop/API.md](madang/crates/mshop/API.md) | 고객 사이트를 켜고 회사의 모양으로 바꾸기 |
| [connectors/evidence/README.md](connectors/evidence/README.md) | 받은 거래 증거를 마당 없이 확인하는 도구와, 증거의 해시를 마당 밖에 적고 서명하는 프로그램. Node.js |
| [docs/POSTGRES.md](docs/POSTGRES.md) | PostgreSQL을 주 저장소로 쓰는 설계. 왜 이렇게 만들었고 무엇을 확인했는지 |
| [docs/POSTGRES_OPERATION.md](docs/POSTGRES_OPERATION.md) | 장부를 PostgreSQL에 두고 운영하는 안내서: 시작, 옮기기, 백업, 이어받기, SQL로 읽기 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/MODULES.md](docs/MODULES.md) | 설계와 업무 모듈의 약속 |
| [madang/crates/mkernel/GUIDE.md](madang/crates/mkernel/GUIDE.md), [madang/crates/mui/GUIDE.md](madang/crates/mui/GUIDE.md) | 새 모듈 만들기 |
| [docs/CATALOG.md](docs/CATALOG.md), [madang/web/README.md](madang/web/README.md) | 화면 부품과 브라우저 쪽 |
| [docs/RATTLE_SUBSET.md](docs/RATTLE_SUBSET.md), [docs/RATTLE_TOOLCHAIN.md](docs/RATTLE_TOOLCHAIN.md), [madang/tools/README.md](madang/tools/README.md) | Rattle 표기, 컴파일, 증명 |

## 라이선스

[MIT](LICENSE). 누구나 쓰고, 고치고, 나누고, 팔 수 있다. 저작권 표시와 허가문만 남기면 된다. A2UI와 Rattle에서 온 일부 파일과 `app.js`, `app.css`에 묶인 패키지는 원래의 조건을 따른다: [목록](licenses/README.md).
