import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ICON_COLOR_STORAGE_KEY,
  THEME_STORAGE_KEY,
  applyTheme,
  cliCommandForUpdate,
  compactPath,
  displayVersion,
  firstErrorLine,
  formatBytes,
  formatElapsed,
  formatInstallStage,
  formatResetTime,
  formatSpeed,
  initials,
  installProgressFraction,
  isEffectiveDarkTheme,
  isElevationCancelled,
  isLinuxPlatform,
  isPendingReboot,
  keyOf,
  leftoverGroupTitle,
  matchesNameOrPackage,
  leftoverKindLabel,
  leftoverRiskLabel,
  normalizeIconColor,
  packageKey,
  pathOverlaps,
  normalizeFsPath,
  providerChipClass,
  providerFamilyClass,
  providerLabel,
  readStoredIconColor,
  readStoredTheme,
  requiresRestart,
  storeIconColor,
  tileColor,
  upToDateEntry,
  upToDateKeyOf,
  versionBump,
  wslManagers,
} from "./utils";
import type { UpdateView } from "./types";

const sampleUpdate = (overrides: Partial<UpdateView> = {}): UpdateView => ({
  package: "ZedIndustries.Zed",
  provider: "winget",
  name: "Zed",
  version: "1.2.3",
  available: "1.3.0",
  currentReleased: "2026-12-01",
  availableReleased: "2026-12-10",
  ...overrides,
});

