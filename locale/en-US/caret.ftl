# Caret's strings in English.

about-summary = The terminal of the Meridian desktop
terminal-program-failed = This terminal could not run its program
settings-unreadable = The settings file cannot be read and is not used: { $why }
command-finished = Command Finished
command-failed = Command Failed
paste-too-long = The text is too long to paste
rename-tab = Rename Tab
rename-tab-body = Without a name, the tab shows the program’s title.
cancel = Cancel
rename = Rename
name = Name
naming-sessions-needs-newer-server = Naming sessions needs a newer terminal server
rename-session = Rename Session
rename-session-body = Without a name, the session is known by its number.
session-number = Session { $number }
session-protected-cannot-close = This session has a protected tab. Unprotect it before closing.
close = Close
close-session-named-heading = Close “{ $session }”?
detach = Detach
protected-sessions-cannot-close = Protected sessions cannot be closed. Unprotect their tabs first.
close-all-detached-heading = Close All Detached?
detached-sessions-will-end =
    { $count ->
        [one] { $count } detached session will end.
       *[other] { $count } detached sessions will end.
    }
close-all = Close All
close-selected-sessions-heading = Close Selected Sessions?
selected-sessions-will-end =
    { $count ->
        [one] { $count } selected session will end.
       *[other] { $count } selected sessions will end.
    }
close-selected = Close Selected
tab-protected-cannot-close = This tab is protected. Unprotect it before closing.
tab-panes-will-close =
    { $count ->
        [one] { $count } pane in this tab will be closed.
       *[other] { $count } panes in this tab will be closed.
    }
close-tab-heading = Close Tab?
close-tab = Close Tab
close-pane = Close Pane
close-pane-heading = Close Pane?
program-running-session-ends = “{ $program }” is still running, and the session “{ $session }” will end with its last tab.
unnamed-program-running-session-ends = A program is still running, and the session “{ $session }” will end with its last tab.
session-ends-with-last-tab = The session “{ $session }” will end with its last tab.
close-session-heading = Close Session?
close-window-heading = Close Window?
protected-tabs-open-heading =
    { $count ->
        [one] Protected Tab Open
       *[other] Protected Tabs Open
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } protected tab prevents closing this window. Detach to keep it running, or unprotect the tab first.
       *[other] { $count } protected tabs prevent closing this window. Detach to keep them running, or unprotect the tabs first.
    }
paste-several-lines-heading = Paste Several Lines?
paste-several-lines-body = The program here does not mark pasted text, so each line runs as if typed and entered.
paste = Paste
close-session-running-summary = “{ $session }” ({ $summary }) is running { $programs }. Closing it will stop them.
close-session-running = “{ $session }” is running { $programs }. Closing it will stop them.
close-session-idle-summary = “{ $session }” ({ $summary }) has no running programs and will be closed.
close-session-idle = “{ $session }” has no running programs and will be closed.
close-session-programs-summary = The programs in “{ $session }” ({ $summary }) will be stopped.
close-session-programs = The programs in the tabs of “{ $session }” will be stopped.
programs-in-sessions-will-stop =
    { $count ->
        [one] { $count } program in them will be stopped.
       *[other] { $count } programs in them will be stopped.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } protected session will stay open.
       *[other] { $count } protected sessions will stay open.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } session will end with this window.
       *[other] { $count } sessions will end with this window.
    }
session-ends-with-window = The session “{ $session }” will end with this window.
window-tabs-will-close =
    { $count ->
        [one] { $count } tab in this window will be closed.
       *[other] { $count } tabs in this window will be closed.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } pane in this window will be closed.
       *[other] { $count } panes in this window will be closed.
    }
programs-in-session-will-stop =
    { $count ->
        [one] A program running in it will be stopped.
       *[other] { $count } programs running in it will be stopped.
    }
programs-in-window-will-stop =
    { $count ->
        [one] A program is still running in this window and will be stopped.
       *[other] { $count } programs are still running in this window and will be stopped.
    }
tab-count =
    { $count ->
        [one] { $count } tab
       *[other] { $count } tabs
    }
pane-count =
    { $count ->
        [one] { $count } pane
       *[other] { $count } panes
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } and { $more } more
unnamed-program-running-in-tab = A program is still running in this tab and will be stopped.
unnamed-program-running-in-pane = A program is still running in this pane and will be stopped.
program-running-in-tab = “{ $program }” is still running in this tab and will be stopped.
program-running-in-pane = “{ $program }” is still running in this pane and will be stopped.
control-mode-hints = Arrows focus · Shift swap · Ctrl resize · V S split · X close · Z zoom · T tab · D detach
moving-panes-needs-newer-server = Moving panes needs a newer terminal server
unprotect-tab = Unprotect Tab
protect-tab = Protect Tab
new-window = New Window
file = File
edit = Edit
view = View
window = Window
new-tab = New Tab
new-session = New Session
new-profile-window = New “{ $profile }” Window
detach-session = Detach Session
detach-window = Detach Window
sessions = Sessions
preferences = Preferences
full-screen = Full Screen
keyboard-shortcuts = Keyboard Shortcuts
about-caret = About Terminal
quit = Quit
copy = Copy
select-all = Select All
deselect = Deselect
open-link = Open Link
copy-link-address = Copy Link Address
find = Find
show-title-bar = Show Title Bar
main-menu = Main Menu
split-right = Split Right
split-down = Split Down
move-to-session = Move to Session
listing-sessions-needs-newer-server = Listing sessions needs a newer terminal server
closed-idle-sessions =
    { $count ->
        [one] Closed { $count } idle session
       *[other] Closed { $count } idle sessions
    }
