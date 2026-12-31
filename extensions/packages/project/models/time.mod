model project.time "시간 기록"
  field name text "기록 번호" readonly no_copy number "PT-"
  field task_id link project.task "작업" required on_delete refuse
  field employee_id link res.users "기록자" required readonly default me on_delete refuse
  field day date "작업일" required default today
  field hours number(6) "시간" required
  field note text "한 일"
  order "day desc, id desc"
  private_names
  allow project.user read with task_id
  allow project.worker create, write, delete where employee_id == me and task_id.assignee_id == me and task_id.project_id.company_id in my_companies

