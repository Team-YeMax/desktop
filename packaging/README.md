# YeMax Desktop — упаковка и CI

Скрипты собирают артефакты YeMax Desktop (`yemax` / `yemax.exe`) из уже готового release-бинарника в единый каталог `desktop/dist`. Исходники Rust-приложения (`Cargo.toml`, `src/`, `build.rs`) здесь не изменяются.

## Состав каталога

```
desktop/
├── .github/workflows/build.yml     # CI: Windows, Linux, macOS universal
├── packaging/
│   ├── README.md                   # этот файл
│   ├── .gitignore
│   ├── make-icon.ps1               # генерация assets/icon.ico и assets/AppIcon.icns
│   ├── build-all.ps1               # сборка всех артефактов на Windows
│   ├── build-all.sh                # сборка артефактов на Linux / macOS
│   ├── assets/
│   │   ├── icon16.png, icon48.png, icon128.png
│   │   ├── icon.ico                # многоразмерный (16/32/48/64/128 DIB + 256 PNG)
│   │   ├── AppIcon.icns            # PNG-фреймы 16/32/64/128/256
│   │   ├── yemax.desktop           # Linux .desktop
│   │   └── Info.plist.in           # шаблон Info.plist для macOS
│   ├── lib/common.sh               # общие bash-функции (версия, пути, zip)
│   ├── windows/
│   │   ├── yemax.iss               # Inno Setup 6 (EXE-установщик)
│   │   ├── yemax.wxs               # WiX v4/v5 (schema v4, `wix build`)
│   │   ├── yemax-v3.wxs            # WiX v3 (candle + light)
│   │   ├── common.ps1
│   │   ├── build-installer.ps1     # Inno Setup
│   │   ├── build-msi.ps1           # WiX v3/v4/v5
│   │   └── build-portable.ps1      # portable zip
│   ├── linux/
│   │   ├── build-deb.sh
│   │   ├── build-appimage.sh
│   │   └── build-portable.sh
│   └── macos/
│       ├── build-app.sh
│       ├── build-dmg.sh
│       └── build-portable.sh
```

## Артефакты

Каталог вывода по умолчанию — `desktop/dist`. Версия по умолчанию берётся из `desktop/Cargo.toml` (`version = "..."`), при отсутствии файла — `0.1.0`. Переопределение: `YEMAX_VERSION` (или параметр `-Version`).

| ОС | Файл | Как собирается |
|---|---|---|
| Windows | `YeMax-<version>-windows-x64-setup.exe` | Inno Setup 6 (`yemax.iss`) |
| Windows | `YeMax-<version>-windows-x64.msi` | WiX Toolset v4/v5 (`wix build`) или v3 (`candle` + `light`) |
| Windows | `YeMax-<version>-windows-x64-portable.zip` | `build-portable.ps1` |
| Linux | `YeMax-<version>-linux-amd64.deb` | `dpkg-deb` |
| Linux | `YeMax-<version>-linux-x86_64.AppImage` | AppDir + `appimagetool` |
| Linux | `YeMax-<version>-linux-x86_64-portable.zip` | zip/tar-каталог с бинарником, `.desktop`, иконкой, README |
| macOS | `YeMax-<version>-macos-universal.dmg` (или `-arm64` / `-x64`) | `hdiutil` |
| macOS | `YeMax-<version>-macos-universal-portable.zip` (или `-arm64` / `-x64`) | `ditto` (fallback `zip`) |

Для не-x86_64 Linux (`aarch64`) имена меняются на `linux-arm64.deb` / `linux-aarch64.AppImage` / `linux-aarch64-portable.zip`.

### Важно про portable-маркер (только Windows)

В Windows portable zip рядом с `yemax.exe` создаётся пустой файл `portable.flag`: при его наличии приложение хранит данные WebView в папке `data` рядом с exe (при отсутствии прав на запись — откат в `%LOCALAPPDATA%`). В установщики (Inno Setup `.exe` и WiX `.msi`) этот маркер **не включается** — там `yemax.exe` кладётся без него.

## Общие переменные окружения

