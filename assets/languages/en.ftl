# Pi Code in English. This is the source catalog: every other language is a
# file like this one with the same ids, and a text that a language does not
# have is shown from here.
#
# The format is Fluent (https://projectfluent.org/fluent/guide/).
#   id = Text with a { $name } that the app fills in.
# A text that depends on a number picks a form by it:
#   sessions = { $count ->
#       [one] { $count } session
#      *[other] { $count } sessions
#   }
# Keep the ids and the { $names } as they are. Shortcuts are written the macOS
# way (⌘⇧R); on Linux and Windows the app shows them as Ctrl+Shift+R.
#
# Not here, and always in English: what pi, the model and plugins write, and
# the errors a plugin gets back from the app.

# The name of this language, in the language itself.
language-name = English

## The menu bar

menu-about = About Pi Code
menu-check-for-updates = Check for Updates…
menu-settings = Settings…
menu-services = Services
menu-hide = Hide Pi Code
menu-hide-others = Hide Others
menu-show-all = Show All
menu-quit = Quit Pi Code
menu-file = File
menu-new-session = New Session
menu-close-session = Close Session
menu-reload-sessions = Reload Project Sessions
menu-reload-all-sessions = Reload All Sessions
menu-add-project = Add Project…
menu-search-sessions = Search Sessions…
menu-edit = Edit
menu-undo = Undo
menu-redo = Redo
menu-cut = Cut
menu-copy = Copy
menu-paste = Paste
menu-select-all = Select All
menu-find = Find…
menu-find-next = Find Next
menu-find-previous = Find Previous
menu-view = View
menu-left-panel = Left Panel
menu-right-panel = Right Panel
menu-files = Files
menu-changes = Changes
menu-session-tree = Session Tree
menu-change-model = Change Model
menu-toggle-details = Expand or Collapse Step Details
menu-bigger-text = Bigger Text
menu-smaller-text = Smaller Text
menu-default-text-size = Default Text Size
menu-enter-full-screen = Enter Full Screen
menu-window = Window
menu-minimize = Minimize
menu-zoom = Zoom

## The title bar

titlebar-working = Working
titlebar-ready = Ready
titlebar-stopped = Stopped
titlebar-settings = Settings
titlebar-search = Search
titlebar-session-tree = Session tree
titlebar-collapse-step-details = Collapse step details
titlebar-expand-step-details = Expand step details
titlebar-settings-and-more = Settings and more
titlebar-left-panel = Left panel
titlebar-right-panel = Right panel
titlebar-downloading = Downloading { $version }
titlebar-restart-to-update = Restart to update
titlebar-downloaded = Pi Code { $version } is downloaded
titlebar-dismiss = Dismiss
titlebar-minimize = Minimize
titlebar-restore = Restore
titlebar-maximize = Maximize
titlebar-close = Close

## The side panels

panel-projects = Projects
panel-files = Files
panel-changes = Changes

## Tabs and the sidebar

hub-empty-no-projects = Add a project folder to get started
hub-empty-no-session = Pick a session on the left or start a new one
hub-add-project = Add project
hub-new-session = New session
hub-close-question = Close "{ $title }"?
hub-close-about = pi is still working in this session. Closing it stops the run. The session itself is kept.
hub-close = Close
hub-stop-pi = Stop pi
hub-stop-question = Stop pi in "{ $title }"?
hub-stop = Stop
hub-cancel = Cancel
hub-projects-not-saved = Could not save the project list: { $error }
hub-close-all-sessions = Close all sessions
hub-settings = Settings
hub-close-settings = Close settings
hub-close-session = Close session
hub-close-file = Close file
hub-search-sessions = Search sessions
# The menu of a side panel.
hub-move-to-the-left = Move to the left
hub-move-to-the-right = Move to the right
hub-hide-panel = Hide panel
hub-check-for-updates = Check for Updates
hub-about = About Pi Code
hub-quit = Quit
hub-reload-project = Reload the sessions of this project
hub-remove-while-running = Work is running: stop it first
hub-remove-project = Remove from list
hub-hide-hidden-sessions = Hide hidden sessions
hub-no-sessions-yet = No sessions yet
hub-loading-sessions = Loading sessions…
# The "…" button on a session of the sidebar.
hub-more = More
# The eye button on a session of the sidebar.
hub-show-hidden-toggle = Show
hub-hide-toggle = Hide
hub-move-to-trash = Move to Trash
hub-rename = Rename
hub-show-session = Show session
hub-hide-session = Hide session
hub-delete-menu = Delete…
hub-session-name = Session name
hub-pi-not-ready = pi is not ready yet; try again in a moment.
# { $holder } is the name of another program, or the text of hub-another-app.
hub-rename-open-elsewhere = This session is open in { $holder }. Rename it there or close it first.
hub-could-not-rename = Could not rename the session: { $error }
hub-close-all-about = Closing stops the runs. The sessions themselves are kept.
hub-close-all = Close All
hub-delete-question = Delete "{ $title }"?
hub-delete-about = The session file moves to the Trash, so it can still be restored from there.
hub-delete-confirm = Delete
hub-delete-open-elsewhere = This session is open in { $holder }. Close it there first.
hub-could-not-delete = Could not delete the session: { $error }
hub-hidden-sessions = { $count ->
    [one] { $count } hidden session
   *[other] { $count } hidden sessions
}
hub-close-all-question = { $count ->
    [one] pi is working in a session. Close all anyway?
   *[other] pi is working in { $count } sessions. Close all anyway?
}

## Notices and questions of the window

hub-up-to-date = Pi Code { $version } is up to date.
hub-update-ready = Pi Code { $version } is ready: use "Restart to update" in the title bar.
hub-update-available = Pi Code { $version } is available: click it at the bottom of the left panel to see the changes and download it.
hub-update-failed = Update failed: { $error }
hub-updated = Updated to Pi Code { $version } (from { $previous }).
hub-restart-question = pi is still working. Restart anyway?
hub-restart-about = Running work stops; the sessions themselves are saved.
hub-restart = Restart
hub-reload = Reload
hub-plugin-needs-session = Open a session first: the plugin has nowhere to insert text.
# A pi-gpui:// link that points to a folder that is gone.
hub-link-no-project = Cannot open { $url }: no such project folder.
# The button of the folder picker.
hub-add = Add
hub-picker-failed = Could not open the folder picker: { $error }
hub-project-still-running = Work is still running in "{ $project }". Stop it before removing the project.
hub-add-a-project-first = Add a project first.
hub-another-app = another app
hub-open-elsewhere = This session is open in { $holder }. Close it there first: pi does not protect a session file from two writers.
hub-pi-being-checked = pi is still being checked, try again in a moment.
hub-pi-not-ready-steps = pi is not ready: see the steps in the main area.
hub-reload-question = { $count ->
    [one] pi is working in a session. Reload anyway?
   *[other] pi is working in { $count } sessions. Reload anyway?
}
hub-reloaded = { $count ->
    [one] Reloaded { $count } session.
   *[other] Reloaded { $count } sessions.
}

## When pi is missing, too old or too new

setup-checking-pi = Checking pi…
# The chip at the bottom of the sidebar.
setup-chip-not-installed = pi not installed
setup-chip-did-not-start = pi did not start
setup-chip-update-needed = pi { $version } · update needed
setup-chip-not-supported = pi { $version } · not supported yet
setup-install-title = Install pi to get started
setup-install-about = Pi Code is a window for the pi coding agent. Install pi once; your models, extensions and sessions are shared with the terminal.
setup-update-title = Update pi
setup-update-about = pi { $version } is installed. This app needs pi { $needed } or newer.
setup-newer-title = pi { $major }.{ $minor } is newer than this app
setup-newer-about = This version of Pi Code supports pi { $major }.x. A newer app version may support pi { $installed }.
setup-failed-title = Could not start pi
setup-failed-about = pi was found, but `pi --version` did not answer.
setup-copy = Copy
setup-check-again = Check again
setup-checks-on-return = Also checks again when you return to the app
# Above a command to copy.
setup-installer = Installer
setup-npm = Or with npm (Node.js 22.19+)
setup-pi-documentation = pi documentation
setup-unusual-place = Installed somewhere unusual? Set PI_EXECUTABLE to its path and reopen the app.
setup-run-in-a-terminal = Run in a terminal
setup-update-with-npm = Installed with npm? Run the npm install command again instead.
setup-found = Found { $program }
setup-check-for-updates = Check for Updates
setup-check-pi-again = Check pi again
setup-found-version = Found pi { $version } at { $program }
setup-error = Error
setup-needs-node = pi needs Node.js 22.19 or newer on the same PATH.

## Chat

chat-message-placeholder = Message pi…
# The name of a pasted picture in the message field.
attachment-image = Image { $number }
chat-link-checking = Checking { $session }
chat-link-open = Open { $session }
chat-link-project-missing = project { $project } isn't in the sidebar
chat-link-add-project = This session belongs to { $folder }. Add that project to the sidebar to open it here.
chat-link-current = This is the session you're in
chat-new-session = New session
chat-could-not-start = Could not start { $program }: { $error }
chat-pi-is-not-connected = pi is not connected
chat-unrecognized-line-from-pi = Unrecognized line from pi: { $line }
chat-run-stopped = Run stopped.
chat-retry = Retry { $attempt }/{ $attempts }: { $error }
chat-retries-did-not-help = Retries did not help
chat-compaction-failed = Compaction failed
chat-extension-error = Extension error in { $extension }: { $error }
chat-unknown-error = unknown error
chat-go-back-not-in-tree = Could not go there: this message is not in pi's session tree.
# What /session prints. { $context } is one of the two lines after this one.
chat-info =
    Session: { $file }
    Messages: { $from_you } from you, { $answers } answers, { $tool_calls } tool calls.
    Tokens: { $input } in, { $output } out, { $cache_read } cache read.
    Cost: ${ $cost }.
    { $context }
chat-info-not-saved = not saved yet
chat-info-context = Context: { $tokens } of { $window } ({ $percent }%).
chat-info-context-unknown = Context: unknown until the next answer.
chat-copied-the-last-answer = Copied the last answer.
chat-nothing-to-copy = There is no answer to copy yet.
chat-exported-to = Exported to { $path }
chat-wait-to-clone = Wait until pi is idle, then clone.
chat-name-usage = Usage: /name <new session name>
chat-wait-to-compact = Wait until pi finishes, then compact.
chat-wait-to-move = Wait until pi is idle, then move in the tree.
chat-move-needs-extension = Moving in the tree needs the app's pi extension, which could not be written to the app data folder.
chat-fork-not-a-point = Could not fork: pi does not list this message as a fork point.
chat-fork-cancelled = An extension cancelled the fork.
chat-search-models = Search models…
chat-unknown-status = unknown status
chat-pi-exited = pi exited ({ $status }).
chat-status-forking = Forking…
chat-status-moving = Moving in the session tree…
chat-status-compacting = Compacting context…
chat-status-loading = Loading history…
chat-status-sending = Sending…
chat-status-waiting = Waiting for your answer…
chat-status-running = Running { $tool }…
chat-status-writing = Writing…
chat-status-thinking = Thinking…
chat-status-working = Working…
chat-model = Model
chat-restart-pi = Restart pi
chat-steering-message = Steering message
chat-live-log = Live log
chat-full-log = Full log
chat-summary-branch = Summary of the branch you left
chat-summary-compacted = Context compacted
chat-summary-stopped = Compaction stopped
chat-summary-failed = Compaction failed: { $reason }
chat-summary-tokens = { $before } → { $after } tokens
chat-summary-from-tokens = from { $before } tokens
chat-fork-from-this-message = Fork from this message
chat-fork-after-this-turn = Fork after this turn
chat-go-back-to-message = Go back and edit this message
chat-go-back-to-this-answer = Go back to this answer
chat-loading-models = Loading models…
chat-no-models-match = No models match
chat-thinking-level = Thinking
chat-change-model = Change model
chat-to-stop = to stop
# Next to the keys, like "to stop": the message waits until pi is done.
chat-to-queue = to queue
chat-steer-the-run = Steer the run
chat-queued-header = Queued ({ $count })
# After a run was stopped or failed: nothing is sent by itself until then.
chat-queue-held = Queued ({ $count }), sent after your next message
chat-queue-steer-now = Steer now
chat-queue-send-now = Send now
chat-queue-edit = Edit queued message
chat-queue-remove = Remove from queue
chat-send = Send
chat-bash-already-running = A shell command is already running. Press Esc to stop it first.
chat-bash-cancelled = Command cancelled.
chat-bash-exit-code = Exited with code { $code }
chat-run-shell-command = Run shell command
chat-stop = Stop
chat-compact-context = Compact context
chat-attach-files = Attach files or folders
chat-attach-prompt = Attach
chat-loading-session-history = Loading session history…
chat-ready = Ready
chat-empty-hint = Describe a task below. Enter sends it to pi.
chat-provider-error = Provider error
chat-response-interrupted = Response interrupted.
chat-hide-output = Hide output
chat-show-output = Show output
chat-hide-details = Hide details
chat-show-details = Show details
chat-show-in-full = Show in full
chat-hide-summary = Hide summary
chat-show-summary = Show summary
chat-hide-thought = Hide thought
chat-show-thought = Show thought
chat-open-file = Open file
# Under the first lines of a tool's output.
chat-more-lines = { $count ->
    [one] … { $count } more line
   *[other] … { $count } more lines
}
# Above the last lines of a tool's output.
chat-earlier-lines = { $count ->
    [one] … { $count } earlier line
   *[other] … { $count } earlier lines
}
# How fast an answer was written: "48 tok/s", "1.2k tokens in 25.7 s".
chat-speed-rate = { $rate } tok/s
chat-speed-detail = { $tokens } tokens in { $seconds } s
chat-usage-card-title = Usage
chat-usage-card-input = Input Tokens
chat-usage-card-output = Output Tokens
chat-usage-card-cache-read = Cache Read
chat-usage-card-cache-hit = Cache Hit Rate
chat-usage-card-total = Total Tokens
chat-usage-card-ttft = Time to First Token
chat-usage-card-duration = Total Duration
chat-usage-card-tps = Tokens/s
chat-usage-card-ms = { $ms } ms
chat-usage-card-seconds = { $seconds } s
chat-copy-code = Copy Code
chat-copy-as-markdown = Copy as Markdown
chat-copy-message = Copy message
# Inside "Retry 2/3: …" when pi gives no reason.
chat-provider-error-short = provider error

