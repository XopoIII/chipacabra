# Заметки к релизу

[English](RELEASE_NOTES.md) · Русский · [简体中文](RELEASE_NOTES.zh.md)

## chipacabra v0.4.0

Большой релиз: ежедневный UX, фоновые проверки, безопасная очистка с отменой и новые
провайдеры.

### Обновления и приложения

- **Заметки о релизе** из GitHub Releases, Sparkle и Mac App Store доступны как
  `release_notes` и `release_url`: кнопка **i** в GUI, клавиша `n` в TUI и
  `cpc show <package> [--json]` показывают заметки, дату и ссылку.
- **Пропуск версии** через `skip` в профиле: `cpc skip <package>`,
  `cpc unskip <package>`, кнопка **Skip** в GUI и клавиша `i` в TUI. Пропущенная версия
  не предлагается до выхода другой.
- **Блокирующие процессы** определяются после ошибки установки в Windows и macOS;
  `--close-blockers`, клавиша `c` в TUI и **Close & retry** в GUI закрывают их и
  повторяют установку.
- **Неуправляемые приложения** показывает `cpc scan --unmanaged`, а также секция
  **No update source** в GUI с кнопкой **Find source**.
- **Счётчик в трее / меню-баре**: заголовок и подсказка иконки показывают число
  обновлений, в меню есть **Open chipacabra**, **Check for updates (N)** и
  **Quit chipacabra**; закрытие окна скрывает его в трей.

### Автоматизация и диагностика

- **`cpc doctor [--json]`** проверяет инструменты провайдеров, доступ к GitHub, кэш,
  последний снимок и планировщик; в GUI появляется индикатор в футере.
- **`cpc check --json`** сохраняет снимок с обновлениями, остатками, ошибками и
  неуправляемыми приложениями; коды выхода `0` (нет обновлений), `10` (есть), `1`
  (ошибка провайдера).
- **История** в `history.json` и `cpc history [--json]`; GUI загружает её в Activity
  при старте.
- **Планировщик**: `cpc schedule enable --at HH:MM [--mode notify|auto]`, `disable`,
  `status`; macOS LaunchAgent или Windows Task Scheduler от текущего пользователя.
- **Уведомления** через macOS `osascript` и Windows toast через PowerShell.
- **`cpc auto --mode notify|auto`** и **`cpc upgrade --auto`**: фоновые запуски ставят
  только правила с `auto = true` после обычных проверок подписи и SHA.

### Безопасность и откат

- **Карантин и отмена**: удалённые файлы и экспорт `.reg` удалённых ключей реестра
  попадают в `<cache>/chipacabra/quarantine/<op-id>/` с `manifest.json`;
  `cpc undo [op-id]` и кнопка **Undo** в GUI восстанавливают последнюю (или указанную)
  очистку. Автоочистка через 7 дней или 512 МБ.
- **Объяснение остатков**: у каждого остатка есть причина, примерный размер и риск
  (`safe`, `review`, `risky`); `cpc leftovers [--json]` и GUI показывают их.
- **Осиротевшие данные**: LaunchAgents/LaunchDaemons и Windows `Run`-записи на
  отсутствующие программы, а также папки macOS `~/Library` с именами вида bundle id без
  установленного приложения (только review).
- Очистка и удаление в macOS и Windows по возможности проходят через карантин.

### Провайдеры

- **Scoop** (Windows): `scoop status`, обновление через `scoop update`.
- **Chocolatey** (Windows): `choco outdated -r`, обновление через `choco upgrade`.
- **Microsoft Store** (Windows): `winget --source msstore` без UI-автоматизации.
- **MacPorts** (macOS): `port -q outdated`, обновление через `port upgrade` с правами
  администратора.
- Приоритеты слияния: `brew`/`winget` -> `scoop`/`chocolatey`/`macports`/`msstore`/
  `appstore` -> `sparkle` -> `github` -> `wsl` -> `drivers`.

### Важно

- Бинарные сборки к релизу не приложены — их можно собрать из исходников через
  `cargo build` и `tauri build`.
- Документация доступна на английском, русском и китайском.
- `cpc check` теперь возвращает код `10`, когда есть обновления; сценарии, ожидавшие
  `0` в этом случае, нужно поправить.

Полная история — в [CHANGELOG.ru.md](CHANGELOG.ru.md).
