// Radio and plan texts. Display only, no game rules (architecture rule 3).
import { gridRef } from "./format";
import { has, t, tm, type TextKey } from "./i18n";
import { reliabilityText, strengthText } from "./intel";
import type { Action, Codeword, Command, Gap, Report, ReportKind, Tone } from "./types";

/** Stands in for a part of a report lost to interference. */
export const BLANK = "▒▒▒";

export function wordText(word: Codeword): string {
  return t(`word.${word}`);
}

export function actionText(action: Action): string {
  switch (action.type) {
    case "halt":
      return t("action.halt");
    case "resume":
      return t("action.resume");
    case "set_route":
      return t("action.set_route", { points: action.data.map((w) => w.name).join(", ") });
    case "secure":
      return t("action.secure", { building: action.data });
    case "subdue":
      return t("action.subdue", { id: `C${action.data}` });
    case "report":
      return t("action.report");
  }
}

export function orderText(command: Command): string {
  if (command.type === "codeword") return t("order.codeword", { word: wordText(command.word) });
  if (command.type === "withdraw") return t("order.withdraw");
  const action = actionText(command.action);
  return command.on
    ? t("order.on", { to: command.to, word: wordText(command.on), action })
    : t("order.plain", { to: command.to, action });
}

function personsText(persons: number | null): string {
  if (persons === null) return t("building.persons_unknown");
  return persons === 1 ? t("building.person") : t("building.persons", { n: persons });
}

function armedText(armed: boolean | null): string {
  if (armed === null) return t("building.armed_unknown");
  return armed ? t("building.armed") : t("building.unarmed");
}

export function buildingText(persons: number | null, armed: boolean | null): string {
  return `${personsText(persons)}, ${armedText(armed)}`;
}

/** A report as Control heard it: in the sender's tone, with lost parts blanked. */
export function heardText(report: Report): string {
  return reportText(report.kind, report.gaps, report.tone);
}

/** The text for `key`, or its tense/shaken variant if the language file has one. */
function toned(key: TextKey, tone: Tone, params: Record<string, string | number> = {}): string {
  const variant = `${key}.${tone}`;
  return t(tone !== "calm" && has(variant) ? variant : key, params);
}

export function reportText(kind: ReportKind, gaps: Gap[] = [], tone: Tone = "calm"): string {
  const lost = (g: Gap) => gaps.includes(g) || gaps.includes("all");
  const name = (n: string) => (lost("name") ? BLANK : n);
  const pos = (p: { x: number; y: number }) => (lost("position") ? BLANK : gridRef(p));
  switch (kind.type) {
    case "acknowledged":
      return kind.data.on
        ? toned("ack.on", tone, { word: wordText(kind.data.on) })
        : toned(`ack.${kind.data.action}`, tone);
    case "codeword_received":
      return toned("report.codeword", tone, { word: wordText(kind.data) });
    case "waypoint_reached":
      return toned("report.waypoint_reached", tone, { waypoint: name(kind.data.waypoint), pos: pos(kind.data.pos) });
    case "position":
      return toned("report.position", tone, { pos: pos(kind.data) });
    case "route_complete":
      return toned("report.route_complete", tone);
    case "contact":
      return toned("report.contact", tone, {
        id: `C${kind.data.contact}`,
        strength: lost("strength") ? BLANK : strengthText(kind.data.strength),
        pos: pos(kind.data.pos),
        reliability: reliabilityText(kind.data.reliability),
      });
    case "contact_lost":
      return t("report.contact_lost", { id: `C${kind.data.contact}` });
    case "on_contact":
      return t(`report.on_contact.${kind.data.rule}`, {
        id: `C${kind.data.contact}`,
        waypoint: kind.data.retreat_to?.name ?? "",
      });
    case "phase_line":
      return t("report.phase_line", { line: name(kind.data.line) });
    case "building":
      return toned("report.building", tone, {
        building: kind.data.building,
        persons: lost("persons") ? BLANK : personsText(kind.data.persons),
        armed: lost("armed") ? BLANK : armedText(kind.data.armed),
        reliability: reliabilityText(kind.data.reliability),
      });
    case "compromised":
      return toned("report.compromised", tone);
    case "objective_secured":
      return tm("report.objective_secured", { building: name(kind.data.building) });
    case "objective_not_found":
      return t("report.objective_not_found", { building: name(kind.data.building) });
    case "secure_failed":
      return t(`report.secure_failed.${kind.data.reason}`, { building: name(kind.data.building) });
    case "subdued":
      return toned("report.subdued", tone, { id: `C${kind.data.contact}`, n: kind.data.detained });
    case "subdue_failed":
      return toned(`report.subdue_failed.${kind.data.reason}`, tone, { id: `C${kind.data.contact}` });
    case "detainees_secured":
      return toned("report.detainees_secured", tone, { id: `C${kind.data.contact}` });
    case "drone_launched":
      return t("report.drone_launched");
    case "drone_returning":
      return t("report.drone_returning");
    case "drone_landed":
      return t("report.drone_landed");
    case "drone_unavailable":
      return t("report.drone_unavailable");
    case "say_again":
      return toned("report.say_again", tone);
    case "confirm_order":
      return toned("report.confirm_order", tone, { action: t(`cmd.${kind.data.action === "set_route" ? "advance" : kind.data.action}`) });
    case "sitrep":
      return toned(`report.sitrep.${kind.data.moving ? "moving" : "static"}`, tone, { pos: pos(kind.data.pos) }) +
        (kind.data.escorting ? ` ${tm("report.sitrep.escorting")}` : "");
    case "taking_cover":
      return toned("report.taking_cover", tone, { id: `C${kind.data.contact}` });
    case "moving_on":
      return t("report.moving_on");
    case "unreadable":
      return t("report.unreadable");
    case "under_fire":
      return kind.data.contact === null
        ? toned("report.under_fire", tone)
        : toned("report.under_fire_from", tone, { id: `C${kind.data.contact}` });
    case "casualties":
      return toned("report.casualties", tone, { n: kind.data.strength });
    case "falling_back":
      return toned("report.falling_back", tone, { n: kind.data.strength });
    case "out_of_action":
      return toned("report.out_of_action", tone);
    case "enemy_broken":
      return toned("report.enemy_broken", tone, { id: `C${kind.data.contact}` });
    case "enemy_destroyed":
      return toned("report.enemy_destroyed", tone, { id: `C${kind.data.contact}` });
    case "sector_clear":
      return toned("report.sector_clear", tone);
  }
}

/** Reports that need the player's attention, shown in a warning colour. */
export function isAlert(kind: ReportKind): boolean {
  return (
    kind.type === "compromised" ||
    kind.type === "objective_not_found" ||
    kind.type === "secure_failed" ||
    kind.type === "subdue_failed" ||
    kind.type === "drone_returning" ||
    kind.type === "say_again" ||
    kind.type === "confirm_order" ||
    kind.type === "taking_cover" ||
    kind.type === "under_fire" ||
    kind.type === "casualties" ||
    kind.type === "falling_back" ||
    kind.type === "out_of_action"
  );
}
