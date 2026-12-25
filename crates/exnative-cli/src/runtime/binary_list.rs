#[derive(Clone)]
struct BinaryList {
    items: crate::ExnShared<[Binary]>,
    start: usize,
}

impl PartialEq for BinaryList {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for BinaryList {}

impl std::hash::Hash for BinaryList {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(self.as_slice(), state);
    }
}

impl BinaryList {
    fn as_slice(&self) -> &[Binary] {
        &self.items[self.start..]
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn len(&self) -> usize {
        self.as_slice().len()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn drop_prefix(&self, count: usize) -> Option<Self> {
        (count <= self.len()).then(|| Self {
            items: self.items.clone(),
            start: self.start + count,
        })
    }

    fn first_item(&self) -> Option<&Binary> {
        self.as_slice().first()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn iter(&self) -> std::slice::Iter<'_, Binary> {
        self.as_slice().iter()
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn match_prefix<const N: usize>(&self, exact: bool) -> Option<([&Binary; N], Self)> {
        let items = self.as_slice();
        if items.len() < N || (exact && items.len() != N) {
            return None;
        }
        let prefix = std::array::from_fn(|index| &items[index]);
        let tail = Self {
            items: self.items.clone(),
            start: self.start + N,
        };
        Some((prefix, tail))
    }
}
