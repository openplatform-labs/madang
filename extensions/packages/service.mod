module service "수리 접수"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "고객 창구의 수리 접수를 받아 담당자가 답을 쓰고 처리 결과를 남깁니다."
  needs app_base
  reads res.partner: email, company_id
  reads product.product: code, company_id

group service.user "수리 담당" includes base.user

model service.request "수리 접수"
  field name text "접수 번호" readonly no_copy number "SR{yy}-"
  field company_id link res.company "회사" required readonly default my_company
  field sender text "보낸 주소" readonly
  field subject text "제목" readonly
  field body multiline "접수 내용" readonly
  field is_verified yesno "주소 확인됨" readonly
  field product_code text "제품 코드" readonly indexed
  field serial text "일련번호" readonly indexed
  field comparable yesno "이전 접수 비교 가능" readonly
  field preferred_date date "고객이 바라는 날" readonly
  field is_urgent yesno "급한 접수" readonly
  field partner_id link res.partner "거래처" on_delete refuse
    limit company_id == empty or company_id == this.company_id
  field product_id link product.product "상품" on_delete refuse
    limit company_id == empty or company_id == this.company_id
  field before_id link service.request "앞 접수" readonly on_delete refuse
  field owner_id link res.users "담당자" readonly on_delete refuse
  field work_done multiline "한 일"
  field state choice "상태" readonly no_copy tracked default new
    new "새 접수"
    working "처리 중"
    done "끝냄"
    cancelled "취소"
  private_names
  order "id desc"
  allow service.user read, create, write where company_id in my_companies
  only read, create, write, delete where company_id in my_companies
  only write where state in ("new", "working")

menu crm service "수리"

list service.request "수리 접수" in service
  columns name, subject, product_code, serial, state, owner_id, is_urgent, preferred_date
  filter incoming "새 접수" where state == "new"
  filter mine "내가 맡은 접수" where owner_id == me
  filter urgent "급한 접수" where is_urgent
  filter overdue "바라는 날이 지난 접수" where preferred_date != empty and preferred_date < today and state in ("new", "working")

form service.request
  track state except cancelled
  next take_request, finish_request
  locked where state in ("done", "cancelled")
  warning "고객 창구에서 보낸 주소를 확인하지 않았습니다." where not is_verified
  section main "접수": name, subject, sender, is_verified, partner_id, is_urgent, preferred_date, company_id
  section item "수리할 제품": product_code, serial, product_id, before_id
  section details "접수 내용": body
  section work "처리 내용": owner_id, work_done
  step previous "앞 접수" before_id

button take_request on service.request "맡기" for service.user where state == "new"
  do
    set this.owner_id = me
    set this.state = "working"

button finish_request on service.request "끝내기" for service.user where state == "working"
  do
    require this.work_done != empty else "'한 일'을 적은 뒤 끝내십시오."
    set this.state = "done"

button cancel_request on service.request "접수 취소" for service.user where state in ("new", "working")
  review "이 접수를 취소하시겠습니까?" confirm "접수 취소"
  do
    set this.state = "cancelled"

talks service.request for service.user

sends service.request to partner_id "고객에게 답 쓰기" for service.user where state == "working"

receives service.portal "고객 창구의 수리 접수" -> service.request
  sender text required
  subject text
  body multiline
  is_verified yesno required
  product_code text
  serial text
  preferred_date date
  is_urgent yesno required
  product_code_changed yesno
  serial_changed yesno
  do
    let can_compare = ask.product_code != empty and ask.serial != empty and ask.product_code_changed != yes and ask.serial_changed != yes
    let earlier = first(find service.request where company_id == my_company and comparable == yes and product_code == ask.product_code and serial == ask.serial order "id desc")
    create service.request (company_id: my_company, sender: ask.sender, subject: ask.subject, body: ask.body, is_verified: ask.is_verified, product_code: ask.product_code, serial: ask.serial, preferred_date: ask.preferred_date, is_urgent: ask.is_urgent, comparable: can_compare) as received
    if can_compare and earlier != empty
      set received.before_id = earlier
    if ask.is_verified
      let first_partner = first(find res.partner where email == ask.sender and (company_id == empty or company_id == my_company) order "id asc")
      let last_partner = first(find res.partner where email == ask.sender and (company_id == empty or company_id == my_company) order "id desc")
      if first_partner != empty and first_partner == last_partner
        set received.partner_id = first_partner
    if ask.product_code != empty and ask.product_code_changed != yes
      let first_product = first(find product.product where code == ask.product_code and (company_id == empty or company_id == my_company) order "id asc")
      let last_product = first(find product.product where code == ask.product_code and (company_id == empty or company_id == my_company) order "id desc")
      if first_product != empty and first_product == last_product
        set received.product_id = first_product

about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["intro"]},
      {"id": "intro", "component": "Text", "text": "고객 창구에서 들어온 수리 접수를 맡아 고객에게 답합니다. 수리가 끝나면 한 일을 적고 접수를 닫습니다."}
    ]}}
