# Profiles

Start with [tools for your use case](personas.md) if you are choosing by goal.
Those recommendations are not additional profile names.

- `kg` — quipu + camayoc
- `retrieval` — + bobbin
- `code-intel` — retrieval + Yupana; isolated `analyze`/`callers` proof
- `crew` — a **choice**: shantytown, creel, both, or **standalone** (no crew
  layer — the tools serve a single agent or a human directly). A tmux-resident
  crew on a host, parallel agent bursts in the browser, the pair, or neither.
- `everything` — code-intel + Desire Path + Chaski + seeds + shuttle; isolated
  failure-ingest/read proof, a seeds marker round trip, and a shuttle run round
  trip

The `crew` profile also includes Chaski, seeds and shuttle. Choose the agent
program separately. [Compare harnesses and verify their integrations](harnesses.md)
before assigning a role in Shantytown.

When a plan selects both seeds and Desire Path, `apply` also sets the Desire
Path command alias `bd -> sd`, so an agent that types `bd` from habit reaches
seeds. `verify` checks that the alias is there. If the host already has a `bd`
alias that points somewhere else, Tambo leaves it alone: `dp alias` would
silently replace it, so Tambo reads the existing aliases first. `apply` and
`verify` then report the existing target as a deliberate local choice, not a
failure. If `dp` is not on PATH, `apply` prints a note instead of failing.

Any profile can extend its corpus with repeatable `--share` selections because
all profiles include Quipu. Shares require an explicit `--quipu-db`, are staged
through Quipu's canonical import command during `apply`, and are never promoted
to ROOT automatically. The share choice is part of the reviewable plan rather
than a hidden installer input.

The crew choice is emitted today:

```console
tambo plan --profile crew --crew shantytown
tambo plan --profile crew --crew creel
tambo plan --profile crew --crew both
tambo plan --profile crew --crew standalone
```

`both` is not fan-out. Its plan names Shantytown as `durable_owner`, Creel as
`burst_owner`, and `explicit-handoff` as the only routing mode. This keeps one
owner per task until the cross-harness handoff contract lands.

The reviewed plan can export policy summaries for review. These summaries do not
register MCP servers or override the rig crew and its Quipu tooling manifest:

```console
tambo project-settings --policy-only
```

In `both` mode this writes `shantytown.settings.json` and
`creel.settings.json`. Their `shared` object is byte-equivalent. Their security
surfaces are intentionally not: Shantytown owns hooks and host-workspace access;
Creel owns browser-BYO credentials (write-only to agents) and operator-granted
browser permissions. Neither adapter is allowed to emit the other's fields.

The engine applies and verifies Quipu + Camayoc for `kg`, adding Bobbin for
`retrieval`, Yupana for `code-intel`, and Desire Path for `everything`. A crew
plan then applies only the selected runtime: the released
Shantytown wheel, the static Creel browser bundle, both in their declared owner
roles, or neither for standalone. Both distributions are checksum-pinned.

Shantytown verification reads back `st 0.4.0`. Creel's browser security and
admission facts cannot honestly be inferred by the host-side installer, so its
adapter consumes the versioned [crew capability contracts](crew-contracts.md).
It refuses when either contract is absent, when a required doctor result is not
`pass`, or when the governor does not return a measured `admit`.

Camayoc currently distributes its bootstrap ontology, shapes, queries, and gate
proof as a repository bundle; Tambo pins and checksums that bundle until the
designed `core.pendant` artifact is published.

## Quipu install flavor

Every profile installs Quipu, and the plan's `quipu_flavor` field decides how.
The default, `release`, installs the reviewed release feature set, which
deliberately excludes the `lancedb` cargo feature — so
`vector.backend = "lancedb"` refuses at startup on a default box. The
`lancedb` flavor builds the **same reviewed revision** with
`--features full,lancedb`; only the feature list changes, so choosing the
flavor can never pull in an unreviewed Quipu:

```console
tambo plan --profile retrieval --quipu-flavor lancedb
```

The flavor is proven, never assumed. `quipu --version` cannot say which
features were compiled in, so verification asks the running Quipu server's
`GET /version` per-feature compile map and goes red when the plan asked for
`lancedb` and the map lacks it — or when the server reports no map at all,
because an unprovable claim is a refusal, not a pass. An installer exit code
is never accepted as the proof. Because the flavor is invisible to plain
version read-back, `check-updates` cannot see flavor drift; `verify` is the
command that catches it, and its failure names the exact reinstall command
that converges.

