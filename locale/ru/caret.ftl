# The Russian of Caret's strings.

about-summary = Терминал рабочего стола Meridian
terminal-program-failed = Этот терминал не смог запустить программу
settings-unreadable = Файл настроек не удаётся прочитать, и он не используется: { $why }
command-finished = Команда завершена
command-failed = Команда завершилась с ошибкой
paste-too-long = Текст слишком длинный для вставки
rename-tab = Переименовать вкладку
rename-tab-body = Без имени вкладка показывает заголовок программы.
cancel = Отмена
rename = Переименовать
name = Название
naming-sessions-needs-newer-server = Для имён сеансов нужен более новый терминальный сервер
rename-session = Переименовать сеанс
rename-session-body = Без имени сеанс называется по номеру.
session-number = Сеанс { $number }
session-protected-cannot-close = В этом сеансе есть защищённая вкладка. Снимите защиту перед закрытием.
close = Закрыть
close-session-named-heading = Закрыть «{ $session }»?
detach = Отсоединить
protected-sessions-cannot-close = Защищённые сеансы нельзя закрыть. Сначала снимите защиту с их вкладок.
close-all-detached-heading = Закрыть все отсоединённые?
detached-sessions-will-end =
    { $count ->
        [one] { $count } отсоединённый сеанс будет завершён.
        [few] { $count } отсоединённых сеанса будут завершены.
        [many] { $count } отсоединённых сеансов будут завершены.
       *[other] { $count } отсоединённых сеансов будут завершены.
    }
close-all = Закрыть все
close-selected-sessions-heading = Закрыть выбранные сеансы?
selected-sessions-will-end =
    { $count ->
        [one] { $count } выбранный сеанс будет завершён.
        [few] { $count } выбранных сеанса будут завершены.
        [many] { $count } выбранных сеансов будут завершены.
       *[other] { $count } выбранных сеансов будут завершены.
    }
close-selected = Закрыть выбранные
tab-protected-cannot-close = Эта вкладка защищена. Снимите защиту перед закрытием.
tab-panes-will-close =
    { $count ->
        [one] { $count } панель в этой вкладке будет закрыта.
        [few] { $count } панели в этой вкладке будут закрыты.
        [many] { $count } панелей в этой вкладке будут закрыты.
       *[other] { $count } панелей в этой вкладке будут закрыты.
    }
close-tab-heading = Закрыть вкладку?
close-tab = Закрыть вкладку
close-pane = Закрыть панель
close-pane-heading = Закрыть панель?
program-running-session-ends = «{ $program }» ещё работает, а сеанс «{ $session }» завершится с последней вкладкой.
unnamed-program-running-session-ends = Программа ещё работает, а сеанс «{ $session }» завершится с последней вкладкой.
session-ends-with-last-tab = Сеанс «{ $session }» завершится с последней вкладкой.
close-session-heading = Закрыть сеанс?
close-window-heading = Закрыть окно?
protected-tabs-open-heading =
    { $count ->
        [one] Открыта защищённая вкладка
        [few] Открыты защищённые вкладки
        [many] Открыты защищённые вкладки
       *[other] Открыты защищённые вкладки
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } защищённая вкладка не даёт закрыть это окно. Отсоедините окно, чтобы сохранить её работу, или сначала снимите защиту с вкладки.
        [few] { $count } защищённые вкладки не дают закрыть это окно. Отсоедините окно, чтобы сохранить их работу, или сначала снимите защиту с вкладок.
        [many] { $count } защищённых вкладок не дают закрыть это окно. Отсоедините окно, чтобы сохранить их работу, или сначала снимите защиту с вкладок.
       *[other] { $count } защищённых вкладок не дают закрыть это окно. Отсоедините окно, чтобы сохранить их работу, или сначала снимите защиту с вкладок.
    }
