%global app_id org.hexmoss.Caret
# Line-table debuginfo preserves -debuginfo/-debugsource packages with half the link memory.
%global rustflags_debuginfo 1

Name:           caret
# Copr's script for the package sets Version to the tag it builds.
Version:        0.7.3
Release:        1%{?dist}
Summary:        GPU-rendered terminal for Wayland

# Own crates: GPL-3.0-or-later.
# Statically linked dependency breakdown is installed in LICENSE.dependencies.
License:        (0BSD OR Apache-2.0 OR MIT) AND (Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT) AND (Apache-2.0 OR GPL-2.0-only) AND (Apache-2.0 OR LGPL-2.1-or-later OR MIT) AND (Apache-2.0 OR MIT) AND (Apache-2.0 OR MIT OR Zlib) AND BSD-2-Clause AND BSD-3-Clause AND GPL-3.0-or-later AND ISC AND MIT AND (MIT OR Unlicense) AND Unicode-3.0 AND Zlib
URL:            https://github.com/hexmoss-dev/caret
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz
# Offline vendored crate sources produced for each tagged release.
Source1:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendor.tar.xz

# meridian and meridian-picture-loader are packaged on x86_64, aarch64, and riscv64.
ExclusiveArch:  x86_64 aarch64 riscv64

BuildRequires:  appstream
BuildRequires:  cargo-rpm-macros >= 24
BuildRequires:  desktop-file-utils
BuildRequires:  gcc
BuildRequires:  glslc
BuildRequires:  rust >= 1.92
BuildRequires:  systemd-rpm-macros
BuildRequires:  pkgconfig(fontconfig)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(xkbcommon)

# Caret uses meridian-toolkit widgets and spawns meridian-picture-loader for
# sandboxed image decoding; ash loads libvulkan.so.1 dynamically at run time.
Requires:       meridian
Requires:       meridian-picture-loader%{?_isa}
Requires:       hicolor-icon-theme
Requires:       vulkan-loader%{?_isa}

Recommends:     mesa-vulkan-drivers%{?_isa}
Suggests:       xdg-terminal-exec
%{?systemd_ordering}

# Package name prior to 0.2.0.
Obsoletes:      tangent < 0.2.0
Provides:       tangent = %{version}-%{release}

%description
Caret is a terminal for Wayland written in Rust. Programs run in a background
server with Caret's own terminal emulator, and Caret draws terminal frames with
Vulkan pixel for pixel at any display scale. It supports tabs, split panes,
sessions that stay running while detached, history search, clickable links, and
session color scheme and font tracking.

%prep
%autosetup -n %{name}-%{version} -b 1
%cargo_prep -v vendor
# Upstream crates occasionally ship executable source files whose #![...]
# attributes trip brp-mangle-shebangs when copied into debugsource.
find vendor -type f \( -name '*.rs' -o -name '*.c' -o -name '*.h' \) -perm /111 -exec chmod -x {} +
chmod 00755 docs

%build
%{cargo_build} --workspace

%cargo_license_summary
%{cargo_license} > LICENSE.dependencies
%cargo_vendor_manifest
chmod 0644 LICENSE.dependencies cargo-vendor.txt

%install
install -Dpm 0755 target/rpm/caret %{buildroot}%{_bindir}/caret
install -Dpm 0755 target/rpm/caret-server %{buildroot}%{_bindir}/caret-server
install -Dpm 0644 data/caret-server.socket %{buildroot}%{_userunitdir}/caret-server.socket
sed 's|@bindir@|%{_bindir}|' data/caret-server.service.in \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{_userunitdir}/caret-server.service

install -Dpm 0644 data/%{app_id}.desktop \
  %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dpm 0644 data/%{app_id}.metainfo.xml \
  %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
install -Dpm 0644 data/icons/hicolor/scalable/apps/%{app_id}.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dpm 0644 data/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg \
  %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

target/rpm/caret completions bash \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{bash_completions_dir}/caret
target/rpm/caret completions zsh \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{zsh_completions_dir}/_caret
target/rpm/caret completions fish \
  | install -Dpm 0644 /dev/stdin %{buildroot}%{fish_completions_dir}/caret.fish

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

# Clear inherited setgid or default ACL bits on staged directories.
find %{buildroot} -type d -exec chmod 00755 {} +

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstreamcli validate --no-net --pedantic %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
test -x %{buildroot}%{_bindir}/caret
test -x %{buildroot}%{_bindir}/caret-server

%post
%systemd_user_post caret-server.socket

%preun
%systemd_user_preun caret-server.socket

%postun
%systemd_user_postun caret-server.socket

