[fixture, inventory] = System.argv()
severities = [:emergency, :alert, :critical, :error, :warning, :notice, :info, :debug]
exports = :logger.module_info(:exports) |> Enum.filter(fn {name, _arity} -> name in severities end) |> Enum.sort()
expected = (for name <- severities, arity <- 1..3, do: {name, arity}) |> Enum.sort()
true = exports == expected

inputs = %{
  1 => [["message"]],
  2 => [["message", %{probe: true}], ["format ~s", ["argument"]]],
  3 => [["format ~s", ["argument"], %{probe: true}]]
}
script = for {name, arity} <- exports, args <- Map.fetch!(inputs, arity) do
  encoded = Enum.map_join(args, ", ", &inspect/1)
  "    IO.inspect({#{inspect(name)}, #{arity}, :logger.#{name}(#{encoded})})\n"
end

File.write!(fixture, ["defmodule NativeLoggerLevelWrappers do\n  def main do\n",
  "    :ok = :logger.set_primary_config(:level, :none)\n",
  script, "    IO.puts(\"completed\")\n  end\nend\n"])
File.write!(inventory, Enum.map(exports, fn {name, arity} -> "logger.#{name}/#{arity}\n" end))
