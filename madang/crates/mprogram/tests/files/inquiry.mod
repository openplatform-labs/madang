module inquiry "문의"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "바깥에서 온 문의를 문서로 받고, 담당자가 답장을 보냅니다."
  needs app_base
  reads res.partner: email, name

group inquiry.user "문의 담당" includes base.user

model inquiry.request "문의"
  field name text "제목" required
  field sender text "보낸 사람" readonly
  field body multiline "내용" readonly
  field amount number(2) "바라는 금액"
  field day date "바라는 날"
  field is_urgent yesno "급함"
  field partner_id link res.partner "거래처"
  field company_id link res.company "회사" required default my_company
  field before_id link inquiry.request "앞의 문의" readonly on_delete clear
  field state choice "상태" default new
    new "새 문의"
    done "끝냄"
  order "id desc"
  allow inquiry.user read, create, write, delete where company_id in my_companies

talks inquiry.request for inquiry.user

sends inquiry.request to partner_id "답장 쓰기" for inquiry.user where state == "new"

receives inquiry.mail "메일로 온 문의" -> inquiry.request
  sender text required
  subject text
  body multiline
  amount number(2)
  day date
  is_urgent yesno
  do
    require not ask.subject == "받지 않음" else "받지 않는 제목입니다."
    let before = first(find inquiry.request where sender == ask.sender order "id desc")
    create inquiry.request (name: ask.subject, sender: ask.sender, body: ask.body, amount: ask.amount, day: ask.day, is_urgent: ask.is_urgent, partner_id: first(find res.partner where email == ask.sender)) as made
    if before != empty
      set made.before_id = before

menu crm inquiries "문의"

list inquiry.request "문의" in inquiries
  columns name, sender, partner_id, state
  new "새 문의"

form inquiry.request
  section main "문의": name, sender, partner_id, state, amount, day, is_urgent, before_id
  section text "내용": body
about
  {"version": "1.0", "createSurface": {
    "surfaceId": "about",
    "catalogId": "urn:madang:catalog:1",
    "components": [
      {"id": "root", "component": "Column", "children": ["what"]},
      {"id": "what", "component": "Text", "text": "메일 같은 바깥의 문의를 문서로 받고, 담당자가 답장을 씁니다."}
    ]}}
