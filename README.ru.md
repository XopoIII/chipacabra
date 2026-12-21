# chipacabra

[English](README.md) · Русский · [简体中文](README.zh.md)

[![Docs](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/)

**Персональный апдейтер для Windows и macOS.** Сканирует то, что реально установлено,
проверяет привычные источники обновлений, верифицирует каждый установщик перед запуском
и ставит выбранные обновления из CLI, интерактивного TUI или настольного GUI.

> [!NOTE]
> Личный проект [@Xopoiii](https://github.com/Xopoiii), сделанный в первую очередь для
> своих машин. Обещаний поддержки, обязательств по роадмапу и подписанных публичных
> релизов пока нет. Используйте осторожно.

## Скриншоты

<p align="center">
  <img src="docs/screenshots/overview.png" width="285" alt="Список обновлений">
  <img src="docs/screenshots/search.png" width="285" alt="Поиск рядом с фильтром">
  <br>
  <sub>Список обновлений · Поиск рядом с фильтром</sub>
</p>
<p align="center">
  <img src="docs/screenshots/wsl2.png" width="285" alt="Обновления пакетов WSL2">
  <img src="docs/screenshots/leftovers.png" width="285" alt="Очистка остатков">
  <br>
  <sub>Обновления WSL2 · Очистка остатков</sub>
</p>
<p align="center">
  <img src="docs/screenshots/loading.png" width="570" alt="Прогресс проверки">
  <br>
  <sub>Полноширинный прогресс проверки с этапами и процентом</sub>
</p>

## Что умеет

- **Сканирует то, что реально установлено.** На Windows: реестр Uninstall (HKLM/HKCU,
  64- и 32-битные представления), типовые каталоги установки и пакеты AppX/MSIX. На
  macOS: `.app`-бандлы на диске, через Spotlight и `system_profiler`, а также Homebrew
  casks и формулы и чеки установщиков (`pkgutil`).
- **Проверяет провайдеры, которые у вас уже есть.** На Windows: `winget`, Roblox Player и
  Studio (`roblox`), Scoop, Chocolatey, Microsoft Store (`winget --source msstore`),
  драйверы Windows Update,
  GitHub Releases и пакеты внутри дистрибутивов WSL2 (`apt`, `dnf`, `pacman`, `zypper`,
  глобальные npm-пакеты включая каждую версию Node из nvm, Node через nvm, Cargo,
  pip/pipx, RubyGems, инструменты Go и правила GitHub Releases). На macOS:
  Homebrew, MacPorts, Mac App Store (iTunes Search API), Sparkle-апдкасты, GitHub
  Releases и те же языковые экосистемы (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`,
  `go`).
- **Показывает один список обновлений.** Установленная и новая версии, даты выхода и
  заметки о релизе, когда провайдер их знает, нативные иконки в GUI, одно действие для
  выбранных обновлений, пропуск одной версии и повтор после закрытия блокирующего
  приложения. Приложения без источника попадают в отдельный список с действием
  «Найти источник» (`cpc learn`).
- **Работает по расписанию, когда попросите.** `cpc schedule enable --at 03:30 --mode
  notify` ежедневно проверяет и шлёт системное уведомление; `--mode auto` ставит только
  правила с `auto = true` после обычных проверок подписи/SHA. `cpc doctor` показывает
  инструменты, токен, кэш, последнюю проверку и планировщик; `cpc history` — историю
  операций.
- **Проверяет каждый установщик перед запуском.** SHA-256 и Authenticode на Windows;
  codesign, Gatekeeper и EdDSA-подписи Sparkle на macOS. Всё, что не удалось проверить,
  отклоняется с указанием причины.
- **Убирает остатки после удаления безопасно.** Удаляет приложение и его следы (ключ
  реестра, каталог установки внутри безопасного корня, временные файлы, ярлыки) в
  карантин с `manifest.json` и экспортом `.reg`; `cpc undo` восстанавливает последнюю
  очистку. Осиротевшие записи удаления, битые ярлыки, WSL-пакеты и автозапуск на
  отсутствующие программы получают причину, размер и уровень риска (`cpc leftovers`).

## Быстрый старт

Нужен Rust 1.98 или новее. Из чекаута:

```sh
cargo build --release
./target/release/cpc --help
```

Или установить команду `cpc` из исходников:

```sh
cargo install --path crates/chipacabra-cli
```

`cargo install chipacabra-cli` тоже работает через crates.io, но опубликованный крейт
может отставать от репозитория. Подробности — в [FAQ](docs/ru/faq.md).

```sh
cpc scan                                # список установленных приложений
cpc check                               # обновления от всех настроенных провайдеров
cpc tui                                 # выбрать и поставить обновления в интерактиве
cpc upgrade --id 7zip.7zip              # поставить одно обновление
cpc upgrade --all                       # поставить все предложенные обновления
cpc learn "Krita"                       # найти репозиторий приложения на GitHub
cpc learn "Krita" KDE/krita --asset=-setup.exe
```

Из чекаута так же работает `cargo run -- <команда>`. `--profile <путь>` указывает на
другой файл профиля вместо `apps.toml`.

## Профиль

Правила хранятся в приватном `apps.toml` (пример — [`configs/apps.example.toml`](configs/apps.example.toml));
он описывает ваши машины и игнорируется git. Провайдерам, которые находят пакеты сами
(`winget`, `roblox`, `wsl`, `brew`, `appstore`, `sparkle`), и языковым экосистемам (`npm`, `nvm`,
`cargo`, `pip`, `pipx`, `gem`, `go`) правила не нужны; правила `github` сопоставляют
приложение (или пакет экосистемы в WSL с полем `distro`) с репозиторием и при
необходимости задают pin, маску ассета, тихие аргументы установки или SHA-256:

```toml
[[apps]]
name = "ripgrep"
provider = "github"
id = "BurntSushi/ripgrep"
asset = "-x86_64-pc-windows-msvc.zip"
```

Полная схема и правила слияния в `learn` — в разделе [Профиль](docs/ru/profile.md).

## Настольный GUI

GUI на Tauri v2 + SolidJS следует светлой/тёмной теме системы и визуально опирается на
меню «Пуск» Windows 11. Обновления показаны строками с установленной и новой версией,
датами выхода и нативными иконками; обновления внутри WSL2-дистрибутивов вынесены в
отдельную свёрнутую секцию для каждого дистрибутива со своей кнопкой обновления.
Удаление сначала показывает превью всех остатков: на Windows — команду деинсталлятора
и план очистки, на macOS — кэши, настройки, контейнеры, launch agents/daemons, чеки
установщиков, временные файлы и разрешения приватности. Осиротевшие записи удаления и
битые ярлыки показаны в секции Leftovers для очистки. Приложение также живёт в системном
трее / меню-баре со счётчиком обновлений и пунктом **Quit chipacabra**; закрытие окна
скрывает его туда.

Нужен Node.js 22.12 или новее:

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # разработка (macOS / Linux / Git Bash)
./ui/node_modules/.bin/tauri build      # .app в target/release/bundle/macos
```

На Windows в cmd или PowerShell используйте `ui\node_modules\.bin\tauri.cmd dev`. На
macOS окно использует нативный overlay-titlebar. Профиль GUI читается из локального
`apps.toml`, если он есть, иначе из
`~/Library/Application Support/dev.chipacabra.gui/apps.toml` (удобно для бандла,
запущенного из Finder). Полный обзор — в [GUI и удаление](docs/ru/gui.md).

## Безопасность

chipacabra запускает установщики, поэтому по возможностям он сравним с загрузчиком.
Каждый скачанный установщик обязан пройти SHA-256 (когда контрольная сумма известна), а
затем проверку платформенной подписи; непроверяемые файлы удаляются и отклоняются.
Профиль из чужого репозитория — это исполняемый ввод, относитесь к нему как к коду.
См. [Безопасность и доверие](docs/ru/security.md) и [`SECURITY.md`](SECURITY.md).

## Статус

Ранний этап. Работают сканеры Windows и macOS, провайдеры `winget`, `roblox`, `wsl`, `brew`,
Mac App Store, Sparkle и GitHub Releases, провайдеры языковых экосистем (`npm`, `nvm`,
`cargo`, `pip`, `pipx`, `gem`, `go`), TUI и GUI на Tauri/Solid. Сборки пока не
подписаны и не нотаризованы, а в GitHub-релизах нет бинарников — собирайте из исходников.

## Документация

Полная документация на английском, русском и упрощённом китайском:
<https://xopoiii.github.io/chipacabra/>, а также в репозитории:

- [Оглавление документации](docs/ru/README.md)
- [CLI и TUI](docs/ru/cli.md)
- [Профиль (`apps.toml`)](docs/ru/profile.md)
- [Сканирование, провайдеры и проверка](docs/ru/providers.md)
- [GUI и удаление](docs/ru/gui.md)
- [Обновления WSL2](docs/ru/wsl.md)
- [Безопасность и доверие](docs/ru/security.md)
- [Сборка и разработка](docs/ru/development.md)
- [FAQ](docs/ru/faq.md)
- [История изменений](CHANGELOG.ru.md)
- [Заметки к релизу](RELEASE_NOTES.ru.md)

## Сборка

Нужен Rust 1.98 или новее:

```sh
cargo build
cargo test
```

GUI, его тесты и все гейты линтеров описаны в
[Сборке и разработке](docs/ru/development.md).

## Структура

```
crates/chipacabra-core    # сканирование, матчинг, провайдеры, профиль
crates/chipacabra-cli     # бинарник `cpc`
crates/chipacabra-gui     # хост Tauri v2 + фронтенд SolidJS 2 в `ui/`
configs/apps.example.toml # пример профиля; настоящий apps.toml остаётся приватным
docs/                     # документация (en, ru, zh)
site/                     # сайт документации (Astro Starlight)
```

## Лицензия

MIT OR Apache-2.0. См. `LICENSE-MIT` и `LICENSE-APACHE`.
