// All player-facing text comes from a language file (CLAUDE.md: game texts in English, in language files).
import en from "./en.json";

export type TextKey = keyof typeof en;

/** Looks up `key` and replaces `{name}` placeholders with `params`. */
export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return en[key].replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}
