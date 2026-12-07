# Records, for every .ex and .exs file of a corpus, the tokens pinned
# Elixir's tokenizer gives its parser and how that parser ends, for the
# trial of a parser built on tables generated from Elixir's grammar
# (crates/exnative-lalr). It runs only in tests; nothing it produces ships.
#
#   elixir lalr-tokens.exs OUT NAME=DIR|NAME=FILE.bundle ...
#
# Corpora are read as tests/parser/oracle.exs reads them and named the same
# way. OUT has one line per file, in sorted path order:
#
#   NAME/path TAB RESULT TAB CATEGORY@LINE:COLUMN ...
#
# RESULT is `ok`; `tokenizer` when the tokenizer reports an error, so no
# token reaches the parser; `automaton LINE:COLUMN` when yecc's automaton
# has no action for a token, whose metadata its error carries; `action
# LINE:COLUMN` when a grammar action reports an error, which return_error
# gives as a line and column list; `raised` when an exception escapes.
#
# OUT.frames holds the tokens themselves, as tests/parser/oracle.exs writes
# trees: per file in the same order, the path, a status (0 when the
# tokenizer succeeds) and the deterministic external term format of the
# token list (an empty list otherwise).

defmodule LalrTokens do
  def main([out | corpora]) when corpora != [] do
    files = corpora |> Enum.flat_map(&corpus_files/1) |> Enum.sort()
    if files == [], do: raise("no .ex or .exs files in #{Enum.join(corpora, " ")}")
    device = File.open!(out, [:write, :binary])
    frames = File.open!(out <> ".frames", [:write, :binary])

    files
    |> Task.async_stream(&record/1, ordered: true, timeout: :infinity)
    |> Enum.each(fn {:ok, {line, name, status, tokens}} ->
      IO.binwrite(device, line)
      payload = :erlang.term_to_binary(tokens, [:deterministic])
      IO.binwrite(frames, [<<byte_size(name)::32>>, name, <<status::8, byte_size(payload)::32>>, payload])
    end)

    File.close(device)
    File.close(frames)
  end

  defp corpus_files(spec) do
    case String.split(spec, "=", parts: 2) do
      [name, bundle] when name != "" and binary_part(bundle, byte_size(bundle), -7) == ".bundle" ->
        bundle
        |> File.read!()
        |> bundle_records([])
        |> Enum.map(fn {path, text} -> {name <> "/" <> path, {:text, text}} end)

      [name, dir] when name != "" and dir != "" ->
        unless File.dir?(dir), do: raise("corpus #{name}: #{dir} is not a directory")

        Path.wildcard(Path.join(dir, "**/*.{ex,exs}"))
        |> Enum.filter(&File.regular?/1)
        |> Enum.map(&{name <> "/" <> Path.relative_to(&1, dir), &1})
    end
  end

  defp bundle_records(<<>>, records), do: Enum.reverse(records)

  defp bundle_records(<<n::32, path::binary-size(n), m::32, text::binary-size(m), rest::binary>>, records),
    do: bundle_records(rest, [{path, text} | records])

  defp record({name, file}) do
    source =
      case file do
        {:text, text} -> text
        path -> File.read!(path)
      end

    options = [file: name, emit_warnings: false]

    {result, tokens} =
      try do
        case :elixir.string_to_tokens(String.to_charlist(source), 1, 1, name, options) do
          {:ok, tokens, _warnings} -> {parse(tokens), tokens}
          {:error, _} -> {"tokenizer", []}
        end
      rescue
        _ -> {"raised", []}
      end

    status = if result in ["tokenizer", "raised"], do: 1, else: 0
    text = Enum.map_join(tokens, " ", &token/1)
    {[name, ?\t, result, ?\t, text, ?\n], name, status, tokens}
  end

  # As :elixir.tokens_to_quoted/3 parses, without its conversion of the
  # error's location, whose form tells the automaton's errors from the
  # actions'.
  defp parse(tokens) do
    Process.put(:elixir_parser_warnings, [])
    Process.put(:elixir_parser_columns, false)
    Process.put(:elixir_token_metadata, false)
    Process.put(:elixir_literal_encoder, false)

    try do
      case :elixir_parser.parse(tokens) do
        {:ok, _} -> "ok"
        {:error, {{line, column, _}, :elixir_parser, _}} -> "automaton #{line}:#{column}"
        {:error, {location, :elixir_parser, _}} when is_list(location) -> "action #{location[:line]}:#{location[:column]}"
      end
    rescue
      _ -> "raised"
    after
      for key <- [:elixir_parser_warnings, :elixir_parser_columns, :elixir_token_metadata, :elixir_literal_encoder],
          do: Process.delete(key)
    end
  end

  defp token(token) do
    {line, column, _} = elem(token, 1)
    "#{Atom.to_string(elem(token, 0))}@#{line}:#{column}"
  end
end

LalrTokens.main(System.argv())
