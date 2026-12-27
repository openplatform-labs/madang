module manufacturing "제조"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "배합표에 따라 원재료를 소비하고 실제 소비한 재고 금액을 완제품에 넘깁니다."
  needs app_base, app_stock, app_account, app_valuation
  reads product.product: is_stocked, tracking, unit_id
  reads stock.warehouse: company_id
  reads account.account: type, company_id
  reads stock.move: return_of_id
  reads stock.transfer: value_ids
  reads stock.value: entry_id
  extends stock.location, stock.value, stock.transfer, stock.move, account.account
  seeds stock.location, account.account
  opens account.account
  uses stock.transfer, stock.cost

group manufacturing.user "제조 담당" includes stock.user
group manufacturing.manager "제조 관리자" includes manufacturing.user

model manufacturing.bom "배합표"
  field name text "이름" required
  field company_id link res.company "회사" required default my_company
  field product_id link product.product "완제품" required on_delete refuse
  field product_qty number(6) "생산 수량" required
  field clearing_account_id link account.account "제조 정산 계정" default seed.clearing on_delete refuse
    only_for manufacturing.manager
    limit type == "current_asset" and (company_id == empty or company_id == this.company_id)
  field material_ids lines manufacturing.material.bom_id "원재료" copy
  allow stock.user read where company_id in my_companies
  allow manufacturing.manager read, create, write, delete where company_id in my_companies

model manufacturing.material "배합표 원재료"
  field bom_id link manufacturing.bom "배합표" required on_delete with
  field product_id link product.product "원재료" required on_delete refuse
  field quantity number(6) "소비 수량" required
  title product_id
  allow stock.user read with bom_id
  allow manufacturing.manager read, create, write, delete with bom_id

model manufacturing.work "작업 지시"
  field name text "이름" required
  field company_id link res.company "회사" required default my_company
  field bom_id link manufacturing.bom "배합표" required on_delete refuse
  field warehouse_id link stock.warehouse "창고" required
    default first(find stock.warehouse where company_id == my_company)
  field state choice "상태" readonly no_copy tracked default draft
    draft "초안"
    done "완료"
    cancelled "취소"
  field done_date date "완료일" readonly no_copy
  field transfer_ids lines stock.transfer.manufacturing_work_id "입출고"
  allow stock.user read where company_id in my_companies
  allow manufacturing.user read, create, write, delete where company_id in my_companies
  only write, delete where state == "draft"

extend stock.location
  option kind manufacturing "제조"
extend stock.value
  option kind manufacturing "제조"
extend stock.transfer
  field manufacturing_work_id link manufacturing.work "작업 지시" readonly carried on_delete refuse
extend stock.move
  field manufacturing_work_id link manufacturing.work "작업 지시" readonly carried on_delete refuse
extend account.account
  allow manufacturing.manager read where type == "current_asset" and (company_id == empty or company_id in my_companies)

seed workshop stock.location
  name: "제조 작업장"
  kind: "manufacturing"
  company_id: empty
seed clearing account.account
  code: "MFG-CLR"
  name: "제조 정산"
  type: "current_asset"
  company_id: empty

menu stock manufacturing "제조"

list manufacturing.work "작업 지시" in manufacturing
  columns name, bom_id, warehouse_id, state, done_date
  new "새 작업 지시"

list manufacturing.bom "배합표" in manufacturing
  columns name, product_id, product_qty
  new "새 배합표"

form manufacturing.bom
  section main "배합": name, company_id, product_id, product_qty, clearing_account_id
  table material_ids "원재료": product_id, quantity

form manufacturing.work
  track state except cancelled
  facts done_date
  next finish
  locked where state != "draft"
  step this "작업 지시"
  step transfers "입출고" transfer_ids
  step journals "전표" transfer_ids.value_ids.entry_id
  section main "작업 지시": name, company_id, bom_id, warehouse_id

extend form stock.transfer
  step manufacturing_work "작업 지시" manufacturing_work_id

guard on manufacturing.bom when company_id, product_id, product_qty, clearing_account_id, material_ids, material_ids.product_id
  require this.product_qty > 0 else "'생산 수량'은 0보다 커야 합니다."
  require this.product_id.is_stocked and this.product_id.tracking == "none" else "'완제품'은 로트나 일련번호 없이 재고를 관리하는 상품이어야 합니다."
  require count(this.material_ids) <= 32 else "원재료는 32줄까지 적을 수 있습니다."
  if this.clearing_account_id != empty
    require this.clearing_account_id.type == "current_asset" else "'제조 정산 계정'은 유동자산이어야 합니다."
    require this.clearing_account_id.company_id == empty or this.clearing_account_id.company_id == this.company_id else "'제조 정산 계정'은 배합표의 회사에서 쓸 수 있어야 합니다."
  for each l in this.material_ids
    require l.product_id != this.product_id else "원재료와 완제품은 서로 다른 상품이어야 합니다."

guard on manufacturing.material when bom_id, product_id, quantity
  require this.quantity > 0 else "'소비 수량'은 0보다 커야 합니다."
  require this.product_id.is_stocked and this.product_id.tracking == "none" else "'원재료'는 로트나 일련번호 없이 재고를 관리하는 상품이어야 합니다."
  require this.product_id != this.bom_id.product_id else "원재료와 완제품은 서로 다른 상품이어야 합니다."
  require count(this.bom_id.material_ids) <= 32 else "원재료는 32줄까지 적을 수 있습니다."

