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
  icon?: string | null;
  wslDistro?: string | null;
  manager?: string | null;
};

type LeftoverView = {
  id: string;
  kind: "orphanedApp" | "brokenShortcut" | "wslResidualConfig" | "wslOrphanedPackage";
  name: string;
  detail: string;
  path?: string | null;
};

type LeftoverSummary = {
  name: string;
  removed: string[];
  warnings: string[];
  logPath?: string | null;
};

type CheckView = {
  updates: UpdateView[];
  errors: string[];
  leftovers?: LeftoverView[];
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
      expect(row.querySelector(".version-arrow")?.textContent).toBe("→");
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
    expect(container.querySelector(".activity-head .section-title")?.textContent).toBe("Activity");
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

    const activityPill = must(
      container.querySelector<HTMLButtonElement>(".activity-head .pill"),
      "activity pill",
    );
    await click(activityPill);
    expect(container.querySelector(".activity-grid")).toBeNull();
    expect(activityPill.textContent).toBe("Show");
    await click(activityPill);
    expect(container.querySelector(".activity-grid")).not.toBeNull();
    expect(activityPill.textContent).toBe("Hide");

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
    expect(unlisteners).toHaveLength(3);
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
    expect(unlisteners).toHaveLength(3);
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
          key: "wsl:Ubuntu:curl",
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
    expect(calls[0]).toEqual({ key: "wsl:Ubuntu:curl", selected: [] });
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
      ["wsl:Ubuntu:curl", "wsl:Ubuntu:htop"],
      ["wsl:Arch:bash"],
    ]);

    await click(wslToggle(ubuntu));
    await click(mainButton(wslRowByName(ubuntu, "curl")));
    expect(wslUpdateButton(ubuntu).textContent).toBe("Update 1 in Ubuntu");
    expect(primary(container).disabled).toBe(true);
    await click(wslUpdateButton(ubuntu));
    expect(calls[2]?.keys).toEqual(["wsl:Ubuntu:curl"]);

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
      keys: ["wsl:Ubuntu:curl", "wsl:Ubuntu:htop"],
    });
    emit("install-result", {
      package: "curl",
      name: "curl",
      key: "wsl:Ubuntu:curl",
      ok: true,
      error: null,
    });
    emit("install-result", {
      package: "htop",
      name: "htop",
      key: "wsl:Ubuntu:htop",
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
    expect(listRows()).toHaveLength(1);
    expect(statusText(container)).toBe("1 leftover can be cleaned");
    expect(container.querySelector(".activity-detail")?.textContent).toBe(
      "Cleaned up · 1 warning",
    );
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
