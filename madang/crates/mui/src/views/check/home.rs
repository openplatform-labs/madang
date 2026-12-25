use super::Checker;
use crate::place::Place;
use crate::views::home::{Queue, StatSource};

impl Checker<'_> {
    pub(super) fn home(&mut self) {
        let views = self.views;
        self.at("오늘 화면".to_string());
        let queues = views.queues.iter().map(|queue| queue.id.as_str());
        self.unique_ids("할 일", queues);
        let stats = views.stats.iter().map(|stat| stat.id.as_str());
        self.unique_ids("지표", stats);
        for queue in &views.queues {
            self.at(format!("할 일 {}", queue.id));
            self.queue(queue);
        }
        for stat in &views.stats {
            self.at(format!("지표 {}", stat.id));
            self.groups(&stat.groups);
            self.stage(&stat.stage);
            if let StatSource::List { list, facets, sum } = &stat.source
                && let Some(model) = self.choice(list, facets)
                && let Some(sum) = sum
            {
                self.number(&model, sum);
            }
        }
        self.at("명령줄".to_string());
        let commands = views.commands.iter().map(|command| command.id.as_str());
        self.unique_ids("명령", commands);
        for command in &views.commands {
            self.at(format!("명령 {}", command.id));
            self.groups(&command.groups);
            self.location(&command.location);
        }
    }

    fn queue(&mut self, queue: &Queue) {
        self.groups(&queue.groups);
        let Some(model) = self.choice(&queue.list, &queue.facets) else {
            return;
        };
        self.order(&model, &queue.sort);
        self.fields_if_set(&model, &[&queue.second, &queue.owner]);
        if !queue.amount.is_empty() {
            self.number(&model, &queue.amount);
        }
        self.date_if_set(&model, &queue.due);
        for action in &queue.actions {
            self.action(&model, action);
        }
    }

    /// The model of a list, if the list and its facets are there.
    fn choice(&mut self, key: &str, facets: &[String]) -> Option<String> {
        let views = self.views;
        let Some(list) = views.lists.iter().find(|list| list.key == key) else {
            self.problem(&format!("{key} 목록이 없습니다."));
            return None;
        };
        for facet in facets {
            self.known_facet(list, facet);
        }
        self.registry
            .has_model(&list.model)
            .then(|| list.model.clone())
    }

    fn location(&mut self, location: &str) {
        let is_there = match Place::parse(location) {
            Ok(Place::Home) => true,
            Ok(Place::List(list)) => {
                let facets = list.query.facets.unwrap_or_default();
                self.choice(&list.key, &facets);
                true
            }
            Ok(Place::Form(form)) => self.views.forms.contains_key(&form.model),
            Ok(Place::Report(report)) => self.views.reports.iter().any(|it| it.key == report.key),
            Err(_) => false,
        };
        if !is_there {
            self.problem(&format!("{location} 화면이 없습니다."));
        }
    }
}