## Chat: the command menu, the session tree and the context ring

chat-select = Select
chat-complete = Complete
chat-run = Run
chat-add-the-skill = Add the skill
chat-add-the-file = Add the file
chat-loading-files = Loading files…
chat-close = Close
chat-loading-the-session-tree = Loading the session tree…
chat-tree-empty = Nothing here yet: send a message first.
chat-your-message = Your message
chat-answer = Answer
chat-compaction-summary = Compaction summary
chat-branch-summary = Branch summary
chat-session-tree = Session tree
# Under the title: "12 entries, 2 branch points".
chat-tree-summary = { $entries ->
    [one] { $entries } entry
   *[other] { $entries } entries
}, { $branches ->
    [0] no branches
    [one] { $branches } branch point
   *[other] { $branches } branch points
}
chat-move = Move
chat-branches = Branches
chat-go-here = Go here
chat-go-here-summarize = Go here, summarize the branch you leave
chat-fork-into-a-new-session = Fork into a new session
chat-context-compacted = Context compacted
chat-branch-summary-of = Branch summary: { $text }
# Who wrote an entry of the tree.
chat-tree-you = You
# A mark on the entry of the tree the session is at.
chat-tree-current = current
chat-context-used = Context { $percent }% used
chat-context-usage = Context usage
chat-context-used-of = { $percent }% used · { $tokens } / { $window } tokens
chat-context-known-later = Known after the next answer · { $window } tokens
chat-unknown-for-this-model = Unknown for this model
chat-compacts-automatically-at = Compacts automatically at { $percent }%
chat-automatic-compaction-is-off = Automatic compaction is off
chat-context-window = Context window
chat-context-budget = Context budget
chat-budget-system-prompt = System prompt
chat-budget-system-tools = Built-in tools
chat-budget-mcp-tools = MCP tools
chat-budget-skills = Skills
chat-budget-memory-files = Memory files
chat-budget-messages = Messages
chat-budget-reserve = Compaction reserve
chat-budget-free = Free space
chat-last-turn = Last turn
chat-cache-share = { $percent }% cached
chat-expires-in = Expires in
# Instead of the time left, in "Expires in".
chat-cache-expired = expired
chat-prompt-cache = Prompt cache
chat-plan-limits = Plan limits
# { $time } is one of the "until" texts below: "3 hr 25 min".
chat-resets-in = resets in { $time }
# { $limit } is one of the "limit" texts below: "weekly limit".
chat-limit-used = { $percent }% of { $limit }
chat-last-answer = Last answer
chat-speed = Speed
chat-written = Written
chat-this-session = This session
chat-input-output = Input / Output
chat-cache-read-write = Cache read / write
chat-cost = Cost
chat-subscription = Subscription

## Chat: the commands after "/"

# Where a command of the menu comes from, shown next to it.
slash-source-app = app
slash-source-extension = extension
slash-source-prompt = prompt
slash-source-skill = skill
# What a command takes after its name: square brackets when it also runs
# without it.
slash-arguments-instructions = [instructions]
slash-arguments-provider = [provider]
slash-arguments-name = <name>
slash-compact = Summarize earlier history to free up context
slash-tree = Browse the session tree and move to another point
slash-fork = Fork a new session from one of your messages (opens the tree)
slash-clone = Copy this session into a new one
slash-model = Switch the model
slash-login = Log pi in to a model provider
slash-logout = Log pi out of a model provider
slash-new = Start a new session
slash-name = Rename this session
slash-session = Show session info, usage and cost
slash-copy = Copy the last answer
slash-export = Export the session to HTML

## Chat: a question from pi or a plugin

# In the message field while a question waits for typed text.
dialog-answer-placeholder = Type your answer. Enter sends it, Esc cancels.
dialog-yes = Yes
dialog-no = No
dialog-answer-below = Answer in the message field below
dialog-empty-answer = (empty answer)
dialog-cancelled = Cancelled
dialog-closed = No longer waiting for an answer
# What the keys under a question do: "↑↓ choose", "Enter answer", "Esc cancel".
dialog-key-choose = choose
dialog-key-answer = answer
dialog-key-send = send
dialog-key-cancel = cancel
dialog-or-type = or type the number or your own answer below
dialog-pi-is-asking = pi is asking
dialog-pi-asked = pi asked

## Chat: the full output of a command

log-lines = { $count ->
    [one] { $count } line
   *[other] { $count } lines
}
log-loading = Loading the full log…
log-file-gone = The full log is gone ({ $error }); this is what pi reported.
log-showing-the-end = Showing the last 16 MB; { $megabytes } MB more are in the log file.
log-live = Live: the newest output (pi sends up to 2,000 lines or 50 KB). The full log opens here when the command ends.
log-cut-and-gone = pi cut this output, and its full log file is gone.
log-no-output-yet = No output yet…
log-no-output = No output.
log-copy-the-log = Copy the log
log-call = Call
log-output = Output
log-copy-the-call = Copy the call
log-open-in-editor = Open in editor
log-close = Close

## Chat: links to other sessions in a tool call

# A short reason next to a link that cannot be opened, then the long one for
# its tooltip.
link-file-not-found = file not found
link-file-not-found-long = { $file } doesn't exist.
link-unreadable = can't be read
link-unreadable-long = { $file } can't be read: { $error }.
link-not-a-session = not a pi session
link-not-a-session-long = { $file } isn't a pi session file.

## Plugins

plugin-show = Show
plugin-hide = Hide
plugin-cancel = Cancel
# What the keys under a plugin's question do: "Enter submit", "Esc cancel".
plugin-key-submit = submit
plugin-key-next = next
plugin-key-cancel = cancel
plugin-key-move = move
plugin-key-toggle = toggle
plugin-key-pick = pick
# Under a field for a secret such as an API key.
plugin-secret-note = Goes to the plugin, not to the model or the chat
plugin-next = Next
plugin-back = Back
# On a view a plugin draws in a tool call, such as a game.
plugin-playing-elsewhere = Playing in a newer message
plugin-release-keyboard = Esc to release the keyboard
plugin-click-to-play = Click to play
plugin-starting = Starting { $title }…
plugin-type-your-answer = Type your answer
plugin-other = Other
plugin-already-loaded = Plugin { $id } is already loaded; skipped the copy in { $folder }.
plugin-not-loaded = Plugins not loaded: { $errors }
plugin-input = Input
plugin-secret-placeholder = Paste or type the value
plugin-submit = Submit
plugin-unavailable = Plugin "{ $name }" is unavailable: { $error }
plugin-no-messages = Plugin "{ $name }" does not accept messages: { $error }
plugin-could-not-start = Could not start plugin "{ $name }": { $error }
plugin-stopped = Plugin "{ $name }" stopped with an error. { $details }

## Search in sessions

search-placeholder = Search sessions…
search-match-case = Match case
search-match-whole-words = Match whole words
search-use-regular-expression = Use regular expression
search-invalid-regular-expression = Invalid regular expression: { $error }
search-about = Searches what you wrote and what pi answered, in the sessions of every project in the sidebar. Tool output isn't searched.
search-no-matches = No matches
# { $matches } and { $sessions } are numbers that pick the form; { $shown } is
# { $matches } written for reading: "1,204".
search-found = { $matches ->
    [one] { $shown } match
   *[other] { $shown } matches
} in { $sessions ->
    [one] { $sessions } session
   *[other] { $sessions } sessions
}
# { $found } is the text above.
search-found-truncated = { $found }. Stopped at { $limit }: narrow the search to see the rest
search-matches = { $matches ->
    [one] { $shown } match
   *[other] { $shown } matches
}
search-searching = Searching
search-more-lines = More lines match in this session; open it to see them.
# The title of the search.
search-title = Search sessions
search-close-search = Close search
search-regex-too-big = the regular expression is too big
search-untitled-session = Untitled session

## Find in the session (⌘F): a bar over the messages

find-placeholder = Find in this session…
find-no-matches = No matches
find-previous = Previous match
find-next = Next match
find-close = Close

## The Changes panel

changes-modified = Modified
changes-added = Added
changes-deleted = Deleted
changes-renamed = Renamed
changes-untracked = Untracked
changes-renamed-from = Renamed from { $path }
# Above the list: "3 files  +12 −4".
changes-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
changes-more-lines = { $count ->
    [one] { $count } more line not shown
   *[other] { $count } more lines not shown
}
changes-binary-file = Binary file
changes-no-text-changes = No text changes
changes-no-session = Open a session to see its project's changes.
changes-reading-git-diff = Reading git diff…
changes-not-a-repository = This project is not a git repository.
changes-git-diff-failed = git diff failed: { $error }
changes-none = No changes against HEAD.
changes-title = Working tree against HEAD
changes-refresh = Refresh
changes-could-not-run-git = could not run git: { $error }
changes-git-exited-with = git exited with { $status }
changes-review-add-comment = Add review comment on this line
changes-review-clear = Clear all review comments
changes-review-comment-placeholder = Write a review comment for the agent…
changes-review-count =
    { $count ->
        [one] 1 review comment
       *[other] { $count } review comments
    }
changes-review-delete = Delete comment
changes-review-edit = Edit comment
changes-review-save = Save
changes-review-send = Send to agent

## The Files panel

files-reveal-in-finder = Reveal in Finder
files-show-in-file-manager = Show in File Manager
files-no-session = Open a session to see its project's files.
files-could-not-read = Could not read the folder: { $error }
files-empty = This folder is empty.
files-refresh = Refresh
files-open-in-editor = Open in editor
files-add-to-message = Add to message
files-copy-relative-path = Copy relative path

## The file viewer

file-loading = Loading…
file-empty = This file is empty.
file-binary = Binary file, not shown here.
file-too-large = This file is larger than { $megabytes } MB and too big to show here.
file-read-failed = Could not read the file: { $error }
file-image-failed = Could not show the image: { $error }
file-image-too-large = This image is too large to show here.
file-preview = Preview
file-source = Source
file-wrap = Wrap
file-wrap-hint-on = Long lines wrap
file-wrap-hint-off = Long lines scroll sideways
file-changes-count = ±{ $count }
file-changes-count-hint = Jump to the next change since HEAD
file-find-placeholder = Find in this file…
file-find-count = { $current } of { $total }
file-find-count-more = { $current } of { $total }+
# { $count } is a number that picks the form; { $shown } is { $count }
# written for reading: "1,204".
file-status-lines = { $count ->
    [one] { $shown } line
   *[other] { $shown } lines
}
file-status-chars = { $count ->
    [one] { $shown } character
   *[other] { $shown } characters
}
file-status-eol-mixed = mixed line endings
# The size of the file in the footer of a file tab. { $size } is the number
# in that unit: "512", "1.5".
file-status-bytes = { $size } B
file-status-kilobytes = { $size } KB
file-status-megabytes = { $size } MB
file-status-gigabytes = { $size } GB

## Settings

