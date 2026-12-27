# 입출고의 재고 평가 표에서 전표를 열 수 없다

- 상태: 고침 (이 파일이 들어온 커밋)
- 종류: 기능이 없다
- 플랫폼: `4834dbe` 및 관문 2 확장 지점 작업본

## 하려던 일

인수 사례 20에서 작업 지시에서 입출고와 평가행을 보고, 평가행에서 전기된 전표를 직접 열고 그 전표에서 입출고로 돌아가려 한다. 장부 조회 권한은 그대로 지켜야 한다.

## 문서에서 본 것

[평가 API](../../madang/crates/app_valuation/API.md#L42)는 양쪽 표와 관계를 명시한다. [UI GUIDE](../../madang/crates/mui/GUIDE.md#L196)는 기존 표에 `change_lines`를, [품목 표 설명](../../madang/crates/mui/GUIDE.md#L288)은 링크 열에 `LineField::linked()`를 안내한다.

## 다시 해 보기

제조를 완료하고 `account.reader`를 가진 창고 사용자로 입출고를 열면 ‘재고 금액과 전표’에 전표 번호가 나오지만 클릭할 수 없다. 반대쪽 표도 같은 문제다. `change_lines("value_ids", |lines| lines.without_column("entry_id")...)`는 컴파일되지 않는다. `without_column`은 `ListView`의 기능이며 `Lines`에서 기존 열을 교체할 공개 메서드는 찾지 못했다. 기존 열에 `.linked()`가 붙어 있지 않은 것을 [평가 화면 소스](../../madang/crates/app_valuation/src/screens.rs#L15)에서 확인했다.

## 필요한 것 중 가장 작은 것

기존 입출고 표에서 전표를 열고 전표의 기존 평가 표에서 입출고를 열 수 있으면 된다. 평가 모듈에서 두 기존 열을 링크로 표시하고 권한을 보존하는 방법이면 제조에서 별도의 표나 화면을 만들 필요가 없다.

## 플랫폼의 답

맞다. 두 열에 `.linked()`가 빠져 있었다. 판매와 구매의 입출고에서도 같아서 `app_valuation`의 화면에서 고쳤다. 권한은 그대로다.

이 요청이 없어도 작업 지시에서 전표로 갈 수 있다. `Step::new("journals", "전표", "transfer_ids.value_ids.entry_id")`처럼 단계의 경로는 여러 연결을 지난다. 모듈에 넣었고 사례 20과 21을 이것만으로 통과했다.
