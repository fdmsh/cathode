'use strict';
(() => {
const BASE = document.documentElement.dataset.base || '/';
const $ = (s, r = document) => r.querySelector(s);

// ---------------------------------------------------------------- i18n
let LANG = localStorage.getItem('cathode.lang') || 'en';
const D = {
ru: {
  dashboard:'Обзор', users:'Пользователи', inbounds:'Подключения', settings:'Настройки', logs:'Журнал', logout:'Выйти',
  login:'Логин', password:'Пароль', sign_in:'Войти', login_hint:'Данные для входа выводятся при установке. Забыли пароль? На сервере: cathode reset-admin',
  theme:'Тема', lang:'English',
  save:'Сохранить', cancel:'Отмена', close:'Закрыть', del:'Удалить', edit:'Изменить', add:'Добавить', create:'Создать', copy:'Копировать', copied:'Скопировано',
  confirm:'Подтвердите действие', yes:'Да', saved:'Сохранено', loading:'Загрузка…', error:'Ошибка',
  cpu:'Процессор', cores:'ядер', mem:'Память', disk:'Диск', net:'Сеть сервера', since_boot:'с момента загрузки',
  xray:'Xray', running:'работает', stopped:'остановлен', restart:'Перезапустить', restarted:'Xray перезапущен',
  uptime:'Аптайм', online:'онлайн', total:'всего', active:'активных', expired:'истёкших', limited:'лимит',
  traffic:'Трафик', today:'Сегодня', days30:'за 30 дней', all_time:'за всё время', proxied:'Сейчас через прокси',
  system:'Система', conns:'соединений', panel_mem:'Память панели', xray_mem:'Память xray',
  chart_title:'Трафик за 30 дней', upload:'Отдано', download:'Получено', table:'Таблица', date:'Дата',
  recommended:'Рекомендуется', quick_title:'Быстрый старт', quick_1:'Установите на телефон или компьютер приложение: Hiddify, v2rayNG, Happ, v2RayTun или Streisand.',
  quick_2:'Откройте «Пользователи», нажмите на пользователя и отсканируйте QR-код подписки в приложении.', quick_3:'Нажмите «Подключиться» в приложении. Готово!',
  all:'Все', st_active:'Активные', st_online:'Онлайн', st_expired:'Истёкшие', st_limited:'Лимит', st_disabled:'Отключённые',
  status_active:'активен', status_expired:'истёк', status_limited:'лимит', status_disabled:'отключён',
  search:'Поиск по имени, заметке, UUID', sort_new:'Сначала новые', sort_name:'По имени', sort_traffic:'По трафику', sort_expire:'По сроку', sort_seen:'По активности',
  add_user:'Добавить', name:'Имя', status:'Статус', expires:'Срок', actions:'',
  never:'бессрочно', days_left:'{0} дн.', after_first:'{0} дн. с 1-го подключения', no_users:'Пользователей пока нет',
  shown:'{0}–{1} из {2}', prev:'Назад', next:'Вперёд', selected:'Выбрано: {0}',
  enable:'Включить', disable:'Отключить', reset_traffic:'Сбросить трафик', extend30:'+30 дней', del_users:'Удалить выбранных ({0})?',
  new_user:'Новый пользователь', edit_user:'Пользователь «{0}»', limit_gb:'Лимит трафика, ГБ', limit_hint:'0 — без ограничений',
  expiry:'Срок действия', exp_never:'Бессрочно', exp_days:'На N дней', exp_date:'До даты', exp_first:'С 1-го подключения',
  days:'Дней', until:'Действует до', reset_period:'Автосброс трафика', rp_0:'Не сбрасывать', rp_1:'Ежедневно', rp_7:'Еженедельно', rp_30:'Ежемесячно (30 дней)',
  access:'Доступ к подключениям', note:'Заметка', enabled:'Включён', count:'Количество', count_hint:'Больше 1 — создать несколько с префиксом из поля «Имя»',
  name_hint:'Латиница/кириллица, цифры, _ - . @. Пусто — сгенерируется', user_created:'Пользователь создан', users_created:'Создано пользователей: {0}',
  sub:'Подписка', sub_hint:'Отсканируйте QR в приложении или отправьте ссылку пользователю. Подписка сама обновит все подключения.',
  open_page:'Открыть страницу', links:'Ссылки на подключения', ips:'IP онлайн', created:'Создан', last_seen:'Был в сети',
  revoke:'Перевыпустить ключи', revoke_q:'Старые ссылки и подписка перестанут работать. Продолжить?', revoked:'Ключи перевыпущены',
  del_user_q:'Удалить пользователя «{0}»?', reset_q:'Обнулить трафик пользователя?', done:'Готово', show_qr:'QR',
  add_inbound:'Добавить подключение', no_inbounds:'Подключений пока нет — добавьте первое, это займёт 10 секунд.',
  port:'Порт', users_n:'польз.', choose_type:'Выберите тип подключения',
  p_reality:'VLESS Reality', p_reality_d:'Рекомендуется. Маскируется под обычный сайт, максимальная скорость (Vision). Работает почти везде.',
  p_xhttp:'VLESS XHTTP Reality', p_xhttp_d:'Запасной вариант, если блокируют обычный Reality. Трафик выглядит как HTTP/2.',
  p_trojan:'Trojan Reality', p_trojan_d:'Для приложений без поддержки VLESS. Та же маскировка Reality.',
  p_ss:'Shadowsocks 2022', p_ss_d:'Простой и быстрый. Легче обнаруживается — для мест без жёсткой цензуры.',
  p_custom:'Своя конфигурация', p_custom_d:'Для опытных: любой протокол и транспорт через JSON (WS, gRPC, TLS…).',
  picking:'Подбираю сайт для маскировки с вашего сервера…', remark:'Название', remark_hint:'Так подключение будет называться в приложении',
  sni:'Сайт для маскировки (SNI)', sni_hint:'Нужен TLS 1.3 + HTTP/2. Кнопка «Подобрать» проверит варианты с сервера', pick:'Подобрать', scanning:'Проверяю…',
  random:'Случайный', attach_all:'Сразу выдать всем пользователям', advanced:'Дополнительно (JSON)', protocol:'Протокол', tag:'Тег', listen:'IP прослушивания',
  method:'Шифрование', applying:'Применяю, xray перезапускается…', inbound_saved:'Подключение сохранено', del_inbound_q:'Удалить подключение «{0}»? Пользователи потеряют доступ через него.',
  bad_json:'Ошибка в JSON ({0}): {1}', edit_inbound:'Подключение «{0}»',
  s_server:'Сервер', server_host:'Адрес сервера в ссылках', server_host_hint:'IP или домен, по которому клиенты подключаются', detect:'Определить',
  s_panel:'Панель', panel_port:'Порт панели', panel_path:'Секретный путь панели', panel_path_hint:'Защищает от сканеров: без пути панель не открывается',
  panel_listen:'IP прослушивания', panel_tls:'HTTPS', tls_self:'Самоподписанный (авто)', tls_custom:'Свой сертификат', tls_off:'Выключен (только за прокси!)',
  tls_cert:'Путь к сертификату (fullchain)', tls_key:'Путь к ключу',
  s_sub:'Подписки', sub_title:'Название подписки', sub_path:'Путь подписок', sub_base_url:'Внешний адрес подписок', sub_base_hint:'Например https://sub.example.com — если подписки отдаются через домен/прокси. Пусто — адрес панели',
  sub_update:'Интервал обновления, ч', support_url:'Ссылка на поддержку',
  s_xray:'Xray', stats_interval:'Опрос статистики, с', block_private:'Блокировать доступ к локальным сетям сервера', block_torrent:'Блокировать торренты',
  loglevel:'Уровень логов xray', custom_outbounds:'Свои outbounds (JSON-массив)', custom_rules:'Свои правила маршрутизации (JSON-массив)',
  custom_hint:'Для опытных: WARP, цепочки, блокировка сайтов. Правила добавляются перед стандартными.',
  s_admin:'Администратор', new_login:'Новый логин (необязательно)', old_pass:'Текущий пароль', new_pass:'Новый пароль (от 8 символов)', change_pass:'Сменить',
  pass_changed:'Пароль изменён, войдите заново', s_backup:'Резервная копия', backup_d:'Файл базы данных со всеми пользователями, подключениями и настройками.', download_backup:'Скачать копию',
  info:'Информация', data_dir:'Папка данных', xray_path:'Бинарник xray', version:'Версия',
  web_moved:'Панель переезжает на новый адрес…', show_config:'Конфиг xray', autoupdate:'Автообновление', session_expired:'Сессия истекла',
  xray_not_found:'xray не найден на сервере. Установите его (install.sh делает это автоматически) и перезапустите панель.',
  speed:'Скорость', ago_now:'сейчас', ago_m:'{0} мин назад', ago_h:'{0} ч назад', ago_d:'{0} дн. назад',
  extra_hint:'publicKey, fp, flow, spx, sni, host, port, security — параметры клиентских ссылок',
  routing:'Маршрутизация', bundles:'Готовые наборы', bundles_d:'Один клик: создаст недостающие подключения и настроит правила. Существующих пользователей и подключения не трогает.',
  b_foreign:'Зарубежный сервер', b_foreign_d:'Reality + XHTTP, блок рекламы и торрентов, DNS через HTTPS. Подходит для большинства.',
  b_bridge:'Мост РФ → выход за рубежом', b_bridge_d:'Сервер в России: российские сайты напрямую, остальное через зарубежный сервер. Клиентам не нужно ничего переключать.',
  b_services:'Сервисы через выход', b_services_d:'Только выбранные сервисы (ИИ, YouTube…) идут через выходной сервер, остальное напрямую.',
  b_simple:'Просто и быстро', b_simple_d:'Shadowsocks 2022 без лишних правил: минимум задержки и нагрузки.',
  apply:'Применить', applied:'Набор применён', new_inbounds:'Создано подключений: {0}',
  exit_paste:'Выходной сервер', exit_paste_hint:'Ссылка vless:// trojan:// ss:// vmess:// (можно несколько, по одной на строку) или URL подписки',
  exit_have:'Уже есть выходных серверов: {0}. Оставьте поле пустым, чтобы использовать их.',
  rules:'Правила', r_ads:'Блокировать рекламу и трекеры', r_quic:'Блокировать QUIC (UDP 443) — помогает, если YouTube тормозит',
  r_ru:'Российские сайты', r_off:'Без правил', r_direct:'Напрямую', r_block:'Блокировать',
  r_exit:'Через выходной сервер', r_exit_off:'Ничего', r_exit_all:'Весь трафик', r_exit_except_ru:'Всё, кроме РФ', r_exit_services:'Выбранные сервисы',
  r_services:'Сервисы', r_dns:'DNS', r_dns_off:'Системный', r_dns_doh:'DNS через HTTPS',
  r_no_exit:'Выходных серверов нет — правила «через выходной сервер» не действуют. Добавьте ссылку или подписку ниже.',
  exits:'Выходные серверы', exits_d:'Куда сервер отправляет трафик по правилам выше. Если серверов несколько, автоматически выбирается самый быстрый.',
  exit_rejected:'Xray не принял эти серверы, они пропущены:', exit_links:'Свои ссылки', exit_links_hint:'По одной на строку', no_exits:'Пока нет', source:'Источник', manual:'вручную',
  ext_subs:'Сторонние подписки', ext_add:'Подключить подписку', ext_none:'Сторонних подписок нет',
  ext_d:'Подписки других провайдеров: их серверы можно использовать как выход этого сервера и/или раздавать своим пользователям.',
  ext_url:'URL подписки', ext_every:'Обновлять каждые, ч', ext_as_exit:'Использовать как выход сервера', ext_in_subs:'Добавлять в подписки моих пользователей',
  ext_in_subs_warn:'Эти серверы получат только активные пользователи. Учесть их трафик или отключить их панель не может.',
  ext_servers:'Серверов: {0}', ext_updated:'обновлено {0}', ext_refresh:'Обновить', ext_del_q:'Удалить подписку «{0}»?', ext_added:'Подписка подключена, серверов: {0}',
  ext_edit:'Подписка «{0}»', enabled_l:'Включена',
  nodes:'Ноды', node_add:'Добавить ноду', node_none:'Нод пока нет',
  node_d:'Нода — ещё один сервер с xray под управлением этой панели. Пользователи общие, трафик и онлайн считаются здесь.',
  node_step1:'1. Скопируйте архив Cathode на новый сервер и выполните там:', node_step2:'2. Вставьте ключ, который он выведет:',
  node_key:'Ключ подключения', node_key_ph:'cathode-node:…', node_host:'Адрес для ссылок клиентов', node_host_hint:'IP или домен ноды. Пусто — адрес из ключа',
  node_rekey:'Новый ключ (только если ноду переустановили)', node_connect:'Подключить', node_added:'Нода подключена',
  node_online:'на связи', node_offline:'нет связи', node_disabled:'отключена', node_sync:'Синхронизировать', node_synced:'Конфиг отправлен',
  node_del_q:'Удалить ноду «{0}»? Xray на ней продолжит работать с последним конфигом, пока вы её не удалите с сервера.',
  node_edit:'Нода «{0}»', last_seen:'На связи', api_addr:'API', server:'Сервер', this_server:'Этот сервер', node_inbounds:'Подключений',
  node_fw:'Порты подключений на ноде должны быть открыты в её файрволе.',
  s_tg:'Telegram-бот', tg_d:'Управление панелью и уведомления в Telegram. Бот отвечает только администраторам из списка.',
  tg_token:'Токен бота', tg_token_hint:'Создайте бота у @BotFather и вставьте токен', tg_token_set:'•••••••• задан — оставьте пустым, чтобы не менять',
  tg_admins:'ID администраторов', tg_admins_hint:'Числовые ID через запятую. Не знаете свой? Напишите боту — он ответит вашим ID.',
  tg_lang:'Язык бота', tg_notify:'Уведомления', tg_n_down:'Xray или нода перестали работать', tg_n_users:'Пользователь исчерпал лимит или срок',
  tg_n_logins:'Неудачные входы в панель', tg_n_report:'Ежедневный отчёт в', tg_utc:'ч (UTC)',
  tg_via_exit:'Связь с Telegram через выходной сервер', tg_via_exit_hint:'Для серверов, где Telegram заблокирован (нужен выходной сервер на странице «Маршрутизация»).',
  tg_api:'Адрес Bot API', tg_adv:'Дополнительно', tg_test:'Сохранить и отправить тест', tg_test_ok:'Бот @{0} отправил тестовое сообщение', tg_remove:'Удалить токен', tg_removed:'Токен удалён',
},
en: {
  dashboard:'Overview', users:'Users', inbounds:'Inbounds', settings:'Settings', logs:'Logs', logout:'Log out',
  login:'Username', password:'Password', sign_in:'Sign in', login_hint:'Credentials are printed during install. Forgot? On the server run: cathode reset-admin',
  theme:'Theme', lang:'Русский',
  save:'Save', cancel:'Cancel', close:'Close', del:'Delete', edit:'Edit', add:'Add', create:'Create', copy:'Copy', copied:'Copied',
  confirm:'Please confirm', yes:'Yes', saved:'Saved', loading:'Loading…', error:'Error',
  cpu:'CPU', cores:'cores', mem:'Memory', disk:'Disk', net:'Server network', since_boot:'since boot',
  xray:'Xray', running:'running', stopped:'stopped', restart:'Restart', restarted:'Xray restarted',
  uptime:'Uptime', online:'online', total:'total', active:'active', expired:'expired', limited:'limited',
  traffic:'Traffic', today:'Today', days30:'last 30 days', all_time:'all time', proxied:'Proxy speed now',
  system:'System', conns:'connections', panel_mem:'Panel memory', xray_mem:'Xray memory',
  chart_title:'Traffic, last 30 days', upload:'Upload', download:'Download', table:'Table', date:'Date',
  recommended:'Recommended', quick_title:'Quick start', quick_1:'Install an app: Hiddify, v2rayNG, Happ, v2RayTun or Streisand.',
  quick_2:'Open “Users”, click a user and scan the subscription QR code in the app.', quick_3:'Tap “Connect” in the app. Done!',
  all:'All', st_active:'Active', st_online:'Online', st_expired:'Expired', st_limited:'Limited', st_disabled:'Disabled',
  status_active:'active', status_expired:'expired', status_limited:'limited', status_disabled:'disabled',
  search:'Search name, note, UUID', sort_new:'Newest first', sort_name:'By name', sort_traffic:'By traffic', sort_expire:'By expiry', sort_seen:'By activity',
  add_user:'Add', name:'Name', status:'Status', expires:'Expires', actions:'',
  never:'never', days_left:'{0} d', after_first:'{0} d after first use', no_users:'No users yet',
  shown:'{0}–{1} of {2}', prev:'Prev', next:'Next', selected:'Selected: {0}',
  enable:'Enable', disable:'Disable', reset_traffic:'Reset traffic', extend30:'+30 days', del_users:'Delete selected ({0})?',
  new_user:'New user', edit_user:'User “{0}”', limit_gb:'Data limit, GB', limit_hint:'0 — unlimited',
  expiry:'Expiry', exp_never:'Never', exp_days:'For N days', exp_date:'Until date', exp_first:'From first use',
  days:'Days', until:'Valid until', reset_period:'Traffic auto-reset', rp_0:'Never', rp_1:'Daily', rp_7:'Weekly', rp_30:'Monthly (30 days)',
  access:'Inbound access', note:'Note', enabled:'Enabled', count:'Count', count_hint:'More than 1 — create many, using “Name” as prefix',
  name_hint:'Letters, digits, _ - . @. Empty — auto-generated', user_created:'User created', users_created:'Users created: {0}',
  sub:'Subscription', sub_hint:'Scan the QR in an app or send the link. The subscription keeps all connections up to date.',
  open_page:'Open page', links:'Connection links', ips:'Online IPs', created:'Created', last_seen:'Last seen',
  revoke:'Regenerate keys', revoke_q:'Old links and subscription will stop working. Continue?', revoked:'Keys regenerated',
  del_user_q:'Delete user “{0}”?', reset_q:'Reset this user’s traffic?', done:'Done', show_qr:'QR',
  add_inbound:'Add inbound', no_inbounds:'No inbounds yet — add one, it takes 10 seconds.',
  port:'Port', users_n:'users', choose_type:'Choose connection type',
  p_reality:'VLESS Reality', p_reality_d:'Recommended. Looks like a regular website, top speed (Vision). Works almost everywhere.',
  p_xhttp:'VLESS XHTTP Reality', p_xhttp_d:'Fallback if plain Reality gets blocked. Traffic looks like HTTP/2.',
  p_trojan:'Trojan Reality', p_trojan_d:'For apps without VLESS support. Same Reality camouflage.',
  p_ss:'Shadowsocks 2022', p_ss_d:'Simple and fast. Easier to detect — for places without heavy censorship.',
  p_custom:'Custom config', p_custom_d:'For experts: any protocol/transport via JSON (WS, gRPC, TLS…).',
  picking:'Picking a camouflage site from your server…', remark:'Name', remark_hint:'How the connection is named in client apps',
  sni:'Camouflage site (SNI)', sni_hint:'Needs TLS 1.3 + HTTP/2. “Pick” tests candidates from the server', pick:'Pick', scanning:'Testing…',
  random:'Random', attach_all:'Give access to all users', advanced:'Advanced (JSON)', protocol:'Protocol', tag:'Tag', listen:'Listen IP',
  method:'Cipher', applying:'Applying, xray restarts…', inbound_saved:'Inbound saved', del_inbound_q:'Delete inbound “{0}”? Users lose access through it.',
  bad_json:'JSON error ({0}): {1}', edit_inbound:'Inbound “{0}”',
  s_server:'Server', server_host:'Server address in links', server_host_hint:'IP or domain clients connect to', detect:'Detect',
  s_panel:'Panel', panel_port:'Panel port', panel_path:'Secret panel path', panel_path_hint:'Hides the panel from scanners',
  panel_listen:'Listen IP', panel_tls:'HTTPS', tls_self:'Self-signed (auto)', tls_custom:'Own certificate', tls_off:'Off (behind a proxy only!)',
  tls_cert:'Certificate path (fullchain)', tls_key:'Key path',
  s_sub:'Subscriptions', sub_title:'Subscription title', sub_path:'Subscription path', sub_base_url:'Public subscription URL', sub_base_hint:'E.g. https://sub.example.com when served via a domain/proxy. Empty — panel address',
  sub_update:'Update interval, h', support_url:'Support link',
  s_xray:'Xray', stats_interval:'Stats polling, s', block_private:'Block access to server local networks', block_torrent:'Block torrents',
  loglevel:'Xray log level', custom_outbounds:'Custom outbounds (JSON array)', custom_rules:'Custom routing rules (JSON array)',
  custom_hint:'For experts: WARP, chains, site blocking. Rules go before the defaults.',
  s_admin:'Administrator', new_login:'New username (optional)', old_pass:'Current password', new_pass:'New password (8+ chars)', change_pass:'Change',
  pass_changed:'Password changed, please sign in again', s_backup:'Backup', backup_d:'Database file with all users, inbounds and settings.', download_backup:'Download backup',
  info:'Info', data_dir:'Data directory', xray_path:'Xray binary', version:'Version',
  web_moved:'Panel is moving to a new address…', show_config:'Xray config', autoupdate:'Auto refresh', session_expired:'Session expired',
  xray_not_found:'xray not found on the server. Install it (install.sh does it automatically) and restart the panel.',
  speed:'Speed', ago_now:'now', ago_m:'{0} min ago', ago_h:'{0} h ago', ago_d:'{0} d ago',
  extra_hint:'publicKey, fp, flow, spx, sni, host, port, security — client link parameters',
  routing:'Routing', bundles:'Ready-made setups', bundles_d:'One click: creates the missing inbounds and sets up the rules. Existing users and inbounds are kept.',
  b_foreign:'Foreign server', b_foreign_d:'Reality + XHTTP, ads and torrents blocked, DNS over HTTPS. Right for most people.',
  b_bridge:'RU bridge → foreign exit', b_bridge_d:'Server in Russia: Russian sites go direct, everything else through a foreign server. Clients don\'t have to switch anything.',
  b_services:'Services via exit', b_services_d:'Only the chosen services (AI, YouTube…) go through the exit server, the rest goes direct.',
  b_simple:'Simple & fast', b_simple_d:'Shadowsocks 2022 with no extra rules: the lowest latency and load.',
  apply:'Apply', applied:'Setup applied', new_inbounds:'Inbounds created: {0}',
  exit_paste:'Exit server', exit_paste_hint:'A vless:// trojan:// ss:// vmess:// link (several are fine, one per line) or a subscription URL',
  exit_have:'You already have {0} exit server(s). Leave this empty to use them.',
  rules:'Rules', r_ads:'Block ads and trackers', r_quic:'Block QUIC (UDP 443) — helps when YouTube stutters',
  r_ru:'Russian sites', r_off:'No rule', r_direct:'Direct', r_block:'Block',
  r_exit:'Through the exit server', r_exit_off:'Nothing', r_exit_all:'All traffic', r_exit_except_ru:'All except Russia', r_exit_services:'Chosen services',
  r_services:'Services', r_dns:'DNS', r_dns_off:'System', r_dns_doh:'DNS over HTTPS',
  r_no_exit:'There are no exit servers, so the "through the exit server" rules do nothing. Add a link or a subscription below.',
  exits:'Exit servers', exits_d:'Where the server sends traffic matched by the rules above. With several servers, the fastest one is picked automatically.',
  exit_rejected:'Xray refused these servers, so they are left out:', exit_links:'Your links', exit_links_hint:'One per line', no_exits:'None yet', source:'Source', manual:'manual',
  ext_subs:'Third-party subscriptions', ext_add:'Add a subscription', ext_none:'No third-party subscriptions',
  ext_d:'Subscriptions from other providers: their servers can be this server\'s exit and/or be handed out to your users.',
  ext_url:'Subscription URL', ext_every:'Refresh every, h', ext_as_exit:'Use as this server\'s exit', ext_in_subs:'Add to my users\' subscriptions',
  ext_in_subs_warn:'Only active users get these servers. The panel can\'t meter their traffic or cut them off.',
  ext_servers:'Servers: {0}', ext_updated:'updated {0}', ext_refresh:'Refresh', ext_del_q:'Delete the subscription "{0}"?', ext_added:'Subscription added, servers: {0}',
  ext_edit:'Subscription "{0}"', enabled_l:'Enabled',
  nodes:'Nodes', node_add:'Add node', node_none:'No nodes yet',
  node_d:'A node is another server running xray under this panel. Users are shared; traffic and online status are counted here.',
  node_step1:'1. Copy the Cathode archive to the new server and run there:', node_step2:'2. Paste the key it prints:',
  node_key:'Connection key', node_key_ph:'cathode-node:…', node_host:'Address for client links', node_host_hint:'The node\'s IP or domain. Empty: the address from the key',
  node_rekey:'New key (only if the node was reinstalled)', node_connect:'Connect', node_added:'Node connected',
  node_online:'online', node_offline:'offline', node_disabled:'disabled', node_sync:'Sync', node_synced:'Config sent',
  node_del_q:'Delete the node "{0}"? Its xray keeps running with the last config until you remove Cathode from that server.',
  node_edit:'Node "{0}"', last_seen:'Last seen', api_addr:'API', server:'Server', this_server:'This server', node_inbounds:'Inbounds',
  node_fw:'Inbound ports on the node must be open in its firewall.',
  s_tg:'Telegram bot', tg_d:'Manage the panel and get notifications in Telegram. The bot answers only the admins listed here.',
  tg_token:'Bot token', tg_token_hint:'Create a bot with @BotFather and paste its token', tg_token_set:'•••••••• set — leave empty to keep it',
  tg_admins:'Admin IDs', tg_admins_hint:'Numeric IDs, comma-separated. Don\'t know yours? Message the bot: it replies with your ID.',
  tg_lang:'Bot language', tg_notify:'Notifications', tg_n_down:'xray or a node stops working', tg_n_users:'A user runs out of traffic or time',
  tg_n_logins:'Failed panel logins', tg_n_report:'Daily report at', tg_utc:'h (UTC)',
  tg_via_exit:'Reach Telegram through the exit server', tg_via_exit_hint:'For servers where Telegram is blocked (needs an exit server on the Routing page).',
  tg_api:'Bot API address', tg_adv:'Advanced', tg_test:'Save and send a test', tg_test_ok:'Bot @{0} sent a test message', tg_remove:'Remove token', tg_removed:'Token removed',
}};
const t = (k, ...a) => { let s = (D[LANG] && D[LANG][k]) ?? D.en[k] ?? k; a.forEach((v, i) => { s = s.replace('{' + i + '}', v); }); return s; };

// ---------------------------------------------------------------- DOM helpers
const PROPS = new Set(['value', 'checked', 'disabled', 'selected', 'textContent', 'innerHTML', 'open']);
function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  if (props) for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className = v;
    else if (k === 'html') el.innerHTML = v;
    else if (PROPS.has(k)) el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of kids.flat(Infinity)) if (c != null && c !== false) el.append(c instanceof Node ? c : String(c));
  return el;
}
// icons: thin line icons, 24×24
const I = {
  dash:'<path d="M3 13h8V3H3zM13 21h8V11h-8zM3 21h8v-6H3zM13 3v6h8V3z"/>',
  users:'<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
  inb:'<rect x="2" y="3" width="20" height="7" rx="2"/><rect x="2" y="14" width="20" height="7" rx="2"/><path d="M6 6.5h.01M6 17.5h.01"/>',
  set:'<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/>',
  log:'<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6M16 13H8M16 17H8M10 9H8"/>',
  qr:'<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><path d="M14 14h3v3h-3zM20 14v.01M14 20h.01M17 20h4v-3"/>',
  edit:'<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>',
  trash:'<path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6"/>',
  copy:'<rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
  plus:'<path d="M12 5v14M5 12h14"/>', x:'<path d="M18 6 6 18M6 6l12 12"/>',
  refresh:'<path d="M23 4v6h-6M1 20v-6h6"/><path d="M3.5 9a9 9 0 0 1 14.9-3.4L23 10M1 14l4.6 4.4A9 9 0 0 0 20.5 15"/>',
  out:'<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/>',
  moon:'<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>',
  globe:'<circle cx="12" cy="12" r="10"/><path d="M2 12h20M12 2a15 15 0 0 1 0 20 15 15 0 0 1 0-20"/>',
  arrow:'<path d="M7 17 17 7M17 7H9M17 7v8"/>',
  ext:'<path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6M15 3h6v6M10 14 21 3"/>',
  dice:'<path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5"/>',
  shield:'<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>', zap:'<path d="M13 2 3 14h9l-1 8 10-12h-9z"/>',
  key:'<path d="M21 2l-2 2m-7.6 7.6a5.5 5.5 0 1 1-7.8 7.8 5.5 5.5 0 0 1 7.8-7.8zm0 0L15.5 7.5m0 0 3 3L22 7l-3-3m-3.5 3.5L19 4"/>',
  node:'<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3M12 12V8"/>',
  route:'<circle cx="6" cy="19" r="3"/><path d="M9 19h8.5a3.5 3.5 0 0 0 0-7h-11a3.5 3.5 0 0 1 0-7H15"/><circle cx="18" cy="5" r="3"/>',
  layers:'<path d="m12 2 10 5-10 5L2 7z"/><path d="m2 17 10 5 10-5M2 12l10 5 10-5"/>', code:'<path d="m16 18 6-6-6-6M8 6l-6 6 6 6"/>',
  star:'<path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/>',
};
// logo: a "C" with a red cathode ray leaving through its opening
const LOGO_SVG = '<svg class="lg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M17.1 6.9A8 8 0 1 0 17.1 17.1"/><path class="r" d="M14.6 12H22.4"/><circle cx="11" cy="12" r="2.2" fill="currentColor" stroke="none"/></svg>';
const logo = () => h('div', { class: 'logo', role: 'img', 'aria-label': 'Cathode' },
  h('span', { class: 'wm', 'aria-hidden': 'true', html: `${LOGO_SVG}Cathode` }));
