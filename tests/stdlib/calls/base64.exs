defmodule StdlibCalls.Base64 do
  def calls do
    inputs = for size <- 0..256, do: for(index <- 0..(size - 1)//1, do: rem(index * 151 + size, 256))
    options = [%{}, %{mode: :urlsafe}, %{padding: false}, %{mode: :urlsafe, padding: false}]

    calls =
      for bytes <- inputs, input <- [bytes, :erlang.list_to_binary(bytes)], opts <- options,
          call <- cases(input, opts),
          do: call
    defaults = for bytes <- Enum.take(inputs, 24), call <- default_cases(bytes), do: call

    calls ++ defaults ++ errors()
  end

  defp cases(bytes, options) do
    encoded = :base64.encode(bytes, options)
    clutter = <<"! ", encoded::binary, "\n?">>
    [
      {:encode, [bytes, options]},
      {:encode_to_string, [bytes, options]},
      {:decode, [encoded, options]},
      {:decode_to_string, [:erlang.binary_to_list(encoded), options]},
      {:mime_decode, [clutter, options]},
      {:mime_decode_to_string, [:erlang.binary_to_list(clutter), options]}
    ]
  end

  defp default_cases(bytes) do
    encoded = :base64.encode(bytes)
    for {name, input} <- [
      {:encode, bytes}, {:encode_to_string, bytes},
      {:decode, encoded}, {:decode_to_string, encoded},
      {:mime_decode, encoded}, {:mime_decode_to_string, encoded}
    ], do: {name, [input]}
  end

  defp errors do
    names = [:decode, :decode_to_string, :mime_decode, :mime_decode_to_string]
    for name <- names, value <- ["YQ", "YWJ", "Y", <<?Y, ?Q, ?A, ?=, ?=>>],
        type <- [:binary, :list],
        do: {name, [if(type == :binary, do: value, else: :erlang.binary_to_list(value))]}
  end

end
