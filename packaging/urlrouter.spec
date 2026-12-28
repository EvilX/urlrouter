# Rust release build without debug info: the debuginfo package would be empty.
%global debug_package %{nil}
%global app_id dev.urlrouter.UrlRouter

Name:           urlrouter
Version:        1.1.0
Release:        1%{?dist}
Summary:        Opens each link in the browser your rules choose
License:        Apache-2.0
URL:            https://github.com/EvilX/urlrouter
Source0:        %{name}-%{version}.tar.gz
# Cargo dependencies (cargo vendor), to build without network access.
Source1:        %{name}-%{version}-vendor.tar.xz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.5
BuildRequires:  desktop-file-utils
BuildRequires:  appstream
# The tests run the top bar icon on a private bus.
BuildRequires:  dbus-daemon
Requires:       hicolor-icon-theme
# GNOME shows the top bar icon only with this extension.
Recommends:     (gnome-shell-extension-appindicator if gnome-shell)

%description
URL Router takes the place of the system browser and passes each link on to
the browser that your rules choose, by site, section of a site or regular
expression. An icon in the top bar starts any of the browsers.

%prep
%autosetup -n %{name}-%{version} -a 1
cat >> .cargo/config.toml <<'CFG'

[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CFG

%build
cargo build --release --offline --locked

%install
install -Dm0755 target/release/%{name} %{buildroot}%{_bindir}/%{name}
install -Dm0644 data/%{app_id}.desktop %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dm0644 data/%{app_id}.Tray.desktop %{buildroot}%{_sysconfdir}/xdg/autostart/%{app_id}.Tray.desktop
install -Dm0644 data/%{app_id}.metainfo.xml %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
install -Dm0644 data/%{app_id}.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dm0644 data/%{app_id}-symbolic.svg %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
desktop-file-validate %{buildroot}%{_sysconfdir}/xdg/autostart/%{app_id}.Tray.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
cargo test --release --offline --locked

%files
%license LICENSE
%doc README.md
%{_bindir}/%{name}
%{_datadir}/applications/%{app_id}.desktop
%config(noreplace) %{_sysconfdir}/xdg/autostart/%{app_id}.Tray.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

%changelog
* Tue Dec 29 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.1.0-1
- Reorder browsers by dragging them or with Alt+Up and Alt+Down
- Turn browsers off: they leave the menu and their rules are skipped

* Sun Dec 27 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.3-1
- Reject browser commands that put the link inside a shell script, where it
  could run any command; pass it as an argument: sh -c 'firefox "$1"' sh %%u
- Stop links that a browser keeps sending back to URL Router
- Match sites written with a trailing dot
- Check rules faster

* Sun Dec 27 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.2-1
- Add a switch for starting at login, on by default

* Sun Dec 27 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.1-1
- Make the icon visible on dark panels outside GNOME
- Add Quit to the menus of the icon and the window

* Sun Dec 27 2026 Leonid Nasedkin <leonidnasedkin@gmail.com> - 1.0.0-1
- First release
