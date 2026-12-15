# Git actions

Git actions operate on the repository that owns the selected branch. Selecting history references
alone never changes the checked-out branch. Use the branch toolbar or right-click a branch to
execute an action. Dialogs retain the original repository when other selections change.

Projects can contain repositories in immediate subdirectories. Their branch groups and history rows
identify the owning repository. **Fetch all remotes** visits every discovered repository. Each
repository receives its own completion notification. Other actions affect only the selected branch's
repository.

The toolbar scrolls independently on the left of the branch tree. The arrow hides or restores the
tree. Search matches branch names across nested folders without changing the history filter.
**Search my branches** matches the latest commit author against each repository’s configured Git
email. Toggle the filter again to refresh its results. Git does not record who created a branch.
**Compare with current** shows a unified diff from the current commit to the selected revision. The
star marks a favorite for this session. The settings menu controls tags and single-click behavior.

| Action            | Behavior                                                                                      |
| ----------------- | --------------------------------------------------------------------------------------------- |
| Fetch all remotes | Fetch every configured remote using Git's fetch-all behavior.                                 |
| Checkout          | Switch to a local branch, create a tracking branch, or detach at a tag.                       |
| New branch from…  | Create a named branch from the selected reference. Switching is optional.                     |
| Update selected   | Update the selected local branch from its upstream using fast-forward changes only.           |
| Push              | Push the selected local branch to the chosen remote and destination branch. Set its upstream. |
| Rename            | Rename the selected local branch without replacing an existing branch.                        |
| Delete            | Confirm deletion of the selected local or remote branch.                                      |

Updating an inactive branch keeps the current checkout unchanged. Updating a remote reference
fetches its remote. Updates reject branches checked out in another worktree. Diverged histories
require resolution outside QIWE Code. Checkout and current-branch updates require clean working
files. Checkout checks the reference and working files in parallel. Git reports untracked
directories without listing each file inside them. Creating a branch without switching can preserve
existing working changes.

Creation and renaming validate branch names before changing references. Checkout does not overwrite
an existing local tracking branch or ignored local files. Push never forces updates or implicitly
includes annotated tags. Selected pushes and remote deletions disable configured repository
mirroring. Local deletion rejects the current branch and branches Git considers unmerged. Branches
open in another working copy receive a specific error. Switch that copy to another branch before
retrying deletion. Remote deletion identifies its remote effect in the confirmation dialog. Tags
have separate actions for pushing and deleting.

## Branch popup

Click a branch in the workspace header. The popup uses the references already loaded for that
repository. Search also checks collapsed groups. Select a local branch, remote branch, or tag to
open its action menu. The current branch also has shortcuts for update, push, and branch creation.
**Fetch all remotes** still covers all repositories. **Uncommitted files** opens the project
changes.

The settings button opens a separate menu and keeps the branch list and search visible. Press Escape
to return to the search field. Use this menu to include actions in searches, group names by prefix,
or show tags. The recent group tracks up to five branches observed as current in that repository
during this session. The application saves these display options locally. Large lists initially show
up to 100 references. Choose **Show more** or narrow the search to see the rest.

## Log tabs

The plus button opens an independent view of the current log. Refresh reloads that view from Git.
Opening a log or selecting a revision never changes the working tree. File history uses the selected
repository and treats file names as literal paths.

Use arrows and page keys to browse results. Focus a patch or revision details to scroll the text.
Escape cancels a pending history read in its dialog. It leaves operations that write changes
running. The next read ignores results from a cancelled request.

## Multiple branches

Use Space on a branch or folder to toggle its selection without changing the history filter. Press
Shift+F10 on the selection to open the batch menu. With the mouse, hold Command on macOS or Ctrl on
Windows and Linux while clicking branches. Clicking a folder with that modifier toggles all its
nested branches, including hidden branches. Repository and local or remote groups support the same
selection. Tags do not participate. The counter below the branch list shows the number of unique
selected branches. Selection does not change the history filter. An ordinary branch click clears
selection and filters history as before. Other workspace clicks, Escape, project changes, and focus
loss clear selection.

Right-click a selected branch or folder to show only **Push selected branches**, **Delete selected
branches**, and **Pull selected branches**. An action requires every selected branch to support it.
Push requires local branches and a configured remote. Delete excludes the current branch. Remove
that branch from selection before deleting the remaining branches.

