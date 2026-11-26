# SPDX-License-Identifier: MIT
defmodule ExNativePhoenixWeb.CounterLive do
  use ExNativePhoenixWeb, :live_view
  alias ExNativePhoenix.Counters

  @topic "live-counter"

  def mount(_params, _session, socket) do
    if connected?(socket), do: Phoenix.PubSub.subscribe(ExNativePhoenix.PubSub, @topic)
    {:ok, assign(socket, :count, Counters.value())}
  end

  def handle_event("increment", _params, socket) do
    value = Counters.increment()
    Phoenix.PubSub.broadcast(ExNativePhoenix.PubSub, @topic, {:counter_changed, value})
    {:noreply, assign(socket, :count, max(socket.assigns.count, value))}
  end

  def handle_info({:counter_changed, value}, socket) do
    # Concurrent commits can be broadcast in a different order.
    {:noreply, assign(socket, :count, max(socket.assigns.count, value))}
  end

  def render(assigns) do
    ~H"""
    <Layouts.app flash={@flash}>
      <h1 class="text-2xl font-bold">Shared LiveView counter</h1>
      <p>Updates are stored in PostgreSQL and shared with connected visitors.</p>
      <p id="counter-value" class="my-6 text-4xl" aria-live="polite">{@count}</p>
      <button id="increment" class="btn btn-primary" phx-click="increment">Increment</button>
    </Layouts.app>
    """
  end
end
