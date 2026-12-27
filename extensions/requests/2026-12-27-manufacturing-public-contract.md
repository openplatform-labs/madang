# 제조에서 사용하는 공개 이름을 버전 약속에 추가

- 상태: 고침 (문서와 시험. 이 파일이 들어온 커밋)
- 종류: 문서에 없다
- 플랫폼: `4834dbe` 및 관문 2 확장 지점 작업본

## 하려던 일

재고와 평가의 두 확장 지점으로 제조를 만들고, 이후 플랫폼 버전에서 같은 뜻으로 계속 쓴다. 해당 API 문서대로 구현했으며 모듈의 실행을 막는 요청은 아니다.

## 문서에서 본 것

[재고 API의 소비·생산 절](../../madang/crates/app_stock/API.md#L211)과 [평가 API의 상대 계정](../../madang/crates/app_valuation/API.md#L25)은 사용법을 명시하지만 [버전 약속 목록](../../madang/crates/mprogram/tests/PROMISES.md)은 이 이름을 아직 보장하지 않는다.

## 다시 해 보기

제조 모듈은 두 확장 지점과 그 경로의 `location::MODEL.kind`, `value::MODEL.kind`·`amount` 및 `transfer::MODEL.value_ids`를 쓴다. 그 밖에 `plan::{Plan, Want, create}`, `transfer::Kind::{In, Out}`, `complete::complete`, `moves::MODEL.return_of_id`·`done`, 입출고의 `move_ids`, `warehouse::{MODEL, default_warehouse}`와 창고의 `company_id`에 의존한다. 권한과 설정에는 `app_stock::USER`, `app_account::READER`, `account.account`의 `type`·`company_id`, 상품·단위와 창고 화면 등록에 관련된 공개 이름을 쓴다.

## 필요한 것 중 가장 작은 것

제조 모듈이 실제로 의존하는 API 절을 약속 목록에서 지정하고, 소비 평가액을 즉시 읽을 수 있다는 점, 입고 총액 보존, 상대 계정 사용, 한 거래에서의 전기와 취소를 다음 버전에도 검증한다.

## 플랫폼의 답

약속 목록에 이름과 함수, 두 확장 지점의 뜻을 적었다. 목록에 있는 이름은 `promises.rs`가, 뜻은 `given.rs`와 `counter.rs`가 확인한다. 화면의 등록은 mui GUIDE에 있는 것이라 이미 약속에 든다.
