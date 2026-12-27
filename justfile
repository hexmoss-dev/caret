# Caret build and install tasks.
#
# `build` needs cargo and glslc; `install` only copies what is already in
# target/release, so the two can run on different machines sharing this directory.
#
#   just build
#   sudo just install              (prefix /usr/local)
#   just prefix=$HOME/.local install

set shell := ["bash", "-euo", "pipefail", "-c"]

app_id := "org.hexmoss.Caret"
prefix := env("PREFIX", "/usr/local")
destdir := env("DESTDIR", "")
bindir := destdir + prefix + "/bin"
datadir := destdir + prefix + "/share"
unitdir := if prefix == "/usr" { destdir + "/usr/lib/systemd/user" } else if prefix == "/usr/local" { destdir + "/usr/local/lib/systemd/user" } else { datadir + "/systemd/user" }
release := "target/release"
# English is built in; each other language is read from the data folder.
translations := `(ls locale/*/caret.ftl | grep -v /en-US/ || true) | paste -sd' ' -`

default:
    @just --list

# Release build.
build:
    cargo build --release --locked

# Debug build.
build-debug:
    cargo build --locked

# Run a debug build uninstalled, as the separate {{app_id}}.Devel application, which starts
# the debug terminal server beside it: just run [-e COMMAND…]
run *args: build-debug
    target/debug/caret {{args}}

# Formatting, clippy, desktop entry, and metainfo validation.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    desktop-file-validate data/{{app_id}}.desktop
    appstreamcli validate --no-net --pedantic data/{{app_id}}.metainfo.xml

# The tests: units, random output and clients, and the server and `caret session` as programs.
test:
    cargo test --workspace --locked

# Throughput, frame times, key echo, idle wakeups and memory of the release build, in a
# headless session of its own: just bench [--runs N]
bench *args: build
    bench/bench.py {{args}}

# Advisories, licenses, and sources of the dependencies.
deny:
    cargo deny check

# Install the release build. Does not build: run `just build` first.
install:
    @test -x {{release}}/caret || { echo "error: {{release}}/caret missing; run 'just build' first" >&2; exit 1; }
    @test -x {{release}}/caret-server || { echo "error: {{release}}/caret-server missing; run 'just build' first" >&2; exit 1; }
    install -Dm755 {{release}}/caret {{bindir}}/caret
    install -Dm755 {{release}}/caret-server {{bindir}}/caret-server
    install -Dm644 data/caret-server.socket {{unitdir}}/caret-server.socket
    # Whatever is generated goes through install too: a redirect would take its mode from the
    # umask and the directory's default ACL, and could leave a file only root can read.
    sed 's|@bindir@|{{prefix}}/bin|' data/caret-server.service.in | install -Dm644 /dev/stdin {{unitdir}}/caret-server.service
    install -Dm644 data/{{app_id}}.desktop {{datadir}}/applications/{{app_id}}.desktop
    install -Dm644 data/{{app_id}}.metainfo.xml {{datadir}}/metainfo/{{app_id}}.metainfo.xml
    install -Dm644 data/icons/hicolor/scalable/apps/{{app_id}}.svg {{datadir}}/icons/hicolor/scalable/apps/{{app_id}}.svg
    install -Dm644 data/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg {{datadir}}/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg
    # Shell completions, which ask caret itself what to offer as they go.
    {{release}}/caret completions bash | install -Dm644 /dev/stdin {{datadir}}/bash-completion/completions/caret
    {{release}}/caret completions zsh | install -Dm644 /dev/stdin {{datadir}}/zsh/site-functions/_caret
    {{release}}/caret completions fish | install -Dm644 /dev/stdin {{datadir}}/fish/vendor_completions.d/caret.fish
    for file in {{translations}}; do install -Dm644 $file {{datadir}}/$file; done
    # A staged install (DESTDIR) leaves the caches to the package manager's triggers.
    [ -n "{{destdir}}" ] || update-desktop-database -q {{datadir}}/applications || true
    [ -n "{{destdir}}" ] || gtk4-update-icon-cache -qtf {{datadir}}/icons/hicolor || gtk-update-icon-cache -qtf {{datadir}}/icons/hicolor || true
    @echo "installed to {{prefix}}"

# Remove what install put under the prefix.
uninstall:
    rm -f {{bindir}}/caret {{bindir}}/caret-server
    rm -f {{datadir}}/bash-completion/completions/caret {{datadir}}/zsh/site-functions/_caret {{datadir}}/fish/vendor_completions.d/caret.fish
    rm -f {{unitdir}}/caret-server.socket {{unitdir}}/caret-server.service
    rm -f {{datadir}}/applications/{{app_id}}.desktop {{datadir}}/metainfo/{{app_id}}.metainfo.xml
    rm -f {{datadir}}/icons/hicolor/scalable/apps/{{app_id}}.svg {{datadir}}/icons/hicolor/symbolic/apps/{{app_id}}-symbolic.svg
    for file in {{translations}}; do rm -f {{datadir}}/$file; done
    update-desktop-database -q {{datadir}}/applications || true
    # A cache that still lists the removed icons hides the same icons installed elsewhere.
    gtk4-update-icon-cache -qtf {{datadir}}/icons/hicolor || gtk-update-icon-cache -qtf {{datadir}}/icons/hicolor || true
