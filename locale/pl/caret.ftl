# Caret's strings in Polish.

about-summary = Terminal środowiska Meridian
terminal-program-failed = Ten terminal nie mógł uruchomić swojego programu
settings-unreadable = Nie można odczytać pliku ustawień i nie jest on używany: { $why }
command-finished = Polecenie zakończone
command-failed = Polecenie nie powiodło się
paste-too-long = Tekst jest zbyt długi, aby go wkleić
rename-tab = Zmień nazwę karty
rename-tab-body = Bez nazwy karta wyświetla tytuł programu.
cancel = Anuluj
rename = Zmień nazwę
name = Nazwa
naming-sessions-needs-newer-server = Nazywanie sesji wymaga nowszego serwera terminala
rename-session = Zmień nazwę sesji
rename-session-body = Bez nazwy sesja jest identyfikowana przez swój numer.
session-number = Sesja { $number }
session-protected-cannot-close = Ta sesja zawiera chronioną kartę. Zdejmij ochronę przed zamknięciem.
close = Zamknij
close-session-named-heading = Zamknąć „{ $session }”?
detach = Odłącz
protected-sessions-cannot-close = Chronionych sesji nie można zamknąć. Najpierw zdejmij ochronę z ich kart.
close-all-detached-heading = Zamknąć wszystkie odłączone?
detached-sessions-will-end =
    { $count ->
        [one] Zakończy się { $count } odłączona sesja.
        [few] Zakończą się { $count } odłączone sesje.
        [many] Zakończy się { $count } odłączonych sesji.
       *[other] Zakończy się { $count } odłączonych sesji.
    }
close-all = Zamknij wszystkie
close-selected-sessions-heading = Zamknąć zaznaczone sesje?
selected-sessions-will-end =
    { $count ->
        [one] Zakończy się { $count } zaznaczona sesja.
        [few] Zakończą się { $count } zaznaczone sesje.
        [many] Zakończy się { $count } zaznaczonych sesji.
       *[other] Zakończy się { $count } zaznaczonych sesji.
    }
close-selected = Zamknij zaznaczone
tab-protected-cannot-close = Ta karta jest chroniona. Zdejmij ochronę przed zamknięciem.
tab-panes-will-close =
    { $count ->
        [one] Zostanie zamknięty { $count } panel na tej karcie.
        [few] Zostaną zamknięte { $count } panele na tej karcie.
        [many] Zostanie zamkniętych { $count } paneli na tej karcie.
       *[other] Zostanie zamkniętych { $count } paneli na tej karcie.
    }
close-tab-heading = Zamknąć kartę?
close-tab = Zamknij kartę
close-pane = Zamknij panel
close-pane-heading = Zamknąć panel?
program-running-session-ends = „{ $program }” nadal działa, a sesja „{ $session }” zakończy się wraz z ostatnią kartą.
unnamed-program-running-session-ends = Program nadal działa, a sesja „{ $session }” zakończy się wraz z ostatnią kartą.
session-ends-with-last-tab = Sesja „{ $session }” zakończy się wraz z ostatnią kartą.
close-session-heading = Zamknąć sesję?
close-window-heading = Zamknąć okno?
protected-tabs-open-heading =
    { $count ->
        [one] Otwarta chroniona karta
        [few] Otwarte chronione karty
        [many] Otwarte chronione karty
       *[other] Otwarte chronione karty
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } chroniona karta uniemożliwia zamknięcie tego okna. Odłącz, aby pozostawić ją działającą, lub najpierw zdejmij ochronę.
        [few] { $count } chronione karty uniemożliwiają zamknięcie tego okna. Odłącz, aby pozostawić je działające, lub najpierw zdejmij ochronę.
        [many] { $count } chronionych kart uniemożliwia zamknięcie tego okna. Odłącz, aby pozostawić je działające, lub najpierw zdejmij ochronę.
       *[other] { $count } chronionych kart uniemożliwia zamknięcie tego okna. Odłącz, aby pozostawić je działające, lub najpierw zdejmij ochronę.
    }
