# erlang:error/2 with badarg, node/0, and a clause that the argument types
# make unreachable, in Erlang dependency code.
defmodule ErlangErrors do
  def run do
    IO.inspect(:erl_helper.checked_double(21))
    IO.inspect(:erl_helper.tagged(:items, [1, 2]))
    IO.inspect(:erl_helper.where())

    try do
      :erl_helper.checked_double(-1)
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  # The name may be an integer, so the first clause's guards are not proven
  # and the second clause, with its unsupported call, must compile.
  def unproven do
    name = if System.argv() == [], do: :items, else: 7
    :erl_helper.tagged(name, [1])
  end
end
