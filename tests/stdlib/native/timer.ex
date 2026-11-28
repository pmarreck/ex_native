# The timer functions that compile natively, built from ExNative's own timer
# and compared with BEAM's output (flake check stdlibNative). The BEAM
# differential (differential.exs) covers the rest. The functions that
# schedule work need processes, which the native target does not have, and
# tc/3,4 with a module, function and arguments need erlang:apply/3 (PLAN).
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
    {time, value} = :timer.tc(fn -> 6 * 7 end)
    IO.inspect({is_integer(time) and time >= 0, value})
    {time, value} = :timer.tc(fn x -> x + 1 end, [41], :millisecond)
    IO.inspect({is_integer(time) and time >= 0, value})
    IO.inspect(:timer.start())
  end
end
