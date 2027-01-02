# Caret's strings in French.

about-summary = Le terminal du bureau Meridian
terminal-program-failed = Ce terminal n’a pas pu exécuter son programme
settings-unreadable = Le fichier de paramètres est illisible et n’est pas utilisé : { $why }
command-finished = Commande terminée
command-failed = Échec de la commande
paste-too-long = Le texte est trop long pour être collé
rename-tab = Renommer l’onglet
rename-tab-body = Sans nom, l’onglet affiche le titre du programme.
cancel = Annuler
rename = Renommer
name = Nom
naming-sessions-needs-newer-server = Nommer les sessions nécessite un serveur de terminal plus récent
rename-session = Renommer la session
rename-session-body = Sans nom, la session est identifiée par son numéro.
session-number = Session { $number }
session-protected-cannot-close = Cette session contient un onglet protégé. Retirez sa protection avant de fermer.
close = Fermer
close-session-named-heading = Fermer « { $session } » ?
detach = Détacher
protected-sessions-cannot-close = Les sessions protégées ne peuvent pas être fermées. Retirez d’abord la protection de leurs onglets.
close-all-detached-heading = Fermer toutes les sessions détachées ?
detached-sessions-will-end =
    { $count ->
        [one] { $count } session détachée va se terminer.
       *[other] { $count } sessions détachées vont se terminer.
    }
close-all = Tout fermer
close-selected-sessions-heading = Fermer les sessions sélectionnées ?
selected-sessions-will-end =
    { $count ->
        [one] { $count } session sélectionnée va se terminer.
       *[other] { $count } sessions sélectionnées vont se terminer.
    }
close-selected = Fermer la sélection
tab-protected-cannot-close = Cet onglet est protégé. Retirez sa protection avant de fermer.
tab-panes-will-close =
    { $count ->
        [one] { $count } panneau de cet onglet sera fermé.
       *[other] { $count } panneaux de cet onglet seront fermés.
    }
close-tab-heading = Fermer l’onglet ?
close-tab = Fermer l’onglet
close-pane = Fermer le panneau
close-pane-heading = Fermer le panneau ?
program-running-session-ends = « { $program } » est toujours en cours d’exécution, et la session « { $session } » se terminera avec son dernier onglet.
unnamed-program-running-session-ends = Un programme est toujours en cours d’exécution, et la session « { $session } » se terminera avec son dernier onglet.
session-ends-with-last-tab = La session « { $session } » se terminera avec son dernier onglet.
close-session-heading = Fermer la session ?
close-window-heading = Fermer la fenêtre ?
protected-tabs-open-heading =
    { $count ->
        [one] Onglet protégé ouvert
       *[other] Onglets protégés ouverts
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } onglet protégé empêche la fermeture de cette fenêtre. Détachez pour le laisser tourner ou retirez d’abord sa protection.
       *[other] { $count } onglets protégés empêchent la fermeture de cette fenêtre. Détachez pour les laisser tourner ou retirez d’abord leur protection.
    }
paste-several-lines-heading = Coller plusieurs lignes ?
paste-several-lines-body = Le programme ici ne distingue pas le texte collé : chaque ligne sera exécutée comme si elle était saisie et validée.
paste = Coller
close-session-running-summary = « { $session } » ({ $summary }) exécute { $programs }. La fermer les arrêtera.
close-session-running = « { $session } » exécute { $programs }. La fermer les arrêtera.
close-session-idle-summary = « { $session } » ({ $summary }) n’a aucun programme en cours et sera fermée.
close-session-idle = « { $session } » n’a aucun programme en cours et sera fermée.
close-session-programs-summary = Les programmes de « { $session } » ({ $summary }) seront arrêtés.
close-session-programs = Les programmes dans les onglets de « { $session } » seront arrêtés.
programs-in-sessions-will-stop =
    { $count ->
        [one] { $count } programme qu’elles contiennent sera arrêté.
       *[other] { $count } programmes qu’elles contiennent seront arrêtés.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } session protégée restera ouverte.
       *[other] { $count } sessions protégées resteront ouvertes.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } session se terminera avec cette fenêtre.
       *[other] { $count } sessions se termineront avec cette fenêtre.
    }
session-ends-with-window = La session « { $session } » se terminera avec cette fenêtre.
window-tabs-will-close =
    { $count ->
        [one] { $count } onglet de cette fenêtre sera fermé.
       *[other] { $count } onglets de cette fenêtre seront fermés.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } panneau de cette fenêtre sera fermé.
       *[other] { $count } panneaux de cette fenêtre seront fermés.
    }
