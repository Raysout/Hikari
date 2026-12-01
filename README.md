# Hikari

Лёгкий кроссплатформенный аниме-плеер и каталог для **Windows** и **Android**, построенный на **Tauri v2**, **Rust**, **Svelte 5** и нативных видеодвижках (**`libmpv`** на Desktop и **Media3 `ExoPlayer`** на Android).

## Ключевые возможности

### Нативное воспроизведение без `<video>` в WebView
- **Windows (`libmpv`):** вывод видео через `tauri-plugin-libmpv` (`vo=gpu`) с аппаратным декодированием (`hwdec=auto-safe`), настраиваемым лимитом буфера в ОЗУ (`demuxer-max-bytes`, по умолчанию 64 МБ) и прозрачным HUD-оверлеем поверх видеоповерхности.
- **Android (`Media3 ExoPlayer`):** собственный Tauri-плагин `tauri-plugin-hikari-player` (`androidx.media3:media3-exoplayer` 1.4.1), рендерящий видео в `TextureView` под прозрачным WebView с аппаратным декодированием `MediaCodec`, поддержкой HLS/MP4, передачей HTTP-заголовков CDN (`Referer`, `User-Agent`), управлением `AudioFocus`, ориентацией экрана и яркостью.

### Умный плеер и режимы просмотра
- **Переключение на лету:** смена источника, озвучки и качества (`1080p` / `720p` / `480p` и др.) с сохранением текущей позиции воспроизведения, а также управление скоростью.
- **Пропуск опенинга/эндинга и авто-переход:** маркеры OP/ED на таймлайне (по таймкодам провайдера), кнопки пропуска, опциональный авто-пропуск опенинга, карточка следующей серии за 15 секунд до конца (или во время эндинга) и авто-переход по окончании серии.
- **Picture-in-Picture (PiP):**
  - **Windows:** компактное frameless-окно поверх всех окон (`480×270` с пропорциями `16:9` и изменением размера), настраиваемая прозрачность и режим **«Для игр» (Click-Through)** с пропуском кликов (`set_ignore_cursor_events`).
  - **Android:** системный PiP (`16:9`) с автоматическим скрытием HTML-оверлея.
- **Автосохранение прогресса:** позиция, номер серии, выбранный провайдер, озвучка и качество сохраняются каждые 6 секунд и при закрытии плеера в локальной SQLite-базе.

### Каталог и агрегатор источников
- **6 провайдеров контента** за общим контрактом `AnimeProvider`:
  - **AniLibria / AniLiberty** (`anilibria.top/api/v1`)
  - **YummyAnime** (`api.yani.tv`)
  - **AnimeVost** (`api.animevost.org/v1`)
  - **AnimeLib** (`api.lib.social/api`)
  - **AnimeGO** (`animego.org`)
  - **Kodik** (`kodik-api.com`, с поддержкой пользовательского токена и зеркала)
- **Два режима каталога:** прямой агрегатор включённых сайтов или каталог **Shikimori** (с автоматическим fallback на провайдеры при недоступности Shikimori).
- **Метаданные и постеры:** интеграция с **Shikimori API** и резервное разрешение обложек через **AniList GraphQL API** (с кэшированием в памяти и дисковым LRU-кэшем).
- **Удобная навигация:** блок «Продолжить просмотр», ротирующийся Hero-баннер, бесконечный скролл, быстрые фильтры (провайдеры, рейтинг `★ 8.0+`, сериалы, фильмы) и сортировка (популярные, рейтинг, новинки).

### Интеграции, офлайн-библиотека и интерфейс
- **Shikimori OAuth2:** авторизация по коду, хранение токенов локально в SQLite и синхронизация статусов/оценок списков («Смотрю», «В планах», «Просмотрено», «Отложено», «Брошено»).
- **Discord Rich Presence (Windows):** отображение текущего тайтла, серии, озвучки/провайдера, статуса паузы/таймкодов, постера (с fallback через AniList) и кнопки перехода на Shikimori; поддержка режима «Смотрит» / «Играет» и приватного режима скрытия названия. Настраивается через свой `Client ID` в разделе Настройки.
- **Офлайн-загрузки:** фоновая очередь загрузок в SQLite с лимитом одновременных задач; прямая загрузка MP4 и скачивание HLS (через `ffmpeg` с ремуксингом в `.mp4` либо встроенным Rust-загрузчиком сегментов в `.ts` при отсутствии `ffmpeg`). При наличии локального файла плеер автоматически открывает его без сети.
- **Локализация и темы:** полный интерфейс на **RU / EN**, отдельный выбор языка названий аниме, быстрый переключатель `RU / EN` в шапке и 5 цветовых акцентов (`Rose`, `Violet`, `Sky`, `Emerald`, `Amber`).

---

## Управление и горячие клавиши

### Плеер (Desktop)
| Действие | Горячая клавиша / жест |
| :--- | :--- |
| Пауза / воспроизведение | `Space` или двойной клик по видео |
| Перемотка `-5с` / `+5с` | `←` / `→` |
| Вкл./выкл. PiP | `P` |
| Закрыть список серий / выйти из PiP / закрыть плеер | `Esc` |

### Глобальные горячие клавиши (Windows, работают поверх игр)
| Действие | Комбинация |
| :--- | :--- |
| Переключить режим PiP | `Alt + Shift + P` |
| Вкл./выкл. Click-Through («Для игр») в PiP | `Alt + Shift + C` |
| Пауза / воспроизведение | `Alt + Shift + Space` |