const icon = (n, cls) => h('span', { class: 'ic' + (cls ? ' ' + cls : ''), style: 'display:inline-flex', html: `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${I[n]}</svg>` });

// ---------------------------------------------------------------- format
const fmtB = (b) => {
  b = +b || 0;
  const u = LANG === 'ru' ? ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ', 'ПБ'] : ['B', 'KB', 'MB', 'GB', 'TB', 'PB']; let i = 0;
  if (!b) return '0 ' + u[0];
  while (Math.abs(b) >= 1024 && i < u.length - 1) { b /= 1024; i++; }
  return (i ? b.toFixed(b < 10 ? 2 : b < 100 ? 1 : 0) : b) + ' ' + u[i];
};
const fmtBits = (B) => {
  const b = (+B || 0) * 8, u = LANG === 'ru' ? ['бит/с', 'Кбит/с', 'Мбит/с', 'Гбит/с'] : ['bit/s', 'Kbit/s', 'Mbit/s', 'Gbit/s'];
  if (b < 1e3) return b.toFixed(0) + ' ' + u[0]; if (b < 1e6) return (b / 1e3).toFixed(1) + ' ' + u[1];
  if (b < 1e9) return (b / 1e6).toFixed(1) + ' ' + u[2]; return (b / 1e9).toFixed(2) + ' ' + u[3];
};
const locale = () => (LANG === 'ru' ? 'ru-RU' : 'en-GB');
const fmtDate = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric' });
const fmtDT = (ts) => new Date(ts * 1000).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
const fmtDur = (s) => { s = Math.max(0, s | 0); const d = Math.floor(s / 86400), hh = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60); const [D_, H_, M_] = LANG === 'ru' ? [' д', ' ч', ' мин'] : ['d', 'h', 'm']; return d ? `${d}${D_} ${hh}${H_}` : hh ? `${hh}${H_} ${m}${M_}` : `${m}${M_}`; };
const now = () => Math.floor(Date.now() / 1000);
const ago = (ts) => { if (!ts) return '—'; const d = now() - ts; if (d < 60) return t('ago_now'); if (d < 3600) return t('ago_m', Math.floor(d / 60)); if (d < 86400) return t('ago_h', Math.floor(d / 3600)); return t('ago_d', Math.floor(d / 86400)); };
const pct = (a, b) => (b > 0 ? Math.min(100, a * 100 / b) : 0);
const barCls = (p) => (p >= 90 ? 'bar bad' : p >= 75 ? 'bar warn' : 'bar');
const GB = 1024 ** 3;