new-sessions-need-newer-server = New sessions need a newer terminal server
show-session-title = Show { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } detached session
       *[other] { $count } detached sessions
    }
show = Show
settings-save-failed = Could not save settings
config-file-create-failed = Could not create the configuration file
settings-reset-done = Settings reset to defaults
font-features-invalid = Use OpenType tags such as zero, ss01, calt=0
custom-command-unclosed-quote = Unclosed quote in command
reset-profile-settings-body = Settings for profile “{ $profile }” will return to global defaults.
reset-all-settings-body = All settings will return to their defaults. Profiles and custom keyboard shortcuts will be kept.
reset-settings-heading = Reset Settings?
reset = Reset
appearance = Appearance
terminal = Terminal
editing-profile-settings = Editing settings for profile “{ $profile }”
edit-global = Edit Global
editing-global-settings-with-profile = Editing global settings (window uses profile “{ $profile }”)
edit-profile = Edit Profile
color-scheme-dark = Dark
color-scheme-light = Light
color-scheme-system = System
style = Style
color-scheme = Color Scheme
light-palette = Light Palette
light-palette-subtitle = Used when the window is in light style
dark-palette = Dark Palette
dark-palette-subtitle = Used when the window is in dark style
font-family = Font Family
font-size = Font Size
ligatures = Ligatures
ligatures-subtitle = Join symbol sequences such as -> and !=
font = Font
cursor-beam = Beam
cursor-block = Block
cursor-underline = Underline
cursor = Cursor
cursor-shape = Cursor Shape
cursor-shape-subtitle = Default shape before a program changes it
scroll-bars-hover = When Scrolling or Hovering
scroll-bars-visible = Always Visible
scroll-bars-hidden = Hidden
scroll-bars = Scroll Bars
scrolling = Scrolling
scrollback-lines = Scrollback Lines
scrollback-lines-subtitle = Lines of history kept per newly opened terminal
smooth-scrolling = Smooth Scrolling
smooth-scrolling-subtitle = Move history by pixel instead of whole lines
scroll-speed = Scroll Speed
scroll-speed-subtitle = Multiplier for wheel and touchpad scrolling
scroll-on-keystroke = Scroll on Keystroke
scroll-on-keystroke-subtitle = Jump to the bottom when typing
scroll-on-output = Scroll on Output
scroll-on-output-subtitle = Jump to the bottom when new output arrives
scroll-pane-under-pointer = Scroll Pane Under Pointer
scroll-pane-under-pointer-subtitle = Scroll the hovered pane without changing focus
custom-command-placeholder = Default shell (new tabs and panes)
custom-command = Custom Command
shell-and-programs = Shell and Programs
shell-and-programs-description = Custom command applies to newly opened tabs and panes.
audible-bell = Audible Bell
audible-bell-subtitle = Play a sound when a program rings the bell
program-notifications = Program Notifications
program-notifications-subtitle = Allow background tabs to send desktop notifications
program-clipboard-access = Program Clipboard Access
program-clipboard-access-subtitle = Allow programs to copy text to the clipboard
session-click-popup = Show Session Tabs
session-click-switch = Switch to Session
session-list-click-add = Add to This Window
session-list-click-replace = Replace Current Session
session-tab-click = Session Tab Click
sessions-list-click = Sessions List Click
detach-on-window-close = Detach on Window Close
detach-on-window-close-subtitle = Keep programs running in the background when closing a window
detached-sessions-notice = Detached Sessions Notice
detached-sessions-notice-subtitle = Show a toast in new windows when detached sessions exist
middle-click-detach = Middle-Click Session Tab to Detach
session-colors = Session Colors
session-colors-subtitle = Assign each session an accent color on tabs and borders
panes = Panes
pane-divider-width = Pane Divider Width
pane-divider-width-subtitle = Thickness of lines between split panes in pixels
active-pane-session-color = Highlight Focused Pane in Session Color
active-pane-session-color-subtitle = Off uses high contrast instead of the session color
rounded-control-ring = Rounded Control Mode Ring
rounded-control-ring-subtitle = Round the corners of the highlight ring in control mode
configuration = Configuration
configuration-description = Changes apply immediately to all open Caret windows. Profiles, custom color schemes, split presets, and key bindings can be edited in the configuration file.
open-configuration-file = Open Configuration File
reset-settings-to-defaults = Reset Settings to Defaults
reset-settings-to-defaults-subtitle = Restore all settings above while keeping profiles and shortcuts
palette-caret = Caret
palette-preview = Palette Preview
background-opacity = Background Opacity
opacity-percent = { $percent }%
system-default-font = System Default ({ $family })
system-default = System Default
following-system-font-size = Following system default ({ $size } pt)
following-default-font-size = Following default size in points
custom-font-size = Custom size in points
use-system-font-size = Use System Font Size
use-system-font-size-subtitle = Clear custom font size override
font-features-placeholder = zero, ss01, calt=0
opentype-features = OpenType Features
preview = Preview
save-layout-as-preset = Save Layout as Preset
presets = Presets
presets-need-newer-server = Presets need a newer terminal server
preset-not-found = There is no preset “{ $name }”
preset-unusable = Preset “{ $name }” cannot be used: { $why }
save-preset-body = Each pane keeps its directory and the program running in it.
save = Save
preset-name-placeholder = dev
preset-name-invalid = A preset name cannot start with a dot or contain a slash
preset-already-exists = There is already a preset “{ $name }”
preset-name-invalid-toast = A preset’s name cannot start with a dot or hold a slash
preset-saved = Saved preset “{ $name }”
preset-write-failed = Could not write the preset
color-blue = Blue
color-teal = Teal
color-green = Green
color-yellow = Yellow
color-orange = Orange
color-red = Red
color-pink = Pink
color-purple = Purple
color-slate = Slate
protected = Protected
close-session = Close Session
shortcuts-windows-and-tabs = Windows and Tabs
close-window = Close Window
next-tab = Next Tab
previous-tab = Previous Tab
switch-to-tab-range = Switch to Tab 1 to 9
toggle-title-bar = Toggle Title Bar
focus-pane-left = Focus Pane Left
focus-pane-right = Focus Pane Right
focus-pane-above = Focus Pane Above
focus-pane-below = Focus Pane Below
move-and-resize-panes = Move and Resize Panes
session-tabs = Session Tabs
next-session = Next Session
previous-session = Previous Session
switch-to-session-range = Switch to Session 1 to 9
zoom-in = Zoom In
zoom-out = Zoom Out
original-size = Original Size
scroll-page-up = Scroll Page Up
scroll-page-down = Scroll Page Down
previous-prompt = Previous Prompt
next-prompt = Next Prompt
shortcuts-general = General
showing-sessions-needs-newer-server = Showing sessions together needs a newer terminal server
protecting-tabs-needs-newer-server = Protecting tabs needs a newer terminal server
splitting-needs-newer-server = Splitting needs a newer terminal server
tab-split-limit = This tab cannot be split any further
sessions-detached-tooltip =
    { $count ->
        [one] Sessions ({ $count } detached)
       *[other] Sessions ({ $count } detached)
    }
