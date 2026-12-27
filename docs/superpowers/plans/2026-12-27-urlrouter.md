# URL Router Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** программа, которая открывает каждую ссылку в браузере по правилам, а без аргументов показывает GTK4-редактор браузеров и правил.

**Architecture:** библиотека с логикой без GTK (шаблоны, настройки, выбор и запуск браузера) и тонкий `main.rs`: есть аргументы → маршрутизация, нет → UI. UI меняет данные только через `State`, который сразу сохраняет файл. GTK инициализируется только в режиме UI.

**Tech Stack:** Rust 2024, gtk4 0.11, libadwaita 0.9, gio 0.22, gio-unix 0.22, serde 1, toml 1, url 2, regex 1, shell-words 1, tempfile 3.

**Spec:** `docs/superpowers/specs/2026-12-27-urlrouter-design.md`

## Global Constraints

- ID приложения `dev.urlrouter.UrlRouter`, его `.desktop`: `dev.urlrouter.UrlRouter.desktop`.
- Настройки: `$XDG_CONFIG_HOME/urlrouter/config.toml`, иначе `~/.config/urlrouter/config.toml`.
- Язык по умолчанию English независимо от системы; русский выбирается в меню. Все видимые строки идут через `i18n`.
- Команды запускаются без shell. `urlrouter`, `xdg-open`, `gio open` запрещены как команда браузера.
- Режим маршрутизации не вызывает `gtk::init`/`adw::init`.
- Тесты не трогают настоящие настройки: `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_DATA_DIRS` указывают во временную папку.
- Коммиты заканчиваются строкой `Co-Authored-By`, которую задаёт среда. Push только по просьбе пользователя.

## Review Focus

1. Шаблон, вставленный из адресной строки (`https://github.com/my-org/*`): схема отбрасывается, правило работает (Task 1).
2. `github.com/my-org/*` и ссылка `https://github.com/my-org` без слеша: совпадает (Task 1).
3. Кириллический домен или путь в шаблоне: совпадает со ссылкой в punycode и percent-encoding (Task 1).
4. `config.toml` является символической ссылкой (dotfiles): сохранение меняет целевой файл, ссылка остаётся (Task 2).
5. Аргумент, начинающийся с `-`, не попадает браузеру как опция: ошибка и код 2 (Task 4).

## Files

| Файл | Ответственность |
|---|---|
| `src/main.rs` | выбор режима |
| `src/lib.rs` | объявления модулей, `APP_ID` |
| `src/pattern.rs` | разбор и сравнение шаблонов |
| `src/config.rs` | структура, чтение и запись настроек |
| `src/router.rs` | выбор правила (чистая функция) |
| `src/browsers.rs` | поиск, разбор команд, запуск браузеров |
| `src/system.rs` | системный браузер по умолчанию |
| `src/notify.rs` | уведомления через D-Bus |
| `src/i18n.rs` | строки en/ru |
| `src/route.rs` | режим маршрутизации с запасными вариантами |
| `src/state.rs` | операции UI над настройками |
| `src/ui/{mod,window,browsers_page,browser_dialog,rules_page,rule_dialog}.rs` | интерфейс |
| `tests/route.rs`, `tests/system.rs` | проверки готовой программы и системного браузера |
| `data/`, `install.sh`, `README.md` | установка |

---

### Task 1: Каркас и шаблоны

**Files:** Create `Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/pattern.rs` (тесты внутри).

**Interfaces — Produces:**
- `pub const APP_ID: &str = "dev.urlrouter.UrlRouter"`
- `pub enum PatternError { Empty, BadHost, BadRegex(String) }`
- `Pattern::parse(&str) -> Result<Pattern, PatternError>`, `Pattern::matches(&self, &url::Url) -> bool`

- [ ] **Step 1:** создать crate `urlrouter` (edition 2024) с зависимостями из Tech Stack; gtk4 с feature `v4_20`, libadwaita с `v1_6`.
- [ ] **Step 2: тесты.** Помощник `m(pattern, url) -> bool`.

