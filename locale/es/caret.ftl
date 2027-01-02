# Caret's strings in Spanish.

about-summary = La terminal del escritorio Meridian
terminal-program-failed = Esta terminal no pudo ejecutar su programa
settings-unreadable = El archivo de configuración no se puede leer y no se usa: { $why }
command-finished = Comando finalizado
command-failed = Error en el comando
paste-too-long = El texto es demasiado largo para pegarlo
rename-tab = Renombrar pestaña
rename-tab-body = Sin nombre, la pestaña muestra el título del programa.
cancel = Cancelar
rename = Renombrar
name = Nombre
naming-sessions-needs-newer-server = Nombrar sesiones requiere un servidor de terminal más reciente
rename-session = Renombrar sesión
rename-session-body = Sin nombre, la sesión se identifica por su número.
session-number = Sesión { $number }
session-protected-cannot-close = Esta sesión tiene una pestaña protegida. Quite la protección antes de cerrar.
close = Cerrar
close-session-named-heading = ¿Cerrar «{ $session }»?
detach = Desacoplar
protected-sessions-cannot-close = Las sesiones protegidas no se pueden cerrar. Quite primero la protección de sus pestañas.
close-all-detached-heading = ¿Cerrar todas las desacopladas?
detached-sessions-will-end =
    { $count ->
        [one] Finalizará { $count } sesión desacoplada.
       *[other] Finalizarán { $count } sesiones desacopladas.
    }
close-all = Cerrar todas
close-selected-sessions-heading = ¿Cerrar sesiones seleccionadas?
selected-sessions-will-end =
    { $count ->
        [one] Finalizará { $count } sesión seleccionada.
       *[other] Finalizarán { $count } sesiones seleccionadas.
    }
close-selected = Cerrar seleccionadas
tab-protected-cannot-close = Esta pestaña está protegida. Quite la protección antes de cerrar.
tab-panes-will-close =
    { $count ->
        [one] Se cerrará { $count } panel en esta pestaña.
       *[other] Se cerrarán { $count } paneles en esta pestaña.
    }
close-tab-heading = ¿Cerrar pestaña?
close-tab = Cerrar pestaña
close-pane = Cerrar panel
close-pane-heading = ¿Cerrar panel?
program-running-session-ends = «{ $program }» sigue en ejecución y la sesión «{ $session }» terminará con su última pestaña.
unnamed-program-running-session-ends = Hay un programa en ejecución y la sesión «{ $session }» terminará con su última pestaña.
session-ends-with-last-tab = La sesión «{ $session }» terminará con su última pestaña.
close-session-heading = ¿Cerrar sesión?
close-window-heading = ¿Cerrar ventana?
protected-tabs-open-heading =
    { $count ->
        [one] Pestaña protegida abierta
       *[other] Pestañas protegidas abiertas
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } pestaña protegida impide cerrar esta ventana. Desacople para mantenerla en ejecución o quite primero la protección.
       *[other] { $count } pestañas protegidas impiden cerrar esta ventana. Desacople para mantenerlas en ejecución o quite primero la protección.
    }
paste-several-lines-heading = ¿Pegar varias líneas?
paste-several-lines-body = El programa actual no marca el texto pegado, por lo que cada línea se ejecutará como si se escribiera y pulsara Intro.
paste = Pegar
close-session-running-summary = «{ $session }» ({ $summary }) está ejecutando { $programs }. Al cerrarla se detendrán.
close-session-running = «{ $session }» está ejecutando { $programs }. Al cerrarla se detendrán.
close-session-idle-summary = «{ $session }» ({ $summary }) no tiene programas en ejecución y se cerrará.
close-session-idle = «{ $session }» no tiene programas en ejecución y se cerrará.
close-session-programs-summary = Los programas en «{ $session }» ({ $summary }) se detendrán.
close-session-programs = Los programas en las pestañas de «{ $session }» se detendrán.
programs-in-sessions-will-stop =
    { $count ->
        [one] Se detendrá { $count } programa en ellas.
       *[other] Se detendrán { $count } programas en ellas.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } sesión protegida permanecerá abierta.
       *[other] { $count } sesiones protegidas permanecerán abiertas.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } sesión terminará con esta ventana.
       *[other] { $count } sesiones terminarán con esta ventana.
    }
session-ends-with-window = La sesión «{ $session }» terminará con esta ventana.
window-tabs-will-close =
    { $count ->
        [one] Se cerrará { $count } pestaña en esta ventana.
       *[other] Se cerrarán { $count } pestañas en esta ventana.
    }
