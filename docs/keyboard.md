# Keyboard coverage

Use the [workspace guide](workspace.md) for default shortcuts. This matrix tracks implementation and
verification separately. A shortcut that opens a panel covers entry only. Each panel also needs a
way to select content, activate controls and return to the previous task.

## Workspace and tools

| Surface                       | Current keyboard path                                                                                                    | Remaining checks and gaps                                                |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| Spaces and projects           | F6, arrows, Space, Enter, Shift+F10, pin, move, Alt+Shift+Up/Down, Tab, header selectors                                 | Check focus after moving multiple pinned projects                        |
| Project files                 | F6, arrows, Enter, Shift+F10, Tab in file dialogs                                                                        | Nested dialogs and focus after rename                                    |
| Uncommitted files             | F6, tree selection, toolbar arrows, Tab, grouping, history, author, Amend, submission and rollback review                | Native input methods and focus after a repository refresh                |
| Branches and history          | F6, log tabs, branch tools, filters, date ranges, menus, Tab in branch, batch and history dialogs                        | Output rows and focus during repository refresh                          |
| Repository selector           | Shift+F6 from the first workspace panel, arrows, Enter, search and branch actions                                        | Clipping on small screens                                                |
| Long commit lists             | Arrows, Page Up/Down, Home, End, automatic loading and retry                                                             | Check repeated keys during slow reads                                    |
| File history                  | Command/Ctrl+Shift+Y, action search, filtering, F6, Tab, revision paging, preview and affected files                     | Native shortcuts outside macOS                                           |
| Commit files                  | Arrows, Enter, file actions, view options, preview, details and change navigation                                        | Focus after switching comparisons                                        |
| Comparison                    | Change shortcuts, F6, Tab, arrows, Enter for tools and files                                                             | Focus after stage or restore                                             |
| Git operations and conflicts  | Header indicator, Actions, F6, file arrows, paging, Tab, review, refresh and Escape                                      | Check focus across live repository changes                               |
| Large file parts              | F6, Tab, Left/Right, Home, End, previous, next and refresh                                                               | Focus after reading changed files                                        |
| File tabs                     | Cycle, list, reorder, close, reopen and actions menu                                                                     | Check focus after closing the last tab                                   |
| Search everywhere             | Double Shift, Tab, Shift+Tab, arrows, Page Up/Down, Enter and Escape                                                     | Check return after the previous control disappears                       |
| Actions                       | Search by localized title, display active binding, Enter to run, Shift+Enter to repeat resizing                          | Extend context checks and cover additional menu actions                  |
| Text search                   | Find, replace, match shortcuts, Tab, result and preview navigation, window and pane sizing, F6 for pinned results        | Native focus recovery after switching projects and input methods         |
| Editor                        | F6, editing, save, formatting, history, completion, rename, usages, documentation links, popup navigation and call sites | Check system shortcuts and focus after delayed responses                 |
| Color picker                  | Shift+F10, Tab, slider arrows, numeric fields, swatches and confirmation                                                 | Verify on compact displays                                               |
| Project edit preview          | F6, file arrows, Enter, scroll keys, Tab, change and page arrows, cancel before apply                                    | Native review with each language service and file moves                  |
| Structure and bookmarks       | Filter, arrows, Enter to open, Space to fold or rename, Tab for actions, Escape to cancel                                | Return to editor after source navigation                                 |
| Problems and dependencies     | Filter, Up/Down, Enter, F2 and Shift+F2 for problems, Space for fixes, Tab for package controls                          | Focus after package installation                                         |
| Markdown, images and diagrams | F6, link traversal, copy, scroll, image zoom and reset, SVG view switching                                               | Native rendering and links across files                                  |
| Debugger and launches         | F6, Tab, configuration and frame arrows, local variables, watches, F8, F9, Shift+F8, Shift+F9, Stop, Escape              | Native adapter focus after switching files                               |
| Tests and build output        | F6, Tab, scroll keys, open failure, retry, mode selection, Stop, Close and Escape                                        | Native process cancellation on Windows and Linux                         |
| Terminal                      | F6 to tabs, Shift+F6 from shell, arrows, Tab, Shift+F10, search, history selection, Shift+Page Up/Down                   | Native shell profiles and platform clipboard integration                 |
| Docker                        | F6, context selector, resource types, filters, row menus, properties, divider arrows, log scrolling and pages            | Live context changes and operations on a running Docker engine           |
| Docker relationships          | Arrow navigation, pan, move, zoom, reset, open resource, refresh and return                                              | Native Alt shortcuts on Linux window managers                            |
| Docker operations             | Initial field focus, Tab through runtime settings, cancel-first confirmations, return to invoking control                | Native file picker and live submission errors                            |
| Pipelines                     | F6, filters, run and job trees, status popups, provider choice, retry, job actions and back                              | Job logs open on the provider site. Live job actions require permission. |
| Kubernetes                    | Module code exists outside the bundled catalog                                                                           | Verify availability before exposing actions                              |
| Deployment                    | Shortcuts, F6, remote tree, connection and transfer controls                                                             | Live server responses, native pickers and transfer focus                 |
| External modules              | F6, tab arrows, Enter, Tab, switches, checkboxes, fields and scrollable panels                                           | Module authors control panel updates and content                         |

