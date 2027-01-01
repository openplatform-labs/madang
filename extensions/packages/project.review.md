# 프로젝트 파일 모듈 인수 결과

고정 기준 1–8은 통과했다. 9는 연결된 문서의 이름이 읽기 권한 없이도 조회되어 실패했다. 디버그 시험 19개 중 18개가 통과했다. 실패한 시험은 그대로 남겼다. [고정 기준](../project/ACCEPTANCE.md) · [시험](../crates/project_file/tests/acceptance.rs)

**플랫폼 쪽의 판정(2026-12-27):** 아홉 가지 모두 통과. 다만 9번은 이 모듈의 화면까지만이고, 다른 모듈이 비공개 프로젝트에 연결하면 이름이 보인다. 얼린 실행 파일 두 개에서 [브라우저로](../test/project-file.mjs) 보았다. 아래의 9번은 만든 쪽의 판정을 그대로 둔 것이고, 갈린 까닭은 [PACKAGES.md](../../docs/PACKAGES.md#4단계의-결과)에 있다. 9번의 실패하는 시험은 요청이 풀릴 때까지 꺼 두었고, 읽을 수 있는 연결을 모두 따라가는 시험을 더했다.

**1.6.0(2027-01-01):** 플랫폼 쪽이 [관련 문서 줄](../../docs/PROJECTS.md#19-관련-문서-줄)을 더했다. 프로젝트와 작업, 수주 프로젝트와 그 작업의 머리 아래에 딸린 것의 건수가 보인다.

**1.5.0(2027-01-01):** 플랫폼 쪽이 [회사가 더하는 항목](../../docs/PROJECTS.md#18-5-4의-결과)을 더했다. 모듈에는 `extras` 한 줄이 늘었다.

**1.4.0(2027-01-01):** 플랫폼 쪽이 [자동화](../../docs/PROJECTS.md#17-5-3의-결과)를 더했다. 작업이 바뀌면 알리거나 할 일을 맡긴다. 담당자가 바뀐 것도 이제 이력에 남는다.

**1.3.0(2027-01-01):** 플랫폼 쪽이 시작일과 [네 가지 보기](../../docs/PROJECTS.md#16-5-2의-결과)를 더했다. 시작, 완료, 취소 버튼은 이제 담당자와 책임자에게만 보인다.

**1.2.0(2027-01-01):** 플랫폼 쪽이 [수주 프로젝트에 이었다](../../docs/PROJECTS.md#15-5-1의-결과). 네 모델에 `private_names`를 적어 9번의 남은 구멍이 닫혔고, 꺼 두었던 시험도 통과한다. 아래는 1.0.0을 만든 쪽의 글이고, 줄 번호도 그때의 것이다.

| 기준 | 결과 | 확인한 동작과 근거 |
|---|---|---|
| 1. 처음부터 끝까지 | 통과 | 가가 고객과 작업을 만들고 다를 찾아 지정했다. 다가 시작·완료했다. 남은 작업, 내 작업, 마감 지난 작업을 확인했다. [목록과 양식 `project/screens/project.mod:3`](project/screens/project.mod#L3) · [작업 추가와 지정 `project/rules/buttons.mod:1`](project/rules/buttons.mod#L1) · [시험](../crates/project_file/tests/acceptance.rs#L279) |
| 2. 시간의 합계 | 통과 | 첫 작업 1.75시간, 둘째 2시간, 프로젝트 3.75시간이다. 수정 후 첫 작업 2시간과 프로젝트 4시간, 삭제 후 프로젝트 2시간을 확인했다. 0과 음수의 저장은 이유를 표시하고 거절했다. [시간 기록 `project/models/time.mod:1`](project/models/time.mod#L1) · [시간 검사 `project/rules/checks.mod:50`](project/rules/checks.mod#L50) · [시험](../crates/project_file/tests/acceptance.rs#L353) |
| 3. 진행률 | 통과 | 세 건에서 33%, 67%, 100%를 확인했다. 하위 작업도 세며 12.5%는 13%가 된다. 100건을 한 건씩 추가하고 40건 완료 후 40%, 20건 취소 후 50%, 각 1.25시간 기록 후 125시간을 확인했다. [집계 `project/models/project.mod:31`](project/models/project.mod#L31) · [상태 반응 `project/rules/checks.mod:36`](project/rules/checks.mod#L36) · [100건 시험](../crates/project_file/tests/acceptance.rs#L450) |
| 4. 남은 것이 있는 완료 | 통과 | 두 선행 작업 중 하나라도 남거나 하위 작업이 남으면 완료를 막는다. 취소는 끝난 것으로 친다. 완료 후 연결하거나 다시 열어 관계를 깨는 경우도 거절한다. 두 경로에 같은 문구로 남은 일을 처리하는 방법과 이미 완료한 작업을 진행 중으로 바꾸는 방법을 안내한다. [작업과 선행 관계 검사 `project/rules/checks.mod:4`](project/rules/checks.mod#L4) · [시험](../crates/project_file/tests/acceptance.rs#L513) |
| 5. 서로 기다리기 | 통과 | 자기 자신과 두 작업의 상호 대기를 각각 거절한다. 상위 작업에서도 자기 자신과 두 작업의 상호 연결을 각각 거절한다. [상위 작업 검사 `project/rules/checks.mod:10`](project/rules/checks.mod#L10) · [선행 관계 검사 `project/rules/checks.mod:24`](project/rules/checks.mod#L24) · [시험](../crates/project_file/tests/acceptance.rs#L572) |
| 6. 마일스톤 | 통과 | 남은 작업이 있으면 달성을 막는다. 모두 끝난 뒤에는 달성할 수 있다. 달성 시도와 달성 후 연결·재개 시도 모두에 남은 작업을 완료·취소하거나 마일스톤을 먼저 예정으로 바꾸는 방법을 같은 문구로 안내한다. [검사 `project/rules/checks.mod:15`](project/rules/checks.mod#L15) · [달성 버튼 `project/rules/buttons.mod:105`](project/rules/buttons.mod#L105) · [시험](../crates/project_file/tests/acceptance.rs#L640) |
| 7. 버튼 밖의 저장 | 통과 | 양식 저장, 일반 사용자 권한으로 필드를 직접 쓰기, 관리 창구에서 관리 권한으로 쓰기를 시험했다. 화면과 직접 쓰기의 업무 거절 문구 전체가 기대값과 일치하는지 확인하고, 거절 전후의 자료 전체를 비교했다. [거래의 검사 `project/rules/checks.mod:4`](project/rules/checks.mod#L4) · [시험](../crates/project_file/tests/acceptance.rs#L681) |
| 8. 누가 무엇을 | 통과 | 가는 자기 프로젝트와 작업을 고친다. 다는 자기 작업을 처리하고 자기 시간을 기록한다. 다른 책임자의 프로젝트 변경, 라의 작업 진행, 담당자의 프로젝트 변경·재지정, 마의 공개 프로젝트 변경은 직접 호출해도 거절한다. [권한 선언 `project/models/project.mod:1`](project/models/project.mod#L1) · [시작·완료 검사 `project/rules/buttons.mod:87`](project/rules/buttons.mod#L87) · [시험](../crates/project_file/tests/acceptance.rs#L817) |
| 9. 비공개 | 실패 | 마에게 네 종류 문서 모두 목록·검색·직접 주소에서 가려진다. 참여자로 넣거나 빼면 다음 요청부터 적용된다. 기존 담당자가 작업을 넘겼을 때도 열람 권한이 사라진다. 다만 마의 권한으로 ID를 넘겨 연결 이름을 조회하면 네 종류의 제목·번호가 나온다. [열람 조건 `project/models/project.mod:37`](project/models/project.mod#L37) · [화면 시험](../crates/project_file/tests/acceptance.rs#L1017) · [실패 시험](../crates/project_file/tests/acceptance.rs#L1101) |

## 언어의 한계와 구현에서 정한 범위

- 파일 언어에는 소스 모듈의 `.private_names()`에 해당하는 선언이 없다. 권한 검사로 목록·검색·양식을 막아도 연결 이름 조회는 막을 수 없었다. [플랫폼 요청](../requests/2026-12-27-project-private-link-names.md)
- 세 작업 이상이 돌아가며 기다리는 경우는 막지 않는다. 화면에서 A → B → C → A의 선행 관계 세 건이 모두 저장됐다. 직접 역방향 관계 한 건을 검사하는 규칙이므로 더 긴 순환도 검출하지 않는다. 언어에는 반복 탐색에 쓸 재귀나 `while`이 없다. [관찰 시험](../crates/project_file/tests/acceptance.rs#L615) · [식 문서](../../docs/MODULE_LANGUAGE.md#5-식)
- 프로젝트에서 작업을 추가하면 집계 구간을 자동으로 고른다. 구간당 작업 32건, 프로젝트당 32구간으로 최대 1,024건이다. 시간 합계는 작업별 시간 기록을 더하므로 한 작업의 합산 범위는 32건이다. 프로젝트별로 참여자 여덟 명을 직접 지정할 수 있고, 책임자 외 작업 담당자 여덟 명을 둘 수 있다. 담당 작업이 모두 다른 사람에게 넘어가면 담당 자리를 다시 쓴다. [집계 구간 `project/models/project.mod:49`](project/models/project.mod#L49) · [시간 합계 `project/models/task.mod:26`](project/models/task.mod#L26) · [담당자 지정 `project/rules/buttons.mod:15`](project/rules/buttons.mod#L15)
- 책임자는 프로젝트 처리 권한, 담당자는 작업 처리 권한, 관계없는 직원은 프로젝트 조회 권한으로 시험했다. 상태를 다시 열 수 있지만 완료 작업이나 달성 마일스톤의 규칙을 깨는 저장은 거절한다. [권한 그룹 `project/models/project.mod:1`](project/models/project.mod#L1) · [작업 검사 `project/rules/checks.mod:4`](project/rules/checks.mod#L4)

## 폴더로 나눈 기준

원본에서 문서 선언, 화면, 규칙이 차례로 모여 있어 세 종류로 나누면 메뉴·목록과 여러 업무에 걸친 규칙의 순서를 보존하기 쉽다.
문서 선언 안에서는 프로젝트, 작업, 시간 기록, 마일스톤을 각각 찾을 수 있게 했고, 규칙은 지키기·반응과 버튼으로 나눴다.

## 문서에서 부족했던 곳

- 권한의 `where`에서 역방향 줄을 따라 읽는 표기와 `any(each …)`를 각각 시험했지만 둘 다 거부됐다. 그래서 참여자와 작업 담당자의 권한을 단일 연결로 표현했다. [조건 문서 요청](../requests/2026-12-27-project-declaration-conditions.md)
- 한 건을 처음 만들 때 그 필드의 `react`는 실행되지 않았다. 예정 작업의 집계값은 기본값으로 채우고, 이후 상태 변경은 반응으로 반영한다. `round(…, 0)`의 결과를 `integer` 계산 필드에 넣으면 형식이 맞지 않았고 `number(0)` 선언도 거부되어 `number(1)` 필드에 정수로 반올림한 값을 담았다. [반응](../../docs/MODULE_LANGUAGE.md#반응) · [진행률 필드 `project/models/project.mod:35`](project/models/project.mod#L35)
- 규칙에서 문서를 지울 수 없다는 설명과, `delete` 권한이 있는 사용자가 기본 양식의 삭제 행동으로 지울 수 있다는 설명이 함께 필요하다. 시간 기록은 기본 양식에서 실제 행을 삭제한다. [삭제 시험](../crates/project_file/tests/acceptance.rs#L353)
- 폴더 문서에서 권한을 `module.mod`에만 적으라는 문장은 `group`과 `allow`에도 적용되는 것으로 읽힐 수 있다. 이번 분할에서는 머리의 `reads`를 `module.mod`에 두고, 그룹과 모델의 열람 조건은 문서 선언과 함께 옮겼다. [폴더와 묶음 2절](../../docs/BUNDLES.md#2-폴더) · [권한 그룹 `project/models/project.mod:1`](project/models/project.mod#L1)
- 묶음의 관리 화면 업로드 여부가 문서 안에서 엇갈린다. 5절은 올리기를 지원한다고 적고, 첫머리와 9절 및 언어 문서 9절은 이후 단계라고 적는다. [폴더와 묶음 5절](../../docs/BUNDLES.md#5-마당이-받을-때) · [폴더와 묶음 9절](../../docs/BUNDLES.md#9-1단계의-결과) · [모듈 언어 9절](../../docs/MODULE_LANGUAGE.md#9-폴더로-나누기)

## 실행 확인

- `extensions/`에서 `cargo fmt`와 `CARGO_INCREMENTAL=0 cargo clippy -p project_file --all-targets -- -D warnings`가 성공했다. `CARGO_INCREMENTAL=0 cargo test -p project_file`에서 인수시험은 2초 안에 끝났으며 9번의 연결 이름 시험 하나가 실패했다.
- 첫 구현의 macOS 얼린 실행 파일 검사에서 모듈을 승인했다. 데모 자료로 업무 창구와 관리 창구가 모두 시작했고 표준 입력을 닫아 정상 종료했다. 얼린 실행 파일에서 업무 흐름을 다시 시험하거나 별도 Rattle 빌드를 실행하지는 않았다. A2UI 소개는 모듈에 포함했고, 스토어에서 렌더링되는 모습은 확인하지 못했다. [A2UI 소개 `project/about.a2ui:1`](project/about.a2ui#L1) · [얼린 판](../../docs/PACKAGES.md#얼린-것)

## 폴더 묶음 확인

- 머리에서 `part` 줄을 빼고 부분과 소개를 원래 차례로 이어 붙였을 때 원본과 바이트가 같았다. `tool/madang`으로 두 번 만든 묶음의 바이트도 같았다. [소스](project/module.mod) · [묶음](project.madang)
- `cargo fmt`와 `CARGO_INCREMENTAL=0 cargo clippy -p project_file --all-targets -- -D warnings`가 성공했다. `CARGO_INCREMENTAL=0 cargo test -p project_file`은 새 묶음 일치 시험을 포함해 20개 통과, 기존 연결 이름 시험 1개 건너뜀이다. 복사본의 소스에 주석만 추가했을 때 묶음 일치 시험이 실패하는 것도 확인했다. [묶음 일치 시험](../crates/project_file/tests/acceptance.rs#L1178)
- 브라우저 판정과 실제 Rattle에서의 실행은 이번 분할에서 확인하지 않았다. 그 뒤에 플랫폼 쪽이 둘 다 했다([결과](../../docs/BUNDLES.md#10-2단계의-결과)).
