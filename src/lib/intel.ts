// Display text for enemy contacts. No game rules here (architecture rule 3).
import { t } from "./i18n";
import type { ContactEntry, Reliability } from "./types";

export function strengthText(strength: number | null): string {
  if (strength === null) return t("strength.unknown");
  return strength === 1 ? t("strength.one") : t("strength.known", { n: strength });
}

export function reliabilityText(reliability: Reliability): string {
  return t(`reliability.${reliability}`);
}

export function sourceText(contact: ContactEntry): string {
  return contact.source.type === "informant"
    ? t("source.informant")
    : t("source.squad", { callsign: contact.source.callsign });
}
