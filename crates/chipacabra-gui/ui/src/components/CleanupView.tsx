import { For, Show, createMemo, createSignal } from "solid-js";
import Check from "lucide-solid/icons/check";
import ChevronRight from "lucide-solid/icons/chevron-right";
import FolderOpen from "lucide-solid/icons/folder-open";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import Trash from "lucide-solid/icons/trash";
import X from "lucide-solid/icons/x";
import { t } from "../i18n";
import type { InspectorTarget, LeftoverKind, LeftoverView } from "../types";
import {
  compactPath,
  formatBytes,
  leftoverGroupTitle,
  leftoverRiskLabel,
  resolveText,
} from "../utils";

type LeftoverGroup = {
  kind: LeftoverKind;
  title: string;
  items: LeftoverView[];
  totalBytes: number;
};

export function CleanupView(props: {
  leftovers: LeftoverView[];
  totalBytes: number;
  inspectorTarget: InspectorTarget | null;
  confirmId: string | null;
  busy: boolean;
  onFocus: (item: LeftoverView) => void;
  onRequestDelete: (id: string | null) => void;
  onConfirmDelete: (item: LeftoverView) => void;
}) {
  const [collapsedKinds, setCollapsedKinds] = createSignal<Set<string>>(new Set());

  function toggleKind(kind: string) {
    setCollapsedKinds((previous) => {
      const next = new Set(previous);
      if (next.has(kind)) next.delete(kind);
      else next.add(kind);
      return next;
    });
  }

  const groups = createMemo<LeftoverGroup[]>(() => {
    const map = new Map<LeftoverKind, LeftoverView[]>();
    for (const item of props.leftovers) {
      const list = map.get(item.kind) ?? [];
      list.push(item);
      map.set(item.kind, list);
    }
    return [...map.entries()].map(([kind, items]) => ({
      kind,
      title: leftoverGroupTitle(kind),
      items,
      totalBytes: items.reduce((sum, entry) => sum + (entry.sizeBytes ?? 0), 0),
    }));
  });

  return (
    <>
      <Show
        when={props.leftovers.length > 0}
        fallback={
          <div class="empty-state">
            <span class="empty-badge">
              <Check class="icon-svg" aria-hidden="true" />
            </span>
            <span class="empty-title">{t("cleanup.emptyTitle")}</span>
            <span class="empty-desc">{t("cleanup.emptyDesc")}</span>
          </div>
        }
      >
        <div class="section-bar">
          <span class="section-label">
            {t("cleanup.leftovers", { count: props.leftovers.length })}
          </span>
          <Show when={props.totalBytes > 0}>
            <span class="chip accent">
              {t("cleanup.free", { size: formatBytes(props.totalBytes) })}
            </span>
          </Show>
        </div>

        <For each={groups()}>
          {(group) => {
            const open = () => !collapsedKinds().has(group.kind);
            return (
              <div class="group-card">
                <div class="group-head">
                  <button
                    class="group-toggle"
                    type="button"
                    aria-expanded={open() ? "true" : "false"}
                    onClick={() => toggleKind(group.kind)}
                  >
                    <span class={`group-caret${open() ? " open" : ""}`}>
                      <ChevronRight class="icon-svg" aria-hidden="true" />
                    </span>
                    <span class="group-title">{group.title}</span>
                    <Show when={group.totalBytes > 0}>
                      <span class="group-meta">{formatBytes(group.totalBytes)}</span>
                    </Show>
                    <span class="group-count">{group.items.length}</span>
                  </button>
                </div>

                <Show when={open()}>
                  <div class="group-body">
                    <For each={group.items}>
                      {(item) => {
                        const focused = () =>
                          props.inspectorTarget?.kind === "leftover" &&
                          props.inspectorTarget.id === item.id;
                        const isRisky = Boolean(item.risk && item.risk !== "safe");
                        const detailText = () => resolveText(item.detailMessage, item.detail);
                        const subtitle = () =>
                          item.path ? compactPath(item.path) : detailText();
                        return (
                          <div class={`item-row${focused() ? " focused" : ""}`}>
                            <button
                              class="row-body"
                              type="button"
                              aria-pressed={focused() ? "true" : "false"}
                              onClick={() => props.onFocus(item)}
                            >
                              <span class={`leftover-kind-icon${isRisky ? " warn" : ""}`}>
                                <Show
                                  when={isRisky}
                                  fallback={<FolderOpen class="icon-svg" aria-hidden="true" />}
                                >
                                  <TriangleAlert class="icon-svg" aria-hidden="true" />
                                </Show>
                              </span>
                              <span class="row-info">
                                <span class="row-title-line">
                                  <span class="row-name" title={item.name}>
                                    {item.name}
                                  </span>
                                </span>
                                <span class="row-sub-line">
                                  <Show when={isRisky}>
                                    <span class="chip warn">
                                      {leftoverRiskLabel(item.risk ?? "")}
                                    </span>
                                  </Show>
                                  <span class="row-sub-text mono" title={subtitle()}>
                                    {subtitle()}
                                  </span>
                                </span>
                              </span>
                              <Show when={item.sizeBytes}>
                                {(size) => (
                                  <span class="row-size-tag">{formatBytes(size())}</span>
                                )}
                              </Show>
                            </button>

                            <Show
                              when={props.confirmId === item.id}
                              fallback={
                                <button
                                  class="icon-btn"
                                  type="button"
                                  aria-label={t("cleanup.deleteAria", { name: item.name })}
                                  title={t("cleanup.deleteTitle", { name: item.name })}
                                  disabled={props.busy}
                                  onClick={() => props.onRequestDelete(item.id)}
                                >
                                  <Trash class="icon-svg" aria-hidden="true" />
                                </button>
                              }
                            >
                              <div class="row-hover-actions">
                                <button
                                  class="btn btn-danger btn-sm"
                                  type="button"
                                  disabled={props.busy}
                                  onClick={() => props.onConfirmDelete(item)}
                                >
                                  {t("common.delete")}
                                </button>
                                <button
                                  class="icon-btn"
                                  type="button"
                                  aria-label={t("cleanup.cancelDeleteAria")}
                                  disabled={props.busy}
                                  onClick={() => props.onRequestDelete(null)}
                                >
                                  <X class="icon-svg" aria-hidden="true" />
                                </button>
                              </div>
                            </Show>
                          </div>
                        );
                      }}
                    </For>
                  </div>
                </Show>
              </div>
            );
          }}
        </For>
      </Show>
    </>
  );
}