paste-several-lines-heading = Wkleić kilka wierszy?
paste-several-lines-body = Ten program nie oznacza wklejanego tekstu, więc każdy wiersz wykona się jak wpisany i zatwierdzony klawiszem Enter.
paste = Wklej
close-session-running-summary = W „{ $session }” ({ $summary }) działa { $programs }. Zamknięcie ich zatrzyma.
close-session-running = W „{ $session }” działa { $programs }. Zamknięcie ich zatrzyma.
close-session-idle-summary = „{ $session }” ({ $summary }) nie ma uruchomionych programów i zostanie zamknięta.
close-session-idle = „{ $session }” nie ma uruchomionych programów i zostanie zamknięta.
close-session-programs-summary = Programy w „{ $session }” ({ $summary }) zostaną zatrzymane.
close-session-programs = Programy na kartach „{ $session }” zostaną zatrzymane.
programs-in-sessions-will-stop =
    { $count ->
        [one] Zostanie zatrzymany { $count } program w nich działający.
        [few] Zostaną zatrzymane { $count } programy w nich działające.
        [many] Zostanie zatrzymanych { $count } programów w nich działających.
       *[other] Zostanie zatrzymanych { $count } programów w nich działających.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } chroniona sesja pozostanie otwarta.
        [few] { $count } chronione sesje pozostaną otwarte.
        [many] { $count } chronionych sesji pozostanie otwartych.
       *[other] { $count } chronionych sesji pozostanie otwartych.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } sesja zakończy się wraz z tym oknem.
        [few] { $count } sesje zakończą się wraz z tym oknem.
        [many] { $count } sesji zakończy się wraz z tym oknem.
       *[other] { $count } sesji zakończy się wraz z tym oknem.
    }
session-ends-with-window = Sesja „{ $session }” zakończy się wraz z tym oknem.
window-tabs-will-close =
    { $count ->
        [one] Zostanie zamknięta { $count } karta w tym oknie.
        [few] Zostaną zamknięte { $count } karty w tym oknie.
        [many] Zostanie zamkniętych { $count } kart w tym oknie.
       *[other] Zostanie zamkniętych { $count } kart w tym oknie.
    }
window-panes-will-close =
    { $count ->
        [one] Zostanie zamknięty { $count } panel w tym oknie.
        [few] Zostaną zamknięte { $count } panele w tym oknie.
        [many] Zostanie zamkniętych { $count } paneli w tym oknie.
       *[other] Zostanie zamkniętych { $count } paneli w tym oknie.
    }
programs-in-session-will-stop =
    { $count ->
        [one] Działający w niej program zostanie zatrzymany.
        [few] { $count } działające w niej programy zostaną zatrzymane.
        [many] { $count } działających w niej programów zostanie zatrzymanych.
       *[other] { $count } działających w niej programów zostanie zatrzymanych.
    }
programs-in-window-will-stop =
    { $count ->
        [one] W tym oknie nadal działa program i zostanie zatrzymany.
        [few] W tym oknie nadal działają { $count } programy i zostaną zatrzymane.
        [many] W tym oknie nadal działa { $count } programów i zostaną zatrzymane.
       *[other] W tym oknie nadal działa { $count } programów i zostaną zatrzymane.
    }
tab-count =
    { $count ->
        [one] { $count } karta
        [few] { $count } karty
        [many] { $count } kart
       *[other] { $count } kart
    }
pane-count =
    { $count ->
        [one] { $count } panel
        [few] { $count } panele
        [many] { $count } paneli
       *[other] { $count } paneli
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } i { $more } więcej
unnamed-program-running-in-tab = Na tej karcie nadal działa program i zostanie zatrzymany.
unnamed-program-running-in-pane = W tym panelu nadal działa program i zostanie zatrzymany.
program-running-in-tab = „{ $program }” nadal działa na tej karcie i zostanie zatrzymany.
program-running-in-pane = „{ $program }” nadal działa w tym panelu i zostanie zatrzymany.
control-mode-hints = Strzałki fokus · Shift zamień · Ctrl rozmiar · V S podziel · X zamknij · Z powiększ · T karta · D odłącz
moving-panes-needs-newer-server = Przenoszenie paneli wymaga nowszego serwera terminala
unprotect-tab = Zdejmij ochronę karty
protect-tab = Chroń kartę
new-window = Nowe okno
file = Plik
edit = Edycja
view = Widok
window = Okno
new-tab = Nowa karta
new-session = Nowa sesja
new-profile-window = Nowe okno „{ $profile }”
detach-session = Odłącz sesję
detach-window = Odłącz okno
sessions = Sesje
preferences = Preferencje
full-screen = Pełny ekran
keyboard-shortcuts = Skróty klawiszowe
about-caret = O Terminalu
quit = Zakończ
copy = Kopiuj
select-all = Zaznacz wszystko
deselect = Odznacz
open-link = Otwórz odnośnik
copy-link-address = Kopiuj adres odnośnika
find = Znajdź
show-title-bar = Pokaż pasek tytułu
main-menu = Menu główne
split-right = Podziel w prawo
split-down = Podziel w dół
move-to-session = Przenieś do sesji
listing-sessions-needs-newer-server = Wyświetlanie listy sesji wymaga nowszego serwera terminala
closed-idle-sessions =
    { $count ->
        [one] Zamknięto { $count } bezczynną sesję
        [few] Zamknięto { $count } bezczynne sesje
        [many] Zamknięto { $count } bezczynnych sesji
       *[other] Zamknięto { $count } bezczynnych sesji
    }
