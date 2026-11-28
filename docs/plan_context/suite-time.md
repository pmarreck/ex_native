# Suite time

Why `./test` takes as long as it does, measured on 2026-11-28, and what
shortens it without skipping a required check.

## What a run builds

- Each configuration (default and prefer-safe) built about 1,040
  derivations, about 994 of them cargo builds of programs that the
  compiler generates from test fixtures: 4,544 s of build time in one
  configuration, a median of 3.4 s and a maximum of 56 s per program.
- Every generated program takes the compiler as an input, so a compiler
  change regenerates and rebuilds all of them, although most programs'
  generated Rust comes out byte for byte the same. Of 475 stored versions
  of one program's generated source, 210 were distinct; four other
  programs showed the same ratio, 40 to 45 percent.
- After both configurations, the host checks run one after another,
  including SDK builds under emulation; a full run on a quiet machine has
  not measured them separately yet.
- Nix ran at most 16 jobs at once (`max-jobs = 16`, `cores = 8`). With
  small, mostly serial program builds, that keeps 16 of the 128 cores
  busy: 994 builds at about 5 s each in 16 slots is about 310 s, against
  444 s measured for the default configuration.

## The build revision in every program's inputs

The compiler embeds its build revision, `rN-abcdef`, which a commit's
clean checkout has, while a working tree and CI's checkout, without Git's
commit count, embed `revision unavailable`. Since every generated program
depended on the labeled compiler:

- every commit, even one that changed only documentation or tests,
  rebuilt every program;
- the clean-commit suite could not reuse the builds of the same content
  made while developing in a working tree;
- CI could never reuse the suite's builds. It reused working-tree builds
  only when their content happened to match the commit, which kept its
  runs between 111 and 542 s. For `a66d114`, whose frontend changed after
  those builds, CI rebuilt everything and stopped at its 30-minute limit
  after 18 of 70 checks, about 2,100 store paths in.

Since r451 the checks and the programs they generate use the compiler
built without the revision (`labeled = false` in `compilerFor`), which is
the one a working tree and CI build, and only the public package and its
exported archive carry the revision. No check asserts the revision's
value.

## Further options

1. Early cutoff: content-addressed derivations for the generation step,
   so that a program whose generated Rust is unchanged reuses its build
   and test result after a compiler change. This would have skipped 55
   to 60 percent of program builds over the stored history, and more for
   changes confined to the standard library. It needs the experimental
   `ca-derivations` feature in the Nix daemon's configuration here and on
   CI, a machine configuration change for the owner to decide.
2. Parallelism: more concurrent jobs with fewer cores each does not help.
   The owner is a trusted Nix user, so `./test` can pass `--max-jobs` and
   `--cores`; the r450 suite at 64 jobs and 2 cores took 1,014 and
   1,043 s for the two configurations, against 444 and 420 s at 16 jobs
   and 8 cores earlier the same day for the same workload of about 1,050
   derivations. Program builds were not the limit: their median rose only
   from 3.6 to 4.0 s. The critical path is the project-loading check,
   which waits 317 s for its inputs and then runs about 38 builds of Mix
   projects one after another inside its sandbox (684 s at 2 cores); each
   gets only the job's cores, so fewer cores per job lengthened it while
   the extra slots idled.
3. Split the project-loading check (`tests/project/check.sh`) into
   independent checks by section, such as invalidation, the application
   environment, runtime configuration, Erlang dependencies and exceptions,
   so that its builds run in parallel and the configuration's critical
   path shortens.
4. Overlap: `./test` builds the two configurations one after the other
   and runs the host checks one after another; one invocation could
   overlap them.
