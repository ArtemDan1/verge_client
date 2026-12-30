// Запись сочетания в окне; разбор и регистрация — в ядре (hotkey.rs).

/** Имя клавиши по её физическому положению: раскладка не влияет. */
export function keyName(code: string): string | null {
  const match = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-2]))|(Space))$/.exec(code);
  return match ? (match[1] ?? match[2] ?? match[3] ?? match[4]) : null;
}

/** Без Ctrl/Alt/Cmd перехватывался бы обычный ввод; F-клавиши для набора не нужны. */
export function hotkeyOf(e: KeyboardEvent): { value: string; valid: boolean } | null {
  const key = keyName(e.code);
  if (!key) return null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.metaKey && "meta"].filter(Boolean);
  return { value: [...mods, key].join("+"), valid: e.ctrlKey || e.altKey || e.metaKey || /^F\d/.test(key) };
}

/** Подпись в привычной для платформы записи. */
export function hotkeyLabel(value: string, mac: boolean): string {
  const names: Record<string, string> = mac ? { ctrl: "⌃", alt: "⌥", shift: "⇧", meta: "⌘" } : { ctrl: "Ctrl", alt: "Alt", shift: "Shift", meta: "Win" };
  return value.split("+").map((part) => names[part] ?? part).join(mac ? "" : "+");
}
