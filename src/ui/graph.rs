use super::theme;
use crate::domain::repository::GraphRow;
use crate::ui::theme::iced;

use iced::{
    Element, Point, Rectangle, Renderer, Theme, mouse,
    widget::canvas::{self, Frame, Geometry, Path, Stroke},
};

fn lane_x(lane: usize) -> f32 {
    12. + lane as f32 * 12.
}

pub(crate) fn width(row: &GraphRow, trailing: f32) -> f32 {
    let rightmost = row
        .incoming
        .iter()
        .chain(&row.outgoing)
        .fold(row.lane, |lane, &(from, to)| lane.max(from).max(to));
    lane_x(rightmost) + trailing
}

pub(crate) fn view<'a, Message: 'a>(
    row: &'a GraphRow,
    width: f32,
    short: bool,
) -> Element<'a, Message> {
    canvas::Canvas::new(Graph(row, short))
        .width(width)
        .height(theme::COMMIT_ROW_HEIGHT)
        .into()
}

struct Graph<'a>(&'a GraphRow, bool);
impl<Message> canvas::Program<Message, Theme> for Graph<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let middle = bounds.height / 2.;
        let colors = [
            theme::BLUE.resolve(theme),
            theme::GREEN.resolve(theme),
            theme::YELLOW.resolve(theme),
            theme::PURPLE.resolve(theme),
            theme::PINK.resolve(theme),
        ];
        for &(from, to) in &self.0.incoming {
            if self.1 && to != self.0.lane {
                continue;
            }
            frame.stroke(
                &Path::line(Point::new(lane_x(from), 0.), Point::new(lane_x(to), middle)),
                Stroke::default()
                    .with_width(1.4)
                    .with_color(colors[from % colors.len()]),
            );
        }
        for &(from, to) in &self.0.outgoing {
            if self.1 && from != self.0.lane {
                continue;
            }
            frame.stroke(
                &Path::line(
                    Point::new(lane_x(from), middle),
                    Point::new(lane_x(to), bounds.height),
                ),
                Stroke::default()
                    .with_width(1.4)
                    .with_color(colors[to % colors.len()]),
            );
        }
        frame.fill(
            &Path::circle(Point::new(lane_x(self.0.lane), middle), 3.7),
            colors[self.0.lane % colors.len()],
        );
        vec![frame.into_geometry()]
    }
}