// ---------------------------------------------------------------- API
async function api(path, opts = {}) {
  const o = { method: opts.method || (opts.body !== undefined ? 'POST' : 'GET'), headers: {}, credentials: 'same-origin' };
  if (opts.body !== undefined) { o.headers['Content-Type'] = 'application/json'; o.body = JSON.stringify(opts.body); }
  const r = await fetch(BASE + 'api/' + path, o);
  if (r.status === 401 && path !== 'login') { showLogin(); throw new Error(t('session_expired')); }
  const ct = r.headers.get('content-type') || '';
  const data = ct.includes('json') ? await r.json() : await r.text();
  if (!r.ok) throw new Error((data && data.error) || r.statusText);
  return data;
}

// ---------------------------------------------------------------- UI primitives
function toast(msg, err) {
  const el = h('div', { class: 'toast' + (err ? ' err' : '') }, msg);
  $('#toasts').append(el);
  setTimeout(() => el.remove(), err ? 7000 : 2600);
}
let modalCount = 0;
function modal({ title, body, foot, wide, onclose }) {
  const close = () => { ov.remove(); modalCount--; document.removeEventListener('keydown', esc); onclose && onclose(); };
  const esc = (e) => { if (e.key === 'Escape' && ov === [...document.querySelectorAll('.ov')].pop()) close(); };
  const box = h('div', { class: 'modal' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true' },
    h('div', { class: 'mh' }, h('h2', null, title), h('button', { class: 'btn ghost icon', onclick: () => close(), 'aria-label': t('close') }, icon('x'))),
    h('div', { class: 'mb' }, body),
    foot ? h('div', { class: 'mf' }, foot) : null);
  const ov = h('div', { class: 'ov', onmousedown: (e) => { if (e.target === ov) close(); } }, box);
  document.body.append(ov); modalCount++;
  document.addEventListener('keydown', esc);
  return { close, box };
}
function ask(text, okText, danger) {
  return new Promise((res) => {
    let done = false;
    const m = modal({
      title: t('confirm'), body: h('p', { style: 'margin:0' }, text),
      foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')),
        h('button', { class: 'btn ' + (danger ? 'danger' : 'pri'), onclick: () => { done = true; m.close(); res(true); } }, okText || t('yes'))],
      onclose: () => { if (!done) res(false); },
    });
  });
}
async function busy(btn, fn) {
  const old = btn ? [...btn.childNodes] : null;
  if (btn) { btn.disabled = true; btn.prepend(h('span', { class: 'spin' })); }
  try { return await fn(); } catch (e) { toast(e.message, true); } finally { if (btn) { btn.disabled = false; btn.replaceChildren(...old); } }
}
function copy(text) {
  const ok = () => toast(t('copied'));
  if (navigator.clipboard && window.isSecureContext) { navigator.clipboard.writeText(text).then(ok, () => fallback()); return; }
  fallback();
  function fallback() {
    const ta = h('textarea', { style: 'position:fixed;opacity:0' }); ta.value = text; document.body.append(ta); ta.select();
    try { document.execCommand('copy'); ok(); } catch (e) { toast(text); } ta.remove();
  }
}
const qrImg = (text) => h('img', { src: BASE + 'api/qr?text=' + encodeURIComponent(text), alt: 'QR', loading: 'lazy' });
const field = (label, input, hint, cls) => h('label', { class: 'f' + (cls ? ' ' + cls : '') }, h('span', null, label), input, hint ? h('small', null, hint) : null);
const sw = (checked, onchange) => h('label', { class: 'switch' }, h('input', { type: 'checkbox', checked, onchange }), h('i'));
function seg(options, value, onchange) {
  const el = h('div', { class: 'seg' });
  const draw = (v) => { el.replaceChildren(...options.map(([k, label]) => h('button', { type: 'button', class: k === v ? 'on' : '', onclick: () => { draw(k); onchange(k); } }, label))); };
  draw(value); return el;
}
const statusBadge = (s) => h('span', { class: 'badge ' + ({ active: 'ok', expired: 'bad', limited: 'warn', disabled: '' }[s] || '') }, t('status_' + s));

