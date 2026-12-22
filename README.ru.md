# chipacabra

[English](README.md) · Русский · [简体中文](README.zh.md)

[![Docs](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/ru/)
[![Version](https://img.shields.io/badge/version-0.16.2-61afef?style=flat-square)](CHANGELOG.ru.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-50a14f?style=flat-square)](LICENSE-MIT)

**Персональный апдейтер для Windows и macOS.** Сканирует реально установленное ПО,
проверяет привычные источники обновлений, верифицирует каждый установщик перед запуском
и ставит обновления из CLI (`cpc`), интерактивного TUI или настольного GUI.

> [!NOTE]
> Личный проект [@Xopoiii](https://github.com/Xopoiii), сделанный в первую очередь для
> своих машин. Без обещаний поддержки и пока без подписанных бинарников — готовые архивы
> настольного приложения и CLI публикуются в GitHub Releases, а исходники собираются как
> раньше; используйте осторожно.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/overview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/overview-light.png">
    <img src="docs/screenshots/overview-dark.png" width="820" alt="Настольный GUI chipacabra — обновления и инспектор">
  </picture>
  <br>
  <sub>Трёхпанельный GUI (One Dark / One Light) с нативными иконками, заметками о релизах и инспектором пакетов</sub>
</p>

<details>
<summary>Больше скриншотов — светлая тема, WSL2, очистка, приложения</summary>
<br>
<p align="center">
  <img src="docs/screenshots/overview-light.png" width="48%" alt="Светлая тема">
  <img src="docs/screenshots/wsl2.png" width="48%" alt="Обновления дистрибутивов WSL2">
  <br>
  <sub>Светлая тема · Дистрибутивы WSL2 (<code>apt</code>, <code>pacman</code>, глобальные экосистемы)</sub>
</p>
<p align="center">
  <img src="docs/screenshots/cleanup.png" width="48%" alt="Очистка остатков">
  <img src="docs/screenshots/apps.png" width="48%" alt="Приложения и поиск источников">
  <br>
  <sub>Очистка с карантином и откатом · Актуальные и неуправляемые приложения (<code>Find source</code>)</sub>
</p>
</details>

## Главное

- **Реальный инвентарь и провайдеры** — сканирует установленные программы на Windows и
  macOS и проверяет `winget`, `roblox`, Scoop, Chocolatey, Microsoft Store, драйверы
  Windows Update, Homebrew, MacPorts, Mac App Store, Sparkle, GitHub Releases,
  дистрибутивы WSL2 и глобальные языковые экосистемы (`npm`, `nvm`, `cargo`, `pip`,
  `pipx`, `gem`, `go`). См. [Сканирование, провайдеры и проверка](docs/ru/providers.md) и
  [Обновления WSL2](docs/ru/wsl.md).
- **Проверка каждого установщика** — SHA-256 и Authenticode на Windows; codesign,
  Gatekeeper и Sparkle EdDSA на macOS. Непроверяемые файлы отклоняются.
  См. [Безопасность и доверие](docs/ru/security.md).
- **Безопасное удаление и очистка** — превью остатков перед удалением, перенос в карантин
  с откатом (`cpc undo`), поиск осиротевших записей, битых ярлыков, автозапуска и
  остатков WSL (`cpc leftovers`).
- **Автоматизация и синхронизация** — ежедневное расписание (`cpc schedule`), диагностика
  (`cpc doctor`), история операций (`cpc history`) и синхронизация приватного `apps.toml`
  через файл или приватный GitHub Gist (`cpc sync`).

## Быстрый старт

Установите последнее настольное приложение chipacabra и CLI `cpc` одной командой.

macOS:

```sh
curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex
```

Скрипты установки перед установкой сверяют оба архива с `SHA256SUMS`. На macOS
`chipacabra.app` ставится в `/Applications` (или в `~/Applications`, если
`/Applications` недоступен для записи), а `cpc` — в `~/.local/bin`. На Windows
настольное приложение ставится для текущего пользователя с ярлыками в меню «Пуск» и на
рабочем столе, а `cpc.exe` — в `%LOCALAPPDATA%\Programs\chipacabra` (с добавлением в
пользовательский `PATH`). После установки скрипт спрашивает, что запустить: настольное
приложение, `cpc tui` или ничего. Чтобы закрепить версию или выбрать другие каталоги,
задайте `CHIPACABRA_VERSION=vX.Y.Z`, `CHIPACABRA_INSTALL_DIR`, `CHIPACABRA_APP_DIR`
(macOS) или `CHIPACABRA_LAUNCH=gui|tui|none`; `CHIPACABRA_NO_LAUNCH=1` отключает
вопрос. Чтобы сначала посмотреть скрипт, скачайте его в файл и запустите.

Готовые архивы также можно скачать вручную со страницы
[релизов GitHub](https://github.com/Xopoiii/chipacabra/releases):

| Архив | Платформа |
| --- | --- |
| `cpc-x86_64-pc-windows-msvc.zip` | Windows x64 CLI (`cpc.exe`) |
| `chipacabra-gui-x86_64-pc-windows-msvc-setup.exe` | Windows x64, настольное приложение |
| `cpc-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon CLI (`cpc`) |
| `chipacabra-gui-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon, настольное приложение (`chipacabra.app`) |
| `cpc-x86_64-apple-darwin.tar.gz` | macOS Intel CLI (`cpc`) |
| `chipacabra-gui-x86_64-apple-darwin.tar.gz` | macOS Intel, настольное приложение (`chipacabra.app`) |

Перед распаковкой сверьте хеш каждого архива с нужной строкой в `SHA256SUMS`. Архивы,
установщики, контрольные суммы и скрипты установки имеют GitHub attestations
происхождения сборки (`gh attestation verify <archive> --repo Xopoiii/chipacabra`). Они
пока не подписаны кодом и не нотаризованы, поэтому SmartScreen и Gatekeeper могут
предупреждать; приложение для macOS подписано только ad-hoc.

Для сборки из исходников нужен **Rust 1.98+** (и **Node.js 22.12+** для настольного GUI).

```sh
# Установка CLI (`cpc`) из исходников
cargo install --path crates/chipacabra-cli

cpc scan                  # список установленных приложений
cpc check                 # проверить все провайдеры
cpc tui                   # интерактивный апдейтер
cpc upgrade --all         # поставить доступные обновления
cpc learn "Krita"         # найти и добавить источник (GitHub / менеджер пакетов)
```

**Настольный GUI** (Tauri v2 + SolidJS 2):

```sh
cd crates/chipacabra-gui/ui && npm install && cd ..
./ui/node_modules/.bin/tauri dev     # Windows: ui\node_modules\.bin\tauri.cmd dev
```

Приватные правила машины хранятся в git-игнорируемом `apps.toml` (пример —
[`configs/apps.example.toml`](configs/apps.example.toml)).

## Документация

Полная документация на английском, русском и упрощённом китайском опубликована на
**[xopoiii.github.io/chipacabra/ru/](https://xopoiii.github.io/chipacabra/ru/)**:

| Раздел | Содержание |
| --- | --- |
| [CLI и TUI](docs/ru/cli.md) | Команды `cpc`, флаги, клавиши TUI, расписание, логи |
| [GUI и удаление](docs/ru/gui.md) | Обзор окна, Inspector, Settings/Gist-синхронизация, превью удаления, Leftovers |
| [Профиль (`apps.toml`)](docs/ru/profile.md) | Схема правил, пины, выбор ассетов, слияние `learn` |
| [Провайдеры и проверка](docs/ru/providers.md) | Сканеры, поддерживаемые провайдеры, проверка подписей и SHA-256 |
| [Обновления WSL2](docs/ru/wsl.md) | Поиск дистрибутивов, пакетные менеджеры, экосистемы в WSL, правила GitHub |
| [Безопасность и доверие](docs/ru/security.md) | Политика верификации, модель угроз, [`SECURITY.md`](SECURITY.md) |
| [Сборка и разработка](docs/ru/development.md) | Структура проекта, сборка, тесты, гейты линтеров |
| [FAQ](docs/ru/faq.md) | Платформы, релизы, crates.io, частые вопросы |

Также: [Оглавление документации](docs/ru/README.md) · [История изменений](CHANGELOG.ru.md) · [Заметки к релизу](RELEASE_NOTES.ru.md)

## Лицензия

Двойная лицензия: [MIT](LICENSE-MIT) или [Apache-2.0](LICENSE-APACHE).
