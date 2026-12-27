module manufacturing "제조"
  maker madang
  version 1.1.0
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
  part models/manufacturing.mod
  part screens/manufacturing.mod
  part rules/manufacturing.mod
