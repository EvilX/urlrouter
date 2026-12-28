# <img src="data/dev.urlrouter.UrlRouter.svg" width="48" height="48" align="center" alt=""> URL Router

**Русский** | [English](README.md)

[![Последний релиз](https://img.shields.io/github/v/release/EvilX/urlrouter)](https://github.com/EvilX/urlrouter/releases/latest)
[![Поддержать](https://img.shields.io/github/sponsors/EvilX?label=Sponsor&logo=GitHub)](https://github.com/sponsors/EvilX)

Открывает каждую ссылку в браузере, выбранном по вашим правилам. Для Linux с GTK 4.

- `urlrouter` открывает окно настроек.
- `urlrouter https://example.com` открывает ссылку в нужном браузере и завершается.

## Установка

Новые версии приходят вместе с обычными обновлениями системы.

Fedora 45 (x86_64 и aarch64):

```sh
sudo dnf config-manager addrepo --from-repofile=https://evilx.github.io/urlrouter/urlrouter.repo
sudo dnf install urlrouter
```

Ubuntu 24.04 и 26.04 (amd64 и arm64):

```sh
sudo install -d /etc/apt/keyrings
curl -fsSL https://evilx.github.io/urlrouter/key.gpg | sudo tee /etc/apt/keyrings/urlrouter.gpg > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/urlrouter.gpg] https://evilx.github.io/urlrouter/deb $(. /etc/os-release && echo $VERSION_CODENAME) main" \
  | sudo tee /etc/apt/sources.list.d/urlrouter.list
sudo apt update && sudo apt install urlrouter
```

Эти же пакеты лежат в [последнем релизе](https://github.com/EvilX/urlrouter/releases/latest).

Затем откройте **URL Router** и нажмите **Set as System Browser** («Сделать системным
браузером»). Вернуть системе прежний браузер можно через меню ☰.

Интерфейс по умолчанию английский. Русский включается в меню ☰ → **Language**.

## Правила

Срабатывает первое включённое правило, подходящее к ссылке. Если не подошло ни одно,
ссылка открывается в браузере, выбранном на вкладке «Браузеры». Если нужного браузера нет,
ссылка откроется в браузере по умолчанию, а уведомление объяснит почему.

| Шаблон | Что подходит |
|---|---|
| `example.com` | сайт, с `www.` или без |
| `*.example.com` | сайт и все его поддомены |
| `github.com/my-org/*` | раздел сайта; `*` означает любой текст |
| `github.com/my-org` | только этот точный адрес |
| `re:^https://.*\.pdf$` | ссылки, подходящие под регулярное выражение |

`http` и `https` не различаются, кроме регулярных выражений.

На вкладке «Браузеры» задаётся и порядок браузеров в меню: перетащите их или нажмите
Alt+↑ и Alt+↓. Снимите галочку справа, чтобы выключить браузер: он исчезнет из меню,
а его правила будут пропускаться, пока вы его не включите. Браузер по умолчанию
выключить нельзя.

Чтобы открывать ссылки в отдельном профиле или приватном окне, добавьте свой браузер
с командой вроде `google-chrome --profile-directory=Work %u`. В скрипт оболочки передавайте
ссылку аргументом: `sh -c 'firefox "$1"' sh %u`. Ссылка внутри самого скрипта могла бы
выполнить любую команду, поэтому такие команды не принимаются.

Через URL Router проходят только ссылки из других приложений. Клики внутри уже открытого
браузера остаются в нём.

## Значок в верхней панели

Значок открывает меню, из которого можно запустить любой включённый браузер или открыть панель
управления. Он появляется при входе в систему, если в меню ☰ окна настроек включено
«Запускать при входе в систему». Совсем убрать значок можно там же: «Показывать значок
в системном трее», а в GNOME — «Показывать значок в верхней панели». В GNOME для таких значков нужно
[расширение AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/).
Ссылки распределяются по правилам и без значка.

## Файл настроек

`~/.config/urlrouter/config.toml`:

```toml
language = "en"   # или "ru"
tray = true       # значок в верхней панели
autostart = true  # запускать значок при входе в систему
default_browser = "org.mozilla.firefox.desktop"
browser_order = ["custom-1", "org.mozilla.firefox.desktop"]  # остальные идут следом
disabled_browsers = ["com.microsoft.Edge.desktop"]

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

Браузер указывается именем `.desktop`-файла или `id` своего браузера. Когда окно настроек
сохраняет файл, комментарии в нём теряются.

## Сборка из исходников

Нужны Rust 1.92 или новее, GTK 4.14+ и libadwaita 1.5+ с пакетами для разработки:
`gtk4-devel libadwaita-devel` в Fedora, `libgtk-4-dev libadwaita-1-dev` в Ubuntu.

```sh
./install.sh              # собрать и установить в ~/.local
./install.sh --uninstall  # удалить, настройки останутся
./packaging/build-rpm.sh  # RPM в target/rpmbuild/RPMS
./packaging/build-deb.sh  # deb в target/deb, для той Ubuntu, где запущен
```

## Выпуск новой версии

1. Укажите версию в `Cargo.toml` и `packaging/urlrouter.spec`, добавьте её в `%changelog`
   и в `data/dev.urlrouter.UrlRouter.metainfo.xml`.
2. Отправьте тег: `git tag v1.0.0 && git push origin v1.0.0`.

GitHub Actions соберёт пакеты, приложит их к релизу и обновит репозитории dnf и apt в ветке
`gh-pages`. Для этого нужны секрет `GPG_PRIVATE_KEY` (закрытый ключ в ASCII, без пароля) и
GitHub Pages из корня `gh-pages`.

## Лицензия

Copyright 2026 Leonid Nasedkin.

Распространяется по лицензии [Apache 2.0](LICENSE).
