//! The closed set of names in the reachability report. The report uses the
//! same spelling and order as a string-keyed map. Only declared names can
//! enter it, including names used solely by project and target selection.
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub(crate) struct Capability(&'static str);

impl Capability {
    pub(crate) fn name(self) -> &'static str {
        self.0
    }
}

impl From<Capability> for String {
    fn from(value: Capability) -> Self {
        value.0.into()
    }
}

macro_rules! capabilities {
    ($($key:ident => $name:literal,)+) => {
        impl Capability {
            $(pub(crate) const $key: Self = Self($name);)+
        }

        #[test]
        fn capability_report_preserves_names_and_order() {
            use std::collections::BTreeMap;

            const ALL: &[Capability] = &[$(Capability::$key,)+];
            assert!(ALL.windows(2).all(|pair| pair[0] < pair[1]));
            let typed: BTreeMap<_, _> = ALL.iter().copied().zip(0..).collect();
            let names: BTreeMap<_, _> = ALL.iter().map(|cap| cap.name()).zip(0..).collect();
            assert_eq!(serde_json::to_vec(&typed).unwrap(), serde_json::to_vec(&names).unwrap());
            for cap in ALL {
                assert_eq!(typed.get(cap), names.get(cap.name()));
            }
        }
    };
}

include!("capability/catalog.rs");