### Жесты в плеере (Android)
- **Одиночный тап:** показать / скрыть интерфейс управления.
- **Двойной тап по левой / правой трети экрана:** перемотка `-10с` / `+10с`.
- **Вертикальный свайп по левой половине:** регулировка яркости.
- **Вертикальный свайп по правой половине:** регулировка громкости.

---

## Архитектура и структура проекта

```text
Hikari/
├── crates/
│   └── anime-core/                      # Платформо-независимое Rust-ядро
│       ├── migrations/
│       │   └── 0001_init.sql            # Схема SQLite (кэш, прогресс, избранное, загрузки, настройки)
│       └── src/
│           ├── cache/                   # Ограничение размера дискового кэша (150 MiB)
│           ├── catalog/                 # Клиенты Shikimori (API + OAuth2) и AniList (обложки)
│           ├── db/                      # Слой работы с SQLite (rusqlite + bundled)
│           ├── downloader/              # Очередь фоновых загрузок (MP4 / HLS через ffmpeg или native)
│           ├── providers/               # Trait AnimeProvider, агрегатор и адаптеры 6 провайдеров
│           ├── error.rs                 # Типы ошибок ядра
│           └── models.rs                # Общие модели данных
├── plugins/
│   └── tauri-plugin-hikari-player/      # Нативный плагин плеера для Android
│       ├── android/                     # Kotlin-реализация на Media3 ExoPlayer + PiP
│       ├── permissions/                 # Разрешения Tauri-плагина
│       └── src/lib.rs                   # Rust-мост для мобильных команд плагина
├── src-tauri/                           # Оболочка Tauri v2
│   ├── capabilities/                    # Права доступа (default.json, desktop.json)
│   ├── icons/                           # Иконки приложения (PNG, ICO, SVG)
│   ├── tauri.conf.json                  # Основная конфигурация Tauri (прозрачное frameless-окно)
│   ├── tauri.windows.conf.json          # Подключение бинарников из src-tauri/lib/ для Windows
│   └── src/
│       ├── commands.rs                  # Tauri IPC-команды для фронтенда
│       ├── desktop.rs                   # Windows PiP, Click-Through и глобальные хоткеи
│       ├── discord_rpc.rs               # Фоновый воркер Discord Rich Presence
│       └── lib.rs                       # Точка входа, инициализация AppState и плагинов
├── src/                                 # Интерфейс на Svelte 5 + TypeScript
│   ├── components/                      # CatalogView, DetailsModal, PlayerOverlay, DownloadsView, HistoryFavoritesView, SettingsView, TitleBar
│   ├── lib/                             # api.ts, player.ts, mpv.ts, discord.ts, i18n.ts, theme.ts, types.ts
│   ├── App.svelte                       # Корневой компонент и навигация
│   └── app.css                          # Глобальные стили и адаптивная вёрстка
├── Cargo.toml                           # Rust workspace (anime-core, tauri-plugin-hikari-player, src-tauri)
└── package.json                         # Скрипты Vite / Svelte / Tauri CLI
```

### Хранение данных
В директории данных приложения (`app_data_dir`) создаются:
- `hikari.db` — локальная SQLite-база (режим WAL) с таблицами `anime_cache`, `provider_mappings`, `watch_progress`, `favorites`, `downloads`, `providers_config`, `shikimori_auth`, `app_settings`.
- `cache/` — дисковый кэш (автоматически очищается при превышении 150 МБ).
- Настройки Discord RPC (`hikari.discordRpc`), акцентная тема (`hikari.accent`) и состояние боковой панели (`hikari.sidebarCollapsed`) хранятся в `localStorage` интерфейса.

---

## Сборка и запуск

### Предварительные требования
- **Node.js** 20+ и **npm**
- **Rust** (`rustup`, стабильный toolchain)
- **Windows:**
  - Для воспроизведения видео поместите `libmpv-2.dll` и `libmpv-wrapper.dll` в `src-tauri/lib/` (см. [tauri-plugin-libmpv](https://github.com/nini22P/tauri-plugin-libmpv); папка `src-tauri/lib/**/*` упаковывается в сборку через `src-tauri/tauri.windows.conf.json`).
  - Опционально: `ffmpeg.exe` в `PATH` (или в ресурсах `bin/ffmpeg.exe`) для ремуксинга HLS-загрузок в `.mp4`. Без `ffmpeg` HLS-потоки сохраняются встроенным загрузчиком в `.ts`.
- **Android:**
  - Android SDK (`ANDROID_HOME`), Android NDK (`NDK_HOME`), JDK 17/21 и Rust-таргет `aarch64-linux-android`.
  - При первой сборке инициализируйте Android-проект командой `npx tauri android init`.

### Команды разработки и сборки

```bash
# Установка зависимостей фронтенда
npm install

# Проверка типов TypeScript и Svelte
npm run check

# Тесты и линтер Rust workspace
cargo test --workspace
cargo clippy --workspace --all-targets

# Запуск dev-режима (Desktop / Windows)
npm run tauri dev

# Сборка релизного установщика Windows (.exe / .msi)
npm run tauri build

# Сборка релизного Android APK (aarch64)
npx tauri android build --apk -t aarch64
```

---

## Лицензия

Проект распространяется под лицензией [MIT](LICENSE).
