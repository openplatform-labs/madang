module project "프로젝트와 작업"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "고객 프로젝트의 작업과 마일스톤을 관리하고 투입 시간을 기록합니다."
  needs app_base
  reads res.users: name
  reads res.partner: name, company_id
  part models/project.mod
  part models/task.mod
  part models/time.mod
  part models/milestone.mod
  part screens/project.mod
  part rules/checks.mod
  part rules/buttons.mod
