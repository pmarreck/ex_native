//! Corpora of Elixir source for the test tools: a directory of files, or
//! a bundle, the inputs tests/parser/enumerate.exs and derive.exs write
//! into one file (a u32 length and a path, a u32 length and a text, per
//! input, lengths big-endian). Nothing here is used by the parser.

use std::collections::HashMap;

/// A corpus's inputs: files under a directory, or a bundle's records.
pub enum Corpus {
    Dir(String),
    Bundle(HashMap<String, Vec<u8>>),
}

/// The records of the bundle at `path`, by relative path.
pub fn read_bundle(path: &str) -> Result<HashMap<String, Vec<u8>>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let mut records = HashMap::new();
    let mut at = 0usize;
    let field = |at: &mut usize| -> Result<Vec<u8>, String> {
        let malformed = || format!("{path}: a bundle ends inside a record");
        let size = bytes.get(*at..*at + 4).ok_or_else(malformed)?;
        let size = u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize;
        let value = bytes.get(*at + 4..*at + 4 + size).ok_or_else(malformed)?;
        *at += 4 + size;
        Ok(value.to_vec())
    };
    while at < bytes.len() {
        let name = String::from_utf8(field(&mut at)?)
            .map_err(|_| format!("{path}: a record path that is not UTF-8"))?;
        let text = field(&mut at)?;
        if records.insert(name.clone(), text).is_some() {
            return Err(format!("{path}: {name} appears twice"));
        }
    }
    Ok(records)
}

impl Corpus {
    /// Reads `location`: a bundle when it ends in `.bundle`, else a directory.
    pub fn open(location: &str) -> Result<Corpus, String> {
        match location.ends_with(".bundle") {
            true => Ok(Corpus::Bundle(read_bundle(location)?)),
            false => Ok(Corpus::Dir(location.to_string())),
        }
    }

    /// The bytes of the input at `relative`, its path inside the corpus.
    pub fn source(&self, relative: &str) -> Result<Vec<u8>, String> {
        match self {
            Corpus::Dir(dir) => {
                let path = format!("{dir}/{relative}");
                std::fs::read(&path).map_err(|error| format!("{path}: {error}"))
            }
            Corpus::Bundle(records) => records
                .get(relative)
                .cloned()
                .ok_or_else(|| format!("{relative}: not in the bundle")),
        }
    }
}
