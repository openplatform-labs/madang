module project "프로젝트와 작업"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "고객 프로젝트의 작업과 마일스톤을 관리하고 투입 시간을 기록합니다."
  needs app_base
  reads res.users: name
  reads res.partner: name, company_id

group project.user "프로젝트 조회" includes base.user
group project.worker "작업 담당" includes project.user
group project.owner "프로젝트 책임" includes project.worker

model project.project "프로젝트"
  field name text "프로젝트 이름" required
  field company_id link res.company "회사" required readonly default my_company
  field customer_id link res.partner "고객" required on_delete refuse
    limit company_id == empty or company_id == this.company_id
  field owner_id link res.users "책임자" required readonly default me on_delete refuse
  field private yesno "비공개" default no help "책임자, 참여자, 작업 담당자만 이 프로젝트를 볼 수 있습니다."
  field description multiline "프로젝트 설명"
  # 권한 조건에서는 작업이나 참여자 목록을 순회할 수 없어 단일 연결을 사용합니다.
  field participant_first_id link res.users "참여자 1" on_delete clear
  field participant_second_id link res.users "참여자 2" on_delete clear
  field participant_third_id link res.users "참여자 3" on_delete clear
  field participant_fourth_id link res.users "참여자 4" on_delete clear
  field participant_fifth_id link res.users "참여자 5" on_delete clear
  field participant_sixth_id link res.users "참여자 6" on_delete clear
  field participant_seventh_id link res.users "참여자 7" on_delete clear
  field participant_eighth_id link res.users "참여자 8" on_delete clear
  field first_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field second_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field third_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field fourth_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field fifth_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field sixth_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field seventh_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field eighth_seat_id link project.seat "작업 담당" readonly on_delete refuse
  field task_ids lines project.task.project_id "작업"
  field milestone_ids lines project.milestone.project_id "마일스톤"
  field bucket_ids lines project.bucket.project_id "집계 구간"
  field done_count integer "완료 작업" = sum(each b in this.bucket_ids: b.done_count)
  field counted_count integer "취소 제외 작업" = sum(each b in this.bucket_ids: b.counted_count)
  field progress number(1) "진행률 (%)" = round(this.done_count * 100 / max(this.counted_count, 1), 0)
  field total_hours number(6) "프로젝트 시간" = sum(each b in this.bucket_ids: b.total_hours)
  order "id desc"
  allow project.user read where company_id in my_companies and (private == no or owner_id == me)
  allow project.owner create, write where company_id in my_companies and owner_id == me
  allow project.user read where company_id in my_companies and (participant_first_id == me or (first_seat_id.user_id == me and first_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_second_id == me or (second_seat_id.user_id == me and second_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_third_id == me or (third_seat_id.user_id == me and third_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_fourth_id == me or (fourth_seat_id.user_id == me and fourth_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_fifth_id == me or (fifth_seat_id.user_id == me and fifth_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_sixth_id == me or (sixth_seat_id.user_id == me and sixth_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_seventh_id == me or (seventh_seat_id.user_id == me and seventh_seat_id.used == yes))
  allow project.user read where company_id in my_companies and (participant_eighth_id == me or (eighth_seat_id.user_id == me and eighth_seat_id.used == yes))

# 집계 구간은 작업을 추가할 때 자동으로 열립니다. 각 구간에는 작업을 32건까지 넣습니다.
model project.bucket "작업 집계 구간"
  field name text "구간" readonly number "PG-"
  field project_id link project.project "프로젝트" required readonly on_delete refuse
  field task_ids lines project.task.bucket_id "작업"
  field size integer "작업 수" = count(this.task_ids)
  field done_count integer "완료 수" = sum(each t in this.task_ids: t.done_unit)
  field counted_count integer "취소 제외 수" = sum(each t in this.task_ids: t.counted_unit)
  field total_hours number(6) "시간" = sum(each t in this.task_ids: t.total_hours)
  allow project.user read with project_id
  allow project.owner create where project_id.owner_id == me and project_id.company_id in my_companies

# 빈 자리는 다음 담당자에게 다시 쓸 수 있습니다. 현재 작업이 있어야 열람 권한이 생깁니다.
model project.seat "작업 담당 자리"
  field name text "자리" readonly number "PS-"
  field project_id link project.project "프로젝트" required readonly on_delete refuse
  field user_id link res.users "담당자" required readonly on_delete refuse
  field slot integer "자리 번호" required readonly
  field task_ids lines project.task.seat_id "담당 작업"
  field used yesno "작업 있음" = count(this.task_ids) > 0
  unique project_id, slot "이 프로젝트에서 이미 쓰는 담당 자리입니다."
  allow project.user read with project_id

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

model project.time "시간 기록"
  field name text "기록 번호" readonly no_copy number "PT-"
  field task_id link project.task "작업" required on_delete refuse
  field employee_id link res.users "기록자" required readonly default me on_delete refuse
  field day date "작업일" required default today
  field hours number(6) "시간" required
  field note text "한 일"
  order "day desc, id desc"
  allow project.user read with task_id
  allow project.worker create, write, delete where employee_id == me and task_id.assignee_id == me and task_id.project_id.company_id in my_companies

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

menu crm project "프로젝트"

list project.project "프로젝트" in project
  columns name, customer_id, owner_id, private, progress, total_hours
  filter mine "내가 책임진 프로젝트" where owner_id == me
  new "새 프로젝트"

list project.task "작업" in project
  columns name, project_id, assignee_id, due_date, priority, state, total_hours
  filter remaining "남은 작업" where state in ("planned", "running")
  filter mine "내 작업" where assignee_id == me
  filter overdue "마감 지난 작업" where due_date != empty and due_date < today and state in ("planned", "running")

list project.time "시간 기록" in project
  columns name, task_id, employee_id, day, hours, note
  filter mine "내 시간 기록" where employee_id == me
  new "시간 기록 추가"

list project.milestone "마일스톤" in project
  columns name, project_id, due_date, state
  filter pending "미달성" where state == "planned"
  new "새 마일스톤"

form project.project
  facts progress, total_hours
  next add_task
  section main "프로젝트": name, customer_id, owner_id, private, description
  section participants "참여자": participant_first_id, participant_second_id, participant_third_id, participant_fourth_id, participant_fifth_id, participant_sixth_id, participant_seventh_id, participant_eighth_id
  section progress "진행 현황": done_count, counted_count, progress, total_hours
  step this "프로젝트"
  step tasks "작업" task_ids
  step milestones "마일스톤" milestone_ids

form project.task
  track state except cancelled
  facts due_date, total_hours
  next start, complete
  section main "작업": name, project_id, assignee_id, due_date, priority, state, description
  section relations "작업 관계": parent_id, milestone_id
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

guard on project.bucket when project_id, task_ids
  require count(this.task_ids) <= 32 else "이 집계 구간이 찼습니다. 프로젝트에서 새 작업을 추가하십시오."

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

button add_task on project.project "작업 추가" for project.owner where owner_id == me
  done "작업을 추가했습니다. 위의 작업 단계에서 열 수 있습니다."
  review "새 작업" confirm "작업 추가"
    ask title text "작업 이름" required
    ask due date "마감일"
  do
    let bucket = first(find project.bucket where project_id == this and size < 32 order "id")
    if bucket != empty
      create project.task (name: ask.title, project_id: this, bucket_id: bucket, assignee_id: this.owner_id, due_date: ask.due)
    else
      require count(this.bucket_ids) < 32 else "이 프로젝트의 집계 구간이 모두 찼습니다. 새 프로젝트를 사용하십시오."
      create project.bucket (project_id: this) as made
      create project.task (name: ask.title, project_id: this, bucket_id: made, assignee_id: this.owner_id, due_date: ask.due)

button assign on project.task "담당자 지정" for project.owner where project_id.owner_id == me
  done "작업 담당자를 바꿨습니다."
  review "작업 담당자 지정" confirm "담당자 지정"
    ask person link res.users "담당자" required
    watch this.assignee_id, this.project_id
  do
    if ask.person == this.project_id.owner_id
      set this.assignee_id = ask.person
      set this.seat_id = empty
    else
      let project = this.project_id
      let current = first(find project.seat where project_id == project and user_id == ask.person order "id")
      if current != empty
        set this.assignee_id = ask.person
        set this.seat_id = current
      else
        let spare = first(find project.seat where project_id == project and used == no order "id")
        if spare != empty
          set spare.user_id = ask.person
          set this.assignee_id = ask.person
          set this.seat_id = spare
        else
          if project.first_seat_id == empty
            create project.seat (project_id: project, user_id: ask.person, slot: 1) as made
            set project.first_seat_id = made
            set this.assignee_id = ask.person
            set this.seat_id = made
          else
            if project.second_seat_id == empty
              create project.seat (project_id: project, user_id: ask.person, slot: 2) as made
              set project.second_seat_id = made
              set this.assignee_id = ask.person
              set this.seat_id = made
            else
              if project.third_seat_id == empty
                create project.seat (project_id: project, user_id: ask.person, slot: 3) as made
                set project.third_seat_id = made
                set this.assignee_id = ask.person
                set this.seat_id = made
              else
                if project.fourth_seat_id == empty
                  create project.seat (project_id: project, user_id: ask.person, slot: 4) as made
                  set project.fourth_seat_id = made
                  set this.assignee_id = ask.person
                  set this.seat_id = made
                else
                  if project.fifth_seat_id == empty
                    create project.seat (project_id: project, user_id: ask.person, slot: 5) as made
                    set project.fifth_seat_id = made
                    set this.assignee_id = ask.person
                    set this.seat_id = made
                  else
                    if project.sixth_seat_id == empty
                      create project.seat (project_id: project, user_id: ask.person, slot: 6) as made
                      set project.sixth_seat_id = made
                      set this.assignee_id = ask.person
                      set this.seat_id = made
                    else
                      if project.seventh_seat_id == empty
                        create project.seat (project_id: project, user_id: ask.person, slot: 7) as made
                        set project.seventh_seat_id = made
                        set this.assignee_id = ask.person
                        set this.seat_id = made
                      else
                        if project.eighth_seat_id == empty
                          create project.seat (project_id: project, user_id: ask.person, slot: 8) as made
                          set project.eighth_seat_id = made
                          set this.assignee_id = ask.person
                          set this.seat_id = made
                        else
                          require no else "이 프로젝트에는 책임자 외 여덟 명이 이미 작업을 맡고 있습니다. 담당자가 줄어든 뒤 다시 지정하십시오."

button start on project.task "시작" for project.worker where state == "planned"
  done "작업을 시작했습니다."
  do
    require this.assignee_id == me or this.project_id.owner_id == me else "작업 담당자나 프로젝트 책임자만 이 작업을 시작할 수 있습니다."
    set this.state = "running"

button complete on project.task "완료" for project.worker where state in ("planned", "running")
  done "작업을 완료했습니다."
  do
    require this.assignee_id == me or this.project_id.owner_id == me else "작업 담당자나 프로젝트 책임자만 이 작업을 완료할 수 있습니다."
    set this.state = "done"

button cancel on project.task "취소" for project.worker where state in ("planned", "running")
  done "작업을 취소했습니다."
  do
    require this.assignee_id == me or this.project_id.owner_id == me else "작업 담당자나 프로젝트 책임자만 이 작업을 취소할 수 있습니다."
    set this.state = "cancelled"

button achieve on project.milestone "달성" for project.owner where project_id.owner_id == me and state == "planned"
  done "마일스톤을 달성으로 바꿨습니다."
  do
    set this.state = "achieved"

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro","steps"]},
    {"id":"intro","component":"Text","text":"고객과 함께하는 프로젝트에서 누가 무엇을 언제까지 할지 정하고, 진행률과 투입 시간을 한곳에서 확인합니다."},
    {"id":"steps","component":"Section","title":"쓰는 차례","columns":1,"children":["plan","work","record","share"]},
    {"id":"plan","component":"Field","label":"프로젝트와 작업을 만듭니다","value":"프로젝트에 고객을 정하고 작업을 추가합니다. 작업에서 담당자와 우선순위, 상위 작업, 선행 작업을 정할 수 있습니다."},
    {"id":"work","component":"Field","label":"남은 일을 확인합니다","value":"작업 목록에서 내 작업과 지난 마감을 찾습니다. 남은 선행 작업이나 하위 작업이 있으면 먼저 처리하십시오."},
    {"id":"record","component":"Field","label":"일한 시간을 적습니다","value":"시간 기록에 작업과 작업일, 투입 시간을 적습니다. 작업과 프로젝트에서 합계를, 마일스톤에서 달성 여부를 확인합니다."},
    {"id":"share","component":"Field","label":"공개 범위를 정합니다","value":"비공개로 두면 책임자, 참여자, 그 프로젝트의 작업 담당자에게만 목록과 양식이 보입니다."}
  ]}}
