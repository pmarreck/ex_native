defmodule ReportOrder do
  def run do
    report = %{msg: {:string, "ready"}, meta: %{time: 10, file: "node.ex"}, level: :info}
    {:report, ^report} = IO.inspect({:report, report}, width: :infinity)
    IO.puts(inspect({:report, report}, custom_options: [sort_maps: true]))
    nested = %{z: 1, a: 2}
    map = %{z: 3, a: nested}
    IO.puts(inspect(map))
    IO.inspect(map)
    IO.puts(inspect(map, custom_options: [sort_maps: false]))
    IO.puts(inspect(map, custom_options: [sort_maps: true]))
    missing(map, :missing)
    IO.puts(inspect(%{<<255>> => 2, <<"a">> => 1, <<0>> => 0}))
  end

  def missing(map, key) do
    try do
      Map.fetch!(map, key)
    rescue
      err in KeyError -> IO.puts(Exception.message(err))
    end
  end
end
