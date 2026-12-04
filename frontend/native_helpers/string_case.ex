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
end
