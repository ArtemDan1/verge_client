import { t, type Key } from "@/i18n";
import type { RoutingProfile, RoutingRule } from "@/stores/app";

// Имя встроенного набора — на языке интерфейса: в состоянии лежит то, с каким
// его когда-то засеяли.
const presets: Record<string, Key> = {
  "preset-all-proxy": "presetAllProxy",
  "preset-bypass-ru": "presetBypassRu",
  "preset-block-ads": "presetBlockAds",
};

export const routingName = (p: RoutingProfile) => (p.isBuiltIn && presets[p.id] ? t(presets[p.id]) : p.name);

/** Geo-категории в порядке показа; бренды подписываются как есть. */
const geoLabels: Record<string, Key | { brand: string }> = {
  "geosite-category-ru": "geoRuSites",
  "geoip-ru": "geoRuIp",
  "geosite-category-ads-all": "geoAds",
  "geosite-private": "geoPrivate",
  "geosite-google": { brand: "Google" },
  "geosite-telegram": { brand: "Telegram" },
  "geosite-youtube": { brand: "YouTube" },
  "geosite-netflix": { brand: "Netflix" },
  "geosite-openai": { brand: "OpenAI / ChatGPT" },
  "geosite-spotify": { brand: "Spotify" },
  "geosite-meta": { brand: "Meta (FB/Instagram)" },
  "geosite-twitter": { brand: "Twitter / X" },
  "geosite-discord": { brand: "Discord" },
  "geosite-category-porn": "geoAdult",
  "geoip-cn": "geoCnIp",
  "geosite-cn": "geoCnSites",
};

export const geoTags = Object.keys(geoLabels);

export function geoLabel(tag: string): string {
  const label = geoLabels[tag];
  if (!label) return tag;
  return typeof label === "string" ? t(label) : label.brand;
}

export const ruleLabel = (r: RoutingRule) => (r.kind === "geo" ? geoLabel(r.value) : r.value);

/** Всё, что похоже на адрес или CIDR, — IP, остальное — домен. */
export const textRule = (value: string): RoutingRule => ({
  kind: value.includes("/") || /^\d+\./.test(value) ? "ip" : "domain",
  value,
});

export function ago(iso: string): string {
  const minutes = Math.floor((Date.now() - Date.parse(iso)) / 60000);
  if (minutes < 1) return t("justNow");
  if (minutes < 60) return t("minutesAgo", { n: minutes });
  if (minutes < 60 * 24) return t("hoursAgo", { n: Math.floor(minutes / 60) });
  return t("daysAgo", { n: Math.floor(minutes / 60 / 24) });
}
