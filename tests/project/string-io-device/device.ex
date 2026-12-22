defmodule StringIoLifecycleOracle do
  def main do
    {:ok, device} = StringIO.open("é\r\nxyz")
    IO.inspect(IO.read(device, :line))
    IO.inspect(IO.binread(device, 2))
    IO.inspect(IO.read(device, 0))
    IO.inspect(IO.read(device, 3))
    IO.inspect(IO.read(device, 0))
    IO.inspect(:file.read(device, 1))
    IO.inspect(IO.write(device, ["café", [?ñ]]))
    IO.inspect(StringIO.close(device))

    IO.inspect(
      StringIO.open("é", fn scoped ->
        part = IO.getn(scoped, "ignored", 1)
        {part, StringIO.contents(scoped)}
      end)
    )

    IO.inspect(
      StringIO.open("é\r\n", [capture_prompt: true], fn scoped ->
        first = IO.gets(scoped, "read> ")
        last = IO.gets(scoped, "eof> ")
        {first, last, StringIO.flush(scoped), StringIO.contents(scoped)}
      end)
    )

    {:ok, malformed} = StringIO.open(<<0xFF, 10, 65>>, capture_prompt: true)
    IO.inspect(:io.request(malformed, {:get_line, :unicode, "ignored"}))
    IO.inspect(:io.request(malformed, {:get_chars, :unicode, "ignored", 1}))
    IO.inspect(StringIO.contents(malformed))
    IO.inspect(:io.request(malformed, {:get_line, :latin1, "captured"}))
    IO.inspect(StringIO.close(malformed))

    outer = self()

    {owner, owner_ref} =
      spawn_monitor(fn ->
        {:ok, owned} = StringIO.open("owned")
        send(outer, {:device, self(), owned})

        receive do
          :finish -> :ok
        end
      end)

    owned =
      receive do
        {:device, ^owner, device} -> device
      end

    owned_ref = Process.monitor(owned)
    send(owner, :finish)

    receive do
      {:DOWN, ^owner_ref, :process, ^owner, reason} -> IO.inspect({:owner, reason})
    end

    receive do
      {:DOWN, ^owned_ref, :process, ^owned, reason} -> IO.inspect({:device, reason})
    end

    IO.puts("complete")
  end
end

defmodule StringIoEncodingOracle do
  def run do
    {:ok, device} = StringIO.open("", encoding: :latin1)
    IO.inspect(:io.getopts(device))
    IO.inspect(:io.request(device, {:put_chars, :unicode, ["café", [?ñ]]}))
    IO.inspect(StringIO.contents(device))
    IO.inspect(:io.request(device, {:put_chars, :unicode, ["ok", [?🍊], "tail"]}))
    IO.inspect(StringIO.contents(device))
    IO.inspect(IO.binwrite(device, <<255>>))
    IO.inspect(:io.setopts(device, encoding: :unicode))
    IO.inspect(:io.request(device, {:put_chars, :latin1, [<<255>>, [?é]]}))
    IO.inspect(:io.getopts(device))
    IO.inspect(StringIO.flush(device))
    IO.inspect(StringIO.close(device))

    {:ok, batched} = StringIO.open("")
    IO.inspect(:io.request(batched, {:requests, [{:put_chars, "first"}, {:put_chars, :unicode, "second"}]}))

    IO.inspect(
      :io.request(
        batched,
        {:requests, [{:put_chars, "third"}, {:get_geometry, :columns}, {:put_chars, "unreached"}]}
      )
    )

    IO.inspect(:io.request(batched, {:put_chars, :unicode, [:invalid]}))
    IO.inspect(:io.request(batched, :unknown))
    IO.inspect(:io.setopts(batched, binary: false))
    IO.inspect(StringIO.close(batched))
    IO.puts("encodings complete")
  end
end

defmodule NativeStringIoDevice do
  defp output_batch do
    {:ok, device} = StringIO.open("abc")
    IO.inspect(:io.requests(device, []))
    IO.inspect(:io.requests(device, [{:requests, [{:put_chars, :unicode, ~c"xy"}]}, :nl]))
    IO.inspect(:io.requests(device, [{:get_chars, "", 2}, {:get_chars, "", 1}]))
    IO.inspect(StringIO.close(device))
  end

  def main do
    StringIoLifecycleOracle.main()
    StringIoEncodingOracle.run()
    inspect_device()
    password_device()
    output_batch()
  end

  defp password_device do
    {:ok, device} = StringIO.open("café\r\nsecond\n", capture_prompt: true)
    true = Process.register(device, :memory_password_fixture)
    IO.inspect(:io.get_password(device))
    IO.inspect(:io.get_password(:memory_password_fixture))
    IO.inspect(:io.get_password(device))
    IO.inspect(StringIO.close(device))

    {:ok, malformed} = StringIO.open(<<255, 10>>, capture_prompt: true)
    IO.inspect(:io.get_password(malformed))
    IO.inspect(StringIO.close(malformed))
  end

  defp inspect_device do
    {:ok, device} = StringIO.open("")
    true = Process.register(device, :native_inspection_fixture)
    IO.inspect(IO.inspect(device, {}, []))

    item = {"café", [1, 2]}
    IO.inspect(IO.inspect(mark(device), observed_item(device, item), label: "entrée"))
    IO.inspect(IO.inspect(:native_inspection_fixture, 42, label: [?β], base: :hex))
    IO.inspect(IO.inspect(device, "unlabeled", label: false, label: "ignored"))

    list = ["ABC", <<255>>, "XYZ"]
    IO.inspect(IO.inspect(device, list, [binaries: :as_binaries, pretty: true, width: 12]))
    IO.inspect(StringIO.close(device))
  end

  defp mark(device) do
    :ok = IO.write(device, "device/")
    device
  end

  defp observed_item(device, item) do
    :ok = IO.write(device, "item/")
    item
  end
end