window-panes-will-close =
    { $count ->
        [one] Se cerrará { $count } panel en esta ventana.
       *[other] Se cerrarán { $count } paneles en esta ventana.
    }
programs-in-session-will-stop =
    { $count ->
        [one] Se detendrá un programa que se ejecuta en ella.
       *[other] Se detendrán { $count } programas que se ejecutan en ella.
    }
programs-in-window-will-stop =
    { $count ->
        [one] Hay un programa en ejecución en esta ventana y se detendrá.
       *[other] Hay { $count } programas en ejecución en esta ventana y se detendrán.
    }
tab-count =
    { $count ->
        [one] { $count } pestaña
       *[other] { $count } pestañas
    }
pane-count =
    { $count ->
        [one] { $count } panel
       *[other] { $count } paneles
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } y { $more } más
unnamed-program-running-in-tab = Hay un programa en ejecución en esta pestaña y se detendrá.
unnamed-program-running-in-pane = Hay un programa en ejecución en este panel y se detendrá.
program-running-in-tab = «{ $program }» sigue en ejecución en esta pestaña y se detendrá.
program-running-in-pane = «{ $program }» sigue en ejecución en este panel y se detendrá.
control-mode-hints = Flechas foco · Mayús intercambiar · Ctrl tamaño · V S dividir · X cerrar · Z zum · T pestaña · D desacoplar
moving-panes-needs-newer-server = Mover paneles requiere un servidor de terminal más reciente
unprotect-tab = Quitar protección
protect-tab = Proteger pestaña
new-window = Nueva ventana
file = Archivo
edit = Editar
view = Ver
window = Ventana
new-tab = Nueva pestaña
new-session = Nueva sesión
new-profile-window = Nueva ventana «{ $profile }»
detach-session = Desacoplar sesión
detach-window = Desacoplar ventana
sessions = Sesiones
preferences = Preferencias
full-screen = Pantalla completa
keyboard-shortcuts = Atajos de teclado
about-caret = Acerca de Terminal
quit = Salir
copy = Copiar
select-all = Seleccionar todo
deselect = Deseleccionar
open-link = Abrir enlace
copy-link-address = Copiar dirección del enlace
find = Buscar
show-title-bar = Mostrar barra de título
main-menu = Menú principal
split-right = Dividir a la derecha
split-down = Dividir abajo
move-to-session = Mover a sesión
listing-sessions-needs-newer-server = Listar sesiones requiere un servidor de terminal más reciente
closed-idle-sessions =
    { $count ->
        [one] Se cerró { $count } sesión inactiva
       *[other] Se cerraron { $count } sesiones inactivas
    }
new-sessions-need-newer-server = Las sesiones nuevas requieren un servidor de terminal más reciente
show-session-title = Mostrar { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } sesión desacoplada
       *[other] { $count } sesiones desacopladas
    }
