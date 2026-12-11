# Iced and interface design

Follow these rules when [AGENTS.md](../../AGENTS.md) directs you here.

## Iced Architecture

Follow **The Elm Architecture** consistently.

Use the following concepts:

- **State:** Represents the current state of the UI.
- **Message:** Describes user actions and application events.
- **Update:** Processes messages and updates state.
- **View:** Declaratively describes the interface.
- **Task:** Handles asynchronous operations.
- **Subscription:** Handles ongoing event streams and subscriptions.

Rules:

1. Keep views declarative and free from business logic.
2. Do not perform blocking I/O inside UI update or rendering paths.
3. Use typed messages for state transitions.
4. Keep visual state near screens and components. Coordinate application-wide messages in `app`.
5. Delegate reusable operations to `application` when that layer exists. Keep data invariants and
   algorithms in `domain`.
6. Use `Task` for asynchronous operations and `Subscription` for ongoing event streams.
7. Do not store persistent domain data exclusively in UI state.
8. Keep UI-specific state separate from domain data.
9. Avoid unnecessary global application state.
10. Avoid rebuilding or recalculating expensive data when localized updates are sufficient.
11. Obtain every display text from i18n. Follow [the translation rules](i18n.md).
12. Keep technical details out of widgets. Follow
    [user-facing content rules](user-facing-content.md).

Use the Iced API idiomatically rather than forcing patterns from React, Redux, or other UI
frameworks into the project.

## UI, Design System & Animations

Build a consistent, maintainable design system.

### Application palette

