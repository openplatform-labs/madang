module inquiry "메일 문의"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "메일로 온 문의를 담당자가 확인하고 기존 견적에 잇습니다."
  needs app_base, app_sale
  reads res.partner: email, company_id
  reads sale.order: company_id, partner_id

group inquiry.user "문의 담당" includes base.user

model inquiry.request "메일 문의"
  field name text "제목" required default "(제목 없음)"
  field sender text "보낸 주소" readonly no_copy
  field is_verified yesno "보낸 주소 확인됨" readonly no_copy default no
  field company_id link res.company "회사" required default my_company
  field owner_id link res.users "담당자" tracked
  field partner_id link res.partner "거래처" tracked on_delete clear
    limit company_id == empty or company_id == this.company_id
  field order_id link sale.order "견적" tracked on_delete clear
    limit company_id == this.company_id
  field state choice "상태" tracked default new
    new "새 문의"
    working "진행"
    done "끝냄"
  private_names
  order "id desc"
  allow inquiry.user read, create, write where company_id in my_companies

menu crm inquiries "메일 문의"

list inquiry.request "메일 문의" in inquiries
  columns name, sender, is_verified, partner_id, owner_id, state
  filter fresh "새 문의" where state == "new"
  filter mine "내 문의" where owner_id == me
  todo fresh
  new "새 문의"

form inquiry.request
  track state
  section main "문의": name, sender, is_verified, state, owner_id, company_id, partner_id, order_id
  step quotation "견적" order_id
  warning "메일 서버가 보낸 주소를 확인하지 못했습니다." where sender != empty and is_verified == no

guard on inquiry.request when company_id, partner_id, partner_id.company_id, order_id, order_id.company_id, order_id.partner_id
  if this.partner_id != empty
    require this.partner_id.company_id == empty or this.partner_id.company_id == this.company_id else "'거래처'는 문의 회사에서 쓸 수 있어야 합니다."
  if this.order_id != empty
    require this.order_id.company_id == this.company_id else "'견적'은 문의와 같은 회사의 것이어야 합니다."
    require this.partner_id == empty or this.order_id.partner_id == this.partner_id else "'견적'은 문의와 같은 거래처의 것이어야 합니다."

talks inquiry.request for inquiry.user

sends inquiry.request to partner_id "메일 쓰기" for inquiry.user where state != "done"

receives inquiry.mail "메일로 온 문의" -> inquiry.request
  sender text required
  subject text
  body multiline
  is_verified yesno required
  do
    create inquiry.request (sender: ask.sender, is_verified: ask.is_verified) as made
    if ask.subject != empty
      set made.name = ask.subject
    if ask.is_verified
      let customer = first(find res.partner where email == ask.sender and (company_id == empty or company_id == my_company) order "id")
      if customer != empty
        let last = first(find res.partner where email == ask.sender and (company_id == empty or company_id == my_company) order "id desc")
        if customer == last
          set made.partner_id = customer

about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["what", "how", "where"]},
      {"id": "what", "component": "Text", "text": "고객의 메일을 문의로 받고 원문에서 읽은 글을 문의의 대화에 남깁니다."},
      {"id": "how", "component": "Text", "text": "새 문의의 담당자를 정하고, 거래처를 확인한 뒤 같은 회사의 기존 견적을 잇습니다."},
      {"id": "where", "component": "Text", "text": "문의에서 고객에게 글을 쓰거나, 연결된 견적을 열어 판매의 보내기 기능을 씁니다."}
    ]}}
