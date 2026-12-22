use super::{Representation, inet};
use std::fmt::Write as _;

pub(super) fn emit(rust: &mut String, representation: Representation<'_>) {
    let byte = inet::integer("_byte", representation);
    write!(
        rust,
        "ExnShared::new((\"ok\", List::from_values(\
         host_name_runtime::short().into_iter().map(|_byte| {byte}))))"
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    include!("../runtime/host_name.rs");

    // The networking fixture compares the name with OTP, on a system whose
    // name may have no domain.
    #[test]
    fn drops_the_line_end_and_the_domain() {
        for (output, name) in [
            ("web1\n", "web1"),
            ("web1.example.org\n", "web1"),
            ("WEB1\r\n", "WEB1"),
            (".example.org\n", ""),
            ("\n", ""),
            ("", ""),
        ] {
            assert_eq!(
                without_domain(output.as_bytes()),
                name.as_bytes(),
                "{output:?}"
            );
        }
    }

    // WASI has no name to find.
    #[cfg(not(target_os = "wasi"))]
    #[test]
    fn finds_a_name() {
        assert_ne!(short(), UNKNOWN);
    }

    #[cfg(target_os = "wasi")]
    #[test]
    fn falls_back_on_wasi() {
        assert_eq!(short(), UNKNOWN);
    }
}
