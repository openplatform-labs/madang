group project.user "프로젝트 조회" includes base.user
group project.worker "작업 담당" includes project.user
group project.owner "프로젝트 책임" includes project.worker

model project.project "프로젝트"
  field name text "프로젝트 이름" required
  field company_id link res.company "회사" required readonly default my_company
  field customer_id link res.partner "고객" required on_delete refuse
    limit company_id == empty or company_id == this.company_id
  field owner_id link res.users "책임자" required readonly default me on_delete refuse
  field job_id link job.job "수주 프로젝트" on_delete refuse
    limit state == "open" and company_id == this.company_id
    help "이 프로젝트의 작업을 수주 프로젝트의 작업에 이을 때 고릅니다. 볼 수 있는 것만 고를 수 있습니다. 회사 안의 일이면 비워 둡니다."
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
  field automation_ids lines project.automation.scope_id "자동화"
  field bucket_ids lines project.bucket.project_id "집계 구간"
  field done_count integer "완료 작업" = sum(each b in this.bucket_ids: b.done_count)
  field counted_count integer "취소 제외 작업" = sum(each b in this.bucket_ids: b.counted_count)
  field progress number(1) "진행률 (%)" = round(this.done_count * 100 / max(this.counted_count, 1), 0)
  field total_hours number(6) "프로젝트 시간" = sum(each b in this.bucket_ids: b.total_hours)
  order "id desc"
  private_names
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

