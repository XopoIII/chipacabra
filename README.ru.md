# chipacabra

[English](README.md) | [Русский](README.ru.md)

Персональный апдейтер для Windows и macOS.

> [!NOTE]
> Личный проект [@Xopoiii](https://github.com/Xopoiii), сделанный в первую очередь для
> своих машин. Обещаний поддержки, обязательств по роадмапу и подписанных публичных
> релизов пока нет. Используйте осторожно.

## Что умеет

- Сканирует то, что реально установлено: реестр Uninstall, типовые каталоги установки
  и пакеты AppX/MSIX на Windows; на macOS — `.app`-бандлы на диске, через Spotlight и
  `system_profiler`, а также Homebrew casks/формулы и чеки установщиков (`pkgutil`).
- Проверяет провайдеры, которые у вас уже есть: `winget` на Windows; на macOS — `brew`,
  Mac App Store (iTunes Search API), Sparkle-апдкасты и GitHub Releases; плюс GitHub
  Releases для всего остального.
- Показывает один список обновлений и ставит выбранные — из CLI или в интерактивном
  TUI. GUI показывает нативные иконки приложений и перед удалением показывает список
  всех остатков с галочками.
- Проверяет скачанные установщики (SHA-256 и Authenticode на Windows; codesign,
  Gatekeeper и EdDSA-подписи Sparkle на macOS) и отказывается запускать то, что не
  удалось проверить.

## Использование

```sh
cargo install chipacabra-cli            # ставит команду `cpc`
cpc scan                                # список установленных приложений
cpc check                               # обновления от всех настроенных провайдеров
cpc tui                                 # выбрать и поставить обновления в интерактиве
cpc upgrade --id 7zip.7zip              # поставить одно обновление
cpc learn "Krita"                       # найти репозиторий приложения на GitHub
cpc learn "Krita" KDE/krita --asset=-setup.exe
```

Из чекаута так же работает `cargo run -- <команда>`.

Правила хранятся в приватном `apps.toml` (пример — `configs/apps.example.toml`);
`--profile` указывает на другой файл.

### GUI

Окно следует светлой/тёмной теме системы и визуально опирается на меню «Пуск»
Windows 11. Обновления показаны горизонтальным списком с установленной и новой
версией (суффикс после `+` скрыт в строке и остался в подсказке) и датами выхода,
когда провайдер их знает; у каждой строки есть удаление приложения с зачисткой остатков (AppX/MSIX —
через `Remove-AppxPackage`, обычные приложения — их деинсталлятором, затем
оставшийся ключ реестра удаления, каталог установки, подходящие временные файлы и
ярлыки). На macOS удаление открывает превью с кэшами, настройками, контейнерами,
launch-agents/daemons, чеками установщиков, временными файлами и разрешениями
приватности; удаляется выбранное, а для системных папок один раз запрашивается
пароль администратора. Нужен Node.js 22.12 или новее:

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # разработка
./ui/node_modules/.bin/tauri build      # .app в target/release/bundle/macos
```

На macOS окно использует нативный overlay-titlebar. Профиль читается из
локального `apps.toml`, если он есть, иначе из
`~/Library/Application Support/dev.chipacabra.gui/apps.toml` (удобно для
бандла, запущенного из Finder).

## Сборка

Нужен Rust 1.98 или новее:

```sh
cargo build
```

## Статус

Ранний этап. Работают сканеры Windows и macOS, провайдеры `winget`, `brew`,
Mac App Store, Sparkle и GitHub Releases, TUI и GUI на Tauri/Solid. Сборки пока
не подписаны и не нотаризованы.

## Структура

```
crates/chipacabra-core    # сканирование, матчинг, провайдеры, профиль
crates/chipacabra-cli     # бинарник `cpc`
crates/chipacabra-gui     # хост Tauri v2 + фронтенд SolidJS 2 в `ui/`
configs/apps.example.toml # пример профиля; настоящий apps.toml остаётся приватным
```

## Лицензия

MIT OR Apache-2.0. См. `LICENSE-MIT` и `LICENSE-APACHE`.