guard on manufacturing.work when state
  if this.state == "done"
    require this.done_date != empty and count(this.transfer_ids) == 2 else "작업 지시의 완료 행동으로 소비와 생산을 함께 처리하십시오."

guard on stock.move when return_of_id
  require this.return_of_id.manufacturing_work_id == empty else "제조 입출고는 반품할 수 없습니다."

button cancel on manufacturing.work "취소" for manufacturing.user where state == "draft"
  done "작업 지시를 취소했습니다."
  do
    set this.state = "cancelled"

button finish on manufacturing.work "완료" for manufacturing.user where state == "draft"
  done "생산을 완료했습니다."
  review "완료할 작업을 검토하십시오" confirm "이대로 완료"
    columns "구분", "상품", "수량", "창고", "완료일"
    rows each l in this.bom_id.material_ids: ("소비", l.product_id, [l.quantity, l.product_id.unit_id], this.warehouse_id, today)
    rows one ("생산", this.bom_id.product_id, [this.bom_id.product_qty, this.bom_id.product_id.unit_id], this.warehouse_id, today)
    watch today, this.bom_id, this.company_id, this.bom_id.company_id, this.warehouse_id, this.warehouse_id.company_id
  do
    let bom = this.bom_id
    require bom.company_id == this.company_id and this.warehouse_id.company_id == this.company_id else "작업 지시와 같은 회사의 배합표와 창고를 고르십시오."
    require count(bom.material_ids) > 0 and count(bom.material_ids) <= 32 else "배합표에 원재료를 1줄에서 32줄까지 적으십시오."
    require bom.clearing_account_id != empty else "배합표에서 제조 정산 계정을 지정한 뒤 완료하십시오."
    require bom.product_qty > 0 and bom.product_id.is_stocked and bom.product_id.tracking == "none" else "배합표의 완제품과 생산 수량을 확인하십시오."
    for each l in bom.material_ids
      require l.quantity > 0 and l.product_id != bom.product_id else "원재료와 소비 수량을 확인하십시오."
      require l.product_id.is_stocked and l.product_id.tracking == "none" else "로트나 일련번호 없이 재고를 관리하는 원재료를 고르십시오."

    let went = stock.transfer(out,
      warehouse: this.warehouse_id,
      place: seed.workshop,
      counter: this.bom_id.clearing_account_id,
      origin: this.name,
      set: (manufacturing_work_id: this),
      lines: each l in bom.material_ids: (product: l.product_id, quantity: l.quantity, unit: l.product_id.unit_id))
    private
      let total = stock.cost(went)
      stock.transfer(in,
        warehouse: this.warehouse_id,
        place: seed.workshop,
        counter: this.bom_id.clearing_account_id,
        origin: this.name,
        set: (manufacturing_work_id: this),
        lines: one (product: bom.product_id, quantity: bom.product_qty, unit: bom.product_id.unit_id, amount: total))
    set this.state = "done"
    set this.done_date = today

about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["intro", "steps", "cost", "scope"]},
      {"id": "intro", "component": "Text", "text": "배합표대로 원재료를 쓰고 완제품을 한 번에 입고하는 작업을 관리합니다. 고무 컴파운드와 첨가제를 배합해 고무 패드를 만드는 작업처럼, 여러 재료를 한 단계에서 완제품 하나로 만드는 업무에 맞습니다."},
      {"id": "steps", "component": "Section", "title": "쓰는 차례", "columns": 1, "children": ["recipe", "work", "trace"]},
      {"id": "recipe", "component": "Field", "label": "배합표를 정한다", "value": "관리자가 원재료와 소비 수량을 최대 32줄까지 적고, 완제품과 생산 수량, 제조 정산 계정을 정합니다."},
      {"id": "work", "component": "Field", "label": "작업 내용을 확인한다", "value": "작업자는 창고와 배합표를 고릅니다. 완료 전 원재료, 완제품, 수량, 완료일을 확인합니다. 검토 화면에는 원가가 표시되지 않습니다."},
      {"id": "trace", "component": "Field", "label": "어디에 기록됐는지 본다", "value": "작업 지시에서 원재료 출고와 완제품 입고로 이동합니다. 회계 조회 권한이 있으면 연결된 전표도 볼 수 있습니다."},
      {"id": "cost", "component": "Section", "title": "재고와 장부", "columns": 1, "children": ["valuation"]},
      {"id": "valuation", "component": "Text", "text": "완료하는 순간 실제로 소비한 여러 재료의 평가액을 모두 합쳐 완제품 입고 총액으로 기록합니다. 재료가 부족하거나 전기가 거절되면 소비와 입고가 함께 취소됩니다."},
      {"id": "scope", "component": "Text", "text": "한 창고에서 전량을 한 번에 완료하는 업무를 다룹니다. 공정, 노무비, 일부 완료, 불량, 로트·일련번호 관리는 포함하지 않습니다. 완료된 작업 지시는 수정하거나 반품으로 되돌릴 수 없습니다."}
    ]}}
