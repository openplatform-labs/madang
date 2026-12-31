button add_task on project.project "작업 추가" for project.owner where owner_id == me
  done "작업을 추가했습니다. 위의 작업 단계에서 열 수 있습니다."
  review "새 작업" confirm "작업 추가"
    ask title text "작업 이름" required
    ask due date "마감일"
    ask element link job.element "수주 작업"
  do
    let bucket = first(find project.bucket where project_id == this and size < 32 order "id")
    if bucket != empty
      create project.task (name: ask.title, project_id: this, bucket_id: bucket, assignee_id: this.owner_id, due_date: ask.due, element_id: ask.element)
    else
      require count(this.bucket_ids) < 32 else "이 프로젝트의 집계 구간이 모두 찼습니다. 새 프로젝트를 사용하십시오."
      create project.bucket (project_id: this) as made
      create project.task (name: ask.title, project_id: this, bucket_id: made, assignee_id: this.owner_id, due_date: ask.due, element_id: ask.element)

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

