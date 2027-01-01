//! The fixed words of the catalog.

use super::value::Wire;
use mbase::Json;

macro_rules! words {
    ($($(#[$doc:meta])* $name:ident { $first:ident = $first_word:literal $(, $case:ident = $word:literal)* $(,)? })*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
            pub enum $name {
                #[default]
                $first,
                $($case),*
            }

            impl $name {
                pub fn as_str(&self) -> &'static str {
                    match self {
                        $name::$first => $first_word,
                        $($name::$case => $word),*
                    }
                }

                pub fn parse(text: &str) -> Option<$name> {
                    match text {
                        $first_word => Some($name::$first),
                        $($word => Some($name::$case),)*
                        _ => None,
                    }
                }
            }

            impl Wire for $name {
                fn json(&self) -> Json {
                    Json::from(self.as_str())
                }
            }
        )*
    };
}

words! {
    /// What the browser asks for. The context of each is described at `Event`.
    ActionName {
        NavOpen = "nav.open",
        ListQuery = "list.query",
        ListOpen = "list.open",
        ListView = "list.view",
        FormEdit = "form.edit",
        FormChange = "form.change",
        FormSave = "form.save",
        FormDiscard = "form.discard",
        FormNew = "form.new",
        RecordAction = "record.action",
        BoardMove = "board.move",
        DaysMove = "days.move",
        DialogSubmit = "dialog.submit",
        DialogClose = "dialog.close",
        CommandRun = "command.run",
        LogPost = "log.post",
        MessageSettle = "message.settle",
        TodoNew = "todo.new",
        TodoClose = "todo.close",
        FollowSet = "follow.set",
        RelatedOpen = "related.open",
        NewsSeen = "news.seen",
        DraftAsk = "draft.ask",
        DraftDrop = "draft.drop",
        AuthLogin = "auth.login",
        AuthLogout = "auth.logout",
    }
    SurfaceId { Main = "main", Shell = "shell", Dialog = "dialog" }
    /// The color of a state. It never stands without words.
    Tone { Neutral = "neutral", Info = "info", Good = "good", Warn = "warn", Bad = "bad" }
    StageIcon {
        Today = "today",
        Lead = "lead",
        Sale = "sale",
        Purchase = "purchase",
        Stock = "stock",
        Ledger = "ledger",
        Base = "base",
        Users = "users",
        Sync = "sync",
        Company = "company",
        Module = "module",
    }
    /// The icon on a button.
    Icon {
        Check = "check",
        Plus = "plus",
        Edit = "edit",
        Copy = "copy",
        Trash = "trash",
        Close = "close",
        Refresh = "refresh",
        Lock = "lock",
        Send = "send",
        Archive = "archive",
        Link = "link",
        Truck = "truck",
        Money = "money",
        Undo = "undo",
    }
    /// `Primary` is for one button of a screen at most.
    Variant { Default = "default", Primary = "primary", Danger = "danger", Quiet = "quiet" }
    /// How a list is shown.
    Mode { Table = "table", Board = "board", Chart = "chart", Gantt = "gantt", Calendar = "calendar" }
    ChartKind { Bar = "bar", Line = "line", Donut = "donut" }
    DialogSize { Medium = "medium", Small = "small", Large = "large" }
    /// How a value that can't be edited is shown.
    FieldKind { Text = "text", Number = "number", Multiline = "multiline" }
    InputKind {
        Text = "text",
        Multiline = "multiline",
        Number = "number",
        Money = "money",
        Date = "date",
        DateTime = "datetime",
        Select = "select",
        Check = "check",
        Email = "email",
        Tel = "tel",
        Password = "password",
        CurrentPassword = "currentPassword",
        File = "file",
        Download = "download",
    }
    /// The column of a table.
    CellKind {
        Text = "text",
        Number = "number",
        Money = "money",
        Date = "date",
        Badge = "badge",
        Check = "check",
    }
    /// The column of a table of lines.
    LineCellKind {
        Text = "text",
        Number = "number",
        Money = "money",
        Select = "select",
        Record = "record",
        Records = "records",
        Check = "check",
    }
    LineKind { Item = "item", Section = "section", Note = "note" }
    Width { Normal = "normal", Narrow = "narrow", Wide = "wide" }
    StepStatus { Todo = "todo", Active = "active", Done = "done" }
    TotalKind { Plain = "plain", Total = "total", Due = "due" }
    /// The last two are what was said with people outside.
    EntryKind {
        System = "system",
        Change = "change",
        Note = "note",
        Received = "received",
        Sent = "sent",
    }
    CommandKind { Record = "record", Go = "go", New = "new" }
    Align { Stretch = "stretch", Start = "start", Center = "center", End = "end" }
    Justify {
        Start = "start",
        Center = "center",
        End = "end",
        SpaceBetween = "spaceBetween",
    }
    TextVariant { Body = "body", Caption = "caption" }
}
