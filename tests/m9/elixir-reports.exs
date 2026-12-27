# elixir -r PROGRAM elixir-reports.exs MODULE FUNCTION COUNT: calls the function
# and writes the reports of its failed processes to stderr, as Elixir's log
# words them. It fails unless there are COUNT of them. The log writes a report
# at some later time. This handler sends each one here with its process, and one
# more process, which fails last, ends the wait.
defmodule ElixirReports do
  def log(event, %{config: %{owner: owner}, formatter: {module, config}}) do
    text = IO.chardata_to_string(module.format(event, config))
    send(owner, {:report, event.meta.pid, text})
  end

  def collect(last, texts) do
    receive do
      {:report, ^last, _text} -> Enum.reverse(texts)
      {:report, _pid, text} -> collect(last, [text | texts])
    after
      60_000 -> raise "the report of the last process did not arrive"
    end
  end
end

[module, function, count] = System.argv()
:ok = :logger.remove_handler(:default)
formatter = Logger.Formatter.new(format: "$message\n", colors: [enabled: false])
:ok = :logger.add_handler(:reports, ElixirReports, %{config: %{owner: self()}, formatter: formatter})
apply(Module.concat([module]), String.to_existing_atom(function), [])
reports = ElixirReports.collect(spawn(fn -> raise "last" end), [])

if length(reports) != String.to_integer(count) do
  raise "expected #{count} reports, got #{length(reports)}"
end

IO.write(:stderr, reports)
