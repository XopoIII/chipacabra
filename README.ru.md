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
- Проверяет провайдеры, которые у вас уже есть: `winget` сейчас, `brew` позже, плюс
  GitHub Releases для всего остального.
- Показывает один список обновлений и ставит выбранные — из CLI или в интерактивном
  TUI.
- Проверяет скачанные установщики (SHA-256 и Authenticode на Windows) и отказывается
  запускать то, что не удалось проверить.

## Использование

```sh
cargo run -- scan                     # список установленных приложений
cargo run -- check                    # обновления от всех настроенных провайдеров
cargo run -- tui                      # выбрать и поставить обновления в интерактиве
cargo run -- upgrade --id 7zip.7zip    # поставить одно обновление
cargo run -- learn "Krita"            # найти репозиторий приложения на GitHub
cargo run -- learn "Krita" KDE/krita --asset=-setup.exe
```

Правила хранятся в приватном `apps.toml` (пример — `configs/apps.example.toml`);
`--profile` указывает на другой файл.

## Сборка

Нужен Rust 1.98 или новее:

```sh
cargo build
```

## Статус

Ранний этап. Работают сканер Windows, провайдер `winget`, провайдер GitHub Releases
и TUI; дальше — сторона macOS.

## Структура

```
crates/chipacabra-core    # сканирование, матчинг, провайдеры, профиль
crates/chipacabra-cli     # бинарник `chipacabra`
configs/apps.example.toml # пример профиля; настоящий apps.toml остаётся приватным
```

## Лицензия

MIT OR Apache-2.0. См. `LICENSE-MIT` и `LICENSE-APACHE`.
