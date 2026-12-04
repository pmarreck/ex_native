defmodule ExNative.Native.StringCase do
  @moduledoc false

  def upcase("", _mode), do: ""
  def upcase(text, :default), do: String.upcase(text, :default)
  def upcase(text, :ascii), do: String.upcase(text, :ascii)
  def upcase(text, :greek), do: String.upcase(text, :greek)
  def upcase(text, :turkic), do: String.upcase(text, :turkic)

  def downcase("", _mode), do: ""
  def downcase(text, :default), do: String.downcase(text, :default)
  def downcase(text, :ascii), do: String.downcase(text, :ascii)
  def downcase(text, :greek), do: String.downcase(text, :greek)
  def downcase(text, :turkic), do: String.downcase(text, :turkic)

  def capitalize(text, :default), do: String.capitalize(text, :default)
  def capitalize(text, :ascii), do: String.capitalize(text, :ascii)
  def capitalize(text, :greek), do: String.capitalize(text, :greek)
  def capitalize(text, :turkic), do: String.capitalize(text, :turkic)

  def capitalize(<<"i", rest::binary>>, mode) do
    <<"I", String.downcase(rest, mode)::binary>>
  end

  def capitalize(text, mode) do
    case String.next_grapheme(text) do
      nil -> ""
      {_first, ""} -> String.capitalize(text, :default)
      {_first, rest} -> String.downcase(rest, mode)
    end
  end
end