## Embedding model artifacts

Quipu deliberately bundles no model weights (its onnx feature ships the
runtime only), so a box that should embed needs the artifacts provisioned —
and that belongs in the reviewed plan, not in an ad-hoc download script. The
plan's `[embedding_model]` section names a destination directory and a list of
artifacts, each pinned by URL **and** sha256:

```toml
[embedding_model]
destination = "/var/lib/quipu/embedding-model"

[[embedding_model.artifacts]]
name = "model.onnx"
url = "https://models.example/reviewed/model.onnx"
sha256 = "…64 lowercase hex characters…"

[[embedding_model.artifacts]]
name = "tokenizer.json"
url = "https://models.example/reviewed/tokenizer.json"
sha256 = "…"
```

`tambo plan --embedding-model <spec.toml>` copies a spec of that shape into
the plan. During `apply`, each artifact is downloaded beside its destination
and hashed **before** it may take the artifact's name; a checksum mismatch
deletes the download and fails the named `embedding-model` step with a
nonzero exit. An artifact already on disk with the pinned digest is a
recorded no-op, so re-running converges without re-downloading weights.
Provisioned artifacts land in `.caboodle/state.json` under `models`, exactly
like every other step.

**What verify proves today, stated plainly:** verification re-hashes every
artifact on disk against the plan's pinned digest and goes red on drift or
absence. It does **not** yet prove an embed-and-search round-trip — the
installed Quipu exposes no reviewed embeddings contract for Tambo to
drive, and wiring a proof that cannot fail would be exactly the banner the
three-proofs rule forbids. When that contract lands, the round-trip
(auto-embedded episode against an isolated store, absent-control first,
search finds it) is the check that belongs here.

## Reconnect to a Shantytown crew

A software-only install checks the reviewed `st` version and leaves tmux alone.
Use that option for the default server (bare tmux) or to keep an existing
configuration unmanaged. Tambo never chooses a socket from the current pane.
For a named server, give `tambo init --guided` the absolute store directory
and the exact name passed to `tmux -L`. For a scripted install with an intent
file, use the same pair in the plan.

```sh
store="$HOME/project/.shanty"
tambo plan --profile crew --crew shantytown --shanty-root "$store" --tmux-socket example-pool
tambo install
```

### Set up the socket and Seeds together

The plan records `root` and `socket` under `[crew.shantytown]`. This also works
with `--crew both`. With that pair, `tambo apply` and `tambo install` configure
both `[tmux] socket` and the Seeds board in `shantytown.toml`, even if the
socket already matches or you pass `--skip-install`. The store's parent must
exist. Tambo can create the store and the configuration file.

- **Existing board.** Tambo reads `[env]` in the store's configuration.
  Supply `SEEDS_GRAPH`, a prefix (`SHANTY_SD_PREFIX` or `SEEDS_PREFIX`) and
  one location. Use an absolute path to a nonempty database
  (`SHANTY_SD_STORE` or `SEEDS_QUIPU_STORE`) or a credential-free Quipu base
  URL (`SHANTY_SD_QUIPU` or `SEEDS_QUIPU_URL`). Each pair must agree if both
  keys exist. Tambo fills in missing aliases and `SHANTY_BACKEND = "seeds"`,
  preserving the selection and unrelated settings.
- **Fresh store with no selection.** Tambo runs `sd` in a temporary directory
  inside the store. It initializes an empty project with prefix `crew`, uses
  the graph returned by `sd init`, and checks the empty database after export
  and import with `sd info`. It moves the project to `$store/.seeds` and
  saves the selection pointing to `$store/.seeds/seeds.db`. A repeat run
  reuses that board.

If staging fails, Tambo discards the temporary project before writing the
configuration. The store directory may remain. Fix the reported `sd` error
and retry the same plan. If saving the configuration fails after the move,
Tambo attempts to move the project back. Inspect both the file and the
project before retrying if rollback or later verification fails.

