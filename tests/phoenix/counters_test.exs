# SPDX-License-Identifier: MIT
defmodule ExNativePhoenix.CountersTest do
  use ExNativePhoenix.DataCase, async: false
  alias ExNativePhoenix.{Counters, Repo}

  test "concurrent increments are not lost" do
    results =
      1..32
      |> Task.async_stream(fn _ -> Counters.increment() end,
        max_concurrency: 8, ordered: false)
      |> Enum.map(fn {:ok, value} -> value end)

    assert Enum.sort(results) == Enum.to_list(1..32)
    assert Counters.value() == 32
  end

  test "a database transaction can roll back an increment" do
    assert {:error, :deliberate} =
             Repo.transaction(fn ->
               assert Counters.increment() == 1
               Repo.rollback(:deliberate)
             end)

    assert Counters.value() == 0
  end
end