programs-in-session-will-stop =
    { $count ->
        [one] { $count } programme en cours d’exécution sera arrêté.
       *[other] { $count } programmes en cours d’exécution seront arrêtés.
    }
programs-in-window-will-stop =
    { $count ->
        [one] { $count } programme est toujours en cours dans cette fenêtre et sera arrêté.
       *[other] { $count } programmes sont toujours en cours dans cette fenêtre et seront arrêtés.
    }
tab-count =
    { $count ->
        [one] { $count } onglet
       *[other] { $count } onglets
    }
pane-count =
    { $count ->
        [one] { $count } panneau
       *[other] { $count } panneaux
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } et { $more } autres
unnamed-program-running-in-tab = Un programme est toujours en cours dans cet onglet et sera arrêté.
unnamed-program-running-in-pane = Un programme est toujours en cours dans ce panneau et sera arrêté.
program-running-in-tab = « { $program } » est toujours en cours dans cet onglet et sera arrêté.
program-running-in-pane = « { $program } » est toujours en cours dans ce panneau et sera arrêté.
control-mode-hints = Flèches focus · Maj inverser · Ctrl taille · V S scinder · X fermer · Z zoom · T onglet · D détacher
moving-panes-needs-newer-server = Déplacer des panneaux nécessite un serveur de terminal plus récent
unprotect-tab = Retirer la protection
protect-tab = Protéger l’onglet
new-window = Nouvelle fenêtre
file = Fichier
edit = Édition
view = Affichage
window = Fenêtre
new-tab = Nouvel onglet
new-session = Nouvelle session
new-profile-window = Nouvelle fenêtre « { $profile } »
detach-session = Détacher la session
detach-window = Détacher la fenêtre
sessions = Sessions
preferences = Préférences
full-screen = Plein écran
keyboard-shortcuts = Raccourcis clavier
about-caret = À propos du Terminal
quit = Quitter
copy = Copier
select-all = Tout sélectionner
deselect = Désélectionner
open-link = Ouvrir le lien
copy-link-address = Copier l’adresse du lien
find = Rechercher
show-title-bar = Afficher la barre de titre
main-menu = Menu principal
split-right = Scinder à droite
split-down = Scinder en bas
move-to-session = Déplacer vers une session
listing-sessions-needs-newer-server = Lister les sessions nécessite un serveur de terminal plus récent
closed-idle-sessions =
    { $count ->
        [one] { $count } session inactive fermée
       *[other] { $count } sessions inactives fermées
    }
new-sessions-need-newer-server = Créer des sessions nécessite un serveur de terminal plus récent
show-session-title = Afficher { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } session détachée
       *[other] { $count } sessions détachées
    }
