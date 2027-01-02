# Reference

The quickstart covers `init`, `plan`, `doctor`, and `install`. The rest of the
command surface, for reviewed updates, shared graphs, observability, and install
records:

```bash
# Build Tambo from source instead of the release installer.
cargo install --git https://github.com/intigraph/tambo --locked

# Report what would block an install here. Changes nothing; exits nonzero on a blocker.
tambo doctor

# Answer the use-shaped interview. It asks who the themed crew members are and
# which questions the finished graph must answer, then only writes a plan.
tambo init --guided

# Or supply the same intended-use contract non-interactively.
tambo plan --profile retrieval --intent caboodle-intent.toml

# Optionally add canonical Quipu share directories to the reviewed corpus.
# The target database is explicit; apply stages imports but never promotes them.
tambo plan --profile retrieval --share ./team-share --quipu-db ./knowledge.db

# Converge the reviewed plan, then prove each tool with a round trip.
tambo apply
tambo verify
tambo verify-questions

# Or run both phases together after review.
tambo install

# Ask whether the running stack matches this Tambo build's reviewed pins.
# The command exits nonzero when anything is missing, unreadable, or drifted.
tambo check-updates

# Converge only drifted tools, read every version back, and functionally verify
# each changed tool before recording it as current.
tambo update

# A full tool + crew plan is explicit and reviewable.
tambo plan --profile everything --crew both
```

