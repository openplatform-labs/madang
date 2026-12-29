# A2UI v1.0 노트

**만들기 전의 조사 기록이다(2026-12-24).** 규격과 렌더러에 대한 사실은 그대로 쓸 수 있지만, 우리 쪽의 `[제안]`은 구현하면서 달라졌다. 지금의 모양은 `docs/CATALOG.md`, `docs/ARCHITECTURE.md` 6절, `madang/web/README.md`에 있다. 다른 것: `Content-Type`은 `application/json`이고 `X-Madang: 1` 헤더가 있어야 하며, catalog id는 `urn:madang:catalog:1`, 행동의 이름은 `form.save` 같은 고정된 목록이다. 처음에는 여기 적은 대로 `@a2ui/lit`를 썼고, 2026-12-30부터 화면은 `@a2ui/angular`와 IBM Carbon v12다. 아래의 `P/`와 `R/`은 임시 폴더였고 지금은 없다.

구현자용 요약이다. 결론은 **공식 `@a2ui/web_core` 0.19.1 렌더러 + 병합 catalog 1개 + 자체 custom element**다. 직접 렌더러를 만들지 않는다.

**표기**
- `[실행]` 헤드리스 Chrome 159 또는 Ajv로 확인함. `[코드]` 소스만 읽음. `[명세]` 명세 문장. `[제안]` 우리 설계 판단.
- `P/` = `SCRATCH/a2ui-probe/` (동작하는 probe. 임시 폴더이므로 쓸 파일은 프로젝트로 옮겨야 한다)
- `WC/` = `P/node_modules/@a2ui/web_core/src/`, `LIT/` = `P/node_modules/@a2ui/lit/`
- `R/` = `SCRATCH/a2ui/repo/` (a2ui-project/a2ui, commit `c2e13e5a`), `PROTO` = `R/specification/v1_0/docs/a2ui_protocol.md`

## 1. 확인 결과 요약

| 질문 | 답 | 근거 |
|---|---|---|
| Lit 렌더러가 v1.0을 지원하나 | 예. 패키지 **루트 export가 v1.0**이다. `./v1_0` 경로는 없다 | `LIT/package.json:26-47`, `LIT/README.md:18`, `[실행]` |
| 공식 패키지인가 | 예. `repository`가 a2ui-project/a2ui, Apache-2.0, registry 서명 검증 통과 | `npm view`, `npm audit signatures` |
| basic catalog 위치 | `R/catalogs/basic/v1/catalog.json` (`specification/v1_0` 아래가 아님) | 파일 확인 |
| custom catalog 가능한가 | 예. `Catalog.fromJson` + `withEntries` | `WC/catalog/types.js:434`, `:137`, `[실행]` |
| action이 우리 코드로 오나 | 예. `outboundListener`로 전체 envelope이 온다 | `WC/processing/message-processor.js:565`, `[실행]` |
| `sendDataModel`이 자동 첨부되나 | **아니오.** host가 `getRendererDataModel('1.0')`을 호출해 직접 싣는다 | `WC/processing/message-processor.js:311`, `[실행]` |
| theming | `--a2ui-*` CSS 변수. light DOM이라 일반 CSS가 그대로 적용된다 | `WC/universal/basic_catalog/styles/default.js:30-81`, `[실행]` |

**검증 수치**
- 브라우저 probe: 기본 모드, strict 모드, `web_core` 단독 bundle 각각 22/22 통과.
- 공식 schema test case: 우리 Ajv 구성으로 183/183 일치 (`P/tools/official-cases.mjs`).
- 이 문서의 모든 `json` 블록은 공식 schema + ERP catalog로 검증했다 (`P/tools/check-doc.mjs`).

**bundle 크기** (esbuild 0.28.2, minify, 우리 component 6개 포함)

| 구성 | raw | gzip | brotli |
|---|---|---|---|
| `@a2ui/lit` 루트 import | 594,009 | 160,924 | 131,688 |
| `@a2ui/web_core`만 + 자체 `a2ui-surface` 24줄 | 580,297 | 156,508 | 128,243 |
| 위 구성에서 basic catalog까지 제거 | 463,344 | 125,404 | 미측정 |

basic catalog를 빼도 약 80%가 남는다. 크기의 대부분은 검증, 해석, zod이므로 component를 줄여서 얻을 것이 적다.

## 2. 통신 규약 `[제안]`

A2UI는 transport를 정하지 않으며 request/response 방식을 허용한다 (`PROTO:425`). 한 endpoint로 충분하다.

- `POST /a2ui`, `Content-Type: application/a2ui+json` (MIME은 A2A binding에서 차용: `R/specification/v1_0/extensions/a2a/docs/a2ui_extension_specification.md:181`)
- 요청 `{"messages":[renderer_to_agent...], "metadata":{"a2uiRendererCapabilities":..., "a2uiRendererDataModel":...}}`
- 응답 `{"messages":[agent_to_renderer...]}`
- 시작: 빈 `messages`를 보내면 서버가 `shell`과 `main` surface를 만든다.
- 공식 list wrapper는 `messages` 외 key를 금지한다. `metadata`는 우리 transport의 확장이다.
- client는 요청을 **직렬화**한다. A2UI는 순서 있는 전달을 전제한다.
- 서버는 `Origin`과 `Content-Type`을 확인한다. 받은 `messages`와 data model은 모두 신뢰하지 않는 입력이다.

