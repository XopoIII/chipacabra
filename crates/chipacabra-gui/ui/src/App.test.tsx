import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "@solidjs/web";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
  close: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: mocks.close }),
}));

import App from "./App";

type UpdateView = {
  package: string;
  provider: string;
  name: string;
  version: string | null;
  available: string;
  currentReleased: string | null;
  availableReleased: string | null;
  releaseNotes?: string | null;
  releaseUrl?: string | null;
  icon?: string | null;
  wslDistro?: string | null;
  manager?: string | null;
  target?: string | null;
};

type LeftoverView = {
  id: string;
  kind:
    | "orphanedApp"
    | "brokenShortcut"
    | "wslResidualConfig"
    | "wslOrphanedPackage"
    | "orphanedAutostart"
    | "orphanedData";
  name: string;
  detail: string;
  path?: string | null;
  reason?: string | null;
  sizeBytes?: number | null;
  risk?: string | null;
};

type LeftoverSummary = {
  name: string;
  removed: string[];
  notes?: string[];
  warnings: string[];
  logPath?: string | null;
};

type CheckView = {
  updates: UpdateView[];
  errors: string[];
  leftovers?: LeftoverView[];
  skipped?: UpdateView[];
  upToDate?: Array<{
    name: string;
    version: string | null;
    provider: string;
    source?: string | null;
    icon?: string | null;
  }>;
  unmanaged?: Array<{ name: string; reason: string }>;
  syncError?: string | null;
  checkId?: number;
  wslPending?: boolean;
};

const LEFTOVERS: LeftoverView[] = [
  {
    id: "registry:windows-registry:hklm\\uninstall\\gone",
    kind: "orphanedApp",
    name: "Gone App",
    detail: "Uninstall entry left behind; C:\\Gone is gone",
    path: "C:\\Gone",
  },
  {
    id: "shortcut:c:\\apps\\gone.lnk",
    kind: "brokenShortcut",
    name: "Gone Shortcut",
    detail: "C:\\Apps\\Gone.lnk → C:\\Apps\\Gone.exe (target missing)",
    path: "C:\\Apps\\Gone.lnk",
  },
];

type UninstallSummary = {
  key: string;
  name: string;
  command: string | null;
  removedPaths: string[];
  removedRegistryKeys: string[];
  forgottenReceipts?: string[];
  stoppedServices?: string[];
  resetPermissions?: boolean;
  keptPaths: string[];
  warnings: string[];
  logPath?: string | null;
};

type UninstallPlan = {
  name: string;
  bundleId: string | null;
  bundlePath: string | null;
  method: string;
  command: string | null;
  items: Array<{
    id: string;
    path: string | null;
    kind: string;
    label: string;
    size: number;
    risky: boolean;
    enabled: boolean;
    requiresAdmin: boolean;
    note: string | null;
  }>;
  adminRequired: boolean;
  notes: string[];
  autoCleanup?: boolean;
};

type Handler = (event: { payload: unknown }) => void;

const UPDATES: UpdateView[] = [
  {
    package: "7zip.7zip",
    provider: "winget",
    name: "7-Zip",
    version: "26.02",
    available: "26.06",
    currentReleased: "2026-06-26",
    availableReleased: "2026-11-07",
  },
  {
    package: "KDE.krita",
    provider: "github",
    name: "Krita",
    version: "5.2.0",
    available: "5.2.2",
    currentReleased: "2025-12-01",
    availableReleased: null,
  },
  {
    package: "google-chrome",
    provider: "brew",
    name: "Google Chrome",
    version: null,
    available: "125.0.6422.60",
    currentReleased: null,
    availableReleased: "2026-05-21",
  },
];

const WSL_UPDATES: UpdateView[] = [
  {
    package: "curl",
    provider: "wsl",
    name: "curl",
    version: "8.5.0",
    available: "8.5.1",
    currentReleased: null,
    availableReleased: null,
    icon: null,
    wslDistro: "Ubuntu",
    manager: "apt",
  },
  {
    package: "htop",
    provider: "wsl",
    name: "htop",
    version: null,
    available: "3.3.0",
    currentReleased: "2024-01-01",
    availableReleased: "2026-01-01",
    icon: null,
    wslDistro: "Ubuntu",
    manager: "apt",
  },
  {
    package: "bash",
    provider: "wsl",
    name: "bash",
    version: "5.2",
    available: "5.3",
    currentReleased: null,
    availableReleased: null,
    icon: null,
    wslDistro: "Arch",
    manager: "pacman",
  },
];

const COMBINED_UPDATES: UpdateView[] = [...UPDATES, ...WSL_UPDATES];

const UNINSTALL_PLAN: UninstallPlan = {
  name: "Krita",
  bundleId: "org.kde.krita",
  bundlePath: "/Applications/Krita.app",
  method: "manual",
  command: null,
  items: [
    {
      id: "/Users/example/Library/Caches/org.kde.krita",
      path: "/Users/example/Library/Caches/org.kde.krita",
      kind: "cache",
      label: "Caches",
      size: 2048,
      risky: false,
      enabled: true,
      requiresAdmin: false,
      note: null,
    },
    {
      id: "tcc:org.kde.krita",
      path: null,
      kind: "permissions",
      label: "Privacy Permissions",
      size: 0,
      risky: false,
      enabled: true,
      requiresAdmin: false,
      note: "Resets camera, microphone and other privacy grants",
    },
  ],
  adminRequired: false,
  notes: [],
};

const UNINSTALL_OK: UninstallSummary = {
  key: "github:KDE.krita",
  name: "Krita",
  command: "unins000.exe /VERYSILENT",
  removedPaths: ["C:/Program Files/Krita", "C:/Temp/Krita-cache.tmp"],
  removedRegistryKeys: ["HKLM/Uninstall/Krita"],
  keptPaths: [],
  warnings: [],
};

const listeners = new Map<string, Handler>();
let unlisteners: Array<ReturnType<typeof vi.fn>> = [];
const mounted: Array<{ container: HTMLDivElement; dispose: () => void }> = [];

function must<T extends Element>(value: T | null, label: string): T {
  if (value === null) throw new Error(`missing element: ${label}`);
  return value;
}

function mount() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(() => <App />, container);
  mounted.push({ container, dispose });
  return { container, dispose };
}

function emit(name: string, payload: unknown) {
  const handler = listeners.get(name);
  if (handler === undefined) throw new Error(`no listener for ${name}`);
  handler({ payload });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await new Promise((resolve) => setTimeout(resolve, 0));
};

async function click(element: HTMLElement) {
  element.click();
  await settle();
}

async function typeQuery(container: HTMLElement, value: string) {
  const input = must(container.querySelector<HTMLInputElement>(".search-input"), "search input");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
}

async function pressKey(input: HTMLInputElement, key: string) {
  input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  await settle();
}

function rows(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(".update-list .update-row"));
}

function rowByName(container: HTMLElement, name: string): HTMLElement {
  const row = rows(container).find((item) => item.querySelector(".row-name")?.textContent === name);
  return must(row ?? null, `row ${name}`);
}

function mainButton(row: HTMLElement): HTMLButtonElement {
  return must(row.querySelector<HTMLButtonElement>(".row-main"), "row main button");
}

function actionButton(row: HTMLElement): HTMLButtonElement {
  return must(row.querySelector<HTMLButtonElement>(".row-action"), "row action button");
}

function wslGroup(container: HTMLElement, distro: string): HTMLElement {
  const groups = Array.from(container.querySelectorAll<HTMLElement>(".wsl-distro"));
  const group = groups.find((item) => item.querySelector(".wsl-name")?.textContent === distro);
  return must(group ?? null, `WSL group ${distro}`);
}

function wslUpdateButton(group: HTMLElement): HTMLButtonElement {
  return must(group.querySelector<HTMLButtonElement>(".wsl-update"), "WSL update button");
}

function wslToggle(group: HTMLElement): HTMLButtonElement {
  return must(group.querySelector<HTMLButtonElement>(".wsl-toggle"), "WSL toggle");
}

function wslRows(group: HTMLElement): HTMLElement[] {
  return Array.from(group.querySelectorAll<HTMLElement>(".wsl-row"));
}

function wslRowByName(group: HTMLElement, name: string): HTMLElement {
  const row = wslRows(group).find((item) => item.querySelector(".row-name")?.textContent === name);
  return must(row ?? null, `WSL row ${name}`);
}

function primary(container: HTMLElement): HTMLButtonElement {
  return must(container.querySelector<HTMLButtonElement>(".primary"), "primary button");
}

function toggleButton(container: HTMLElement): HTMLButtonElement {
  return must(container.querySelector<HTMLButtonElement>(".search-toggle"), "search toggle");
}

async function openUnmanaged(container: HTMLElement): Promise<HTMLButtonElement> {
  const toggle = must(
    container.querySelector<HTMLButtonElement>(".unmanaged-toggle"),
    "unmanaged toggle",
  );
  if (toggle.getAttribute("aria-expanded") !== "true") await click(toggle);
  return toggle;
}

function searchInput(container: HTMLElement): HTMLInputElement | null {
  return container.querySelector<HTMLInputElement>(".search-input");
}

function statusText(container: HTMLElement): string {
  return must(container.querySelector(".status-text"), "status text").textContent ?? "";
}

function checkResult(
  updates: UpdateView[] = UPDATES,
  errors: string[] = [],
  leftovers?: LeftoverView[],
): CheckView {
  return leftovers === undefined ? { updates, errors } : { updates, errors, leftovers };
}

function mockCheck(updates: UpdateView[] = UPDATES, errors: string[] = []) {
  mocks.invoke.mockImplementation((command: string) => {
    if (command === "check_updates") return Promise.resolve(checkResult(updates, errors));
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.listen.mockReset();
  mocks.close.mockReset();
  listeners.clear();
  unlisteners = [];
  mocks.listen.mockImplementation(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    const unlisten = vi.fn(() => {
      listeners.delete(name);
    });
    unlisteners.push(unlisten);
    return unlisten;
  });
});

afterEach(() => {
  for (const { container, dispose } of mounted.splice(0)) {
    dispose();
    container.remove();
  }
  document.body.innerHTML = "";
});

