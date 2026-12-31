# 고객 창구: 지어낸 바깥 서비스

[인수시험](ACCEPTANCE.md)에 쓰는 바깥이다. 제품을 산 사람이 홈페이지에서 수리를 접수하고 답을 읽는 서비스라고 하자. 실제로 있는 서비스가 아니다. 이 문서가 그 서비스의 규격이고, [portal.mjs](portal.mjs)가 그것을 흉내 낸다. 마당을 모르고, 마당에 맞추어 만들지도 않았다.

## 부르는 법

- `https://`나 이 컴퓨터의 `http://`. JSON(UTF-8). `Authorization: Bearer 열쇠`.
- 거절은 `{"error": {"code": "…", "message": "…"}}`이다. 열쇠가 틀리면 401.
- 바쁘면 429와 `Retry-After: 초`, 고장이면 5xx. 답 없이 끊길 때도 있다. **끊겼을 때 일이 됐는지는 알 수 없다.**

## 접수

**`GET /v1/tickets?state=new&limit=50&after=<커서>`** → `{"tickets": […], "next": "커서"}`. 아직 가져갔다고 표시하지 않은 것을 오래된 것부터 준다. `limit`은 50까지. 더 없으면 `next`가 `null`이다. `state=all`이면 표시한 것도 모두 준다.

```json
{"id": "T-1001", "kind": "repair", "created_at": "2026-12-31T09:12:44+09:00",
 "customer": {"name": "한바다", "email": "han@bluesail.example", "email_confirmed": true},
 "product": {"code": "FIL-RB", "serial": "SN-7781"},
 "title": "고리가 닫히지 않습니다", "message": "어제부터 …", "preferred_date": "2027-01-05", "urgent": false,
 "photos": [{"name": "ring.jpg", "bytes": 182044}]}
```

- `kind`는 `repair`(새 접수)나 `followup`(우리 답에 고객이 이어 쓴 것)이다. `followup`에는 `product`, `preferred_date`, `urgent`가 없고 `thread`가 있다. 우리가 답을 올릴 때 준 글자 그대로다. 다른 `kind`가 앞으로 생길 수 있다.
- `email_confirmed`는 고객이 그 주소로 온 확인 링크를 눌렀다는 뜻이다. 아니면 `false`다.
- `email` 말고는 고객이 적은 그대로다. 길이의 한도가 없고, 줄바꿈이 `\r\n`이거나 제목에 줄바꿈과 탭과 제어 문자가 있을 수 있다. `product`, `serial`, `title`, `preferred_date`, `photos`는 빠지거나 비거나 `null`일 수 있다. `preferred_date`가 날짜가 아닌 글일 수도 있다.
- 고객은 가져가기 전까지 접수를 고칠 수 있다. 번호는 그대로다.

**`POST /v1/tickets/<id>/state`** `{"state": "taken", "reference": "…"}`나 `{"state": "aside", "reference": "…"}` → 204. 가져갔거나, 사람이 봐야 해서 따로 둔다는 표시다. 둘 다 `new`의 목록에서 빠진다. `reference`는 100자까지의 글이고 고객에게는 보이지 않는다. 다시 표시해도 된다. 없는 접수는 404.

## 답

**`PUT /v1/replies/<열쇠>`** `{"email": "…", "title": "…", "message": "…", "thread": "…"}`

고객의 화면에 답이 보인다. 열쇠는 우리가 정한다. 영문, 숫자, `-`, `_`로 100자까지다.

| 답 | 뜻 |
|---|---|
| 201 | 올렸다 |
| 200 | 같은 열쇠로 같은 것이 이미 있다. 새로 올리지 않았다 |
| 409 | 같은 열쇠로 다른 것이 있다. 올리지 않았다 |
| 404 | 그 주소의 고객이 없다. 올리지 않았다 |
| 422 | 규격에 맞지 않는다. 올리지 않았다 |

- `email`, `title`, `message`로 같은지 본다. `thread`는 견주지 않는다. 200이면 `thread`는 처음 것이 그대로 남는다.
- `title`은 1자에서 200자, `message`는 1자에서 8,000자다. `thread`는 100자까지이고 고객에게 보이지 않는다.

**`GET /v1/replies/<열쇠>`** → 200 `{"key": "…", "created_at": "…"}`나 404. 404이면 지금 없다는 뜻이고, 보내던 것이 아직 오는 중일 수는 있다.