## Windows and dialogs

| Surface                          | Current keyboard path                                                                                           | Remaining checks and gaps                               |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| Settings                         | Tab, arrows, Space, archive and package controls                                                                | Nested forms and focus after list changes               |
| Shortcut recording               | Enter, combination, Escape, Backspace, conflict owner, return to the command after editing                      | System-level shortcut interception on each platform     |
| Context menus                    | Shift+F10, arrows, Enter, Space and Escape                                                                      | Check every trigger, nested menus and focus restoration |
| Language servers                 | F6, search, filters, arrow keys, paging, detection, paths, guides, interpreter and build options                | Native file picker return on Windows and Linux          |
| Module settings                  | F6, arrows, activation, installation and removal, cancellation and focus return                                 | Native picker and signed installation on each platform  |
| Archive                          | F6, arrows, paging, Tab, restore, deletion confirmation and return focus                                        | Verify native focus rings at high zoom                  |
| New space and project            | Tab, form actions and Alt+Shift+Up/Down for folder order                                                        | File picker return and validation errors                |
| Authentication and confirmations | Tab, Shift+Tab, Enter, Space and Escape                                                                         | Browser return and focus after asynchronous changes     |
| Codex setup                      | Focus on Locate, Tab, Enter, Space, Escape, focus after cancelling the picker                                   | Native picker and installed application handoff         |
| Application menus and toolbar    | F10 on Windows, Command/Ctrl+F6 for toolbar, Alt+Shift+Up/Down to reorder, Shift+F10 for visibility             | Native Windows menu and focus checks                    |
| Panel sizes                      | Actions for Spaces, Files, Deployment, bottom tools, comparisons, Git columns, Bookmarks and Structure          | Compact windows and large text                          |
| Notifications and updates        | Command/Ctrl+Shift+8 for history, F6 for updates, Tab, scrolling, dismissal, download and installation controls | Installation handoff requires a packaged build          |

The Docker registry controls remain hidden by the module visibility flag. Keyboard support in its
forms does not enable the registry or establish an accessible path to it.

## Verification

The shortcut tests use physical keys with alternate layout characters. Search tests cover English,
Russian and Spanish. Iced simulation checks keyboard routing and translated layouts. It cannot
establish which combinations a desktop environment reserves. Native checks need separate sessions on
macOS, Windows and Linux.

On macOS, the isolated settings run used Command+Comma, F6 and arrows to reach Language servers.
Typing `go` filtered the list. Enter ran detection and focused Choose path. Command+period cancelled
the native picker and preserved that focus. Simulation covers 40 archived spaces, confirmation
cancellation and focus after restoring entries across groups.

Two local test modules ran in the right panel on macOS. F6 reached their tabs. Right and Enter
selected the second module. Tab, Enter and Space changed its counter and switch. The input accepted
text and cursor movement. Escape cancelled removal and restored focus to Remove. A third module in
the header received focus through Shift+F6. Tab revealed its input and accepted Cyrillic text. The
test used a temporary registry without installing or deleting a package.

On macOS, a temporary merge with six conflicts opened on the first file. F6 moved to the buttons.
Escape returned to the indicator. Enter reopened the list. End and Enter opened the last comparison.
The run left all conflicts unresolved. In Markdown, Tab revealed an offscreen link. Enter opened its
local SVG. F6 reached the image, and repeated zoom keys enlarged it. In a Rust file, Shift+F10 kept
the cursor inside the symbol. End, Up and Enter opened Rename. Command+F2 also opened it. The field
accepted Cyrillic text. Tab reached the buttons, and Escape left the file unchanged.

On macOS, Command+F6 reached the first vertical toolbar button. Down selected Uncommitted files.
Option+Shift+Down moved it below Dependencies. Option+Shift+Up restored the order. Shift+F10 opened
the visibility menu with the selected tool focused. Escape returned to the toolbar. In action
search, Shift+Enter widened the branches and files panels twice each without clearing the query.
Iced simulation exercised the Windows menu, including F10, menu switching and restoration of the
previous focus.

On macOS, a temporary shell printed numbered lines with Cyrillic and Chinese text. Shift+F6 and
Shift+F10 opened the tab menu. Enter opened the selected history snapshot. Shift+Page Up selected
output across two pages. Escape returned to the live process, which accepted the next Enter. In a
file with 115,000 lines, F6 reached **Next part**. Enter loaded line 4,097. Left and Space returned
to the first part.

Keep copy and select-all with the focused widget. Keep direct deployment actions outside general
search until the target and confirmation flow are visible. Never execute destructive operations
during a navigation test against a real project.
