# Choose and verify an agent harness

The **Quipu stack** is the collection of tools around Quipu. The database
works independently of the agent program (the harness). Keep the same store
when switching clients. Check how the new client loads tools, handles events
and records sessions.

For local code search, start with [retrieval](profiles.md) and any client
that can run a stdio MCP server. For Tambo's automatic query reminders or a
Shantytown role that must wait for incoming work before stopping, choose
**Claude Code or Codex CLI**. Keep **Antigravity CLI and OpenCode** in worker
roles where a blocking Stop is unnecessary.

## Support matrix

These are separate choices. Tambo installs stack components. Shantytown
(`st`) selects a program for a managed session and provisions its own settings.
Check the installed build against the [adapter guide](https://github.com/intigraph/shantytown/blob/main/docs/harnesses.md)
and [qualification checklist and OpenCode gaps in Shantytown #1860](https://github.com/intigraph/shantytown/pull/1860).
A proposed change or passing fixture alone cannot establish deployment support.

| Harness | Tambo query-first hooks | Shantytown hooks and tools | Managed jobs | Remote control for standing sessions |
| --- | --- | --- | --- | --- |
| Claude Code (`claude`) | Yes, user settings JSON | Role JSON plus workspace settings, native edit hooks, blocking Stop, pre-compaction checkpoint | Task and review workflows subject to job policy | Named session, on by default |
| Codex CLI (`codex`) | Yes, after hook trust | Selected `CODEX_HOME/config.toml`, patch handling, blocking Stop, pre-cycle gate | Task and review workflows subject to job policy | Opt-in, requires managed payload and connected daemon |
| Antigravity CLI (`agy`) | No | Experimental workspace hooks and MCP, limited idle continuation | Worker tasks refuse `--read-only`. Headless advisory review has separate admission and restricted reads | Opt-in interactive flag on builds with #1844 |
| OpenCode (`opencode`) | No | `OPENCODE_CONFIG` and JavaScript bridge for prompt, tool and idle events | Worker tasks default to no MCP. Verify delivery and reporting before relying on a new mode | Keep local. Older adapters ignore the switch, gated builds refuse opt-in |

## Install one client and the tools

Choose one installer for your platform. These examples change your machine.
Review downloaded scripts before running them. For managed hosts use the
operator's approved versions.

| Client installation guide | Example for macOS or Linux |
| --- | --- |
| [Claude Code](https://code.claude.com/docs/en/quickstart) | `brew install --cask claude-code` (macOS) |
| [Codex CLI](https://github.com/openai/codex#quickstart) | `npm install -g @openai/codex` |
| [Antigravity CLI](https://antigravity.google/docs/getting-started/?app=antigravity&tab=cli) | `curl -fsSL https://antigravity.google/cli/install.sh -o install-agy.sh`, then review and run `bash install-agy.sh` |
| [OpenCode 1.x](https://opencode.ai/v1/docs/) | `npm install -g opencode-ai@1.18.35` for the version checked below. Recheck the adapter before changing major versions. |

[Install Tambo](getting-started.md), then run **one** of these in an empty
directory you intend to keep. Both install and check Quipu, Camayoc and
Bobbin. The first also modifies Claude and Codex user settings, even if you
intend to use just one client.

```sh
tambo quickstart
# Or, for manual setup or an externally managed client
tambo quickstart --no-agent-hooks
```

Expect exit zero and a `verified` line for each component. Keep the plan and
state directory. For Yupana choose `code-intel`, for Desire Path choose
`everything`, and for managed agents review the [crew choices](profiles.md)
with the operator. A component check says nothing about a running agent.

## Check without starting a session

Run the relevant lines only. These version and help checks need no prompt,
job, pairing, listener or trace submission.

```sh
claude --version
codex --version
agy --version
opencode --version
tambo --version
tambo hooks --help
bobbin serve --help
yupana serve --help
dp ingest --help
st --version
st agent harness --help
st agent remote list --help
```

Compare versions with your deployment. Examples checked here were Claude
Code 2.1.358, Codex 0.177.3, agy 1.6.4 and OpenCode 1.18.35. Expect hook
install/verify/uninstall commands, server usage for both code tools,
a source selector for ingestion and four harness names in current
`st agent harness` help. If a command is missing, check its path with
`command -v` and compare the installed release with the linked source.
Help establishes syntax only.

### Verify the selected configuration

- **Standalone.** Run `tambo hooks verify` from the plan directory. Expect
  separate Claude and Codex findings. Missing hooks are expected after
  opting out on a clean host. If Codex reports untrusted hooks, review
  them in Codex before expecting session and prompt reminders. See
  [hook setup and removal](agents.md#query-first-hooks).
- **Managed.** On an authorized installation, `st agent harness NAME`
  with the card name and no target reports the selection. Check the card,
  role default and fleet default in that order. A required role policy can
  still refuse launch. Compare the actual job profile with the standing
  card. A job can use a different home and a narrower set of tools.
- **Missing events.** Compare [worker hook contracts](https://github.com/intigraph/shantytown/blob/main/docs/hook-parity.md)
  with receipts from the intended session. For agy check workspace
  `.agents/hooks.json`, `.agents/mcp_config.json` and a current process-bound
  SessionStart receipt. Launch settings alone load no hooks. For OpenCode
  check the selected bridge ran in the intended workspace after resume.
  An idle callback cannot establish that Stop blocked delivery.

### Check code tools separately from hooks

For standalone MCP (Model Context Protocol), follow the [registration
examples](agents.md#standalone-agent). Give the client absolute executable
paths for `bobbin serve /absolute/repository` and `yupana serve`. Tambo
provides no MCP server. For managed jobs check the approved manifest before
assuming a server is available. Leave a denied or excluded tool disabled.

On an approved indexed fixture, choose a distinctive phrase and an existing
symbol. Run these from the repository root, replacing the example values.

```sh
bobbin search "distinctive phrase"
yupana refs KnownSymbol
```

Compare the [Bobbin](https://github.com/intigraph/bobbin/blob/main/README.md)
search hit with the client's result. Expect the same source path. Check a
known symbol through [Yupana MCP](https://github.com/intigraph/yupana/blob/main/docs/book/src/reference/mcp-tools.md)
against the definition path from `yupana refs`. A tool listing alone proves neither
read. For `ENOENT` check executable paths, for empty results check the index
and workspace. Automatic Bobbin prompt injection needs its own hook.
[Yupana policy coverage](https://github.com/intigraph/yupana/blob/main/docs/book/src/reference/stop-check.md)
also depends on the host's shell and edit hooks. Check native edits and
Codex patches separately before relying on enforcement.

### Check tracing and retained sessions

[Desire Path](https://github.com/intigraph/desire-path/blob/main/README.md) has Claude
Code and Codex source plugins. Verify the matching event hookup separately.
For [agy completion receipts](https://github.com/intigraph/desire-path/blob/main/docs/tasks/agy-ingest.md)
the provider is opt-in. If `dp ingest --help` lacks `--agy-receipt`, leave
confirmed delivery unverified. OpenCode bridge events alone do not establish
a supported ingest path. In existing private fixture evidence, match one
success and one failure by session and call ID to their stored outcomes.
Local counts, missing IDs or duplicate receipts leave delivery uncertain.

A transcript, resume token or verified single-session export supports
history and recovery. An agy export still needs a trusted producer.
None of these demonstrates automatic recall or proves that native memory
is disabled. Check provider settings and shared services separately from
project instructions and [Tambo's managed memory setup](agent-memory.md).
Keep transcripts and raw traces private.

### Check remote access separately

Only consider remote control for authorized standing sessions. Keep
ephemeral tasks and reviews local. The deployment's `SHANTY_REMOTE_CONTROL`
setting affects future launches across harnesses. Changing it cannot revoke
an existing connection. Check [remote control prerequisites and device
verification](https://github.com/intigraph/shantytown/blob/main/docs/remote-control-harnesses.md)
before opting in. A configured flag, a connected relay and access to the
intended session on a device are three separate observations. Codex pairing
does not apply to agy. OpenCode's server commands and remote MCP entries
do not establish access to a running terminal. If evidence is ambiguous,
leave access unverified and keep the session local.

## Bobbin acceptance checklist

Use this checklist for every new harness and every adapter upgrade. See
[Using it with agents](agents.md) for setup and feedback examples. Run live
checks only in an authorized test environment with non-sensitive data.

- [ ] **Prove delivery.** Ask the native model to return only the injection
  ID from its context. Include a distinctive indexed symbol in the prompt,
  but no ID. Disable tool calls. Have the real prompt hook generate a fresh,
  unique ID hidden from the user prompt. Match the hook's ID exactly to the
  native response for that turn. A hook receipt alone cannot prove delivery.
- [ ] **Check both formats.** Repeat with plain text and the harness's JSON
  context envelope. Verify the model receives the snippets and ID once in
  each case. Record unsupported formats explicitly.
- [ ] **Rule out replay.** With new injection disabled, inspect the next
  prompt in the same session and a prompt in a separate concurrent session.
  Expect zero copies of the previous injection in either hook output or
  newly added context. Check conversation history separately.
- [ ] **Bound failures.** Use synthetic fixtures for empty output, malformed
  JSON, a failing hook and a stalled hook. Record the timeout and elapsed
  time. The turn must continue within the bound without stale context or
  a false success. Reject missing, mismatched and replayed IDs in the test.
- [ ] **Check Stop.** For one completed turn, verify the Bobbin feedback
  reminder and Quipu capture each run exactly once alongside one another.
  Simulate duplicate Stop events and check the counts stay at one. A
  reminder must never submit a rating on its own.
- [ ] **Verify feedback.** Call `feedback_submit` only with write permission
  for an observed, unrated injection from this session. Choose `useful`,
  `noise` or `harmful`. In `reason`, describe the effect and suggest a
  concrete ranking change, such as ranking a definition above release
  notes. Skip and record why if the tool is unavailable or eligibility is
  uncertain. Use a synthetic tool to verify zero writes for unauthorized,
  unseen or already rated IDs and no duplicate rating on retry.
- [ ] **Record evidence.** Label each result **live**, **simulated** or
  **skipped**. Record harness, adapter and Bobbin versions, output format,
  redacted prompt and response, matching ID aliases and event counts.
  Keep secrets out of prompts, feedback and evidence. Leave live support
  unverified wherever only simulations or skipped checks are available.
