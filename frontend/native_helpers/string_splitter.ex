Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StringSplitter do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false

  def splitter(text, pattern), do: splitter(text, pattern, [])

  def splitter(text, pattern, options) when is_binary(text) and is_list(options) do
    trim = Keyword.get(options, :trim, false)
    {phase, compiled} = prepare(pattern, trim)
    Stream.unfold({phase, text}, fn state -> advance(state, compiled, trim) end)
  end

  defp prepare("", false), do: {:leading, nil}
  defp prepare("", nil), do: {:leading, nil}
  defp prepare("", _trim), do: {:graphemes, nil}
  defp prepare([], _trim), do: {:single, nil}
  defp prepare(pattern, _trim) when is_tuple(pattern), do: {:matches, pattern}
  defp prepare(pattern, _trim), do: {:matches, :binary.compile_pattern(pattern)}

  defp advance({:done, _text}, _pattern, _trim), do: nil
  defp advance({:leading, text}, _pattern, _trim), do: {"", {:graphemes, text}}
  defp advance({:single, ""}, _pattern, trim) when trim !== false and trim !== nil, do: nil
  defp advance({:single, text}, _pattern, _trim), do: {text, {:done, ""}}
  defp advance({:graphemes, ""}, _pattern, trim) when trim === false or trim === nil, do: {"", {:done, ""}}
  defp advance({:graphemes, ""}, _pattern, _trim), do: nil

  defp advance({:graphemes, text}, _pattern, _trim) do
    case String.next_grapheme(text) do
      {part, rest} -> {part, {:graphemes, rest}}
      nil -> nil
    end
  end

  defp advance({:matches, ""}, _pattern, true), do: nil

  defp advance({:matches, text}, pattern, trim) when is_tuple(pattern) do
    case :binary.split(text, pattern) do
      ["", rest] when trim === true -> advance({:matches, rest}, pattern, trim)
      [part, rest] -> {part, {:matches, rest}}
      [part] -> {part, {:done, ""}}
    end
  end
end
