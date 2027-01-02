# Caret's strings in Italian.

about-summary = Il terminale del desktop Meridian
terminal-program-failed = Questo terminale non è riuscito ad avviare il programma
settings-unreadable = Il file delle impostazioni non è leggibile e non viene utilizzato: { $why }
command-finished = Comando terminato
command-failed = Comando non riuscito
paste-too-long = Il testo è troppo lungo per essere incollato
rename-tab = Rinomina scheda
rename-tab-body = Senza un nome, la scheda mostra il titolo del programma.
cancel = Annulla
rename = Rinomina
name = Nome
naming-sessions-needs-newer-server = Rinominare le sessioni richiede un server terminale più recente
rename-session = Rinomina sessione
rename-session-body = Senza un nome, la sessione è identificata dal numero.
session-number = Sessione { $number }
session-protected-cannot-close = Questa sessione contiene una scheda protetta. Rimuovi la protezione prima di chiudere.
close = Chiudi
close-session-named-heading = Chiudere «{ $session }»?
detach = Stacca
protected-sessions-cannot-close = Le sessioni protette non possono essere chiuse. Rimuovi prima la protezione delle loro schede.
close-all-detached-heading = Chiudere tutte le staccate?
detached-sessions-will-end =
    { $count ->
        [one] { $count } sessione staccata terminerà.
       *[other] { $count } sessioni staccate termineranno.
    }
close-all = Chiudi tutte
close-selected-sessions-heading = Chiudere le sessioni selezionate?
selected-sessions-will-end =
    { $count ->
        [one] { $count } sessione selezionata terminerà.
       *[other] { $count } sessioni selezionate termineranno.
    }
close-selected = Chiudi selezionate
tab-protected-cannot-close = Questa scheda è protetta. Rimuovi la protezione prima di chiudere.
tab-panes-will-close =
    { $count ->
        [one] { $count } riquadro in questa scheda verrà chiuso.
       *[other] { $count } riquadri in questa scheda verranno chiusi.
    }
close-tab-heading = Chiudere la scheda?
close-tab = Chiudi scheda
close-pane = Chiudi riquadro
close-pane-heading = Chiudere il riquadro?
program-running-session-ends = «{ $program }» è ancora in esecuzione e la sessione «{ $session }» terminerà con l’ultima scheda.
unnamed-program-running-session-ends = Un programma è ancora in esecuzione e la sessione «{ $session }» terminerà con l’ultima scheda.
session-ends-with-last-tab = La sessione «{ $session }» terminerà con l’ultima scheda.
close-session-heading = Chiudere la sessione?
close-window-heading = Chiudere la finestra?
protected-tabs-open-heading =
    { $count ->
        [one] Scheda protetta aperta
       *[other] Schede protette aperte
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } scheda protetta impedisce di chiudere questa finestra. Stacca per mantenerla in esecuzione o rimuovi prima la protezione.
       *[other] { $count } schede protette impediscono di chiudere questa finestra. Stacca per mantenerle in esecuzione o rimuovi prima la protezione.
    }
paste-several-lines-heading = Incollare più righe?
paste-several-lines-body = Il programma qui non marca il testo incollato, quindi ogni riga viene eseguita come se fosse digitata con Invio.
paste = Incolla
close-session-running-summary = «{ $session }» ({ $summary }) sta eseguendo { $programs }. Chiudendola verranno arrestati.
close-session-running = «{ $session }» sta eseguendo { $programs }. Chiudendola verranno arrestati.
close-session-idle-summary = «{ $session }» ({ $summary }) non ha programmi in esecuzione e verrà chiusa.
close-session-idle = «{ $session }» non ha programmi in esecuzione e verrà chiusa.
close-session-programs-summary = I programmi in «{ $session }» ({ $summary }) verranno arrestati.
close-session-programs = I programmi nelle schede di «{ $session }» verranno arrestati.
programs-in-sessions-will-stop =
    { $count ->
        [one] { $count } programma al loro interno verrà arrestato.
       *[other] { $count } programmi al loro interno verranno arrestati.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } sessione protetta resterà aperta.
       *[other] { $count } sessioni protette resteranno aperte.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } sessione terminerà con questa finestra.
       *[other] { $count } sessioni termineranno con questa finestra.
    }
session-ends-with-window = La sessione «{ $session }» terminerà con questa finestra.
window-tabs-will-close =
    { $count ->
        [one] { $count } scheda in questa finestra verrà chiusa.
       *[other] { $count } schede in questa finestra verranno chiuse.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } riquadro in questa finestra verrà chiuso.
       *[other] { $count } riquadri in questa finestra verranno chiusi.
    }
