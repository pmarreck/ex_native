defmodule ExNative.Native.IO do
  @moduledoc false

  def chardata_to_string(binary) when is_binary(binary), do: binary
  def chardata_to_string(list) when is_list(list), do: List.to_string(list)
end