new-sessions-need-newer-server = Nowe sesje wymagają nowszego serwera terminala
show-session-title = Pokaż { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } odłączona sesja
        [few] { $count } odłączone sesje
        [many] { $count } odłączonych sesji
       *[other] { $count } odłączonych sesji
    }
show = Pokaż
settings-save-failed = Nie udało się zapisać ustawień
config-file-create-failed = Nie udało się utworzyć pliku konfiguracji
settings-reset-done = Przywrócono domyślne ustawienia
font-features-invalid = Użyj znaczników OpenType, np. zero, ss01, calt=0
custom-command-unclosed-quote = Niedomknięty cudzysłów w poleceniu
reset-profile-settings-body = Ustawienia profilu „{ $profile }” powrócą do globalnych wartości domyślnych.
reset-all-settings-body = Wszystkie ustawienia powrócą do wartości domyślnych. Profile i własne skróty klawiszowe zostaną zachowane.
reset-settings-heading = Przywrócić ustawienia?
reset = Przywróć
appearance = Wygląd
terminal = Terminal
editing-profile-settings = Edycja ustawień profilu „{ $profile }”
edit-global = Edytuj globalne
editing-global-settings-with-profile = Edycja ustawień globalnych (okno używa profilu „{ $profile }”)
edit-profile = Edytuj profil
color-scheme-dark = Ciemny
color-scheme-light = Jasny
color-scheme-system = Systemowy
style = Styl
color-scheme = Schemat kolorów
light-palette = Jasna paleta
light-palette-subtitle = Używana, gdy okno ma jasny styl
dark-palette = Ciemna paleta
dark-palette-subtitle = Używana, gdy okno ma ciemny styl
font-family = Rodzina czcionek
font-size = Rozmiar czcionki
ligatures = Ligatury
ligatures-subtitle = Łącz sekwencje znaków takie jak -> i !=
font = Czcionka
cursor-beam = Kreska
cursor-block = Blok
cursor-underline = Podkreślenie
cursor = Kursor
cursor-shape = Kształt kursora
cursor-shape-subtitle = Domyślny kształt, zanim program go zmieni
scroll-bars-hover = Podczas przewijania lub najechania
scroll-bars-visible = Zawsze widoczne
scroll-bars-hidden = Ukryte
scroll-bars = Paski przewijania
scrolling = Przewijanie
scrollback-lines = Wiersze historii
scrollback-lines-subtitle = Liczba wierszy historii zachowywanych w nowo otwartym terminalu
smooth-scrolling = Płynne przewijanie
smooth-scrolling-subtitle = Przesuwaj historię piksel po pikselu zamiast całymi wierszami
scroll-speed = Prędkość przewijania
scroll-speed-subtitle = Mnożnik dla kółka myszy i panelu dotykowego
scroll-on-keystroke = Przewijaj przy pisaniu
scroll-on-keystroke-subtitle = Przeskocz na dół podczas wpisywania
scroll-on-output = Przewijaj przy wyjściu
scroll-on-output-subtitle = Przeskocz na dół, gdy pojawi się nowe wyjście
scroll-pane-under-pointer = Przewijaj panel pod kursorem
scroll-pane-under-pointer-subtitle = Przewijaj wskazany panel bez zmiany fokusu
custom-command-placeholder = Domyślna powłoka (nowe karty i panele)
custom-command = Własne polecenie
shell-and-programs = Powłoka i programy
shell-and-programs-description = Własne polecenie dotyczy nowo otwieranych kart i paneli.
audible-bell = Dźwięk dzwonka
audible-bell-subtitle = Odtwarzaj dźwięk, gdy program uruchomi dzwonek
program-notifications = Powiadomienia programów
program-notifications-subtitle = Zezwalaj kartom w tle na wysyłanie powiadomień pulpitu
program-clipboard-access = Dostęp programów do schowka
program-clipboard-access-subtitle = Zezwalaj programom na kopiowanie tekstu do schowka
session-click-popup = Pokaż karty sesji
session-click-switch = Przełącz na sesję
session-list-click-add = Dodaj do tego okna
session-list-click-replace = Zastąp bieżącą sesję
session-tab-click = Kliknięcie karty sesji
sessions-list-click = Kliknięcie listy sesji
detach-on-window-close = Odłączaj przy zamknięciu okna
detach-on-window-close-subtitle = Pozostawiaj programy działające w tle po zamknięciu okna
detached-sessions-notice = Powiadomienie o odłączonych sesjach
detached-sessions-notice-subtitle = Pokazuj komunikat w nowych oknach, gdy istnieją odłączone sesje
middle-click-detach = Środkowy przycisk na karcie sesji odłącza
session-colors = Kolory sesji
session-colors-subtitle = Przypisz każdej sesji kolor akcentu na kartach i obramowaniach
panes = Panele
pane-divider-width = Szerokość podziału paneli
pane-divider-width-subtitle = Grubość linii między podzielonymi panelami w pikselach
active-pane-session-color = Wyróżniaj aktywny panel kolorem sesji
active-pane-session-color-subtitle = Wyłączone używa wysokiego kontrastu zamiast koloru sesji
rounded-control-ring = Zaokrąglona ramka trybu sterowania
rounded-control-ring-subtitle = Zaokrąglij rogi ramki podświetlenia w trybie sterowania
configuration = Konfiguracja
configuration-description = Zmiany działają natychmiast we wszystkich otwartych oknach Caret. Profile, własne schematy kolorów, szablony podziału i skróty można edytować w pliku konfiguracji.
open-configuration-file = Otwórz plik konfiguracji
reset-settings-to-defaults = Przywróć ustawienia domyślne
reset-settings-to-defaults-subtitle = Przywróć wszystkie powyższe ustawienia z zachowaniem profili i skrótów
palette-caret = Caret
palette-preview = Podgląd palety
background-opacity = Krycie tła
opacity-percent = { $percent }%
system-default-font = Domyślna systemowa ({ $family })
system-default = Domyślna systemowa
following-system-font-size = Zgodnie z domyślną systemową ({ $size } pt)
following-default-font-size = Zgodnie z domyślnym rozmiarem w punktach
custom-font-size = Własny rozmiar w punktach
use-system-font-size = Użyj systemowego rozmiaru czcionki
use-system-font-size-subtitle = Wyczyść własny rozmiar czcionki
font-features-placeholder = zero, ss01, calt=0
opentype-features = Funkcje OpenType
preview = Podgląd
save-layout-as-preset = Zapisz układ jako szablon
presets = Szablony
presets-need-newer-server = Szablony wymagają nowszego serwera terminala
preset-not-found = Brak szablonu „{ $name }”
preset-unusable = Nie można użyć szablonu „{ $name }”: { $why }
save-preset-body = Każdy panel zachowuje swój katalog i uruchomiony w nim program.
save = Zapisz
preset-name-placeholder = dev
preset-name-invalid = Nazwa szablonu nie może zaczynać się od kropki ani zawierać ukośnika
preset-already-exists = Szablon „{ $name }” już istnieje
preset-name-invalid-toast = Nazwa szablonu nie może zaczynać się od kropki ani zawierać ukośnika
preset-saved = Zapisano szablon „{ $name }”
preset-write-failed = Nie udało się zapisać szablonu
color-blue = Niebieski
color-teal = Morski
color-green = Zielony
color-yellow = Żółty
color-orange = Pomarańczowy
color-red = Czerwony
color-pink = Różowy
color-purple = Fioletowy
color-slate = Łupkowy
protected = Chroniona
close-session = Zamknij sesję
shortcuts-windows-and-tabs = Okna i karty
close-window = Zamknij okno
next-tab = Następna karta
previous-tab = Poprzednia karta
switch-to-tab-range = Przełącz na kartę 1–9
toggle-title-bar = Przełącz pasek tytułu
focus-pane-left = Fokus na lewy panel
focus-pane-right = Fokus na prawy panel
focus-pane-above = Fokus na górny panel
focus-pane-below = Fokus na dolny panel
move-and-resize-panes = Przenoszenie i zmiana rozmiaru paneli
session-tabs = Karty sesji
next-session = Następna sesja
previous-session = Poprzednia sesja
switch-to-session-range = Przełącz na sesję 1–9
zoom-in = Powiększ
zoom-out = Pomniejsz
original-size = Oryginalny rozmiar
scroll-page-up = Przewiń stronę w górę
scroll-page-down = Przewiń stronę w dół
previous-prompt = Poprzedni znak zachęty
next-prompt = Następny znak zachęty
shortcuts-general = Ogólne
showing-sessions-needs-newer-server = Wspólne wyświetlanie sesji wymaga nowszego serwera terminala
protecting-tabs-needs-newer-server = Ochrona kart wymaga nowszego serwera terminala
splitting-needs-newer-server = Dzielenie wymaga nowszego serwera terminala
tab-split-limit = Tej karty nie można podzielić dalej
sessions-detached-tooltip =
    { $count ->
        [one] Sesje ({ $count } odłączona)
        [few] Sesje ({ $count } odłączone)
        [many] Sesje ({ $count } odłączonych)
       *[other] Sesje ({ $count } odłączonych)
    }
