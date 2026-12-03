defmodule StdlibCalls.Queue do
  def calls do
    queues = [
      :not_a_queue,
      {[1 | :broken], []},
      {[], [1 | :broken]},
      :queue.new()
      | for front <- 0..5, rear <- 0..5 do
          {Enum.to_list((front + rear)..(front + 1)//-1), Enum.to_list(1..front//1)}
        end
    ]

    inspection =
      for queue <- queues,
          name <- [:is_queue, :is_empty, :len, :to_list, :reverse, :out, :out_r,
                   :get, :get_r, :peek, :peek_r, :drop, :drop_r, :head, :tail,
                   :last, :init, :daeh, :liat, :lait],
          do: {name, [queue]}

    updates =
      for queue <- queues, value <- [0, 1, 1.0, :extra],
          name <- [:member, :in, :in_r, :cons, :delete, :delete_r],
          do: {name, [value, queue]}

    back = for queue <- queues, do: {:snoc, [queue, :extra]}
    splits = for queue <- queues, at <- -1..10, do: {:split, [at, queue]}
    joins = for left <- queues, right <- queues, do: {:join, [left, right]}
    creation = for n <- 0..8, do: {:from_list, [Enum.to_list(1..n//1)]}
    predicates = [
      fn _ -> true end, fn _ -> false end, fn value -> value < 4 end,
      fn value -> value > 3 end, fn _ -> :invalid end
    ]

    filtering =
      for queue <- queues, predicate <- predicates,
          name <- [:all, :any, :filter, :filtermap, :delete_with, :delete_with_r],
          do: {name, [predicate, queue]}

    expanding =
      for queue <- queues, expand <- [fn value -> [value, -value] end, fn _ -> [] end],
          do: {:filter, [expand, queue]}

    replacing = for queue <- queues, do: {:filtermap, [fn value -> {true, -value} end, queue]}
    folding = for queue <- queues, do: {:fold, [fn value, acc -> [value | acc] end, [], queue]}

    [[{:new, []}]]
    |> Enum.concat([inspection, updates, back, splits, joins, creation,
                    filtering, expanding, replacing, folding, observed_callbacks()])
    |> Enum.concat()
  end

  # any/all inspect the front first and the rear in its stored (reverse)
  # order. Filter/fold walk logical queue order. Observe the hooks, not
  # merely the final value, so order and short-circuiting are checked.
  defp observed_callbacks do
    queue = {[5, 4, 3], [1, 2]}
    state = %{
      setup: fn -> Process.put(:visited, []) end,
      observe: fn -> :lists.reverse(Process.get(:visited)) end
    }

    for name <- [:all, :any, :filter, :filtermap, :fold, :delete_with, :delete_with_r],
        stop <- [:never, 4] do
      visit = fn value ->
        Process.put(:visited, [value | Process.get(:visited)])
        case name do
          :all -> value != stop
          name when name in [:filter, :filtermap] -> true
          _ -> value == stop
        end
      end
      args = case name do
        :fold ->
          fold = fn value, acc ->
            visit.(value)
            [value | acc]
          end
          [fold, [], queue]
        _ -> [visit, queue]
      end
      {name, args, state}
    end
  end
end
