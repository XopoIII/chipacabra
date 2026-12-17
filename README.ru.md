# chipacabra

[English](README.md) | [Русский](README.ru.md)

Персональный апдейтер для Windows и macOS.

> [!NOTE]
> Личный проект [@Xopoiii](https://github.com/Xopoiii), сделанный в первую очередь для
> своих машин. Обещаний поддержки, обязательств по роадмапу и подписанных публичных
> релизов пока нет. Используйте осторожно.

## Что умеет

- Сканирует то, что реально установлено: реестр Uninstall, типовые каталоги установки
  и пакеты AppX/MSIX на Windows, включая софт, поставленный руками мимо менеджеров
  пакетов.
- Проверяет провайдеры, которые у вас уже есть: `winget` на Windows, `brew` на macOS,
  плюс GitHub Releases для всего остального.
- Показывает один список обновлений и ставит выбранные — из CLI или в интерактивном
  TUI.
- Проверяет скачанные установщики (SHA-256 и Authenticode на Windows) и отказывается
  запускать то, что не удалось проверить.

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
версией; у каждой строки есть удаление приложения с зачисткой остатков (AppX/MSIX —
через `Remove-AppxPackage`, обычные приложения — их деинсталлятором, затем
оставшийся ключ реестра удаления, каталог установки, подходящие временные файлы и
ярлыки). Нужен Node.js 22.12 или новее:

```sh
cd crates/chipacabra-gui/ui
npm install
npm run tauri -- dev                    # разработка
npm run tauri -- build --no-bundle      # релизный бинарник в ../target/release
```

## Сборка

Нужен Rust 1.98 или новее:

```sh
cargo build
```

## Статус

Ранний этап. Работают сканеры Windows и macOS, провайдеры `winget` и `brew`,
провайдер GitHub Releases, TUI и GUI на Tauri/Solid.

## Структура

```
crates/chipacabra-core    # сканирование, матчинг, провайдеры, профиль
crates/chipacabra-cli     # бинарник `cpc`
crates/chipacabra-gui     # хост Tauri v2 + фронтенд SolidJS 2 в `ui/`
configs/apps.example.toml # пример профиля; настоящий apps.toml остаётся приватным
```

## Лицензия

MIT OR Apache-2.0. См. `LICENSE-MIT` и `LICENSE-APACHE`.
