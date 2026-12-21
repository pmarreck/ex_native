defmodule ExNative.Std.Protocol.UndefinedError do
  @moduledoc false

  def message(%{protocol: String.Chars, value: %Regex{} = regex, description: ""}) do
    <<"protocol String.Chars not implemented for Regex (a struct)\n\nGot value:\n\n    ",
      inspect(regex, pretty: true)::binary, ?\n>>
  end

  def message(%{protocol: protocol, value: value, description: description}) do
    <<"protocol ", inspect(protocol)::binary, " not implemented for ", kind(value)::binary,
      detail(description)::binary, "\n\nGot value:\n\n    ", inspect(value, pretty: true)::binary, ?\n>>
  end

  defp detail(""), do: ""
  defp detail(description), do: <<", ", description::binary>>

  defp kind(%{__struct__: module}) when is_atom(module), do: <<inspect(module)::binary, " (a struct)">>
  defp kind(value) when is_map(value), do: "Map"
  defp kind(value) when is_atom(value), do: "Atom"
  defp kind(value) when is_bitstring(value), do: "BitString"
  defp kind(value) when is_integer(value), do: "Integer"
  defp kind(value) when is_float(value), do: "Float"
  defp kind(value) when is_list(value), do: "List"
  defp kind(value) when is_tuple(value), do: "Tuple"
  defp kind(value) when is_pid(value), do: "PID"
  defp kind(value) when is_function(value), do: "Function"
  defp kind(value) when is_port(value), do: "Port"
  defp kind(value) when is_reference(value), do: "Reference"
end
