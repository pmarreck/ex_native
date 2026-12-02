Code.require_file("calls/process.exs", __DIR__)

{_, _, spec} = Enum.find(StdlibCalls.Process.calls(), &(elem(&1, 0) == :cancel_timer))
deadline = -100_000
before_call = deadline - 10_000
after_call = before_call + 10
window = {deadline, before_call}

normalize = fn result -> spec.normalize.({{:ok, result}, {:unchanged, window, after_call}}) end
{{:ok, :time_left}, :unchanged} = normalize.(deadline - after_call - 1)
{{:ok, :time_left}, :unchanged} = normalize.(deadline - before_call)
{{:ok, false}, :unchanged} = normalize.(false)

for invalid <- [-1, deadline - after_call - 2, deadline - before_call + 1] do
  {:invalid_observation, {:remaining_time, ^invalid, ^window, ^after_call, :unchanged}} = normalize.(invalid)
end

IO.puts("timer oracle accepted distinct valid intervals and rejected out-of-window values")
