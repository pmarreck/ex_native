defmodule ExpanderCase.Calendar do
  def dates, do: {~D[2000-02-29], ~D[-0004-01-01], ~D[2024-12-31 Calendar.ISO]}
  def times, do: {~T[01:02:03], ~T[03:04:05.12], ~T[06:07:08,0000019]}
  def naive, do: {~N[2024-02-29T12:00:00], ~N[2001-01-01 03:04:05.001+01:00]}
  def utc, do: {~U[2024-01-01 12:00:00Z], ~U[2001-01-01T03:04:05.123+00:00]}
end
