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
  field material_count integer "원재료 줄 수" = count(this.material_ids)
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
