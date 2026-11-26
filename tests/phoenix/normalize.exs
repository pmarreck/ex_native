defmodule ExNative.PhoenixFixture.Normalize do
  @moduledoc false
  @secret String.duplicate("exnative-fixture-only-", 4) |> binary_part(0, 64)

  def run(root) do
    paths = Path.wildcard(Path.join(root, "config/*.exs")) ++ [
      Path.join(root, "lib/exnative_phoenix_web/endpoint.ex"),
      Path.join(root, "mix.exs")
    ]

    counts = Enum.reduce(paths, %{}, fn path, counts ->
      source = File.read!(path)
      quoted = Code.string_to_quoted!(source, file: path)

      {quoted, {changed, counts}} = Macro.prewalk(quoted, {false, counts}, fn
        {:secret_key_base, value}, {_changed, counts} when is_binary(value) ->
          {{:secret_key_base, @secret}, {true, increment(counts, :secret_key_base)}}

        {:signing_salt, value}, {_changed, counts} when is_binary(value) ->
          {{:signing_salt, "fixture0"}, {true, increment(counts, :signing_salt)}}

        {:phoenix, "~> 1.8.17"}, {_changed, counts} ->
          {{:phoenix, "1.8.17"}, {true, increment(counts, :phoenix)}}

        node, state -> {node, state}
      end)

      if changed do
        File.write!(path, [Code.format_string!(Macro.to_string(quoted)), "\n"])
      end

      counts
    end)

    # Fail if a generator change moves a secret or changes the framework pin.
    expected = %{secret_key_base: 2, signing_salt: 2, phoenix: 1}
    if counts != expected, do: raise("unexpected generated fixture settings: #{inspect(counts)}")
  end

  defp increment(counts, key), do: Map.update(counts, key, 1, &(&1 + 1))
end

[root] = System.argv()
ExNative.PhoenixFixture.Normalize.run(root)
