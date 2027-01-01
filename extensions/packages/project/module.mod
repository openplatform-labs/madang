module project "프로젝트와 작업"
  maker madang
  version 1.6.0
  language 1
  platform 1
  summary "프로젝트의 작업과 마일스톤을 관리하고 투입 시간을 기록합니다. 작업을 표, 보드, 간트, 달력으로 보고, 바뀌면 알리거나 할 일을 맡기게 정합니다. 회사마다 작업에 항목을 더할 수 있습니다. 프로젝트와 작업에 딸린 것이 몇 건인지 머리 아래에 보입니다. 수주 프로젝트에 이으면 끝낸 작업이 진척이 됩니다."
  needs app_base
  needs app_job
  reads res.users: name
  reads res.partner: name, company_id
  reads job.job: label, state, company_id
  reads job.element: label, job_id, is_leaf
  extends job.element
  extends job.job
  part models/project.mod
  part models/task.mod
  part models/time.mod
  part models/milestone.mod
  part models/job.mod
  part models/automation.mod
  part screens/project.mod
  part rules/checks.mod
  part rules/buttons.mod
