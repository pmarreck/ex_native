# Full Phoenix application compilation

The owner requested this future compatibility goal on 2026-11-26. The current
plaintext HTTP endpoint benchmark does not establish Phoenix compatibility.
This goal is additional scope and is not part of a completed milestone claim.

Start with a pinned generated Phoenix application and inventory the compiler,
Mix project, dependency, and runtime gaps. Compile the actual application and
its dependencies, rather than substituting a native endpoint that happens to
return the same response. Qualify the HTTP routing, controller and component
paths, embedded HEEx templates, static asset packaging, supervision, application
configuration, and error behavior used by that fixture. Record separately the
support needed for LiveView, WebSockets, PubSub, persistence, and production
configuration. These are investigation and implementation tasks, not currently
supported features.

Use a generated application with LiveView and Ecto/PostgreSQL enabled as the
acceptance baseline. A static page or a substituted plaintext server cannot
complete the full-application goal. Stage the work so HTTP, templates, LiveView
connections and updates, and database-backed application flows each have
explicit behavioral evidence.

The owner also requested IPv6 and the ancillary facilities expected in a
typical Elixir/Phoenix development environment. Include IPv6 TCP and UDP
loopback, IPv4/IPv6 DNS results and connection selection, TLS certificate
validation and failure handling, HTTP and WebSocket behavior, Plug middleware,
cookies and sessions, configuration, and application supervision. Inventory
development server, rebuild/reload, migrations, and Mix task requirements.
Explicitly classify each as verified, unsupported, or deferred with a reason.

Database acceptance must exercise an actual database through the application's
ordinary adapter stack. Start with pinned Ecto/PostgreSQL and cover connection
pooling, parameter binding, queries, transactions and rollback, migrations,
timeouts, and connection loss/recovery. Use disposable databases and isolated
test credentials. Record SQLite, MySQL, and other adapter coverage separately;
one passing driver does not establish general database compatibility.

Compare the same application on pinned BEAM and ExNative. Measure source-to-
artifact build wall time, startup, warmed throughput, latency, memory, and
artifact size. Identify cache conditions, compilation concurrency settings,
request mix, concurrency, and exact dependency versions. Retain the native
process fault boundary and cooperative scheduling caveats. Do not extrapolate
from the existing plaintext endpoint to a full Phoenix application.

Phoenix embeds templates as functions during compilation. Runtime dependencies
of the generated functions still need native support. JavaScript, CSS, fonts,
and images need deployment packaging or an explicit embedding design.
[Template embedding](https://phoenix-live-view.hexdocs.pm/Phoenix.Component.html#embed_templates/2)
and [deployment](https://phoenix.hexdocs.pm/deployment.html) describe the upstream
behavior to preserve.
