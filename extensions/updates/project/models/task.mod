model project.task "작업"
  field name text "작업 이름" required
  field project_id link project.project "프로젝트" required readonly on_delete refuse
  field bucket_id link project.bucket "집계 구간" required readonly on_delete refuse
  field assignee_id link res.users "담당자" required readonly on_delete refuse
  field seat_id link project.seat "담당 자리" readonly on_delete refuse
  field due_date date "마감일" indexed
  field priority choice "우선순위" required default normal
    low "낮음"
    normal "보통"
    high "높음"
    urgent "긴급"
  field state choice "상태" required tracked default planned no_copy
    planned "예정"
    running "진행 중"
    done "완료"
    cancelled "취소"
  field description multiline "작업 내용"
  field handover_note multiline "인계 메모" help "다음 담당자에게 전할 확인 사항을 적습니다."
  field parent_id link project.task "상위 작업" on_delete refuse
    limit project_id == this.project_id
  field child_ids lines project.task.parent_id "하위 작업"
  field dependency_ids lines project.dependency.task_id "선행 작업"
  field milestone_id link project.milestone "마일스톤" on_delete refuse
    limit project_id == this.project_id
  field time_ids lines project.time.task_id "시간 기록"
  field total_hours number(6) "작업 시간" = sum(each t in this.time_ids: t.hours)
  field finished yesno "끝남" = this.state in ("done", "cancelled")
  field done_unit integer "완료 수" readonly default 0
  field counted_unit integer "취소 제외 수" readonly default 1
  order "id desc"
  allow project.user read with project_id
  allow project.owner create, write where project_id.owner_id == me and project_id.company_id in my_companies

model project.dependency "선행 관계"
  field task_id link project.task "이 작업" required on_delete with
  field before_id link project.task "먼저 끝날 작업" required on_delete refuse
    limit project_id == this.task_id.project_id
  title before_id
  unique task_id, before_id "이미 연결한 선행 작업입니다."
  allow project.user read with task_id
  allow project.owner create, write, delete where task_id.project_id.owner_id == me and task_id.project_id.company_id in my_companies

