// Radio and plan texts. Display only, no game rules (architecture rule 3).
import { gridRef } from "./format";
import { t } from "./i18n";
import { reliabilityText, strengthText } from "./intel";
import type { Action, Codeword, Command, ReportKind } from "./types";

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
  }
}

export function orderText(command: Command): string {
  if (command.type === "codeword") return t("order.codeword", { word: wordText(command.word) });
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

export function reportText(kind: ReportKind): string {
  switch (kind.type) {
    case "acknowledged":
      return kind.data.on ? t("ack.on", { word: wordText(kind.data.on) }) : t(`ack.${kind.data.action}`);
    case "codeword_received":
      return t("report.codeword", { word: wordText(kind.data) });
    case "waypoint_reached":
      return t("report.waypoint_reached", { waypoint: kind.data.waypoint, pos: gridRef(kind.data.pos) });
    case "position":
      return t("report.position", { pos: gridRef(kind.data) });
    case "route_complete":
      return t("report.route_complete");
    case "contact":
      return t("report.contact", {
        id: `C${kind.data.contact}`,
        strength: strengthText(kind.data.strength),
        pos: gridRef(kind.data.pos),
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
      return t("report.phase_line", { line: kind.data.line });
    case "building":
      return t("report.building", {
        building: kind.data.building,
        persons: personsText(kind.data.persons),
        armed: armedText(kind.data.armed),
        reliability: reliabilityText(kind.data.reliability),
      });
    case "compromised":
      return t("report.compromised");
    case "objective_secured":
      return t("report.objective_secured", { building: kind.data.building });
    case "objective_not_found":
      return t("report.objective_not_found", { building: kind.data.building });
    case "secure_failed":
      return t(`report.secure_failed.${kind.data.reason}`, { building: kind.data.building });
    case "drone_launched":
      return t("report.drone_launched");
    case "drone_returning":
      return t("report.drone_returning");
    case "drone_landed":
      return t("report.drone_landed");
    case "drone_unavailable":
      return t("report.drone_unavailable");
  }
}

/** Reports that need the player's attention, shown in a warning colour. */
export function isAlert(kind: ReportKind): boolean {
  return (
    kind.type === "compromised" ||
    kind.type === "objective_not_found" ||
    kind.type === "secure_failed" ||
    kind.type === "drone_returning"
  );
}
