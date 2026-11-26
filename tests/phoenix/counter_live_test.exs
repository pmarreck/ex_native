# SPDX-License-Identifier: MIT
defmodule ExNativePhoenixWeb.CounterLiveTest do
  use ExNativePhoenixWeb.ConnCase, async: false
  import Phoenix.LiveViewTest
  alias ExNativePhoenix.Counters

  test "clicks persist and a new connection reads the saved value", %{conn: conn} do
    assert Counters.value() == 0
    {:ok, view, _html} = live(conn, "/counter")
    assert has_element?(view, "#counter-value", "0")
    view |> element("#increment") |> render_click()
    assert has_element?(view, "#counter-value", "1")
    assert Counters.value() == 1

    {:ok, new_view, _html} = live(build_conn(), "/counter")
    assert new_view.pid != view.pid
    assert has_element?(new_view, "#counter-value", "1")
  end

  test "connected visitors receive shared updates", %{conn: conn} do
    {:ok, first, _html} = live(conn, "/counter")
    {:ok, second, _html} = live(build_conn(), "/counter")
    first |> element("#increment") |> render_click()
    assert render(second) =~ ~s(id="counter-value")
    assert has_element?(second, "#counter-value", "1")

    second |> element("#increment") |> render_click()
    render(first)
    assert has_element?(first, "#counter-value", "2")
    assert Counters.value() == 2
  end
end
