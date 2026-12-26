//! What the window keeps between runs that is no setting: the size it had and whether
//! it was maximized, so that the next window opens the same. It lives in
//! `$XDG_STATE_HOME/caret/window.toml`, apart from `config.toml`, which is the user's.

use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, value};

/// Upper bound on `window.toml`, which holds only window size and maximized state.
const MAX_STATE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowState {
    /// The size it had last when neither maximized nor tiled, in logical pixels.
    pub size: Option<(u32, u32)>,
    pub maximized: bool,
}

impl WindowState {
    pub fn load() -> Self {
        path().map(|path| Self::load_at(&path)).unwrap_or_default()
    }

    fn load_at(path: &Path) -> Self {
        match crate::config::files::read_regular_text(path, MAX_STATE_BYTES) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::warn!("reading {}: {error}", path.display());
                Self::default()
            }
        }
    }

    fn parse(text: &str) -> Self {
        let Ok(document) = text.parse::<DocumentMut>() else {
            return Self::default();
        };
        let size = document
            .get("size")
            .and_then(|size| size.as_array())
            .and_then(|size| {
                let mut sides = size
                    .iter()
                    .filter_map(|side| u32::try_from(side.as_integer()?).ok());
                Some((sides.next()?, sides.next()?))
            })
            .filter(|&(width, height)| width > 0 && height > 0);
        let maximized = document
            .get("maximized")
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(false);
        Self { size, maximized }
    }

    fn document(self) -> DocumentMut {
        let mut document = DocumentMut::new();
        if let Some((width, height)) = self.size {
            document["size"] = value(Array::from_iter([i64::from(width), i64::from(height)]));
        }
        document["maximized"] = value(self.maximized);
        document
    }

    pub fn save(self) {
        let Some(path) = path() else {
            return;
        };
        self.save_at(&path);
    }

    fn save_at(self, path: &Path) {
        if let Err(error) =
            crate::config::files::write_atomically(path, self.document().to_string().as_bytes())
        {
            tracing::warn!("writing {}: {error}", path.display());
        }
    }
}

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|base| Path::new(base).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/state")))?;
    Some(base.join("caret").join("window.toml"))
}

#[cfg(test)]
mod tests;
