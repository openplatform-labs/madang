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