find-previous = Poprzednie dopasowanie
find-next = Następne dopasowanie
close-find = Zamknij wyszukiwanie
find-no-matches = Brak dopasowań
color = Kolor
filter-sessions = Filtruj sesje
sessions-in-this-window = W tym oknie
sessions-in-other-windows = W innych oknach
sessions-detached = Odłączone
no-matching-sessions = Brak pasujących sesji
no-matching-sessions-description = Spróbuj innej nazwy sesji, tytułu karty lub działającego programu.
clear-filter = Wyczyść filtr
no-active-sessions = Brak aktywnych sesji
no-active-sessions-description = Uruchom nową sesję, aby uruchamiać programy w tle.
detached-session-actions = Czynności dla odłączonych sesji
open-all-detached = Otwórz wszystkie odłączone
close-all-detached = Zamknij wszystkie odłączone
close-idle-sessions-button =
    { $count ->
        [one] Zamknij { $count } bezczynną
        [few] Zamknij { $count } bezczynne
        [many] Zamknij { $count } bezczynnych
       *[other] Zamknij { $count } bezczynnych
    }
select-sessions = Zaznacz sesje
sessions-selected-count =
    { $count ->
        [one] Zaznaczono { $count }
        [few] Zaznaczono { $count }
        [many] Zaznaczono { $count }
       *[other] Zaznaczono { $count }
    }
