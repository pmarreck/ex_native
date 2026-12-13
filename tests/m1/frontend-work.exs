# Control for the frontend's work (frontend/work.exs): the reductions it
# reports leave out those of the VM's dirty process signal handlers, which
# count how long a process running dirty kept them waiting, not work
# (docs/plan_context/work-budgets.md). The handlers are made busy here on
# demand: each takes every message it is sent, so 100,000 messages to each
# add their handling to the VM's count. The frontend's work must rise by
# what the sender did, not by what the handlers did.
# Usage: elixir frontend-work.exs WORK_EXS
[work] = System.argv()
Code.require_file(work)
alias ExNative.Frontend.Work

handlers =
  for pid <- Process.list(),
      Process.info(pid, :initial_call) ==
        {:initial_call, {:erts_dirty_process_signal_handler, :start, 0}},
      do: pid

if handlers == [], do: raise("found none of the VM's dirty process signal handlers")

# Waits until the handlers have taken every message, for at most 30 s.
drained = fn drained, tries ->
  cond do
    Enum.all?(handlers, &(Process.info(&1, :message_queue_len) == {:message_queue_len, 0})) -> :ok
    tries == 0 -> raise "the handlers did not take their messages"
    true ->
      Process.sleep(10)
      drained.(drained, tries - 1)
  end
end

parent = self()

sender =
  spawn(fn ->
    receive do
      :go -> :ok
    end

    for _ <- 1..100_000, handler <- handlers, do: send(handler, :control)
    send(parent, :sent)

    receive do
      :stop -> :ok
    end
  end)

before_work = Work.reductions()
before_handlers = Work.handler_reductions()
{:reductions, before_sender} = Process.info(sender, :reductions)
send(sender, :go)

receive do
  :sent -> :ok
end

drained.(drained, 3000)
after_work = Work.reductions()
after_handlers = Work.handler_reductions()
{:reductions, after_sender} = Process.info(sender, :reductions)
send(sender, :stop)

handled = after_handlers - before_handlers
sent = after_sender - before_sender
counted = after_work - before_work

IO.puts(
  "frontend work control: the handlers took #{handled} reductions and the " <>
    "sender #{sent}; the work rose #{counted}"
)

cond do
  handled < 300_000 ->
    raise "the handlers took only #{handled} reductions for #{length(handlers) * 100_000} messages"

  counted < sent ->
    raise "the work rose #{counted}, less than the sender's #{sent}"

  counted - sent >= div(handled, 2) ->
    raise "the work counted the handlers' reductions: it rose #{counted} " <>
            "for the sender's #{sent} and the handlers' #{handled}"

  true ->
    :ok
end