| Переменная | Назначение | Значение по умолчанию |
|---|---|---|
| `YEMAX_VERSION` | Версия для имён файлов и метаданных | из `desktop/Cargo.toml`, иначе `0.1.0` |
| `YEMAX_BIN` | Путь к release-бинарнику | `desktop/target/release/yemax` (`yemax.exe` на Windows) |
| `DIST_DIR` / `-DistDir` | Каталог вывода | `desktop/dist` |
| `YEMAX_BIN_ARM64`, `YEMAX_BIN_X64` | Два бинарника для universal `.app` (macOS) | — |
| `YEMAX_BUNDLE_ID` | `CFBundleIdentifier` для macOS | `ru.yemax.desktop` |
| `CODESIGN_IDENTITY` | Подпись `.app` (по умолчанию ad-hoc `-`) | `-` |
| `YEMAX_WEBVIEW2_BOOTSTRAPPER` / `-WebView2Bootstrapper` | Встроить `MicrosoftEdgeWebview2Setup.exe` в Inno-установщик или MSI | `packaging/windows/redist/MicrosoftEdgeWebview2Setup.exe` (официальный bootstrapper уже лежит там) |
| `APPIMAGETOOL` | Путь к `appimagetool` | из `PATH` или скачивается в `packaging/.cache/` |

Версия должна начинаться с цифры и содержать только `0-9 A-Z a-z . + ~ -` (иначе MSI/DEB/пути могут сломаться — скрипты валидируют).

Ожидаемый путь бинарника: `desktop/target/release/yemax` (Linux/macOS) или `desktop/target/release/yemax.exe` (Windows). Бинарник должен существовать; скрипты **не запускают** `cargo build`.

## Windows

Требования:
- Inno Setup 6.3+ (на машине установлен **Inno Setup 6.5** в `C:\Program Files (x86)\Inno Setup 6`, `ISCC.exe` найден).
- WiX Toolset — **на машине системно не установлен**. Варианты:
  - WiX v5: `dotnet tool install --global wix --version 5.0.2` (проверено на WiX 5.0.2; `wix.exe` появится в `%USERPROFILE%\.dotnet\tools`, нужно добавить в `PATH` или задать `WIX_EXE` / `-WixPath`). Не ставьте WiX v6/v7 без принятия OSMF EULA: `wix build` завершится ошибкой WIX7015;
  - WiX v3.11: установить WiX Toolset v3, тогда скрипт найдёт `candle.exe`/`light.exe` (или задать `WIX3_BIN` / `-Wix3BinDir`). Исходник `yemax-v3.wxs` **не компилировался** на этой машине, т.к. WiX v3 отсутствует.
- Windows PowerShell 5.1 или PowerShell 7 (`pwsh`).

Команды (из `desktop`):

```powershell
# всё сразу (portable zip + setup.exe + msi; если MSI не собрался — предупреждение и продолжение)
powershell -ExecutionPolicy Bypass -File packaging\build-all.ps1

# строго требовать MSI (используется в CI)
pwsh -File packaging\build-all.ps1 -RequireMsi

# отдельные форматы
powershell -ExecutionPolicy Bypass -File packaging\windows\build-portable.ps1
powershell -ExecutionPolicy Bypass -File packaging\windows\build-installer.ps1
powershell -ExecutionPolicy Bypass -File packaging\windows\build-msi.ps1 -WixPath "$env:USERPROFILE\.dotnet\tools\wix.exe"

# свои путь и версия
pwsh -File packaging\build-all.ps1 -Version 0.1.0 -Binary target\release\yemax.exe -DistDir dist
```

Флаги `build-all.ps1`: `-Version`, `-Binary`, `-DistDir`, `-SkipPortable`, `-SkipInstaller`, `-SkipMsi`, `-RequireMsi`.

### Inno Setup (`yemax.iss`)

- `AppId` стабильный; установка в `Program Files\YeMax` или per-user (`PrivilegesRequired=lowest` + `PrivilegesRequiredOverridesAllowed=dialog commandline` — пользователь/администратор может выбрать режим установки).
- Ярлыки в меню «Пуск» (`YeMax`, «Удалить YeMax») и опционально на рабочем столе (задача `desktopicon`, по умолчанию снята).
- Деинсталлятор создаётся Inno Setup автоматически.
- Проверка WebView2 Runtime в `[Code]` по реестру (`HKCU`, `HKLM32`, `HKLM64`). Если Runtime отсутствует:
  - при наличии bootstrapper (`packaging\windows\redist\MicrosoftEdgeWebview2Setup.exe` или параметр/переменная) — он встраивается и запускается с `/silent /install`, затем проверка повторяется;
  - иначе открывается официальная страница загрузки WebView2 и установка прерывается с сообщением.
- Установщик русскоязычный (Russian.isl) с английским запасным языком.
- Ассоциации файлов не создаются.
- `.iss` сохранён в UTF-8 с BOM (важно для русских сообщений в Inno Setup).

### WiX MSI

