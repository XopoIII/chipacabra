# Примечания к релизу

[English](RELEASE_NOTES.md) · Русский · [简体中文](RELEASE_NOTES.zh.md)


## chipacabra v0.16.0

Готовые релизы CLI и установка одной командой для Windows и macOS.

### Главное

- В GitHub Releases теперь публикуются архивы `cpc` для Windows x64, macOS Apple Silicon
  и macOS Intel, собранные `.github/workflows/release.yml`. Workflow проверяет
  совпадение тега с версией workspace, проверяет запуск нативных бинарников, генерирует
  `SHA256SUMS` и прикрепляет GitHub attestations происхождения сборки.
- Последний CLI ставится одной командой:
  `curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh`
  на macOS или
  `irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex`
  в PowerShell на Windows. Оба скрипта сверяют архив с `SHA256SUMS`, ставят `cpc` в
  пользовательский каталог и печатают дальнейшие шаги.
- README, FAQ и руководство по разработке описывают загрузки, проверку контрольных сумм,
  attestations и процесс релиза на английском, русском и китайском.

### Важно

- Бинарники и скрипты установки пока не подписаны кодом и не нотаризованы, поэтому
  SmartScreen и Gatekeeper могут предупреждать. Установщиков GUI пока нет.
