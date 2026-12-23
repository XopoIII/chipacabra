//! Russian string catalog for the TUI (mirrors `en.rs`).

/// Returns the Russian string for `key`, if translated.
#[expect(
    clippy::too_many_lines,
    clippy::match_same_arms,
    reason = "flat translation lookup table"
)]
pub(super) fn lookup(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navigation
        "nav.updates" => "Обновления",
        "nav.apps" => "Программы",
        "nav.cleanup" => "Очистка",
        "nav.activity" => "Журнал",
        "nav.undo" => "Откат",
        "nav.doctor" => "Диагностика",
        "nav.settings" => "Настройки",
        "nav.wslScan" => "Скан WSL2",

        // Phases
        "phase.checking" => "проверка",
        "phase.ready" => "готово",
        "phase.installing" => "установка",
        "phase.uninstalling" => "удаление",
        "phase.cleaning" => "очистка",
        "phase.maintaining" => "обслуживание",
        "phase.fixing" => "исправление",
        "phase.planning" => "анализ",

        // Toolbar
        "toolbar.searchHint" => "/ Поиск",
        "toolbar.providerAll" => "Провайдер: Все",
        "toolbar.providerPrefix" => "Провайдер",
        "toolbar.groupFlat" => "Списком",
        "toolbar.groupProvider" => "По провайдерам",

        // Updates
        "updates.meta" => "{active} активн., {skipped} проп.",
        "updates.metaFiltered" => "показано {visible} · {active} активн., {skipped} проп.",
        "updates.emptyAll" => "Все приложения для настроенных провайдеров актуальны.",
        "updates.emptyFilter" => "Нет обновлений по текущему фильтру.",
        "updates.skippedGroup" => "Пропущенные",
        "updates.wslGroup" => "WSL2",
        "updates.colApp" => "Приложение",
        "updates.colInstalled" => "Текущая",
        "updates.colAvailable" => "Доступна",
        "updates.colProvider" => "Провайдер",
        "updates.colState" => "Статус",
        "updates.stateActive" => "активно",
        "updates.stateSkipped" => "пропущено",
        "updates.scanTitle" => "Проверка обновлений",
        "updates.installingTitle" => "Установка обновлений",
        "updates.uninstallingTitle" => "Удаление приложений",
        "updates.updateNow" => "Обновить",
        "updates.skip" => "Пропустить",
        "updates.restore" => "Вернуть",
        "update.bump.major" => "MAJOR",
        "update.bump.minor" => "minor",
        "update.bump.patch" => "patch",

        // Apps
        "apps.subAll" => "Все",
        "apps.subUpToDate" => "Актуальные",
        "apps.subWsl" => "WSL2",
        "apps.subUnmanaged" => "Без источника",
        "apps.empty" => "Нет приложений по текущему фильтру.",
        "apps.colVersion" => "Версия",
        "apps.colSource" => "Источник",
        "apps.colKind" => "Тип",
        "apps.kindUpToDate" => "актуально",
        "apps.kindWslUpdate" => "WSL обн.",
        "apps.kindWslPackage" => "WSL пакет",
        "apps.subSystem" => "Система",
        "apps.kindSystemUpdate" => "Сист. обн.",
        "apps.kindSystemPackage" => "Сист. пакет",
        "apps.kindNoSource" => "без источника",
        "apps.uninstall" => "Удалить",
        "apps.findSource" => "Найти источник",
        "apps.details" => "Подробнее",

        // Cleanup
        "cleanup.subLeftovers" => "Остатки",
        "cleanup.subMaintenance" => "Очистка кешей",
        "cleanup.emptyLeftovers" => "Остатков не найдено. Система чиста.",
        "cleanup.emptyMaintenance" => "Нет доступных действий обслуживания.",
        "cleanup.loadingMaintenance" => "Сканирование кешей источников...",
        "cleanup.colName" => "Название",
        "cleanup.colKind" => "Тип",
        "cleanup.colRisk" => "Риск",
        "cleanup.colSize" => "Размер",
        "cleanup.colReason" => "Причина",
        "cleanup.colAction" => "Действие",
        "cleanup.colDetail" => "Команда / пути",
        "cleanup.reclaimable" => "освободится",
        "cleanup.clean" => "Очистить",
        "cleanup.run" => "Запустить",
        "cleanup.admin" => "админ",
        "cleanup.kind.orphanedApp" => "Осиротевшее прил.",
        "cleanup.kind.brokenShortcut" => "Битый ярлык",
        "cleanup.kind.wslResidual" => "Остатки WSL",
        "cleanup.kind.wslOrphaned" => "Осиротевш. WSL",
        "cleanup.kind.orphanedAutostart" => "Автозапуск",
        "cleanup.kind.orphanedData" => "Данные удалённых",
        "cleanup.kind.linuxResidual" => "Остатки конфигурации Linux",
        "cleanup.kind.linuxOrphaned" => "Осиротевш. Linux",
        "cleanup.risk.safe" => "безоп.",
        "cleanup.risk.review" => "проверить",
        "cleanup.risk.risky" => "риск",

        // Activity
        "activity.empty" => "История операций пока пуста.",
        "activity.colTime" => "Время",
        "activity.colAction" => "Действие",
        "activity.colResult" => "Итог",
        "activity.colName" => "Имя",
        "activity.colDetail" => "Детали",
        "activity.ok" => "ок",
        "activity.failed" => "ошибка",

        // Inspector
        "inspector.title" => "ИНСПЕКТОР",
        "inspector.overview" => "СВОДКА",
        "inspector.statPending" => "Обновлений",
        "inspector.statUpToDate" => "Актуально",
        "inspector.statReclaimable" => "К очистке",
        "inspector.statNoSource" => "Без ист.",
        "inspector.providers" => "Активные провайдеры",
        "inspector.installed" => "Установлена",
        "inspector.available" => "Доступна",
        "inspector.released" => "Релиз",
        "inspector.package" => "ID пакета",
        "inspector.provider" => "Провайдер",
        "inspector.source" => "Источник",
        "inspector.publisher" => "Издатель",
        "inspector.bundleId" => "Bundle ID",
        "inspector.path" => "Путь",
        "inspector.cli" => "CLI",
        "inspector.reason" => "Причина",
        "inspector.detail" => "Подробности",
        "inspector.command" => "Команда",
        "inspector.releaseNotes" => "Что нового",
        "inspector.noNotes" => "Описание релиза не предоставлено.",
        "inspector.hintsUpdate" => {
            "[u] Обновить  [i] Пропуск  [o] Ссылка  [y] Копир. CLI  [x] Удалить"
        }
        "inspector.hintsSkipped" => "[i] Вернуть  [o] Ссылка  [y] Копир. CLI",
        "inspector.hintsApp" => "[x] Удалить  [e] Показать путь  [Enter/n] Подробнее",
        "inspector.hintsUnmanaged" => "[Enter/l] Найти источник  [e] Показать путь",
        "inspector.hintsLeftover" => "[u] Очистить  [e] Показать путь  [Enter/n] Подробнее",
        "inspector.hintsMaintenance" => "[u] Выполнить  [Enter/n] Подробнее",
        "inspector.hintsActivity" => "[Enter/n] Подробнее  [L] Лог сессии",

        // Doctor
        "doctor.title" => "Диагностика окружения",
        "doctor.statusOk" => "ок",
        "doctor.statusWarn" => "вним.",
        "doctor.statusFail" => "сбой",
        "doctor.hint" => "f исправить безопасные   r перепроверить   Esc закрыть",
        "doctor.errorsHeading" => "Ошибки провайдеров из последней проверки",

        // Settings
        "settings.title" => "Настройки",
        "settings.hint" => "j/k выбор   Enter/Space изменить   Esc закрыть",
        "settings.sectionAppearance" => "Внешний вид и ввод",
        "settings.sectionGithub" => "Аккаунт GitHub",
        "settings.sectionSync" => "Синхронизация профиля (Gist)",
        "settings.sectionSchedule" => "Ежедневный планировщик",
        "settings.theme" => "Тема",
        "settings.theme.terminal" => "Терминал (ANSI)",
        "settings.theme.oneDark" => "One Dark",
        "settings.theme.oneLight" => "One Light",
        "settings.language" => "Язык",
        "settings.lang.system" => "Системный",
        "settings.lang.native" => "Русский",
        "settings.mouse" => "Поддержка мыши",
        "settings.on" => "Вкл",
        "settings.off" => "Выкл",
        "settings.githubStatus" => "Статус",
        "settings.githubNotSignedIn" => "Вход не выполнен",
        "settings.githubDeviceLogin" => "Войти через GitHub (Device Flow)",
        "settings.githubPatLogin" => "Ввести токен (PAT)",
        "settings.githubLogout" => "Выйти",
        "settings.syncStatus" => "Синхронизация",
        "settings.syncDisabled" => "Выключена",
        "settings.syncEnable" => "Включить синхронизацию Gist",
        "settings.syncLink" => "Привязать Gist по ID / URL",
        "settings.syncNow" => "Синхронизировать сейчас",
        "settings.syncDisconnect" => "Отключить Gist",
        "settings.syncDelete" => "Удалить Gist на GitHub",
        "settings.scheduleStatus" => "Статус",
        "settings.scheduleEnableNotify" => "Включить в 09:00 (уведомления)",
        "settings.scheduleEnableAuto" => "Включить в 09:00 (авто)",
        "settings.scheduleDisable" => "Выключить планировщик",

        // Modals & Overlays
        "modal.confirm" => "Подтверждение",
        "modal.confirmHint" => "y / Enter подтвердить    n / Esc отмена",
        "modal.uninstallTitle" => "Предпросмотр удаления",
        "modal.uninstallSelected" => "Выбрано к удалению: {size}",
        "modal.uninstallHint" => {
            "j/k выбор  Space отметить  a все/снять  Enter удалить  Esc отмена"
        }
        "modal.quarantineTitle" => "Карантин / Откат очистки",
        "modal.quarantineEmpty" => "Карантин пуст. Нечего восстанавливать.",
        "modal.quarantineHint" => "j/k выбор   Enter восстановить   Esc закрыть",
        "modal.helpTitle" => "Горячие клавиши и мышь",
        "modal.logTitle" => "Журнал текущей сессии",
        "modal.learnSearching" => "Поиск в GitHub и пакетных менеджерах...",
        "modal.learnPreviewing" => "Проверка релизов репозитория...",

        // Action bar & banners
        "bar.selected" => "Выбрано: {n}",
        "bar.mouseOff" => "мышь выкл.: s включить",
        "help.body" => {
            "Навигация:\n  1-4 / Tab / Shift+Tab   Переключение разделов (Обновления, Программы, Очистка, Журнал)\n  j/k или ↑/↓              Перемещение курсора\n  J/K                     Прокрутка правого инспектора\n  [ / ] или ←/→           Переключение подвкладок Программ и Очистки\n  I                       Показать/скрыть инспектор\n\nФильтры и группировка:\n  / или Ctrl+K            Поиск (Enter применить, Esc очистить)\n  p                       Переключение фильтра провайдера\n  g                       Список / группировка по провайдерам (Обновления)\n\nДействия:\n  Space / a               Выбрать строку / все видимые доступные строки\n  u                       Обновить / очистить остатки / выполнить обслуживание\n  x                       Удалить выбранные или подсвеченные приложения\n  i                       Пропустить или вернуть обновление\n  Enter / n               Подробнее, заметки релиза, группа, поиск источника\n  o / y                   Открыть ссылку релиза / скопировать CLI (Обновления)\n  e                       Показать путь установки (Программы, Остатки)\n  r / R                   Обновить проверку / повторить неудачные обновления\n\nИнструменты и окна:\n  z                       Карантин / откат очистки\n  d                       Диагностика окружения и автоисправление\n  s                       Настройки (тема, язык, мышь, GitHub, Gist, планировщик)\n  L                       Журнал операций сессии\n  ?                       Эта справка\n  q / Ctrl+C              Выход (Esc/c отменяет активную операцию)\n\nМышь:\n  Клик по рельсу, вкладкам, строкам, флажкам и кнопкам действий.\n  Колесо прокручивает списки, инспектор и списки в открытых окнах.\n  Клик вне безопасного окна закрывает его.\n  Удерживайте Shift при выделении текста терминала."
        }

        "bar.helpHint" => {
            "1-4 разделы  j/k навигация  Space выбор  / поиск  p провайдер  g группы  d диагностика  s настройки  ? помощь  q выход"
        }
        "banner.blockers" => "Заблокировано: {list} — нажмите c для закрытия и повтора",
        "banner.syncError" => "Ошибка синхронизации: {error}",
        "banner.providerErrors" => "Ошибок провайдеров: {n} — d подробнее, r повторить",
        "banner.failedUpdates" => "Не удалось обновить: {n} — R повторить, 4 журнал",
        "banner.failedOperations" => "Ошибок операций: {n} — L журнал сессии",
        "banner.interrupted" => "Прервана прошлая операция {kind} ({done}/{total})",
        "banner.mouseUnavailable" => {
            "Захват мыши недоступен: {error} — используйте клавиатуру или переключите мышь в настройках"
        }

        _ => return None,
    })
}
