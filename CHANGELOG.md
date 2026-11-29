# Changelog

All notable Codex VL changes are tracked here.

Codex VL tracks OpenAI Codex upstream, but this changelog only covers fork-specific work.

## 0.172.0-vl.1 - 2026-11-28 - Upstream rust-v0.172.0

### Codex VL changes

- Upstream `rust-v0.172.0`: thread links from search results and transcripts
  open saved conversations and nested agents inside the terminal, pressing
  `Tab` completes arguments for supported slash commands (such as `/mcp lo` to
  `/mcp login`), `Shift+Up` and `Shift+Down` jump between task groups in the
  agent command center, optional stdio MCP servers with cached tool lists start
  lazily on their first tool call by default, per-tool approval reviewers can
  be configured for connected app tools in `config.toml`, and app-server
  clients can select Amazon Bedrock Runtime during setup or sign-in. Upstream
  fixes: `codex exec resume` preserves saved sandbox permissions, working
  directory and workspace roots unless explicitly overridden, remote sessions
  preserve working directories, workspace roots and writable paths across
  different client and server operating systems, provider errors surface as
  soon as they arrive in response streams with spend-limit scope reporting,
  interrupting a parent turn preserves queued child-agent replies for the next
  turn, `PageUp`/`PageDown` page through tall answer choices, and cloud replies
  that finish after history loads update in place. Upstream chores: Code Mode
  uses gRPC for all host connections (deprecating `code_mode_host_grpc`), the
  bundled `openai-docs` skill covers migration to GPT-6.2 Astra and Sol, and
  Python repository tooling verifies dependency hashes against the lockfile.
- Fork adaptations and dependencies: unified-exec child environment hardening
  uses a dedicated `ExecRequest::env_mut()` accessor alongside upstream's
  read-only `env()`, the Vivling turn capsule summarizes from the same source
  as desktop notifications (final message or committed turn response),
  `codex-code-mode` drops the unused `codex-utils-process` dependency to match
  upstream, `etherparse` in `codex-linux-sandbox` moves to `0.21.1`
  (`RUSTSEC-2026-0596`) with the obsolete `RUSTSEC-2026-0253` waiver removed
  from `deny.toml` and `.cargo/audit.toml`, and clippy warnings across the
  memory core and Vivling model store are cleared.

## 0.171.0-vl.1 - 2026-11-24 - Upstream rust-v0.171.0

### Codex VL changes

- Upstream `rust-v0.171.0`: the model catalogs gain GPT-6.2 Sol and Astra,
  with Sol as the default catalog selection, the TUI workspace is enabled by
  default with document previews, image previews and subagent transcripts
  beside the main conversation, the non-Vim prompt composer gains
  configurable undo and redo shortcuts, `codex exec --remote <ADDR>` starts
  or resumes noninteractive sessions on an existing app server, `/rc` and
  `/remote` manage local remote control and show device pairing codes, and
  custom MCP status lines can be selected and authored through `/statusline`
  when `tui_extensions_statusline` is enabled. Upstream fixes: drafts,
  queued follow-ups and interrupted input stay with their original threads
  when switching or resuming sessions, permission profiles survive working
  directory changes, a late completion event no longer cancels the approvals
  of a newer turn, earlier edits survive in aggregate diffs when a turn is
  steered, scrolling no longer inserts stray characters, the composer caret
  stays anchored while typing, redraws use current terminal dimensions, and
  enterprise MCP sign-in works with identity providers that issue ID tokens
  without refresh tokens. Upstream chores: source builds and release tooling
  move to Rust 1.99.1, and XML dependencies are updated with obsolete
  security advisory exceptions removed.
- Loop schedules and dependencies: the daily schedules of `/loop` resolve
  their time zone with `jiff` against an embedded database, so the same
  schedule means the same time on every host, Android and Termux included,
  and a rule change that does not move the clock is not read as a repeated
  hour; `chrono-tz` leaves the tree. The voice runtime payloads are pinned to
  `rust-v0.171.0`, the installation ID is read under a shared lock so that
  readers do not serialize, and `rustix`, `url` and `cookie` move to their
  patched releases.
- Upstream `rust-v0.167.2` and `rust-v0.170.0`, whose changes this base
  also carries: tool updates are sent incrementally by default on Google
  Cloud Vertex AI, with `incremental_tools_legacy_gcp = false` under
  `[features]` to opt out; WebRTC negotiation is added for realtime voice
  calls in the TUI; OpenTelemetry HTTP exporters refresh their
  authentication headers automatically; identically named MCP servers can
  be used across environments behind experimental support; oversized
  WebSocket requests fall back to HTTP without unnecessary retries; and
  the MCP OAuth credential races during cancellation, login and logout
  are fixed.

## 0.167.0-vl.1 - 2026-11-06 - Upstream rust-v0.167.0

### Codex VL changes

- Upstream `rust-v0.167.0`: the agent command center opens in embedded mode
  with `codex agents --no-daemon` and marks unread results and sessions, the
  terminal session picker switches between connected backends while keeping
  drafts, local image attachments preview in the composer and viewed image
  paths become clickable, Google Cloud Vertex AI setup joins onboarding under
  "Sign in another way" behind the `gcp_setup_wizard` feature, system proxy
  support is exposed as an experimental setting, and patch details expand
  inline while an approval prompt is open. Upstream fixes: saved chats stay
  visible after model provider changes with an editable continuation prompt
  for chats that cannot resume, `Ctrl+L` clears the display while keeping
  history reachable through `Ctrl+T`, an exposed leading bang stays a literal
  draft, network approval prompts close when their requests end and serialize
  per endpoint, realtime V3 conversations preserve completed speech in chat
  history, and context compaction accounts for retained output from failed
  responses and responses without usable usage data. Upstream chores: DotSlash
  manifests reference the Cargo packages shipped with the release and Linux
  musl builds use fewer allocator arenas to reduce idle memory after
  conversations unload.