show = Afficher
settings-save-failed = Impossible d’enregistrer les paramètres
config-file-create-failed = Impossible de créer le fichier de configuration
settings-reset-done = Paramètres réinitialisés par défaut
font-features-invalid = Utilisez des balises OpenType telles que zero, ss01, calt=0
custom-command-unclosed-quote = Guillemet non fermé dans la commande
reset-profile-settings-body = Les paramètres du profil « { $profile } » reviendront aux valeurs globales par défaut.
reset-all-settings-body = Tous les paramètres reviendront aux valeurs par défaut. Les profils et raccourcis personnalisés seront conservés.
reset-settings-heading = Réinitialiser les paramètres ?
reset = Réinitialiser
appearance = Apparence
terminal = Terminal
editing-profile-settings = Modification des paramètres du profil « { $profile } »
edit-global = Modifier globalement
editing-global-settings-with-profile = Modification des paramètres globaux (la fenêtre utilise le profil « { $profile } »)
edit-profile = Modifier le profil
color-scheme-dark = Sombre
color-scheme-light = Clair
color-scheme-system = Système
style = Style
color-scheme = Jeu de couleurs
light-palette = Palette claire
light-palette-subtitle = Utilisée lorsque la fenêtre est en style clair
dark-palette = Palette sombre
dark-palette-subtitle = Utilisée lorsque la fenêtre est en style sombre
font-family = Famille de polices
font-size = Taille de police
ligatures = Ligatures
ligatures-subtitle = Fusionner les séquences de symboles comme -> et !=
font = Police
cursor-beam = Barre verticale
cursor-block = Bloc
cursor-underline = Soulignement
cursor = Curseur
cursor-shape = Forme du curseur
cursor-shape-subtitle = Forme par défaut avant qu’un programme ne la modifie
scroll-bars-hover = Au défilement ou au survol
scroll-bars-visible = Toujours visibles
scroll-bars-hidden = Masquées
scroll-bars = Barres de défilement
scrolling = Défilement
scrollback-lines = Lignes d’historique
scrollback-lines-subtitle = Lignes d’historique conservées par nouveau terminal
smooth-scrolling = Défilement fluide
smooth-scrolling-subtitle = Faire défiler l’historique au pixel près plutôt que ligne par ligne
scroll-speed = Vitesse de défilement
scroll-speed-subtitle = Multiplicateur pour la molette et le pavé tactile
scroll-on-keystroke = Défiler à la saisie
scroll-on-keystroke-subtitle = Revenir en bas lors de la frappe
scroll-on-output = Défiler à la sortie
scroll-on-output-subtitle = Revenir en bas dès qu’une nouvelle sortie arrive
scroll-pane-under-pointer = Faire défiler le panneau sous le pointeur
scroll-pane-under-pointer-subtitle = Faire défiler le panneau survolé sans changer le focus
custom-command-placeholder = Shell par défaut (nouveaux onglets et panneaux)
custom-command = Commande personnalisée
shell-and-programs = Shell et programmes
shell-and-programs-description = La commande personnalisée s’applique aux nouveaux onglets et panneaux ouverts.
audible-bell = Signal sonore
audible-bell-subtitle = Jouer un son lorsqu’un programme déclenche la cloche
program-notifications = Notifications des programmes
program-notifications-subtitle = Autoriser les onglets en arrière-plan à envoyer des notifications de bureau
program-clipboard-access = Accès au presse-papiers par les programmes
program-clipboard-access-subtitle = Autoriser les programmes à copier du texte dans le presse-papiers
session-click-popup = Afficher les onglets de session
session-click-switch = Basculer vers la session
session-list-click-add = Ajouter à cette fenêtre
session-list-click-replace = Remplacer la session actuelle
session-tab-click = Clic sur un onglet de session
sessions-list-click = Clic dans la liste des sessions
detach-on-window-close = Détacher à la fermeture de la fenêtre
detach-on-window-close-subtitle = Laisser les programmes tourner en arrière-plan à la fermeture d’une fenêtre
detached-sessions-notice = Avis de sessions détachées
detached-sessions-notice-subtitle = Afficher un avis dans les nouvelles fenêtres lorsque des sessions détachées existent
middle-click-detach = Clic central sur un onglet de session pour détacher
session-colors = Couleurs de session
session-colors-subtitle = Attribuer à chaque session une couleur d’accent sur les onglets et bordures
panes = Panneaux
pane-divider-width = Largeur du séparateur de panneaux
pane-divider-width-subtitle = Épaisseur en pixels des lignes entre panneaux scindés
active-pane-session-color = Mettre le panneau actif dans la couleur de session
active-pane-session-color-subtitle = Désactivé utilise un fort contraste au lieu de la couleur de session
rounded-control-ring = Anneau de mode contrôle arrondi
rounded-control-ring-subtitle = Arrondir les coins du cadre de surbrillance en mode contrôle
configuration = Configuration
configuration-description = Les modifications s’appliquent immédiatement à toutes les fenêtres Caret ouvertes. Les profils, palettes personnalisées, dispositions prédéfinies et raccourcis peuvent être modifiés dans le fichier de configuration.
open-configuration-file = Ouvrir le fichier de configuration
reset-settings-to-defaults = Réinitialiser les paramètres
reset-settings-to-defaults-subtitle = Restaurer tous les paramètres ci-dessus en conservant profils et raccourcis
palette-caret = Caret
palette-preview = Aperçu de la palette
background-opacity = Opacité de l’arrière-plan
opacity-percent = { $percent } %
system-default-font = Par défaut du système ({ $family })
system-default = Par défaut du système
following-system-font-size = Suit la taille système ({ $size } pt)
following-default-font-size = Suit la taille par défaut en points
custom-font-size = Taille personnalisée en points
use-system-font-size = Utiliser la taille de police système
use-system-font-size-subtitle = Effacer la taille de police personnalisée
font-features-placeholder = zero, ss01, calt=0
opentype-features = Fonctions OpenType
preview = Aperçu
save-layout-as-preset = Enregistrer la disposition comme préréglage
presets = Préréglages
presets-need-newer-server = Les préréglages nécessitent un serveur de terminal plus récent
preset-not-found = Aucun préréglage nommé « { $name } »
preset-unusable = Le préréglage « { $name } » est inutilisable : { $why }
save-preset-body = Chaque panneau conserve son dossier et le programme qui y tourne.
save = Enregistrer
preset-name-placeholder = dev
preset-name-invalid = Un nom de préréglage ne peut pas commencer par un point ni contenir une barre oblique
preset-already-exists = Le préréglage « { $name } » existe déjà
preset-name-invalid-toast = Un nom de préréglage ne peut pas commencer par un point ni contenir une barre oblique
preset-saved = Préréglage « { $name } » enregistré
preset-write-failed = Impossible d’écrire le préréglage
color-blue = Bleu
color-teal = Sarcelle
color-green = Vert
color-yellow = Jaune
color-orange = Orange
color-red = Rouge
color-pink = Rose
color-purple = Violet
color-slate = Ardoise
protected = Protégé
close-session = Fermer la session
shortcuts-windows-and-tabs = Fenêtres et onglets
close-window = Fermer la fenêtre
next-tab = Onglet suivant
previous-tab = Onglet précédent
switch-to-tab-range = Aller à l’onglet 1 à 9
toggle-title-bar = Afficher ou masquer la barre de titre
focus-pane-left = Focus sur le panneau de gauche
focus-pane-right = Focus sur le panneau de droite
focus-pane-above = Focus sur le panneau du dessus
focus-pane-below = Focus sur le panneau du dessous
move-and-resize-panes = Déplacer et redimensionner les panneaux
session-tabs = Onglets de session
next-session = Session suivante
previous-session = Session précédente
switch-to-session-range = Aller à la session 1 à 9
zoom-in = Zoom avant
zoom-out = Zoom arrière
original-size = Taille d’origine
scroll-page-up = Page précédente
scroll-page-down = Page suivante
previous-prompt = Invite précédente
next-prompt = Invite suivante
shortcuts-general = Général
showing-sessions-needs-newer-server = Afficher plusieurs sessions ensemble nécessite un serveur de terminal plus récent
protecting-tabs-needs-newer-server = Protéger les onglets nécessite un serveur de terminal plus récent
splitting-needs-newer-server = Scinder nécessite un serveur de terminal plus récent
tab-split-limit = Cet onglet ne peut plus être scindé
sessions-detached-tooltip =
    { $count ->
        [one] Sessions ({ $count } détachée)
       *[other] Sessions ({ $count } détachées)
    }