```rust
#[test] fn host() {
    assert!(m("example.com", "https://example.com/a?b=1"));
    assert!(m("example.com", "http://WWW.Example.com/"));
    assert!(!m("example.com", "https://mail.example.com/"));
    assert!(!m("example.com", "https://notexample.com/"));
    assert!(!m("company.com", "https://company.com@evil.com/"));
}
#[test] fn subdomains() {
    assert!(m("*.example.com", "https://example.com/"));
    assert!(m("*.example.com", "https://a.b.example.com/x"));
    assert!(!m("*.example.com", "https://badexample.com/"));
}
#[test] fn path() {
    assert!(m("github.com/my-org/*", "https://github.com/my-org/repo?tab=1"));
    assert!(m("github.com/my-org/*", "https://github.com/my-org"));
    assert!(!m("github.com/my-org/*", "https://github.com/my-org-2/x"));
    assert!(!m("github.com/a", "https://github.com/a/b"));
    assert!(m("example.com/", "https://example.com/any"));
}
#[test] fn port() {
    assert!(m("localhost", "http://localhost:3000/"));
    assert!(m("localhost:3000", "http://localhost:3000/"));
    assert!(!m("localhost:3000", "http://localhost:8080/"));
}
#[test] fn pasted_and_unicode() {
    assert!(m("https://github.com/my-org/*", "http://github.com/my-org/x"));
    assert!(m("*.пример.рф", "https://xn--e1afmkfd.xn--p1ai/"));
    assert!(m("ru.wikipedia.org/wiki/Ссылка", "https://ru.wikipedia.org/wiki/%D0%A1%D1%81%D1%8B%D0%BB%D0%BA%D0%B0"));
}
#[test] fn regex_and_errors() {
    assert!(m(r"re:^https://.*\.pdf$", "https://x.org/a.pdf"));
    assert!(matches!(Pattern::parse("  "), Err(PatternError::Empty)));
    assert!(matches!(Pattern::parse("re:("), Err(PatternError::BadRegex(_))));
    assert!(matches!(Pattern::parse("foo bar"), Err(PatternError::BadHost)));
}
```

- [ ] **Step 3:** `cargo test pattern` → ошибка компиляции, `Pattern` не определён.
- [ ] **Step 4:** реализовать. Хост нормализовать через `url::Host::parse` (после снятия `*.`), путь через `Url::parse("http://x" + path)`. Glob переводить в якорный regex, экранируя всё, кроме `*`. Путь сравнивать с `path?query` без фрагмента, regex со всей ссылкой.
- [ ] **Step 5:** `cargo test pattern` → PASS.
- [ ] **Step 6:** commit `Add URL pattern matching`.

### Task 2: Настройки

**Files:** Create `src/config.rs`.

**Interfaces — Produces:**

```rust
pub enum Language { En, Ru }                      // serde "en" / "ru", Default = En
pub struct CustomBrowser { pub id: String, pub name: String, pub command: String, pub icon: String }
pub struct Rule { pub name: String, pub enabled: bool, pub patterns: Vec<String>, pub browser: String }
pub struct Config { pub language: Language, pub default_browser: Option<String>,
    pub previous_system_browser: Option<String>, pub browsers: Vec<CustomBrowser>, pub rules: Vec<Rule> }
pub enum ConfigError { Io(std::io::Error), Parse(String) }
pub fn default_path() -> PathBuf
impl Config { pub fn load(&Path) -> Result<Config, ConfigError>; pub fn save(&self, &Path) -> Result<(), ConfigError> }
```

Ключи TOML как в спецификации: `browser`, `rule`, `match`. Все поля `Config` необязательны, `enabled` по умолчанию `true`. Все типы: `Clone, Debug, PartialEq`.

- [ ] **Step 1: тесты:** `loads_spec_example` (TOML из спецификации, проверить каждое поле); `missing_file_is_default`; `broken_file_is_parse_error` (`"rule = ["`); `round_trip` (save, load, равенство, папка создаётся сама); `save_keeps_symlink` (после save путь остаётся symlink, целевой файл изменён); `enabled_defaults_to_true`.
- [ ] **Step 2:** `cargo test config` → FAIL.
- [ ] **Step 3:** реализовать. Перед записью раскрыть symlink через `canonicalize`, временный файл создать в папке цели (`tempfile::NamedTempFile::new_in`), затем `persist`.
- [ ] **Step 4:** `cargo test config` → PASS. Commit `Add configuration file support`.

### Task 3: Выбор и запуск браузера

**Files:** Create `src/router.rs`, `src/browsers.rs`.

**Interfaces — Consumes:** `Pattern`, `Config`, `Rule`. **Produces:**

```rust
// router.rs
pub struct Decision { pub rule: Option<usize>, pub browser: Option<String> } // None: браузер по умолчанию не задан
pub fn decide(config: &Config, url: &Url) -> Decision
// browsers.rs
pub enum Kind { System, Custom { command: String } }
pub struct Browser { pub id: String, pub name: String, pub icon: String, pub kind: Kind }
pub enum CommandError { Empty, Syntax, Loop }
pub fn parse_command(command: &str) -> Result<Vec<String>, CommandError>
pub fn build_argv(command: &str, url: &str) -> Result<Vec<String>, CommandError>
pub fn installed() -> Vec<Browser>
pub fn all(config: &Config) -> Vec<Browser>            // installed, затем свои
pub fn resolve(config: &Config, id: &str) -> Option<Browser>
pub fn launch(browser: &Browser, url: &str) -> Result<(), String>
```