paste-several-lines-heading = Вставить несколько строк?
paste-several-lines-body = Эта программа не отмечает вставленный текст, поэтому каждая строка выполнится, как если бы её набрали и нажали Enter.
paste = Вставить
close-session-running-summary = В «{ $session }» ({ $summary }) работают { $programs }. Закрытие прервёт их работу.
close-session-running = В «{ $session }» работают { $programs }. Закрытие прервёт их работу.
close-session-idle-summary = В «{ $session }» ({ $summary }) нет запущенных программ; сеанс будет закрыт.
close-session-idle = В «{ $session }» нет запущенных программ; сеанс будет закрыт.
close-session-programs-summary = Работа программ в «{ $session }» ({ $summary }) будет прервана.
close-session-programs = Работа программ во вкладках «{ $session }» будет прервана.
programs-in-sessions-will-stop =
    { $count ->
        [one] Работа { $count } программы в них будет прервана.
        [few] Работа { $count } программ в них будет прервана.
        [many] Работа { $count } программ в них будет прервана.
       *[other] Работа { $count } программ в них будет прервана.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } защищённый сеанс останется открытым.
        [few] { $count } защищённых сеанса останутся открытыми.
        [many] { $count } защищённых сеансов останутся открытыми.
       *[other] { $count } защищённых сеансов останутся открытыми.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } сеанс завершится вместе с этим окном.
        [few] { $count } сеанса завершатся вместе с этим окном.
        [many] { $count } сеансов завершатся вместе с этим окном.
       *[other] { $count } сеансов завершатся вместе с этим окном.
    }
session-ends-with-window = Сеанс «{ $session }» завершится вместе с этим окном.
window-tabs-will-close =
    { $count ->
        [one] { $count } вкладка в этом окне будет закрыта.
        [few] { $count } вкладки в этом окне будут закрыты.
        [many] { $count } вкладок в этом окне будут закрыты.
       *[other] { $count } вкладок в этом окне будут закрыты.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } панель в этом окне будет закрыта.
        [few] { $count } панели в этом окне будут закрыты.
        [many] { $count } панелей в этом окне будут закрыты.
       *[other] { $count } панелей в этом окне будут закрыты.
    }
programs-in-session-will-stop =
    { $count ->
        [one] { $count } работающая в нём программа будет остановлена.
        [few] { $count } работающие в нём программы будут остановлены.
        [many] { $count } работающих в нём программ будут остановлены.
       *[other] { $count } работающих в нём программ будут остановлены.
    }
programs-in-window-will-stop =
    { $count ->
        [one] В этом окне ещё работает { $count } программа, её работа будет прервана.
        [few] В этом окне ещё работают { $count } программы, их работа будет прервана.
        [many] В этом окне ещё работают { $count } программ, их работа будет прервана.
       *[other] В этом окне ещё работают { $count } программ, их работа будет прервана.
    }
tab-count =
    { $count ->
        [one] { $count } вкладка
        [few] { $count } вкладки
        [many] { $count } вкладок
       *[other] { $count } вкладок
    }
pane-count =
    { $count ->
        [one] { $count } панель
        [few] { $count } панели
        [many] { $count } панелей
       *[other] { $count } панелей
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } и ещё { $more }
unnamed-program-running-in-tab = В этой вкладке ещё работает программа, её работа будет прервана.
unnamed-program-running-in-pane = В этой панели ещё работает программа, её работа будет прервана.
program-running-in-tab = В этой вкладке ещё работает «{ $program }», и её работа будет прервана.
program-running-in-pane = В этой панели ещё работает «{ $program }», и её работа будет прервана.
control-mode-hints = Стрелки фокус · Shift обмен · Ctrl размер · V S разделить · X закрыть · Z развернуть · T вкладка · D отсоединить
moving-panes-needs-newer-server = Для перемещения панелей нужен более новый терминальный сервер
unprotect-tab = Снять защиту со вкладки
protect-tab = Защитить вкладку
new-window = Новое окно
file = Файл
edit = Правка
view = Вид
window = Окно
new-tab = Новая вкладка
new-session = Новый сеанс
new-profile-window = Новое окно «{ $profile }»
detach-session = Отсоединить сеанс
detach-window = Отсоединить окно
sessions = Сеансы
preferences = Параметры
full-screen = Во весь экран
keyboard-shortcuts = Комбинации клавиш
about-caret = О программе Терминал
quit = Выйти
copy = Копировать
select-all = Выделить всё
deselect = Снять выделение
open-link = Открыть ссылку
copy-link-address = Копировать адрес ссылки
find = Найти
show-title-bar = Показать заголовок окна
main-menu = Главное меню
split-right = Разделить вправо
split-down = Разделить вниз
move-to-session = Переместить в сеанс
listing-sessions-needs-newer-server = Для списка сеансов нужен более новый терминальный сервер
closed-idle-sessions =
    { $count ->
        [one] Закрыт { $count } неактивный сеанс
        [few] Закрыто { $count } неактивных сеанса
        [many] Закрыто { $count } неактивных сеансов
       *[other] Закрыто { $count } неактивных сеансов
    }