programs-in-session-will-stop =
    { $count ->
        [one] Un programma in esecuzione verrà arrestato.
       *[other] { $count } programmi in esecuzione verranno arrestati.
    }
programs-in-window-will-stop =
    { $count ->
        [one] Un programma è ancora in esecuzione in questa finestra e verrà arrestato.
       *[other] { $count } programmi sono ancora in esecuzione in questa finestra e verranno arrestati.
    }
tab-count =
    { $count ->
        [one] { $count } scheda
       *[other] { $count } schede
    }
pane-count =
    { $count ->
        [one] { $count } riquadro
       *[other] { $count } riquadri
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } e altri { $more }
unnamed-program-running-in-tab = Un programma è ancora in esecuzione in questa scheda e verrà arrestato.
unnamed-program-running-in-pane = Un programma è ancora in esecuzione in questo riquadro e verrà arrestato.
program-running-in-tab = «{ $program }» è ancora in esecuzione in questa scheda e verrà arrestato.
program-running-in-pane = «{ $program }» è ancora in esecuzione in questo riquadro e verrà arrestato.
control-mode-hints = Frecce focus · Maiusc scambia · Ctrl dimensioni · V S dividi · X chiudi · Z zoom · T scheda · D stacca
moving-panes-needs-newer-server = Spostare riquadri richiede un server terminale più recente
unprotect-tab = Rimuovi protezione scheda
protect-tab = Proteggi scheda
new-window = Nuova finestra
file = File
edit = Modifica
view = Visualizza
window = Finestra
new-tab = Nuova scheda
new-session = Nuova sessione
new-profile-window = Nuova finestra «{ $profile }»
detach-session = Stacca sessione
detach-window = Stacca finestra
sessions = Sessioni
preferences = Preferenze
full-screen = Schermo intero
keyboard-shortcuts = Scorciatoie da tastiera
about-caret = Informazioni su Terminale
quit = Esci
copy = Copia
select-all = Seleziona tutto
deselect = Deseleziona
open-link = Apri collegamento
copy-link-address = Copia indirizzo collegamento
find = Trova
show-title-bar = Mostra barra del titolo
main-menu = Menu principale
split-right = Dividi a destra
split-down = Dividi in basso
move-to-session = Sposta nella sessione
listing-sessions-needs-newer-server = Elencare le sessioni richiede un server terminale più recente
closed-idle-sessions =
    { $count ->
        [one] Chiusa { $count } sessione inattiva
       *[other] Chiuse { $count } sessioni inattive
    }
new-sessions-need-newer-server = Creare nuove sessioni richiede un server terminale più recente
show-session-title = Mostra { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } sessione staccata
       *[other] { $count } sessioni staccate
    }
