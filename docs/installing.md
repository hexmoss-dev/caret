# Installing

## Packages

Fedora 44, 45, and Rawhide, from the Copr project
[sachesi/meridian](https://copr.fedorainfracloud.org/coprs/sachesi/meridian/):

    sudo dnf copr enable sachesi/meridian
    sudo dnf install caret

openSUSE Tumbleweed and Slowroll, from the OBS project
[home:sachesi:meridian](https://build.opensuse.org/project/show/home:sachesi:meridian)
(replace `openSUSE_Tumbleweed` with `openSUSE_Slowroll` for Slowroll, or
`openSUSE_Factory_ARM` on aarch64):

    sudo zypper addrepo https://download.opensuse.org/repositories/home:/sachesi:/meridian/openSUSE_Tumbleweed/home:sachesi:meridian.repo
    sudo zypper refresh
    sudo zypper install caret

Arch Linux, from the AUR package
[meridian-caret](https://aur.archlinux.org/packages/meridian-caret):

    git clone https://aur.archlinux.org/meridian-caret.git
    cd meridian-caret
    makepkg -si

The Fedora RPM and vendored source archive are attached to each
[release](https://github.com/hexmoss-dev/caret/releases).

## What you need

To build: Rust 1.92 or newer, `just`, `glslc` for the shaders, `pkg-config`, and the
development packages of fontconfig, libwayland, and libxkbcommon. On Fedora that is
`glslc fontconfig-devel wayland-devel libxkbcommon-devel just`. `just check` also needs
`desktop-file-validate` and `appstreamcli`.

To run: a Wayland compositor, `meridian-picture-loader` (provided by
`sachesi/meridian`, `home:sachesi:meridian`, and `meridian-desktop` on the AUR),
and the Vulkan loader, `libvulkan.so.1`, with a driver for Vulkan 1.3. Mesa's software
driver works where there is no GPU. A session bus is used where present, for the desktop's
font and style from the settings portal, for notifications, and for screen readers.

## Build

    just build          # release
    just build-debug
    just check          # rustfmt, clippy, desktop and metainfo validation
    just test
    just deny           # advisories, licenses, and sources of the dependencies
    just run            # debug build, uninstalled, as the separate org.hexmoss.Caret.Devel
    just run -e htop    # the same, running a command instead of the shell

English strings are compiled into the binary; translations are loaded at runtime from
`locale/<lang>/caret.ftl` under `XDG_DATA_HOME` and `XDG_DATA_DIRS`. `GLSLC` names another
shader compiler than the `glslc` on the path.

## Install

    sudo just install
    just prefix=$HOME/.local build install
    DESTDIR=/tmp/stage just install

`install` copies what `just build` produced; it never builds. The default prefix is
`/usr/local`. It puts `caret` and `caret-server` in `bin`, the server's systemd user
units in `lib/systemd/user`, and the desktop entry, metainfo, icons, translations, and
bash, zsh, and fish completions under `share`, then refreshes the desktop and icon caches.
With `DESTDIR` set, those caches are left to the package manager.

The first window starts `caret-server` when nothing listens on its socket, and the server
ends once it keeps no terminal and no window is attached. To have systemd start it
instead, which keeps its terminals out of the window's process tree and resource limits:

    systemctl --user enable --now caret-server.socket

Either way, terminals do not outlast logging out. To have them do so, enable the socket as
above and let your user's services keep running without a login:

    loginctl enable-linger

`caret --attach` after logging in again then shows the windows that were detached. Programs
in them go on running while you are logged out, until they end or you close them. Nothing
outlasts a reboot, since the terminals live in the server's memory.

## Remove

    sudo just uninstall
    just prefix=$HOME/.local uninstall

Settings stay in `~/.config/caret` and the window's size in `~/.local/state/caret`;
removing those folders clears them.
