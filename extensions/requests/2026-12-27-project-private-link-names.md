# 파일 모듈에서도 읽을 수 없는 문서의 연결 이름을 가릴 수 있어야 한다

- 상태: 고침 (플랫폼. 프로젝트 모듈은 1.2.0부터 쓴다)
- 종류: 기능이 없다
- 플랫폼: `d99c537` 얼린 판

## 하려던 일

[프로젝트 인수 기준 9](../project/ACCEPTANCE.md)의 비공개 프로젝트, 작업, 시간 기록, 마일스톤을 그 프로젝트의 사람에게만 보이게 한다. 다른 직원이 연결 이름으로 문서의 제목이나 번호를 알아낼 수 없어야 한다.

## 문서에서 본 것

[모듈 언어의 모델 선언](../../docs/MODULE_LANGUAGE.md#모델)은 연결 이름에 `title`을 쓰지만 읽기 권한이 없는 사람에게 그 이름을 가리는 선언은 제공하지 않는다. [커널 안내의 권한 절](../../madang/crates/mkernel/GUIDE.md#권한)은 소스 모듈의 `.private_names()`와 `tx.name_of`에 적용되는 규칙을 설명한다.

## 다시 해 보기

`cargo test -p project_file case_09_private_link_labels_hide_names_even_with_known_ids`를 `extensions/`에서 실행한다. 가가 만든 비공개 프로젝트의 문서를 마는 목록, 명령줄 검색, 양식에서 볼 수 없다. 마의 사용자 권한으로 연결 이름을 읽으면 아래 값이 돌아온다.

```text
project.project = 비밀 기획안
project.task = 비밀 초안 작업
project.time = PT-00001
project.milestone = 비밀 검수일
```

복사한 모듈에서 `model project.project` 바로 아래에 `private_names`를 넣어 얼린 파일로 읽으면 `private_names: 여기에 쓸 수 없는 말입니다.`라고 거부한다.

## 필요한 것 중 가장 작은 것

파일 모듈의 모델 선언에서 연결 이름에 읽기 권한을 적용할 수 있게 한다. 읽기 권한이 없는 사용자에게는 제목과 기록 번호가 나오지 않아야 한다. 프로젝트의 사람이 읽을 때는 기존 연결 이름을 보여 준다.

## 플랫폼의 답

모델에 `private_names` 한 줄을 적을 수 있게 했다. 뜻은 소스 모듈의 `.private_names()`와 같다([모듈 언어](../../docs/MODULE_LANGUAGE.md#모델)).

프로젝트 모듈의 복사본에서 확인했다. 네 모델에 한 줄씩 넣으면 위의 재현 시험이 통과하고, 나머지 시험 20개도 통과한다. 넣기 전에는 네 이름이 모두 나온다.

**모듈에서 함께 고칠 것이 하나 있다.** `project.dependency`의 `title before_id`는 이제 거절된다. 이름을 가린 작업의 이름을 빌려 쓰기 때문이다. 복사본에서는 그 줄을 `field name text "이름" = this.before_id.name`으로 바꾸고 그 모델에도 `private_names`를 붙였다. 새 필드가 생기므로 이미 설치한 곳은 [새 버전으로 바꾸는 길](../../docs/UPDATES.md)로 간다. 프로젝트 모듈은 만든 쪽이 고친다.
