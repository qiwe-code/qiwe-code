# Keyboard coverage

Use the [workspace guide](workspace.md) for default shortcuts. This matrix tracks implementation and
verification separately. A shortcut that opens a panel covers entry only. Each panel also needs a
way to select content, activate controls and return to the previous task.

## Workspace and tools

| Surface                       | Current keyboard path                                                                                                      | Verification and limits                                                                          |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Spaces and projects           | F6, arrows, Space, Enter, Shift+F10, pin, move, Alt+Shift+Up/Down, Tab, header selectors                                   | Both sidebar views retain focus during pinned project moves                                      |
| Project files                 | F6, arrows, Enter, Shift+F10, Tab, reveal the open file, retry a failed read                                               | Tests cover cancellation, long paths, rename below the viewport and late indexing                |
| Uncommitted files             | F6, tree arrows, Space on files and folders, toolbar, grouping, history, author, Amend, submit and rollback review         | Refresh keeps the file or selects the nearest row. An empty list focuses Refresh.                |
| Branches and history          | F6, log tabs, Space for branch selection, date filters, menus, batch forms, scrollable output, Escape during history reads | Tests cover inserted and removed commits, empty branches and paged output                        |
| Repository selector           | Shift+F6 from the first workspace panel, arrows, Enter, search and branch actions                                          | Tests cover 40 long repository names at 970×420 in all three languages                           |
| Long commit lists             | Arrows, Page Up/Down, Home, End, automatic loading and retry                                                               | Tests cover pending reads, retry and preserving the selected row when appending pages            |
| File history                  | Command/Ctrl+Shift+Y, action search, filters, F6, Tab, revision paging, scrollable details, preview, affected files        | Tests cover a late preview. Native shortcuts need Windows and Linux.                             |
| Commit files                  | Arrows, Enter, file actions, view options, preview, details and change navigation                                          | The file menu keeps focus across loading, read errors and switching comparisons                  |
| Comparison                    | Change shortcuts, F6, Tab, arrows, Enter for tools and files                                                               | Tests check that pending stage and restore actions cannot run twice                              |
| Git operations and conflicts  | Header indicator, Actions, F6, file arrows, paging, Tab, review, refresh and Escape                                        | The macOS run used a temporary repository with six unresolved conflicts                          |
| Large file parts              | F6, Tab, Left/Right, Home, End, previous, next and refresh                                                                 | Refreshing a shortened file keeps focus on Refresh and resets the part history                   |
| File tabs                     | Cycle, list, reorder, close, reopen and actions menu                                                                       | After the last tab closes, focus returns to the project tree or empty workspace                  |
| Search everywhere             | Double Shift, Tab, Shift+Tab, arrows, Home and End on empty input, Page Up/Down, Enter, Escape                             | Tests cover a removed row, nested search and scrolling at 540×360                                |
| Actions                       | Find a command by name or shortcut, open a settings section, create a space, add a project, repeat resizing                | Tests cover empty workspaces, reassigned keys, disabled modules and nested forms                 |
| Text search                   | Find, replace, match shortcuts, Tab, result and preview navigation, window and pane sizing, F6 for pinned results          | Native focus recovery after switching projects and input methods                                 |
| Editor                        | F6, editing, save, formatting, history, completion, rename, usages, documentation links, popup navigation and call sites   | Switching tabs invalidates late completions. Desktop shortcut interception varies by system.     |
| Color picker                  | Shift+F10, Tab, slider arrows, numeric fields, swatches and confirmation                                                   | Tests cover all fields and swatches at 540×360 in all three languages                            |
| NestJS generator              | Shift+F10, New, arrow keys, switches, flag suggestions, preview and cancellation                                           | Tests use a local fixture without executing the CLI                                              |
| Project edit preview          | F6, file arrows, Enter, scroll keys, Tab, change and page arrows, cancel before apply                                      | Native review with each language service and file moves                                          |
| Structure and bookmarks       | Filter, arrows, Enter to open, Space to fold or rename, Tab for actions, Escape to cancel                                  | Tests follow source locations into editor tabs and rendered Markdown                             |
| Problems and dependencies     | Filter, Up/Down, Enter, F2 and Shift+F2 for problems, Space for fixes, Tab for package controls                            | Simulated package completion preserves focus in another control and waits for refresh on close   |
| Markdown, images and diagrams | F6, link traversal, copy, scroll, image zoom and reset, SVG view switching                                                 | The macOS run followed a local Markdown link to an SVG and tested zoom                           |
| Debugger and launches         | F6, Tab, configuration and frame arrows, local variables, watches, F8, F9, Shift+F8, Shift+F9, Stop, Escape                | Native adapter focus after switching files                                                       |
| Tests and build output        | F6, Tab, scroll keys, open failure, retry, mode selection, Stop, Close and Escape                                          | Native process cancellation on Windows and Linux                                                 |
| Terminal                      | F6 to tabs, Shift+F6 from shell, arrows, Tab, Shift+F10, search, history selection, Shift+Page Up/Down                     | Tests cover shell control bytes, custom F6 and AltGr. Native clipboard behavior varies by shell. |
| Docker                        | F6, context selector, resource types, filters, row menus, properties, divider arrows, log scrolling and pages              | Live context changes and operations on a running Docker engine                                   |
| Docker relationships          | Arrow navigation, pan, move, zoom, reset, open resource, refresh and return                                                | Native Alt shortcuts on Linux window managers                                                    |
| Docker operations             | Initial field focus, Tab through runtime settings, cancel-first confirmations, return to invoking control                  | Native file picker and live submission errors                                                    |
| Pipelines                     | F6, provider choice, filters, run and job trees, status popups, retry, actions, Escape while loading                       | Simulated results cover refresh. Live operations require access to a provider.                   |
| Kubernetes                    | The bundled module catalog excludes this implementation                                                                    | Users cannot enable this module in this build                                                    |
| Deployment                    | Shortcuts, F6, remote tree, connection and transfer controls                                                               | Live server responses, native pickers and transfer focus                                         |
| External modules              | F6, tab arrows, Enter, Tab, switches, checkboxes, fields and scrollable panels                                             | Long text supports keyboard scrolling. Module authors control dynamic content.                   |

