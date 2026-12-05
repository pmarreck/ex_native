defmodule NativePathWildcardContract do
  def main do
    for pattern <- [
          "", ".", "*", "?", ".*", ".hidden", "[.]hidden", "[.]h*",
          "{.hidden,plain}", "{.hidden,plain*}", "plain*", "plain/", "visible/",
          "*.*", "*x*", "[a-z]*", "[A-Z]*", "a[][A-C-]", "a[-]", "a[",
          "a*{def,}", "a*{,def}", "\\?*", "\\[*", "\\{*", "café?", "日?", "e?*",
          "**", "**/*.ex", "**/.hidden.ex", "**/.*", "visible/**/*.{ex,txt}",
          "./visible/*.ex", "visible//*.ex", "visible/.", "./\\", "visible/../plain", "visible/{nested,missing}/*.ex",
          "link/**/*.ex", "dangling", "dangling/*", "{", "{a", "{a,", "{a,b",
          "visible/{nested,{a,b}}/*.ex"
        ] do
      charlist = String.to_charlist(pattern)
      public({:patterns, pattern}, fn -> Path.wildcard(pattern) end)
      public({:dot, pattern}, fn -> Path.wildcard(pattern, match_dot: true) end)
      raw({:raw_dot, pattern}, fn -> :filelib.wildcard(charlist, :file) end)
      raw({:raw_filtered, pattern}, fn -> :filelib.wildcard(charlist, Path.Wildcard) end)
    end

    for {key, pattern} <- [
          {:nested, [["visible", [47]], ["*", [46], "ex"]]},
          {:improper, [[118, 105, 115, 105, 98, 108, 101, 47] | "*.ex"]},
          {:nul, <<"plain", 0, "*">>},
          {:invalid_utf8, <<"visible/", 255>>},
          {:incomplete_utf8, <<"visible/", 194>>},
          {:invalid_item, [42, :bad]}
        ] do
      public({:chardata, key}, fn -> Path.wildcard(pattern) end)
    end

    for options <- [
          [match_dot: true, match_dot: false],
          [match_dot: false, match_dot: true],
          [match_dot: nil],
          [match_dot: :truthy],
          [other: true],
          [:match_dot],
          [{:match_dot, true, :extra}],
          [{:other, true, :extra}, {:match_dot, true}]
        ] do
      public({:options, options}, fn -> Path.wildcard("*", options) end)
    end

    raw(:cwd, fn -> :filelib.wildcard([42, 46, 101, 120], [118, 105, 115, 105, 98, 108, 101]) end)
    for name <- Path.wildcard("link/**/*.ex") do
      IO.inspect({:safe_wildcard_result, Path.absname(name, "."), Path.safe_relative(name, ".")})
    end
    IO.puts("complete")
  end

  def bare do
    [[46, 104, 105, 100, 100, 101, 110]] = :filelib.wildcard([46, 104, 105, 100, 100, 101, 110])
    :ok
  end

  def nul do
    Path.wildcard(<<"plain", 0, "*">>)
  end

  defp public(label, function) do
    result =
      try do
        {:ok, function.()}
      rescue
        error in UnicodeConversionError ->
          {:unicode_error, error.encoded, Exception.message(error)}

        CaseClauseError -> :case_clause
        MatchError -> :badmatch
        ErlangError -> :erlang_error
        ArgumentError -> :badarg
      end

    IO.inspect({label, result}, charlists: :as_lists, limit: :infinity)
  end

  defp raw(label, function) do
    result =
      try do
        {:ok, function.()}
      catch
        :error, reason -> {:error, reason}
      end

    IO.inspect({label, result}, charlists: :as_lists, limit: :infinity)
  end
end
