# Caret

The terminal of the Meridian desktop, written in Rust on `meridian-toolkit`. Programs run in a background server so they keep running after you detach a window, and you can attach again from another window, over SSH, or from a console.

![Caret window with three tabs and three split panes showing source code, project files, and log output](data/screenshots/splits.png)

## What it does

- Tabs, split panes, and saved split presets, with new tabs and windows opening in the folder of the current one.
- Persistent sessions kept by a background server, with a sessions list in the window for renaming, recoloring, detaching, and closing sessions, alongside `caret session` for scripts and remote shells.
- Vulkan 1.3 terminal rendering shared with the window over dmabufs, keeping text sharp at fractional display scales.
- History search, word and line selection, clickable links opened with Ctrl and a click, mouse reporting, bracketed paste, true color, and underline styles.
- A Preferences dialog for appearance, profiles, color schemes, and keyboard shortcuts, backed by live-reloaded TOML configuration.
- Tab close protection, shell prompt navigation, and desktop notifications when long-running commands finish.

> [!NOTE]
> Caret runs natively on Wayland without X11 support and requires a Vulkan 1.3 driver. Mesa's software driver works on systems without a supported GPU.

## Install

Fedora 44, 45, and Rawhide, from [Copr](https://copr.fedorainfracloud.org/coprs/sachesi/meridian/):

    sudo dnf copr enable sachesi/meridian
    sudo dnf install caret

openSUSE Tumbleweed and Slowroll, from [OBS](https://build.opensuse.org/project/show/home:sachesi:meridian) (replace `openSUSE_Tumbleweed` with `openSUSE_Slowroll` for Slowroll, or `openSUSE_Factory_ARM` on aarch64):

    sudo zypper addrepo https://download.opensuse.org/repositories/home:/sachesi:/meridian/openSUSE_Tumbleweed/home:sachesi:meridian.repo
    sudo zypper refresh
    sudo zypper install caret

Arch Linux, from the AUR package [meridian-caret](https://aur.archlinux.org/packages/meridian-caret):

    git clone https://aur.archlinux.org/meridian-caret.git
    cd meridian-caret
    makepkg -si

[docs/installing.md](docs/installing.md) covers build dependencies and installing from source.

## Documentation

- [Installing](docs/installing.md)
- [Using Caret](docs/usage.md)
- [Keyboard shortcuts](docs/keyboard-shortcuts.md)
- [Settings](docs/settings.md)
- [Contributing](CONTRIBUTING.md) and [reporting a vulnerability](SECURITY.md)

The interface is available in English, Russian, and Ukrainian.

Caret is free software under the GNU General Public License, version 3 or later; see [LICENSE](LICENSE).
