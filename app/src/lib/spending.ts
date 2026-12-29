// What tasks of a folder may cost, in the order of the list. A function, so that it follows the language.
import type { SpendingMode } from "./api";
import { t } from "./i18n.ts";

export function spendingModes(): { value: SpendingMode; label: string }[] {
  return [
    { value: "automatic", label: t("Automatic cost", "Biaya otomatis") },
    { value: "subscription_only", label: t("Subscription only", "Hanya langganan") },
    { value: "known_cost_only", label: t("Known cost only", "Hanya biaya yang diketahui") },
    { value: "ask_before_paid", label: t("Ask before paid work", "Tanya sebelum memakai API berbayar") },
  ];
}