settings-no-such-theme = No theme "{ $name }" in the themes folder; following the system appearance.
settings-could-not-save = could not save: { $error }
settings-not-an-object = the file must contain one JSON object
settings-theme-file-empty = "themes" has no themes
settings-theme-needs-background = needs a "background" color (or "style": {"{"}"editor.background"{"}"})
# A value typed into a setting of a plugin. { $setting } is its title.
settings-does-not-fit = "{ $text }" does not fit { $setting }.
settings-theme-not-loaded = Theme not loaded: { $error }
settings-width-standard = Standard
settings-width-wide = Wide
settings-width-full = Full
settings-new-theme = New theme
settings-could-not-create-a-theme = Could not create a theme: { $error }
settings-open-the-themes-folder = Open the themes folder
# The buttons around a text size.
settings-smaller = Smaller
settings-larger = Larger
settings-title = Settings
settings-about = Saved in { $file }. The file is the source of truth: edit it by hand or let an agent change it, and the app applies it on save.
settings-open-settings-json = Open settings.json
settings-file-unreadable = settings.json could not be read, the previous settings stay in effect: { $error }
settings-model-providers = Model providers
settings-language = Language
settings-language-about = The language of the interface. System follows the languages of your device. What pi and the model write stays as it is.
# The first choice of the language: follow the system.
settings-language-system = System
settings-your-languages = Your languages
settings-your-languages-about = Fluent files in { $folder }. A file named after a new language, such as de.ftl, adds it; one named after a language above changes its texts. Edits apply on save.
settings-new-language = New language
settings-could-not-create-a-language = Could not create a language file: { $error }
settings-open-the-languages-folder = Open the languages folder
settings-appearance = Appearance
settings-theme-palette = Theme palette
settings-theme-palette-about = Built-in colors for the interface and code.
settings-theme-mode = Theme mode
settings-mode-system = System
settings-mode-light = Light
settings-mode-dark = Dark
settings-theme-mode-about = System follows your device’s light or dark appearance.
settings-your-themes = Your themes
settings-your-themes-about = JSON files in { $folder }. Six colors are enough; Zed themes work too. Edits apply on save.
settings-chat-width = Chat width
settings-chat-width-about = Messages and the message field are at most { $width } px wide. Another width can be set in settings.json.
settings-chat-width-full-about = Messages and the message field use the whole width of the window.
settings-scrollbar = Scrollbars
settings-scrollbar-about = System follows your device: on macOS the "Show scroll bars" setting, on Windows and Linux always shown.
settings-scrollbar-system = System
settings-scrollbar-always = Always
settings-scrollbar-never = Never
settings-file-tabs = File tabs
settings-file-tabs-about = Where files from the Files panel open.
settings-file-tabs-tabs = Tabs
settings-file-tabs-pane = Side pane
settings-status-bar = Status bar
settings-status-bar-about = The bar at the bottom with the model, its context and the limits of your plan.
settings-status-bar-show = Show
settings-status-bar-hide = Hide
settings-fonts = Fonts
settings-interface-font = Interface font
settings-interface-font-about = Font family of the whole interface. ".SystemUIFont" is the system font.
settings-interface-size = Interface size
settings-interface-size-about = Makes the interface bigger or smaller: its text, icons, rows and buttons. Messages and code keep their own sizes.
settings-message-size = Message size
settings-message-size-about = Text size of your messages and the agent's answers.
settings-code-font = Code font
settings-code-font-about = Font family of code blocks, tool output and inline code.
settings-code-size = Code size
settings-code-size-about = Text size of code blocks in messages and of open files.
settings-updates = Updates
settings-auto-update = App updates
settings-auto-update-about = Automatic downloads a new version in the background; you restart when you like. Ask first shows that there is one and downloads it when you click. Off only looks when you use Check for Updates, and then asks too.
settings-auto-update-auto = Automatic
settings-auto-update-ask = Ask first
settings-auto-update-off = Off

## Settings: logging pi in to a model provider

login-filter-placeholder = Find a provider…
login-pi-is-not-ready-yet = pi is not ready yet.
login-your-answer = Your answer
login-could-not-start-pi = Could not start pi: { $error }
login-done = pi can use { $provider } now.
login-done-reloaded = pi can use { $provider } now. Open sessions were reloaded.
login-done-reload-later = pi can use { $provider } now. Reload sessions (⌘⇧R) when the work is done, so they use it too.
login-could-not-answer-pi = Could not answer pi: { $error }
login-logged-out = Logged out of { $provider }. Open sessions keep using it until they reload (⌘⇧R).
login-about = Log pi in to a provider with an account or an API key, like /login in pi's terminal. pi does the sign-in and keeps the credentials in { $file }; the app never reads them.
login-asking-pi-about-providers = Asking pi about providers
login-could-not-list-providers = Could not list providers: { $error }
# How a provider that is ready got its credentials.
login-how-account = account
login-how-api-key = API key
login-how-stored = stored credentials
login-how-environment = environment or models.json
login-no-provider-yet = pi has no provider set up yet.
login-ready = Ready
# Before the row of provider buttons.
login-log-in-to = Log in to
login-more-providers = and { $count } more: type to find them
login-no-provider-matches = No provider matches. pi lists the ones it can log in to.
login-logging-in-to = Logging in to { $provider }
login-logged-in-to = Logged in to { $provider }
login-cancelled = Login to { $provider } cancelled
login-did-not-finish = Login to { $provider } did not finish
login-open-in-the-browser = Open in the browser
login-log-out = Log out
login-send = Send
login-use-an-api-key-instead = Use an API key instead
login-cancel = Cancel
login-close = Close
login-could-not-run-pi = could not run pi: { $error }
login-no-provider-list = pi did not list its providers
login-logout-failed = pi auth logout failed

## pi's version, and updates of pi and its extensions

piup-not-tested-chip = pi { $version } · not tested yet
piup-not-tested-tooltip = This app was tested with pi up to { $major }.{ $minor }.x. It should work; check for app updates.
piup-works = Works with this version of Pi Code.
piup-not-tested = Not tested with this app yet (tested up to { $major }.{ $minor }.x). It should work; if something breaks, check for app updates.
piup-too-new = This app supports pi { $major }.x. Update Pi Code first, or wait for a version that supports pi { $latest }.
piup-title = pi update
piup-update-pi = Update pi
piup-updating-pi-to = Updating pi to { $latest }
piup-check-for-app-updates = Check for app updates
piup-updating-package = Updating { $package }
piup-update = Update
piup-extension-updates = Extension updates
# After an update. { $label } is one of the "Updating …" texts above.
piup-done = { $label }: done.
piup-done-reloaded = { $label }: done. Open sessions were reloaded.
# Some sessions were reloaded; these were not, because pi is working in them.
piup-done-reload = { $label }: done. Sessions where pi is working keep the previous version until you reload them (⌘⇧R).
piup-failed = { $label } failed: { $error }
# The button next to the pi version, and how its check ended.
piup-check = Check pi and extensions for updates
piup-checking = Checking…
piup-up-to-date = pi and its extensions are up to date.
piup-check-failed = Could not check for updates: { $error }
# In the title bar, when extensions have updates.
piup-extensions = { $count ->
    [one] { $count } extension
   *[other] { $count } extensions
}
piup-update-all = Update all { $count }
piup-updating-extensions = { $count ->
    [one] Updating { $count } extension
   *[other] Updating { $count } extensions
}

appup-available = Pi Code { $version } is available
appup-title = Pi Code update
appup-about = It downloads in the background. When it is ready, "Restart to update" appears in the title bar.
appup-download = Download
appup-see-changes = See the changes

## Running pi

pi-not-found = pi was not found. Install pi or set its path in PI_EXECUTABLE.
pi-version-unreadable = Could not read the version of { $program }: { $details }
pi-too-old = Installed pi { $version } ({ $program }) is too old: this app needs pi { $needed } or newer. Update pi, then reopen the app.
pi-too-new = Installed pi { $version } ({ $program }) is a new major version: this app supports pi { $major }.x. Check for app updates.
# A setup names a pi that is not there.
pi-no-such-file = there is no such file
pi-could-not-run-pi = could not run pi: { $error }
pi-update-failed = pi update failed
pi-unexpected-output = unexpected output `{ $output }`
pi-exited-with = exited with { $status }
pi-timed-out = timed out and could not be stopped: { $error }
pi-no-answer = no answer within { $seconds } s
pi-exited-before-rename = pi exited before renaming the session
pi-rename-failed = rename failed
pi-process-stopped = the process has stopped
pi-process-no-input = the process does not accept input

## Updating the app

update-not-in-dev-build = updates work in the installed app, not in a development build
update-download-gone = the downloaded update is gone; it will be downloaded again
update-could-not-restart = could not restart to update: { $error }
update-app-not-found = could not find the app to relaunch: { $error }
update-could-not-relaunch = could not relaunch: { $error }; open the app again
update-unexpected-answer = unexpected answer from GitHub: { $error }
update-could-not-run-curl = could not run curl: { $error }
update-rate-limited = GitHub limits update checks from this network for now. The app tries again later by itself.
update-github-did-not-answer = GitHub did not answer: { $error }
update-no-home = no home directory
update-no-app-inside = the download has no app inside
update-wrong-app = the download is not Pi Code { $version } ({ $identifier } { $found })
update-cannot-write-move = could not write next to the app in { $folder } ({ $error }); move the app to a folder you can write to
update-app-does-not-run = the download has no working app: { $error }
update-wrong-version = the download is not Pi Code { $version } ({ $found })
update-cannot-write = could not write next to the app in { $folder } ({ $error })
update-could-not-replace = could not replace the app: { $error }
update-could-not-install = could not install the update: { $error }
update-app-has-no-name = the app has no name
update-missing-key = the download has no { $key }
update-not-signed-by-developer = the update is not signed by the developer of Pi Code, so it was not installed and this version stays ({ $error })
update-not-signed = Pi Code { $version } has no signature, so it was not installed and this version stays. A new release gets its signature when all of its builds are done.
update-signature-not-valid = the signature of Pi Code { $version } is not valid, so it was not installed and this version stays
update-signature-other-version = the signature of Pi Code { $version } is for version { $found }, so it was not installed and this version stays
update-signature-other-file = the signature of the update does not cover { $file }, so it was not installed and this version stays
update-download-changed = the download is not the file that was signed, so it was not installed and this version stays

## Deleting a session file

trash-failed = the file could not be moved to the Trash
trash-failed-recycle-bin = the file could not be moved to the Recycle Bin
trash-no-tool = no trash tool found (install gio, kioclient or trash-cli)

## Dates and durations

# { $month } is a number from 1 to 12.
month-short = { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
}
# When a message was sent: "12 Nov 14:05", "12 Nov 2025 14:05" and, in the
# tooltip, "12 Nov 2025, 14:05:09".
time-this-year = { $day } { month-short } { $time }
time-other-year = { $day } { month-short } { $year } { $time }
time-full = { $day } { month-short } { $year }, { $time }
# How long ago a session was used, next to it in the sidebar: "now", "5m",
# "2h", "3d". Keep it short.
age-now = now
age-minutes = { $count }m
age-hours = { $count }h
age-days = { $count }d
# How long a tool ran: "850 ms", "4.2 s", "3 m 05 s".
duration-ms = { $ms } ms
duration-s = { $seconds } s
duration-m-s = { $minutes } m { $seconds } s
# The time left until a limit resets or the prompt cache expires.
until-under-a-minute = under a minute
until-minutes = { $minutes } min
until-hours = { $hours } hr { $minutes } min
until-days = { $days } d { $hours } h
# The limits of a subscription plan.
limit-weekly = weekly limit
limit-monthly = monthly limit
# In the bar at the bottom of the window; very little room.
status-limit-monthly = Monthly
status-limit-weekly = Weekly
status-limit-daily = Daily
status-limit-hours = { $hours }h
status-usage-context = Context { $percent }%
# In place of the cost: the model runs on this computer.
status-usage-local = Local
status-usage-tooltip = Click for the details
limit-daily = daily limit
limit-hours = { $hours }-hour limit
limit-minutes = { $minutes }-minute limit

## pi setups: a pi of its own for a project

setups-not-a-list = "pi_setups" must be a list of setups.
setups-no-name = Setup { $number } in "pi_setups" has no "name" and was left out.
setups-duplicate = There are two setups named "{ $name }"; the second was left out.
setups-project-twice = { $project } is listed in the setups "{ $first }" and "{ $second }"; it runs on "{ $first }".
# pi is working in these projects, so their sessions were not restarted.
setups-reload-to-apply = The pi setup changed for { $projects }. Reload its sessions (⌘⇧R) when pi is done, so they use it.
# The section of Settings.
setups-title = pi setups
setups-about = A setup says how pi runs for its projects: which pi, and which agent folder with its own accounts, settings and extensions. A project that is in no setup runs on the default pi. Variables and arguments for pi are set in settings.json.
# The pi found on the system, with its own agent folder.
setups-default = Default
# The menu of a project in the sidebar.
setups-menu-title = Run this project on
setups-manage = Manage setups…
setups-new = New setup
# The name a new setup gets.
setups-new-name = Setup { $number }
setups-remove = Remove setup
setups-field-name = Name
setups-field-agent-dir = Agent folder
setups-field-pi = pi
# Shown in the empty pi field of a setup.
setups-field-pi-placeholder = The pi found on the system
setups-projects = { $count ->
    [one] { $count } project
   *[other] { $count } projects
}
# A setup also sets environment variables and arguments in settings.json.
setups-extras = Variables: { $variables }, arguments: { $arguments }
# Above the list of model providers: whose accounts they are.
setups-providers-of = Accounts of

## Setups on other machines