new-sessions-need-newer-server = Для новых сеансов нужен более новый терминальный сервер
show-session-title = Показать { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } отсоединённый сеанс
        [few] { $count } отсоединённых сеанса
        [many] { $count } отсоединённых сеансов
       *[other] { $count } отсоединённых сеансов
    }
show = Показать
settings-save-failed = Не удалось сохранить параметры
config-file-create-failed = Не удалось создать файл параметров
settings-reset-done = Параметры сброшены к значениям по умолчанию
font-features-invalid = Укажите теги OpenType, например zero, ss01, calt=0
custom-command-unclosed-quote = Незакрытая кавычка в команде
reset-profile-settings-body = Параметры профиля «{ $profile }» будут сброшены к общим значениям.
reset-all-settings-body = Все параметры вернутся к значениям по умолчанию. Профили и собственные комбинации клавиш сохранятся.
reset-settings-heading = Сбросить параметры?
reset = Сбросить
appearance = Внешний вид
terminal = Терминал
editing-profile-settings = Изменение параметров профиля «{ $profile }»
edit-global = Изменить общие
editing-global-settings-with-profile = Изменение общих параметров (окно использует профиль «{ $profile }»)
edit-profile = Изменить профиль
color-scheme-dark = Тёмный
color-scheme-light = Светлый
color-scheme-system = Системная
style = Стиль
color-scheme = Цветовая схема
light-palette = Светлая палитра
light-palette-subtitle = Используется, когда окно в светлом стиле
dark-palette = Тёмная палитра
dark-palette-subtitle = Используется, когда окно в тёмном стиле
font-family = Шрифт
font-size = Размер шрифта
ligatures = Лигатуры
ligatures-subtitle = Соединять последовательности символов вроде -> и !=
font = Шрифт
cursor-beam = Черта
cursor-block = Блок
cursor-underline = Подчёркивание
cursor = Курсор
cursor-shape = Форма курсора
cursor-shape-subtitle = Начальная форма до изменения программой
scroll-bars-hover = При прокрутке и наведении
scroll-bars-visible = Всегда видимы
scroll-bars-hidden = Скрыты
scroll-bars = Полосы прокрутки
scrolling = Прокрутка
scrollback-lines = Строк в истории
scrollback-lines-subtitle = Сколько строк истории хранить в каждом новом терминале
smooth-scrolling = Плавная прокрутка
smooth-scrolling-subtitle = Прокручивать историю попиксельно, а не целыми строками
scroll-speed = Скорость прокрутки
scroll-speed-subtitle = Множитель для колеса мыши и сенсорной панели
scroll-on-keystroke = Прокрутка при нажатии клавиш
scroll-on-keystroke-subtitle = Переходить вниз при вводе
scroll-on-output = Прокрутка при выводе
scroll-on-output-subtitle = Переходить вниз при новом выводе
scroll-pane-under-pointer = Прокручивать панель под указателем
scroll-pane-under-pointer-subtitle = Прокручивать панель под курсором без смены фокуса
custom-command-placeholder = Оболочка по умолчанию (новые вкладки и панели)
custom-command = Своя команда
shell-and-programs = Оболочка и программы
shell-and-programs-description = Своя команда применяется к новым вкладкам и панелям.
audible-bell = Звуковой сигнал
audible-bell-subtitle = Воспроизводить звук при сигнале от программы
program-notifications = Уведомления программ
program-notifications-subtitle = Разрешить фоновым вкладкам отправлять системные уведомления
program-clipboard-access = Доступ программ к буферу обмена
program-clipboard-access-subtitle = Разрешить программам копировать текст в буфер обмена
session-click-popup = Показать вкладки сеанса
session-click-switch = Переключиться на сеанс
session-list-click-add = Добавить в это окно
session-list-click-replace = Заменить текущий сеанс
session-tab-click = Нажатие на вкладку сеанса
sessions-list-click = Нажатие в списке сеансов
detach-on-window-close = Отсоединять при закрытии окна
detach-on-window-close-subtitle = Оставлять программы работать в фоне при закрытии окна
detached-sessions-notice = Уведомление об отсоединённых сеансах
detached-sessions-notice-subtitle = Показывать уведомление в новых окнах при наличии отсоединённых сеансов
middle-click-detach = Средняя кнопка на вкладке отсоединяет сеанс
session-colors = Цвета сеансов
session-colors-subtitle = Назначать каждому сеансу свой акцентный цвет на вкладках и границах
panes = Панели
pane-divider-width = Толщина разделителя панелей
pane-divider-width-subtitle = Толщина линий между панелями в пикселях
active-pane-session-color = Подсвечивать активную панель цветом сеанса
active-pane-session-color-subtitle = Если выключено, используется контрастная подсветка вместо цвета сеанса
rounded-control-ring = Скруглённая рамка режима управления
rounded-control-ring-subtitle = Скруглять углы рамки выделения в режиме управления
configuration = Конфигурация
configuration-description = Изменения сразу применяются ко всем открытым окнам Caret. Профили, свои цветовые схемы, пресеты панелей и комбинации клавиш можно настроить в файле конфигурации.
open-configuration-file = Открыть файл конфигурации
reset-settings-to-defaults = Сбросить параметры по умолчанию
reset-settings-to-defaults-subtitle = Вернуть все параметры выше к исходным, сохранив профили и комбинации клавиш
palette-caret = Caret
palette-preview = Предпросмотр палитры
background-opacity = Непрозрачность фона
opacity-percent = { $percent }%
system-default-font = Системный ({ $family })
system-default = Системный
following-system-font-size = Как в системе ({ $size } pt)
following-default-font-size = Размер по умолчанию в пунктах
custom-font-size = Свой размер в пунктах
use-system-font-size = Системный размер шрифта
use-system-font-size-subtitle = Сбросить свой размер шрифта
font-features-placeholder = zero, ss01, calt=0
opentype-features = Возможности OpenType
preview = Предпросмотр
save-layout-as-preset = Сохранить раскладку как пресет
presets = Пресеты
presets-need-newer-server = Для пресетов нужен более новый сервер терминала
preset-not-found = Нет пресета «{ $name }»
preset-unusable = Пресет «{ $name }» нельзя использовать: { $why }
save-preset-body = Каждая панель сохранит свой каталог и запущенную в ней программу.
save = Сохранить
preset-name-placeholder = dev
preset-name-invalid = Имя пресета не может начинаться с точки или содержать косую черту
preset-already-exists = Пресет «{ $name }» уже есть
preset-name-invalid-toast = Имя пресета не может начинаться с точки или содержать косую черту
preset-saved = Пресет «{ $name }» сохранён
preset-write-failed = Не удалось записать пресет
color-blue = Синий
color-teal = Бирюзовый
color-green = Зелёный
color-yellow = Жёлтый
color-orange = Оранжевый
color-red = Красный
color-pink = Розовый
color-purple = Фиолетовый
color-slate = Серо-синий
protected = Защищён
close-session = Закрыть сеанс
shortcuts-windows-and-tabs = Окна и вкладки
close-window = Закрыть окно
next-tab = Следующая вкладка
previous-tab = Предыдущая вкладка
switch-to-tab-range = Перейти к вкладке с 1 по 9
toggle-title-bar = Показать или скрыть заголовок окна
focus-pane-left = Панель слева
focus-pane-right = Панель справа
focus-pane-above = Панель выше
focus-pane-below = Панель ниже
move-and-resize-panes = Перемещать панели и менять их размер
session-tabs = Вкладки сеанса
next-session = Следующий сеанс
previous-session = Предыдущий сеанс
switch-to-session-range = Перейти к сеансу с 1 по 9
zoom-in = Увеличить
zoom-out = Уменьшить
original-size = Обычный размер
scroll-page-up = Страница вверх
scroll-page-down = Страница вниз
previous-prompt = Предыдущее приглашение
next-prompt = Следующее приглашение
shortcuts-general = Общие
showing-sessions-needs-newer-server = Для показа сеансов вместе нужен более новый терминальный сервер
protecting-tabs-needs-newer-server = Для защиты вкладок нужен более новый терминальный сервер
splitting-needs-newer-server = Для разделения нужен более новый терминальный сервер
tab-split-limit = Эту вкладку больше нельзя разделить
sessions-detached-tooltip =
    { $count ->
        [one] Сеансы ({ $count } отсоединён)
        [few] Сеансы ({ $count } отсоединены)
        [many] Сеансы ({ $count } отсоединено)
       *[other] Сеансы ({ $count } отсоединено)
    }