A batch shows its branch list and repository names in a confirmation dialog by default. You can skip
future prompts for the same type of deletion or pull. Push offers a remote selector for each
repository and preserves branch names. Deletion describes remote effects when remote branches are
selected. Existing deletion safeguards still apply. Pull uses the same update behavior as the
individual branch action.

The batch executes sequentially in each branch's owning repository. One pending batch blocks other
Git writes. Completion reports success and failure counts. Failed branches remain in the dialog with
their individual errors. Confirm again to retry only those failed branches. Completed branches never
enter that retry. Project generations and request identifiers reject obsolete completions.

Pending actions disable further Git actions. Failures retain dialog inputs and never retry the
operation automatically. Refresh repository state before retrying an ambiguous failure. Subprocesses
use a 180-second deadline and bounded output. A timeout can occur after a remote accepts an action.

Completed operations show a notification with the affected branch or project. Failed operations show
a localized error notification and preserve any open dialog. Obsolete or duplicate responses never
produce new notifications.

Git uses existing repository configuration and SSH agents. Pipeline account sign-in does not
configure Git authentication. QIWE Code disables interactive terminal prompts.

On macOS, Git actions in QIWE Code disable configured credential helpers and password prompts. They
use system OpenSSH with Keychain access disabled. SSH keys and agents still work when they can
authenticate without prompting. An HTTPS remote that relies on a credential helper needs another
authentication method. These settings apply to Git actions launched by QIWE Code.

Automated tests use temporary repositories and local bare remotes. They cover branch operations,
dirty files, conflicting histories, linked worktrees, dialogs, and stale results. These tests never
push to a real provider or change the user's repositories.

## Branch and commit menus

Right-click a branch, tag, or commit to open its menu near the pointer. The menu keeps the selected
repository, reference, and commit. The commit menu opens after Git checks which actions are
available. Opening the menu leaves the history filter unchanged.

- Jump to a branch tip or a related commit. Choose a commit when several parents or children exist.
- Merge or rebase from a branch. For a remote branch, choose whether to fetch and merge or rebase.
- Push one tag or delete a local tag. Deleting a local tag leaves remote tags in place.
- Copy a commit hash, browse its snapshot, export its patch, or open its page on GitHub or GitLab.
  The snapshot opens for reading. Patch export requires a new file and excludes merge commits.
- Create a branch or tag from a commit. Enter a tag annotation to create an annotated tag.
- Switch to a commit, cherry-pick it, or revert it. Cherry-picking and reverting merge commits
  require you to choose the parent that defines the changes.
- Reset the current branch with Soft, Mixed, Hard, or Keep. Mixed is the default. Hard requires the
  current branch name. The reset dialog explains how each mode handles changes.
- Undo the latest local commit while keeping its changes staged, or edit its message. These actions
  require an ordinary commit at the branch tip with no evidence of publication in local remote
  references or tags. When a remote exists, they also require an upstream.

The module checks the repository again before applying confirmed changes. When Git stops on a
conflict, resolve and stage the affected files before continuing, or cancel the Git operation. While
that operation is active, the module blocks other Git writes to the repository.

### Follow an interrupted Git operation

The workspace header shows the operation and the number of conflicted files. Rebase progress appears
when Git provides the current step and total. QIWE Code also detects operations started outside the
application. Each repository and linked worktree has its own status.

New conflicts open a list with focus on the first file. Use Up, Down, Home, End or the page keys.
Press Enter to review the focused file. F6 cycles through operations, files and dialog buttons. Use
Tab and Shift+Tab to reach individual controls. With no conflicts, the dialog initially focuses
**Close**. Escape returns to the header indicator. Use Shift+F6 to reach it and Enter to reopen the
dialog. You can also search for conflicts or the current Git operation in Actions. The indicator
remains visible until Git finishes the operation, even after you resolve all files.

Save each text file after removing the conflict markers. Choose **Mark as resolved** to stage the
entire reviewed file. The action checks that the saved file still matches the editor. Handle deleted
or binary files in Git. Continue or abort the operation from the indicator when Git supports it.
Continue remains unavailable while the repository has unresolved files.

### Resolve simple conflicts

Open a conflicted text file in **Uncommitted Files**. Click the wand in either comparison layout.
QIWE Code compares each intact conflict with the common ancestor and both versions in the Git index.
It combines independent edits, such as a changed declaration and a changed value on the same line.
It leaves ambiguous blocks, overlapping edits, and unsupported conflicts for manual review.

Review the result in the editor. Undo reverts the whole operation in one step. Normal autosave rules
apply. The wand does not stage the file or continue the Git operation.