## Windows and dialogs

| Surface                          | Current keyboard path                                                                                           | Verification and limits                                                              |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| Settings                         | F6, Tab, section arrows, Space, direct section search and nested dialog cancellation                            | Tests cover separate settings and deployment windows and nested recording            |
| Shortcut recording               | Arrow keys and paging, Enter, combination, Escape, Backspace, conflict owner and focus return                   | New assignments protect clipboard and undo keys. The desktop can reserve other keys. |
| Context menus                    | Shift+F10, arrows, Enter, Space, Escape, submenus and return to the invoking control                            | Tests cover an offscreen file, nested New menu, disabled commands and window menus   |
| Language servers                 | F6, search, filters, arrow keys, paging, detection, paths, guides, interpreter and build options                | Native file picker return on Windows and Linux                                       |
| Package store                    | F6, filter arrows, package arrows, Tab for details, Escape to cancel                                            | Tests separate browsing from installation and removal                                |
| Module settings                  | F6, arrows, activation, installation and removal, cancellation and focus return                                 | Native picker and signed installation on each platform                               |
| Archive                          | F6, arrows, paging, Tab, restore, deletion confirmation and return focus                                        | macOS at 150% zoom showed focus after scrolling and cancelling deletion              |
| New space and project            | Tab, Enter, Alt+Shift+Up/Down for folder order, direct actions and clone validation                             | Tests cover picker cancellation and errors. Native folder pickers vary by platform.  |
| Authentication and confirmations | Tab, Shift+Tab, Enter, Space and Escape                                                                         | Tests cover the token field, Retry after a failure and late sign-in responses        |
| Codex setup                      | Focus on Locate, Tab, Enter, Space, Escape, focus after cancelling the picker                                   | Native picker and installed application handoff                                      |
| Application menus and toolbar    | F10 on Windows, Command/Ctrl+F6 for toolbar, Alt+Shift+Up/Down to reorder, Shift+F10 for visibility             | Native Windows menu and focus checks                                                 |
| Panel sizes                      | Actions for Spaces, Files, Deployment, bottom tools, comparisons, Git columns, Bookmarks and Structure          | Tests cover saved limits. Native scaling varies by monitor.                          |
| Notifications and updates        | Command/Ctrl+Shift+8 for history, F6 for updates, Tab, scrolling, dismissal, download and installation controls | Installation handoff requires a packaged build                                       |

The Docker registry controls remain hidden by the module visibility flag. Keyboard support in its
forms does not enable the registry or establish an accessible path to it.

## Scope of verification

Iced tests exercise the shared views, messages and keyboard handlers on the build host.
Cross-compilation checks platform-specific code. Only a native session can verify window focus,
input methods, file pickers and registered system shortcuts. The macOS checks use temporary
profiles.

The tests use local fixtures for provider replies, Git changes, package reports and language service
results. They leave live deployment targets, provider jobs, user repositories and installed packages
unchanged. Browser sign-in, package installation, real transfers, adapter-specific behavior and the
update installer require their own environments. The application delegates external pages and system
dialogs to the browser and operating system.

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

On macOS, a fresh profile opened Actions with Command+Shift+P before adding a project. End and Home
selected the last and first results. Typing `short` and pressing Enter opened Keyboard shortcuts. F6
and End reached the bottom of the command list. The recorder rejected Command+Z. Escape returned to
the previous command. Command+W closed Settings. A second search opened New space. The name accepted
Cyrillic characters. Tab and Enter opened the project source picker and the clone form. Escape
restored focus to Add project without contacting a server.

On macOS at 150% zoom, Space selected both files in a folder under Uncommitted files. Down and Space
cleared one file and showed a partial check on the folder. Action search found Project files by
`⌘1`. Opening Archive from Actions focused the matching section. F6 and End revealed the last of 40
spaces. Right and Space opened deletion confirmation with Cancel focused. Escape restored focus to
Delete on the same row. Opening Language servers from Actions focused the search field.

Iced tests simulate physical letter keys with Latin, Cyrillic and accented characters. They also
check printable AltGr input, combining marks, clipboard keys, Ctrl+C and function keys in the shell.
These tests cannot reproduce native composition windows or desktop shortcut registration.

Keep copy and select-all with the focused widget. Keep direct deployment actions outside general
search until the target and confirmation flow are visible. Never execute destructive operations
during a navigation test against a real project.
