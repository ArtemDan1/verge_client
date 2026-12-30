import IntlMessageFormat from "intl-messageformat";
import { computed } from "vue";
import { createI18n, type MessageCompiler, type MessageContext } from "vue-i18n";
import en from "./locales/en.json";

export type Key = keyof typeof en;

/** Сообщение ядра: ключ и подстановки. */
export interface Msg {
  key: Key;
  args: Record<string, string>;
}

/** Языки селектора настроек: код → самоназвание, в порядке показа. */
export const languages = {
  en: "English",
  ru: "Русский",
  zh: "简体中文",
  fa: "فارسی",
  ar: "العربية",
  tr: "Türkçe",
  es: "Español",
  pt: "Português",
  de: "Deutsch",
  fr: "Français",
};

const files = import.meta.glob<Record<string, string>>("./locales/*.json", { eager: true, import: "default" });
const messages = Object.fromEntries(Object.keys(languages).map((code) => [code, files[`./locales/${code}.json`]]));

// ARB — это ICU: плюралы своим синтаксисом vue-i18n не разобрать.
const messageCompiler: MessageCompiler = (message, { locale }) => {
  const format = new IntlMessageFormat(message as string, locale, undefined, { ignoreTag: true });
  return (context: MessageContext) => format.format(context.values) as string;
};

const i18n = createI18n({ legacy: false, locale: "en", fallbackLocale: "en", messages, messageCompiler });

export const t = (key: Key, args: Record<string, unknown> = {}): string => i18n.global.t(key, args);

/** Ошибка команды: сообщение ядра или строка от самого Tauri. */
export function errorText(error: unknown): string {
  const message = error as Msg;
  return message?.key ? t(message.key, message.args) : String(error);
}

export const locale = i18n.global.locale;
export const rtl = computed(() => locale.value === "ar" || locale.value === "fa");

/** Код из настроек; `system` — первый знакомый язык ОС, иначе английский. */
export function setLanguage(setting: string) {
  const known = (code: string) => code in languages;
  const system = navigator.languages.map((l) => l.split("-")[0]).find(known);
  locale.value = (known(setting) ? setting : (system ?? "en")) as typeof locale.value;
  document.documentElement.lang = locale.value;
  document.documentElement.dir = rtl.value ? "rtl" : "ltr";
}

export default i18n;