deselect-all = Odznacz wszystko
done = Gotowe
close-selected-count = Zamknij zaznaczone ({ $count })
select = Zaznacz
session-active = Aktywna
running-programs-badge =
    { $count ->
        [one] { $count } aktywny
        [few] { $count } aktywne
        [many] { $count } aktywnych
       *[other] { $count } aktywnych
    }
session-idle = Bezczynna
rename-session-tooltip = Zmień nazwę { $session }
detach-session-tooltip = Odłącz { $session }
protected-tab-prevents-closing = Chroniona karta uniemożliwia zamknięcie
close-session-tooltip = Zamknij { $session }
more-actions-for-session = Więcej czynności dla { $session }
open-in-new-window = Otwórz w nowym oknie
bar-control-badge = STEROWANIE
bar-key-arrows = strzałki
bar-hint-focus = fokus
bar-key-shift = shift
bar-hint-swap = zamień
bar-key-ctrl = ctrl
bar-hint-resize = rozmiar
bar-hint-tab = karta
bar-hint-split = podziel
bar-hint-close = zamknij
bar-hint-protect = chroń
bar-hint-zoom = powiększ
bar-hint-to-tab = do karty
bar-hint-detach = odłącz
bar-hint-leave = wyjdź
bar-zoomed-badge = powiększony
bar-hint-control = sterowanie
