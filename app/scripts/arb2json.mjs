// Переводы общие с Flutter-версией: ARB → JSON для vue-i18n.
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";

const source = new URL("../../lib/l10n/", import.meta.url);
const target = new URL("../src/i18n/locales/", import.meta.url);
mkdirSync(target, { recursive: true });
for (const file of readdirSync(source)) {
  const language = /^app_(\w+)\.arb$/.exec(file)?.[1];
  if (!language) continue;
  const arb = JSON.parse(readFileSync(new URL(file, source)));
  // Ключи с «@» — служебные описания подстановок.
  const messages = Object.fromEntries(Object.entries(arb).filter(([key]) => !key.startsWith("@")));
  writeFileSync(new URL(`${language}.json`, target), JSON.stringify(messages));
}
