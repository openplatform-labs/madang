guard on project.bucket when project_id, task_ids
  require count(this.task_ids) <= 32 else "이 집계 구간이 찼습니다. 프로젝트에서 새 작업을 추가하십시오."

guard on project.task when element_id, element_id.is_leaf, project_id.job_id
  if this.element_id != empty
    require this.element_id.job_id == this.project_id.job_id else "'수주 작업'은 이 프로젝트에 이은 수주 프로젝트의 것이어야 합니다. 이은 작업이 있으면 '수주 프로젝트'를 바꾸기 전에 그 작업의 '수주 작업'을 비우십시오."
    require this.element_id.is_leaf else "팀의 작업이 이어진 수주 작업은 나눌 수 없습니다. 나란한 작업을 더하십시오."

guard on project.task when project_id, project_id.owner_id, bucket_id, bucket_id.project_id, assignee_id, seat_id, seat_id.project_id, seat_id.user_id, state, parent_id, parent_id.project_id, parent_id.parent_id, parent_id.state, milestone_id, milestone_id.project_id, milestone_id.state, dependency_ids, dependency_ids.before_id, dependency_ids.before_id.state, child_ids, child_ids.state
  require this.bucket_id.project_id == this.project_id else "작업과 집계 구간은 같은 프로젝트에 있어야 합니다."
  if this.seat_id == empty
    require this.assignee_id == this.project_id.owner_id else "'담당자'는 작업의 담당자 지정 버튼에서 정하십시오."
  else
    require this.seat_id.project_id == this.project_id and this.seat_id.user_id == this.assignee_id else "'담당자'는 작업의 담당자 지정 버튼에서 정하십시오."
  if this.parent_id != empty
    require this.parent_id != this else "'상위 작업'으로 자기 자신을 고를 수 없습니다."
    require this.parent_id.project_id == this.project_id else "'상위 작업'은 같은 프로젝트에서 고르십시오."
    require this.parent_id.parent_id != this else "'상위 작업'과 서로의 하위 작업이 될 수 없습니다."
    require this.parent_id.state != "done" or this.finished else "하위 작업이 남아 있으면 상위 작업을 완료 상태로 둘 수 없습니다. 하위 작업을 완료하거나 취소하십시오. 하위 작업을 추가하거나 다시 열어야 한다면 상위 작업을 먼저 진행 중으로 바꾸십시오."
  if this.milestone_id != empty
    require this.milestone_id.project_id == this.project_id else "'마일스톤'은 같은 프로젝트에서 고르십시오."
    require this.milestone_id.state != "achieved" or this.finished else "남은 작업이 연결된 마일스톤은 달성 상태로 둘 수 없습니다. 남은 작업을 완료하거나 취소하십시오. 작업을 추가하거나 다시 열어야 한다면 마일스톤을 먼저 예정으로 바꾸십시오."
  if this.state == "done"
    let open_dependency = first(find project.dependency where task_id == this and before_id.state in ("planned", "running"))
    require open_dependency == empty else "선행 작업이 남아 있으면 이를 기다리는 작업을 완료 상태로 둘 수 없습니다. 선행 작업을 완료하거나 취소하십시오. 선행 작업을 추가하거나 다시 열어야 한다면 이를 기다리는 작업을 먼저 진행 중으로 바꾸십시오."
    let open_child = first(find project.task where parent_id == this and state in ("planned", "running"))
    require open_child == empty else "하위 작업이 남아 있으면 상위 작업을 완료 상태로 둘 수 없습니다. 하위 작업을 완료하거나 취소하십시오. 하위 작업을 추가하거나 다시 열어야 한다면 상위 작업을 먼저 진행 중으로 바꾸십시오."

guard on project.task when start_date, due_date
  if this.start_date != empty and this.due_date != empty
    require this.start_date <= this.due_date else "'마감일'은 시작일보다 앞설 수 없습니다."

guard on project.dependency when task_id, before_id, task_id.project_id, before_id.project_id, before_id.state, task_id.state
  require this.task_id != this.before_id else "'먼저 끝날 작업'으로 자기 자신을 고를 수 없습니다."
  require this.task_id.project_id == this.before_id.project_id else "'먼저 끝날 작업'은 같은 프로젝트에서 고르십시오."
  let reverse = first(find project.dependency where task_id == this.before_id and before_id == this.task_id)
  require reverse == empty else "두 작업이 서로의 완료를 기다릴 수 없습니다."
  require this.task_id.state != "done" or this.before_id.finished else "선행 작업이 남아 있으면 이를 기다리는 작업을 완료 상태로 둘 수 없습니다. 선행 작업을 완료하거나 취소하십시오. 선행 작업을 추가하거나 다시 열어야 한다면 이를 기다리는 작업을 먼저 진행 중으로 바꾸십시오."

guard on project.milestone when state, task_ids, task_ids.state, project_id
  if this.state == "achieved"
    let remaining = first(find project.task where milestone_id == this and state in ("planned", "running"))
    require remaining == empty else "남은 작업이 연결된 마일스톤은 달성 상태로 둘 수 없습니다. 남은 작업을 완료하거나 취소하십시오. 작업을 추가하거나 다시 열어야 한다면 마일스톤을 먼저 예정으로 바꾸십시오."

react on project.task when state
  if this.state == "done"
    set this.done_unit = 1
  else
    set this.done_unit = 0
  if this.state == "cancelled"
    set this.counted_unit = 0
  else
    set this.counted_unit = 1

guard on project.task when state, done_unit, counted_unit
  require (this.state == "done" and this.done_unit == 1) or (this.state != "done" and this.done_unit == 0) else "새 작업은 예정 상태로 만든 뒤 완료 처리하십시오."
  require (this.state == "cancelled" and this.counted_unit == 0) or (this.state != "cancelled" and this.counted_unit == 1) else "새 작업은 예정 상태로 만든 뒤 취소 처리하십시오."

guard on project.time when hours
  require this.hours > 0 else "'시간'은 0보다 커야 합니다."

