//! Minimal Erlang `.app.src` manifest reader for rebar3 dependencies
//! (such as `telemetry`, `telemetry_poller`, and `idna`) when no Mix
//! project definition is used.
use super::{Application, Manifest, Term};
use std::fs;
use std::path::{Path, PathBuf};

const OTP_CORE: &[&str] = &["kernel", "stdlib", "elixir"];

pub(super) fn read(root: &Path, expected: &str) -> Result<Option<Manifest>, String> {
    let app_src = root.join("src").join(format!("{expected}.app.src"));
    if !app_src.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let text = fs::read_to_string(&app_src).map_err(|e| format!("{}: {e}", app_src.display()))?;
    parse_manifest(&text, &app_src.display().to_string()).map(Some)
}

fn parse_manifest(text: &str, label: &str) -> Result<Manifest, String> {
    let mut parser = Parser::new(text);
    let term = parser
        .term()
        .map_err(|e| format!("{label}: invalid .app.src ({e})"))?;
    let Term::Tuple(parts) = term else {
        return Err(format!("{label}: expected {{application, ...}}"));
    };
    let [
        Term::Atom(tag),
        Term::Atom(app),
        Term::List {
            items: props,
            tail: None,
        },
    ] = parts.as_slice()
    else {
        return Err(format!("{label}: expected {{application, Name, Props}}"));
    };
    if tag != "application" {
        return Err(format!("{label}: expected application tuple, got {tag}"));
    }

    let mut version = "0.0.0".to_owned();
    let mut application = Application::default();
    let mut optional = std::collections::BTreeSet::new();
    for prop in props {
        let Term::Tuple(pair) = prop else { continue };
        let [Term::Atom(key), value] = pair.as_slice() else {
            continue;
        };
        match key.as_str() {
            "vsn" => {
                if let Some(s) = charlist_string(value) {
                    version = s;
                }
            }
            "mod" => {
                if let Term::Tuple(mod_pair) = value
                    && let [Term::Atom(module), arg] = mod_pair.as_slice()
                {
                    application.start = Some((module.clone(), arg.clone()));
                }
            }
            "applications" => {
                if let Term::List { items, tail: None } = value {
                    for item in items {
                        if let Term::Atom(name) = item
                            && !OTP_CORE.contains(&name.as_str())
                        {
                            application.extra.push((name.clone(), false));
                        }
                    }
                }
            }
            "optional_applications" => {
                let Term::List { items, tail: None } = value else {
                    return Err(format!("{label}: expected optional application list"));
                };
                for item in items {
                    let Term::Atom(name) = item else {
                        return Err(format!("{label}: expected optional application atom"));
                    };
                    optional.insert(name);
                }
            }
            "included_applications" => {
                if let Term::List { items, tail: None } = value {
                    for item in items {
                        if let Term::Atom(name) = item {
                            application.included.push(name.clone());
                        }
                    }
                }
            }
            "env" => {
                if let Term::List { items, tail: None } = value {
                    for entry in items {
                        if let Term::Tuple(kv) = entry
                            && let [Term::Atom(k), v] = kv.as_slice()
                        {
                            application.defaults.push((k.clone(), v.clone()));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Properties in an Erlang application resource are unordered.
    for (name, is_optional) in &mut application.extra {
        *is_optional = optional.contains(&*name);
    }
    Ok(Manifest {
        app: app.clone(),
        version,
        config_path: PathBuf::from(super::super::DEFAULT_CONFIG),
        deps_path: None,
        elixir: None,
        application,
        paths: Vec::new(),
        erlang_paths: vec![PathBuf::from("src")],
        deps: Vec::new(),
    })
}

fn charlist_string(term: &Term) -> Option<String> {
    match term {
        Term::Binary(bytes) => std::str::from_utf8(bytes).ok().map(str::to_owned),
        Term::List { items, tail: None } => {
            let mut out = String::with_capacity(items.len());
            for item in items {
                let Term::Integer(exnative_syntax::term::Integer::Small(code)) = item else {
                    return None;
                };
                out.push(char::from_u32(u32::try_from(*code).ok()?)?);
            }
            Some(out)
        }
        _ => None,
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                b'%' => {
                    while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn term(&mut self) -> Result<Term, String> {
        let Some(ch) = self.peek() else {
            return Err("unexpected end of input".into());
        };
        match ch {
            b'{' => self.tuple(),
            b'[' => self.list(),
            b'"' => self.string(),
            b'\'' => self.quoted_atom(),
            b'#' => self.map(),
            b'<' => self.binary(),
            b'-' | b'0'..=b'9' => self.integer(),
            b'a'..=b'z' => self.atom(),
            other => Err(format!("unexpected byte {:?}", other as char)),
        }
    }

    fn tuple(&mut self) -> Result<Term, String> {
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Term::Tuple(items));
        }
        loop {
            items.push(self.term()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Term::Tuple(items));
                }
                _ => return Err("expected ',' or '}' in tuple".into()),
            }
        }
    }

    fn list(&mut self) -> Result<Term, String> {
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Term::List { items, tail: None });
        }
        loop {
            items.push(self.term()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'|') => {
                    self.pos += 1;
                    let tail = self.term()?;
                    if self.peek() != Some(b']') {
                        return Err("expected ']' after list tail".into());
                    }
                    self.pos += 1;
                    return Ok(Term::List {
                        items,
                        tail: Some(Box::new(tail)),
                    });
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Term::List { items, tail: None });
                }
                _ => return Err("expected ',', '|', or ']' in list".into()),
            }
        }
    }

    fn map(&mut self) -> Result<Term, String> {
        self.pos += 1;
        if self.peek() != Some(b'{') {
            return Err("expected '{' after '#'".into());
        }
        self.pos += 1;
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Term::Map(entries));
        }
        loop {
            let key = self.term()?;
            self.skip_ws();
            if self.bytes.get(self.pos..self.pos + 2) != Some(b"=>") {
                return Err("expected '=>' in map".into());
            }
            self.pos += 2;
            let value = self.term()?;
            entries.push((key, value));
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Term::Map(entries));
                }
                _ => return Err("expected ',' or '}' in map".into()),
            }
        }
    }

    fn binary(&mut self) -> Result<Term, String> {
        if self.bytes.get(self.pos..self.pos + 2) != Some(b"<<") {
            return Err("expected '<<'".into());
        }
        self.pos += 2;
        let mut bytes = Vec::new();
        if self.peek() == Some(b'>') && self.bytes.get(self.pos..self.pos + 2) == Some(b">>") {
            self.pos += 2;
            return Ok(Term::Binary(bytes));
        }
        if self.peek() == Some(b'"') {
            bytes = self.escaped_string(b'"')?.into_bytes();
        }
        self.skip_ws();
        if self.bytes.get(self.pos..self.pos + 2) != Some(b">>") {
            return Err("expected '>>'".into());
        }
        self.pos += 2;
        Ok(Term::Binary(bytes))
    }

    fn string(&mut self) -> Result<Term, String> {
        let text = self.escaped_string(b'"')?;
        let items = text
            .chars()
            .map(|c| Term::Integer(exnative_syntax::term::Integer::Small(c as i64)))
            .collect();
        Ok(Term::List { items, tail: None })
    }

    fn quoted_atom(&mut self) -> Result<Term, String> {
        Ok(Term::Atom(self.escaped_string(b'\'')?))
    }

    fn escaped_string(&mut self, quote: u8) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == quote {
                return Ok(out);
            }
            if b == b'\\' && self.pos < self.bytes.len() {
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => out.push(other as char),
                }
            } else {
                out.push(b as char);
            }
        }
        Err("unterminated string".into())
    }

    fn atom(&mut self) -> Result<Term, String> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'@'
            )
        {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        Ok(Term::Atom(text.to_owned()))
    }

    fn integer(&mut self) -> Result<Term, String> {
        let start = self.pos;
        if self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let value: i64 = text.parse().map_err(|e| format!("bad int {text}: {e}"))?;
        Ok(Term::Integer(exnative_syntax::term::Integer::Small(value)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rebar_app_src_manifests() {
        let manifest = parse_manifest(
            r#"{application,telemetry_poller,
                [{description,"Metrics"},
                 {vsn,"1.3.0"},
                 {mod,{telemetry_poller_app,[]}},
                 {applications,[kernel,stdlib,telemetry,xmerl]},
                 {optional_applications,[xmerl]},
                 {doc,#{main => "readme"}},
                 {env,[]}]}.
"#,
            "telemetry_poller.app.src",
        )
        .unwrap();
        assert_eq!(manifest.app, "telemetry_poller");
        assert_eq!(manifest.version, "1.3.0");
        assert_eq!(
            manifest.application.extra,
            vec![("telemetry".to_owned(), false), ("xmerl".to_owned(), true)]
        );
        assert_eq!(
            manifest.application.start.as_ref().map(|(m, _)| m.as_str()),
            Some("telemetry_poller_app")
        );
        assert!(manifest.paths.is_empty());
        assert_eq!(manifest.erlang_paths, vec![PathBuf::from("src")]);
    }
}