form 저장 시 실제로 나간 요청 `[실행]`:

```json
{
  "messages": [
    {
      "version": "1.0",
      "action": {
        "name": "record.save",
        "surfaceId": "main",
        "sourceComponentId": "save",
        "timestamp": "2026-12-24T11:08:49.632Z",
        "context": {"model": "sale.order", "id": "4"}
      }
    }
  ],
  "metadata": {
    "a2uiRendererCapabilities": {"1.0": {"supportedCatalogIds": ["https://rattle-erp.example/a2ui/v1/catalog.json"]}},
    "a2uiRendererDataModel": {
      "version": "1.0",
      "surfaces": {
        "main": {
          "states": [{"value": "draft", "label": "견적"}, {"value": "sale", "label": "주문"}],
          "rec": {
            "id": "4",
            "name": "S00004",
            "state": "draft",
            "partner_id": {"id": "9", "name": "누리테크"},
            "client_order_ref": "PO-77",
            "date_order": "2026-12-24",
            "lines": [{"name": "책상", "qty": 5, "price": 150000, "subtotal": 750000}],
            "amount_total": 750000
          }
        }
      }
    }
  }
}
```

`sendDataModel`이 없는 surface의 요청에는 `a2uiRendererDataModel`이 없다 `[실행]`:

```json
{
  "messages": [
    {
      "version": "1.0",
      "action": {
        "name": "list.query",
        "surfaceId": "main",
        "sourceComponentId": "table",
        "timestamp": "2026-12-24T11:08:49.093Z",
        "context": {"model": "sale.order", "sort": "amount desc", "offset": 3}
      }
    }
  ],
  "metadata": {"a2uiRendererCapabilities": {"1.0": {"supportedCatalogIds": ["https://rattle-erp.example/a2ui/v1/catalog.json"]}}}
}
```

## 3. 서버가 내보낼 메시지

모든 envelope은 `"version":"1.0"`이고 작업 key는 정확히 하나다. `"v1.0"`은 거부된다 `[실행]`.

### 3.1 화면 구성: surface 3개 `[제안]`

| surfaceId | 수명 | `sendDataModel` |
|---|---|---|
| `shell` | 로그인 동안 | 없음 |
| `main` | 화면 전환마다 `deleteSurface` + `createSurface` | form만 `true` |
| `dialog` | 대화상자 열릴 때 생성, 닫히면 삭제 | 입력이 있을 때만 `true` |

child 참조는 surface를 넘지 못한다. host 페이지가 `surfaceId`별 slot에 배치한다.

### 3.2 shell

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "shell",
    "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
    "components": [
      {
        "id": "root",
        "component": "AppShell",
        "brand": "Rattle ERP",
        "companyName": {"@path": "/company"},
        "userName": {"@path": "/user"},
        "menus": {"@path": "/menus"},
        "activeMenu": {"@path": "/active"},
        "onNavigate": {"event": {"name": "menu.open", "context": {"menu": {"@path": "/active"}}}}
      }
    ],
    "dataModel": {
      "company": "본사",
      "user": "Mitchell",
      "active": "sale",
      "menus": [{"id": "contacts", "label": "연락처"}, {"id": "sale", "label": "판매"}, {"id": "stock", "label": "재고"}]
    }
  }
}
```

### 3.3 list

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
    "components": [
      {"id": "root", "component": "Column", "children": ["head", "table"]},
      {
        "id": "head",
        "component": "Row",
        "align": "center",
        "justify": "spaceBetween",
        "children": ["title", "btn_new"]
      },
      {"id": "title", "component": "Text", "text": {"@path": "/title"}},
      {"id": "btn_new_t", "component": "Text", "text": "새로 만들기"},
      {
        "id": "btn_new",
        "component": "Button",
        "variant": "primary",
        "child": "btn_new_t",
        "action": {"event": {"name": "record.new", "context": {"model": "sale.order"}}}
      },
      {
        "id": "table",
        "component": "DataTable",
        "@accessibility": {"label": "판매 주문"},
        "columns": [
          {"field": "name", "label": "번호", "sortable": true},
          {"field": "partner", "label": "고객"},
          {"field": "amount", "label": "합계", "type": "money", "digits": 0, "sortable": true},
          {
            "field": "state",
            "label": "상태",
            "type": "badge",
            "options": [{"value": "draft", "label": "견적"}, {"value": "sale", "label": "주문"}]
          }
        ],
        "rows": {"@path": "/rows"},
        "selectionMode": "multiple",
        "selection": {"@path": "/ui/selection"},
        "sort": {"@path": "/ui/sort"},
        "offset": {"@path": "/ui/offset"},
        "limit": 3,
        "total": {"@path": "/total"},
        "active": {"@path": "/ui/active"},
        "emptyText": "레코드가 없습니다",
        "onOpen": {"event": {"name": "record.open", "context": {"model": "sale.order", "id": {"@path": "/ui/active"}}}},
        "onQuery": {
          "event": {
            "name": "list.query",
            "context": {"model": "sale.order", "sort": {"@path": "/ui/sort"}, "offset": {"@path": "/ui/offset"}}
          }
        }
      }
    ],
    "dataModel": {
      "title": "판매 주문",
      "total": 7,
      "rows": [
        {"id": "1", "name": "S00001", "partner": "한빛상사", "amount": 110000, "state": "draft"},
        {"id": "2", "name": "S00002", "partner": "누리테크", "amount": 220000, "state": "sale"},
        {"id": "3", "name": "S00003", "partner": "*별* <b>x</b>", "amount": 330000, "state": "draft"}
      ],
      "ui": {"selection": [], "sort": "name asc", "offset": 0, "active": ""}
    }
  }
}
```

