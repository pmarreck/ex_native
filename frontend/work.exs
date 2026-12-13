defmodule ExNative.Frontend.Work do
  @moduledoc """
  The work the frontend's VM did, which the compiler reports to checks
  that budget it (crates/exnative-cli/src/work_report.rs).
  """

  @handler {:erts_dirty_process_signal_handler, :start, 0}

  @doc """
  The reductions this VM executed, the BEAM's count of work done, less
  those of its dirty process signal handlers.

  While a process runs on a dirty scheduler, as the frontend's main
  process does to collect its large heap, the VM's handler processes take
  its signals in its place. When the process holds its main lock, the
  handler is told to try again and sends itself the request anew
  (erts_dirty_process_signal_handler.erl and
  `erts_internal_dirty_process_handle_signals_1` in OTP's
  erl_proc_sig_queue.c), so it counts reductions for as long as the
  dirty work takes, which load stretches, not for any work the frontend
  does: one check's frontend counted 1.7 million reductions or 2.7
  million (docs/plan_context/work-budgets.md).
  """
  def reductions do
    {reductions, _} = :erlang.statistics(:exact_reductions)
    reductions - handler_reductions()
  end

  @doc """
  The reductions of the VM's dirty process signal handlers. A VM without
  one raises: its work would otherwise count their polling unseen.
  """
  def handler_reductions do
    counts =
      for pid <- Process.list(),
          Process.info(pid, :initial_call) == {:initial_call, @handler},
          {:reductions, count} <- [Process.info(pid, :reductions)],
          do: count

    if counts == [], do: raise("found none of the VM's dirty process signal handlers")
    Enum.sum(counts)
  end
end
