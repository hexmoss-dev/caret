# The Ukrainian of Caret's strings.

about-summary = Термінал стільниці Meridian
terminal-program-failed = Цей термінал не зміг запустити програму
settings-unreadable = Файл налаштувань не вдається прочитати, і він не використовується: { $why }
command-finished = Команду завершено
command-failed = Команда завершилася з помилкою
paste-too-long = Текст задовгий для вставлення
rename-tab = Перейменувати вкладку
rename-tab-body = Без назви вкладка показує заголовок програми.
cancel = Скасувати
rename = Перейменувати
name = Назва
naming-sessions-needs-newer-server = Для назв сеансів потрібен новіший термінальний сервер
rename-session = Перейменувати сеанс
rename-session-body = Без назви сеанс називається за номером.
session-number = Сеанс { $number }
session-protected-cannot-close = У цьому сеансі є захищена вкладка. Зніміть захист перед закриттям.
close = Закрити
close-session-named-heading = Закрити «{ $session }»?
detach = Від’єднати
protected-sessions-cannot-close = Захищені сеанси не можна закрити. Спочатку зніміть захист із їхніх вкладок.
close-all-detached-heading = Закрити всі від'єднані?
detached-sessions-will-end =
    { $count ->
        [one] { $count } від'єднаний сеанс буде завершено.
        [few] { $count } від'єднані сеанси буде завершено.
        [many] { $count } від'єднаних сеансів буде завершено.
       *[other] { $count } від'єднаних сеансів буде завершено.
    }
close-all = Закрити всі
close-selected-sessions-heading = Закрити вибрані сеанси?
selected-sessions-will-end =
    { $count ->
        [one] { $count } вибраний сеанс буде завершено.
        [few] { $count } вибрані сеанси буде завершено.
        [many] { $count } вибраних сеансів буде завершено.
       *[other] { $count } вибраних сеансів буде завершено.
    }
close-selected = Закрити вибрані
tab-protected-cannot-close = Ця вкладка захищена. Зніміть захист перед закриттям.
tab-panes-will-close =
    { $count ->
        [one] { $count } панель у цій вкладці буде закрито.
        [few] { $count } панелі у цій вкладці буде закрито.
        [many] { $count } панелей у цій вкладці буде закрито.
       *[other] { $count } панелей у цій вкладці буде закрито.
    }
close-tab-heading = Закрити вкладку?
close-tab = Закрити вкладку
close-pane = Закрити панель
close-pane-heading = Закрити панель?
program-running-session-ends = «{ $program }» ще працює, а сеанс «{ $session }» завершиться з останньою вкладкою.
unnamed-program-running-session-ends = Програма ще працює, а сеанс «{ $session }» завершиться з останньою вкладкою.
session-ends-with-last-tab = Сеанс «{ $session }» завершиться з останньою вкладкою.
close-session-heading = Закрити сеанс?
close-window-heading = Закрити вікно?
protected-tabs-open-heading =
    { $count ->
        [one] Відкрито захищену вкладку
        [few] Відкрито захищені вкладки
        [many] Відкрито захищені вкладки
       *[other] Відкрито захищені вкладки
    }
protected-tabs-prevent-window-close =
    { $count ->
        [one] { $count } захищена вкладка не дає закрити це вікно. Від’єднайте вікно, щоб зберегти її роботу, або спочатку зніміть захист із вкладки.
        [few] { $count } захищені вкладки не дають закрити це вікно. Від’єднайте вікно, щоб зберегти їхню роботу, або спочатку зніміть захист із вкладок.
        [many] { $count } захищених вкладок не дають закрити це вікно. Від’єднайте вікно, щоб зберегти їхню роботу, або спочатку зніміть захист із вкладок.
       *[other] { $count } захищених вкладок не дають закрити це вікно. Від’єднайте вікно, щоб зберегти їхню роботу, або спочатку зніміть захист із вкладок.
    }
