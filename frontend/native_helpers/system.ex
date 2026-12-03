defmodule ExNative.Native.System do
  @moduledoc false

  def get_env do
    Map.new(:os.env(), fn {name, value} -> {List.to_string(name), List.to_string(value)} end)
  end

  def find_executable(program) when is_binary(program) do
    case String.contains?(program, <<0>>) do
      false ->
        case :os.find_executable(String.to_charlist(program)) do
          false -> nil
          path when is_list(path) -> List.to_string(path)
        end

      true ->
        :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
          "cannot execute System.find_executable/1 for program with null byte, got: ",
          inspect(program)
        ])))
    end
  end
end
