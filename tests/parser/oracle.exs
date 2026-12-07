# Records what pinned Elixir's parser returns for every .ex and .exs file of a
# corpus, as the oracle that ExNative's own parser is compared with. It runs
# only in tests; nothing it produces ships.
#
#   elixir oracle.exs OUT NAME=DIR [NAME=DIR ...]
#
# A corpus may also be NAME=FILE.bundle, the inputs tests/parser/enumerate.exs
# writes into one file, each recorded under the path it would have as a file.
#
# For each option set it writes OUT/<set>.frames, one frame per file in sorted
# corpus path order:
#
#   u32 path length, path bytes (NAME/relative/path.ex),
#   u8 status (0 for {:ok, ast}, 1 for {:error, reason}),
#   u32 payload length, payload (deterministic external term format).
#
# Lengths are big-endian. OUT/<set>.errors lists the files Elixir could not
# parse, one corpus path per line, and OUT/summary.json counts files and
# outcomes per corpus and option set.

defmodule ParserOracle do
  # The options the current frontend parses with, and Elixir's defaults.
  @option_sets [
    {"tokens", [columns: true, token_metadata: true]},
    {"plain", []}
  ]

  def main([out | corpora]) when corpora != [] do
    File.mkdir_p!(out)
    names = Enum.map(corpora, &(&1 |> String.split("=", parts: 2) |> hd()))
    if names != Enum.uniq(names), do: fail("corpus names repeat: #{Enum.join(names, " ")}")
    # One order for every recording, whatever order the corpora are given in.
    files = corpora |> Enum.flat_map(&corpus_files/1) |> Enum.sort()
    if files == [], do: fail("no .ex or .exs files in #{Enum.join(corpora, " ")}")

    sets =
      for {set, options} <- @option_sets do
        {set, record(Path.join(out, set), files, options)}
      end

    summary = %{
      "elixir" => System.version(),
      "otp" => System.otp_release(),
      "files" => length(files),
      "corpora" => corpus_counts(files),
      "option_sets" => Map.new(sets)
    }

    File.write!(Path.join(out, "summary.json"), JSON.encode!(summary) <> "\n")
  end

  def main(_), do: fail("usage: elixir oracle.exs OUT NAME=DIR [NAME=DIR ...]")

  defp corpus_files(spec) do
    case String.split(spec, "=", parts: 2) do
      [name, bundle] when name != "" and binary_part(bundle, byte_size(bundle), -7) == ".bundle" ->
        unless File.regular?(bundle), do: fail("corpus #{name}: #{bundle} is not a file")

        bundle
        |> File.read!()
        |> bundle_records([])
        |> Enum.map(fn {path, text} -> {name <> "/" <> path, {:text, text}} end)
        |> Enum.sort()

      [name, dir] when name != "" and dir != "" ->
        unless File.dir?(dir), do: fail("corpus #{name}: #{dir} is not a directory")

        Path.wildcard(Path.join(dir, "**/*.{ex,exs}"))
        |> Enum.filter(&File.regular?/1)
        |> Enum.map(&{name <> "/" <> Path.relative_to(&1, dir), &1})
        |> Enum.sort()

      _ ->
        fail("corpus must be NAME=DIR, got #{inspect(spec)}")
    end
  end

  # A bundle's records: a u32 length and a path, a u32 length and a text.
  defp bundle_records(<<>>, records), do: Enum.reverse(records)

  defp bundle_records(<<n::32, path::binary-size(n), m::32, text::binary-size(m), rest::binary>>, records),
    do: bundle_records(rest, [{path, text} | records])

  defp bundle_records(_, _), do: fail("a bundle ends inside a record")

  defp corpus_counts(files) do
    files
    |> Enum.frequencies_by(fn {path, _} -> path |> String.split("/", parts: 2) |> hd() end)
  end

  defp record(prefix, files, options) do
    device = File.open!(prefix <> ".frames", [:write, :binary])

    errors =
      files
      |> Task.async_stream(&parse(&1, options), ordered: true, timeout: :infinity)
      |> Enum.reduce([], fn {:ok, {name, status, payload}}, errors ->
        IO.binwrite(device, [
          <<byte_size(name)::32>>,
          name,
          <<status::8, byte_size(payload)::32>>,
          payload
        ])

        if status == 0, do: errors, else: [name | errors]
      end)
      |> Enum.reverse()

    File.close(device)
    File.write!(prefix <> ".errors", Enum.map(errors, &[&1, ?\n]))
    %{"ok" => length(files) - length(errors), "error" => length(errors)}
  end

  defp parse({name, file}, options) do
    source =
      case file do
        {:text, text} -> text
        path -> File.read!(path)
      end

    # The corpus path, not the store path, so recordings do not depend on
    # where the corpus lives.
    options = [file: name, emit_warnings: false] ++ options

    {status, result} =
      case Code.string_to_quoted(source, options) do
        {:ok, ast} -> {0, ast}
        {:error, reason} -> {1, reason}
      end

    {name, status, :erlang.term_to_binary(result, [:deterministic])}
  end

  defp fail(message) do
    IO.puts(:stderr, "parser oracle: " <> message)
    System.halt(1)
  end
end

ParserOracle.main(System.argv())
