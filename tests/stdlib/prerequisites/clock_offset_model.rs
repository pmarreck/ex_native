use std::cell::Cell;

thread_local! {
    static CLOCK_INPUT: Cell<(i64, i64)> = const { Cell::new((0, 0)) };
}

fn exn_monotonic_native() -> i64 {
    CLOCK_INPUT.get().0
}

fn exn_os_native() -> i64 {
    CLOCK_INPUT.get().1
}

include!(env!("EXN_VM_CLOCK_SOURCE"));

#[test]
fn system_and_monotonic_clocks_share_the_current_offset() {
    let second = 1_000_000_000;
    CLOCK_INPUT.set((0, 100 * second));
    assert_eq!(exn_time_offset_native(), 100 * second);
    assert_eq!(exn_system_native(), exn_os_native());

    CLOCK_INPUT.set((20 * second, 10_000 * second));
    assert_eq!(exn_system_native(), 120 * second);
    assert_eq!(exn_time_offset_native(), 100 * second);

    CLOCK_INPUT.set((60 * second - 1, 10_040 * second - 1));
    assert_eq!(exn_time_offset_native(), 100 * second);
    CLOCK_INPUT.set((60 * second, 10_040 * second));
    assert_eq!(exn_system_native(), exn_os_native());
    assert_eq!(exn_time_offset_native(), 9_980 * second);

    CLOCK_INPUT.set((120 * second, 3_000 * second));
    assert_eq!(exn_time_offset_native(), 2_880 * second);
    assert_eq!(exn_system_native(), exn_os_native());
}
