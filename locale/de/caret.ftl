# Caret's strings in German.

about-summary = Das Terminal des Meridian-Desktops
terminal-program-failed = Dieses Terminal konnte sein Programm nicht ausführen
settings-unreadable = Die Einstellungsdatei kann nicht gelesen werden und wird nicht verwendet: { $why }
command-finished = Befehl abgeschlossen
command-failed = Befehl fehlgeschlagen
paste-too-long = Der Text ist zum Einfügen zu lang
rename-tab = Tab umbenennen
rename-tab-body = Ohne Namen zeigt der Tab den Titel des Programms an.
cancel = Abbrechen
rename = Umbenennen
name = Name
naming-sessions-needs-newer-server = Das Benennen von Sitzungen erfordert einen neueren Terminalserver
rename-session = Sitzung umbenennen
rename-session-body = Ohne Namen ist die Sitzung über ihre Nummer bekannt.
session-number = Sitzung { $number }
session-protected-cannot-close = Diese Sitzung enthält einen geschützten Tab. Heben Sie den Schutz vor dem Schließen auf.
close = Schließen
close-session-named-heading = „{ $session }“ schließen?
detach = Trennen
protected-sessions-cannot-close = Geschützte Sitzungen können nicht geschlossen werden. Heben Sie zuerst den Schutz ihrer Tabs auf.
close-all-detached-heading = Alle getrennten Sitzungen schließen?
detached-sessions-will-end =
    { $count ->
        [one] { $count } getrennte Sitzung wird beendet.
       *[other] { $count } getrennte Sitzungen werden beendet.
    }
close-all = Alle schließen
close-selected-sessions-heading = Ausgewählte Sitzungen schließen?
selected-sessions-will-end =
    { $count ->
        [one] { $count } ausgewählte Sitzung wird beendet.
       *[other] { $count } ausgewählte Sitzungen werden beendet.
    }
close-selected = Ausgewählte schließen
tab-protected-cannot-close = Dieser Tab ist geschützt. Heben Sie den Schutz vor dem Schließen auf.
tab-panes-will-close =
    { $count ->
        [one] { $count } Bereich in diesem Tab wird geschlossen.
       *[other] { $count } Bereiche in diesem Tab werden geschlossen.
    }
close-tab-heading = Tab schließen?
close-tab = Tab schließen
close-pane = Bereich schließen
close-pane-heading = Bereich schließen?
program-running-session-ends = „{ $program }“ läuft noch, und die Sitzung „{ $session }“ endet mit ihrem letzten Tab.
unnamed-program-running-session-ends = Ein Programm läuft noch, und die Sitzung „{ $session }“ endet mit ihrem letzten Tab.
session-ends-with-last-tab = Die Sitzung „{ $session }“ endet mit ihrem letzten Tab.
close-session-heading = Sitzung schließen?
close-window-heading = Fenster schließen?
protected-tabs-open-heading =
    { $count ->
        [one] Geschützter Tab geöffnet
       *[other] Geschützte Tabs geöffnet
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } geschützter Tab verhindert das Schließen dieses Fensters. Trennen Sie die Sitzung, um sie weiterlaufen zu lassen, oder heben Sie zuerst den Schutz auf.
       *[other] { $count } geschützte Tabs verhindern das Schließen dieses Fensters. Trennen Sie die Sitzung, um sie weiterlaufen zu lassen, oder heben Sie zuerst den Schutz auf.
    }
