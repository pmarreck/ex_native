fn local_node_selector(kind: &str) -> Option<bool> {
    match kind {
        "this" | "known" => Some(true),
        "visible" | "hidden" | "connected" => Some(false),
        _ => None,
    }
}
