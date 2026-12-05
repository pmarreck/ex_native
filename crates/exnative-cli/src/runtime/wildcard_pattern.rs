#[derive(Clone, Copy, PartialEq, Eq)]
enum WildcardChar {
    Syntax(char),
    Quoted(char),
}

impl WildcardChar {
    fn character(self) -> char {
        match self {
            Self::Syntax(value) | Self::Quoted(value) => value,
        }
    }
}

#[derive(Clone)]
enum WildcardPiece {
    Literal(char),
    One,
    Star,
    TerminalStar,
    DoubleStar,
    Set(Vec<(char, char)>),
    Alternatives(Vec<Vec<WildcardPiece>>),
}

enum WildcardSyntax {
    Empty,
    MissingDelimiter,
    NestedAlternatives {
        prefix: Vec<WildcardPiece>,
        arms: Vec<Vec<WildcardPiece>>,
    },
}

enum WildcardComponent {
    Literal(String),
    Descendants,
    Match(WildcardMatcher),
}

impl WildcardComponent {
    fn compile(source: &str) -> Result<Self, WildcardSyntax> {
        let mut input = source.chars();
        let mut tokens = Vec::new();
        while let Some(character) = input.next() {
            if character == '\\' {
                if let Some(literal) = input.next() {
                    tokens.push(WildcardChar::Quoted(literal));
                }
            } else {
                tokens.push(WildcardChar::Syntax(character));
            }
        }
        let pieces = WildcardParser::new(&tokens).sequence(false)?;
        if matches!(pieces.as_slice(), [WildcardPiece::DoubleStar]) {
            return Ok(Self::Descendants);
        }
        let literal = pieces
            .iter()
            .map(|piece| match piece {
                WildcardPiece::Literal(character) => Some(*character),
                _ => None,
            })
            .collect::<Option<String>>();
        Ok(match literal {
            Some(literal) => Self::Literal(literal),
            None => Self::Match(WildcardMatcher::compile(&pieces)),
        })
    }

    fn matches(&self, filename: &str) -> bool {
        match self {
            Self::Literal(expected) => filename == expected,
            Self::Descendants => true,
            Self::Match(compiled) => compiled.matches(filename),
        }
    }
}

struct WildcardParser<'a> {
    tokens: &'a [WildcardChar],
    offset: usize,
}

impl<'a> WildcardParser<'a> {
    fn new(tokens: &'a [WildcardChar]) -> Self {
        Self { tokens, offset: 0 }
    }

    fn peek(&self) -> Option<WildcardChar> {
        self.tokens.get(self.offset).copied()
    }

    fn sequence(&mut self, in_alternative: bool) -> Result<Vec<WildcardPiece>, WildcardSyntax> {
        use WildcardChar::Syntax;
        use WildcardPiece::*;

        let mut pieces = Vec::new();
        while let Some(token) = self.peek() {
            if in_alternative && matches!(token, Syntax(',' | '}')) {
                return Ok(pieces);
            }
            self.offset += 1;
            let piece = match token {
                Syntax('?') => One,
                Syntax('*') => {
                    let pair = self.peek() == Some(Syntax('*'));
                    self.offset += usize::from(pair);
                    match (pair, self.peek().is_none()) {
                        (true, true) => DoubleStar,
                        (false, true) => TerminalStar,
                        _ => Star,
                    }
                }
                Syntax('[') => self.charset().map_or(Literal('['), Set),
                Syntax('{') => {
                    let mut arms = self.alternatives()?;
                    if in_alternative {
                        // OTP diagnoses this private parser state after the nested
                        // alternation has consumed the rest of the component.
                        let suffix = self.sequence(false)?;
                        for arm in &mut arms {
                            arm.extend(suffix.iter().cloned());
                        }
                        return Err(WildcardSyntax::NestedAlternatives {
                            prefix: pieces,
                            arms,
                        });
                    }
                    Alternatives(arms)
                }
                other => Literal(other.character()),
            };
            pieces.push(piece);
        }
        if in_alternative {
            Err(WildcardSyntax::MissingDelimiter)
        } else {
            Ok(pieces)
        }
    }

