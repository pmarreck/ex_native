defmodule NativeRegexPatternInspectionContract do
  def main do
    describe(Regex.compile!("foo", "i"))
    describe(Regex.compile!("foo", [:ucp]))
    describe(Regex.compile!("(?<Z>z)(?<A>a)"))
    duplicate = Regex.compile!("(?<D>a)|(?<D>b)|(?<C>c)", [:dupnames])
    describe(duplicate)
    IO.inspect(Regex.named_captures(duplicate, "b") === %{"C" => "", "D" => "b"})
    IO.inspect(Regex.run(duplicate, "c", capture: :all_names) === ["c", ""])
    both = Regex.compile!("(?<D>a)(?<D>b)", [:dupnames])
    IO.inspect(Regex.named_captures(both, "ab", return: :index) === %{"D" => {0, 1}})
    inline = Regex.compile!("(?J)(?<same>a)|(?<same>b)")
    IO.inspect(:re.inspect(Regex.re_pattern(inline), :namelist))
    describe(Regex.compile!("(?<FOO>foo)", "E"))

    capture = Regex.compile!("(?<word>[[:alpha:]]+)-(?<number>[0-9]+)")
    IO.inspect(Regex.named_captures(capture, "abc-42") === %{"number" => "42", "word" => "abc"})
    IO.inspect(
      Regex.named_captures(capture, "abc-42", return: :index) === %{"number" => {4, 2}, "word" => {0, 3}}
    )
    IO.inspect(Regex.named_captures(capture, "no match") === nil)
    IO.inspect(Regex.run(capture, "abc-42"))
    IO.inspect(Regex.run(capture, "abc-42", capture: :all_names))
    IO.inspect(Regex.scan(capture, "abc-42 xyz-7"))
    IO.inspect(Regex.scan(capture, "abc-42 xyz-7", return: :index))

    IO.inspect(Regex.escape("{foo}[bar].? #\n"))

    compiled = Regex.re_pattern(capture)
    for pattern <- [compiled, :bad_pattern], item <- [:namelist, :unsupported, 0] do
      IO.inspect(inspect_pattern(pattern, item))
    end

    {:ok, raw} = :re.compile("(?<W>w)(?<A>a)")
    IO.inspect({is_tuple(raw), :re.inspect(raw, :namelist)})
    {:ok, extended} = :re.compile(raw_source(), [:caseless, :dupnames, :unicode, :ucp])
    IO.inspect(:re.inspect(extended, :namelist))
    {:ok, exported} = :re.compile("(?<exported>x)", [:export])
    IO.inspect({is_tuple(exported), inspect_pattern(exported, :namelist)})
    case :re.compile("*foo", []) do
      {:error, reason} -> IO.inspect(reason)
      {:ok, _} -> IO.inspect(:unexpectedly_compiled)
    end

    first = :re.import(exported)
    second = :re.import(exported)
    IO.inspect({is_tuple(first), first === exported, first === second, :re.inspect(first, :namelist)})
    IO.inspect(import_error(raw))
    IO.inspect(import_error(:invalid))
    IO.inspect(import_error({}))
    describe_import(Regex.compile!("foo", "Ei"))
    describe_import(Regex.compile!("foo", [:export, :ucp]))
    describe_import(Regex.compile!("foo", "i"))
    raw_runs()
  end

  defp raw_source, do: "(?<N>a)|(?<N>b)|(?<C>c)"

  defp raw_runs do
    {:ok, groups} = :re.compile("(?<left>a)(?<right>b)?")
    {:ok, no_groups} = :re.compile("a")
    {:ok, exported} = :re.compile("é(.)", [:unicode, :export])
    IO.inspect(:re.run("xab xa", groups))
    IO.inspect(:re.run("none", groups))
    IO.inspect(:re.run("xab xa", groups, [:global]))
    IO.inspect(:re.run("xab xa", groups, [{:capture, :none}]))
    IO.inspect(:re.run("xab xa", groups, [:global, {:capture, :none}]))
    IO.inspect(:re.run("xab xa", groups, [:global, {:capture, :first, :binary}]))
    IO.inspect(:re.run("xab xa", groups, [{:capture, [:right, :missing, :left], :binary}]))
    IO.inspect(:re.run("xab xa", groups, [{:capture, :all_names, :binary}]))
    IO.inspect(:re.run("xab xa", no_groups, [{:capture, :all_names}]))
    IO.inspect(:re.run("xab xa", no_groups, [:global, {:capture, :all_names}]))
    IO.inspect(:re.run("xab xa", no_groups, [:global, {:capture, :all_but_first}]))
    IO.inspect(:re.run("xab xa", groups, offset: 4))
    IO.inspect(:re.run("xab xa", groups, offset: 100, offset: 0))
    IO.inspect(:re.run("xéa éb", :re.import(exported), [:global, {:capture, :all_but_first, :binary}]))
    IO.inspect(run_exported_error(exported))
    IO.inspect(invalid_regex_offset(groups, 100))
    IO.inspect(invalid_regex_offset(groups, 2_147_483_648))
    IO.inspect(invalid_regex_offset(groups, -1))
  end

  defp invalid_regex_offset(pattern, offset) do
    :re.run("xab xa", pattern, offset: offset)
    :unexpected_match
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp run_exported_error(pattern) do
    :re.run("xéa éb", pattern)
    :unexpected_match
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp import_error(pattern) do
    :re.import(pattern)
    :unexpectedly_imported
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp describe_import(regex) do
    imported = Regex.import(regex)
    IO.inspect({Regex.opts(regex), Regex.opts(imported), Regex.source(imported),
      Regex.match?(imported, "FOO"), regex === imported, inspect(imported)})
  end

  defp describe(regex) do
    IO.inspect({
      Regex.source(regex),
      Regex.opts(regex),
      Regex.names(regex),
      inspect_pattern(Regex.re_pattern(regex), :namelist)
    })
  end

  defp inspect_pattern(pattern, item) do
    :re.inspect(pattern, item)
  rescue
    error in ArgumentError -> {error.__struct__, Exception.message(error)}
  end
end
