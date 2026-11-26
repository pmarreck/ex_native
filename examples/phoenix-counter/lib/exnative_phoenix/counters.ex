# SPDX-License-Identifier: MIT
defmodule ExNativePhoenix.Counters.Counter do
  use Ecto.Schema

  @primary_key {:id, :integer, autogenerate: false}
  schema "live_counters" do
    field :value, :integer
  end
end

defmodule ExNativePhoenix.Counters do
  import Ecto.Query
  alias ExNativePhoenix.Counters.Counter
  alias ExNativePhoenix.Repo

  def value, do: Repo.get!(Counter, 1).value

  def increment do
    query = from counter in Counter, where: counter.id == 1, select: counter.value
    {1, [value]} = Repo.update_all(query, inc: [value: 1])
    value
  end
end