- [ ] **Step 1: тесты router:** первое совпавшее правило побеждает; выключенное пропускается; нет совпадений → `rule: None` и `default_browser`; ошибочный шаблон не мешает остальным шаблонам и правилам.
- [ ] **Step 2: тесты browsers:**

```rust
assert_eq!(build_argv("chrome --profile-directory='My Work' %u", "https://a/?x=1&y=$(id)").unwrap(),
           ["chrome", "--profile-directory=My Work", "https://a/?x=1&y=$(id)"]);
assert_eq!(build_argv("firefox", "https://a/").unwrap(), ["firefox", "https://a/"]);
assert_eq!(build_argv("app --url=%u", "https://a/").unwrap(), ["app", "--url=https://a/"]);
for c in ["xdg-open %u", "/usr/bin/xdg-open", "gio open %u", "/home/me/.local/bin/urlrouter %u"] {
    assert!(matches!(parse_command(c), Err(CommandError::Loop)));
}
assert!(matches!(parse_command(""), Err(CommandError::Empty)));
assert!(matches!(parse_command("a 'b"), Err(CommandError::Syntax)));
```

  Также: `resolve` возвращает `None` для `dev.urlrouter.UrlRouter.desktop`.
- [ ] **Step 3:** `cargo test` → FAIL.
- [ ] **Step 4:** реализовать.
  - `installed()`: `gio::AppInfo::all()` с типом `x-scheme-handler/https`, без `NoDisplay` и без `APP_ID`, сортировка по имени.
  - `resolve()` не сканирует систему: свои браузеры из настроек, системные через `DesktopAppInfo::new(id)`.
  - Системный запуск: `launch_uris`, затем `flush_sync` на сессионной шине, иначе запуск через D-Bus может потеряться при выходе. Окружение, включая `XDG_ACTIVATION_TOKEN`, наследуется.
  - Свой: `std::process::Command`, `process_group(0)`, stdio в null, без ожидания.
- [ ] **Step 5:** `cargo test` → PASS. Commit `Add rule evaluation and browser launching`.

### Task 4: Режим маршрутизации

**Files:** Create `src/i18n.rs`, `src/notify.rs`, `src/system.rs`, `src/route.rs`, `tests/route.rs`, `tests/system.rs`. Modify `src/main.rs`.

**Interfaces — Produces:**

```rust
// i18n.rs: match по (Language, Msg) без ветки `_`, поэтому пропущенный перевод не компилируется
pub enum Msg { /* по варианту на строку, пополняется следующими задачами */ }
pub fn tr(lang: Language, msg: Msg) -> &'static str
// notify.rs
pub fn send(title: &str, body: &str)          // org.freedesktop.Notifications через gio; всегда дублирует в stderr
// system.rs
pub fn current() -> Option<String>            // id обработчика x-scheme-handler/https
pub fn is_default() -> bool
pub fn set_default(id: &str) -> Result<(), String>   // http и https
// route.rs
pub fn run(args: &[String]) -> ExitCode
```

Правила разбора аргументов: `--help` и `--version` печатают текст; другой аргумент с `-` в начале → сообщение в stderr и код 2; пустые отбрасываются; http/https идёт в `decide`; несуществующий файл вида `example.com/x` трактуется как `https://example.com/x`; остальное через `gio::File::for_commandline_arg` превращается в URI и идёт в браузер по умолчанию.

- [ ] **Step 1: `tests/route.rs`.** Помощник создаёт временные XDG-папки, скрипт `fake.sh`, дописывающий `имя аргументы` в журнал, и `.desktop` для браузеров `a` и `b`, затем запускает `env!("CARGO_BIN_EXE_urlrouter")` с пустым `DBUS_SESSION_BUS_ADDRESS` и ждёт журнал до 5 с. Тесты:
  - `matching_rule_opens_its_browser`; `no_match_opens_default`; `custom_browser_gets_url`
  - `two_urls_are_routed_separately`
  - `missing_rule_browser_falls_back_to_default` (причина в stderr)
  - `broken_config_opens_first_installed` (stderr; файл не изменён)
  - `no_browsers_reports_url` (stderr содержит ссылку, код 1)
  - `option_like_argument_is_rejected` (`--incognito`: код 2, журнал пуст)
  - `bare_domain_is_https`; `local_file_goes_to_default`