### 3.4 form

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "main",
    "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
    "sendDataModel": true,
    "components": [
      {"id": "root", "component": "Column", "children": ["status", "title", "fields", "lines", "total", "save"]},
      {
        "id": "status",
        "component": "StatusBar",
        "states": {"@path": "/states"},
        "value": {"@path": "/rec/state"},
        "buttons": ["confirm"]
      },
      {"id": "confirm_t", "component": "Text", "text": "주문 확정"},
      {
        "id": "confirm",
        "component": "Button",
        "child": "confirm_t",
        "action": {
          "event": {
            "name": "record.call",
            "userMessage": "주문을 확정했습니다",
            "context": {"model": "sale.order", "id": {"@path": "/rec/id"}, "method": "action_confirm"}
          }
        }
      },
      {
        "id": "title",
        "component": "Text",
        "text": {"@call": "formatString", "args": {"value": "${/rec/name} (${/rec/state})"}}
      },
      {"id": "fields", "component": "Row", "children": ["partner", "ref", "date"]},
      {
        "id": "partner",
        "component": "Many2One",
        "weight": 1,
        "label": "고객",
        "model": "res.partner",
        "value": {"@path": "/rec/partner_id/id"},
        "display": {"@path": "/rec/partner_id/name"},
        "@checks": [
          {
            "condition": {"@call": "required", "args": {"value": {"@path": "/rec/partner_id/id"}}},
            "message": "고객을 선택하세요."
          }
        ]
      },
      {
        "id": "ref",
        "component": "TextField",
        "weight": 1,
        "label": "고객 참조",
        "value": {"@path": "/rec/client_order_ref"}
      },
      {
        "id": "date",
        "component": "DateTimeInput",
        "weight": 1,
        "label": "주문일",
        "enableDate": true,
        "value": {"@path": "/rec/date_order"}
      },
      {
        "id": "lines",
        "component": "LineItems",
        "columns": [
          {"field": "name", "label": "설명"},
          {"field": "qty", "label": "수량", "type": "number"},
          {"field": "price", "label": "단가", "type": "money"},
          {"field": "subtotal", "label": "소계", "type": "money", "readonly": true}
        ],
        "value": {"@path": "/rec/lines"},
        "newLine": {"name": "", "qty": 1, "price": 0, "subtotal": 0},
        "onChange": {"event": {"name": "record.onchange", "context": {"model": "sale.order", "field": "lines"}}}
      },
      {
        "id": "total",
        "component": "Text",
        "text": {
          "@call": "formatCurrency",
          "args": {"value": {"@path": "/rec/amount_total"}, "currency": "KRW", "decimals": 0}
        }
      },
      {"id": "save_t", "component": "Text", "text": "저장"},
      {
        "id": "save",
        "component": "Button",
        "variant": "primary",
        "child": "save_t",
        "action": {"event": {"name": "record.save", "context": {"model": "sale.order", "id": {"@path": "/rec/id"}}}},
        "@checks": [
          {
            "condition": {"@call": "required", "args": {"value": {"@path": "/rec/partner_id/id"}}},
            "message": "고객을 선택하세요."
          }
        ]
      }
    ],
    "dataModel": {
      "states": [{"value": "draft", "label": "견적"}, {"value": "sale", "label": "주문"}],
      "rec": {
        "id": "3",
        "name": "S00003",
        "state": "draft",
        "partner_id": {"id": "", "name": ""},
        "client_order_ref": "",
        "date_order": "2026-12-24",
        "lines": [{"name": "책상", "qty": 2, "price": 150000, "subtotal": 300000}],
        "amount_total": 300000
      }
    }
  }
}
```

### 3.5 dialog

```json
{
  "version": "1.0",
  "createSurface": {
    "surfaceId": "dialog",
    "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
    "components": [
      {
        "id": "root",
        "component": "Dialog",
        "title": "주문을 확정할까요?",
        "open": {"@path": "/open"},
        "child": "body",
        "actions": ["ok"],
        "onClose": {"event": {"name": "dialog.close"}}
      },
      {"id": "body", "component": "Text", "text": "재고 이동이 생성됩니다."},
      {"id": "ok_t", "component": "Text", "text": "확정"},
      {
        "id": "ok",
        "component": "Button",
        "variant": "primary",
        "child": "ok_t",
        "action": {"event": {"name": "dialog.confirm", "context": {"token": "c1"}}}
      }
    ],
    "dataModel": {"open": true}
  }
}
```

### 3.6 갱신, 삭제, 함수 응답

```json
{"version": "1.0", "updateDataModel": {"surfaceId": "main", "path": "/rec/amount_total", "value": 330000}}
```

`value:null`은 key 삭제다 `[실행]`:

```json
{"version": "1.0", "updateDataModel": {"surfaceId": "main", "path": "/ui/tmp", "value": null}}
```

```json
{"version": "1.0", "deleteSurface": {"surfaceId": "main"}}
```

grouping은 table을 통째로 다시 보내고 `/groups`를 채운다 `[실행]`:

```json
{
  "version": "1.0",
  "updateComponents": {
    "surfaceId": "main",
    "components": [
      {
        "id": "table",
        "component": "DataTable",
        "columns": [{"field": "name", "label": "번호"}, {"field": "amount", "label": "합계", "type": "money"}],
        "groups": {"@path": "/groups"},
        "active": {"@path": "/ui/active"},
        "onToggleGroup": {"event": {"name": "list.toggle_group", "context": {"key": {"@path": "/ui/active"}}}}
      }
    ]
  }
}
```

```json
{
  "version": "1.0",
  "updateDataModel": {
    "surfaceId": "main",
    "path": "/groups",
    "value": [
      {
        "key": "draft",
        "label": "견적",
        "count": 4,
        "open": true,
        "rows": [
          {"id": "1", "name": "S00001", "partner": "한빛상사", "amount": 110000, "state": "draft"},
          {"id": "3", "name": "S00003", "partner": "*별* <b>x</b>", "amount": 330000, "state": "draft"},
          {"id": "5", "name": "S00005", "partner": "누리테크", "amount": 550000, "state": "draft"},
          {"id": "7", "name": "S00007", "partner": "한빛상사", "amount": 770000, "state": "draft"}
        ]
      },
      {"key": "sale", "label": "주문", "count": 3, "open": false}
    ]
  }
}
```

`callAgentFunction`의 응답. 성공이면 `value`, 실패면 `error`:

```json
{"version": "1.0", "agentFunctionResponse": {"functionCallId": "c1", "value": [{"id": "7", "name": "한빛상사"}]}}
```

```json
{
  "version": "1.0",
  "agentFunctionResponse": {"functionCallId": "c1", "error": {"code": "UNKNOWN_FUNCTION", "message": "no such function"}}
}
```

Kanban과 Chart는 **schema만 검증**했다. element는 아직 없다:

```json
{
  "version": "1.0",
  "updateComponents": {
    "surfaceId": "main",
    "components": [
      {
        "id": "board",
        "component": "Kanban",
        "titleField": "name",
        "cardFields": [{"field": "amount", "label": "예상 매출", "type": "money"}],
        "columns": {"@path": "/board"},
        "draggable": true,
        "active": {"@path": "/ui/active"},
        "move": {"@path": "/ui/move"},
        "onOpen": {"event": {"name": "record.open", "context": {"id": {"@path": "/ui/active"}}}},
        "onMove": {"event": {"name": "kanban.move", "context": {"move": {"@path": "/ui/move"}}}}
      },
      {
        "id": "chart",
        "component": "Chart",
        "kind": "bar",
        "title": "월별 매출",
        "points": {"@path": "/points"},
        "height": 240
      }
    ]
  }
}
```

## 4. 서버가 받을 메시지

| key | 언제 | 처리 |
|---|---|---|
| `action` | `{"event":{...}}` 실행 | `name`으로 분기, `context`는 이미 값으로 해석되어 온다 |
| `callAgentFunction` | catalog에 선언했지만 client 구현이 없는 함수 | 같은 `functionCallId`로 `agentFunctionResponse` |
| `error` | 우리가 보낸 메시지가 잘못됨 | 로그에 남긴다. 서버 버그다 |
| `rendererFunctionResponse` | `callRendererFunction`을 보낸 경우만 | 쓰지 않는다 `[제안]` |

```json
{
  "version": "1.0",
  "callAgentFunction": {
    "surfaceId": "main",
    "functionCallId": "09b9df04-70bc-4837-90ef-c704aeba2605",
    "callFunction": {
      "@call": "nameSearch",
      "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
      "args": {"model": "res.partner", "query": "누리", "limit": 8}
    }
  }
}
```

action 이름 `[제안]`: `menu.open`, `list.query`, `list.toggle_group`, `record.new`, `record.open`, `record.save`, `record.call`, `record.onchange`, `kanban.move`, `dialog.confirm`, `dialog.close`.

## 5. custom catalog

**병합 catalog 1개**를 쓴다. basic component 18개와 ERP component 8개를 한 문서에 넣고 `createSurface.catalogId`로 지정한다. component마다 `@catalogId`를 쓸 필요가 없다.

- 생성기: `P/tools/gen-catalog.mjs`, 결과: `P/src/catalog.json` (45,318 bytes, component 26개, function 15개)
- `catalog_definition.json` 검증 통과 `[실행]`
- `catalogId`는 식별자일 뿐 내려받지 않는다. 현재 값의 `rattle-erp.example`은 자리표시자다.

문서 골격과 항목 형식:

```jsonc
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://rattle-erp.example/a2ui/v1/catalog.json",
  "catalogId": "https://rattle-erp.example/a2ui/v1/catalog.json",
  "protocolVersion": "1.0",
  "title": "Rattle ERP Catalog",
  "components": {
    "StatusBar": {
      "type": "object",
      "description": "Workflow states of a record plus its header buttons.",
      "properties": {
        "component": {"const": "StatusBar"},
        "states": {"$ref": "common_types.json#/$defs/DynamicValue", "description": "Array of {value,label,folded?}."},
        "value": {"$ref": "common_types.json#/$defs/DynamicString"},
        "clickable": {"$ref": "common_types.json#/$defs/DynamicBoolean"},
        "buttons": {"$ref": "common_types.json#/$defs/ChildList"},
        "onSelect": {"$ref": "common_types.json#/$defs/Action"}
      },
      "required": ["component", "states", "value"]
    }
  },
  "functions": {
    "nameSearch": {
      "type": "object",
      "description": "Finds records of a model by name.",
      "returnType": "array",
      "allowedCallers": "rendererOnly",
      "properties": {
        "@call": {"const": "nameSearch"},
        "args": {
          "type": "object",
          "properties": {
            "model": {"type": "string"},
            "query": {"$ref": "common_types.json#/$defs/DynamicString"},
            "domain": {"type": "array"},
            "limit": {"type": "integer", "minimum": 1, "maximum": 80}
          },
          "required": ["model", "query"],
          "additionalProperties": false
        }
      },
      "required": ["@call", "args"]
    }
  },
  "$defs": { "anyComponent": { "oneOf": [ { "$ref": "#/components/StatusBar" } ] }, "anyFunction": { "oneOf": [ { "$ref": "#/functions/nameSearch" } ] } }
}
```

### ERP component

| component | 주요 property | two-way | action | probe 상태 |
|---|---|---|---|---|
| `AppShell` | `menus`, `brand`, `userName`, `companyName`, `child` | `activeMenu` | `onNavigate` | 렌더링 `[실행]` |
| `StatusBar` | `states`, `value`, `buttons` | | `onSelect` | 렌더링 `[실행]`. 단계 클릭은 미연결 |
| `DataTable` | `columns`, `rows`, `groups`, `total`, `limit`, `selectionMode` | `selection`, `sort`, `offset`, `active` | `onOpen`, `onSelect`, `onQuery`, `onToggleGroup` | 정렬, 다중 선택, paging, grouping `[실행]`. `single` 선택과 `aggregates` 표시는 없음 |
| `Many2One` | `model`, `domain`, `label` | `value`, `display` | `onChange`, `onOpen` | 검색과 선택 `[실행]`. 방향키 조작 없음 |
| `LineItems` | `columns`, `newLine`, `readonly` | `value` (배열 전체) | `onChange` | 셀 편집 `[실행]`. 행 추가/삭제는 코드만, many2one 셀은 없음 |
| `Dialog` | `title`, `child`, `actions` | `open` | `onClose` | 열기, Esc, 확인 `[실행]` |
| `Kanban` | `columns`, `cardFields`, `draggable` | `active`, `move` | `onOpen`, `onMove` | schema만 |
| `Chart` | `kind`, `points`, `height` | `active` | `onOpen` | schema만 |

## 6. 렌더러 연결

실행된 전체 코드는 `P/src/{main,catalog,elements}.js`다. 핵심만 옮긴다.

### 6.1 catalog에 코드 붙이기 (`P/src/catalog.js`)

```js
// One catalog.json is the single source of truth: schemas come from it, code is attached here.
import {Catalog, copyLoadedDefinition} from '@a2ui/web_core';
import {basicCatalog} from '@a2ui/web_core/catalogs/basic/v1';
import doc from './catalog.json';
import {ERP_ELEMENTS} from './elements.js';

