//! The files GPUI loads by path: the icons compiled into the program.

use std::borrow::Cow;

use estel_assets::icons::{self, ICONS, Weight};
use gpui_kit::{AssetSource, Result, SharedString};

/// Serves the icons of `estel_assets::icons` at the paths that module names,
/// such as `icons/books.svg`. Every other path holds nothing.
pub struct EstelAssets;

impl AssetSource for EstelAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(icons::load(path).map(|svg| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .flat_map(|icon| {
                let duotone = icon
                    .duotone
                    .map(|_| icons::path(icon.name, Weight::Duotone));
                std::iter::once(icons::path(icon.name, Weight::Regular)).chain(duotone)
            })
            .filter(|asset| asset.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estel_assets::icons::path;

    #[test]
    fn every_icon_loads_by_its_path() {
        for icon in ICONS {
            let loaded = EstelAssets.load(&path(icon.name, Weight::Regular)).unwrap();
            assert_eq!(loaded.as_deref(), Some(icon.regular.as_bytes()));
        }
        let books = EstelAssets.load("icons/books-duotone.svg").unwrap();
        assert!(books.is_some());
    }

    #[test]
    fn an_unknown_path_loads_nothing_and_fails_nothing() {
        assert!(
            EstelAssets
                .load("icons/chevron-down.svg")
                .unwrap()
                .is_none()
        );
        assert!(EstelAssets.load("").unwrap().is_none());
    }

    #[test]
    fn the_list_names_every_path_once() {
        let all = EstelAssets.list("icons/").unwrap();
        let duotones = ICONS.iter().filter(|icon| icon.duotone.is_some()).count();
        assert_eq!(all.len(), ICONS.len() + duotones);
        assert!(
            all.iter()
                .all(|asset| EstelAssets.load(asset).unwrap().is_some())
        );
        assert!(EstelAssets.list("fonts/").unwrap().is_empty());
    }
}
