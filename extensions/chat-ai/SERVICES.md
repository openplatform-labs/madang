# 바깥 서비스 둘의 규격

[인수시험](ACCEPTANCE.md)의 두 연결 프로그램이 이야기하는 바깥이다. 공개된 규격에서 여기에 쓰는 것만 추렸다. [chat.mjs](chat.mjs)와 [ai.mjs](ai.mjs)가 이것을 흉내 낸다. 둘 다 마당을 모른다. 진짜 서비스의 규격은 바뀔 수 있으므로 진짜로 잇기 전에 다시 견준다.

## 채팅: Slack Web API

주소는 `https://slack.com/api/<방법>`. 헤더 `Authorization: Bearer xoxb-…`. 받아들인 요청의 답은 실패여도 대개 HTTP 200이고 `{"ok": false, "error": "까닭"}`이다. 붐비면 HTTP 429와 `Retry-After: 초`. 5xx나, 답 없이 끊길 때도 있다.

**`GET conversations.members?channel=C…&limit=200&cursor=…`** → `{"ok": true, "members": ["U…"], "response_metadata": {"next_cursor": ""}}`. 방에 지금 있는 사람이다. `next_cursor`가 비지 않았으면 이어 읽는다. 끝까지 읽지 않은 명단은 명단이 아니다. 실패: `channel_not_found`, `not_in_channel`(봇이 방에 없음), `invalid_auth`, `token_revoked`, `missing_scope`.

**`POST chat.postMessage`** `Content-Type: application/json; charset=utf-8`

```json
{"channel": "U0123", "text": "…", "mrkdwn": false, "unfurl_links": false, "unfurl_media": false}
```

→ `{"ok": true, "channel": "D…", "ts": "1767150000.000100"}`. `channel`에 사람의 번호를 넣으면 그 사람과의 1:1 대화에 간다. 실패: `channel_not_found`, `user_not_found`, `account_inactive`(봇의 토큰이 죽음), `is_archived`, `invalid_auth`, `token_revoked`, `msg_too_long`, `ratelimited`.

- `text` 안의 `&`, `<`, `>`는 `&amp;`, `&lt;`, `&gt;`로 바꾼다. 그대로 두면 `<@U…>`, `<!channel>`, `<주소|글>`로 읽힌다. 맨 주소는 저절로 링크가 된다.
- 같은 글을 두 번 보내면 두 번 간다. 열쇠로 거르는 기능도, 갔는지 물어보는 길도 없다고 본다. **답 없이 끊기면 갔는지 모른다.**
- 한 대화에 1초에 하나쯤이 한도다.

## AI: Claude Messages API

**`POST https://api.anthropic.com/v1/messages`**. 헤더 `x-api-key`, `anthropic-version: 2026-10-21`, `anthropic-beta: server-side-fallback-2026-07-01`, `Content-Type: application/json`.

```json
{"model": "claude-opus-5-6", "max_tokens": 16000, "output_config": {"effort": "medium"}, "fallbacks": "default",
 "system": "…", "messages": [{"role": "user", "content": "…"}]}
```

→ `{"type": "message", "model": "…", "stop_reason": "end_turn", "content": [{"type": "thinking", …}, {"type": "text", "text": "…"}], "usage": {…}}`

- 답의 글은 `content` 가운데 `type`이 `text`인 것을 이은 것이다. 모르는 종류의 조각은 건너뛴다.
- **`content`보다 `stop_reason`을 먼저 본다.** `end_turn`만 다 쓴 글이다. `refusal`은 쓰지 않겠다는 것이고(그때 온 조각은 버린다), `max_tokens`와 `model_context_window_exceeded`는 잘린 것이다. 도구를 주지 않으므로 `tool_use`가 오면 이상한 답이다. 모르는 값도 다 쓴 글로 치지 않는다.
- `temperature`, `top_p`, `top_k`, `thinking`을 끄는 설정은 400이다. `fallbacks`는 이 모델이 거절한 것을 같은 회사의 다른 모델이 다시 보게 한다. 머리에 `anthropic-beta`가 있어야 한다. 쓰지 않으려면 둘 다 뺀다.
- 실패의 본문은 `{"type": "error", "error": {"type": "…", "message": "…"}}`이고 글은 바뀔 수 있다. 상태로 가른다. 400, 404, 413은 다시 해도 같다. 401, 402, 403은 열쇠나 결제의 일이다. 429(`Retry-After`가 있을 수 있다), 500, 504, 529는 나중에 다시 하면 될 수 있다.
- 생각하느라 몇 분 걸릴 수 있다.
- `claude-opus-5-6`은 보낸 것을 30일 보관하는 조직에서만 쓸 수 있다.
