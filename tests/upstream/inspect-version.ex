defmodule NativeInspectVersion do
  def main do
    arguments = System.argv()

    build =
      case arguments do
        ["build", value | _] -> value
        ["blank" | _] -> ""
        ["atom" | _] -> :metadata
        _ -> nil
      end

    value = from_fields(arguments, build)
    IO.puts(inspect(value))
    IO.puts(inspect({value, [value]}, pretty: true, width: 24))
    IO.puts(inspect(%{version: value}, pretty: true, width: 20))
    IO.puts(inspect(value, limit: 3))
    IO.puts(inspect(value, limit: 4))
    IO.puts(inspect(value, base: :hex, syntax_colors: [atom: "<a>", number: "<n>", reset: "</>"]))
    observed = IO.inspect(mark(value), pretty: true, width: 18)
    IO.puts(inspect({observed.pre, observed.build}))

    IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3}))
    IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3, pre: ["alpha", 4]}))
    # Arguments and a list from the source have different layouts, so the
    # field holds a union of lists.
    pre = if arguments == [], do: ["beta", 5], else: arguments
    IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3, pre: pre}))
    IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3, build: <<0, 255>>}))
  end

  def bad_build, do: IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3, build: 42}))

  def bad_pre, do: IO.puts(inspect(%Version{major: 1, minor: 2, patch: 3, pre: :alpha}))

  def bad_version, do: IO.puts(inspect(%Version{major: "1", minor: 2, patch: 3}))

  defp from_fields(pre, build) do
    %Version{major: 123_456_789_012_345_678_901, minor: 2, patch: 3, build: build, pre: pre}
  end

  defp mark(value) do
    IO.puts("version evaluated")
    value
  end
end