export function createErpCatalog() {
  const schema = Catalog.fromJson(doc);
  const components = [...schema.components.values()].map(api => {
    const basic = basicCatalog.components.get(api.name);
    if (basic) return basic;
    const element = ERP_ELEMENTS[api.name];
    if (!element) return api; // schema only: valid on the wire, renders nothing
    const impl = {name: api.name, schema: api.schema, allowedParents: api.allowedParents, allowedChildren: api.allowedChildren, tagName: element.tagName, element};
    copyLoadedDefinition(api, impl);
    return impl;
  });
  const functions = [...schema.functions.values()].map(f => basicCatalog.functions.get(f.name) ?? f);
  return schema.withEntries(components, functions);
}
```

`Catalog.fromJson`이 읽은 원본 JSON 정의는 객체 property가 아니다. 새 객체로 감싸면 따라오지 않는다. `copyLoadedDefinition`을 호출해야 `Catalog.toJson`이 원본 정의를 그대로 낸다. 렌더링에는 영향이 없다 `[코드]` (`WC/catalog/json_entries.js:44`).

### 6.2 processor, surface, transport (`P/src/main.js`)

```js
import {MessageProcessor, STRICT_VALIDATION} from '@a2ui/web_core';
import {injectBasicCatalogStyles} from '@a2ui/web_core/catalogs/basic/v1';
import '@a2ui/lit';
import {createErpCatalog} from './catalog.js';