paste-several-lines-heading = Mehrere Zeilen einfügen?
paste-several-lines-body = Das laufende Programm markiert eingefügten Text nicht, sodass jede Zeile wie eingetippt und bestätigt ausgeführt wird.
paste = Einfügen
close-session-running-summary = In „{ $session }“ ({ $summary }) läuft { $programs }. Beim Schließen werden diese gestoppt.
close-session-running = In „{ $session }“ läuft { $programs }. Beim Schließen werden diese gestoppt.
close-session-idle-summary = „{ $session }“ ({ $summary }) hat keine laufenden Programme und wird geschlossen.
close-session-idle = „{ $session }“ hat keine laufenden Programme und wird geschlossen.
close-session-programs-summary = Die Programme in „{ $session }“ ({ $summary }) werden gestoppt.
close-session-programs = Die Programme in den Tabs von „{ $session }“ werden gestoppt.
programs-in-sessions-will-stop =
    { $count ->
        [one] { $count } Programm darin wird gestoppt.
       *[other] { $count } Programme darin werden gestoppt.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } geschützte Sitzung bleibt geöffnet.
       *[other] { $count } geschützte Sitzungen bleiben geöffnet.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } Sitzung endet mit diesem Fenster.
       *[other] { $count } Sitzungen enden mit diesem Fenster.
    }
session-ends-with-window = Die Sitzung „{ $session }“ endet mit diesem Fenster.
window-tabs-will-close =
    { $count ->
        [one] { $count } Tab in diesem Fenster wird geschlossen.
       *[other] { $count } Tabs in diesem Fenster werden geschlossen.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } Bereich in diesem Fenster wird geschlossen.
       *[other] { $count } Bereiche in diesem Fenster werden geschlossen.
    }
programs-in-session-will-stop =
    { $count ->
        [one] Ein darin laufendes Programm wird gestoppt.
       *[other] { $count } darin laufende Programme werden gestoppt.
    }
programs-in-window-will-stop =
    { $count ->
        [one] Ein Programm läuft noch in diesem Fenster und wird gestoppt.
       *[other] { $count } Programme laufen noch in diesem Fenster und werden gestoppt.
    }
tab-count =
    { $count ->
        [one] { $count } Tab
       *[other] { $count } Tabs
    }
pane-count =
    { $count ->
        [one] { $count } Bereich
       *[other] { $count } Bereiche
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } und { $more } weitere
unnamed-program-running-in-tab = Ein Programm läuft noch in diesem Tab und wird gestoppt.
unnamed-program-running-in-pane = Ein Programm läuft noch in diesem Bereich und wird gestoppt.
program-running-in-tab = „{ $program }“ läuft noch in diesem Tab und wird gestoppt.
program-running-in-pane = „{ $program }“ läuft noch in diesem Bereich und wird gestoppt.
control-mode-hints = Pfeile Fokus · Umschalt tauschen · Strg Größe · V S teilen · X schließen · Z Zoom · T Tab · D trennen
moving-panes-needs-newer-server = Das Verschieben von Bereichen erfordert einen neueren Terminalserver
unprotect-tab = Tabschutz aufheben
protect-tab = Tab schützen
new-window = Neues Fenster
file = Datei
edit = Bearbeiten
view = Ansicht
window = Fenster
new-tab = Neuer Tab
new-session = Neue Sitzung
new-profile-window = Neues Fenster „{ $profile }“
detach-session = Sitzung trennen
detach-window = Fenster trennen
sessions = Sitzungen
preferences = Einstellungen
full-screen = Vollbild
keyboard-shortcuts = Tastenkürzel
about-caret = Über Terminal
quit = Beenden
copy = Kopieren
select-all = Alles auswählen
deselect = Auswahl aufheben
open-link = Link öffnen
copy-link-address = Linkadresse kopieren
find = Suchen
show-title-bar = Titelleiste anzeigen
main-menu = Hauptmenü
split-right = Rechts teilen
split-down = Unten teilen
move-to-session = In Sitzung verschieben
listing-sessions-needs-newer-server = Das Auflisten von Sitzungen erfordert einen neueren Terminalserver
closed-idle-sessions =
    { $count ->
        [one] { $count } inaktive Sitzung geschlossen
       *[other] { $count } inaktive Sitzungen geschlossen
    }
new-sessions-need-newer-server = Neue Sitzungen erfordern einen neueren Terminalserver
show-session-title = { $session } anzeigen · { $title }
detached-session-count =
    { $count ->
        [one] { $count } getrennte Sitzung
       *[other] { $count } getrennte Sitzungen
    }