paste-several-lines-heading = Вставити кілька рядків?
paste-several-lines-body = Ця програма не позначає вставлений текст, тому кожен рядок виконається, наче його набрали й натиснули Enter.
paste = Вставити
close-session-running-summary = У «{ $session }» ({ $summary }) працюють { $programs }. Закриття перерве їхню роботу.
close-session-running = У «{ $session }» працюють { $programs }. Закриття перерве їхню роботу.
close-session-idle-summary = У «{ $session }» ({ $summary }) немає запущених програм; сеанс буде закрито.
close-session-idle = У «{ $session }» немає запущених програм; сеанс буде закрито.
close-session-programs-summary = Роботу програм у «{ $session }» ({ $summary }) буде перервано.
close-session-programs = Роботу програм у вкладках «{ $session }» буде перервано.
programs-in-sessions-will-stop =
    { $count ->
        [one] Роботу { $count } програми в них буде перервано.
        [few] Роботу { $count } програм в них буде перервано.
        [many] Роботу { $count } програм в них буде перервано.
       *[other] Роботу { $count } програм в них буде перервано.
    }
protected-sessions-stay-open =
    { $count ->
        [one] { $count } захищений сеанс залишиться відкритим.
        [few] { $count } захищені сеанси залишаться відкритими.
        [many] { $count } захищених сеансів залишаться відкритими.
       *[other] { $count } захищених сеансів залишаться відкритими.
    }
sessions-end-with-window =
    { $count ->
        [one] { $count } сеанс завершиться разом із цим вікном.
        [few] { $count } сеанси завершаться разом із цим вікном.
        [many] { $count } сеансів завершаться разом із цим вікном.
       *[other] { $count } сеансів завершаться разом із цим вікном.
    }
session-ends-with-window = Сеанс «{ $session }» завершиться разом із цим вікном.
window-tabs-will-close =
    { $count ->
        [one] { $count } вкладку в цьому вікні буде закрито.
        [few] { $count } вкладки в цьому вікні буде закрито.
        [many] { $count } вкладок у цьому вікні буде закрито.
       *[other] { $count } вкладок у цьому вікні буде закрито.
    }
window-panes-will-close =
    { $count ->
        [one] { $count } панель у цьому вікні буде закрито.
        [few] { $count } панелі у цьому вікні буде закрито.
        [many] { $count } панелей у цьому вікні буде закрито.
       *[other] { $count } панелей у цьому вікні буде закрито.
    }
programs-in-session-will-stop =
    { $count ->
        [one] { $count } програму, що працює в ньому, буде зупинено.
        [few] { $count } програми, що працюють у ньому, буде зупинено.
        [many] { $count } програм, що працюють у ньому, буде зупинено.
       *[other] { $count } програм, що працюють у ньому, буде зупинено.
    }
programs-in-window-will-stop =
    { $count ->
        [one] У цьому вікні ще працює { $count } програма, її роботу буде перервано.
        [few] У цьому вікні ще працюють { $count } програми, їхню роботу буде перервано.
        [many] У цьому вікні ще працюють { $count } програм, їхню роботу буде перервано.
       *[other] У цьому вікні ще працюють { $count } програм, їхню роботу буде перервано.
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
        [few] { $count } панелі
        [many] { $count } панелей
       *[other] { $count } панелей
    }
tab-pane-counts = { $tabs }, { $panes }
programs-and-more = { $programs } і ще { $more }
unnamed-program-running-in-tab = У цій вкладці ще працює програма, її роботу буде перервано.
unnamed-program-running-in-pane = У цій панелі ще працює програма, її роботу буде перервано.
program-running-in-tab = У цій вкладці ще працює «{ $program }», і її роботу буде перервано.
program-running-in-pane = У цій панелі ще працює «{ $program }», і її роботу буде перервано.
control-mode-hints = Стрілки фокус · Shift обмін · Ctrl розмір · V S розділити · X закрити · Z розгорнути · T вкладка · D від’єднати
moving-panes-needs-newer-server = Для переміщення панелей потрібен новіший термінальний сервер
unprotect-tab = Зняти захист із вкладки
protect-tab = Захистити вкладку
new-window = Нове вікно
file = Файл
edit = Редагування
view = Перегляд
window = Вікно
new-tab = Нова вкладка
new-session = Новий сеанс
new-profile-window = Нове вікно «{ $profile }»
detach-session = Від’єднати сеанс
detach-window = Від’єднати вікно
sessions = Сеанси
preferences = Параметри
full-screen = На весь екран
keyboard-shortcuts = Клавіатурні скорочення
about-caret = Про Термінал
quit = Вийти
copy = Копіювати
select-all = Виділити все
deselect = Зняти виділення
open-link = Відкрити посилання
copy-link-address = Копіювати адресу посилання
find = Знайти
show-title-bar = Показати заголовок вікна
main-menu = Головне меню
split-right = Розділити праворуч
split-down = Розділити донизу
move-to-session = Перемістити до сеансу
listing-sessions-needs-newer-server = Для списку сеансів потрібен новіший термінальний сервер
closed-idle-sessions =
    { $count ->
        [one] Закрито { $count } неактивний сеанс
        [few] Закрито { $count } неактивні сеанси
        [many] Закрито { $count } неактивних сеансів
       *[other] Закрито { $count } неактивних сеансів
    }
