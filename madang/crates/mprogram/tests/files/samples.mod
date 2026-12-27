module samples "견본 나눠 주기"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "손님에게 준 견본을 재고에서 빼고 판촉비로 적습니다."
  needs app_stock, app_valuation
  reads product.product: is_stocked, unit_id
  reads stock.warehouse: company_id
  reads stock.move: return_of_id
  reads account.account: type, company_id
  extends stock.location, stock.value, stock.transfer, stock.move
  seeds stock.location, account.account
  opens account.account
  uses stock.transfer

group samples.user "견본 담당" includes stock.user
group samples.manager "견본 관리자" includes samples.user

model samples.gift "견본"
  field name text "번호" readonly no_copy number "SG{yy}-"
  field company_id link res.company "회사" required default my_company
  field partner_id link res.partner "받는 곳" required on_delete refuse
  field warehouse_id link stock.warehouse "창고" required
    default first(find stock.warehouse where company_id == my_company)
  field state choice "상태" readonly no_copy tracked default draft
    draft "초안"
    done "보냄"
    cancelled "취소"
  field done_date date "보낸 날" readonly no_copy
  field account_id link account.account "판촉비 계정" default seed.promotion
    only_for samples.manager
    limit type == "expense" and (company_id == empty or company_id == this.company_id)
  field line_ids lines samples.gift_line.gift_id "품목" copy
  field total_quantity number(6) "모두" = sum(each l in line_ids: l.quantity)
  field transfer_ids lines stock.transfer.samples_gift_id "출고"
  order "id desc"
  allow stock.user read where company_id in my_companies
  allow samples.user read, create, write, delete where company_id in my_companies
  only write, delete where state == "draft"

model samples.gift_line "견본 품목"
  field gift_id link samples.gift "견본" required on_delete with
  field product_id link product.product "상품" required on_delete refuse
  field quantity number(6) "수량" required default 1
  title product_id
  allow stock.user read with gift_id
  allow samples.user read, create, write, delete with gift_id

extend stock.transfer
  field samples_gift_id link samples.gift "견본" readonly carried on_delete refuse
extend stock.move
  field samples_gift_id link samples.gift "견본" readonly carried on_delete refuse
extend stock.location
  option kind samples "견본"
extend stock.value
  option kind samples "견본"
extend account.account
  allow samples.manager read where type == "expense" and (company_id == empty or company_id in my_companies)

seed outside stock.location
  name: "견본 받는 곳"
  kind: "samples"
  company_id: empty
seed promotion account.account
  code: "SMP-EXP"
  name: "견본 판촉비"
  type: "expense"
  company_id: empty

menu stock samples "견본"

list samples.gift "견본" in samples
  columns name, partner_id, state, done_date
  filter open "보낼 것" where state == "draft"
  selected open
  new "새 견본"

form samples.gift
  track state except cancelled
  facts done_date
  next send
  locked where state != "draft"
  section main "견본": partner_id, company_id, warehouse_id, account_id
  table line_ids "품목": product_id, quantity
  step this "견본"
  step transfers "출고" transfer_ids

extend form stock.transfer
  step samples_gift "견본" samples_gift_id

button send on samples.gift "보내기" for samples.user where state == "draft"
  done "견본을 보냈습니다."
  review "보낼 것을 확인하십시오" confirm "이대로 보내기"
    columns "상품", "수량", "창고"
    rows each l in this.line_ids: (l.product_id, [l.quantity, l.product_id.unit_id], this.warehouse_id)
    watch today, this.partner_id
  do
    require count(this.line_ids) > 0 else "보낼 품목을 적으십시오."
    require this.account_id != empty else "판촉비 계정을 정한 뒤 보내십시오."
    stock.transfer(out,
      warehouse: this.warehouse_id,
      place: seed.outside,
      counter: this.account_id,
      origin: this.name,
      set: (samples_gift_id: this),
      lines: each l in this.line_ids: (product: l.product_id, quantity: l.quantity, unit: l.product_id.unit_id))
    set this.state = "done"
    set this.done_date = today

guard on samples.gift_line when product_id, quantity
  require this.quantity > 0 else "'수량'은 0보다 커야 합니다."
  require this.product_id.is_stocked else "'상품'은 재고로 세는 것이어야 합니다."

guard on stock.move when return_of_id
  require this.return_of_id.samples_gift_id == empty else "보낸 견본은 반품으로 받지 않습니다."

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
