defmodule NativePosixTimeContract do
  def main do
    for value <- [
          -9_223_372_036_854_775_808,
          -62_167_219_201,
          -62_167_219_200,
          -62_135_596_800,
          -2_208_988_800,
          -2_147_483_649,
          -86_401,
          -86_400,
          -1,
          0,
          1,
          86_399,
          951_782_400,
          2_147_483_647,
          2_147_483_648,
          253_402_300_799,
          253_402_300_800,
          9_223_372_036_854_775_807
        ] do
      IO.inspect(:erlang.posixtime_to_universaltime(value))
    end

    for step <- Range.new(0, 1000) do
      value = step * 18_446_744_073_709_551 - 9_223_372_036_854_775_808
      IO.inspect(:erlang.posixtime_to_universaltime(value))
    end

    for value <- [
          -11_671_807_552,
          -1_546_300_801,
          -1,
          0,
          1,
          296_742_635,
          946_684_799,
          946_684_800,
          946_684_801,
          1_354_811_288,
          2_147_483_647,
          2_147_483_648,
          2_147_483_649,
          4_294_967_294,
          4_294_967_295,
          4_294_967_296,
          13_977_592_088
        ] do
      date = :erlang.posixtime_to_universaltime(value)
      IO.inspect({date, :erlang.universaltime_to_posixtime(date)})
    end

    for year <- [1600, 1601, 1700, 1900, 1969, 1970, 1972, 2000, 2100, 10000, 2_147_483_646],
        month <- Range.new(1, 12) do
      date = {{year, month, 1}, {23, 59, 59}}
      seconds = :erlang.universaltime_to_posixtime(date)
      IO.inspect({seconds, :erlang.posixtime_to_universaltime(seconds)})
    end

    IO.inspect(:erlang.universaltime_to_posixtime({{2000, 2, 29}, {0, 0, 0}}))
    IO.inspect(error(fn -> :erlang.posixtime_to_universaltime(9_223_372_036_854_775_808) end))
    IO.inspect(error(fn -> :erlang.posixtime_to_universaltime(1.0) end))
    IO.inspect(error(fn -> :erlang.posixtime_to_universaltime(:invalid) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1599, 12, 31}, {23, 59, 59}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1900, 2, 29}, {0, 0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1970, 1, 1}, {0, 0, 60}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1970, 1, 1}, {24, 0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1970, 1, 32}, {0, 0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{2_147_483_647, 1, 1}, {0, 0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1970, 1.0, 1}, {0, 0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime({{1970, 1, 1}, {0, 0}}) end))
    IO.inspect(error(fn -> :erlang.universaltime_to_posixtime(:invalid) end))
    :ok
  end

  def bare do
    :erlang.posixtime_to_universaltime(:invalid)
  end

  defp error(function) do
    function.()
  catch
    :error, reason -> {:raised, reason}
  end
end
