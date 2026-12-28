<p align="center">
  <img src="src-tauri/icons/app-icon.svg" width="108" alt="Иконка DiskCleaner" />
</p>

<h1 align="center">DiskCleaner</h1>

<p align="center">
  Безопасная и быстрая очистка кэшей, временных файлов и крупных папок в Windows 10/11 на <strong>Rust + Tauri 2</strong> — без телеметрии, рекламы и правки реестра.
  <br />
  <a href="README.md">🇺🇸 English</a> · <a href="README.ru.md"><strong>Русский</strong></a>
</p>

<p align="center">
  <a href="https://github.com/Sherni888/DiskCleaner/actions/workflows/ci.yml"><img src="https://github.com/Sherni888/DiskCleaner/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-1e7461.svg" alt="GPL-3.0-only License" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-362924.svg" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/Tauri-2-75dac0.svg" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.88%2B-e8ccb4.svg" alt="Rust 1.88+" />
</p>

---

## Скриншоты

| Тёмная тема | Настройки очистки | Светлая тема |
| :---: | :---: | :---: |
| ![DiskCleaner Dark](docs/screenshots/clean-dark.png) | ![DiskCleaner Settings](docs/screenshots/settings-dark.png) | ![DiskCleaner Light](docs/screenshots/clean-light.png) |

---

## Почему DiskCleaner?

| Возможность | DiskCleaner | CCleaner | Контроль памяти Windows |
| --- | :---: | :---: | :---: |
| Открытый код для аудита (`GPL-3.0`) | ✅ | ❌ | ❌ |
| Без телеметрии, рекламы и навязанного ПО | ✅ | ❌ | ⚠️ Телеметрия |
| Выбор любого диска (`C:`, `D:`, Все диски) | ✅ | Частично | В основном системный |
| Кэши Steam / GPU / Dev / IDE / Telegram | ✅ (22+ категории) | Ограниченно | ❌ |
| Не трогает реестр Windows | ✅ | ❌ Чистильщик реестра | ✅ |
| Размер установщика | **~1.7 МБ** (NSIS) | ~60+ МБ | Встроено |
| Многопоточный анализатор + остатки кэша | ✅ | Платно / урезано | Базово |

---

## Возможности

- **Выбор дисков**: очищайте системный `C:`, любой локальный NTFS-диск (`D:`, `E:` и т.д.) или **все диски сразу**.
- **22+ категории в 6 группах**:
  - *Система*: Temp (возраст `0 мин / 1 час / 24 часа`), эскизы проводника, дампы и WER, следы недавних файлов.
  - *Браузеры и приложения*: Chrome, Edge, Brave, Yandex, Vivaldi, Opera / Opera GX, Arc, семейство Firefox, Discord, VS Code, Cursor, Slack, Teams, OBS, CapCut, медиа-кэш Telegram Desktop.
  - *Игры и GPU*: шейдеры DirectX / NVIDIA (включая `LocalLow`) / AMD / Intel / Mesa, кэши Steam (автопоиск библиотек через `libraryfolders.vdf`), Epic, Battle.net, Riot, Unity, Unreal Engine DDC.
  - *Разработка и медиа*: npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, vcpkg, JetBrains, Android Studio, Visual Studio, Adobe Media, Blender.
  - *Глубокая очистка (от админа)*: кэш Windows Update, логи CBS/DISM/Panther/SetupAPI/Defender, дампы `MEMORY.DMP`, установщики драйверов, кэш шрифтов, Prefetch, встроенный `DISM /StartComponentCleanup` для WinSxS.
  - *Свои папки и исключения*: безопасное добавление пользовательских папок кэша и жёсткий список исключений.
- **Профили**: `Базовая`, `Расширенная`, `Максимум` + тонкая настройка в шторке, поиск, фильтры по группам и живой прогресс.
- **Крупные папки**: многопоточный анализатор с раскрытием контейнеров (`Games`, `SteamLibrary` без двойного подсчёта, `Dev`, `AI` и др.) и удалением кэшей только в Корзину.
- **Программы**: список установленного ПО, запуск официального деинсталлятора (`.exe` и `.msi` через `msiexec.exe /x`) и поиск остатков кэша в `AppData` / `ProgramData`.

---

## Гарантии безопасности

| ✅ Очищается (по выбору) | 🛡️ Никогда не трогается |
| --- | --- |
| Temp, кэши браузеров и приложений | `Documents`, `Desktop`, `Downloads`, `Pictures`, `Videos`, `Music`, `Saved Games` |
| Кэши GPU-шейдеров, лаунчеров, IDE и пакетных менеджеров | Игры и сохранения Steam (`steamapps\common`, `userdata`, `workshop`) |
| Логи CBS/DISM/WER/Defender и дампы сбоев | `Program Files`, `Windows\Installer`, `Windows Defender\Quarantine`, реестр Windows |
| Корзина (только если включена вручную) | Симлинки, junction-точки, оффлайн-файлы и облачные заглушки OneDrive |
| Папки из анализатора / остатков — только через **Корзину** | `.ssh`, `.gnupg`, `.aws`, `.kube`, сетевые UNC-пути и потоки NTFS ADS |

Подробнее о модели безопасности и сообщении об уязвимостях — в [SECURITY.md](SECURITY.md).

---

## Скачивание и установка

Откройте [Releases](https://github.com/Sherni888/DiskCleaner/releases/latest) и выберите нужный файл:

- **`DiskCleaner_1.0.0_x64-setup.exe`** — установщик NSIS (русский и английский языки, установка для текущего пользователя без лишних запросов UAC).
- **`DiskCleaner_1.0.0_x64-portable.exe`** — портативная версия без установки.
- **`SHA256SUMS.txt`** — контрольные суммы для проверки целостности.

Проверка контрольной суммы в PowerShell:

```powershell
Get-FileHash .\DiskCleaner_1.0.0_x64-setup.exe -Algorithm SHA256
```

> **Примечание про Windows SmartScreen:** сборки пока не подписаны коммерческим EV-сертификатом, поэтому Windows может показать предупреждение «Неизвестный издатель». Исходный код полностью открыт и собирается через GitHub Actions — вы всегда можете сверить `SHA256SUMS.txt` или собрать приложение самостоятельно.

---

## Требования и сборка из исходников

- **Windows 10 / 11 (x64)** и **WebView2 Runtime** (устанавливается автоматически установщиком NSIS).
- Для сборки: **Node.js 22+**, **Rust 1.88+** и **Visual Studio 2022 Build Tools** (Desktop development with C++ + Windows 11 SDK).

```powershell
npm ci
npm run tauri build --bundles nsis
```

Проверки качества:

```powershell
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

---

## Лицензия и защита авторства

Проект распространяется под лицензией **[GNU GPL-3.0-only](LICENSE)**. Любые изменённые версии и форки, которые распространяются другим пользователям, обязаны оставаться открытыми под той же лицензией GPLv3 с полным исходным кодом и сохранением уведомлений об авторстве. Правила использования названия и иконки — в [NOTICE](NOTICE).
