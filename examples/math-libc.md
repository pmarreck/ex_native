# Float results across glibc and musl

This ordinary Elixir script reads decimal operands and prints the exact binary64 bits of each input and result. The two captures used the same Elixir 1.20.5 bytecode and stock Erlang/OTP 28.5.0.8 on x86-64 Linux. The running BEAM processes loaded glibc 2.44 and musl 1.2.6 respectively. In this capture, six pairs with identical input bits produced different result bits.

For example, give the script alternating function names and decimal operands.

```bash
elixir examples/math-libc.exs sin 0.117 cos 0.240 exp 0.529
```

With no arguments, it reads function and operand columns from standard input.

```bash
elixir examples/math-libc.exs < examples/math-libc-inputs.tsv
```

The [captured TSV](math-libc-output.tsv) includes the printed decimal results and exact result bits. Here are the bit patterns.

| function | input | input\_bits | glibc\_result\_bits | musl\_result\_bits |
| --- | --- | --- | --- | --- |
| sin | 0\.117 | 3fbdf3b645a1cac1 | 3fbde23ae6d763c6 | 3fbde23ae6d763c7 |
| sin | 0\.369 | 3fd79db22d0e5604 | 3fd7156dd4aa80ae | 3fd7156dd4aa80ad |
| cos | 0\.240 | 3fceb851eb851eb8 | 3fef1533606b465a | 3fef1533606b4659 |
| cos | 0\.258 | 3fd083126e978d50 | 3feef0dce5366151 | 3feef0dce5366152 |
| exp | 0\.529 | 3fe0ed916872b021 | 3ffb27df13424f2f | 3ffb27df13424f30 |
| exp | 0\.663 | 3fe5374bc6a7ef9e | 3fff0cb846a0c171 | 3fff0cb846a0c170 |
| log | 0\.990 | 3fefae147ae147ae | bf8495453e6fd4bc | bf8495453e6fd4bc |

Build the comparison from the pinned project environment.

```bash
report_dir=$(mktemp -d)
nix build .#math-libc-example --out-link "$report_dir/report"
cat "$report_dir/report/comparison.tsv"
table --from tsv --to markdown < "$report_dir/report/comparison.tsv"
```

The check identifies the BEAM executable and its mapped libraries from inside each run. It verifies the ELF interpreter and imported math symbols, captures the two individual TSV outputs, and repeats each run to check stability. It requires identical parsed input bits and at least one differing output. Library and CPU changes can affect the observed last bits. OTP's implementation calls the platform math functions. [OTP 28.5.0.8 source](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/beam/erl_math.c)

ExNative's compiled math calls return correctly rounded results, the same bits on every target and in both linkage modes. The ExNative verification checks the result bits across four targets and requires them to equal a separate MPFR oracle's correctly rounded results. [Compatibility details](../docs/compatibility.md)
