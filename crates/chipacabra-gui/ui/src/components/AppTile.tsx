import { Show } from "solid-js";
import { initials, tileColor } from "../utils";

export function AppTile(props: {
  name: string;
  icon?: string | null;
  size?: "sm" | "md" | "lg";
}) {
  const sizeClass = () => (props.size === "sm" ? " sm" : props.size === "lg" ? " lg" : "");
  return (
    <span
      class={`app-tile${sizeClass()}${props.icon ? " has-icon" : ""}`}
      style={{ "--tile-color": tileColor(props.name) }}
    >
      <Show when={props.icon} fallback={initials(props.name)}>
        {(icon) => <img class="app-tile-img" src={icon()} alt="" draggable={false} />}
      </Show>
    </span>
  );
}
