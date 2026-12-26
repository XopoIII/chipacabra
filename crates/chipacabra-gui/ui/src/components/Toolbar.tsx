import { For, Show } from "solid-js";
import Funnel from "lucide-solid/icons/funnel";
import Layers from "lucide-solid/icons/layers";
import RefreshCw from "lucide-solid/icons/refresh-cw";
import Search from "lucide-solid/icons/search";
import X from "lucide-solid/icons/x";
import { t } from "../i18n";
import type { GroupMode, NavTab } from "../types";
import { NO_SOURCE_FILTER, providerDisplayName } from "../utils";

function providerOptionLabel(provider: string): string {
  if (provider === "wsl") return "WSL2";
  if (provider === NO_SOURCE_FILTER) return t("apps.noSourceTab");
  return providerDisplayName(provider);
}

export function Toolbar(props: {
  activeTab: NavTab;
  title: string;
  meta: string;
  query: string;
  onQueryChange: (value: string) => void;
  searchRef: (el: HTMLInputElement) => void;
  providers: Array<[string, number]>;
  providerFilter: string | null;
  filterOpen: boolean;
  onToggleFilter: () => void;
  onSelectProvider: (provider: string | null) => void;
  groupMode: GroupMode;
  onToggleGroupMode: () => void;
  busy: boolean;
  onRefresh: () => void;
}) {
  const showProviderFilter = () =>
    (props.activeTab === "updates" ||
      props.activeTab === "system" ||
      props.activeTab === "apps") &&
    props.providers.length > 1;

  return (
    <header class="toolbar" data-tauri-drag-region>
      <div class="toolbar-heading">
        <div class="toolbar-title-row">
          <span class="toolbar-title">{props.title}</span>
        </div>
        <span class="toolbar-meta">{props.meta}</span>
      </div>

      <div class="toolbar-controls">
        <div class="search-box">
          <span class="search-box-icon">
            <Search class="icon-svg" aria-hidden="true" />
          </span>
          <input
            ref={props.searchRef}
            class="search-input"
            type="text"
            aria-label={t("toolbar.searchAria")}
            placeholder={
              props.activeTab === "updates" ||
              props.activeTab === "system" ||
              props.activeTab === "apps"
                ? t("toolbar.searchNameOrPackage")
                : t("toolbar.searchPlaceholder", { title: props.title })
            }
            spellcheck={false}
            autocomplete="off"
            value={props.query}
            onInput={(event) => props.onQueryChange(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && props.query) {
                event.preventDefault();
                props.onQueryChange("");
              }
            }}
          />
          <Show
            when={props.query}
            fallback={<span class="search-kbd" aria-hidden="true">/</span>}
          >
            <button
              class="search-clear"
              type="button"
              aria-label={t("toolbar.clearSearch")}
              onClick={() => props.onQueryChange("")}
            >
              <X class="icon-svg" aria-hidden="true" />
            </button>
          </Show>
        </div>

        <Show when={showProviderFilter()}>
          <div class="filter-wrap">
            <button
              class={`icon-btn${props.providerFilter ? " active" : ""}`}
              type="button"
              aria-label={t("toolbar.filterProviderAria")}
              title={
                props.providerFilter
                  ? t("toolbar.providerTitle", {
                      provider: providerOptionLabel(props.providerFilter),
                    })
                  : t("toolbar.filterByProvider")
              }
              aria-expanded={props.filterOpen ? "true" : "false"}
              disabled={props.busy}
              onClick={props.onToggleFilter}
            >
              <Funnel class="icon-svg" aria-hidden="true" />
            </button>
            <Show when={props.filterOpen}>
              <div class="filter-popover" role="menu">
                <button
                  class={`filter-option${props.providerFilter === null ? " active" : ""}`}
                  type="button"
                  onClick={() => props.onSelectProvider(null)}
                >
                  <span>{t("toolbar.allProviders")}</span>
                </button>
                <For each={props.providers}>
                  {([provider, count]) => (
                    <button
                      class={`filter-option${props.providerFilter === provider ? " active" : ""}`}
                      type="button"
                      onClick={() => props.onSelectProvider(provider)}
                    >
                      <span>{providerOptionLabel(provider)}</span>
                      <span class="filter-count">{count}</span>
                    </button>
                  )}
                </For>
              </div>
            </Show>
          </div>
        </Show>

        <Show when={props.activeTab === "updates"}>
          <button
            class={`icon-btn${props.groupMode === "provider" ? " active" : ""}`}
            type="button"
            aria-label={
              props.groupMode === "provider" ? t("toolbar.flatList") : t("toolbar.groupByProvider")
            }
            title={
              props.groupMode === "provider"
                ? t("toolbar.switchToFlat")
                : t("toolbar.groupByProviderTitle")
            }
            aria-pressed={props.groupMode === "provider" ? "true" : "false"}
            onClick={props.onToggleGroupMode}
          >
            <Layers class="icon-svg" aria-hidden="true" />
          </button>
        </Show>

        <button
          class="icon-btn"
          type="button"
          aria-label={t("toolbar.refreshAria")}
          title={t("toolbar.refreshTitle")}
          disabled={props.busy}
          onClick={props.onRefresh}
        >
          <RefreshCw class="icon-svg" aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}
