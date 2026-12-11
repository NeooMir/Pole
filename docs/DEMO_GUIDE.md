# Демонстрационная записка к защите проекта «Pole» (v1.4.0)

> Нативная образовательная среда программирования и виртуальная машина КуМир с поддержкой Python, Jupyter (`.ipynb`), визуальных блоков, плагинов (IPC/SDK) и кроссплатформенной дистрибуцией (Linux x86_64, ARM64 / Nintendo Switch, Windows).

---

## 1. Паспорт проекта

| Параметр | Значение |
|---|---|
| **Название** | **Pole** («Поле» / NeoMir) |
| **Версия** | `1.4.0` (MIT License) |
| **Основной репозиторий** | https://github.com/NeooMir/Pole |
| **Экосистема SDK и плагинов** | Python SDK [`NeooMir/PyPole`](https://github.com/NeooMir/PyPole) (`v1.1.0`), Rust SDK (`crates/pole-plugin-api`), [`example-plugin`](https://github.com/NeooMir/example-plugin), [`rust-example-plugin`](https://github.com/NeooMir/rust-example-plugin) |
| **Технологический стек** | **Rust** (Edition 2024), **GTK4** (`v4_14`), **Libadwaita** (`v1_5`), **Python 3** (IPC), **Meson + Ninja** |
| **Объём кодовой базы** | ~17 580 строк кода (Rust-ядро + `pole-plugin-api` + `PyPole`) |
| **Тестирование** | **31** unit-тест Rust + **6** unit-тестов Python + валидация `.desktop` / AppStream (`meson test`) |
| **Платформы и форматы** | Linux `x86_64` (RPM/Copr, DEB, Flatpak, Snap, AppImage), Linux `ARM64` / Nintendo Switch Switchroot L4T (`.deb`, `.rpm`, `.AppImage`, `.snap`, `.tar.gz`), Windows (`clang`/`lld`) |

---

## 2. Актуальность и цель проекта

Классическая учебная среда **КуМир** написана на устаревшем стеке (Qt4/C++), тяжело адаптируется под современные Wayland/GTK4-системы, не имеет встроенной интеграции с Python/Jupyter и современного API расширений.

**Цель проекта Pole** — создать лёгкую, быструю и безопасную нативную замену на **Rust + GTK4/Libadwaita**, сохраняющую 100% совместимость со школьной программой информатики (ОГЭ 15.1, ЕГЭ 6) и одновременно открывающую путь к современным инструментам: Python 3, Jupyter Notebook (`.ipynb`), визуальному блочному программированию и плагинам через IPC.

### Сравнение с классическим КуМиром

| Критерий | Классический КуМир | Pole (`v1.4.0`) |
|---|---|---|
| Ядро и безопасность памяти | C++ / Qt4 | **Rust (Edition 2024)** — без GC и утечек памяти |
| Графический интерфейс | Устаревший виджетный UI | Нативный **GTK4 + Libadwaita** (темы, Wayland, HiDPI) |
| Исполнители | Робот, Черепаха и др. | **Робот** (с пресетами ОГЭ/лабиринтов) + **Черепаха** |
| Визуальное программирование | Отсутствует | **Scratch-конструктор блоков** с двусторонней синхронизацией |
| Python и Jupyter | Нет | Встроенный изолированный **Python 3** + запуск **`.ipynb`** |
| Навигация и скорость ввода | Обычный редактор | **Vim-режим**, настраиваемые шорткаты сниппетов (без `Alt`) |
| Расширяемость | Закрытая архитектура | **Плагины (`.plug`) через Unix Socket IPC** на Rust и Python + API кейбиндингов |
| Дистрибуция | Ручная / устаревшие пакеты | RPM (Copr), DEB, Flatpak, Snap, AppImage + **ARM64 / Nintendo Switch** |

---

## 3. Архитектура системы

```mermaid
flowchart LR
    UI["GTK4 / Libadwaita UI (src/ui/)"] --> Editor["Редактор + Vim + Маргиналии"]
    UI --> Blocks["Визуальные блоки (blocks_view.rs)"]
    UI --> Field["Поле Робота & Холст Черепахи"]
    Editor --> Lang["КуМир: Лексер → Парсер → AST → VM (src/lang/)"]
    Editor --> PyRT["Python / Jupyter Runtime (python_runtime.rs)"]
    Lang --> Field
    PyRT -->|Unix Domain Socket IPC| IPC["Plugin & IPC Engine (src/plugins/)"]
    Ext["Внешние плагины (.plug) / PyCharm / VS Code"] -->|Unix Socket JSON| IPC
    IPC --> Field
    IPC --> UI
```

### Основные подсистемы
1. **Языковой движок КуМир (`src/lang/`):**
   - `token.rs` → `ast.rs` → `parser.rs` → `vm.rs`.
   - Поддержка типизированных массивов (`целтаб`, `вещтаб`, `логтаб`, `симтаб`, `литтаб`) с многомерной индексацией.
   - Параметры подпрограмм (`арг`, `рез`, `аргрез`, `знач`), контракты (`дано`, `надо`, `утв`), ветвления (`выбор`/`при`/`иначе`/`все`), циклы (`нц`/`пока`/`для`/`кц`), `выход`.
   - Пошаговое выполнение с возвратом телеметрии для **маргиналий** (живые значения переменных и условий справа от кода).
2. **Исполнители (`src/robot.rs`, `src/ui/field_view.rs`, `src/ui/turtle_view.rs`):**
   - **Робот:** сетка с изменяемыми стенами, закраской, откат шага (`шаг назад`), детектор столкновений, готовые пресеты (коридоры, лестницы, лабиринты).
   - **Черепаха:** векторный холст с углами, пером (`опустить/поднять хвост`), историей шагов.
3. **Python и Jupyter (`.py` / `.ipynb`) (`src/lang/python_runtime.rs`, `python/pypole/`):**
   - Изолированный запуск (`PYTHONNOUSERSITE=1`, встроенный fallback `pypole`), извлечение кодовых ячеек из формата `nbformat 4` (`.ipynb`).
   - Двуязычный API: английский (`robot.right()`, `turtle.forward()`) и русский (`робот.вправо()`, `черепаха.вперёд()`).
4. **Система плагинов и горячих клавиш (`src/plugins/`, `src/ui/keybindings.rs`):**
   - Загрузка локальных и архивных `.plug` плагинов (Rust и Python).
   - Протокол JSON over Unix Domain Socket (`crates/pole-plugin-api` и `PyPole`).
   - Регистрация шорткатов плагинами как декларативно (`plugin.json`), так и динамически по IPC (`register_keybinding`, `poll_keybinding_events`), плюс настраиваемые сочетания вставки шаблонов КуМира/Python с нормализацией RU/EN-раскладки.
5. **Кроссплатформенная сборка (`meson.build`, `src/meson.build`, `packaging/`):**
   - Основная система сборки — **Meson + Ninja**, делегирующая компиляцию Rust в `build-aux/cargo.sh` (поддержка `cargo` и `cargo-zigbuild`).
   - Кросс-компиляция под **ARM64 / Nintendo Switch (Switchroot L4T)** с таргетом `aarch64-unknown-linux-gnu.2.35` (`cortex-a57`, `GLIBC_2.34`, `GSK_RENDERER=gl`).

---

## 4. Сценарий живой демонстрации (пошагово, ~5 минут)

### Шаг 1. Запуск и экран приветствия (30 сек)
- Запустите Pole (`./_build/src/pole` или установленный пакет).
- Покажите **Welcome View** (`src/ui/welcome_view.rs`): выбор типа проекта (*КуМир — Робот*, *Python — Робот*, *Python — Черепаха*, *Jupyter Notebook `*.ipynb`*), переключение языка **RU/EN** и тем оформления.

### Шаг 2. Классический КуМир + Робот + Маргиналии + Блоки (1.5 мин)
- Вставьте базовую программу с помощью горячих клавиш вставки команд (настраиваются в *Настройки → Горячие клавиши*, работают без `Alt` в любой раскладке!).
- Переключите **визуальные блоки** (Scratch-режим) и покажите, как текстовый код и блоки синхронизируются.
- Запустите программу пошагово (`Шаг` / `Выполнить`): обратите внимание комиссии на **маргиналии** в редакторе и подсветку текущей строки.

### Шаг 3. Python (`.py`) — Исполнители через IPC (1 мин)
Откройте готовые файлы из [`examples/`](../examples/):
- [`examples/showcase_robot_maze.py`](../examples/showcase_robot_maze.py) — Робот проходит всё поле «змейкой», проверяет сенсоры стен (`free_right`, `free_down`, `free_left`) и закрашивает шахматный узор.
- [`examples/showcase_turtle_art.py`](../examples/showcase_turtle_art.py) — Черепаха рисует мандалу из 12 шестиугольников и 8-лучевую звезду.
- [`examples/showcase_russian_api.py`](../examples/showcase_russian_api.py) — демонстрация **русскоязычного Python API** (`робот.вправо()`, `черепаха.вперёд()`, `печать_в_поле()`).

### Шаг 4. Jupyter Notebook (`.ipynb`) (1 мин)
Откройте и запустите:
- [`examples/pole_full_showcase.ipynb`](../examples/pole_full_showcase.ipynb) — единый блокнот, в котором последовательно работают и **Робот** (обход периметра), и **Черепаха** (цветок из восьмиугольников + спираль).
- [`examples/oge_robot_russia.ipynb`](../examples/oge_robot_russia.ipynb) — учебный блокнот для заданий формата ОГЭ/ЕГЭ на русском Python API.

### Шаг 5. Плагины, SDK и кроссплатформенность (1 мин)
- Откройте настройки плагинов и покажите встроенный/внешний плагин (`.plug`), зарегистрированные плагином горячие клавиши и окно встроенной документации (`docs_window.rs`).
- Покажите релиз [v1.4.0 на GitHub](https://github.com/NeooMir/Pole/releases/tag/v1.4.0): 10 готовых сборок (RPM, DEB, Flatpak, Snap, AppImage для `x86_64` и `ARM64` под **Nintendo Switch Switchroot L4T Linux**), плюс отдельные SDK-репозитории `PyPole`, `example-plugin` и `rust-example-plugin`.

---

## 5. Типовые вопросы комиссии и готовые ответы

1. **Зачем переписывать КуМир на Rust, если есть оригинал на C++/Qt?**
   - Оригинал застрял на Qt4, не развивается под современные Wayland/GTK4-системы и не имеет интеграции с Python/Jupyter и безопасного API плагинов. Rust гарантирует безопасность памяти, быстрый старт и низкое потребление ресурсов без WebView/Electron.

2. **Как Python и внешние IDE взаимодействуют с полем Робота и Черепахи?**
   - Внутри Pole поднимается локальный **Unix Domain Socket** сервер (`src/plugins/ipc.rs`), принимающий JSON-команды. Библиотека `PyPole` (`neoomir-pypole`) или любой плагин отправляет команды (`move_right`, `paint`, `turtle_forward`, `register_keybinding`) и сразу получает актуальное состояние поля/холста.

3. **Как работают `.ipynb` файлы без тяжёлого сервера Jupyter?**
   - При запуске `.ipynb` встроенный парсер (`PythonRuntime::extract_code_from_ipynb`) извлекает все `code`-ячейки стандарта `nbformat 4`, объединяет их и запускает в изолированном Python-процессе с проброшенным `pole`/`pypole` окружением.

4. **Как удалось собрать приложение под Nintendo Switch (`ARM64`)?**
   - Приложение работает на Switch под **Switchroot L4T Linux** (Ubuntu/Fedora/Arch ARM). С помощью Meson cross-файла (`packaging/cross-aarch64-switch.meson`) и `cargo-zigbuild` с таргетом `aarch64-unknown-linux-gnu.2.35` (Cortex-A57, линковка с ARM64 sysroot) собираются нативные `aarch64` пакеты (`.deb`, `.rpm`, `.AppImage`, `.snap`, `.tar.gz`), а в лаунчерах по умолчанию задан `GSK_RENDERER=gl` для корректной работы GPU Tegra X1.

5. **Как проверяется корректность языка и интерфейсов?**
   - В проекте написано **31** unit-тест на Rust (лексер, парсер, массивы, функции, контракты, циклы, Робот, Черепаха, `.ipynb`, кейбиндинги, IPC/плагины) и **6** unit-тестов на Python, а также валидация `.desktop` и AppStream метаданных через `meson test`.

---

## 6. Быстрая шпаргалка команд на защите

```bash
# Сборка и запуск из исходников (Meson)
meson setup _build --buildtype=release
meson compile -C _build
meson test -C _build
./_build/src/pole

# Кросс-сборка всех 5 пакетов под ARM64 / Nintendo Switch
./packaging/build-switch-arm64.sh

# Прямая сборка под x86_64 (RPM / DEB / AppImage / Snap / Flatpak)
./packaging/build-all.sh
```
