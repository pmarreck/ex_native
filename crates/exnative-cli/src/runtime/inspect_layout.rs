#[derive(Clone, Copy)]
#[allow(dead_code, reason = "each program prints only some kinds of terms")]
enum SectionStyle {
    Flexible,
    Strict,
    List,
    Keywords,
    Bitstring,
}

impl SectionStyle {
    fn section_color(self) -> InspectColor {
        match self {
            Self::Flexible => InspectColor::Tuple,
            Self::Strict => InspectColor::Map,
            Self::List | Self::Keywords => InspectColor::List,
            Self::Bitstring => InspectColor::Binary,
        }
    }
}

struct ColoredSection {
    start: usize,
    end: usize,
    open: &'static str,
    close: &'static str,
}

fn write_colored(
    output: &mut Vec<u8>,
    flat: &[u8],
    mut start: usize,
    end: usize,
    colors: &mut &[ColoredSection],
) {
    while let Some((color, rest)) = colors.split_first()
        && color.start < end
    {
        debug_assert!(start <= color.start && color.end <= end);
        output.extend_from_slice(&flat[start..color.start]);
        output.extend_from_slice(color.open.as_bytes());
        output.extend_from_slice(&flat[color.start..color.end]);
        output.extend_from_slice(color.close.as_bytes());
        start = color.end;
        *colors = rest;
    }
    output.extend_from_slice(&flat[start..end]);
}

struct InspectionSection {
    start: usize,
    opening_end: usize,
    closing_start: usize,
    end: usize,
    kind: InspectionSectionKind,
    children: Vec<usize>,
}

#[allow(dead_code, reason = "only programs that build Inspect documents have groups")]
enum InspectionSectionKind {
    Container(SectionStyle, Vec<usize>),
    Group(Vec<InspectionBreak>),
}

struct InspectionBreak {
    range: std::ops::Range<usize>,
    padding: u32,
}

struct InspectionLayout {
    width: usize,
    sections: Vec<InspectionSection>,
    active: Vec<usize>,
    roots: Vec<usize>,
}

impl InspectionLayout {
    fn new(width: usize) -> Self {
        Self {
            width,
            sections: Vec::new(),
            active: Vec::new(),
            roots: Vec::new(),
        }
    }

    fn begin_container(&mut self, style: SectionStyle, start: usize, opening_end: usize) {
        self.begin_section(
            InspectionSectionKind::Container(style, Vec::new()),
            start,
            opening_end,
        );
    }

    fn begin_group(&mut self, offset: usize) {
        self.begin_section(InspectionSectionKind::Group(Vec::new()), offset, offset);
    }

    fn begin_section(
        &mut self,
        kind: InspectionSectionKind,
        start: usize,
        opening_end: usize,
    ) {
        self.active.push(self.sections.len());
        self.sections.push(InspectionSection {
            start,
            opening_end,
            closing_start: opening_end,
            end: opening_end,
            kind,
            children: Vec::new(),
        });
    }

    fn separate_at(&mut self, offset: usize) {
        let index = *self
            .active
            .last()
            .expect("separator belongs to a container");
        let InspectionSectionKind::Container(_, separators) = &mut self.sections[index].kind else {
            unreachable!("separator belongs to a container");
        };
        separators.push(offset);
    }

    fn group_break(&mut self, range: std::ops::Range<usize>, padding: u32) {
        let index = *self.active.last().expect("break belongs to a group");
        let InspectionSectionKind::Group(breaks) = &mut self.sections[index].kind else {
            unreachable!("break belongs to a group");
        };
        breaks.push(InspectionBreak { range, padding });
    }

    fn end_section(&mut self, closing_start: usize, end: usize) {
        let index = self.active.pop().expect("container was started");
        let current = &mut self.sections[index];
        if current.opening_end == closing_start
            && current.children.is_empty()
            && !matches!(&current.kind, InspectionSectionKind::Group(breaks) if !breaks.is_empty())
        {
            self.sections.pop();
            return;
        }
        current.closing_start = closing_start;
        current.end = end;
        if let Some(&parent) = self.active.last() {
            self.sections[parent].children.push(index);
        } else {
            self.roots.push(index);
        }
    }

    fn format(self, text: Vec<u8>, mut colors: &[ColoredSection]) -> Vec<u8> {
        if text.len() <= self.width || self.roots.is_empty() {
            if colors.is_empty() {
                return text;
            }
            let mut painted = Vec::with_capacity(text.len());
            write_colored(&mut painted, &text, 0, text.len(), &mut colors);
            return painted;
        }
        let mut output = FormattedInspection {
            flat: &text,
            layout: &self,
            text: Vec::with_capacity(text.len()),
            column: 0,
            colors,
        };
        let mut roots = self.roots.iter().copied().peekable();
        output.range(0, text.len(), 0, &mut roots);
        output.text
    }
}

struct FormattedInspection<'a> {
    flat: &'a [u8],
    layout: &'a InspectionLayout,
    text: Vec<u8>,
    column: usize,
    colors: &'a [ColoredSection],
}

impl FormattedInspection<'_> {
    fn write(&mut self, start: usize, end: usize) {
        write_colored(&mut self.text, self.flat, start, end, &mut self.colors);
        self.column += end - start;
    }

    fn newline(&mut self, indentation: usize) {
        self.text.push(b'\n');
        self.text.extend(std::iter::repeat_n(b' ', indentation));
        self.column = indentation;
    }

    fn range(
        &mut self,
        mut start: usize,
        end: usize,
        indentation: usize,
        children: &mut std::iter::Peekable<impl Iterator<Item = usize>>,
    ) {
        while let Some(index) = children.next_if(|&index| {
            let section = &self.layout.sections[index];
            section.start < end || section.end == end
        }) {
            let section = &self.layout.sections[index];
            self.write(start, section.start);
            self.section(section, indentation);
            start = section.end;
        }
        self.write(start, end);
    }

    fn section(&mut self, section: &InspectionSection, indentation: usize) {
        let width = self.layout.width;
        if self.column.saturating_add(section.end - section.start) <= width {
            self.write(section.start, section.end);
            return;
        }

        let (style, separators) = match &section.kind {
            InspectionSectionKind::Container(style, separators) => (*style, separators),
            InspectionSectionKind::Group(breaks) => {
                let mut start = section.start;
                for InspectionBreak { range, padding } in breaks {
                    self.write(start, range.start);
                    self.newline(indentation + *padding as usize);
                    start = range.end;
                }
                self.write(start, section.end);
                return;
            }
        };
        let strict = match style {
            SectionStyle::Strict | SectionStyle::Keywords => true,
            SectionStyle::List => !section.children.is_empty(),
            SectionStyle::Flexible | SectionStyle::Bitstring => false,
        };
        let inner = indentation
            + if strict || matches!(style, SectionStyle::Bitstring) {
                2
            } else {
                1
            };
        self.write(section.start, section.opening_end);
        if strict {
            self.newline(inner);
        }

        let mut start = section.opening_end;
        let mut children = section.children.iter().copied().peekable();
        let mut separators = separators.iter().copied().peekable();
        while let Some(separator) = separators.next() {
            self.range(start, separator, inner, &mut children);
            let next = separators.peek().copied().unwrap_or(section.end);
            if strict || self.column.saturating_add(next - separator) > width {
                self.newline(inner);
            } else {
                self.write(separator, separator + 1);
            }
            start = separator + 1;
        }
        self.range(start, section.closing_start, inner, &mut children);
        if strict {
            self.newline(indentation);
        }
        self.write(section.closing_start, section.end);
    }
}
