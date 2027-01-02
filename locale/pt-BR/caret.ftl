# Caret's strings in Brazilian Portuguese.

about-summary = O terminal da área de trabalho Meridian
terminal-program-failed = Este terminal não conseguiu executar seu programa
settings-unreadable = O arquivo de configurações não pode ser lido e não é usado: { $why }
command-finished = Comando concluído
command-failed = Falha no comando
paste-too-long = O texto é longo demais para colar
rename-tab = Renomear aba
rename-tab-body = Sem um nome, a aba mostra o título do programa.
cancel = Cancelar
rename = Renomear
name = Nome
naming-sessions-needs-newer-server = Nomear sessões requer um servidor de terminal mais recente
rename-session = Renomear sessão
rename-session-body = Sem um nome, a sessão é identificada pelo número.
session-number = Sessão { $number }
session-protected-cannot-close = Esta sessão tem uma aba protegida. Remova a proteção antes de fechar.
close = Fechar
close-session-named-heading = Fechar “{ $session }”?
detach = Destacar
protected-sessions-cannot-close = Sessões protegidas não podem ser fechadas. Remova a proteção das abas primeiro.
close-all-detached-heading = Fechar todas as destacadas?
detached-sessions-will-end =
    { $count ->
        [one] { $count } sessão destacada será encerrada.
       *[other] { $count } sessões destacadas serão encerradas.
    }
close-all = Fechar todas
close-selected-sessions-heading = Fechar sessões selecionadas?
selected-sessions-will-end =
    { $count ->
        [one] { $count } sessão selecionada será encerrada.
       *[other] { $count } sessões selecionadas serão encerradas.
    }
close-selected = Fechar selecionadas
tab-protected-cannot-close = Esta aba está protegida. Remova a proteção antes de fechar.
tab-panes-will-close =
    { $count ->
        [one] { $count } painel nesta aba será fechado.
       *[other] { $count } painéis nesta aba serão fechados.
    }
close-tab-heading = Fechar aba?
close-tab = Fechar aba
close-pane = Fechar painel
close-pane-heading = Fechar painel?
program-running-session-ends = “{ $program }” ainda está em execução, e a sessão “{ $session }” terminará com sua última aba.
unnamed-program-running-session-ends = Um programa ainda está em execução, e a sessão “{ $session }” terminará com sua última aba.
session-ends-with-last-tab = A sessão “{ $session }” terminará com sua última aba.
close-session-heading = Fechar sessão?
close-window-heading = Fechar janela?
protected-tabs-open-heading =
    { $count ->
        [one] Aba protegida aberta
       *[other] Abas protegidas abertas
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } aba protegida impede fechar esta janela. Destaque para mantê-la em execução ou remova a proteção primeiro.
       *[other] { $count } abas protegidas impedem fechar esta janela. Destaque para mantê-las em execução ou remova a proteção primeiro.
    }
paste-several-lines-heading = Colar várias linhas?
paste-several-lines-body = O programa aqui não distingue texto colado, então cada linha será executada como se fosse digitada com Enter.
paste = Colar
close-session-running-summary = “{ $session }” ({ $summary }) está executando { $programs }. Fechá-la irá interrompê-los.
close-session-running = “{ $session }” está executando { $programs }. Fechá-la irá interrompê-los.
close-session-idle-summary = “{ $session }” ({ $summary }) não tem programas em execução e será fechada.
close-session-idle = “{ $session }” não tem programas em execução e será fechada.
close-session-programs-summary = Os programas em “{ $session }” ({ $summary }) serão interrompidos.
close-session-programs = Os programas nas abas de “{ $session }” serão interrompidos.
programs-in-sessions-will-stop =
    { $count ->
        [one] { $count } programa nelas será interrompido.
       *[other] { $count } programas nelas serão interrompidos.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } sessão protegida permanecerá aberta.
       *[other] { $count } sessões protegidas permanecerão abertas.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } sessão terminará com esta janela.
       *[other] { $count } sessões terminarão com esta janela.
    }
session-ends-with-window = A sessão “{ $session }” terminará com esta janela.
window-tabs-will-close =
    { $count ->
        [one] { $count } aba nesta janela será fechada.
       *[other] { $count } abas nesta janela serão fechadas.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } painel nesta janela será fechado.
       *[other] { $count } painéis nesta janela serão fechados.
    }
