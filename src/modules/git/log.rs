//! Navigation shared by Git panel tabs and editor logs.
use iced::Point;

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Tools(u64, Point, usize),
    Tool(u64, Box<super::Event>),
    Panel(u64, Panel),
    HistoryAt(std::path::PathBuf, String, String),
    CancelRevert,
    ApplyRevert,
    Reverted(u64, u64, bool),
    New,
    Editor,
    History,
    Select(u64),
    Close(u64),
    Menu(Option<Point>),
}

#[derive(Clone, Debug)]
pub(crate) enum Panel {
    Menu(Point),
    Group,
    Details,
    Preview,
    Expand(bool),
    History,
    Revert,
    Select(usize),
    Metadata(u64, u64, String, String),
    Patch(u64, u64, usize, Result<String, crate::domain::Failure>),
}
#[derive(Default)]
pub(crate) struct Files {
    pub commit: Option<crate::domain::repository::Commit>,
    pub selected: Option<usize>,
    pub flat: bool,
    pub hide_details: bool,
    pub preview: bool,
    pub email: String,
    pub branches: String,
    pub patch: String,
}
