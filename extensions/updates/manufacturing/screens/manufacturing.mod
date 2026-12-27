menu stock manufacturing "제조"

list manufacturing.work "작업 지시" in manufacturing
  columns name, bom_id, warehouse_id, state, done_date
  new "새 작업 지시"

list manufacturing.bom "배합표" in manufacturing
  columns name, product_id, product_qty, material_count
  new "새 배합표"

form manufacturing.bom
  section main "배합": name, company_id, product_id, product_qty, material_count, clearing_account_id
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
