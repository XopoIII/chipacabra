# Сборка и разработка

[English](../development.md) · Русский · [简体中文](../zh/development.md)

## Требования

- Rust 1.98 или новее (edition 2024). Крейт GUI объявляет свою rust-version.
- Node.js 22.12 или новее для GUI и сайта документации; в CI для GUI используется
  Node 24, для сайта — текущий LTS.
- Платформенные инструменты: WebView2 на Windows, Xcode command line tools на macOS, а
  в Linux для GUI — `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`, `patchelf` и `libxdo-dev`.

## Pre-commit и заметки к релизам

Один раз установите git-хук командой `lefthook install`. Pre-commit запускает те же
проверки, что и CI: форматирование (core и GUI), статические проверки, `taplo`,
`actionlint`, `shellcheck`, сборку сайта документации, `cargo deny` (core и GUI),
`cargo machete`, сборку/clippy/nextest core, а также сборку GUI, покрытие фронтенда,
clippy, тесты и сборку GUI. Нужные локальные инструменты: `lefthook`, `taplo`,
`actionlint`, `shellcheck`, `cargo-deny`, `cargo-machete`, `cargo-nextest`, Node.js/npm
и платформенные предпосылки Tauri.

Заметки к релизам и история изменений ведутся на английском, русском и китайском, как
README: `RELEASE_NOTES.md` / `RELEASE_NOTES.ru.md` / `RELEASE_NOTES.zh.md` и
`CHANGELOG.md` / `CHANGELOG.ru.md` / `CHANGELOG.zh.md`. Для каждого релиза обновляйте
все три версии.

## Релизы

Релизы выпускаются из `main`:

1. Поднимите версию в `Cargo.toml`, `crates/chipacabra-gui/Cargo.toml`,
   `crates/chipacabra-gui/tauri.conf.json`, `crates/chipacabra-gui/ui/package.json`,
   `crates/chipacabra-gui/ui/package-lock.json`,
   `crates/chipacabra-gui/ui/src/components/Sidebar.tsx` и трёх бейджах README, затем
   обновите `CHANGELOG*.md` и `RELEASE_NOTES*.md` на всех трёх языках.
2. Сделайте коммит, создайте аннотированный тег `vX.Y.Z` на релизном коммите и
   отправьте тег.
3. `.github/workflows/release.yml` проверяет, что тег совпадает со всеми версиями
   проекта, собирает `cpc` для Windows x64, macOS arm64/x86_64 и Linux x64, а также настольное
   приложение Tauri (архивы `.app` на macOS, пользовательский установщик NSIS на
   Windows, архив и `.deb` в Linux), проверяет бинарники и метаданные бандла и
   публикует архивы, `SHA256SUMS`,
   `scripts/install.sh`, `scripts/install.ps1` и GitHub attestations происхождения
   сборки в GitHub Release. Теги с суффиксом пререлиза публикуются как prerelease.
   Повторный запуск workflow перезагружает ассеты поверх существующего релиза.

## Основной workspace