# Section on the Settings page: machines that run pi for the app, reached with ssh.
remote-title = Other machines
remote-about = pi runs on another machine and the app connects to it with ssh. pi goes on working there when you close the app or lose the connection. Signing in with ssh must work without a password. On the first connection the app puts a small helper program into ~/.pi-gpui on that machine; deleting the folder removes it.
remote-new = Add machine

# What comes after "ssh": a name from ~/.ssh/config or user@address.
remote-field-host = Address for ssh
remote-field-pi-placeholder = pi, as found on that machine
remote-connected = Connected to { $host }
remote-connecting = Connecting to { $host }…
remote-installing = Setting up { $host }…
remote-retry = Connect again
remote-reload = Reload pi and the open sessions on this machine
remote-goes-on = pi goes on working on { $host }. The green dot in the sidebar shows it; you can stop it there.
remote-add-project = Add project
remote-no-projects = No projects yet
remote-folder-placeholder = Folder on that machine
# The dialog that chooses a folder there. $name is the name of the setup.
remote-folder-title = Add a project on { $name }
# In place of the version in the sidebar; very little room.
remote-no-pi = no pi

# The panel of a machine, opened from its row in the sidebar.
machine-panel-open = Status, sessions and updates of this machine
# Under a number: how many pi processes there do this.
machine-panel-working = Working
machine-panel-asking = Waiting for you
machine-panel-idle = Idle
machine-panel-system = System
# Since when the machine is on; the value is one of the three times below.
machine-panel-uptime = Running for
# Busy cores on average over the last minute.
machine-panel-load = Load
machine-panel-load-of = { $load } of { $cores } cores
machine-panel-memory = Memory used
machine-panel-disk-free = Disk free
# An amount of memory or disk, like "8 GB of 16 GB".
machine-panel-of = { $part } of { $total }
machine-panel-days = { $days } d { $hours } h
machine-panel-hours = { $hours } h { $minutes } min
machine-panel-minutes = { $minutes } min
machine-panel-check = Check for updates
machine-panel-reload = Reload pi
machine-panel-old-helper = The helper on this machine is from an older version of the app. It is replaced when you press Reload pi while nothing is working here.

remote-not-a-folder = That is not a folder.
remote-offline-title = No connection to { $host }
remote-chip-offline = { $host }: no connection
remote-try-in-a-terminal = Try it in a terminal
remote-setups-not-a-list = "remote_setups" must be a list of setups.
remote-setups-no-host = Setup { $number } in "remote_setups" has no "host" that ssh can use, so it is left out.
remote-upload-failed = { $file } could not be copied to { $host }: { $error }
remote-upload-folder = { $file } is a folder. Only files can be attached to a session on another machine.
remote-upload-too-big = { $file } is too big to attach. Files up to 100 MB can be copied to another machine.

# Above the message field while the connection is lost.
remote-chat-offline = No connection. pi goes on working on { $host }; connecting again…
remote-chat-sending = Sending
remote-chat-cut-off = pi stopped while there was no connection, before it was done. Tell it to go on.

# $reason is a sentence from below or ssh's own words.
machine-not-connected = No connection to { $host }: { $reason }
machine-no-answer = { $host } does not answer.
machine-lost = The connection to { $host } was lost.
machine-no-login = { $host } refused to sign in. ssh must work with a key, without a password.
machine-unknown-host-key = ssh does not know the key of { $host } yet. Connect once with ssh in a terminal and confirm it.
machine-no-ssh = ssh could not be started: { $error }
machine-other-version = { $host } has a helper of another version of the app that is still working. Update the app on both computers.
machine-unknown-system = { $host } runs { $system }. pi can run there for the app only on macOS and Linux (x86_64 and arm64).
machine-program-missing = The helper for { $target } is missing from this build of the app.
machine-install-failed = The helper could not be started on { $host }.
machine-pi-gone = pi stopped while there was no connection, for example because the machine was restarted. The session is saved; reload it to go on.

# After "pi stopped": why.
machine-pi-taken = This session was opened in another window or on another computer.
machine-wrong-project = This project is on a machine that no setup names any more.
pi-not-found-there = pi was not found on { $host }. Install it there, or set its path in Settings.


## Permissions, project trust, queues and background attention

perm-mode-plan = Plan (Read-only)
perm-mode-plan-short = Plan
perm-mode-plan-desc = Explore and plan only; no file writes or mutating commands.
perm-mode-dont-ask = Don't Ask (Strict)
perm-mode-dont-ask-short = Strict
perm-mode-dont-ask-desc = Deny tools that would require approval without prompting.
perm-mode-default = Ask Before Running
perm-mode-default-short = Ask
perm-mode-default-desc = Prompt for approval on edits, writes, and shell commands.
perm-mode-accept-edits = Accept Edits
perm-mode-accept-edits-short = Accept Edits
perm-mode-accept-edits-desc = Auto-approve file edits; still prompt for shell commands.
perm-mode-auto = Auto
perm-mode-auto-short = Auto
perm-mode-auto-desc = Approve routine tools automatically; ask on risky actions.
perm-mode-bypass = Bypass All Checks
perm-mode-bypass-short = Bypass
perm-mode-bypass-desc = Run all tools without interactive approval prompts.
perm-popover-title = Permission Mode
perm-popover-subtitle = Ordered from read-only to full local autonomy
perm-mode-tooltip = Permission mode: { $mode }
perm-banner-queue = { $current } of { $total }
perm-risk-high = High risk
perm-risk-review = Review
perm-risk-low = Low risk
perm-subagent-badge = Subagent
perm-destructive-alert = Destructive command:
perm-details-show = Details
perm-details-hide = Hide details
perm-allow-once = Allow Once
perm-allow-session = Allow Session
perm-allow-always = Always Allow
perm-allow-always-rule = Always ({ $rule })
perm-reject = Reject
perm-reason-toggle = Reason…
perm-reason-placeholder = Optional reason for rejecting…
perm-send-denial = Send Denial

trust-banner-title = This project can change how Pi behaves
trust-banner-body = { $path } contains project resources (settings, extensions, skills, prompts, themes, or system prompts). Pi will not load them unless you trust this project.
trust-and-remember = Trust & Remember
trust-this-session = Trust for This Session
trust-dont-trust = Don't Trust
trust-parent-folder = Trust Parent Folder
trust-untrusted-notice = Project resources are not trusted, so Pi is running without them.
trust-button = Trust…

chat-pause = Pause
chat-pausing = Pausing…
chat-pause-tooltip = Pause cleanly after the current step (Esc to stop immediately)
chat-pausing-force-stop-tooltip = Pausing after current step — click again to stop immediately
chat-resume = Resume
chat-continue = Continue
chat-follow-up = Queue
chat-paused-title = Paused
chat-stopped-title = Stopped before finishing
chat-queue-header = { $count ->
    [one] 1 queued message
   *[other] { $count } queued messages
}
chat-queue-steer-badge = Steer
chat-queue-followup-badge = Follow-up
chat-queue-clear = Clear all
chat-plan-ready = Plan ready
chat-plan-keep-planning = Keep Planning
chat-plan-execute-auto = Execute (Auto)
chat-plan-execute-accept-edits = Execute (Accept Edits)
chat-plan-execute-prompt = Proceed and execute the plan.
chat-post-turn-files = { $count ->
    [one] 1 file updated
   *[other] { $count } files updated
}
chat-post-turn-review = Review Changes

titlebar-need-you = { $count } need you
titlebar-need-you-tooltip = Jump to the next session waiting for you
titlebar-approval-waiting = { $count ->
    [one] 1 approval waiting
   *[other] { $count } approvals waiting
}


## Pie transcript: thoughts, codemode and completed-turn folding

chat-thought-label = Thought
chat-thought-steps = { $count } steps
chat-codemode-label = Code
chat-codemode-lines = { $count ->
    [one] 1 line
   *[other] { $count } lines
}
chat-group-worked = { $count ->
    [one] Worked · 1 step
   *[other] Worked · { $count } steps
}
chat-group-scripts = Ran { $count } scripts
chat-group-tools = { $count } tool calls
chat-group-failed = { $count } failed
chat-turn-worked-for = Worked for { $duration }
chat-turn-thought-for = Thought for { $duration }
chat-turn-worked-fallback = Thought & worked
narrator-dur-s = { $secs }s
narrator-dur-m = { $mins }m
narrator-dur-ms = { $mins }m { $secs }s
narrator-dur-h = { $hours }h
narrator-dur-hm = { $hours }h { $mins }m
narrator-thinking = Thinking…
narrator-working = Working…
narrator-completed = { $count } completed
narrator-more = +{ $count } more
narrator-live-reading = Reading { $target }
narrator-live-reading-file = Reading file…
narrator-live-creating = Creating { $target }
narrator-live-creating-file = Creating file…
narrator-live-editing = Editing { $target }
narrator-live-editing-file = Editing file…
narrator-live-running = Running { $target }
narrator-live-running-cmd = Running command…
narrator-live-searching = Searching "{ $target }"
narrator-live-searching-code = Searching codebase…
narrator-live-finding = Finding { $target }
narrator-live-finding-files = Finding files…
narrator-live-script = Running script · { $target }
narrator-live-script-generic = Running script…
narrator-edited-one = Edited { $first }
narrator-edited-two = Edited { $first }, { $second }
narrator-edited-many = Edited { $first } & { $rest } more
narrator-read-one = Read { $first }
narrator-read-two = Read { $first }, { $second }
narrator-read-many = Read { $first } & { $rest } more
narrator-ran-one = Ran { $first }
narrator-ran-many = Ran { $first } & { $rest } more
narrator-searched-one = Searched "{ $first }"
narrator-searched-many = Searched "{ $first }" & { $rest } more
narrator-facet-edit = { $count ->
    [one] Edited 1 file
   *[other] Edited { $count } files
}
narrator-facet-read = { $count ->
    [one] Read 1 file
   *[other] Read { $count } files
}
narrator-facet-command = { $count ->
    [one] Ran 1 command
   *[other] Ran { $count } commands
}
narrator-facet-search = { $count ->
    [one] Searched 1 time
   *[other] Searched { $count } times
}
narrator-facet-script = { $count ->
    [one] Ran 1 script
   *[other] Ran { $count } scripts
}
narrator-facet-tool = { $count ->
    [one] 1 tool call
   *[other] { $count } tool calls
}


## Phase 3: Diff review comments, git worktrees and integrated terminal

changes-comment-placeholder = Add review comment…
changes-comment-save = Add
changes-comment-cancel = Cancel
changes-comment-line-tooltip = Click to add a review comment on this line
changes-send-comments = { $count ->
    [one] Send 1 comment
   *[other] Send { $count } comments
}
changes-clear-comments = Clear
changes-review-prompt-header = Please address these review comments on the current changes:

worktree-create-tooltip = Git worktrees
worktree-title = Git Worktrees
worktree-branch-placeholder = New branch name (e.g. feat/my-task)…
worktree-create-button = Create
worktree-cancel-button = Cancel
worktree-open-button = Open
worktree-remove-button = Remove
worktree-main-badge = main
worktree-created = Opened worktree { $branch }
worktree-removed = Removed worktree
worktree-none = No extra worktrees yet

panel-terminal = Terminal
menu-terminal = Terminal
terminal-no-workspace = Open a project session to start a terminal
terminal-clear = Clear terminal
terminal-restart = Restart shell
terminal-exited = Shell exited ({ $code })
terminal-failed = Could not start shell: { $error }


## Phase 1 Upgrade: Landing hero, context strip, unified tray and jump-to-latest

chat-landing-headline = What should we build in { $project }?
chat-jump-to-latest = Jump to latest
chat-recovery-title = Run interrupted
chat-recovery-default-summary = Previous run stopped before finishing.
chat-recovery-unresolved-tools = { $count ->
    [one] 1 unresolved tool call from previous run
   *[other] { $count } unresolved tool calls from previous run
}
chat-recovery-discard = Discard

tray-show-secondary = Show
tray-collapse-queued = Collapse queued items
tray-collapsed-annotations = { $count ->
    [one] 1 annotation
   *[other] { $count } annotations
}
tray-collapsed-queued = { $count } queued
tray-collapsed-post-turn = Files updated

context-local-label = Local
context-worktree-label = Worktree
context-local-tooltip = Running directly in this repository. Click to isolate this session in a new Git worktree on first send.
context-worktree-armed-tooltip = Armed: creates an isolated Git worktree when you send the first message. Click to switch back to Local.
context-open-project = Open Project Folder…
context-branches-header = Branches
context-branch-tooltip = Current git branch: { $branch }
context-branch-dirty-tooltip = Current git branch: { $branch } ({ $count } uncommitted)
context-branch-dirty-count = { $count } changed
context-new-worktree-chat = New Worktree Chat…
context-branch-switch-failed = Could not switch to { $branch }: { $error }
context-worktree-promote-failed = Could not create worktree: { $error }
context-worktree-promoting = Creating isolated worktree…

## Phase 2 Upgrade: Context chips, GitHub # refs, paste folding, slash groups and permission UX

