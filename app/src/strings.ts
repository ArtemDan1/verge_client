// Строки интерфейса. Переводы появятся на этапе 2.
export const t = {
  home: "Главная",
  settings: "Настройки",
  logs: "Логи",
  connections: "Соединения",
  routing: "Маршрутизация",
  about: "О приложении",
  later: "Этот раздел переедет на следующем этапе.",

  connected: "Подключено",
  connecting: "Подключение…",
  notConnected: "Не подключено",
  connect: "Подключить",
  disconnect: "Отключить",
  chooseServerBelow: "Выберите сервер ниже",
  kindProxy: "Прокси",
  tunLater: "TUN появится на следующем этапе",
  routingRules: "Правила маршрутизации",
  time: "Время",
  latency: "Задержка",

  servers: "Серверы",
  noSubscriptions: "Нет подписок",
  noServers: "В подписке нет серверов",
  active: "активен",
  columnServer: "Сервер",
  columnProtocol: "Протокол",
  columnEngine: "Движок",
  xrayFailed: "Xray не поднялся, работаем на sing-box",
  engineManual: "Движок выбран вручную",
  engineAuto: "Движок выбран автоматически",

  refresh: "Обновить",
  refreshSubscriptions: "Обновить подписки",
  subscriptionsUpdated: "Подписки обновлены",
  refreshFailed: (names: string) => `Не удалось обновить: ${names}`,
  copyLink: "Скопировать ссылку",
  linkCopied: "Ссылка подписки скопирована",
  accountPage: "Личный кабинет",
  support: "Поддержка",
  delete: "Удалить",
  profileMenu: "Действия с подпиской",

  addSubscription: "Добавить подписку",
  addSubscriptionDescription: "Ссылка на подписку или ссылки серверов",
  pasteHint: "Ссылка уже в буфере обмена? Вставьте одной кнопкой.",
  paste: "Вставить",
  or: "или",
  urlHint: "https://…",
  cancel: "Отмена",
  add: "Добавить",
  emptyLink: "Введите ссылку",
  clipboardEmpty: "Буфер обмена пуст",
  profile: "Профиль",

  servers_count: (n: number) => {
    const tens = n % 100;
    const one = n % 10;
    const word = one === 1 && tens !== 11 ? "сервер" : one >= 2 && one <= 4 && (tens < 12 || tens > 14) ? "сервера" : "серверов";
    return `${n} ${word}`;
  },
  validUntil: (date: string) => `до ${date}`,
  usedNoLimit: (used: string) => `израсходовано ${used}`,
  usedOfTotal: (used: string, total: string) => `${used} из ${total}`,
  left: (left: string) => `осталось ${left}`,
};