```sh
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

CI запускает `cargo build --locked`, `cargo clippy --all-targets --locked -- -D warnings`
и `cargo nextest run --locked` на Linux x86_64, macOS aarch64 и Windows x86_64.

Другие проверки из `.github/workflows/ci.yml`:

- `sh scripts/check-file-size.sh` — каждый отслеживаемый `.rs`-файл не длиннее 500
  строк.
- `taplo fmt --check` — форматирование TOML.
- `actionlint` — синтаксис workflow.
- `sh scripts/check-actions.sh` — каждое action в workflow закреплено полным
  SHA коммита, а workflow не скачивают скрипты с изменяемых веток.
- `cargo deny check` — политика зависимостей (core и GUI).
- `cargo machete` — неиспользуемые зависимости.

Проверки документации:

```sh
sh scripts/check-english.sh      # английский везде, кроме переводов
sh scripts/check-docs.sh         # у английских страниц есть ru и zh зеркала
sh scripts/check-links.sh        # относительные ссылки ведут на существующие файлы
```

## GUI

GUI — отдельный workspace в `crates/chipacabra-gui`, чтобы зависимости Tauri/WebView не
попадали в основной workspace.

```sh
npm ci --prefix crates/chipacabra-gui/ui
npm run build --prefix crates/chipacabra-gui/ui
npm run test:coverage --prefix crates/chipacabra-gui/ui
cargo clippy --manifest-path crates/chipacabra-gui/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path crates/chipacabra-gui/Cargo.toml --locked
cargo build --manifest-path crates/chipacabra-gui/Cargo.toml --locked
```

Тесты фронтенда используют Vitest + jsdom. Пороги покрытия: 99% statements, 98%
branches/functions и 100% lines. `styles.test.ts` — визуальный контракт: системные
токены светлой/тёмной темы, непрозрачное окно без backdrop-filter, целые пиксельные
размеры читаемого шрифта, каждый класс из `App.tsx` имеет стиль, каждая CSS-переменная
определена. Rust-тесты GUI живут в `crates/chipacabra-gui/src/tests.rs`.

О запуске приложения и контракте UI см. [Настольный GUI и удаление](gui.md).

## Сайт документации

Источник правды — Markdown: `README*.md` и `docs/`. `site/` — сайт на Astro Starlight
для трёх локалей (`en`, `ru`, `zh`). `scripts/build-docs-site.mjs` перед каждым
`dev`/`build` генерирует дерево контента Starlight и сайдбар из Markdown и падает,
если внутреннюю ссылку нельзя сопоставить странице или файлу репозитория.

```sh
cd site
npm ci
npm run build
```

Сгенерированное дерево (`site/src/content/docs`, `site/src/sidebar.generated.mjs`),
`node_modules`, `dist` и `.astro` игнорируются git. Английские страницы канонические;
переводы лежат в `docs/ru/` и `docs/zh/` и должны сохранять те же имена файлов. Push в
`main`, меняющий документацию или сайт, собирает и деплоит сайт на GitHub Pages через
`.github/workflows/docs.yml`.

## GitHub OAuth App

Device Flow использует публичный client id OAuth-приложения, а не секрет. Встроенный id
находится в `crates/chipacabra-core/src/github_auth.rs` (`BUILTIN_CLIENT_ID`);
`CHIPACABRA_GITHUB_CLIENT_ID` переопределяет его для разработки или форка. Чтобы
зарегистрировать своё приложение: GitHub Settings → Developer settings → OAuth Apps →
**New OAuth App**, включите **Device Flow** и запросите scope `gist read:user`. Тот же
токен используется для поиска репозиториев, релизов, статуса аккаунта и синхронизации
приватного Gist.

- Для подписи self-update используется пара ключей Tauri/Minisign: `TAURI_SIGNING_PRIVATE_KEY`
  хранится в секретах GitHub Actions (без пароля в этом репозитории); публичный ключ
  встроен в `tauri.conf.json` и `crates/chipacabra-core/src/self_update/manifest.rs`.
  Манифест CLI подписывается `tauri signer sign --app-version`. Ротация ключа требует
  выпуска с новым публичным ключом и приёма старого ключа на переходный период; потеря
  приватного ключа делает невозможным обновление уже установленных копий.

## Структура

```
crates/chipacabra-core    # без UI и рантайма: сканирование, модель, матчинг,
                          # нормализация версий, провайдеры, профиль, удаление, проверка
crates/chipacabra-app     # общие сценарии: проверка/установка, очистка, удаление,
                          # диагностика, настройки, события, отмена и DTO
crates/chipacabra-cli     # тонкий фронтенд над app: CLI `cpc` и TUI на ratatui
crates/chipacabra-gui     # хост Tauri v2 + фронтенд SolidJS 2 в `ui/`
configs/apps.example.toml # пример профиля; настоящий apps.toml остаётся приватным
docs/                     # документация на английском, русском и китайском
site/                     # сайт документации Astro Starlight
scripts/                  # проверки и помощники репозитория
```

## Слой приложения

`chipacabra-app` содержит оркестрацию всех сценариев. Он не зависит от clap, ratatui
или Tauri, ничего не печатает и не спрашивает подтверждения, а разрушительные операции
строит в две фазы (`plan_*`, затем `execute_*`). Прогресс и результаты по элементам
передаются через колбэки `AppEvent`; отмена использует `OperationContext` со scoped
`CancelToken` (старый процессный флаг остаётся запасным вариантом). CLI, TUI и GUI
только разбирают ввод, подтверждают действия, отображают события и реализуют
платформенные возможности вроде трея, Touch ID или elevated helper.

## Жёсткие правила

- `unsafe_code` запрещён во всём workspace. Единственные исключения —
  `crates/chipacabra-core/src/scan/windows/version_winapi.rs` и
  `crates/chipacabra-core/src/verify/wintrust.rs`, каждое с
  `#[expect(unsafe_code, reason = ...)]` и комментарием `// SAFETY:` у каждого блока.
- `unwrap`, `expect`, `panic`, `todo!` и `unimplemented!` запрещены в продакшн-коде;
  тестам можно.
- `.rs`-файл длиннее 500 строк нужно разбивать на модули.
- `HashMap` запрещён: используйте `BTreeMap` (детерминированный вывод) или явный
  хэшер.
- Детерминированный вывод важен: списки обновлений не должны зависеть от порядка
  перечисления.
- Файлы профиля (`apps.toml`) и прочее машинно-локальное состояние не коммитятся.
- Артефакты проекта пишутся на английском; на других языках — только зеркала переводов
  (`README.<lang>.md`, `docs/<lang>/`, `site/i18n/<lang>.mjs`, `site/content/<lang>/`)
  и каталоги локализации настольного GUI в `crates/chipacabra-gui/ui/src/i18n/`.
- `PLAN.md`, `AGENTS.md` и прочие рабочие заметки не коммитятся.