new-sessions-need-newer-server = Для нових сеансів потрібен новіший термінальний сервер
show-session-title = Показати { $session } · { $title }
detached-session-count =
    { $count ->
        [one] { $count } від'єднаний сеанс
        [few] { $count } від'єднані сеанси
        [many] { $count } від'єднаних сеансів
       *[other] { $count } від'єднаних сеансів
    }
show = Показати
settings-save-failed = Не вдалося зберегти параметри
config-file-create-failed = Не вдалося створити файл параметрів
settings-reset-done = Параметри скинуто до типових
font-features-invalid = Вкажіть теги OpenType, наприклад zero, ss01, calt=0
custom-command-unclosed-quote = Незакрита лапка в команді
reset-profile-settings-body = Параметри профілю «{ $profile }» повернуться до загальних значень.
reset-all-settings-body = Усі параметри повернуться до типових. Профілі та власні комбінації клавіш збережуться.
reset-settings-heading = Скинути параметри?
reset = Скинути
appearance = Вигляд
terminal = Термінал
editing-profile-settings = Зміна параметрів профілю «{ $profile }»
edit-global = Змінити загальні
editing-global-settings-with-profile = Зміна загальних параметрів (вікно використовує профіль «{ $profile }»)
edit-profile = Змінити профіль
color-scheme-dark = Темний
color-scheme-light = Світлий
color-scheme-system = Системна
style = Стиль
color-scheme = Колірна схема
light-palette = Світла палітра
light-palette-subtitle = Використовується, коли вікно у світлому стилі
dark-palette = Темна палітра
dark-palette-subtitle = Використовується, коли вікно у темному стилі
font-family = Шрифт
font-size = Розмір шрифту
ligatures = Лігатури
ligatures-subtitle = Поєднувати послідовності символів на кшталт -> та !=
font = Шрифт
cursor-beam = Риска
cursor-block = Блок
cursor-underline = Підкреслення
cursor = Курсор
cursor-shape = Форма курсора
cursor-shape-subtitle = Початкова форма до зміни програмою
scroll-bars-hover = Під час прокручування й наведення
scroll-bars-visible = Завжди видимі
scroll-bars-hidden = Приховані
scroll-bars = Смуги прокручування
scrolling = Прокручування
scrollback-lines = Рядків в історії
scrollback-lines-subtitle = Скільки рядків історії зберігати в кожному новому терміналі
smooth-scrolling = Плавне прокручування
smooth-scrolling-subtitle = Прокручувати історію попіксельно, а не цілими рядками
scroll-speed = Швидкість прокручування
scroll-speed-subtitle = Множник для колеса миші та сенсорної панелі
scroll-on-keystroke = Прокручування під час натискання клавіш
scroll-on-keystroke-subtitle = Переходити донизу під час введення
scroll-on-output = Прокручування під час виведення
scroll-on-output-subtitle = Переходити донизу під час нового виводу
scroll-pane-under-pointer = Прокручувати панель під вказівником
scroll-pane-under-pointer-subtitle = Прокручувати панель під курсором без зміни фокуса
custom-command-placeholder = Типова оболонка (нові вкладки та панелі)
custom-command = Власна команда
shell-and-programs = Оболонка та програми
shell-and-programs-description = Власна команда застосовується до нових вкладок і панелей.
audible-bell = Звуковий сигнал
audible-bell-subtitle = Відтворювати звук за сигналом від програми
program-notifications = Сповіщення програм
program-notifications-subtitle = Дозволити фоновим вкладкам надсилати системні сповіщення
program-clipboard-access = Доступ програм до буфера обміну
program-clipboard-access-subtitle = Дозволити програмам копіювати текст до буфера обміну
session-click-popup = Показати вкладки сеансу
session-click-switch = Перемкнутися на сеанс
session-list-click-add = Додати до цього вікна
session-list-click-replace = Замінити поточний сеанс
session-tab-click = Натискання на вкладку сеансу
sessions-list-click = Натискання у списку сеансів
detach-on-window-close = Від’єднувати під час закриття вікна
detach-on-window-close-subtitle = Залишати програми працювати у фоні під час закриття вікна
detached-sessions-notice = Сповіщення про від’єднані сеанси
detached-sessions-notice-subtitle = Показувати сповіщення у нових вікнах за наявності від’єднаних сеансів
middle-click-detach = Середня кнопка на вкладці від’єднує сеанс
session-colors = Кольори сеансів
session-colors-subtitle = Призначати кожному сеансу власний акцентний колір на вкладках і межах
panes = Панелі
pane-divider-width = Товщина роздільника панелей
pane-divider-width-subtitle = Товщина ліній між панелями у пікселях
active-pane-session-color = Підсвічувати активну панель кольором сеансу
active-pane-session-color-subtitle = Якщо вимкнено, використовується контрастне підсвічування замість кольору сеансу
rounded-control-ring = Заокруглена рамка режиму керування
rounded-control-ring-subtitle = Заокруглювати кути рамки виділення в режимі керування
configuration = Конфігурація
configuration-description = Зміни одразу застосовуються до всіх відкритих вікон Caret. Профілі, власні колірні схеми, пресети панелей і комбінації клавіш можна налаштувати у файлі конфігурації.
open-configuration-file = Відкрити файл конфігурації
reset-settings-to-defaults = Скинути параметри до типових
reset-settings-to-defaults-subtitle = Повернути всі параметри вище до початкових, зберігши профілі та комбінації клавіш
palette-caret = Caret
palette-preview = Попередній перегляд палітри
background-opacity = Непрозорість тла
opacity-percent = { $percent }%
system-default-font = Системний ({ $family })
system-default = Системний
following-system-font-size = Як у системі ({ $size } pt)
following-default-font-size = Типовий розмір у пунктах
custom-font-size = Власний розмір у пунктах
use-system-font-size = Системний розмір шрифту
use-system-font-size-subtitle = Скинути власний розмір шрифту
font-features-placeholder = zero, ss01, calt=0
opentype-features = Можливості OpenType
preview = Попередній перегляд
save-layout-as-preset = Зберегти розкладку як пресет
presets = Пресети
presets-need-newer-server = Для пресетів потрібен новіший сервер терміналу
preset-not-found = Немає пресета «{ $name }»
preset-unusable = Пресет «{ $name }» не можна використати: { $why }
save-preset-body = Кожна панель збереже свій каталог і запущену в ній програму.
save = Зберегти
preset-name-placeholder = dev
preset-name-invalid = Назва пресету не може починатися з крапки або містити скісну риску
preset-already-exists = Пресет «{ $name }» вже є
preset-name-invalid-toast = Назва пресета не може починатися з крапки або містити скісну риску
preset-saved = Пресет «{ $name }» збережено
preset-write-failed = Не вдалося записати пресет
color-blue = Синій
color-teal = Бірюзовий
color-green = Зелений
color-yellow = Жовтий
color-orange = Помаранчевий
color-red = Червоний
color-pink = Рожевий
color-purple = Фіолетовий
color-slate = Сіро-синій
protected = Захищено
close-session = Закрити сеанс
shortcuts-windows-and-tabs = Вікна та вкладки
close-window = Закрити вікно
next-tab = Наступна вкладка
previous-tab = Попередня вкладка
switch-to-tab-range = Перейти до вкладки з 1 по 9
toggle-title-bar = Показати або приховати заголовок вікна
focus-pane-left = Панель ліворуч
focus-pane-right = Панель праворуч
focus-pane-above = Панель вище
focus-pane-below = Панель нижче
move-and-resize-panes = Переміщувати панелі та змінювати їх розмір
session-tabs = Вкладки сеансу
next-session = Наступний сеанс
previous-session = Попередній сеанс
switch-to-session-range = Перейти до сеансу з 1 по 9
zoom-in = Збільшити
zoom-out = Зменшити
original-size = Звичайний розмір
scroll-page-up = Сторінка вгору
scroll-page-down = Сторінка донизу
previous-prompt = Попереднє запрошення
next-prompt = Наступне запрошення
shortcuts-general = Загальне
showing-sessions-needs-newer-server = Для показу сеансів разом потрібен новіший термінальний сервер
protecting-tabs-needs-newer-server = Для захисту вкладок потрібен новіший термінальний сервер
splitting-needs-newer-server = Для розділення потрібен новіший термінальний сервер
tab-split-limit = Цю вкладку більше не можна розділити
sessions-detached-tooltip =
    { $count ->
        [one] Сеанси ({ $count } від’єднаний)
        [few] Сеанси ({ $count } від’єднані)
        [many] Сеанси ({ $count } від’єднаних)
       *[other] Сеанси ({ $count } від’єднаних)
    }
