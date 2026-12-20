# YeMax Desktop

Приложение для [MAX Web](https://web.max.ru/) под Windows, Linux и macOS. Оно открывает MAX в развёрнутом окне со стандартными кнопками управления. Встроенное [расширение YeMax](https://github.com/Team-YeMax/web) добавляет панель настроек, фильтрацию рекламы и локальный архив сообщений.

## Установка

Выберите файл в [релизах приложения](https://github.com/Team-YeMax/desktop/releases).

| Система | Установка | Переносная версия |
| --- | --- | --- |
| Windows x64 | EXE или MSI | ZIP |
| Linux x86_64 | DEB или AppImage | ZIP |
| macOS Intel и Apple Silicon | DMG | ZIP |

Распакуйте переносную версию целиком перед запуском. Windows использует Microsoft Edge WebView2, Linux — GTK 3 и WebKitGTK 4.1, macOS — системный WebKit. Сборки для macOS не проходят нотариализацию Apple.

## Обновления

Приложение проверяет [релизы расширения](https://github.com/Team-YeMax/web/releases). Кнопка «Обновить» скачивает только **yemax-browser.zip** из последнего релиза, проверяет содержимое, устанавливает новую версию в пользовательский каталог и перезапускает приложение. До успешной проверки сохраняется предыдущая версия.

Для обновления самой оболочки Rust скачайте новый пакет из релизов Desktop. У приложения и расширения независимые номера версий.

## Сборка из исходников

Понадобятся Rust stable от 1.92 и инструменты сборки для вашей ОС. На Windows установите Visual Studio Build Tools с C++ и Windows SDK, на macOS — Xcode Command Line Tools. На Ubuntu 24.04 установите `build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev librsvg2-dev`.

Команды для Bash или Git Bash из общей папки проектов

```bash
git clone https://github.com/Team-YeMax/desktop.git desktop
git clone https://github.com/Team-YeMax/web.git web/yemenyu
cd desktop
git -C ../web/yemenyu checkout --detach "$(tr -d '\r\n' < web-revision.txt)"
cargo test --locked
cargo build --release --locked
```

По умолчанию `build.rs` читает расширение из `../web/yemenyu`. Для другого расположения задайте абсолютный путь к папке с `manifest.json` в переменной `YEMAX_EXTENSION_DIR`. Результат сборки находится в `target/release/`.

## Выпуск

[GitHub Actions](.github/workflows/build.yml) собирает восемь пакетов при отправке изменений в main, при открытии pull request в main и при ручном запуске. После успешной сборки при пуше в `main` Actions автоматически создаёт тег по версии из `Cargo.toml` и публикует все восемь файлов в Releases. Если релиз уже существует, его файлы сохраняются. Для следующего выпуска увеличьте версию в `Cargo.toml` и обновите `Cargo.lock`.

Сборка использует коммит расширения из [web-revision.txt](web-revision.txt). Чтобы включить новую встроенную версию, сначала отправьте коммит в web, затем обновите этот файл полным идентификатором коммита. Для обычного обновления расширения достаточно выпустить релиз в web.

[Локальная упаковка](packaging/README.md) · [Лицензия MIT](LICENSE)