show = Mostra
settings-save-failed = Impossibile salvare le impostazioni
config-file-create-failed = Impossibile creare il file di configurazione
settings-reset-done = Impostazioni ripristinate ai valori predefiniti
font-features-invalid = Usa tag OpenType come zero, ss01, calt=0
custom-command-unclosed-quote = Virgolette non chiuse nel comando
reset-profile-settings-body = Le impostazioni del profilo «{ $profile }» torneranno ai valori predefiniti globali.
reset-all-settings-body = Tutte le impostazioni torneranno ai valori predefiniti. Profili e scorciatoie personalizzate verranno mantenuti.
reset-settings-heading = Ripristinare le impostazioni?
reset = Ripristina
appearance = Aspetto
terminal = Terminale
editing-profile-settings = Modifica impostazioni del profilo «{ $profile }»
edit-global = Modifica globali
editing-global-settings-with-profile = Modifica impostazioni globali (la finestra usa il profilo «{ $profile }»)
edit-profile = Modifica profilo
color-scheme-dark = Scuro
color-scheme-light = Chiaro
color-scheme-system = Sistema
style = Stile
color-scheme = Schema colori
light-palette = Tavolozza chiara
light-palette-subtitle = Usata quando la finestra è in stile chiaro
dark-palette = Tavolozza scura
dark-palette-subtitle = Usata quando la finestra è in stile scuro
font-family = Famiglia carattere
font-size = Dimensione carattere
ligatures = Legature
ligatures-subtitle = Unisci sequenze di simboli come -> e !=
font = Carattere
cursor-beam = Barra
cursor-block = Blocco
cursor-underline = Sottolineatura
cursor = Cursore
cursor-shape = Forma del cursore
cursor-shape-subtitle = Forma predefinita prima che un programma la cambi
scroll-bars-hover = Durante lo scorrimento o al passaggio
scroll-bars-visible = Sempre visibili
scroll-bars-hidden = Nascoste
scroll-bars = Barre di scorrimento
scrolling = Scorrimento
scrollback-lines = Righe di cronologia
scrollback-lines-subtitle = Righe di cronologia mantenute per ogni nuovo terminale
smooth-scrolling = Scorrimento fluido
smooth-scrolling-subtitle = Scorri la cronologia per pixel anziché per intere righe
scroll-speed = Velocità di scorrimento
scroll-speed-subtitle = Moltiplicatore per rotellina e touchpad
scroll-on-keystroke = Scorri alla digitazione
scroll-on-keystroke-subtitle = Vai in fondo mentre digiti
scroll-on-output = Scorri all’output
scroll-on-output-subtitle = Vai in fondo quando arriva nuovo output
scroll-pane-under-pointer = Scorri riquadro sotto il puntatore
scroll-pane-under-pointer-subtitle = Scorri il riquadro puntato senza cambiare il focus
custom-command-placeholder = Shell predefinita (nuove schede e riquadri)
custom-command = Comando personalizzato
shell-and-programs = Shell e programmi
shell-and-programs-description = Il comando personalizzato si applica alle nuove schede e ai nuovi riquadri.
audible-bell = Segnale acustico
audible-bell-subtitle = Riproduci un suono quando un programma attiva la campanella
program-notifications = Notifiche dei programmi
program-notifications-subtitle = Consenti alle schede in background di inviare notifiche desktop
program-clipboard-access = Accesso dei programmi agli appunti
program-clipboard-access-subtitle = Consenti ai programmi di copiare testo negli appunti
session-click-popup = Mostra schede sessione
session-click-switch = Passa alla sessione
session-list-click-add = Aggiungi a questa finestra
session-list-click-replace = Sostituisci sessione corrente
session-tab-click = Clic su scheda sessione
sessions-list-click = Clic nella lista sessioni
detach-on-window-close = Stacca alla chiusura della finestra
detach-on-window-close-subtitle = Mantieni i programmi in esecuzione in background quando chiudi una finestra
detached-sessions-notice = Avviso sessioni staccate
detached-sessions-notice-subtitle = Mostra una notifica nelle nuove finestre quando esistono sessioni staccate
middle-click-detach = Clic centrale sulla scheda sessione per staccare
session-colors = Colori sessione
session-colors-subtitle = Assegna a ogni sessione un colore di accento su schede e bordi
panes = Riquadri
pane-divider-width = Spessore divisore riquadri
pane-divider-width-subtitle = Spessore in pixel delle linee tra riquadri divisi
active-pane-session-color = Evidenzia riquadro attivo nel colore della sessione
active-pane-session-color-subtitle = Disattivo usa alto contrasto anziché il colore della sessione
rounded-control-ring = Bordo arrotondato in modalità controllo
rounded-control-ring-subtitle = Arrotonda gli angoli del bordo di evidenziazione in modalità controllo
configuration = Configurazione
configuration-description = Le modifiche si applicano subito a tutte le finestre aperte di Caret. Profili, schemi colore personalizzati, preimpostazioni di divisione e scorciatoie possono essere modificati nel file di configurazione.
open-configuration-file = Apri file di configurazione
reset-settings-to-defaults = Ripristina impostazioni predefinite
reset-settings-to-defaults-subtitle = Ripristina tutte le impostazioni sopra mantenendo profili e scorciatoie
palette-caret = Caret
palette-preview = Anteprima tavolozza
background-opacity = Opacità sfondo
opacity-percent = { $percent }%
system-default-font = Predefinito di sistema ({ $family })
system-default = Predefinito di sistema
following-system-font-size = Segue predefinito di sistema ({ $size } pt)
following-default-font-size = Segue dimensione predefinita in punti
custom-font-size = Dimensione personalizzata in punti
use-system-font-size = Usa dimensione carattere di sistema
use-system-font-size-subtitle = Rimuovi dimensione carattere personalizzata
font-features-placeholder = zero, ss01, calt=0
opentype-features = Funzioni OpenType
preview = Anteprima
save-layout-as-preset = Salva layout come preimpostazione
presets = Preimpostazioni
presets-need-newer-server = Le preimpostazioni richiedono un server terminale più recente
preset-not-found = Non esiste la preimpostazione «{ $name }»
preset-unusable = La preimpostazione «{ $name }» non può essere usata: { $why }
save-preset-body = Ogni riquadro mantiene la propria cartella e il programma in esecuzione.
save = Salva
preset-name-placeholder = dev
preset-name-invalid = Il nome di una preimpostazione non può iniziare con un punto o contenere una barra
preset-already-exists = Esiste già una preimpostazione «{ $name }»
preset-name-invalid-toast = Il nome di una preimpostazione non può iniziare con un punto o contenere una barra
preset-saved = Preimpostazione «{ $name }» salvata
preset-write-failed = Impossibile scrivere la preimpostazione
color-blue = Blu
color-teal = Ottanio
color-green = Verde
color-yellow = Giallo
color-orange = Arancione
color-red = Rosso
color-pink = Rosa
color-purple = Viola
color-slate = Ardesia
protected = Protetta
close-session = Chiudi sessione
shortcuts-windows-and-tabs = Finestre e schede
close-window = Chiudi finestra
next-tab = Scheda successiva
previous-tab = Scheda precedente
switch-to-tab-range = Passa alla scheda da 1 a 9
toggle-title-bar = Mostra o nascondi barra del titolo
focus-pane-left = Focus su riquadro a sinistra
focus-pane-right = Focus su riquadro a destra
focus-pane-above = Focus su riquadro sopra
focus-pane-below = Focus su riquadro sotto
move-and-resize-panes = Sposta e ridimensiona riquadri
session-tabs = Schede sessione
next-session = Sessione successiva
previous-session = Sessione precedente
switch-to-session-range = Passa alla sessione da 1 a 9
zoom-in = Ingrandisci
zoom-out = Riduci
original-size = Dimensione originale
scroll-page-up = Scorri pagina su
scroll-page-down = Scorri pagina giù
previous-prompt = Prompt precedente
next-prompt = Prompt successivo
shortcuts-general = Generali
showing-sessions-needs-newer-server = Mostrare più sessioni insieme richiede un server terminale più recente
protecting-tabs-needs-newer-server = Proteggere le schede richiede un server terminale più recente
splitting-needs-newer-server = Dividere richiede un server terminale più recente
tab-split-limit = Questa scheda non può essere ulteriormente divisa
sessions-detached-tooltip =
    { $count ->
        [one] Sessioni ({ $count } staccata)
       *[other] Sessioni ({ $count } staccate)
    }
