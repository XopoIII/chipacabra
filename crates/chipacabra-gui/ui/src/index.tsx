import { render } from "@solidjs/web";
import { invoke } from "@tauri-apps/api/core";

import App from "./App";
import { initI18n } from "./i18n";
import "./styles.css";

async function bootstrap() {
  try {
    initI18n(await invoke<string | null>("system_locale"));
  } catch {
    initI18n(null);
  }
  render(() => <App />, document.getElementById("root")!);
}

void bootstrap();