- `yemax.wxs` — схема WiX v4/v5 (`<Package>`, `StandardDirectory`, `Bitness`, `CustomAction`/`InstallExecuteSequence`), проверена сборкой через `wix build` (WiX 5.0.2).
- `yemax-v3.wxs` — схема WiX v3 (`Product`/`Package`, `Win64`, `LaunchCondition`), без проверки компилятором v3 и без автозагрузки bootstrapper.
- MSI ставит в `Program Files\YeMax` (per-machine, нужны права администратора), создаёт ярлыки в меню «Пуск» и на рабочем столе. В MSI встроен `MicrosoftEdgeWebview2Setup.exe`; если WebView2 отсутствует, deferred custom action `InstallWebView2` запускает его с `/silent /install` после копирования файлов. Жёсткой LaunchCondition больше нет: при неудаче установки Runtime приложение повторит загрузку и установку WebView2 при первом запуске (Rust-функция `ensure_webview2`).
- Без ссылки на `WixUI`/`WixToolset.UI.wixext`, поэтому UI — стандартный прогресс MSI, расширения не нужны.
- `.wixpdb` после сборки удаляется из `dist`.
- `build-msi.ps1` сам определяет `wix` v4+ (`wix --version`) или v3 (`candle.exe`+`light.exe`). Если WiX не найден — понятная ошибка с инструкциями.

### Portable zip (Windows)

Содержимое архива:
```
YeMax/
  yemax.exe
  portable.flag   (пустой файл)
  README.txt      (UTF-8 с BOM: запуск, portable-режим, автозагрузка WebView2 при отсутствии)
```

## Linux

Требования для сборки: Linux (или WSL), `bash`, `dpkg-deb` (пакет `dpkg-dev`), `zip` (иначе используется `python3` с сохранением прав), `curl`/`wget` (для загрузки `appimagetool`, если его нет), `appimagetool`.

Команды (из `desktop`):

```bash
cargo build --release                 # даёт target/release/yemax
bash packaging/build-all.sh           # deb + AppImage + portable zip

# отдельные форматы
bash packaging/linux/build-deb.sh
bash packaging/linux/build-appimage.sh
bash packaging/linux/build-portable.sh

# пути/версия
YEMAX_BIN=/path/to/yemax DIST_DIR=/path/to/dist YEMAX_VERSION=0.1.0 bash packaging/build-all.sh deb
```

### deb

- Пакет `yemax-desktop`, архитектура из `dpkg --print-architecture` (`amd64` и т.д., переопределяется `DEB_ARCH`).
- Файлы: `/usr/bin/yemax`, `/usr/share/applications/yemax.desktop`, иконки `hicolor` 16/48/128.
- `control`: `Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libc6`, `Installed-Size`, `md5sums`, `postinst`/`postrm` обновляют кэш иконок и базу `.desktop` (если утилиты есть).
- Сборка через `dpkg-deb --root-owner-group --build` (с fallback на `--build`).

### AppImage

- AppDir: `usr/bin/yemax`, `usr/bin/yemax-launcher`, `yemax.desktop` (в корне и в `usr/share/applications`), `yemax.png` + `.DirIcon`, иконки hicolor, `AppRun` (запускает `yemax-launcher`, который проверяет зависимости и запускает `usr/bin/yemax`).
- **WebKitGTK 4.1 / GTK3 не бандлятся в AppImage** — используются системные библиотеки хоста. `yemax-launcher` проверяет `libwebkit2gtk-4.1.so.0` и `libgtk-3.so.0` и при отсутствии пытается установить пакеты через `apt-get` / `dnf` / `pacman` / `zypper` (с `pkexec` или `sudo`). Без сети и прав root установка не пройдёт; надёжно упаковать WebKitGTK в AppImage нельзя.
- `appimagetool` ищется по `APPIMAGETOOL`, затем в `PATH`, затем скачивается в `packaging/.cache/appimagetool-<arch>.AppImage` с GitHub (`AppImage/appimagetool`, continuous). При сборке задаётся `ARCH=x86_64` и по умолчанию `APPIMAGE_EXTRACT_AND_RUN=1`, чтобы работать без FUSE (контейнеры/CI). Можно задать `APPIMAGE_RUNTIME_FILE` для офлайн-сборки.
- На системах без FUSE для запуска готового AppImage пользователю может понадобиться `--appimage-extract-and-run` или установленный `libfuse2`.

### Portable zip (Linux)

Внутри папки `YeMax-<version>-linux-x86_64/`: `yemax` (права 0755), `yemax-launcher` (права 0755, автопроверка и установка WebKitGTK 4.1/GTK3), `yemax.desktop`, `icon.png`, `README.txt` с инструкцией по запуску через `./yemax-launcher` и локальной установке в `~/.local`. В `build-appimage.sh` и `build-portable.sh` лаунчер обязателен; синтаксис проверяется `bash -n`.