describe("utils", () => {
  afterEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    vi.restoreAllMocks();
  });

  it("reads and applies theme modes including storage fallback", () => {
    expect(readStoredTheme()).toBe("system");
    applyTheme("dark");
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(readStoredTheme()).toBe("dark");

    applyTheme("light");
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(readStoredTheme()).toBe("light");

    applyTheme("system");
    expect(document.documentElement.getAttribute("data-theme")).toBeNull();
    expect(readStoredTheme()).toBe("system");

    localStorage.setItem(THEME_STORAGE_KEY, "invalid");
    expect(readStoredTheme()).toBe("system");

    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(readStoredTheme()).toBe("system");
    expect(() => applyTheme("dark")).not.toThrow();
  });

  it("reads, normalizes, and persists icon color presets", () => {
    expect(readStoredIconColor()).toBe("auto");
    expect(normalizeIconColor("monochrome")).toBe("auto");
    expect(normalizeIconColor("unknown")).toBe("auto");

    storeIconColor("coral");
    expect(localStorage.getItem(ICON_COLOR_STORAGE_KEY)).toBe("coral");
    expect(readStoredIconColor()).toBe("coral");

    storeIconColor("auto");
    expect(readStoredIconColor()).toBe("auto");
    expect(isEffectiveDarkTheme("dark")).toBe(true);
    expect(isEffectiveDarkTheme("light")).toBe(false);
    expect(typeof isEffectiveDarkTheme("system")).toBe("boolean");

    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(readStoredIconColor()).toBe("auto");
    expect(() => storeIconColor("blue")).not.toThrow();

    const originalMatchMedia = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      value: () => {
        throw new Error("unavailable");
      },
    });
    expect(isEffectiveDarkTheme("system")).toBe(true);
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      value: originalMatchMedia,
    });
  });

  it("matches search queries by app name or package ID only", () => {
    expect(matchesNameOrPackage("", "Zed", "ZedIndustries.Zed")).toBe(true);
    expect(matchesNameOrPackage("zed", "Zed", "ZedIndustries.Zed")).toBe(true);
    expect(matchesNameOrPackage("industries", "Zed", "ZedIndustries.Zed")).toBe(true);
    expect(matchesNameOrPackage("winget", "Zed", "ZedIndustries.Zed")).toBe(false);
    expect(matchesNameOrPackage("2.0.0", "Zed", "ZedIndustries.Zed")).toBe(false);
    expect(matchesNameOrPackage("zed", "Zed", null)).toBe(true);
  });

  it("compares filesystem paths conservatively", () => {
    expect(normalizeFsPath("/Applications/Zed.app/")).toBe("/applications/zed.app");
    expect(normalizeFsPath("C:\\Program Files\\App\\")).toBe("c:/program files/app");
    expect(pathOverlaps("/Applications/Zed.app", "/Applications/Zed.app/Contents")).toBe(true);
    expect(pathOverlaps("/Applications/Zed.app", "/Applications/Zed2.app")).toBe(false);
    expect(pathOverlaps("", "/Applications/Zed.app")).toBe(false);
  });

  it("formats keys, provider labels, families and WSL managers", () => {
    expect(packageKey({ name: "App", id: "Pub.App", source: "winget" })).toBe("winget:Pub.App");
    expect(keyOf(sampleUpdate())).toBe("winget:ZedIndustries.Zed");
    expect(keyOf(sampleUpdate({ target: "v20" }))).toBe("winget:ZedIndustries.Zed@v20");
    expect(
      keyOf(sampleUpdate({ provider: "wsl", wslDistro: "Ubuntu", manager: "apt", package: "curl" })),
    ).toBe("wsl:Ubuntu:apt:curl");
    expect(
      keyOf(sampleUpdate({ provider: "wsl", wslDistro: "Ubuntu", manager: null, package: "curl" })),
    ).toBe("wsl:Ubuntu::curl");

    expect(upToDateKeyOf({ name: "App", version: "1.0", provider: "brew", key: "k1" })).toBe("k1");
    expect(upToDateKeyOf({ name: "App", version: "1.0", provider: "brew", source: "app" })).toBe(
      "uptodate:brew:app",
    );
    expect(upToDateKeyOf({ name: "App", version: "1.0", provider: "brew" })).toBe(
      "uptodate:brew:App",
    );

    expect(providerLabel(sampleUpdate())).toBe("winget");
    expect(providerLabel(sampleUpdate({ target: "node22" }))).toBe("winget · node22");
    expect(
      providerLabel(sampleUpdate({ provider: "wsl", wslDistro: "Ubuntu", manager: "apt" })),
    ).toBe("WSL Ubuntu · apt");
    expect(
      providerLabel(
        sampleUpdate({ provider: "wsl", wslDistro: "Ubuntu", manager: null, target: "v22" }),
      ),
    ).toBe("WSL Ubuntu · v22");

    expect(providerFamilyClass("wsl")).toBe("fam-wsl");
    expect(providerFamilyClass("github")).toBe("fam-github");
    expect(providerFamilyClass("drivers")).toBe("fam-driver");
    expect(providerFamilyClass("npm")).toBe("fam-ecosystem");
    expect(providerFamilyClass("brew")).toBe("fam-system");
    expect(providerFamilyClass("custom")).toBe("");
    expect(providerChipClass("brew")).toBe("chip fam-system");
    expect(providerChipClass("custom")).toBe("chip");

    expect(
      wslManagers({
        distro: "Ubuntu",
        updates: [
          sampleUpdate({ wslDistro: "Ubuntu", manager: "npm" }),
          sampleUpdate({ wslDistro: "Ubuntu", manager: "apt" }),
          sampleUpdate({ wslDistro: "Ubuntu", manager: null }),
        ],
      }),
    ).toBe("apt, npm");
  });

  it("maps completed updates to up-to-date entries", () => {
    const host = upToDateEntry(
      sampleUpdate({
        name: "Node 20.1.0",
        version: "20.1.0",
        available: "20.2.0",
        provider: "npm",
        package: "typescript",
      }),
    );
    expect(host.name).toBe("Node 20.2.0");
    expect(host.source).toBe("typescript");

    const regular = upToDateEntry(sampleUpdate({ name: "Zed", version: "1.2.3", available: "1.3.0" }));
    expect(regular.name).toBe("Zed");
    expect(regular.source).toBeNull();
  });

  it("computes versions, bumps, bytes, labels, initials, colors and CLI commands", () => {
    expect(displayVersion(null)).toBe("—");
    expect(displayVersion("1.2.3+build.9")).toBe("1.2.3");
    expect(displayVersion("1.2.3,45")).toBe("1.2.3");
    expect(displayVersion("1.2.3")).toBe("1.2.3");

    expect(versionBump(null, "1.0.0")).toBeNull();
    expect(versionBump("alpha", "2.0.0")).toBeNull();
    expect(versionBump("1.0.0", "beta")).toBeNull();
    expect(versionBump("v1.2.3", "2.0.0")).toBe("major");
    expect(versionBump("1.2", "1.3.0")).toBe("minor");
    expect(versionBump("1", "1.0.1")).toBe("patch");
    expect(versionBump("1.2.3", "1.2.4")).toBe("patch");
    expect(versionBump("1.2.3", "1.2.3")).toBeNull();

    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(15 * 1024 * 1024)).toBe("15 MB");

    expect(formatResetTime(null)).toBe("");
    expect(formatResetTime(1700000000)).toContain(", resets at ");

    expect(leftoverKindLabel("orphanedApp")).toBe("App");
    expect(leftoverKindLabel("brokenShortcut")).toBe("Shortcut");
    expect(leftoverKindLabel("wslResidualConfig")).toBe("WSL config");
    expect(leftoverKindLabel("wslOrphanedPackage")).toBe("WSL orphan");
    expect(leftoverKindLabel("orphanedAutostart")).toBe("Autostart");
    expect(leftoverKindLabel("orphanedData")).toBe("Orphaned data");
    expect(leftoverGroupTitle("orphanedApp")).toBe("Orphaned apps");
    expect(leftoverGroupTitle("brokenShortcut")).toBe("Broken shortcuts");
    expect(leftoverGroupTitle("wslResidualConfig")).toBe("WSL residual configs");
    expect(leftoverGroupTitle("wslOrphanedPackage")).toBe("WSL orphaned packages");
    expect(leftoverGroupTitle("orphanedAutostart")).toBe("Orphaned autostart");
    expect(leftoverGroupTitle("orphanedData")).toBe("Orphaned app data");
    expect(leftoverKindLabel("linuxResidualConfig")).toBe("Linux config");
    expect(leftoverKindLabel("linuxOrphanedPackage")).toBe("Linux orphan");
    expect(leftoverRiskLabel("review")).toBe("review");
    expect(leftoverRiskLabel("custom")).toBe("custom");
    expect(compactPath("/Users/alice/Library/Caches/Foo")).toBe("~/Library/Caches/Foo");
    expect(compactPath("C:\\Users\\alice\\AppData\\Local\\Foo")).toBe("~\\AppData\\Local\\Foo");
    expect(compactPath("/Library/LaunchDaemons/com.foo.plist")).toBe(
      "/Library/LaunchDaemons/com.foo.plist",
    );

    expect(initials("---")).toBe("?");
    expect(initials("Zed")).toBe("ZE");
    expect(initials("Visual Studio Code")).toBe("VS");
    expect(tileColor("Zed")).toMatch(/^#[0-9a-f]{6}$/);

    expect(cliCommandForUpdate(sampleUpdate())).toBe('cpc update "ZedIndustries.Zed"');
    expect(
      cliCommandForUpdate(sampleUpdate({ wslDistro: "Ubuntu", package: "curl" })),
    ).toBe('cpc update "curl" --distro "Ubuntu"');
  });

  it("merges lists by key without duplicates", async () => {
    const { mergeBy } = await import("./utils");
    const base = [
      { id: "a", v: 1 },
      { id: "b", v: 1 },
    ];
    expect(mergeBy(base, [], (x) => x.id)).toBe(base);
    expect(mergeBy(base, [{ id: "b", v: 2 }, { id: "c", v: 3 }], (x) => x.id)).toEqual([
      { id: "a", v: 1 },
      { id: "b", v: 2 },
      { id: "c", v: 3 },
    ]);
  });

  it("formats plurals, warnings, tooltips and install result details", async () => {
    const {
      plural,
      formatWarningDetail,
      formatLeftoverTooltip,
      formatUninstallTooltip,
      formatInstallResultDetail,
    } = await import("./utils");

    expect(plural(1, "item")).toBe("1 item");
    expect(plural(3, "item")).toBe("3 items");
    expect(formatWarningDetail("Cleaned up", [])).toBe("Cleaned up");
    expect(formatWarningDetail("Cleaned up", ["a"])).toBe("Cleaned up · 1 warning");
    expect(formatLeftoverTooltip([], undefined, [])).toBe("Cleaned up");
    expect(formatLeftoverTooltip(["/a"], ["note"], ["warn"])).toBe("/a\nnote\nwarn");
    expect(formatUninstallTooltip(2, null, [])).toBe("Removed 2 leftovers");
    expect(formatUninstallTooltip(1, "brew uninstall x", ["warn"])).toBe(
      "Removed 1 leftover\nbrew uninstall x\nwarn",
    );
    expect(formatInstallResultDetail(true, null)).toEqual({
      detail: "Updated",
      tooltip: "Updated",
    });
    expect(formatInstallResultDetail(false, null)).toEqual({
      detail: "Update failed",
      tooltip: "Update failed",
    });
    expect(formatInstallResultDetail(false, "err", [{ name: "app", pid: 42 }])).toEqual({
      detail: "Blocked by app (pid 42)",
      tooltip: "err",
    });
  });

  it("formats install stages, download speeds and overall install progress", () => {
    expect(formatSpeed(-5)).toBe("0 B/s");
    expect(formatSpeed(1536)).toBe("1.5 KB/s");

    expect(formatInstallStage(null)).toBe("");
    const base = {
      done: 0,
      total: 2,
      name: "App",
      package: "App.App",
      key: "winget:App.App",
      downloaded: null,
      totalBytes: null,
      bytesPerSecond: null,
    };
    expect(formatInstallStage({ ...base, stage: "preparing" })).toBe("Preparing");
    expect(formatInstallStage({ ...base, stage: "verifying" })).toBe("Verifying");
    expect(formatInstallStage({ ...base, stage: "installing" })).toBe("Installing");
    expect(formatInstallStage({ ...base, stage: "custom" })).toBe("custom");
    expect(formatInstallStage({ ...base, stage: "downloading" })).toBe("Downloading…");
    expect(
      formatInstallStage({
        ...base,
        stage: "downloading",
        downloaded: 2048,
        totalBytes: 4096,
        bytesPerSecond: 1024,
      }),
    ).toBe("Downloading 2.0 KB / 4.0 KB · 1.0 KB/s");
    expect(
      formatInstallStage({
        ...base,
        stage: "downloading",
        downloaded: 2048,
        totalBytes: null,
        bytesPerSecond: 0,
      }),
    ).toBe("Downloading 2.0 KB");
    expect(
      formatInstallStage({ ...base, stage: "downloading", detail: "Retrying" }),
    ).toBe("Downloading · Retrying");
    expect(formatInstallStage({ ...base, stage: "verifying", detail: "Hash" })).toBe(
      "Verifying · Hash",
    );

    const progress = { done: 0, total: 2, name: "App", package: "App.App", key: "winget:App.App" };
    expect(installProgressFraction(null, null)).toBe(0);
    expect(installProgressFraction({ ...progress, total: 0 }, null)).toBe(0);
    expect(installProgressFraction(progress, null)).toBe(0);
    expect(
      installProgressFraction(progress, { ...base, key: "other", stage: "installing" }),
    ).toBe(0);
    expect(installProgressFraction(progress, { ...base, stage: "verifying" })).toBeCloseTo(0.475);
    expect(installProgressFraction(progress, { ...base, stage: "installing" })).toBeCloseTo(0.49);
    expect(installProgressFraction(progress, { ...base, stage: "downloading" })).toBeCloseTo(0.025);
    expect(installProgressFraction(progress, { ...base, stage: "preparing" })).toBe(0);
    expect(
      installProgressFraction(progress, {
        ...base,
        stage: "downloading",
        downloaded: 100,
        totalBytes: 200,
      }),
    ).toBeCloseTo(0.25);
    expect(
      installProgressFraction(progress, {
        ...base,
        stage: "downloading",
        downloaded: 300,
        totalBytes: 200,
      }),
    ).toBeCloseTo(0.5);
    expect(installProgressFraction({ ...progress, done: 2 }, null)).toBe(1);

    expect(isElevationCancelled("elevation cancelled: administrator")).toBe(true);
    expect(isElevationCancelled("Error: elevation cancelled")).toBe(true);
    expect(isElevationCancelled("disk full")).toBe(false);

    expect(firstErrorLine("first line\nsecond line")).toBe("first line");
    expect(firstErrorLine("\n\n  second line  ")).toBe("second line");
    expect(firstErrorLine("")).toBe("");
    expect(formatElapsed(0)).toBe("0:00");
    expect(formatElapsed(-5)).toBe("0:00");
    expect(formatElapsed(65)).toBe("1:05");
    expect(formatElapsed(3661)).toBe("1:01:01");

    expect(isPendingReboot(sampleUpdate({ source: "reboot-pending" }))).toBe(true);
    expect(isPendingReboot(sampleUpdate({ source: "reboot" }))).toBe(false);
    expect(isPendingReboot(sampleUpdate({ source: null }))).toBe(false);
    expect(requiresRestart(sampleUpdate({ source: "reboot" }))).toBe(true);
    expect(requiresRestart(sampleUpdate({ source: "reboot-pending" }))).toBe(false);
    expect(requiresRestart(sampleUpdate({ source: null }))).toBe(false);
  });
});

describe("platform detection", () => {
  it("detects Linux desktops from navigator", () => {
    const original = globalThis.navigator;
    vi.stubGlobal("navigator", { platform: "Linux x86_64", userAgent: "" });
    expect(isLinuxPlatform()).toBe(true);
    vi.stubGlobal("navigator", { platform: "MacIntel", userAgent: "Macintosh" });
    expect(isLinuxPlatform()).toBe(false);
    vi.stubGlobal("navigator", undefined);
    expect(isLinuxPlatform()).toBe(false);
    vi.stubGlobal("navigator", original);
    vi.unstubAllGlobals();
  });
});