find-previous = Occurrence précédente
find-next = Occurrence suivante
close-find = Fermer la recherche
find-no-matches = Aucune occurrence
color = Couleur
filter-sessions = Filtrer les sessions
sessions-in-this-window = Dans cette fenêtre
sessions-in-other-windows = Dans d’autres fenêtres
sessions-detached = Détachées
no-matching-sessions = Aucune session correspondante
no-matching-sessions-description = Essayez un autre nom de session, titre d’onglet ou programme en cours.
clear-filter = Effacer le filtre
no-active-sessions = Aucune session active
no-active-sessions-description = Démarrez une nouvelle session pour exécuter des programmes en arrière-plan.
detached-session-actions = Actions des sessions détachées
open-all-detached = Tout ouvrir
close-all-detached = Tout fermer
close-idle-sessions-button =
    { $count ->
        [one] Fermer { $count } inactive
       *[other] Fermer { $count } inactives
    }
select-sessions = Sélectionner des sessions
sessions-selected-count =
    { $count ->
        [one] { $count } sélectionnée
       *[other] { $count } sélectionnées
    }
deselect-all = Tout désélectionner
done = Terminé
close-selected-count = Fermer la sélection ({ $count })
select = Sélectionner
session-active = Active
running-programs-badge =
    { $count ->
        [one] { $count } actif
       *[other] { $count } actifs
    }
session-idle = Inactive
rename-session-tooltip = Renommer { $session }
detach-session-tooltip = Détacher { $session }
protected-tab-prevents-closing = Un onglet protégé empêche la fermeture
close-session-tooltip = Fermer { $session }
more-actions-for-session = Plus d’actions pour { $session }
open-in-new-window = Ouvrir dans une nouvelle fenêtre
bar-control-badge = CONTRÔLE
bar-key-arrows = flèches
bar-hint-focus = focus
bar-key-shift = shift
bar-hint-swap = inverser
bar-key-ctrl = ctrl
bar-hint-resize = taille
bar-hint-tab = onglet
bar-hint-split = scinder
bar-hint-close = fermer
bar-hint-protect = protéger
bar-hint-zoom = zoom
bar-hint-to-tab = vers onglet
bar-hint-detach = détacher
bar-hint-leave = quitter
bar-zoomed-badge = zoomé
bar-hint-control = contrôle
