// A normal call borrows a single static site. Iterative list construction
// borrows the pending sites as a slice, including across a rescued call.
#[derive(Clone, Copy)]
struct CallerPath<'a> {
    sites: &'a [&'static SourceFrame],
    parent: Option<&'a CallerPath<'a>>,
}

impl CallerPath<'_> {
    const ROOT: Self = Self {
        sites: &[],
        parent: None,
    };

    fn enter<'a>(&'a self, sites: &'a [&'static SourceFrame]) -> CallerPath<'a> {
        if sites.is_empty()
            || (sites.len() == 1
                && self
                    .sites
                    .last()
                    .is_some_and(|last| std::ptr::eq(*last, sites[0])))
        {
            return *self;
        }
        CallerPath {
            sites,
            parent: Some(self),
        }
    }

    fn frames<'b>(&'b self) -> impl Iterator<Item = &'b SourceFrame> + 'b {
        std::iter::successors(Some(self), |path| path.parent).flat_map(|path| {
            path.sites
                .iter()
                .rev()
                .map(|&site| -> &'b SourceFrame { site })
        })
    }
}