    fn alternatives(&mut self) -> Result<Vec<Vec<WildcardPiece>>, WildcardSyntax> {
        let mut arms = Vec::new();
        loop {
            arms.push(self.sequence(true)?);
            match self.peek() {
                Some(WildcardChar::Syntax(',')) => self.offset += 1,
                Some(WildcardChar::Syntax('}')) => {
                    self.offset += 1;
                    return Ok(arms);
                }
                _ => return Err(WildcardSyntax::MissingDelimiter),
            }
        }
    }

    fn charset(&mut self) -> Option<Vec<(char, char)>> {
        use WildcardChar::Syntax;

        let start = self.offset;
        let mut ranges = Vec::new();
        if self.peek() == Some(Syntax(']')) {
            self.offset += 1;
            ranges.push((']', ']'));
        }
        loop {
            let last = self.tokens.get(self.offset..).unwrap_or_default();
            match last {
                [Syntax(lower), Syntax('-'), Syntax(upper), ..] if lower <= upper => {
                    self.offset += 3;
                    ranges.push((*lower, *upper));
                }
                [Syntax(']'), ..] => {
                    self.offset += 1;
                    return Some(ranges);
                }
                [token, ..] => {
                    self.offset += 1;
                    let character = token.character();
                    ranges.push((character, character));
                }
                [] => {
                    self.offset = start;
                    return None;
                }
            }
        }
    }
}

enum WildcardState {
    End,
    Rest,
    Literal(char, usize),
    One(usize),
    Repeat(usize),
    Set(Vec<(char, char)>, usize),
    Branch(Vec<usize>),
}

struct WildcardMatcher {
    states: Vec<WildcardState>,
    entry: usize,
}

impl WildcardMatcher {
    fn compile(pieces: &[WildcardPiece]) -> Self {
        let mut states = vec![WildcardState::End];
        let entry = Self::compile_sequence(pieces, 0, &mut states);
        Self { states, entry }
    }

    fn compile_sequence(
        pieces: &[WildcardPiece],
        mut next: usize,
        states: &mut Vec<WildcardState>,
    ) -> usize {
        for piece in pieces.iter().rev() {
            let state = match piece {
                WildcardPiece::Literal(character) => WildcardState::Literal(*character, next),
                WildcardPiece::One => WildcardState::One(next),
                WildcardPiece::Star => WildcardState::Repeat(next),
                WildcardPiece::TerminalStar | WildcardPiece::DoubleStar => WildcardState::Rest,
                WildcardPiece::Set(ranges) => WildcardState::Set(ranges.clone(), next),
                WildcardPiece::Alternatives(arms) => WildcardState::Branch(
                    arms.iter()
                        .map(|arm| Self::compile_sequence(arm, next, states))
                        .collect(),
                ),
            };
            next = states.len();
            states.push(state);
        }
        next
    }

    fn matches(&self, filename: &str) -> bool {
        // States refer to earlier entries, except for a repeat that consumes
        // one more character. Two rows suffice to evaluate both dependencies.
        let mut current = vec![false; self.states.len()];
        let mut suffix = current.clone();
        self.evaluate(None, &mut suffix, &current);
        for character in filename.chars().rev() {
            self.evaluate(Some(character), &mut current, &suffix);
            std::mem::swap(&mut current, &mut suffix);
        }
        suffix[self.entry]
    }

    fn evaluate(&self, head: Option<char>, current: &mut [bool], suffix: &[bool]) {
        for (index, state) in self.states.iter().enumerate() {
            current[index] = match state {
                WildcardState::End => head.is_none(),
                WildcardState::Rest => true,
                WildcardState::Literal(expected, next) => head == Some(*expected) && suffix[*next],
                WildcardState::One(next) => head.is_some() && suffix[*next],
                WildcardState::Repeat(next) => current[*next] || (head.is_some() && suffix[index]),
                WildcardState::Set(ranges, next) => {
                    head.is_some_and(|value| {
                        ranges
                            .iter()
                            .any(|&(low, high)| low <= value && value <= high)
                    }) && suffix[*next]
                }
                WildcardState::Branch(arms) => arms.iter().any(|&arm| current[arm]),
            };
        }
    }
}