ctx-kind-quote = Quote
ctx-kind-annotations = Annotations
ctx-kind-github = GitHub
ctx-kind-sidecar-linked = Linked Main
ctx-kind-sidecar-conclusion = Sidecar
ctx-remove = Remove
ctx-copy = Copy
ctx-expand-into-editor = Expand into editor

gh-ref-loading = Loading GitHub PRs and issues…
gh-ref-group-prs = Pull Requests
gh-ref-group-issues = Issues

paste-snippet-chip = Pasted text · { $count } lines
paste-snippet-expand-hint = Click to expand ({ $count } lines)

slash-group-commands = Commands
slash-group-prompts = Prompt Templates
slash-group-skills = Skills

perm-rules-none = No custom permission rules configured
perm-rules-count = { $count ->
    [one] 1 custom permission rule active
   *[other] { $count } custom permission rules active
}
perm-project-access = Project Access
perm-project-access-explain = Controls whether local .pi/ settings, skills, and extensions in this repository are loaded.
perm-access-full = Full Access
perm-access-asked = Needs Trust
perm-access-untrusted = Restricted
perm-diff-more-lines = +{ $count } more lines

composer-attach-tooltip = Attach files or images
composer-attach-prompt = Attach files
model-provider-all = All

## Phase 3 Upgrade: Thinking modes, Codemode details, user bubbles, checkpoints, minimap & lightbox

settings-thinking-display = Thinking blocks
settings-thinking-display-about = How model reasoning is shown: hidden, collapsed summary, or expanded by default.
settings-thinking-hidden = Hidden
settings-thinking-summary = Summary
settings-thinking-expanded = Expanded

user-edit-tooltip = Edit and resend message
user-edit-cancel = Cancel
user-edit-send = Send
user-resend-tooltip = Resend message
user-msg-show-full = Show full message
user-msg-show-less = Show less

tool-diff-badge-tooltip = Click to review changes in Diff panel
codemode-calls-badge = { $count ->
    [one] 1 call
   *[other] { $count } calls
}
codemode-show-all = Show all { $count } calls
codemode-show-fewer = Show fewer calls
codemode-drawer-script = Script
codemode-drawer-output = Output & Console
codemode-drawer-error = Script Error

turn-modified-files = { $count ->
    [one] Modified 1 file
   *[other] Modified { $count } files
}
turn-files-review = Review

checkpoint-restore-tooltip = Restore working tree to before this turn
checkpoint-restore-title = Restore files to checkpoint?
checkpoint-restore-body = This resets files in your working tree to the snapshot taken right before this turn. Your Git HEAD and commits are untouched.
checkpoint-computing-diff = Checking modified files…
checkpoint-no-changes = Working tree already matches this checkpoint.
checkpoint-cancel = Cancel
checkpoint-confirm = Restore Files
checkpoint-restored = { $count ->
    [one] Restored 1 file from checkpoint.
   *[other] Restored { $count } files from checkpoint.
}
checkpoint-restore-failed = Could not restore checkpoint: { $error }

lightbox-image = Image preview
lightbox-open-external = Open externally
lightbox-click-to-zoom = Click to inspect image

## Phase 4 Upgrade: Rich Markdown alerts, code header copy feedback & universal annotations

md-alert-note = Note
md-alert-tip = Tip
md-alert-important = Important
md-alert-warning = Warning
md-alert-caution = Caution
md-code-label = code
md-copied = Copied

annot-source-transcript = Transcript
annot-source-diff = Diff
annot-source-terminal = Terminal
annot-action-annotate = Annotate
annot-action-sidecar = Ask Sidecar
annot-action-quote = Quote
annot-modal-title = Add Annotation
annot-note-placeholder = Add your note or question about this excerpt…
annot-send-main = Send to Main
annot-add-to-pool = Add to Pool
annot-pool-chip-label = { $count ->
    [one] 1 annotation
   *[other] { $count } annotations
}
annot-tray-header = { $count ->
    [one] 1 pending annotation
   *[other] { $count } pending annotations
}
annot-tray-insert = Insert into Composer
terminal-annotate-tooltip = Annotate recent terminal output

## Phase 5 Upgrade: Sidecar companion chat thread

panel-sidecar = Sidecar
menu-sidecar = Sidecar
sidecar-linked = Linked
sidecar-standalone = Standalone
sidecar-linked-tooltip = Automatically carries the latest main-chat context into Sidecar prompts.
sidecar-standalone-tooltip = Runs an independent Sidecar thread without main-chat context.
sidecar-send-conclusion = Send to Main
sidecar-send-conclusion-tooltip = Attach the latest Sidecar answer as a context chip in the main composer.
sidecar-new-thread = New Sidecar thread
sidecar-empty-hint = Ask Sidecar a side question without interrupting the main chat.
sidecar-no-workspace = Open a project session to start Sidecar.

## Tabs & Right Inspector Workbench Upgrade

inspector-title = Inspector
inspector-new-tab = New tab
inspector-tab-actions = Tab actions
inspector-close-tab = Close Tab
inspector-close-others = Close Other Tabs
inspector-close-right = Close Tabs to the Right
inspector-close-all = Close All Tabs
inspector-empty-title = No tabs open
inspector-empty-about = Open Files, Changes, Terminal, Sidecar, or Session Info from + above or directly below.
inspector-open-in-finder = Reveal in Finder
inspector-copy-relative-path = Copy Relative Path
inspector-copy-file-list = Copy Modified File List
inspector-tab-session-info = Session Info
inspector-tab-review = Review
inspector-turn-review-scope = For Turn
inspector-turn-review-show-all = Show all changes
inspector-turn-review-empty = No uncommitted changes remain for this turn’s files.
inspector-file-diff-scope = File Diff
inspector-file-diff-empty = No uncommitted changes remain for this file.

titlebar-history-back = Back
titlebar-history-forward = Forward
titlebar-back-to-session = Back to Session

session-info-overview = Overview
session-info-commands = Commands & Skills
session-info-runtime = Runtime
session-info-no-session = Open a project session to inspect its runtime state.
session-info-model = Model
session-info-thinking = Thinking
session-info-permission = Permission Mode
session-info-workspace = Workspace
session-info-session-file = Session File
session-info-ephemeral = Unsaved session
session-info-context = Context Window
session-info-tokens = Token Usage
session-info-tokens-in = Input
session-info-tokens-out = Output
session-info-tokens-cache-read = Cache Read
session-info-tokens-cache-write = Cache Write
session-info-cost = Estimated Cost
session-info-activity = Transcript Activity
session-info-turns = Turns
session-info-messages = Messages
session-info-tool-calls = Tool Calls
session-info-budget = Context Breakdown
session-info-capabilities = Runtime Capabilities
session-info-cap-supported = Supported
session-info-cap-unavailable = Unavailable
session-info-commands-empty = No slash commands or skills reported by pi yet.
session-info-open-full = Session Info →

## Theme Presets

settings-preset-pie-sub = Crisp white & graphite
settings-preset-pure-black-sub = High-contrast OLED black
settings-preset-vesper-sub = Obsidian & warm amber
settings-preset-forge-sub = Atelier light · Forge copper
settings-preset-rust-sub = Parchment light · Cast iron
settings-preset-ink-sub = Paper light · Celadon ink
settings-preset-geist-sub = Monochrome & ice blue
settings-preset-ayu-sub = Deep navy & amber
settings-preset-tokyo-night-sub = Cobalt, lavender & cyan
settings-preset-catppuccin-sub = Latte & Mocha pastel
settings-preset-emerald-sub = Forest jade & slate

## Notifications

notif-turn-complete = Turn finished
notif-permission-needed = Approval requested for { $tool }

## Settings Center Shell & Navigation

settings-group-personal = Personal
settings-group-extensions = Extensions
settings-group-integrations = Integrations
settings-group-coding = Coding

settings-tab-general = General
settings-tab-general-sub = Language, notifications, external editor, and workspace defaults
settings-tab-appearance = Appearance
settings-tab-appearance-sub = Themes, typography, transcript density, and motion
settings-tab-composer = Composer
settings-tab-composer-sub = Send key, post-turn actions, and default model or thinking level
settings-tab-shortcuts = Shortcuts
settings-tab-shortcuts-sub = Keyboard shortcuts across chat, inspector, and plugins
settings-tab-features = Features
settings-tab-features-sub = First-party pi-rs runtime capability flags
settings-tab-mcp = MCP
settings-tab-mcp-sub = Model Context Protocol servers, tools, and authentication
settings-tab-skills = Skills
settings-tab-skills-sub = Reusable slash-command skills across global and project folders
settings-tab-plugins = Plugins & Packages
settings-tab-plugins-sub = App UI plugins, Pi native plugins, and JavaScript packages
settings-tab-pi-setups = Pi & Setups
settings-tab-pi-setups-sub = Local and SSH Pi runtimes, updates, trust, and RPC diagnostics
settings-tab-providers = Providers
settings-tab-providers-sub = Provider accounts, API keys, and OAuth sign-in
settings-tab-usage-budget = Usage & Budget
settings-tab-usage-budget-sub = Token spend tracking, limits, and budget calibration
settings-tab-projects = Projects
settings-tab-projects-sub = Startup context inspection across single and multi-repo workspaces
settings-tab-git = Git
settings-tab-git-sub = Worktrees, turn checkpoints, diff viewer, and repository identity
settings-tab-permissions = Permissions
settings-tab-permissions-sub = Permission modes and declarative Deny / Ask / Allow tool rules
settings-tab-sessions = Sessions
settings-tab-sessions-sub = Queue delivery, auto-compaction, auto-retry, and session storage

settings-search-placeholder = Search settings…
settings-search-no-results = No matching settings found.
settings-setup-default = Default
settings-window-maximize = Maximize
settings-window-restore = Restore
settings-reload-sessions = Reload Sessions
settings-copy-path = Copy path
settings-open-in-editor = Open in Editor
settings-close-preview = Close preview
settings-remote-local-only-banner = Current project is on SSH host "{ $host }". This page edits local setup config only; manage remote hosts in Pi & Setups.

settings-search-language = Language
settings-search-language-desc = Interface language and custom .ftl files
settings-search-notifications = Desktop Notifications
settings-search-notifications-desc = Notify when turns finish or require approval
settings-search-editor = External Editor
settings-search-editor-desc = Editor used for Open in Editor actions
settings-search-sidecar = Annotations & Sidecar
settings-search-sidecar-desc = Selection floating pill and linked Sidecar context
settings-search-updates = Workspace & Updates
settings-search-updates-desc = File tabs placement and automatic app updates
settings-search-theme = Theme & Presets
settings-search-theme-desc = Light/Dark mode and 11 dual-track theme presets
settings-search-color-studio = Color Studio & .pie-theme.json
settings-search-color-studio-desc = Edit 26 semantic tokens per track with live preview, WCAG 2.1 checks, and theme import/export
settings-search-fonts = Typography & Scale
settings-search-fonts-desc = UI scale, fonts, tab width, and scrollbars
settings-search-transcript = Transcript Display
settings-search-transcript-desc = Thinking blocks, density, turn metadata, and reduced motion
settings-search-send-key = Send Key
settings-search-send-key-desc = Return vs Mod+Return to send messages
settings-search-post-turn = Post-Turn Action Bar
settings-search-post-turn-desc = Quick Review Changes and Terminal buttons after a turn
settings-search-agent-defaults = Default Model & Thinking
settings-search-agent-defaults-desc = Default provider, model, and thinking level for new sessions
settings-search-shortcuts = Keyboard Shortcuts
settings-search-shortcuts-desc = Search, customize, and detect conflicts across built-in and plugin shortcuts
settings-search-features = Runtime Feature Flags
settings-search-features-desc = Toggle hashline, memory, subagents, schedule, and more
settings-search-mcp = MCP Servers
settings-search-mcp-desc = Configure stdio and HTTP MCP tool servers
settings-search-skills = Skills Catalog
settings-search-skills-desc = Browse, preview, and create slash-command skills
settings-search-plugins = Plugins & Packages
settings-search-plugins-desc = Configure App Plugins and manage Pi extensions
settings-search-setups = Local Pi Setups
settings-search-setups-desc = Executables, agent directories, versions, and extension updates
settings-search-ssh = Remote SSH Setups
settings-search-ssh-desc = Manage SSH hosts and remote Pi installations
settings-search-trust = Trusted Projects
settings-search-trust-desc = Review and revoke trusted workspace folders
settings-search-rpc = Diagnostics & Config Files
settings-search-rpc-desc = Config file preview and live JSON-RPC payload recorder
settings-search-providers = Provider Accounts
settings-search-providers-desc = Sign in or manage API keys via pi auth
settings-search-usage = Usage & Budget
settings-search-usage-desc = Token metrics, spend history, and limits
settings-search-projects = Project Startup Context
settings-search-projects-desc = Inspect AGENTS.md, skills, and repository context budget
settings-search-worktree = Worktrees
settings-search-worktree-desc = Default local vs worktree mode and submodule checkout
settings-search-checkpoint = Turn Checkpoints
settings-search-checkpoint-desc = Hidden git-ref snapshots and max untracked size
settings-search-diff = Diff Viewer & Git CLI
settings-search-diff-desc = Whitespace, headers, wrapping, size cap, and git binary
settings-search-perm-mode = Permission Mode
settings-search-perm-mode-desc = Default and live session permission mode
settings-search-perm-rules = Declarative Tool Rules
settings-search-perm-rules-desc = Deny, Ask, and Allow tool rule lists
settings-search-queue = Queue Modes
settings-search-queue-desc = Steering and follow-up delivery modes
settings-search-compaction = Compaction, Retry & Storage
settings-search-compaction-desc = Auto-compaction thresholds, retries, and delete confirmation


