//! Keep the terminal runtime, interface, and shell adapter together.

mod search;
mod session;
mod state;
mod style;
mod view;

pub(crate) use state::{Event, Program, State, Status};
pub(crate) use view::{tab_menu, view};

/// Visit each physical row once, then restore the live terminal's scroll position.
fn visit_rows(
    screen: &mut vt100::Screen,
    mut visit: impl FnMut(&vt100::Screen, u16, u16, &str, bool),
) -> u16 {
    let viewport = screen.scrollback();
    screen.set_scrollback(usize::MAX);
    let history = screen.scrollback() as u16;
    let rows = screen.size().0;
    let mut first = 0;
    while first < history + rows {
        let page_start = first.min(history);
        screen.set_scrollback(usize::from(history - page_start));
        let skip = first - page_start;
        for (row, contents) in (skip..rows).zip(screen.rows(0, u16::MAX).skip(usize::from(skip))) {
            let end = !screen.row_wrapped(row) || first + 1 == history + rows;
            visit(screen, row, first, &contents, end);
            first += 1;
        }
    }
    screen.set_scrollback(viewport);
    history
}
