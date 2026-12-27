<div align="center">

<a href="https://i.ibb.co/w9nQRCG/1111.png"><img src=".github/yemax.svg" width="128" height="128" alt="Логотип YeMax"></a>

# YeMax Desktop

**Неофициальная модификация для MAX Web под Windows, Linux и macOS**

[![Rust](https://img.shields.io/badge/Rust-1.92+-A4482B?style=for-the-badge&logo=rust&logoColor=white)](Cargo.toml)
[![Tao](https://img.shields.io/badge/Tao-4285F4?style=for-the-badge)](https://github.com/tauri-apps/tao)
[![Wry](https://img.shields.io/badge/Wry-167D68?style=for-the-badge)](https://github.com/tauri-apps/wry)

[![Версия](https://img.shields.io/github/v/release/Team-YeMax/desktop?style=flat-square)](https://github.com/Team-YeMax/desktop/releases/latest)
[![Загрузки](https://img.shields.io/github/downloads/Team-YeMax/desktop/total?style=flat-square)](https://github.com/Team-YeMax/desktop/releases)
[![Звёзды](https://img.shields.io/github/stars/Team-YeMax/desktop?style=flat-square)](https://github.com/Team-YeMax/desktop/stargazers)
[![Сборка](https://img.shields.io/github/actions/workflow/status/Team-YeMax/desktop/build.yml?style=flat-square)](https://github.com/Team-YeMax/desktop/actions/workflows/build.yml)
[![Лицензия](https://img.shields.io/github/license/Team-YeMax/desktop?style=flat-square)](https://github.com/Team-YeMax/desktop/blob/main/LICENSE)

**[Скачать приложение](https://github.com/Team-YeMax/desktop/releases/latest)** · [Возможности](#возможности) · [Собрать самому](#сборка-из-исходников) · [YeMax Web](https://github.com/Team-YeMax/web)

[Telegram](https://t.me/YeMaxMod) · [Поддержка](https://t.me/YeMaxSupportBot) · [Помочь проекту](https://pay.cloudtips.ru/p/26052c7e)

</div>

---


## Возможности

YeMax открывает [MAX Web](https://web.max.ru/) в отдельном развёрнутом окне. Расширение [YeMax Web](https://github.com/Team-YeMax/web) уже встроено.

- **Трей.** Красная точка на значке появляется, когда MAX показывает число непрочитанных чатов, и исчезает после прочтения.
- **Автозапуск.** Можно открывать приложение при входе в систему или сразу скрывать окно в трей.
- **Оформление.** В «Йеменю» можно выбрать шрифт, цвет интерфейса и порядок вкладок.
- **Приватность.** Доступны фильтры рекламы и аналитики, локальный архив удалённых сообщений и [шифрование переписки](https://github.com/Team-YeMax/web#шифрование) с поддержкой YeMax Android.

## Проверка орфографии

Зажмите **Shift** и щёлкните правой кнопкой мыши по подчёркнутому слову в поле сообщения. Откроется системное меню. Варианты исправления и возможность добавить слово в словарь зависят от WebView и установленных словарей. Обычный правый клик открывает меню MAX с форматированием.

## Скачать

Выберите файл для своей системы в [последнем релизе](https://github.com/Team-YeMax/desktop/releases/latest).

| Платформа | Установщик или приложение | Переносная версия | Системные компоненты |
| --- | --- | --- | --- |
| Windows x64 | EXE или MSI | ZIP | Microsoft Edge WebView2 |
| Linux x86_64 | DEB или AppImage | ZIP | GTK 3 и WebKitGTK 4.1 |
| macOS Intel и Apple Silicon | DMG | ZIP | Системный WebKit |

Переносную версию распакуйте целиком в постоянную папку до включения автозапуска. Сборки macOS не проходят нотариализацию Apple.

## Трей и запуск

Крестик скрывает окно. Чтобы открыть меню, нажмите правой кнопкой на значок YeMax в области уведомлений. На macOS нажмите значок в строке меню.

| Пункт меню | Действие |
| --- | --- |
| **Открыть YeMax** | Возвращает окно на экран. |
| **Скрыть в трей** | Оставляет приложение работать в фоне. |
| **Запускать с системой** | Запускает YeMax при входе текущего пользователя в систему. |
| **Запускать свёрнутым в трей** | Скрывает окно при каждом запуске. Снимите галочку, чтобы снова открывать окно сразу. |
| **Выход** | Полностью завершает процесс. |

На одного пользователя запускается один экземпляр YeMax. Повторный запуск завершается без уведомлений. Если приложение уже работает, выберите **Открыть YeMax** в трее. При первом запуске параметр `--show` позволяет один раз открыть окно вопреки настройке скрытого запуска.

На Linux для скрытого запуска нужны панель с поддержкой StatusNotifierItem и команда `gdbus`. Без них окно при запуске остаётся видимым, а крестик сворачивает его на панель задач.

### Если в Linux окно пустеет после загрузки

YeMax по умолчанию отключает отрисовку через DMA-BUF в WebKitGTK. Если окно по-прежнему пустое, полностью закройте приложение через «Выход» в трее и запустите `WEBKIT_DISABLE_COMPOSITING_MODE=1 yemax --show` из терминала. Для сравнения со стандартным режимом WebKitGTK используйте `WEBKIT_DISABLE_DMABUF_RENDERER=0 yemax --show` после полного выхода.

## Обновления

**Встроенное расширение** обновляется из «Йеменю». Нажмите **Обновить**, и приложение скачает `yemax-browser.zip` из [релизов Web](https://github.com/Team-YeMax/web/releases), проверит архив, установит расширение и перезапустится. Если проверка не пройдёт, сохранится прежняя версия.

**Само приложение** обновляется отдельно. Скачайте новый пакет из [релизов Desktop](https://github.com/Team-YeMax/desktop/releases).

## Сборка из исходников

### Что понадобится

Понадобятся Rust stable от 1.92 и инструменты сборки для вашей ОС. На Windows установите Visual Studio Build Tools с C++ и Windows SDK, на macOS — Xcode Command Line Tools. На Ubuntu 24.04 установите `build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev librsvg2-dev`.

### Команды

Выполните в Bash или Git Bash из общей папки проектов.

```bash
git clone https://github.com/Team-YeMax/desktop.git desktop
git clone https://github.com/Team-YeMax/web.git web/yemenyu
cd desktop
git -C ../web/yemenyu checkout --detach "$(tr -d '\r\n' < web-revision.txt)"
cargo test --locked
cargo build --release --locked
```

По умолчанию `build.rs` читает расширение из `../web/yemenyu`. Для другого расположения задайте абсолютный путь к папке с `manifest.json` в переменной `YEMAX_EXTENSION_DIR`. Результат сборки находится в `target/release/`.

[Инструкции по упаковке для каждой платформы](packaging/README.md)

### Как выходит релиз

Увеличьте версию в разделе `[package]` файла [Cargo.toml](Cargo.toml), например с `1.0.0` до `1.0.1`. Выполните `cargo check`, чтобы обновить `Cargo.lock`. Отправьте оба файла одним коммитом в `main` через GitHub Desktop.

[GitHub Actions](.github/workflows/build.yml) проверяет версию при каждом пуше в `main`. Если версия осталась прежней, сборка пропускается. При переходе на этот workflow первая проверка также подхватит текущую версию, если она ещё не опубликована.

После успешной сборки Windows, Linux и macOS GitHub создаёт тег вида `v1.0.1` на коммите сборки и публикует восемь файлов в Releases. Существующие теги и релизы сохраняются. Если сборка упала, повторите её через **Actions → Re-run jobs**. Теги вручную отправлять не нужно.

Чтобы обновить встроенную версию расширения, сначала отправьте коммит в [Web](https://github.com/Team-YeMax/web), затем укажите его полный идентификатор в [web-revision.txt](web-revision.txt). Для обычного обновления расширения достаточно выпустить релиз Web.

## Лицензия

[AGPL-3.0](LICENSE) © TeamYe