## macOS

Требования: macOS (`.app`, DMG, `lipo`, `ditto`, `hdiutil`, `codesign` — входят в macOS/Xcode CLT). На Linux/macOS-скрипты отказываются запускаться на других ОС.

Команды (из `desktop`):

```bash
# обычная сборка под архитектуру хоста (arm64 на Apple Silicon, x64 на Intel)
cargo build --release
bash packaging/build-all.sh            # app + dmg + portable zip

# universal (arm64 + x86_64) — оба бинарника собираются заранее
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
YEMAX_BIN_ARM64=target/aarch64-apple-darwin/release/yemax \
YEMAX_BIN_X64=target/x86_64-apple-darwin/release/yemax \
bash packaging/build-all.sh
```

- `build-app.sh` собирает `desktop/dist/YeMax.app` (`Contents/MacOS/yemax`, `Contents/Info.plist` из `assets/Info.plist.in`, `Contents/Resources/AppIcon.icns` + PNG, `PkgInfo`). При наличии обоих `YEMAX_BIN_ARM64`/`YEMAX_BIN_X64` бинарник объединяется через `lipo -create`.
- Архитектура определяется по `lipo -archs`/`file`: `universal`, `arm64` или `x64`; от неё зависит имя DMG/zip. Если universal собрать нельзя (нет второго бинарника) — собираются отдельные `-macos-arm64` / `-macos-x64`.
- Иконка: используется `assets/AppIcon.icns`; если его нет — генерируется через `iconutil` из `assets/icon128.png`, иначе берётся `icon128.png`.
- Подпись: при отсутствии `CODESIGN_IDENTITY` выполняется ad-hoc (`codesign --force --deep --sign -`). **Нотаризации нет** — без сертификата Developer ID и Apple ID нотаризовать сборку нельзя.
- Gatekeeper: неподписанный/adhoc-бандл, скачанный из интернета, получит карантин. Пользователь открывает через «ПКМ → Открыть» либо снимает атрибут: `xattr -dr com.apple.quarantine /Applications/YeMax.app`.
- DMG: `hdiutil create -volname "YeMax <version>" -srcfolder <stage> -ov -format UDZO`, внутри `YeMax.app` и симлинк на `/Applications`.
- Portable zip: `ditto -c -k --sequesterRsrc --keepParent YeMax.app ...` (fallback `zip -ry`).

## CI

[Workflow](../.github/workflows/build.yml)

## Ограничения и замечания

- Windows-артефакты собраны реально из `target\release\yemax.exe` и проверены на этой машине: Inno Setup установлен/удалён в тихом режиме во временный каталог, MSI распакован через `msiexec /a`, portable zip распакован и запущен. Linux-скрипты проверены синтаксически (`bash -n`) и запускаются локально в WSL; macOS-workflow и скрипты проверены синтаксически (`bash -n`, YAML), реальная сборка macOS возможна только на macOS/в GitHub Actions.
- Все сборки **неподписаны**: Windows SmartScreen покажет предупреждение; macOS — ad-hoc без нотаризации; Linux — без GPG-подписи репозитория/пакета.
- WebView2 Runtime (Windows) — системный компонент Evergreen; установщик Inno и MSI автоматически устанавливают встроенный bootstrapper при отсутствии Runtime, а portable/прямой запуск `yemax.exe` скачивают и устанавливают его при первом старте.
- WebKitGTK 4.1 / GTK3 (Linux) — системные зависимости (`libwebkit2gtk-4.1-0`, `libgtk-3-0`), не входят в deb/AppImage/zip. `.deb` ставит их через `apt`; AppImage и portable запускаются через `yemax-launcher`, который пытается установить недостающие пакеты через `apt-get`/`dnf`/`pacman`/`zypper`.
- `libwebkit2gtk-4.1-0` отсутствует в старых дистрибутивах (например, Debian 11) — там приложение не запустится без backport.
- Скрипты macOS/DMG проверены только синтаксически (`bash -n`), реальная сборка возможна только на macOS (в CI — на `macos-15`).
- `yemax-v3.wxs` не проверялся WiX v3 (инструмент отсутствует); v4/v5-исходник проверен реальной сборкой MSI через WiX 5.0.2. WiX 7 на этой машине потребовал принять OSMF EULA (ошибка WIX7015), поэтому в инструкциях и CI закреплена версия 5.0.2.
- Для пересборки иконок: `powershell -ExecutionPolicy Bypass -File desktop\packaging\make-icon.ps1` (исходники — `yemenyu/icons/icon*.png`, результат — `desktop/packaging/assets`).
