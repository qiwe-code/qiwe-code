use super::*;

#[test]
fn selection_follows_unchanged_text_after_inserted_lines_and_keeps_utf8_boundaries() {
    let old = "start\nсafé 🐢\nend\n";
    let new = "added\nstart\nсafé 🐢\nend\n";
    let cursor = Cursor {
        position: Position {
            line: 1,
            column: "сafé 🐢".len(),
        },
        selection: Some(Position {
            line: 1,
            column: "сafé ".len(),
        }),
    };
    let mapped = map_cursor(old, new, cursor);
    assert_eq!(
        mapped.position,
        Position {
            line: 2,
            column: cursor.position.column
        }
    );
    assert_eq!(
        mapped.selection,
        Some(Position {
            line: 2,
            column: "сafé ".len()
        })
    );
    let position = crate::domain::language::Position {
        line: 1,
        character: 7,
    };
    assert_eq!(
        map_source_position(old, new, position),
        Some(crate::domain::language::Position {
            line: 2,
            character: 7
        })
    );
}