Preserve the neutral appearance of the QIWE theme. QIWE's dark variant remains the default. Follow
[the window and graphics guide](../architecture.md#window-and-graphics) for current behavior.

| Role       | Color     | Intended use                           |
| ---------- | --------- | -------------------------------------- |
| Background | `#212121` | Workspace, headers, and settings       |
| Sidebar    | `#181818` | Navigation surfaces                    |
| Elevated   | `#2f2f2f` | Raised badges and controls             |
| Text       | `#ececec` | Primary readable text                  |
| Secondary  | `#b4b4b4` | Supporting text and secondary elements |
| Accent     | `#8bb4eb` | Blue interface accents                 |

These values describe the QIWE dark variant. Use `#fafafa` backgrounds and `#f0f0f0` navigation
surfaces in the light theme. Resolve semantic colors from the selected theme, including code and
Canvas content. Preserve document state when appearance changes. Invalidate cached drawing colors
when the theme changes.

Centralize colors in `ui/theme`. Do not duplicate hexadecimal values across screens. Do not derive
entity meaning from color alone. Keep foregrounds readable on each surface. Keep window and
workspace backgrounds opaque.

Centralize:

- Colors and semantic color tokens.
- Typography.
- Spacing.
- Border radii.
- Shadows and effects.
- Animation durations and easing.
- Reusable components.
- Light and dark themes.

Avoid hardcoded styling values scattered across features.

Prefer reusable, composable UI components.

Use the [shared Iced components](../architecture.md#shared-iced-components) in workspace and module
views. Apply the theme's field constructors, button roles, and dialog components directly.

Keep graph style presets in `ui/theme` when presets exist. Pass the selected style from workspace
state to the renderer. Add future presets through the same typed boundary. Keep style parameters
separate from stored relationships and coordinates.

For animations:

- Separate animation state from persistent domain state.
- Use time-based animation logic rather than frame-count assumptions.
- Avoid unnecessary redraws.
- Support smooth transitions, hover effects, and animated state changes.
- Profile performance-sensitive effects.
- Provide reduced-motion behavior where practical.

Use Iced's native rendering capabilities, custom widgets, and Canvas where appropriate.

Introduce custom GPU rendering only when necessary.

### Workspace panel transitions

- Use `ui/panel_slide` for every workspace panel that users can show or hide.
- Match the Spaces sidebar duration and easing. Slide toward the panel's docked edge when closing.
- Keep the panel content at full size and animate the viewport. Keep saved sizes and module state.
- Reverse from the current position when users change direction. Respect **Interface animations**
  and Reduce Motion where available.

### Dialog transitions

- Use the shared `ui/modal` component for dialog surfaces and transitions.
- Keep explicit dismissal actions pending until the exit transition finishes.
- Keep the interface animation preference available in General settings.

## Screen patterns

Start with the existing screen that serves the same task. Reuse its shared controls, theme styles,
and spacing constants. Keep the same order of headings, content, and actions.

### Settings screen

Use [Settings](../../src/ui/screens/settings.rs) for screens with several groups of preferences.

- Place grouped navigation on the left. Highlight the selected section with `theme::action`.
- Separate navigation from content with the shared vertical divider.
- Place the selected section title above a divider. Keep the title visible while the content
  scrolls.
- Group related preferences under short headings. Use `settings::setting` for each row. Put the name
  and optional description on the left. Align the control on the right.
- Use `SETTINGS_CONTENT_INSET`, `SETTINGS_CONTENT_WIDTH`, and `SETTINGS_CONTROL_WIDTH` for the
  standard layout. Keep labels and controls readable in narrow windows.
- Match the save behavior to the task. Use the Settings pattern for changes that save immediately.
  Keep an explicit Save action visible when the screen edits a draft.

### Workspace sidebar

Use [Spaces](../../src/ui/screens/workspace.rs) for a docked panel that helps users navigate the
workspace.

- Use the sidebar surface and separate it from the workspace with the shared divider.
- Keep the title on the left and compact `IconButton` actions on the right. Use tooltips that name
  the actions. Scroll the list below this header.
- Use compact, full-width rows. Highlight the active row with `theme::action`. Indent children
  beneath their group headings and show an expand control for collapsible groups.
- Show a short empty-state message where the rows would appear. Keep the relevant add action
  available in the header when the user can add an item.
- Use the shared resize widget for resizable panels. Follow the workspace panel transition rules
  above for panels that users can hide. Preserve the panel's width and selection when it reopens.

### Searchable list

Use [Search Everywhere](../../src/ui/screens/search_everywhere/mod.rs) for searchable lists whose
rows open an item or run an action.

- Put search above the results. If search has scopes, place compact scope controls above the field
  and highlight the active scope. Focus the field when opening a dedicated search.
- Keep the search field in place as results scroll. Match Search Everywhere's row height and gap
  with `SEARCH_ROW_HEIGHT` and `SEARCH_ROW_SPACING` for results with a single line of text.
- Put the item name first. Put context such as a path or space name in muted text. Group results
  under short headings when categories help users scan them.
- Distinguish the initial prompt from an empty result. Show a loading or error message in the
  results area when the search can be pending or fail.
- Highlight the selected result with `theme::search_result`. Let Up and Down move the selection. Let
  Enter activate the selected result. Use Escape to dismiss an overlay. Search Everywhere uses Tab
  to switch scopes.

### Form or confirmation dialog

Use [New space and Delete space](../../src/ui/screens/space_form.rs) for short forms and
confirmations over the workspace.

- Use `modal::content` for the title and content spacing. Use `modal::overlay` for a centered dialog
  and choose a maximum width that fits its content.
- Put the task title first. Add a short explanation when it helps the user decide or act. Place
  labels above fields with `theme::labeled_field`. Show validation messages beside their fields.
- Use `modal::actions` for the shared action row. Place Cancel before the main action on the right.
  Name the action after its effect, such as **Create space** or **Delete space**.
- Use `theme::primary` for the main action and `theme::danger` for a destructive confirmation.
  Disable submission while required input is invalid or the same action is pending.
- Let Escape follow the same dismissal behavior as Cancel. Use Tab and Shift+Tab to move between
  fields. For long forms, use `modal::bounded_overlay` to scroll the body and keep actions visible.

### Screen review

Check the new screen beside its reference in the running application. Resize the window and check
light and dark appearances. Verify keyboard focus, selection, and dismissal where applicable. Check
loading, empty, and error states when the screen has them. Review the layout in English, Russian,
and Spanish.
