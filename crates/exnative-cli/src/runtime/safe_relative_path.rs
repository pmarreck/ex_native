enum FilelibName {
    Binary(Binary),
    Characters(Vec<u32>),
}

impl FilelibName {
    fn components(self) -> Option<Vec<Self>> {
        match self {
            Self::Binary(bytes) => (filename_prefix(bytes.as_bytes()).0 == "relative").then(|| {
                filename_split(bytes)
                    .into_iter()
                    .map(Self::Binary)
                    .collect()
            }),
            Self::Characters(points) => {
                if !points_are_relative(&points) {
                    return None;
                }
                Some(
                    points
                        .split(|&point| u8::try_from(point).is_ok_and(filename_separator))
                        .filter(|part| !part.is_empty())
                        .map(|part| Self::Characters(part.to_vec()))
                        .collect(),
                )
            }
        }
    }

    fn is_relative(&self) -> bool {
        match self {
            Self::Binary(bytes) => filename_prefix(bytes.as_bytes()).0 == "relative",
            Self::Characters(points) => points_are_relative(points),
        }
    }

    fn is_ascii(&self, expected: &[u8]) -> bool {
        match self {
            Self::Binary(bytes) => bytes.as_bytes() == expected,
            Self::Characters(points) => points
                .iter()
                .copied()
                .eq(expected.iter().copied().map(u32::from)),
        }
    }

    fn bytes(&self) -> Option<std::borrow::Cow<'_, [u8]>> {
        match self {
            Self::Binary(bytes) => Some(std::borrow::Cow::Borrowed(bytes.as_bytes())),
            Self::Characters(points) => {
                let text: String = points
                    .iter()
                    .copied()
                    .map(char::from_u32)
                    .collect::<Option<_>>()?;
                Some(std::borrow::Cow::Owned(text.into_bytes()))
            }
        }
    }
}

fn points_are_relative(points: &[u32]) -> bool {
    let mut prefix = [0; 3];
    for (&point, byte) in points.iter().zip(&mut prefix) {
        *byte = u8::try_from(point).unwrap_or(0);
    }
    filename_prefix(&prefix[..points.len().min(3)]).0 == "relative"
}

fn filelib_function_clause() -> RuntimeError {
    RuntimeError::FunctionClause(":filename.do_flatten/2")
}

enum RelativePathStep {
    Name(FilelibName),
    EndLink,
}

fn safe_relative_path(
    path: Option<FilelibName>,
    cwd: Option<FilelibName>,
) -> Result<Option<FilelibName>, RuntimeError> {
    let path = path.ok_or_else(filelib_function_clause)?;
    let Some(parts) = path.components() else {
        return Ok(None);
    };
    let cwd = match cwd {
        Some(FilelibName::Characters(points)) if points.is_empty() => {
            Some(FilelibName::Characters(vec![u32::from(b'.')]))
        }
        other => other,
    };
    let mut remaining: Vec<_> = parts
        .into_iter()
        .rev()
        .map(RelativePathStep::Name)
        .collect();
    let mut resolved = Vec::new();
    let mut links = std::collections::BTreeSet::new();
    while let Some(step) = remaining.pop() {
        let RelativePathStep::Name(part) = step else {
            // A later path segment may revisit a link whose expansion has finished.
            links.clear();
            continue;
        };
        if part.is_ascii(b".") {
            continue;
        }
        if part.is_ascii(b"..") {
            if resolved.pop().is_none() {
                return Ok(None);
            }
            continue;
        }
        if !part.is_relative() {
            return Ok(None);
        }

        // The name of the base directory is only used when probing an actual component.
        let directory = cwd.as_ref().ok_or_else(filelib_function_clause)?;
        let Some((prefix, candidate)) = relative_link_lookup(directory, &resolved, &part)? else {
            resolved.push(part);
            continue;
        };
        let Ok(target) = read_local_link_text(&candidate) else {
            resolved.push(part);
            continue;
        };
        if !links.insert(filename_join_bytes(&prefix, target.as_bytes())) {
            return Ok(None);
        }
        let target = FilelibName::Characters(target.chars().map(u32::from).collect());
        let Some(target_parts) = target.components() else {
            return Ok(None);
        };
        remaining.push(RelativePathStep::EndLink);
        remaining.extend(target_parts.into_iter().rev().map(RelativePathStep::Name));
    }
    joined_relative_name(resolved).map(Some)
}

fn relative_link_lookup(
    cwd: &FilelibName,
    resolved: &[FilelibName],
    part: &FilelibName,
) -> Result<Option<(Vec<u8>, Vec<u8>)>, RuntimeError> {
    let mixed = std::iter::once(cwd)
        .chain(resolved)
        .chain([part])
        .any(|name| matches!(name, FilelibName::Binary(_)));
    let encoded = std::iter::once(cwd)
        .chain(resolved)
        .chain([part])
        .map(FilelibName::bytes)
        .collect::<Option<Vec<_>>>();
    let Some(mut encoded) = encoded else {
        return if mixed {
            Err(RuntimeError::BifArgument(""))
        } else {
            Ok(None)
        };
    };
    let last = encoded.pop().expect("path segment");
    let mut prefix = encoded[0].to_vec();
    for component in &encoded[1..] {
        prefix = filename_join_bytes(&prefix, component);
    }
    let candidate = filename_join_bytes(&prefix, &last);
    Ok(Some((prefix, candidate)))
}

fn joined_relative_name(parts: Vec<FilelibName>) -> Result<FilelibName, RuntimeError> {
    if parts
        .iter()
        .any(|part| matches!(part, FilelibName::Binary(_)))
    {
        let mut result = Vec::new();
        for part in &parts {
            if !result.is_empty() {
                result.push(b'/');
            }
            result.extend_from_slice(&part.bytes().ok_or(RuntimeError::BifArgument(""))?);
        }
        Ok(FilelibName::Binary(Binary::from_buffer(result)))
    } else {
        let mut result = Vec::new();
        for part in parts {
            let FilelibName::Characters(points) = part else {
                unreachable!("a resolved character path has only character segments");
            };
            if !result.is_empty() {
                result.push(u32::from(b'/'));
            }
            result.extend(points);
        }
        Ok(FilelibName::Characters(result))
    }
}
