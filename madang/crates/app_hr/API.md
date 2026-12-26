# app_hr API

사원과 부서다. 사원은 계정(`res.users`)이 아니다. 로그인하지 않는 사원이 있고, 퇴사하면 계정은 막히지만 사원은 남는다.

```rust
use app_hr::{HR, MANAGER, MODULE, demo, department, directory, employee};
```

`MODULE`은 `app_base` 다음에 둔다. 다른 업무 모듈은 이 crate를 모르고, 이 crate도 그들을 모른다. AD/LDAP에서 받은 것을 비교하고 적용하는 일은 `directory`가 한다. AD를 읽어 보내는 프로그램은 [connectors/ldap](../../../connectors/ldap/README.md)이다([설계](../../../docs/EMPLOYEES.md)).

## 권한

| 그룹 | 하는 일 |
|---|---|
| `base.user` | 재직 중인 사원의 이름, 부서, 직책, 상사, 회사 이메일과 전화를 본다. 이력과 메모는 보지 못한다 |
| `HR` `hr.user` 인사 | 떠난 사람까지, 사번, 직급, 입사일, 퇴사일, 계정, 이력을 보고 고친다 |
| `MANAGER` `hr.manager` 인사 관리 | 위에 더해 사원 더하기, 퇴사와 복귀, 부서 |
| `base.system` (관리 창구에서만) | 사원의 계정을 만들고, 잇고, 떼고, 다시 연다. 인사 정보는 보지 못한다 |

첫 관리자는 `MANAGER`를 받는다. 전부터 쓰던 자료에서도 새 버전을 처음 시작할 때 받는다.

## 부서 `department::MODEL` = `hr.department`

`name`, `parent_id`, `full_name`(계산), `manager_id` 부서장, `company_id`, `child_ids`, `employee_ids`, `active`.

- 이름은 회사 안에서 하나뿐이다. AD가 부서를 이름으로만 알려 주기 때문이다.
- 재직 중인 사원이나 사용 중인 하위 부서가 있으면 보관할 수 없다.

## 사원 `employee::MODEL` = `hr.employee`

`name`, `code` 사번, `company_id`, `department_id`, `title` 직책, `grade` 직급, `manager_id` 상사, `report_ids`, `email`, `phone`, `hired_on`, `left_on`, `state`(`working`, `left`), `user_id` 계정.

- `state`, `left_on`, `user_id`는 행동으로만 바뀐다. `active`는 없다. 보관 단추로 퇴사 처리를 건너뛰지 못하게 하려는 것이다.
- 재직 중인 사원만 고르게 하려면 `many2one("..", employee::MODEL).limit_to(employee::working())`.
- 사번은 비울 수 있고, 떠난 사람의 사번도 다시 쓰지 못한다. 계정 하나는 한 회사에서 사원 한 명의 것이다.
- 계정이 있거나 퇴사한 사원은 지울 수 없다.
- 상사는 표시에만 쓴다. 두 사람이 서로의 상사여도 된다. 상사를 따라 올라가는 코드는 스스로 멈춰야 한다.

| 행동 | 인자 | 누가 | 하는 일 |
|---|---|---|---|
| `leave` | `date` | `MANAGER` | 퇴사. 계정을 막고 비밀번호를 지운다. 다른 회사에 재직 중이면 계정은 두고, 계정의 "일하는 회사"에서 이 회사만 뺀다 |
| `come_back` | `hired_on`(비울 수 있다) | `MANAGER` | 다시 재직. 계정은 막힌 채다. 뺐던 회사도 저절로 돌아오지 않는다 |
| `give_account` | `login`, `password`(해시) | `base.system` | `base.user`만 가진 계정을 만들어 잇는다 |
| `link_account` | `user` | `base.system` | 있는 계정을 잇는다 |
| `open_account` | `password`(해시) | `base.system` | 돌아온 사람의 계정을 연다. 그룹은 전의 것 그대로이고, 회사는 지금 재직 중인 곳만 남는다 |
| `unlink_account` | | `base.system` | 계정을 뗀다. 계정은 그대로 남는다 |
| `cut_link` | | `base.system` | AD와 끊는다. 값과 권한은 그대로 남는다. AD와 이은 사원에게만 있고, 그런 사원에게 `leave`와 `come_back`은 거절된다 |

