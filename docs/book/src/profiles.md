# Profiles

Start with [tools for your use case](personas.md) if you are choosing by goal.
Those recommendations are not additional profile names.

- `kg` — quipu + camayoc
- `retrieval` — + bobbin
- `code-intel` — retrieval + Yupana; isolated `analyze`/`callers` proof
- `crew` — a **choice**: shantytown, creel, both, or **standalone** (no crew
  layer — the tools serve a single agent or a human directly). A tmux-resident
  crew on a host, parallel agent bursts in the browser, the pair, or neither.

Both harnesses are first-class: **Claude Code and codex** can each drive the
install, and when a crew is chosen the wizard asks which harness each role runs
on, emitting the right per-harness configuration. The `crew` profile also
installs Chaski for reactions and notifications, seeds (`sd`) for work tracking,
and shuttle for signed workflows.
- `everything` — code-intel + Desire Path + Chaski + seeds + shuttle; isolated
  failure-ingest/read proof, a seeds marker round trip, and a shuttle run round
  trip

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

## Install and reconnect to a crew

For `crew` and `everything`, press Enter at the crew question in
`tambo init --guided`. With an intent file, the equivalent scripted setup is

```sh
tambo plan --profile crew
tambo install
```

Install tmux first. The crew runtime requires a Shantytown release with
Seeds, read-only attach and hook registration support. **Compatibility
warning** — the old 0.4.0 pin lacks the hook interface. Full installation
requires the updated reviewed pin. A successful socket check alone does
not establish compatibility.

The plan records the absolute store and named tmux socket. Tambo follows
the active Shantytown root, a local `.shanty` found walking up from the
working directory, or the existing root pointer. On a fresh host it uses
`~/.shanty` and socket `shanty`. The pointer lives at
`~/.config/shantytown/root` (under `$XDG_CONFIG_HOME` when set).
Use the same user, configuration directory and tmux socket directory in
the next shell. A different active deployment takes precedence over the
pointer. Resolve conflicts before installing.

Tambo stages a local Seeds project with prefix `crew`, takes the graph
from `sd init` and checks the project with `sd info`. It writes the socket,
backend, store, graph and both clients' prefixes together in
`shantytown.toml`. On a fresh deployment it also prepares a Codex worker
settings file for hook registration. Installation starts no agents.
Existing custom sockets are preserved. For an explicit selection supply
both `--shanty-root` and `--tmux-socket` to `tambo plan`.
`--crew both` adds Creel. Use `--crew creel` or `--crew standalone` to
leave Shantytown setup out.

After a crew member has started, open a new shell outside the project.
Substitute a real member name and work item ID.

```sh
st work item show "$item"
st attach --no-start -r "$member"
```

### Recovery

* For missing tools or rejected configuration, correct the reported
  problem and rerun `tambo apply` followed by `tambo verify`. Reapplying
  reuses the selected project. `tambo update` can restore a missing pointer.
* If file tasks exist, back them up and migrate and verify them before
  switching trackers. Tambo never imports or deletes them automatically.
* For a graph mismatch or an existing unselected project, inspect
  `sd info --json` in the original project. Restore the verified graph,
  prefix and store together. Never guess a graph from a prefix.
* If attach cannot find the expected pane, check
  `tmux -L shanty list-sessions` using the recorded socket. Do not kill
  or restart the server. The socket-only repair command
  `tambo crew-socket --shanty-root "$store" --tmux-socket "$socket"`
  leaves the board and saved plan unchanged.

To test with real Shantytown, Seeds and tmux on PATH, run
`cargo test --test cli crew_live_clean_shell -- --ignored`.
The test uses a temporary home, a private tmux socket directory, a synthetic
card and a local board. Other stack programs use test fixtures.
