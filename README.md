# URL Router

Opens each link in the browser your rules choose. For Linux with GTK 4.

- `urlrouter` opens the settings window.
- `urlrouter https://example.com` opens the link in the right browser and exits.

## Install

Needs Rust 1.92 or newer and the development packages of GTK 4.20+ and
libadwaita 1.6+. On Fedora: `sudo dnf install gtk4-devel libadwaita-devel`.

```
./install.sh              # installs into ~/.local
./install.sh --uninstall  # removes it and keeps your settings
```

Then open **URL Router** and press **Set as System Browser**. The menu can
give the system its previous browser back.

## Rules

The first enabled rule that matches a link decides. A link that matches no rule
opens in the browser selected on the Browsers page. If a browser is missing,
the link opens in the default one and a notification says why.

| Pattern | Matches |
|---|---|
| `example.com` | the site, with or without `www.` |
| `*.example.com` | the site and all its subdomains |
| `github.com/my-org/*` | that section; `*` stands for any text |
| `github.com/my-org` | only that exact address |
| `re:^https://.*\.pdf$` | links matching the regular expression |

`http` and `https` are treated alike, except in regular expressions.

To use a browser profile or a private window, add your own browser with a
command such as `google-chrome --profile-directory=Work %u`.

Only links opened from other applications pass through URL Router. A link
clicked inside a browser stays in that browser.

## Top bar icon

The icon opens a menu that starts any of your browsers or opens the settings
window. It appears at login; turn it off with **Show Icon in Top Bar** in the
menu of the settings window. GNOME needs the
[AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/)
to show such icons. Links are routed with or without the icon.

## Settings file

`~/.config/urlrouter/config.toml`:

```toml
language = "en"   # or "ru"
tray = true       # the icon in the top bar
default_browser = "org.mozilla.firefox.desktop"

[[browser]]
id = "custom-1"
name = "Chrome – Work"
command = "google-chrome --profile-directory=Work %u"
icon = "google-chrome"

[[rule]]
name = "Work"
enabled = true
match = ["*.company.com", "teams.microsoft.com"]
browser = "custom-1"
```

A browser is a `.desktop` file name or the `id` of your own browser. Comments
are lost when the settings window saves the file.

## По-русски

Программа открывает каждую ссылку в браузере, выбранном по правилам. Запуск без
аргументов открывает окно настроек, запуск со ссылкой сразу открывает её в
нужном браузере.

1. Установите: `./install.sh` (удаление: `./install.sh --uninstall`).
2. Откройте **URL Router**. Русский язык включается в меню ☰ → Language.
3. На вкладке «Браузеры» выберите браузер по умолчанию, на вкладке «Правила»
   добавьте правила. Срабатывает первое подходящее.
4. Нажмите «Сделать системным браузером».

Через программу проходят только ссылки из других приложений. Клики внутри уже
открытого браузера остаются в нём.

Значок в верхней панели открывает меню: запуск любого браузера и панель
управления. Он отключается в меню ☰ окна настроек. В GNOME для него нужно
расширение AppIndicator.
