# 필드와 화면은 마당이 만듭니다. 여기에는 누가 정하는지만 적습니다.
model project.automation "자동화"
  order "id"
  private_names
  allow project.user read with scope_id
  allow project.owner create, write, delete where scope_id.owner_id == me and scope_id.company_id in my_companies

automates project.task by project.automation in project_id
  watch state, assignee_id
  people assignee_id, project_id.owner_id