find-previous = Знайти попереднє
find-next = Знайти наступне
close-find = Закрити пошук
find-no-matches = Збігів немає
color = Колір
filter-sessions = Фільтрувати сеанси
sessions-in-this-window = У цьому вікні
sessions-in-other-windows = В інших вікнах
sessions-detached = Від'єднані
no-matching-sessions = Відповідних сеансів не знайдено
no-matching-sessions-description = Спробуйте іншу назву сеансу, заголовок вкладки або запущену програму.
clear-filter = Скинути фільтр
no-active-sessions = Немає активних сеансів
no-active-sessions-description = Створіть новий сеанс, щоб програми працювали у фоні.
detached-session-actions = Дії з від’єднаними сеансами
open-all-detached = Відкрити всі від'єднані
close-all-detached = Закрити всі від’єднані
close-idle-sessions-button =
    { $count ->
        [one] Закрити { $count } неактивний
        [few] Закрити { $count } неактивні
        [many] Закрити { $count } неактивних
       *[other] Закрити { $count } неактивних
    }
select-sessions = Вибір сеансів
sessions-selected-count =
    { $count ->
        [one] Вибрано { $count }
        [few] Вибрано { $count }
        [many] Вибрано { $count }
       *[other] Вибрано { $count }
    }
deselect-all = Зняти вибір
done = Готово
close-selected-count = Закрити вибрані ({ $count })
select = Вибрати
session-active = Активний
running-programs-badge =
    { $count ->
        [one] { $count } працює
        [few] { $count } працюють
        [many] { $count } працюють
       *[other] { $count } працюють
    }
session-idle = Вільний
rename-session-tooltip = Перейменувати { $session }
detach-session-tooltip = Від’єднати { $session }
protected-tab-prevents-closing = Захищена вкладка не дає закрити
close-session-tooltip = Закрити { $session }
more-actions-for-session = Інші дії для { $session }
open-in-new-window = Відкрити у новому вікні
bar-control-badge = КЕРУВАННЯ
bar-key-arrows = стрілки
bar-hint-focus = фокус
bar-key-shift = shift
bar-hint-swap = обмін
bar-key-ctrl = ctrl
bar-hint-resize = розмір
bar-hint-tab = вкладка
bar-hint-split = розділити
bar-hint-close = закрити
bar-hint-protect = захистити
bar-hint-zoom = розгорнути
bar-hint-to-tab = у вкладку
bar-hint-detach = від’єднати
bar-hint-leave = вихід
bar-zoomed-badge = розгорнуто
bar-hint-control = керування