## Settings Personal Tabs & Theme Popover

settings-enabled = On
settings-disabled = Off
settings-reload-after-change = Changes saved to Pi config. Reload sessions to apply immediately.
settings-preview-json = Preview JSON
settings-language-files = Custom Language Files
settings-language-files-about = Create or reveal user .ftl override files.
settings-notifications-title = Notify on turn completion & approvals
settings-notifications-about = Sends desktop notifications when a turn finishes or awaits permission approval.
settings-system-notifications = System Notification Settings
settings-editor-auto = Auto (Zed / System)
settings-editor-detected = Detected Editors
settings-editor-detected-about = Choose which editor opens files from Pi Code.
settings-editor-custom = Custom Editor Path
settings-editor-custom-about = Optional path to a binary or .app bundle (commits on Enter or blur).
settings-editor-custom-placeholder = /Applications/Cursor.app or code
settings-selection-pill = Selection Floating Pill
settings-selection-pill-about = Show Annotate / Ask Sidecar / Quote / Copy above selected transcript text.
settings-sidecar-linked = Link Sidecar to Main Thread
settings-sidecar-linked-about = Automatically attach the main session's latest turn summary to new Sidecar threads.

settings-theme-gallery-about = Select a dual-track palette with curated Light and Dark variants.
settings-ui-scale = Interface Scale
settings-ui-scale-about = Scales chrome, buttons, and labels independently from chat text.
settings-agent-font-size = Message Font Size
settings-agent-font-size-about = Font size for chat messages and markdown answers.
settings-buffer-font-size = Code Font Size
settings-buffer-font-size-about = Font size for code blocks, diffs, and the file viewer.
settings-ui-font = Interface Font
settings-ui-font-about = Font family for menus and controls (".SystemUIFont" for default).
settings-buffer-font = Monospace Font
settings-buffer-font-about = Font family for code blocks and diffs.
settings-content-width = Chat Column Width
settings-content-width-about = Maximum horizontal width of the conversation stream.
settings-tab-width = Editor Tab Width
settings-tab-width-about = Number of spaces used when expanding tabs in previews and diffs.
settings-transcript-density = Transcript Density
settings-transcript-density-about = Adjust vertical spacing between conversation rows.
settings-density-comfortable = Comfortable
settings-density-compact = Compact
settings-turn-metadata = Show Turn Metadata
settings-turn-metadata-about = Display tok/s usage badges and modified-file summaries under assistant replies.
settings-reduced-motion = Reduce Motion
settings-reduced-motion-about = Minimize non-essential UI animations.

settings-send-key-title = Message Submit Shortcut
settings-send-key-about = Choose whether Enter sends immediately or inserts a newline.
settings-send-key-return = Return to send
settings-send-key-mod-return = ⌘↩ to send
settings-post-turn-enabled = Show Post-Turn Action Bar
settings-post-turn-enabled-about = Display quick actions above the composer when a turn modifies files.
settings-post-turn-review-about = Show quick button to open turn changes in the Review diff panel.
settings-post-turn-terminal-about = Show quick button to open the workspace terminal (local projects only).
settings-pi-default-clear = Pi Default (clear override)
settings-default-thinking = Default Thinking Level
settings-default-thinking-about = Stored as defaultThinkingLevel in the selected setup's settings.json.
settings-default-model = Default Model
settings-default-model-about = Stored as defaultProvider and defaultModel for new sessions.
settings-default-model-offline-about = Open a session to populate all models, or reset to Pi Default anytime.
settings-agent-settings-file = Agent Settings File
settings-dictation-title = Voice Dictation (App Plugin)
settings-dictation-none = No dictation plugin detected
settings-dictation-about = Voice dictation is provided by optional App Plugins in Plugins & Packages.

settings-shortcuts-filter-placeholder = Filter shortcuts by name, category, or key…
settings-shortcuts-syntax-hint = Edit any built-in shortcut using GPUI syntax (e.g. cmd-shift-k, alt-enter, ctrl-alt-c) or symbols (⌘⇧K). Changes apply immediately.
settings-shortcuts-edit-placeholder = cmd-shift-k
settings-shortcuts-custom-badge = Custom
settings-shortcuts-default-hint = Default: { $default }
settings-shortcuts-conflict-with = Conflicts with: { $others }
settings-shortcuts-conflicts-count = { $count } conflicts
settings-shortcuts-reset = Reset
settings-shortcuts-reset-all = Reset All
settings-shortcuts-saved-notice = Shortcut updated and applied immediately.
settings-shortcuts-reset-notice = Shortcut restored to default.
settings-shortcuts-reset-all-notice = All custom shortcuts restored to defaults.
settings-shortcuts-plugin-readonly = Managed by plugin manifest
settings-shortcuts-err-empty = Enter a key combination.
settings-shortcuts-err-modifier-only = Include a non-modifier key (e.g. cmd-k).
settings-shortcuts-err-bare-key = Add a modifier (cmd-, ctrl-, or alt-) so typing isn't intercepted.
settings-shortcuts-err-invalid = Invalid keystroke syntax (example: cmd-shift-k).
shortcuts-cat-general = General
shortcuts-cat-chat = Chat
shortcuts-cat-inspector = Inspector & Navigation
shortcuts-cat-plugins = App Plugins
shortcuts-permission-mode = Switch Permission Mode
shortcuts-pause-run = Pause Running Turn
shortcuts-force-abort = Force Stop Run
shortcuts-approve-once = Approve Tool Once
shortcuts-approve-session = Approve Tool for Session
shortcuts-reject-permission = Reject Tool Call

settings-more-appearance = More Appearance Settings…
sidebar-theme-tooltip = Quick Theme Switcher

## Pi & Setups Tab

settings-setup-name-empty = Setup name cannot be empty.
settings-setup-name-placeholder = Setup name
settings-setup-exec-placeholder = Optional pi executable path
settings-setup-dir-placeholder = Optional agent_dir path
settings-setup-projects-count = { $count ->
    [one] 1 project
   *[other] { $count } projects
}
settings-local-setups-about = Local Pi executables and agent directories. Edit paths inline and press Enter or blur to save.
settings-checking = Checking…
settings-update-pi-to = Update to v{ $version }
settings-update-extensions = Update Extensions
settings-update-extensions-count = Update { $count } Extensions
settings-update-log-ok = Last update succeeded
settings-update-log-failed = Last update failed
settings-view-update-log = View Update Log
settings-hide-log = Hide Log
settings-add-setup = Add Setup
settings-remove = Remove
settings-trust-about = Project trust decisions stored in trust.json for the selected setup.
settings-trust-empty = No saved project trust decisions for this setup yet.
settings-trusted = Trusted
settings-untrusted = Untrusted
settings-trust-action = Trust
settings-untrust-action = Untrust
settings-forget-trust = Forget decision
settings-diagnostics-about = Inspect local Pi configuration files and record live JSON-RPC traffic.
settings-reveal-only = Reveal only
settings-rpc-recording = Record JSON-RPC Payloads
settings-rpc-recording-about = Capture up to 200 recent inbound and outbound RPC messages in memory for troubleshooting.
settings-view-payload-log = View Payload Log
settings-clear = Clear
settings-rpc-log-empty = No RPC payloads recorded yet. Enable recording and interact with a session.
settings-reconnect = Reconnect
settings-remote-invalid-host = Enter a valid SSH host (for example me@example.com or an ~/.ssh/config alias).













## Providers & Plugins Tabs

settings-providers-setup-about = Switch between local and SSH setups to manage each setup's pi auth credentials.
settings-providers-reveal-auth = Reveal auth.json
settings-providers-refresh = Refresh
settings-providers-cli-note = Credentials are managed strictly through pi auth CLI commands; auth.json is never modified directly.
settings-providers-invalid-title = Credentials Needing Repair
settings-providers-invalid-hint = Reported invalid by pi auth check. Run CLI logout + re-login or inspect auth.json.
settings-providers-repair = Repair (Logout & Re-login)
settings-providers-custom-title = Custom Providers & models.json
settings-providers-custom-about = Structured custom provider endpoints, base URLs, and headers editor for models.json is planned for P1.
settings-providers-reveal-models = Reveal models.json

settings-plugins-track-app = App Plugins
settings-plugins-track-native = Pi Native Plugins
settings-plugins-track-js = Pi JS Packages
settings-plugins-app-about = Local stdio plugins that extend Pi Code with commands, tool views, and settings.
settings-plugins-folder-title = Plugins Directory
settings-plugins-folder-about = Drop plugin folders containing plugin.json into { $folder }.
settings-plugins-open-folder = Open Folder
settings-plugins-reload = Reload Plugins
settings-plugins-reloaded = Plugin manifests reloaded.
settings-plugins-empty = No App Plugins installed yet.
settings-plugins-running = Running
settings-plugins-on-demand = On demand
settings-plugins-counts = { $commands } commands · { $settings } settings
settings-plugins-native-p1-summary = Managing Pi native extensions (discovery, enable/disable, load diagnostics) is planned for P1. You can run extension updates today from Pi & Setups.
settings-plugins-jump-setups = Open Pi & Setups
settings-plugins-js-p1-summary = Managing Pi JS/npm packages (packages in settings.json, pi install/remove/update) is planned for P1.

## Coding Tabs (Git, Permissions, Sessions)

settings-git-worktree-section = Worktrees & Branches
settings-git-worktree-section-about = Control how new coding sessions isolate changes in Git worktrees.
settings-git-default-mode = Default Workspace Mode
settings-git-default-mode-about = Start new sessions directly on the local workspace or inside an isolated worktree.
settings-git-mode-local = Local
settings-git-mode-worktree = Worktree
settings-git-submodules = Checkout Submodules in Worktrees
settings-git-submodules-about = Automatically initialize and update Git submodules when creating a new worktree.
settings-git-checkpoint-section = Turn Checkpoints
settings-git-checkpoint-section-about = Automatic snapshots before each assistant turn so changes can be restored safely.
settings-git-checkpoint-enabled = Enable Turn Checkpoints
settings-git-checkpoint-enabled-about = Capture workspace snapshots automatically before assistant edits.
settings-git-checkpoint-max-mb = Max Untracked File Size
settings-git-checkpoint-max-mb-about = Skip untracked files larger than this limit when creating checkpoints.
settings-git-diff-section = Diff Viewer
settings-git-diff-section-about = Configure how file diffs are computed and rendered in the Review panel.
settings-git-diff-ignore-ws = Ignore Whitespace (-w)
settings-git-diff-ignore-ws-about = Hide whitespace-only line changes in diff output.
settings-git-diff-raw-headers = Show Raw Diff Headers
settings-git-diff-raw-headers-about = Display unified diff hunk headers (@@ -a,b +c,d @@) above code blocks.
settings-git-diff-wrap = Wrap Long Lines
settings-git-diff-wrap-about = Soft-wrap long lines in the diff viewer instead of horizontal scrolling.
settings-git-diff-max-kb = Max Diff Size
settings-git-diff-max-kb-about = Truncate oversized diffs above this threshold to keep the UI responsive.
settings-git-cli-section = Git & GitHub CLI Environment
settings-git-cli-section-about = Verify the local Git executable and GitHub CLI (gh) authentication status.
settings-git-executable = Git Executable
settings-git-verify = Verify
settings-git-cli-missing = Could not execute { $path }.
settings-git-gh-cli = GitHub CLI (gh)
settings-git-gh-missing = gh was not found in PATH.
settings-git-gh-ready = Authenticated
settings-git-gh-not-auth = Not Authenticated
settings-git-not-found = Not Found
settings-git-repos-section = Workspace Repositories & Commit Identity
settings-git-repos-section-about = Manage repo-local user.name and user.email overrides for the active workspace and child repos.
settings-git-no-local-workspace = Open a local workspace to inspect its Git repositories and commit identities.
settings-git-rescan-repos = Rescan Repos
settings-git-no-repos-found = No Git repositories found in this workspace.
settings-git-identity-local-tag = local
settings-git-identity-global-tag = global
settings-git-identity-unset = No git user.name / user.email configured
settings-git-edit-local = Edit Local…
settings-git-identity-modal-title = Local Git Identity — { $repo }
settings-git-name-placeholder = Leave blank to inherit global user.name
settings-git-email-placeholder = Leave blank to inherit global user.email
settings-git-identity-clear = Clear Local Override
settings-git-identity-save = Save Local
settings-git-identity-saved = Local Git identity updated.

