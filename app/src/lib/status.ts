import { t } from "@/i18n";
import type { Status } from "@/stores/app";

/** Подпись и цвета статуса — для героя и шапки мини-окна. */
export function statusLook(status: Status) {
  if (status === "connected") return { card: "bg-success-soft border-success-border", title: "text-success-text", text: t("connected") };
  if (status === "connecting") return { card: "bg-warning-soft border-warning-border", title: "text-warning-text", text: t("connecting") };
  return { card: "bg-surface-header border-panel-border", title: "text-foreground", text: t("notConnected") };
}
