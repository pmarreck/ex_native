#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Filename {
    Basename(bool),
    Dirname,
    Extension,
    Rootname(bool),
    Split,
    Type,
    Relative,
    Join(bool),
    JoinMany(bool),
}

impl Filename {
    pub(super) fn resolve(function: &str, arity: usize, path: bool) -> Option<Self> {
        match (function, arity) {
            ("basename", 1 | 2) => Some(Self::Basename(arity == 2)),
            ("dirname", 1) => Some(Self::Dirname),
            ("extension", 1) if !path => Some(Self::Extension),
            ("extname", 1) if path => Some(Self::Extension),
            ("rootname", 1 | 2) => Some(Self::Rootname(arity == 2)),
            ("split", 1) => Some(Self::Split),
            ("pathtype", 1) if !path => Some(Self::Type),
            ("type", 1) if path => Some(Self::Type),
            ("relative", 1) if path => Some(Self::Relative),
            ("join", 2) => Some(Self::Join(path)),
            ("join", 1) => Some(Self::JoinMany(path)),
            _ => None,
        }
    }

    pub(super) fn name(self, path: bool) -> &'static str {
        match (self, path) {
            (Self::Basename(false), false) => "filename.basename/1",
            (Self::Basename(true), false) => "filename.basename/2",
            (Self::Dirname, false) => "filename.dirname/1",
            (Self::Extension, false) => "filename.extension/1",
            (Self::Rootname(false), false) => "filename.rootname/1",
            (Self::Rootname(true), false) => "filename.rootname/2",
            (Self::Split, false) => "filename.split/1",
            (Self::Type, false) => "filename.pathtype/1",
            (Self::Basename(false), true) => "Path.basename/1",
            (Self::Basename(true), true) => "Path.basename/2",
            (Self::Dirname, true) => "Path.dirname/1",
            (Self::Extension, true) => "Path.extname/1",
            (Self::Rootname(false), true) => "Path.rootname/1",
            (Self::Rootname(true), true) => "Path.rootname/2",
            (Self::Split, true) => "Path.split/1",
            (Self::Type, true) => "Path.type/1",
            (Self::Relative, _) => "Path.relative/1",
            (Self::Join(false), _) => "filename.join/2",
            (Self::Join(true), _) => "Path.join/2",
            (Self::JoinMany(false), _) => "filename.join/1",
            (Self::JoinMany(true), _) => "Path.join/1",
        }
    }
}
