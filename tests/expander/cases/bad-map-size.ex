defmodule BadSize do
  def bad(value) do
    try do
      map_size(IO.inspect(value))
    rescue
      e in BadMapError -> {:badmap, e.term}
    end
  end
  def run do
    IO.inspect(bad(0))
    IO.inspect(bad(:missing))
    IO.inspect(map_size(%{ok: true}))

    try do
      bit_size(IO.inspect(0))
    rescue
      error in ArgumentError -> IO.inspect(Exception.message(error))
    end

    try do
      byte_size(IO.inspect(:not_binary))
    rescue
      error in ArgumentError -> IO.inspect(Exception.message(error))
    end

    IO.inspect(bit_size(<<5::3>>))
    IO.inspect(byte_size(<<5::3>>))
    :bad_bits = try do
      bit_size(IO.inspect(:bad_bits))
    catch
      :error, :badarg -> :bad_bits
    end
    :bad_bytes = try do
      byte_size(IO.inspect(0))
    catch
      :error, :badarg -> :bad_bytes
    end
    :bad_tuple = try do
      tuple_size(IO.inspect(0))
    catch
      :error, :badarg -> :bad_tuple
    end
    :bad_range = try do
      binary_part("x", IO.inspect(1), 1)
    catch
      :error, :badarg -> :bad_range
    end
    :bad_binary = try do
      binary_part(IO.inspect(:bad), IO.inspect(0), IO.inspect(1))
    catch
      :error, :badarg -> :bad_binary
    end
    :bad_pair = try do
      :erlang.binary_part(IO.inspect(0), {-1, 1})
    catch
      :error, :badarg -> :bad_pair
    end
    :bad_position = try do
      :erlang.binary_part("x", {IO.inspect(2), 1})
    catch
      :error, :badarg -> :bad_position
    end
  end
end