programs-in-session-will-stop =
    { $count ->
        [one] { $count } programa em execução será interrompido.
       *[other] { $count } programas em execução serão interrompidos.
    }
programs-in-window-will-stop =
    { $count ->
        [one] { $count } programa ainda está em execução nesta janela e será interrompido.
       *[other] { $count } programas ainda estão em execução nesta janela e serão interrompidos.
    }
tab-count =
    { $count ->
        [one] { $count } aba
       *[other] { $count } abas
    }
pane-count =
    { $count ->
        [one] { $count } painel
       *[other] { $count } painéis
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } e mais { $more }
unnamed-program-running-in-tab = Um programa ainda está em execução nesta aba e será interrompido.
unnamed-program-running-in-pane = Um programa ainda está em execução neste painel e será interrompido.
program-running-in-tab = “{ $program }” ainda está em execução nesta aba e será interrompido.
program-running-in-pane = “{ $program }” ainda está em execução neste painel e será interrompido.
control-mode-hints = Setas foco · Shift trocar · Ctrl tamanho · V S dividir · X fechar · Z zoom · T aba · D destacar
moving-panes-needs-newer-server = Mover painéis requer um servidor de terminal mais recente
unprotect-tab = Desproteger aba
protect-tab = Proteger aba
new-window = Nova janela
file = Arquivo
edit = Editar
view = Visualizar
window = Janela
new-tab = Nova aba
new-session = Nova sessão
new-profile-window = Nova janela “{ $profile }”
detach-session = Destacar sessão
detach-window = Destacar janela
sessions = Sessões
preferences = Preferências
full-screen = Tela cheia
keyboard-shortcuts = Atalhos de teclado
about-caret = Sobre o Terminal
quit = Sair
copy = Copiar
select-all = Selecionar tudo
deselect = Desmarcar
open-link = Abrir link
copy-link-address = Copiar endereço do link
find = Localizar
show-title-bar = Mostrar barra de título
main-menu = Menu principal
split-right = Dividir à direita
split-down = Dividir abaixo
move-to-session = Mover para sessão
listing-sessions-needs-newer-server = Listar sessões requer um servidor de terminal mais recente
closed-idle-sessions =
    { $count ->
        [one] { $count } sessão ociosa fechada
       *[other] { $count } sessões ociosas fechadas
    }
new-sessions-need-newer-server = Novas sessões requerem um servidor de terminal mais recente
show-session-title = Mostrar { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } sessão destacada
       *[other] { $count } sessões destacadas
    }
