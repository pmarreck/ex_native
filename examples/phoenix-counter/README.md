# LiveView counter reference

This is the BEAM reference for full Phoenix application compatibility. It is
not yet supported by ExNative's native compiler. It combines a generated
Phoenix 1.8.17 application with a shared LiveView counter, an Ecto schema,
and a PostgreSQL migration. The generator retains its default HTML, assets,
LiveView, dashboard, mailer, and development tooling. The complete dependency
graph is locked in `tests/phoenix/mix.lock`.

At `/counter`, clicking Increment atomically updates PostgreSQL and broadcasts
the value to connected visitors. Reloading reads the persisted value. The
reference entry binds to IPv4 loopback. Counter updates tolerate notifications
arriving out of order.

Build the development reference with the repository's pinned toolchain:

```sh
nix build .#phoenix-reference --out-link .nix-out/phoenix-reference
```

Create an empty PostgreSQL database for this example and set `DATABASE_URL`
to its connection URL. Generate a secret and configure the local release:

```sh
export DATABASE_URL='postgresql://USER:PASSWORD@localhost/exnative_phoenix_demo'
export SECRET_KEY_BASE="$(nix develop --command elixir -e 'IO.write(Base.encode64(:crypto.strong_rand_bytes(64)))')"
export PHX_HOST=localhost
export PORT=4000
export RELEASE_DISTRIBUTION=none
export RELEASE_COOKIE=exnative_local_reference

.nix-out/phoenix-reference/bin/exnative_phoenix eval 'ExNativePhoenix.Reference.migrate()'
.nix-out/phoenix-reference/bin/exnative_phoenix eval 'ExNativePhoenix.Reference.main()'
```

Open `http://localhost:4000/counter` in two tabs to observe shared updates.
This is a development reference hosted by BEAM; it is not a standalone
ExNative executable or a deployment package.

`nix build .#phoenix-beam-check` uses a private PostgreSQL cluster. It checks
connected LiveView events, updates between visitors, a new connection reading
saved state, concurrent database increments, transaction rollback, compiled
assets, and an HTTP smoke test of the production release. These checks do not
establish ExNative compatibility or browser WebSocket transport coverage.
