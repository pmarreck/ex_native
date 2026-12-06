#[derive(Clone)]
enum DeepUnicodeItem<T, End = Binary> {
    Scalar(T),
    Improper(crate::ExnShared<(List<RecursiveItem<Self>>, End)>),
    Invalid,
}