show = Mostrar
settings-save-failed = Não foi possível salvar as configurações
config-file-create-failed = Não foi possível criar o arquivo de configuração
settings-reset-done = Configurações redefinidas para os padrões
font-features-invalid = Use tags OpenType como zero, ss01, calt=0
custom-command-unclosed-quote = Aspas não fechadas no comando
reset-profile-settings-body = As configurações do perfil “{ $profile }” voltarão aos padrões globais.
reset-all-settings-body = Todas as configurações voltarão aos padrões. Perfis e atalhos de teclado personalizados serão mantidos.
reset-settings-heading = Redefinir configurações?
reset = Redefinir
appearance = Aparência
terminal = Terminal
editing-profile-settings = Editando configurações do perfil “{ $profile }”
edit-global = Editar global
editing-global-settings-with-profile = Editando configurações globais (a janela usa o perfil “{ $profile }”)
edit-profile = Editar perfil
color-scheme-dark = Escuro
color-scheme-light = Claro
color-scheme-system = Sistema
style = Estilo
color-scheme = Esquema de cores
light-palette = Paleta clara
light-palette-subtitle = Usada quando a janela está no estilo claro
dark-palette = Paleta escura
dark-palette-subtitle = Usada quando a janela está no estilo escuro
font-family = Família da fonte
font-size = Tamanho da fonte
ligatures = Ligaduras
ligatures-subtitle = Unir sequências de símbolos como -> e !=
font = Fonte
cursor-beam = Barra vertical
cursor-block = Bloco
cursor-underline = Sublinhado
cursor = Cursor
cursor-shape = Formato do cursor
cursor-shape-subtitle = Formato padrão antes de um programa alterá-lo
scroll-bars-hover = Ao rolar ou passar o mouse
scroll-bars-visible = Sempre visíveis
scroll-bars-hidden = Ocultas
scroll-bars = Barras de rolagem
scrolling = Rolagem
scrollback-lines = Linhas de histórico
scrollback-lines-subtitle = Linhas de histórico mantidas por novo terminal
smooth-scrolling = Rolagem suave
smooth-scrolling-subtitle = Mover o histórico por pixel em vez de linhas inteiras
scroll-speed = Velocidade de rolagem
scroll-speed-subtitle = Multiplicador para roda do mouse e touchpad
scroll-on-keystroke = Rolar ao digitar
scroll-on-keystroke-subtitle = Ir para o final ao digitar
scroll-on-output = Rolar com nova saída
scroll-on-output-subtitle = Ir para o final quando nova saída chegar
scroll-pane-under-pointer = Rolar painel sob o ponteiro
scroll-pane-under-pointer-subtitle = Rolar o painel apontado sem mudar o foco
custom-command-placeholder = Shell padrão (novas abas e painéis)
custom-command = Comando personalizado
shell-and-programs = Shell e programas
shell-and-programs-description = O comando personalizado se aplica a novas abas e painéis abertos.
audible-bell = Campainha sonora
audible-bell-subtitle = Reproduzir um som quando um programa tocar a campainha
program-notifications = Notificações de programas
program-notifications-subtitle = Permitir que abas em segundo plano enviem notificações na área de trabalho
program-clipboard-access = Acesso de programas à área de transferência
program-clipboard-access-subtitle = Permitir que programas copiem texto para a área de transferência
session-click-popup = Mostrar abas da sessão
session-click-switch = Alternar para a sessão
session-list-click-add = Adicionar a esta janela
session-list-click-replace = Substituir sessão atual
session-tab-click = Clique na aba de sessão
sessions-list-click = Clique na lista de sessões
detach-on-window-close = Destacar ao fechar janela
detach-on-window-close-subtitle = Manter programas executando em segundo plano ao fechar uma janela
detached-sessions-notice = Aviso de sessões destacadas
detached-sessions-notice-subtitle = Mostrar aviso em novas janelas quando houver sessões destacadas
middle-click-detach = Clique do meio na aba de sessão para destacar
session-colors = Cores de sessão
session-colors-subtitle = Atribuir uma cor de destaque a cada sessão nas abas e bordas
panes = Painéis
pane-divider-width = Largura do divisor de painéis
pane-divider-width-subtitle = Espessura em pixels das linhas entre painéis divididos
active-pane-session-color = Destacar painel focado com a cor da sessão
active-pane-session-color-subtitle = Desativado usa alto contraste em vez da cor da sessão
rounded-control-ring = Anel arredondado no modo controle
rounded-control-ring-subtitle = Arredondar os cantos do anel de destaque no modo controle
configuration = Configuração
configuration-description = As alterações se aplicam imediatamente a todas as janelas abertas do Caret. Perfis, esquemas de cores personalizados, predefinições de divisão e atalhos podem ser editados no arquivo de configuração.
open-configuration-file = Abrir arquivo de configuração
reset-settings-to-defaults = Redefinir configurações para padrões
reset-settings-to-defaults-subtitle = Restaurar todas as configurações acima mantendo perfis e atalhos
palette-caret = Caret
palette-preview = Prévia da paleta
background-opacity = Opacidade do fundo
opacity-percent = { $percent }%
system-default-font = Padrão do sistema ({ $family })
system-default = Padrão do sistema
following-system-font-size = Seguindo padrão do sistema ({ $size } pt)
following-default-font-size = Seguindo tamanho padrão em pontos
custom-font-size = Tamanho personalizado em pontos
use-system-font-size = Usar tamanho de fonte do sistema
use-system-font-size-subtitle = Limpar substituição do tamanho da fonte
font-features-placeholder = zero, ss01, calt=0
opentype-features = Recursos OpenType
preview = Prévia
save-layout-as-preset = Salvar layout como predefinição
presets = Predefinições
presets-need-newer-server = Predefinições requerem um servidor de terminal mais recente
preset-not-found = Não existe predefinição “{ $name }”
preset-unusable = A predefinição “{ $name }” não pode ser usada: { $why }
save-preset-body = Cada painel mantém sua pasta e o programa em execução.
save = Salvar
preset-name-placeholder = dev
preset-name-invalid = Um nome de predefinição não pode começar com ponto nem conter barra
preset-already-exists = Já existe uma predefinição “{ $name }”
preset-name-invalid-toast = O nome de uma predefinição não pode começar com ponto nem conter barra
preset-saved = Predefinição “{ $name }” salva
preset-write-failed = Não foi possível gravar a predefinição
color-blue = Azul
color-teal = Azul-petróleo
color-green = Verde
color-yellow = Amarelo
color-orange = Laranja
color-red = Vermelho
color-pink = Rosa
color-purple = Roxo
color-slate = Ardósia
protected = Protegida
close-session = Fechar sessão
shortcuts-windows-and-tabs = Janelas e abas
close-window = Fechar janela
next-tab = Próxima aba
previous-tab = Aba anterior
switch-to-tab-range = Alternar para aba 1 a 9
toggle-title-bar = Alternar barra de título
focus-pane-left = Focar painel à esquerda
focus-pane-right = Focar painel à direita
focus-pane-above = Focar painel acima
focus-pane-below = Focar painel abaixo
move-and-resize-panes = Mover e redimensionar painéis
session-tabs = Abas de sessão
next-session = Próxima sessão
previous-session = Sessão anterior
switch-to-session-range = Alternar para sessão 1 a 9
zoom-in = Ampliar
zoom-out = Reduzir
original-size = Tamanho original
scroll-page-up = Rolar página acima
scroll-page-down = Rolar página abaixo
previous-prompt = Prompt anterior
next-prompt = Próximo prompt
shortcuts-general = Geral
showing-sessions-needs-newer-server = Mostrar sessões juntas requer um servidor de terminal mais recente
protecting-tabs-needs-newer-server = Proteger abas requer um servidor de terminal mais recente
splitting-needs-newer-server = Dividir requer um servidor de terminal mais recente
tab-split-limit = Esta aba não pode ser dividida mais
sessions-detached-tooltip =
    { $count ->
        [one] Sessões ({ $count } destacada)
       *[other] Sessões ({ $count } destacadas)
    }
