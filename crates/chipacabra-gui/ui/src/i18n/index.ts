import { createSignal, flush } from "solid-js";

import en from "./en";
import ru from "./ru";
import zh from "./zh";

export type Locale = "en" | "ru" | "zh";
export type LanguagePreference = "system" | Locale;
export type MessageParams = Record<string, string | number>;

export type TextMessage = {
  key: string;
  params?: Record<string, string>;
  fallback: string;
};

export type TranslationKey = keyof typeof en;

const catalogs: Record<Locale, Record<TranslationKey, string>> = {
  en,
  ru: ru as Record<TranslationKey, string>,
  zh: zh as Record<TranslationKey, string>,
};

export const SUPPORTED_LOCALES: readonly Locale[] = ["en", "ru", "zh"];
export const LANGUAGE_STORAGE_KEY = "chipacabra.language";

export function localeNativeName(locale: Locale): string {
  switch (locale) {
    case "en":
      return "English";
    case "ru":
      return "Русский";
    case "zh":
      return "简体中文";
  }
}

export function normalizeLocale(tag: string | null | undefined): Locale | null {
  if (!tag) return null;
  const primary = tag.trim().toLowerCase().replace(/_/g, "-").split("-")[0];
  if (primary === "en") return "en";
  if (primary === "ru") return "ru";
  if (primary === "zh") return "zh";
  return null;
}

export function browserLocale(): string {
  try {
    if (typeof navigator !== "undefined" && navigator.language) return navigator.language;
  } catch {
    // Restricted environments may not expose navigator.language.
  }
  return "en";
}

export function resolveLocale(
  preference: LanguagePreference,
  systemLocale: string | null | undefined,
): Locale {
  if (preference !== "system") return preference;
  return normalizeLocale(systemLocale) ?? "en";
}

export function readStoredLanguagePreference(): LanguagePreference {
  try {
    const saved = localStorage.getItem(LANGUAGE_STORAGE_KEY);
    if (saved === "system" || saved === "en" || saved === "ru" || saved === "zh") return saved;
  } catch {
    // Storage may be unavailable in restricted environments.
  }
  return "system";
}

function applyDocumentLanguage(locale: Locale) {
  try {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale === "zh" ? "zh-CN" : locale;
    }
  } catch {
    // Ignore environments without a document element.
  }
}

const initialSystemLocale = browserLocale();
const initialPreference = readStoredLanguagePreference();

const [preferenceSignal, setPreferenceSignal] = createSignal<LanguagePreference>(initialPreference);
const [systemLocaleSignal, setSystemLocaleSignal] = createSignal<string>(initialSystemLocale);
const [localeSignal, setLocaleSignal] = createSignal<Locale>(
  resolveLocale(initialPreference, initialSystemLocale),
);

applyDocumentLanguage(localeSignal());

/** Applies the system locale reported by the host before the first render. */
export function initI18n(systemLocale: string | null | undefined): void {
  const tag = systemLocale?.trim() || browserLocale();
  setSystemLocaleSignal(tag);
  const resolved = resolveLocale(preferenceSignal(), tag);
  setLocaleSignal(resolved);
  applyDocumentLanguage(resolved);
  flush();
}

/** Reactive UI locale. */
export function locale(): Locale {
  return localeSignal();
}

/** Reactive language preference, including the default `system` mode. */
export function languagePreference(): LanguagePreference {
  return preferenceSignal();
}

/** Raw system locale tag reported by the host. */
export function systemLocaleTag(): string {
  return systemLocaleSignal();
}

/** Supported system locale, or `null` when the system locale falls back to English. */
export function normalizedSystemLocale(): Locale | null {
  return normalizeLocale(systemLocaleSignal());
}

export function setLanguagePreference(preference: LanguagePreference): void {
  setPreferenceSignal(preference);
  try {
    localStorage.setItem(LANGUAGE_STORAGE_KEY, preference);
  } catch {
    // Ignore storage write failures.
  }
  const resolved = resolveLocale(preference, systemLocaleSignal());
  setLocaleSignal(resolved);
  applyDocumentLanguage(resolved);
  flush();
}

function interpolate(template: string, params?: MessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

export function hasTranslation(key: string): boolean {
  return Object.prototype.hasOwnProperty.call(en, key);
}

export function t(key: TranslationKey, params?: MessageParams): string {
  const current = localeSignal();
  const template = catalogs[current][key] ?? catalogs.en[key] ?? key;
  return interpolate(template, params);
}

/** Selects a plural form from `<base>.one/few/many/other` keys. */
export function plural(count: number, base: string, params?: MessageParams): string {
  const current = localeSignal();
  const category = new Intl.PluralRules(current).select(count);
  const candidates = [`${base}.${category}`, `${base}.other`];
  for (const candidate of candidates) {
    if (hasTranslation(candidate)) {
      const key = candidate as TranslationKey;
      const template = catalogs[current][key] ?? catalogs.en[key];
      if (template !== undefined) {
        return interpolate(template, { count, ...params });
      }
    }
  }
  return String(count);
}

/** Translates a structured message from the backend, falling back to its English text. */
export function tMessage(message: TextMessage | null | undefined, fallback = ""): string {
  if (!message) return fallback;
  if (hasTranslation(message.key)) {
    return t(message.key as TranslationKey, message.params);
  }
  return message.fallback || fallback;
}

/** Builds a structured frontend message that re-renders when the language changes. */
export function message(key: TranslationKey, params?: MessageParams): TextMessage {
  const stringParams = params
    ? Object.fromEntries(Object.entries(params).map(([name, value]) => [name, String(value)]))
    : undefined;
  return {
    key,
    params: stringParams,
    fallback: interpolate(en[key], params),
  };
}

/** Test hook restoring the initial preference after localStorage is cleared. */
export function resetI18nForTests(systemLocale?: string | null): void {
  initI18n(systemLocale ?? browserLocale());
  const stored = readStoredLanguagePreference();
  setPreferenceSignal(stored);
  const resolved = resolveLocale(stored, systemLocaleSignal());
  setLocaleSignal(resolved);
  applyDocumentLanguage(resolved);
  flush();
}