%files -f %{name}.lang
%license LICENSE
%license LICENSE.dependencies
%license cargo-vendor.txt
%doc README.md docs
%{_bindir}/caret
%{_bindir}/caret-server
%{_userunitdir}/caret-server.socket
%{_userunitdir}/caret-server.service
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg
%{bash_completions_dir}/caret
%{zsh_completions_dir}/_caret
%{fish_completions_dir}/caret.fish

%changelog
* Fri Jan 01 2027 sachesi <xsachesi@pm.me> - 0.7.3-1
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.12.1
- Add openSUSE OBS and Arch AUR packaging

* Thu Dec 31 2026 sachesi <xsachesi@pm.me> - 0.7.2-1
- Fade under-toolbar scrollback and vertical split dividers smoothly across tab switches in sync with the scrolled toolbar header band
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.12.0

* Wed Dec 30 2026 sachesi <xsachesi@pm.me> - 0.7.1-1
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.11.2

* Wed Dec 30 2026 sachesi <xsachesi@pm.me> - 0.7.0-1
- Publish File, Edit, View, Panes, and Window menus to the global menu bar with Preferences in the application menu
- Scroll overflowing tab strips with the mouse wheel instead of switching tabs
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.11.0 with zbus 6.11

* Tue Dec 29 2026 sachesi <xsachesi@pm.me> - 0.6.4-1
- Hoist cell math to the vertex shader, buffer protocol reads, run height reflow in linear time, and reuse split-pane layouts on pointer motion
- Disarm cursor blink timers while unfocused, reap PTY child processes on worker exit, and clamp scrollback offsets after shrink
- Verify server socket peer credentials against sandboxes and restrict openable OSC 8 hyperlink schemes
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.10.0 with zbus 6.9

* Sat Dec 26 2026 sachesi <xsachesi@pm.me> - 0.6.3-1
- Keep top-row split dividers below the floating toolbar unless scrollback flows underneath and confine divider hit-testing to panes
- Reuse the scratch haystack buffer during scrollback search and switch capped queues to VecDeque
- Bound /proc cmdline, configuration, and window state reads and sync atomic configuration writes
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.9.0

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.6.2-1
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.8.3

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.6.1-1
- Show the floating toolbar backdrop only when top-edge panes have scrollback above the viewport and keep Ctrl+L cleared rows hidden at offset zero
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.8.2

* Thu Dec 24 2026 sachesi <xsachesi@pm.me> - 0.6.0-1
- Flow terminal scrollback under the floating glass toolbar with a floating Find overlay
- Switch application ID to org.hexmoss.Caret and show the localized Terminal name in desktop entries and the About dialog
- Build against meridian-toolkit, meridian-loop, and meridian-i18n 0.8.1

* Tue Dec 22 2026 sachesi <xsachesi@pm.me> - 0.5.0-1
- Adopt sculpted satin application icon
- Build with meridian-toolkit, meridian-loop, and meridian-i18n 0.7.0

* Fri Dec 18 2026 sachesi <xsachesi@pm.me> - 0.4.6-1
- Use active toggle styling on toolbar buttons and read display scale from window geometry
- Build with meridian-toolkit, meridian-loop, and meridian-i18n 0.6.1

* Thu Dec 17 2026 sachesi <xsachesi@pm.me> - 0.4.5-1
- Round session color picker swatches as continuous squircles across corner tiers
- Build with meridian-toolkit, meridian-loop, and meridian-i18n 0.6.0

* Wed Dec 16 2026 sachesi <xsachesi@pm.me> - 0.4.4-1
- Build with meridian-toolkit, meridian-loop, and meridian-i18n 0.5.0
- Bump skrifa to 0.50 and harfrust to 0.16
- Emit line-table debuginfo and remove RPM build parallelism cap

* Wed Dec 16 2026 sachesi <xsachesi@pm.me> - 0.4.3-1
- Build with meridian-toolkit, meridian-loop, and meridian-i18n 0.4.0

* Mon Dec 14 2026 sachesi <xsachesi@pm.me> - 0.4.2-1
- Build with Meridian 0.3.0 toolkit, loop, and localization crates

* Sun Dec 13 2026 sachesi <xsachesi@pm.me> - 0.4.1-1
- Switch application ID to io.github.meridian_de.caret
- Migrate translations to meridian-i18n Fluent catalogs
- Build with Meridian toolkit 0.2.1 crates

* Sun Dec 13 2026 sachesi <xsachesi@pm.me> - 0.4.0-1
- Release 0.4.0 built with meridian-toolkit and meridian-loop 0.2.0

* Sat Dec 12 2026 sachesi <xsachesi@pm.me> - 0.3.3-1
- Build with cargo-rpm-macros, debuginfo, and vendored license metadata
- Require fontconfig at build time and meridian runtime packages