// ---------------------------------------------------------------- shell & routing
let ME = null, cleanup = null, MAIN = null;
const ROUTES = [['dashboard', 'dash'], ['users', 'users'], ['inbounds', 'inb'], ['nodes', 'node'], ['routing', 'route'], ['settings', 'set'], ['logs', 'log']];
function setTheme(tm) { if (tm === 'auto') { delete document.documentElement.dataset.theme; } else document.documentElement.dataset.theme = tm; localStorage.setItem('cathode.theme', tm); }
function shell() {
  const cur = localStorage.getItem('cathode.theme') || 'auto';
  const nextTheme = { auto: 'dark', dark: 'light', light: 'auto' };
  const themeBtn = h('button', { class: 'btn ghost sm', onclick: () => { const n = nextTheme[localStorage.getItem('cathode.theme') || 'auto']; setTheme(n); themeBtn.lastChild.textContent = ' ' + t('theme') + ': ' + n; } }, icon('moon'), ' ' + t('theme') + ': ' + cur);
  const nav = h('nav', { class: 'nav' }, ROUTES.map(([r, ic]) => h('a', { href: '#/' + r, 'data-r': r }, icon(ic), h('span', null, t(r)))));
  MAIN = h('main', { class: 'main' });
  app.replaceChildren(h('div', { class: 'layout' },
    h('aside', { class: 'side' },
      logo(),
      nav,
      h('div', { class: 'foot' },
        themeBtn,
        h('button', { class: 'btn ghost sm', onclick: () => { LANG = LANG === 'ru' ? 'en' : 'ru'; localStorage.setItem('cathode.lang', LANG); document.documentElement.lang = LANG; shell(); route(); } }, icon('globe'), ' ' + t('lang')),
        h('button', { class: 'btn ghost sm', onclick: async () => { await api('logout', { body: {} }).catch(() => {}); showLogin(); } }, icon('out'), ' ' + t('logout')),
        h('div', { class: 'tiny muted', style: 'padding:4px 10px' }, `Cathode ${ME.version} · xray ${ME.xray}`))),
    MAIN));
}
function route() {
  if (!MAIN) return;
  if (cleanup) { cleanup(); cleanup = null; }
  document.querySelectorAll('.ov').forEach((o) => o.remove()); modalCount = 0;
  const r = (location.hash.replace(/^#\/?/, '') || 'dashboard').split('?')[0];
  const views = { dashboard: viewDashboard, users: viewUsers, inbounds: viewInbounds, nodes: viewNodes, routing: viewRouting, settings: viewSettings, logs: viewLogs };
  const v = views[r] || viewDashboard;
  document.querySelectorAll('.nav a').forEach((a) => a.classList.toggle('on', a.dataset.r === (views[r] ? r : 'dashboard')));
  MAIN.replaceChildren();
  v(MAIN);
  window.scrollTo(0, 0);
}
window.addEventListener('hashchange', route);
const app = $('#app');

function showLogin() {
  if (cleanup) { cleanup(); cleanup = null; }
  MAIN = null;
  document.querySelectorAll('.ov').forEach((o) => o.remove()); modalCount = 0;
  const err = h('div', { class: 'small', style: 'color:var(--red);min-height:20px;margin-top:8px' });
  const u = h('input', { autocomplete: 'username', required: true, autofocus: true });
  const p = h('input', { type: 'password', autocomplete: 'current-password', required: true });
  const btn = h('button', { class: 'btn pri', style: 'width:100%;margin-top:6px', type: 'submit' }, t('sign_in'));
  const form = h('form', { class: 'stack', onsubmit: async (e) => {
    e.preventDefault(); err.textContent = '';
    await busy(btn, async () => {
      try { await api('login', { body: { username: u.value.trim(), password: p.value } }); start(); } catch (e2) { err.textContent = e2.message; }
    });
  } }, field(t('login'), u), field(t('password'), p), btn, err,
  h('p', { class: 'tiny muted', style: 'margin:6px 0 0' }, t('login_hint')));
  app.replaceChildren(h('div', { class: 'login' }, h('div', { class: 'card' }, logo(), form)));
  setTimeout(() => u.focus(), 50);
}
async function start() {
  try { ME = await api('me'); } catch (e) { if (!MAIN) showLogin(); return; }
  shell(); route();
}

// ---------------------------------------------------------------- dashboard
// "↓ 739.2 Kbit/s", "2 д 16 ч": big digits in the display face, units and arrows small in the text face
function dotVal(v) {
  if (typeof v !== 'string') return v;
  return v.split(/([\p{L}/↑↓]+)/u).filter(Boolean).map((p) => (/[\p{L}/↑↓]/u.test(p) ? h('span', { class: 'unit' }, p) : p));
}
function tile(label, val, sub, barPct, extra) {
  return h('div', { class: 'card tile' }, h('div', { class: 'lbl' }, label, extra || null), h('div', { class: 'val' }, dotVal(val)),
    sub ? h('div', { class: 'sub' }, sub) : null, barPct != null ? h('div', { class: barCls(barPct) }, h('i', { style: `width:${barPct.toFixed(1)}%` })) : null);
}
function niceTicks(max) {
  let unit = 1; while (max / unit >= 1024 && unit < 1024 ** 5) unit *= 1024;
  const v = max / unit, raw = v / 4, mag = 10 ** Math.floor(Math.log10(raw || 1));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) || mag * 10;
  const top = Math.max(step, Math.ceil(v / step) * step);
  const out = []; for (let x = 0; x <= top + 1e-9; x += step) out.push(x * unit);
  return out;
}
function roundTop(x, y, w, hgt, r) {
  r = Math.min(r, w / 2, hgt);
  return `M${x},${y + hgt}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + hgt}Z`;
}
function trafficChart(days, nowTs) {
  const today = Math.floor(nowTs / 86400), map = new Map(days.map((d) => [d.day, d]));
  const data = []; for (let i = 29; i >= 0; i--) { const d = today - i, x = map.get(d) || { up: 0, down: 0 }; data.push({ day: d, up: x.up, down: x.down }); }
  const W = 760, H = 230, pl = 64, pr = 6, pt = 10, pb = 26, iw = W - pl - pr, ih = H - pt - pb;
  const ticks = niceTicks(Math.max(1, ...data.map((d) => d.up + d.down))), top = ticks[ticks.length - 1];
  const bw = iw / data.length, barW = Math.max(4, Math.min(16, bw * 0.62)), base = pt + ih, GAP = 2;
  const y = (v) => (v / top) * ih;
  const dlabel = (d) => { const dt = new Date(d * 86400000); return dt.toLocaleDateString(locale(), { day: '2-digit', month: '2-digit' }); };
  let s = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${t('chart_title')}"><g class="grid">`;
  for (const tk of ticks) { const yy = base - y(tk); s += `<line x1="${pl}" x2="${W - pr}" y1="${yy}" y2="${yy}"/>`; }
  s += '</g><g class="axis">';
  for (const tk of ticks) s += `<text x="${pl - 10}" y="${base - y(tk) + 4}" text-anchor="end">${fmtB(tk)}</text>`;
  data.forEach((d, i) => { if (i % 5 === 4 || i === data.length - 1) s += `<text x="${pl + i * bw + bw / 2}" y="${H - 6}" text-anchor="middle">${dlabel(d.day)}</text>`; });
  s += '</g><g>';
  data.forEach((d, i) => {
    const x = pl + i * bw + (bw - barW) / 2;
    let hd = d.down > 0 ? Math.max(1.5, y(d.down)) : 0, hu = d.up > 0 ? Math.max(1.5, y(d.up)) : 0;
    if (hd && hu) { // 2px surface-colored gap between segments
      if (hu > GAP + 1.5) hu -= GAP; else hd = Math.max(1.5, hd - GAP);
      s += `<rect class="s1" x="${x}" y="${base - hd}" width="${barW}" height="${hd}"/>`;
      s += `<path class="s2" d="${roundTop(x, base - hd - GAP - hu, barW, hu, 4)}"/>`;
    } else if (hd) s += `<path class="s1" d="${roundTop(x, base - hd, barW, hd, 4)}"/>`;
    else if (hu) s += `<path class="s2" d="${roundTop(x, base - hu, barW, hu, 4)}"/>`;
  });
  s += '</g><g>';
  data.forEach((d, i) => { s += `<rect class="hit" data-i="${i}" x="${pl + i * bw}" y="${pt}" width="${bw}" height="${ih}"/>`; });
  s += '</g></svg>';
  const tip = h('div', { class: 'tip hidden' });
  const wrap = h('div', { class: 'chart', html: s });
  wrap.append(tip);
  const svg = wrap.querySelector('svg');
  svg.addEventListener('mousemove', (e) => {
    const i = e.target.dataset && e.target.dataset.i; if (i == null) { tip.classList.add('hidden'); return; }
    const d = data[+i], sc = svg.clientWidth / W;
    tip.innerHTML = `<b>${fmtDate(d.day * 86400)}</b><br><i style="background:var(--s1)"></i>${t('download')}: ${fmtB(d.down)}<br><i style="background:var(--s2)"></i>${t('upload')}: ${fmtB(d.up)}<br>${t('total')}: ${fmtB(d.up + d.down)}`;
    tip.style.left = Math.min(Math.max((pl + +i * bw + bw / 2) * sc, 70), svg.clientWidth - 70) + 'px';
    tip.style.top = (base - y(d.up + d.down)) * sc + 'px';
    tip.classList.remove('hidden');
  });
  svg.addEventListener('mouseleave', () => tip.classList.add('hidden'));
  const sum = data.reduce((a, d) => [a[0] + d.down, a[1] + d.up], [0, 0]);
  const legend = h('div', { class: 'legend' },
    h('span', null, h('i', { style: 'background:var(--s1)' }), t('download') + ' ', h('b', null, fmtB(sum[0]))),
    h('span', null, h('i', { style: 'background:var(--s2)' }), t('upload') + ' ', h('b', null, fmtB(sum[1]))));
  const rows = data.filter((d) => d.up + d.down > 0).reverse();
  const table = h('details', { class: 'adv', style: 'margin-top:10px' }, h('summary', null, t('table')),
    h('table', { class: 'tbl small' }, h('thead', null, h('tr', null, h('th', null, t('date')), h('th', { class: 'right' }, t('download')), h('th', { class: 'right' }, t('upload')), h('th', { class: 'right' }, t('total')))),
      h('tbody', null, rows.map((d) => h('tr', null, h('td', null, fmtDate(d.day * 86400)), h('td', { class: 'right' }, fmtB(d.down)), h('td', { class: 'right' }, fmtB(d.up)), h('td', { class: 'right' }, fmtB(d.up + d.down)))))));
  return h('div', null, legend, wrap, table);
}
function viewDashboard(main) {
  const tiles = h('div', { class: 'grid tiles' });
  const chartBox = h('div', { class: 'card' }, h('h2', null, t('chart_title')), h('div', { class: 'muted' }, t('loading')));
  const quick = h('div');
  main.append(h('div', { class: 'top' }, h('h1', null, t('dashboard'))), quick, tiles, h('div', { style: 'height:14px' }), chartBox);
  let timer, stop = false, chartKey = '';
  const restartBtn = () => {
    const b = h('button', { class: 'btn sm', onclick: () => busy(b, async () => { await api('xray/restart', { body: {} }); toast(t('restarted')); }) }, icon('refresh'), t('restart'));
    return b;
  };
  async function tick() {
    if (stop) return;
    try {
      const d = await api('status');
      const s = d.sys, x = d.xray, u = d.users, tr = d.traffic;
      const todayRec = tr.days.find((r) => r.day === Math.floor(d.panel.now / 86400)) || { up: 0, down: 0 };
      const m30 = tr.days.reduce((a, r) => a + r.up + r.down, 0);
      const xstat = x.running
        ? h('span', { class: 'badge ok' }, h('span', { class: 'dot on' }), t('running'))
        : h('span', { class: 'badge bad' }, t('stopped'));
      tiles.replaceChildren(
        tile(t('cpu'), s.cpu.toFixed(1) + '%', `${s.cores} ${t('cores')} · LA ${s.load.map((v) => v.toFixed(2)).join(' ')}`, s.cpu),
        tile(t('mem'), pct(s.mem_used, s.mem_total).toFixed(0) + '%', `${fmtB(s.mem_used)} / ${fmtB(s.mem_total)}`, pct(s.mem_used, s.mem_total)),
        tile(t('disk'), pct(s.disk_used, s.disk_total).toFixed(0) + '%', `${fmtB(s.disk_used)} / ${fmtB(s.disk_total)}`, pct(s.disk_used, s.disk_total)),
        tile(t('net'), '↓ ' + fmtBits(s.net_rx_speed), `↑ ${fmtBits(s.net_tx_speed)} · ${t('since_boot')}: ${fmtB(s.net_rx)} ↓ ${fmtB(s.net_tx)} ↑`),
        tile(t('xray') + (x.version ? ' ' + x.version : ''), xstat,
          x.running ? `${t('uptime')} ${fmtDur(d.panel.now - x.started_at)}${x.stats ? ' · ' + t('xray_mem') + ' ' + fmtB(x.stats.mem) : ''}` : (x.error || t('xray_not_found')), null, restartBtn()),
        tile(t('users'), h('span', null, u.online + ' ', h('span', { class: 'unit' }, t('online'))),
          `${t('total')} ${u.total} · ${t('active')} ${u.active} · ${t('expired')} ${u.expired} · ${t('limited')} ${u.limited}`),
        tile(t('traffic') + ' · ' + t('today'), fmtB(todayRec.up + todayRec.down), `${t('days30')}: ${fmtB(m30)} · ${t('all_time')}: ${fmtB(tr.up + tr.down)}`),
        tile(t('proxied'), '↓ ' + fmtBits(tr.speed_down), `↑ ${fmtBits(tr.speed_up)}`),
        tile(t('system'), fmtDur(s.uptime), `TCP ${s.tcp} · UDP ${s.udp} ${t('conns')} · ${t('panel_mem')} ${fmtB(s.panel_mem)}`));
      const key = JSON.stringify(tr.days) + LANG;
      if (key !== chartKey) { chartKey = key; chartBox.replaceChildren(h('h2', null, t('chart_title')), trafficChart(tr.days, d.panel.now)); }
      if (tr.up + tr.down === 0 && !quick.childNodes.length) {
        quick.append(h('div', { class: 'card', style: 'margin-bottom:14px' }, h('h2', null, t('quick_title')),
          h('ol', { style: 'margin:0;padding-left:20px', class: 'stack' }, h('li', null, t('quick_1')), h('li', null, t('quick_2')), h('li', null, t('quick_3'))),
          h('div', { style: 'margin-top:12px' }, h('a', { class: 'btn pri', href: '#/users' }, icon('users'), t('users')))));
      } else if (tr.up + tr.down > 0) quick.replaceChildren();
    } catch (e) { /* network hiccup — retry on the next tick */ }
    timer = setTimeout(tick, document.hidden ? 10000 : 3000);
  }
  tick();
  cleanup = () => { stop = true; clearTimeout(timer); };
}

// ---------------------------------------------------------------- users
let INB_CACHE = null, NODES = [];
async function loadNodes() { try { NODES = await api('nodes'); } catch (e) { NODES = []; } return NODES; }
const nodeName = (id) => (NODES.find((n) => n.id === id) || {}).name || ('#' + id);
async function inboundsCached(force) { if (!INB_CACHE || force) INB_CACHE = await api('inbounds'); return INB_CACHE; }

function viewUsers(main) {
  const st = { q: '', status: '', sort: '', offset: 0, limit: 50, sel: new Set(), items: [], total: 0 };
  const search = h('input', { type: 'search', placeholder: t('search'), oninput: () => { clearTimeout(st.deb); st.deb = setTimeout(() => { st.q = search.value; st.offset = 0; load(); }, 250); } });
  const statusSeg = seg([['', t('all')], ['active', t('st_active')], ['online', t('st_online')], ['expired', t('st_expired')], ['limited', t('st_limited')], ['disabled', t('st_disabled')]], '', (v) => { st.status = v; st.offset = 0; load(); });
  const sort = h('select', { style: 'width:auto', onchange: () => { st.sort = sort.value; load(); } },
    [['', 'sort_new'], ['name', 'sort_name'], ['traffic', 'sort_traffic'], ['expire', 'sort_expire'], ['seen', 'sort_seen']].map(([v, k]) => h('option', { value: v }, t(k))));
  const bulk = h('div', { class: 'bulkbar hidden' });
  const tbody = h('tbody');
  const pager = h('div', { class: 'pager' });
  const allBox = h('input', { type: 'checkbox', onchange: () => { st.items.forEach((u) => (allBox.checked ? st.sel.add(u.id) : st.sel.delete(u.id))); render(); } });
  main.append(
    h('div', { class: 'top' }, h('h1', null, t('users')), h('button', { class: 'btn pri', onclick: () => userForm(null, load) }, icon('plus'), t('add_user'))),
    h('div', { class: 'toolbar' }, search, statusSeg, sort),
    bulk,
    h('div', { class: 'card tcard' }, h('table', { class: 'tbl users' },
      h('thead', null, h('tr', null, h('th', { style: 'width:30px' }, allBox), h('th', null, t('name')), h('th', null, t('status')), h('th', null, t('traffic')), h('th', null, t('expires')), h('th'))),
      tbody), pager));

  async function load(silent) {
    try {
      const qs = new URLSearchParams({ q: st.q, status: st.status, sort: st.sort, offset: st.offset, limit: st.limit });
      const d = await api('users?' + qs);
      st.items = d.items; st.total = d.total;
      render();
    } catch (e) { if (!silent) toast(e.message, true); }
  }
  function expCell(u) {
    if (u.expire_at > 0) {
      const left = Math.ceil((u.expire_at - now()) / 86400);
      return h('div', null, fmtDate(u.expire_at), h('div', { class: 'tiny', style: left <= 3 ? 'color:var(--red)' : 'color:var(--tx2)' }, left > 0 ? t('days_left', left) : '—'));
    }
    if (u.hold_days > 0) return h('span', { class: 'small muted' }, t('after_first', u.hold_days));
    return h('span', { class: 'muted' }, '∞');
  }
  function render() {
    tbody.replaceChildren();
    if (!st.items.length) tbody.append(h('tr', null, h('td', { colspan: 6, class: 'empty' }, t('no_users'))));
    for (const u of st.items) {
      const used = u.up + u.down, p = pct(used, u.limit_bytes);
      tbody.append(h('tr', null,
        h('td', { class: 'c-check' }, h('input', { type: 'checkbox', checked: st.sel.has(u.id), onchange: (e) => { e.target.checked ? st.sel.add(u.id) : st.sel.delete(u.id); renderBulk(); } })),
        h('td', { class: 'c-name' }, h('div', { class: 'row', style: 'gap:8px' }, h('span', { class: 'dot' + (u.online ? ' on' : ''), title: u.online ? (u.ips || []).join(', ') : ago(u.last_seen) }),
          h('span', { class: 'name', onclick: () => userDetails(u.id, load) }, u.name)), u.note ? h('div', { class: 'tiny muted' }, u.note) : null),
        h('td', { class: 'c-status' }, statusBadge(u.status)),
        h('td', { class: 'c-traffic', style: 'min-width:150px' }, h('div', { class: 'small' }, fmtB(used), h('span', { class: 'muted' }, ' / ' + (u.limit_bytes ? fmtB(u.limit_bytes) : '∞'))),
          u.limit_bytes ? h('div', { class: barCls(p), style: 'margin-top:4px' }, h('i', { style: `width:${p}%` })) : null),
        h('td', { class: 'c-exp small' }, expCell(u)),
        h('td', { class: 'c-acts' }, h('div', { class: 'acts' },
          h('button', { class: 'btn ghost icon sm', title: t('sub'), onclick: () => userDetails(u.id, load) }, icon('qr')),
          h('button', { class: 'btn ghost icon sm', title: t('edit'), onclick: () => userForm(u.id, load) }, icon('edit')),
          h('button', { class: 'btn ghost icon sm', title: t('del'), onclick: async () => { if (await ask(t('del_user_q', u.name), t('del'), true)) { await busy(null, () => api('users/' + u.id, { method: 'DELETE' })); load(); } } }, icon('trash'))))));
    }
    allBox.checked = st.items.length > 0 && st.items.every((u) => st.sel.has(u.id));
    const from = st.total ? st.offset + 1 : 0, to = Math.min(st.offset + st.limit, st.total);
    pager.replaceChildren(h('span', { class: 'small muted' }, t('shown', from, to, st.total)),
      h('button', { class: 'btn sm', disabled: st.offset === 0, onclick: () => { st.offset = Math.max(0, st.offset - st.limit); load(); } }, t('prev')),
      h('button', { class: 'btn sm', disabled: to >= st.total, onclick: () => { st.offset += st.limit; load(); } }, t('next')));
    renderBulk();
  }
  function renderBulk() {
    if (!st.sel.size) { bulk.classList.add('hidden'); return; }
    bulk.classList.remove('hidden');
    const act = (action, label, danger) => {
      const b = h('button', { class: 'btn sm' + (danger ? ' danger' : ''), onclick: async () => {
        if (action === 'delete' && !(await ask(t('del_users', st.sel.size), t('del'), true))) return;
        await busy(b, async () => { const r = await api('users/bulk', { body: { ids: [...st.sel], action, days: 30 } }); toast(t('done') + ': ' + r.count); });
        if (action === 'delete') st.sel.clear();
        load();
      } }, label);
      return b;
    };
    bulk.replaceChildren(h('b', { class: 'small' }, t('selected', st.sel.size)), act('enable', t('enable')), act('disable', t('disable')), act('reset', t('reset_traffic')), act('extend', t('extend30')), act('delete', t('del'), true),
      h('button', { class: 'btn ghost sm', onclick: () => { st.sel.clear(); render(); } }, icon('x')));
  }
  load();
  const timer = setInterval(() => { if (!modalCount && !document.hidden) load(true); }, 10000);
  cleanup = () => clearInterval(timer);
}

async function userForm(id, after) {
  let u = null;
  try { u = id ? await api('users/' + id) : null; } catch (e) { return toast(e.message, true); }
  const inbs = await inboundsCached(true).catch(() => []);
  const isNew = !u;
  u = u || { name: '', enabled: true, limit_bytes: 0, expire_at: 0, hold_days: 0, reset_days: 0, note: '', inbounds: inbs.map((i) => i.id) };
  const name = h('input', { value: u.name, placeholder: isNew ? 'user-…' : '' });
  const limit = h('input', { type: 'number', min: 0, step: 'any', value: u.limit_bytes ? +(u.limit_bytes / GB).toFixed(2) : 0 });
  let mode = u.expire_at > 0 ? 'date' : u.hold_days > 0 ? 'first' : 'never';
  const daysIn = h('input', { type: 'number', min: 1, value: 30 });
  const toDateStr = (ts) => { const d = new Date(ts * 1000); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
  const dateIn = h('input', { type: 'date', value: toDateStr(u.expire_at > 0 ? u.expire_at : now() + 30 * 86400) });
  const holdIn = h('input', { type: 'number', min: 1, value: u.hold_days || 30 });
  const quickExt = h('div', { class: 'row wrap', style: 'gap:6px;margin-top:6px' }, [7, 30, 90, 365].map((n) => h('button', { type: 'button', class: 'btn sm', onclick: () => {
    const cur = new Date(dateIn.value + 'T23:59:59').getTime() / 1000; const base = cur > now() ? cur : now(); dateIn.value = toDateStr(base + n * 86400);
  } }, '+' + n)));
  const expBox = h('div');
  const drawExp = () => {
    expBox.replaceChildren(...[
      mode === 'days' ? field(t('days'), daysIn) : null,
      mode === 'date' ? h('div', null, field(t('until'), dateIn), quickExt) : null,
      mode === 'first' ? field(t('days'), holdIn) : null].filter(Boolean));
  };
  drawExp();
  const resetSel = h('select', null, [0, 1, 7, 30].map((v) => h('option', { value: v, selected: u.reset_days === v }, t('rp_' + v))));
  const note = h('input', { value: u.note });
  const enabled = h('input', { type: 'checkbox', checked: u.enabled });
  const count = h('input', { type: 'number', min: 1, max: 1000, value: 1 });
  const ibChecks = inbs.map((i) => { const c = h('input', { type: 'checkbox', checked: u.inbounds.includes(i.id), value: i.id }); return [c, h('label', { class: 'check' }, c, h('span', null, i.remark || i.tag), h('span', { class: 'badge' }, i.protocol + ' :' + i.port), i.enabled ? null : h('span', { class: 'badge bad' }, 'off'))]; });
  const body = h('div', { class: 'fgrid' },
    field(t('name'), name, isNew ? t('name_hint') : null),
    field(t('limit_gb'), limit, t('limit_hint')),
    h('div', { class: 'full' }, h('label', { class: 'f' }, h('span', null, t('expiry'))),
      seg([['never', t('exp_never')], ['days', t('exp_days')], ['date', t('exp_date')], ['first', t('exp_first')]], mode, (v) => { mode = v; drawExp(); }), h('div', { style: 'margin-top:8px' }, expBox)),
    field(t('reset_period'), resetSel),
    field(t('note'), note),
    inbs.length ? h('div', { class: 'full' }, h('label', { class: 'f' }, h('span', null, t('access'))), ibChecks.map((x) => x[1])) : null,
    isNew ? h('details', { class: 'adv full' }, h('summary', null, t('count')), h('div', { style: 'margin-top:8px' }, field(t('count'), count, t('count_hint')))) : h('label', { class: 'check full' }, enabled, t('enabled')));
  const save = h('button', { class: 'btn pri', onclick: () => busy(save, async () => {
    let expire_at = 0, hold_days = 0;
    if (mode === 'days') expire_at = now() + Math.max(1, +daysIn.value) * 86400;
    if (mode === 'date') expire_at = Math.floor(new Date(dateIn.value + 'T23:59:59').getTime() / 1000);
    if (mode === 'first') hold_days = Math.max(1, +holdIn.value);
    const n = +count.value || 1;
    const payload = {
      name: n > 1 ? '' : name.value.trim(), prefix: n > 1 ? name.value.trim() : '', count: n,
      enabled: isNew ? true : enabled.checked, limit_bytes: Math.round((+limit.value || 0) * GB), expire_at, hold_days,
      reset_days: +resetSel.value, note: note.value, inbounds: ibChecks.filter((x) => x[0].checked).map((x) => +x[0].value),
    };
    if (isNew) { const r = await api('users', { body: payload }); toast(r.ids.length > 1 ? t('users_created', r.ids.length) : t('user_created')); m.close(); after && after(); if (r.ids.length === 1) userDetails(r.ids[0], after); }
    else { await api('users/' + id, { method: 'PUT', body: payload }); toast(t('saved')); m.close(); after && after(); }
  }) }, isNew ? t('create') : t('save'));
  const m = modal({ title: isNew ? t('new_user') : t('edit_user', u.name), body, foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), save] });
  setTimeout(() => name.focus(), 50);
}

