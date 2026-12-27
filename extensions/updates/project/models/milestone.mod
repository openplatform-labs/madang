model project.milestone "마일스톤"
  field name text "마일스톤 이름" required
  field project_id link project.project "프로젝트" required on_delete refuse
  field due_date date "목표일"
  field state choice "상태" required tracked default planned no_copy
    planned "예정"
    achieved "달성"
  field task_ids lines project.task.milestone_id "연결 작업"
  order "due_date, id"
  allow project.user read with project_id
  allow project.owner create, write where project_id.owner_id == me and project_id.company_id in my_companies
  allow project.owner delete where project_id.owner_id == me and project_id.company_id in my_companies and state == "planned"

