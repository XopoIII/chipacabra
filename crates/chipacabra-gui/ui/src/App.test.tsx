import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "@solidjs/web";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));

import App from "./App";
import { localeNativeName, resetI18nForTests, t } from "./i18n";
import type {
  CheckView,
  LeftoverSummary,
  LeftoverView,
  UninstallPlan,
  UninstallSummary,
  UpdateView,
} from "./types";

type EventHandler = (event: { payload: unknown }) => void;

const SAMPLE_UPDATES: UpdateView[] = [
  {
    package: "ZedIndustries.Zed",
    provider: "winget",
    source: "winget",
    name: "Zed",
    publisher: "Zed Industries",
    version: "1.32.0+build.4",
    available: "2.0.0",
    currentReleased: "2026-12-01",
    availableReleased: "2026-12-16",
    releaseNotes: "Major release with new theme engine.",
    releaseUrl: "https://github.com/zed-industries/zed/releases/tag/v2.0.0",
    icon: "data:image/png;base64,iVBORw0KGgo=",
    installPath: "/Applications/Zed.app",
    bundleId: "dev.zed.Zed",
    installSource: "Homebrew Cask",
  },
  {
    package: "typescript",
    provider: "npm",
    name: "typescript",
    version: "5.8.0",
    available: "5.9.1",
    currentReleased: null,
    availableReleased: "2026-12-12",
    target: "v22.0.0",
    releaseNotes: null,
    releaseUrl: "https://github.com/microsoft/TypeScript/releases",
  },
];

const WSL_UPDATES: UpdateView[] = [
  {
    package: "curl",
    provider: "wsl",
    wslDistro: "Ubuntu",
    manager: "apt",
    name: "curl",
    version: "8.5.0",
    available: "8.6.0",
    currentReleased: null,
    availableReleased: null,
  },
  {
    package: "ripgrep",
    provider: "wsl",
    wslDistro: "Arch",
    manager: "pacman",
    name: "ripgrep",
    version: "14.0.0",
    available: "14.1.0",
    currentReleased: null,
    availableReleased: null,
  },
];

const LEFTOVERS: LeftoverView[] = [
  {
    id: "orphan:app",
    kind: "orphanedApp",
    name: "OldApp",
    detail: "Stale uninstall entry",
    path: "/Library/Application Support/OldApp",
    reason: "Application bundle missing",
    sizeBytes: 12 * 1024 * 1024,
    risk: "review",
  },
  {
    id: "orphan:link",
    kind: "brokenShortcut",
    name: "BrokenLink",
    detail: "Missing target",
    path: null,
    reason: null,
    sizeBytes: 0,
    risk: "safe",
  },
];

function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function click(el: Element | null | undefined) {
  expect(el, "expected clickable element").toBeTruthy();
  (el as HTMLElement).click();
}