find-previous = Localizar anterior
find-next = Localizar próxima
close-find = Fechar busca
find-no-matches = Nenhuma ocorrência
color = Cor
filter-sessions = Filtrar sessões
sessions-in-this-window = Nesta janela
sessions-in-other-windows = Em outras janelas
sessions-detached = Destacadas
no-matching-sessions = Nenhuma sessão correspondente
no-matching-sessions-description = Tente outro nome de sessão, título de aba ou programa em execução.
clear-filter = Limpar filtro
no-active-sessions = Nenhuma sessão ativa
no-active-sessions-description = Inicie uma nova sessão para executar programas em segundo plano.
detached-session-actions = Ações de sessões destacadas
open-all-detached = Abrir todas as destacadas
close-all-detached = Fechar todas as destacadas
close-idle-sessions-button =
    { $count ->
        [one] Fechar { $count } ociosa
       *[other] Fechar { $count } ociosas
    }
select-sessions = Selecionar sessões
sessions-selected-count =
    { $count ->
        [one] { $count } selecionada
       *[other] { $count } selecionadas
    }
deselect-all = Desmarcar tudo
done = Concluído
close-selected-count = Fechar selecionadas ({ $count })
select = Selecionar
session-active = Ativa
running-programs-badge =
    { $count ->
        [one] { $count } em execução
       *[other] { $count } em execução
    }
session-idle = Ociosa
rename-session-tooltip = Renomear { $session }
detach-session-tooltip = Destacar { $session }
protected-tab-prevents-closing = Aba protegida impede fechamento
close-session-tooltip = Fechar { $session }
more-actions-for-session = Mais ações para { $session }
open-in-new-window = Abrir em nova janela
bar-control-badge = CONTROLE
bar-key-arrows = setas
bar-hint-focus = foco
bar-key-shift = shift
bar-hint-swap = trocar
bar-key-ctrl = ctrl
bar-hint-resize = tamanho
bar-hint-tab = aba
bar-hint-split = dividir
bar-hint-close = fechar
bar-hint-protect = proteger
bar-hint-zoom = zoom
bar-hint-to-tab = para aba
bar-hint-detach = destacar
bar-hint-leave = sair
bar-zoomed-badge = ampliado
bar-hint-control = controle