- 날짜는 오늘까지다. 프로그램이 뒷날 스스로 하는 일은 없다.
- 자기 자신은 퇴사 처리할 수 없고, 시스템 관리자는 관리 창구에서 `시스템 관리자` 그룹을 뺀 다음에 퇴사 처리한다.
- 한 번에 한 사람만 된다.

## 동기화 `directory`

| 모델 | 뜻 |
|---|---|
| `MODEL` `hr.directory` | 연결. 계정을 줄 그룹의 ID, 저절로 줄이는 한도, 토큰의 해시. 행동은 `new_token`, `renew_token`, `drop_token` |
| `RIGHT` `hr.directory.group` | AD 그룹과 마당 그룹. `base.system`이나 그것을 품은 그룹은 넣을 수 없다 |
| `PERSON` `hr.directory.person` | AD의 사람과 사원. AD에서 온 값을 함께 적어 두고, 손으로 고치면 거절한다 |
| `RUN` `hr.sync.run` | 한 번의 동기화. 행동은 `approve`, `drop`, `show_items` |
| `ITEM` `hr.sync.item` | 사람마다 할 일. 행동은 `link` |

모두 `base.system`만 본다. 받은 자료 그대로인 `PART`는 아무도 보지 못한다.

```rust
let run = directory::begin(tx, connection)?;
directory::take(tx, run, Kind::People, 0, &people)?;  // 한 번에 1,000개까지. 같은 번호를 다시 보내면 바꾼다
directory::take(tx, run, Kind::Groups, 0, &groups)?;
let end = directory::finish(tx, run, 사람 수, 그룹 수)?;  // Broken, Same, Applied, Waiting
```

- 사람은 `id`, `login`, `active`와 있으면 `name`, `code`, `title`, `email`, `phone`, `department`, `company`, `manager`(상사의 `id`)다. 없는 값은 건드리지 않고, 빈 글은 지운다. 그룹은 `id`와 `members`다.
- 매번 전체를 보낸다. 두 번 이어서 없는 사람은 퇴사한다.
- `preview`는 `finish`가 할 일을 글로 주고 아무것도 바꾸지 않는다.
- 이 함수들은 권한을 묻지 않는다. 부르는 쪽이 보낸 이를 확인해야 한다. HTTP에서는 토큰으로 한다:

```rust
let connection = directory::claimed(token);            // 토큰이 말하는 연결. 맞는지는 아직 모른다
directory::opens(tx, connection, token)?;              // 맞는가
directory::groups(tx, connection)?;                    // 읽어야 할 그룹의 ID
directory::sends(tx, connection, run)?;                // 이 연결이 지금 보내고 있는 동기화인가
```

- 토큰은 `madang_연결_64글자`이고 만들 때 한 번만 보인다. 새로 만들거나 없애면 보내던 동기화도 버린다.
- `directory::plan::plan`은 저장소를 모르는 함수라서 자료 없이 시험할 수 있다.
- 사용자에 `directory_group_ids`(동기화가 준 그룹)와 `closed_by_sync`(동기화가 막음)가 더해진다. 손으로 준 그룹과 손으로 막은 계정은 동기화가 바꾸지 않는다.

## 화면

레일의 자리는 `base.people`이다. 업무 창구에서는 기준 정보 아래의 "사원과 부서", 관리 창구에서는 "사원 계정과 동기화"다. 사원의 목록과 폼은 창구마다 다르다. 업무에는 계정을 다루는 단추가 없고, 관리에는 이름과 부서와 계정만 있다. 업무의 폼에서 쓰는 이름은 사원이 `main`, `job`, `report_ids`, 부서가 `main`, `child_ids`, `employee_ids`다. 떠난 사람이 상사나 부서장으로 남아 있으면 인사의 홈에 숫자가 나온다(`hr.lost_boss`, `hr.lost_head`). 관리 창구의 홈에는 승인할 동기화, 정할 사람, 비밀번호를 정할 사람, 하루 넘게 받지 못한 연결이 나온다.

## 체험 자료

`demo::load(tx)`는 부서 여섯과 사원 아홉(한 명은 퇴사)을 만들고, 그때 있는 계정과 잇는다. 그래서 계정을 만드는 다른 모듈의 체험 자료보다 뒤에 부른다. `demo::employee(tx, 이름)`으로 찾는다. 승인을 기다리는 "모의 AD"의 첫 동기화도 만든다.