- Vivling session commands: `/vivling status`, `/vivling layout`, and
  `/vivling loop-strategy` parse case-insensitively with whole-word argument
  matching, `/vivling help` now lists `layout`, `loop-strategy`, and `memory`
  with deprecated long forms resolved by their full command spelling, the
  model errors say what the session commands actually do, `/loop` is
  reachable directly from the slash command, and status distinguishes
  managed-loop readiness from loop-owner readiness. Docs: the Vivling
  command reference (`docs/vivling_commands.md`) covers every `/vivling`
  subcommand, the sibling `/vl`, `/vla`, and `/loop` commands, and the
  keyboard shortcuts, linked from the README.

## 0.166.0-vl.2 - 2026-11-03 - V8 security rebuild

### Codex VL changes

- Security: V8 rebuilt with the backport of the fix for CVE-2026-85046 (type
  confusion in `Array.prototype.sort`) on every published platform (Linux x64,
  Linux arm64 musl, Android arm64, macOS arm64 via postinstall); the V8
  archives come from the `rusty-v8-v152.2.0-vl1` release, pinned by checksum.
- Packaging: every non-Windows consumer, CI and the source package build
  including archive overrides, refuses a V8 archive without the backport
  marker.
- Fixes: `/vivling help` now lists `layout`, `loop-strategy` and `memory`.
- Docs: added the Vivling command reference (`docs/vivling_commands.md`),
  linked from the README.

## 0.166.0-vl.1 - 2026-10-31 - Upstream rust-v0.166.0

### Codex VL changes

- Upstream `rust-v0.166.0`: keyboard-driven transcript selection with word,
  line, and page motions plus integrated search, Markdown rendered consistently
  in async questions, choices, answers, and transcript replies, GPT-6.1 Terra
  in the bundled, Vertex AI, and Bedrock model catalogs, `codex queue --resume`
  for unloaded threads, clearer safety-block explanations with selectable safer
  follow-up prompts, and `codex doctor --network-only`. Upstream fixes:
  acknowledged approval and permission settings preserved when resuming or
  forking threads, local image attachments preserved when restoring killed
  composer text, standalone release cleanup on macOS fixed, spawned descendant
  threads restored when unarchiving their parent, app-server thread startup and
  shutdown races fixed with prompt runtime release, TUI reconnection recovery
  improved including offline `/quit` and `/exit`, and reasoning-token accounting
  preserved across resume and fork. Upstream chores: Bazel switched to
  source-built V8 with target-matched bindings, the standalone executor shipped
  in canonical release packages, and toolchains standardized on Node 24.22.1
  and Rust 1.95.0.
- Cleanup: clippy findings in fork code fixed or justified and the touched
  files reformatted with rustfmt (no behavior changes).

## 0.165.0-vl.1 - 2026-10-28 - Upstream rust-v0.165.0

### Codex VL changes

- Upstream `rust-v0.165.0`: built-in Google Cloud Vertex AI provider
  (`model_provider = "gcp"`), GPT-6.1 Terra added to model catalogs, repository
  filter in session picker and directory grouping in agent command center,
  experimental attached thread forks in app-server API, reasoning effort
  changes enabled by default, and memory v2 enabled by default for fresh
  profiles with external-agent memory imports. Upstream fixes: fresh TUI
  sessions honor server approval reviewer defaults, TUI preferences remain
  editable with invalid execution settings, dropped response futures cancel
  remote MCP tool requests, interrupts and Plan mode prevent queued agent
  messages from resuming work, non-retryable model-not-found errors preserved,
  and marketplace URL userinfo backslash gap closed.
- Stop rewriting `LD_LIBRARY_PATH` on Android: the native binary resolves its
  shared libraries via `$ORIGIN` in DT_RUNPATH, preserving caller-provided paths.
- Scrub launcher-private CODEX metadata from external child processes on Android
  across shell/exec, MCP stdio servers, hooks, cloud tasks, plugins, worktree,
  and tools boundaries; preserve caller-provided loader variables.
- Refresh dependency security audits: update webpki and ctutils, ignore accepted
  upstream advisories in deny.toml, and align process utilities formatting.
- Add test coverage for launcher child environment policies and boundary sentinels.

## 0.162.1-vl.1 - 2026-10-11 - Upstream rust-v0.162.1

### Codex VL changes