show = Anzeigen
settings-save-failed = Einstellungen konnten nicht gespeichert werden
config-file-create-failed = Konfigurationsdatei konnte nicht erstellt werden
settings-reset-done = Einstellungen auf Standardwerte zurückgesetzt
font-features-invalid = Verwenden Sie OpenType-Tags wie zero, ss01, calt=0
custom-command-unclosed-quote = Nicht geschlossenes Anführungszeichen im Befehl
reset-profile-settings-body = Die Einstellungen für Profil „{ $profile }“ werden auf globale Standardwerte zurückgesetzt.
reset-all-settings-body = Alle Einstellungen werden auf ihre Standardwerte zurückgesetzt. Profile und benutzerdefinierte Tastenkürzel bleiben erhalten.
reset-settings-heading = Einstellungen zurücksetzen?
reset = Zurücksetzen
appearance = Erscheinungsbild
terminal = Terminal
editing-profile-settings = Einstellungen für Profil „{ $profile }“ bearbeiten
edit-global = Global bearbeiten
editing-global-settings-with-profile = Globale Einstellungen bearbeiten (Fenster nutzt Profil „{ $profile }“)
edit-profile = Profil bearbeiten
color-scheme-dark = Dunkel
color-scheme-light = Hell
color-scheme-system = System
style = Stil
color-scheme = Farbschema
light-palette = Helle Palette
light-palette-subtitle = Verwendet, wenn das Fenster im hellen Stil ist
dark-palette = Dunkle Palette
dark-palette-subtitle = Verwendet, wenn das Fenster im dunklen Stil ist
font-family = Schriftfamilie
font-size = Schriftgröße
ligatures = Ligaturen
ligatures-subtitle = Zeichenfolgen wie -> und != verbinden
font = Schriftart
cursor-beam = Strich
cursor-block = Block
cursor-underline = Unterstrich
cursor = Cursor
cursor-shape = Cursorform
cursor-shape-subtitle = Standardform, bevor ein Programm sie ändert
scroll-bars-hover = Beim Scrollen oder Überfahren
scroll-bars-visible = Immer sichtbar
scroll-bars-hidden = Ausgeblendet
scroll-bars = Bildlaufleisten
scrolling = Scrollen
scrollback-lines = Verlaufszeilen
scrollback-lines-subtitle = Anzahl gespeicherter Verlaufszeilen pro neu geöffnetem Terminal
smooth-scrolling = Sanftes Scrollen
smooth-scrolling-subtitle = Verlauf pixelgenau statt zeilenweise bewegen
scroll-speed = Scrollgeschwindigkeit
scroll-speed-subtitle = Multiplikator für Mausrad und Touchpad
scroll-on-keystroke = Bei Tastendruck scrollen
scroll-on-keystroke-subtitle = Beim Tippen ans Ende springen
scroll-on-output = Bei Ausgabe scrollen
scroll-on-output-subtitle = Bei neuer Ausgabe ans Ende springen
scroll-pane-under-pointer = Bereich unter Zeiger scrollen
scroll-pane-under-pointer-subtitle = Den überfahrenen Bereich scrollen, ohne den Fokus zu wechseln
custom-command-placeholder = Standardshell (neue Tabs und Bereiche)
custom-command = Benutzerdefinierter Befehl
shell-and-programs = Shell und Programme
shell-and-programs-description = Der benutzerdefinierte Befehl gilt für neu geöffnete Tabs und Bereiche.
audible-bell = Akustisches Signal
audible-bell-subtitle = Ton abspielen, wenn ein Programm die Glocke auslöst
program-notifications = Programmbenachrichtigungen
program-notifications-subtitle = Hintergrund-Tabs erlauben, Desktop-Benachrichtigungen zu senden
program-clipboard-access = Programmzugriff auf Zwischenablage
program-clipboard-access-subtitle = Programmen erlauben, Text in die Zwischenablage zu kopieren
session-click-popup = Sitzungs-Tabs anzeigen
session-click-switch = Zur Sitzung wechseln
session-list-click-add = Zu diesem Fenster hinzufügen
session-list-click-replace = Aktuelle Sitzung ersetzen
session-tab-click = Klick auf Sitzungs-Tab
sessions-list-click = Klick in Sitzungsliste
detach-on-window-close = Beim Schließen des Fensters trennen
detach-on-window-close-subtitle = Programme beim Schließen eines Fensters im Hintergrund weiterlaufen lassen
detached-sessions-notice = Hinweis auf getrennte Sitzungen
detached-sessions-notice-subtitle = Hinweis in neuen Fenstern anzeigen, wenn getrennte Sitzungen bestehen
middle-click-detach = Mittelklick auf Sitzungs-Tab zum Trennen
session-colors = Sitzungsfarben
session-colors-subtitle = Jeder Sitzung eine Akzentfarbe für Tabs und Rahmen zuweisen
panes = Bereiche
pane-divider-width = Breite der Bereichstrennlinie
pane-divider-width-subtitle = Dicke der Linien zwischen geteilten Bereichen in Pixeln
active-pane-session-color = Fokussierten Bereich in Sitzungsfarbe hervorheben
active-pane-session-color-subtitle = Aus verwendet hohen Kontrast statt der Sitzungsfarbe
rounded-control-ring = Abgerundeter Steuermodus-Rahmen
rounded-control-ring-subtitle = Ecken des Hervorhebungsrahmens im Steuermodus abrunden
configuration = Konfiguration
configuration-description = Änderungen gelten sofort für alle offenen Caret-Fenster. Profile, benutzerdefinierte Farbschemata, Layout-Vorlagen und Tastenzuordnungen können in der Konfigurationsdatei bearbeitet werden.
open-configuration-file = Konfigurationsdatei öffnen
reset-settings-to-defaults = Einstellungen zurücksetzen
reset-settings-to-defaults-subtitle = Alle obigen Einstellungen zurücksetzen; Profile und Tastenkürzel bleiben erhalten
palette-caret = Caret
palette-preview = Palettenvorschau
background-opacity = Hintergrunddeckkraft
opacity-percent = { $percent }%
system-default-font = Systemstandard ({ $family })
system-default = Systemstandard
following-system-font-size = Folgt Systemstandard ({ $size } pt)
following-default-font-size = Folgt Standardgröße in Punkt
custom-font-size = Benutzerdefinierte Größe in Punkt
use-system-font-size = Systemschriftgröße verwenden
use-system-font-size-subtitle = Benutzerdefinierte Schriftgröße entfernen
font-features-placeholder = zero, ss01, calt=0
opentype-features = OpenType-Funktionen
preview = Vorschau
save-layout-as-preset = Layout als Vorlage speichern
presets = Vorlagen
presets-need-newer-server = Vorlagen erfordern einen neueren Terminalserver
preset-not-found = Es gibt keine Vorlage „{ $name }“
preset-unusable = Vorlage „{ $name }“ kann nicht verwendet werden: { $why }
save-preset-body = Jeder Bereich behält sein Verzeichnis und das darin laufende Programm.
save = Speichern
preset-name-placeholder = dev
preset-name-invalid = Ein Vorlagenname darf nicht mit einem Punkt beginnen oder einen Schrägstrich enthalten
preset-already-exists = Es gibt bereits eine Vorlage „{ $name }“
preset-name-invalid-toast = Ein Vorlagenname darf nicht mit einem Punkt beginnen oder einen Schrägstrich enthalten
preset-saved = Vorlage „{ $name }“ gespeichert
preset-write-failed = Vorlage konnte nicht geschrieben werden
color-blue = Blau
color-teal = Petrol
color-green = Grün
color-yellow = Gelb
color-orange = Orange
color-red = Rot
color-pink = Rosa
color-purple = Violett
color-slate = Schiefer
protected = Geschützt
close-session = Sitzung schließen
shortcuts-windows-and-tabs = Fenster und Tabs
close-window = Fenster schließen
next-tab = Nächster Tab
previous-tab = Vorheriger Tab
switch-to-tab-range = Zu Tab 1 bis 9 wechseln
toggle-title-bar = Titelleiste umschalten
focus-pane-left = Fokus auf linken Bereich
focus-pane-right = Fokus auf rechten Bereich
focus-pane-above = Fokus auf oberen Bereich
focus-pane-below = Fokus auf unteren Bereich
move-and-resize-panes = Bereiche verschieben und skalieren
session-tabs = Sitzungs-Tabs
next-session = Nächste Sitzung
previous-session = Vorherige Sitzung
switch-to-session-range = Zu Sitzung 1 bis 9 wechseln
zoom-in = Vergrößern
zoom-out = Verkleinern
original-size = Originalgröße
scroll-page-up = Seite nach oben scrollen
scroll-page-down = Seite nach unten scrollen
previous-prompt = Vorherige Eingabeaufforderung
next-prompt = Nächste Eingabeaufforderung
shortcuts-general = Allgemein
showing-sessions-needs-newer-server = Das gemeinsame Anzeigen von Sitzungen erfordert einen neueren Terminalserver
protecting-tabs-needs-newer-server = Das Schützen von Tabs erfordert einen neueren Terminalserver
splitting-needs-newer-server = Das Teilen erfordert einen neueren Terminalserver
tab-split-limit = Dieser Tab kann nicht weiter geteilt werden
sessions-detached-tooltip =
    { $count ->
        [one] Sitzungen ({ $count } getrennt)
       *[other] Sitzungen ({ $count } getrennt)
    }
