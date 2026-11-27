# Tests decided out of scope

Elixir's and OTP's test suites verify ExNative's behavior within its
supported scope ([decision 0010](decisions/0010-independent-implementation.md)).
A test from those suites is excluded only after discussing it with the
project owner. The one exception is a test that is clearly out of scope,
such as one that needs distributed Erlang. Even then, it is logged here,
marked for the owner's review, so no exclusion is silent.

Each entry names the suite, file, and test, gives the reason, and records
whether the owner has reviewed it.

| Date | Suite | Test | Reason | Owner review |
|---|---|---|---|---|