find-previous = Find Previous
find-next = Find Next
close-find = Close Find
find-no-matches = No matches
color = Color
filter-sessions = Filter sessions
sessions-in-this-window = In This Window
sessions-in-other-windows = In Other Windows
sessions-detached = Detached
no-matching-sessions = No Matching Sessions
no-matching-sessions-description = Try a different session name, tab title, or running program.
clear-filter = Clear Filter
no-active-sessions = No Active Sessions
no-active-sessions-description = Start a new session to run programs in the background.
detached-session-actions = Detached Session Actions
open-all-detached = Open All Detached
close-all-detached = Close All Detached
close-idle-sessions-button =
    { $count ->
        [one] Close { $count } Idle
       *[other] Close { $count } Idle
    }
select-sessions = Select Sessions
sessions-selected-count =
    { $count ->
        [one] { $count } Selected
       *[other] { $count } Selected
    }
deselect-all = Deselect All
done = Done
close-selected-count = Close Selected ({ $count })
select = Select
session-active = Active
running-programs-badge =
    { $count ->
        [one] { $count } running
       *[other] { $count } running
    }
session-idle = Idle
rename-session-tooltip = Rename { $session }
detach-session-tooltip = Detach { $session }
protected-tab-prevents-closing = Protected tab prevents closing
close-session-tooltip = Close { $session }
more-actions-for-session = More Actions for { $session }
open-in-new-window = Open in New Window
bar-control-badge = CONTROL
bar-key-arrows = arrows
bar-hint-focus = focus
bar-key-shift = shift
bar-hint-swap = swap
bar-key-ctrl = ctrl
bar-hint-resize = resize
bar-hint-tab = tab
bar-hint-split = split
bar-hint-close = close
bar-hint-protect = protect
bar-hint-zoom = zoom
bar-hint-to-tab = to tab
bar-hint-detach = detach
bar-hint-leave = leave
bar-zoomed-badge = zoomed
bar-hint-control = control
