#[derive(Clone)]
enum DeepUnicodeItem<T> {
    Scalar(T),
    Improper(crate::ExnShared<(List<RecursiveItem<Self>>, Binary)>),
    Invalid,
}