- [ ] **Step 2: `tests/system.rs`** (отдельный процесс, один тест, XDG выставляется до первого вызова gio): `set_default("a.desktop")` → `current() == Some("a.desktop")`, `!is_default()`.
- [ ] **Step 3:** `cargo test` → FAIL.
- [ ] **Step 4:** реализовать. Порядок попыток: браузер правила → `default_browser` → `installed()` по порядку; id не повторяются. Уведомление отправляется, если сработал не первый вариант или настройки повреждены. Если `default_browser` не задан, первый найденный браузер используется без уведомления.
- [ ] **Step 5:** `cargo test` → PASS. Commit `Add routing mode with fallbacks`.

### Task 5: Операции интерфейса над настройками

**Files:** Create `src/state.rs`.

**Interfaces — Produces:** `State { pub config: Config, .. }` и методы; каждый изменяющий сохраняет файл, а при ошибке записи возвращает `config` к прежнему значению.

```rust
pub fn open(path: PathBuf) -> Result<State, ConfigError>
pub fn reset_broken(path: &Path) -> Result<State, ConfigError>   // копия в config.toml.bak-<unix time>
pub fn init_default_browser(&mut self, current: Option<&str>, installed: &[Browser]) -> Result<(), ConfigError>
pub fn set_default_browser(&mut self, id: &str) -> Result<(), ConfigError>
pub fn remember_system_browser(&mut self, id: &str) -> Result<(), ConfigError>
pub fn set_language(&mut self, lang: Language) -> Result<(), ConfigError>
pub fn save_browser(&mut self, id: Option<&str>, name: &str, command: &str, icon: &str) -> Result<String, ConfigError>
pub fn delete_browser(&mut self, id: &str) -> Result<(), ConfigError>
pub fn rules_using(&self, id: &str) -> usize
pub fn save_rule(&mut self, index: Option<usize>, rule: Rule) -> Result<(), ConfigError>
pub fn delete_rule(&mut self, index: usize) -> Result<(), ConfigError>
pub fn move_rule(&mut self, from: usize, to: usize) -> Result<(), ConfigError>   // to: итоговая позиция
pub fn set_rule_enabled(&mut self, index: usize, enabled: bool) -> Result<(), ConfigError>
```

- [ ] **Step 1: тесты:**
  - `move_rule`: `[a,b,c]`, 0→2 даёт `[b,c,a]`; 2→0 даёт `[c,a,b]`; файл содержит новый порядок
  - `new_browser_id_is_never_reused`: id вида `custom-N`, где N больше всех упомянутых в браузерах, правилах и `default_browser`. Иначе новый браузер подхватит правила удалённого
  - `deleting_default_browser_clears_default`, правила при этом не меняются
  - `init_default_browser`: текущий системный, если он есть в списке, иначе первый; уже заданный не меняется
  - `remember_system_browser` игнорирует `dev.urlrouter.UrlRouter.desktop`
  - `failed_save_rolls_back` (вместо папки настроек обычный файл)
  - `reset_broken_keeps_copy`
- [ ] **Step 2:** `cargo test state` → FAIL. **Step 3:** реализовать. **Step 4:** → PASS.
- [ ] **Step 5:** commit `Add settings operations for the UI`.

### Task 6: Окно и вкладка Browsers

**Files:** Create `src/ui/{mod,window,browsers_page,browser_dialog}.rs`. Modify `src/main.rs`, `src/i18n.rs`.

**Interfaces — Consumes:** `State`, `browsers`, `system`, `tr`. **Produces:** `ui::run() -> ExitCode`; `ui::Ctx` (клонируемый: `Rc<RefCell<State>>`, окно, `toast(&str)`, `refresh()`); `browsers_page::build(&Ctx) -> gtk::Widget`.

- [ ] **Step 1:** `ui::run`: `adw::Application` с `APP_ID`, запуск с пустым списком аргументов, повторный запуск показывает то же окно.
- [ ] **Step 2:** окно: `adw::ViewStack` + `adw::ViewSwitcher` (Browsers, Rules), меню ☰: язык (English / Русский), «вернуть прежний системный браузер» (активно, если он запомнен и URL Router сейчас системный), о программе. Смена языка перестраивает содержимое сразу и оставляет ту же вкладку.
- [ ] **Step 3:** повреждённый файл: `adw::StatusPage` с текстом ошибки, кнопки Open file и Start over (`reset_broken`).
- [ ] **Step 4:** вкладка: `adw::Banner` с кнопкой Set (`remember_system_browser(current)`, затем `set_default`), список `adw::ActionRow` с радиокнопкой, иконкой и названием; у своих браузеров кнопки правки и удаления; кнопка Add browser. Если `.desktop` не установлен, Set показывает ошибку в toast.
- [ ] **Step 5:** диалог браузера: name, command, icon. Ошибка `CommandError` показывается у поля, Save неактивна при пустом имени или ошибке. Удаление занятого браузера подтверждается через `adw::AlertDialog` с `rules_using`.
- [ ] **Step 6: проверка.** `cargo test && cargo clippy -- -D warnings` без ошибок. Запустить с временным `XDG_CONFIG_HOME`: видны Firefox, Chrome (один раз) и Edge с иконками; добавить, изменить, удалить браузер; переключить язык; испортить файл и проверить Start over. Кнопку Set здесь не нажимать.
- [ ] **Step 7:** commit `Add main window and browsers page`.