show = Mostrar
settings-save-failed = No se pudo guardar la configuración
config-file-create-failed = No se pudo crear el archivo de configuración
settings-reset-done = Configuración restablecida a los valores predeterminados
font-features-invalid = Use etiquetas OpenType como zero, ss01, calt=0
custom-command-unclosed-quote = Comilla sin cerrar en el comando
reset-profile-settings-body = La configuración del perfil «{ $profile }» volverá a los valores globales predeterminados.
reset-all-settings-body = Toda la configuración volverá a sus valores predeterminados. Se conservarán los perfiles y los atajos personalizados.
reset-settings-heading = ¿Restablecer configuración?
reset = Restablecer
appearance = Apariencia
terminal = Terminal
editing-profile-settings = Editando configuración del perfil «{ $profile }»
edit-global = Editar global
editing-global-settings-with-profile = Editando configuración global (la ventana usa el perfil «{ $profile }»)
edit-profile = Editar perfil
color-scheme-dark = Oscuro
color-scheme-light = Claro
color-scheme-system = Sistema
style = Estilo
color-scheme = Esquema de colores
light-palette = Paleta clara
light-palette-subtitle = Usada cuando la ventana tiene estilo claro
dark-palette = Paleta oscura
dark-palette-subtitle = Usada cuando la ventana tiene estilo oscuro
font-family = Familia tipográfica
font-size = Tamaño de letra
ligatures = Ligaduras
ligatures-subtitle = Unir secuencias de símbolos como -> y !=
font = Tipografía
cursor-beam = Barra
cursor-block = Bloque
cursor-underline = Subrayado
cursor = Cursor
cursor-shape = Forma del cursor
cursor-shape-subtitle = Forma predeterminada antes de que un programa la cambie
scroll-bars-hover = Al desplazar o pasar el cursor
scroll-bars-visible = Siempre visibles
scroll-bars-hidden = Ocultas
scroll-bars = Barras de desplazamiento
scrolling = Desplazamiento
scrollback-lines = Líneas de historial
scrollback-lines-subtitle = Líneas de historial conservadas por terminal nueva
smooth-scrolling = Desplazamiento suave
smooth-scrolling-subtitle = Desplazar el historial píxel a píxel en lugar de líneas completas
scroll-speed = Velocidad de desplazamiento
scroll-speed-subtitle = Multiplicador para rueda y panel táctil
scroll-on-keystroke = Desplazar al teclear
scroll-on-keystroke-subtitle = Saltar al final al escribir
scroll-on-output = Desplazar con salida nueva
scroll-on-output-subtitle = Saltar al final cuando llegue salida nueva
scroll-pane-under-pointer = Desplazar panel bajo el puntero
scroll-pane-under-pointer-subtitle = Desplazar el panel señalado sin cambiar el foco
custom-command-placeholder = Intérprete predeterminado (pestañas y paneles nuevos)
custom-command = Comando personalizado
shell-and-programs = Intérprete y programas
shell-and-programs-description = El comando personalizado se aplica a pestañas y paneles recién abiertos.
audible-bell = Campana audible
audible-bell-subtitle = Reproducir un sonido cuando un programa haga sonar la campana
program-notifications = Notificaciones de programas
program-notifications-subtitle = Permitir que las pestañas en segundo plano envíen notificaciones de escritorio
program-clipboard-access = Acceso de programas al portapapeles
program-clipboard-access-subtitle = Permitir que los programas copien texto al portapapeles
session-click-popup = Mostrar pestañas de sesión
session-click-switch = Cambiar a la sesión
session-list-click-add = Añadir a esta ventana
session-list-click-replace = Reemplazar sesión actual
session-tab-click = Clic en pestaña de sesión
sessions-list-click = Clic en lista de sesiones
detach-on-window-close = Desacoplar al cerrar ventana
detach-on-window-close-subtitle = Mantener programas ejecutándose en segundo plano al cerrar una ventana
detached-sessions-notice = Aviso de sesiones desacopladas
detached-sessions-notice-subtitle = Mostrar un aviso en ventanas nuevas cuando existan sesiones desacopladas
middle-click-detach = Clic central en pestaña de sesión para desacoplar
session-colors = Colores de sesión
session-colors-subtitle = Asignar a cada sesión un color de acento en pestañas y bordes
panes = Paneles
pane-divider-width = Grosor del divisor de paneles
pane-divider-width-subtitle = Grosor en píxeles de las líneas entre paneles divididos
active-pane-session-color = Resaltar panel activo con el color de sesión
active-pane-session-color-subtitle = Desactivado usa alto contraste en lugar del color de sesión
rounded-control-ring = Marco redondeado de modo control
rounded-control-ring-subtitle = Redondear las esquinas del marco de resaltado en modo control
configuration = Configuración
configuration-description = Los cambios se aplican al instante a todas las ventanas abiertas de Caret. Perfiles, esquemas de color propios, preajustes de división y atajos pueden editarse en el archivo de configuración.
open-configuration-file = Abrir archivo de configuración
reset-settings-to-defaults = Restablecer valores predeterminados
reset-settings-to-defaults-subtitle = Restaurar todos los ajustes anteriores conservando perfiles y atajos
palette-caret = Caret
palette-preview = Vista previa de paleta
background-opacity = Opacidad del fondo
opacity-percent = { $percent }%
system-default-font = Predeterminada del sistema ({ $family })
system-default = Predeterminada del sistema
following-system-font-size = Siguiendo tamaño del sistema ({ $size } pt)
following-default-font-size = Siguiendo tamaño predeterminado en puntos
custom-font-size = Tamaño personalizado en puntos
use-system-font-size = Usar tamaño de letra del sistema
use-system-font-size-subtitle = Eliminar tamaño de letra personalizado
font-features-placeholder = zero, ss01, calt=0
opentype-features = Funciones OpenType
preview = Vista previa
save-layout-as-preset = Guardar disposición como preajuste
presets = Preajustes
presets-need-newer-server = Los preajustes requieren un servidor de terminal más reciente
preset-not-found = No existe el preajuste «{ $name }»
preset-unusable = No se puede usar el preajuste «{ $name }»: { $why }
save-preset-body = Cada panel conserva su carpeta y el programa en ejecución.
save = Guardar
preset-name-placeholder = dev
preset-name-invalid = Un nombre de preajuste no puede empezar por un punto ni contener una barra
preset-already-exists = Ya existe un preajuste «{ $name }»
preset-name-invalid-toast = El nombre de un preajuste no puede empezar por un punto ni incluir una barra
preset-saved = Preajuste «{ $name }» guardado
preset-write-failed = No se pudo escribir el preajuste
color-blue = Azul
color-teal = Verde azulado
color-green = Verde
color-yellow = Amarillo
color-orange = Naranja
color-red = Rojo
color-pink = Rosa
color-purple = Morado
color-slate = Pizarra
protected = Protegida
close-session = Cerrar sesión
shortcuts-windows-and-tabs = Ventanas y pestañas
close-window = Cerrar ventana
next-tab = Pestaña siguiente
previous-tab = Pestaña anterior
switch-to-tab-range = Cambiar a pestaña 1 a 9
toggle-title-bar = Alternar barra de título
focus-pane-left = Enfocar panel izquierdo
focus-pane-right = Enfocar panel derecho
focus-pane-above = Enfocar panel superior
focus-pane-below = Enfocar panel inferior
move-and-resize-panes = Mover y redimensionar paneles
session-tabs = Pestañas de sesión
next-session = Sesión siguiente
previous-session = Sesión anterior
switch-to-session-range = Cambiar a sesión 1 a 9
zoom-in = Acercar
zoom-out = Alejar
original-size = Tamaño original
scroll-page-up = Desplazar página arriba
scroll-page-down = Desplazar página abajo
previous-prompt = Indicador anterior
next-prompt = Indicador siguiente
shortcuts-general = General
showing-sessions-needs-newer-server = Mostrar sesiones juntas requiere un servidor de terminal más reciente
protecting-tabs-needs-newer-server = Proteger pestañas requiere un servidor de terminal más reciente
splitting-needs-newer-server = Dividir requiere un servidor de terminal más reciente
tab-split-limit = Esta pestaña no se puede dividir más
sessions-detached-tooltip =
    { $count ->
        [one] Sesiones ({ $count } desacoplada)
       *[other] Sesiones ({ $count } desacopladas)
    }
