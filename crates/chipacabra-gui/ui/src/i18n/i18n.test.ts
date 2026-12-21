import { afterEach, describe, expect, it, vi } from "vitest";

import en from "./en";
import {
  LANGUAGE_STORAGE_KEY,
  browserLocale,
  hasTranslation,
  initI18n,
  languagePreference,
  locale,
  localeNativeName,
  message,
  normalizeLocale,
  normalizedSystemLocale,
  plural,
  readStoredLanguagePreference,
  resetI18nForTests,
  resolveLocale,
  setLanguagePreference,
  systemLocaleTag,
  t,
  tMessage,
} from "./index";
import ru from "./ru";
import zh from "./zh";

describe("i18n", () => {
  afterEach(() => {
    localStorage.clear();
    resetI18nForTests("en-US");
    vi.restoreAllMocks();
  });

  it("keeps every locale catalog in sync with the English keys", () => {
    const keys = Object.keys(en).sort();
    expect(Object.keys(ru).sort()).toEqual(keys);
    expect(Object.keys(zh).sort()).toEqual(keys);
    for (const key of keys) {
      expect(en[key as keyof typeof en].length).toBeGreaterThan(0);
      expect(ru[key as keyof typeof ru].length).toBeGreaterThan(0);
      expect(zh[key as keyof typeof zh].length).toBeGreaterThan(0);
    }
  });

  it("falls back to English when navigator.language is missing", () => {
    vi.spyOn(window.navigator, "language", "get").mockReturnValue("");
    expect(browserLocale()).toBe("en");
  });

  it("normalizes and resolves locales with English fallback", () => {
    expect(normalizeLocale("ru-RU")).toBe("ru");
    expect(normalizeLocale("ru_RU")).toBe("ru");
    expect(normalizeLocale("zh-Hans-CN")).toBe("zh");
    expect(normalizeLocale("en-US")).toBe("en");
    expect(normalizeLocale("de-DE")).toBeNull();
    expect(normalizeLocale(null)).toBeNull();
    expect(normalizeLocale("")).toBeNull();

    expect(resolveLocale("system", "ru-RU")).toBe("ru");
    expect(resolveLocale("system", "zh-CN")).toBe("zh");
    expect(resolveLocale("system", "de-DE")).toBe("en");
    expect(resolveLocale("zh", "ru-RU")).toBe("zh");
    expect(localeNativeName("en")).toBe("English");
    expect(localeNativeName("ru")).toBe("Русский");
    expect(localeNativeName("zh")).toBe("简体中文");
  });

  it("reads and validates the stored preference", () => {
    expect(readStoredLanguagePreference()).toBe("system");
    localStorage.setItem(LANGUAGE_STORAGE_KEY, "ru");
    expect(readStoredLanguagePreference()).toBe("ru");
    localStorage.setItem(LANGUAGE_STORAGE_KEY, "zh");
    expect(readStoredLanguagePreference()).toBe("zh");
    localStorage.setItem(LANGUAGE_STORAGE_KEY, "en");
    expect(readStoredLanguagePreference()).toBe("en");
    localStorage.setItem(LANGUAGE_STORAGE_KEY, "invalid");
    expect(readStoredLanguagePreference()).toBe("system");

    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(readStoredLanguagePreference()).toBe("system");
  });

  it("initializes from the system locale and updates the document language", () => {
    initI18n("ru-RU");
    expect(systemLocaleTag()).toBe("ru-RU");
    expect(normalizedSystemLocale()).toBe("ru");
    expect(locale()).toBe("ru");
    expect(document.documentElement.lang).toBe("ru");
    expect(t("nav.updates")).toBe("Обновления");

    initI18n("zh-Hans-CN");
    expect(locale()).toBe("zh");
    expect(document.documentElement.lang).toBe("zh-CN");
    expect(t("nav.updates")).toBe("更新");

    initI18n("de-DE");
    expect(locale()).toBe("en");
    expect(document.documentElement.lang).toBe("en");
    expect(t("nav.updates")).toBe("Updates");

    initI18n(null);
    expect(systemLocaleTag()).toBe(browserLocale());
  });

  it("switches, persists and restores the language preference", () => {
    initI18n("en-US");
    expect(languagePreference()).toBe("system");
    setLanguagePreference("ru");
    expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe("ru");
    expect(languagePreference()).toBe("ru");
    expect(locale()).toBe("ru");
    expect(t("nav.settings")).toBe("Настройки");

    setLanguagePreference("zh");
    expect(locale()).toBe("zh");
    expect(t("nav.settings")).toBe("设置");

    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(() => setLanguagePreference("system")).not.toThrow();
    expect(locale()).toBe("en");
    expect(languagePreference()).toBe("system");

    localStorage.clear();
    resetI18nForTests("ru-RU");
    expect(languagePreference()).toBe("system");
    expect(locale()).toBe("ru");
  });

  it("interpolates parameters and detects missing translations", () => {
    initI18n("en-US");
    expect(t("toolbar.providerTitle", { provider: "brew" })).toBe("Provider: brew");
    expect(t("toolbar.providerTitle", {})).toBe("Provider: {provider}");
    expect(hasTranslation("nav.updates")).toBe(true);
    expect(hasTranslation("missing.key")).toBe(false);
    expect(t("nav.updates")).toBe("Updates");
  });

  it("translates structured backend messages and falls back to English", () => {
    initI18n("ru-RU");
    const messageValue = {
      key: "progress.stage.checkingProvider",
      params: { provider: "brew" },
      fallback: "Checking brew",
    };
    expect(tMessage(messageValue)).toBe("Проверка brew");
    expect(tMessage(null)).toBe("");
    expect(tMessage({ key: "unknown.key", fallback: "raw detail" })).toBe("raw detail");
    expect(tMessage({ key: "unknown.key", fallback: "" }, "fallback")).toBe("fallback");

    const built = message("activity.skippedDetail", { version: "2.0" });
    expect(built).toEqual({
      key: "activity.skippedDetail",
      params: { version: "2.0" },
      fallback: "Skipped 2.0",
    });
    expect(tMessage(built)).toBe("Пропущено 2.0");
    const plain = message("activity.updated");
    expect(plain.params).toBeUndefined();
    expect(tMessage(plain)).toBe("Обновлено");
  });

  it("selects plural forms for English, Russian and Chinese", () => {
    initI18n("en-US");
    expect(plural(1, "status.updatesAvailable")).toBe("1 update available");
    expect(plural(3, "status.updatesAvailable")).toBe("3 updates available");
    expect(plural(1, "unknown.base")).toBe("1");

    initI18n("ru-RU");
    expect(plural(1, "status.updatesAvailable")).toBe("доступно 1 обновление");
    expect(plural(2, "status.updatesAvailable")).toBe("доступно 2 обновления");
    expect(plural(5, "status.updatesAvailable")).toBe("доступно 5 обновлений");
    expect(plural(21, "status.updatesAvailable")).toBe("доступно 21 обновление");

    initI18n("zh-CN");
    expect(plural(1, "status.updatesAvailable")).toBe("有 1 个可用更新");
    expect(plural(5, "status.updatesAvailable")).toBe("有 5 个可用更新");
  });
});
