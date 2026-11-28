# The timer functions that compile natively, built from ExNative's own timer
# and compared with BEAM's output (flake check stdlibNative). The BEAM
# differential (differential.exs) covers the rest. Not yet native (PLAN):
# tc/1-4 need erlang:monotonic_time/0 and convert_time_unit/3, and the
# functions that schedule work need processes.
defmodule NativeStdlibTimer do
  def main do
    IO.inspect(:timer.hours(2))
    IO.inspect(:timer.minutes(-3))
    IO.inspect(:timer.seconds(1.25))
    IO.inspect(:timer.hms(1, 2, 3))
    IO.inspect(:timer.hms(1.5, 0, 0))
    IO.inspect(:timer.now_diff({1, 2, 3}, {0, 1, 2}))
    IO.inspect(:timer.sleep(0))
    IO.inspect(:timer.sleep(1))
  end
end