async function userDetails(id, after) {
  let u; try { u = await api('users/' + id); } catch (e) { return toast(e.message, true); }
  const used = u.up + u.down;
  const linkRows = u.links.map((l) => {
    const qrWrap = h('div', { class: 'qrbox hidden', style: 'padding:8px 0' });
    return h('div', null, h('div', { class: 'linkrow' }, h('div', { class: 'grow' }, h('b', { class: 'small' }, l.name), h('code', null, l.uri)),
      h('button', { class: 'btn sm', onclick: () => { if (!qrWrap.childNodes.length) qrWrap.append(qrImg(l.uri)); qrWrap.classList.toggle('hidden'); } }, icon('qr')),
      h('button', { class: 'btn sm', onclick: () => copy(l.uri) }, icon('copy'))), qrWrap);
  });
  const act = (label, fn, danger) => { const b = h('button', { class: 'btn sm' + (danger ? ' danger' : ''), onclick: () => busy(b, fn) }, label); return b; };
  const subInput = h('input', { value: u.sub_url, readonly: true, onclick: (e) => e.target.select() });
  const body = h('div', { class: 'stack' },
    h('div', { class: 'row wrap' }, statusBadge(u.status), u.online ? h('span', { class: 'badge ok' }, h('span', { class: 'dot on' }), t('online') + (u.ips.length ? ': ' + u.ips.join(', ') : '')) : h('span', { class: 'small muted' }, t('last_seen') + ': ' + ago(u.last_seen))),
    h('div', { class: 'kv' },
      h('span', null, t('traffic')), h('span', null, `${fmtB(used)} / ${u.limit_bytes ? fmtB(u.limit_bytes) : '∞'}  (↑ ${fmtB(u.up)} · ↓ ${fmtB(u.down)})`),
      h('span', null, t('expires')), h('span', null, u.expire_at ? fmtDate(u.expire_at) : u.hold_days ? t('after_first', u.hold_days) : t('never')),
      h('span', null, t('created')), h('span', null, fmtDate(u.created_at)),
      h('span', null, 'UUID'), h('span', { class: 'mono' }, u.uuid)),
    h('div', { class: 'card', style: 'background:var(--card2)' },
      h('h3', null, t('sub')), h('div', { class: 'qrbox' }, qrImg(u.sub_url)),
      h('p', { class: 'small muted', style: 'text-align:center' }, t('sub_hint')),
      h('div', { class: 'copyfield' }, subInput, h('button', { class: 'btn', onclick: () => copy(u.sub_url) }, icon('copy')), h('a', { class: 'btn', href: u.sub_url, target: '_blank', rel: 'noopener', title: t('open_page') }, icon('ext')))),
    u.links.length ? h('div', null, h('h3', null, t('links')), linkRows) : null);
  const m = modal({ title: u.name, body, wide: false, foot: [
    act(t('reset_traffic'), async () => { if (await ask(t('reset_q'))) { await api(`users/${id}/reset`, { body: {} }); toast(t('done')); m.close(); after && after(); } }),
    act(t('revoke'), async () => { if (await ask(t('revoke_q'), t('revoke'), true)) { await api(`users/${id}/revoke`, { body: {} }); toast(t('revoked')); m.close(); after && after(); userDetails(id, after); } }, true),
    h('button', { class: 'btn', onclick: () => { m.close(); userForm(id, after); } }, icon('edit'), t('edit'))] });
}

