//! The desktop's preferences the window follows, read from the settings portal: a light
//! or dark style, the monospace font, and whether the cursor blinks.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::mpsc;

use zbus::export::futures_core::Stream;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

use crate::told::Sender;

const APPEARANCE: &str = "org.freedesktop.appearance";
const INTERFACE: &str = "org.gnome.desktop.interface";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desktop {
    /// The desktop prefers dark styles; without a preference, light ones.
    pub dark: bool,
    /// The desktop's monospace font, as a family and a size.
    pub monospace: Option<String>,
    /// The desktop has cursors not blink.
    pub steady_cursor: bool,
}

/// Follows the desktop's preferences on a thread of their own, sending them to `changes`
/// as they are at first and then each change. The receiver gets the first too, and
/// nothing if the portal cannot be reached.
pub fn follow(changes: Sender<Desktop>) -> mpsc::Receiver<Desktop> {
    let (first, receiver) = mpsc::sync_channel(1);
    let spawned = std::thread::Builder::new()
        .name("desktop".into())
        .spawn(move || {
            if let Err(error) = listen(&first, &changes) {
                tracing::info!("reading the desktop's preferences: {error}");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("starting to follow the desktop's preferences: {error}");
    }
    receiver
}

fn listen(first: &mpsc::SyncSender<Desktop>, changes: &Sender<Desktop>) -> zbus::Result<()> {
    zbus::block_on(async {
        let connection = session().await?;
        let portal = Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await?;
        // Listening before reading misses no change in between.
        let mut signals = portal.receive_signal("SettingChanged").await?;
        let mut desktop = Desktop {
            dark: read(&portal, APPEARANCE, "color-scheme")
                .await
                .is_some_and(prefers_dark),
            monospace: read(&portal, INTERFACE, "monospace-font-name")
                .await
                .and_then(|font| String::try_from(font).ok()),
            steady_cursor: read(&portal, INTERFACE, "cursor-blink")
                .await
                .is_some_and(|value| bool::try_from(value).is_ok_and(|blinks| !blinks)),
        };
        // The window may have stopped waiting, so the reading goes on as a change too.
        let _ = first.send(desktop.clone());
        if changes.send(desktop.clone()).is_err() {
            return Ok(());
        }
        while let Some(signal) = next_signal(&mut signals).await {
            let (namespace, key, value): (String, String, OwnedVariant) =
                signal.body().deserialize()?;
            let changed = match (namespace.as_str(), key.as_str()) {
                (APPEARANCE, "color-scheme") => Desktop {
                    dark: prefers_dark(value),
                    ..desktop.clone()
                },
                (INTERFACE, "monospace-font-name") => Desktop {
                    monospace: String::try_from(value).ok(),
                    ..desktop.clone()
                },
                (INTERFACE, "cursor-blink") => Desktop {
                    steady_cursor: bool::try_from(value).is_ok_and(|blinks| !blinks),
                    ..desktop.clone()
                },
                _ => continue,
            };
            if changed != desktop {
                desktop = changed;
                if changes.send(desktop.clone()).is_err() {
                    break;
                }
            }
        }
        Ok(())
    })
}

/// The session bus. Connecting here, not through zbus, keeps zbus from starting the
/// pool it connects in, whose thread stays and wakes twice a second.
pub async fn session() -> zbus::Result<Connection> {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let path = address
        .split(';')
        .filter_map(|address| address.strip_prefix("unix:"))
        .flat_map(|options| options.split(','))
        .find_map(|option| option.strip_prefix("path="))
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("bus")))
        .ok_or_else(|| zbus::Error::Address("no session bus".into()))?;
    let stream = UnixStream::connect(path)?;
    zbus::conn::Builder::unix_stream(stream).build().await
}

pub(crate) async fn next_signal(
    signals: &mut zbus::proxy::SignalStream<'_>,
) -> Option<zbus::Message> {
    std::future::poll_fn(|cx| Pin::new(&mut *signals).poll_next(cx)).await
}

/// A setting, through the portal's newer method or its first one, whose answer wraps it
/// in a variant more.
async fn read(portal: &Proxy<'_>, namespace: &str, key: &str) -> Option<OwnedVariant> {
    if let Ok(value) = portal
        .call::<_, _, OwnedVariant>("ReadOne", &(namespace, key))
        .await
    {
        return Some(value);
    }
    let value: OwnedVariant = portal.call("Read", &(namespace, key)).await.ok()?;
    match &*value {
        Variant::Variant(inner) => OwnedVariant::try_from(&**inner).ok(),
        _ => Some(value),
    }
}

/// Whether `color-scheme` says the desktop prefers dark styles: 1, where 2 prefers light
/// ones and 0 neither.
fn prefers_dark(value: OwnedVariant) -> bool {
    u32::try_from(value) == Ok(1)
}
