defmodule ExNative.Native.LoggerFormatterMetadata do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :string_chars_if_defined, 1}}

  def entries([]), do: []

  def entries([{key, raw} | rest]) do
    case text(key, raw) do
      nil -> entries(rest)
      value -> [String.Chars.to_string(key), ?=, value, ?\s | entries(rest)]
    end
  end

  defp text(:time, _), do: nil
  defp text(:gl, _), do: nil
  defp text(:report_cb, _), do: nil
  defp text(_, nil), do: nil
  defp text(_, value) when is_binary(value), do: value
  defp text(_, value) when is_integer(value), do: Integer.to_string(value)
  defp text(_, value) when is_float(value), do: Float.to_string(value)
  defp text(_, value) when is_pid(value), do: :erlang.pid_to_list(value)

  defp text(_, value) when is_atom(value) do
    case Atom.to_string(value) do
      <<"Elixir.", short::binary>> -> short
      atom_text -> atom_text
    end
  end

  defp text(_, value) when is_reference(value) do
    [?#, ?R, ?e, ?f | identity] = :erlang.ref_to_list(value)
    identity
  end

  defp text(_, value) when is_port(value) do
    [?#, ?P, ?o, ?r, ?t | identity] = :erlang.port_to_list(value)
    identity
  end

  defp text(:domain, [first | _] = domain) when is_atom(first),
    do: Enum.map_intersperse(domain, ?., &Atom.to_string/1)

  defp text(:mfa, {module, function, arity})
       when :erlang.andalso(is_atom(module), :erlang.andalso(is_atom(function), is_integer(arity))),
       do: Exception.format_mfa(module, function, arity)

  defp text(:initial_call, {module, function, arity})
       when :erlang.andalso(is_atom(module), :erlang.andalso(is_atom(function), is_integer(arity))),
       do: Exception.format_mfa(module, function, arity)

  defp text(:file, value) when is_list(value), do: value
  defp text(:function, value) when is_list(value), do: value
  defp text(_, value) when is_list(value), do: nil

  # Keep list-valued colors out of String.Chars during static analysis.
  defp text(_, value) when :erlang.not(is_list(value)), do: :exnative_bif.string_chars_if_defined(value)
end