// ---------------------------------------------------------------- inbounds
const netOf = (ib) => { const n = (ib.stream && ib.stream.network) || (ib.protocol === 'shadowsocks' ? '' : 'raw'); return n === 'raw' ? 'tcp' : n; };
const secOf = (ib) => (ib.stream && ib.stream.security) || 'none';
function viewInbounds(main) {
  const list = h('div', { class: 'grid ibs' });
  main.append(h('div', { class: 'top' }, h('h1', null, t('inbounds')), h('button', { class: 'btn pri', onclick: () => presetPicker(load) }, icon('plus'), t('add_inbound'))), list);
  async function load() {
    let ibs; try { [ibs] = await Promise.all([inboundsCached(true), loadNodes()]); } catch (e) { return toast(e.message, true); }
    if (!ibs.length) { list.replaceChildren(h('div', { class: 'card empty' }, h('p', null, t('no_inbounds')), h('button', { class: 'btn pri', onclick: () => presetPicker(load) }, icon('plus'), t('add_inbound')))); return; }
    list.replaceChildren(...ibs.map((ib) => {
      const toggle = sw(ib.enabled, async (e) => {
        const want = e.target.checked;
        await busy(null, async () => { await api('inbounds/' + ib.id, { method: 'PUT', body: { ...ib, enabled: want } }); toast(t('saved')); });
        load();
      });
      const sec = secOf(ib), net = netOf(ib);
      return h('div', { class: 'card ib' },
        h('div', { class: 'row between' }, h('h3', null, ib.remark || ib.tag), toggle),
        h('div', { class: 'meta' }, ib.node_id ? h('span', { class: 'badge node' }, icon('node'), nodeName(ib.node_id)) : null,
          h('span', { class: 'badge ac' }, ib.protocol.toUpperCase()), net ? h('span', { class: 'badge' }, net) : null,
          sec !== 'none' ? h('span', { class: 'badge ' + (sec === 'reality' ? 'ok' : '') }, sec) : null,
          ib.protocol === 'shadowsocks' ? h('span', { class: 'badge' }, (ib.settings.method || '').replace('2022-blake3-', '')) : null,
          ib.extra && ib.extra.flow ? h('span', { class: 'badge' }, 'vision') : null),
        h('div', { class: 'kv' }, h('span', null, t('port')), h('b', null, ib.port),
          h('span', null, t('users')), h('span', null, ib.users),
          sec === 'reality' ? h('span', null, 'SNI') : null, sec === 'reality' ? h('span', null, ((ib.stream.realitySettings || {}).serverNames || []).join(', ')) : null,
          h('span', null, t('traffic')), h('span', null, `↑ ${fmtB(ib.up)} · ↓ ${fmtB(ib.down)}`)),
        h('div', { class: 'foot' }, h('span', { class: 'tiny muted mono' }, ib.tag), h('div', { class: 'row', style: 'gap:6px' },
          h('button', { class: 'btn sm', onclick: () => inboundForm(ib, load) }, icon('edit'), t('edit')),
          h('button', { class: 'btn sm danger', onclick: async () => { if (await ask(t('del_inbound_q', ib.remark || ib.tag), t('del'), true)) { const r = await busy(null, () => api('inbounds/' + ib.id, { method: 'DELETE' })); if (r && r.warning) toast(r.warning, true); load(); } } }, icon('trash')))));
    }));
  }
  load();
}
function presetPicker(after) {
  const P = [['reality', 'shield', 'p_reality', 'p_reality_d'], ['xhttp', 'layers', 'p_xhttp', 'p_xhttp_d'], ['trojan-reality', 'key', 'p_trojan', 'p_trojan_d'], ['ss2022', 'zap', 'p_ss', 'p_ss_d'], ['custom', 'code', 'p_custom', 'p_custom_d']];
  let node = 0;
  const srv = NODES.length ? field(t('server'), h('select', { onchange: (e) => { node = +e.target.value; } },
    h('option', { value: 0 }, t('this_server')), NODES.filter((n) => n.enabled).map((n) => h('option', { value: n.id }, n.name)))) : null;
  const grid = h('div', { class: 'presets' }, P.map(([k, ic, n, d]) => h('button', { class: 'preset', onclick: () => pick(k) }, h('b', null, icon(ic), t(n), k === 'reality' ? h('span', { class: 'badge ok', title: t('recommended') }, icon('star')) : null), h('p', null, t(d)))));
  const body = h('div', { class: 'stack' }, srv, grid);
  const m = modal({ title: t('choose_type'), body, wide: true });
  async function pick(kind) {
    if (kind === 'custom') {
      m.close();
      const port = 20000 + Math.floor(Math.random() * 40000);
      return inboundForm({ id: 0, node_id: node, tag: '', remark: 'Custom', enabled: true, protocol: 'vless', listen: '', port, settings: { decryption: 'none' },
        stream: { network: 'ws', security: 'none', wsSettings: { path: '/' + Math.random().toString(36).slice(2, 10) } }, sniffing: {}, extra: {} }, after, true);
    }
    body.replaceChildren(h('div', { class: 'row', style: 'justify-content:center;padding:30px' }, h('span', { class: 'spin' }), t('picking')));
    try { const draft = await api('presets/' + kind + (node ? '?node=' + node : '')); m.close(); inboundForm(draft, after, false); } catch (e) { toast(e.message, true); m.close(); }
  }
}
function inboundForm(ib, after, openAdv) {
  const isNew = !ib.id;
  const sec = secOf(ib);
  const rs = (ib.stream && ib.stream.realitySettings) || {};
  const sni0 = (rs.serverNames || [])[0] || '';
  const remark = h('input', { value: ib.remark });
  const port = h('input', { type: 'number', min: 1, max: 65535, value: ib.port });
  const sni = h('input', { value: sni0 });
  const scanBox = h('div');
  const method0 = (ib.settings && ib.settings.method) || '';
  const method = h('select', null, ['2022-blake3-aes-128-gcm', '2022-blake3-aes-256-gcm', 'aes-128-gcm', 'aes-256-gcm', 'chacha20-poly1305'].map((v) => h('option', { value: v, selected: v === method0 }, v)));
  const attach = h('input', { type: 'checkbox', checked: true });
  const js = (v) => JSON.stringify(v || {}, null, 2);
  const proto = h('select', null, ['vless', 'vmess', 'trojan', 'shadowsocks'].map((p) => h('option', { value: p, selected: p === ib.protocol }, p)));
  const tag = h('input', { value: ib.tag, placeholder: 'auto' });
  const listen = h('input', { value: ib.listen || '', placeholder: '0.0.0.0' });
  const ta = (v, rows) => h('textarea', { rows: rows || 8, spellcheck: 'false' }, js(v));
  const tSettings = ta(ib.settings, 5), tStream = ta(ib.stream, 12), tSniff = ta(ib.sniffing, 4), tExtra = ta(ib.extra, 5);
  const scanBtn = h('button', { class: 'btn', type: 'button', onclick: () => busy(scanBtn, async () => {
    const r = await api('sni-scan' + (ib.node_id ? '?node=' + ib.node_id : ''));
    scanBox.replaceChildren(h('div', { class: 'scan' }, r.map((x) => h('div', { class: x.ok ? '' : 'no', onclick: () => { if (x.ok) { sni.value = x.domain; scanBox.replaceChildren(); } } },
      h('span', null, (x.ok ? '✔ ' : '✘ ') + x.domain), h('span', { class: 'muted' }, x.ok ? x.ms + ' ms' : x.error)))));
  }) }, t('pick'));
  const body = h('div', { class: 'stack' },
    ib.node_id ? h('div', { class: 'notice info' }, h('b', null, t('server') + ': ' + nodeName(ib.node_id)), ' · ', t('node_fw')) : null,
    h('div', { class: 'fgrid' },
      field(t('remark'), remark, t('remark_hint')),
      field(t('port'), h('div', { class: 'row', style: 'gap:6px' }, port, h('button', { class: 'btn icon', type: 'button', title: t('random'), onclick: () => { port.value = 20000 + Math.floor(Math.random() * 40000); } }, icon('dice')))),
      sec === 'reality' ? h('div', { class: 'full' }, field(t('sni'), h('div', { class: 'row', style: 'gap:6px' }, sni, scanBtn), t('sni_hint')), scanBox) : null,
      ib.protocol === 'shadowsocks' ? field(t('method'), method) : null,
      isNew ? h('label', { class: 'check full' }, attach, t('attach_all')) : null),
    h('details', { class: 'adv', open: !!openAdv }, h('summary', null, t('advanced')),
      h('div', { class: 'stack', style: 'margin-top:10px' },
        h('div', { class: 'fgrid' }, field(t('protocol'), proto), field(t('tag'), tag), field(t('listen'), listen)),
        field('settings', tSettings), field('streamSettings', tStream), field('sniffing', tSniff),
        field('extra', tExtra, t('extra_hint')))));
  const save = h('button', { class: 'btn pri', onclick: () => busy(save, async () => {
    const parse = (el, name) => { try { const v = JSON.parse(el.value || '{}'); return v; } catch (e) { throw new Error(t('bad_json', name, e.message)); } };
    const obj = { ...ib, remark: remark.value.trim(), port: +port.value, protocol: proto.value, tag: tag.value.trim(), listen: listen.value.trim(),
      settings: parse(tSettings, 'settings'), stream: parse(tStream, 'streamSettings'), sniffing: parse(tSniff, 'sniffing'), extra: parse(tExtra, 'extra') };
    delete obj.users;
    if (sec === 'reality' && sni.value.trim() && sni.value.trim() !== sni0) {
      const d = sni.value.trim().toLowerCase();
      obj.stream.realitySettings = { ...(obj.stream.realitySettings || {}), serverNames: [d], target: d + ':443' };
      delete obj.stream.realitySettings.dest;
    }
    if (obj.protocol === 'shadowsocks' && method.value !== method0) { obj.settings.method = method.value; delete obj.settings.password; }
    if (isNew) obj.extra.attach_all = attach.checked;
    toast(t('applying'));
    const res = isNew ? await api('inbounds', { body: obj }) : await api('inbounds/' + ib.id, { method: 'PUT', body: obj });
    toast(t('inbound_saved')); if (res && res.warning) toast(res.warning, true); m.close(); after && after();
  }) }, isNew ? t('create') : t('save'));
  const m = modal({ title: isNew ? t('add_inbound') : t('edit_inbound', ib.remark || ib.tag), body, wide: true, foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), save] });
}