find-previous = Trova precedente
find-next = Trova successivo
close-find = Chiudi ricerca
find-no-matches = Nessuna corrispondenza
color = Colore
filter-sessions = Filtra sessioni
sessions-in-this-window = In questa finestra
sessions-in-other-windows = In altre finestre
sessions-detached = Staccate
no-matching-sessions = Nessuna sessione corrispondente
no-matching-sessions-description = Prova un altro nome di sessione, titolo di scheda o programma in esecuzione.
clear-filter = Cancella filtro
no-active-sessions = Nessuna sessione attiva
no-active-sessions-description = Avvia una nuova sessione per eseguire programmi in background.
detached-session-actions = Azioni sessioni staccate
open-all-detached = Apri tutte le staccate
close-all-detached = Chiudi tutte le staccate
close-idle-sessions-button =
    { $count ->
        [one] Chiudi { $count } inattiva
       *[other] Chiudi { $count } inattive
    }
select-sessions = Seleziona sessioni
sessions-selected-count =
    { $count ->
        [one] { $count } selezionata
       *[other] { $count } selezionate
    }
deselect-all = Deseleziona tutto
done = Fine
close-selected-count = Chiudi selezionate ({ $count })
select = Seleziona
session-active = Attiva
running-programs-badge =
    { $count ->
        [one] { $count } in esecuzione
       *[other] { $count } in esecuzione
    }
session-idle = Inattiva
rename-session-tooltip = Rinomina { $session }
detach-session-tooltip = Stacca { $session }
protected-tab-prevents-closing = Una scheda protetta impedisce la chiusura
close-session-tooltip = Chiudi { $session }
more-actions-for-session = Altre azioni per { $session }
open-in-new-window = Apri in nuova finestra
bar-control-badge = CONTROLLO
bar-key-arrows = frecce
bar-hint-focus = focus
bar-key-shift = shift
bar-hint-swap = scambia
bar-key-ctrl = ctrl
bar-hint-resize = dimensioni
bar-hint-tab = scheda
bar-hint-split = dividi
bar-hint-close = chiudi
bar-hint-protect = proteggi
bar-hint-zoom = zoom
bar-hint-to-tab = a scheda
bar-hint-detach = stacca
bar-hint-leave = esci
bar-zoomed-badge = ingrandito
bar-hint-control = controllo