settings-perm-scope-global = Global Scope
settings-perm-scope-project-p1 = Project (.pi/settings.json · P1)
settings-perm-default-section = Global Default Permission Mode
settings-perm-default-section-about = Saved as permissions.defaultMode (canonical kebab-case) for new sessions in this setup.
settings-perm-high-risk = High Risk
settings-perm-default-active = Active default: { $mode }
settings-perm-default-unset = Using Pi's built-in default mode.
settings-perm-live-section = Active Session Live Mode
settings-perm-live-section-about = Apply a permission mode immediately to the currently focused session via RPC.
settings-perm-live-starting = Waiting for session ({ $workspace }) to finish starting…
settings-perm-legacy-badge = Legacy Pi
settings-perm-legacy-fallback = The active session's Pi runtime does not expose live permission RPC controls. Upgrade to pi-rs to switch modes live.
settings-perm-live-offline = No active session connected. Changes above will apply to newly opened sessions.
settings-perm-rules-section = Declarative Tool Rules (Deny > Ask > Allow)
settings-perm-rules-section-about = Deny rules always override Ask and Allow. When connected, rules sync live and persist to settings.json.
settings-perm-bucket-deny = Deny
settings-perm-bucket-ask = Ask
settings-perm-bucket-allow = Allow
settings-perm-rule-placeholder = e.g. Bash(rm -rf *) or Write(.env*)
settings-perm-rule-empty = Enter a tool permission rule pattern first.
settings-perm-add-rule = Add Rule
settings-perm-quick-presets = Quick presets:
settings-perm-bucket-empty = No rules in this bucket.

settings-sessions-queues-section = Message Queues
settings-sessions-queues-about = Control how steering and follow-up messages are delivered while a turn is running.
settings-sessions-live-badge = Live + Stored
settings-sessions-offline-badge = Stored Config
settings-sessions-live-desc = Changes apply immediately to the active session and save to settings.json.
settings-sessions-offline-desc = Changes save to settings.json for the selected setup and apply on next session start.
settings-sessions-steering = Steering Mode
settings-sessions-steering-about = Deliver queued steering prompts one at a time or batched together.
settings-sessions-follow-up = Follow-up Mode
settings-sessions-follow-up-about = Deliver follow-up prompts one at a time or all at once after the turn settles.
settings-sessions-queue-one = One at a time
settings-sessions-queue-all = All at once
settings-sessions-compaction-section = Auto-Compaction & Auto-Retry
settings-sessions-compaction-section-about = Configure context compaction thresholds and automatic transient-error retries.
settings-sessions-compaction = Auto-Compaction
settings-sessions-compaction-about = Automatically summarize older context when approaching the model context window.
settings-sessions-reserve-tokens = Reserve Tokens
settings-sessions-reserve-tokens-about = Tokens reserved for upcoming model output before triggering compaction.
settings-sessions-keep-recent = Keep Recent Tokens
settings-sessions-keep-recent-about = Minimum recent conversation tokens kept verbatim during compaction.
settings-sessions-retry = Auto-Retry
settings-sessions-retry-about = Automatically retry transient API or network failures with exponential backoff.
settings-sessions-max-retries = Max Retries
settings-sessions-max-retries-about = Maximum consecutive retry attempts before surfacing an error.
settings-sessions-base-delay = Retry Base Delay
settings-sessions-base-delay-about = Initial backoff delay before the first retry attempt.
settings-sessions-storage-section = Session Safety & Storage
settings-sessions-storage-section-about = Manage delete confirmation, read-only session logs, and hidden sessions.
settings-sessions-confirm-delete = Confirm Before Deleting Sessions
settings-sessions-confirm-delete-about = Prompt for confirmation before permanently removing a session file.
settings-sessions-folder-title = Sessions Storage Folder (Read-only)
settings-sessions-reveal-folder = Reveal Folder
settings-sessions-hidden-title = Hidden Sessions
settings-sessions-hidden-about = Sessions hidden from the sidebar stay on disk and can be restored anytime.
settings-sessions-restore-hidden = Restore Hidden Sessions
settings-sessions-hidden-restored = All hidden sessions have been restored to the sidebar.
changes-file-too-large = File diff exceeds the configured max diff size limit.


## Settings Center P1: Shared Banners, Features, Search Entries

settings-loading = Loading…
settings-preview = Preview
settings-scope-global = Global
settings-scope-project = This Project
settings-scope-workspace = Workspace ({ $name })
settings-untrusted-project-banner = { $path } has untrusted project resources. Trust this project to read or edit project-scoped settings, MCP servers, skills, or plugins.
settings-trust-project-btn = Trust Project
settings-project-trusted-notice = Project trusted and saved to trust.json.
settings-pi-rs-only-title = { $feature } requires the pi-rs runtime
settings-pi-rs-only-desc = The selected setup uses upstream JS pi, which does not support { $feature }. Switch to a pi-rs setup to configure this section.

settings-search-plugins-native = Pi Native Plugins
settings-search-plugins-native-desc = Manage compiled Rust plugins installed via pi plugin
settings-search-plugins-packages = Pi JS Packages & npm Gallery
settings-search-plugins-packages-desc = Install, update, and browse npm pi-package extensions
settings-search-providers-custom = Custom Providers (models.json)
settings-search-providers-custom-desc = Add OpenAI-compatible, Anthropic, Gemini, Ollama, or LM Studio endpoints

settings-features-section = First-Party Runtime Features
settings-features-section-about = Toggle built-in pi-rs capabilities per scope (Built-in < Global < Project/Workspace). Changes apply after reloading sessions.
settings-features-reset-scope = Reset Scope
settings-feature-inherit = Reset / Inherit
settings-feature-default-on = Default: On
settings-feature-default-off = Default: Off
settings-feature-source-global = Global
settings-feature-source-project = Project override
settings-feature-source-workspace = Workspace override
settings-feature-inherited = Inherited
settings-feature-inherited-global = Inherited (Global)
settings-feature-overridden-project = Overridden by project
settings-feature-overridden-workspace = Overridden by workspace
settings-feature-skills = Skills
settings-feature-skills-desc = Load SKILL.md directories and expose /skill:<name> commands.
settings-feature-prompt-templates = Prompt Templates
settings-feature-prompt-templates-desc = Load reusable prompt templates from ~/.pi/agent/prompts and .pi/prompts.
settings-feature-session-transfer = Session Transfer
settings-feature-session-transfer-desc = Allow exporting, importing, and branching session history across workspaces.
settings-feature-memory = Persistent Memory
settings-feature-memory-desc = Opt-in cross-session project memory tools and automatic recall.
settings-feature-subagents = Subagents
settings-feature-subagents-desc = Allow Pi to delegate parallel or isolated subtasks to child agents.
settings-feature-schedule = Scheduled Tasks
settings-feature-schedule-desc = Opt-in cron and delayed task automation inside Pi sessions.
settings-feature-hashline = Hashline Edits
settings-feature-hashline-desc = Use content-hashed line anchors for deterministic multi-line file edits.


## Settings Center P1: MCP & Skills

settings-filter-all = All
settings-refresh = Refresh
settings-edit = Edit
settings-delete = Delete
settings-confirm-delete = Confirm Delete
settings-cancel = Cancel
settings-save = Save
settings-reveal = Reveal
settings-show-all-more = Show { $count } more…

settings-mcp-section = MCP Servers
settings-mcp-section-about = Manage stdio and Streamable HTTP MCP servers in mcp.json and inspect live connection status and tools.
settings-mcp-add = Add Server
settings-mcp-add-title = Add MCP Server
settings-mcp-edit-title = Edit MCP Server
settings-mcp-empty = No MCP servers configured in this scope yet.
settings-mcp-probing = Checking live server status…
settings-mcp-scope-override = Project Override
settings-mcp-resources = Resources
settings-mcp-tools-count = { $count ->
    [one] 1 Tool
   *[other] { $count } Tools
}
settings-mcp-state-connected = Connected
settings-mcp-state-needs-auth = Needs Sign-In
settings-mcp-state-failed = Failed
settings-mcp-state-disabled = Disabled
settings-mcp-state-pending = Pending
settings-mcp-state-disconnected = Disconnected
settings-mcp-state-configured = Configured
settings-mcp-exp-codemode = Codemode
settings-mcp-exp-direct = Direct
settings-mcp-exp-deferred = Deferred
settings-mcp-exp-hidden = Hidden
settings-mcp-sign-in = Sign In
settings-mcp-sign-out = Sign Out
settings-mcp-oauth-waiting = Waiting for browser OAuth sign-in for { $name }…
settings-mcp-oauth-cancel = Cancel Sign-In
settings-mcp-oauth-done = Signed in to { $name }.
settings-mcp-signed-out = Signed out of MCP server.
settings-mcp-no-pi = Selected setup does not have a ready pi executable.
settings-mcp-field-name = Server Name
settings-mcp-field-desc = Description (optional)
settings-mcp-desc-placeholder = Short summary shown in system prompt…
settings-mcp-field-command = Command
settings-mcp-field-args = Arguments (space-separated)
settings-mcp-field-cwd = Working Directory (optional)
settings-mcp-cwd-placeholder = Defaults to project directory
settings-mcp-field-env = Environment Variables (one KEY=VALUE per line)
settings-mcp-field-url = Streamable HTTP URL
settings-mcp-field-bearer-env = Bearer Token Env Var (optional)
settings-mcp-field-headers = Custom Headers (one Header: Value per line)

settings-skills-commands-section = Skill Slash Commands
settings-skills-enable-commands = Enable /skill:<name> Autocomplete
settings-skills-enable-commands-desc = When disabled, /skill:<name> suggestions are hidden from autocomplete while manual invocation still works.
settings-skills-section = Skills Catalog
settings-skills-section-about = Discovered SKILL.md definitions from global and project skill directories.
settings-skills-search-placeholder = Filter skills…
settings-skills-import = Import…
settings-skills-import-prompt = Choose a SKILL.md file or skill folder to import
settings-skills-imported = Skill imported successfully.
settings-skills-new = New Skill
settings-skills-new-title = Create New Skill
settings-skills-new-name = Skill Name
settings-skills-new-name-placeholder = e.g. Release Helper
settings-skills-new-desc = Description
settings-skills-new-desc-placeholder = When should Pi apply this skill?
settings-skills-new-body = Instructions (Markdown)
settings-skills-new-body-placeholder = Write skill instructions…
settings-skills-create-btn = Create & Edit
settings-skills-empty = No matching skills found.
settings-skills-manual-only = Manual Only
settings-skills-manual-only-desc = Prevent Pi from invoking this skill automatically (disable-model-invocation: true).
settings-skills-shadowed = Shadowed
settings-skills-untrusted = Untrusted
settings-skills-trash = Trash
settings-skills-confirm-trash = Move to Trash
settings-skills-dirs-section = Skill Directories
settings-skills-create-open = Create & Reveal


## Settings Center P1: Pi Native Plugins, Pi JS Packages, npm Gallery & Custom Providers

settings-plugins-install = Install
settings-plugins-installed = Installed
settings-plugins-update = Update
settings-plugins-update-all = Update All
settings-plugins-native-about = Install, sync, and remove compiled Rust plugins managed by pi plugin.
settings-plugins-native-security = Native plugins load compiled dynamic libraries into Pi. Only install plugins from sources you trust.
settings-plugins-native-sync = Sync
settings-plugins-native-install-ph = github:owner/repo@tag, registry:id@version, URL, or local path…
settings-plugins-native-empty = No native plugins installed in this scope.
settings-plugins-js-about = Manage packages in settings.json ("packages") and run updates via pi.
settings-plugins-js-node-notice = Running pi-rs: prompt, skill, and theme packages work natively; JavaScript/TypeScript executable extensions require a local Node.js runtime.
settings-plugins-js-install-ph = npm:package-name, git:https://…, or local path…
settings-plugins-js-empty = No Pi JS packages configured yet.
settings-plugins-js-object-badge = Object Config
settings-plugins-gallery-title = npm pi-package Gallery
settings-plugins-gallery-about = Browse public npm packages tagged with the pi-package keyword.
settings-plugins-gallery-ph = Search npm pi-package registry…
settings-plugins-gallery-search = Search
settings-plugins-gallery-empty = No matching pi-package results found on npm.

