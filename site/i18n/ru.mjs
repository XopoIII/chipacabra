// Russian interface strings for the documentation site. This is a translation mirror of
// `en.mjs`: a language is named in its own language, and navigation labels are part of
// the translated text, not of the code.
export const ru = {
  localeLabel: 'Русский',
  groups: {
    start: 'Начало',
    guides: 'Руководства',
    reference: 'Справочник',
  },
  pages: {
    overview: 'Обзор',
    docs: 'Документация',
    cli: 'CLI и TUI',
    profile: 'Профиль (apps.toml)',
    providers: 'Сканирование и провайдеры',
    gui: 'GUI и удаление',
    wsl: 'Обновления WSL2',
    security: 'Безопасность и доверие',
    development: 'Сборка и разработка',
    faq: 'FAQ',
  },
  descriptions: {
    overview:
      'Персональный апдейтер для Windows, macOS и Linux: сканирует установленное ПО, проверяет установщики и ставит обновления из CLI, TUI и GUI.',
    docs: 'Оглавление документации: CLI, профиль, провайдеры, GUI, WSL2, безопасность, разработка и FAQ.',
    cli: 'Команды cpc, форматы вывода, клавиши TUI и журналы операций.',
    profile: 'Приватный профиль apps.toml: поля, фиксация версий, выбор ассета, тихие аргументы, SHA-256 и learn.',
    providers:
      'Что находят сканеры и как winget, WSL2, Homebrew, Mac App Store, Sparkle и GitHub Releases проверяют и верифицируют обновления.',
    gui: 'Настольное окно Tauri/Solid, секция WSL, превью удаления и очистка Leftovers.',
    wsl: 'Обнаружение WSL2-дистрибутивов, обновления apt, dnf, pacman и zypper от root и обработка частичных ошибок.',
    security: 'Проверка установщиков, временные файлы, профили как исполняемый ввод и сообщение об уязвимостях.',
    development: 'Сборка, тесты, гейты линтеров, структура проекта и жёсткие правила кодовой базы.',
    faq: 'Платформы, подписанные релизы, версии на crates.io, профили, проверка и вопросы про WSL.',
  },
};
