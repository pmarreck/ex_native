# Extracts the source snippets that pinned Elixir's own parser and tokenizer
# tests feed to the parser, as a corpus for the parser oracle: each documented
# case is then recorded and compared on its own. It runs only in tests;
# nothing it produces ships.
#
#   elixir snippets.exs OUT ELIXIR_TEST_DIR
#
# ELIXIR_TEST_DIR is Elixir's lib/elixir/test. For each test file below, the
# literal source arguments of the calls that parse, tokenize or evaluate source
# are written, without duplicates and in the order they appear, as
# OUT/<test file without extension>/NNNN.exs. A literal is a string or heredoc,
# or a ~s, ~S, ~c or ~C sigil without interpolation; source built at run time is
# skipped. OUT/count lists how many snippets each test file gave.

defmodule ParserSnippets do
  @elixir_files [
    "elixir/kernel/parser_test.exs",
    "elixir/kernel/string_tokenizer_test.exs",
    "elixir/code_test.exs"
  ]
  @erlang_files ["erlang/tokenizer_test.erl"]

  # Calls whose literal arguments are Elixir source: the Code functions, and
  # the helpers the tests define around them.
  @elixir_calls ~w(string_to_quoted string_to_quoted! string_to_quoted_with_comments
    string_to_quoted_with_comments! eval_string compile_string parse! interpret
    assert_syntax_error assert_mismatched_delimiter_error)a
  @erlang_calls [:tokenize, :tokenize_error, :tokenize_warnings]

  def main([out, test_dir]) do
    unless File.dir?(test_dir), do: fail("#{test_dir} is not a directory")
    File.mkdir_p!(out)

    counts =
      Enum.map(@elixir_files, &{&1, elixir_snippets(Path.join(test_dir, &1))}) ++
        Enum.map(@erlang_files, &{&1, erlang_snippets(Path.join(test_dir, &1))})

    for {file, snippets} <- counts do
      if snippets == [], do: fail("no snippets in #{file}")
      dir = Path.join(out, Path.rootname(file))
      File.mkdir_p!(dir)

      snippets
      |> Enum.uniq()
      |> Enum.with_index(1)
      |> Enum.each(fn {snippet, index} ->
        name = index |> Integer.to_string() |> String.pad_leading(4, "0")
        File.write!(Path.join(dir, name <> ".exs"), snippet)
      end)
    end

    File.write!(
      Path.join(out, "count"),
      Enum.map(counts, fn {file, snippets} -> "#{file} #{length(Enum.uniq(snippets))}\n" end)
    )
  end

  def main(_), do: fail("usage: elixir snippets.exs OUT ELIXIR_TEST_DIR")

  defp elixir_snippets(path) do
    ast = path |> File.read!() |> Code.string_to_quoted!(file: path, emit_warnings: false)

    {_, snippets} =
      Macro.prewalk(ast, [], fn node, acc ->
        case call(node) do
          {name, args} when name in @elixir_calls ->
            {node, Enum.reverse(Enum.flat_map(args, &literal/1), acc)}

          _ ->
            {node, acc}
        end
      end)

    Enum.reverse(snippets)
  end

  # `name(args)`, `Mod.name(args)` and `name.(args)` (a helper bound to a variable).
  defp call({name, _, args}) when is_atom(name) and is_list(args), do: {name, args}
  defp call({{:., _, [_module, name]}, _, args}) when is_atom(name) and is_list(args), do: {name, args}
  defp call({{:., _, [{name, _, context}]}, _, args}) when is_atom(context) and is_list(args), do: {name, args}
  defp call(_), do: nil

  defp literal(text) when is_binary(text), do: [text]
  defp literal({sigil, _, [{:<<>>, _, [text]}, _]}) when sigil in [:sigil_S, :sigil_C] and is_binary(text),
    do: [text]

  defp literal({sigil, _, [{:<<>>, _, [text]}, _]}) when sigil in [:sigil_s, :sigil_c] and is_binary(text),
    do: [Macro.unescape_string(text)]

  defp literal(_), do: []

  defp erlang_snippets(path) do
    {:ok, forms} = :epp_dodger.parse_file(String.to_charlist(path))
    forms |> Enum.map(&:erl_syntax.revert/1) |> collect_erlang([]) |> Enum.reverse()
  end

  defp collect_erlang({:call, _, {:atom, _, name}, [{:string, _, chars} | _] = args}, acc)
       when name in @erlang_calls do
    collect_erlang(args, [List.to_string(chars) | acc])
  end

  defp collect_erlang(node, acc) when is_tuple(node), do: collect_erlang(Tuple.to_list(node), acc)
  defp collect_erlang([head | tail], acc), do: collect_erlang(tail, collect_erlang(head, acc))
  defp collect_erlang(_, acc), do: acc

  defp fail(message) do
    IO.puts(:stderr, "parser snippets: " <> message)
    System.halt(1)
  end
end

ParserSnippets.main(System.argv())