// ---------------------------------------------------------------- nodes
const INSTALL_NODE = 'tar xzf cathode-*-linux-amd64.tar.gz && cd cathode && sudo bash install.sh --node';
function viewNodes(main) {
  const list = h('div', { class: 'grid ibs' });
  main.append(h('div', { class: 'top' }, h('h1', null, t('nodes')), h('button', { class: 'btn pri', onclick: () => addNode() }, icon('plus'), t('node_add'))), list);
  const cmd = () => h('div', { class: 'linkrow' }, h('code', { class: 'grow', style: 'word-break:break-all' }, INSTALL_NODE), h('button', { class: 'btn sm', onclick: () => copy(INSTALL_NODE) }, icon('copy')));
  function addNode() {
    const name = h('input', { placeholder: 'NL-1' }), key = h('textarea', { rows: 3, spellcheck: 'false', placeholder: t('node_key_ph') }), host = h('input', { placeholder: 'auto' });
    const go = h('button', { class: 'btn pri', onclick: () => busy(go, async () => {
      await api('nodes', { body: { name: name.value, key: key.value, host: host.value } });
      toast(t('node_added')); m.close(); load();
    }) }, t('node_connect'));
    const m = modal({ title: t('node_add'), wide: true, body: h('div', { class: 'stack' },
      h('p', { class: 'small muted', style: 'margin:0' }, t('node_d')),
      h('div', null, h('div', { class: 'small', style: 'margin-bottom:6px' }, t('node_step1')), cmd()),
      field(t('node_step2'), key),
      h('div', { class: 'fgrid' }, field(t('name'), name), field(t('node_host'), host, t('node_host_hint')))),
      foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), go] });
  }
  function editNode(n) {
    const name = h('input', { value: n.name }), host = h('input', { value: n.host }), key = h('textarea', { rows: 2, spellcheck: 'false', placeholder: t('node_key_ph') });
    const en = h('input', { type: 'checkbox', checked: n.enabled });
    const save = h('button', { class: 'btn pri', onclick: () => busy(save, async () => {
      await api('nodes/' + n.id, { method: 'PUT', body: { name: name.value, host: host.value, key: key.value, enabled: en.checked } });
      toast(t('saved')); m.close(); load();
    }) }, t('save'));
    const m = modal({ title: t('node_edit', n.name), wide: true, body: h('div', { class: 'stack' },
      h('div', { class: 'fgrid' }, field(t('name'), name), field(t('node_host'), host, t('node_host_hint'))),
      h('label', { class: 'check' }, en, t('enabled_l')),
      field(t('node_rekey'), key)),
      foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), save] });
  }
  async function load() {
    let ns; try { ns = await loadNodes(); } catch (e) { return; }
    if (!ns.length) {
      list.replaceChildren(h('div', { class: 'card empty', style: 'grid-column:1/-1' }, h('p', null, t('node_none')), h('p', { class: 'small' }, t('node_d')),
        h('button', { class: 'btn pri', onclick: () => addNode() }, icon('plus'), t('node_add'))));
      return;
    }
    list.replaceChildren(...ns.map((n) => {
      const st = n.state || {}, sys = st.sys || {};
      const badge = !n.enabled ? h('span', { class: 'badge' }, t('node_disabled')) : st.connected ? h('span', { class: 'badge ok' }, t('node_online')) : h('span', { class: 'badge bad' }, t('node_offline'));
      const sb = h('button', { class: 'btn sm', onclick: () => busy(sb, async () => { const r = await api('nodes/' + n.id + '/sync', { body: {} }); r.warning ? toast(r.warning, true) : toast(t('node_synced')); load(); }) }, icon('refresh'), t('node_sync'));
      return h('div', { class: 'card ib' },
        h('div', { class: 'row between' }, h('h3', null, icon('node'), n.name), badge),
        st.error && n.enabled ? h('div', { class: 'notice', style: 'margin:10px 0' }, st.error) : h('div', { class: 'meta' },
          st.version ? h('span', { class: 'badge' }, 'Cathode ' + st.version) : null,
          st.xray_version ? h('span', { class: 'badge ' + (st.running ? 'ok' : 'bad') }, 'xray ' + st.xray_version) : null),
        h('div', { class: 'kv' },
          h('span', null, t('node_host')), h('span', { class: 'mono' }, n.host),
          h('span', null, t('api_addr')), h('span', { class: 'mono' }, `${n.api_host}:${n.api_port}`),
          h('span', null, t('node_inbounds')), h('span', null, n.inbounds),
          h('span', null, t('st_online')), h('span', null, st.users_online || 0),
          sys.cores ? h('span', null, t('cpu')) : null, sys.cores ? h('span', null, `${(sys.cpu || 0).toFixed(0)}% · ${sys.cores} ${t('cores')}`) : null,
          sys.mem_total ? h('span', null, t('mem')) : null, sys.mem_total ? h('span', null, `${fmtB(sys.mem_used)} / ${fmtB(sys.mem_total)}`) : null,
          st.connected ? h('span', null, t('speed')) : null, st.connected ? h('span', null, `↓ ${fmtBits(st.speed_down || 0)} · ↑ ${fmtBits(st.speed_up || 0)}`) : null,
          h('span', null, t('last_seen')), h('span', null, ago(st.last_seen))),
        h('div', { class: 'foot' }, h('span'), h('div', { class: 'row', style: 'gap:6px' }, sb,
          h('button', { class: 'btn sm', onclick: () => editNode(n) }, icon('edit'), t('edit')),
          h('button', { class: 'btn sm danger', onclick: async () => { if (await ask(t('node_del_q', n.name), t('del'), true)) { await busy(null, () => api('nodes/' + n.id, { method: 'DELETE' })); load(); } } }, icon('trash')))));
    }));
  }
  load();
  const timer = setInterval(() => { if (!modalCount && !document.hidden) load(); }, 5000);
  cleanup = () => clearInterval(timer);
}

// ---------------------------------------------------------------- routing
async function viewRouting(main) {
  main.append(h('div', { class: 'top' }, h('h1', null, t('routing'))));
  const body = h('div', { class: 'stack' }); main.append(body);
  let s, r;
  async function load() {
    try { [s, r] = await Promise.all([api('settings'), api('routing')]); } catch (e) { return toast(e.message, true); }
    draw();
  }
  const section = (title, sub, ...kids) => h('div', { class: 'card' }, h('h2', null, title), sub ? h('p', { class: 'small muted', style: 'margin-top:0' }, sub) : null, ...kids);
  async function saveSettings(btn) {
    await busy(btn, async () => { toast(t('applying')); await api('settings', { method: 'PUT', body: s }); toast(t('saved')); await load(); });
  }
  function bundleDlg(kind) {
    const needsExit = kind === 'bridge' || kind === 'services';
    const exitIn = h('textarea', { rows: 3, spellcheck: 'false', placeholder: 'vless://…  /  https://…' });
    const chosen = new Set(s.rt_exit_services);
    const svc = h('div', { class: 'chips' }, r.services.map((x) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: chosen.has(x.key), onchange: (e) => { e.target.checked ? chosen.add(x.key) : chosen.delete(x.key); } }), x.label)));
    const go = h('button', { class: 'btn pri', onclick: () => busy(go, async () => {
      toast(t('applying'));
      const res = await api('bundles/' + kind, { body: { exit: exitIn.value, services: [...chosen] } });
      m.close(); toast(t('applied') + (res.created_inbounds ? ' · ' + t('new_inbounds', res.created_inbounds) : ''));
      INB_CACHE = null; await load();
    }) }, t('apply'));
    const m = modal({ title: t('b_' + kind), wide: true, body: h('div', { class: 'stack' },
      h('p', { style: 'margin:0' }, t('b_' + kind + '_d')),
      needsExit ? field(t('exit_paste'), exitIn, r.exits.length ? t('exit_have', r.exits.length) : t('exit_paste_hint')) : null,
      kind === 'services' ? field(t('r_services'), svc) : null),
      foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), go] });
  }
  function extForm(e) {
    const isNew = !e;
    e = e || { name: '', url: '', enabled: true, as_outbound: false, in_user_subs: false, update_hours: 6 };
    const name = h('input', { value: e.name, placeholder: 'auto' }), url = h('input', { value: e.url, placeholder: 'https://…' });
    const every = h('input', { type: 'number', min: 1, max: 168, value: e.update_hours });
    const cb = (v) => h('input', { type: 'checkbox', checked: v });
    const en = cb(e.enabled), asOut = cb(e.as_outbound), inSubs = cb(e.in_user_subs);
    const warn = h('div', { class: 'notice', style: e.in_user_subs ? '' : 'display:none' }, t('ext_in_subs_warn'));
    inSubs.onchange = () => { warn.style.display = inSubs.checked ? '' : 'none'; };
    const save = h('button', { class: 'btn pri', onclick: () => busy(save, async () => {
      const obj = { name: name.value.trim(), url: url.value.trim(), enabled: en.checked, as_outbound: asOut.checked, in_user_subs: inSubs.checked, update_hours: +every.value || 6 };
      if (isNew) { const res = await api('extsubs', { body: obj }); res.error ? toast(res.error, true) : toast(t('ext_added', res.count)); }
      else { await api('extsubs/' + e.id, { method: 'PUT', body: obj }); toast(t('saved')); }
      m.close(); await load();
    }) }, isNew ? t('add') : t('save'));
    const m = modal({ title: isNew ? t('ext_add') : t('ext_edit', e.name), wide: true, body: h('div', { class: 'stack' },
      h('div', { class: 'fgrid' }, field(t('ext_url'), url, null, 'full'), field(t('name'), name), field(t('ext_every'), every)),
      h('div', null, h('label', { class: 'check' }, asOut, t('ext_as_exit')), h('label', { class: 'check' }, inSubs, t('ext_in_subs')), isNew ? null : h('label', { class: 'check' }, en, t('enabled_l'))),
      warn),
      foot: [h('button', { class: 'btn', onclick: () => m.close() }, t('cancel')), save] });
  }
  function draw() {
    const chk = (k, label) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: s[k], onchange: (e) => { s[k] = e.target.checked; } }), label);
    const svcBox = h('div', { class: 'chips' });
    const drawSvc = () => svcBox.replaceChildren(...(s.rt_exit === 'services' ? r.services.map((x) => h('label', { class: 'check' },
      h('input', { type: 'checkbox', checked: s.rt_exit_services.includes(x.key), onchange: (e) => { s.rt_exit_services = e.target.checked ? [...s.rt_exit_services, x.key] : s.rt_exit_services.filter((k) => k !== x.key); } }), x.label)) : []));
    drawSvc();
    const saveRules = h('button', { class: 'btn pri', onclick: () => saveSettings(saveRules) }, t('save'));
    const linksTa = h('textarea', { rows: 3, spellcheck: 'false', placeholder: 'vless://…', oninput: (e) => { s.exit_links = e.target.value; } }, s.exit_links);
    const saveLinks = h('button', { class: 'btn pri', onclick: () => saveSettings(saveLinks) }, t('save'));
    const B = [['foreign', 'globe'], ['bridge', 'route'], ['services', 'zap'], ['simple', 'shield']];
    body.replaceChildren(
      section(t('bundles'), t('bundles_d'), h('div', { class: 'presets' }, B.map(([k, ic]) => h('button', { class: 'preset', onclick: () => bundleDlg(k) },
        h('b', null, icon(ic), t('b_' + k), k === 'foreign' ? h('span', { class: 'badge ok', title: t('recommended') }, icon('star')) : null), h('p', null, t('b_' + k + '_d')))))),
      section(t('rules'), null, h('div', { class: 'stack' },
        h('div', null, chk('rt_block_ads', t('r_ads')), chk('block_torrent', t('block_torrent')), chk('rt_block_quic', t('r_quic')), chk('block_private', t('block_private'))),
        field(t('r_ru'), seg([['off', t('r_off')], ['direct', t('r_direct')], ['block', t('r_block')]], s.rt_ru, (v) => { s.rt_ru = v; })),
        field(t('r_exit'), seg(['off', 'all', 'except_ru', 'services'].map((k) => [k, t('r_exit_' + k)]), s.rt_exit, (v) => { s.rt_exit = v; drawSvc(); })),
        svcBox,
        s.rt_exit !== 'off' && !r.exits.length ? h('div', { class: 'notice' }, t('r_no_exit')) : null,
        field(t('r_dns'), seg([['off', t('r_dns_off')], ['doh', t('r_dns_doh')]], s.rt_dns, (v) => { s.rt_dns = v; })),
        h('div', { class: 'row' }, saveRules))),
      section(t('exits'), t('exits_d'), h('div', { class: 'stack' },
        r.exits.length ? h('div', { class: 'tbl-wrap' }, h('table', { class: 'tbl' }, h('tbody', null, r.exits.map((x) => h('tr', null,
          h('td', null, x.name), h('td', null, h('span', { class: 'badge ac' }, x.proto)), h('td', { class: 'mono small' }, `${x.host}:${x.port}`),
          h('td', { class: 'muted small' }, x.source === 'manual' ? t('manual') : x.source)))))) : h('p', { class: 'muted small', style: 'margin:0' }, t('no_exits')),
        r.rejected && r.rejected.length ? h('div', { class: 'notice' }, h('div', null, t('exit_rejected')), r.rejected.map((x) => h('div', { class: 'small' }, h('b', null, x.name), ' — ', x.error))) : null,
        field(t('exit_links'), linksTa, t('exit_links_hint')), h('div', { class: 'row' }, saveLinks))),
      section(t('ext_subs'), t('ext_d'), h('div', { class: 'stack' },
        r.ext_subs.length ? h('div', { class: 'stack' }, r.ext_subs.map((e) => {
          const ok = e.servers.filter((x) => !x.error).length;
          const rb = h('button', { class: 'btn sm', onclick: () => busy(rb, async () => { const res = await api('extsubs/' + e.id + '/refresh', { body: {} }); toast(t('ext_servers', res.count)); await load(); }) }, icon('refresh'), t('ext_refresh'));
          return h('div', { class: 'card ib', style: 'background:var(--card2)' },
            h('div', { class: 'row between' }, h('h3', null, e.name), h('div', { class: 'meta' },
              !e.enabled ? h('span', { class: 'badge' }, t('status_disabled')) : null,
              e.as_outbound ? h('span', { class: 'badge ac' }, t('ext_as_exit')) : null,
              e.in_user_subs ? h('span', { class: 'badge ok' }, t('ext_in_subs')) : null)),
            h('div', { class: 'small muted mono', style: 'overflow:hidden;text-overflow:ellipsis;white-space:nowrap' }, e.url),
            e.error ? h('div', { class: 'notice', style: 'margin-top:8px' }, e.error) : null,
            h('div', { class: 'foot' }, h('span', { class: 'small muted' }, t('ext_servers', ok) + ' · ' + t('ext_updated', ago(e.fetched_at))),
              h('div', { class: 'row', style: 'gap:6px' }, rb,
                h('button', { class: 'btn sm', onclick: () => extForm(e) }, icon('edit'), t('edit')),
                h('button', { class: 'btn sm danger', onclick: async () => { if (await ask(t('ext_del_q', e.name), t('del'), true)) { await busy(null, () => api('extsubs/' + e.id, { method: 'DELETE' })); load(); } } }, icon('trash')))));
        })) : h('p', { class: 'muted small', style: 'margin:0' }, t('ext_none')),
        h('div', { class: 'row' }, h('button', { class: 'btn', onclick: () => extForm(null) }, icon('plus'), t('ext_add'))))));
  }
  load();
}