describe("App", () => {
  it("shows a full-width progress loader with real check stages", async () => {
    mocks.invoke.mockReturnValue(new Promise(() => {}));
    const { container } = mount();
    await settle();

    expect(container.querySelector(".app-title")).toBeNull();
    expect(container.querySelector(".window-close")).toBeNull();
    expect(searchInput(container)).toBeNull();
    expect(container.querySelector(".loading-label")?.textContent).toBe("Preparing check…");
    expect(container.querySelector(".loading-percent")?.textContent).toBe("0%");
    const bar = must(container.querySelector(".loading-bar"), "loading bar");
    expect(bar.getAttribute("role")).toBe("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("0");
    expect(
      must(container.querySelector<HTMLElement>(".loading-fill"), "loading fill").style.width,
    ).toBe("0%");
    expect(statusText(container)).toBe("Checking for updates: 0%");
    expect(primary(container).disabled).toBe(true);
    expect(must(container.querySelector(".ghost-button"), "refresh").hasAttribute("disabled")).toBe(
      true,
    );
    expect(must(container.querySelector(".status-dot"), "status dot").className).toContain("busy");
    expect(listeners.has("check-progress")).toBe(true);
    expect(mocks.invoke).toHaveBeenCalledWith("check_updates", { profilePath: null });

    emit("check-progress", { label: "Checking WSL2 packages", percent: 42 });
    await settle();
    expect(container.querySelector(".loading-label")?.textContent).toBe(
      "Checking WSL2 packages…",
    );
    expect(container.querySelector(".loading-percent")?.textContent).toBe("42%");
    expect(bar.getAttribute("aria-valuenow")).toBe("42");
    expect(
      must(container.querySelector<HTMLElement>(".loading-fill"), "loading fill").style.width,
    ).toBe("42%");
    expect(statusText(container)).toBe("Checking for updates: 42%");
  });

  it("shows host updates first and merges WSL2 results from a background check", async () => {
    const wslGate = deferred<CheckView>();
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        return Promise.resolve({
          ...checkResult(UPDATES),
          checkId: 7,
          wslPending: true,
        });
      }
      if (command === "check_wsl_updates") {
        expect(args).toEqual({ profilePath: null, checkId: 7 });
        return wslGate.promise;
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    expect(rows(container)).toHaveLength(3);
    expect(statusText(container)).toBe("3 updates available");
    const footer = must(container.querySelector<HTMLElement>(".footer"), "footer");
    const loader = must(footer.querySelector<HTMLButtonElement>(".footer-loader"), "footer loader");
    expect(loader.tagName).toBe("BUTTON");
    expect(loader.getAttribute("aria-label")).toBe("WSL2 check progress: 0%");
    expect(loader.title).toContain("Initializing WSL2");
    const children = Array.from(footer.children);
    const loaderIndex = children.indexOf(loader);
    const firstButtonIndex = children.findIndex(
      (child) => child.tagName === "BUTTON" && child !== loader,
    );
    expect(firstButtonIndex).toBeGreaterThanOrEqual(0);
    expect(loaderIndex).toBeGreaterThan(0);
    expect(loaderIndex).toBeLessThan(firstButtonIndex);

    await click(mainButton(rows(container)[0]!));
    expect(primary(container).disabled).toBe(false);

    emit("wsl-check-progress", {
      checkId: 7,
      label: "Inspecting WSL2 distribution Ubuntu",
      percent: 12,
    });
    await settle();
    expect(loader.getAttribute("aria-label")).toBe("WSL2 check progress: 12%");
    expect(loader.title).toContain("Inspecting WSL2 distribution Ubuntu");

    emit("wsl-check-progress", {
      checkId: 7,
      label: "Inspecting WSL2 distribution Ubuntu",
      percent: 12,
    });
    await settle();
    emit("wsl-check-progress", {
      checkId: 7,
      label: "Checking Ubuntu: npm packages",
      percent: 30,
    });
    await settle();
    await click(loader);
    const dialog = must(
      container.querySelector<HTMLElement>(".wsl-progress-dialog"),
      "WSL2 progress dialog",
    );
    expect(dialog.querySelector(".uninstall-title")?.textContent).toBe("Checking WSL2 packages");
    expect(dialog.querySelector(".wsl-progress-percent")?.textContent).toBe("30%");
    expect(
      Array.from(dialog.querySelectorAll<HTMLElement>(".wsl-progress-stage-label")).map(
        (item) => item.textContent,
      ),
    ).toEqual(["Inspecting WSL2 distribution Ubuntu", "Checking Ubuntu: npm packages"]);
    expect(dialog.querySelectorAll(".wsl-progress-stage.active")).toHaveLength(1);

    wslGate.resolve({
      ...checkResult(WSL_UPDATES, ["wsl warning"]),
      checkId: 7,
      wslPending: false,
    });
    await settle();

    expect(container.querySelector(".footer-loader")).toBeNull();
    expect(rows(container)).toHaveLength(3);
    expect(container.querySelectorAll(".wsl-distro")).toHaveLength(2);
    expect(statusText(container)).toContain("6 updates");
    expect(container.querySelector(".notice.warning .notice-list")?.textContent).toContain(
      "wsl warning",
    );
    expect(
      must(container.querySelector<HTMLElement>(".wsl-progress-dialog"), "progress dialog")
        .querySelector(".uninstall-title")?.textContent,
    ).toBe("WSL2 check finished");
    expect(container.querySelector(".wsl-progress-percent")?.textContent).toBe("100%");
    await click(
      must(
        container.querySelector<HTMLButtonElement>(".wsl-progress-dialog .confirm-cancel"),
        "close progress dialog",
      ),
    );
    expect(container.querySelector(".wsl-progress-dialog")).toBeNull();
  });

  it("merges skipped, up-to-date, leftover and unmanaged WSL2 background results", async () => {
    const existingLeftover: LeftoverView = {
      id: "shortcut:c:\\old.lnk",
      kind: "brokenShortcut",
      name: "Old Shortcut",
      detail: "missing",
      path: "C:\\old.lnk",
      sizeBytes: 2048,
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [UPDATES[0]!],
          skipped: [UPDATES[1]!],
          upToDate: [
            {
              name: "Existing",
              version: "1.0",
              provider: "sparkle",
              source: null,
              icon: null,
            },
          ],
          errors: [],
          leftovers: [existingLeftover],
          unmanaged: [{ name: "Existing unmanaged", reason: "old reason" }],
          checkId: 3,
          wslPending: true,
        });
      }
      if (command === "check_wsl_updates") {
        return Promise.resolve({
          updates: [WSL_UPDATES[0]!],
          skipped: [WSL_UPDATES[1]!],
          upToDate: [
            {
              name: "Existing",
              version: "2.0",
              provider: "wsl",
              source: "apt",
              icon: null,
            },
          ],
          errors: [],
          leftovers: [
            {
              id: "wsl:Ubuntu:apt:config:old",
              kind: "wslResidualConfig",
              name: "old",
              detail: "leftover",
              path: null,
            },
          ],
          unmanaged: [{ name: "Existing unmanaged", reason: "new reason" }],
          checkId: 3,
          wslPending: false,
        });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    expect(container.querySelector(".skipped-section .collapsible-count")?.textContent).toBe("2");
    expect(container.querySelector(".up-to-date-section .collapsible-count")?.textContent).toBe("1");
    expect(container.querySelector(".leftover-toggle .collapsible-count")?.textContent).toBe("2");
    expect(container.querySelector(".unmanaged-section .collapsible-count")?.textContent).toBe("1");
    await click(
      must(container.querySelector<HTMLButtonElement>(".up-to-date-toggle"), "up to date toggle"),
    );
    const row = must(container.querySelector<HTMLElement>(".up-to-date-row"), "up to date row");
    expect(row.querySelector(".row-name")?.textContent).toBe("Existing");
    expect(row.querySelector(".row-provider")?.textContent).toBe("wsl \u00b7 apt");
    expect(row.querySelector(".up-to-date-version")?.textContent).toBe("2.0");
    await click(must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers"));
    expect(
      Array.from(container.querySelectorAll<HTMLElement>(".leftover-size")).map(
        (item) => item.textContent,
      ),
    ).toEqual(["2.0 KB"]);
  });

  it("reports background WSL2 failures in the detailed progress dialog", async () => {
    const wslGate = deferred<CheckView>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          ...checkResult(UPDATES),
          checkId: 9,
          wslPending: true,
        });
      }
      if (command === "check_wsl_updates") return wslGate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".footer-loader"), "loader"));
    expect(container.querySelector(".wsl-progress-dialog")).not.toBeNull();

    wslGate.reject("wsl offline");
    await settle();
    expect(container.querySelector(".footer-loader")).toBeNull();
    const dialog = must(
      container.querySelector<HTMLElement>(".wsl-progress-dialog"),
      "progress dialog",
    );
    expect(dialog.querySelector(".uninstall-title")?.textContent).toBe("WSL2 check failed");
    expect(dialog.querySelector(".wsl-progress-label")?.textContent).toBe("WSL2 check failed");
    expect(dialog.querySelector(".wsl-progress-percent")?.textContent).toBe("100%");
    expect(dialog.querySelector(".notice.error .notice-text")?.textContent).toBe("wsl offline");
    await click(dialog);
    expect(container.querySelector(".wsl-progress-dialog")).not.toBeNull();
    await click(must(container.querySelector<HTMLElement>(".uninstall-overlay"), "overlay"));
    expect(container.querySelector(".wsl-progress-dialog")).toBeNull();
  });

  it("ignores stale WSL2 background failures after a refresh", async () => {
    const firstWsl = deferred<CheckView>();
    const secondWsl = deferred<CheckView>();
    let checks = 0;
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve({
          ...checkResult(checks === 1 ? UPDATES : []),
          checkId: checks,
          wslPending: true,
        });
      }
      if (command === "check_wsl_updates") {
        const { checkId } = args as { checkId: number };
        return checkId === 1 ? firstWsl.promise : secondWsl.promise;
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    await settle();
    firstWsl.reject("stale failure");
    await settle();
    expect(container.querySelector(".footer-loader")).not.toBeNull();
    expect(statusText(container)).toBe("Checking WSL2 packages");
    secondWsl.resolve({ ...checkResult([]), checkId: 2, wslPending: false });
    await settle();
    expect(container.querySelector(".footer-loader")).toBeNull();
  });

  it("ignores stale WSL2 background results after a refresh", async () => {
    const firstWsl = deferred<CheckView>();
    const secondWsl = deferred<CheckView>();
    let checks = 0;
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve({
          ...checkResult(checks === 1 ? UPDATES : []),
          checkId: checks,
          wslPending: true,
        });
      }
      if (command === "check_wsl_updates") {
        const { checkId } = args as { checkId: number };
        return checkId === 1 ? firstWsl.promise : secondWsl.promise;
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    expect(container.querySelector(".footer-loader")).not.toBeNull();

    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    await settle();
    expect(container.querySelector(".footer-loader")).not.toBeNull();
    expect(rows(container)).toHaveLength(0);
    expect(statusText(container)).toBe("Checking WSL2 packages");

    emit("wsl-check-progress", { checkId: 1, label: "Stale stage", percent: 55 });
    await settle();
    expect(
      must(container.querySelector(".footer-loader"), "loader").getAttribute("aria-label"),
    ).toBe("WSL2 check progress: 0%");
    emit("wsl-check-progress", {
      checkId: 2,
      label: "Looking for WSL2 distributions",
      percent: 5,
    });
    await settle();
    expect(
      must(container.querySelector(".footer-loader"), "loader").getAttribute("aria-label"),
    ).toBe("WSL2 check progress: 5%");

    firstWsl.resolve({ ...checkResult(WSL_UPDATES), checkId: 1, wslPending: false });
    await settle();
    expect(container.querySelectorAll(".wsl-distro")).toHaveLength(0);
    expect(container.querySelector(".footer-loader")).not.toBeNull();
    expect(statusText(container)).toBe("Checking WSL2 packages");

    secondWsl.resolve({
      ...checkResult([WSL_UPDATES[0]!]),
      checkId: 2,
      wslPending: false,
    });
    await settle();
    expect(container.querySelector(".footer-loader")).toBeNull();
    expect(container.querySelectorAll(".wsl-distro")).toHaveLength(1);
  });

  it("runs a fresh check from the tray menu only when idle", async () => {
    let resolveFirst!: (value: CheckView) => void;
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        if (checks === 1) {
          return new Promise<CheckView>((resolve) => {
            resolveFirst = resolve;
          });
        }
        return Promise.resolve(checkResult(UPDATES));
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    expect(listeners.has("tray-check")).toBe(true);
    emit("tray-check", null);
    await settle();
    expect(checks).toBe(1);
    resolveFirst(checkResult([]));
    await settle();
    emit("tray-check", null);
    await settle();
    await settle();
    expect(checks).toBe(2);
    expect(rows(container)).toHaveLength(3);
  });

  it("renders updates as a horizontal list with name, versions and uninstall action", async () => {
    mockCheck();
    const { container } = mount();
    await settle();

    expect(container.querySelector(".section-title")?.textContent).toBe("Updates");
    expect(container.querySelector(".section-count")?.textContent).toBe("3");
    expect(container.querySelector(".pill")?.textContent).toBe("Select all");
    const list = rows(container);
    expect(list).toHaveLength(3);
    expect(list.map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "7-Zip",
      "Krita",
      "Google Chrome",
    ]);
    expect(list.map((row) => row.querySelector(".row-provider")?.textContent)).toEqual([
      "winget",
      "github",
      "brew",
    ]);
    expect(list.map((row) => row.querySelector(".tile-icon")?.textContent)).toEqual([
      "7Z",
      "KR",
      "GC",
    ]);
    expect(list.map((row) => row.querySelector(".version-current")?.textContent)).toEqual([
      "26.02",
      "5.2.0",
      "—",
    ]);
    expect(list.map((row) => row.querySelector(".version-new")?.textContent)).toEqual([
      "26.06",
      "5.2.2",
      "125.0.6422.60",
    ]);
    expect(
      list.map((row) =>
        Array.from(row.querySelectorAll(".version-date")).map((date) => date.textContent),
      ),
    ).toEqual([
      ["2026-06-26", "2026-11-07"],
      ["2025-12-01"],
      ["2026-05-21"],
    ]);
    for (const row of list) {
      const icon = must(row.querySelector<HTMLElement>(".tile-icon"), "icon");
      expect(icon.style.getPropertyValue("--tile-color")).toMatch(/^#/);
      expect(row.querySelector(".tile-check")).toBeNull();
      const main = mainButton(row);
      expect(main.title).toContain("→");
      expect(main.getAttribute("aria-pressed")).toBe("false");
      expect(row.querySelector(".version-arrow .icon-svg")).not.toBeNull();
      expect(actionButton(row).getAttribute("aria-label")).toContain("Uninstall ");
    }
    expect(mainButton(list[1]!).title).toContain("5.2.0 → 5.2.2");
    expect(mainButton(list[2]!).title).toContain("unknown → 125.0.6422.60");
    expect(statusText(container)).toBe("3 updates available");
    expect(primary(container).disabled).toBe(true);
    expect(primary(container).textContent).toBe("Update");
    expect(listeners.has("install-progress")).toBe(true);
    expect(listeners.has("install-result")).toBe(true);
  });

  it("matches the rendered structure snapshot", async () => {
    mockCheck(UPDATES.slice(0, 2));
    const { container } = mount();
    await settle();
    expect(container.innerHTML).toMatchSnapshot();
  });

  it("expands search from the magnifier, filters rows and collapses again", async () => {
    mockCheck();
    const { container } = mount();
    await settle();

    const toggle = toggleButton(container);
    expect(toggle.getAttribute("aria-label")).toBe("Search");
    expect(container.querySelector(".search-panel")).toBeNull();
    await click(toggle);

    const panel = must(container.querySelector(".search-panel"), "search panel");
    expect(panel.previousElementSibling?.className).toContain("section-head");
    const input = must(searchInput(container), "search input");
    expect(input.placeholder).toBe("Search apps:");
    expect(document.activeElement).toBe(input);
    expect(toggle.getAttribute("aria-label")).toBe("Close search");
    expect(toggle.className).toContain("active");

    await typeQuery(container, "krita");
    expect(rows(container)).toHaveLength(1);
    expect(rows(container)[0]?.querySelector(".row-name")?.textContent).toBe("Krita");
    expect(container.querySelector(".section-count")?.textContent).toBe("1");

    await click(must(container.querySelector<HTMLButtonElement>(".pill"), "pill"));
    expect(primary(container).textContent).toBe("Update 1");
    expect(container.querySelector(".pill")?.textContent).toBe("Clear");

    await typeQuery(container, "zzz");
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelector(".empty-title")?.textContent).toBe("No matches");
    expect(container.querySelector(".empty-text")?.textContent).toContain("zzz");

    await click(must(container.querySelector<HTMLButtonElement>(".search-clear"), "clear search"));
    expect(input.value).toBe("");
    expect(rows(container)).toHaveLength(3);
    expect(document.activeElement).toBe(input);

    await typeQuery(container, "krita");
    await pressKey(input, "a");
    expect(input.value).toBe("krita");
    await pressKey(input, "Escape");
    expect(rows(container)).toHaveLength(3);

    await pressKey(input, "Escape");
    expect(searchInput(container)).toBeNull();
    expect(toggle.getAttribute("aria-label")).toBe("Search");

    await click(toggle);
    await typeQuery(container, "7-zip");
    expect(rows(container)).toHaveLength(1);
    expect(rows(container)[0]?.querySelector(".row-name")?.textContent).toBe("7-Zip");
    await click(toggle);
    expect(searchInput(container)).toBeNull();
    expect(rows(container)).toHaveLength(3);
  });

  it("filters updates by provider from the funnel menu left of Select all", async () => {
    const filterUpdates: UpdateView[] = [
      { ...UPDATES[0]!, name: "7-Zip", package: "winget.7zip" },
      { ...UPDATES[0]!, name: "Another CLI", package: "winget.another" },
      { ...UPDATES[2]!, name: "Google Chrome", package: "brew.google-chrome" },
    ];
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        if (checks === 1) return Promise.resolve(checkResult(filterUpdates));
        if (checks === 2) return Promise.resolve(checkResult(filterUpdates));
        return Promise.resolve(checkResult([UPDATES[1]!]));
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const actions = must(container.querySelector<HTMLElement>(".section-actions"), "actions");
    expect(actions.children[0]?.className).toContain("search-toggle");
    expect(actions.children[1]?.className).toContain("filter-menu");
    expect(actions.children[2]?.className).toContain("pill");
    const filter = must(container.querySelector<HTMLButtonElement>(".filter-button"), "filter");
    expect(filter.getAttribute("aria-expanded")).toBe("false");
    expect(filter.title).toBe("Filter by provider");

    await click(filter);
    expect(filter.getAttribute("aria-expanded")).toBe("true");
    const options = Array.from(container.querySelectorAll<HTMLButtonElement>(".filter-option"));
    expect(options.map((option) => option.textContent)).toEqual(["All", "brew1", "winget2"]);

    await click(options[1]!);
    expect(container.querySelector(".filter-popover")).toBeNull();
    expect(container.querySelector(".filter-button")?.className).toContain("active");
    expect(must(container.querySelector<HTMLElement>(".filter-button"), "filter").title).toBe(
      "Filter: brew",
    );
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Google Chrome",
    ]);
    expect(container.querySelector(".section-count")?.textContent).toBe("1");

    await click(must(container.querySelector<HTMLButtonElement>(".filter-button"), "filter"));
    expect(
      must(container.querySelector<HTMLButtonElement>(".filter-option.active"), "active option")
        .textContent,
    ).toBe("brew1");
    const all = Array.from(container.querySelectorAll<HTMLButtonElement>(".filter-option")).find(
      (option) => option.textContent === "All",
    );
    await click(must(all ?? null, "all option"));
    expect(rows(container)).toHaveLength(3);
    expect(container.querySelector(".filter-button")?.className).not.toContain("active");

    await click(must(container.querySelector<HTMLButtonElement>(".filter-button"), "filter"));
    const winget = Array.from(
      container.querySelectorAll<HTMLButtonElement>(".filter-option"),
    ).find((option) => option.textContent === "winget2");
    await click(must(winget ?? null, "winget option"));
    expect(rows(container)).toHaveLength(2);
    await click(must(container.querySelector<HTMLButtonElement>(".pill"), "pill"));
    expect(primary(container).textContent).toBe("Update 2");

    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    expect(rows(container)).toHaveLength(2);
    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Krita",
    ]);
    expect(container.querySelector(".filter-button")?.className).not.toContain("active");
    expect(checks).toBe(3);
  });

  it("toggles rows, select all/clear and the update button", async () => {
    mockCheck();
    const { container } = mount();
    await settle();

    const first = rows(container)[0]!;
    await click(mainButton(first));
    expect(first.className).toContain("selected");
    expect(first.querySelector(".tile-check")).not.toBeNull();
    expect(mainButton(first).getAttribute("aria-pressed")).toBe("true");
    expect(primary(container).disabled).toBe(false);
    expect(primary(container).textContent).toBe("Update 1");

    await click(mainButton(first));
    expect(first.className).not.toContain("selected");
    expect(primary(container).disabled).toBe(true);
    expect(primary(container).textContent).toBe("Update");

    const pill = must(container.querySelector<HTMLButtonElement>(".pill"), "select all");
    await click(pill);
    expect(rows(container).every((row) => row.className.includes("selected"))).toBe(true);
    expect(pill.textContent).toBe("Clear");
    expect(primary(container).textContent).toBe("Update 3");

    await click(pill);
    expect(rows(container).some((row) => row.className.includes("selected"))).toBe(false);
    expect(pill.textContent).toBe("Select all");
    expect(primary(container).disabled).toBe(true);
  });

  it("shows the up-to-date state when nothing needs updating", async () => {
    mockCheck([]);
    const { container } = mount();
    await settle();

    expect(container.querySelector(".empty-title")?.textContent).toBe("You're up to date");
    expect(container.querySelector(".empty-icon")).not.toBeNull();
    expect(statusText(container)).toBe("Everything is up to date");
    expect(primary(container).disabled).toBe(true);
    expect(container.querySelector(".update-list")).toBeNull();
  });

  it("asks for confirmation with a leftover preview and cleans up afterwards", async () => {
    let checks = 0;
    const uninstallGate = deferred<UninstallSummary>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        const updates = checks === 1 ? UPDATES : UPDATES.filter((item) => item.name !== "Krita");
        return Promise.resolve(checkResult(updates));
      }
      if (command === "plan_uninstall") return Promise.resolve(UNINSTALL_PLAN);
      if (command === "uninstall_app") return uninstallGate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    const { container } = mount();
    await settle();
    const krita = rowByName(container, "Krita");

    await click(actionButton(krita));
    await settle();
    const dialog = must(container.querySelector<HTMLElement>(".uninstall-dialog"), "dialog");
    expect(dialog.querySelector(".uninstall-title")?.textContent).toBe("Uninstall Krita?");
    expect(dialog.querySelectorAll(".uninstall-item")).toHaveLength(2);
    expect(mocks.invoke).toHaveBeenCalledWith("plan_uninstall", { key: "github:KDE.krita" });

    await click(must(dialog.querySelector<HTMLButtonElement>(".confirm-cancel"), "cancel"));
    expect(container.querySelector(".uninstall-dialog")).toBeNull();

    await click(actionButton(krita));
    await settle();
    const confirm = must(
      container.querySelector<HTMLButtonElement>(".uninstall-dialog .confirm-remove"),
      "remove",
    );
    await click(confirm);

    expect(mocks.invoke).toHaveBeenCalledWith("uninstall_app", {
      key: "github:KDE.krita",
      selected: [
        "/Users/example/Library/Caches/org.kde.krita",
        "tcc:org.kde.krita",
      ],
    });
    expect(container.querySelector(".uninstall-dialog")).toBeNull();
    expect(statusText(container)).toBe("Uninstalling Krita…");
    expect(krita.className).toContain("removing");
    expect(primary(container).disabled).toBe(true);
    expect(must(container.querySelector(".ghost-button"), "refresh").hasAttribute("disabled")).toBe(
      true,
    );
    expect(must(container.querySelector(".pill"), "pill").hasAttribute("disabled")).toBe(true);
    expect(actionButton(rowByName(container, "7-Zip")).disabled).toBe(true);

    await click(mainButton(krita));
    expect(krita.className).not.toContain("selected");

    uninstallGate.resolve(UNINSTALL_OK);
    await settle();

    expect(checks).toBe(1);
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "7-Zip",
      "Google Chrome",
    ]);
    expect(container.querySelector(".activity-name")?.textContent).toBe("Krita");
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Uninstalled");
    expect(must(container.querySelector<HTMLElement>(".activity-item"), "activity").title).toContain(
      "Removed 3 leftover(s)",
    );
    expect(statusText(container)).toBe("2 updates available");
  });

  it("reports uninstall warnings in the activity detail and tooltip", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(UPDATES));
      }
      if (command === "plan_uninstall") return Promise.resolve(UNINSTALL_PLAN);
      if (command === "uninstall_app") {
        return Promise.resolve({
          ...UNINSTALL_OK,
          command: null,
          warnings: ["cannot remove C:/Temp/locked", "cannot delete key"],
        } satisfies UninstallSummary);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    const { container } = mount();
    await settle();
    const krita = rowByName(container, "Krita");
    await click(actionButton(krita));
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".uninstall-dialog .confirm-remove"), "remove"),
    );
    await settle();

    expect(container.querySelector(".activity-detail")?.textContent).toBe(
      "Uninstalled · 2 warnings",
    );
    const tooltip = must(container.querySelector<HTMLElement>(".activity-item"), "activity").title;
    expect(tooltip).toContain("cannot remove C:/Temp/locked");
    expect(tooltip).toContain("cannot delete key");
    expect(tooltip).not.toContain("unins000.exe");
  });

  it("handles a single warning wording on uninstall", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "plan_uninstall") return Promise.resolve(UNINSTALL_PLAN);
      if (command === "uninstall_app")
        return Promise.resolve({ ...UNINSTALL_OK, warnings: ["locked temp file"] });
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const krita = rowByName(container, "Krita");
    await click(actionButton(krita));
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".uninstall-dialog .confirm-remove"), "remove"),
    );
    await settle();
    expect(container.querySelector(".activity-detail")?.textContent).toBe(
      "Uninstalled · 1 warning",
    );
  });

  it("shows uninstall failure and clears it on refresh", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(UPDATES));
      }
      if (command === "plan_uninstall") return Promise.resolve(UNINSTALL_PLAN);
      if (command === "uninstall_app") return Promise.reject("access denied");
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    const { container } = mount();
    await settle();
    const krita = rowByName(container, "Krita");
    await click(actionButton(krita));
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".uninstall-dialog .confirm-remove"), "remove"),
    );
    await settle();

    expect(container.querySelector(".notice.error .notice-title")?.textContent).toBe(
      "Could not uninstall application",
    );
    expect(container.querySelector(".notice.error .notice-text")?.textContent).toBe(
      "access denied",
    );
    expect(statusText(container)).toBe("Something went wrong");
    expect(must(container.querySelector(".status-dot"), "dot").className).toContain("bad");
    expect(container.querySelector(".activity-detail.failed")?.textContent).toBe("access denied");

    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    await settle();
    expect(container.querySelector(".notice.error")).toBeNull();
    expect(statusText(container)).toBe("3 updates available");
    expect(checks).toBe(2);
  });

  it("shows partial provider errors in a collapsible notice", async () => {
    mockCheck(UPDATES.slice(0, 1), ["github owner/repo: rate limited"]);
    const { container } = mount();
    await settle();

    const notice = must(container.querySelector<HTMLDetailsElement>(".notice.warning"), "notice");
    expect(notice.querySelector(".notice-title")?.textContent).toBe(
      "One provider reported an error",
    );
    expect(notice.querySelectorAll(".notice-list li")).toHaveLength(1);
    expect(notice.querySelector(".notice-list")?.textContent).toContain("rate limited");
    expect(statusText(container)).toBe("1 update · 1 check error");

    notice.open = true;
    expect(notice.open).toBe(true);
  });

  it("uses plural wording for several provider errors", async () => {
    mockCheck(UPDATES.slice(0, 2), ["first failed", "second failed"]);
    const { container } = mount();
    await settle();

    expect(container.querySelector(".notice.warning .notice-title")?.textContent).toBe(
      "2 providers reported errors",
    );
    expect(container.querySelectorAll(".notice-list li")).toHaveLength(2);
    expect(statusText(container)).toBe("2 updates · 2 check errors");
  });

  it("shows a check failure notice and error status", async () => {
    mocks.invoke.mockRejectedValue("backend offline");
    const { container } = mount();
    await settle();

    expect(container.querySelector(".notice.error .notice-title")?.textContent).toBe(
      "Could not check for updates",
    );
    expect(container.querySelector(".notice.error .notice-text")?.textContent).toBe(
      "backend offline",
    );
    expect(statusText(container)).toBe("Something went wrong");
    expect(must(container.querySelector(".status-dot"), "dot").className).toContain("bad");
    expect(container.querySelector(".empty")).toBeNull();
    expect(primary(container).disabled).toBe(true);
  });

  it("installs selected updates, streams events and removes updated rows locally", async () => {
    let checks = 0;
    const installGate = deferred<{ succeeded: number; failed: number; logPath: string }>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(checks === 1 ? UPDATES : []));
      }
      if (command === "install_updates") return installGate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    const { container } = mount();
    await settle();

    await click(mainButton(rowByName(container, "7-Zip")));
    await click(mainButton(rowByName(container, "Krita")));
    expect(primary(container).textContent).toBe("Update 2");

    await click(primary(container));
    expect(mocks.invoke).toHaveBeenCalledWith("install_updates", {
      profilePath: null,
      keys: ["winget:7zip.7zip", "github:KDE.krita"],
    });
    expect(statusText(container)).toBe("Preparing installation…");
    expect(primary(container).disabled).toBe(true);
    expect(primary(container).textContent).toBe("Installing…");
    expect(must(container.querySelector(".ghost-button"), "refresh").hasAttribute("disabled")).toBe(
      true,
    );
    expect(must(container.querySelector(".status-dot"), "dot").className).toContain("busy");
    expect(container.querySelector(".status-spinner")).not.toBeNull();

    await click(mainButton(rowByName(container, "Google Chrome")));
    expect(rowByName(container, "Google Chrome").className).not.toContain("selected");
    expect(actionButton(rowByName(container, "Krita")).disabled).toBe(true);

    emit("install-progress", {
      done: 0,
      total: 2,
      name: "7-Zip",
      package: "7zip.7zip",
      key: "winget:7zip.7zip",
    });
    await settle();
    expect(statusText(container)).toBe("Installing 1 of 2 · 7-Zip");

    emit("install-result", {
      package: "7zip.7zip",
      name: "7-Zip",
      key: "winget:7zip.7zip",
      ok: true,
      error: null,
    });
    await settle();
    expect(container.querySelector(".activity-toggle .collapsible-name")?.textContent).toBe(
      "Activity",
    );
    expect(container.querySelector(".activity-name")?.textContent).toBe("7-Zip");
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Updated");

    emit("install-result", {
      package: "KDE.krita",
      name: "Krita",
      key: "github:KDE.krita",
      ok: false,
      error: "denied",
    });
    await settle();
    const activityRows = container.querySelectorAll(".activity-item");
    expect(activityRows).toHaveLength(2);
    expect(activityRows[0]?.querySelector(".activity-name")?.textContent).toBe("Krita");
    expect(activityRows[0]?.querySelector(".activity-detail")?.textContent).toBe("denied");
    expect(activityRows[0]?.querySelector(".activity-detail")?.className).toContain("failed");
    expect(activityRows[0]?.getAttribute("title")).toBe("denied");

    const activityToggle = must(
      container.querySelector<HTMLButtonElement>(".activity-toggle"),
      "activity toggle",
    );
    expect(activityToggle.querySelector(".collapsible-count")?.textContent).toBe("2");
    expect(activityToggle.getAttribute("aria-expanded")).toBe("false");
    expect(must(container.querySelector<HTMLElement>(".activity-grid"), "activity grid").hidden).toBe(
      true,
    );
    await click(activityToggle);
    expect(activityToggle.getAttribute("aria-expanded")).toBe("true");
    expect(must(container.querySelector<HTMLElement>(".activity-grid"), "activity grid").hidden).toBe(
      false,
    );
    await click(activityToggle);
    expect(activityToggle.getAttribute("aria-expanded")).toBe("false");
    expect(must(container.querySelector<HTMLElement>(".activity-grid"), "activity grid").hidden).toBe(
      true,
    );

    emit("install-result", {
      package: "KDE.krita",
      name: "Krita",
      key: "github:KDE.krita",
      ok: false,
      error: null,
    });
    await settle();
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Update failed");

    installGate.resolve({ succeeded: 1, failed: 1, logPath: "C:/logs/gui.log" });
    await settle();

    expect(checks).toBe(1);
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Krita",
      "Google Chrome",
    ]);
    const upToDateToggle = must(
      container.querySelector<HTMLButtonElement>(".up-to-date-toggle"),
      "up to date toggle",
    );
    expect(container.querySelector(".up-to-date-section .collapsible-count")?.textContent).toBe("1");
    await click(upToDateToggle);
    const upToDateRow = must(container.querySelector<HTMLElement>(".up-to-date-row"), "up to date row");
    expect(upToDateRow.querySelector(".row-name")?.textContent).toBe("7-Zip");
    expect(upToDateRow.querySelector(".row-provider")?.textContent).toBe("winget");
    expect(upToDateRow.querySelector(".up-to-date-version")?.textContent).toBe("26.06");
    expect(statusText(container)).toBe("2 updates available");
    expect(primary(container).textContent).toBe("Update 1");
    expect(rowByName(container, "Krita").className).toContain("selected");
    expect(rowByName(container, "Google Chrome").className).not.toContain("selected");
    expect(must(container.querySelector<HTMLElement>(".status"), "status").title).toContain(
      "Log: C:/logs/gui.log",
    );

    emit("install-result", {
      package: "unknown.pkg",
      name: "Unknown",
      key: "winget:unknown.pkg",
      ok: true,
      error: null,
    });
    await settle();
    expect(rows(container)).toHaveLength(2);
  });

  it("updates the display name and source of an installed app in the up-to-date list", async () => {
    const installGate = deferred<{ succeeded: number; failed: number; logPath: string | null }>();
    const versioned: UpdateView = {
      ...UPDATES[0]!,
      name: "7-Zip 26.02 (x64)",
      version: "26.02",
      available: "26.06",
    };
    const githubUpdate: UpdateView = {
      ...UPDATES[1]!,
      name: "Krita",
      version: "5.2.0",
      available: "5.2.2",
      provider: "github",
      package: "KDE/krita",
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          ...checkResult([versioned, githubUpdate]),
          upToDate: [
            {
              name: "Existing",
              version: "1.0",
              provider: "sparkle",
              source: null,
              icon: null,
            },
          ],
        });
      }
      if (command === "install_updates") return installGate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".pill"), "select all"));
    await click(primary(container));
    emit("install-result", {
      package: "7zip.7zip",
      name: versioned.name,
      key: "winget:7zip.7zip",
      ok: true,
      error: null,
    });
    emit("install-result", {
      package: "KDE/krita",
      name: "Krita",
      key: "github:KDE/krita",
      ok: true,
      error: null,
    });
    installGate.resolve({ succeeded: 2, failed: 0, logPath: null });
    await settle();
    await settle();

    await click(
      must(container.querySelector<HTMLButtonElement>(".up-to-date-toggle"), "up to date toggle"),
    );
    const upToDateRows = Array.from(
      container.querySelectorAll<HTMLElement>(".up-to-date-row"),
    );
    expect(upToDateRows.map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Existing",
      "7-Zip 26.06 (x64)",
      "Krita",
    ]);
    expect(upToDateRows[1]?.querySelector(".row-provider")?.textContent).toBe("winget");
    expect(upToDateRows[1]?.querySelector(".up-to-date-version")?.textContent).toBe("26.06");
    expect(upToDateRows[2]?.querySelector(".row-provider")?.textContent).toBe("github · KDE/krita");
    expect(statusText(container)).toBe("Everything is up to date");
  });

  it("shows an install failure and keeps it until a refresh or new install", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(UPDATES));
      }
      if (command === "install_updates") return Promise.reject("install failed");
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    const { container } = mount();
    await settle();
    await click(mainButton(rowByName(container, "7-Zip")));
    await click(primary(container));
    await settle();

    expect(container.querySelector(".notice.error .notice-title")?.textContent).toBe(
      "Could not install updates",
    );
    expect(container.querySelector(".notice.error .notice-text")?.textContent).toBe(
      "install failed",
    );
    expect(statusText(container)).toBe("Something went wrong");
    expect(must(container.querySelector(".status-dot"), "dot").className).toContain("bad");
    expect(primary(container).disabled).toBe(false);
    expect(primary(container).textContent).toBe("Update 1");
    expect(checks).toBe(1);

    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    await settle();
    expect(container.querySelector(".notice.error")).toBeNull();
    expect(statusText(container)).toBe("3 updates available");
    expect(checks).toBe(2);
  });

  it("releases listeners that arrive after the component was disposed", async () => {
    mockCheck();
    const { dispose } = mount();
    dispose();
    await settle();
    expect(listeners.size).toBe(0);
    expect(unlisteners).toHaveLength(5);
    expect(unlisteners.every((unlisten) => unlisten.mock.calls.length === 1)).toBe(true);
  });

  it("installs without a log path when the backend reports none", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(UPDATES));
      }
      if (command === "install_updates") {
        return Promise.resolve({ succeeded: 1, failed: 0, logPath: null });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(mainButton(rowByName(container, "7-Zip")));
    await click(primary(container));
    await settle();
    expect(checks).toBe(1);
    expect(must(container.querySelector<HTMLElement>(".status"), "status").title).toBe("3 updates available");
  });

  it("hides + build metadata and brew comma revision fields from displayed versions", async () => {
    mockCheck([
      {
        package: "ngrok",
        provider: "brew",
        name: "ngrok",
        version: "3.39.11,dy27whJwwmb,a",
        available: "3.39.16,6jfPuXZimW,a",
        currentReleased: null,
        availableReleased: null,
      },
    ]);
    const { container } = mount();
    await settle();

    const row = rows(container)[0]!;
    expect(row.querySelector(".version-current")?.textContent).toBe("3.39.11");
    expect(row.querySelector(".version-new")?.textContent).toBe("3.39.16");
    expect(mainButton(row).title).toContain("3.39.11,dy27whJwwmb,a");
    expect(mainButton(row).title).toContain("3.39.16,6jfPuXZimW,a");
  });

  it("hides build metadata after + in displayed versions and lays out release dates", async () => {
    mockCheck([
      {
        package: "ZedIndustries.Zed",
        provider: "winget",
        name: "Zed",
        version: "1.32.0+stable.402.530491",
        available: "1.33.0+stable.410.000001",
        currentReleased: "2026-12-09",
        availableReleased: "2026-12-16",
      },
    ]);
    const { container } = mount();
    await settle();

    const row = rows(container)[0]!;
    expect(row.querySelector(".version-current")?.textContent).toBe("1.32.0");
    expect(row.querySelector(".version-new")?.textContent).toBe("1.33.0");
    expect(row.querySelectorAll(".version-date")).toHaveLength(2);
    expect(row.querySelector(".version-current-group")?.querySelector(".version-date")?.textContent).toBe(
      "2026-12-09",
    );
    expect(row.querySelector(".version-new-group")?.querySelector(".version-date")?.textContent).toBe(
      "2026-12-16",
    );
    // The full version string stays available in the tooltip.
    expect(mainButton(row).title).toContain("1.32.0+stable.402.530491");
    expect(mainButton(row).title).toContain("1.33.0+stable.410.000001");
  });

  it("uses singular wording and a fallback monogram for odd names", async () => {
    mockCheck([
      {
        package: "odd.pkg",
        provider: "winget",
        name: "---",
        version: "1.0",
        available: "1.1",
        currentReleased: null,
        availableReleased: null,
      },
    ]);
    const { container } = mount();
    await settle();
    expect(statusText(container)).toBe("1 update available");
    expect(container.querySelector(".tile-icon")?.textContent).toBe("?");
  });

  it("ignores a second click while an install is already starting", async () => {
    const gate = deferred<{ succeeded: number; failed: number; logPath: null }>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "install_updates") return gate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(mainButton(rowByName(container, "7-Zip")));
    primary(container).click();
    primary(container).click();
    await settle();
    const installCalls = mocks.invoke.mock.calls.filter(
      (call) => call[0] === "install_updates",
    );
    expect(installCalls).toHaveLength(1);
    gate.resolve({ succeeded: 1, failed: 0, logPath: null });
    await settle();
  });

  it("releases listeners on dispose and renders no custom close button", async () => {
    mockCheck();
    const { container, dispose } = mount();
    await settle();

    expect(container.querySelector(".window-close")).toBeNull();
    expect(container.querySelector('[aria-label="Close window"]')).toBeNull();
    expect(mocks.close).not.toHaveBeenCalled();
    expect(unlisteners.every((unlisten) => unlisten.mock.calls.length === 0)).toBe(true);

    dispose();
    expect(unlisteners).toHaveLength(5);
    expect(unlisteners.every((unlisten) => unlisten.mock.calls.length === 1)).toBe(true);
  });

  it("renders native application icons when the backend provides them", async () => {
    mockCheck([
      {
        ...UPDATES[0]!,
        icon: "data:image/png;base64,AAAA",
      },
    ]);
    const { container } = mount();
    await settle();
    const tile = must(container.querySelector<HTMLElement>(".tile-icon"), "tile");
    expect(tile.className).toContain("has-icon");
    const img = must(tile.querySelector<HTMLImageElement>(".app-icon"), "icon");
    expect(img.getAttribute("src")).toBe("data:image/png;base64,AAAA");
  });

  it("keeps only still-available updates selected after a refresh", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(
          checkResult(checks === 1 ? UPDATES : UPDATES.filter((item) => item.name !== "7-Zip")),
        );
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(mainButton(rowByName(container, "7-Zip")));
    expect(rowByName(container, "7-Zip").className).toContain("selected");
    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    expect(checks).toBe(2);
    expect(rows(container).some((row) => row.className.includes("selected"))).toBe(false);
  });

  it("reports a failed uninstall plan", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "plan_uninstall") return Promise.reject("plan failed");
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(actionButton(rowByName(container, "Krita")));
    expect(container.querySelector(".uninstall-dialog")).toBeNull();
    expect(container.querySelector(".notice.error .notice-text")?.textContent).toBe("plan failed");
    expect(statusText(container)).toBe("Something went wrong");
    expect(container.querySelector(".activity-detail.failed")?.textContent).toBe("plan failed");
  });

  it("previews risky leftovers with toggles, sizes, notes and admin warning", async () => {
    const richPlan: UninstallPlan = {
      name: "Krita",
      bundleId: "org.kde.krita",
      bundlePath: null,
      method: "cask",
      command: "brew uninstall --cask krita",
      items: [
        {
          id: "group-container",
          path: null,
          kind: "group_container",
          label: "Group Container",
          size: 3 * 1024 * 1024 * 1024,
          risky: true,
          enabled: true,
          requiresAdmin: true,
          note: "May be shared with other apps",
        },
      ],
      adminRequired: true,
      notes: ["Homebrew cask krita has no zap entries"],
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "plan_uninstall") return Promise.resolve(richPlan);
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(actionButton(rowByName(container, "Krita")));
    const dialog = must(container.querySelector<HTMLElement>(".uninstall-dialog"), "dialog");
    expect(dialog.querySelector(".uninstall-subtitle")?.textContent).toContain("cask");
    expect(dialog.querySelector(".uninstall-subtitle")?.textContent).toContain("brew uninstall --cask krita");
    expect(dialog.querySelector(".uninstall-count")?.textContent).toBe("1 item found");
    const item = must(dialog.querySelector<HTMLElement>(".uninstall-item"), "item");
    expect(item.className).toContain("risky");
    expect(item.querySelector(".uninstall-badge")?.textContent).toBe("admin");
    expect(item.querySelector(".uninstall-badge.warning")?.textContent).toBe("shared");
    expect(item.querySelector(".uninstall-item-size")?.textContent).toBe("3.0 GB");
    expect(item.querySelector(".uninstall-item-note")?.textContent).toBe(
      "May be shared with other apps",
    );
    expect(item.querySelector(".uninstall-item-path")?.textContent).toBe("group-container");
    expect(dialog.querySelector(".uninstall-note")?.textContent).toBe(
      "Homebrew cask krita has no zap entries",
    );
    expect(dialog.querySelector(".uninstall-admin-note")).not.toBeNull();
    const checkbox = must(item.querySelector<HTMLInputElement>("input"), "checkbox");
    expect(checkbox.checked).toBe(true);

    const pill = must(dialog.querySelector<HTMLButtonElement>(".pill"), "toggle all");
    expect(pill.textContent).toBe("Clear");
    await click(checkbox);
    expect(checkbox.checked).toBe(false);
    expect(dialog.querySelector(".uninstall-admin-note")).toBeNull();
    expect(pill.textContent).toBe("Select all");
    await click(checkbox);
    expect(checkbox.checked).toBe(true);
    expect(pill.textContent).toBe("Clear");
    await click(pill);
    expect(checkbox.checked).toBe(false);
    await click(pill);
    expect(checkbox.checked).toBe(true);
  });

  it("removes an uninstalled row locally without reloading and clears an empty provider filter", async () => {
    let checks = 0;
    const updates = [UPDATES[1]!, UPDATES[2]!];
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult(updates));
      }
      if (command === "plan_uninstall") {
        return Promise.resolve({ ...UNINSTALL_PLAN, name: "Google Chrome" });
      }
      if (command === "uninstall_app") {
        return Promise.resolve({
          ...UNINSTALL_OK,
          key: "brew:google-chrome",
          name: "Google Chrome",
        });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(mainButton(rowByName(container, "Google Chrome")));
    await click(must(container.querySelector<HTMLButtonElement>(".filter-button"), "filter"));
    const brew = Array.from(container.querySelectorAll<HTMLButtonElement>(".filter-option")).find(
      (option) => option.textContent === "brew1",
    );
    await click(must(brew ?? null, "brew option"));
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Google Chrome",
    ]);
    await click(actionButton(rowByName(container, "Google Chrome")));
    await click(
      must(container.querySelector<HTMLButtonElement>(".uninstall-dialog .confirm-remove"), "remove"),
    );
    await settle();
    expect(checks).toBe(1);
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Krita",
    ]);
    expect(container.querySelector(".filter-button")?.className).not.toContain("active");
    expect(statusText(container)).toBe("1 update available");
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Uninstalled");
    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    expect(checks).toBe(2);
  });

  it("shows the empty preview state and uninstall result details", async () => {
    const emptyPlan: UninstallPlan = {
      name: "Krita",
      bundleId: null,
      bundlePath: null,
      method: "manual",
      command: null,
      items: [],
      adminRequired: false,
      notes: ["No application bundle was found on disk"],
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "plan_uninstall") return Promise.resolve(emptyPlan);
      if (command === "uninstall_app") {
        return Promise.resolve({
          ...UNINSTALL_OK,
          removedPaths: [],
          removedRegistryKeys: [],
          forgottenReceipts: ["org.kde.krita.pkg"],
          stoppedServices: ["org.kde.krita.agent"],
          resetPermissions: true,
        } satisfies UninstallSummary);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(actionButton(rowByName(container, "Krita")));
    const dialog = must(container.querySelector<HTMLElement>(".uninstall-dialog"), "dialog");
    expect(dialog.querySelector(".uninstall-empty")).toBeNull();
    expect(dialog.querySelector(".uninstall-note")?.textContent).toBe(
      "No application bundle was found on disk",
    );
    await click(must(dialog.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("uninstall_app", {
      key: "github:KDE.krita",
      selected: [],
    });
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").title,
    ).toContain("Removed 3 leftover(s)");
  });

  it("renders WSL updates in a collapsed secondary section with per-distro controls", async () => {
    mockCheck(COMBINED_UPDATES);
    const { container } = mount();
    await settle();

    expect(rows(container)).toHaveLength(3);
    expect(container.querySelector(".section-count")?.textContent).toBe("6");
    expect(statusText(container)).toBe("6 updates available · 3 in WSL");
    const groups = Array.from(container.querySelectorAll<HTMLElement>(".wsl-distro"));
    expect(groups.map((group) => group.querySelector(".wsl-name")?.textContent)).toEqual([
      "Arch",
      "Ubuntu",
    ]);
    expect(groups.map((group) => wslUpdateButton(group).textContent)).toEqual([
      "Update all in Arch",
      "Update all in Ubuntu",
    ]);
    expect(groups.map((group) => wslToggle(group).getAttribute("aria-expanded"))).toEqual([
      "false",
      "false",
    ]);
    expect(container.querySelectorAll(".wsl-list")).toHaveLength(0);

    const arch = wslGroup(container, "Arch");
    await click(wslToggle(arch));
    expect(wslToggle(arch).getAttribute("aria-expanded")).toBe("true");
    expect(wslRows(arch)).toHaveLength(1);
    expect(mainButton(wslRows(arch)[0]!).disabled).toBe(true);
    expect(mainButton(wslRows(arch)[0]!).title).toContain("WSL Arch");

    const ubuntu = wslGroup(container, "Ubuntu");
    await click(wslToggle(ubuntu));
    const rowsInUbuntu = wslRows(ubuntu);
    expect(rowsInUbuntu.map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "curl",
      "htop",
    ]);
    expect(rowsInUbuntu.map((row) => row.querySelector(".row-provider")?.textContent)).toEqual([
      "WSL · apt",
      "WSL · apt",
    ]);
    expect(rowsInUbuntu.map((row) => row.querySelector(".tile-icon")?.textContent)).toEqual([
      "CU",
      "HT",
    ]);
    expect(rowsInUbuntu.map((row) => row.querySelector(".version-current")?.textContent)).toEqual([
      "8.5.0",
      "—",
    ]);
    expect(rowsInUbuntu.map((row) => row.querySelector(".version-new")?.textContent)).toEqual([
      "8.5.1",
      "3.3.0",
    ]);
    expect(rowsInUbuntu[0]?.querySelector(".version-date")).toBeNull();
    expect(rowsInUbuntu[1]?.querySelector(".version-date")?.textContent).toBe("2024-01-01");
    expect(
      rowsInUbuntu.map((row) => row.querySelector(".row-action")?.getAttribute("aria-label")),
    ).toEqual(["Uninstall curl", "Uninstall htop"]);
    expect(mainButton(rowsInUbuntu[0]!).disabled).toBe(false);

    await click(mainButton(rowsInUbuntu[0]!));
    expect(rowsInUbuntu[0]?.className).toContain("selected");
    expect(wslUpdateButton(ubuntu).textContent).toBe("Update 1 in Ubuntu");
    expect(primary(container).textContent).toBe("Update");
    expect(primary(container).disabled).toBe(true);

    await click(wslToggle(ubuntu));
    expect(wslToggle(ubuntu).getAttribute("aria-expanded")).toBe("false");
    expect(wslRows(ubuntu)).toHaveLength(0);
  });

  it("shows ecosystem targets and keys in host and WSL rows", async () => {
    const calls: string[][] = [];
    const host: UpdateView = {
      package: "typescript",
      provider: "npm",
      name: "typescript",
      version: "5.9.2",
      available: "7.1.2",
      currentReleased: null,
      availableReleased: null,
      icon: null,
      target: "v22.18.0",
    };
    const npmWsl: UpdateView = {
      ...host,
      provider: "wsl",
      wslDistro: "Ubuntu",
      manager: "npm",
    };
    const pipWsl: UpdateView = {
      ...host,
      package: "requests",
      provider: "wsl",
      name: "requests",
      target: null,
      wslDistro: "Ubuntu",
      manager: "pip",
    };
    const noManager: UpdateView = {
      ...host,
      package: "odd",
      provider: "wsl",
      name: "odd",
      target: undefined,
      wslDistro: "Ubuntu",
      manager: null,
    };
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        return Promise.resolve(checkResult([host, npmWsl, pipWsl, noManager]));
      }
      if (command === "install_updates") {
        calls.push((args as { keys: string[] }).keys);
        return Promise.resolve({ succeeded: 0, failed: 0, logPath: null });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    const hostRow = rowByName(container, "typescript");
    expect(hostRow.querySelector(".row-provider")?.textContent).toBe("npm · v22.18.0");
    expect(mainButton(hostRow).title).toContain("npm · v22.18.0");
    const ubuntu = wslGroup(container, "Ubuntu");
    expect(ubuntu.querySelector(".collapsible-meta")?.textContent).toBe("npm, pip");
    await click(wslToggle(ubuntu));
    const ubuntuRows = wslRows(ubuntu);
    expect(ubuntuRows.map((row) => row.querySelector(".row-provider")?.textContent)).toEqual([
      "WSL · npm · v22.18.0",
      "WSL · pip",
      "WSL · ",
    ]);

    await click(mainButton(hostRow));
    await click(primary(container));
    expect(calls[0]).toEqual(["npm:typescript@v22.18.0"]);

    await click(wslUpdateButton(ubuntu));
    expect(calls[1]).toEqual([
      "wsl:Ubuntu:npm:typescript@v22.18.0",
      "wsl:Ubuntu:pip:requests",
      "wsl:Ubuntu::odd",
    ]);
  });

  it("shows driver updates with an uninstall action", async () => {
    const driver: UpdateView = {
      package: "d1199072-9923-44f8-b64c-1e175eb8cf7f",
      provider: "drivers",
      name: "Intel(R) Wi-Fi 6E AX210 160MHz",
      version: "23.170.0.1",
      available: "24.40.0.4",
      currentReleased: null,
      availableReleased: "2026-04-13",
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult([driver]));
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const row = must(rows(container)[0] ?? null, "driver row");
    expect(row.querySelector(".row-provider")?.textContent).toBe("drivers");
    expect(row.querySelector(".row-action")?.getAttribute("aria-label")).toBe(
      "Uninstall Intel(R) Wi-Fi 6E AX210 160MHz",
    );
    expect(row.querySelector(".version-current")?.textContent).toBe("23.170.0.1");
    expect(row.querySelector(".version-new")?.textContent).toBe("24.40.0.4");
    expect(row.querySelector(".version-date")?.textContent).toBe("2026-04-13");
  });

  it("previews and uninstalls a package inside WSL", async () => {
    const wslPlan: UninstallPlan = {
      ...UNINSTALL_PLAN,
      name: "curl",
      bundleId: null,
      bundlePath: "WSL Ubuntu",
      method: "WSL package (apt)",
      command: "wsl.exe -d Ubuntu -- apt-get -y purge curl",
      items: [],
      notes: ["The package is removed inside the Ubuntu distribution."],
      autoCleanup: false,
    };
    const calls: unknown[] = [];
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult(COMBINED_UPDATES));
      if (command === "plan_uninstall") return Promise.resolve(wslPlan);
      if (command === "uninstall_app") {
        calls.push(args);
        return Promise.resolve({
          ...UNINSTALL_OK,
          key: "wsl:Ubuntu:apt:curl",
          name: "curl",
          command: "wsl.exe -d Ubuntu -- apt-get -y purge curl",
          logPath: "C:\\logs\\operations-1.log",
        } satisfies UninstallSummary);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const ubuntu = wslGroup(container, "Ubuntu");
    await click(wslToggle(ubuntu));
    const row = wslRowByName(ubuntu, "curl");
    await click(
      must(row.querySelector<HTMLButtonElement>(".row-action"), "uninstall WSL package"),
    );
    const dialog = must(container.querySelector<HTMLElement>(".uninstall-dialog"), "dialog");
    expect(dialog.querySelector(".uninstall-title")?.textContent).toBe("Uninstall curl?");
    expect(dialog.querySelector(".uninstall-subtitle")?.textContent).toContain(
      "wsl.exe -d Ubuntu -- apt-get -y purge curl",
    );
    expect(dialog.querySelector(".uninstall-note")?.textContent).toContain("Ubuntu");
    await click(must(dialog.querySelector<HTMLButtonElement>(".confirm-remove"), "confirm"));
    await settle();
    expect(calls[0]).toEqual({ key: "wsl:Ubuntu:apt:curl", selected: [] });
    expect(
      wslRows(wslGroup(container, "Ubuntu")).map(
        (item) => item.querySelector(".row-name")?.textContent,
      ),
    ).toEqual(["htop"]);
    expect(container.querySelector(".status")?.getAttribute("title")).toContain(
      "Log: C:\\logs\\operations-1.log",
    );
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute("title"),
    ).toContain("wsl.exe -d Ubuntu -- apt-get -y purge curl");
  });

  it("updates selected WSL packages per distro and keeps host selection separate", async () => {
    const calls: Array<{ profilePath: string | null; keys: string[] }> = [];
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult(COMBINED_UPDATES));
      if (command === "install_updates") {
        calls.push(args as { profilePath: string | null; keys: string[] });
        return Promise.resolve({ succeeded: 0, failed: 0, logPath: null });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    const ubuntu = wslGroup(container, "Ubuntu");
    const arch = wslGroup(container, "Arch");
    await click(wslUpdateButton(ubuntu));
    await click(wslUpdateButton(arch));
    expect(calls.map((call) => call.keys)).toEqual([
      ["wsl:Ubuntu:apt:curl", "wsl:Ubuntu:apt:htop"],
      ["wsl:Arch:pacman:bash"],
    ]);

    await click(wslToggle(ubuntu));
    await click(mainButton(wslRowByName(ubuntu, "curl")));
    expect(wslUpdateButton(ubuntu).textContent).toBe("Update 1 in Ubuntu");
    expect(primary(container).disabled).toBe(true);
    await click(wslUpdateButton(ubuntu));
    expect(calls[2]?.keys).toEqual(["wsl:Ubuntu:apt:curl"]);

    await click(mainButton(rowByName(container, "7-Zip")));
    expect(primary(container).textContent).toBe("Update 1");
    await click(primary(container));
    expect(calls[3]?.keys).toEqual(["winget:7zip.7zip"]);
  });

  it("removes updated WSL rows locally after result events", async () => {
    const gate = deferred<{ succeeded: number; failed: number; logPath: string | null }>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(COMBINED_UPDATES));
      if (command === "install_updates") {
        return gate.promise;
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    const ubuntu = wslGroup(container, "Ubuntu");
    await click(wslToggle(ubuntu));
    await click(wslUpdateButton(ubuntu));
    expect(mocks.invoke).toHaveBeenCalledWith("install_updates", {
      profilePath: null,
      keys: ["wsl:Ubuntu:apt:curl", "wsl:Ubuntu:apt:htop"],
    });
    emit("install-result", {
      package: "curl",
      name: "curl",
      key: "wsl:Ubuntu:apt:curl",
      ok: true,
      error: null,
    });
    emit("install-result", {
      package: "htop",
      name: "htop",
      key: "wsl:Ubuntu:apt:htop",
      ok: true,
      error: null,
    });
    await settle();
    gate.resolve({ succeeded: 2, failed: 0, logPath: null });
    await settle();

    expect(
      Array.from(container.querySelectorAll(".wsl-name")).map((item) => item.textContent),
    ).toEqual(["Arch"]);
    expect(rows(container)).toHaveLength(3);
    expect(statusText(container)).toBe("4 updates available · 1 in WSL");
  });

  it("filters WSL updates by distro search and provider menu", async () => {
    mockCheck(COMBINED_UPDATES);
    const { container } = mount();
    await settle();

    await click(toggleButton(container));
    await typeQuery(container, "Ubuntu");
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelector(".section-count")?.textContent).toBe("2");
    expect(
      Array.from(container.querySelectorAll(".wsl-name")).map((item) => item.textContent),
    ).toEqual(["Ubuntu"]);
    expect(container.querySelector(".section-head .pill")).toBeNull();

    await typeQuery(container, "apt");
    expect(
      Array.from(container.querySelectorAll(".wsl-name")).map((item) => item.textContent),
    ).toEqual(["Ubuntu"]);
    await typeQuery(container, "zzz");
    expect(container.querySelector(".wsl-distro")).toBeNull();
    expect(container.querySelector(".empty-title")?.textContent).toBe("No matches");
    await click(must(container.querySelector<HTMLButtonElement>(".search-clear"), "clear search"));
    await click(toggleButton(container));
    expect(rows(container)).toHaveLength(3);
    expect(container.querySelectorAll(".wsl-distro")).toHaveLength(2);

    await click(must(container.querySelector<HTMLButtonElement>(".filter-button"), "filter"));
    const options = Array.from(container.querySelectorAll<HTMLButtonElement>(".filter-option"));
    expect(options.map((option) => option.textContent)).toContain("wsl3");
    const wsl = options.find((option) => option.textContent === "wsl3");
    await click(must(wsl ?? null, "wsl filter"));
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelectorAll(".wsl-distro")).toHaveLength(2);
    expect(container.querySelector(".section-head .pill")).toBeNull();
  });

  it("lists and cleans orphaned apps and broken shortcuts", async () => {
    const cleanGate = deferred<LeftoverSummary>();
    const cleanCalls: unknown[] = [];
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult([], [], LEFTOVERS));
      if (command === "clean_leftover") {
        cleanCalls.push(args);
        if (cleanCalls.length === 1) return cleanGate.promise;
        if (cleanCalls.length === 2) {
          return Promise.resolve({ name: "Gone Shortcut", removed: [], warnings: ["locked"] });
        }
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();

    expect(container.querySelector(".empty")).toBeNull();
    expect(statusText(container)).toBe("2 leftovers can be cleaned");
    const toggle = must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers toggle");
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.querySelector(".collapsible-name")?.textContent).toBe("Leftovers");
    expect(toggle.querySelector(".collapsible-count")?.textContent).toBe("2");
    const listRows = () => Array.from(container.querySelectorAll<HTMLElement>(".leftover-row"));
    expect(listRows()).toHaveLength(0);
    await click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(listRows()).toHaveLength(2);
    expect(listRows().map((row) => row.querySelector(".leftover-kind")?.textContent)).toEqual([
      "App",
      "Shortcut",
    ]);
    expect(listRows().map((row) => row.querySelector(".leftover-name")?.textContent)).toEqual([
      "Gone App",
      "Gone Shortcut",
    ]);
    expect(listRows().map((row) => row.querySelector(".leftover-detail")?.textContent)).toEqual([
      "Uninstall entry left behind; C:\\Gone is gone",
      "C:\\Apps\\Gone.lnk → C:\\Apps\\Gone.exe (target missing)",
    ]);

    expect(
      must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete").getAttribute(
        "aria-label",
      ),
    ).toBe("Delete leftover Gone App");
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete"));
    expect(listRows()[0]!.querySelector(".row-confirm")).not.toBeNull();
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".confirm-cancel"), "cancel"));
    expect(listRows()[0]!.querySelector(".row-confirm")).toBeNull();

    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete"));
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    expect(cleanCalls[0]).toEqual({ id: LEFTOVERS[0]!.id });
    expect(
      must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh").disabled,
    ).toBe(true);
    cleanGate.resolve({
      name: "Gone App",
      removed: ["C:\\Gone", "registry: HKLM\\Uninstall\\Gone"],
      warnings: [],
    });
    await settle();
    expect(listRows()).toHaveLength(1);
    expect(container.querySelector(".activity-name")?.textContent).toBe("Gone App");
    expect(container.querySelector(".activity-item")?.getAttribute("title")).toBe(
      "C:\\Gone\nregistry: HKLM\\Uninstall\\Gone",
    );
    expect(statusText(container)).toBe("1 leftover can be cleaned");

    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete"));
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    expect(cleanCalls[1]).toEqual({ id: LEFTOVERS[1]!.id });
    expect(listRows()).toHaveLength(0);
    expect(statusText(container)).toBe("Everything is up to date");
    expect(container.querySelector(".activity-detail")?.textContent).toBe(
      "Cleaned up · 1 warning",
    );
  });

  it("removes reviewed leftovers and drops entries that are already gone", async () => {
    let cleanCalls = 0;
    const items: LeftoverView[] = [
      {
        id: "orphandata:ru.mawo.desktop",
        kind: "orphanedData",
        name: "ru.mawo.desktop",
        detail: "No installed application owns ~/Library/Caches/ru.mawo.desktop",
        path: "/Users/x/Library/Caches/ru.mawo.desktop",
        risk: "review",
        sizeBytes: 16,
      },
      {
        id: "shortcut:gone",
        kind: "brokenShortcut",
        name: "Gone",
        detail: "C:\\Gone.lnk -> C:\\Gone.exe (target missing)",
      },
    ];
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult([], [], items));
      if (command === "clean_leftover") {
        cleanCalls += 1;
        if (cleanCalls === 1) {
          return Promise.resolve({
            name: "ru.mawo.desktop",
            removed: ["/Users/x/Library/Caches/ru.mawo.desktop"],
            notes: ["Review item removed; undo restores it from quarantine"],
            warnings: [],
          } satisfies LeftoverSummary);
        }
        return Promise.reject("leftover was not found; refresh the list");
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "toggle"));
    const listRows = () => Array.from(container.querySelectorAll<HTMLElement>(".leftover-row"));
    expect(listRows()).toHaveLength(2);
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete"));
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    expect(listRows()).toHaveLength(1);
    const firstActivity = must(container.querySelector<HTMLElement>(".activity-item"), "activity");
    expect(firstActivity.querySelector(".activity-detail")?.textContent).toBe("Cleaned up");
    expect(firstActivity.getAttribute("title")).toContain("undo restores it from quarantine");

    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete"));
    await click(must(listRows()[0]!.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    expect(listRows()).toHaveLength(0);
    expect(container.querySelector(".leftover-list")).toBeNull();
    expect(container.querySelector(".notice-title")).toBeNull();
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Already removed");
    expect(statusText(container)).toBe("Everything is up to date");
  });

  it("puts collapsed WSL and Leftovers lists at the bottom in the same style", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve(checkResult(COMBINED_UPDATES, [], LEFTOVERS));
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const sections = Array.from(
      container.querySelectorAll<HTMLElement>(".content > .collapsible-section"),
    );
    expect(sections).toHaveLength(2);
    expect(sections[0]?.querySelector(".collapsible-badge")?.textContent).toBe("WSL");
    expect(sections[1]?.querySelector(".collapsible-name")?.textContent).toBe("Leftovers");
    for (const section of sections) {
      const toggle = must(
        section.querySelector<HTMLButtonElement>(".collapsible-toggle"),
        "collapse toggle",
      );
      expect(toggle.getAttribute("aria-expanded")).toBe("false");
    }
    expect(container.querySelectorAll(".wsl-list, .leftover-list")).toHaveLength(0);
    expect(sections[0]?.previousElementSibling?.className).toContain("update-list");
  });

  it("lists and cleans WSL residual configuration and orphaned packages", async () => {
    const wslLeftovers: LeftoverView[] = [
      {
        id: "wsl:Ubuntu:apt:config:old-app",
        kind: "wslResidualConfig",
        name: "old-app",
        detail: "WSL Ubuntu (apt) · Configuration files left behind",
      },
      {
        id: "wsl:Ubuntu:apt:orphan:libslirp0",
        kind: "wslOrphanedPackage",
        name: "libslirp0",
        detail: "WSL Ubuntu (apt) · Installed dependency nothing requires",
      },
    ];
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult([], [], wslLeftovers));
      if (command === "clean_leftover") {
        return Promise.resolve({
          name: "old-app",
          removed: ["package: wsl:Ubuntu:old-app"],
          warnings: [],
          logPath: "C:\\logs\\operations-2.log",
        } satisfies LeftoverSummary);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const rows = () => Array.from(container.querySelectorAll<HTMLElement>(".leftover-row"));
    expect(rows()).toHaveLength(0);
    await click(must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers toggle"));
    expect(rows().map((row) => row.querySelector(".leftover-kind")?.textContent)).toEqual([
      "WSL config",
      "WSL orphan",
    ]);
    await click(
      must(rows()[0]!.querySelector<HTMLButtonElement>(".row-action"), "delete leftover"),
    );
    await click(
      must(rows()[0]!.querySelector<HTMLButtonElement>(".confirm-remove"), "confirm"),
    );
    expect(rows()).toHaveLength(1);
    expect(container.querySelector(".status")?.getAttribute("title")).toContain(
      "Log: C:\\logs\\operations-2.log",
    );
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute("title"),
    ).toBe("package: wsl:Ubuntu:old-app");
  });

  it("reports a leftover cleanup failure and clears it on refresh", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve(checkResult([], [], LEFTOVERS.slice(0, 1)));
      }
      if (command === "clean_leftover") return Promise.reject("access denied");
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers toggle"));
    await click(
      must(container.querySelector<HTMLButtonElement>(".leftover-row .row-action"), "delete"),
    );
    await click(
      must(container.querySelector<HTMLButtonElement>(".leftover-row .confirm-remove"), "remove"),
    );
    expect(container.querySelector(".leftover-row")).not.toBeNull();
    expect(container.querySelector(".activity-detail")?.textContent).toBe("access denied");
    expect(container.querySelector(".notice-title")?.textContent).toBe("Could not clean leftover");
    expect(container.querySelector(".notice-text")?.textContent).toBe("access denied");
    expect(statusText(container)).toBe("Something went wrong");

    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    expect(checks).toBe(2);
    expect(container.querySelector(".notice-title")).toBeNull();
    expect(statusText(container)).toBe("1 leftover can be cleaned");
  });

  it("previews and runs a Windows uninstall without a leftover checklist", async () => {
    const windowsPlan: UninstallPlan = {
      ...UNINSTALL_PLAN,
      name: "7-Zip",
      bundleId: null,
      bundlePath: "C:/Program Files/7-Zip",
      method: "Windows uninstaller",
      command: "unins000.exe /VERYSILENT",
      items: [],
      notes: [
        "The uninstaller runs and leftover files and shortcuts are cleaned up automatically.",
      ],
      autoCleanup: true,
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "plan_uninstall") return Promise.resolve(windowsPlan);
      if (command === "uninstall_app") {
        return Promise.resolve({
          ...UNINSTALL_OK,
          key: "winget:7zip.7zip",
          name: "7-Zip",
        } satisfies UninstallSummary);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(actionButton(rowByName(container, "7-Zip")));
    const dialog = must(container.querySelector<HTMLElement>(".uninstall-dialog"), "dialog");
    expect(dialog.querySelector(".uninstall-subtitle")?.textContent).toContain(
      "Windows uninstaller",
    );
    expect(dialog.querySelector(".uninstall-subtitle")?.textContent).toContain(
      "unins000.exe /VERYSILENT",
    );
    expect(dialog.querySelector(".uninstall-empty")?.textContent).toBe(
      "Leftover files and shortcuts will be cleaned up automatically.",
    );
    expect(dialog.querySelector(".uninstall-count")).toBeNull();
    await click(must(dialog.querySelector<HTMLButtonElement>(".confirm-remove"), "remove"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("uninstall_app", {
      key: "winget:7zip.7zip",
      selected: [],
    });
    expect(rows(container)).toHaveLength(2);
  });

  it("uses the macOS titlebar layout without the custom close button", async () => {
    const original = navigator.platform;
    Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
    try {
      mockCheck();
      const { container } = mount();
      await settle();
      expect(must(container.querySelector(".window"), "window").className).toContain("mac");
      expect(container.querySelector(".titlebar-drag")).not.toBeNull();
      expect(container.querySelector(".window-close")).toBeNull();
    } finally {
      Object.defineProperty(navigator, "platform", { value: original, configurable: true });
    }
  });
});

describe("v0.4 features", () => {
  const RICH_UPDATES: UpdateView[] = [
    {
      package: "7zip.7zip",
      provider: "winget",
      name: "7-Zip",
      version: "26.02",
      available: "26.06",
      currentReleased: null,
      availableReleased: null,
    },
    {
      package: "KDE.krita",
      provider: "github",
      name: "Krita",
      version: "5.2.0",
      available: "5.2.2",
      currentReleased: null,
      availableReleased: "2026-01-02",
      releaseNotes: "Fixed brush lag on large canvases.",
      releaseUrl: "https://example.invalid/krita",
    },
    {
      package: "url.only",
      provider: "",
      name: "UrlOnly",
      version: "1",
      available: "2",
      currentReleased: null,
      availableReleased: null,
      releaseUrl: "https://example.invalid/only",
    },
  ];

  const RICH_LEFTOVERS: LeftoverView[] = [
    {
      id: "autostart:/tmp/agent.plist",
      kind: "orphanedAutostart",
      name: "OldAgent",
      detail: "LaunchAgent runs missing program",
      reason: "Autostart program missing",
      sizeBytes: 20480,
      risk: "safe",
    },
    {
      id: "orphandata:/tmp/com.gone.app",
      kind: "orphanedData",
      name: "com.gone.app",
      detail: "No installed app owns this folder",
      reason: "Bundle id unused",
      sizeBytes: 10,
      risk: "review",
    },
    {
      id: "registry:gone",
      kind: "orphanedApp",
      name: "Gone",
      detail: "Uninstall entry left behind",
      path: null,
    },
  ];

  it("renders notes, skip, doctor badge, history, leftovers and undo", async () => {
    let quarantineCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: RICH_UPDATES,
          errors: [],
          leftovers: RICH_LEFTOVERS,
          unmanaged: [],
        });
      }
      if (command === "operation_history") {
        return Promise.resolve([
          {
            timestamp: 1,
            action: "install",
            name: "7-Zip",
            package: "7zip.7zip",
            ok: true,
            detail: "updated to 26.06",
          },
          { timestamp: 2, action: "uninstall", name: "Krita", ok: false, detail: "denied" },
        ]);
      }
      if (command === "doctor_checks") {
        return Promise.resolve([{ id: "cache", label: "Cache", status: "ok", detail: "writable" }]);
      }
      if (command === "quarantine_list") {
        quarantineCalls += 1;
        return Promise.resolve(
          quarantineCalls === 1
            ? [{ id: "op1", createdAt: 1, label: "Krita", items: [] }]
            : [],
        );
      }
      if (command === "skip_update") return Promise.resolve();
      if (command === "undo_quarantine") {
        return Promise.resolve({
          id: "op1",
          restoredPaths: ["/tmp/restored"],
          restoredRegistryKeys: [],
          warnings: ["review item"],
        });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();

    const activityRows = () => Array.from(container.querySelectorAll<HTMLElement>(".activity-item"));
    expect(activityRows()).toHaveLength(2);
    expect(activityRows()[0]?.querySelector(".activity-detail")?.textContent).toBe(
      "uninstall · denied",
    );
    expect(activityRows()[1]?.getAttribute("title")).toBe(
      "install 7-Zip (7zip.7zip): updated to 26.06",
    );
    expect(activityRows()[0]?.getAttribute("title")).toBe("uninstall Krita: denied");

    const badge = must(container.querySelector<HTMLElement>(".doctor-badge"), "doctor badge");
    expect(badge.querySelector(".icon-svg")).not.toBeNull();
    expect(badge.textContent).toBe("");
    expect(badge.className).toBe("ghost-button doctor-badge");
    expect(badge.title).toBe("OK: Cache: writable");

    const undo = must(
      container.querySelector<HTMLButtonElement>(".undo-button"),
      "undo button",
    );
    expect(undo.title).toBe("Undo: restore Krita");
    await click(undo);
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("undo_quarantine", { id: null });
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("restored: /tmp/restored\nwarning: review item");
    expect(container.querySelector(".undo-button")).toBeNull();

    await click(
      must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers toggle"),
    );
    const leftoverRows = Array.from(container.querySelectorAll<HTMLElement>(".leftover-row"));
    expect(leftoverRows.map((row) => row.querySelector(".leftover-kind")?.textContent)).toEqual([
      "Autostart",
      "Orphaned data",
      "App",
    ]);
    expect(leftoverRows[0]?.querySelector(".leftover-size")?.textContent).toBe("20 KB");
    expect(leftoverRows[1]?.querySelector(".leftover-size")?.textContent).toBe("10 B");
    expect(leftoverRows[1]?.querySelector(".leftover-risk")?.textContent).toBe("review");
    expect(leftoverRows[0]?.querySelector(".leftover-size")).not.toBeNull();
    expect(leftoverRows[2]?.querySelector(".leftover-size")).toBeNull();
    expect(leftoverRows[2]?.querySelector(".leftover-risk")).toBeNull();
    expect(
      must(leftoverRows[0]?.querySelector<HTMLElement>(".leftover-detail"), "detail").textContent,
    ).toContain("Autostart program missing");
    expect(
      must(leftoverRows[2]?.querySelector<HTMLElement>(".leftover-detail"), "detail").title,
    ).toBe("Uninstall entry left behind");

    const notesButton = (name: string) =>
      must(
        rowByName(container, name).querySelector<HTMLButtonElement>(".row-notes"),
        `notes ${name}`,
      );
    await click(notesButton("Krita"));
    const dialog = () => container.querySelector<HTMLElement>(".notes-dialog");
    const overlay = () =>
      container.querySelector<HTMLElement>('.uninstall-overlay[aria-label="Release notes for Krita"]');
    expect(must(dialog(), "notes dialog").querySelector(".uninstall-subtitle")?.textContent).toBe(
      "5.2.0 → 5.2.2 · github · 2026-01-02",
    );
    expect(dialog()?.querySelector(".notes-text")?.textContent).toBe(
      "Fixed brush lag on large canvases.",
    );
    expect(dialog()?.querySelector(".notes-url")?.textContent).toBe(
      "https://example.invalid/krita",
    );
    overlay()?.click();
    await settle();
    expect(dialog()).toBeNull();
    await click(notesButton("Krita"));
    await click(
      must(
        must(dialog() ?? null, "notes dialog").querySelector<HTMLButtonElement>(
          ".uninstall-actions .pill",
        ),
        "close",
      ),
    );
    await settle();
    expect(dialog()).toBeNull();

    await click(notesButton("UrlOnly"));
    expect(
      container.querySelector(".notes-dialog .uninstall-empty")?.textContent,
    ).toBe("No release notes provided.");
    expect(container.querySelector(".notes-url")?.textContent).toBe(
      "https://example.invalid/only",
    );
    await click(must(container.querySelector<HTMLButtonElement>(".notes-dialog .uninstall-actions .pill"), "close"));
    await settle();

    await click(mainButton(rowByName(container, "Krita")));
    expect(primary(container).textContent).toBe("Update 1");
    await click(notesButton("Krita"));
    expect(dialog()).not.toBeNull();
    await click(
      must(rowByName(container, "Krita").querySelector<HTMLButtonElement>(".row-skip"), "skip"),
    );
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("skip_update", {
      profilePath: null,
      key: "github:KDE.krita",
    });
    expect(dialog()).toBeNull();
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "7-Zip",
      "UrlOnly",
    ]);
    expect(primary(container).textContent).toBe("Update");
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity")
        .querySelector(".activity-detail")?.textContent,
    ).toBe("Skipped 5.2.2");
  });

  it("reports skip errors and leaves the row in place", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: UPDATES, errors: [] });
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      if (command === "skip_update") return Promise.reject("denied");
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await click(
      must(
        rowByName(container, "7-Zip").querySelector<HTMLButtonElement>(".row-skip"),
        "skip",
      ),
    );
    await settle();
    expect(rows(container)).toHaveLength(3);
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("denied");
  });

  it("shows skip and restore loaders, lists skipped updates and restores them", async () => {
    const skipGate = deferred<void>();
    const restoreGate = deferred<UpdateView>();
    const krita = UPDATES[1]!;
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "skip_update") return skipGate.promise;
      if (command === "unskip_update") {
        expect(args).toEqual({
          profilePath: null,
          key: "github:KDE.krita",
          version: "5.2.2",
        });
        return restoreGate.promise;
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    const skipButton = must(
      rowByName(container, "Krita").querySelector<HTMLButtonElement>(".row-skip"),
      "skip",
    );
    skipButton.click();
    await settle();
    expect(skipButton.disabled).toBe(true);
    expect(skipButton.getAttribute("aria-busy")).toBe("true");
    expect(skipButton.getAttribute("aria-label")).toBe("Skipping Krita 5.2.2");
    expect(skipButton.querySelector(".spinner")).not.toBeNull();
    expect(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh").disabled).toBe(
      true,
    );
    skipGate.resolve();
    await settle();
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "7-Zip",
      "Google Chrome",
    ]);
    expect(statusText(container)).toBe("2 updates available · 1 skipped");
    const skippedToggle = must(
      container.querySelector<HTMLButtonElement>(".skipped-toggle"),
      "skipped toggle",
    );
    expect(skippedToggle.getAttribute("aria-expanded")).toBe("false");
    expect(container.querySelector(".skipped-section .collapsible-count")?.textContent).toBe("1");
    await click(skippedToggle);
    expect(skippedToggle.getAttribute("aria-expanded")).toBe("true");
    const skippedRow = must(container.querySelector<HTMLElement>(".skipped-row"), "skipped row");
    expect(skippedRow.querySelector(".row-name")?.textContent).toBe("Krita");
    expect(skippedRow.querySelector(".row-provider")?.textContent).toBe("github");
    expect(
      skippedRow.querySelector(".skipped-version")?.getAttribute("title"),
    ).toBe("5.2.0 → 5.2.2");
    expect(skippedRow.querySelector(".skipped-version")?.textContent).toContain("5.2.0");
    expect(skippedRow.querySelector(".skipped-version")?.textContent).toContain("5.2.2");
    expect(skippedRow.querySelector(".skipped-arrow")).not.toBeNull();
    const restoreButton = must(
      skippedRow.querySelector<HTMLButtonElement>(".skipped-restore"),
      "restore",
    );
    restoreButton.click();
    await settle();
    expect(restoreButton.disabled).toBe(true);
    expect(restoreButton.getAttribute("aria-busy")).toBe("true");
    expect(restoreButton.textContent).toContain("Restoring…");
    expect(restoreButton.querySelector(".spinner")).not.toBeNull();
    restoreGate.resolve(krita);
    await settle();
    expect(container.querySelector(".skipped-section")).toBeNull();
    expect(container.querySelector(".skipped-row")).toBeNull();
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "7-Zip",
      "Google Chrome",
      "Krita",
    ]);
    expect(statusText(container)).toBe("3 updates available");
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity")
        .querySelector(".activity-detail")?.textContent,
    ).toBe("Restored 5.2.2");
  });

  it("keeps skipped updates when restoring fails and does not show the up-to-date empty state", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          skipped: [{ ...UPDATES[1]!, icon: "data:image/png;base64,abc" }],
          errors: [],
        });
      }
      if (command === "unskip_update") return Promise.reject("denied");
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    expect(container.querySelector(".empty")).toBeNull();
    expect(statusText(container)).toBe("1 skipped update");
    const skippedToggle = must(
      container.querySelector<HTMLButtonElement>(".skipped-toggle"),
      "skipped toggle",
    );
    await click(skippedToggle);
    await click(skippedToggle);
    expect(container.querySelector(".skipped-row")).toBeNull();
    await click(skippedToggle);
    expect(container.querySelector(".skipped-row .app-icon")).not.toBeNull();
    const restoreButton = must(
      container.querySelector<HTMLButtonElement>(".skipped-restore"),
      "restore",
    );
    await click(restoreButton);
    expect(container.querySelector(".skipped-row")).not.toBeNull();
    expect(restoreButton.getAttribute("aria-busy")).toBe("false");
    expect(restoreButton.querySelector(".spinner")).toBeNull();
    expect(statusText(container)).toBe("1 skipped update");
    const activity = must(container.querySelector<HTMLElement>(".activity-item"), "activity");
    expect(activity.querySelector(".activity-detail")?.textContent).toBe("denied");
    expect(activity.getAttribute("title")).toBe("denied");
  });

  it("appends newly skipped updates to the existing skipped list", async () => {
    const prior = {
      package: "Old.App",
      provider: "winget",
      name: "Old App",
      version: "1.0",
      available: "2.0",
      currentReleased: null,
      availableReleased: null,
      releaseNotes: null,
      releaseUrl: null,
      icon: null,
    };
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: UPDATES,
          skipped: [prior],
          errors: [],
        });
      }
      if (command === "skip_update") return Promise.resolve();
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    expect(statusText(container)).toBe("3 updates available · 1 skipped");
    await click(
      must(rowByName(container, "7-Zip").querySelector<HTMLButtonElement>(".row-skip"), "skip"),
    );
    expect(statusText(container)).toBe("2 updates available · 2 skipped");
    expect(container.querySelector(".skipped-section .collapsible-count")?.textContent).toBe("2");
    await click(must(container.querySelector<HTMLButtonElement>(".skipped-toggle"), "skipped"));
    expect(
      Array.from(container.querySelectorAll(".skipped-row .row-name")).map(
        (row) => row.textContent,
      ),
    ).toEqual(["Old App", "7-Zip"]);
  });

  it("opens diagnostics from the footer badge and explains unmanaged apps", async () => {
    let doctorCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Loose One", reason: "No provider covers this app." }],
        });
      }
      if (command === "doctor_checks") {
        doctorCalls += 1;
        return Promise.resolve([
          { id: "cache", label: "Cache", status: "ok", detail: "writable" },
          { id: "token", label: "Token", status: "warn", detail: "missing" },
          { id: "brew", label: "Homebrew", status: "fail", detail: "not found" },
        ]);
      }
      if (command === "operation_history" || command === "quarantine_list") {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    const unmanagedToggle = must(
      container.querySelector<HTMLButtonElement>(".unmanaged-toggle"),
      "unmanaged toggle",
    );
    expect(unmanagedToggle.getAttribute("aria-expanded")).toBe("false");
    expect(unmanagedToggle.querySelector(".collapsible-name")?.textContent).toBe(
      "No update source",
    );
    expect(unmanagedToggle.querySelector(".collapsible-count")?.textContent).toBe("1");
    expect(container.querySelector(".unmanaged-row")).toBeNull();
    await click(unmanagedToggle);
    expect(unmanagedToggle.getAttribute("aria-expanded")).toBe("true");
    const help = must(
      container.querySelector<HTMLButtonElement>(".unmanaged-help"),
      "unmanaged help",
    );
    await click(help);
    expect(container.querySelector(".unmanaged-reason")?.textContent).toBe(
      "No provider covers this app.",
    );
    await click(help);
    expect(container.querySelector(".unmanaged-reason")).toBeNull();
    const badge = must(
      container.querySelector<HTMLButtonElement>(".doctor-badge"),
      "doctor badge",
    );
    expect(badge.type).toBe("button");
    await click(badge);
    expect(container.querySelector(".doctor-dialog")).not.toBeNull();
    const doctorRows = Array.from(container.querySelectorAll<HTMLElement>(".doctor-row"));
    expect(doctorRows).toHaveLength(3);
    for (const row of doctorRows) {
      expect(row.querySelector(".doctor-status .icon-svg")).not.toBeNull();
      expect(row.querySelector(".doctor-status")?.textContent).toBe("");
    }
    await click(
      must(container.querySelector<HTMLButtonElement>(".doctor-dialog .pill"), "check again"),
    );
    expect(doctorCalls).toBe(2);
    await click(
      must(
        container.querySelector<HTMLButtonElement>(".doctor-dialog .confirm-cancel"),
        "close diagnostics",
      ),
    );
    expect(container.querySelector(".doctor-dialog")).toBeNull();
    await click(badge);
    const overlay = must(
      container.querySelector<HTMLElement>(
        '.uninstall-overlay[aria-label="Environment diagnostics"]',
      ),
      "diagnostics overlay",
    );
    overlay.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(container.querySelector(".doctor-dialog")).toBeNull();
  });

  it("searches sources, previews repositories, accepts a GitHub link and adds the rule", async () => {
    let checks = 0;
    let previewCalls = 0;
    const firstPreview = deferred<{
      fullName: string;
      description: string | null;
      stars: number;
      htmlUrl: string | null;
      language: string | null;
      pushedAt: string | null;
      archived: boolean;
      fork: boolean;
      latestTag: string | null;
      latestReleased: string | null;
      compatibleAssets: string[];
      selectedAsset: string | null;
      warning: string | null;
    }>();
    const candidates = [
      {
        fullName: "amnezia-vpn/amnezia-client",
        description: "Amnezia VPN desktop client",
        stars: 5000,
        language: "C++",
        pushedAt: "2026-12-01T10:00:00Z",
        archived: false,
        fork: false,
        htmlUrl: "https://github.com/amnezia-vpn/amnezia-client",
      },
      {
        fullName: "other/tool",
        description: null,
        stars: 5,
        language: null,
        pushedAt: null,
        archived: true,
        fork: true,
        htmlUrl: null,
      },
    ];
    const goodPreview = {
      fullName: "amnezia-vpn/amnezia-client",
      description: "Amnezia VPN desktop client",
      stars: 5000,
      htmlUrl: "https://github.com/amnezia-vpn/amnezia-client",
      language: "C++",
      pushedAt: "2026-12-01T10:00:00Z",
      archived: false,
      fork: false,
      latestTag: "5.1.1.10",
      latestReleased: "2026-12-01",
      compatibleAssets: ["AmneziaVPN_5.1.1.10_windows_x64.exe"],
      selectedAsset: "AmneziaVPN_5.1.1.10_windows_x64.exe",
      warning: null,
    };
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve({
          updates: UPDATES,
          errors: [],
          unmanaged: [{ name: "AmneziaVPN", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") {
        expect(args).toEqual({ name: "AmneziaVPN" });
        return Promise.resolve(candidates);
      }
      if (command === "preview_source") {
        previewCalls += 1;
        if (previewCalls === 1) return firstPreview.promise;
        const repo = (args as { repo?: string }).repo;
        if (repo === "other/tool") {
          return Promise.resolve({
            fullName: "other/tool",
            description: null,
            stars: 5,
            htmlUrl: null,
            language: null,
            pushedAt: null,
            archived: true,
            fork: true,
            latestTag: null,
            latestReleased: null,
            compatibleAssets: [],
            selectedAsset: null,
            warning: "the latest release has no installer asset for this platform",
          });
        }
        return Promise.resolve(goodPreview);
      }
      if (command === "learn_app") {
        return Promise.resolve({
          repo: "amnezia-vpn/amnezia-client",
          update: {
            package: "amnezia-vpn/amnezia-client",
            provider: "github",
            name: "AmneziaVPN",
            version: "5.1.1",
            available: "5.1.2",
            currentReleased: null,
            availableReleased: "2026-12-01",
            releaseNotes: null,
            releaseUrl: null,
            icon: null,
          },
          checkError: null,
        });
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    const findButton = must(
      container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"),
      "find source",
    );
    await click(findButton);
    await settle();
    await settle();
    expect(container.querySelector(".source-dialog")).not.toBeNull();
    expect(container.querySelectorAll(".source-candidate")).toHaveLength(2);
    expect(container.querySelector(".source-candidate.selected")?.textContent).toContain(
      "amnezia-vpn/amnezia-client",
    );
    expect(container.querySelector(".source-candidate-desc")?.textContent).toBe(
      "Amnezia VPN desktop client",
    );
    expect(container.querySelector(".source-candidate-meta")?.textContent).toContain("C++");
    expect(container.querySelector(".source-preview")).toBeNull();
    expect(container.querySelector(".source-candidate:disabled")).not.toBeNull();
    firstPreview.resolve(goodPreview);
    await settle();
    expect(container.querySelector(".source-preview-title")?.textContent).toBe(
      "amnezia-vpn/amnezia-client",
    );
    expect(container.querySelector(".source-preview-meta")?.textContent).toBe(
      "Latest release: 5.1.1.10 (2026-12-01)",
    );
    expect(container.querySelector(".source-preview-asset")?.textContent).toContain(
      "AmneziaVPN_5.1.1.10_windows_x64.exe",
    );
    const candidateButtons = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>(".source-candidate"));
    await click(candidateButtons()[1]!);
    await settle();
    expect(container.querySelector(".source-warning")?.textContent).toContain("no installer asset");
    expect(
      must(container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"), "add")
        .disabled,
    ).toBe(true);
    const input = must(container.querySelector<HTMLInputElement>(".source-url"), "source url");
    input.value = "";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".source-manual .pill"), "check link"));
    expect(container.querySelector(".source-error")?.textContent).toBe(
      "Enter a GitHub repository URL or owner/repo",
    );
    expect(previewCalls).toBe(2);
    input.value = "https://github.com/amnezia-vpn/amnezia-client/";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".source-manual .pill"), "check link"));
    await settle();
    expect(previewCalls).toBe(3);
    const assetSelect = must(
      container.querySelector<HTMLSelectElement>(".source-asset-field select"),
      "asset select",
    );
    assetSelect.value = "AmneziaVPN_5.1.1.10_windows_x64.exe";
    assetSelect.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    const addButton = must(
      container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"),
      "add source",
    );
    expect(addButton.disabled).toBe(false);
    await click(addButton);
    expect(mocks.invoke).toHaveBeenCalledWith("learn_app", {
      profilePath: null,
      name: "AmneziaVPN",
      repo: "amnezia-vpn/amnezia-client",
      asset: "AmneziaVPN_5.1.1.10_windows_x64.exe",
    });
    await settle();
    await settle();
    expect(container.querySelector(".source-dialog")).toBeNull();
    expect(checks).toBe(1);
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity")
        .querySelector(".activity-detail")?.textContent,
    ).toBe("Found source amnezia-vpn/amnezia-client");
    expect(container.querySelector(".unmanaged-section")).toBeNull();
    expect(rowByName(container, "AmneziaVPN").querySelector(".version-new")?.textContent).toBe(
      "5.1.2",
    );
  });

  it("still shows package candidates when GitHub search fails", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Mystery", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") return Promise.reject("GitHub rate limit exceeded");
      if (command === "search_package_sources") {
        return Promise.resolve([
          { name: "Mystery", id: "Vendor.Mystery", version: null, source: "winget" },
        ]);
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "find"));
    await settle();
    expect(container.querySelector(".source-dialog")).not.toBeNull();
    expect(container.querySelector(".source-error")?.textContent).toContain(
      "GitHub search failed",
    );
    expect(container.querySelector(".source-candidate.selected")?.textContent).toContain(
      "Vendor.Mystery",
    );
  });

  it("finds and saves a winget package source from the unmanaged list", async () => {
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Discord", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") return Promise.resolve([]);
      if (command === "search_package_sources") {
        expect(args).toEqual({ name: "Discord" });
        return Promise.resolve([
          { name: "Discord PTB", id: "Discord.Discord.PTB", version: null, source: "winget" },
          { name: "Discord", id: "Discord.Discord", version: "1.0.9275", source: "winget" },
        ]);
      }
      if (command === "learn_package_app") {
        expect(args).toEqual({
          profilePath: null,
          name: "Discord",
          provider: "winget",
          id: "Discord.Discord",
        });
        return Promise.resolve({
          repo: "Discord.Discord",
          update: null,
          skipped: null,
          upToDate: {
            name: "Discord",
            version: "1.0.9275",
            provider: "winget",
            source: "Discord.Discord",
            icon: null,
          },
          checkError: null,
        });
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "find"));
    await settle();
    expect(container.querySelector(".source-dialog")).not.toBeNull();
    expect(container.querySelector(".source-candidate.selected")?.textContent).toContain(
      "Discord.Discord.PTB",
    );
    expect(container.querySelector(".source-preview-title")?.textContent).toBe(
      "Discord.Discord.PTB",
    );
    await click(
      must(
        container.querySelectorAll<HTMLButtonElement>(".source-candidate")[1] ?? null,
        "second package candidate",
      ),
    );
    expect(container.querySelector(".source-candidate.selected")?.textContent).toContain(
      "Discord.Discord",
    );
    expect(container.querySelector(".source-preview-title")?.textContent).toBe("Discord.Discord");
    const addButton = must(
      container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"),
      "add source",
    );
    expect(addButton.disabled).toBe(false);
    await click(addButton);
    await settle();
    expect(container.querySelector(".source-dialog")).toBeNull();
    expect(container.querySelector(".unmanaged-section")).toBeNull();
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity")
        .querySelector(".activity-detail")?.textContent,
    ).toBe("Found source Discord.Discord");
    expect(
      must(container.querySelector<HTMLElement>(".up-to-date-toggle"), "up to date toggle")
        .getAttribute("aria-expanded"),
    ).toBe("false");
  });

  it("adds a source without rescanning when no update is offered", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        checks += 1;
        return Promise.resolve({
          updates: [],
          skipped: [UPDATES[0]!],
          errors: [],
          unmanaged: [{ name: "Mystery", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") return Promise.resolve([]);
      if (command === "preview_source") {
        expect((args as { repo?: string }).repo).toBe("owner/up-to-date");
        return Promise.resolve({
          fullName: "owner/up-to-date",
          description: null,
          stars: 1,
          htmlUrl: null,
          language: null,
          pushedAt: null,
          archived: false,
          fork: false,
          latestTag: "1.0.0",
          latestReleased: null,
          compatibleAssets: ["app-1.0.0.exe"],
          selectedAsset: "app-1.0.0.exe",
          warning: null,
        });
      }
      if (command === "learn_app") {
        return Promise.resolve({
          repo: "owner/up-to-date",
          update: null,
          skipped: {
            package: "owner/up-to-date",
            provider: "github",
            name: "Mystery",
            version: "1.0",
            available: "2.0",
            currentReleased: null,
            availableReleased: null,
            releaseNotes: null,
            releaseUrl: null,
            icon: null,
          },
          checkError: "GitHub rate limit exceeded",
        });
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "find"));
    await settle();
    const input = must(container.querySelector<HTMLInputElement>(".source-url"), "source url");
    input.value = "owner/up-to-date";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".source-manual .pill"), "check"));
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"), "add"),
    );
    await settle();
    await settle();
    expect(checks).toBe(1);
    expect(container.querySelector(".source-dialog")).toBeNull();
    expect(container.querySelector(".unmanaged-section")).toBeNull();
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelector(".empty")).toBeNull();
    expect(container.querySelector(".skipped-section .collapsible-count")?.textContent).toBe("2");
    expect(statusText(container)).toBe("2 skipped updates");
    await click(must(container.querySelector<HTMLButtonElement>(".skipped-toggle"), "skipped"));
    const skippedNames = Array.from(container.querySelectorAll(".skipped-row .row-name")).map(
      (row) => row.textContent,
    );
    expect(skippedNames).toEqual(["7-Zip", "Mystery"]);
    expect(container.querySelector(".skipped-row:last-child .row-provider")?.textContent).toBe(
      "github",
    );
    expect(
      container.querySelector(".skipped-row:last-child .skipped-version")?.getAttribute("title"),
    ).toBe("1.0 → 2.0");
    expect(
      container.querySelector(".skipped-row:last-child .skipped-version")?.textContent,
    ).toContain("1.0");
    const items = Array.from(container.querySelectorAll<HTMLElement>(".activity-item"));
    expect(items).toHaveLength(2);
    expect(items[0]?.querySelector(".activity-detail")?.textContent).toBe(
      "Source added, but the update check failed",
    );
    expect(items[0]?.getAttribute("title")).toBe("GitHub rate limit exceeded");
    expect(items[1]?.querySelector(".activity-detail")?.textContent).toBe(
      "Found source owner/up-to-date",
    );
  });

  it("adds a source that is already up to date without creating update rows", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Current", reason: "No provider covers this app." }],
          upToDate: [
            {
              name: "Existing",
              version: "1.0",
              provider: "sparkle",
              source: null,
              icon: null,
            },
          ],
        });
      }
      if (command === "search_sources") return Promise.resolve([]);
      if (command === "preview_source") {
        return Promise.resolve({
          fullName: "owner/current",
          description: null,
          stars: 1,
          htmlUrl: null,
          language: null,
          pushedAt: null,
          archived: false,
          fork: false,
          latestTag: "1.0.0",
          latestReleased: null,
          compatibleAssets: ["app-1.0.0.exe"],
          selectedAsset: "app-1.0.0.exe",
          warning: null,
        });
      }
      if (command === "learn_app") {
        return Promise.resolve({
          repo: "owner/current",
          update: null,
          skipped: null,
          upToDate: {
            name: "Current",
            version: "5.1.1.10",
            provider: "github",
            source: "owner/current",
            icon: "data:image/png;base64,abc",
          },
          checkError: null,
        });
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "find"));
    await settle();
    const input = must(container.querySelector<HTMLInputElement>(".source-url"), "source url");
    input.value = "owner/current";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".source-manual .pill"), "check"));
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"), "add"),
    );
    await settle();
    await settle();
    expect(container.querySelector(".unmanaged-section")).toBeNull();
    expect(container.querySelector(".skipped-section")).toBeNull();
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelector(".empty")).toBeNull();
    expect(statusText(container)).toBe("Everything is up to date");
    const upToDateToggle = must(
      container.querySelector<HTMLButtonElement>(".up-to-date-toggle"),
      "up to date toggle",
    );
    expect(container.querySelector(".up-to-date-section .collapsible-count")?.textContent).toBe(
      "2",
    );
    expect(upToDateToggle.getAttribute("aria-expanded")).toBe("false");
    await click(upToDateToggle);
    expect(upToDateToggle.getAttribute("aria-expanded")).toBe("true");
    const upToDateRows = Array.from(container.querySelectorAll<HTMLElement>(".up-to-date-row"));
    expect(upToDateRows.map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Existing",
      "Current",
    ]);
    expect(upToDateRows[0]?.querySelector(".row-provider")?.textContent).toBe("sparkle");
    expect(upToDateRows[0]?.querySelector(".app-icon")).toBeNull();
    expect(upToDateRows[1]?.querySelector(".row-provider")?.textContent).toBe(
      "github · owner/current",
    );
    expect(upToDateRows[1]?.querySelector(".up-to-date-version")?.textContent).toBe("5.1.1.10");
    expect(upToDateRows[1]?.querySelector(".app-icon")).not.toBeNull();
    const activity = must(container.querySelector<HTMLElement>(".activity-item"), "activity");
    expect(activity.getAttribute("title")).toBe(
      "Current now updates from GitHub owner/current; no newer version is available",
    );
  });

  it("handles empty source search, invalid links and failed adds", async () => {
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Mystery", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") return Promise.resolve([]);
      if (command === "preview_source") {
        if ((args as { repo?: string }).repo === "owner/bad") {
          return Promise.reject("repository not found");
        }
        return Promise.resolve({
          fullName: "owner/good",
          description: null,
          stars: 7,
          htmlUrl: null,
          language: null,
          pushedAt: null,
          archived: false,
          fork: false,
          latestTag: "1.0.0",
          latestReleased: null,
          compatibleAssets: ["app-1.0.0.exe"],
          selectedAsset: "app-1.0.0.exe",
          warning: null,
        });
      }
      if (command === "learn_app") return Promise.reject("cannot save rule");
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "find"));
    await settle();
    await settle();
    expect(container.querySelector(".source-dialog .uninstall-empty")?.textContent).toContain(
      "No likely GitHub repositories found",
    );
    const input = must(container.querySelector<HTMLInputElement>(".source-url"), "source url");
    input.value = "owner/bad";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    const checkLink = must(
      container.querySelector<HTMLButtonElement>(".source-manual .pill"),
      "check link",
    );
    await click(checkLink);
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("repository not found");
    input.value = "owner/good";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(checkLink);
    await settle();
    const addButton = must(
      container.querySelector<HTMLButtonElement>(".source-dialog .confirm-remove"),
      "add source",
    );
    await click(addButton);
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("cannot save rule");
    expect(container.querySelector(".source-dialog")).not.toBeNull();
    const activity = must(container.querySelector<HTMLElement>(".activity-item"), "activity");
    expect(activity.getAttribute("title")).toBe("cannot save rule");
    await click(
      must(
        container.querySelector<HTMLButtonElement>(".source-dialog .confirm-cancel"),
        "cancel source",
      ),
    );
    expect(container.querySelector(".source-dialog")).toBeNull();
    await click(must(container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"), "reopen"));
    await settle();
    const overlay = must(
      container.querySelector<HTMLElement>('.uninstall-overlay[aria-label^="Choose update source"]'),
      "source overlay",
    );
    overlay.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(container.querySelector(".source-dialog")).toBeNull();
  });

  it("reports source search failures without opening the dialog", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        return Promise.resolve({
          updates: [],
          errors: [],
          unmanaged: [{ name: "Bad App", reason: "No provider covers this app." }],
        });
      }
      if (command === "search_sources") return Promise.reject("search failed");
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await openUnmanaged(container);
    const button = must(
      container.querySelector<HTMLButtonElement>(".unmanaged-row .pill"),
      "find source",
    );
    await click(button);
    await settle();
    expect(container.querySelector(".source-dialog")).toBeNull();
    expect(button.textContent).toBe("Find source");
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute("title"),
    ).toBe("search failed");
  });

  it("closes blocking processes, retries and reports close errors", async () => {
    let closeCalls = 0;
    const installGate = deferred<{ succeeded: number; failed: number; logPath: null }>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: UPDATES, errors: [] });
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      if (command === "close_blockers") {
        closeCalls += 1;
        return closeCalls === 1 ? Promise.reject("still running") : Promise.resolve();
      }
      if (command === "install_updates") return installGate.promise;
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    emit("install-result", {
      package: "7zip.7zip",
      name: "7-Zip",
      key: "winget:7zip.7zip",
      ok: false,
      error: "denied",
      blockers: [
        { name: "explorer", pid: 12 },
        { name: "7zFM", pid: 34 },
      ],
    });
    emit("install-result", {
      package: "KDE.krita",
      name: "Krita",
      key: "github:KDE.krita",
      ok: false,
      error: "busy",
      blockers: [{ name: "krita", pid: 56 }],
    });
    await settle();
    const blockerRows = () =>
      Array.from(container.querySelectorAll<HTMLElement>(".blocker-row"));
    expect(blockerRows()[0]?.querySelector(".notice-text")?.textContent).toContain(
      "7-Zip: explorer (pid 12), 7zFM (pid 34)",
    );
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("busy");
    const retryButtons = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>(".blocker-row .pill"));
    await click(retryButtons()[0]!);
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("close_blockers", { key: "winget:7zip.7zip" });
    expect(blockerRows()).toHaveLength(2);
    expect(blockerRows()[0]?.querySelector(".notice-text")?.textContent).toContain(
      "still running",
    );
    await click(retryButtons()[0]!);
    await settle();
    expect(closeCalls).toBe(2);
    expect(mocks.invoke).toHaveBeenCalledWith("install_updates", {
      profilePath: null,
      keys: ["winget:7zip.7zip"],
    });
    expect(statusText(container)).toBe("Preparing installation…");
    expect(blockerRows()).toHaveLength(1);
    expect(container.querySelector(".blocker-row .pill")?.hasAttribute("disabled")).toBe(true);
    installGate.resolve({ succeeded: 1, failed: 0, logPath: null });
    await settle();
    await settle();
    expect(blockerRows()).toHaveLength(1);
    expect(container.querySelector(".blocker-row .pill")?.hasAttribute("disabled")).toBe(false);
  });

  it("shows a warning doctor badge", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: [], errors: [] });
      if (command === "operation_history" || command === "quarantine_list") {
        return Promise.resolve([]);
      }
      if (command === "doctor_checks") {
        return Promise.resolve([
          { id: "token", label: "GitHub token", status: "warn", detail: "not set" },
        ]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    const badge = must(container.querySelector<HTMLElement>(".doctor-badge"), "badge");
    expect(badge.querySelector(".icon-svg")).not.toBeNull();
    expect(badge.textContent).toBe("");
    expect(badge.className).toBe("ghost-button doctor-badge warn");
    expect(badge.title).toBe("WARN: GitHub token: not set");
  });

  it("shows a failing doctor badge", async () => {
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: [], errors: [] });
      if (command === "operation_history" || command === "quarantine_list") {
        return Promise.resolve([]);
      }
      if (command === "doctor_checks") {
        return Promise.resolve([
          { id: "cache", label: "Cache", status: "fail", detail: "read-only" },
          { id: "token", label: "GitHub token", status: "warn", detail: "not set" },
        ]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    const badge = must(container.querySelector<HTMLElement>(".doctor-badge"), "badge");
    expect(badge.querySelector(".icon-svg")).not.toBeNull();
    expect(badge.textContent).toBe("");
    expect(badge.className).toBe("ghost-button doctor-badge bad");
  });

  it("handles undo failures and empty restore reports", async () => {
    let undoCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: UPDATES, errors: [] });
      if (command === "operation_history" || command === "doctor_checks") {
        return Promise.resolve([]);
      }
      if (command === "quarantine_list") {
        return Promise.resolve([
          { id: "op1", createdAt: 1, label: "Krita", items: [] },
          { id: "op2", createdAt: 2, label: "Gimp", items: [] },
        ]);
      }
      if (command === "undo_quarantine") {
        undoCalls += 1;
        return undoCalls === 1
          ? Promise.reject("cannot restore")
          : Promise.resolve({
              id: "op2",
              restoredPaths: [],
              restoredRegistryKeys: [],
              warnings: [],
            });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".undo-button"), "undo button"),
    );
    await settle();
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("cannot restore");
    await click(
      must(container.querySelector<HTMLButtonElement>(".undo-button"), "undo button"),
    );
    await settle();
    await settle();
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("Restored from quarantine");
    expect(container.querySelector(".undo-button")).not.toBeNull();
  });

  it("keeps existing activity when history arrives later and handles unmatched results", async () => {
    const history = deferred<unknown[]>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve({ updates: UPDATES, errors: [] });
      if (command === "operation_history") return history.promise;
      if (command === "doctor_checks" || command === "quarantine_list") {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    emit("install-result", {
      package: "x",
      name: "Manual",
      key: "winget:none",
      ok: false,
      error: null,
    });
    emit("install-result", {
      package: "y",
      name: "Ghost",
      key: "winget:ghost",
      ok: true,
      error: null,
    });
    await settle();
    expect(
      Array.from(container.querySelectorAll(".activity-name")).map((item) => item.textContent),
    ).toEqual(["Ghost", "Manual"]);
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Updated");
    history.resolve([
      { timestamp: 1, action: "install", name: "Old", ok: true, detail: "ok" },
    ]);
    await settle();
    expect(
      Array.from(container.querySelectorAll(".activity-name")).map((item) => item.textContent),
    ).toEqual(["Ghost", "Manual"]);
  });


  it("cleans leftovers with empty and plural warning summaries and skips without notes", async () => {
    let cleanCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult([], [], LEFTOVERS));
      if (command === "operation_history" || command === "doctor_checks") {
        return Promise.resolve([]);
      }
      if (command === "quarantine_list") return Promise.resolve([]);
      if (command === "clean_leftover") {
        cleanCalls += 1;
        return Promise.resolve(
          cleanCalls === 1
            ? { name: "Gone App", removed: [], warnings: [] }
            : { name: "Gone Shortcut", removed: ["C:\\Gone.lnk"], warnings: ["locked", "busy"] },
        );
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await click(
      must(container.querySelector<HTMLButtonElement>(".leftover-toggle"), "leftovers toggle"),
    );
    const leftoverRows = () => Array.from(container.querySelectorAll<HTMLElement>(".leftover-row"));
    await click(
      must(
        leftoverRows()[0]!.querySelector<HTMLButtonElement>(".row-action"),
        "delete first leftover",
      ),
    );
    await click(
      must(
        leftoverRows()[0]!.querySelector<HTMLButtonElement>(".row-confirm .confirm-remove"),
        "confirm cleanup",
      ),
    );
    await settle();
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("Cleaned up");
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Cleaned up");
    await click(
      must(
        leftoverRows()[0]!.querySelector<HTMLButtonElement>(".row-action"),
        "delete second leftover",
      ),
    );
    await click(
      must(
        leftoverRows()[0]!.querySelector<HTMLButtonElement>(".row-confirm .confirm-remove"),
        "confirm cleanup",
      ),
    );
    await settle();
    expect(container.querySelector(".activity-detail")?.textContent).toBe(
      "Cleaned up · 2 warnings",
    );
    expect(
      must(container.querySelector<HTMLElement>(".activity-item"), "activity").getAttribute(
        "title",
      ),
    ).toBe("C:\\Gone.lnk\nlocked\nbusy");
  });

  it("toggles uninstall plan items and shows the empty no-notes state, then skips without notes", async () => {
    const emptyNoNotes: UninstallPlan = {
      name: "7-Zip",
      bundleId: null,
      bundlePath: null,
      method: "manual",
      command: null,
      items: [],
      adminRequired: false,
      notes: [],
      autoCleanup: false,
    };
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "operation_history" || command === "doctor_checks") {
        return Promise.resolve([]);
      }
      if (command === "quarantine_list") return Promise.resolve([]);
      if (command === "plan_uninstall") {
        const key = (args as { key?: string }).key;
        return Promise.resolve(key === "github:KDE.krita" ? UNINSTALL_PLAN : emptyNoNotes);
      }
      if (command === "skip_update") return Promise.resolve();
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await settle();
    await click(actionButton(rowByName(container, "Krita")));
    const dialog = () =>
      must(container.querySelector<HTMLElement>(".uninstall-dialog"), "uninstall dialog");
    const checkbox = must(
      dialog().querySelector<HTMLInputElement>(".uninstall-item input[type=checkbox]"),
      "leftover checkbox",
    );
    expect(checkbox.checked).toBe(true);
    checkbox.click();
    await settle();
    expect(checkbox.checked).toBe(false);
    await click(
      must(
        dialog().querySelector<HTMLButtonElement>(".uninstall-actions .confirm-cancel"),
        "cancel uninstall",
      ),
    );
    expect(container.querySelector(".uninstall-dialog")).toBeNull();
    await click(actionButton(rowByName(container, "7-Zip")));
    expect(dialog().querySelector(".uninstall-empty")?.textContent).toBe(
      "No leftover files were found.",
    );
    await click(
      must(
        dialog().querySelector<HTMLButtonElement>(".uninstall-actions .confirm-cancel"),
        "cancel uninstall",
      ),
    );
    await click(
      must(
        rowByName(container, "7-Zip").querySelector<HTMLButtonElement>(".row-skip"),
        "skip 7-Zip",
      ),
    );
    await settle();
    expect(rows(container).map((row) => row.querySelector(".row-name")?.textContent)).toEqual([
      "Krita",
      "Google Chrome",
    ]);
    expect(container.querySelector(".activity-detail")?.textContent).toBe("Skipped 26.06");
  });



  it("manages GitHub settings, personal access token and sign out", async () => {
    const unauth = {
      authenticated: false,
      login: null,
      source: null,
      rateLimit: null,
      remaining: null,
      resetAt: null,
      error: null,
    };
    const auth = {
      authenticated: true,
      login: "octocat",
      source: null,
      rateLimit: 5000,
      remaining: 4999,
      resetAt: null,
      error: null,
    };
    let logoutCalls = 0;
    mocks.invoke.mockImplementation((command: string, args: unknown) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "github_status") return Promise.resolve(unauth);
      if (command === "github_sync_info") return Promise.resolve({ gistId: null });
      if (command === "github_login_token") {
        return (args as { token?: string }).token === "bad"
          ? Promise.reject("invalid token")
          : Promise.resolve(auth);
      }
      if (command === "github_logout") {
        logoutCalls += 1;
        return logoutCalls === 1
          ? Promise.reject("logout unavailable")
          : Promise.resolve(unauth);
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".settings-button"), "settings"));
    await settle();
    expect(container.querySelector(".settings-dialog")).not.toBeNull();
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Not signed in to GitHub.",
    );
    const settingsButtons = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>(".settings-dialog button"));
    const button = (label: string) =>
      must(
        settingsButtons().find((item) => item.textContent?.includes(label)) ?? null,
        `settings button ${label}`,
      );
    await click(button("Use personal access token"));
    const tokenInput = must(
      container.querySelector<HTMLInputElement>(".settings-dialog input[type=password]"),
      "token input",
    );
    expect(button("Save token").disabled).toBe(true);
    tokenInput.value = "bad";
    tokenInput.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    await click(button("Save token"));
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("invalid token");
    expect(container.querySelector(".settings-dialog input[type=password]")).not.toBeNull();
    tokenInput.value = "ghp_test_token";
    tokenInput.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    expect(button("Save token").disabled).toBe(false);
    await click(button("Save token"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_login_token", {
      token: "ghp_test_token",
    });
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Signed in as @octocat",
    );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain("4999/5000");
    expect(container.querySelector(".settings-dialog input[type=password]")).toBeNull();
    await click(button("Sign out"));
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("logout unavailable");
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Signed in as @octocat",
    );
    await click(button("Sign out"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_logout");
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Not signed in to GitHub.",
    );
    await click(button("Close"));
    expect(container.querySelector(".settings-dialog")).toBeNull();
  });

  it("runs GitHub Device Flow with open browser, cancel and completion", async () => {
    let statusCalls = 0;
    let waitCalls = 0;
    const waitGate = deferred<{
      authenticated: boolean;
      login: string;
      source: string;
      rateLimit: number;
      remaining: number;
      resetAt: number;
      error: null;
    }>();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "github_status") {
        statusCalls += 1;
        return Promise.resolve({
          authenticated: false,
          login: null,
          source: null,
          rateLimit: null,
          remaining: null,
          resetAt: null,
          error: null,
        });
      }
      if (command === "github_sync_info") return Promise.resolve({ gistId: null });
      if (command === "github_login_start") {
        return Promise.resolve({
          userCode: "ABCD-1234",
          verificationUri: "https://github.com/login/device",
          expiresIn: 900,
          interval: 5,
        });
      }
      if (command === "github_login_poll") {
        waitCalls += 1;
        if (waitCalls === 1) return waitGate.promise;
        return Promise.resolve({
          authenticated: true,
          login: "octocat",
          source: "Keychain",
          rateLimit: 5000,
          remaining: 4998,
          resetAt: 1700000000,
          error: null,
        });
      }
      if (["github_open_browser", "github_login_cancel"].includes(command)) {
        return Promise.resolve();
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".settings-button"), "settings"));
    await settle();
    expect(statusCalls).toBe(1);
    const settingsButtons = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>(".settings-dialog button"));
    const button = (label: string) =>
      must(
        settingsButtons().find((item) => item.textContent?.includes(label)) ?? null,
        `settings button ${label}`,
      );
    await click(button("Sign in with GitHub"));
    await settle();
    await settle();
    expect(container.querySelector(".github-code")?.textContent).toBe("ABCD-1234");
    expect(button("Waiting…").disabled).toBe(true);
    await click(button("Open GitHub"));
    expect(mocks.invoke).toHaveBeenCalledWith("github_open_browser", {
      url: "https://github.com/login/device",
    });
    await click(button("Cancel login"));
    expect(mocks.invoke).toHaveBeenCalledWith("github_login_cancel");
    waitGate.reject("GitHub login cancelled");
    await settle();
    expect(container.querySelector(".github-code")).toBeNull();
    expect(container.querySelector(".source-error")?.textContent).toBe(
      "GitHub login cancelled",
    );
    await click(button("Sign in with GitHub"));
    await settle();
    await settle();
    expect(waitCalls).toBe(2);
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Signed in as @octocat",
    );
    expect(container.querySelector(".github-code")).toBeNull();
  });

  it("shows GitHub status and Device Flow configuration errors", async () => {
    let statusCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "github_status") {
        statusCalls += 1;
        if (statusCalls === 1) return Promise.reject("status unavailable");
        return Promise.resolve({
          authenticated: false,
          login: null,
          source: "GITHUB_TOKEN",
          rateLimit: null,
          remaining: null,
          resetAt: null,
          error: "token rejected",
        });
      }
      if (command === "github_sync_info") return Promise.resolve({ gistId: null });
      if (command === "github_login_start") {
        return Promise.reject("Device Flow is not configured");
      }
      if (command === "github_sync_enable") return Promise.reject("sync failed");
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".settings-button"), "settings"));
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("status unavailable");
    const overlay = must(
      container.querySelector<HTMLElement>('.uninstall-overlay[aria-label="Settings"]'),
      "settings overlay",
    );
    overlay.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(container.querySelector(".settings-dialog")).toBeNull();
    await click(must(container.querySelector<HTMLButtonElement>(".settings-button"), "settings"));
    await settle();
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Token could not be used: token rejected",
    );
    const signIn = must(
      Array.from(
        container.querySelectorAll<HTMLButtonElement>(".settings-dialog button"),
      ).find((item) => item.textContent?.includes("Sign in with GitHub")) ?? null,
      "sign in",
    );
    await click(signIn);
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe(
      "Device Flow is not configured",
    );
    const enable = must(
      Array.from(
        container.querySelectorAll<HTMLButtonElement>(".settings-dialog button"),
      ).find((item) => item.textContent?.includes("Enable GitHub sync")) ?? null,
      "enable sync",
    );
    await click(enable);
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("sync failed");
  });



  it("enables, syncs, disconnects and links a GitHub Gist", async () => {
    const report = (gistId: string, added: number, updated: number, rules: number) => ({
      gistId,
      created: false,
      added,
      updated,
      removed: 0,
      rules,
    });
    let disconnectCalls = 0;
    let deleteCalls = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") return Promise.resolve(checkResult(UPDATES));
      if (command === "github_status") {
        return Promise.resolve({
          authenticated: false,
          login: null,
          source: null,
          rateLimit: null,
          remaining: null,
          resetAt: null,
          error: null,
        });
      }
      if (command === "github_sync_info") return Promise.resolve({ gistId: null });
      if (command === "github_sync_enable") return Promise.resolve(report("gist123", 1, 0, 2));
      if (command === "github_sync_now") return Promise.resolve(report("gist123", 0, 1, 2));
      if (command === "github_sync_link") {
        return Promise.resolve(report("linked456", 0, 2, 3));
      }
      if (command === "github_sync_delete") {
        deleteCalls += 1;
        return deleteCalls === 1
          ? Promise.reject("delete failed")
          : Promise.resolve({ gistId: null });
      }
      if (command === "github_sync_disconnect") {
        disconnectCalls += 1;
        return disconnectCalls === 1
          ? Promise.reject("disconnect failed")
          : Promise.resolve({ gistId: null });
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    await click(must(container.querySelector<HTMLButtonElement>(".settings-button"), "settings"));
    await settle();
    const settingsButtons = () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>(".settings-dialog button"));
    const button = (label: string) =>
      must(
        settingsButtons().find((item) => item.textContent?.includes(label)) ?? null,
        `settings button ${label}`,
      );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain("Not enabled");
    await click(button("Enable GitHub sync"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_sync_enable", { profilePath: null });
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Connected Gist: gist123",
    );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "1 added, 0 updated, 0 removed, 2 rules",
    );
    await click(button("Sync now"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_sync_now", { profilePath: null });
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "0 added, 1 updated, 0 removed, 2 rules",
    );
    await click(button("Disconnect"));
    await settle();
    expect(container.querySelector(".source-error")?.textContent).toBe("disconnect failed");
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Connected Gist: gist123",
    );
    await click(button("Disconnect"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_sync_disconnect");
    expect(container.querySelector(".settings-dialog")?.textContent).toContain("Not enabled");
    const gistInput = must(
      container.querySelector<HTMLInputElement>(
        '.settings-dialog input[placeholder="Existing Gist ID or URL"]',
      ),
      "gist input",
    );
    expect(button("Link existing Gist").disabled).toBe(true);
    gistInput.value = "https://gist.github.com/octo/linked456";
    gistInput.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    expect(button("Link existing Gist").disabled).toBe(false);
    await click(button("Link existing Gist"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_sync_link", {
      profilePath: null,
      gistId: "https://gist.github.com/octo/linked456",
    });
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Connected Gist: linked456",
    );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "0 added, 2 updated, 0 removed, 3 rules",
    );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "https://gist.github.com/linked456",
    );
    expect(container.querySelector(".settings-dialog")?.textContent).toContain("Last sync");
    await click(button("Delete Gist"));
    await settle();
    await click(button("Cancel"));
    await settle();
    expect(button("Delete Gist")).not.toBeNull();
    await click(button("Delete Gist"));
    await settle();
    await click(button("Confirm delete"));
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("github_sync_delete");
    expect(container.querySelector(".source-error")?.textContent).toBe("delete failed");
    expect(container.querySelector(".settings-dialog")?.textContent).toContain(
      "Connected Gist: linked456",
    );
    await click(button("Confirm delete"));
    await settle();
    expect(container.querySelector(".settings-dialog")?.textContent).toContain("Not enabled");
  });

  it("shows profile sync failures from checks until the next check succeeds", async () => {
    let checks = 0;
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "check_updates") {
        checks += 1;
        if (checks === 1) {
          return Promise.resolve({
            ...checkResult(UPDATES),
            syncError: "profile sync conflicts: Krita asset differs",
          });
        }
        return Promise.resolve(checkResult(UPDATES));
      }
      if (["operation_history", "doctor_checks", "quarantine_list"].includes(command)) {
        return Promise.resolve([]);
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    const { container } = mount();
    await settle();
    const titles = () => Array.from(container.querySelectorAll(".notice-title"));
    expect(titles().some((title) => title.textContent === "Profile sync failed")).toBe(true);
    expect(container.querySelector(".notice.warning .notice-text")?.textContent).toBe(
      "profile sync conflicts: Krita asset differs",
    );
    await click(must(container.querySelector<HTMLButtonElement>(".ghost-button"), "refresh"));
    await settle();
    expect(titles().some((title) => title.textContent === "Profile sync failed")).toBe(false);
  });

});
