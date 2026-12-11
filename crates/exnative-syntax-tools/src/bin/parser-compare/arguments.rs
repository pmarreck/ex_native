//! parser-compare's command-line arguments: the options main.rs's header
//! describes.

use exnative_syntax::parse::Options;
use std::collections::BTreeMap;

pub(crate) struct Arguments {
    pub(crate) frames: String,
    pub(crate) options: Options,
    pub(crate) matching: Option<String>,
    pub(crate) write_matching: Option<String>,
    pub(crate) placed: Option<String>,
    pub(crate) write_placed: Option<String>,
    pub(crate) placed_at_least: usize,
    pub(crate) worded: Option<String>,
    pub(crate) write_worded: Option<String>,
    pub(crate) worded_at_least: usize,
    pub(crate) accepted_at_least: usize,
    pub(crate) context: Option<usize>,
    pub(crate) list_unsupported: bool,
    pub(crate) require_accepted: bool,
    pub(crate) errors: bool,
    pub(crate) messages: bool,
    pub(crate) warnings: WarningArguments,
    pub(crate) corpora: BTreeMap<String, String>,
}

/// The warnings comparison: the oracle's warnings frames, the inputs
/// whose warnings the parser does not reproduce yet, and for a bundle, how
/// many such inputs there may be at most.
#[derive(Default)]
pub(crate) struct WarningArguments {
    pub(crate) frames: Option<String>,
    pub(crate) unwarned: Option<String>,
    pub(crate) write_unwarned: Option<String>,
    pub(crate) unwarned_at_most: Option<usize>,
}

pub(crate) fn arguments() -> Result<Arguments, String> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut set, mut matching, mut write_matching) = (None, None, None, None);
    let (mut placed, mut write_placed, mut placed_at_least) = (None, None, 0);
    let (mut worded, mut write_worded, mut worded_at_least) = (None, None, 0);
    let mut accepted_at_least = 0;
    let mut context = None;
    let mut list_unsupported = false;
    let mut require_accepted = false;
    let mut errors = false;
    let mut messages = false;
    let mut warnings = WarningArguments::default();
    let mut corpora = BTreeMap::new();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => frames = Some(value()?),
            "--set" => set = Some(value()?),
            "--matching" => matching = Some(value()?),
            "--write-matching" => write_matching = Some(value()?),
            "--placed" => placed = Some(value()?),
            "--write-placed" => write_placed = Some(value()?),
            "--worded" => worded = Some(value()?),
            "--write-worded" => write_worded = Some(value()?),
            "--worded-at-least" => {
                let text = value()?;
                worded_at_least = text
                    .parse()
                    .map_err(|_| format!("--worded-at-least needs a number, got {text}"))?;
            }
            "--placed-at-least" => {
                let text = value()?;
                placed_at_least = text
                    .parse()
                    .map_err(|_| format!("--placed-at-least needs a number, got {text}"))?;
            }
            "--accepted-at-least" => {
                let text = value()?;
                accepted_at_least = text
                    .parse()
                    .map_err(|_| format!("--accepted-at-least needs a number, got {text}"))?;
            }
            "--list-unsupported" => list_unsupported = true,
            "--require-accepted" => require_accepted = true,
            "--errors" => errors = true,
            "--messages" => messages = true,
            "--warnings" => warnings.frames = Some(value()?),
            "--unwarned" => warnings.unwarned = Some(value()?),
            "--write-unwarned" => warnings.write_unwarned = Some(value()?),
            "--unwarned-at-most" => {
                let text = value()?;
                warnings.unwarned_at_most = Some(
                    text.parse()
                        .map_err(|_| format!("--unwarned-at-most needs a number, got {text}"))?,
                );
            }
            "--context" => {
                let text = value()?;
                context = Some(
                    text.parse()
                        .map_err(|_| format!("--context needs a number, got {text}"))?,
                );
            }
            _ => {
                let (name, dir) = arg
                    .split_once('=')
                    .ok_or_else(|| format!("expected NAME=DIR, got {arg}"))?;
                if corpora.insert(name.to_owned(), dir.to_owned()).is_some() {
                    return Err(format!("corpus {name} given twice"));
                }
            }
        }
    }
    let options = match set.as_deref() {
        Some("tokens") => Options {
            columns: true,
            token_metadata: true,
        },
        Some("columns") => Options {
            columns: true,
            token_metadata: false,
        },
        Some("plain") => Options::default(),
        other => {
            return Err(format!(
                "--set must be tokens, columns or plain, got {other:?}"
            ));
        }
    };
    let frames = frames.ok_or("--frames is required")?;
    Ok(Arguments {
        frames,
        options,
        matching,
        write_matching,
        placed,
        write_placed,
        placed_at_least,
        worded,
        write_worded,
        worded_at_least,
        accepted_at_least,
        context,
        list_unsupported,
        require_accepted,
        messages,
        errors,
        warnings,
        corpora,
    })
}
