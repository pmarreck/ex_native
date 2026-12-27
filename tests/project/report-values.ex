defmodule ReportValues do
  defmodule Hidden do
    @derive {Inspect, except: [:secret]}
    defstruct [:day, :secret, :set]
  end

  defmodule Quiet do
    defstruct [:day]

    defimpl Inspect do
      def inspect(%{day: day}, _), do: "#Quiet<" <> Integer.to_string(day.year) <> ">"
    end
  end

  # An inspector that prints, and one that raises.
  defmodule Loud do
    defstruct [:day]

    defimpl Inspect do
      def inspect(%{day: day}, _) do
        IO.puts("inspected")
        "#Loud<" <> Integer.to_string(day.year) <> ">"
      end
    end
  end

  defmodule Failing do
    defstruct [:day]

    defimpl Inspect do
      def inspect(%{day: day}, _) do
        "#Failing<" <> Integer.to_string(String.to_integer("x") + day.year) <> ">"
      end
    end
  end

  # The messages of errors show these values as inspect/2 does.
  def main do
    message(fn -> absent(~D[2026-12-27]) end)
    message(fn -> absent(Date.new!(10_000 + zero(), 1, 2)) end)
    message(fn -> absent(~T[01:02:03]) end)
    message(fn -> absent(~T[01:02:03.120]) end)
    message(fn -> absent(~N[2026-12-27 01:02:03]) end)
    message(fn -> absent(~U[2026-12-27 01:02:03Z]) end)
    message(fn -> absent(paris()) end)
    message(fn -> absent(Date.range(~D[2026-12-27], ~D[2026-12-29])) end)
    message(fn -> absent(Date.range(~D[2026-12-27], ~D[2026-12-29], 2)) end)
    message(fn -> absent(Version.parse!("1.2.3")) end)
    message(fn -> absent(Version.parse!("1.2.3-rc.1+b5")) end)
    message(fn -> absent(requirement()) end)
    message(fn -> absent(MapSet.new()) end)
    message(fn -> absent(MapSet.new([97, 98])) end)
    message(fn -> absent(MapSet.new(a: 1, b: 2)) end)

    message(fn ->
      absent(%Hidden{day: ~D[2026-12-27], secret: "sentinel", set: MapSet.new([1])})
    end)

    message(fn -> absent(%Quiet{day: ~D[2026-12-27]}) end)
    # These two were right before.
    message(fn -> absent(1..3) end)
    message(fn -> absent(%URI{scheme: "http", host: "a.b", port: 80, path: "/c"}) end)
    computed()
    streams()
    lines()
    rescued(%Loud{day: ~D[2026-12-27]})
    rescued(%Failing{day: ~D[2026-12-27]})
  end

  # The compiler does not know that these have the fields of a real date.
  def computed do
    message(fn -> absent(Date.new!(2026 + zero(), 1, 2)) end)
    message(fn -> absent(Date.add(~D[2026-12-27], 5 + zero())) end)
    message(fn -> absent(Time.new!(1 + zero(), 2, 3)) end)
    message(fn -> absent(NaiveDateTime.new!(2026 + zero(), 1, 2, 3, 4, 5)) end)
    message(fn -> absent(%{~U[2026-12-27 01:02:03.5Z] | hour: 2 + zero()}) end)
  end

  # The numbers and places in `#Function<...>` depend on Elixir's compiler, and
  # so does where a line breaks. Streams with two functions are therefore in
  # `crash_arguments`, which has one line.
  def streams do
    message(fn -> absent(fn x -> x end) end)
    message(fn -> absent(&String.length/1) end)
    message(fn -> absent(mapped()) end)
    message(fn -> absent(Stream.take(mapped(), zero())) end)
    # A stream of chunks does not keep its source, which these do not show.
    message(fn -> absent(Stream.take(chunks(), zero())) end)
    message(fn -> absent(Stream.take_every(chunks(), zero())) end)
    message(fn -> absent(Stream.map(Stream.take(chunks(), zero()), fn x -> x end)) end)
  end

  # Where a long value breaks into lines.
  def lines do
    text = String.duplicate("a", 62)
    message(fn -> absent({text, ~D[2026-12-27], ~U[2026-12-27 01:02:03Z], paris()}) end)
    message(fn -> absent({text, Version.parse!("1.2.3-rc.1"), requirement(), ~T[01:02:03]}) end)

    message(fn ->
      absent([~D[2026-12-27], ~D[2026-12-28], ~D[2026-12-29], ~D[2026-12-30], ~D[2026-12-31]])
    end)

    message(fn -> absent({text, Date.new!(10_000 + zero(), 1, 2), ~N[2026-12-27 01:02:03]}) end)
    message(fn -> absent(MapSet.new([text, "bbbbbbbbbbbbbbbbbbbb", "cccccccccccccccccccc"])) end)
    message(fn -> absent(Stream.map(Enum.to_list(1..40), fn x -> x end)) end)
  end

  # Each of these ends the program. A regex cannot be in an error that an
  # actor program rescues.
  def crash_arguments do
    only(
      {~r/a+/i, ~r{a/b"c\n}u, [%{key: ~r/b/}], [~D[2026-12-27], ~D[2026-12-28]], ~T[01:02:03],
       ~N[2026-12-27 01:02:03], ~U[2026-12-27 01:02:03Z], MapSet.new([1, 2]), 1..3,
       %URI{scheme: "http", host: "a.b", port: 80, path: "/c"}, Version.parse!("1.2.3"), mapped(),
       Stream.filter(mapped(), fn x -> x > 0 end), Stream.take(mapped(), zero() + 1),
       fn x -> x end, %Hidden{day: ~D[2026-12-27], secret: "sentinel", set: MapSet.new([1])}},
      pick()
    )
  end

  def crash_key do
    text = String.duplicate("a", 62)
    Map.fetch!(%{key: {text, [~r/a: b/, ~r/[a, {"]\//i, ~r/#{text}/], ~D[2026-12-27]}}, pick())
  end

  # The report does not call these inspectors, and keeps the first error. It
  # shows the fields of a time that is none.
  def crash_inspectors do
    only(
      {%Loud{day: ~D[2026-12-27]}, %Failing{day: ~D[2026-12-27]},
       %{~T[01:02:03] | hour: 99 + zero()}, Stream.take(chunks(), zero() + 1)},
      pick()
    )
  end

  def message(fun) do
    fun.()
    IO.puts("no error")
  rescue
    error in KeyError -> IO.puts(Exception.message(error))
  end

  def rescued(value) do
    only(value, pick())
  rescue
    FunctionClauseError -> IO.puts("rescued")
  end

  def absent(value), do: Map.fetch!(%{key: value}, pick())
  def only(value, :ok), do: value
  def pick, do: if(System.argv() == [], do: :other, else: :ok)
  def zero, do: length(System.argv())
  def mapped, do: Stream.map([1], fn x -> x end)
  def chunks, do: Stream.chunk_every([1, 2, 3], 2)
  def requirement, do: Version.parse_requirement!("~> 1.2 or >= 3.0.0")

  def paris do
    %DateTime{
      year: 2026,
      month: 12,
      day: 27,
      hour: 1,
      minute: 2,
      second: 3,
      time_zone: "Europe/Paris",
      zone_abbr: "CET",
      utc_offset: 3600,
      std_offset: 0
    }
  end
end