const catalog = createErpCatalog();
const log = (window.__log = {sent: [], errors: []});
let queue = Promise.resolve();

const processor = (window.__processor = new MessageProcessor([catalog], undefined, {
  version: '1.0',
  unifiedOutbound: true,           // action + error + function traffic all go to one listener
  outboundListener: msg => { void send([msg]); },
  validationConfig: new URLSearchParams(location.search).has('strict') ? STRICT_VALIDATION : undefined,
  reportErrorsOnly: true,          // report instead of throwing out of processMessages
}));

processor.onSurfaceCreated(surface => {
  const slot = document.querySelector(`[data-slot="${surface.id}"]`) ?? document.querySelector('[data-slot="main"]');
  const el = document.createElement('a2ui-surface');
  el.dataset.surfaceId = surface.id;
  el.surface = surface;
  slot.replaceChildren(el);
});
processor.onSurfaceDeleted(id => document.querySelector(`a2ui-surface[data-surface-id="${id}"]`)?.remove());

// Transport binding: same metadata keys as the A2A binding. The data model snapshot is taken when the
// message is produced; requests are serialized because A2UI needs ordered delivery.
function send(messages) {
  const metadata = {a2uiRendererCapabilities: processor.getRendererCapabilities({versions: ['1.0']})};
  const dataModel = processor.getRendererDataModel('1.0');
  if (dataModel) metadata.a2uiRendererDataModel = dataModel;
  const body = JSON.stringify({messages, metadata});
  log.sent.push(JSON.parse(body));
  const run = async () => {
    const res = await fetch('/a2ui', {method: 'POST', headers: {'content-type': 'application/a2ui+json'}, body});
    const {messages: reply} = await res.json();
    for (const m of reply) processor.processMessages(m); // per message: one bad message must not drop the rest
  };
  queue = queue.then(run, run).catch(e => log.errors.push(String(e)));
  return queue;
}
injectBasicCatalogStyles();
window.__send = send;
void send([]); // boot: empty list, capabilities only; the server answers with createSurface messages
```

- `unifiedOutbound:true`는 `outboundListener`가 필수다 (`WC/processing/message-processor.js:74`).
- `unifiedOutbound` 없이 두 번째 인자 `actionHandler`를 쓰면 envelope 없는 payload가 온다 `[코드]`.
- `a2ui-surface`는 `@a2ui/lit`가 등록한다. `P/src/surface.js`는 `web_core`만으로 같은 일을 하며 22/22 통과했다.

### 6.3 custom element 규칙

```js
class ErpElement extends A2uiLitElement {
  updated(ch) {
    super.updated(ch);
    const w = this.controller?.props?.weight;      // weight는 basic 전용 base class만 처리한다
    this.style.flex = w === undefined ? '' : String(w);
  }
}
class ErpStatus extends ErpElement {
  static tagName = 'erp-status';
  render() {
    const p = this.controller.props;                // 이미 해석된 값
    return html`<button @click=${() => { p.setValue('sale'); p.onSelect?.(); }}>${p.value}</button>`;
  }
}
```

- Dynamic property `x`마다 `p.setX(v)`가 생긴다. binding(`@path`)일 때만 data model에 쓴다.
- Action property는 호출 가능한 함수다. **먼저 `setX`, 그다음 action.** context의 `@path`는 호출 시점에 해석된다 `[실행]`.
- 자식은 `this.renderNode(ref)`, 검증 메시지는 `this.renderValidationErrors(p)` (`WC/universal/a2ui-lit-element.js:307`, `:83`).
- light DOM에 그리므로 `static styles` 대신 `app.css` 하나를 쓴다.
- 서버 함수 호출은 `surface.callAgentFunction(call, {abortSignal, bypassCache})` (`WC/state/surface-model.js:266`). 기본은 응답을 256개까지 cache하므로 검색에는 `bypassCache:true`를 준다.

### 6.4 build와 배포 `[제안]`

```sh
npm ci --ignore-scripts
npx esbuild src/main.js --bundle --minify --format=esm --target=es2022 --outfile=dist/app.js --legal-comments=linked
```

- Node는 개발 때만 필요하다. 산출물 `app.js`, `app.css`, `index.html`을 commit하고 Rattle 서버는 정적 파일로 내보낸다.
- 압축 파일(`app.js.gz`)도 미리 만들어 두면 서버에 압축 코드가 필요 없다.
- 버전을 고정한다. `context`가 "다음 breaking release에서 제거"로 표시돼 있다. `Many2One`이 `this.context.dataContext.surface`를 쓰므로 갱신 때 바뀔 수 있다.
- 고지: Apache-2.0(`@a2ui/web_core`, basic catalog), BSD-3-Clause(Lit), MIT(zod, signals-core, validate-color), ISC(zod-to-json-schema). `dist/app.js.LEGAL.txt`에는 소스에 legal comment가 있는 것만 들어가므로 별도 `THIRD_PARTY_NOTICES`를 둔다.

## 7. theming

- v1.0 `createSurface`에는 `theme`이 없다. 넣으면 schema가 거부한다 `[실행]`.
- 기본값은 `:where(:root)`(specificity 0)이므로 `:root{--a2ui-color-primary:#0b6e5a}`만으로 바뀐다 `[실행]`.
- dark mode는 `color-scheme`을 따르며 `a2ui-dark`, `a2ui-light` class로 고정한다 `[코드]` (`WC/universal/basic_catalog/styles/default.js:27-42`).
- Button에는 기본 바깥 여백이 있다. `--a2ui-button-margin:0`으로 없앤다 `[코드]` (`WC/universal/basic_catalog/components/Button.js:94`).

## 8. 주의할 점

### 메시지

1. **component 하나가 틀리면 메시지 전체가 버려진다** `[실행]`. client는 메시지마다 따로 처리한다.
2. **기본 모드는 모르는 component type을 조용히 비워 둔다**(오류 보고 없음). `STRICT_VALIDATION`은 `VALIDATION_FAILED`를 보낸다 `[실행]` (`WC/validation/integrity-checker.js:132`). 개발과 test에서는 strict를 켠다.
3. 화면 전환에 `updateComponents`를 쓰지 않는다. 이전 component가 남고, strict에서는 orphan으로 거부되어 **이전 화면이 그대로 남는다** `[실행]`. `deleteSurface` + `createSurface`를 한 응답에 담는다. animation frame마다 확인했을 때 빈 화면은 없었다 `[실행]`.
4. `updateComponents`는 merge가 아니라 교체다. 빠진 property는 사라진다 `[실행]`.
5. 있는 surface를 다시 만들거나 없는 surface를 갱신하면 `INTEGRITY_ERROR` `[실행]` (`WC/processing/message-processor.js:903`, `:1337`).
6. component id와 property 이름은 UAX #31 식별자다. `-`와 `.`은 거부된다 `[실행]`. `partner_id`는 되고 `my-id`는 안 된다.
7. binding은 `{"@path":...}`, 함수는 `{"@call":...}`, 검증은 `@checks`다. 0.9의 `path`, `call`, `checks`가 아니다. 단, ChildList template의 `path`, `componentId`에는 `@`가 없다.
8. action `context`에 `null`을 넣으면 거부된다 `[실행]`. 없는 path를 가리키는 context key는 **빠진 채** 온다 `[실행]`. 서버는 key 부재를 처리해야 한다.
9. 배열 원소를 `null`로 지우면 길이가 그대로인 구멍이 남는다 `[실행]`. 배열은 통째로 바꾼다.
10. `createSurface.dataModel`의 최상위 `null` key는 사라지고, 중첩된 `null`은 남는다 `[실행]`.

### 값

11. data 안의 `{"@path":...}`, `{"@call":...}`, `${...}`는 실행되지 않는다 `[실행]`. 사용자 입력은 **data model에만** 넣고 component 정의나 `formatString` template에는 이어 붙이지 않는다.
12. `formatDate`는 시간대를 변환하지 않는다. `23:30:00Z`와 `23:30:00+09:00`이 모두 `23:30`으로 나온다 `[실행]` (`WC/common/basic_functions.js:323`). 서버가 사용자 시간대로 바꿔 보낸다.
13. `formatCurrency`에 `decimals`를 안 주면 KRW도 `₩1,234,567.00`이 된다 `[실행]`. 통화별 자릿수를 서버가 준다.
14. 숫자는 JS double이다. `"9007199254740993"`이 `9,007,199,254,740,992`로 표시된다 `[실행]`. id는 문자열로 보낸다. 금액은 서버가 decimal로 다시 계산하고 화면 값은 믿지 않는다.
15. `TextField` `variant:"number"`는 **문자열**(`"7.50"`)을, `ChoicePicker`는 단일 선택도 **배열**을 쓴다 `[실행]`. probe의 `LineItems`는 JSON 숫자를 쓴다. 금액과 수량을 double로 거치지 않으려면 **문자열로 바꾸고 서버가 decimal로 parse**한다 `[제안]`.
16. basic `Text`는 Markdown 렌더러가 없으면 원문을 그대로 보여 주고 console에 경고를 한 번 남긴다 `[실행]`. **Markdown 렌더러를 등록하지 않는다.** 등록하면 고객 이름의 `*`까지 서식으로 해석된다 `[코드]`. 제목용 component를 catalog에 추가한다.

### 상호작용

17. 빠르게 두 번 누르면 action이 두 번 나간다 `[실행]`. 서버 처리를 멱등으로 만들고, client는 응답 전까지 막는다.
18. `@checks`는 basic Button을 비활성화할 뿐이다 `[실행]`. 서버에서 모든 규칙을 다시 검사한다.
19. `sendDataModel`은 그 surface의 **전체** data model을 매번 보낸다 (`PROTO:1103`). list에는 켜지 않는다. 서버는 되돌아온 `state`, `amount_total` 같은 값을 무시하고 편집 가능한 field만 받는다.
20. basic `Modal`의 열림과 `Tabs`의 선택은 내부 상태라 서버가 바꿀 수 없다 `[코드]`. 우리 `Dialog`를 쓴다.
21. basic 함수는 모두 `allowedCallers` 기본값인 `rendererOnly`다. `callRendererFunction`으로 부르면 `INVALID_FUNCTION_CALL`이 온다 (`formatNumber`로 `[실행]`).

### CSP와 성능

22. `script-src 'self'; style-src 'self'`에서 동작한다. bundle에 `eval`이 없다 `[실행]`. 단, basic `List`의 `align`, `Text`의 `weight`처럼 `style=` 속성을 쓰는 곳은 CSP가 막는다. `List` `align`은 차단을 확인했고 `[실행]`, `Text` `weight`는 같은 방식의 코드다 `[코드]` (`WC/universal/basic_catalog/components/List.js:52`, `Text.js:36`). 이 둘 대신 `Row`/`Column`과 자체 component를 쓴다.
23. `Icon`은 Material Icons 글꼴을 요구하고, 없으면 `mail` 같은 이름이 글자로 보인다 `[코드]`. 외부 글꼴 대신 자체 SVG를 쓴다.
24. `DataTable` 렌더링: 80행 10ms, 1,000행 74ms, 10,000행 726ms (8열) `[실행]`. basic `List`+`Row`+`Text`는 80행 91ms, 500행 214ms (8칸). 표는 `DataTable`로 그린다.
25. 한도: 전체 깊이 50, 펼친 node 10,000 (`WC/validation/integrity-checker.js:19-21`), template 자식 10,000 (`WC/resolution/generic-binder.js:876`) `[코드]`.

## 9. 권고

**공식 렌더러를 쓴다.**

| | 공식 `web_core` + 자체 element | 자체 렌더러 |
|---|---|---|
| v1.0 적합성 | 공식 구현. 우리 흐름 22/22 | binding, `@checks`, 함수, 오류 보고를 다시 구현하고 증명해야 함 |
| 우리가 쓸 코드 | element 6개 9KB + 연결 3.3KB (작성 완료) | 위에 더해 processor, resolver, 표현식 parser |
| 크기 | gzip 157~161KB | 더 작지만 측정하지 않음 |
| 위험 | 0.x 버전 API 변경 | 명세 해석 오류 |

사내 업무 화면에서 gzip 160KB는 한 번 받고 cache되므로 받아들일 만하다.

`@a2ui/lit` 대신 `web_core`만 써도 gzip 4KB만 준다. **`@a2ui/lit` 루트를 기본으로** 하고, 의존성을 줄이고 싶을 때만 `P/src/surface.js`로 바꾼다.

**남은 UI 작업**: `Kanban`, `Chart`, 제목 component, `DataTable`의 키보드 조작과 `single` 선택, `LineItems`의 many2one 셀, 중복 클릭 방지.

## 10. 확인하지 않은 것

- Firefox, Safari, Edge. Chrome 159만 실행했다.
- SSE 등 서버가 먼저 보내는 방식.
- 요청 처리 중 사용자가 편집했을 때 서버의 `updateDataModel`이 그 편집을 덮어쓰는 경우. 덮어쓸 것으로 예상한다. form에서는 바뀐 path만 보낸다.
- screen reader 사용성. `@accessibility` label이 붙는 것만 확인했다.
- 텍스트 명세(`a2ui-v1.0-spec.txt`)와 저장소 명세의 문장 단위 비교. 둘 다 Version 1.0, 2026-12-15 갱신으로 적혀 있다.
- Rattle 서버와의 실제 연결. probe 서버는 Node로 만든 모의 서버다.

## 11. 다시 실행하기

```sh
P=SCRATCH/a2ui-probe; cd $P
node tools/gen-catalog.mjs ../a2ui/repo/catalogs/basic/v1/catalog.json src/catalog.json
node tools/validate.mjs ../a2ui/repo src/catalog.json out/sent-probe.json   # schema 검증
node tools/official-cases.mjs ../a2ui/repo                                  # 공식 test case
node tools/probe.mjs $P /          # 브라우저 (strict: '/?strict', web_core 단독: /core)
```

기존 Chrome을 headless로, `out/chrome-profile` 임시 profile로 실행한다. 사용자 profile은 쓰지 않는다.
