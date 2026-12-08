use super::*;

#[test]
fn pointer_and_caret_use_source_positions_across_hints_and_horizontal_scrolling() {
    let label = |kind, source_x, width| Label {
        kind,
        source_x,
        width,
        paragraph: Paragraph::default(),
    };
    let geometry = Geometry {
        rows: vec![Row {
            line: 5,
            y: 20.,
            height: 18.,
            labels: vec![
                label(Kind::Type, 12., 10.),
                label(Kind::Parameter, 12., 8.),
                label(Kind::Parameter, 30., 14.),
            ],
        }],
        pan: 4.,
    };
    for (display, source) in [
        (7., 11.),
        (8., 12.),
        (16., 12.),
        (24., 12.),
        (27., 13.),
        (46., 30.),
        (59., 31.),
    ] {
        assert_eq!(geometry.source(Point::new(display, 24.)).x, source);
    }
    for (display, kind) in [
        (7., None),
        (8., Some(Kind::Type)),
        (18., Some(Kind::Parameter)),
        (26., None),
        (44., Some(Kind::Parameter)),
        (58., None),
    ] {
        assert_eq!(geometry.hit(Point::new(display, 24.)).1, kind);
    }
    assert_eq!(geometry.hit(Point::new(18., 38.)).1, None);
    for source in [0., 11., 12., 18., 30., 45.] {
        let display = geometry.visual_x(5, source);
        assert_eq!(geometry.source(Point::new(display, 23.)).x, source);
    }
    assert_eq!(geometry.source(Point::new(18., 38.)).x, 22.);
    assert_eq!(geometry.visual_x(4, 22.), 18.);
}

#[test]
fn diagnostic_ranges_follow_source_fragments_without_underlining_hints() {
    let geometry = Geometry {
        rows: vec![Row {
            line: 5,
            y: 20.,
            height: 18.,
            labels: [(12., 10.), (22., 6.), (22., 4.), (32., 8.)]
                .map(|(source_x, width)| Label {
                    kind: Kind::Parameter,
                    source_x,
                    width,
                    paragraph: Paragraph::default(),
                })
                .into(),
        }],
        pan: 4.,
    };
    let area = Rectangle {
        x: 12.,
        y: 20.,
        width: 20.,
        height: 18.,
    };
    let mut parts = Vec::new();
    geometry.project_range(5, area, |part| parts.push(part));
    assert_eq!(
        parts,
        [
            Rectangle {
                x: 18.,
                width: 10.,
                ..area
            },
            Rectangle {
                x: 38.,
                width: 10.,
                ..area
            },
        ]
    );
    parts.clear();
    geometry.project_range(6, area, |part| parts.push(part));
    assert_eq!(parts, [Rectangle { x: 8., ..area }]);
}
