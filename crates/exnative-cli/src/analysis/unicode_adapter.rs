use crate::unicode_normalization::Form;

impl Form {
    pub(super) fn for_erlang(function: &str) -> Option<Self> {
        [Self::Nfc, Self::Nfd, Self::Nfkc, Self::Nfkd]
            .into_iter()
            .find(|form| {
                form.name()
                    .strip_prefix("unicode.")
                    .and_then(|name| name.strip_suffix("/1"))
                    == Some(function)
            })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Nfc => "unicode.characters_to_nfc_binary/1",
            Self::Nfd => "unicode.characters_to_nfd_binary/1",
            Self::Nfkc => "unicode.characters_to_nfkc_binary/1",
            Self::Nfkd => "unicode.characters_to_nfkd_binary/1",
        }
    }
}
