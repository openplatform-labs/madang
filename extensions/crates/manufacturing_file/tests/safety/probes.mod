module probes "시험용 거래 검사"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "거래의 실행량과 반응 한도를 확인합니다."
  needs app_base

group probes.user "거래 시험 담당" includes base.user

model probes.job "시험 작업"
  field name text "이름" required
  field armed yesno "반응 시작" default no
  field touched yesno "쓰기 표시" default no
  field first_count integer "첫 수" default 0
  field second_count integer "둘째 수" default 0
  field line_ids lines probes.line.job_id "줄"
  allow probes.user read, create, write, delete

model probes.line "시험 줄"
  field name text "이름" required
  field job_id link probes.job "시험 작업" required on_delete with
  field number integer "수" default 1
  allow probes.user read, create, write, delete with job_id

button steps on probes.job "단계 시험" for probes.user where armed == no
  done "단계 시험이 끝났습니다."
  do
    set this.touched = yes
    for each a in this.line_ids
      for each b in this.line_ids
        for each c in this.line_ids
          for each d in this.line_ids
            require a.number + b.number + c.number + d.number > 0 else "시험 자료가 잘못되었습니다."

button calls on probes.job "호출 시험" for probes.user where armed == no
  done "호출 시험이 끝났습니다."
  do
    for each a in this.line_ids
      for each b in this.line_ids
        set this.touched = yes

react on probes.job when first_count
  if this.armed == yes
    set this.second_count = this.second_count + 1

react on probes.job when second_count
  if this.armed == yes
    set this.first_count = this.first_count + 1

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[{"id":"root","component":"Text","text":"거래의 실행량과 반응 한도를 확인합니다."}]}}
