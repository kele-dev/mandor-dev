// What tasks of a folder may cost, in the order of the list. A function, so that it follows the language.
import type { SpendingMode } from "./api";
import { t } from "./i18n.ts";

/** `short` stands in a bar, where the label of the list has no room. */
export function spendingModes(): { value: SpendingMode; label: string; short?: string }[] {
  return [
    { value: "automatic", label: t("Automatic cost", "Biaya otomatis") },
    { value: "subscription_only", label: t("Subscription only", "Hanya langganan") },
    { value: "known_cost_only", label: t("Known cost only", "Hanya biaya yang diketahui"), short: t("Known cost only", "Biaya diketahui saja") },
    { value: "ask_before_paid", label: t("Ask before paid work", "Tanya sebelum memakai API berbayar"), short: t("Ask before paid work", "Tanya sebelum bayar") },
  ];
}