find-previous = Coincidencia anterior
find-next = Coincidencia siguiente
close-find = Cerrar búsqueda
find-no-matches = Sin coincidencias
color = Color
filter-sessions = Filtrar sesiones
sessions-in-this-window = En esta ventana
sessions-in-other-windows = En otras ventanas
sessions-detached = Desacopladas
no-matching-sessions = Ninguna sesión coincide
no-matching-sessions-description = Pruebe otro nombre de sesión, título de pestaña o programa en ejecución.
clear-filter = Limpiar filtro
no-active-sessions = Sin sesiones activas
no-active-sessions-description = Inicie una sesión nueva para ejecutar programas en segundo plano.
detached-session-actions = Acciones de sesiones desacopladas
open-all-detached = Abrir todas las desacopladas
close-all-detached = Cerrar todas las desacopladas
close-idle-sessions-button =
    { $count ->
        [one] Cerrar { $count } inactiva
       *[other] Cerrar { $count } inactivas
    }
select-sessions = Seleccionar sesiones
sessions-selected-count =
    { $count ->
        [one] { $count } seleccionada
       *[other] { $count } seleccionadas
    }
deselect-all = Deseleccionar todo
done = Listo
close-selected-count = Cerrar seleccionadas ({ $count })
select = Seleccionar
session-active = Activa
running-programs-badge =
    { $count ->
        [one] { $count } en ejecución
       *[other] { $count } en ejecución
    }
session-idle = Inactiva
rename-session-tooltip = Renombrar { $session }
detach-session-tooltip = Desacoplar { $session }
protected-tab-prevents-closing = Una pestaña protegida impide cerrar
close-session-tooltip = Cerrar { $session }
more-actions-for-session = Más acciones para { $session }
open-in-new-window = Abrir en ventana nueva
bar-control-badge = CONTROL
bar-key-arrows = flechas
bar-hint-focus = foco
bar-key-shift = shift
bar-hint-swap = cambiar
bar-key-ctrl = ctrl
bar-hint-resize = tamaño
bar-hint-tab = pestaña
bar-hint-split = dividir
bar-hint-close = cerrar
bar-hint-protect = proteger
bar-hint-zoom = zum
bar-hint-to-tab = a pestaña
bar-hint-detach = desacoplar
bar-hint-leave = salir
bar-zoomed-badge = ampliado
bar-hint-control = control