find-previous = Найти предыдущее
find-next = Найти следующее
close-find = Закрыть поиск
find-no-matches = Нет совпадений
color = Цвет
filter-sessions = Фильтровать сеансы
sessions-in-this-window = В этом окне
sessions-in-other-windows = В других окнах
sessions-detached = Отсоединённые
no-matching-sessions = Подходящие сеансы не найдены
no-matching-sessions-description = Попробуйте другое имя сеанса, заголовок вкладки или запущенную программу.
clear-filter = Сбросить фильтр
no-active-sessions = Нет активных сеансов
no-active-sessions-description = Создайте новый сеанс, чтобы программы работали в фоне.
detached-session-actions = Действия с отсоединёнными сеансами
open-all-detached = Открыть все отсоединённые
close-all-detached = Закрыть все отсоединённые
close-idle-sessions-button =
    { $count ->
        [one] Закрыть { $count } неактивный
        [few] Закрыть { $count } неактивных
        [many] Закрыть { $count } неактивных
       *[other] Закрыть { $count } неактивных
    }
select-sessions = Выбор сеансов
sessions-selected-count =
    { $count ->
        [one] Выбран { $count }
        [few] Выбрано { $count }
        [many] Выбрано { $count }
       *[other] Выбрано { $count }
    }
deselect-all = Снять выбор
done = Готово
close-selected-count = Закрыть выбранные ({ $count })
select = Выбрать
session-active = Активный
running-programs-badge =
    { $count ->
        [one] { $count } запущена
        [few] { $count } запущены
        [many] { $count } запущено
       *[other] { $count } запущено
    }
session-idle = Свободен
rename-session-tooltip = Переименовать { $session }
detach-session-tooltip = Отсоединить { $session }
protected-tab-prevents-closing = Защищённая вкладка не даёт закрыть
close-session-tooltip = Закрыть { $session }
more-actions-for-session = Другие действия для { $session }
open-in-new-window = Открыть в новом окне
bar-control-badge = УПРАВЛЕНИЕ
bar-key-arrows = стрелки
bar-hint-focus = фокус
bar-key-shift = shift
bar-hint-swap = обмен
bar-key-ctrl = ctrl
bar-hint-resize = размер
bar-hint-tab = вкладка
bar-hint-split = разделить
bar-hint-close = закрыть
bar-hint-protect = защитить
bar-hint-zoom = развернуть
bar-hint-to-tab = во вкладку
bar-hint-detach = отсоединить
bar-hint-leave = выход
bar-zoomed-badge = развёрнуто
bar-hint-control = управление