// ---------------------------------------------------------------- settings
async function viewSettings(main) {
  main.append(h('div', { class: 'top' }, h('h1', null, t('settings'))));
  let s; try { s = await api('settings'); } catch (e) { return toast(e.message, true); }
  const inp = (k, type, extra) => h('input', { type: type || 'text', value: s[k], ...extra, oninput: (e) => { s[k] = type === 'number' ? +e.target.value : e.target.value; } });
  const chk = (k, label) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: s[k], onchange: (e) => { s[k] = e.target.checked; } }), label);
  const sel = (k, opts) => h('select', { onchange: (e) => { s[k] = e.target.value; draw(); } }, opts.map(([v, l]) => h('option', { value: v, selected: s[k] === v }, l)));
  const ta = (k) => h('textarea', { rows: 5, spellcheck: 'false', placeholder: '[]', oninput: (e) => { s[k] = e.target.value; } }, s[k]);
  const hostIn = inp('server_host');
  const detectBtn = h('button', { class: 'btn', type: 'button', onclick: () => busy(detectBtn, async () => { const r = await api('detect-ip'); if (r.ip) { hostIn.value = r.ip; s.server_host = r.ip; } }) }, t('detect'));
  const certBox = h('div', { class: 'fgrid full' });
  const draw = () => certBox.replaceChildren(...(s.panel_tls === 'custom' ? [field(t('tls_cert'), inp('tls_cert'), '/etc/letsencrypt/live/…/fullchain.pem'), field(t('tls_key'), inp('tls_key'), '/etc/letsencrypt/live/…/privkey.pem')] : []));
  draw();
  const saveBtn = h('button', { class: 'btn pri', onclick: () => busy(saveBtn, async () => {
    const r = await api('settings', { method: 'PUT', body: s });
    toast(t('saved'));
    if (r.web_restart) {
      toast(t('web_moved'));
      const scheme = s.panel_tls === 'off' ? 'http' : 'https';
      const path = '/' + s.panel_path.replace(/^\/+|\/+$/g, '') + '/';
      setTimeout(() => { location.href = `${scheme}://${location.hostname}:${s.panel_port}${path.replace('//', '/')}`; }, 2500);
    }
  }) }, t('save'));
  const old = h('input', { type: 'password', autocomplete: 'current-password' }), nw = h('input', { type: 'password', autocomplete: 'new-password' }), nu = h('input', { placeholder: ME.user });
  const passBtn = h('button', { class: 'btn', onclick: () => busy(passBtn, async () => { await api('password', { body: { old: old.value, new: nw.value, username: nu.value.trim() } }); toast(t('pass_changed')); setTimeout(showLogin, 800); }) }, t('change_pass'));
  const section = (title, ...kids) => h('div', { class: 'card' }, h('h2', null, title), ...kids);
  function tgSection() {
    const tok = h('input', { type: 'password', autocomplete: 'off', placeholder: s.tg_token_set ? t('tg_token_set') : '123456789:AA…', oninput: (e) => { s.tg_token = e.target.value; } });
    const testBtn = h('button', { class: 'btn pri', onclick: () => busy(testBtn, async () => {
      await api('settings', { method: 'PUT', body: s });
      const r = await api('telegram/test', { body: {} });
      toast(t('tg_test_ok', r.bot)); s.tg_token = ''; tok.value = ''; s.tg_token_set = true; tok.placeholder = t('tg_token_set');
    }) }, t('tg_test'));
    const rmBtn = s.tg_token_set ? h('button', { class: 'btn danger', onclick: () => busy(rmBtn, async () => {
      await api('settings', { method: 'PUT', body: { ...s, tg_token: '-' } }); s.tg_token_set = false; tok.placeholder = '123456789:AA…'; toast(t('tg_removed'));
    }) }, t('tg_remove')) : null;
    const hour = inp('tg_report_hour', 'number', { min: 0, max: 23, style: 'width:64px;display:inline-block;margin:0 6px;padding:4px 8px' });
    return section(t('s_tg'), h('p', { class: 'small muted', style: 'margin-top:0' }, t('tg_d')),
      h('div', { class: 'fgrid' },
        field(t('tg_token'), tok, t('tg_token_hint')),
        field(t('tg_admins'), inp('tg_admins', 'text', { placeholder: '123456789' }), t('tg_admins_hint')),
        field(t('tg_lang'), sel('tg_lang', [['en', 'English'], ['ru', 'Русский']])),
        h('div', { class: 'full' }, h('div', { class: 'small muted', style: 'margin-bottom:4px' }, t('tg_notify')),
          chk('tg_notify_down', t('tg_n_down')), chk('tg_notify_users', t('tg_n_users')), chk('tg_notify_logins', t('tg_n_logins')),
          h('label', { class: 'check', style: 'flex-wrap:wrap' }, h('input', { type: 'checkbox', checked: s.tg_report, onchange: (e) => { s.tg_report = e.target.checked; } }), h('span', { style: 'white-space:nowrap' }, t('tg_n_report'), hour, t('tg_utc')))),
        h('div', { class: 'full' }, chk('tg_via_exit', t('tg_via_exit')), h('small', { class: 'muted' }, t('tg_via_exit_hint'))),
        h('details', { class: 'adv full' }, h('summary', null, t('tg_adv')), field(t('tg_api'), inp('tg_api')))),
      h('div', { class: 'row', style: 'margin-top:12px;flex-wrap:wrap' }, testBtn, rmBtn));
  }
  main.append(h('div', { class: 'stack' },
    !s.xray_found ? h('div', { class: 'notice' }, t('xray_not_found')) : null,
    section(t('s_server'), h('div', { class: 'fgrid' }, field(t('server_host'), h('div', { class: 'row', style: 'gap:6px' }, hostIn, detectBtn), t('server_host_hint'), 'full'))),
    section(t('s_panel'), h('div', { class: 'fgrid' },
      field(t('panel_port'), inp('panel_port', 'number', { min: 1, max: 65535 })),
      field(t('panel_path'), inp('panel_path'), t('panel_path_hint')),
      field(t('panel_listen'), inp('panel_listen')),
      field(t('panel_tls'), sel('panel_tls', [['self', t('tls_self')], ['custom', t('tls_custom')], ['off', t('tls_off')]])),
      certBox)),
    section(t('s_sub'), h('div', { class: 'fgrid' },
      field(t('sub_title'), inp('sub_title')), field(t('sub_path'), inp('sub_path')),
      field(t('sub_base_url'), inp('sub_base_url', 'text', { placeholder: 'https://…' }), t('sub_base_hint'), 'full'),
      field(t('sub_update'), inp('sub_update_hours', 'number', { min: 1, max: 168 })), field(t('support_url'), inp('sub_support_url', 'text', { placeholder: 'https://t.me/…' })))),
    section(t('s_xray'), h('div', { class: 'fgrid' },
      field(t('stats_interval'), inp('stats_interval', 'number', { min: 2, max: 300 })),
      field(t('loglevel'), sel('xray_loglevel', ['debug', 'info', 'warning', 'error', 'none'].map((v) => [v, v]))),
      h('details', { class: 'adv full', open: !!(s.custom_outbounds || s.custom_rules) }, h('summary', null, t('advanced')),
        h('p', { class: 'small muted' }, t('custom_hint')),
        h('div', { class: 'stack' }, field(t('custom_outbounds'), ta('custom_outbounds')), field(t('custom_rules'), ta('custom_rules')))))),
    tgSection(),
    h('div', { class: 'row' }, saveBtn),
    section(t('s_admin'), h('div', { class: 'fgrid' }, field(t('new_login'), nu), h('div'), field(t('old_pass'), old), field(t('new_pass'), nw)), h('div', { style: 'margin-top:12px' }, passBtn)),
    section(t('s_backup'), h('p', { class: 'small muted', style: 'margin-top:0' }, t('backup_d')), h('a', { class: 'btn', href: BASE + 'api/backup' }, t('download_backup'))),
    section(t('info'), h('div', { class: 'kv' },
      h('span', null, t('version')), h('span', null, `Cathode ${ME.version}`),
      h('span', null, t('xray_path')), h('span', { class: 'mono' }, `${s.xray_path} (${s.xray_version})`),
      h('span', null, t('data_dir')), h('span', { class: 'mono wrap' }, s.data_dir)))));
}

// ---------------------------------------------------------------- logs
function viewLogs(main) {
  const pre = h('pre', { class: 'log' }, t('loading'));
  const auto = h('input', { type: 'checkbox', checked: true });
  const restart = h('button', { class: 'btn', onclick: () => busy(restart, async () => { await api('xray/restart', { body: {} }); toast(t('restarted')); load(); }) }, icon('refresh'), t('restart'));
  const cfgBtn = h('button', { class: 'btn', onclick: () => busy(cfgBtn, async () => {
    const c = await api('xray/config'); const txt = JSON.stringify(c, null, 2);
    modal({ title: t('show_config'), wide: true, body: h('pre', { class: 'log' }, txt), foot: [h('button', { class: 'btn', onclick: () => copy(txt) }, icon('copy'), t('copy'))] });
  }) }, icon('code'), t('show_config'));
  main.append(h('div', { class: 'top' }, h('h1', null, t('logs')), h('div', { class: 'row wrap' }, h('label', { class: 'check small' }, auto, t('autoupdate')), cfgBtn, restart)), h('div', { class: 'card' }, pre));
  async function load() {
    try {
      const r = await api('xray/logs?n=400');
      const atBottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 30;
      pre.textContent = r.lines.join('\n') || '—';
      if (atBottom) pre.scrollTop = pre.scrollHeight;
    } catch (e) { /* ignore */ }
  }
  load();
  const timer = setInterval(() => { if (auto.checked && !document.hidden) load(); }, 3000);
  cleanup = () => clearInterval(timer);
}

start();
})();
