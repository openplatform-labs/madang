module visits "방문 기록"
  maker madang
  version 1.2.0
  language 1
  platform 1
  summary "손님을 만난 일을 적고, 다음 일을 만듭니다."
  needs app_base, app_stock
  reads res.partner: name, active
  extends res.partner

group visits.user "방문 담당" includes base.user

model visits.visit "방문"
  field name text "제목" required
  field partner_id link res.partner "손님" required on_delete refuse
  field minutes integer "분" default 30
  field rate number(2) "비율" default 0.5
  field hours number(2) "시간" = round(this.minutes / 60, 2)
  field is_long yesno "오래" = this.minutes >= 60 and not this.name == "짧음"
  field day date "날" default today
  field kind choice "종류" default first_time
    first_time "처음"
    again "다시"
  field reason multiline "까닭" readonly
  field next_id link visits.visit "다음" readonly
  field note_ids lines visits.note.visit_id "메모"
  allow visits.user read, create, write, delete

model visits.note "메모"
  field visit_id link visits.visit "방문" required on_delete with
  field name text "글"
  field number integer "차례"
  allow visits.user read, create, write, delete with visit_id

extend res.partner
  field visits_count integer "방문" readonly
  field visits_last_id link visits.visit "마지막" readonly on_delete clear

menu crm visits "방문"

list visits.visit "방문" in visits
  columns name, partner_id, partner_id.name, hours
  filter long "오래" where is_long
  sort "day desc"
  new "새 방문"

form visits.visit
  section main "방문": name, partner_id, minutes, kind, day
  table note_ids "메모": name, number
  warning "오래 걸린 방문입니다." where is_long

extend form res.partner
  section visits "방문": visits_count, visits_last_id

react on res.partner when active
  if this.active == no
    create visits.visit (name: "거래를 멈춤", partner_id: this, kind: "again") as last
    set this.visits_last_id = last

guard on visits.visit when note_ids, note_ids.number, minutes
  require this.minutes >= 0 else "'분'은 0보다 작을 수 없습니다."
  require all(each n in this.note_ids: n.number > 0) else "'차례'는 1부터입니다."
  let most = max(count(this.note_ids), 1)
  require sum(each n in this.note_ids: n.number) <= most * 10 else "차례가 너무 큽니다."

button again on visits.visit "다시 만나기" for visits.user where kind in ("first_time", "again") and next_id == empty
  done "다음 방문을 적었습니다."
  review "다음 방문" confirm "적기"
    ask reason text "까닭" required
    ask minutes integer "분"
    ask with link res.partner "손님"
  do
    let before = find visits.visit where partner_id == this.partner_id order "id desc"
    let last = first(find visits.visit where partner_id == this.partner_id order "id desc")
    if any(each v in before: v.is_long) or ask.minutes / 2 > 100
      set this.kind = "again"
    else
      set this.kind = "first_time"
    create visits.visit (name: this.name, partner_id: this.partner_id, minutes: min(ask.minutes, 90), reason: ask.reason, kind: "again") as made
    for each n in this.note_ids
      create visits.note (visit_id: made, name: n.name, number: n.number)
    set this.next_id = made
    set this.partner_id.visits_count = count(before) + 1
about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["what", "how"]},
      {"id": "what", "component": "Text", "text": "손님에게 준 견본을 재고에서 빼고, 그 값을 판촉비로 적습니다."},
      {"id": "how", "component": "Section", "title": "쓰는 차례", "columns": 2, "children": ["one", "two"]},
      {"id": "one", "component": "Field", "label": "1. 견본을 적습니다", "value": "받는 곳, 상품, 수량"},
      {"id": "two", "component": "Field", "label": "2. 보냅니다", "value": "재고와 장부에 함께 적힙니다"}
    ]}}
