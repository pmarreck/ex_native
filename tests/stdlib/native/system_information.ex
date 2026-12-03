defmodule NativeSystemInformationContract do
  def main do
    IO.inspect(:erlang.system_info(:endian))
    IO.inspect(:erlang.system_info(:otp_release))
    IO.inspect(:erlang.system_info(:schedulers))
    IO.inspect(:erlang.system_info(:schedulers_online))
    IO.inspect(System.endianness())
    IO.inspect(System.otp_release())
    IO.inspect(System.schedulers())
    IO.inspect(System.schedulers_online())
    IO.inspect(read(:endian))
    IO.inspect(read(:otp_release))
    IO.inspect(read(:schedulers))
    IO.inspect(read(:schedulers_online))
    IO.inspect(read(1))
    IO.inspect(:re.version())
    IO.inspect(Regex.version())
  end

  def actor do
    parent = self()
    child = spawn(fn ->
      send(parent, {self(), System.schedulers(), System.schedulers_online()})
    end)

    receive do
      {^child, schedulers, online} ->
        IO.inspect({schedulers, online})
    end

    main()
  end

  defp read(item) do
    :erlang.system_info(item)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