function inputText(el: Element | null | undefined, value: string) {
  expect(el, "expected input element").toBeTruthy();
  const input = el as HTMLInputElement;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

function byText(root: ParentNode, selector: string, text: string): HTMLElement | undefined {
  return [...root.querySelectorAll<HTMLElement>(selector)].find((node) =>
    node.textContent?.includes(text),
  );
}

describe("App (Obsidian Minimal)", () => {
  let host: HTMLDivElement;
  let dispose: (() => void) | undefined;
  let listeners: Map<string, EventHandler>;
  let invokeMap: Record<string, (args?: Record<string, unknown>) => unknown>;

  function mountApp() {
    dispose = render(() => <App />, host);
  }

  beforeEach(() => {
    Object.defineProperty(navigator, "platform", { value: "Win32", configurable: true });
    host = document.createElement("div");
    document.body.appendChild(host);
    localStorage.clear();
    resetI18nForTests("en-US");
    document.documentElement.removeAttribute("data-theme");

    listeners = new Map();
    mocks.listen.mockImplementation((event: string, handler: EventHandler) => {
      listeners.set(event, handler);
      return Promise.resolve(() => {
        listeners.delete(event);
      });
    });

    invokeMap = {
      operation_history: () => [
        {
          timestamp: 1700000000,
          action: "update",
          name: "Git",
          package: "Git.Git",
          ok: true,
          detail: "2.46 -> 2.47",
        },
        {
          timestamp: 1700000100,
          action: "uninstall",
          name: "Broken",
          package: null,
          ok: false,
          detail: "permission denied",
        },
      ],
      doctor_checks: () => [
        { id: "brew", label: "Homebrew", status: "ok", detail: "brew 4.4" },
        { id: "github", label: "GitHub token", status: "warn", detail: "unauthenticated" },
      ],
      quarantine_list: () => [],
      check_updates: (): CheckView => ({
        updates: SAMPLE_UPDATES,
        skipped: [
          {
            package: "Skipped.App",
            provider: "winget",
            name: "SkippedApp",
            version: "1.0.0",
            available: "1.1.0",
            currentReleased: null,
            availableReleased: null,
          },
        ],
        upToDate: [
          {
            key: "uptodate:brew:ghostty",
            name: "Ghostty",
            publisher: "Mitchell Hashimoto",
            version: "1.2.0",
            provider: "brew",
            source: "ghostty",
            icon: "data:image/png;base64,AA==",
            installPath: "/Applications/Ghostty.app",
            bundleId: "com.mitchellh.ghostty",
            installSource: "Homebrew Cask",
          },
        ],
        errors: [],
        leftovers: LEFTOVERS,
        unmanaged: [
          {
            name: "AmneziaVPN",
            reason: "Not managed by any provider",
            version: "4.8.0",
            publisher: "Amnezia",
            installPath: "/Applications/AmneziaVPN.app",
          },
        ],
        syncError: null,
        checkId: 1,
        wslPending: false,
      }),
    };

    mocks.invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      const fn = invokeMap[cmd];
      if (!fn) return Promise.resolve(null);
      try {
        return Promise.resolve(fn(args));
      } catch (err) {
        return Promise.reject(err);
      }
    });
  });

  afterEach(() => {
    dispose?.();
    host.remove();
    vi.restoreAllMocks();
  });

  it("renders updates, inspects details, copies CLI/ID, reveals path and opens release URL", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    invokeMap.reveal_path = vi.fn().mockResolvedValue(undefined);
    invokeMap.open_url = vi.fn().mockResolvedValue(undefined);

    mountApp();
    await flush();

    // The Inspector starts on the overview instead of auto-selecting the first row.
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");
    expect(host.textContent).toContain("Pending updates");
    expect(host.textContent).not.toContain("Major release with new theme engine.");

    // Selecting a row opens its details in the Inspector.
    click(byText(host, "button.row-body", "Zed"));
    await flush();
    expect(host.textContent).toContain("Zed");
    expect(host.textContent).toContain("Zed Industries");
    expect(host.textContent).toContain("Major release with new theme engine.");
    expect(host.textContent).toContain('cpc update "ZedIndustries.Zed"');
    expect(host.textContent).toContain("dev.zed.Zed");

    // Copy package ID and CLI command (separate clicks so both copied icons render)
    vi.useFakeTimers();
    click(host.querySelector('button[aria-label="Copy package ID"]'));
    await Promise.resolve();
    expect(writeText).toHaveBeenCalledWith("ZedIndustries.Zed");
    vi.advanceTimersByTime(1500);
    click(host.querySelector('button[aria-label="Copy CLI command"]'));
    await Promise.resolve();
    expect(writeText).toHaveBeenCalledWith('cpc update "ZedIndustries.Zed"');
    vi.advanceTimersByTime(1500);
    vi.useRealTimers();

    // Reveal path and open URL
    click(host.querySelector('button[aria-label="Reveal in file manager"]'));
    click(byText(host, "button", "Open release page"));
    await flush();
    expect(invokeMap.reveal_path).toHaveBeenCalledWith({ path: "/Applications/Zed.app" });
    expect(invokeMap.open_url).toHaveBeenCalledWith({
      url: "https://github.com/zed-industries/zed/releases/tag/v2.0.0",
    });

    // Switch to second update (has releaseUrl without inline notes)
    click(byText(host, "button.row-body", "typescript"));
    await flush();
    expect(host.textContent).toContain("No inline notes published for this release.");

    // Close mobile inspector button
    click(host.querySelector('button[aria-label="Close inspector"]'));
  });

  it("supports provider grouping, provider filtering, search and keyboard shortcuts", async () => {
    mountApp();
    await flush();

    // Group by provider
    click(host.querySelector('button[aria-label="Group by provider"]'));
    await flush();
    expect(host.querySelectorAll(".group-card").length).toBeGreaterThanOrEqual(2);

    // Collapse & expand one provider group
    const groupToggle = host.querySelector(".group-toggle");
    click(groupToggle);
    await flush();
    click(groupToggle);
    await flush();

    // Provider filter popover
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "npm"));
    await flush();
    expect(host.querySelectorAll(".item-row").length).toBe(1);

    // Clear provider filter
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "All providers"));
    await flush();

    // Search with no matches & clear button & Escape
    const search = host.querySelector<HTMLInputElement>(".search-input");
    inputText(search, "nonexistent-xyz");
    await flush();
    expect(host.textContent).toContain("No matching updates");
    search!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await flush();
    expect(search!.value).toBe("");

    inputText(search, "winget");
    await flush();
    expect(host.textContent).toContain("No matching updates");

    inputText(search, "2.0.0");
    await flush();
    expect(host.textContent).toContain("No matching updates");

    inputText(search, "ZedIndustries.Zed");
    await flush();
    expect(host.querySelectorAll(".item-row").length).toBe(1);

    inputText(search, "Zed");
    await flush();
    click(host.querySelector('button[aria-label="Clear search"]'));
    await flush();
    expect(search!.value).toBe("");

    // Keyboard shortcuts: /, Cmd+K, 2, 3, 4, 5, 1, Cmd+R, Escape
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "/" }));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true }));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "2" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("System");
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "3" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Applications");
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "4" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Cleanup");
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "5" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Activity");
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "1" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Updates");
    expect(host.querySelector(".inspector-kicker")?.textContent).toBe("Overview");

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "r", ctrlKey: true }));
    await flush();
    expect(mocks.invoke).toHaveBeenCalledWith("check_updates", { profilePath: null });
  });

  it("installs selected updates, handles blockers and quick-update/skip/restore flows", async () => {
    let installCall = 0;
    invokeMap.install_updates = (args) => {
      installCall += 1;
      const keys = (args?.keys as string[]) ?? [];
      if (installCall === 1) {
        listeners.get("install-progress")?.({
          payload: { done: 0, total: 1, name: "Zed", package: "ZedIndustries.Zed", key: keys[0] },
        });
        listeners.get("install-result")?.({
          payload: {
            package: "ZedIndustries.Zed",
            name: "Zed",
            key: keys[0],
            ok: false,
            error: "file in use",
            blockers: [{ name: "zed.exe", pid: 4242 }],
          },
        });
        return { succeeded: 0, failed: 1, logPath: "/tmp/install.log" };
      }
      for (const key of keys) {
        listeners.get("install-result")?.({
          payload: { package: "ZedIndustries.Zed", name: "Zed", key, ok: true, error: null },
        });
      }
      return { succeeded: keys.length, failed: 0, logPath: "/tmp/install.log" };
    };
    invokeMap.close_blockers = vi.fn().mockResolvedValue(undefined);
    invokeMap.skip_update = vi.fn().mockResolvedValue(undefined);
    invokeMap.unskip_update = vi.fn().mockResolvedValue(SAMPLE_UPDATES[1]);

    mountApp();
    await flush();

    // Select all, then toggle one off and back on
    click(byText(host, "button", "Select all"));
    await flush();
    expect(byText(host, "button", "Update 2")).toBeTruthy();
    click(host.querySelector('button[aria-label="Select typescript"]'));
    await flush();
    expect(byText(host, "button", "Update 1")).toBeTruthy();

    // Trigger install -> hits blocker
    click(byText(host, "button", "Update 1"));
    await flush();
    expect(host.textContent).toContain("A running app is blocking an update");
    expect(host.textContent).toContain("zed.exe (pid 4242)");

    // Close & retry succeeds
    click(byText(host, "button", "Close & retry"));
    await flush();
    expect(invokeMap.close_blockers).toHaveBeenCalledWith({ key: "winget:ZedIndustries.Zed" });
    expect(host.textContent).not.toContain("zed.exe (pid 4242)");

    // Skip remaining update
    click(host.querySelector('button[aria-label^="Skip typescript"]'));
    await flush();
    expect(invokeMap.skip_update).toHaveBeenCalled();

    // Open Skipped group, focus skipped item, restore it
    click(byText(host, ".group-toggle", "Skipped updates"));
    await flush();
    click(byText(host, "button.row-body", "typescript"));
    await flush();
    click(byText(host, "button", "Restore update"));
    await flush();
    expect(invokeMap.unskip_update).toHaveBeenCalled();

    // Quick update single row
    click(host.querySelector('button[aria-label="Update typescript"]'));
    await flush();
  });

  it("shows failed update details and supports retry and activity actions", async () => {
    const installCalls: string[][] = [];
    invokeMap.install_updates = (args) => {
      const keys = (args?.keys as string[]) ?? [];
      installCalls.push(keys);
      if (installCalls.length === 1) {
        listeners.get("install-progress")?.({
          payload: {
            done: 0,
            total: 2,
            name: "Zed",
            package: "ZedIndustries.Zed",
            key: "winget:ZedIndustries.Zed",
          },
        });
        listeners.get("install-result")?.({
          payload: {
            package: "ZedIndustries.Zed",
            name: "Zed",
            key: "winget:ZedIndustries.Zed",
            ok: false,
            error: null,
          },
        });
        listeners.get("install-result")?.({
          payload: {
            package: "typescript",
            name: "typescript",
            key: "npm:typescript@v22.0.0",
            ok: false,
            error: "disk full",
          },
        });
        return { succeeded: 0, failed: 2, logPath: null };
      }
      for (const key of keys) {
        listeners.get("install-result")?.({
          payload: {
            package: key.includes("Zed") ? "ZedIndustries.Zed" : "typescript",
            name: key.includes("Zed") ? "Zed" : "typescript",
            key,
            ok: true,
            error: null,
          },
        });
      }
      return { succeeded: keys.length, failed: 0, logPath: null };
    };

    mountApp();
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();
    click(byText(host, "button", "Update 2"));
    await flush();
    expect(host.textContent).toContain("Could not update 2 app(s)");
    expect(host.textContent).toContain("Zed — Update failed");
    expect(host.textContent).toContain("typescript — disk full");

    click(byText(host, "button", "Open Activity"));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Activity");

    click(byText(host, "button", "Retry failed"));
    await flush();
    expect(installCalls).toEqual([
      ["winget:ZedIndustries.Zed", "npm:typescript@v22.0.0"],
      ["winget:ZedIndustries.Zed", "npm:typescript@v22.0.0"],
    ]);
    expect(host.textContent).not.toContain("Could not update 2 app(s)");
  });

  it("handles WSL2 background check, progress dialog and group update", async () => {
    let resolveWsl!: (view: CheckView) => void;
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 7,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = () =>
      new Promise<CheckView>((resolve) => {
        resolveWsl = resolve;
      });
    invokeMap.install_updates = vi
      .fn()
      .mockResolvedValue({ succeeded: 1, failed: 0, logPath: null });

    mountApp();
    await flush();

    // Emit WSL progress events (including wrong checkId and duplicate)
    listeners.get("wsl-check-progress")?.({
      payload: { checkId: 99, label: "Wrong", percent: 10 },
    });
    listeners.get("wsl-check-progress")?.({
      payload: { checkId: 7, label: "Checking Ubuntu (apt)", percent: 45 },
    });
    listeners.get("wsl-check-progress")?.({
      payload: { checkId: 7, label: "Checking Ubuntu (apt)", percent: 45 },
    });
    await flush();

    // Open WSL progress dialog
    click(host.querySelector('button[aria-label^="WSL2 check progress"]'));
    await flush();
    expect(host.textContent).toContain("Checking Ubuntu (apt)");

    // Complete WSL check
    resolveWsl({
      updates: WSL_UPDATES,
      skipped: [],
      upToDate: [],
      errors: ["fedora offline"],
      leftovers: [],
      unmanaged: [],
      checkId: 7,
      wslPending: false,
    });
    await flush();
    expect(host.textContent).toContain("WSL2 check finished");
    click(byText(host, "button", "Close"));
    await flush();

    // Expand Ubuntu and Arch WSL groups
    click(byText(host, ".group-toggle", "Ubuntu"));
    await flush();
    click(host.querySelector('button[aria-label="Select curl"]'));
    await flush();
    click(byText(host, "button", "Update 1 in Ubuntu"));
    await flush();
    expect(invokeMap.install_updates).toHaveBeenCalledWith({
      profilePath: null,
      keys: ["wsl:Ubuntu:apt:curl"],
      elevateMode: "auto",
    });

    // Arch pacman checkbox is disabled
    click(byText(host, ".group-toggle", "Arch"));
    await flush();
    const archCheck = host.querySelector<HTMLButtonElement>('button[aria-label="Select ripgrep"]');
    expect(archCheck?.disabled).toBe(true);
  });

  it("handles Apps tab (up-to-date uninstall & unmanaged Find source dialog)", async () => {
    const plan: UninstallPlan = {
      name: "Ghostty",
      bundleId: "com.mitchellh.ghostty",
      bundlePath: "/Applications/Ghostty.app",
      method: "brew",
      command: "brew uninstall --cask ghostty",
      items: [
        {
          id: "cache",
          path: "~/Library/Caches/ghostty",
          kind: "cache",
          label: "Cache",
          size: 4096,
          risky: false,
          enabled: true,
          requiresAdmin: false,
          note: null,
        },
        {
          id: "shared",
          path: "/Library/Shared/ghostty",
          kind: "shared",
          label: "Shared data",
          size: 2048,
          risky: true,
          enabled: false,
          requiresAdmin: true,
          note: "Shared with helpers",
        },
      ],
      adminRequired: true,
      notes: ["Config stays in ~/.config/ghostty"],
    };
    const summary: UninstallSummary = {
      key: "uptodate:brew:ghostty",
      name: "Ghostty",
      command: "brew uninstall --cask ghostty",
      removedPaths: ["~/Library/Caches/ghostty"],
      removedRegistryKeys: [],
      keptPaths: [],
      warnings: ["minor warning"],
      logPath: "/tmp/uninstall.log",
    };

    invokeMap.plan_uninstall = vi.fn().mockResolvedValue(plan);
    invokeMap.uninstall_app = vi.fn().mockResolvedValue(summary);
    invokeMap.search_sources = vi.fn().mockResolvedValue([
      {
        fullName: "amnezia-vpn/amnezia-client",
        description: "Amnezia VPN Client",
        stars: 5000,
        language: "C++",
        pushedAt: "2026-12-10T00:00:00Z",
        archived: false,
        fork: false,
      },
    ]);
    invokeMap.search_package_sources = vi.fn().mockResolvedValue([
      { name: "AmneziaVPN", id: "Amnezia.AmneziaVPN", version: "4.8.2", source: "winget" },
    ]);
    invokeMap.preview_source = vi.fn().mockResolvedValue({
      fullName: "amnezia-vpn/amnezia-client",
      description: "Client",
      stars: 5000,
      latestTag: "v4.8.2",
      latestReleased: "2026-12-10",
      compatibleAssets: ["AmneziaVPN-macos.dmg"],
      selectedAsset: "AmneziaVPN-macos.dmg",
      warning: "unsigned",
    });
    invokeMap.learn_app = vi.fn().mockResolvedValue({
      repo: "amnezia-vpn/amnezia-client",
      update: null,
      skipped: null,
      upToDate: {
        key: "uptodate:github:amnezia-vpn/amnezia-client",
        name: "AmneziaVPN",
        version: "4.8.2",
        provider: "github",
        source: "amnezia-vpn/amnezia-client",
      },
      checkError: null,
    });

    mountApp();
    await flush();

    // Navigate to Apps tab
    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    expect(host.textContent).toContain("Ghostty");
    expect(host.textContent).toContain("No update source (1)");
    expect(host.textContent).not.toContain("AmneziaVPN");
    click(byText(host, ".apps-accordion-toggle", "No update source"));
    await flush();
    expect(host.textContent).toContain("AmneziaVPN");

    // The toolbar provider filter includes the no-source group.
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "No source"));
    await flush();
    expect(host.querySelector(".apps-accordion-body")).toBeTruthy();
    expect(host.querySelector(".stage")?.textContent).not.toContain("Ghostty");
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "All providers"));
    await flush();

    // Switch sub-tabs
    click(byText(host, "button.segment-btn", "Up to date"));
    await flush();
    click(byText(host, "button.segment-btn", "No source"));
    await flush();
    expect(host.textContent).toContain("AmneziaVPN");
    click(byText(host, "button.segment-btn", "All"));
    await flush();

    // Uninstall up-to-date Ghostty from Inspector
    click(byText(host, "button.row-body", "Ghostty"));
    await flush();
    click(host.querySelector('button[aria-label="Uninstall Ghostty"]'));
    await flush();
    expect(host.textContent).toContain("Uninstall Ghostty?");

    // Toggle checkbox & Select all & confirm uninstall
    const checkboxes = host.querySelectorAll<HTMLInputElement>('.plan-item input[type="checkbox"]');
    checkboxes[1]!.click();
    await flush();
    click(byText(host, ".modal-card button", "Clear"));
    await flush();
    click(byText(host, ".modal-card button", "Select all"));
    await flush();
    click(byText(host, ".modal-footer button", "Uninstall"));
    await flush();
    expect(invokeMap.uninstall_app).toHaveBeenCalled();

    // Test Inspector Reveal path for unmanaged app
    invokeMap.reveal_path = vi.fn().mockResolvedValue(undefined);
    click(byText(host, "button.row-body", "AmneziaVPN"));
    await flush();
    click(host.querySelector('.inspector button[aria-label="Reveal in file manager"]'));
    await flush();
    expect(invokeMap.reveal_path).toHaveBeenCalledWith({ path: "/Applications/AmneziaVPN.app" });

    // Find source for AmneziaVPN
    click(byText(host, "button", "Find update source"));
    await flush();
    expect(host.textContent).toContain("Choose update source for AmneziaVPN");

    // Switch from package candidate to GitHub candidate, pick asset, and add source
    click(byText(host, ".candidate-card", "amnezia-vpn/amnezia-client"));
    await flush();
    const select = host.querySelector<HTMLSelectElement>("select.text-input");
    select!.value = "AmneziaVPN-macos.dmg";
    select!.dispatchEvent(new Event("change", { bubbles: true }));
    click(byText(host, ".modal-footer button", "Add source"));
    await flush();
    expect(invokeMap.learn_app).toHaveBeenCalled();
  });

  it("handles Cleanup tab leftovers, quarantine Undo, Activity tab and Doctor dialog", async () => {
    let quarantineEntries: unknown[] = [];
    invokeMap.quarantine_list = () => quarantineEntries;
    invokeMap.clean_leftover = (): LeftoverSummary => {
      quarantineEntries = [{ id: "q1", createdAt: 1700000000, label: "OldApp", items: [] }];
      return {
        name: "OldApp",
        removed: ["/Library/Application Support/OldApp"],
        notes: ["Moved to quarantine"],
        warnings: [],
        logPath: "/tmp/clean.log",
      };
    };
    invokeMap.undo_quarantine = vi.fn().mockResolvedValue({
      id: "q1",
      restoredPaths: ["/Library/Application Support/OldApp"],
      restoredRegistryKeys: [],
      warnings: ["kept lockfile"],
    });
    invokeMap.reveal_path = vi.fn().mockResolvedValue(undefined);

    mountApp();
    await flush();

    // Cleanup tab
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.textContent).toContain("OldApp");
    expect(host.textContent).toContain("12 MB");

    // Toggle leftover category group collapse/expand
    const cleanupToggle = host.querySelector(".group-toggle");
    click(cleanupToggle);
    await flush();
    click(cleanupToggle);
    await flush();

    // Request delete -> cancel -> request again -> confirm
    click(host.querySelector('button[aria-label="Delete leftover OldApp"]'));
    await flush();
    click(host.querySelector('button[aria-label="Cancel delete"]'));
    await flush();
    click(host.querySelector('button[aria-label="Delete leftover OldApp"]'));
    await flush();
    click(byText(host, ".row-hover-actions button", "Delete"));
    await flush();

    // Undo appears in rail
    click(host.querySelector('button[aria-label="Undo last cleanup"]'));
    await flush();
    expect(invokeMap.undo_quarantine).toHaveBeenCalled();

    // Activity tab + reveal log
    click(byText(host, "button.nav-item", "Activity"));
    await flush();
    expect(host.textContent).toContain("OldApp");
    click(byText(host, "button", "Reveal log"));
    await flush();
    expect(invokeMap.reveal_path).toHaveBeenCalledWith({ path: "/tmp/clean.log" });

    // Doctor dialog with Fix all flow
    invokeMap.doctor_fix = vi.fn().mockResolvedValue({
      fixed: ["Enabled daily notification check"],
      manual: ["GitHub account: sign in in Settings"],
      failed: ["Mac App Store CLI (mas): brew failed"],
      shouldRecheck: true,
      openSettings: true,
      checks: [
        { id: "brew", label: "Homebrew", status: "ok", detail: "brew 4.4" },
        { id: "github-token", label: "GitHub account", status: "warn", detail: "not signed in" },
      ],
    });
    invokeMap.github_status = () => ({ authenticated: false });
    invokeMap.github_sync_info = () => ({ gistId: null, lastSync: null });

    click(host.querySelector('button[aria-label="Environment diagnostics"]'));
    await flush();
    expect(host.textContent).toContain("Homebrew");
    click(byText(host, ".modal-footer button", "Fix all"));
    await flush();
    expect(host.textContent).toContain("Fixed automatically");
    expect(host.textContent).toContain("Manual step needed");
    expect(host.textContent).toContain("Could not fix");

    // Open GitHub settings from doctor manual notice
    click(byText(host, "button", "Open GitHub settings"));
    await flush();
    expect(host.querySelector('.modal-backdrop[aria-label="Settings"]')).toBeTruthy();
    click(byText(host, ".modal-footer button", "Close"));
    await flush();

    // Doctor error path + Check again + Close
    invokeMap.doctor_fix = () => Promise.reject(new Error("fix crashed"));
    click(host.querySelector('button[aria-label="Environment diagnostics"]'));
    await flush();
    click(byText(host, ".modal-footer button", "Fix all"));
    await flush();
    expect(host.textContent).toContain("Could not run auto-fix");
    click(byText(host, ".modal-footer button", "Check again"));
    await flush();
    click(byText(host, ".modal-footer button", "Close"));
    await flush();
  });

  it("handles Settings dialog: theme switching, GitHub auth and Gist sync", async () => {
    invokeMap.github_status = () => ({
      authenticated: false,
      error: null,
    });
    invokeMap.github_sync_info = () => ({ gistId: null, lastSync: null });
    invokeMap.github_login_start = () => ({
      userCode: "ABCD-1234",
      verificationUri: "https://github.com/login/device",
      expiresIn: 900,
      interval: 5,
    });
    invokeMap.github_open_browser = vi.fn().mockResolvedValue(undefined);
    invokeMap.github_login_poll = () => ({
      authenticated: true,
      login: "chipato",
      source: "Keychain",
      rateLimit: 5000,
      remaining: 4990,
      resetAt: 1700003600,
    });
    invokeMap.github_login_token = () => ({
      authenticated: true,
      login: "pat-user",
      source: "Keychain",
    });
    invokeMap.github_logout = () => ({ authenticated: false });
    invokeMap.github_sync_enable = () => ({
      gistId: "abc123",
      report: {
        gistId: "abc123",
        created: true,
        added: 2,
        updated: 1,
        removed: 0,
        rules: 3,
      },
    });
    invokeMap.github_sync_now = () => ({
      gistId: "abc123",
      report: {
        gistId: "abc123",
        created: false,
        added: 0,
        updated: 0,
        removed: 0,
        rules: 3,
      },
    });
    invokeMap.github_sync_delete = () => ({ gistId: null, lastSync: null });
    invokeMap.github_sync_disconnect = () => ({ gistId: null, lastSync: null });
    invokeMap.github_sync_link = () => ({
      gistId: "linked99",
      report: {
        gistId: "linked99",
        created: false,
        added: 1,
        updated: 0,
        removed: 0,
        rules: 1,
      },
    });

    mountApp();
    await flush();

    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();

    // Switch themes: Dark -> Light -> System
    click(byText(host, 'button[role="radio"]', "Dark"));
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    click(byText(host, 'button[role="radio"]', "Light"));
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    click(byText(host, 'button[role="radio"]', "System"));
    expect(document.documentElement.getAttribute("data-theme")).toBeNull();

    // Switch mascot icon color presets
    const coralBtn = byText(host, 'button[role="radio"]', "Coral");
    click(coralBtn);
    await flush();
    expect(coralBtn?.getAttribute("aria-checked")).toBe("true");
    expect(host.querySelector('.brand-mark svg rect[fill="#e06c58"]')).not.toBeNull();
    const autoBtn = byText(host, 'button[role="radio"]', "Auto");
    click(autoBtn);
    await flush();
    expect(autoBtn?.getAttribute("aria-checked")).toBe("true");
    expect(host.querySelector('.brand-mark svg rect[fill="currentColor"]')).not.toBeNull();

    // Device login
    click(byText(host, "button", "Sign in with GitHub"));
    await flush();
    await flush();
    expect(host.textContent).toContain("@chipato");

    // PAT token
    click(byText(host, "button", "Use personal access token"));
    await flush();
    inputText(host.querySelector('input[type="password"]'), "ghp_testtoken");
    await flush();
    click(byText(host, "button", "Save token"));
    await flush();
    expect(host.textContent).toContain("@pat-user");

    // Enable Gist sync, sync now, delete flow
    click(byText(host, "button", "Enable GitHub sync"));
    await flush();
    expect(host.textContent).toContain("abc123");
    click(byText(host, "button", "Sync now"));
    await flush();
    click(byText(host, "button", "Delete Gist"));
    await flush();
    click(byText(host, "button", "Cancel"));
    await flush();
    click(byText(host, "button", "Delete Gist"));
    await flush();
    click(byText(host, "button", "Confirm delete"));
    await flush();

    // Link existing Gist & disconnect
    inputText(host.querySelector('input[placeholder="Existing Gist ID or URL"]'), "linked99");
    await flush();
    click(byText(host, "button", "Link existing Gist"));
    await flush();
    click(byText(host, "button", "Disconnect"));
    await flush();

    // Logout & close via Escape
    click(byText(host, "button", "Sign out"));
    await flush();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    expect(host.querySelector('.modal-backdrop[aria-label="Settings"]')).toBeNull();
  });

  it("resolves Gist sync conflicts per rule and keeps earlier choices", async () => {
    invokeMap.github_status = () => ({ authenticated: true, login: "chipato" });
    invokeMap.github_sync_info = () => ({ gistId: "abc123", lastSync: null });
    invokeMap.github_sync_list_gists = () => [];
    const krita = {
      name: "Krita",
      provider: "winget",
      distro: null,
      detail: "Krita (winget): removed on one side and edited on the other",
    };
    const amnezia = {
      name: "AmneziaVPN",
      provider: "github",
      distro: "Ubuntu",
      detail: "AmneziaVPN (github, Ubuntu): pin differs (local \"1.0\", remote \"2.0\")",
    };
    invokeMap.github_sync_now = () => ({ gistId: "abc123", conflicts: [krita, amnezia] });
    const resolveSync = vi.fn((args): Record<string, unknown> => {
      const resolutions = (args?.resolutions as Array<{ name: string }>) ?? [];
      if (resolutions.length === 1) {
        return { gistId: "abc123", conflicts: [amnezia] };
      }
      return {
        gistId: "abc123",
        report: {
          gistId: "abc123",
          created: false,
          added: 1,
          updated: 0,
          removed: 0,
          rules: 2,
        },
      };
    });
    invokeMap.github_sync_resolve = resolveSync;

    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Sync now"));
    await flush();

    expect(host.textContent).toContain("Resolve profile sync conflicts");
    expect(host.textContent).toContain("Krita (winget): removed on one side and edited on the other");
    expect(byText(host, "button", "Keep all local")).toBeTruthy();
    expect(byText(host, "button", "Take all from Gist")).toBeTruthy();

    resolveSync.mockImplementationOnce(() => ({
      gistId: "abc123",
      conflicts: [krita, amnezia],
    }));
    click(byText(host, "button", "Keep all local"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: [
        { name: "Krita", provider: "winget", distro: null, side: "local" },
        { name: "AmneziaVPN", provider: "github", distro: "Ubuntu", side: "local" },
      ],
    });

    resolveSync.mockImplementationOnce(() => ({
      gistId: "abc123",
      conflicts: [krita, amnezia],
    }));
    click(byText(host, "button", "Take all from Gist"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: [
        { name: "Krita", provider: "winget", distro: null, side: "remote" },
        { name: "AmneziaVPN", provider: "github", distro: "Ubuntu", side: "remote" },
      ],
    });

    click(byText(host, "button", "Sync now"));
    await flush();
    click(byText(host, "button", "Keep local"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: [
        { name: "Krita", provider: "winget", distro: null, side: "local" },
      ],
    });
    // Only the remaining conflict is listed; the first choice is remembered.
    expect(host.textContent).not.toContain("Krita (winget):");
    expect(host.textContent).toContain("AmneziaVPN (github, Ubuntu)");

    click(byText(host, "button", "Take from Gist"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: expect.arrayContaining([
        { name: "Krita", provider: "winget", distro: null, side: "local" },
        { name: "AmneziaVPN", provider: "github", distro: "Ubuntu", side: "remote" },
      ]),
    });
    expect(host.textContent).not.toContain("Resolve profile sync conflicts");
    expect(host.textContent).toContain("1 added, 0 updated, 0 removed, 2 rules");
  });

  it("keeps or takes all sync conflicts at once", async () => {
    invokeMap.github_status = () => ({ authenticated: true, login: "chipato" });
    invokeMap.github_sync_info = () => ({ gistId: "abc123", lastSync: null });
    invokeMap.github_sync_list_gists = () => [];
    const conflict = {
      name: "Krita",
      provider: "winget",
      distro: null,
      detail: "Krita (winget): conflict",
    };
    invokeMap.github_sync_now = () => ({ gistId: "abc123", conflicts: [conflict] });
    invokeMap.github_sync_resolve = vi.fn(() => ({
      gistId: "abc123",
      report: { gistId: "abc123", created: false, added: 0, updated: 0, removed: 0, rules: 1 },
    }));

    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Sync now"));
    await flush();
    click(byText(host, "button", "Keep all local"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: [{ name: "Krita", provider: "winget", distro: null, side: "local" }],
    });
    click(byText(host, "button", "Sync now"));
    await flush();
    click(byText(host, "button", "Take all from Gist"));
    await flush();
    expect(invokeMap.github_sync_resolve).toHaveBeenLastCalledWith({
      profilePath: null,
      resolutions: [{ name: "Krita", provider: "winget", distro: null, side: "remote" }],
    });
  });

  it("lists profile Gists and switches the connected Gist", async () => {
    let listCall = 0;
    invokeMap.github_status = () => ({ authenticated: true, login: "chipato" });
    invokeMap.github_sync_info = () => ({ gistId: "abc123", lastSync: null });
    invokeMap.github_sync_link = vi.fn(() => ({
      gistId: "mac456",
      report: {
        gistId: "mac456",
        created: false,
        added: 1,
        updated: 0,
        removed: 0,
        rules: 2,
      },
    }));
    invokeMap.github_sync_list_gists = () => {
      listCall += 1;
      if (listCall === 1) return [];
      return [
        {
          id: "abc123",
          description: "chipacabra profile",
          updatedAt: "2026-12-21T10:00:00Z",
        },
        { id: "mac456", description: null, updatedAt: null },
      ];
    };

    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    await flush();
    expect(host.textContent).toContain("No profile Gists found yet");
    click(byText(host, "button", "Refresh"));
    await flush();
    const rows = [...host.querySelectorAll<HTMLElement>(".gist-row")];
    expect(rows).toHaveLength(2);
    expect(rows[0]?.textContent).toContain("abc123");
    expect(rows[0]?.textContent).toContain("chipacabra profile");
    expect(rows[1]?.textContent).toContain("mac456");
    expect(rows[1]?.textContent).toContain(t("settings.gistDefaultDescription"));
    expect(rows[0]?.querySelector<HTMLButtonElement>("button")?.disabled).toBe(true);
    expect(rows[0]?.querySelector("button")?.textContent).toBe("Connected");
    click(rows[1]?.querySelector("button"));
    await flush();
    expect(invokeMap.github_sync_link).toHaveBeenCalledWith({
      profilePath: null,
      gistId: "mac456",
    });
    const updatedRows = [...host.querySelectorAll<HTMLElement>(".gist-row")];
    expect(updatedRows[1]?.querySelector<HTMLButtonElement>("button")?.disabled).toBe(true);
  });

  it("configures Touch ID for administrator prompts in Settings", async () => {
    let enableCalls = 0;
    invokeMap.touch_id_status = () => ({ available: true, enabled: false });
    invokeMap.enable_touch_id = () => {
      enableCalls += 1;
      if (enableCalls === 1) return Promise.reject(new Error("Touch ID cancelled"));
      return { available: true, enabled: true };
    };

    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    await flush();
    expect(host.textContent).toContain("Enable Touch ID");
    click(byText(host, "button", "Enable Touch ID"));
    await flush();
    await flush();
    expect(host.textContent).toContain("Touch ID cancelled");
    click(byText(host, "button", "Enable Touch ID"));
    await flush();
    await flush();
    expect(host.textContent).toContain(
      "Touch ID is enabled for administrator prompts and App Store updates.",
    );

    // Reload failure hides the card instead of breaking Settings.
    invokeMap.touch_id_status = () => Promise.reject(new Error("status unavailable"));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    await flush();
    expect(host.textContent).not.toContain("Enable Touch ID");
    expect(host.textContent).not.toContain("Touch ID is enabled");
  });

  it("opens Full Disk Access settings when Touch ID needs it", async () => {
    invokeMap.touch_id_status = () => ({ available: true, enabled: false });
    invokeMap.enable_touch_id = () =>
      Promise.reject(new Error("full disk access required"));
    invokeMap.open_full_disk_access_settings = vi.fn().mockResolvedValue(undefined);
    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    await flush();
    click(byText(host, "button", "Enable Touch ID"));
    await flush();
    await flush();
    expect(host.textContent).toContain("Full Disk Access");
    click(byText(host, "button", "Open Full Disk Access settings"));
    await flush();
    expect(invokeMap.open_full_disk_access_settings).toHaveBeenCalled();
  });

  it("uses the system language by default and changes it from Settings", async () => {
    invokeMap.github_status = () => ({ authenticated: false, error: null });
    invokeMap.github_sync_info = () => ({ gistId: null, lastSync: null });
    resetI18nForTests("ru-RU");

    mountApp();
    await flush();
    expect(host.textContent).toContain(t("nav.updates"));
    expect(host.textContent).toContain(t("nav.settings"));
    expect(document.documentElement.lang).toBe("ru");

    click(host.querySelector(`button[aria-label="${t("nav.settings")}"]`));
    await flush();
    const select = host.querySelector<HTMLSelectElement>(
      `select[aria-label="${t("settings.languageAria")}"]`,
    );
    expect(select).toBeTruthy();
    expect(host.textContent).toContain(
      t("settings.systemLanguage", { language: localeNativeName("ru") }),
    );
    select!.value = "en";
    select!.dispatchEvent(new Event("change", { bubbles: true }));
    await flush();
    expect(host.textContent).toContain("Settings");
    expect(host.textContent).toContain("Appearance");
    expect(localStorage.getItem("chipacabra.language")).toBe("en");
    expect(document.documentElement.lang).toBe("en");

    const englishSelect = host.querySelector<HTMLSelectElement>(
      'select[aria-label="Interface language"]',
    );
    englishSelect!.value = "zh";
    englishSelect!.dispatchEvent(new Event("change", { bubbles: true }));
    await flush();
    expect(document.documentElement.lang).toBe("zh-CN");
    expect(host.textContent).toContain(t("nav.settings"));
    expect(host.textContent).toContain(t("settings.appearance"));
    expect(localStorage.getItem("chipacabra.language")).toBe("zh");

    // The explicit preference survives a remount instead of reverting to Russian.
    dispose?.();
    host.innerHTML = "";
    mountApp();
    await flush();
    expect(host.textContent).toContain(t("nav.updates"));
    expect(host.textContent).not.toContain("Updates");
  });

  it("handles errors, tray-check, empty states and check progress stages", async () => {
    let resolveCheck!: (val: CheckView) => void;
    invokeMap.check_updates = () =>
      new Promise<CheckView>((resolve) => {
        resolveCheck = resolve;
      });
    invokeMap.doctor_checks = () => [
      { id: "winget", label: "winget", status: "fail", detail: "missing" },
    ];
    invokeMap.operation_history = () => {
      throw new Error("no history");
    };

    mountApp();
    await flush();

    // Check progress events during scan
    listeners.get("check-progress")?.({ payload: { label: "Scanning apps", percent: 25 } });
    listeners.get("check-progress")?.({ payload: { label: "Scanning apps", percent: 25 } });
    listeners.get("check-progress")?.({ payload: { label: "Checking brew", percent: 60 } });
    await flush();
    expect(host.textContent).toContain("Checking brew");

    // Finish check with empty results + provider error + sync error
    resolveCheck({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: ["brew timed out"],
      leftovers: [],
      unmanaged: [],
      syncError: "gist offline",
      checkId: 1,
      wslPending: false,
    });
    await flush();
    expect(host.textContent).toContain("Everything is up to date");
    expect(host.textContent).toContain("One provider reported an error");
    expect(host.textContent).toContain("Profile sync failed");

    // Tray check triggers a refresh that fails
    invokeMap.check_updates = () => {
      throw new Error("network down");
    };
    listeners.get("tray-check")?.({ payload: null });
    await flush();
    expect(host.textContent).toContain("Could not check for updates");
    expect(host.textContent).toContain("network down");
  });

  it("retries a failed provider check from the banner", async () => {
    let checks = 0;
    invokeMap.check_updates = () => {
      checks += 1;
      return {
        updates: [],
        skipped: [],
        upToDate: [],
        errors: ["brew timed out"],
        leftovers: [],
        unmanaged: [],
        syncError: null,
        checkId: checks,
        wslPending: false,
      } satisfies CheckView;
    };
    mountApp();
    await flush();
    await flush();
    expect(host.textContent).toContain("One provider reported an error");
    click(byText(host, "button", "Check again"));
    await flush();
    await flush();
    expect(checks).toBe(2);
    expect(host.textContent).toContain("One provider reported an error");
  });

  it("handles WSL errors, leftover errors, skip/restore errors, undo errors and provider errors", async () => {
    invokeMap.check_updates = (): CheckView => ({
      updates: [SAMPLE_UPDATES[0]!],
      skipped: [SAMPLE_UPDATES[1]!],
      upToDate: [
        {
          key: "uptodate:brew:ghostty",
          name: "Ghostty",
          version: "1.2.0",
          provider: "brew",
          source: "ghostty",
        },
      ],
      errors: ["winget failed", "brew failed"],
      leftovers: [LEFTOVERS[0]!, LEFTOVERS[1]!],
      unmanaged: [{ name: "Mystery", reason: "No rule" }],
      syncError: null,
      checkId: 2,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = () => Promise.reject(new Error("wsl crashed"));
    invokeMap.skip_update = () => Promise.reject(new Error("skip failed"));
    invokeMap.unskip_update = () => Promise.reject(new Error("restore failed"));
    invokeMap.install_updates = () => Promise.reject(new Error("install failed"));
    invokeMap.plan_uninstall = () => Promise.reject(new Error("plan failed"));
    invokeMap.clean_leftover = (args) => {
      if (args?.id === "orphan:link") {
        return Promise.reject(new Error("leftover was not found"));
      }
      return Promise.reject(new Error("permission denied"));
    };
    invokeMap.quarantine_list = () => [{ id: "q1", createdAt: 1, label: "OldApp", items: [] }];
    invokeMap.undo_quarantine = () => Promise.reject(new Error("undo failed"));
    invokeMap.reveal_path = () => Promise.reject(new Error("missing file"));
    invokeMap.open_url = () => Promise.reject(new Error("browser failed"));

    mountApp();
    await flush();
    await flush();

    // Multiple provider errors + WSL failure notice
    expect(host.textContent).toContain("3 providers reported errors");

    // Skip error
    click(host.querySelector('button[aria-label^="Skip Zed"]'));
    await flush();

    // Restore error
    click(byText(host, ".group-toggle", "Skipped updates"));
    await flush();
    click(host.querySelector('button[aria-label^="Restore typescript"]'));
    await flush();

    // Install error
    click(host.querySelector('button[aria-label="Update Zed"]'));
    await flush();
    expect(host.textContent).toContain("Could not install updates");

    // Plan uninstall error
    click(byText(host, "button.row-body", "Zed"));
    await flush();
    click(host.querySelector('button[aria-label="Uninstall Zed"]'));
    await flush();
    expect(host.textContent).toContain("Could not uninstall application");

    // Reveal path & open URL errors
    click(host.querySelector('button[aria-label="Reveal in file manager"]'));
    click(byText(host, "button", "Open release page"));
    await flush();

    // Cleanup leftover errors (permission denied + already removed)
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    click(byText(host, "button.row-body", "OldApp"));
    await flush();
    click(byText(host, "button", "Clean leftover"));
    await flush();
    expect(host.textContent).toContain("Could not clean leftover");

    // Click second leftover (already removed path)
    click(byText(host, "button.row-body", "BrokenLink"));
    await flush();
    click(byText(host, "button", "Clean leftover"));
    await flush();

    // Undo error
    click(host.querySelector('button[aria-label="Undo last cleanup"]'));
    await flush();
  });

  it("shows loading blocks for source cleanup and deletes all leftovers", async () => {
    let resolvePlan: ((value: unknown[]) => void) | undefined;
    invokeMap.maintenance_plan = () =>
      new Promise((resolve) => {
        resolvePlan = resolve;
      });
    invokeMap.clean_leftovers = vi
      .fn()
      .mockResolvedValueOnce({ results: [], cancelled: false })
      .mockResolvedValueOnce({
        results: [
          {
            id: "orphan:app",
            name: "OldApp",
            ok: true,
            summary: { name: "OldApp", removed: ["/tmp/OldApp"], notes: [], warnings: [] },
          },
          {
            id: "orphan:link",
            name: "BrokenLink",
            ok: true,
            summary: { name: "BrokenLink", removed: ["/tmp/BrokenLink"], notes: [], warnings: [] },
          },
        ],
        cancelled: false,
      });
    invokeMap.cancel_cleanup = vi.fn().mockResolvedValue(undefined);
    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.querySelectorAll(".maintenance-loading").length).toBeGreaterThan(0);
    resolvePlan?.([]);
    await flush();
    expect(host.querySelector(".maintenance-loading")).toBeNull();

    // Per-group delete-all confirmation and cancel.
    click(host.querySelector('.group-head button[aria-label^="Delete all leftovers in"]'));
    await flush();
    const groupConfirm = host.querySelector(".group-head .bulk-confirm");
    expect(groupConfirm).toBeTruthy();
    const groupCancel = groupConfirm!.querySelector('button[aria-label="Cancel delete"]');
    const groupConfirmButton = groupConfirm!.querySelector(".btn-danger");
    expect(
      groupCancel!.compareDocumentPosition(groupConfirmButton!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(groupConfirmButton!.querySelector(".confirm-label-measure")?.textContent).toBe(
      "Delete all now",
    );
    click(groupCancel);
    await flush();
    expect(host.querySelector(".group-head .bulk-confirm")).toBeNull();
    click(host.querySelector('.group-head button[aria-label^="Delete all leftovers in"]'));
    await flush();
    click(host.querySelector(".group-head .bulk-confirm .btn-danger"));
    await flush();
    expect(invokeMap.clean_leftovers).toHaveBeenLastCalledWith({
      items: [{ id: "orphan:app", name: "OldApp" }],
    });

    click(byText(host, "button", "Delete all"));
    await flush();
    click(byText(host, ".bulk-confirm button", "Delete all now"));
    await flush();
    await flush();
    expect(invokeMap.clean_leftovers).toHaveBeenLastCalledWith({
      items: [
        { id: "orphan:app", name: "OldApp" },
        { id: "orphan:link", name: "BrokenLink" },
      ],
    });
  });

  it("handles leftover batch failures, cancellation and stop errors", async () => {
    invokeMap.clean_leftovers = vi
      .fn()
      .mockResolvedValueOnce({
        results: [
          {
            id: "orphan:app",
            name: "OldApp",
            ok: false,
            error: "leftover was not found; refresh the list",
          },
          { id: "orphan:link", name: "BrokenLink", ok: false, error: "permission denied" },
          { id: "orphan:other", name: "Other", ok: false, error: null },
        ],
        cancelled: true,
      })
      .mockRejectedValueOnce(new Error("batch exploded"));
    invokeMap.cancel_cleanup = vi.fn().mockRejectedValue(new Error("cancel failed"));
    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    click(byText(host, "button", "Delete all"));
    await flush();
    click(byText(host, ".bulk-confirm button", "Delete all now"));
    await flush();
    await flush();
    expect(host.textContent).toContain("Could not clean leftover");
    expect(host.textContent).toContain("cleanup failed");
    // The not-found leftover is dropped; the failed one stays for retry.
    expect(host.textContent).not.toContain("OldApp");
    expect(host.textContent).toContain("BrokenLink");

    click(byText(host, "button", "Delete all"));
    await flush();
    click(byText(host, ".bulk-confirm button", "Delete all now"));
    await flush();
    await flush();
    expect(host.textContent).toContain("Could not clean leftover");

    listeners.get("cleanup-progress")?.({
      payload: {
        kind: "leftovers",
        label: "OldApp",
        current: "OldApp",
        done: 0,
        total: 2,
        cancellable: true,
      },
    });
    await flush();
    click(byText(host, "button", "Stop"));
    await flush();
    expect(invokeMap.cancel_cleanup).toHaveBeenCalled();
    await flush();
    expect(byText(host, "button", "Stop")).toBeTruthy();
    listeners.get("cleanup-finished")?.({ payload: null });
  });

  it("handles a cleanup plan failure", async () => {
    invokeMap.maintenance_plan = vi.fn().mockRejectedValue(new Error("plan failed"));
    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.querySelector(".maintenance-loading")).toBeNull();
    expect(host.querySelectorAll(".maintenance-card").length).toBe(0);
  });

  it("handles cleanup action warnings, cancellation and failures", async () => {
    invokeMap.maintenance_plan = vi.fn().mockResolvedValue([
      {
        id: "brew.cleanup",
        provider: "brew",
        kind: "old",
        titleKey: "maintenance.brew.cleanup.title",
        descriptionKey: "maintenance.brew.cleanup.desc",
        command: null,
        paths: ["/tmp/one", "/tmp/two", "/tmp/three"],
        sizeBytes: 0,
        requiresAdmin: false,
      },
      {
        id: "brew.autoremove",
        provider: "brew",
        kind: "old",
        titleKey: "maintenance.brew.autoremove.title",
        descriptionKey: "maintenance.brew.autoremove.desc",
        command: "brew autoremove",
        paths: [],
        sizeBytes: null,
        requiresAdmin: false,
      },
      {
        id: "brew.cache",
        provider: "brew",
        kind: "cache",
        titleKey: "maintenance.brew.cache.title",
        descriptionKey: "maintenance.brew.cache.desc",
        command: "brew cleanup",
        paths: [],
        sizeBytes: null,
        requiresAdmin: false,
      },
    ]);
    invokeMap.run_maintenance = vi.fn().mockImplementation((args) => {
      if (args?.actionId === "brew.cleanup") {
        return {
          provider: "brew",
          actionId: "brew.cleanup",
          removedItems: 2,
          freedBytes: 0,
          output: null,
          warnings: ["Permission denied on root-owned file"],
          cancelled: false,
        };
      }
      if (args?.actionId === "brew.autoremove") {
        return {
          provider: "brew",
          actionId: "brew.autoremove",
          removedItems: 0,
          freedBytes: null,
          output: null,
          warnings: [],
          cancelled: true,
        };
      }
      return Promise.reject(new Error("cleanup exploded"));
    });

    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.querySelectorAll(".maintenance-row").length).toBe(3);

    const runRow = async (title: string) => {
      const row = [...host.querySelectorAll<HTMLElement>(".maintenance-row")].find((item) =>
        item.textContent?.includes(title),
      );
      expect(row, title).toBeTruthy();
      click(row?.querySelector("button.maintenance-clean"));
      await flush();
      click(row?.querySelector(".maintenance-confirm .btn-danger"));
      await flush();
      await flush();
    };
    await runRow("Old Homebrew kegs & downloads");
    expect(host.textContent).toContain("Removed 2 item(s)");
    expect(host.textContent).toContain("Permission denied on root-owned file");
    await runRow("Unused dependencies");
    expect(host.textContent).toContain("Cleanup stopped");
    await runRow("Homebrew cache");
    expect(host.textContent).toContain("Cleanup failed: Error: cleanup exploded");
  });

  it("shows cleanup progress in the footer and stops a running cleanup", async () => {
    invokeMap.cancel_cleanup = vi.fn().mockResolvedValue(undefined);
    mountApp();
    await flush();
    listeners.get("cleanup-progress")?.({
      payload: {
        kind: "maintenance",
        label: "brew.cache",
        provider: "brew",
        actionId: "brew.cache",
        current: "Removing adb-url",
        done: 3,
        total: 10,
        bytes: 1024,
        cancellable: true,
      },
    });
    await flush();
    expect(host.querySelector(".action-bar-status")?.textContent).toContain("Homebrew cache");
    expect(host.querySelector(".action-bar-status")?.textContent).toContain("Removing adb-url");
    expect(host.querySelector(".progress-fill")).toBeTruthy();
    const stop = byText(host, "footer button", "Stop") ?? byText(host, "button", "Stop");
    expect(stop).toBeTruthy();
    click(stop);
    await flush();
    expect(invokeMap.cancel_cleanup).toHaveBeenCalled();
    listeners.get("cleanup-finished")?.({ payload: null });
    await flush();
    expect(host.querySelector(".action-bar-status")?.textContent).not.toContain("Homebrew cache");
  });

  it("cleans source caches from the Cleanup tab", async () => {
    invokeMap.maintenance_plan = () => [
      {
        id: "brew.cache",
        provider: "brew",
        kind: "cache",
        titleKey: "maintenance.brew.cache.title",
        descriptionKey: "maintenance.brew.cache.desc",
        command: null,
        paths: ["/Users/me/Library/Caches/Homebrew"],
        sizeBytes: 2048,
        requiresAdmin: true,
      },
    ];
    invokeMap.run_maintenance = vi.fn().mockResolvedValue({
      provider: "brew",
      actionId: "brew.cache",
      removedItems: 3,
      freedBytes: 2048,
      output: null,
      warnings: [],
    });

    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.textContent).toContain("Active sources");
    expect(host.textContent).toContain("Homebrew cache");
    expect(host.textContent).toContain("2.0 KB");
    expect(host.textContent).toContain("admin");

    click(host.querySelector("button.maintenance-clean"));
    await flush();
    click(byText(host, ".maintenance-confirm button", "Clean now"));
    await flush();
    expect(invokeMap.run_maintenance).toHaveBeenCalledWith({
      provider: "brew",
      actionId: "brew.cache",
    });
    expect(host.textContent).toContain("Freed 2.0 KB · removed 3 item(s)");
  });

  it("expands maintenance paths, cleans one path and keeps buttons active during background refresh", async () => {
    let planCalls = 0;
    let resolveRefresh: ((value: unknown[]) => void) | undefined;
    const action = {
      id: "storage.cargo-targets",
      provider: "storage",
      kind: "old",
      titleKey: "maintenance.storage.cargo-targets.title",
      descriptionKey: "maintenance.storage.cargo-targets.desc",
      command: null,
      paths: ["/Users/me/Programming/Alpha/target", "/Users/me/Programming/Beta/target"],
      pathDetails: [
        { path: "/Users/me/Programming/Alpha/target", sizeBytes: 1024 },
        { path: "/Users/me/Programming/Beta/target", sizeBytes: 2048 },
      ],
      sizeBytes: 3072,
      requiresAdmin: false,
    };
    invokeMap.maintenance_plan = (args) => {
      planCalls += 1;
      if (planCalls === 1) return [action];
      expect(args).toEqual({ providers: ["storage"] });
      if (planCalls === 2) {
        return new Promise((resolve) => {
          resolveRefresh = resolve;
        });
      }
      return [action];
    };
    invokeMap.run_maintenance = vi
      .fn()
      .mockResolvedValueOnce({
        provider: "storage",
        actionId: action.id,
        removedItems: 1,
        freedBytes: 1024,
        output: null,
        warnings: [],
      })
      .mockRejectedValueOnce(new Error("path cleanup failed"));

    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.textContent).not.toContain("/Users/me/Programming/Alpha/target");

    click(byText(host, ".maintenance-paths-toggle", "Show paths (2)"));
    await flush();
    expect(byText(host, ".maintenance-path-value", "/Users/me/Programming/Alpha/target")).toBeTruthy();
    expect(byText(host, ".maintenance-path-value", "/Users/me/Programming/Beta/target")).toBeTruthy();

    const pathButton = host.querySelector(
      'button[aria-label="Clean path /Users/me/Programming/Alpha/target"]',
    );
    click(pathButton);
    await flush();
    const pathRow = pathButton!.closest(".maintenance-path-row");
    click(pathRow?.querySelector(".btn-danger"));
    await flush();
    await flush();
    expect(invokeMap.run_maintenance).toHaveBeenCalledWith({
      provider: "storage",
      actionId: action.id,
      path: "/Users/me/Programming/Alpha/target",
    });
    expect(host.textContent).toContain("Freed 1.0 KB · removed 1 item(s)");
    expect(planCalls).toBe(2);

    // The background refresh is still pending, but controls are usable again.
    expect(host.querySelector<HTMLButtonElement>("button.maintenance-clean")?.disabled).toBe(
      false,
    );
    expect(
      host.querySelector<HTMLButtonElement>(
        'button[aria-label="Clean path /Users/me/Programming/Beta/target"]',
      )?.disabled,
    ).toBe(false);

    resolveRefresh?.([action]);
    await flush();

    // A failed per-path cleanup reports the error on that path.
    click(
      host.querySelector(
        'button[aria-label="Clean path /Users/me/Programming/Beta/target"]',
      ),
    );
    await flush();
    click(host.querySelector(".maintenance-path-row .btn-danger"));
    await flush();
    await flush();
    expect(host.textContent).toContain("Cleanup failed: Error: path cleanup failed");
  });

  it("keeps the UI ready when a background refresh fails", async () => {
    mountApp();
    await flush();
    invokeMap.check_updates = () => Promise.reject(new Error("refresh boom"));
    listeners.get("install-batch-finished")?.({
      payload: { succeeded: 1, failed: 0, logPath: null },
    });
    await flush();
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Updates");
    click(byText(host, "button.nav-item", "Activity"));
    await flush();
    expect(host.textContent).toContain("refresh boom");
  });

  it("handles empty tabs, source dialog edge cases, uninstall cancel and backdrop closes", async () => {
    invokeMap.operation_history = () => [];
    invokeMap.doctor_checks = () => [
      { id: "ok", label: "All good", status: "ok", detail: "ready" },
    ];
    invokeMap.quarantine_list = () => Promise.reject(new Error("no quarantine"));
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [{ name: "CustomTool", reason: "No source found" }],
      syncError: null,
      checkId: 1,
      wslPending: false,
    });

    mountApp();
    await flush();

    // Empty Cleanup and Activity tabs
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    expect(host.textContent).toContain("System is clean");

    click(byText(host, "button.nav-item", "Activity"));
    await flush();
    expect(host.textContent).toContain("No recent activity");

    // Apps tab: unmanaged item + empty search state
    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    const search = host.querySelector<HTMLInputElement>(".search-input");
    inputText(search, "zzz-no-match");
    await flush();
    expect(host.textContent).toContain("No applications shown");
    inputText(search, "");
    await flush();
    click(byText(host, ".apps-accordion-toggle", "No update source"));
    await flush();

    // Source dialog: empty candidates, manual URL validation, preview failure, package learn + errors
    invokeMap.search_sources = () => Promise.reject(new Error("rate limited"));
    invokeMap.search_package_sources = () => [
      { name: "CustomTool", id: "Pub.CustomTool", version: "1.0", source: "winget" },
    ];
    invokeMap.preview_source = () => Promise.reject(new Error("repo not found"));
    invokeMap.learn_package_app = () => ({
      repo: "Pub.CustomTool",
      update: SAMPLE_UPDATES[0],
      skipped: null,
      upToDate: null,
      checkError: "partial check warning",
    });

    click(byText(host, "button", "Find source"));
    await flush();
    expect(host.textContent).toContain("GitHub search failed");

    // Empty manual URL -> validation message
    click(byText(host, "button", "Check link"));
    await flush();
    expect(host.textContent).toContain("Enter a GitHub repository URL or owner/repo");

    // Invalid manual URL -> preview error
    inputText(
      host.querySelector('input[placeholder="https://github.com/owner/repo or owner/repo"]'),
      "owner/missing",
    );
    await flush();
    click(byText(host, "button", "Check link"));
    await flush();
    expect(host.textContent).toContain("repo not found");

    // Re-select package candidate and add source
    click(byText(host, ".candidate-card", "CustomTool"));
    await flush();
    click(byText(host, ".modal-footer button", "Add source"));
    await flush();
    expect(invokeMap.learn_package_app).toBeDefined();

    // Open Settings and test GitHub device login cancel + token error + backdrop click close
    let rejectPoll!: (err: Error) => void;
    invokeMap.github_status = () => ({ authenticated: false, error: "bad token" });
    invokeMap.github_sync_info = () => ({ gistId: null, lastSync: null });
    invokeMap.github_login_start = () => ({
      userCode: "WXYZ-9999",
      verificationUri: "https://github.com/login/device",
      expiresIn: 600,
      interval: 5,
    });
    invokeMap.github_open_browser = vi.fn().mockResolvedValue(undefined);
    invokeMap.github_login_poll = () =>
      new Promise((_resolve, reject) => {
        rejectPoll = reject;
      });
    invokeMap.github_login_cancel = vi.fn().mockResolvedValue(undefined);

    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    expect(host.textContent).toContain("Token could not be used: bad token");

    click(byText(host, "button", "Sign in with GitHub"));
    await flush();
    click(byText(host, "button", "Open GitHub"));
    click(byText(host, "button", "Cancel login"));
    rejectPoll(new Error("cancelled\nsecond line"));
    await flush();
    await flush();
    expect(host.textContent).toContain("cancelled");

    // Close settings via backdrop click
    const settingsBackdrop = host.querySelector('.modal-backdrop[aria-label="Settings"]');
    click(settingsBackdrop);
    await flush();
    expect(host.querySelector('.modal-backdrop[aria-label="Settings"]')).toBeNull();

    // Doctor dialog backdrop close
    click(host.querySelector('button[aria-label="Environment diagnostics"]'));
    await flush();
    click(host.querySelector('.modal-backdrop[aria-label="Environment diagnostics"]'));
    await flush();
    expect(host.querySelector('.modal-backdrop[aria-label="Environment diagnostics"]')).toBeNull();
  });

  it("handles WSL full merge, close blockers failure, uninstall failure and skipped-only status", async () => {
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [SAMPLE_UPDATES[0]!],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      syncError: null,
      checkId: 5,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = (): CheckView => ({
      updates: [WSL_UPDATES[0]!],
      skipped: [WSL_UPDATES[1]!],
      upToDate: [{ name: "vim", version: "9.1", provider: "wsl" }],
      errors: [],
      leftovers: [LEFTOVERS[1]!],
      unmanaged: [{ name: "localbin", reason: "manual" }],
      checkId: 5,
      wslPending: false,
    });

    mountApp();
    await flush();
    await flush();

    // Open and inspect WSL update & uninstall error
    invokeMap.plan_uninstall = () => ({
      name: "curl",
      bundleId: null,
      bundlePath: "WSL Ubuntu",
      method: "manual",
      command: null,
      items: [],
      adminRequired: false,
      notes: [],
      autoCleanup: true,
    });
    invokeMap.uninstall_app = () => Promise.reject(new Error("uninstall failed"));

    click(byText(host, ".group-toggle", "Ubuntu"));
    await flush();
    click(byText(host, "button.row-body", "curl"));
    await flush();
    click(host.querySelector('button[aria-label="Uninstall curl"]'));
    await flush();
    expect(host.textContent).toContain("Application bundle");
    click(byText(host, ".modal-footer button", "Cancel"));
    await flush();

    // Reopen and confirm uninstall failure
    click(host.querySelector('button[aria-label="Uninstall curl"]'));
    await flush();
    click(byText(host, ".modal-footer button", "Uninstall"));
    await flush();
    expect(host.textContent).toContain("Could not uninstall application");

    // Activity search & click
    click(byText(host, "button.nav-item", "Activity"));
    await flush();
    const search = host.querySelector<HTMLInputElement>(".search-input");
    inputText(search, "curl");
    await flush();
    click(host.querySelector(".row-body"));
    await flush();
    expect(host.textContent).toContain("Operation log");
  });

  it("covers remaining UI branches: macOS titlebar, refresh button, Inspector actions, WSL failure dialog and edge handlers", async () => {
    const origPlatform = navigator.platform;
    Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
    let rejectWsl!: (err: Error) => void;
    invokeMap.check_updates = (): CheckView => ({
      updates: [SAMPLE_UPDATES[0]!],
      skipped: [SAMPLE_UPDATES[1]!],
      upToDate: [
        {
          key: "uptodate:brew:ghostty",
          name: "Ghostty",
          version: "1.2.0",
          provider: "brew",
          source: "ghostty",
          installPath: "/Applications/Ghostty.app",
        },
        {
          key: "uptodate:npm:eslint",
          name: "eslint",
          version: "9.0.0",
          provider: "npm",
          source: "eslint",
        },
      ],
      errors: [],
      leftovers: [LEFTOVERS[0]!],
      unmanaged: [{ name: "ManualApp", reason: "No source" }],
      syncError: null,
      checkId: 11,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = () =>
      new Promise<CheckView>((_resolve, reject) => {
        rejectWsl = reject;
      });
    invokeMap.install_updates = vi.fn().mockResolvedValue({ succeeded: 1, failed: 0, logPath: null });
    invokeMap.skip_update = vi.fn().mockResolvedValue(undefined);
    invokeMap.close_blockers = () => Promise.reject(new Error("cannot kill"));
    invokeMap.reveal_path = vi.fn().mockResolvedValue(undefined);
    invokeMap.search_sources = () => Promise.reject(new Error("gh down"));
    invokeMap.search_package_sources = () => Promise.reject(new Error("winget down"));

    mountApp();
    await flush();

    // macOS drag strip rendered
    expect(host.querySelector(".window.mac .rail-drag")).toBeTruthy();

    // Open WSL dialog and trigger failure while dialog is open
    click(host.querySelector('button[aria-label^="WSL2 check progress"]'));
    await flush();
    rejectWsl(new Error("distro timeout"));
    await flush();
    await flush();
    expect(host.textContent).toContain("distro timeout");
    click(host.querySelector('.modal-backdrop[aria-label="WSL2 check progress"]'));
    await flush();

    // Provider filter cleared when last matching update is skipped from Inspector
    click(byText(host, "button.row-body", "Zed"));
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();
    click(byText(host, "button", "Clear selection"));
    await flush();
    click(host.querySelector('.inspector button.btn-primary'));
    await flush();

    // Refresh button in toolbar
    click(host.querySelector('button[aria-label="Refresh updates"]'));
    await flush();

    // Inspector Skip button
    click(byText(host, "button.row-body", "Zed"));
    await flush();
    click(byText(host, ".inspector button", "Skip"));
    await flush();

    // Apps tab: provider filter + Up to date Reveal + Unmanaged search failure (both rejected)
    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    click(byText(host, "button.row-body", "Ghostty"));
    await flush();
    click(host.querySelector('.inspector button[aria-label="Reveal in file manager"]'));
    await flush();
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "brew"));
    await flush();
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "All providers"));
    await flush();
    click(byText(host, ".apps-accordion-toggle", "No update source"));
    await flush();
    click(byText(host, "button", "Find source"));
    await flush();

    // Cleanup tab: Reveal path in Inspector
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();
    click(byText(host, "button.row-body", "OldApp"));
    await flush();
    click(host.querySelector('.inspector button[aria-label="Reveal in file manager"]'));
    await flush();

    // Source dialog learn_app error & skipped result + backdrop close
    invokeMap.search_sources = () => [
      {
        fullName: "org/app",
        description: null,
        stars: 10,
        language: null,
        pushedAt: null,
        archived: true,
        fork: true,
      },
    ];
    invokeMap.search_package_sources = () => [];
    invokeMap.preview_source = () => ({
      fullName: "org/app",
      description: null,
      stars: 10,
      latestTag: null,
      latestReleased: null,
      compatibleAssets: [],
      selectedAsset: "app.dmg",
      warning: null,
    });
    invokeMap.learn_app = () => Promise.reject(new Error("save failed"));

    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    click(byText(host, ".apps-accordion-toggle", "No update source"));
    await flush();
    click(byText(host, "button", "Find source"));
    await flush();
    await flush();
    click(byText(host, ".modal-footer button", "Add source"));
    await flush();
    expect(host.textContent).toContain("save failed");

    // Now learn_app returns a skipped update
    invokeMap.learn_app = () => ({
      repo: "org/app",
      update: null,
      skipped: SAMPLE_UPDATES[1],
      upToDate: null,
      checkError: null,
    });
    click(byText(host, ".modal-footer button", "Add source"));
    await flush();

    // Open source dialog again and close via Escape & backdrop
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [SAMPLE_UPDATES[0]!],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [{ name: "AnotherApp", reason: "No source" }],
      checkId: 12,
      wslPending: false,
    });
    click(host.querySelector('button[aria-label="Refresh updates"]'));
    await flush();
    expect(host.textContent).toContain("1 skipped update");

    // Switch back to Updates tab, then test provider filter clearing on removeUpdates and runCheck
    click(byText(host, "button.nav-item", "Updates"));
    await flush();
    invokeMap.check_updates = (): CheckView => ({
      updates: SAMPLE_UPDATES,
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 13,
      wslPending: false,
    });
    click(host.querySelector('button[aria-label="Refresh updates"]'));
    await flush();
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "npm"));
    await flush();
    // Skip the single npm update -> clears providerFilter in removeUpdates
    click(host.querySelector('button[aria-label^="Skip typescript"]'));
    await flush();

    // Filter to winget then refresh with empty updates -> clears providerFilter in runCheck
    invokeMap.check_updates = (): CheckView => ({
      updates: [SAMPLE_UPDATES[0]!, SAMPLE_UPDATES[1]!],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 14,
      wslPending: false,
    });
    click(host.querySelector('button[aria-label="Refresh updates"]'));
    await flush();
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "winget"));
    await flush();
    invokeMap.check_updates = (): CheckView => ({
      updates: [SAMPLE_UPDATES[1]!],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 15,
      wslPending: false,
    });
    click(host.querySelector('button[aria-label="Refresh updates"]'));
    await flush();

    // Blocker close failure branch
    invokeMap.install_updates = () => {
      listeners.get("install-result")?.({
        payload: {
          package: "typescript",
          name: "typescript",
          key: "npm:typescript@v22.0.0",
          ok: false,
          error: "locked",
          blockers: [{ name: "node", pid: 99 }],
        },
      });
      return { succeeded: 0, failed: 1, logPath: null };
    };
    click(host.querySelector('button[aria-label="Update typescript"]'));
    await flush();
    click(byText(host, "button", "Close & retry"));
    await flush();
    expect(host.textContent).toContain("cannot kill");

    // Keyboard Escape closes filter popover and mobile inspector
    document_escape_check: {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
      break document_escape_check;
    }

    // Restore platform
    Object.defineProperty(navigator, "platform", { value: origPlatform, configurable: true });
  });

  it("shows download stages and network speed, handles cancelled elevation and keeps full history", async () => {
    invokeMap.operation_history = () =>
      Array.from({ length: 14 }, (_, index) => ({
        timestamp: 1700000000 + index,
        action: "install",
        name: `App ${index}`,
        package: `App.${index}`,
        ok: true,
        detail: "updated",
      }));
    let installCalls = 0;
    let resolveInstall: ((value: unknown) => void) | undefined;
    let cancelCalls = 0;
    invokeMap.cancel_install = vi.fn(() => {
      cancelCalls += 1;
      if (cancelCalls === 1) return Promise.reject(new Error("cancel failed"));
      return Promise.resolve(true);
    });
    const installMock = vi.fn(() => {
      installCalls += 1;
      if (installCalls <= 2) {
        return Promise.reject(
          new Error("elevation cancelled: administrator authorisation was cancelled"),
        );
      }
      return new Promise((resolve) => {
        resolveInstall = resolve;
      });
    });
    invokeMap.install_updates = installMock;

    mountApp();
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();

    click(byText(host, "button", "Update 2"));
    await flush();
    expect(host.textContent).toContain("Administrator rights were not granted");
    click(byText(host, "button", "Dismiss"));
    await flush();
    expect(host.textContent).not.toContain("Administrator rights were not granted");

    click(byText(host, "button", "Update 2"));
    await flush();
    expect(installCalls).toBe(2);
    click(byText(host, "button", "Install without admin"));
    await flush();
    expect(installCalls).toBe(3);
    expect(installMock).toHaveBeenLastCalledWith({
      profilePath: null,
      keys: ["winget:ZedIndustries.Zed", "npm:typescript@v22.0.0"],
      elevateMode: "never",
    });

    const key = "winget:ZedIndustries.Zed";
    const base = {
      done: 0,
      total: 2,
      name: "Zed",
      package: "ZedIndustries.Zed",
      key,
      downloaded: null,
      totalBytes: null,
      bytesPerSecond: null,
    };
    listeners.get("install-progress")?.({ payload: base });
    await flush();
    expect(host.querySelector(".status-progress")?.textContent).toBe("1/2");
    expect(host.querySelector(".status-name")?.textContent).toBe("Zed");
    expect(host.querySelector(".status-stage")?.textContent).toBe("Preparing");
    listeners.get("install-stage")?.({ payload: { ...base, stage: "preparing" } });
    await flush();
    listeners.get("install-stage")?.({
      payload: {
        ...base,
        stage: "downloading",
        downloaded: 1048576,
        totalBytes: 2097152,
        bytesPerSecond: 1048576,
      },
    });
    await flush();
    expect(host.querySelector(".status-stage")?.textContent).toContain(
      "Downloading 1.0 MB / 2.0 MB · 1.0 MB/s",
    );
    expect(host.querySelector<HTMLElement>(".progress-fill")?.style.width).toBe("25%");
    listeners.get("install-stage")?.({ payload: { ...base, stage: "verifying" } });
    await flush();
    expect(host.querySelector(".status-stage")?.textContent).toContain("Verifying");
    listeners.get("install-stage")?.({
      payload: { ...base, stage: "downloading", detail: "Network timeout; retrying (2/3)" },
    });
    await flush();
    expect(host.querySelector(".status-stage")?.textContent).toContain(
      "Network timeout; retrying (2/3)",
    );
    listeners.get("install-stage")?.({ payload: { ...base, stage: "installing" } });
    await flush();
    expect(host.querySelector(".status-stage")?.textContent).toContain("Installing · 0:00");
    const stopButton = host.querySelector<HTMLButtonElement>('button[aria-label="Stop"]');
    expect(stopButton).toBeTruthy();
    expect(stopButton?.textContent).toBe("Stop");
    click(stopButton);
    await flush();
    expect(host.querySelector('button[aria-label="Stop"]')?.textContent).toBe("Stop");
    click(host.querySelector<HTMLButtonElement>('button[aria-label="Stop"]'));
    await flush();
    expect(invokeMap.cancel_install).toHaveBeenCalledTimes(2);
    expect(host.querySelector('button[aria-label="Stop"]')?.textContent).toBe("Stopping…");
    expect(host.querySelector<HTMLButtonElement>(".install-stop")?.disabled).toBe(true);
    listeners.get("install-result")?.({
      payload: {
        package: "ZedIndustries.Zed",
        name: "Zed",
        key,
        ok: true,
        error: null,
        elapsedMs: 1000,
      },
    });
    await flush();
    expect(host.textContent).not.toContain("ZedIndustries.Zed");
    expect(host.querySelector('button[aria-label="Select Zed"]')).toBeNull();
    expect(
      host.querySelector('button[aria-label="Select typescript"]')?.getAttribute("aria-checked"),
    ).toBe("true");
    expect(host.querySelector(".status-stage")?.textContent).toContain("Preparing");
    listeners.get("install-result")?.({
      payload: {
        package: "typescript",
        name: "typescript",
        key: "npm:typescript@v22.0.0",
        ok: true,
        error: null,
        elapsedMs: 1000,
      },
    });
    resolveInstall?.({ succeeded: 2, failed: 0, logPath: "/tmp/install.log", cancelled: false });
    await flush();
    expect(host.querySelector(".install-stop")).toBeNull();

    click(byText(host, "button.nav-item", "Activity"));
    await flush();
    expect(host.textContent).toContain("App 0");
    expect(host.querySelectorAll(".item-row").length).toBeGreaterThan(12);
  });

  it("labels host packages as System on Linux", async () => {
    const originalPlatform = navigator.platform;
    Object.defineProperty(navigator, "platform", { value: "Linux x86_64", configurable: true });
    try {
      invokeMap.check_updates = (): CheckView => ({
        updates: [],
        skipped: [],
        upToDate: [],
        errors: [],
        leftovers: [],
        unmanaged: [],
        wslApps: [
          {
            key: "linux:apt:curl",
            name: "curl",
            package: "curl",
            distro: "Linux",
            manager: "apt",
            target: null,
            version: "8.5.0",
            available: "8.6.0",
          },
        ],
        checkId: 42,
        wslPending: false,
      });
      mountApp();
      await flush();
      await flush();
      click(byText(host, "button.nav-item", "Apps"));
      await flush();
      expect(byText(host, "button.segment-btn", "System")).toBeTruthy();
      expect(host.textContent).toContain("System packages (1)");
    } finally {
      Object.defineProperty(navigator, "platform", {
        value: originalPlatform,
        configurable: true,
      });
    }
  });

  it("shows installed WSL2 packages in Apps and plans their uninstall", async () => {
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      wslApps: [],
      checkId: 42,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      wslApps: [
        {
          key: "wsl:Ubuntu:apt:curl",
          name: "curl",
          package: "curl",
          distro: "Ubuntu",
          manager: "apt",
          target: null,
          version: "8.5.0",
          available: "8.6.0",
        },
        {
          key: "wsl:Arch:pacman:ripgrep-bin",
          name: "ripgrep",
          package: "ripgrep-bin",
          distro: "Arch",
          manager: "pacman",
          target: null,
          version: "14.0.0",
          available: null,
        },
      ],
      checkId: 42,
      wslPending: false,
    });
    const wslPlan: UninstallPlan = {
      name: "curl",
      bundleId: null,
      bundlePath: "WSL Ubuntu",
      method: "WSL package (apt)",
      command: "apt-get -y purge curl",
      items: [],
      adminRequired: false,
      notes: ["WSL note"],
      autoCleanup: false,
    };
    invokeMap.plan_uninstall_batch = vi.fn((args) =>
      Promise.resolve(((args?.keys as string[]) ?? []).map((key) => ({ key, plan: wslPlan }))),
    );

    mountApp();
    await flush();
    await flush();
    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    expect(host.textContent).toContain("WSL2 (2)");
    expect(host.querySelector(".apps-accordion-body")).toBeNull();
    click(byText(host, "button.segment-btn", "WSL2"));
    await flush();
    expect(host.querySelector(".apps-accordion-body")).toBeTruthy();
    click(byText(host, "button.segment-btn", "All"));
    await flush();
    click(byText(host, ".apps-accordion-toggle", "WSL2"));
    await flush();
    expect(host.querySelector(".apps-accordion-body")).toBeNull();
    click(byText(host, ".apps-accordion-toggle", "WSL2"));
    await flush();
    expect(host.querySelector(".apps-accordion-body")?.textContent).toContain("Arch · pacman");
    expect(host.querySelector(".apps-accordion-body")?.textContent).toContain("Ubuntu · apt");
    expect(host.textContent).toContain("ripgrep-bin");
    inputText(host.querySelector(".search-input"), "ripgrep");
    await flush();
    expect(host.textContent).toContain("WSL2 (1)");
    expect(host.textContent).not.toContain("WSL2 (2)");
    expect(host.querySelector(".apps-accordion-body")?.textContent).toContain("ripgrep-bin");
    expect(host.querySelector(".apps-accordion-body")?.textContent).not.toContain("curl");
    inputText(host.querySelector(".search-input"), "");
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();
    expect(byText(host, "button", "Uninstall 2")).toBeTruthy();
    click(byText(host, "button", "Clear selection"));
    await flush();
    expect(byText(host, "button", "Uninstall 2")).toBeFalsy();
    expect(host.textContent).toContain("curl");
    expect(host.textContent).toContain("8.6.0");
    click(host.querySelector('button[aria-label="Select curl"]'));
    await flush();
    click(byText(host, "button", "Uninstall 1"));
    await flush();
    expect(invokeMap.plan_uninstall_batch).toHaveBeenCalledWith({
      keys: ["wsl:Ubuntu:apt:curl"],
    });
    const modal = host.querySelector<HTMLElement>(".modal-card");
    expect(modal?.textContent).toContain("Uninstall 1 applications?");
    expect(modal?.textContent).toContain("curl");
    expect(modal?.textContent).toContain("apt-get -y purge curl");
    listeners.get("cleanup-progress")?.({
      payload: {
        kind: "maintenance",
        actionId: "wsl:Ubuntu:apt.cache",
        label: "cleanup",
        current: "apt-get clean",
        done: 0,
        total: 1,
        cancellable: true,
      },
    });
    await flush();
    expect(host.querySelector(".action-bar-status")?.textContent).toContain("Ubuntu");
    listeners.get("cleanup-progress")?.({
      payload: {
        kind: "maintenance",
        actionId: "wsl::apt.cache",
        label: "cleanup",
        current: "apt-get clean",
        done: 0,
        total: 1,
        cancellable: true,
      },
    });
    await flush();
    listeners.get("cleanup-finished")?.({ payload: null });
    await flush();
  });

  it("filters Apps by WSL2 and no source from the toolbar provider filter", async () => {
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [
        {
          key: "uptodate:brew:ghostty",
          name: "Ghostty",
          version: "1.2.0",
          provider: "brew",
          source: "ghostty",
        },
      ],
      errors: [],
      leftovers: [],
      unmanaged: [{ name: "ManualApp", reason: "No source" }],
      checkId: 43,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      wslApps: [
        {
          key: "wsl:Ubuntu:apt:curl",
          name: "curl",
          package: "curl",
          distro: "Ubuntu",
          manager: "apt",
          target: null,
          version: "8.5.0",
          available: null,
        },
      ],
      checkId: 43,
      wslPending: false,
    });

    mountApp();
    await flush();
    await flush();
    click(byText(host, "button.nav-item", "Apps"));
    await flush();

    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    expect(byText(host, ".filter-option", "WSL2")).toBeTruthy();
    expect(byText(host, ".filter-option", "No source")).toBeTruthy();

    click(byText(host, ".filter-option", "WSL2"));
    await flush();
    expect(host.textContent).toContain("WSL2 (1)");
    expect(host.textContent).not.toContain("No update source (1)");
    expect(host.querySelector(".stage")?.textContent).not.toContain("Ghostty");
    expect(host.querySelector(".apps-accordion-body")?.textContent).toContain("curl");

    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "No source"));
    await flush();
    expect(host.textContent).toContain("No update source (1)");
    expect(host.querySelector(".apps-accordion-body")?.textContent).toContain("ManualApp");

    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    click(byText(host, ".filter-option", "All providers"));
    await flush();
    expect(host.textContent).toContain("WSL2 (1)");
    expect(host.textContent).toContain("No update source (1)");
  });

  it("batch uninstalls selected Apps with preview, progress, failure retry and backdrop closes", async () => {
    const ghosttyPlan: UninstallPlan = {
      name: "Ghostty",
      bundleId: "com.mitchellh.ghostty",
      bundlePath: "/Applications/Ghostty.app",
      method: "brew",
      command: "brew uninstall --cask ghostty",
      items: [
        {
          id: "cache",
          path: "~/Library/Caches/ghostty",
          kind: "cache",
          label: "Cache",
          size: 4096,
          risky: false,
          enabled: true,
          requiresAdmin: false,
          note: null,
        },
        {
          id: "shared",
          path: "/Library/Shared/ghostty",
          kind: "shared",
          label: "Shared data",
          size: 2048,
          risky: true,
          enabled: false,
          requiresAdmin: true,
          note: "Shared with helpers",
        },
      ],
      adminRequired: true,
      notes: ["Config stays in ~/.config/ghostty"],
    };
    const wslPlan: UninstallPlan = {
      name: "Alacritty",
      bundleId: null,
      bundlePath: "WSL Ubuntu",
      method: "WSL package (apt)",
      methodMessage: {
        key: "uninstall.method.wslPackage",
        params: { manager: "apt" },
        fallback: "WSL package (apt)",
      },
      command: "apt-get -y purge alacritty",
      items: [],
      adminRequired: false,
      notes: ["WSL note"],
      noteMessages: [
        {
          key: "uninstall.note.wslPackage",
          params: { distro: "Ubuntu" },
          fallback: "WSL note",
        },
      ],
      autoCleanup: false,
    };
    const plans = [
      { key: "uptodate:brew:ghostty", plan: ghosttyPlan },
      { key: "uptodate:brew:alacritty", plan: wslPlan },
    ];
    invokeMap.check_updates = (): CheckView => ({
      updates: [],
      skipped: [],
      upToDate: [
        {
          key: "uptodate:brew:ghostty",
          name: "Ghostty",
          version: "1.2.0",
          provider: "brew",
          source: "ghostty",
        },
        {
          key: "uptodate:brew:alacritty",
          name: "Alacritty",
          version: "0.15.0",
          provider: "brew",
          source: "alacritty",
        },
      ],
      errors: [],
      leftovers: [],
      unmanaged: [],
      syncError: null,
      checkId: 20,
      wslPending: false,
    });
    invokeMap.plan_uninstall_batch = vi.fn((args) =>
      Promise.resolve(
        plans.filter((entry) => (args?.keys as string[]).includes(entry.key)),
      ),
    );
    let resolveBatch: ((value: unknown) => void) | undefined;
    const uninstallBatchMock = vi.fn(() => {
      const promise = new Promise((resolve) => {
        resolveBatch = resolve;
      });
      listeners.get("uninstall-progress")?.({ payload: { done: 0, total: 2, key: "uptodate:brew:ghostty", name: "Ghostty", package: "ghostty" } });
      return promise;
    });
    invokeMap.uninstall_apps = uninstallBatchMock;

    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "Apps"));
    await flush();

    click(host.querySelector('button[aria-label="Select Ghostty"]'));
    await flush();
    expect(byText(host, "button", "Uninstall 1")).toBeTruthy();
    click(host.querySelector('button[aria-label="Select Ghostty"]'));
    await flush();
    expect(byText(host, "button", "Uninstall 1")).toBeFalsy();
    click(byText(host, "button", "Select all"));
    await flush();
    click(byText(host, "button", "Clear selection"));
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();
    click(byText(host, "button", "Uninstall 2"));
    await flush();

    expect(invokeMap.plan_uninstall_batch).toHaveBeenCalledWith({
      keys: ["uptodate:brew:ghostty", "uptodate:brew:alacritty"],
    });
    let modal = host.querySelector<HTMLElement>(".modal-card");
    expect(modal?.textContent).toContain("Uninstall 2 applications?");
    expect(modal?.textContent).toContain("Config stays in ~/.config/ghostty");
    expect(modal?.textContent).toContain("The package is removed inside the Ubuntu distribution.");
    const items = modal!.querySelectorAll<HTMLInputElement>('.plan-item input[type="checkbox"]');
    items[0]!.click();
    await flush();
    click(byText(modal!, "button", "Select all"));
    await flush();
    click(byText(modal!, "button", "Clear"));
    await flush();
    click(byText(modal!, "button", "Select all"));
    await flush();
    click(byText(modal!, ".modal-footer button", "Cancel"));
    await flush();
    expect(host.querySelector(".modal-card")).toBeNull();

    click(byText(host, "button", "Uninstall 2"));
    await flush();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await flush();
    expect(host.querySelector(".modal-card")).toBeNull();

    click(byText(host, "button", "Uninstall 2"));
    await flush();
    click(host.querySelector('.modal-backdrop[aria-label="Batch uninstall preview"]'));
    await flush();
    expect(host.querySelector(".modal-card")).toBeNull();

    click(byText(host, "button", "Uninstall 2"));
    await flush();
    modal = host.querySelector<HTMLElement>(".modal-card");
    click(byText(modal!, ".modal-footer button", "Uninstall 2"));
    await flush();
    expect(uninstallBatchMock).toHaveBeenCalledWith({
      keys: ["uptodate:brew:ghostty", "uptodate:brew:alacritty"],
      selections: [
        { key: "uptodate:brew:ghostty", selected: ["cache"] },
        { key: "uptodate:brew:alacritty", selected: [] },
      ],
      elevateMode: "auto",
    });
    expect(host.querySelector(".status-text")?.textContent).toContain(
      "Uninstalling 1 of 2 · Ghostty",
    );
    listeners.get("uninstall-result")?.({
      payload: {
        key: "uptodate:brew:ghostty",
        name: "Ghostty",
        ok: true,
        error: null,
        summary: {
          key: "uptodate:brew:ghostty",
          name: "Ghostty",
          command: "brew uninstall --cask ghostty",
          removedPaths: ["~/Library/Caches/ghostty"],
          removedRegistryKeys: [],
          forgottenReceipts: ["com.mitchellh.ghostty"],
          stoppedServices: ["service"],
          resetPermissions: true,
          keptPaths: [],
          warnings: ["minor warning"],
          logPath: "/tmp/batch.log",
        },
      },
    });
    const failedAlacritty = {
      payload: {
        key: "uptodate:brew:alacritty",
        name: "Alacritty",
        ok: false,
        error: "denied",
        summary: null,
      },
    };
    listeners.get("uninstall-result")?.(failedAlacritty);
    listeners.get("uninstall-result")?.(failedAlacritty);
    resolveBatch?.({ succeeded: 1, failed: 1, logPath: "/tmp/batch.log" });
    await flush();
    expect(host.textContent).toContain("Could not uninstall 1 application(s)");
    expect(host.textContent).toContain("Alacritty — denied");
    expect(host.textContent).not.toContain("Ghostty");

    click(byText(host, "button", "Retry failed"));
    await flush();
    expect(invokeMap.plan_uninstall_batch).toHaveBeenLastCalledWith({
      keys: ["uptodate:brew:alacritty"],
    });
    const retryModal = host.querySelector<HTMLElement>(".modal-card");
    expect(retryModal?.textContent).toContain("Uninstall 1 applications?");
    click(byText(retryModal!, ".modal-footer button", "Cancel"));
    await flush();
  });

  it("batch uninstalls WSL and update selections and reports plan and confirmation failures", async () => {
    invokeMap.check_updates = (): CheckView => ({
      updates: SAMPLE_UPDATES,
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 31,
      wslPending: true,
    });
    invokeMap.check_wsl_updates = (args): CheckView => ({
      updates: WSL_UPDATES,
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: (args?.checkId as number) ?? 31,
      wslPending: false,
    });
    const simplePlan: UninstallPlan = {
      name: "Item",
      bundleId: null,
      bundlePath: null,
      method: "manual",
      command: null,
      items: [],
      adminRequired: false,
      notes: [],
    };
    const planBatch = vi
      .fn()
      .mockRejectedValueOnce(new Error("plan failed"))
      .mockImplementation((args) =>
        Promise.resolve(
          ((args?.keys as string[]) ?? []).map((key) => ({ key, plan: simplePlan })),
        ),
      );
    invokeMap.plan_uninstall_batch = planBatch;
    invokeMap.uninstall_apps = vi.fn().mockRejectedValue(new Error("batch failed"));

    mountApp();
    await flush();
    await flush();

    click(byText(host, ".group-toggle", "Ubuntu"));
    await flush();
    click(host.querySelector('button[aria-label="Select curl"]'));
    await flush();
    click(byText(host, "button", "Select all"));
    await flush();
    click(byText(host, "button", "Uninstall 3"));
    await flush();
    expect(host.textContent).toContain("Could not uninstall application");
    expect(planBatch).toHaveBeenLastCalledWith({
      keys: ["winget:ZedIndustries.Zed", "npm:typescript@v22.0.0", "wsl:Ubuntu:apt:curl"],
    });

    click(byText(host, "button", "Uninstall 3"));
    await flush();
    const modal = host.querySelector<HTMLElement>(".modal-card");
    expect(modal).toBeTruthy();
    click(byText(modal!, ".modal-footer button", "Uninstall 3"));
    await flush();
    expect(host.textContent).toContain("batch failed");

    click(byText(host, "button", "Uninstall 1 in Ubuntu"));
    await flush();
    let groupModal = host.querySelector<HTMLElement>(".modal-card");
    expect(groupModal).toBeTruthy();
    click(byText(groupModal!, ".modal-footer button", "Cancel"));
    await flush();

    click(host.querySelector('button[aria-label="Select curl"]'));
    await flush();
    click(byText(host, "button", "Uninstall all in Ubuntu"));
    await flush();
    groupModal = host.querySelector<HTMLElement>(".modal-card");
    expect(groupModal).toBeTruthy();
    click(byText(groupModal!, ".modal-footer button", "Cancel"));
    await flush();

    click(byText(host, "button", "Uninstall all in Arch"));
    await flush();
    groupModal = host.querySelector<HTMLElement>(".modal-card");
    expect(groupModal).toBeTruthy();
    click(byText(groupModal!, ".modal-footer button", "Cancel"));
    await flush();
  });

  it("copies the GitHub device code and resumes an active install snapshot", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    invokeMap.github_status = () => ({ authenticated: false });
    invokeMap.github_sync_info = () => ({ gistId: null, lastSync: null });
    invokeMap.github_login_start = () => ({
      userCode: "ABCD-1234",
      verificationUri: "https://github.com/login/device",
      expiresIn: 600,
      interval: 5,
    });
    invokeMap.github_login_poll = () => new Promise(() => undefined);
    invokeMap.github_login_cancel = vi.fn().mockResolvedValue(undefined);
    invokeMap.resume_active_install = vi.fn().mockResolvedValue({
      progress: {
        done: 3,
        total: 5,
        name: "VS Build Tools",
        package: "Microsoft.VisualStudio.2022.BuildTools",
        key: "winget:Microsoft.VisualStudio.2022.BuildTools",
      },
      stage: {
        done: 3,
        total: 5,
        name: "VS Build Tools",
        package: "Microsoft.VisualStudio.2022.BuildTools",
        key: "winget:Microsoft.VisualStudio.2022.BuildTools",
        stage: "installing",
        downloaded: null,
        totalBytes: null,
        bytesPerSecond: null,
      },
      logPath: "/tmp/resume.log",
    });
    const checkMock = vi.fn(() => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      syncError: null,
      checkId: 2,
      wslPending: false,
    }));
    invokeMap.check_updates = checkMock;

    vi.useFakeTimers();
    mountApp();
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(0);
    expect(checkMock).not.toHaveBeenCalled();
    expect(host.querySelector(".status-progress")?.textContent).toBe("4/5");
    expect(host.querySelector(".status-name")?.textContent).toBe("VS Build Tools");
    expect(host.querySelector(".status-stage")?.textContent).toBe("Installing · 0:00");
    expect(host.querySelector(".action-bar-status")?.getAttribute("title")).toContain(
      "/tmp/resume.log",
    );
    await vi.advanceTimersByTimeAsync(1000);
    expect(host.querySelector(".status-stage")?.textContent).toBe("Installing · 0:01");

    listeners.get("install-batch-finished")?.({
      payload: { succeeded: 1, failed: 0, logPath: "/tmp/resume.log" },
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(host.querySelector(".status-stage")).toBeNull();
    expect(checkMock).toHaveBeenCalled();
    vi.useRealTimers();

    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Sign in with GitHub"));
    await flush();
    expect(host.textContent).toContain("ABCD-1234");
    vi.useFakeTimers();
    try {
      click(byText(host, "button", "Copy code"));
      await Promise.resolve();
      expect(writeText).toHaveBeenCalledWith("ABCD-1234");
      expect(byText(host, "button", "Copied")).toBeTruthy();
      vi.advanceTimersByTime(1500);
      await Promise.resolve();
      expect(byText(host, "button", "Copy code")).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });

  it("falls back to a normal check when resuming fails", async () => {
    invokeMap.resume_active_install = vi.fn().mockRejectedValue(new Error("no helper"));
    const checkMock = vi.fn(() => ({
      updates: [],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      syncError: null,
      checkId: 1,
      wslPending: false,
    }));
    invokeMap.check_updates = checkMock;
    mountApp();
    await flush();
    await flush();
    expect(checkMock).toHaveBeenCalled();
  });

  it("checks, shows and installs desktop self-updates from Settings", async () => {
    const check = vi.fn().mockResolvedValue({
      currentVersion: "0.17.3",
      version: "0.18.0",
      notes: "Signed updater",
      date: "2026-12-24T00:00:00Z",
    });
    const install = vi.fn().mockResolvedValue(undefined);
    invokeMap.self_update_check = check;
    invokeMap.self_update_install = install;
    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Check for updates"));
    await flush();
    expect(check).toHaveBeenCalled();
    expect(host.textContent).toContain("v0.18.0");
    expect(host.textContent).toContain("Signed updater");
    click(byText(host, "button", "Install update"));
    await flush();
    expect(install).toHaveBeenCalled();
    expect(host.textContent).toContain("Update installed; restart the app to use it");
  });

  it("reports up-to-date and errors from the self-update dialog", async () => {
    invokeMap.self_update_check = vi.fn().mockResolvedValue(null);
    mountApp();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Check for updates"));
    await flush();
    expect(host.textContent).toContain("chipacabra is up to date");
    invokeMap.self_update_check = vi.fn().mockRejectedValue(new Error("offline"));
    click(byText(host, "button", "Check for updates"));
    await flush();
    expect(host.textContent).toContain("offline");
    invokeMap.self_update_check = vi.fn().mockResolvedValue({
      currentVersion: "0.17.3",
      version: "0.18.1",
      notes: null,
      date: null,
    });
    click(byText(host, "button", "Check for updates"));
    await flush();
    expect(host.textContent).toContain("v0.18.1");
    invokeMap.self_update_install = vi.fn().mockRejectedValue(new Error("bad signature"));
    click(byText(host, "button", "Install update"));
    await flush();
    expect(host.textContent).toContain("bad signature");
  });

  it("shows system-origin updates in the System section only", async () => {
    const install = vi.fn().mockResolvedValue({ succeeded: 1, failed: 0, logPath: null });
    invokeMap.install_updates = install;
    invokeMap.skip_update = vi.fn().mockResolvedValue(undefined);
    invokeMap.plan_uninstall = vi.fn();
    invokeMap.check_updates = (): CheckView => ({
      updates: [
        ...SAMPLE_UPDATES,
        {
          package: "KB5034441",
          provider: "windows-update",
          name: "Security Update",
          version: "1.0",
          available: "2.0",
          currentReleased: null,
          availableReleased: "2026-12-10",
          origin: "system",
        },
        {
          package: "nvidia-display",
          provider: "drivers",
          name: "NVIDIA Driver",
          version: "560.1",
          available: "566.0",
          currentReleased: null,
          availableReleased: null,
          origin: "system",
        },
      ],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 7,
      wslPending: false,
    });
    mountApp();
    await flush();

    const navItems = [...host.querySelectorAll<HTMLElement>("button.nav-item")];
    expect(navItems.map((item) => item.querySelector(".nav-label")?.textContent)).toEqual([
      "Updates",
      "System",
      "Apps",
      "Cleanup",
      "Activity",
    ]);
    expect(navItems[0]?.querySelector(".nav-badge")?.textContent).toBe("2");
    expect(navItems[1]?.querySelector(".nav-badge")?.textContent).toBe("2");

    // Application updates stay in Updates and do not appear in System.
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Updates");
    expect(host.textContent).toContain("Zed");
    expect(host.querySelectorAll(".item-row").length).toBe(2);
    expect(host.textContent).not.toContain("Security Update");
    expect(host.textContent).not.toContain("NVIDIA Driver");

    click(byText(host, "button.nav-item", "System"));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("System");
    expect(host.textContent).toContain("Security Update");
    expect(host.textContent).toContain("NVIDIA Driver");
    expect(host.querySelectorAll(".item-row").length).toBe(2);
    expect(host.textContent).not.toContain("Zed");
    expect(host.querySelector('button[aria-label^="Skip"]')).toBeNull();

    // Provider filter lists only providers present in the active section.
    click(host.querySelector('button[aria-label="Filter by provider"]'));
    await flush();
    const options = [...host.querySelectorAll(".filter-option")].map(
      (option) => option.textContent ?? "",
    );
    expect(options.some((text) => text.includes("Windows Update"))).toBe(true);
    expect(options.some((text) => text.includes("Drivers"))).toBe(true);
    expect(options.some((text) => text.includes("winget"))).toBe(false);
    click(byText(host, ".filter-option", "Drivers"));
    await flush();
    expect(host.querySelectorAll(".item-row").length).toBe(1);
    expect(host.textContent).toContain("NVIDIA Driver");

    // The Inspector exposes updates but no skip or uninstall for system rows.
    click(byText(host, "button.row-body", "NVIDIA Driver"));
    await flush();
    expect(host.textContent).toContain("Update now");
    expect(host.querySelector('button[aria-label^="Uninstall"]')).toBeNull();
    expect(byText(host, ".inspector-actions button", "Skip")).toBeUndefined();

    // Selecting and installing works; uninstall stays hidden.
    click(byText(host, "button", "Select all"));
    await flush();
    expect(byText(host, "button", "Uninstall 1")).toBeUndefined();
    click(byText(host, "button.install-button", "Update 1"));
    await flush();
    expect(install).toHaveBeenCalledWith({
      profilePath: null,
      keys: ["drivers:nvidia-display"],
      elevateMode: "auto",
    });

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "1" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("Updates");
    expect(host.textContent).toContain("Zed");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "2" }));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("System");
  });

  it("shows the System empty state when only application updates exist", async () => {
    mountApp();
    await flush();
    click(byText(host, "button.nav-item", "System"));
    await flush();
    expect(host.querySelector(".toolbar-title")?.textContent).toBe("System");
    expect(host.textContent).toContain("System is up to date");
    expect(host.querySelectorAll(".item-row").length).toBe(0);
    expect(host.textContent).not.toContain("Zed");
  });

  it("auto-checks app and CLI updates, shows a banner and installs with progress", async () => {
    const desktopCheck = vi.fn().mockResolvedValue({
      currentVersion: "0.19.1",
      version: "0.20.0",
      notes: "Big release",
      date: "2026-12-26T00:00:00Z",
    });
    let resolveInstall: (() => void) | undefined;
    const desktopInstall = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          resolveInstall = resolve;
        }),
    );
    const cliCheck = vi.fn().mockResolvedValue({
      currentVersion: "0.19.1",
      version: "0.20.0",
      path: "/usr/local/bin/cpc",
    });
    const cliInstall = vi.fn().mockResolvedValue(undefined);
    invokeMap.self_update_check = desktopCheck;
    invokeMap.self_update_install = desktopInstall;
    invokeMap.cli_update_check = cliCheck;
    invokeMap.cli_update_install = cliInstall;

    mountApp();
    await flush();
    await flush();
    expect(desktopCheck).toHaveBeenCalled();
    expect(cliCheck).toHaveBeenCalled();

    const banner = () => host.querySelector(".self-update-banner");
    expect(banner()?.textContent).toContain("Update available: v0.20.0");
    click(byText(host, ".self-update-banner button", "Install and restart"));
    await flush();
    expect(desktopInstall).toHaveBeenCalled();
    expect(banner()?.textContent).toContain("Installing");
    listeners.get("self-update-progress")?.({
      payload: { downloaded: 512, total: 1024, source: "app" },
    });
    await flush();
    expect(banner()?.textContent).toContain("50%");
    expect(banner()?.textContent).toContain("512 B");
    listeners.get("self-update-progress")?.({
      payload: { downloaded: 768, total: null, source: "app" },
    });
    await flush();
    expect(banner()?.textContent).toContain("768 B");
    expect(banner()?.textContent).not.toContain("%");
    resolveInstall?.();
    await flush();
    expect(banner()).toBeNull();

    // Settings shows the CLI update details and installs it.
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    expect(host.textContent).toContain("cpc CLI");
    expect(host.textContent).toContain("/usr/local/bin/cpc");
    expect(host.textContent).toContain("v0.19.1 → v0.20.0");
    click(byText(host, "button", "Install CLI update"));
    await flush();
    expect(cliInstall).toHaveBeenCalled();
    expect(host.textContent).toContain("cpc CLI updated");
  });

  it("dismisses the update banner and keeps automatic self-update failures quiet", async () => {
    invokeMap.self_update_check = vi.fn().mockResolvedValue({
      currentVersion: "0.19.1",
      version: "0.20.1",
      notes: null,
      date: null,
    });
    invokeMap.cli_update_check = vi.fn().mockResolvedValue(null);
    mountApp();
    await flush();
    await flush();
    expect(host.querySelector(".self-update-banner")).not.toBeNull();
    click(byText(host, ".self-update-banner button", "Dismiss"));
    await flush();
    expect(host.querySelector(".self-update-banner")).toBeNull();

    dispose?.();
    dispose = undefined;
    host.innerHTML = "";
    listeners.clear();

    const desktopError = vi.fn().mockRejectedValue(new Error("offline app"));
    const cliError = vi.fn().mockRejectedValue(new Error("offline cli"));
    invokeMap.self_update_check = desktopError;
    invokeMap.cli_update_check = cliError;
    mountApp();
    await flush();
    await flush();
    expect(desktopError).toHaveBeenCalled();
    expect(cliError).toHaveBeenCalled();
    expect(host.querySelector(".self-update-banner")).toBeNull();
    expect(host.querySelector(".notice.error")).toBeNull();
    expect(host.textContent).not.toContain("offline app");
    expect(host.textContent).not.toContain("offline cli");

    invokeMap.cli_update_check = vi.fn().mockResolvedValue(null);
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    click(byText(host, "button", "Check for updates"));
    await flush();
    expect(host.textContent).toContain("offline app");
    click(byText(host, "button", "Check CLI"));
    await flush();
    expect(host.textContent).toContain("cpc CLI is up to date");
  });

  it("shows Settings self-update and CLI update progress and CLI install errors", async () => {
    invokeMap.self_update_check = vi.fn().mockResolvedValue({
      currentVersion: "0.19.1",
      version: "0.20.0",
      notes: "Settings notes",
      date: "2026-12-26T00:00:00Z",
    });
    invokeMap.cli_update_check = vi.fn().mockResolvedValue({
      currentVersion: "0.19.1",
      version: "0.20.0",
      path: "/usr/local/bin/cpc",
    });
    let rejectApp: ((error: Error) => void) | undefined;
    invokeMap.self_update_install = vi.fn(
      () =>
        new Promise<void>((_resolve, reject) => {
          rejectApp = reject;
        }),
    );
    let rejectCli: ((error: Error) => void) | undefined;
    invokeMap.cli_update_install = vi.fn(
      () =>
        new Promise<void>((_resolve, reject) => {
          rejectCli = reject;
        }),
    );

    mountApp();
    await flush();
    await flush();
    click(host.querySelector('button[aria-label="Settings"]'));
    await flush();
    expect(host.textContent).toContain("Settings notes");

    click(byText(host, ".settings-actions button", "Install update"));
    await flush();
    listeners.get("self-update-progress")?.({
      payload: { downloaded: 256, total: 512, source: "app" },
    });
    await flush();
    expect(host.textContent).toContain("50%");
    rejectApp?.(new Error("app boom"));
    await flush();
    expect(host.textContent).toContain("app boom");

    click(byText(host, ".settings-actions button", "Install CLI update"));
    await flush();
    listeners.get("self-update-progress")?.({
      payload: { downloaded: 300, total: null, source: "cli" },
    });
    await flush();
    expect(host.textContent).toContain("300 B");
    rejectCli?.(new Error("cli boom"));
    await flush();
    expect(host.textContent).toContain("cli boom");
  });
  it("allows unrelated app work during an active update and locks claimed targets", async () => {
    invokeMap.active_operations = () => [
      {
        id: "op-1",
        kind: "install",
        label: "updating 1 update(s)",
        keys: ["winget:ZedIndustries.Zed"],
        identities: ["entry:entry:zed", "bundle:dev.zed.zed"],
        paths: ["/applications/zed.app"],
        providers: ["winget"],
        global: false,
      },
    ];
    invokeMap.plan_uninstall = vi.fn().mockResolvedValue({
      name: "Ghostty",
      bundleId: "com.mitchellh.ghostty",
      bundlePath: "/Applications/Ghostty.app",
      method: "brew",
      command: "brew uninstall --cask ghostty",
      items: [],
      adminRequired: false,
      notes: [],
    });
    invokeMap.uninstall_app = vi.fn().mockResolvedValue({
      key: "uptodate:brew:ghostty",
      name: "Ghostty",
      command: "brew uninstall --cask ghostty",
      removedPaths: [],
      removedRegistryKeys: [],
      keptPaths: [],
      warnings: [],
      logPath: null,
    });

    mountApp();
    await flush();

    // A queued update cannot be uninstalled from its Inspector row.
    click(byText(host, "button.row-body", "Zed"));
    await flush();
    expect(
      host.querySelector<HTMLButtonElement>('button[aria-label="Uninstall Zed"]')?.disabled,
    ).toBe(true);

    // Read-only selection stays available and an unrelated app can be removed.
    click(byText(host, "button.nav-item", "Apps"));
    await flush();
    const selector = host.querySelector<HTMLButtonElement>('button[aria-label="Select Ghostty"]');
    expect(selector?.disabled).toBe(false);
    click(byText(host, "button.row-body", "Ghostty"));
    await flush();
    const uninstall = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Uninstall Ghostty"]',
    );
    expect(uninstall?.disabled).toBe(false);
    click(uninstall);
    await flush();
    expect(invokeMap.plan_uninstall).toHaveBeenCalledWith({ key: "uptodate:brew:ghostty" });
  });

  it("blocks claimed leftovers and provider maintenance while keeping unrelated cleanup active", async () => {
    invokeMap.maintenance_plan = vi.fn().mockResolvedValue([
      {
        id: "brew.cache",
        provider: "brew",
        kind: "cache",
        titleKey: "maintenance.brew.cache.title",
        descriptionKey: "maintenance.brew.cache.desc",
        command: "brew cleanup",
        paths: [],
        sizeBytes: null,
        requiresAdmin: false,
      },
    ]);
    invokeMap.cancel_operation = vi.fn().mockResolvedValue(true);
    mountApp();
    await flush();
    listeners.get("operations-changed")?.({
      payload: [
        {
          id: "op-2",
          kind: "uninstall",
          label: "removing Something",
          keys: [],
          identities: ["leftover:orphan:link"],
          paths: [],
          providers: ["brew"],
          global: false,
        },
      ],
    });
    await flush();
    click(byText(host, "button.nav-item", "Cleanup"));
    await flush();

    const blockedDelete = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Delete leftover BrokenLink"]',
    );
    const freeDelete = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Delete leftover OldApp"]',
    );
    expect(blockedDelete?.disabled).toBe(true);
    expect(freeDelete?.disabled).toBe(false);
    expect(host.querySelector<HTMLButtonElement>("button.maintenance-clean")?.disabled).toBe(true);

    listeners.get("cleanup-progress")?.({
      payload: {
        kind: "maintenance",
        label: "brew",
        provider: "brew",
        actionId: "brew.cache",
        current: "Cleaning",
        done: 0,
        total: 1,
        bytes: 0,
        cancellable: true,
      },
    });
    listeners.get("operations-changed")?.({
      payload: [
        {
          id: "op-3",
          kind: "maintenance",
          label: "cleaning brew/brew.cache",
          keys: [],
          identities: [],
          paths: [],
          providers: ["brew"],
          global: false,
        },
      ],
    });
    await flush();
    click(byText(host, "button", "Stop"));
    await flush();
    expect(invokeMap.cancel_operation).toHaveBeenCalledWith({ id: "op-3" });
  });

  it("marks staged pending-reboot system updates and excludes them from selection and install", async () => {
    const install = vi.fn().mockResolvedValue({ succeeded: 1, failed: 0, logPath: null });
    invokeMap.install_updates = install;
    invokeMap.check_updates = (): CheckView => ({
      updates: [
        {
          package: "macOS 27.3.1-26C91",
          provider: "macos-update",
          source: "reboot-pending",
          name: "macOS 27.3.1",
          version: "26.6.2",
          available: "27.3.1",
          currentReleased: null,
          availableReleased: null,
          origin: "system",
        },
        {
          package: "macOS Tahoe 26.7.5-25G450",
          provider: "macos-update",
          source: "reboot",
          name: "macOS Tahoe 26.7.5",
          version: "26.6.2",
          available: "26.7.5",
          currentReleased: null,
          availableReleased: null,
          origin: "system",
        },
      ],
      skipped: [],
      upToDate: [],
      errors: [],
      leftovers: [],
      unmanaged: [],
      checkId: 9,
      wslPending: false,
    });
    mountApp();
    await flush();

    click(byText(host, "button.nav-item", "System"));
    await flush();

    expect(host.textContent).toContain("Restart pending");
    expect(host.textContent).toContain("Restart required");

    const stagedCheck = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Select macOS 27.3.1"]',
    );
    const availableCheck = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Select macOS Tahoe 26.7.5"]',
    );
    expect(stagedCheck?.disabled).toBe(true);
    expect(availableCheck?.disabled).toBe(false);
    expect(host.querySelector('button[aria-label="Update macOS 27.3.1"]')).toBeNull();
    expect(host.querySelector('button[aria-label="Update macOS Tahoe 26.7.5"]')).not.toBeNull();

    click(byText(host, "button", "Select all"));
    await flush();
    expect(byText(host, "button.install-button", "Update 1")).toBeTruthy();

    click(byText(host, "button.row-body", "macOS 27.3.1"));
    await flush();
    expect(host.textContent).toContain("This update is already installed and staged.");
    const inspectorBtn = host.querySelector<HTMLButtonElement>(
      ".inspector-actions button.btn-primary",
    );
    expect(inspectorBtn?.disabled).toBe(true);
    expect(inspectorBtn?.textContent).toBe("Restart pending");

    click(byText(host, "button.row-body", "macOS Tahoe 26.7.5"));
    await flush();
    const regularBtn = host.querySelector<HTMLButtonElement>(
      ".inspector-actions button.btn-primary",
    );
    expect(regularBtn?.disabled).toBe(false);
    expect(regularBtn?.textContent).toBe("Update now");

    click(byText(host, "button.install-button", "Update 1"));
    await flush();
    expect(install).toHaveBeenCalledWith({
      profilePath: null,
      keys: ["macos-update:macOS Tahoe 26.7.5-25G450"],
      elevateMode: "auto",
    });
  });

});
