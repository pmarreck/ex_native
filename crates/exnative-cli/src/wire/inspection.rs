//! How the default inspectors print a struct.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructInspection {
    pub name: String,
    pub labels: BTreeMap<String, String>,
    /// Set if the struct derives Inspect with options that hide a field.
    #[serde(default)]
    pub derived: Option<Box<DerivedInspection>>,
}

impl StructInspection {
    pub fn shows(&self, field: &str) -> bool {
        field != "__exception__"
            && self
                .derived
                .as_ref()
                .is_none_or(|derived| derived.shown.iter().any(|shown| shown == field))
    }

    /// The default of a field that is left out while it has that value.
    pub fn optional(&self, field: &str) -> Option<&DefaultValue> {
        self.derived.as_ref()?.optional.get(field)
    }

    /// Whether `...` stands for fields that are never shown.
    pub fn is_partial(&self) -> bool {
        self.derived.as_ref().is_some_and(|derived| derived.partial)
    }

    /// What encloses the fields.
    pub fn delimiters(&self) -> (String, &'static str) {
        let name = &self.name;
        if self.is_partial() {
            (format!("#{name}<"), ">")
        } else {
            (format!("%{name}{{"), "}")
        }
    }
}

/// What `@derive {Inspect, options}` shows of a struct.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedInspection {
    pub shown: Vec<String>,
    pub optional: BTreeMap<String, DefaultValue>,
    pub partial: bool,
}

/// A default that a field's value can be compared with.
#[derive(Clone, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DefaultValue {
    Atom(String),
    Integer(i64),
    Float(f64),
    Binary(Vec<u8>),
    List(Vec<DefaultValue>),
    Tuple(Vec<DefaultValue>),
    EmptyMap,
}
