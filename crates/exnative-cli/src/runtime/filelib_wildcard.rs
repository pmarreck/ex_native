enum WildcardDirectory {
    Current { include_hidden: bool },
    Explicit(String),
}

struct WildcardPath {
    root: String,
    parts: Vec<WildcardComponent>,
}

impl WildcardPath {
    fn compile(pattern: &str) -> Result<Self, WildcardSyntax> {
        let (root, body) = wildcard_root(pattern);
        let parts = body
            .split('/')
            .filter(|&component| !component.is_empty())
            .map(WildcardComponent::compile)
            .collect::<Result<Vec<_>, _>>()?;
        if root.is_empty() && parts.is_empty() {
            return Err(WildcardSyntax::Empty);
        }
        Ok(Self { root, parts })
    }
}

impl WildcardDirectory {
    fn path(&self, name: &str) -> String {
        if let Self::Explicit(directory) = self
            && wildcard_root(name).0.is_empty()
        {
            return wildcard_join(directory, if name.is_empty() { "." } else { name });
        }
        if name.is_empty() {
            ".".to_owned()
        } else {
            name.to_owned()
        }
    }

    fn entries(&self, name: &str) -> Vec<String> {
        let mut entries = local_directory_names(self.path(name).as_bytes()).unwrap_or_default();
        if matches!(
            self,
            Self::Current {
                include_hidden: false
            }
        ) {
            entries.retain(|name| !name.starts_with('.'));
        }
        entries
    }

    fn is_directory(&self, path: &str) -> bool {
        filesystem_path(self.path(path).as_bytes())
            .is_ok_and(|path| std::fs::metadata(&*path).is_ok_and(|info| info.is_dir()))
    }

    fn exists(&self, path: &str) -> bool {
        let candidate = self.path(path);
        if !filesystem_path(candidate.as_bytes())
            .is_ok_and(|path| std::fs::symlink_metadata(&*path).is_ok())
        {
            return false;
        }
        if cfg!(windows) {
            // Win32 may silently remove ".." after a regular file before
            // asking the filesystem. OTP checks these directories separately.
            return path.match_indices("/..").all(|(index, rest)| {
                let tail = &path[index + rest.len()..];
                !(tail.is_empty() || tail.starts_with('/')) || self.is_directory(&path[..index])
            });
        }
        true
    }
}

fn wildcard_root(pattern: &str) -> (String, &str) {
    if pattern.starts_with('/') {
        let root = if cfg!(windows) && pattern.starts_with("//") {
            "//"
        } else {
            "/"
        };
        return (root.to_owned(), pattern.trim_start_matches('/'));
    }
    if cfg!(windows)
        && let [drive, b':', rest @ ..] = pattern.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        let mut root = format!("{}:", char::from(drive.to_ascii_lowercase()));
        let mut body = &pattern[2..];
        if rest.starts_with(b"/") {
            root.push('/');
            body = body.trim_start_matches('/');
        }
        return (root, body);
    }
    (String::new(), pattern)
}

fn wildcard_join(left: &str, right: &str) -> String {
    if left.is_empty() {
        return right.to_owned();
    }
    if right.is_empty() {
        return left.to_owned();
    }
    if left == "." {
        return right.to_owned();
    }
    String::from_utf8(filename_join_bytes(left.as_bytes(), right.as_bytes()))
        .expect("joining UTF-8 paths preserves UTF-8")
}

enum WildcardVisit {
    Match {
        name: String,
        part: usize,
    },
    Descendant {
        name: String,
        basename: String,
        next: usize,
    },
}

fn filelib_wildcard(
    pattern: &str,
    directory: WildcardDirectory,
) -> Result<Vec<String>, WildcardSyntax> {
    let WildcardPath { mut root, parts } = WildcardPath::compile(pattern)?;
    let mut first_match = 0;
    while let Some(WildcardComponent::Literal(part)) = parts.get(first_match) {
        root = wildcard_join(&root, part);
        first_match += 1;
    }
    if first_match == parts.len() {
        return Ok(if directory.exists(&root) {
            vec![root]
        } else {
            Vec::new()
        });
    }

    let mut results = Vec::new();
    let mut pending = vec![WildcardVisit::Match {
        name: root,
        part: first_match,
    }];
    while let Some(visit) = pending.pop() {
        match visit {
            WildcardVisit::Match { name, part } => match parts.get(part) {
                None => results.push(name),
                Some(WildcardComponent::Descendants) => {
                    add_wildcard_descendants(&mut pending, &directory, &name, part + 1);
                }
                Some(WildcardComponent::Literal(parent)) if parent == ".." => {
                    if directory.is_directory(&name) {
                        pending.push(WildcardVisit::Match {
                            name: wildcard_join(&name, parent),
                            part: part + 1,
                        });
                    }
                }
                Some(component) => {
                    for entry in directory.entries(&name) {
                        if component.matches(&entry) {
                            pending.push(WildcardVisit::Match {
                                name: wildcard_join(&name, &entry),
                                part: part + 1,
                            });
                        }
                    }
                }
            },
            WildcardVisit::Descendant {
                name,
                basename,
                next,
            } => {
                add_wildcard_descendants(&mut pending, &directory, &name, next);
                match parts.get(next) {
                    None => results.push(name),
                    Some(component) if component.matches(&basename) => {
                        pending.push(WildcardVisit::Match {
                            name,
                            part: next + 1,
                        });
                    }
                    Some(_) => {}
                }
            }
        }
    }
    results.sort_unstable();
    Ok(results)
}

fn add_wildcard_descendants(
    pending: &mut Vec<WildcardVisit>,
    directory: &WildcardDirectory,
    name: &str,
    next: usize,
) {
    pending.extend(
        directory
            .entries(name)
            .into_iter()
            .map(|basename| WildcardVisit::Descendant {
                name: wildcard_join(name, &basename),
                basename,
                next,
            }),
    );
}

enum WildcardDiagnosticToken {
    Point(u32),
    Atom(&'static str),
}

fn wildcard_diagnostic_tokens(pieces: &[WildcardPiece]) -> Option<Vec<WildcardDiagnosticToken>> {
    pieces
        .iter()
        .map(|piece| {
            Some(match piece {
                WildcardPiece::Literal(ch) => WildcardDiagnosticToken::Point(u32::from(*ch)),
                WildcardPiece::One => WildcardDiagnosticToken::Atom("question"),
                WildcardPiece::Star => WildcardDiagnosticToken::Atom("star"),
                WildcardPiece::TerminalStar => WildcardDiagnosticToken::Atom("accept"),
                WildcardPiece::DoubleStar => WildcardDiagnosticToken::Atom("double_star"),
                WildcardPiece::Set(_) | WildcardPiece::Alternatives(_) => return None,
            })
        })
        .collect()
}

fn wildcard_text<T>(characters: &List<T>, point: impl Fn(&T) -> Option<char>) -> Option<String> {
    characters.iter().map(point).collect()
}

fn wildcard_atom_directory(name: &str) -> Option<WildcardDirectory> {
    let include_hidden = match name {
        "file" => true,
        "Elixir.Path.Wildcard" => false,
        _ => return None,
    };
    Some(WildcardDirectory::Current { include_hidden })
}
