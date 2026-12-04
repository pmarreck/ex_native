const ADAPTERS: &[(&str, usize, &str)] = &[
    ("at", 2, "binary.at/2"),
    ("bin_to_list", 1, "binary.bin_to_list/1"),
    ("bin_to_list", 2, "binary.bin_to_list/2"),
    ("bin_to_list", 3, "binary.bin_to_list/3"),
    ("decode_hex", 1, "binary.decode_hex/1"),
    ("decode_unsigned", 1, "binary.decode_unsigned/1"),
    ("decode_unsigned", 2, "binary.decode_unsigned/2"),
    ("encode_hex", 1, "binary.encode_hex/1"),
    ("encode_hex", 2, "binary.encode_hex/2"),
    ("encode_unsigned", 1, "binary.encode_unsigned/1"),
    ("encode_unsigned", 2, "binary.encode_unsigned/2"),
    ("first", 1, "binary.first/1"),
    ("join", 2, "binary.join/2"),
    ("last", 1, "binary.last/1"),
    ("longest_common_prefix", 1, "binary.longest_common_prefix/1"),
    ("longest_common_suffix", 1, "binary.longest_common_suffix/1"),
    ("match", 2, "binary.match/2"),
    ("match", 3, "binary.match/3"),
    ("matches", 2, "binary.matches/2"),
    ("matches", 3, "binary.matches/3"),
    ("part", 2, "binary.part/2"),
    ("part", 3, "binary.part/3"),
    ("replace", 3, "binary.replace/3"),
    ("replace", 4, "binary.replace/4"),
    ("split", 2, "binary.split/2"),
    ("split", 3, "binary.split/3"),
];

pub(super) fn resolve(function: &str, arity: usize) -> Option<&'static str> {
    ADAPTERS
        .iter()
        .find_map(|&(name, width, label)| (function == name && arity == width).then_some(label))
}
