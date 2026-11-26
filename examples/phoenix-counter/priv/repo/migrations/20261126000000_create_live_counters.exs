# SPDX-License-Identifier: MIT
defmodule ExNativePhoenix.Repo.Migrations.CreateLiveCounters do
  use Ecto.Migration

  def change do
    create table(:live_counters, primary_key: false) do
      add :id, :bigint, primary_key: true
      add :value, :bigint, null: false, default: 0
    end

    execute "INSERT INTO live_counters (id, value) VALUES (1, 0)",
            "DELETE FROM live_counters WHERE id = 1"
  end
end