find-previous = Vorheriger Treffer
find-next = Nächster Treffer
close-find = Suche schließen
find-no-matches = Keine Treffer
color = Farbe
filter-sessions = Sitzungen filtern
sessions-in-this-window = In diesem Fenster
sessions-in-other-windows = In anderen Fenstern
sessions-detached = Getrennt
no-matching-sessions = Keine passenden Sitzungen
no-matching-sessions-description = Versuchen Sie einen anderen Sitzungsnamen, Tab-Titel oder ein anderes laufendes Programm.
clear-filter = Filter leeren
no-active-sessions = Keine aktiven Sitzungen
no-active-sessions-description = Starten Sie eine neue Sitzung, um Programme im Hintergrund auszuführen.
detached-session-actions = Aktionen für getrennte Sitzungen
open-all-detached = Alle getrennten öffnen
close-all-detached = Alle getrennten schließen
close-idle-sessions-button =
    { $count ->
        [one] { $count } inaktive schließen
       *[other] { $count } inaktive schließen
    }
select-sessions = Sitzungen auswählen
sessions-selected-count =
    { $count ->
        [one] { $count } ausgewählt
       *[other] { $count } ausgewählt
    }
deselect-all = Auswahl aufheben
done = Fertig
close-selected-count = Ausgewählte schließen ({ $count })
select = Auswählen
session-active = Aktiv
running-programs-badge =
    { $count ->
        [one] { $count } aktiv
       *[other] { $count } aktiv
    }
session-idle = Inaktiv
rename-session-tooltip = { $session } umbenennen
detach-session-tooltip = { $session } trennen
protected-tab-prevents-closing = Geschützter Tab verhindert Schließen
close-session-tooltip = { $session } schließen
more-actions-for-session = Weitere Aktionen für { $session }
open-in-new-window = In neuem Fenster öffnen
bar-control-badge = STEUERUNG
bar-key-arrows = Pfeile
bar-hint-focus = Fokus
bar-key-shift = shift
bar-hint-swap = tauschen
bar-key-ctrl = ctrl
bar-hint-resize = Größe
bar-hint-tab = Tab
bar-hint-split = teilen
bar-hint-close = schließen
bar-hint-protect = schützen
bar-hint-zoom = Zoom
bar-hint-to-tab = zu Tab
bar-hint-detach = trennen
bar-hint-leave = verlassen
bar-zoomed-badge = gezoomt
bar-hint-control = Steuerung
