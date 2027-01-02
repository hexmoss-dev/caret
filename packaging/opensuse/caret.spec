%global app_id org.hexmoss.Caret

Name:           caret
Version:        0.7.3
Release:        0
Summary:        GPU-rendered terminal for Wayland

# Own crates: GPL-3.0-or-later; statically linked crate licenses included.
License:        (0BSD OR Apache-2.0 OR MIT) AND (Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT) AND (Apache-2.0 OR GPL-2.0-only) AND (Apache-2.0 OR LGPL-2.1-or-later OR MIT) AND (Apache-2.0 OR MIT) AND (Apache-2.0 OR MIT OR Zlib) AND BSD-2-Clause AND BSD-3-Clause AND GPL-3.0-or-later AND ISC AND MIT AND (MIT OR Unlicense) AND Unicode-3.0 AND Zlib
URL:            https://github.com/hexmoss-dev/caret
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz
# Offline vendored crate sources produced for each tagged release.
Source1:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendor.tar.xz

# Matches the architectures supported by the meridian runtime packages.
ExclusiveArch:  x86_64 aarch64 riscv64

BuildRequires:  AppStream
BuildRequires:  cargo
BuildRequires:  desktop-file-utils
BuildRequires:  gcc
BuildRequires:  hicolor-icon-theme
BuildRequires:  memory-constraints
BuildRequires:  rust >= 1.92
BuildRequires:  shaderc
BuildRequires:  systemd-rpm-macros
BuildRequires:  pkgconfig(fontconfig)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(xkbcommon)

# Caret uses meridian-toolkit widgets and spawns meridian-picture-loader for
# sandboxed image decoding; ash loads libvulkan.so.1 dynamically at run time.
Requires:       meridian
Requires:       meridian-picture-loader
Requires:       hicolor-icon-theme >= 0.17
Requires:       libvulkan.so.1()(64bit)

Suggests:       xdg-terminal-exec
%{?systemd_ordering}

%description
Caret is a terminal for Wayland written in Rust. Programs run in a background
server with Caret's own terminal emulator, and Caret draws terminal frames with
Vulkan pixel for pixel at any display scale. It supports tabs, split panes,
sessions that stay running while detached, history search, clickable links, and
session color scheme and font tracking.

%prep
%autosetup -n %{name}-%{version} -b 1
# Upstream crates occasionally ship executable source files whose #![...]
# attributes trip brp-mangle-shebangs when copied into debugsource.
find vendor -type f \( -name '*.rs' -o -name '*.c' -o -name '*.h' \) -perm /111 -exec chmod -x {} +

%build
# Limit concurrent thin-LTO debuginfo=1 rustc links by available worker memory.
%limit_build -m 6144
export CARGO_BUILD_JOBS="%{_smp_build_ncpus}"
export CARGO_HOME="$PWD/.cargo-home"
export LIBEXECDIR="%{_libexecdir}"
# Undo -flto=auto from optflags so C archives built by cc-rs link cleanly with rustc.
export CFLAGS="%{optflags} -fno-lto"
export CXXFLAGS="%{optflags} -fno-lto"
# Line-table debuginfo preserves -debuginfo/-debugsource packages with half the link memory.
export RUSTFLAGS="-C debuginfo=1 -C strip=none -C link-arg=-Wl,-z,relro,-z,now"
%if 0%{?_cargo_target_dir:1}
export CARGO_TARGET_DIR="%{_cargo_target_dir}"
%endif
cargo build --release --workspace --offline --locked

%install
%if 0%{?_cargo_target_dir:1}
target="%{_cargo_target_dir}/release"
%else
target="target/release"
%endif
install -Dpm 0755 "$target/caret" %{buildroot}%{_bindir}/caret
install -Dpm 0755 "$target/caret-server" %{buildroot}%{_bindir}/caret-server
install -Dpm 0644 data/caret-server.socket %{buildroot}%{_userunitdir}/caret-server.socket
sed 's|@bindir@|%{_bindir}|' data/caret-server.service.in \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{_userunitdir}/caret-server.service

install -Dpm 0644 data/%{app_id}.desktop \
  %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dpm 0644 data/%{app_id}.metainfo.xml \
  %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml
install -Dpm 0644 data/icons/hicolor/scalable/apps/%{app_id}.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dpm 0644 data/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg \
  %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

"$target/caret" completions bash \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{_datadir}/bash-completion/completions/caret
"$target/caret" completions zsh \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{_datadir}/zsh/site-functions/_caret
"$target/caret" completions fish \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{_datadir}/fish/vendor_completions.d/caret.fish

# English strings are compiled in; tag runtime Fluent catalogs with %%lang.
: > %{name}.lang
for catalog in locale/*/caret.ftl; do
  lang=$(basename "$(dirname "$catalog")")
  [ "$lang" = "en-US" ] && continue
  rpm_lang="${lang//-/_}"
  install -Dpm 0644 "$catalog" "%{buildroot}%{_datadir}/locale/${lang}/caret.ftl"
  echo "%%lang(${rpm_lang}) %{_datadir}/locale/${lang}/caret.ftl" >> %{name}.lang
done
sort -u -o %{name}.lang %{name}.lang

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstreamcli validate --no-net %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml
grep -qx 'ExecStart=@%{_bindir}/caret-server caret' \
  %{buildroot}%{_userunitdir}/caret-server.service
test -x %{buildroot}%{_bindir}/caret
test -x %{buildroot}%{_bindir}/caret-server

%pre
%systemd_user_pre caret-server.socket

%post
%systemd_user_post caret-server.socket

%preun
%systemd_user_preun caret-server.socket

%postun
%systemd_user_postun caret-server.socket

%files -f %{name}.lang
%license LICENSE
%doc README.md docs
%{_bindir}/caret
%{_bindir}/caret-server
%{_userunitdir}/caret-server.socket
%{_userunitdir}/caret-server.service
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/metainfo/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg
%dir %{_datadir}/bash-completion
%dir %{_datadir}/bash-completion/completions
%{_datadir}/bash-completion/completions/caret
%dir %{_datadir}/fish
%dir %{_datadir}/fish/vendor_completions.d
%{_datadir}/fish/vendor_completions.d/caret.fish
%dir %{_datadir}/zsh
%dir %{_datadir}/zsh/site-functions
%{_datadir}/zsh/site-functions/_caret

%changelog
* Fri Jan 01 2027 sachesi <xsachesi@pm.me> - 0.7.3-0
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.12.1
- Add openSUSE OBS and Arch AUR packaging

* Thu Dec 31 2026 sachesi <xsachesi@pm.me> - 0.7.2-0
- Package caret 0.7.2 for openSUSE OBS
