// All player-facing text comes from a language file (CLAUDE.md: game texts in English, in language files).
import en from "./en.json";

export type TextKey = keyof typeof en;

/**
 * Looks up `key` and replaces `{name}` placeholders with `params`.
 * `{name:one|other}` picks a word by number: `one` if the value is 1, else `other`.
 */
export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return en[key].replace(
    /\{(\w+)(?::([^|}]*)\|([^}]*))?\}/g,
    (match, name: string, one: string | undefined, other: string | undefined) => {
      if (!(name in params)) return match;
      if (one === undefined || other === undefined) return String(params[name]);
      return Number(params[name]) === 1 ? one : other;
    },
  );
}

/** Whether a key built at run time (e.g. from a mission's text key) exists. */
export function has(key: string): key is TextKey {
  return key in en;
}

/** Text key of the open mission: its own wording wins over the generic one. */
let missionKey: string | null = null;

export function setMissionKey(key: string | null): void {
  missionKey = key;
}

/**
 * Like `t`, but the open mission may word it its own way:
 * `mission.<text key>.<key>` if the language file has it (e.g. the training
 * calls its objective a dummy, not the engineer).
 */
export function tm(key: TextKey, params: Record<string, string | number> = {}): string {
  const own = `mission.${missionKey}.${key}`;
  return missionKey && has(own) ? t(own, params) : t(key, params);
}
