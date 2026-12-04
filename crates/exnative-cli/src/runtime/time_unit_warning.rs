fn exn_deprecated_time_unit_warning(atom: &str, index: u8, caller: &'static str) {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};

    static WARNED: OnceLock<Mutex<BTreeMap<&'static str, u8>>> = OnceLock::new();
    let bit = 1 << index;
    let first = {
        let mut callers = WARNED.get_or_init(Mutex::default).lock().unwrap();
        let seen = callers.entry(caller).or_default();
        let first = *seen & bit == 0;
        *seen |= bit;
        first
    };
    if first {
        eprintln!(
            "warning: deprecated time unit: :{atom}. A time unit should be :second, :millisecond, :microsecond, :nanosecond, or a positive integer"
        );
    }
}