For a partial selection, conflicting aliases, two locations or another
backend, back up the store and reconcile `[env]` with the intended board.
An existing tracker or `.seeds` or `.quipu` directory without a selection
requires explicit board selection. Existing tasks in `items/` require
migration. Stop and preserve the data instead of deleting it to force setup.

Tambo checks the configuration with the reviewed Shantytown 0.4.0 in an
empty test registry.
The upstream 0.4.0 tag supports this socket and attach workflow but lacks
the separate `st ops hooks` interface. A full stack install that needs hook
registration or verification will report that failure even after the socket
is configured. The recovery command below needs no hook registration.
Other versions may differ. If Tambo refuses an installed version, leave it
in place and consult its help before changing anything.

### Repair an existing install

Use `tambo crew-socket` for socket-only repair. It requires an existing
store and can create `shantytown.toml` or add a missing `[tmux] socket`.
It leaves a matching socket alone and neither initializes nor verifies
a Seeds board. For both workflows, use an absolute path with no
symbolic links in any component.

Find the original store and socket from the crew's launch settings. For
example, if the crew was launched with `tmux -L shanty`, first confirm the
expected session names on that server. Use the same user and tmux socket
directory in both shells.

```sh
store="$HOME/project/.shanty"
tmux -L shanty list-sessions
tambo crew-socket --shanty-root "$store" --tmux-socket shanty
```

Stop if the sessions are missing. Check the store, server name and
`TMUX_TMPDIR` before retrying. Do not restart the crew or kill a server.
A conflicting or explicitly empty socket in `[tmux]` or
`settings/tmux-socket` needs manual review. Back up the configuration and
resolve the discrepancy before retrying. The recovery command leaves agents
and sessions running and does not update saved plans.

### When socket setup refuses to write

Pause other writers to the store, including editor autosaves. Confirm
`$store` is the intended directory. Inspect the file named in the error
(use `"$store/settings/tmux-socket"` for the legacy setting).

```sh
ls -li "$store/shantytown.toml"
```

#### `unsafe owner, permissions or hard links`

Check the owner, mode and link count (the number after the mode).
A count above one means names share one file. Editing through
any name changes the file for everyone. Identify
the other names and who uses them before proceeding. Keep them intact
and save an independent backup in a private directory. Have the store
owner put the reviewed settings at the expected path as a separate
regular file with one link. Check that the user running Tambo owns it,
that no special mode bits are set and that neither group nor others can
write to it. These checks apply even with one link. Never relax permissions
to get past the check.

#### `Shantytown configuration changed during setup`

Tambo stopped before replacing the file. The store may have moved, or another
writer may have created or edited `shantytown.toml` or changed its
permissions. Save the current file and your proposed edits under separate
private names. Tambo does not keep its temporary draft. Compare both
copies locally, check their modes and reconcile the intended socket with
the other writer's changes. Keep unrelated settings and any tighter
permissions.

#### Retry after review

Once the store is stable and the settings agree, retry the same
`tambo crew-socket` command above for socket-only repair, or rerun the
original setup for the full install. Verify from a fresh shell below.

### Verify from a fresh shell

Open a shell outside tmux without board or socket overrides. Set the store
again and compare `[env]` and `[tmux]` in `$store/shantytown.toml` with the
intended board and server. For a local project initialized by Tambo, run

```sh
store="$HOME/project/.shanty"
(cd "$store" && sd info --json)
```

Check `graph`, `config.issue_prefix` and `database_path` against the saved
selection. For an external board, local project discovery can point elsewhere.
If `st --root "$store" work item show --help` is supported, read a known
item with `st --root "$store" work item show "$id"` after setting `id` to
its ID. Confirm its title. An empty board or an unavailable command leaves
that read unproven. The socket check alone cannot confirm board access.

For the socket, use the saved name (here `shanty`) and replace `demo` with
the registered agent name. Shantytown 0.4.0 supports this check.

```sh
store="$HOME/project/.shanty"
tmux -L shanty list-sessions
st --root "$store" attach --no-start demo
```

A visible server only proves that sessions exist. The agent's card must
also name a live pane. Plain attach can start a missing agent. On other
versions check `st attach --help` for `--no-start` before attempting this.
To reproduce the check without a live server, run
`sh scripts/test-crew-socket.sh /absolute/path/to/tambo /absolute/path/to/st`
with the reviewed virtual environment's st executable.
