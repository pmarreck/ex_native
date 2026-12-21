defmodule ChangeFailure do
  def run do
    try do
      :sys.change_code(:no_upgrade_server, Callback, :v1, :detail)
    catch
      :exit, reason -> IO.inspect(reason)
    end
  end
end
