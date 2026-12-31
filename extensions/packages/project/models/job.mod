# 수주 프로젝트의 작업마다 팀이 끝낸 것을 셉니다. 그 비율이 진척이 되는 것은 그 작업의 '진척 재는 법'이 '팀의 작업'일 때뿐입니다.
extend job.element
  field project_task_ids lines project.task.element_id "팀의 작업" readonly

counts project_task_ids of job.element
  done where state == "done"
  out where state == "cancelled"