settings-providers-custom-remote-only = Selected setup runs on remote SSH host { $host }. Custom Providers (models.json) can only be edited for local setups.
settings-providers-custom-unavailable = No local agent directory is available for this setup.
settings-providers-custom-add = Add Custom Provider
settings-providers-custom-add-title = Add Custom Provider
settings-providers-custom-edit-title = Edit Custom Provider
settings-providers-custom-empty = No custom providers configured in models.json yet.
settings-providers-local-badge = Local
settings-providers-models-count = { $count ->
    [one] 1 model
   *[other] { $count } models
}
settings-providers-presets = Quick Presets (14)
settings-providers-field-id = Provider ID
settings-providers-field-name = Display Name (optional)
settings-providers-field-api = API Protocol
settings-providers-field-base-url = Base URL
settings-providers-field-api-key = API Key / Reference (optional for local)
settings-providers-key-stored-ph = Stored key ({ $fingerprint }) — leave blank to keep
settings-providers-key-none = No API key
settings-providers-key-masked = Key stored ({ $fingerprint })
settings-providers-clear-key = Clear Stored Key
settings-providers-key-will-clear = Will Clear Key
settings-providers-key-write-only-hint = Use $ENV_VAR or !command to reference secrets, or paste a key (write-only; never read back in plaintext).
settings-providers-field-models = Models
settings-providers-load-models = Load Models
settings-providers-load-models-empty = Endpoint returned 0 models.
settings-providers-add-model = Add Model
settings-providers-model-name-ph = Display name (optional)
settings-providers-model-reasoning = Reasoning
settings-providers-model-vision = Vision


## Settings Center P2: Usage & Budget FinOps Dashboard

settings-budget-about = Track API spend and token efficiency via budget.db (strictly read-only) and configure pi-plugin-budget caps in budget.json.
settings-budget-status-inactive = Inactive
settings-budget-status-tracking = Tracking Only
settings-budget-status-active = Gate Active
settings-budget-status-error = Config Error
settings-budget-range-cycle = Current Cycle
settings-budget-range-7d = 7d
settings-budget-range-30d = 30d
settings-budget-range-all = All
settings-budget-config-error-title = budget.json failed to parse (fail-closed)
settings-budget-reset-clean = Reset to Clean Tracking
settings-budget-db-error = Could not read budget.db: { $error }
settings-budget-unpriced-banner = { $count ->
    [one] 1 paid API call in this range had $0.00 recorded cost (unpriced model).
   *[other] { $count } paid API calls in this range had $0.00 recorded cost (unpriced models).
}
settings-budget-empty-title = Usage tracking and budget limits are not configured yet
settings-budget-empty-desc = Enable passive token/spend tracking or create a monthly spend cap enforced by pi-plugin-budget.
settings-budget-set-monthly = Set Monthly Budget…
settings-budget-enable-tracking = Enable Tracking Only
settings-budget-period-spend = Recorded paid spend in selected range
settings-budget-days-left = { $days ->
    [one] 1d left
   *[other] { $days }d left
}
settings-budget-cycle-scheduled = Scheduled
settings-budget-cycle-expired = Expired
settings-budget-sync-btn = Sync…
settings-budget-window-label = Sliding { $length } window: { $spent } / { $limit }
settings-budget-tokens-total = Total { $count } tok
settings-budget-tokens-io = In { $input } · Cache R { $cache_read } / W { $cache_write } · Out { $output }
settings-budget-cache-hit = Cache hit { $pct }
settings-budget-calls = { $count ->
    [one] 1 call
   *[other] { $count } calls
}
settings-budget-calibrated = Calibrated { $delta }
settings-budget-sub-title = Subscription / OAuth Usage
settings-budget-sub-excluded = Excluded from paid global cap
settings-budget-sub-est = Est. equivalent { $amount }
settings-budget-breakdown-title = Consumption Breakdown
settings-budget-dim-provider = Provider
settings-budget-dim-model = Model
settings-budget-dim-origin = Origin
settings-budget-dim-daily = Daily
settings-budget-metric-tokens = Tokens
settings-budget-no-spend-data = No paid spend events recorded in this time range.
settings-budget-policy-title = Rules & Policy
settings-budget-track-usage = Track token & spend usage
settings-budget-track-usage-desc = Record spend events into budget.db even when the budget gate is disabled.
settings-budget-enforce-gate = Enforce budget gate
settings-budget-enforce-gate-desc = Block API turns once a configured cycle or pacing window limit is reached.
settings-budget-enforce-gate-need-rule = Add a Global or Provider budget rule first to enable enforcement.
settings-budget-warn-at = Warning threshold
settings-budget-warn-at-desc = Show warning tick and trigger warn alerts once usage reaches this share of the cap.
settings-budget-timezone = Cycle timezone
settings-budget-timezone-desc = IANA timezone used for calendar-month and day-span cycle boundaries.
settings-budget-unpriced-policy = Unpriced models policy
settings-budget-unpriced-policy-desc = How pi-plugin-budget reacts when a model lacks pricing metadata.
settings-budget-unpriced-warn = Warn
settings-budget-unpriced-ignore = Ignore
settings-budget-unpriced-block = Block
settings-budget-add-global = Add Global Rule
settings-budget-edit-global = Edit Global Rule
settings-budget-add-provider = Add Provider Rule
settings-budget-calibration-title = Invoice Calibration & Files
settings-budget-calibration-sync = Align with billing portal
settings-budget-calibration-sync-desc = Runs pi -p --no-session "/budget sync …" to append a calibration delta without mutating budget.db directly.
settings-budget-sync-invoice = Sync to Invoice…
settings-budget-calibrations-empty = No invoice calibrations recorded yet.
settings-budget-preview-json = Preview budget.json
settings-budget-reveal-db = Reveal budget.db
settings-budget-modal-global-title = Global Budget Rule
settings-budget-modal-provider-title = Provider Budget Rule
settings-budget-current-month = Current Month
settings-budget-field-start = Start Date (YYYY-MM-DD)
settings-budget-field-end = End Date (YYYY-MM-DD)
settings-budget-field-limit = Cycle Limit (USD)
settings-budget-field-autorenew = Auto-renew cycle
settings-budget-field-autorenew-desc = Automatically roll over to the next month or day span when the cycle ends.
settings-budget-field-win-length = Sliding Window Length (optional, e.g. 7d / 24h)
settings-budget-field-win-limit = Sliding Window Limit USD (optional)
settings-budget-err-provider-id = Provider ID must be non-empty without spaces.
settings-budget-err-limit = Cycle limit must be a non-negative USD number.
settings-budget-err-window-limit = Window limit must be a non-negative USD number.
settings-budget-err-window-pair = Specify both sliding window length and window USD limit, or leave both blank.
settings-budget-scope-global = Global
settings-budget-sync-title = Sync Invoice ({ $scope })
settings-budget-sync-current = Current tracked cycle spend: { $amount }
settings-budget-sync-actual-label = Actual Billed Amount (USD)
settings-budget-sync-delta-preview = Calibration adjustment: { $delta }
settings-budget-syncing = Syncing…
settings-budget-sync-confirm = Run /budget sync
settings-budget-synced-notice = Invoice calibration synced via pi.
settings-budget-reset-notice = Reset budget.json to clean tracking mode.
settings-pi-not-ready = Pi runtime is not ready for the selected setup yet.


## Settings Center P2: Projects Context Insights Dashboard

settings-projects-about = Inspect startup instruction files (AGENTS.md / CLAUDE.md / SYSTEM.md), Skills XML catalog token overhead, repositories, sessions, and MCP servers.
settings-projects-no-local = No local projects added yet. Open a local folder in Pi Code to inspect its startup context.
settings-projects-whole-folder = Whole Folder ({ $count })
settings-projects-kpi-init = Init Context
settings-projects-kpi-window-share = { $pct } of 200K ref window
settings-projects-kpi-sessions = Sessions
settings-projects-kpi-sessions-sub = { $messages } msgs · { $size }
settings-projects-kpi-skills = Skills
settings-projects-kpi-skills-sub = Catalog ~{ $tokens } tok
settings-projects-kpi-repos = Repositories
settings-projects-kpi-trust = Project Trust
settings-projects-kpi-trust-sub = Trust: { $state }
settings-projects-trust-not-required = Not Required
settings-projects-trust-asked = Pending
settings-projects-trust-trusted = Trusted
settings-projects-trust-untrusted = Untrusted
settings-projects-context-title = Initialization Context
settings-projects-legend-memory = Memory ~{ $tokens } tok
settings-projects-legend-system = System ~{ $tokens } tok
settings-projects-legend-skills = Skills Catalog ~{ $tokens } tok
settings-projects-live-title = Live Session ContextBudget
settings-projects-live-pending = Waiting for first turn stats
settings-projects-contributors-empty = No startup instruction files, system prompts, or visible skills detected.
settings-projects-kind-memory = Memory
settings-projects-kind-system = System
settings-projects-kind-skills = Skills
settings-projects-inactive = Inactive
settings-projects-repos-title = Repositories Comparison
settings-projects-repo-dirty = { $count } dirty
settings-projects-repo-metrics = Init ~{ $tokens } tok · { $docs } docs · { $skills } project skills
settings-projects-focused = Focused
settings-projects-drilldown = Drill Down
settings-projects-sessions-title = Sessions
settings-projects-sessions-summary = { $total } sessions · { $messages } msgs · { $size } · { $recent } in 7d · { $worktrees } worktree
settings-projects-sort-recent = Recent
settings-projects-sort-largest = Largest
settings-projects-sessions-empty = No sessions recorded for this project yet.
settings-projects-open-session = Open
settings-show-all = Show All ({ $count })
settings-show-less = Show Less
settings-projects-skills-title = Skills Inventory
settings-projects-skills-visible = Model-Visible
settings-projects-skills-issues = Issues
settings-projects-mcp-title = Declared MCP Servers
settings-projects-mcp-empty = No MCP servers declared for this project or setup.
settings-projects-preview-mcp = Preview .pi/mcp.json
settings-projects-manage-mcp = Manage in MCP…


## Settings Center P2: Appearance Dual-Track Color Studio & .pie-theme.json

settings-studio-title = Dual-Track Color Studio
settings-studio-about = Customize Light and Dark tracks independently across 26 Pie semantic tokens with live preview, WCAG 2.1 contrast checks, and .pie-theme.json interop.
settings-studio-custom-active = Custom: { $name }
settings-studio-reset-track = Reset Track
settings-studio-reset-all = Reset All
settings-studio-wcag-title = WCAG 2.1
settings-studio-wcag-polarity = Polarity inverted for selected track
settings-studio-accent-beads = Accent presets
settings-studio-clear-token = Reset this color to base preset
settings-studio-show-semantic = Show Semantic Tokens (22)
settings-studio-hide-semantic = Hide Semantic Tokens
settings-studio-group-chat = Chat & Diff
settings-studio-group-markdown = Markdown
settings-studio-group-syntax = Code Syntax
settings-studio-group-terminal = Terminal
settings-studio-save-custom = Save as Custom Theme…
settings-studio-save-name-ph = Custom theme name (e.g. Midnight Slate)…
settings-studio-import = Import .pie-theme.json…
settings-studio-import-prompt = Choose a .pie-theme.json file to import
settings-studio-export = Export .pie-theme.json…
settings-studio-saved-themes = Saved Custom Themes
settings-studio-apply = Apply
settings-studio-applied = Active
settings-studio-saved-notice = Saved custom theme "{ $name }".
settings-studio-imported-notice = Imported custom theme "{ $name }".
settings-studio-exported-notice = Exported .pie-theme.json to { $path }.
settings-studio-deleted-notice = Deleted custom theme.
settings-studio-err-name = Please enter a valid theme name.

settings-projects-scope-dot-pi = Project (.pi)
settings-projects-scope-ancestor = Ancestor
settings-projects-scope-catalog = Catalog
settings-projects-reason-worktree-shadow = Shadowed by nested linked worktree
settings-projects-reason-overridden = Overridden by project .pi/{ $file }
settings-projects-reason-untrusted = Project not trusted — .pi/{ $file } skipped

settings-studio-wcag-text-bg = Text/BG { $ratio }:1 { $status }
settings-studio-wcag-accent-bg = Accent/BG { $ratio }:1 { $status }
settings-studio-tok-accent = Accent
settings-studio-tok-background = Canvas Background
settings-studio-tok-surface = Surface & Cards
settings-studio-tok-foreground = Primary Text
settings-studio-tok-user-bubble = User Bubble
settings-studio-tok-diff-added = Diff Added
settings-studio-tok-diff-removed = Diff Removed
settings-studio-tok-md-heading = MD Heading
settings-studio-tok-md-link = MD Link
settings-studio-tok-md-code = MD Inline Code
settings-studio-tok-md-code-bg = MD Code Bg
settings-studio-tok-md-quote = MD Quote
settings-studio-tok-md-quote-border = MD Quote Border
settings-studio-tok-md-hr = MD Divider
settings-studio-tok-md-list-bullet = MD List Bullet
settings-studio-tok-syntax-keyword = Keyword
settings-studio-tok-syntax-type = Type
settings-studio-tok-syntax-string = String
settings-studio-tok-syntax-number = Number
settings-studio-tok-syntax-comment = Comment
settings-studio-tok-syntax-function = Function
settings-studio-tok-syntax-attribute = Attribute
settings-studio-tok-syntax-variable = Variable
settings-studio-tok-term-bg = Terminal Bg
settings-studio-tok-term-fg = Terminal Text
settings-studio-tok-term-cursor = Terminal Cursor