`apply` installs a missing released tool and reads its version back; Bobbin comes
from its checksummed release bundle (including its runtime), not a source build.
A successful installer exit alone is not accepted. `verify` proves a marker is
absent first, writes/indexes it, and then requires the reader path to return it.
Every check uses a temporary isolated store; camayoc's starts and stops its own
scratch quipu server (see
[installed files](installing.md#installed-files)). Progress is written atomically to
`.caboodle/state.json`, so rerunning converges and preserves a still-current
verified result.

`check-updates` compares the running identities with the release versions and
source revisions pinned in the selected plan's Tambo build. It does not use
an unreviewed “latest” endpoint. `update` is the mutation half: it installs only
drifted selections through their existing checksummed/source-pinned adapters,
requires version read-back to match the reviewed identity, runs the adapter's
functional proof, and only then records an `updated` transition. A second run is
current and performs no installation. This keeps release selection in review
while making deployed-versus-released drift executable rather than anecdotal.

If the interview loses input or its caller stops, rerun `tambo init --guided`:
accepted answers resume from `.caboodle/interview.toml`. The session disappears
only after the complete plan has been written successfully.

The interview works backward from expected use. Each crew member has a free-form
theme, domain, and role rather than a closed role enum. Each anticipated ontology
question records its expected answer shape, the seed facts needed to exercise it,
an executable `SELECT`/`ASK` query, and a result marker. `tambo
verify-questions` runs those reader-path checks after installation. Empty,
duplicate, credential-bearing, or non-executable entries are refused before a
plan is written.

Installable profiles today are `kg` (Quipu + Camayoc), `retrieval` (plus
Bobbin), `code-intel` (plus Yupana), `everything` (plus Desire Path and,
when selected with `--crew`, Shantytown/Creel), and `crew` (Shantytown, Creel,
both, or standalone). Tambo installs
checksum-pinned Shantytown and Creel distributions. Creel verification remains
browser-owned: it requires explicit machine-readable doctor and admission
documents and refuses missing, unknown, unredacted, or non-admit evidence. See
the [crew capability contracts](crew-contracts.md).

Until Camayoc publishes `core.pendant`, Tambo installs its
checksum-pinned bootstrap distribution: ontology, shapes, queries, and the
same fail-closed gate proof. Verification then proves a separate first ingest
with an absent control, reader-path retrieval, and an idempotent replay.
Use `--skip-install` when package installation belongs to another system; the
version and functional checks still run.

Yupana installs from its checksum-pinned v0.19.4 release and proves `callers` on
an isolated fixture repository. Tambo builds Desire Path from the revision its `v0.10.0` tag names (`0681233`), stamps
that identity into `dp version`, and proves an isolated ingest/list round trip. Neither
verification can write into the user's normal Yupana state or Desire Path DB.

`tambo render-observability` converts the reviewed selection plus explicit
generic targets into Prometheus scrape config, starter alerts, a dashboard, and
versioned contracts. `validate-observability` fails closed on missing targets or
uncovered metrics; rendering is review-only and never claims a live scrape.

Applied/verified transitions and legacy beads (`br`) JSONL exports queue as
redacted, content-addressed Quipu episodes. `flush-episodes` requires an HTTPS
endpoint plus an environment-only token, proves a query marker first, and keeps
the identical bytes pending on ambiguous delivery.

Profiles can also consume one or more directories produced by `quipu share`.
Tambo passes each directory unchanged to `quipu import`, records the returned
share ID, staging graph, eligibility, and blockers in `.caboodle/state.json`,
and leaves ROOT promotion to the explicit `quipu import promote` review step.
Non-conforming or off-vocabulary shares remain quarantined and visible rather
than being reshaped into a Tambo-specific bundle.

## Command and option index

Run `tambo <command> --help` for that command’s complete option syntax.
The table covers the current source tree; published binaries may lag new commands.

| Command | Purpose and options |
|---|---|
| `doctor` | Read-only preflight; `--plan`. |
| `init` | Interview; `--guided`, `--output`, `--session`. |
| `plan` | Write selection; `--profile`, `--crew`, `--intent`, `--output`, `--share`, `--quipu-db`, `--quipu-flavor`, `--embedding-model`, `--quipu-mcp-url`, `--quipu-mcp-token-file`. |
| `apply` | Install; `--plan`, `--state`, `--skip-install`. |
| `verify` | Functional proof; `--plan`, `--state`, `--creel-doctor`, `--creel-admission`. |
| `install` | Apply then verify, then add the query-first hooks; all apply and verify options, `--no-agent-hooks`. |
| `hooks` | Query-first hooks for Claude Code and Codex: `install` (`--plan`), `verify` (exit 1 unless every harness is ok), `uninstall`. See [query-first hooks](agents.md#query-first-hooks). |
| `request-quipu-credential` | Create a Quipu bearer on this host and print only its registration entry; `--principal`, `--credential-id`. See [Quipu credentials](configuration.md#quipu-credentials-advanced-remote-mode). |
| `provision-quipu-token` | Prove a token against the server, then install it; `--from`, `--server`, `--replace`. |
| `check-updates` | Compare reviewed pins; `--plan`. |
| `update` | Converge reviewed pins; `--plan`, `--state`, `--creel-doctor`, `--creel-admission`. |
| `update-release` | Unix release update; `--tool`, `--check`, `--plan`, `--state`. Quipu tracks a reviewed paired archive pin; Camayoc/Shantytown refuse without checksummed publications. |
| `update-self` | Unix self-update; `--check`, `--state`. |
| `bump-member` | Maintainers: re-pin a `members/*.toml` to its published release; manifest argument, `--tag`, `--probe-wrapper`. |
| `bump-builtin` | Maintainers: re-pin a built-in tool (`quipu`, `bobbin`, `yupana`, `desire-path`, `camayoc`) in `builtins/pins.toml` to its published release, re-deriving recorded digests and the tag commit; tool argument, `--pins`, `--tag`, `--probe-wrapper`.
| `project-settings` | Rig registration; `--root`, `--agent`, `--registry`; or `--policy-only` with `--plan`, `--output`. |
| `verify-questions` | Execute intent questions; `--plan`, `--db`. |
| `render-observability` | Generate reviewable artifacts; `--plan`, `--targets`, `--output`. |
| `validate-observability` | Check artifact contracts; `--output`. |
| `queue-br` | Queue lifecycle records; input JSONL argument, `--queue`. |
| `flush-episodes` | Deliver queued records; `--queue`, `--endpoint`. |
| `packs trust` | Pendant autoload trust: `own <host/owner>`, `allow <repo> <sha256>`, `allow-endpoint <repo> <url>`, `list`, `check <remote> <sha256>`, `check-endpoint <remote> <url>` (exit 3 when refused); `--file`. |

## Files and configuration

The [configuration reference](configuration.md) documents plan, state, intent,
environment variables and observability targets.

## Words you will see

| word | meaning |
|---|---|
| plan | `caboodle-plan.toml`, the reviewed list of what will be installed. Nothing installs without one. |
| state | `.caboodle/state.json`, what is installed and when it last passed its check. |
| negative control | The half of a check that proves the thing is absent first, so a pass could have been a fail. |
| episode | A batch of facts written to quipu in one go. |
| knot | One write to quipu over HTTP (`/knot`). |
| ontology, shapes | The vocabulary quipu accepts and the rules (SHACL) that reject bad facts. |
| share, pendant | A portable export of a quipu graph that another store can import. "Share" names the protocol; a pendant is the artifact that travels. |
| crew | Several named coding agents that work together, run by shantytown (terminal) or creel (browser). |
| work item, `sd` | An item in [Seeds](https://github.com/scbrown/seeds), the work tracker stored in Quipu. |
| bead, `br` | An issue in the older [beads](https://github.com/Dicklesworthstone/beads_rust) tracker; import its JSONL exports with `tambo queue-br`. <!-- legacy-tracker --> |
| MCP | Model Context Protocol, how an agent calls a tool's server. |

### Quipu paired release updates

`tambo update-release --tool quipu --plan caboodle-plan.toml` selects the
exact version and per-target SHA256 in `release-pins/quipu.toml`, rather than
implicitly trusting the latest release or its downloaded checksum. The
publication must provide the expected archive and checksum exactly once; both
the archive bytes and published sum must agree with the reviewed digest.

The plan must select a local `release`-flavor Quipu. Both `quipu` and
`quipu-server` must be regular files selected by PATH in `CARGO_HOME/bin`
(default `$HOME/.cargo/bin`), with matching versions. External servers, LanceDB
source builds, shadowed paths, symlinks, downgrades, mixed versions and equal
versions with different bytes are refused. The install does not restart any
service or load data into a running store.

Both executables are backed up before either is replaced. The existing release
lock and pending journal protect the pair; failed installed verification or an
interrupted swap restores both prior binaries and the exact prior state. A
corrupt backup retains the journal and refuses recovery before changing either
file. Backup file renames and every ancestor directory entry are synced before
the pair journal becomes durable; its removal is synced before success. A failed
clear barrier reports uncertain completion and attempts to retain the exact
pending record for later recovery. Failed retention remains an error, never a
claim that completion or restoration is proved. Existing single-binary journals and Seeds rollback remain supported.
This does not extend `rollback-seeds` to other tools.

Verification performs the existing negative/positive client and vocabulary
round trips in temporary stores and checks the server version/help contract.
It does **not** prove a running server, service restart, database migration or
host delivery. `--check` inspects publication metadata without downloading or
replacing executables and explicitly reports that checksum/functional proof
has not run. Source pin updates still require review; no automatic pin writer
or host schedule is introduced by this command.

Camayoc has no published release, and Shantytown's wheel release lacks a
checksum asset. Their explicit refusals preserve these missing trust anchors;
source bundles and wheels are not guessed into standalone binaries.
