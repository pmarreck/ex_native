//! Safe and unsafe alternatives of runtime templates.
//!
//! A runtime template that has a safe and an unsafe implementation compiles
//! both behind one Cargo feature of the generated program. The registry here
//! names each pair, its measured default side and the feature that selects the
//! other side. `--prefer-safe` and `--prefer-unsafe` choose a side for every
//! pair at once; with neither, each pair uses its default. A unit test fails
//! when a `cfg(feature = ...)` in the templates has no registry entry, or an
//! entry has no such `cfg`.
//!
//! The preference comes from the first layer that sets it: the command line
//! (`--prefer-safe`, `--prefer-unsafe`, `--prefer-default`), the `EXN_PREFER`
//! environment variable, then each pair's measured default. `default` at a
//! layer restores the measured defaults over the layers below it. An invalid
//! value is an error naming its source. Configuration layers slot into
//! `resolve` between the environment and the default.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preference {
    #[default]
    Default,
    Safe,
    Unsafe,
}

impl Preference {
    /// The preference without a command line option: the build-time default
    /// of this compiler (`EXN_DEFAULT_PREFERENCE`, used by the safe-side suite
    /// configuration), else each pair's measured default.
    pub fn built_in() -> Self {
        match option_env!("EXN_DEFAULT_PREFERENCE") {
            Some("safe") => Preference::Safe,
            Some("unsafe") => Preference::Unsafe,
            _ => Preference::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    #[expect(
        dead_code,
        reason = "no registered pair has a safe default yet; enabled_by handles it"
    )]
    Safe,
    Unsafe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alternative {
    /// `runtime/list_cell.rs`: pooled hand-counted cells against `ExnShared`.
    ListCell,
}

impl Alternative {
    pub const ALL: [Alternative; 1] = [Alternative::ListCell];

    /// The side that is on without a preference, chosen by measurement.
    pub fn default_side(self) -> Side {
        match self {
            Alternative::ListCell => Side::Unsafe,
        }
    }

    /// The Cargo feature that switches to the side opposite the default.
    pub fn alternate_feature(self) -> &'static str {
        match self {
            Alternative::ListCell => "safe-list-cell",
        }
    }

    /// The runtime template that carries the alternate side.
    #[cfg(test)]
    pub fn template(self) -> &'static str {
        match self {
            Alternative::ListCell => include_str!("runtime/list_cell.rs"),
        }
    }

    fn enabled_by(self, preference: Preference) -> bool {
        matches!(
            (preference, self.default_side()),
            (Preference::Safe, Side::Unsafe) | (Preference::Unsafe, Side::Safe)
        )
    }
}

fn parse(value: &str, source: &str) -> Result<Preference, String> {
    match value {
        "safe" => Ok(Preference::Safe),
        "unsafe" => Ok(Preference::Unsafe),
        "default" => Ok(Preference::Default),
        _ => Err(format!(
            "invalid runtime preference {value:?} from {source}; use safe, unsafe or default"
        )),
    }
}

/// Chooses the preference from the layers, highest first.
pub fn resolve(
    argument: Option<Preference>,
    environment: Option<&str>,
) -> Result<Preference, String> {
    let environment = environment
        .map(|value| parse(value, "the EXN_PREFER environment variable"))
        .transpose()?;
    Ok(argument
        .or(environment)
        .unwrap_or_else(Preference::built_in))
}

/// Resolves the preference from the real environment.
pub fn resolve_from_environment(argument: Option<Preference>) -> Result<Preference, String> {
    resolve(argument, std::env::var("EXN_PREFER").ok().as_deref())
}

/// The alternate features to enable by default in the generated manifest.
pub fn enabled_features(preference: Preference) -> Vec<&'static str> {
    Alternative::ALL
        .into_iter()
        .filter(|alternative| alternative.enabled_by(preference))
        .map(Alternative::alternate_feature)
        .collect()
}

pub fn all_features() -> impl Iterator<Item = &'static str> {
    Alternative::ALL
        .into_iter()
        .map(Alternative::alternate_feature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[cfg(not(target_os = "wasi"))]
    use std::path::Path;

    // Fails to compile when a variant is added without being listed in ALL.
    fn listed(alternative: Alternative) -> usize {
        match alternative {
            Alternative::ListCell => 0,
        }
    }

    #[test]
    fn every_alternative_is_listed_once() {
        let indexes: BTreeSet<_> = Alternative::ALL.into_iter().map(listed).collect();
        assert_eq!(indexes.len(), Alternative::ALL.len());
    }

    fn features_named(text: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut rest = text;
        while let Some(at) = rest.find("feature = \"") {
            rest = &rest[at + "feature = \"".len()..];
            if let Some(end) = rest.find('"') {
                found.insert(rest[..end].to_owned());
            }
        }
        found
    }

    #[test]
    fn every_registered_template_uses_its_feature() {
        for alternative in Alternative::ALL {
            let wanted = alternative.alternate_feature();
            assert!(
                features_named(alternative.template()).contains(wanted),
                "{wanted} is not used by its template"
            );
        }
    }

    // Reads the template directory, which a sandboxed WASI test run cannot.
    #[cfg(not(target_os = "wasi"))]
    #[test]
    fn every_feature_in_the_templates_is_registered() {
        let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime");
        let mut in_templates = BTreeSet::new();
        for entry in std::fs::read_dir(runtime).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "rs") {
                in_templates.extend(features_named(&std::fs::read_to_string(path).unwrap()));
            }
        }
        // Features that belong to other templates (network support) are not
        // safe or unsafe alternatives.
        for other in ["tcp", "udp"] {
            in_templates.remove(other);
        }
        let registered: BTreeSet<_> = all_features().map(str::to_owned).collect();
        assert_eq!(in_templates, registered);
    }

    fn layers(
        argument: Option<Preference>,
        environment: Option<&str>,
    ) -> Result<Preference, String> {
        resolve(argument, environment)
    }

    #[test]
    fn layers_override_in_order() {
        assert_eq!(layers(None, None), Ok(Preference::built_in()));
        assert_eq!(layers(None, Some("safe")), Ok(Preference::Safe));
        assert_eq!(
            layers(Some(Preference::Unsafe), Some("safe")),
            Ok(Preference::Unsafe)
        );
        assert_eq!(
            layers(Some(Preference::Default), Some("safe")),
            Ok(Preference::Default)
        );
        assert_eq!(layers(None, Some("default")), Ok(Preference::Default));
    }

    #[test]
    fn invalid_layers_name_their_source() {
        let error = layers(None, Some("fast")).unwrap_err();
        assert!(error.contains("EXN_PREFER"), "{error}");
        // A bad lower layer is reported even when a higher layer decides.
        assert!(layers(Some(Preference::Safe), Some("fast")).is_err());
    }

    #[test]
    fn preferences_pick_sides() {
        assert!(enabled_features(Preference::Default).is_empty());
        assert!(enabled_features(Preference::Unsafe).is_empty());
        assert_eq!(enabled_features(Preference::Safe), ["safe-list-cell"]);
    }
}
