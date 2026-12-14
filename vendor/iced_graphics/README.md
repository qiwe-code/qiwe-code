# Local iced_graphics patch

This directory contains the published `iced_graphics` 0.14.0 sources under the MIT license. Upstream
commit `3997291f318a8bc06fa522f5579836fb3feb94df` is available in <https://github.com/iced-rs/iced>.

The bundled Fira Sans font carries its [SIL Open Font License](fonts/FiraSans-OFL.txt).

The editor exposes vertical scrolling in logical pixels and lays out the new viewport immediately.
Its highlighter includes the last partially visible row after a fractional scroll. The viewport
stays within the document even when the first source line is still visible. It measures horizontal
overflow from laid-out rows and clamps the horizontal viewport offset. The rendering bounds, mouse
hit tests, selections, and the caret use that offset.

Syntax highlighting can discard the layout of an offscreen line. The editor keeps the caret outside
the viewport until it lays out that line again. Scrolling preserves the caret position.
