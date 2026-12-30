import { t } from "@/i18n";

const units = ["unitB", "unitKB", "unitMB", "unitGB", "unitTB"] as const;

/** Байты без дробной части, начиная с KB — один знак. */
export function formatBytes(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${unit === 0 ? Math.trunc(value) : value.toFixed(1)} ${t(units[unit])}`;
}

export const formatSpeed = (bytesPerSecond: number) => `${formatBytes(bytesPerSecond)}/s`;

/** дд.мм.гггг — как в Dart-версии, на всех языках. */
export function formatDate(ms: number): string {
  const date = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(date.getDate())}.${pad(date.getMonth() + 1)}.${date.getFullYear()}`;
}

/** H:MM:SS, часы без ведущего нуля. */
export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${Math.floor(total / 3600)}:${pad(Math.floor((total % 3600) / 60))}:${pad(total % 60)}`;
}

/**
 * Код страны из флага в начале имени и имя без флага. Флаг выносится в чип:
 * на Windows своих глифов флагов нет.
 */
export function splitCountryFlag(name: string): { code: string | null; name: string } {
  const flag = /^\s*([\u{1F1E6}-\u{1F1FF}])([\u{1F1E6}-\u{1F1FF}])/u.exec(name);
  if (!flag) return { code: null, name };
  const code = String.fromCharCode(...[flag[1], flag[2]].map((c) => c.codePointAt(0)! - 0x1f1e6 + 65));
  return { code, name: name.slice(flag[0].length).trim() || name };
}

/** Имя профиля из ссылки: фрагмент после `#`, иначе хост, иначе `fallback`. */
export function deriveProfileName(link: string, fallback: string): string {
  const first = link.trim().split("\n")[0].trim();
  const hash = first.lastIndexOf("#");
  if (hash >= 0 && hash < first.length - 1) {
    try {
      const fragment = decodeURIComponent(first.slice(hash + 1)).trim();
      if (fragment) return fragment;
    } catch {
      // Битое %-кодирование — берём хост.
    }
  }
  // Не URL.parse: его нет в WebKit до Safari 18.
  try {
    return new URL(first).hostname || fallback;
  } catch {
    return fallback;
  }
}