### Task 7: Вкладка Rules

**Files:** Create `src/ui/{rules_page,rule_dialog}.rs`. Modify `src/ui/window.rs`, `src/i18n.rs`.

**Interfaces — Produces:** `rules_page::build(&Ctx) -> gtk::Widget`; чистые функции `preview(patterns: &[String]) -> String` и `check_patterns(text: &str) -> Vec<(usize, PatternError)>` (номер строки с нуля, пустые строки пропускаются).

- [ ] **Step 1: тесты:** `preview(["a.com","b.com"]) == "a.com, b.com"`; `check_patterns("a.com\n\nre:(")` содержит одну ошибку со строкой 2.
- [ ] **Step 2:** `cargo test rules_page` → FAIL, реализовать функции → PASS.
- [ ] **Step 3:** строка списка: ручка, имя, превью с многоточием, иконка браузера, `gtk::CheckButton` enabled. Удалённый браузер: значок предупреждения и подсказка «Browser not found». Выключенное правило приглушено.
- [ ] **Step 4:** порядок: `gtk::DragSource`/`gtk::DropTarget`, с клавиатуры Alt+↑ и Alt+↓; фокус остаётся на перемещённой строке.
- [ ] **Step 5:** диалог: name, шаблоны по одному на строку с краткой подсказкой синтаксиса, выбор браузера, Delete. Ошибочные строки подчёркнуты; Save неактивна при пустом имени, отсутствии шаблонов или ошибке. Правило с удалённым браузером не переназначается само: выбор пуст, пока пользователь не укажет браузер.
- [ ] **Step 6:** поле проверки ссылки: через `router::decide` показывает имя правила и браузер, при отсутствии совпадений браузер по умолчанию, для некорректной ссылки подсказку. Пустой список: пояснение и Add rule.
- [ ] **Step 7: проверка.** `cargo test && cargo clippy -- -D warnings`. Во временном `XDG_CONFIG_HOME`: создать три правила, переставить мышью и с клавиатуры, выключить одно, сверить `config.toml` и поле проверки, повторить осмотр на русском.
- [ ] **Step 8:** commit `Add rules page`.

### Task 8: Установка и сквозная проверка

**Files:** Create `data/dev.urlrouter.UrlRouter.desktop`, `data/dev.urlrouter.UrlRouter.svg`, `install.sh`, `README.md`.

- [ ] **Step 1:** `.desktop`: `Exec=urlrouter %U` (при установке заменяется абсолютным путём), `MimeType=x-scheme-handler/http;x-scheme-handler/https;`, `Categories=Network;WebBrowser;`, `StartupNotify=true`, `Name[ru]` и `Comment[ru]`. `desktop-file-validate` → без ошибок.
- [ ] **Step 2:** `install.sh [--uninstall]`, `set -euo pipefail`: `cargo build --release`; программа в `~/.local/bin`, `.desktop` в `${XDG_DATA_HOME:-~/.local/share}/applications`, иконка в `icons/hicolor/scalable/apps`; `update-desktop-database`. Удаление не трогает настройки. Если URL Router сейчас системный браузер, удаление отказывается и просит сначала вернуть прежний через меню.
- [ ] **Step 3:** проверить установку и удаление с временным `HOME` (с сохранением `CARGO_HOME` и `RUSTUP_HOME`): файлы появляются и исчезают.
- [ ] **Step 4:** README на английском с разделом на русском: установка, синтаксис шаблонов, файл настроек, ограничение про клики внутри браузера.
- [ ] **Step 5: проверка на рабочей системе, только с согласия пользователя:** `./install.sh`, кнопка Set, `xdg-open` для ссылок в Firefox, Chrome и Edge; окно получает фокус; возврат прежнего системного браузера через меню. Измерить `time urlrouter <url>` с поддельным браузером и сообщить число.
- [ ] **Step 6:** commit `Add installer and documentation`.
