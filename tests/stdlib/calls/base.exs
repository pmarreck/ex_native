defmodule StdlibCalls.Base do
  def calls do
    alphabets = [
      {:encode16, :decode16, :decode16!, [[], [case: :lower]], [[], [case: :mixed]]},
      {:encode32, :decode32, :decode32!, [[], [padding: false]], [[], [padding: false]]},
      {:hex_encode32, :hex_decode32, :hex_decode32!, [[], [case: :lower]], [[], [case: :mixed]]},
      {:encode64, :decode64, :decode64!, [[], [padding: false]], [[], [ignore: :whitespace]]},
      {:url_encode64, :url_decode64, :url_decode64!, [[], [padding: false]], [[], [padding: false]]}
    ]
    values = [<<>>, <<0>>, <<255, 128, 1>>, "abc", "hello world", "café", <<0, 1, 2, 3, 4, 5>>]
    encode = for {encoder, _, _, options, _} <- alphabets, input <- values, opts <- options,
      do: {encoder, [input, opts]}
    legacy = for {encoder, _, _, _, _} <- alphabets, input <- values, do: {encoder, [input]}
    decode = for {encoder, decoder, raising, _, options} <- alphabets,
      input <- Enum.map(values, &apply(Base, encoder, [&1])) ++ ["?", "A=", <<255>>, "A B==", "a", "AA=AA"],
      name <- [decoder, raising], opts <- options, args <- [[input], [input, opts]], do: {name, args}
    encode ++ legacy ++ decode
  end
end
