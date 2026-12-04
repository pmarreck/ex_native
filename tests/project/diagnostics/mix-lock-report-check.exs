defmodule MixLockReportCheck do
  def run(report) do
    Mix.start()
    key = Path.join(System.tmp_dir!(), "build-path")
    hash = :erlang.md5(key) |> Base.url_encode64(padding: false)
    root = "mix_lock_user#{Mix.Utils.detect_user_id!()}"
    directory = Path.join(System.tmp_dir!(), root)
    actual = "#{hash}/lock_0"
    alias_record = "alias/lock_0"
    unrelated_pid = "unrelated/lock_0"
    cat = Port.open({:spawn_executable, System.find_executable("cat")}, [:binary])
    {:os_pid, different_pid} = Port.info(cat, :os_pid)

    try do
      port =
        Mix.Sync.Lock.with_lock(key, fn ->
          record = File.read!(Path.join(directory, actual))
          <<selector, slots::binary>> = record
          <<port::32, _::binary>> = binary_part(slots, selector * 37, 37)
          true = port > 0
          write_record(directory, alias_record, record)

          pid = Integer.to_string(different_pid)
          padding = 32 - byte_size(pid)

          write_record(
            directory,
            unrelated_pid,
            <<0, port::32, padding, 0::size(8 * padding), pid::binary, 0::296>>
          )

          output = call_report(report)
          expect_listener(output, root, actual, port, System.pid(), "observed")
          expect_listener(output, root, alias_record, port, System.pid(), "observed")
          expect_listener(output, root, unrelated_pid, port, pid, "unconfirmed")

          claims =
            Enum.filter(
              String.split(output, "\n"),
              &String.starts_with?(&1, "Mix lock records share port=#{port} ")
            )

          true = length(claims) == 2

          Enum.each([actual, alias_record, unrelated_pid], fn name ->
            true = Enum.any?(claims, &String.contains?(&1, "#{root}/#{name}"))
          end)

          port
        end)

      output = call_report(report)
      expect_line(output, "Mix lock #{root}/#{actual} port=0 recorded_pid=none")

      expect_line(
        output,
        "Mix lock listener #{root}/#{alias_record} port=#{port} socket_inodes=none recorded_pid=#{System.pid()} pid_fd=unconfirmed"
      )

      IO.puts("Mix lock listener ownership and ambiguous records passed")
    after
      Port.close(cat)
    end
  end

  defp write_record(directory, label, bytes) do
    path = Path.join(directory, label)
    File.mkdir_p!(Path.dirname(path))
    File.write!(path, bytes)
  end

  defp call_report(report) do
    {output, 0} = System.cmd("bash", [report])
    output
  end

  defp expect_listener(output, root, record, port, pid, state) do
    prefix = "Mix lock listener #{root}/#{record} port=#{port} socket_inodes="
    suffix = " recorded_pid=#{pid} pid_fd=#{state}"

    unless Enum.any?(String.split(output, "\n"), fn line ->
             with true <- String.starts_with?(line, prefix),
                  true <- String.ends_with?(line, suffix) do
               count = byte_size(line) - byte_size(prefix) - byte_size(suffix)
               binary_part(line, byte_size(prefix), count) =~ ~r/^[1-9][0-9]*(,[1-9][0-9]*)*$/
             end
           end),
           do: raise("missing live lock observation for #{record}\n#{output}")
  end

  defp expect_line(output, line) do
    unless line in String.split(output, "\n"), do: raise("missing #{line}\n#{output}")
  end
end

[report] = System.argv()
MixLockReportCheck.run(report)
