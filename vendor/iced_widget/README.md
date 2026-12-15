# Local iced_widget patch

This directory contains the published `iced_widget` 0.14.2 sources under the MIT license. Upstream
commit: `54abf81d13fec06d4d9ac754b03ce2c3313e8a1f` in <https://github.com/iced-rs/iced>.

The local patch changes scrollbar geometry in `src/scrollable.rs`:

- Keep both handles at least 28 logical pixels long when the rail permits.
- Cap the minimum at half the rail length for very small panels.
- Map offsets onto the remaining handle travel, including the final scroll position.
- Ignore empty handles and avoid division by zero during dragging.

All scrollable views use the file editor’s wheel and trackpad filter in `src/scroll_axis.rs`.
Vertical gestures ignore sideways drift. Shift with the wheel selects horizontal scrolling
immediately. Nested views can handle gestures that move along the other axis.

The published widget has a fixed two-pixel minimum and provides no public setting for handle length.
Cargo uses this directory through the root patch table. Application interaction tests verify
grabbing and dragging on both axes.

The patch also adds `text_editor::Content::with_editor`, a read-only layout inspection callback. The
editor gutter uses visible layout runs to align line numbers with text during scrolling. The public
content API otherwise exposes no visible-line positions. Application tests verify the gutter,
scrolling, and its visibility preference.

File editors can opt into vertical pixel scrolling. The widget follows pixel input directly and
eases wheel steps on redraw. The renderer supplies the pixel movement and checks for room to scroll
before the animation starts. The editor can also follow horizontal wheel input, including Shift with
a vertical wheel. The configured horizontal offset moves source text within the editor clip.

Text editors use the supplied drawing viewport for text and selection clipping. Inline hints use
that clip to draw text fragments in one shared layer.

Disabled text fields and multiline editors reject focus operations. Tab skips these controls. The
dialog interaction tests cover both widget types.

Toolbars can opt into keyboard hints with `Tooltip::show_on_focus`. One focus group shares a single
visible hint while the keyboard moves between icons. Pointer input restores normal hover timing. The
widget reads the focused control directly and never simulates a mouse movement.

On macOS, both text widgets use Command combinations for shortcuts and suppress their text. The
single-line field reads modifiers from each key press, including after focus changes.

Both text widgets accept printable Ctrl+Alt text from AltGr layouts before checking clipboard
shortcuts. The source editor and terminal share the same check. Control bytes and combinations
without text still reach their usual handlers.

The Markdown parser preserves the contents of indented code blocks. Upstream only collects code from
fenced blocks. QIWE uses the parser without its HTML output and command-line dependencies.

File editors can adopt an initialized native editor. QIWE supplies finite layout bounds before
loading source lines so glyph layout starts with the visible text.

Keep other source files identical to the published crate. Remove each patch when upstream provides
equivalent behavior.