- Upstream `rust-v0.162.1`: multi-line asynchronous questions keep their line
  breaks and complete hyperlink destinations instead of crashing the TUI
  (#51866), and daemon feature compatibility checks apply only to explicit
  command-line feature overrides (#52648).
- Add a one-line Vivling layout next to the three-line CRT one. Switch with
  `/vivling layout <full|line>`; the choice is persisted under `[vivling] layout`
  in the Codex home `config.toml` with a structured TOML edit: comments and every
  other key are kept, a config that cannot be parsed or whose `[vivling]` is not a
  table is left untouched, and a failed save is reported while the layout still
  applies for the session.
- Re-arm blocked loop job ticks on a backoff ladder (one second doubling up to
  one minute) instead of re-firing them on every refresh, so a busy turn no
  longer makes a pending loop spin at full speed. The persisted occurrence
  state is untouched; a warning is shown once when a job first settles at the
  cap.
- Clear a stale turn-start latch after a timeout: when the core never acknowledges
  a message, the TUI warns, and after 60 seconds it stops holding the later
  queued messages hostage and lets them flow again.
- Keep the daemon startup test fixture on the fork state directory and package
  manifest paths.
- Carries the 0.162.0 line, which only ever existed as the GitHub pre-release
  `v0.162.0-vl.1` and never reached npm: `daemon stop`
  also stops the updater, the update loop ends when the fork refuses a
  standalone update, a too-long socket path is reported with its limit, and
  the updater pid record is removed when the updater exits. File locks keep
  degrading on filesystems that do not implement them (Termux storage),
  Android packages are accepted without a bundled ripgrep, and the packaged
  voice runtime ships in the macOS arm64 and glibc Linux packages (the Linux
  helper links alsa-lib statically).

## 0.160.0-vl.3 - 2026-10-05 - Upstream rust-v0.160.0

### Codex VL changes

- Keep Fleet sessions without an identity channel on an embedded app-server,
  including when automatic daemon startup is enabled or a shared daemon is
  already running. Explain the fallback without exposing identity data.
- Preserve shared daemon startup for sessions with an identity channel and
  reject explicit shared endpoints when Fleet identity is unavailable.

## 0.160.0-vl.2 - 2026-10-05 - Upstream rust-v0.160.0

### Codex VL changes

- Recover from a stale daemon PID record when the PID belongs to another user.

## 0.160.0-vl.1 - 2026-10-02 - Upstream rust-v0.160.0

### Codex VL changes

- Terminal cleanup and exit reporting tolerate disconnected stdout and stderr
  without triggering another panic; fatal errors still exit with status 1.

- **The packed npm tarball now carries the mapped `codex-package` layout.** It ships
  `bin/codex`, `bin/codex-code-mode-host`, `codex-path/rg`, `codex-resources/bwrap`
  and a `codex-package.json` manifest with `variant: "codex-vl"`, `entrypoint` and
  the target triple. The managed daemon requires that manifest
  (`prepare_install` refuses a package without it), so an install from npm is a
  complete package, not a lone launcher.
- **remote-control starts from an npm install on the phone too.** With the mapped
  layout inside the tarball, the daemon launched by the npm package finds its
  `bin/codex` and the `-vl` manifest instead of failing with "reinstall codex-vl".
- **Android is a first-class platform target.** `aarch64-linux-android` is
  understood by `platform_target` and packaged like the desktop targets, so the
  same mapped layout is produced for Android.
- **A codex-vl daemon coexists with the upstream one (isolation L1+L2).** The
  managed packages, the state directory and the control socket use the dedicated
  `-vl` namespaces, so a codex-vl daemon and an upstream `codex` daemon run on the
  same machine without sharing sockets, state or package locations.
- **On Termux the daemon reuses the npm-installed binary instead of demanding
  a standalone install.** The lifecycle recalculation on Android keeps the
  selection made by the npm launcher (re-checked against the `-vl` manifest)
  rather than requiring `packages/app-server-daemon-vl/current`, which an npm
  install never creates.
- **`npm pack --json` is read in both shapes.** npm 12 returns a keyed object
  where npm ≤11 returns an array; the packaging script accepts either, so a local
  `npm pack` with npm 12 no longer aborts before the tarball is inspected.
- **`codex-vl-exec` resolves the mapped platform layout too.** The second npm
  entrypoint now finds the native binary in the `codex-package` layout as well as
  the legacy `vendor/<triple>/codex/codex` one, so `codex-vl-exec --version` and
  exec runs work straight from an npm install of the new package.
- **The packaging workflows compile bubblewrap from a neutral path and reject
  CI-checkout leakage.** The bwrap sources are built under `/tmp/cvl-bwrap`, the
  cargo target dir lives outside the CI checkout (`/tmp/cvl-target`, remapped to
  `/target`), and a guard derived from the CI repository name refuses a tarball
  that embeds the runner checkout path, for any repository the workflows run in.

### Upstream

- Upstream `rust-v0.159.3`, a small maintenance release on the 0.159 line:
  eligible local sessions signed in with ChatGPT can now show optional reminders
  to complete account security setup (#49744). The server keeps ownership of
  eligibility and rollout; when a notice is unavailable no banner is shown.
- Upstream `rust-v0.160.0` (56 commits): input typed before a reconnect is
  preserved and sent afterwards (#49105), projectless sessions honor workspace
  defaults (#49160), app-server provider defaults are honored in the TUI
  (#49161), explicit provider model catalogs are authoritative (#49135),
  X11 primary selection and middle-click paste (#49112), content-filter retry
  guidance (#49119), background subprocesses no longer open Windows console
  windows (#49164), and model provider lookup in TUI history is fixed (#49171).

## 0.158.0-vl.1 - 2026-09-29 - Upstream rust-v0.158.0

### Codex VL changes

- Merge of upstream `rust-v0.156.1..rust-v0.158.0` (333 commits) with the fork feature
  register applied: 47 conflicts resolved by hand, no whole-side takes on code.
- **Vivling is carried over intact.** The Vivling runtime, per-loop delegation to the
  Vivling assistant, recurring/daily/one-shot loop scheduling with at-most-once
  occurrences, and the end-of-tick summaries are unchanged from 0.156.1: this merge
  does not touch them, and they build and pass the release gate on top of the new
  upstream core.
- Termux: restore native daemon startup and private sockets (#28, thanks @PeiPei233)
- **The Guardian keeps its fail-closed node REPL policy guard on the new review flow.**
  `GuardianNodeReplPolicy::from_messages` still takes the model slug and the resolved
  model messages and refuses oversized catalog text before it can reach the prompt.
  Upstream removed the `compaction_model_hash` sync-review gate in the same
  area (#47272); the fork follows the upstream decision there.
- **The in-process app-server keeps the managed-identity gate.** Upstream rewrote
  `start_uninitialized` around `ConfigManager`/`bootstrap::configure`; the rewritten
  body still validates the fork identity channel and fails closed with
  `IDENTITY_CHANNEL_BROKEN` before any client is served.
- **MCP binding context survives the new thread-start path.** Upstream now reserves a
  thread id and registers the creating connection before `thread/start` returns; the
  per-connection binding context is applied on top of that flow.
- **The daemon managed-install tests are restored.** Upstream replaced
  `managed_install_tests.rs` wholesale; the six `managed_codex_bin_*` tests (self-exe
  routing for npm/bun/vite-plus/other, standalone/brew fallback) and the
  `with_self_exe` helper are back, adapted to the renamed
  `executable_identity_from_reader`.
- **The bundled model catalog follows the upstream 0.158 catalog** (the fork carried a
  manual GPT-6 Sol/Luna backport that upstream has since shipped officially), and the
  model-migration prompts follow the provider-scoped upstream table.

### Upstream

- Upstream `rust-v0.157.0`, `rust-v0.157.1` and `rust-v0.158.0`: fullscreen transcript
  with text selection by default, conversation fork shortcut, Mermaid rendering,
  remote-control WebSocket exec-server with bearer token, MCP OAuth client secrets,
  `/import` in remote sessions, approval review that can retry with new input,
  Guardian instruction deduplication and sync review across compaction hash
  differences, Windows sandbox fixes for Windows 10 paths and nested writable roots.

## 0.156.1-vl.2 - 2026-09-24 - Upstream rust-v0.156.1

### Codex VL changes

- **An approved patch now runs on builds that cannot provide a filesystem sandbox.**
  On Android/Termux builds the platform has no sandbox backend at all, so the executor
  refused the first attempt of an approved patch with "filesystem sandbox cannot be
  enforced on this executor" and the patch never ran. The approval is now honoured on
  the existing unsandboxed path, while every platform that can sandbox keeps the
  sandboxed first attempt and policies with denied reads keep failing closed.

## 0.156.1-vl.1 - 2026-09-24 - Upstream rust-v0.156.1

### Codex VL changes

- **The Guardian parent-fallback guard stays fail-closed on the new model-switch
  path.** A model switch now validates the parent-fallback policy sources of the
  destination and of every retained model before the policies are compared, so an
  oversized catalog message refuses the switch instead of reaching the Guardian
  prompt.
- **The 8 KiB cap on model messages follows the upstream refactor.** Validation runs
  where the resolved messages are built, and the remote catalog loader now drops
  only the oversized model instead of hiding the whole catalog.
- **The status-indicator watch follows the upstream progress/shimmer condition:** the
  background-terminal frame branch keeps its bounded interval on top of it.

### Upstream

- Upstream `rust-v0.156.0` and `rust-v0.156.1`: GPT-6 model family, daemon-managed
  installs gain an updater loop with release restore, model catalog and message
  handling updates.

## 0.155.1-vl.1 - 2026-09-19 - Upstream rust-v0.155.1

### Codex VL changes

- **Loop ticks blocked by a running turn now wake up when the turn ends.** A loop
  tick that lands while an agent turn is running is recorded as pending and its
  dispatch claim is released, so the pending tick is dispatched as soon as the
  turn completes — also after an interrupt (Escape) and behind queued input,
  where it stays pending until the last queued turn completes. A one-shot tick
  that lands on a busy turn is dropped with an explicit `dropped_busy` status
  instead of being silently disarmed.
- **A single oversized model entry no longer hides the whole model list.** The
  message-size guard now drops only the offending entry and keeps the remaining
  models visible and selectable.

### Upstream

- Upstream `rust-v0.155.0` and `rust-v0.155.1` (message handling and model catalog updates).
- `rustls` 0.23.45 (security advisory RUSTSEC-2026-0285).

## 0.154.0-vl.3 - Upstream rust-v0.154.0

### Codex VL changes

- **embedded app-server reuses the identity channel captured at TUI startup instead of
  re-reading the environment.**
- **embedded app-server client completes the identity handshake (challenge, proof, bind)
  over the shared channel before the first protected request.**

## 0.153.2-vl.2 - Upstream rust-v0.153.2

### Codex VL fixes

- Fleet TUIs now require a verified cell identity before attaching to a shared
  app-server; unverified sessions use an embedded fallback with a visible diagnostic,
  while explicit shared endpoints are rejected.
- Catalog-supplied `persistent_instructions` and Guardian `node_repl_policy` have
  an 8 KiB byte cap at every ingress and consumer: oversized values are rejected,
  never truncated, and Guardian fails closed with a clear diagnostic.
- Release infrastructure keeps V8 guarded, runs SDK checks on hosted runners,
  refreshes zlib snapshot URLs, and preserves the README ASCII policy.
- A dedicated CI gate covers the identity and model-message cap paths.

## 0.153.2-vl.1 - Upstream rust-v0.153.2

### Upstream

- Rebases Codex VL on OpenAI Codex `rust-v0.153.2`, including the GPT-6-Astra
  model catalog and the latest public model-tier updates.
- Hooks activity is visible in the TUI, with Vim undo/redo and app-server
  reconnect improvements for longer-running sessions.
- App-server adds asynchronous user-input requests and richer thread metadata,
  while `[tui].disable_paste_burst` and experimental context management expand configuration control.

### Codex VL fixes

- Loop and Vivling slash commands keep the TUI alive when a user precondition
  fails, including owner or delegation requests with the brain switched off.
- `manage_loops` retains access to its jobs after resume, and loop ticks accept
  fenced or prefixed JSON replies from any provider.
- The expression planner no longer floods the log database, while terminal
  turn reconciliation removes phantom “Working” state and stale queued input.
- Esc interrupts a running task even when a long tool hides the status row, and
  `/loop` usage now lists delegate, strategy, delegation, and owner commands.
- Termux: the npm launcher now fixes its own shebang on install, so `codex-vl` starts without `termux-exec` tricks.

## 0.150.2 - Restore embedded TUI loop routing

### Fixed

- Restored the pre-merge routing for the `manage_loops` dynamic tool in the
  embedded TUI app server: `manage_loops` calls reach the loop controller again
  instead of being rejected with "TUI dynamic tools require an active external
  task". The upstream gate still applies to every other dynamic tool in
  embedded sessions.
- Added two regression tests guarding the embedded TUI routing boundary.

## 0.150.1 - Upstream rust-v0.150.1

Update onto the upstream OpenAI Codex `rust-v0.150.1` stable release, published
on the `latest` channel. The complete Codex VL workflow layer remains present
across goal state, loop jobs, Vivling, the VL interface, remote control,
app-server integration, and the fork-owned package and update channels.

### Fixed

- The `manage_loops` built-in dynamic tools are now injected only for the TUI
  client. Every `thread/start` used to receive them, including app-server
  clients with no loop controller on their side of the connection.
- Update banners render the fork's own channels again. The history cell
  snapshots had pinned the upstream package name and installer, so the redirect
  the updater already performed was never reflected in the copy.
- Two fork test sites imported `ImageDetail` from its pre-0.150 module path,
  and the fork retry harness in the installed-apps suite lost its attempt
  counter to an upstream-shaped merge; both compile and run again.

## 0.147.0 - Upstream rust-v0.147.0

Update onto the upstream OpenAI Codex `rust-v0.147.0` stable release, published
on the `latest` channel. Upstream tagged it a day after `0.147.0-alpha.13`; the
two are siblings off the same parent and differ only in the workspace version.
The full Codex VL workflow layer remains present across goal state, loop jobs,
Vivling, the VL interface, remote control, app-server integration, and the
fork-owned package and update channels.

### Fixed

- An `AGENTS.md` created during a session — which is what `/init` does — is now
  discovered. Discovery cached its result under the environment selection, which
  does not change when a file appears, so the session kept reporting that none
  existed.
- The model catalog parses again. Upstream added its own legacy
  `base_instructions` key whose serializer also flattens `ModelInfo`, so with the
  fork field serialized too the catalog carried the key twice.
- Models whose catalog entry ships no instruction template get the fork's
  fallback instructions again. The merge had replaced that branch with upstream's,
  which returns an empty string; a behavioural test now fails if it is emptied
  again.
- musl packaging keeps working: the Linux workflows extract exactly two V8
  checksums per target from the versioned manifest, and upstream ships that file
  for 150.4.0 with Windows entries only.

### Changed

- The state runtime keeps the fork's VL migration reconciliation around
  upstream's refactored DB open path.
- `manage_loops` still resolves as a dynamic tool call, after upstream's new
  rejection path for requests belonging to abandoned side threads.
- MCP startup keeps its bounded tools-list retry, adapted to upstream's new
  catalog item limit.

### Removed

- The Termux TLS root patch carried here for parity: upstream removed the client
  it wrapped and `reqwest` left the crate's dependencies, so it no longer
  compiled.
- The fork's by-name session lookup test, superseded by upstream's
  `named_session_lookup` and its own tests.

## 0.146.1 - Upstream rust-v0.146.1

Update on the upstream OpenAI Codex `rust-v0.146.1` patch release (backported
safer cyber-model auto-review defaults). The merge touched no fork-owned path.
Published on the `next` channel; `latest` later moved to `0.147.0`. (Amended:
this entry originally described a gated candidate.)

The full Codex VL workflow layer remains present across goal state, loop jobs,
Vivling, the VL interface, remote control, app-server integration, and the
fork-owned package and update channels.

### Fixed

- The Windows installer resolves releases from the fork only. It previously
  preferred upstream's distribution channel with an upstream GitHub fallback,
  so running it installed upstream Codex under the fork's name.
- The message-history batch reader falls back when advisory file locking is
  unsupported, matching every other lock call site. Without it, batch history
  reads failed outright on Android/Termux storage.

## 0.146.0 - Upstream rust-v0.146.0 candidate

Candidate update on the final OpenAI Codex `rust-v0.146.0` tag. The full
Codex VL workflow layer remains present across goal state, loop jobs, Vivling,
the VL interface, remote control, app-server integration, and the fork-owned
package and update channels.

The merge retains the no-upstream-installer contract, MCP startup retry and
provider tool-namespace support, while adapting the state runtime to upstream's
resolved SQLite configuration. Legacy Vivling loop migrations remain reconciled
before upstream state migrations run. Publication remains subject to the
feature-register audit and sanitized artifact verification.

## 0.145.0 - Upstream rust-v0.145.0 stable

Stable release based on the final OpenAI Codex `rust-v0.145.0` tag. The full
Codex VL workflow layer remains available across goals, loop jobs, Vivling,
the VL interface, remote control, app-server integration, fork-owned update
surfaces, and the Linux, macOS, and Android package lanes.

This release also carries forward the explicit MCP environment-name
allowlists introduced in 0.144.8. Linux x64, Linux arm64, and Android arm64
ship native packages; macOS arm64 remains a source-build package with its
fail-closed prerequisite checks.

## 0.144.8 - Explicit MCP environment allowlists

Stable patch on the OpenAI Codex `rust-v0.144.6` base. The `mcp add`
command now accepts repeatable `--env-var NAME` options for local stdio
servers whose identity or routing data already exists in the launching
process environment.

Only variable names are validated and persisted. Values are resolved from
the live process environment when the MCP server starts, remain behind the
existing cleared-environment boundary, and are never copied into
`config.toml`. Duplicate names collapse to their first occurrence.

## 0.144.7 - Darwin npm 12 install diagnostics

Stable patch on the OpenAI Codex `rust-v0.144.6` base. On Apple Silicon,
both launchers now distinguish a missing platform package, an installed
platform package whose native binary is absent, and a native binary that
cannot be executed. Each state reports an actionable, path-aware error.

The macOS recovery guidance now uses the complete npm 12 command with an
explicit install target, a script allowlist limited to `@mmmbuto/codex-vl`,
and foreground lifecycle output. README, postinstall diagnostics, fork
identity pins, and CI fixtures enforce the same fail-closed contract.

This release also carries upstream's refreshed bundled model metadata and
GPT-5.6 prompt/context update from `rust-v0.144.6`.

## 0.144.6 - Verified ripgrep packaging hotfix

Stable fork hotfix on the final OpenAI Codex `rust-v0.144.5` base. Linux x64
and Linux arm64 packages now install the target-specific ripgrep 15.1.0
artifact from the canonical DotSlash manifest instead of copying the host
binary or generating a GNU grep compatibility stub.

Every artifact is verified against its pinned size and SHA-256 digest before
extraction. Missing targets, malformed manifests, download failures, and
integrity mismatches fail the package build closed.

## 0.144.5 - Upstream rust-v0.144.5 next candidate

Candidate release on npm `next`, based on the final OpenAI Codex
`rust-v0.144.5` patch release. Upstream expands dangerous-command detection to
cover additional forced recursive deletion forms before execution.

Loop-job refreshes now reuse the process-owned state database handle instead
of reopening and migrating SQLite from the event consumer path. A passive
refresh failure is logged and leaves the TUI running rather than terminating
the app-server session.

## 0.144.4 - Upstream rust-v0.144.4 next candidate

Candidate release on npm `next`, based on the final OpenAI Codex
`rust-v0.144.4` patch release. Upstream reports no user-facing changes in this
patch; the complete Codex VL feature layer and Android/Termux carry-forward
remain intact.

Fork compatibility hardening allows model catalog entries to omit
`base_instructions`. Explicit configuration overrides remain authoritative,
while missing or blank catalog instructions safely fall back to the embedded
base instructions instead of producing an instructionless session.

## 0.144.3 - Upstream rust-v0.144.3 next candidate

Candidate release on npm `next`, based on OpenAI Codex `rust-v0.144.3`.
The complete upstream delta is combined with the complete Codex VL feature
layer, including goals, loop jobs, Vivling runtime and delegation, VL UI,
remote control, app-server integration, fork identity, and Android/Termux
carry-forward. npm `latest` remains on `0.144.1` and `stable` on `0.143.0`.

Upstream adds the advanced reasoning picker and persisted per-thread reasoning
effort, and rolls Guardian review prompting back to the validated layout.

## 0.140.0 - Upstream rust-v0.140.0 final

Stable release on the npm `latest` tag, based on the OpenAI Codex
`rust-v0.140.0` release line. Upstream-tracking release: no fork-specific
feature changes beyond the standing Codex VL workflow layer and the
Termux/Android carry-forward. Validated on device (Linux, macOS, Termux —
AI-guided surface reports, PASS). The `stable` dist-tag stays on `0.135.0`.

## 0.133.0 - Upstream rust-v0.133.0 final

Stable release on the npm `latest` tag.

Based on the OpenAI Codex `rust-v0.133.0` release line.

### Vivling improvements

- Vivlings now actually speak. The CRT footer phrase and every `/vl`
  reply flow through the same LLM channel the Vivling chooses for chat,
  gated by an atomic daily budget (stage defaults: Baby 50, Juvenile
  100, Adult 200).
- The greeting at session start now comes out in the configured
  language instead of a generic English placeholder.
- CRT phrases and proactive replies no longer cut mid-word.
- `Ctrl+J` opens a bordered, scrollable chat panel that wraps long
  replies cleanly and adapts to narrow terminals (Termux portrait to
  wide desktop).
- New `/vivling crt-brain` controls: `show` exposes mode, budget, calls
  today and remaining head-room; `budget unlimited` lifts the cap for
  unmetered wrappers; `reset-budget` zeroes daily counters without
  waiting for UTC rollover.
- Bond mechanics rate tuning makes companion progression more
  noticeable during real work sessions.

### Platform coverage

- New Linux arm64 prebuilt target: `@mmmbuto/codex-vl-linux-arm64`
  (`aarch64-unknown-linux-musl`) is now built in CI alongside Linux x64
  and Android arm64. The launcher (`bin/codex.js`,
  `bin/codex-exec.js`) auto-resolves the right native package on
  Raspberry Pi (64-bit OS), AWS Graviton, Apple Silicon Linux VMs, and
  other ARM64 Linux hosts.
- The macOS arm64 post-install build (the only target that compiles on
  the user's machine) now runs a preflight that checks for Xcode
  Command Line Tools, the Rust toolchain, `rustup`, and the
  `aarch64-apple-darwin` target before invoking `cargo build`. Each
  missing item is reported with the exact command to install it, so a
  fresh Mac no longer fails partway through compilation with cryptic
  linker or toolchain errors.

### Upstream merge

- Goals are now enabled by default, backed by a dedicated `goals.db`
  store, with `create_goal`, `update_goal`, and `get_goal` exposed as
  model tools.
- `codex remote-control` runs as a foreground command, waits for
  readiness, reports machine status, and keeps explicit daemon-style
  `start` / `stop` commands.
- Permission profiles gained list APIs, inheritance, managed
  `requirements.toml` support, runtime refresh behavior, and stronger
  Windows sandbox integration.
- Plugin discovery is easier to inspect, with marketplace-aware list
  output, installed versions, visible marketplace roots, and remote
  collection support.
- Extensions can observe more lifecycle events, including subagent
  start / stop, tool execution, turn metadata, and async approval /
  turn processing.

Full upstream release notes:
https://github.com/openai/codex/releases/tag/rust-v0.133.0

### Changed

- npm package metadata moved from the pre-release lane to `0.133.0`.
- Workspace and lockfile package versions aligned with the upstream
  `0.133.0` release.
- Public install, source-build, and native artifact staging surfaces
  remain fork-owned for `DioNanos/codex-vl` and `@mmmbuto/codex-vl`.

### Preserved fork features

- All Codex VL workflow commands and fork-owned modules are preserved
  across the upstream stable merge: `/vivling`, `/vl`, `/loop`,
  `/remote-control`, Vivling Memory V2 (V10 schema, bond mechanics,
  brain expression channel, daily LLM budget, language-aware boot,
  Ctrl+J chat panel, CRT footer).
- The fork-safe managed-update channel and the disabled standalone
  auto-updater are kept (the daemon never fetches the upstream
  installer script).
- The fork feedback channel points to `DioNanos/codex-vl/issues` and
  the announcement tip source is `DioNanos/codex-vl/main/announcement_tip.toml`.

Per aspera ad astra.

## 0.132.0 - Upstream rust-v0.132.0 final

Stable release on the npm `latest` tag.

Based on the OpenAI Codex `rust-v0.132.0` release line.

### Changed

- npm package metadata moved from the pre-release lane to `0.132.0`.
- Public install, source-build, and native artifact staging surfaces remain
  fork-owned for `DioNanos/codex-vl` and `@mmmbuto/codex-vl`.

### Preserved fork features

- Existing Codex VL workflow commands and fork package identity are preserved
  across the upstream stable merge.

### Upstream merge

- Python SDK authentication now supports API key login, ChatGPT browser and
  device-code flows, account inspection, and logout APIs.
- Python turn APIs are easier to use for text-only workflows and return richer
  turn results for handle-based runs.
- `codex exec resume` accepts `--output-schema`, so resumed automations can keep
  session context while still enforcing structured JSON output.
- TUI startup probes are batched before the first interactive frame.
- Remote executor registration can use standard Codex auth.
- App-server turns preserve requested image fidelity, including original local
  image detail, across user inputs and image-producing tools.

## 0.131.0 - Upstream rust-v0.131.0 final

Based on the OpenAI Codex `rust-v0.131.0` release line.

### Added

- Public development journal pointer in the `/vivling` README section, linking
  to the Codex VL dev journal at `dev.mmmbuto.com/vivling`.
- Upstream additions inherited from `rust-v0.131.0`, including data-driven
  service-tier controls, blended token usage display, permissions/approval
  mode surface, effective workspace roots, responsive Markdown tables, unified
  `@` mention picker across files, plugins and skills, plugin marketplace CLI
  flows, daemon-managed `codex remote-control` with runtime enable/disable and
  status reads, and the new `codex doctor` diagnostic command.

### Changed

- npm `latest` line moved from `0.130.0` to `0.131.0` with matching platform
  packages for Linux x64, Termux Android arm64, and a macOS arm64 source-build
  package that compiles locally with Cargo during npm postinstall.
- README release-channels section rewritten around `0.131.0 latest`. The npm
  `next` tag is now described as reserved for the next upstream alpha lane
  after a stable release rather than tracking the current pre-release line.

### Preserved fork features

- `/loop`, `/goal`, `/vivling`, `/vl` and the Vivling runtime, lifecycle, and
  CRT layer are preserved across the merge.
- Fork-owned update, doctor and install surfaces stay on `@mmmbuto/codex-vl`
  with the fork repository as the package source. No upstream installer URL
  is reintroduced into fork-owned scripts.

## 0.131.0-alpha.23 - Fork-safe remote-control bootstrap

Pre-release on the npm `next` tag. `latest` stayed on `0.130.0`.

### Changed

- npm-installed and bun-installed Codex VL now keep `autoUpdateEnabled=false`
  for the app-server daemon and short-circuit the managed updater path so the
  current fork binary stays in control of remote-control sessions.
- Standalone, Brew and other install contexts keep their previous managed
  path, so this is a targeted change for npm/bun installs only.

## 0.131.0-alpha.22 - Fork identity hardening (F-bis)

Pre-release on the npm `next` tag. `latest` stayed on `0.130.0`.

### Changed

- Doctor, updater, npm registry hints and release links all point to
  `@mmmbuto/codex-vl` and the fork repository, with regression tests pinned
  against silent upstream reintroduction.
- `install_native_deps` derives the owner/repository from the workflow URL
  passed by fork pipelines instead of a hardcoded upstream value, while the
  historical default URL is preserved as a documented placeholder.

## 0.131.0-alpha.20 - Upstream sync rust-v0.131.0-alpha.20

First Codex VL alpha aligned with the upstream `rust-v0.131.0` alpha line.

### Changed

- Merge target is the explicit upstream tag `rust-v0.131.0-alpha.20`, not the
  upstream branch head, to keep the conflict surface bounded.
- TUI session resume is adopted from upstream and the previous inline helpers
  are gated to test builds where appropriate.
- Release profile uses thin LTO for slightly smaller binaries.

### Internal

- Merge-safety refactors landed before the upstream sync:
  - chatwidget `slash_dispatch` boundary extraction so most VL slash logic
    lives outside the upstream-heavy dispatch surface.
  - `app/loop_controller` split from a single large module into a small set
    of focused submodules behind a stable internal facade.
  - `bottom_pane` VL boundary extraction so the upstream-heavy view module
    no longer carries VL-specific logic blocks.
    These changes are not directly user-visible. They exist to keep upstream
    merges practical without changing public behavior.

## 0.130.0 - Upstream rust-v0.130.0

Based on the OpenAI Codex `rust-v0.130.0` release line.

### Added

- npm `latest` Linux x64 and Termux Android arm64 prebuilt packages plus a
  macOS arm64 source-build package that compiles locally with Cargo during
  npm postinstall.

### Changed

- `/goal` lifecycle completion is now clear-on-complete to avoid stale
  completion state across sessions.
- MCP startup snapshot behavior and stdio retry hardening kept aligned with
  the upstream `0.130.0` runtime.
- SQLite state contention hardening retained for multi-session local use.

### Preserved fork features

- Vivling runtime, identity, persistence, lifecycle and brain profile routing.
- `/loop` session-scoped recurring jobs.
- `/goal` workflow alongside upstream `/goal` semantics.

## 0.128.3 - Local Linux rebuild

- Rebuilds and reinstalls the local Linux package from the aligned repository base.
- Keeps the 0.128.2 packaging corrections while refreshing the installed CLI payload.

## 0.128.2 - Corrected npm packaging

- Publishes Linux x64 and Termux Android arm64 npm packages with native prebuilts.
- Keeps macOS npm installs on local Cargo builds instead of shipping unsigned macOS binaries.
- Supersedes the deprecated `0.128.1` candidate packages.

## 0.128.1 - macOS npm packaging cleanup

- Changed the macOS npm package to build native binaries locally with Cargo.
- Removed unsigned macOS binary payloads from the candidate packaging flow.

## 0.128.0-vl.0 - Upstream Sync

Based on the OpenAI Codex `rust-v0.128.0` release line.

### Changed

- Preserves the upstream `0.128.0` feature set as the base, including `/goal`
  workflows and related app-server/TUI APIs.
- Keeps Codex VL additions as additive layers: Vivling, `/loop`, fork packaging,
  and platform build paths.

## 0.126.0-vl.0 - Upstream Sync and Vivling CRT Foundation

Based on the OpenAI Codex `0.126.0` release line.

### Added

- First modular Vivling CRT renderer foundation for the bottom terminal strip.
- Baby lifecycle CRT scripts for idle, play, eat, sleep, and work states.
- Focused 15+ZED Vivling roster foundation with Common, Rare, Legendary, and Mythic tiers.
- Vivling brain model guide for profile-based model resolution.

### Changed

- Vivling CRT output now prioritizes compact visual state and short speech over dense metrics.
- Lifecycle activity no longer floods the expanded Vivling chat log.
- Public README/docs were reduced to a smaller release-facing surface.
- Internal concept art, roadmap notes, and release lane notes moved under `.docs/`.

### Removed

- Old generated 90-species Vivipendium and EPUB prototype docs from the public docs tree.

## 0.124.0 - First Public Release

Based on OpenAI Codex `0.124.0`.

### Added

- Side-by-side `codex-vl` CLI packaging under `@mmmbuto/codex-vl`.
- `/loop` session-scoped loop supervision for recurring checks and long-running work.
- `/vivling` persistent companion system with local state, levels, species, cards, and work memory.
- `/vl <message>` direct Vivling chat shortcut.
- Adult Vivling brain dispatch through normal Codex profiles and model providers.
- Vivling loop-awareness and loop-owner experiments.
- Initial public README positioning for Codex VL.
- Initial README hero asset under `docs/assets/`.

### Changed

- `/vl` now routes to the Vivling brain when the active Vivling is adult, brain-enabled, and has a brain profile.
- `/vl` keeps a local fallback reply path when the brain is not ready.
- `/vivling` remains the controlled command surface rather than becoming free-form chat.

### Experimental

- Vivling learning from work summaries and loop events.
- Vivling brain profiles backed by custom model catalog entries.
- Linux and Termux/Android packaging flow.
- GitHub public release pipeline.

### Known Gaps

- Public release workflow still needs hardening.
- npm platform packaging needs cleanup before broad publish.
- Merge-safety refactor is still pending for slash commands, app events, migrations, and TUI integration hooks.
- Vivling genetics, bonding, spawn inheritance, and richer roster UX are still future work.

## Upstream Codex

For upstream OpenAI Codex changes, see the official OpenAI Codex release notes.
