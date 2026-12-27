# URL Router

Opens each link in the browser your rules choose. For Linux with GTK 4.

- `urlrouter` opens the settings window.
- `urlrouter https://example.com` opens the link in the right browser and exits.

## Install

New versions arrive with regular system updates.

Fedora 45 (x86_64 and aarch64):

```sh
sudo dnf config-manager addrepo --from-repofile=https://evilx.github.io/urlrouter/urlrouter.repo
sudo dnf install urlrouter
```

Ubuntu 24.04 and 26.04 (amd64 and arm64):

```sh
sudo install -d /etc/apt/keyrings
curl -fsSL https://evilx.github.io/urlrouter/key.gpg | sudo tee /etc/apt/keyrings/urlrouter.gpg > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/urlrouter.gpg] https://evilx.github.io/urlrouter/deb $(. /etc/os-release && echo $VERSION_CODENAME) main" \
  | sudo tee /etc/apt/sources.list.d/urlrouter.list
sudo apt update && sudo apt install urlrouter
```

The packages are also in the [latest release](https://github.com/EvilX/urlrouter/releases/latest).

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

## Build from source

Needs Rust 1.92 or newer, GTK 4.14+ and libadwaita 1.5+ with their development
packages: `gtk4-devel libadwaita-devel` on Fedora, `libgtk-4-dev
libadwaita-1-dev` on Ubuntu.

```sh
./install.sh              # builds and installs into ~/.local
./install.sh --uninstall  # removes it and keeps your settings
./packaging/build-rpm.sh  # RPM in target/rpmbuild/RPMS
./packaging/build-deb.sh  # deb in target/deb, for the Ubuntu it runs on
```

## Releasing

1. Set the version in `Cargo.toml` and `packaging/urlrouter.spec`, and add it to
   the spec's `%changelog` and to `data/dev.urlrouter.UrlRouter.metainfo.xml`.
2. Push a tag: `git tag v1.0.0 && git push origin v1.0.0`.

GitHub Actions builds the packages, attaches them to the release and updates the
dnf and apt repositories on the `gh-pages` branch. This needs the repository
secret `GPG_PRIVATE_KEY` (an ASCII-armored private key without a passphrase) and
GitHub Pages serving the root of `gh-pages`.

## По-русски

Программа открывает каждую ссылку в браузере, выбранном по правилам. Запуск без
аргументов открывает окно настроек, запуск со ссылкой сразу открывает её в
нужном браузере.

1. Установите пакет командами из раздела «Install» или соберите сами: `./install.sh`.
2. Откройте **URL Router**. Русский язык включается в меню ☰ → Language.
3. На вкладке «Браузеры» выберите браузер по умолчанию, на вкладке «Правила»
   добавьте правила. Срабатывает первое подходящее.
4. Нажмите «Сделать системным браузером».

Через программу проходят только ссылки из других приложений. Клики внутри уже
открытого браузера остаются в нём.

Значок в верхней панели открывает меню: запуск любого браузера и панель
управления. Он отключается в меню ☰ окна настроек. В GNOME для него нужно
расширение AppIndicator.

## License

Apache-2.0
