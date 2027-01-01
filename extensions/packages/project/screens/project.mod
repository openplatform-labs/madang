menu crm project "프로젝트"

list project.project "프로젝트" in project
  columns name, customer_id, owner_id, private, progress, total_hours
  filter mine "내가 책임진 프로젝트" where owner_id == me
  new "새 프로젝트"

list project.task "작업" in project
  columns name, project_id, assignee_id, start_date, due_date, priority, state, total_hours
  filter remaining "남은 작업" where state in ("planned", "running")
  filter mine "내 작업" where assignee_id == me
  filter overdue "마감 지난 작업" where due_date != empty and due_date < today and state in ("planned", "running")
  group state, project_id, assignee_id, due_date:month
  board state (running: start, done: complete, cancelled: cancel)
  card project_id, assignee_id, state, due_date
  gantt start_date to due_date by project_id
  calendar due_date

list project.time "시간 기록" in project
  columns name, task_id, employee_id, day, hours, note
  filter mine "내 시간 기록" where employee_id == me
  new "시간 기록 추가"

list project.milestone "마일스톤" in project
  columns name, project_id, due_date, state
  filter pending "미달성" where state == "planned"
  new "새 마일스톤"

list project.automation "자동화" in project
  columns name, scope_id, cause, when_state, does, is_on, problem
  filter mine "내가 만든 자동화" where author_id == me
  filter failed "내가 만든 자동화의 문제" where problem != empty and author_id == me
  todo failed
  new "새 자동화"

form project.project
  facts progress, total_hours
  next add_task
  related tasks "작업" project.task by project_id
  related milestones "마일스톤" project.milestone by project_id
  related times "시간 기록" project.time by task_id.project_id
  related automations "자동화" project.automation by scope_id
  section main "프로젝트": name, customer_id, job_id, owner_id, private, description
  section participants "참여자": participant_first_id, participant_second_id, participant_third_id, participant_fourth_id, participant_fifth_id, participant_sixth_id, participant_seventh_id, participant_eighth_id
  section progress "진행 현황": done_count, counted_count, progress, total_hours
  step this "프로젝트"
  step tasks "작업" task_ids
  step milestones "마일스톤" milestone_ids
  step automations "자동화" automation_ids

form project.task
  track state except cancelled
  facts due_date, total_hours
  next start, complete
  related children "하위 작업" project.task by parent_id
  related times "시간 기록" project.time by task_id
  section main "작업": name, project_id, assignee_id, start_date, due_date, priority, state, description
  section relations "작업 관계": parent_id, milestone_id, element_id
  table dependency_ids "먼저 끝나야 할 작업": before_id
  step this "작업"
  step child "하위 작업" child_ids
  step times "시간 기록" time_ids
  step milestone "마일스톤" milestone_id

form project.time
  section main "시간 기록": task_id, employee_id, day, hours, note

form project.milestone
  track state
  next achieve
  section main "마일스톤": name, project_id, due_date, state
  step this "마일스톤"
  step tasks "작업" task_ids

extend form job.job
  related project_tasks "팀의 작업" project.task by element_id.job_id

extend form job.element
  related project_tasks "팀의 작업" project.task by element_id
  section project_tasks "팀의 작업": project_task_ids_done, project_task_ids_all
  step project_tasks "팀의 작업" project_task_ids
