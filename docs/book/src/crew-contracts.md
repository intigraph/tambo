# Crew capability contracts

Tambo installs the selected crew runtime, but it does not take ownership of
the runtime's security or admission policy.

## Shantytown verification

When the plan selects Shantytown, `tambo verify` checks that `st --version`
reports the reviewed version. Read the Shantytown output to see how far
verification went. All of these outcomes can pass.

- **`verified software only; session readiness unverified`** means the plan
  supplied no Shantytown setup. Tambo checked the executable and skipped
  both socket configuration and session discovery.
- **`verified socket` followed by `session readiness unverified`** means
  the store's `shantytown.toml` names the planned `[tmux]` socket and passed
  the Seeds and `st` configuration checks. If the message says `tmux listed no
  sessions`, the listing succeeded with no output. If it suggests checking
  `tmux -L`, the probe failed and the session list is unknown.
- **`verified socket` followed by `tmux sessions visible`** means the same
  configuration checks passed and `tmux -L` listed at least one session.
  Tambo does not match session names to agents or check the intended pane.

To confirm a pane from a fresh shell, substitute your existing private store
root, its configured socket name and a registered agent for the examples
below. Check that `st attach --help` lists `--no-start` before proceeding.
Plain `attach` can launch a missing agent.

```sh
store="$HOME/project/.shanty"
tmux -L shanty list-sessions
st --root "$store" attach --no-start demo
```

The first command lists sessions on `shanty`. The second reads the socket
from the store and refuses to start a missing agent. Confirm that the pane
you reach belongs to `demo`.

## Creel verification

Creel's decisive facts exist
inside the browser; verification therefore consumes two browser-produced JSON
documents:

```console
tambo verify \
  --creel-doctor creel-doctor.json \
  --creel-admission creel-admission.json
```

Both schemas are version 1 and reject unknown fields. A new producer field
cannot silently become evidence an older Tambo claims to understand.

### Doctor

```json
{
  "schema_version": 1,
  "overall": "pass",
  "checks": [{
    "id": "secure-context",
    "status": "pass",
    "severity": "required",
    "evidence": "browser reported a secure context",
    "remediation": "serve Creel over HTTPS",
    "redacted": true
  }]
}
```

Check IDs must be non-empty and unique. Status is `pass`, `fail`, or
`unknown`; severity is `required` or `advisory`. Every check carries non-empty
redacted evidence and remediation. Every required check and the aggregate must
be `pass`.

The Creel doctor workstream owns which checks it emits, including secure
context, persistence, popup/bridge permissions, provider credential presence,
Quipu WASM, state-repository health, service-worker freshness, and leases.
Tambo validates the contract; it does not reproduce those probes.

### Admission

```json
{
  "schema_version": 1,
  "verdict": "admit",
  "provider_window": {"status":"pass", "evidence":"below ceiling"},
  "device_tab_cap": {"status":"pass", "evidence":"one slot available"},
  "signal_freshness": {"status":"pass", "evidence":"observed now"},
  "reason": "launch is within the redacted policy limits",
  "redacted": true
}
```

The verdict is `admit`, `refuse`, or `unknown`. Tambo proceeds only when all
three signals are measured passes and the verdict is `admit`. It never prints
credentials, accepts an unredacted reason, rounds unknown to zero, or converts
a policy refusal into an installer warning.

Until Creel publishes both producer interfaces, its bundle can be applied but
cannot be marked verified. That refusal is the intended boundary, not a
Tambo installation failure to bypass.
