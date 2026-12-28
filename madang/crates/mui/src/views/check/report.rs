use super::Checker;
use crate::views::param::ParamKind;
use crate::views::report::ReportView;

impl Checker<'_> {
    pub(super) fn report(&mut self, view: &ReportView) {
        self.at(format!("보고서 {}", view.key));
        for text in view.problems.iter().cloned().chain(view.cursor.unused()) {
            self.problem(&text);
        }
        self.unique_ids("보고서", [view.key.as_str()].into_iter());
        self.stage(&view.stage);
        self.groups(&view.groups);
        self.params(&view.params);
        // The answers stand in the address of the report.
        let fits = |kind: &ParamKind| {
            !matches!(
                kind,
                ParamKind::Multiline
                    | ParamKind::Table(_)
                    | ParamKind::Download
                    | ParamKind::NewPassword
                    | ParamKind::CurrentPassword
            )
        };
        if !view.params.iter().all(|param| fits(&param.kind)) {
            self.problem("보고서에는 긴 글, 표, 파일, 비밀번호 입력을 쓸 수 없습니다.");
        }
    }
}
