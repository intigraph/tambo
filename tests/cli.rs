// Compatibility: retained library imports, persisted paths, environment keys and
// explicit old-command/version probes remain readable during the product rename.
#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use assert_cmd::Command;
use predicates::prelude::*;

/// `text` with each `@NAME@` placeholder replaced by the reviewed pin in
/// builtins/pins.toml (aegis-mecge2.10), so a `bump-builtin` PR leaves the
/// suite green.
fn p(text: &str) -> String {
    let pins: toml::Table =
        toml::from_str(include_str!("../builtins/pins.toml")).expect("builtins/pins.toml");
    let get = |tool: &str, key: &str| pins[tool][key].as_str().unwrap().to_owned();
    let dp_rev = get("desire-path", "revision");
    let text = text
        .replace("@CAMAYOC_REV@", &get("camayoc", "revision"))
        .replace("@CAMAYOC@", &get("camayoc", "version"))
        .replace("@DP_TAG@", &format!("v{}", get("desire-path", "version")))
        .replace("@DP_REV7@", &dp_rev[..7])
        .replace("@DP@", &get("desire-path", "version"))
        .replace("@QUIPU@", &get("quipu", "version"))
        .replace("@BOBBIN@", &get("bobbin", "version"))
        .replace("@YUPANA@", &get("yupana", "version"));
    // `@BOBBIN_NEXT@`: the next patch release after the bobbin pin.
    let next = {
        let mut parts: Vec<u64> = get("bobbin", "version")
            .split('.')
            .map(|n| n.parse().unwrap())
            .collect();
        parts[2] += 1;
        format!("{}.{}.{}", parts[0], parts[1], parts[2])
    };
    let text = text.replace("@BOBBIN_NEXT@", &next);
    // `@BOBBIN+N@`: N minor versions above the bobbin pin, for tests that need
    // a release ahead of whatever is pinned.
    let bobbin = get("bobbin", "version");
    let mut parts = bobbin.split('.').map(|n| n.parse::<u64>().unwrap());
    let (major, minor) = (parts.next().unwrap(), parts.next().unwrap());
    (1..=9).fold(text, |text, n| {
        text.replace(
            &format!("@BOBBIN+{n}@"),
            &format!("{major}.{}.0", minor + n),
        )
    })
}

fn fake_tool(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    let body = p(body);
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions).unwrap();
}

fn path_with(bin: &Path) -> String {
    let existing = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&existing)))
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn command(root: &Path, bin: &Path) -> Command {
    command_named(root, bin, "caboodle")
}

fn command_named(root: &Path, bin: &Path, name: &str) -> Command {
    let plan_path = root.join("caboodle-plan.toml");
    if let Ok(mut plan) = caboodle::model::Plan::read(&plan_path) {
        if plan.tools.contains(&caboodle::model::ToolName::Yupana) && plan.yupana_guard.is_none() {
            let guard: caboodle::yupana_guard::GuardPlan = toml::from_str(
                r#"
mode = "enforce"
endpoint = "http://quipu.test"
[scopes.developer]
allow_paths = ["src/**"]
[[cases]]
rule = "fixture-rule"
text = "blocked"
expect = "match"
[[cases]]
rule = "fixture-rule"
text = "clean"
expect = "no-match"
"#,
            )
            .unwrap();
            let config_path = root.join(".config/bobbin/config.toml");
            fs::create_dir_all(config_path.parent().unwrap()).unwrap();
            let mut config: toml::Value = fs::read_to_string(&config_path)
                .ok()
                .and_then(|s| toml::from_str(&s).ok())
                .unwrap_or(toml::Value::Table(Default::default()));
            let mut yupana: toml::Value = toml::from_str("[policy]\nmode = 'enforce'\n[quipu]\nendpoint = 'http://quipu.test'\nenabled = true\n").unwrap();
            yupana["policy"].as_table_mut().unwrap().insert(
                "scopes".into(),
                toml::Value::try_from(&guard.scopes).unwrap(),
            );
            config
                .as_table_mut()
                .unwrap()
                .insert("yupana".into(), yupana);
            fs::write(config_path, toml::to_string(&config).unwrap()).unwrap();
            let credentials = root.join(".config/quipu");
            fs::create_dir_all(&credentials).unwrap();
            fs::set_permissions(&credentials, fs::Permissions::from_mode(0o700)).unwrap();
            let token = credentials.join("token");
            if !token.exists() {
                fs::write(&token, "good-token").unwrap();
            }
            fs::set_permissions(token, fs::Permissions::from_mode(0o400)).unwrap();
            plan.yupana_guard = Some(guard);
            plan.write(&plan_path).unwrap();
        }
    }
    let intent = root.join("caboodle-intent.toml");
    if !intent.exists() {
        fs::write(
            &intent,
            r#"intended_use = "build a service graph"

[[crew_members]]
name = "Ada"
theme = "navigator"
domain = "services"
role = "answers dependencies"

[[anticipated_questions]]
question = "what depends on the service?"
answer_shape = "entity list"
seed_intent = "service A depends on service B"
sparql = "SELECT ?s WHERE { ?s ?p ?o }"
expected = "fixture-result"
"#,
        )
        .unwrap();
    }
    let mut command = Command::cargo_bin(name).unwrap();
    command
        .current_dir(root)
        .env("HOME", root)
        // The query-first hooks resolve their files from these; never a real one.
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("SHANTY_AGENT")
        .env_remove("SHANTY_ROOT")
        .env_remove("QUIPU_AUTH_TOKEN")
        .env_remove("QUIPU_AUTH_TOKEN_FILE")
        .env("PATH", path_with(bin))
        .env("CARGO_HOME", root.join("cargo-home"))
        .env("CABOODLE_CAMAYOC_ROOT", root.join("camayoc"))
        .env("CABOODLE_CREEL_ROOT", root.join("creel"))
        .env("QUIPU_SERVER", "http://quipu.test")
        .env("FAKE_QUIPU_IMPORT_LOG", root.join("quipu-import.log"))
        .env("FAKE_MODEL_FETCH_LOG", root.join("model-fetch.log"))
        .env("FAKE_CAMAYOC_STATE", root.join("camayoc-ingested"))
        // The committed copy of the reviewed Quechua release (aegis-1i5h1j.3):
        // its digest is still checked against the pin, so no network is needed.
        .env(
            "CABOODLE_QUECHUA_FILE",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/vocabulary/quechua-ns-v0.1.0.ttl"),
        );
    command
}

fn install_fakes(root: &Path, bin: &Path) {
    let credential_dir = root.join(".config/quipu");
    fs::create_dir_all(&credential_dir).unwrap();
    fs::set_permissions(&credential_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let token = credential_dir.join("token");
    if token.exists() {
        fs::remove_file(&token).unwrap();
    }
    fs::write(&token, "good-token\n").unwrap();
    fs::set_permissions(
        credential_dir.join("token"),
        fs::Permissions::from_mode(0o400),
    )
    .unwrap();
    // The fixture stack member (fixture-members feature, aegis-1i5h1j) joins the
    // everything profile. Put its REAL program from the committed release on
    // PATH, so profile tests run its real hermetic verify.
    #[cfg(feature = "fixture-members")]
    install_fixture_member(bin);
    fake_tool(
        bin,
        "quipu",
        r#"
if [ "${1:-}" = "--version" ]; then echo 'quipu @QUIPU@'; exit 0; fi
if [ "${1:-}" = model ] || [ "${1:-}" = doctor ]; then
  [ "$3" = --db ] && [ ! -e "$4" ] && [ "$4" != ".caboodle/quipu.db" ] || exit 9
  echo "$1 $2" >> "$HOME/search.log"
  if [ "$1 $2" = "model install" ]; then
    [ -f "$HOME/model-cache" ] || echo fetched >> "$HOME/model-cache"
    exit 0
  fi
  [ "$2" = search ] || exit 8
  if [ -n "${FAKE_RUNTIME_ERROR:-}" ]; then
    echo "$FAKE_RUNTIME_ERROR" >&2
    exit 101
  fi
  config="$HOME/.config/bobbin/config.toml"
  if [ -f .bobbin/config.toml ]; then config=.bobbin/config.toml; fi
  if [ ! -f "$HOME/model-cache" ]; then
    grep -q 'model_path = "custom.onnx"' "$config" || exit 7
    grep -q 'tokenizer_path = "custom.json"' "$config" || exit 7
  fi
  printf '{"semantic_provider_ready":%s,"keyword_ready":%s,"configured_mode":"auto"}\n' "${FAKE_PROVIDER:-true}" "${FAKE_KEYWORD:-true}"
  exit 0
fi
if [ "${1:-}" = "import" ]; then
  printf '%s\n' "$*" >> "$FAKE_QUIPU_IMPORT_LOG"
  if [ "${FAKE_QUIPU_IMPORT_MODE:-}" = quarantined ]; then
    echo '{"outcome":"quarantined","share_id":"sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","staging_graph":"urn:quipu:import:quarantine:bbbb","promotion":{"eligible":false,"blockers":["off_vocabulary"]}}'
  else
    echo '{"outcome":"staged","share_id":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","staging_graph":"urn:quipu:import:staging:aaaa","promotion":{"eligible":true,"blockers":[]}}'
  fi
  exit 0
fi
if [ "${1:-}" = "episode" ]; then
  case " $* " in
    *" --base-ns https://example.org/tambo/verification/ "*) ;;
    *) exit 8 ;;
  esac
  db=''
  while [ "$#" -gt 0 ]; do
    if [ "$1" = "--db" ]; then shift; db=$1; fi
    shift || true
  done
  touch "$db"
  exit 0
fi
if [ "${1:-}" = "knot" ]; then
  file=$2; db=''
  while [ "$#" -gt 0 ]; do
    if [ "$1" = "--db" ]; then shift; db=$1; fi
    shift || true
  done
  cp "$file" "$db.knot"
  exit 0
fi
if [ "${1:-}" = "read" ]; then
  query=$2; db=''
  while [ "$#" -gt 0 ]; do
    if [ "$1" = "--db" ]; then shift; db=$1; fi
    shift || true
  done
  case "$query" in
    ASK*)
      # Answer from what `knot` stored: the version literal, or a declared term.
      if [ ! -f "$db.knot" ]; then echo false; exit 0; fi
      case "$query" in
        *versionInfo*)
          v=$(printf '%s' "$query" | sed -n 's/.*versionInfo> "\([^"]*\)".*/\1/p')
          if grep -q "owl:versionInfo \"$v\"" "$db.knot"; then echo true; else echo false; fi ;;
        *)
          term=$(printf '%s' "$query" | sed -n 's/.*quechua\/ns#\([A-Za-z0-9_]*\)>.*/\1/p')
          if grep -q "ns#$term>" "$db.knot"; then echo true; else echo false; fi ;;
      esac
      exit 0 ;;
  esac
  [ ! -f "$db" ] || echo 'tambo-verify-roundtrip'
  exit 0
fi
exit 2
"#,
    );
    // Valid installed Quipu fixtures carry both supported command names.
    if fs::symlink_metadata(bin.join("qp")).is_ok() {
        assert_eq!(fs::read_link(bin.join("qp")).unwrap(), Path::new("quipu"));
    } else {
        std::os::unix::fs::symlink("quipu", bin.join("qp")).unwrap();
    }
    fake_tool(
        bin,
        "quipu-server",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu-server @QUIPU@'; exit 0; fi\nexit 2",
    );
    fake_tool(
        bin,
        "bobbin",
        r#"
if [ "${1:-}" = "--version" ]; then echo 'bobbin @BOBBIN@'; exit 0; fi
if [ "${1:-}" = "init" ]; then mkdir -p .bobbin; exit 0; fi
if [ "${1:-}" = "index" ]; then
  if [ -f fixture.rs ]; then cp fixture.rs .bobbin/indexed; else : > .bobbin/indexed; fi
  exit 0
fi
if [ "${1:-}" = "grep" ]; then
  if grep -q tambo_verify_marker_ .bobbin/indexed 2>/dev/null; then echo '{"count":1,"results":[{"file_path":"fixture.rs"}]}';
  else echo '{"count":0,"results":[]}'; fi
  exit 0
fi
exit 2
"#,
    );
    fake_tool(
        bin,
        "st",
        // `ops hooks register <file>` answers like st: `<name>: installed`, the
        // name read from the bundle it was given (aegis-u1ybxo), and logs it.
        // `ops hooks check --json` reports every registered bundle configured.
        "if [ \"${1:-}\" = --version ]; then echo 'st 0.4.0 (test)'; exit 0; fi\n\
         if [ \"${1:-} ${2:-} ${3:-}\" = 'ops hooks register' ]; then\n\
           n=$(sed -n 's/.*\"name\": *\"\\([^\"]*\\)\".*/\\1/p' \"$4\" | head -n 1)\n\
           v=$(sed -n 's/.*\"version\": *\"\\([^\"]*\\)\".*/\\1/p' \"$4\" | head -n 1)\n\
           echo \"$n\" >> \"$(dirname \"$0\")/st-registered.log\"\n\
           echo \"$n $v\" >> \"$(dirname \"$0\")/st-versions.log\"\n\
           echo \"$n: installed\"; exit 0\n\
         fi\n\
         if [ \"${1:-} ${2:-} ${3:-}\" = 'ops hooks check' ]; then\n\
           printf '{\"schema\":\"st.hook-check/1\",\"registry_errors\":[],\"items\":['\n\
           sep=''\n\
           if [ -f \"$(dirname \"$0\")/st-versions.log\" ]; then\n\
             while read -r n v; do\n\
               printf '%s{\"bundle\":\"%s\",\"version\":\"%s\",\"configured\":\"ok\",\"live\":\"ok\"}' \"$sep\" \"$n\" \"$v\"; sep=','\n\
             done < \"$(dirname \"$0\")/st-versions.log\"\n\
           fi\n\
           printf ']}\\n'; exit 0\n\
         fi\nexit 2",
    );
    // Its registry starts holding every shipped bundle, as on a host that was
    // applied: verify asserts the bundles, and tests about other steps must
    // not trip on them. A test about registration clears this first.
    let mut seeded = String::new();
    // Use the runtime's bundle inventory: provenance sidecars in the same
    // directory are not hook bundles and must not enter the fake registry.
    for (_, raw) in caboodle::hook_bundles::BUNDLES {
        let bundle: serde_json::Value = serde_json::from_str(raw).unwrap();
        seeded.push_str(&format!(
            "{} {}\n",
            bundle["name"].as_str().unwrap(),
            bundle["version"].as_str().unwrap()
        ));
    }
    fs::write(bin.join("st-versions.log"), seeded).unwrap();
    fake_tool(
        bin,
        "yupana",
        r#"
if [ "${1:-}" = "--version" ]; then echo 'yupana @YUPANA@'; exit 0; fi
if [ "${1:-}" = "--json" ]; then
  case "$4" in
    status) echo '{"policy_mode_provenance":{"effective":"enforce","source":"user config"},"policy":{"scope_configured":true},"quipu":{"auth":{"state":"configured_acceptance_unproven"}},"rule_set":{"state":"loaded","projected":1,"digest":"fixture"}}';;
    refresh-projection) echo '{"outcome":"refreshed"}';;
    rule-test) echo '{"summary":{"pass":2,"fail":0,"unknown":0}}';;
    *) exit 2;;
  esac
  exit 0
fi
case "$*" in
  'hooks install') exit 0;;
  *'hooks status') printf 'claude: 6/6 yupana hook(s) in settings.json\ncodex: 2/2 yupana hook(s) in config.toml\n'; exit 0;;
esac
if [ "${1:-}" = "analyze" ]; then exit 0; fi
if [ "${1:-}" = "callers" ]; then
  if [ -f fixture.rs ]; then echo 'fixture.rs:2 tambo_yupana_caller';
  else echo 'no definition found'; fi
  exit 0
fi
exit 2
"#,
    );
    fake_tool(
        bin,
        "dp",
        r#"
if [ "${1:-}" = "version" ]; then echo 'dp @DP_TAG@ (@DP_REV7@)'; exit 0; fi
db=''
while [ "$#" -gt 0 ]; do
  if [ "$1" = "--db" ]; then shift; db=$1; fi
  if [ "$1" = "ingest" ]; then cat >/dev/null; touch "$db.recorded"; exit 0; fi
  if [ "$1" = "list" ]; then
    if [ -f "$db.recorded" ]; then echo '[{"tool_name":"tambo_desire_path_marker"}]'; else echo '[]'; fi
    exit 0
  fi
  # One bd command rule in $HOME/bd.alias. Like the real dp (aegis-fbaso4,
  # measured), `alias --cmd bd --replace X` OVERWRITES whatever was there.
  if [ "$1" = "aliases" ]; then
    if [ -s "$HOME/bd.alias" ]; then
      printf '[{"from":"bd","to":"%s","command":"bd","match_kind":"command"}]\n' "$(cat "$HOME/bd.alias")"
    else echo null; fi
    exit 0
  fi
  if [ "$1" = "alias" ]; then
    while [ "$#" -gt 0 ]; do
      if [ "$1" = "--replace" ]; then printf '%s' "$2" > "$HOME/bd.alias"; fi
      shift
    done
    exit 0
  fi
  shift
done
exit 2
"#,
    );
    // seeds (members/seeds.toml): the crew and everything profiles select it,
    // so every plan for them installs and verifies `sd`. Identity comes from
    // --help and the version from --version, exactly as the manifest reads them;
    // list/create keep the verify marker in a file in the hermetic root. The
    // version is the PINNED one, read from the embedded manifest: a hardcoded
    // version would turn every bump-member PR red (Tambo#50).
    let seeds = caboodle::members::get("seeds").expect("seeds is an embedded member");
    fake_tool(
        bin,
        "sd",
        &format!(
            r#"
case "${{1:-}}" in
  --help) echo 'seeds is the beads-compatible tracker for the quipu stack (test)'; exit 0 ;;
  init) mkdir .seeds; echo project > .seeds/project-id; touch .seeds/config.toml
    echo '{{"prefix":"crew","graph":"urn:test:crew"}}'; exit 0 ;;
  export) mkdir empty; exit 0 ;;
  import) echo store > .seeds/seeds.db; exit 0 ;;
  info) printf '{{"database_path":"%s/.seeds/seeds.db","graph":"urn:test:crew","config":{{"issue_prefix":"crew"}},"issue_count":0}}' "$PWD"; exit 0 ;;
  --version) echo 'sd {version} (seeds)'; exit 0 ;;
  create) printf '%s\n' "$2" >> .sd-fake-seeds; echo "created $2"; exit 0 ;;
  list) cat .sd-fake-seeds 2>/dev/null || echo 'no matching seeds'; exit 0 ;;
esac
exit 2
"#,
            version = seeds.version
        ),
    );
    // Profile fixtures include every Chaski launcher. This fake only supports
    // isolated plan tests; the ignored live test installs and proves real bytes.
    let chaski = caboodle::members::get("chaski").expect("Chaski is embedded");
    fake_tool(
        bin,
        "chaski",
        &format!(
            r#"
case "${{1:-}}" in
  --help) echo 'a post-commit and time-driven reactor'; exit 0 ;;
  --version) echo 'chaski {version}'; exit 0 ;;
  demo)
    case "${{2:-}}" in
      run) printf '{{"fired": true, "focus": "%s", "resolved": true, "transitions": 2, "unknown_preserved": true, "version": 1}}\n' "$4" >> .chaski-fake-runs; exit 0 ;;
      status) cat .chaski-fake-runs 2>/dev/null || true; exit 0 ;;
    esac ;;
esac
exit 2
"#,
            version = chaski.version
        ),
    );
    fake_tool(
        bin,
        "chaski-event",
        "[ \"${1:-}\" = --help ] && echo 'existing outbox'",
    );
    fake_tool(
        bin,
        "chaski-once",
        "[ \"${1:-}\" = --help ] && echo 'One bounded scheduled emitter tick'",
    );
    // shuttle (members/shuttle.toml), same rules: identity from --help, the
    // PINNED version from `version`. A run only reaches "claimed" in status
    // after `advance`, so the fake keeps the manifest's read-back meaningful.
    let shuttle = caboodle::members::get("shuttle").expect("shuttle is an embedded member");
    fake_tool(
        bin,
        "shuttle",
        &format!(
            r#"
case "${{1:-}}" in
  --help) echo 'The `shuttle` CLI (test)'; exit 0 ;;
  version) echo 'shuttle {version}'; exit 0 ;;
  define) cat >/dev/null; exit 0 ;;
  start) echo "$5" >> .shuttle-fake-started; exit 0 ;;
  advance) grep -qx "$6" .shuttle-fake-started && printf '%s\tcaboodle-verify\tclaimed\topen\n' "$6" >> .shuttle-fake-runs; exit 0 ;;
  status) cat .shuttle-fake-runs 2>/dev/null || true; exit 0 ;;
esac
exit 2
"#,
            version = shuttle.version
        ),
    );
    fake_tool(
        bin,
        "curl",
        r#"
args=$*
case "$args" in
  *"models.test"*)
    out=''
    while [ "$#" -gt 0 ]; do
      if [ "$1" = "--output" ]; then shift; out=$1; fi
      shift || true
    done
    printf '%s' "${FAKE_MODEL_BODY:-caboodle-model-fixture}" > "$out"
    printf '%s\n' fetched >> "$FAKE_MODEL_FETCH_LOG"
    ;;
  *"/shapes"*)
    config=''; previous=''
    for arg do
      if [ "$previous" = --config ]; then config=$arg; fi
      previous=$arg
    done
    if [ "${FAKE_SHAPES_STATUS:-}" != '' ]; then printf '%s' "$FAKE_SHAPES_STATUS"
    elif [ -n "$config" ] && grep -q 'Bearer good-token"' "$config"; then printf '200'
    else printf '401'; fi
    ;;
  *"/version"*)
    if [ "${FAKE_QUIPU_LANCEDB:-}" = present ]; then echo '{"version":"0.3.27","features":{"lancedb":true,"onnx":true}}'
    elif [ "${FAKE_QUIPU_LANCEDB:-}" = absent ]; then echo '{"version":"0.3.27","features":{"lancedb":false,"onnx":true}}'
    else echo '{"version":"0.3.27"}'; fi
    ;;
  *"/query"*)
    case "$args" in
      *tambo-camayoc-control-must-stay-absent*)
        if [ "${FAKE_CAMAYOC_MODE:-}" = control-present ]; then echo '{"count":1,"rows":[{"s":"bad-control"}]}'
        else echo '{"count":0,"rows":[]}'; fi
        ;;
      *)
        if [ "${FAKE_CAMAYOC_MODE:-}" = not-retrievable ]; then echo '{"count":0,"rows":[]}'
        elif [ -f "$FAKE_CAMAYOC_STATE.duplicate" ]; then echo '{"count":2,"rows":[{"s":"marker"},{"s":"marker"}]}'
        elif [ -f "$FAKE_CAMAYOC_STATE" ]; then echo '{"count":1,"rows":[{"s":"marker"}]}'
        else echo '{"count":0,"rows":[]}'; fi
        ;;
    esac
    ;;
  *"/knot"*)
    if [ "${FAKE_CAMAYOC_MODE:-}" = duplicate-replay ] && [ -f "$FAKE_CAMAYOC_STATE" ]; then touch "$FAKE_CAMAYOC_STATE.duplicate"; echo '{"count":4,"tx_id":2}'
    elif [ "${FAKE_CAMAYOC_MODE:-}" = duplicate-replay ]; then touch "$FAKE_CAMAYOC_STATE"; echo '{"count":4,"tx_id":1}'
    elif [ -f "$FAKE_CAMAYOC_STATE" ]; then echo '{"count":0,"tx_id":0}'
    else touch "$FAKE_CAMAYOC_STATE"; echo '{"count":4,"tx_id":1}'; fi
    ;;
  *) exit 2 ;;
esac
"#,
    );
    fake_tool(bin, "camayoc", "echo 'camayoc @CAMAYOC@'");
    let camayoc = root.join("camayoc");
    fs::create_dir_all(camayoc.join("scripts")).unwrap();
    fs::create_dir_all(camayoc.join("ontology")).unwrap();
    fs::write(camayoc.join("REVISION"), p("@CAMAYOC_REV@\n").as_str()).unwrap();
    // Behaves like the real bootstrap when nothing answers: starts a server process
    // under $CLAUDE_PROJECT_DIR/.quipu and records its pid, plus the server it was
    // pointed at so tests can prove verification never used QUIPU_SERVER.
    fs::write(
        camayoc.join("scripts/bootstrap.sh"),
        "#!/bin/sh\nprintf '%s\\n' \"$QUIPU_SERVER\" >> \"$FAKE_CAMAYOC_STATE.bootstrap.log\"\nmkdir -p \"$CLAUDE_PROJECT_DIR/.quipu\"\nmkdir -p \"$HOME/.config/quipu\"\nprintf '%s\\n' synthetic-scratch-token > \"$HOME/.config/quipu/token\"\nsleep 300 >/dev/null 2>&1 &\necho $! > \"$CLAUDE_PROJECT_DIR/.quipu/server.pid\"\necho $! >> \"$FAKE_CAMAYOC_STATE.server-pids.log\"\nexit 0\n",
    )
    .unwrap();
    fs::write(
        camayoc.join("ontology/core.ttl"),
        "@prefix aegis: <https://example.test/ontology/> .\n",
    )
    .unwrap();
    let creel = root.join("creel");
    fs::create_dir_all(creel.join("app/wasm/pkg")).unwrap();
    fs::write(
        creel.join("REVISION"),
        "0003aee9b1eec512e59d13b64a6c5a4d3b8b55d6\n",
    )
    .unwrap();
    fs::write(creel.join("app/index.html"), "<!doctype html>").unwrap();
    fs::write(creel.join("app/sw.js"), "// service worker").unwrap();
    fs::write(
        creel.join("app/wasm/pkg/creel_quipu_provider_bg.wasm"),
        b"wasm",
    )
    .unwrap();
}

#[test]
fn guided_interview_writes_the_same_reviewed_plan_as_plan_command() {
    let guided_root = tempfile::tempdir().unwrap();
    command(guided_root.path(), guided_root.path())
        .args(["init", "--guided"])
        .write_stdin("crew\nboth\n\nbuild a service graph\n1\nAda\nnavigator\nservices\nanswers dependencies\n1\nwhat depends on the service?\nentity list\nservice A depends on service B\nSELECT ?s WHERE { ?s ?p ?o }\nfixture-result\n")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "profile [kg/retrieval/code-intel/crew/everything]",
        ))
        .stdout(predicate::str::contains(
            "crew [shantytown/creel/both/standalone]",
        ));

    let direct_root = tempfile::tempdir().unwrap();
    command(direct_root.path(), direct_root.path())
        .args(["plan", "--profile", "crew", "--crew", "both"])
        .assert()
        .success();

    assert_eq!(
        fs::read(guided_root.path().join("caboodle-plan.toml")).unwrap(),
        fs::read(direct_root.path().join("caboodle-plan.toml")).unwrap()
    );
    assert!(!guided_root.path().join(".caboodle/interview.toml").exists());
}

#[test]
fn guided_interview_offers_a_self_test_question_that_verifies_on_a_fresh_box() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    // Enter at the question-count prompt: a newcomer has no ontology to write SPARQL for.
    command(root.path(), &bin)
        .args(["init", "--guided"])
        .write_stdin(
            "kg\nbuild a service graph\n1\nAda\nnavigator\nservices\nanswers dependencies\n\n",
        )
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "using the built-in self-test question",
        ));
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("tambo-verify-roundtrip"), "{plan}");

    // It must pass without any store of the user's, even when pointed at one
    // that does not exist: the self-test seeds and reads its own scratch store.
    command(root.path(), &bin)
        .args(["verify-questions", "--db"])
        .arg(root.path().join("no-such-user-store.db"))
        .assert()
        .success()
        .stdout(predicate::str::contains("question 1: verified"));
    assert!(!root.path().join("no-such-user-store.db").exists());
}

#[test]
fn guided_interview_resumes_after_input_ends() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["init", "--guided"])
        .write_stdin("crew\n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("interview paused at end of input"));

    let draft = fs::read_to_string(root.path().join(".caboodle/interview.toml")).unwrap();
    assert!(draft.contains("profile = \"crew\""));

    command(root.path(), root.path())
        .args(["init", "--guided"])
        .write_stdin("creel\nbuild a service graph\n1\nAda\nnavigator\nservices\nanswers dependencies\n1\nwhat depends on the service?\nentity list\nservice A depends on service B\nSELECT ?s WHERE { ?s ?p ?o }\nfixture-result\n")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "resuming: profile already answered",
        ));
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("mode = \"creel\""));
}

#[test]
fn guided_interview_resumes_inside_a_crew_member_without_losing_answers() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["init", "--guided"])
        .write_stdin("retrieval\nbuild a service graph\n1\nAda\nnavigator\n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("interview paused at end of input"));

    command(root.path(), root.path())
        .args(["init", "--guided"])
        .write_stdin("services\nanswers dependencies\n1\nwhat depends on the service?\nentity list\nservice A depends on service B\nSELECT ?s WHERE { ?s ?p ?o }\nfixture-result\n")
        .assert()
        .success();

    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("name = \"Ada\""));
    assert!(plan.contains("theme = \"navigator\""));
    assert_eq!(plan.matches("[[intent.crew_members]]").count(), 1);
}

#[test]
fn plan_rejects_unshaped_or_secret_bearing_intent() {
    for body in [
        "intended_use = \"graph\"\nanticipated_questions = []\n",
        r#"intended_use = "token=do-not-store-this"
[[anticipated_questions]]
question = "what exists?"
answer_shape = "list"
seed_intent = "fixture"
sparql = "SELECT ?s WHERE { ?s ?p ?o }"
expected = "marker"
"#,
    ] {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("bad.toml"), body).unwrap();
        command(root.path(), root.path())
            .args(["plan", "--intent", "bad.toml"])
            .assert()
            .failure();
    }
}

#[test]
fn anticipated_questions_are_executable_and_answer_checked() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin).arg("plan").assert().success();

    fake_tool(
        &bin,
        "quipu",
        "if [ \"${1:-}\" = read ]; then echo fixture-result; exit 0; fi\nexit 2",
    );
    command(root.path(), &bin)
        .arg("verify-questions")
        .assert()
        .success()
        .stdout(predicate::str::contains("question 1: verified"));

    fake_tool(
        &bin,
        "quipu",
        "if [ \"${1:-}\" = read ]; then echo wrong-result; exit 0; fi\nexit 2",
    );
    command(root.path(), &bin)
        .arg("verify-questions")
        .assert()
        .failure()
        .stderr(predicate::str::contains("did not contain"));
}

#[test]
fn guided_interview_rejects_invalid_answers_without_a_plan() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["init", "--guided"])
        .write_stdin("invalid\n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid profile"));
    assert!(!root.path().join("caboodle-plan.toml").exists());
}

#[test]
fn code_intel_and_everything_profiles_expand_the_verified_corpus() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);

    command(root.path(), &bin)
        .args(["plan", "--profile", "code-intel", "--output", "code.toml"])
        .assert()
        .success();
    let code = fs::read_to_string(root.path().join("code.toml")).unwrap();
    assert!(code.contains("\"yupana\""));
    assert!(!code.contains("\"desire-path\""));

    command(root.path(), &bin)
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    // This test verifies without applying; give the fake dp the bd -> sd rule
    // apply would have set (apply_wires_bd_to_sd_and_never_overwrites covers apply).
    fs::write(root.path().join("bd.alias"), "sd").unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .success()
        .stdout(predicate::str::contains("yupana: verified"))
        .stdout(predicate::str::contains("desire-path: verified"));
}

/// aegis-fbaso4: a plan with seeds and Desire Path sets `bd -> sd`, and never
/// overwrites a `bd` rule the host already has (the fake dp, like the real one,
/// would silently replace it if asked).
#[test]
fn apply_wires_bd_to_sd_and_never_overwrites() {
    for (preexisting, apply_line, verify_line, after) in [
        (
            None,
            "dp alias bd -> sd: set",
            "dp alias bd -> sd: present",
            "sd",
        ),
        (
            Some("br"),
            "this host already routes bd -> br",
            "this host already routes bd -> br",
            "br",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        let rule = root.path().join("bd.alias");
        if let Some(target) = preexisting {
            fs::write(&rule, target).unwrap();
        }
        command(root.path(), &bin)
            .args(["plan", "--profile", "everything"])
            .assert()
            .success();
        let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
        assert!(plan.contains("\"seeds\"") && plan.contains("\"desire-path\""));
        command(root.path(), &bin)
            .args(["apply", "--skip-install"])
            .assert()
            .success()
            .stdout(predicate::str::contains(apply_line));
        assert_eq!(fs::read_to_string(&rule).unwrap(), after);
        command(root.path(), &bin)
            .arg("verify")
            .assert()
            .success()
            .stdout(predicate::str::contains(verify_line));
        assert_eq!(fs::read_to_string(&rule).unwrap(), after);
    }
}

#[test]
fn everything_plan_can_include_both_crew_runtimes() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--profile", "everything", "--crew", "both"])
        .assert()
        .success();
    let body = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(body.contains("mode = \"both\""));
    assert!(body.contains("\"desire-path\""));
    assert!(body.contains("durable_owner = \"shantytown\""));
    assert!(body.contains("burst_owner = \"creel\""));
}

#[test]
fn check_updates_is_green_when_reviewed_versions_run_and_red_on_drift() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("check-updates")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            p("bobbin: current (bobbin @BOBBIN@)").as_str(),
        ));

    fake_tool(
        &bin,
        "bobbin",
        "if [ \"${1:-}\" = --version ]; then echo 'bobbin 0.8.0'; exit 0; fi\nexit 2",
    );
    command(root.path(), &bin)
        .arg("check-updates")
        .assert()
        .failure()
        .stdout(predicate::str::contains("bobbin: update available"))
        .stderr(predicate::str::contains("pending reviewed updates"));
}

#[test]
fn check_updates_reports_ahead_without_proposing_an_update_or_touching_the_tool() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fake_tool(&bin, "bobbin", "echo 'bobbin 0.99.0'");
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .arg("check-updates")
        .assert()
        .failure()
        .stdout(predicate::str::contains(
            "bobbin: ahead of reviewed pin; downgrade refused",
        ))
        .stdout(predicate::str::contains("bobbin: update available").not());
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
    assert!(!root.path().join(".caboodle/state.json").exists());
}

#[test]
fn package_owned_tools_are_judged_by_receipt_and_never_installed_by_caboodle() {
    // aegis-6f1 option A: dpkg owns bobbin, so Tambo reads the package
    // receipt (Debian revision stripped) and leaves delivery to the package lane.
    for (deb_version, verdict) in [
        (p("@BOBBIN+1@").as_str(), p("bobbin: ahead of reviewed pin; downgrade refused (package-owned: apt bobbin @BOBBIN+1@;").as_str()),
        ("0.1.0-2", "bobbin: behind reviewed pin; delivered by the package lane, not installed by Tambo (package-owned: apt bobbin 0.1.0;"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "retrieval"])
            .assert()
            .success();
        // The binary reports what dpkg says, so the pre-6f1 engine would treat
        // the behind case as a stale install and converge it.
        let upstream = deb_version.split('-').next().unwrap();
        fake_tool(&bin, "bobbin", &format!("echo 'bobbin {upstream}'"));
        let bobbin = fs::canonicalize(bin.join("bobbin")).unwrap();
        let query = root.path().join("dpkg-query");
        fake_tool(
            root.path(),
            "dpkg-query",
            &format!(
                "echo \"$*\" >> \"$HOME/dpkg.log\"\n\
                 if [ \"$1\" = -S ] && [ \"$2\" = '{}' ]; then echo \"bobbin: $2\"; exit 0; fi\n\
                 if [ \"$1\" = -W ] && [ \"$4\" = bobbin ]; then printf '%s' '{deb_version}'; exit 0; fi\n\
                 exit 1",
                bobbin.display()
            ),
        );
        let before = fs::read(bin.join("bobbin")).unwrap();
        command(root.path(), &bin)
            .env("CABOODLE_DPKG_QUERY", &query)
            .arg("check-updates")
            .assert()
            .stdout(predicate::str::contains(verdict));
        command(root.path(), &bin)
            .env("CABOODLE_DPKG_QUERY", &query)
            .arg("update")
            .assert()
            .stdout(predicate::str::contains(verdict))
            .stderr(predicate::str::contains("bobbin: converging").not());
        assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
    }
}

#[test]
fn brew_owned_desire_path_ahead_of_the_pin_is_read_not_refused() {
    // aegis-fv4 2026-10-16: the Mac's brew desire-path 0.7.1 (090ec88) is ahead
    // of the dp pin. `version()` refused any non-pinned identity, so the
    // package-owned "ahead" verdict could not read it back and the member failed
    // with "dp version is not the Tambo-pinned revision".
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
case "$*" in
  "update --quiet") exit 0;;
  "info --json=v2 --installed scbrown/tap/desire-path")
    printf '{"formulae":[{"full_name":"abseil","tap":"homebrew/core","installed":[{"version":"1"}]}]}'; exit 0;;
  "info --json=v2 scbrown/tap/desire-path")
    printf '{"formulae":[{"full_name":"scbrown/tap/desire-path","tap":"scbrown/tap","pinned":false,"versions":{"stable":"0.7.1"},"installed":[{"version":"0.7.1"}]}]}'; exit 0;;
  info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 1"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    fake_tool(
        &bin,
        "dp",
        "if [ \"${1:-}\" = version ]; then echo 'dp 0.7.1 (090ec88)'; exit 0; fi\nexit 2",
    );
    fake_tool(root.path(), "brew", brew_body);
    let out = command(root.path(), &bin)
        .env("CABOODLE_BREW", root.path().join("brew"))
        .arg("update")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stdout.contains(
            "desire-path: current stable channel (package-owned: brew scbrown/tap 0.7.1;"
        ),
        "{stdout}\n{stderr}"
    );
    assert!(
        !format!("{stdout}{stderr}").contains("Tambo-pinned"),
        "{stdout}\n{stderr}"
    );
    let log = fs::read_to_string(root.path().join("brew.log")).unwrap_or_default();
    assert!(
        !log.contains("install scbrown/tap/desire-path")
            && !log.contains("upgrade scbrown/tap/desire-path"),
        "{log}"
    );
}

#[test]
fn brew_delivers_members_from_the_stack_tap_and_never_downgrades() {
    // aegis-6f1: a stateful fake brew. `installed` holds the brew-installed
    // bobbin version (absent = not installed); `stable` is the tap's version.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
state="$HOME/brew-installed"; stable=$(cat "$HOME/brew-stable")
installed='[]'; [ -f "$state" ] && installed=$(printf '[{"version":"%s"}]' "$(cat "$state")")
case "$*" in
  "update --quiet") exit 0;;
  # Real brew (aegis-fv4): --installed ignores the formula and lists EVERY
  # installed formula, an unrelated core one first.
  "info --json=v2 --installed scbrown/tap/bobbin")
    printf '{"formulae":[{"full_name":"abseil","tap":"homebrew/core","installed":[{"version":"1"}]}]}'; exit 0;;
  "info --json=v2 scbrown/tap/bobbin")
    printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"versions":{"stable":"%s"},"installed":%s}]}' "$stable" "$installed"; exit 0;;
  "install scbrown/tap/bobbin"|"upgrade scbrown/tap/bobbin") echo "$stable" > "$state"; exit 0;;
  info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 1"#;
    // (installed by brew, tap stable, bobbin on PATH, expected stdout, brew verb expected)
    for (installed, stable, path_bobbin, expect, verb) in [
        (None, p("@BOBBIN@").as_str(), None, p("bobbin: delivered by brew (scbrown/tap @BOBBIN@) and verified").as_str(), Some("install")),
        (Some(p("@BOBBIN+1@").as_str()), p("@BOBBIN+1@").as_str(), None, p("bobbin: current stable channel (package-owned: brew scbrown/tap @BOBBIN+1@;").as_str(), None),
        (Some(p("@BOBBIN+1@").as_str()), p("@BOBBIN+2@").as_str(), None, p("bobbin: delivered by brew (scbrown/tap @BOBBIN+2@) and verified").as_str(), Some("upgrade")),
        (Some("0.20.0"), p("@BOBBIN@").as_str(), None, p("bobbin: delivered by brew (scbrown/tap @BOBBIN@) and verified").as_str(), Some("upgrade")),
        (None, "0.20.0", None, "bobbin: current", None),
        (None, p("@BOBBIN@").as_str(), Some("0.99.0"), p("bobbin: installed bobbin 0.99.0 is newer than scbrown/tap @BOBBIN@; not installed by brew").as_str(), None),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "retrieval"])
            .assert()
            .success();
        let fake = fs::read_to_string(bin.join("bobbin")).unwrap();
        fs::write(bin.join("bobbin"), fake.replace(p("echo 'bobbin @BOBBIN@';").as_str(), p("if [ -f \"$HOME/brew-installed\" ]; then printf 'bobbin %s\\n' \"$(cat \"$HOME/brew-installed\")\"; else echo 'bobbin @BOBBIN@'; fi;").as_str())).unwrap();
        if let Some(version) = path_bobbin {
            let fake = fs::read_to_string(bin.join("bobbin")).unwrap();
            fs::write(bin.join("bobbin"), fake.replace(p("bobbin @BOBBIN@").as_str(), &format!("bobbin {version}"))).unwrap();
        }
        fs::write(root.path().join("brew-stable"), stable).unwrap();
        if let Some(version) = installed {
            fs::write(root.path().join("brew-installed"), version).unwrap();
        }
        fake_tool(root.path(), "brew", brew_body);
        let out = command(root.path(), &bin)
            .env("CABOODLE_BREW", root.path().join("brew"))
            .arg("update")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(expect), "case {installed:?}/{stable}: {stdout}\n{}", String::from_utf8_lossy(&out.stderr));
        let log = fs::read_to_string(root.path().join("brew.log")).unwrap_or_default();
        for v in ["install", "upgrade"] {
            assert_eq!(
                log.contains(&format!("{v} scbrown/tap/bobbin")),
                verb == Some(v),
                "case {installed:?}/{stable}: brew {v}?\n{log}"
            );
        }
    }
}

#[test]
fn an_old_brew_keg_kept_after_an_upgrade_is_not_the_installed_version() {
    // Brew keeps the old keg until `brew cleanup` and lists it first. Both the
    // delivery check and `check-updates` must read the linked keg.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
kegs='{"version":"0.20.0"}'; linked=0.20.0
if [ -f "$HOME/upgraded" ]; then kegs="$kegs,{\"version\":\"@BOBBIN@\"}"; linked=@BOBBIN@; fi
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"linked_keg":"%s","versions":{"stable":"@BOBBIN@"},"installed":[%s]}]}' "$linked" "$kegs"; exit 0;;
 "upgrade scbrown/tap/bobbin") touch "$HOME/upgraded"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fake_tool(root.path(), "brew", brew_body);
    let run = |verb: &str| {
        let out = command(root.path(), &bin)
            .env("CABOODLE_BREW", root.path().join("brew"))
            .arg(verb)
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    let before = run("check-updates");
    assert!(before.contains("bobbin: behind reviewed pin"), "{before}");
    let update = run("update");
    assert!(
        update
            .contains(p("bobbin: delivered by brew (scbrown/tap @BOBBIN@) and verified").as_str()),
        "{update}"
    );
    let after = run("check-updates");
    assert!(
        after.contains(
            p("bobbin: current (package-owned: brew scbrown/tap/bobbin @BOBBIN@;").as_str()
        ),
        "{after}"
    );
}

#[test]
fn check_updates_reads_quipu_from_cargo_home_before_a_shadowing_path() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let cargo_bin = root.path().join("cargo/bin");
    fs::create_dir(&bin).unwrap();
    fs::create_dir_all(&cargo_bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(
        &bin,
        "quipu",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu 0.3.7'; exit 0; fi\nexit 2",
    );
    fake_tool(
        &bin,
        "quipu-server",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu-server 0.3.7'; exit 0; fi\nexit 2",
    );
    fake_tool(
        &cargo_bin,
        "quipu",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu @QUIPU@'; exit 0; fi\nexit 2",
    );
    fake_tool(
        &cargo_bin,
        "quipu-server",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu-server @QUIPU@'; exit 0; fi\nexit 2",
    );

    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .arg("check-updates")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            p("quipu: current (quipu @QUIPU@; quipu-server @QUIPU@)").as_str(),
        ));
}

/// `check-updates` judges both managed Quipu binaries by the reviewed pin, not
/// by the compatibility minimum, and leaves the binaries and state alone.
#[test]
fn check_updates_compares_both_quipu_binaries_with_the_reviewed_pin() {
    let behind = "quipu: behind reviewed pin; `tambo update` keeps this compatible version";
    let ahead = "quipu: ahead of reviewed pin; downgrade refused";
    let drift = "quipu: version drift; review required";
    let cases = [
        ("0.3.27", "0.3.27", Some(behind)),
        ("@QUIPU@", "@QUIPU@", None),
        ("999.0.0", "999.0.0", Some(ahead)),
        ("0.3.27", "@QUIPU@", Some(drift)),
        ("@QUIPU@", "0.3.27", Some(drift)),
        ("999.0.0", "@QUIPU@", Some(drift)),
    ];
    for (client, server, problem) in cases {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let cargo_bin = root.path().join("cargo/bin");
        fs::create_dir(&bin).unwrap();
        fs::create_dir_all(&cargo_bin).unwrap();
        install_fakes(root.path(), &bin);
        // The selected copy is the managed one; PATH runs the reviewed release.
        fake_tool(&cargo_bin, "quipu", &format!("echo 'quipu {client}'"));
        fake_tool(
            &cargo_bin,
            "quipu-server",
            &format!("echo 'quipu-server {server}'"),
        );
        let bytes =
            || ["quipu", "quipu-server"].map(|name| fs::read(cargo_bin.join(name)).unwrap());
        let before = bytes();
        let run = |arg: &[&str]| {
            command(root.path(), &bin)
                .env("CARGO_HOME", root.path().join("cargo"))
                .args(arg)
                .assert()
        };
        run(&["plan", "--profile", "kg"]).success();
        let identity = p(&format!("quipu {client}; quipu-server {server}"));
        let checked = run(&["check-updates"]);
        match problem {
            None => checked.success().stdout(predicate::str::contains(format!(
                "quipu: current ({identity})"
            ))),
            Some(problem) => checked
                .failure()
                .stdout(predicate::str::contains(format!(
                    "{problem} (installed: {identity}; reviewed: {})",
                    p("quipu @QUIPU@; quipu-server @QUIPU@")
                )))
                .stdout(predicate::str::contains("quipu: current").not()),
        };
        // Reporting writes no install state.
        assert!(fs::read_dir(root.path()).unwrap().all(|entry| !entry
            .unwrap()
            .path()
            .join("state.json")
            .exists()));
        // Convergence is unchanged: `update` still keeps a compatible Quipu.
        run(&["update"])
            .success()
            .stdout(predicate::str::contains("quipu: current"));
        assert_eq!(bytes(), before, "{client}/{server}");
    }
}

/// The compatibility minimum is a separate refusal and stays where it was.
#[test]
fn check_updates_still_refuses_quipu_below_the_compatibility_minimum() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "quipu", "echo 'quipu 0.3.26'");
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("check-updates")
        .assert()
        .failure()
        .stdout(predicate::str::contains(
            "quipu: missing or unreadable (quipu 0.3.26 is too old; Tambo requires at least 0.3.27)",
        ));
}

#[test]
fn check_updates_rejects_stale_path_despite_current_cargo_copy() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let cargo_bin = root.path().join("cargo/bin");
    fs::create_dir(&bin).unwrap();
    fs::create_dir_all(&cargo_bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(
        &bin,
        "dp",
        "if [ \"${1:-}\" = version ]; then echo 'dp c964ea2 (c964ea2)'; exit 0; fi\nexit 2",
    );
    fake_tool(
        &cargo_bin,
        "dp",
        p("if [ \"${1:-}\" = version ]; then echo 'dp @DP_TAG@ (@DP_REV7@)'; exit 0; fi\nexit 2")
            .as_str(),
    );

    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .arg("check-updates")
        .assert()
        .failure()
        .stdout(predicate::str::contains(
            p("desire-path: version drift; review required (installed: dp c964ea2 (c964ea2); reviewed: dp @DP_TAG@ (@DP_REV7@))").as_str(),
        ));
}

#[test]
fn check_updates_accepts_current_path_despite_stale_cargo_copy() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let cargo_bin = root.path().join("cargo/bin");
    fs::create_dir(&bin).unwrap();
    fs::create_dir_all(&cargo_bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(
        &bin,
        "dp",
        p("if [ \"${1:-}\" = version ]; then echo 'dp @DP@ (@DP_REV7@)'; exit 0; fi\nexit 2")
            .as_str(),
    );
    fake_tool(
        &cargo_bin,
        "dp",
        "if [ \"${1:-}\" = version ]; then echo 'dp stale (1ca7b36)'; exit 0; fi\nexit 2",
    );

    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    command(root.path(), &bin)
        .env("CARGO_HOME", root.path().join("cargo"))
        .arg("check-updates")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            p("desire-path: current (dp @DP@ (@DP_REV7@))").as_str(),
        ));
}

#[test]
fn update_is_idempotent_when_every_selected_release_is_current() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu: current"))
        .stdout(predicate::str::contains("camayoc: current"))
        .stdout(predicate::str::contains("bobbin: current"));
    assert!(!root.path().join(".caboodle/state.json").exists());
}

#[test]
fn expanded_adapter_negative_controls_turn_verification_red() {
    let yupana_root = tempfile::tempdir().unwrap();
    let yupana_bin = yupana_root.path().join("bin");
    fs::create_dir(&yupana_bin).unwrap();
    install_fakes(yupana_root.path(), &yupana_bin);
    fake_tool(
        &yupana_bin,
        "yupana",
        p("if [ \"${1:-}\" = --version ]; then echo 'yupana @YUPANA@'; exit 0; fi\nif [ \"${1:-}\" = analyze ]; then exit 0; fi\nif [ \"${1:-}\" = callers ]; then echo 'fixture.rs:2 tambo_yupana_caller'; exit 0; fi\nexit 2").as_str(),
    );
    command(yupana_root.path(), &yupana_bin)
        .args(["plan", "--profile", "code-intel"])
        .assert()
        .success();
    command(yupana_root.path(), &yupana_bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Yupana negative control unexpectedly found",
        ));

    let dp_root = tempfile::tempdir().unwrap();
    let dp_bin = dp_root.path().join("bin");
    fs::create_dir(&dp_bin).unwrap();
    install_fakes(dp_root.path(), &dp_bin);
    fake_tool(
        &dp_bin,
        "dp",
        p("if [ \"${1:-}\" = version ]; then echo 'dp @DP_TAG@ (@DP_REV7@)'; exit 0; fi\necho '[{\"tool_name\":\"tambo_desire_path_marker\"}]'").as_str(),
    );
    command(dp_root.path(), &dp_bin)
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    command(dp_root.path(), &dp_bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Desire Path negative control unexpectedly found",
        ));
}

#[test]
fn plan_install_verify_is_resumable() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);

    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success()
        .stdout(predicate::str::contains("caboodle-plan.toml"));
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("[stack_config.quipu.owl]"));
    assert!(plan.contains("reactive_materialize = true"));

    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu: verified"))
        .stdout(predicate::str::contains("bobbin: verified"));

    let configured = fs::read_to_string(root.path().join(".config/bobbin/config.toml")).unwrap();
    assert!(configured.contains("[quipu.owl]"));
    assert!(configured.contains("reactive_materialize = true"));

    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();

    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["tools"]["quipu"]["verified"], true);
    assert_eq!(state["tools"]["bobbin"]["verified"], true);
}

fn retrieval_plan_with_bobbin(
    version: &str,
    functional: bool,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    if functional && version != p("@BOBBIN@").as_str() {
        fs::rename(bin.join("bobbin"), bin.join("bobbin-functional")).unwrap();
        fake_tool(
            &bin,
            "bobbin",
            &format!(
                r#"if [ "${{1:-}}" = --version ]; then echo 'bobbin {version}'; exit 0; fi
exec "$(dirname "$0")/bobbin-functional" "$@""#
            ),
        );
    } else if !functional {
        // Any subcommand but --version fails like a clap argument error, which is
        // what an old bobbin says to the reviewed release's verification contract.
        fake_tool(
            &bin,
            "bobbin",
            &format!(
                "if [ \"${{1:-}}\" = --version ]; then echo 'bobbin {version}'; exit 0; fi\n\
                 echo \"error: unexpected argument '--source' found\" >&2; exit 2"
            ),
        );
    }
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    (root, bin)
}

#[test]
fn apply_skip_install_refuses_a_stale_tool_naming_both_versions() {
    let (root, bin) = retrieval_plan_with_bobbin("0.1.0", false);
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("0.1.0"))
        .stderr(predicate::str::contains(p("@BOBBIN@").as_str()));
}

#[test]
fn apply_skip_install_accepts_the_reviewed_release() {
    // Control for the test above: without it, "fails on a skew" is
    // indistinguishable from "apply --skip-install always fails".
    let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), true);
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("bobbin: applied"));
}

#[test]
fn apply_declines_to_downgrade_a_tool_ahead_of_the_pin() {
    let (root, bin) = retrieval_plan_with_bobbin("0.99.0", false);
    command(root.path(), &bin)
        .args(["apply"])
        .assert()
        .success()
        .stdout(predicate::str::contains("bobbin: NOT converged"));
    // Nothing was fetched or replaced.
    assert!(!root.path().join(".local/share/caboodle/bobbin").exists());
}

#[test]
fn verify_names_a_version_skew_before_the_tools_own_error() {
    let (root, bin) = retrieval_plan_with_bobbin("0.1.0", false);
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "VERSION SKEW: bobbin 0.1.0 is installed",
        ))
        .stderr(predicate::str::contains("unexpected argument '--source'"));
}

#[test]
fn verify_does_not_claim_a_skew_when_the_reviewed_release_fails() {
    // Control: the skew message must not fire on every verification failure.
    let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), false);
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("bobbin functional verification"))
        .stderr(predicate::str::contains("VERSION SKEW").not());
}

#[test]
fn profile_stages_canonical_quipu_shares_without_promoting_them() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fs::create_dir(root.path().join("team-share")).unwrap();

    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--share",
            "team-share",
            "--quipu-db",
            "knowledge.db",
        ])
        .assert()
        .success();
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("shares = [\"team-share\"]"));
    assert!(plan.contains("quipu_db = \"knowledge.db\""));

    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("share sha256:aaaa"))
        .stdout(predicate::str::contains("promotion eligible: true"))
        .stdout(predicate::str::contains(
            "vocabulary: quechua v0.1.0 loaded into knowledge.db",
        ));
    // aegis-1i5h1j.3: the pinned Quechua release was knotted into the plan's
    // store, byte-for-byte the reviewed asset.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/vocabulary/quechua-ns-v0.1.0.ttl");
    assert_eq!(
        fs::read(root.path().join("knowledge.db.knot")).unwrap(),
        fs::read(fixture).unwrap()
    );

    let log = fs::read_to_string(root.path().join("quipu-import.log")).unwrap();
    assert_eq!(log.trim(), "import team-share --db knowledge.db");
    assert!(!log.contains("promote"));
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["shares"].as_object().unwrap().len(), 1);
    assert_eq!(
        state["shares"]["sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"]
            ["promotion_eligible"],
        true
    );
}

#[test]
fn quarantined_share_is_preserved_for_review_and_never_auto_promoted() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fs::create_dir(root.path().join("foreign-share")).unwrap();
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "kg",
            "--share",
            "foreign-share",
            "--quipu-db",
            "knowledge.db",
        ])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .env("FAKE_QUIPU_IMPORT_MODE", "quarantined")
        .assert()
        .success()
        .stdout(predicate::str::contains("quarantined"))
        .stdout(predicate::str::contains("promotion eligible: false"));
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    let share =
        &state["shares"]["sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"];
    assert_eq!(share["blockers"][0], "off_vocabulary");
    assert!(!fs::read_to_string(root.path().join("quipu-import.log"))
        .unwrap()
        .contains("promote"));
}

#[test]
fn share_selection_requires_an_explicit_quipu_database() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--share", "team-share"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--quipu-db"));
}

#[test]
fn camayoc_verification_refuses_broken_control_retrieval_and_replay() {
    for (mode, message) in [
        ("control-present", "negative control unexpectedly exists"),
        ("not-retrievable", "first ingest was not retrievable"),
        ("duplicate-replay", "idempotent replay wrote duplicate"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "kg"])
            .assert()
            .success();
        command(root.path(), &bin)
            .arg("verify")
            .env("FAKE_CAMAYOC_MODE", mode)
            .assert()
            .failure()
            .stderr(predicate::str::contains(message));
    }
}

#[test]
fn camayoc_verification_uses_its_own_scratch_server_and_stops_it() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    command(root.path(), &bin).arg("verify").assert().success();
    assert_eq!(
        fs::read(root.path().join(".config/quipu/token")).unwrap(),
        b"good-token\n",
        "scratch bootstrap replaced the caller credential"
    );

    let servers = fs::read_to_string(root.path().join("camayoc-ingested.bootstrap.log")).unwrap();
    assert!(!servers.is_empty(), "camayoc bootstrap never ran");
    for server in servers.lines() {
        assert!(
            server.starts_with("http://127.0.0.1:"),
            "bootstrap was pointed at {server}, not a scratch localhost server"
        );
        assert!(
            !server.contains("quipu.test"),
            "verification reached QUIPU_SERVER"
        );
    }
    assert!(
        !root.path().join(".quipu").exists(),
        "verification left a .quipu store in the working directory"
    );
    let pids = fs::read_to_string(root.path().join("camayoc-ingested.server-pids.log")).unwrap();
    for pid in pids.lines() {
        // SIGTERM delivery and reaping are asynchronous. Keep the strict
        // disappearance assertion, but allow the child a bounded exit window.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let alive = std::process::Command::new("kill")
                .args(["-0", pid])
                .status()
                .unwrap()
                .success();
            if !alive {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "scratch quipu-server {pid} was left running"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

#[test]
fn verify_names_the_failing_adapter() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(
        &bin,
        "quipu",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu 0.3.27'; exit 0; fi\nexit 9",
    );

    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("quipu functional verification"));
}

#[test]
fn apply_refuses_a_quipu_too_old_for_camayoc() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(
        &bin,
        "quipu",
        "if [ \"${1:-}\" = --version ]; then echo 'quipu 0.3.7'; exit 0; fi\nexit 9",
    );
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("requires at least 0.3.27"));
}

#[test]
fn crew_profile_records_each_runtime_choice() {
    for mode in ["shantytown", "creel", "both", "standalone"] {
        let root = tempfile::tempdir().unwrap();
        let output = root.path().join(format!("{mode}.toml"));
        command(root.path(), root.path())
            .args([
                "plan",
                "--profile",
                "crew",
                "--crew",
                mode,
                "--output",
                output.to_str().unwrap(),
            ])
            .assert()
            .success();
        let body = fs::read_to_string(output).unwrap();
        assert!(body.contains(&format!("mode = \"{mode}\"")));
    }
}

#[test]
fn both_mode_names_owners_and_explicit_handoff() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--profile", "crew", "--crew", "both"])
        .assert()
        .success();

    let body = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(body.contains("durable_owner = \"shantytown\""));
    assert!(body.contains("burst_owner = \"creel\""));
    assert!(body.contains("routing = \"explicit-handoff\""));
}

#[test]
fn plan_rejects_unknown_crew_mode_and_invalid_both_contract() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--profile", "crew", "--crew", "unknown"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid value 'unknown'"));

    fs::write(
        root.path().join("invalid.toml"),
        r#"schema_version = 1
profile = "crew"
tools = ["quipu", "camayoc", "bobbin"]

[crew]
mode = "both"
durable_owner = "creel"
burst_owner = "shantytown"
routing = "single-owner"

[crew.policy]
identity_source = "quipu"
tools = ["quipu", "camayoc", "bobbin"]
"#,
    )
    .unwrap();
    command(root.path(), root.path())
        .args(["apply", "--plan", "invalid.toml", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "declared ownership/routing contract",
        ));
}

#[test]
fn a_plan_naming_an_unknown_member_is_refused_by_name() {
    // wu M1: a member a later Tambo removed must refuse with a named message.
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("removed.toml"),
        "schema_version = 1\nprofile = \"everything\"\ntools = [\"quipu\", \"retired-member\"]\n",
    )
    .unwrap();
    command(root.path(), root.path())
        .args(["apply", "--plan", "removed.toml", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown tool 'retired-member'"))
        .stderr(predicate::str::contains("stack member of this Tambo build"));
}

#[test]
fn both_settings_share_policy_but_keep_security_adapter_owned() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--profile", "crew", "--crew", "both"])
        .assert()
        .success();
    command(root.path(), root.path())
        .args(["project-settings", "--policy-only"])
        .assert()
        .success();

    let shantytown: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            root.path()
                .join("caboodle-settings/shantytown.settings.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let creel: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join("caboodle-settings/creel.settings.json")).unwrap(),
    )
    .unwrap();

    assert_eq!(shantytown["shared"], creel["shared"]);
    assert_eq!(shantytown["hooks"], "adapter-emitted");
    assert_eq!(shantytown["filesystem"], "host-workspace");
    assert!(shantytown.get("credential_policy").is_none());
    assert_eq!(creel["credential_policy"], "browser-byo-write-only");
    assert_eq!(creel["browser_permissions"], "operator-granted");
    assert!(creel.get("hooks").is_none());
}

#[test]
fn projection_emits_only_the_selected_harness() {
    for (mode, present, absent) in [
        (
            "shantytown",
            "shantytown.settings.json",
            "creel.settings.json",
        ),
        ("creel", "creel.settings.json", "shantytown.settings.json"),
    ] {
        let root = tempfile::tempdir().unwrap();
        command(root.path(), root.path())
            .args(["plan", "--profile", "crew", "--crew", mode])
            .assert()
            .success();
        command(root.path(), root.path())
            .args(["project-settings", "--policy-only"])
            .assert()
            .success();
        assert!(root
            .path()
            .join("caboodle-settings")
            .join(present)
            .is_file());
        assert!(!root.path().join("caboodle-settings").join(absent).exists());
    }
}

fn write_creel_contracts(root: &Path, doctor_status: &str, verdict: &str) -> (String, String) {
    let doctor = root.join("creel-doctor.json");
    let admission = root.join("creel-admission.json");
    fs::write(
        &doctor,
        format!(
            r#"{{
  "schema_version": 1,
  "overall": "{doctor_status}",
  "checks": [{{
    "id": "secure-context",
    "status": "{doctor_status}",
    "severity": "required",
    "evidence": "browser reported a secure context",
    "remediation": "serve Creel over HTTPS",
    "redacted": true
  }}]
}}"#
        ),
    )
    .unwrap();
    fs::write(
        &admission,
        format!(
            r#"{{
  "schema_version": 1,
  "verdict": "{verdict}",
  "provider_window": {{"status":"pass","evidence":"window below ceiling"}},
  "device_tab_cap": {{"status":"pass","evidence":"one slot available"}},
  "signal_freshness": {{"status":"pass","evidence":"signals observed now"}},
  "reason": "launch is within the redacted policy limits",
  "redacted": true
}}"#
        ),
    )
    .unwrap();
    (
        doctor.to_string_lossy().into_owned(),
        admission.to_string_lossy().into_owned(),
    )
}

#[test]
fn crew_install_records_shantytown_and_creel_without_crossing_ownership() {
    for mode in ["shantytown", "creel", "both"] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "crew", "--crew", mode])
            .assert()
            .success();
        command(root.path(), &bin)
            .args(["apply", "--skip-install"])
            .assert()
            .success();

        let state: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(state["crew"].get("shantytown").is_some(), mode != "creel");
        assert_eq!(state["crew"].get("creel").is_some(), mode != "shantytown");
    }
}

#[test]
fn crew_apply_never_downgrades_a_newer_shantytown() {
    // aegis-fv4: a host running st 0.7.0 must keep it. The reviewed 0.4.0 pin
    // is older, so apply declines: no wheel download, no ~/.cargo/bin/st copy.
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    // Keep the full fake st (hook-bundle registration etc.); only make it newer.
    let st = bin.join("st");
    let fake = fs::read_to_string(&st).unwrap();
    assert!(fake.contains("st 0.4.0 (test)"));
    fs::write(
        &st,
        fake.replace("st 0.4.0 (test)", "st 0.7.0 (a9a0136-dirty)"),
    )
    .unwrap();
    fake_tool(&bin, "curl", "echo \"$*\" >> \"$HOME/curl.log\"; exit 22");
    command(root.path(), &bin)
        .args(["plan", "--profile", "crew", "--crew", "shantytown"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("apply")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "shantytown: ahead of reviewed pin; downgrade refused (installed: st 0.7.0 (a9a0136-dirty))",
        ));
    let downloads = fs::read_to_string(root.path().join("curl.log")).unwrap_or_default();
    assert!(!downloads.contains("shantytown"), "{downloads}");
    assert!(fs::symlink_metadata(root.path().join(".cargo/bin/st")).is_err());
    command(root.path(), &bin)
        .arg("check-updates")
        .assert()
        .stdout(predicate::str::contains(
            "shantytown: ahead of reviewed pin; downgrade refused",
        ));
}

#[test]
fn crew_apply_refuses_to_replace_a_present_st_whose_version_fails() {
    // Review falsifier (aegis-fv4): a PRESENT st that cannot report its version
    // is unknown, not missing. It must never be replaced by the older pin.
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let st = bin.join("st");
    let fake = fs::read_to_string(&st).unwrap();
    assert!(fake.contains("echo 'st 0.4.0 (test)'; exit 0"));
    fs::write(
        &st,
        fake.replace("echo 'st 0.4.0 (test)'; exit 0", "echo broken >&2; exit 42"),
    )
    .unwrap();
    fake_tool(&bin, "curl", "echo \"$*\" >> \"$HOME/curl.log\"; exit 22");
    command(root.path(), &bin)
        .args(["plan", "--profile", "crew", "--crew", "shantytown"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("apply")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "shantytown: present but its version is unreadable",
        ))
        .stdout(predicate::str::contains(
            "refusing to replace it; not installed",
        ));
    let downloads = fs::read_to_string(root.path().join("curl.log")).unwrap_or_default();
    assert!(!downloads.contains("shantytown"), "{downloads}");
    assert!(fs::symlink_metadata(root.path().join(".cargo/bin/st")).is_err());
}

#[test]
fn crew_apply_installs_shantytown_only_when_st_is_confirmed_absent() {
    // Positive control: with NO st anywhere on PATH, apply does try to install
    // the reviewed wheel (the download is made to fail and is logged).
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fs::remove_file(bin.join("st")).unwrap();
    fake_tool(&bin, "curl", "echo \"$*\" >> \"$HOME/curl.log\"; exit 22");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    command(root.path(), &bin)
        .env("PATH", &path)
        .args(["plan", "--profile", "crew", "--crew", "shantytown"])
        .assert()
        .success();
    command(root.path(), &bin)
        .env("PATH", &path)
        .arg("apply")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "shantytown-0.4.0-py3-none-any.whl",
        ));
    let downloads = fs::read_to_string(root.path().join("curl.log")).unwrap_or_default();
    assert!(downloads.contains("shantytown"), "{downloads}");
}

#[test]
fn host_profile_excludes_crew_explicitly_and_refuses_unknown_names() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "everything", "--crew", "both"])
        .assert()
        .success();
    let plan = root.path().join("caboodle-plan.toml");
    let mut body = fs::read_to_string(&plan).unwrap();
    body.push_str(
        "\n[[host_profiles]]\nname = \"mac\"\ncrew_excluded_owner = \"st-peer-autopull\"\n",
    );
    fs::write(&plan, body).unwrap();
    let out = command(root.path(), &bin)
        .args(["check-updates", "--host-profile", "mac"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(
        "crew: EXCLUDED on host profile mac; owned by st-peer-autopull; not installed or verified by Tambo"
    ), "{stdout}");
    assert!(
        !stdout.contains("shantytown:") && !stdout.contains("creel:"),
        "{stdout}"
    );
    let full = command(root.path(), &bin)
        .arg("check-updates")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&full.stdout).contains("shantytown:"));
    command(root.path(), &bin)
        .args(["check-updates", "--host-profile", "nonesuch"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "plan has no host profile named nonesuch",
        ));
}

#[test]
fn creel_verification_requires_both_external_capability_contracts() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "crew", "--crew", "creel"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("requires --creel-doctor"));

    let (doctor, admission) = write_creel_contracts(root.path(), "pass", "admit");
    command(root.path(), &bin)
        .args([
            "verify",
            "--creel-doctor",
            &doctor,
            "--creel-admission",
            &admission,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("creel: verified"));
}

#[test]
fn creel_verification_refuses_unknown_doctor_and_policy_refusal() {
    for (doctor_status, verdict, message) in [
        ("unknown", "admit", "required doctor check"),
        ("pass", "refuse", "governor did not admit"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "crew", "--crew", "creel"])
            .assert()
            .success();
        let (doctor, admission) = write_creel_contracts(root.path(), doctor_status, verdict);
        command(root.path(), &bin)
            .args([
                "verify",
                "--creel-doctor",
                &doctor,
                "--creel-admission",
                &admission,
            ])
            .assert()
            .failure()
            .stderr(predicate::str::contains(message));
    }
}

#[test]
fn plan_records_the_quipu_flavor_only_when_it_departs_from_release() {
    let root = tempfile::tempdir().unwrap();
    command(root.path(), root.path())
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    let default = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(!default.contains("quipu_flavor"));

    command(root.path(), root.path())
        .args([
            "plan",
            "--profile",
            "kg",
            "--quipu-flavor",
            "lancedb",
            "--output",
            "lancedb.toml",
        ])
        .assert()
        .success();
    let flavored = fs::read_to_string(root.path().join("lancedb.toml")).unwrap();
    assert!(flavored.contains("quipu_flavor = \"lancedb\""));
}

#[test]
fn lancedb_flavor_is_proven_by_the_compile_map_and_refused_without_it() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg", "--quipu-flavor", "lancedb"])
        .assert()
        .success();

    command(root.path(), &bin)
        .arg("verify")
        .env("FAKE_QUIPU_LANCEDB", "present")
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu: verified"));

    command(root.path(), &bin)
        .arg("verify")
        .env("FAKE_QUIPU_LANCEDB", "absent")
        .assert()
        .failure()
        .stderr(predicate::str::contains("compiled without it"));

    // A server that reports no compile map cannot prove the flavor either way;
    // that must read as a refusal, never as a pass.
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no per-feature compile map"));
}

#[test]
fn release_flavor_verification_never_consults_the_compile_map() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    // FAKE_QUIPU_LANCEDB stays unset: if the release flavor asked /version it
    // would see no compile map and go red, so green proves it never asked.
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu: verified"));
}

const MODEL_FIXTURE_SHA256: &str =
    "4c0087274c62d351549815a5b54dd28e827ed1a5d383b8c1d01b9f737616a9e2";

fn write_model_spec(root: &Path) -> String {
    let spec = root.join("embedding-model.toml");
    fs::write(
        &spec,
        format!(
            r#"destination = "models"

[[artifacts]]
name = "model.onnx"
url = "https://models.test/model.onnx"
sha256 = "{MODEL_FIXTURE_SHA256}"
"#
        ),
    )
    .unwrap();
    spec.to_string_lossy().into_owned()
}

#[test]
fn embedding_model_artifacts_are_fetched_pinned_idempotent_and_recorded() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let spec = write_model_spec(root.path());
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg", "--embedding-model", &spec])
        .assert()
        .success();
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("[embedding_model]"));
    assert!(plan.contains(MODEL_FIXTURE_SHA256));

    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "embedding-model model.onnx: provisioned",
        ));
    assert_eq!(
        fs::read(root.path().join("models/model.onnx")).unwrap(),
        b"caboodle-model-fixture"
    );
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["models"]["model.onnx"]["provisioned"], true);
    assert_eq!(state["models"]["model.onnx"]["verified"], false);
    assert_eq!(
        state["models"]["model.onnx"]["sha256"],
        MODEL_FIXTURE_SHA256
    );

    // The artifact is already pinned on disk, so a rerun records it as
    // current without another download.
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "embedding-model model.onnx: current",
        ));
    let fetches = fs::read_to_string(root.path().join("model-fetch.log")).unwrap();
    assert_eq!(fetches.lines().count(), 1);

    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "embedding-model model.onnx: digest re-checked",
        ));
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["models"]["model.onnx"]["verified"], true);
}

#[test]
fn embedding_model_checksum_mismatch_refuses_and_deletes_the_download() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let spec = write_model_spec(root.path());
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg", "--embedding-model", &spec])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .env("FAKE_MODEL_BODY", "tampered-model-bytes")
        .assert()
        .failure()
        .stderr(predicate::str::contains("model.onnx checksum mismatch"))
        .stderr(predicate::str::contains(
            "embedding-model provisioning step",
        ));
    // The refused bytes must be gone: no artifact and no staging leftovers.
    assert!(!root.path().join("models/model.onnx").exists());
    assert_eq!(fs::read_dir(root.path().join("models")).unwrap().count(), 0);
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert!(state["models"].as_object().unwrap().is_empty());
}

#[test]
fn embedding_model_verify_goes_red_when_bytes_drift_on_disk() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let spec = write_model_spec(root.path());
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg", "--embedding-model", &spec])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();

    fs::write(root.path().join("models/model.onnx"), b"drifted-bytes").unwrap();
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("model.onnx drifted on disk"));
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn release_fixture(root: &Path, bin: &Path, broken: bool, bad_checksum: bool) {
    install_fakes(root, bin);
    let stage = root.join("release-stage");
    fs::create_dir(&stage).unwrap();
    let body = if broken {
        p("#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'bobbin @BOBBIN_NEXT@'; exit 0; fi\nexit 9\n").as_str()
            .to_owned()
    } else {
        fs::read_to_string(bin.join("bobbin"))
            .unwrap()
            .replace(p("@BOBBIN@").as_str(), p("@BOBBIN_NEXT@").as_str())
    };
    fs::write(stage.join("bobbin"), body).unwrap();
    fs::set_permissions(stage.join("bobbin"), fs::Permissions::from_mode(0o755)).unwrap();
    let archive = root.join(p("bobbin-v@BOBBIN_NEXT@-x86_64-unknown-linux-gnu.tar.gz").as_str());
    assert!(std::process::Command::new("tar")
        .args(["-czf"])
        .arg(&archive)
        .arg("-C")
        .arg(&stage)
        .arg("bobbin")
        .status()
        .unwrap()
        .success());
    use sha2::{Digest, Sha256};
    let digest = if bad_checksum {
        "0".repeat(64)
    } else {
        format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()))
    };
    fs::write(
        root.join("SHA256SUMS.txt"),
        p(&format!(
            "{digest}  bobbin-v@BOBBIN_NEXT@-x86_64-unknown-linux-gnu.tar.gz\n"
        )),
    )
    .unwrap();
    fs::write(root.join("latest.json"), p(r#"{"tag_name":"v@BOBBIN_NEXT@","draft":false,"prerelease":false,"assets":[{"name":"bobbin-v@BOBBIN_NEXT@-x86_64-unknown-linux-gnu.tar.gz"},{"name":"SHA256SUMS.txt"}]}"#).as_str()).unwrap();
    fake_tool(
        bin,
        "curl",
        r#"
url=''; output=''
while [ "$#" -gt 0 ]; do
  case "$1" in
    --output|-o) shift; output=$1 ;;
    https://*) url=$1 ;;
  esac
  shift
done
case "$url" in
  */releases/latest) cat "$HOME/latest.json" ;;
  */SHA256SUMS.txt) cp "$HOME/SHA256SUMS.txt" "$output" ;;
  */bobbin-v@BOBBIN_NEXT@-x86_64-unknown-linux-gnu.tar.gz) cp "$HOME/bobbin-v@BOBBIN_NEXT@-x86_64-unknown-linux-gnu.tar.gz" "$output" ;;
  *) echo "unexpected URL" >&2; exit 99 ;;
esac
"#,
    );
    command(root, bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn published_release_update_ignores_stale_pin_and_keeps_backup() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    release_fixture(root.path(), &bin, false, false);
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            p("installed and verified v@BOBBIN_NEXT@").as_str(),
        ));
    let state = fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap();
    assert!(state.contains(p("@BOBBIN_NEXT@").as_str()));
    let backups: Vec<_> = fs::read_dir(root.path().join(".caboodle/release-backups/bobbin"))
        .unwrap()
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        fs::read(backups[0].as_ref().unwrap().path()).unwrap(),
        before
    );
    command(root.path(), &bin)
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .success()
        .stdout(predicate::str::contains("current and verified"));
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn published_release_bad_checksum_and_failed_functional_proof_preserve_previous() {
    for (broken, bad_checksum, message) in [
        (false, true, "SHA256 mismatch"),
        (true, false, "previous artifact restored"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        release_fixture(root.path(), &bin, broken, bad_checksum);
        let before = fs::read(bin.join("bobbin")).unwrap();
        command(root.path(), &bin)
            .args(["update-release", "--tool", "bobbin"])
            .assert()
            .failure()
            .stderr(predicate::str::contains(message));
        assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
        assert!(!root.path().join(".caboodle/state.json").exists());
    }
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn published_release_ahead_and_hold_never_downgrade() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    release_fixture(root.path(), &bin, false, false);
    fake_tool(&bin, "bobbin", "echo 'bobbin 9.0.0'");
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .success()
        .stdout(predicate::str::contains("refusing downgrade"));
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
    let hold = root.path().join("hold");
    fs::write(&hold, "").unwrap();
    fs::remove_file(root.path().join("latest.json")).unwrap();
    command(root.path(), &bin)
        .env("CABOODLE_HOLD_FILE", &hold)
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .success()
        .stdout(predicate::str::contains("held"));
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn published_release_interrupted_update_recovers_even_during_hold() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    release_fixture(root.path(), &bin, false, false);
    let before = fs::read(bin.join("bobbin")).unwrap();
    let state_dir = root.path().join(".caboodle");
    fs::create_dir_all(&state_dir).unwrap();
    let backup = state_dir.join("old");
    fs::write(&backup, &before).unwrap();
    use sha2::{Digest, Sha256};
    let sha = format!("{:x}", Sha256::digest(&before));
    fs::write(state_dir.join("state.release-pending.json"), serde_json::json!({"tool":"bobbin", "destination":bin.join("bobbin"), "backup":backup, "sha256":sha}).to_string()).unwrap();
    fake_tool(&bin, "bobbin", "exit 99");
    let hold = root.path().join("hold");
    fs::write(&hold, "").unwrap();
    command(root.path(), &bin)
        .env("CABOODLE_HOLD_FILE", &hold)
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .success()
        .stdout(predicate::str::contains("recovered interrupted update"));
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
    assert!(!state_dir.join("state.release-pending.json").exists());
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn reviewed_pin_update_cannot_undo_newer_published_binary() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    release_fixture(root.path(), &bin, false, false);
    fake_tool(&bin, "bobbin", p("echo 'bobbin @BOBBIN_NEXT@'").as_str());
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .arg("update")
        .assert()
        .failure()
        .stderr(predicate::str::contains("refusing reviewed-pin downgrade"));
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn published_release_missing_assets_and_ambiguous_identity_never_install() {
    for mode in ["missing", "equal", "unreadable", "check"] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        release_fixture(root.path(), &bin, false, false);
        if mode == "missing" {
            fs::write(
                root.path().join("latest.json"),
                p(r#"{"tag_name":"v@BOBBIN_NEXT@","draft":false,"prerelease":false,"assets":[]}"#)
                    .as_str(),
            )
            .unwrap();
        } else if mode == "equal" {
            fake_tool(&bin, "bobbin", p("echo 'bobbin @BOBBIN_NEXT@'").as_str());
        } else if mode == "unreadable" {
            fake_tool(&bin, "bobbin", "echo 'bobbin unknown'");
        }
        let before = fs::read(bin.join("bobbin")).unwrap();
        let mut cmd = command(root.path(), &bin);
        cmd.args(["update-release", "--tool", "bobbin"]);
        if mode == "check" {
            cmd.arg("--check").assert().success();
        } else {
            cmd.assert().failure();
        }
        assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
        assert!(!root.path().join(".caboodle/state.json").exists());
    }
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn local_source_builds_refuse_equal_releases_but_accept_newer_ones() {
    for (base, suffix, check) in [
        (p("@BOBBIN_NEXT@").as_str(), "abcdef012345", false),
        (p("@BOBBIN_NEXT@").as_str(), "abcdef012345.dirty", true),
        (p("@BOBBIN@").as_str(), "abcdef012345", false),
        (p("@BOBBIN@").as_str(), "abcdef012345.dirty", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        release_fixture(root.path(), &bin, false, false);
        let script = fs::read_to_string(bin.join("bobbin")).unwrap();
        fs::write(
            bin.join("bobbin"),
            script.replace(p("@BOBBIN@").as_str(), &format!("{base}+local.{suffix}")),
        )
        .unwrap();
        let before = fs::read(bin.join("bobbin")).unwrap();
        let mut cmd = command(root.path(), &bin);
        cmd.args(["update-release", "--tool", "bobbin"]);
        if check {
            cmd.arg("--check");
        }
        if base == p("@BOBBIN_NEXT@").as_str() {
            cmd.assert()
                .failure()
                .stderr(predicate::str::contains("local source build installed"));
            assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
            assert!(!root.path().join(".caboodle/state.json").exists());
        } else {
            cmd.assert().success();
            assert_ne!(fs::read(bin.join("bobbin")).unwrap(), before);
        }
    }
}

#[test]
#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
fn published_release_can_update_the_installer_itself() {
    self_update_fixture(false, None, None, false);
    self_update_fixture(true, None, None, false);
    self_update_fixture(false, Some("v0.2.1"), None, false);
    self_update_fixture(true, Some("v0.2.1"), None, false);
    self_update_fixture(false, Some("v0.2.2"), None, false);
    self_update_fixture(false, Some("v0.2.1"), Some("verified"), false);
    self_update_fixture(false, Some("v0.2.1"), Some("archive-mismatch"), false);
    self_update_fixture(false, Some("v0.2.1"), Some("binary-mismatch"), false);
    self_update_fixture(false, None, None, true);
}

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
fn self_update_fixture(
    bad_checksum: bool,
    requested_tag: Option<&str>,
    binding: Option<&str>,
    repair_fails: bool,
) {
    self_update_pair_fixture(bad_checksum, requested_tag, binding, repair_fails, None);
}

fn self_update_pair_fixture(
    bad_checksum: bool,
    requested_tag: Option<&str>,
    binding: Option<&str>,
    repair_fails: bool,
    pair: Option<&str>,
) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "caboodle", "echo 'caboodle 0.2.0'");
    let before = fs::read(bin.join("caboodle")).unwrap();
    let companion_path = if pair == Some("foreign-companion") {
        let foreign = root.path().join("unrelated-bin");
        fs::create_dir(&foreign).unwrap();
        foreign.join("tambo")
    } else {
        bin.join("tambo")
    };
    let companion_before = pair.map(|mode| {
        let identity = if mode == "mixed-installed" {
            "tambo 0.1.9"
        } else {
            "tambo 0.2.0"
        };
        fake_tool(
            companion_path.parent().unwrap(),
            "tambo",
            &format!("echo '{identity}'"),
        );
        fs::read(&companion_path).unwrap()
    });
    let stage = root.path().join("self-stage");
    fs::create_dir(&stage).unwrap();
    fake_tool(&stage, "caboodle", "touch \"$HOME/candidate-executed\"; if [ \"$1\" = post-install-repair ]; then echo \"$*\" >> \"$HOME/post-install.log\"; if [ -e \"$HOME/fail-repair\" ]; then echo boom >&2; exit 3; fi; echo 'post-install repair: qp ok'; elif [ \"$1\" = --version ]; then echo 'caboodle 0.2.1'; else echo '--tool bobbin yupana desire-path'; fi");
    if let Some(mode) = pair {
        if mode != "missing-companion" {
            let identity = if mode == "mixed-candidate" {
                "tambo 0.2.2"
            } else {
                "tambo 0.2.1"
            };
            let installed_failure = if mode == "failed-installed" {
                "case \"$0\" in */bin/tambo) echo boom >&2; exit 3 ;; esac"
            } else {
                ":"
            };
            fake_tool(&stage, "tambo", &format!("{installed_failure}\nif [ \"$1\" = --version ]; then echo '{identity}'; else echo '--tool bobbin yupana desire-path'; fi"));
        }
    }
    if repair_fails {
        fs::write(root.path().join("fail-repair"), b"").unwrap();
    }
    let triple = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => unreachable!(),
    };
    let name = format!("caboodle-v0.2.1-{triple}.tar.gz");
    let archive = root.path().join(&name);
    let mut tar = std::process::Command::new("tar");
    tar.arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&stage)
        .arg("caboodle");
    if pair.is_some_and(|mode| mode != "missing-companion") {
        tar.arg("tambo");
    }
    assert!(tar.status().unwrap().success());
    use sha2::{Digest, Sha256};
    let digest = if bad_checksum {
        "0".repeat(64)
    } else {
        format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()))
    };
    fs::write(
        root.path().join(format!("{name}.sha256")),
        format!("{digest}  {name}\n"),
    )
    .unwrap();
    fs::write(root.path().join("latest.json"), serde_json::json!({"tag_name":"v0.2.1","draft":false,"prerelease":false,"assets":[{"name":name},{"name":format!("{name}.sha256")}]}).to_string()).unwrap();
    fake_tool(
        &bin,
        "curl",
        r#"
url=''; output=''
while [ "$#" -gt 0 ]; do
 case "$1" in --output|-o) shift; output=$1 ;; https://*) url=$1 ;; esac
 shift
done
printf '%s\n' "$url" >> "$HOME/release-requests.log"
case "$url" in */releases/latest|*/releases/tags/*) cat "$HOME/latest.json" ;; *) cp "$HOME/${url##*/}" "$output" ;; esac
"#,
    );
    let mut updater = command(root.path(), &bin);
    updater.arg("update-self");
    if pair == Some("foreign-companion") {
        let existing = std::env::var_os("PATH").unwrap_or_default();
        let dirs = [bin.clone(), companion_path.parent().unwrap().to_path_buf()];
        updater.env(
            "PATH",
            std::env::join_paths(dirs.into_iter().chain(std::env::split_paths(&existing))).unwrap(),
        );
    }
    if let Some(tag) = requested_tag {
        updater.args(["--tag", tag]);
    }
    if let Some(binding) = binding {
        let archive_hash = if binding == "archive-mismatch" {
            "0".repeat(64)
        } else {
            format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()))
        };
        let binary_hash = if binding == "binary-mismatch" {
            "0".repeat(64)
        } else {
            format!(
                "{:x}",
                Sha256::digest(fs::read(stage.join("caboodle")).unwrap())
            )
        };
        updater.args([
            "--archive-sha256",
            &archive_hash,
            "--binary-sha256",
            &binary_hash,
        ]);
        if binding != "verified" {
            let expected = if binding == "archive-mismatch" {
                "release archive differs from pre-install artifact evidence"
            } else {
                "installer candidate differs from pre-install artifact evidence"
            };
            updater
                .assert()
                .failure()
                .stderr(predicate::str::contains(expected));
            assert_eq!(fs::read(bin.join("caboodle")).unwrap(), before);
            assert!(!root.path().join(".caboodle/state.json").exists());
            assert!(!root.path().join(".caboodle/release-backups").exists());
            assert!(!root.path().join("candidate-executed").exists());
            return;
        }
    }
    if let Some(mode) = pair {
        if mode != "success" && mode != "foreign-companion" {
            updater.assert().failure();
            assert_eq!(fs::read(bin.join("caboodle")).unwrap(), before, "{mode}");
            assert_eq!(
                fs::read(bin.join("tambo")).unwrap(),
                companion_before.clone().unwrap(),
                "{mode}"
            );
            assert!(!root.path().join(".caboodle/state.json").exists(), "{mode}");
            assert!(
                !root
                    .path()
                    .join(".caboodle/state.release-pending.json")
                    .exists(),
                "{mode}"
            );
            return;
        }
    }
    if requested_tag == Some("v0.2.2") {
        updater.assert().failure().stderr(predicate::str::contains(
            "published metadata tag differs from requested installer release",
        ));
        assert_eq!(fs::read(bin.join("caboodle")).unwrap(), before);
        assert!(!root.path().join(".caboodle/state.json").exists());
        assert!(!root.path().join(".caboodle/release-backups").exists());
        return;
    }
    if bad_checksum {
        updater
            .assert()
            .failure()
            .stderr(predicate::str::contains("SHA256 mismatch"));
        assert_eq!(fs::read(bin.join("caboodle")).unwrap(), before);
        assert!(!root.path().join(".caboodle/state.json").exists());
        return;
    }
    let repair_line = if repair_fails {
        "tambo: note: post-install repair failed"
    } else {
        "tambo: post-install repair: qp ok"
    };
    updater
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "caboodle: installed and verified v0.2.1",
        ))
        .stdout(predicate::str::contains(repair_line));
    if requested_tag.is_some() {
        let requests = fs::read_to_string(root.path().join("release-requests.log")).unwrap();
        assert!(requests.contains("/releases/tags/v0.2.1"));
        assert!(!requests.contains("/releases/latest"));
    }
    assert!(fs::read_to_string(root.path().join(".caboodle/state.json"))
        .unwrap()
        .contains("caboodle 0.2.1"));
    if pair == Some("foreign-companion") {
        assert_eq!(
            fs::read(&companion_path).unwrap(),
            companion_before.unwrap()
        );
        let state: serde_json::Value =
            serde_json::from_slice(&fs::read(root.path().join(".caboodle/state.json")).unwrap())
                .unwrap();
        assert!(state["tools"]["tambo"].is_null());
    }
    if pair == Some("success") {
        let observed = String::from_utf8(
            std::process::Command::new(bin.join("tambo"))
                .arg("--version")
                .env("HOME", root.path())
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        let primary = String::from_utf8(
            std::process::Command::new(bin.join("caboodle"))
                .arg("--version")
                .env("HOME", root.path())
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        println!(
            "paired readback: primary={} companion={}",
            primary.trim(),
            observed.trim()
        );
        assert_eq!(observed.trim(), "tambo 0.2.1");
        let state: serde_json::Value =
            serde_json::from_slice(&fs::read(root.path().join(".caboodle/state.json")).unwrap())
                .unwrap();
        assert_eq!(state["tools"]["tambo"]["verified"], true);
        assert!(!root
            .path()
            .join(".caboodle/state.release-pending.json")
            .exists());
    }
    let backup = fs::read_dir(root.path().join(".caboodle/release-backups/caboodle"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(fs::read(backup).unwrap(), before);
    assert!(root.path().join("candidate-executed").exists());
    // aegis-61f: the NEW binary runs its own repairs once, and a failing repair
    // is reported without undoing the verified swap above.
    assert_eq!(
        fs::read_to_string(root.path().join("post-install.log")).unwrap(),
        "post-install-repair\n"
    );
}

#[test]
#[cfg(unix)]
fn installer_artifact_binding_requires_exact_tag_and_both_valid_hashes() {
    let root = tempfile::tempdir().unwrap();
    for arguments in [
        vec!["--archive-sha256", "invalid"],
        vec!["--tag", "v0.2.1", "--binary-sha256", "invalid"],
        vec![
            "--tag",
            "v0.2.1",
            "--archive-sha256",
            "invalid",
            "--binary-sha256",
            "invalid",
        ],
    ] {
        Command::cargo_bin("caboodle")
            .unwrap()
            .current_dir(root.path())
            .env_clear()
            .env("HOME", root.path())
            .env("PATH", root.path())
            .arg("update-self")
            .args(arguments)
            .assert()
            .failure();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
}

#[test]
fn doctor_reports_blockers_without_changing_anything() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let empty = root.path().join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    Command::cargo_bin("caboodle")
        .unwrap()
        .current_dir(root.path())
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &empty)
        .arg("doctor")
        .assert()
        .failure()
        .stdout(predicate::str::contains("no plan at caboodle-plan.toml"))
        .stdout(predicate::str::contains("FAIL install directory"))
        .stdout(predicate::str::contains("FAIL prerequisite curl"))
        .stdout(predicate::str::contains(
            "FAIL prerequisite go: not on PATH, needed by desire-path",
        ))
        .stdout(predicate::str::contains("blockers"));
    assert!(!home.exists(), "doctor must not create install directories");
    assert_eq!(
        fs::read_dir(root.path()).unwrap().count(),
        1,
        "doctor must not write plan or state files"
    );
}

#[test]
fn missing_plan_points_at_the_interview() {
    let root = tempfile::tempdir().unwrap();
    Command::cargo_bin("caboodle")
        .unwrap()
        .current_dir(root.path())
        .arg("install")
        .assert()
        .failure()
        .stderr(predicate::str::contains("tambo init --guided"));
}

/// aegis-70qlhs: a stale copy earlier on PATH must turn verify RED even when
/// the managed copy in `$CARGO_HOME/bin` is current. Versions are read from
/// the managed copy, so without this check verify reported the tool current
/// while the shell ran something else. A different file with the same version
/// is only a note.
#[test]
fn verify_refuses_a_stale_binary_that_shadows_the_managed_copy() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let managed_dir = root.path().join("cargo-home").join("bin");
    fs::create_dir_all(&managed_dir).unwrap();
    let managed = managed_dir.join("yupana");
    fs::copy(bin.join("yupana"), &managed).unwrap();

    command(root.path(), &bin)
        .args(["plan", "--profile", "code-intel"])
        .assert()
        .success();
    // Same build at two paths: verified, with a note naming both.
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains("yupana: verified"))
        .stdout(predicate::str::contains("both report the same version"));

    // The PATH copy goes stale; the managed copy stays current.
    fake_tool(
        &bin,
        "yupana",
        &format!(
            "if [ \"${{1:-}}\" = --version ]; then echo 'yupana 0.6.4'; exit 0; fi\nexec {} \"$@\"",
            managed.display()
        ),
    );
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("yupana is SHADOWED"))
        .stderr(predicate::str::contains("yupana 0.6.4"))
        .stderr(predicate::str::contains(managed.display().to_string()));
}

#[test]
fn project_settings_delegates_to_rig_without_an_install_plan() {
    let root = tempfile::tempdir().unwrap();
    fake_tool(
        root.path(),
        "st",
        r#"
printf '%s\n' "$@" > st-args
printf '%s\n' '{"version":1,"owner":"shantytown","agents":[{"name":"ada","harness":"claude","servers":["bobbin","yupana","forgejo","homelab"]}]}'
"#,
    );
    command(root.path(), root.path())
        .args([
            "project-settings",
            "--root",
            "rig with spaces",
            "--agent",
            "ada",
            "--registry",
            "quipu",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("registered: ada (4 MCP servers"));
    assert_eq!(
        fs::read_to_string(root.path().join("st-args")).unwrap(),
        "--root\nrig with spaces\n--registry\nquipu\nops\nprovision\n--json\n--\nada\n"
    );
    assert!(!root.path().join("caboodle-plan.toml").exists());
    assert!(!root.path().join("caboodle-settings").exists());
}

#[test]
fn project_settings_preserves_owner_refusal() {
    let root = tempfile::tempdir().unwrap();
    fake_tool(
        root.path(),
        "st",
        "echo 'no crew on this rig yet - run st fleet init / st agent new first' >&2\nexit 1",
    );
    command(root.path(), root.path())
        .arg("project-settings")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no crew on this rig yet"))
        .stdout(predicate::str::contains("registered:").not());
}

#[test]
fn project_settings_rejects_empty_or_invalid_success_receipts() {
    for receipt in [
        "not-json-secret-marker",
        r#"{"version":1,"owner":"shantytown","agents":[{"name":"ada","servers":["bobbin"]},{"name":"bad","servers":[]}]}"#,
        r#"{"version":1,"owner":"shantytown","agents":[]}"#,
        r#"{"version":2,"owner":"shantytown","agents":[{"name":"ada","servers":["bobbin"]}]}"#,
        r#"{"version":1,"owner":"other","agents":[{"name":"ada","servers":["bobbin"]}]}"#,
        r#"{"version":1,"owner":"shantytown","agents":[{"name":"ada","servers":[]}]}"#,
    ] {
        let root = tempfile::tempdir().unwrap();
        fake_tool(root.path(), "st", &format!("printf '%s\\n' '{receipt}'"));
        command(root.path(), root.path())
            .arg("project-settings")
            .assert()
            .failure()
            .stdout(predicate::str::contains("registered:").not())
            .stderr(predicate::str::contains("secret-marker").not());
    }
}

#[test]
fn install_continues_after_failure_invalidates_old_proof_and_resumes() {
    let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), true);
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success();
    fake_tool(&bin, "quipu", "echo 'broken quipu' >&2; exit 1");
    fake_tool(&bin, "curl", "echo 'artifact unavailable' >&2; exit 22");
    let config = root.path().join(".config/bobbin/config.toml");
    fs::write(&config, "# unchanged after partial apply\n").unwrap();
    command(root.path(), &bin)
        .args(["install"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("bobbin: applied"))
        .stdout(predicate::str::contains(": verified").not())
        .stderr(predicate::str::contains("1 tool(s) failed to apply"))
        .stderr(predicate::str::contains("artifact unavailable"));
    let state: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.path().join(".caboodle/state.json")).unwrap(),
    )
    .unwrap();
    assert!(state["tools"].get("quipu").is_none());
    assert_eq!(state["tools"]["bobbin"]["applied"], true);
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        "# unchanged after partial apply\n"
    );
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu: verified"))
        .stdout(predicate::str::contains("bobbin: verified"));
}

#[test]
fn apply_reports_all_version_failures_and_still_applies_later_tools() {
    let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), true);
    fake_tool(&bin, "quipu", "echo 'broken quipu' >&2; exit 1");
    fs::write(root.path().join("camayoc/REVISION"), "").unwrap();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("bobbin: applied"))
        .stderr(predicate::str::contains("2 tool(s) failed to apply"))
        .stderr(predicate::str::contains("quipu version read-back"))
        .stderr(predicate::str::contains("camayoc version read-back"));
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn retrying_release_fixture(root: &Path, bin: &Path, bad_checksum: bool) {
    release_fixture(root, bin, false, bad_checksum);
    fs::rename(bin.join("curl"), bin.join("curl.fixture")).unwrap();
    fake_tool(
        bin,
        "curl",
        r#"
url=''; out=''; previous=''
for arg do
  if [ "$previous" = --output ]; then out=$arg; fi
  case "$arg" in https://*) url=$arg ;; esac
  previous=$arg
done
if [ -n "$out" ]; then
  case "$*" in *'--connect-timeout 10 --max-time 120'*) ;; *) exit 99 ;; esac
  asset=${url##*/}
  printf '%s\n' "$asset" >> "$HOME/fetches"
  case "$asset" in
    *"$FAKE_RETRY_ASSET"*)
      count=0
      [ ! -f "$HOME/attempts" ] || count=$(cat "$HOME/attempts")
      count=$((count + 1))
      printf '%s' "$count" > "$HOME/attempts"
      if [ "$count" -le "$FAKE_RETRY_FAILURES" ]; then
        # A partial body from the failed transfer must never reach unpacking.
        printf '%s' 'partial error response' > "$out"
        printf '%s' "$FAKE_RETRY_HTTP"
        echo 'fixture fetch failure' >&2
        exit "$FAKE_RETRY_CODE"
      fi
      ;;
  esac
fi
exec "$HOME/bin/curl.fixture" "$@"
"#,
    );
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn release_download_recovers_visibly_from_server_and_transport_errors() {
    for (code, http, asset) in [
        (22, "500", ".tar.gz"),
        (22, "504", "SHA256SUMS.txt"),
        (7, "000", ".tar.gz"),
        (18, "200", ".tar.gz"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        retrying_release_fixture(root.path(), &bin, false);
        command(root.path(), &bin)
            .env("FAKE_RETRY_ASSET", asset)
            .env("FAKE_RETRY_CODE", code.to_string())
            .env("FAKE_RETRY_HTTP", http)
            .env("FAKE_RETRY_FAILURES", "1")
            .args(["update-release", "--tool", "bobbin"])
            .assert()
            .success()
            .stderr(
                predicate::str::contains("attempt 1/3")
                    .and(predicate::str::contains("retrying in 1s"))
                    .and(predicate::str::contains("succeeded on attempt 2/3")),
            )
            .stdout(predicate::str::contains(
                p("installed and verified v@BOBBIN_NEXT@").as_str(),
            ));
        assert_eq!(
            fs::read_to_string(root.path().join("attempts")).unwrap(),
            "2"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("fetches"))
                .unwrap()
                .lines()
                .count(),
            3
        );
    }
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn release_download_exhaustion_and_terminal_errors_preserve_installed_binary() {
    for (code, http, attempts, message) in [
        (22, "503", "3", "retry limit exhausted"),
        (28, "000", "3", "retry limit exhausted"),
        (22, "404", "1", "terminal failure"),
        (22, "403", "1", "terminal failure"),
        (60, "000", "1", "terminal failure"),
        (23, "200", "1", "terminal failure"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        retrying_release_fixture(root.path(), &bin, false);
        let before = fs::read(bin.join("bobbin")).unwrap();
        let result = command(root.path(), &bin)
            .env("FAKE_RETRY_ASSET", ".tar.gz")
            .env("FAKE_RETRY_CODE", code.to_string())
            .env("FAKE_RETRY_HTTP", http)
            .env("FAKE_RETRY_FAILURES", "9")
            .args(["update-release", "--tool", "bobbin"])
            .assert()
            .failure()
            .stderr(
                predicate::str::contains(message)
                    .and(predicate::str::contains("fixture fetch failure")),
            );
        if attempts == "1" {
            result.stderr(predicate::str::contains("retrying").not());
        } else {
            result.stderr(predicate::str::contains("retrying in 2s"));
        }
        assert_eq!(
            fs::read_to_string(root.path().join("attempts")).unwrap(),
            attempts
        );
        assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
        assert!(!root.path().join(".caboodle/state.json").exists());
    }
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn release_download_recovery_never_retries_a_checksum_mismatch() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    retrying_release_fixture(root.path(), &bin, true);
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .env("FAKE_RETRY_ASSET", "SHA256SUMS.txt")
        .env("FAKE_RETRY_CODE", "22")
        .env("FAKE_RETRY_HTTP", "504")
        .env("FAKE_RETRY_FAILURES", "1")
        .args(["update-release", "--tool", "bobbin"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("succeeded on attempt 2/3")
                .and(predicate::str::contains("SHA256 mismatch")),
        );
    assert_eq!(
        fs::read_to_string(root.path().join("fetches"))
            .unwrap()
            .lines()
            .count(),
        3
    );
    assert_eq!(
        fs::read_to_string(root.path().join("attempts")).unwrap(),
        "2"
    );
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
    assert!(!root.path().join(".caboodle/state.json").exists());
}

/// aegis-nvw6ye: Quipu MCP writes must carry a bearer supplied by a
/// headersHelper, never a secret stored in the Claude configuration.
fn quipu_mcp_fixture(root: &Path, bin: &Path) {
    install_fakes(root, bin);
    fs::rename(bin.join("curl"), bin.join("curl.fixture")).unwrap();
    fake_tool(
        bin,
        "curl",
        r#"
case "$*" in *"/mcp"*) ;; *) exec "$(dirname "$0")/curl.fixture" "$@" ;; esac
out=''; config=''; previous=''
for arg do
  if [ "$previous" = --output ]; then out=$arg; fi
  if [ "$previous" = --config ]; then config=$arg; fi
  previous=$arg
done
refused='data: {"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"error\":\"unauthorized\",\"reason\":\"missing_or_invalid_bearer_token\"}"}],"isError":true}}'
parsed='data: {"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"error\":\"RDF parse error: fixture\"}"}],"isError":true}}'
if [ "${FAKE_MCP_OPEN:-}" = 1 ]; then printf '%s\n' "$parsed" > "$out"
elif [ -n "$config" ] && grep -q 'Bearer good-token"' "$config"; then printf '%s\n' "$parsed" > "$out"
else printf '%s\n' "$refused" > "$out"; fi
"#,
    );
    fake_tool(
        bin,
        "claude",
        r#"
printf '%s\n' "$*" >> "$HOME/claude.log"
if [ "$1 $2" = "mcp add-json" ]; then
  if [ "${FAKE_CLAUDE_ADD_FAIL:-}" = all ]; then echo 'add refused' >&2; exit 1; fi
  case "$4" in *headersHelper*) if [ "${FAKE_CLAUDE_ADD_FAIL:-}" = 1 ]; then echo 'add refused' >&2; exit 1; fi ;; esac
  printf '{"mcpServers":{"%s":%s}}\n' "$3" "$4" > "$HOME/.claude.json"; exit 0
fi
if [ "$1 $2" = "mcp remove" ]; then printf '{"mcpServers":{}}\n' > "$HOME/.claude.json"; exit 0; fi
exit 2
"#,
    );
    fs::create_dir_all(root.join(".config/quipu")).unwrap();
}

#[test]
fn quipu_mcp_install_provisions_a_headers_helper_and_verify_proves_the_write() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    // The Mac's broken state: a direct entry with no headersHelper.
    fs::write(
        root.path().join(".claude.json"),
        r#"{"mcpServers":{"quipu":{"type":"http","url":"http://quipu.example/mcp"}}}"#,
    )
    .unwrap();

    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains("[quipu_mcp]"), "{plan}");

    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("had no headersHelper"))
        .stdout(predicate::str::contains(
            "quipu mcp: authenticated MCP write reached",
        ));

    let helper = root.path().join(".local/bin/quipu-mcp-headers");
    let mode = fs::metadata(&helper).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.path().join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(
        config["mcpServers"]["quipu"]["url"],
        "http://quipu.example/mcp"
    );
    assert_eq!(
        config["mcpServers"]["quipu"]["headersHelper"],
        helper.to_str().unwrap()
    );
    // The secret is in neither file.
    for path in [
        &helper,
        &root.path().join(".claude.json"),
        &root.path().join("caboodle-plan.toml"),
    ] {
        assert!(
            !fs::read_to_string(path).unwrap().contains("good-token"),
            "{}",
            path.display()
        );
    }

    // Idempotent: a second apply registers nothing.
    let adds = |root: &Path| {
        fs::read_to_string(root.join("claude.log"))
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("mcp add-json"))
            .count()
    };
    assert_eq!(adds(root.path()), 1);
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu mcp: already provisioned"));
    assert_eq!(adds(root.path()), 1);
}

#[test]
fn quipu_mcp_verify_fails_when_the_headers_helper_is_removed() {
    // The bead's success metric: verify must go red, not stay green, when the
    // entry reverts to a bare URL.
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success();
    fs::write(
        root.path().join(".claude.json"),
        r#"{"mcpServers":{"quipu":{"type":"http","url":"http://quipu.example/mcp"}}}"#,
    )
    .unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "FAIL: the user-scope quipu MCP entry has no headersHelper",
        ));

    // A shadowing local-scope entry without the helper is also red.
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();
    let mut config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.path().join(".claude.json")).unwrap())
            .unwrap();
    config["projects"] = serde_json::json!({"/work": {"mcpServers": {"quipu": {"type": "http", "url": "http://quipu.example/mcp"}}}});
    fs::write(root.path().join(".claude.json"), config.to_string()).unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "local scope for /work has no headersHelper",
        ));
}

#[test]
fn quipu_mcp_verify_fails_on_a_refused_token_and_is_unknown_without_a_control() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();

    fs::remove_file(root.path().join(".config/quipu/token")).unwrap();
    fs::write(root.path().join(".config/quipu/token"), "wrong-token\n").unwrap();
    fs::set_permissions(
        root.path().join(".config/quipu/token"),
        fs::Permissions::from_mode(0o400),
    )
    .unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Quipu credential rejected"));

    fs::remove_file(root.path().join(".config/quipu/token")).unwrap();
    fs::write(root.path().join(".config/quipu/token"), "good-token\n").unwrap();
    fs::set_permissions(
        root.path().join(".config/quipu/token"),
        fs::Permissions::from_mode(0o400),
    )
    .unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .env("FAKE_MCP_OPEN", "1")
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("UNKNOWN:").and(predicate::str::contains("NO credential")),
        );

    fs::remove_file(root.path().join(".config/quipu/token")).unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "missing canonical Quipu credential",
        ));
}

#[test]
fn quipu_mcp_plan_refuses_credentials_in_the_url() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    for bad in [
        "http://user:secret@quipu.example",
        "quipu.example",
        "http://quipu.example/mcp?token=x",
    ] {
        command(root.path(), &bin)
            .args(["plan", "--profile", "retrieval", "--quipu-mcp-url", bad])
            .assert()
            .failure();
    }
}

#[test]
fn quipu_mcp_restores_the_previous_entry_when_the_add_fails() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    let bare = r#"{"type":"http","url":"http://quipu.example/mcp"}"#;
    fs::write(
        root.path().join(".claude.json"),
        format!(r#"{{"mcpServers":{{"quipu":{bare}}}}}"#),
    )
    .unwrap();
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .env("FAKE_CLAUDE_ADD_FAIL", "1")
        .assert()
        .failure()
        .stderr(predicate::str::contains("the previous entry was restored"));
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.path().join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(
        config["mcpServers"]["quipu"],
        serde_json::from_str::<serde_json::Value>(bare).unwrap()
    );
}

#[test]
fn quipu_mcp_bakes_the_planned_token_file_with_canonical_installation() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    // This host retains an explicit token override in addition to the required
    // canonical installation. Neither path stores a credential in the plan.
    let host_file = root.path().join("host-convention/quipu_token");
    fs::create_dir_all(host_file.parent().unwrap()).unwrap();
    fs::write(&host_file, "good-token\n").unwrap();

    // Taken from QUIPU_AUTH_TOKEN_FILE at plan time, visible in the plan.
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .env("QUIPU_AUTH_TOKEN_FILE", &host_file)
        .assert()
        .success();
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains(host_file.to_str().unwrap()), "{plan}");
    // Claude Code's environment has no token variable: the baked default works.
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "quipu mcp: authenticated MCP write reached",
        ))
        .stdout(predicate::str::contains("WARNING").not());
    let helper = fs::read_to_string(root.path().join(".local/bin/quipu-mcp-headers")).unwrap();
    assert!(helper.contains(host_file.to_str().unwrap()) && !helper.contains("good-token"));

    // A plan without the baked path also passes: the canonical installation
    // gives Claude a token even when it does not inherit this shell's override.
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["verify"])
        .env("QUIPU_AUTH_TOKEN_FILE", &host_file)
        .assert()
        .success()
        .stdout(predicate::str::contains("WARNING").not());
}

#[test]
fn quipu_mcp_errors_never_print_a_static_bearer() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    quipu_mcp_fixture(root.path(), &bin);
    let secret = "static-s3cr3t";
    let hand_made = format!(
        r#"{{"mcpServers":{{"quipu":{{"type":"http","url":"http://quipu.example/mcp","headers":{{"Authorization":"Bearer {secret}"}}}}}}}}"#
    );
    command(root.path(), &bin)
        .args([
            "plan",
            "--profile",
            "retrieval",
            "--quipu-mcp-url",
            "http://quipu.example",
        ])
        .assert()
        .success();

    // Both the planned add and the restore fail: the error names the entry.
    fs::write(root.path().join(".claude.json"), &hand_made).unwrap();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .env("FAKE_CLAUDE_ADD_FAIL", "all")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "restoring the previous entry failed",
        ))
        .stderr(predicate::str::contains("<redacted>"))
        .stderr(predicate::str::contains(secret).not());

    // verify's "differs" message shows the found entry.
    let differs = format!(
        r#"{{"mcpServers":{{"quipu":{{"type":"http","url":"http://quipu.example/mcp","headersHelper":"/elsewhere","headers":{{"Authorization":"Bearer {secret}"}}}}}}}}"#
    );
    fs::write(root.path().join(".claude.json"), differs).unwrap();
    command(root.path(), &bin)
        .args(["verify"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("differs from the plan"))
        .stderr(predicate::str::contains(secret).not());
}

#[test]
fn doctor_warns_when_path_runs_a_different_caboodle() {
    // aegis-nvw6ye.1: an older copy earlier on PATH answered plain `caboodle`.
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "caboodle", "echo 'caboodle 0.2.2 (stale0000000)'");
    command(root.path(), &bin)
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("warn caboodle on PATH: PATH runs"))
        .stdout(predicate::str::contains("caboodle 0.2.2 (stale0000000)"));

    // The same build on PATH is fine.
    let real = assert_cmd::cargo::cargo_bin("caboodle");
    fs::remove_file(bin.join("caboodle")).unwrap();
    std::os::unix::fs::symlink(&real, bin.join("caboodle")).unwrap();
    command(root.path(), &bin)
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("caboodle on PATH").not());
}

#[test]
fn version_names_the_commit() {
    let out = Command::cargo_bin("caboodle")
        .unwrap()
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let (_, rest) = text
        .trim()
        .split_once(" (")
        .expect("version carries a commit");
    assert!(rest.ends_with(')') && rest.len() > 1, "{text}");
}

/// The fixture member's program, extracted from the committed, digest-pinned
/// release tarball, onto `bin`.
#[cfg(feature = "fixture-members")]
fn install_fixture_member(bin: &Path) {
    let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/releases/fixture-demo-v0.1.0-x86_64-unknown-linux-gnu.tar.gz");
    let unpack = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(unpack.path())
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::copy(
        unpack.path().join("fixture-demo-0.1.0/fixture-demo"),
        bin.join("fixture-demo"),
    )
    .unwrap();
}

/// aegis-z1u9s0: apply must not report a member applied while an older copy
/// of the SAME member earlier on PATH is what the shell runs. A member's
/// version is read from the managed copy, so apply printed "converged" and
/// exited 0 while a plain `sd` still ran the previous release (measured on the
/// Mac). Identity checks pass a stale copy of the same program; only verify
/// compared what PATH runs, and apply is the step that says done.
#[cfg(feature = "fixture-members")]
#[test]
fn apply_refuses_a_stale_member_copy_that_shadows_the_managed_install() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let managed_dir = root.path().join("cargo-home").join("bin");
    fs::create_dir_all(&managed_dir).unwrap();
    let managed = managed_dir.join("fixture-demo");
    fs::rename(bin.join("fixture-demo"), &managed).unwrap();

    command(root.path(), &bin)
        .args(["plan", "--profile", "everything"])
        .assert()
        .success();
    // Control: no other copy on PATH, and apply succeeds.
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("fixture-demo: applied"));

    // An older copy of the same member, earlier on PATH: same identity, other version.
    fake_tool(
        &bin,
        "fixture-demo",
        &format!(
            "if [ \"${{1:-}}\" = --version ]; then echo 'fixture-demo 0.0.9'; exit 0; fi\nexec {} \"$@\"",
            managed.display()
        ),
    );
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("fixture-demo: applied").not())
        .stderr(predicate::str::contains("fixture-demo is SHADOWED"))
        .stderr(predicate::str::contains("fixture-demo 0.0.9"))
        .stderr(predicate::str::contains(managed.display().to_string()));
}

#[test]
fn apply_registers_exactly_the_hook_bundles_of_the_plans_tools() {
    // aegis-u1ybxo scope (a): apply registers each shipped bundle whose tool the
    // plan installs, through st's generic `ops hooks register`, and no other.
    // Two hosts: a fresh one (the measured Mac) without the quipu session-capture
    // script, where quipu must NOT be registered, and a Gas Town host that has it.
    use std::os::unix::fs::PermissionsExt;
    for gas_town in [false, true] {
        let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), true);
        if gas_town {
            let hooks = root.path().join(".gt/hooks");
            fs::create_dir_all(&hooks).unwrap();
            let script = hooks.join("quipu-session-capture.sh");
            fs::write(&script, "#!/bin/sh\n").unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
        let out = command(root.path(), &bin)
            .args(["apply", "--skip-install"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let out = String::from_utf8(out).unwrap();
        let mut registered: Vec<String> = fs::read_to_string(bin.join("st-registered.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect();
        registered.sort();
        let in_plan: Vec<String> = ["bobbin", "desire-path", "quipu", "yupana"]
            .into_iter()
            .filter(|t| plan.contains(&format!("\"{t}\"")))
            .map(str::to_string)
            .collect();
        assert!(
            in_plan.contains(&"bobbin".to_string()) && in_plan.contains(&"quipu".to_string()),
            "control: the plan installs bobbin and quipu\n{plan}"
        );
        let mut expected: Vec<String> = in_plan
            .iter()
            .filter(|t| gas_town || t.as_str() != "quipu")
            .cloned()
            .collect();
        expected.sort();
        assert_eq!(
            registered, expected,
            "gas_town={gas_town}: registered exactly the plan's applicable bundles"
        );
        for name in &expected {
            assert!(
                out.contains(&format!("hook bundle {name}: installed")),
                "{out}"
            );
        }
        if !gas_town {
            assert!(
                out.contains("quipu: NOT registered on this host")
                    && out.contains("$HOME/.gt/hooks/quipu-session-capture.sh"),
                "the skip is named, not silent\n{out}"
            );
        }
    }
}

#[test]
fn verify_asserts_the_hook_bundles_without_a_crew_plan_and_before_the_tools() {
    // aegis-u1ybxo: apply registers the plan's bundles whenever st is present,
    // crew mode or not, so verify must assert them on the same terms. It used to
    // assert them only inside crew verification, which a plan without a crew
    // section never reaches, and only after every tool had verified, so on the
    // measured Mac a bobbin skew failed first and the bundles went unasserted.
    let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN@").as_str(), true);
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(!plan.contains("[crew]"), "control: no crew section\n{plan}");
    fs::remove_file(bin.join("st-versions.log")).unwrap();

    // Before apply registered anything: verify FAILS naming the bundle.
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("bobbin: not registered with st"));

    // After apply: verify asserts each applicable bundle.
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "hook bundle bobbin: configured in",
        ))
        .stdout(predicate::str::contains(
            "hook bundle quipu: not applicable on this host",
        ));

    // A skewed tool still fails verify, but the hooks verdict is printed first.
    fake_tool(
        &bin,
        "bobbin",
        "if [ \"${1:-}\" = --version ]; then echo 'bobbin 0.17.0'; exit 0; fi\nexit 101",
    );
    command(root.path(), &bin)
        .arg("verify")
        .assert()
        .failure()
        .stdout(predicate::str::contains(
            "hook bundle bobbin: configured in",
        ))
        .stderr(predicate::str::contains("VERSION SKEW"));
}

#[test]
fn live_credential_failure_invalidates_prior_verification_without_echoing_tokens() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success();
    let state_file = root.path().join(".caboodle/state.json");
    for (mode, message) in [
        ("missing", "missing canonical"),
        ("permissions", "mode 0400"),
        ("rejected", "credential rejected"),
        ("open", "control returned HTTP 200"),
    ] {
        let token = root.path().join(".config/quipu/token");
        if token.exists() {
            fs::remove_file(&token).unwrap();
        }
        if mode != "missing" {
            fs::write(
                &token,
                if mode == "rejected" {
                    "fixture-rejected-secret"
                } else {
                    "good-token"
                },
            )
            .unwrap();
            fs::set_permissions(
                &token,
                fs::Permissions::from_mode(if mode == "permissions" { 0o600 } else { 0o400 }),
            )
            .unwrap();
        }
        // Deliberately seed an old green record before every failure.
        let mut state: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&state_file).unwrap()).unwrap();
        state["tools"]["quipu"]["verified"] = serde_json::json!(true);
        fs::write(&state_file, state.to_string()).unwrap();
        let mut cmd = command(root.path(), &bin);
        cmd.arg("verify");
        if mode == "open" {
            cmd.env("FAKE_SHAPES_STATUS", "200");
        }
        cmd.assert()
            .failure()
            .stderr(predicate::str::contains(message))
            .stderr(predicate::str::contains("fixture-rejected-secret").not())
            .stdout(predicate::str::contains("quipu: verified").not());
        let state: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&state_file).unwrap()).unwrap();
        assert_eq!(state["tools"]["quipu"]["verified"], false);
    }
}

#[test]
fn missing_publication_contracts_refuse_without_network() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    for (tool, reason) in [
        ("camayoc", "no published checksummed release"),
        ("shantytown", "wheel without a checksum asset"),
    ] {
        command(root.path(), &bin)
            .args(["plan", "--profile", "kg"])
            .assert()
            .success();
        command(root.path(), &bin)
            .args(["update-release", "--tool", tool])
            .assert()
            .failure()
            .stderr(predicate::str::contains(reason));
    }
}

#[test]
fn issued_credential_provisioning_proves_acceptance_and_refuses_rotation() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let canonical = root.path().join(".config/quipu/token");
    fs::remove_file(&canonical).unwrap();
    let issued = root.path().join("issued");
    fs::write(&issued, "fixture-rejected-secret").unwrap();
    // A valid environment override must not hide a rejected issued file.
    command(root.path(), &bin)
        .args(["provision-quipu-token", "--from"])
        .arg(&issued)
        .args(["--server", "http://quipu.test"])
        .env("QUIPU_AUTH_TOKEN", "good-token")
        .assert()
        .failure()
        .stderr(predicate::str::contains("credential rejected"))
        .stderr(predicate::str::contains("fixture-rejected-secret").not());
    assert!(!canonical.exists());
    fs::write(&issued, "good-token\n").unwrap();
    command(root.path(), &bin)
        .args(["provision-quipu-token", "--from"])
        .arg(&issued)
        .args(["--server", "http://quipu.test"])
        .assert()
        .success();
    assert_eq!(fs::read_to_string(&canonical).unwrap(), "good-token");
    assert_eq!(
        fs::metadata(&canonical).unwrap().permissions().mode() & 0o777,
        0o400
    );
    assert_eq!(
        fs::metadata(canonical.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    command(root.path(), &bin)
        .args(["provision-quipu-token", "--from"])
        .arg(&issued)
        .args(["--server", "http://quipu.test"])
        .assert()
        .success();
    fs::remove_file(&canonical).unwrap();
    fs::write(&canonical, "existing-different-identity").unwrap();
    fs::set_permissions(&canonical, fs::Permissions::from_mode(0o400)).unwrap();
    command(root.path(), &bin)
        .args(["provision-quipu-token", "--from"])
        .arg(&issued)
        .args(["--server", "http://quipu.test"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("refusing to replace"));
    assert_eq!(
        fs::read_to_string(&canonical).unwrap(),
        "existing-different-identity"
    );
}

#[test]
fn credential_diagnostic_names_an_environment_override_without_echoing_it() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    command(root.path(), &bin)
        .arg("verify")
        .env("QUIPU_AUTH_TOKEN", "fixture-rejected-secret")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "source: QUIPU_AUTH_TOKEN (environment)",
        ))
        .stderr(predicate::str::contains("credential rejected"))
        .stderr(predicate::str::contains("fixture-rejected-secret").not());
    command(root.path(), &bin)
        .arg("verify")
        .env("QUIPU_AUTH_TOKEN", " \n ")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "source: default ~/.config/quipu/token",
        ));
}

#[test]
fn quipu_release_check_selects_reviewed_pair_without_download_or_swap() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("cargo-home/bin");
    fs::create_dir_all(&bin).unwrap();
    for binary in ["quipu", "quipu-server"] {
        fake_tool(
            &bin,
            binary,
            &format!("test \"$1\" = --version; echo '{binary} 0.11.1'"),
        );
    }
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "aarch64-unknown-linux-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let archive = format!("quipu-quipu-ai-v0.12.0-{target}.tar.gz");
    fs::write(root.path().join("metadata"),serde_json::json!({"tag_name":"quipu-ai-v0.12.0","draft":false,"prerelease":false,"assets":[{"name":archive},{"name":format!("{archive}.sha256") }]}).to_string()).unwrap();
    fake_tool(
        &bin,
        "curl",
        r#"
for arg do
  case "$arg" in https://api.github.com/repos/scbrown/quipu/releases/tags/quipu-ai-v0.12.0) cat "$HOME/metadata"; exit 0;; esac
done
echo 'unexpected download/network in check-only' >&2; exit 99
"#,
    );
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    let before = fs::read(bin.join("quipu")).unwrap();
    command(root.path(), &bin)
        .args(["update-release", "--tool", "quipu", "--check"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "checksum/functional proof not run",
        ));
    assert_eq!(fs::read(bin.join("quipu")).unwrap(), before);
    assert!(!root.path().join(".caboodle/release-backups").exists());
    assert!(!root.path().join(".caboodle/state.json").exists());
}

#[test]
fn current_quipu_update_repairs_alias_without_replacing_binaries() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fs::remove_file(bin.join("qp")).unwrap();
    let client = fs::read(bin.join("quipu")).unwrap();
    let server = fs::read(bin.join("quipu-server")).unwrap();
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    for _ in 0..2 {
        command(root.path(), &bin)
            .arg("update")
            .assert()
            .success()
            .stdout(predicate::str::contains("quipu: current"));
        assert_eq!(fs::read_link(bin.join("qp")).unwrap(), Path::new("quipu"));
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            fs::metadata(bin.join("qp")).unwrap().ino(),
            fs::metadata(bin.join("quipu")).unwrap().ino()
        );
        assert_eq!(fs::read(bin.join("quipu")).unwrap(), client);
        assert_eq!(fs::read(bin.join("quipu-server")).unwrap(), server);
    }
}

#[test]
fn skip_install_refuses_missing_alias_and_preserves_foreign_alias() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    fs::remove_file(bin.join("qp")).unwrap();
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .failure();
    assert!(fs::symlink_metadata(bin.join("qp")).is_err());
    fake_tool(&bin, "qp", "echo foreign-qp");
    let foreign = fs::read(bin.join("qp")).unwrap();
    command(root.path(), &bin)
        .arg("update")
        .assert()
        .failure()
        .stderr(predicate::str::contains("qp collision"));
    assert_eq!(fs::read(bin.join("qp")).unwrap(), foreign);
}

#[test]
fn update_self_refuses_an_apt_owned_binary_and_keeps_the_symlink() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let usr = root.path().join("usr-bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&usr).unwrap();
    let packaged = usr.join("caboodle");
    fs::write(&packaged, "#!/bin/sh\necho 'caboodle 0.0.1'\n").unwrap();
    fs::set_permissions(&packaged, fs::Permissions::from_mode(0o755)).unwrap();
    symlink(&packaged, bin.join("caboodle")).unwrap();
    let resolved = fs::canonicalize(&packaged).unwrap();
    for (owned, query) in [
        (
            true,
            format!(
                "#!/bin/sh\n[ \"$2\" = '{0}' ] && echo 'caboodle: {0}' && exit 0\nexit 1\n",
                resolved.display()
            ),
        ),
        (false, "#!/bin/sh\nexit 1\n".to_string()),
    ] {
        let fake = root.path().join("dpkg-query");
        fs::write(&fake, query).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let assert = Command::cargo_bin("caboodle")
            .unwrap()
            .current_dir(root.path())
            .env_clear()
            .env("HOME", root.path())
            .env("PATH", &bin)
            .env("CABOODLE_DPKG_QUERY", &fake)
            .args(["update-self", "--check"])
            .assert()
            .failure();
        let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
        assert_eq!(
            stderr.contains("managed by apt (package caboodle)"),
            owned,
            "{stderr}"
        );
        // The user path stays a symlink to the packaged binary, untouched.
        assert_eq!(fs::read_link(bin.join("caboodle")).unwrap(), packaged);
        assert_eq!(
            fs::read_to_string(&packaged).unwrap(),
            "#!/bin/sh\necho 'caboodle 0.0.1'\n"
        );
    }
}

#[test]
fn doctor_checks_the_tambo_entry_point_and_preserves_legacy_compatibility() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "tambo", "echo 'tambo 0.0.1 (stale0000000)'");
    command_named(root.path(), &bin, "tambo")
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("warn tambo on PATH: PATH runs"))
        .stdout(predicate::str::contains("tambo 0.0.1 (stale0000000)"));
    // Copy the owned candidate; do not put a stub behind a real executable link.
    // Copy then rename, and wait until the copy runs: on Linux a fork in another
    // test thread can still hold the copy's write fd, so the first exec fails with
    // ETXTBSY and doctor reports "version unreadable" (main 3e801421, run 46097724887).
    let staged = bin.join(".tambo.copy");
    fs::copy(assert_cmd::cargo::cargo_bin("tambo"), &staged).unwrap();
    fs::rename(&staged, bin.join("tambo")).unwrap();
    let runs = (0..50).any(|_| {
        let ok = std::process::Command::new(bin.join("tambo"))
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        ok
    });
    assert!(runs, "copied tambo never became executable");
    command_named(root.path(), &bin, "tambo")
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("warn tambo on PATH").not())
        .stdout(predicate::str::contains("ok   tambo on PATH"));
    command_named(root.path(), &bin, "tambo")
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("tambo "));
    command(root.path(), &bin)
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("caboodle "));
}

#[test]
#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
fn installer_self_update_keeps_both_commands_and_restores_the_pair_on_failure() {
    for mode in [
        "success",
        "foreign-companion",
        "mixed-installed",
        "mixed-candidate",
        "missing-companion",
        "failed-installed",
    ] {
        self_update_pair_fixture(false, Some("v0.2.1"), Some("verified"), false, Some(mode));
    }
}

/// aegis-vgu: a rejected credential must not hide the independent namespace
/// check. `/query` is a public read, so doctor still reports it; the write probe
/// needs the credential and is skipped rather than repeating the refusal.
#[test]
fn doctor_reports_namespace_after_a_rejected_credential() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    let token = root.path().join(".config/quipu/token");
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&token, "bad-token\n").unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o400)).unwrap();
    fake_tool(
        &bin,
        "curl",
        r#"
echo "$*" >> "$HOME/curl.log"
case "$*" in
  *"/health"*) exit 0 ;;
  *"/shapes"*) printf '401' ;;
  *"/query"*) echo '{"count":0,"rows":[]}' ;;
  *"/episode"*) printf '401' ;;
  *) exit 2 ;;
esac
"#,
    );

    command(root.path(), &bin)
        .arg("doctor")
        .assert()
        .failure()
        .stdout(predicate::str::contains("FAIL quipu credential"))
        .stdout(predicate::str::contains("warn quipu namespace"))
        .stdout(predicate::str::contains(
            "camayoc's ontology is NOT loaded here",
        ));
    let calls = fs::read_to_string(root.path().join("curl.log")).unwrap();
    assert!(
        calls.contains("/query"),
        "namespace check must still run: {calls}"
    );
    assert!(
        !calls.contains("/episode"),
        "write probe needs the credential: {calls}"
    );
}

#[test]
fn hung_brew_upgrade_is_killed_relinked_and_named() {
    // aegis-f0ne: on the Mac, `brew upgrade` unlinks the old keg and then hangs
    // in an `mdfind` that runs in its own process group. Tambo must bound the
    // step, kill that grandchild too, link the previous keg again and name the
    // member in a line the Mac consumer can parse.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
linked() { if [ -f "$HOME/linked" ]; then printf '"@BOBBIN+1@"'; else printf null; fi; }
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"linked_keg":%s,"versions":{"stable":"@BOBBIN+2@"},"installed":[{"version":"@BOBBIN+1@"}]}]}' "$(linked)"; exit 0;;
 "upgrade scbrown/tap/bobbin")
   rm -f "$HOME/linked"
   perl -e 'setpgrp(0,0); exec "sleep", "300"' &
   echo $! > "$HOME/mdfind.pid"
   wait; exit 0;;
 "link scbrown/tap/bobbin") touch "$HOME/linked"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fs::write(root.path().join("linked"), "").unwrap();
    fake_tool(root.path(), "brew", brew_body);
    let started = std::time::Instant::now();
    let output = command(root.path(), &bin)
        .env("CABOODLE_BREW", root.path().join("brew"))
        .env("TAMBO_BREW_STEP_TIMEOUT_SECS", "2")
        .arg("update")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(started.elapsed() < std::time::Duration::from_secs(60));
    let first = stderr
        .lines()
        .find(|line| line.starts_with("Error: "))
        .unwrap_or_default();
    // The elapsed seconds depend on the runner; the shape and member do not.
    assert!(
        first.starts_with("Error: bobbin brew delivery timed out after "),
        "{stderr}"
    );
    assert!(first.contains("s (killed "), "{stderr}");
    assert!(
        first.contains(p("relinked keg @BOBBIN+1@").as_str()),
        "{stderr}"
    );
    assert!(root.path().join("linked").exists(), "keg left unlinked");
    let log = fs::read_to_string(root.path().join("brew.log")).unwrap();
    assert!(log.contains("link scbrown/tap/bobbin"), "{log}");
    let orphan: i32 = fs::read_to_string(root.path().join("mdfind.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let alive = std::process::Command::new("kill")
        .args(["-0", &orphan.to_string()])
        .status()
        .unwrap()
        .success();
    assert!(!alive, "the own-group grandchild survived");
}

#[test]
fn current_but_unlinked_brew_keg_is_linked_again() {
    // aegis-f0ne review: the Mac kept bobbin's keg installed but unlinked after
    // an interrupted step, and a later `brew upgrade` preserved that. A current
    // keg that brew reports as `linked_keg: null` is linked, not left off PATH.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
linked() { if [ -f "$HOME/linked" ]; then printf '"@BOBBIN+2@"'; else printf null; fi; }
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"linked_keg":%s,"versions":{"stable":"@BOBBIN+2@"},"installed":[{"version":"@BOBBIN+2@"}]}]}' "$(linked)"; exit 0;;
 "link scbrown/tap/bobbin") touch "$HOME/linked"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    let fake = fs::read_to_string(bin.join("bobbin")).unwrap();
    fs::write(
        bin.join("bobbin"),
        fake.replace(
            p("echo 'bobbin @BOBBIN@';").as_str(),
            p("echo 'bobbin @BOBBIN+2@';").as_str(),
        ),
    )
    .unwrap();
    fake_tool(root.path(), "brew", brew_body);
    let output = command(root.path(), &bin)
        .env("CABOODLE_BREW", root.path().join("brew"))
        .arg("update")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(p("bobbin: keg was not linked; relinked keg @BOBBIN+2@").as_str()),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.path().join("linked").exists());
    let log = fs::read_to_string(root.path().join("brew.log")).unwrap();
    assert_eq!(
        log.lines()
            .filter(|l| *l == "link scbrown/tap/bobbin")
            .count(),
        1,
        "{log}"
    );
    assert!(!log.contains("upgrade scbrown/tap/bobbin"), "{log}");
}

#[test]
fn spent_brew_budget_caps_a_step_and_still_relinks() {
    // eph-review-07aef5: all ordinary brew steps share one budget, and the
    // link repair runs outside it. A 5s budget must cap a hung upgrade even
    // though the per-step bound is 120s, and the keg must still be linked.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
linked() { if [ -f "$HOME/linked" ]; then printf '"@BOBBIN+1@"'; else printf null; fi; }
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"linked_keg":%s,"versions":{"stable":"@BOBBIN+2@"},"installed":[{"version":"@BOBBIN+1@"}]}]}' "$(linked)"; exit 0;;
 "upgrade scbrown/tap/bobbin") rm -f "$HOME/linked"; exec sleep 300;;
 "link scbrown/tap/bobbin") touch "$HOME/linked"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fs::write(root.path().join("linked"), "").unwrap();
    fake_tool(root.path(), "brew", brew_body);
    let started = std::time::Instant::now();
    let output = command(root.path(), &bin)
        .env("CABOODLE_BREW", root.path().join("brew"))
        .env("TAMBO_BREW_STEP_TIMEOUT_SECS", "120")
        .env("TAMBO_BREW_BUDGET_SECS", "5")
        .arg("update")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    // Far under the 120s step bound: the budget, not the step, ended it.
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{stderr}"
    );
    let first = stderr
        .lines()
        .find(|line| line.starts_with("Error: "))
        .unwrap_or_default();
    assert!(
        first.starts_with("Error: bobbin brew delivery timed out after "),
        "{stderr}"
    );
    assert!(
        first.contains(p("relinked keg @BOBBIN+1@").as_str()),
        "{stderr}"
    );
    assert!(root.path().join("linked").exists(), "keg left unlinked");
}

#[test]
fn current_unlinked_keg_that_will_not_link_fails_the_member_by_name() {
    // eph-review-07aef5: a relink that fails must fail the member with its
    // reason, not continue to an opaque `bobbin init` ENOENT in verify.
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":false,"linked_keg":null,"versions":{"stable":"@BOBBIN+2@"},"installed":[{"version":"@BOBBIN+2@"}]}]}'; exit 0;;
 "link scbrown/tap/bobbin") echo "Error: Could not symlink bin/bobbin" >&2; exit 1;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fake_tool(root.path(), "brew", brew_body);
    let output = command(root.path(), &bin)
        .env("CABOODLE_BREW", root.path().join("brew"))
        .arg("update")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains(p("Error: bobbin brew keg is not linked: keg @BOBBIN+2@ is NOT linked; `brew link scbrown/tap/bobbin` failed").as_str()),
        "{stderr}"
    );
}

#[test]
fn brew_stable_refresh_preserves_pins_and_refuses_failed_delivery() {
    let brew_body = r#"echo "$*" >> "$HOME/brew.log"
case "$*" in
 "update --quiet")
   [ "$(cat "$HOME/scenario")" != refresh-fails ] || exit 1
   cp "$HOME/remote-stable" "$HOME/local-stable"; exit 0;;
 "info --json=v2 scbrown/tap/bobbin")
   [ "$(cat "$HOME/scenario")" != metadata-fails ] || exit 1
   printf '{"formulae":[{"full_name":"scbrown/tap/bobbin","tap":"scbrown/tap","pinned":%s,"versions":{"stable":"%s"},"installed":[{"version":"%s"}]}]}' "$(cat "$HOME/pinned")" "$(cat "$HOME/local-stable")" "$(cat "$HOME/brew-installed")"; exit 0;;
 "upgrade scbrown/tap/bobbin")
   [ "$(cat "$HOME/scenario")" != upgrade-fails ] || exit 1
   [ "$(cat "$HOME/scenario")" != unchanged-upgrade ] || exit 0
   cp "$HOME/local-stable" "$HOME/brew-installed"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2"#;
    for (scenario, installed, pinned, success, upgrade, message) in [
        (
            "stable",
            p("@BOBBIN+1@").as_str(),
            false,
            true,
            true,
            "delivered by brew",
        ),
        (
            "stable",
            p("@BOBBIN@").as_str(),
            false,
            true,
            true,
            "delivered by brew",
        ),
        (
            "stable",
            p("@BOBBIN+3@").as_str(),
            false,
            true,
            false,
            "ahead of stable channel; downgrade refused",
        ),
        (
            "stable",
            p("@BOBBIN+2@").as_str(),
            false,
            true,
            false,
            "current stable channel",
        ),
        (
            "stable",
            p("@BOBBIN+1@").as_str(),
            true,
            true,
            false,
            "pinned Homebrew formula; update skipped",
        ),
        (
            "refresh-fails",
            p("@BOBBIN+1@").as_str(),
            false,
            false,
            false,
            "brew update failed",
        ),
        (
            "metadata-fails",
            p("@BOBBIN+1@").as_str(),
            false,
            false,
            false,
            "brew channel read failed",
        ),
        (
            "upgrade-fails",
            p("@BOBBIN+1@").as_str(),
            false,
            false,
            true,
            "brew upgrade",
        ),
        (
            "unchanged-upgrade",
            p("@BOBBIN+1@").as_str(),
            false,
            false,
            true,
            "did not reach stable",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        command(root.path(), &bin)
            .args(["plan", "--profile", "retrieval"])
            .assert()
            .success();
        let fake = fs::read_to_string(bin.join("bobbin")).unwrap();
        fs::write(
            bin.join("bobbin"),
            fake.replace(
                p("echo 'bobbin @BOBBIN@';").as_str(),
                "printf 'bobbin %s\\n' \"$(cat \"$HOME/brew-installed\")\";",
            ),
        )
        .unwrap();
        for (name, value) in [
            ("scenario", scenario),
            ("brew-installed", installed),
            ("pinned", if pinned { "true" } else { "false" }),
            ("local-stable", p("@BOBBIN+1@").as_str()),
            ("remote-stable", p("@BOBBIN+2@").as_str()),
        ] {
            fs::write(root.path().join(name), value).unwrap();
        }
        fake_tool(root.path(), "brew", brew_body);
        let output = command(root.path(), &bin)
            .env("CABOODLE_BREW", root.path().join("brew"))
            .arg("update")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.status.success(),
            success,
            "{scenario}/{installed}/pin{pinned}: {text}"
        );
        assert!(
            text.contains(message),
            "{scenario}/{installed}/pin{pinned}: {text}"
        );
        let log = fs::read_to_string(root.path().join("brew.log")).unwrap();
        assert_eq!(log.lines().next(), Some("update --quiet"), "{log}");
        assert_eq!(
            log.lines().filter(|l| *l == "update --quiet").count(),
            1,
            "{log}"
        );
        assert_eq!(
            log.lines()
                .filter(|l| *l == "upgrade scbrown/tap/bobbin")
                .count(),
            usize::from(upgrade),
            "{log}"
        );
        assert!(
            !log.contains("unpin") && !log.contains("install scbrown/tap/bobbin"),
            "{log}"
        );
        let actual = fs::read_to_string(root.path().join("brew-installed")).unwrap();
        let upgraded = p("@BOBBIN+2@");
        assert_eq!(
            actual,
            if success && upgrade {
                upgraded.as_str()
            } else {
                installed
            }
        );
    }
}

#[test]
fn brew_quipu_reads_path_pair_instead_of_stale_cargo_pair() {
    for (version, server_version, succeeds) in [
        ("0.14.1", "0.14.1", true),
        ("0.13.0", "0.13.0", false),
        ("0.14.1", "0.13.0", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        fake_tool(&bin, "quipu", &format!("echo 'quipu {version}'"));
        fake_tool(
            &bin,
            "quipu-server",
            &format!("echo 'quipu-server {server_version}'"),
        );
        let cargo = root.path().join("cargo-home/bin");
        fs::create_dir_all(&cargo).unwrap();
        for name in ["quipu", "quipu-server"] {
            fake_tool(
                &cargo,
                name,
                &format!("echo used-stale-cargo >> \"$HOME/stale.log\"; echo '{name} 0.8.1'"),
            );
        }
        fake_tool(
            &bin,
            "brew",
            r#"
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/quipu")
 printf '{"formulae":[{"full_name":"scbrown/tap/quipu","tap":"scbrown/tap","pinned":false,"versions":{"stable":"0.14.1"},"installed":[{"version":"0.14.1"}]}]}'; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2
"#,
        );
        command(root.path(), &bin)
            .args(["plan", "--profile", "retrieval"])
            .assert()
            .success();
        fs::create_dir_all(root.path().join("camayoc")).unwrap();
        fs::write(
            root.path().join("camayoc/REVISION"),
            p("@CAMAYOC_REV@").as_str(),
        )
        .unwrap();
        let mut cmd = command(root.path(), &bin);
        cmd.env("CABOODLE_BREW", bin.join("brew")).arg("update");
        if succeeds {
            cmd.assert()
                .success()
                .stdout(predicate::str::contains("quipu: current stable channel"));
        } else {
            cmd.assert().failure().stderr(predicate::str::contains(
                "brew receipt and executable version disagree",
            ));
        }
        assert!(!root.path().join("stale.log").exists());
    }
}

#[test]
fn brew_quipu_installs_a_missing_path_pair_before_binding_it() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    // The missing-pair case must not discover a newer host installation on
    // the inherited PATH. Copy utilities rather than linking anything a fake
    // command could overwrite back into the real host.
    for tool in [
        "cp", "chmod", "ln", "touch", "cat", "mkdir", "rm", "sed", "grep", "head", "dirname",
    ] {
        let source = ["/bin", "/usr/bin"]
            .iter()
            .map(|directory| Path::new(directory).join(tool))
            .find(|path| path.is_file())
            .unwrap();
        fs::copy(source, bin.join(tool)).unwrap();
    }
    for (program, template) in [
        ("quipu", "client-template"),
        ("quipu-server", "server-template"),
    ] {
        let body = fs::read_to_string(bin.join(program))
            .unwrap()
            .replace(p("@QUIPU@").as_str(), "0.14.1");
        fs::write(bin.join(program), body).unwrap();
        fs::rename(bin.join(program), root.path().join(template)).unwrap();
    }
    if fs::symlink_metadata(bin.join("qp")).is_ok() {
        fs::remove_file(bin.join("qp")).unwrap();
    }
    fake_tool(&bin, "curl", "echo network-refused >&2; exit 97");
    fake_tool(
        &bin,
        "brew",
        r#"
echo "$*" >> "$HOME/brew.log"
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/quipu")
   rec=''; if [ -f "$HOME/quipu-installed" ]; then rec='{"version":"0.14.1"}'; fi
   printf '{"formulae":[{"full_name":"scbrown/tap/quipu","tap":"scbrown/tap","pinned":false,"versions":{"stable":"0.14.1"},"installed":[%s]}]}' "$rec"; exit 0;;
 "install scbrown/tap/quipu")
   cp "$HOME/client-template" "$HOME/bin/quipu"
   cp "$HOME/server-template" "$HOME/bin/quipu-server"
   chmod +x "$HOME/bin/quipu" "$HOME/bin/quipu-server"
   ln -s quipu "$HOME/bin/qp"
   touch "$HOME/quipu-installed"; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2
"#,
    );
    command(root.path(), &bin)
        .env("PATH", &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fs::create_dir_all(root.path().join("camayoc")).unwrap();
    fs::write(
        root.path().join("camayoc/REVISION"),
        p("@CAMAYOC_REV@").as_str(),
    )
    .unwrap();
    assert!(!bin.join("quipu").exists());
    assert!(!bin.join("quipu-server").exists());
    // This fixture deliberately removes Quipu. Do not discover an installed
    // host copy through the inherited PATH instead of exercising the missing pair.
    for utility in [
        "cp", "chmod", "ln", "touch", "cat", "rm", "mkdir", "dirname", "basename", "sed", "grep",
        "head", "sleep",
    ] {
        let source = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|directory| directory.join(utility))
            .find(|candidate| candidate.is_file())
            .unwrap_or_else(|| panic!("fixture utility is missing: {utility}"));
        fs::copy(source, bin.join(utility)).unwrap();
    }
    assert!(std::process::Command::new("quipu")
        .env("PATH", &bin)
        .output()
        .is_err());
    command(root.path(), &bin)
        .env("PATH", &bin)
        .env("CABOODLE_BREW", bin.join("brew"))
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "quipu: delivered by brew (scbrown/tap 0.14.1) and verified",
        ));
    assert!(bin.join("quipu").is_file());
    assert!(bin.join("quipu-server").is_file());
    assert!(root.path().join("quipu-installed").is_file());
    let calls = fs::read_to_string(root.path().join("brew.log")).unwrap();
    assert_eq!(
        calls
            .lines()
            .filter(|line| *line == "install scbrown/tap/quipu")
            .count(),
        1
    );
}

#[test]
fn brew_manifest_reads_path_member_instead_of_stale_managed_copy() {
    // Keep the fake tap at the reviewed member pin: this test exercises PATH
    // selection, not the older-tap fallback. A fixed tap version makes a member
    // bump accidentally turn the fresh-install case into that other lane.
    let member: toml::Value = toml::from_str(include_str!("../members/seeds.toml")).unwrap();
    let stable = member["version"].as_str().unwrap();
    for (path_version, identity, succeeds, fresh) in [
        (stable, true, true, false),
        (stable, true, true, true),
        ("0.0.0", true, false, false),
        (stable, false, false, false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root.path(), &bin);
        let cargo = root.path().join("cargo-home/bin");
        fs::create_dir_all(&cargo).unwrap();
        fake_tool(
            &cargo,
            "sd",
            "echo used-stale-cargo >> \"$HOME/stale.log\"; echo 'sd 0.2.0 (seeds)'",
        );
        fake_tool(
            &bin,
            "sd",
            &format!(
                "if [ \"$1\" = --help ]; then echo '{}'; else echo 'sd {path_version} (seeds)'; fi",
                if identity {
                    "seeds is the beads-compatible tracker"
                } else {
                    "foreign replacement"
                }
            ),
        );
        let seed = fs::read_to_string(bin.join("sd")).unwrap();
        let seed = seed.replace("else echo", "elif [ \"$1\" = create ]; then echo \"$2\" >> .sd-fake-seeds; elif [ \"$1\" = list ]; then cat .sd-fake-seeds 2>/dev/null || true; else echo");
        fs::write(bin.join("sd"), &seed).unwrap();
        fs::copy(bin.join("sd"), root.path().join("seed-template")).unwrap();
        if fresh {
            fs::remove_file(bin.join("sd")).unwrap();
        } else {
            fs::write(root.path().join("seed-installed"), "yes").unwrap();
        }
        fake_tool(
            &bin,
            "brew",
            r#"
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/seeds")
 rec=''; if [ -f "$HOME/seed-installed" ]; then rec=$(printf '{"version":"%s"}' "$FAKE_SEEDS_STABLE"); fi
 printf '{"formulae":[{"full_name":"scbrown/tap/seeds","tap":"scbrown/tap","pinned":false,"versions":{"stable":"%s"},"installed":[%s]}]}' "$FAKE_SEEDS_STABLE" "$rec"; exit 0;;
 "install scbrown/tap/seeds") cp "$HOME/seed-template" "$HOME/bin/sd"; chmod +x "$HOME/bin/sd"; touch "$HOME/seed-installed"; exit 0;;
 info*) echo '{"formulae":[]}'; exit 0;;
esac
exit 2
"#,
        );
        command(root.path(), &bin)
            .args(["plan", "--profile", "everything"])
            .assert()
            .success();
        let path = root.path().join("caboodle-plan.toml");
        let mut plan: toml::Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        plan["tools"] = toml::Value::Array(
            [
                "quipu",
                "camayoc",
                "bobbin",
                "yupana",
                "desire-path",
                "seeds",
            ]
            .iter()
            .map(|n| toml::Value::String(n.to_string()))
            .collect(),
        );
        fs::write(path, toml::to_string(&plan).unwrap()).unwrap();
        fs::create_dir_all(root.path().join("camayoc")).unwrap();
        fs::write(
            root.path().join("camayoc/REVISION"),
            p("@CAMAYOC_REV@").as_str(),
        )
        .unwrap();
        let mut cmd = command(root.path(), &bin);
        cmd.env("CABOODLE_BREW", bin.join("brew"))
            .env("FAKE_SEEDS_STABLE", stable)
            .arg("update");
        if succeeds {
            cmd.assert()
                .success()
                .stdout(predicate::str::contains(if fresh {
                    "seeds: delivered by brew"
                } else {
                    "seeds: current stable channel"
                }));
        } else {
            cmd.assert().failure();
        }
        assert!(!root.path().join("stale.log").exists());
    }
}

#[test]
fn quickstart_local_needs_no_server_or_issued_token_and_resumes() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fs::remove_file(root.path().join(".config/quipu/token")).unwrap();
    for args in [vec!["quickstart", "--skip-install"], vec!["verify"]] {
        command_named(root.path(), &bin, "tambo")
            .env_remove("QUIPU_SERVER")
            .args(args)
            .assert()
            .success()
            .stdout(predicate::str::contains("quipu: verified"))
            .stdout(predicate::str::contains("bobbin: verified"))
            .stdout(predicate::str::contains("quipu credential:").not());
    }
    command_named(root.path(), &bin, "tambo")
        .env_remove("QUIPU_SERVER")
        .env("CARGO_HOME", root.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("quipu credential").not())
        .stdout(predicate::str::contains("quipu server").not());
    assert!(!root.path().join(".config/quipu/token").exists());
    let plan = fs::read_to_string(root.path().join("caboodle-plan.toml")).unwrap();
    assert!(plan.contains(".caboodle/quipu.db"));
    // No installed live server is needed by embedded verification.
    assert!(!root.path().join(".quipu/server.pid").exists());
}

#[test]
fn remote_mcp_plan_requires_credential_even_without_server_environment() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    command(root.path(), &bin)
        .args(["install", "--skip-install"])
        .assert()
        .success();
    let file = root.path().join("caboodle-plan.toml");
    let mut plan = fs::read_to_string(&file).unwrap();
    plan.push_str("\n[quipu_mcp]\nurl = \"https://remote.example\"\n");
    fs::write(file, plan).unwrap();
    fs::remove_file(root.path().join(".config/quipu/token")).unwrap();
    command(root.path(), &bin)
        .env_remove("QUIPU_SERVER")
        .arg("verify")
        .assert()
        .failure()
        .stderr(predicate::str::contains("missing canonical"))
        .stdout(predicate::str::contains("quipu: verified").not());
}

#[test]
fn quickstart_wires_the_query_first_hooks_and_uninstall_restores_the_settings() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    let claude = root.path().join(".claude/settings.json");
    fs::create_dir_all(claude.parent().unwrap()).unwrap();
    let before = "{\n  \"model\": \"opus\"\n}\n";
    fs::write(&claude, before).unwrap();
    command_named(root.path(), &bin, "tambo")
        .env_remove("QUIPU_SERVER")
        .args(["quickstart", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "claude hooks: query-first hooks installed",
        ))
        .stdout(predicate::str::contains(
            "codex hooks: query-first hooks installed",
        ))
        .stdout(predicate::str::contains("asks you to review them"));
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&claude).unwrap()).unwrap();
    assert_eq!(settings["model"], "opus");
    let start = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        start.ends_with(" hook query-first --harness claude --event SessionStart"),
        "{start}"
    );

    // The hook itself: names the plan's local store, counts the firing.
    command_named(root.path(), &bin, "tambo")
        .env_remove("QUIPU_SERVER")
        .args([
            "hook",
            "query-first",
            "--harness",
            "claude",
            "--event",
            "SessionStart",
        ])
        .write_stdin(r#"{"session_id":"s-1"}"#)
        .assert()
        .success()
        .stdout(predicate::str::contains("QUERY-FIRST"))
        .stdout(predicate::str::contains(".caboodle/quipu.db"));
    let usage = fs::read_to_string(
        root.path()
            .join(".local/state/tambo/agent-hooks/usage.jsonl"),
    )
    .unwrap();
    assert!(
        usage.contains("\"session\":\"s-1\"") && usage.contains("\"mode\":\"local\""),
        "{usage}"
    );

    // Codex has not trusted them yet, so verify says so and exits 1.
    command_named(root.path(), &bin, "tambo")
        .args(["hooks", "verify"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("ok   claude query-first hooks"))
        .stdout(predicate::str::contains(
            "warn codex query-first hooks: installed but not trusted",
        ));
    command_named(root.path(), &bin, "tambo")
        .args(["hooks", "uninstall"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "claude: restored the exact settings",
        ));
    assert_eq!(fs::read_to_string(&claude).unwrap(), before);
    assert!(!root.path().join(".codex/config.toml").exists());
}

#[test]
fn crew_hosts_get_no_user_level_query_first_hooks() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    command_named(root.path(), &bin, "tambo")
        .env("SHANTY_ROOT", root.path().join("shanty"))
        .args(["hooks", "install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "shantytown crew host (SHANTY_ROOT is set)",
        ));
    command_named(root.path(), &bin, "tambo")
        .env_remove("QUIPU_SERVER")
        .env("SHANTY_ROOT", root.path().join("shanty"))
        .args(["quickstart", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "agent hooks: skipped on this shantytown crew host",
        ));
    assert!(!root.path().join(".claude/settings.json").exists());
    assert!(!root.path().join(".codex/config.toml").exists());
}

#[test]
fn skip_install_keeps_newer_bobbin_but_still_requires_functional_verification() {
    for functional in [true, false] {
        let (root, bin) = retrieval_plan_with_bobbin(p("@BOBBIN+5@").as_str(), functional);
        let before = fs::read(bin.join("bobbin")).unwrap();
        command(root.path(), &bin)
            .args(["apply", "--skip-install"])
            .assert()
            .success()
            .stdout(predicate::str::contains(
                p("warning: retaining newer installed bobbin @BOBBIN+5@").as_str(),
            ));
        assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
        assert!(!root.path().join(".local/share/caboodle/bobbin").exists());
        let state: serde_json::Value =
            serde_json::from_slice(&fs::read(root.path().join(".caboodle/state.json")).unwrap())
                .unwrap();
        assert_eq!(state["tools"]["bobbin"]["verified"], false);
        let mut verify = command(root.path(), &bin);
        let result = verify.arg("verify").assert();
        if functional {
            result.success();
        } else {
            result
                .failure()
                .stderr(predicate::str::contains("functional verification"));
        }
    }
}

#[test]
fn skip_install_refuses_unknown_bobbin_version_without_replacing_it() {
    let (root, bin) = retrieval_plan_with_bobbin("development-build", false);
    let before = fs::read(bin.join("bobbin")).unwrap();
    command(root.path(), &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("refuses to converge"));
    assert_eq!(fs::read(bin.join("bobbin")).unwrap(), before);
}

// aegis-mecge2.12: the macOS consumer runs `update` under launchd, whose PATH
// omits ~/.local/bin, and recorded members-converged over a stale uv-installed
// camayoc. Update must fail with the reason, after converging every member and
// recording state, instead of reporting the stale CLI as absent or current.
#[test]
fn update_fails_on_stale_uv_camayoc_off_path_after_finishing_other_members() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "quipu", "echo 'quipu 0.14.1'");
    fake_tool(&bin, "quipu-server", "echo 'quipu-server 0.14.1'");
    fake_tool(
        &bin,
        "brew",
        r#"
case "$*" in
 "update --quiet") exit 0;;
 "info --json=v2 scbrown/tap/quipu")
 printf '{"formulae":[{"full_name":"scbrown/tap/quipu","tap":"scbrown/tap","pinned":false,"versions":{"stable":"0.14.1"},"installed":[{"version":"0.14.1"}]}]}'; exit 0;;
 info*) printf '{"formulae":[]}'; exit 0;;
esac
exit 2
"#,
    );
    command(root.path(), &bin)
        .args(["plan", "--profile", "retrieval"])
        .assert()
        .success();
    fs::create_dir_all(root.path().join("camayoc")).unwrap();
    fs::write(
        root.path().join("camayoc/REVISION"),
        p("@CAMAYOC_REV@").as_str(),
    )
    .unwrap();
    let uv_bin = root.path().join(".local/bin");
    fs::create_dir_all(&uv_bin).unwrap();
    fake_tool(&uv_bin, "camayoc", "echo 'camayoc 0.1.4'");
    let output = command(root.path(), &bin)
        .env("CABOODLE_BREW", bin.join("brew"))
        .arg("update")
        .assert()
        .failure()
        .stderr(predicate::str::contains("camayoc NOT converged"))
        .stderr(predicate::str::contains(
            ".local/bin/camayoc reports `camayoc 0.1.4`",
        ))
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&output.stdout);
    // The stale CLI is reported, not an early abort: bobbin, after camayoc in
    // the plan, still ran.
    assert!(stdout.contains("camayoc: current"), "{stdout}");
    assert!(stdout.contains("bobbin: current"), "{stdout}");

    // Upgrading the uv copy converges.
    fake_tool(&uv_bin, "camayoc", p("echo 'camayoc @CAMAYOC@'").as_str());
    command(root.path(), &bin)
        .env("CABOODLE_BREW", bin.join("brew"))
        .arg("update")
        .assert()
        .success();
}

fn plan_combined_setup(root: &Path, original: Option<&str>) {
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root, &bin);
    fs::rename(bin.join("st"), bin.join("st-hooks")).unwrap();
    fake_tool(
        &bin,
        "st",
        r#"
if [ "$1" = --version ]; then echo "st 0.4.0"; exit; fi
if [ "$1" = ops ]; then exec st-hooks "$@"; fi
test "$1" = --root
test "$3 $4 $5 $6" = "--registry files roles --check"
test -d "$2/crew"
test -z "${TMUX:-}${SHANTY_TMUX_SOCKET:-}"
grep -q 'socket = "custom-2"' "$2/shantytown.toml"
# Only the combined proposal includes the newly staged board.
if [ -f "$HOME/on-stage" ] && grep -q SEEDS_GRAPH "$2/shantytown.toml"; then
    test -f "$HOME/store"/.*/.seeds/seeds.db
    test ! -e "$HOME/store/.seeds"
    . "$HOME/on-stage"
fi
"#,
    );
    fake_tool(
        &bin,
        "tmux",
        r#"
test -z "${TMUX:-}"
test "$1 $2 $3" = "-L custom-2 list-sessions"
echo demo
"#,
    );
    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    if let Some(text) = original {
        let path = store.join("shantytown.toml");
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    }
    command(root, &bin)
        .args([
            "plan",
            "--profile",
            "crew",
            "--crew",
            "shantytown",
            "--shanty-root",
        ])
        .arg(&store)
        .args(["--tmux-socket", "custom-2"])
        .assert()
        .success();
}

#[test]
fn crew_combined_setup_protects_competing_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    plan_combined_setup(root, None);
    let store = root.join("store");
    fs::write(
        root.join("on-stage"),
        r#"mkdir "$HOME/store/.seeds"
printf 'competitor' > "$HOME/store/.seeds/project-id""#,
    )
    .unwrap();

    command(root, &root.join("bin"))
        .args(["apply", "--skip-install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "Seeds project changed during setup",
        ));

    let board = store.join(".seeds");
    assert_eq!(fs::read(board.join("project-id")).unwrap(), b"competitor");
    assert_eq!(fs::read_dir(board).unwrap().count(), 1);
    assert!(!store.join("shantytown.toml").exists());
    assert_eq!(fs::read_dir(store).unwrap().count(), 1);
}

#[test]
fn crew_combined_setup_rolls_back_staged_project_on_config_edit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    plan_combined_setup(root, Some("# keep\n"));
    let store = root.join("store");
    let config = store.join("shantytown.toml");
    let board = store.join(".seeds");
    let hook = root.join("on-stage");
    fs::write(store.join("unrelated"), b"keep").unwrap();
    fs::write(
        &hook,
        r#"printf "[startup]\nmode = 'lite'\n" >> "$HOME/store/shantytown.toml""#,
    )
    .unwrap();

    let apply = || {
        command(root, &root.join("bin"))
            .args(["apply", "--skip-install"])
            .assert()
    };
    apply().failure().stderr(predicate::str::contains(
        "Shantytown configuration changed during setup",
    ));
    let edited = "# keep\n[startup]\nmode = 'lite'\n";
    assert_eq!(fs::read(&config).unwrap(), edited.as_bytes());
    assert_eq!(fs::read(store.join("unrelated")).unwrap(), b"keep");
    assert!(!board.exists());
    assert_eq!(fs::read_dir(&store).unwrap().count(), 2);

    fs::remove_file(hook).unwrap();
    apply().success();
    let saved = fs::read_to_string(config).unwrap();
    assert!(saved.starts_with(edited));
    let doc: toml::Value = toml::from_str(&saved).unwrap();
    assert_eq!(doc["tmux"]["socket"].as_str(), Some("custom-2"));
    assert_eq!(doc["env"]["SEEDS_GRAPH"].as_str(), Some("urn:test:crew"));
    let database = board.join("seeds.db");
    assert_eq!(doc["env"]["SHANTY_SD_STORE"].as_str(), database.to_str());
    assert_eq!(fs::read(database).unwrap(), b"store\n");
    assert_eq!(fs::read(store.join("unrelated")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(store).unwrap().count(), 3);
}

#[test]
fn crew_socket_plan_apply_and_recovery() {
    use std::os::unix::fs::MetadataExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let original = "# keep\n[startup]\nmode = 'lite'\n";
    plan_combined_setup(root, Some(original));
    let bin = root.join("bin");
    let store = root.join("store");
    let path = store.join("shantytown.toml");
    command(root, &bin)
        .env("TMUX", "/other,1,2")
        .env("SHANTY_TMUX_SOCKET", "other")
        .args(["apply", "--skip-install"])
        .assert()
        .success()
        .stdout(predicate::str::contains("tmux sessions visible"));
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with(original));
    let config: toml::Value = toml::from_str(&saved).unwrap();
    let env = config["env"].as_table().unwrap();
    let database = store.join(".seeds/seeds.db");
    for (key, expected) in [
        ("SHANTY_BACKEND", "seeds"),
        ("SEEDS_GRAPH", "urn:test:crew"),
        ("SHANTY_SD_PREFIX", "crew"),
        ("SEEDS_PREFIX", "crew"),
        ("SHANTY_SD_STORE", database.to_str().unwrap()),
        ("SEEDS_QUIPU_STORE", database.to_str().unwrap()),
    ] {
        assert_eq!(env[key].as_str(), Some(expected), "{key}");
    }
    assert!(!env.contains_key("SHANTY_SD_QUIPU"));
    assert!(!env.contains_key("SEEDS_QUIPU_URL"));
    let meta = path.metadata().unwrap();
    assert_eq!(meta.mode() & 0o777, 0o640);
    let recover = |socket: &str| {
        let mut cmd = command(root, &bin);
        cmd.env_clear()
            .env("HOME", root)
            .env("PATH", path_with(&bin))
            .args(["crew-socket", "--shanty-root"])
            .arg(&store)
            .args(["--tmux-socket", socket]);
        cmd.assert()
    };
    recover("custom-2").success();
    recover("other").failure();
    assert_eq!(path.metadata().unwrap().ino(), meta.ino());
    fs::write(&path, "[tmux]\nsocket = ''").unwrap();
    recover("custom-2").failure();
    fs::write(&path, "[bad").unwrap();
    recover("custom-2").failure();
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(root.join("missing"), &path).unwrap();
    recover("custom-2").failure();
    fs::remove_file(&path).unwrap();
    fs::create_dir(store.join("settings")).unwrap();
    fs::set_permissions(store.join("settings"), fs::Permissions::from_mode(0o700)).unwrap();
    let legacy = store.join("settings/tmux-socket");
    fs::write(&legacy, "old").unwrap();
    recover("custom-2").failure();
    fs::remove_file(legacy).unwrap();
    recover("../bad").failure();
    let st = fs::read_to_string(bin.join("st")).unwrap();
    fake_tool(&bin, "st", "echo 'st 0.4.01'");
    recover("custom-2").failure();
    fake_tool(
        &bin,
        "st",
        "if [ \"$1\" = --version ]; then echo 'st 0.4.0'; else echo fallback >&2; fi",
    );
    recover("custom-2").failure();
    assert!(!path.exists());
    fs::write(bin.join("st"), st).unwrap();
    recover("custom-2").success();
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);

    fs::rename(&store, root.join("previous")).unwrap();
    command(root, &bin)
        .args(["apply", "--skip-install"])
        .assert()
        .success();
    assert_eq!(store.metadata().unwrap().mode() & 0o777, 0o700);
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
}

#[test]
fn crew_socket_guided_resume_and_plan_constraints() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    command(root, root)
        .args(["init", "--guided", "--output", "review.toml"])
        .write_stdin("crew\nshantytown\n/example/.shanty\n")
        .assert()
        .failure()
        .stdout(predicate::str::contains("tmux -L"));
    command(root, root).args(["init", "--guided", "--output", "review.toml"])
        .write_stdin("blue\nbuild a service graph\n1\nAda\nnavigator\nservices\nanswers dependencies\n1\nwhat depends on the service?\nentity list\nservice A depends on service B\nSELECT ?s WHERE { ?s ?p ?o }\nfixture-result\n")
        .assert().success();
    let path = root.join("review.toml");
    let plan = fs::read_to_string(&path).unwrap();
    assert!(plan.contains("[crew.shantytown]"));
    assert!(plan.contains("root = \"/example/.shanty\""));
    assert!(plan.contains("socket = \"blue\""));
    for args in [
        vec!["--crew", "shantytown", "--tmux-socket", "blue"],
        vec![
            "--crew",
            "creel",
            "--tmux-socket",
            "blue",
            "--shanty-root",
            "/example",
        ],
        vec![
            "--crew",
            "shantytown",
            "--tmux-socket",
            "blue",
            "--shanty-root",
            "relative",
        ],
    ] {
        command(root, root)
            .args(["plan", "--profile", "crew", "--output", "review.toml"])
            .args(args)
            .assert()
            .failure();
    }
    assert_eq!(fs::read_to_string(path).unwrap(), plan);
}

#[test]
fn crew_socket_refuses_missing_and_redirected_stores() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fake_tool(
        &bin,
        "st",
        r#"
if [ "$1" = --version ]; then echo "st 0.4.0"; exit; fi
if [ -f "$HOME/swap" ]; then
    mv "$HOME/store" "$HOME/saved"
    ln -s "$HOME/target/store" "$HOME/store"
    rm "$HOME/swap"
fi
"#,
    );
    fake_tool(&bin, "tmux", "exit 1");
    let recover = |store: &Path| {
        command(&root, &bin)
            .env("HOME", &root)
            .args(["crew-socket", "--shanty-root"])
            .arg(store)
            .args(["--tmux-socket", "demo"])
            .assert()
    };
    let missing = root.join("typo");
    recover(&missing).failure();
    assert!(!missing.try_exists().unwrap());

    let target = root.join("target");
    fs::create_dir_all(target.join("store")).unwrap();
    let link = root.join("link");
    symlink(&target, &link).unwrap();
    let pointer = link.symlink_metadata().unwrap().ino();
    let config = target.join("store/shantytown.toml");
    fs::write(&config, "# keep\n").unwrap();
    for dir in [&target, &target.join("store")] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
    let inode = config.metadata().unwrap().ino();
    recover(&link).failure();
    recover(&link.join(".")).failure();
    recover(&link.join("store")).failure();
    assert_eq!(link.symlink_metadata().unwrap().ino(), pointer);
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert!(!target.join("shantytown.toml").exists());

    let store = root.join("store");
    fs::create_dir(&store).unwrap();
    fs::write(store.join("shantytown.toml"), "# keep\n").unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(
        store.join("shantytown.toml"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    fs::write(root.join("swap"), "").unwrap();
    recover(&store).failure();
    assert_eq!(fs::read_link(&store).unwrap(), target.join("store"));
    assert_eq!(
        fs::read_to_string(root.join("saved/shantytown.toml")).unwrap(),
        "# keep\n"
    );
    assert_eq!(config.metadata().unwrap().ino(), inode);
    assert_eq!(fs::read_to_string(&config).unwrap(), "# keep\n");
    assert_eq!(fs::read_dir(target.join("store")).unwrap().count(), 1);
    recover(&target.join("store")).success();
    assert!(fs::read_to_string(config)
        .unwrap()
        .contains("socket = \"demo\""));
}

#[test]
#[ignore = "requires offline TAMBO_TEST_ST (reviewed) and TAMBO_TEST_READER (Seeds-capable)"]
fn crew_combined_socket_and_seeds() {
    use std::os::unix::fs::MetadataExt;
    let st = std::path::PathBuf::from(std::env::var_os("TAMBO_TEST_ST").unwrap());
    assert!(st.is_absolute());
    let reader = std::path::PathBuf::from(std::env::var_os("TAMBO_TEST_READER").unwrap());
    assert!(reader.is_absolute());
    for (scenario, settings) in [
        ("pin", ""),
        ("fresh", ""),
        ("missing", ""),
        ("partial", "[env]\nSHANTY_SD_PREFIX = 'demo'\n"),
        ("explicit", "[env]\nSHANTY_BACKEND = 'seeds'\n"),
    ] {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let bin = root.join("bin");
        fs::create_dir(&bin).unwrap();
        install_fakes(root, &bin);
        fs::rename(bin.join("st"), bin.join("st-hooks")).unwrap();
        std::os::unix::fs::symlink(&st, bin.join("st-pin")).unwrap();
        fake_tool(
            &bin,
            "st",
            r#"
if [ "$1" = ops ] && [ -f "$HOME/mock-hooks" ]; then exec st-hooks "$@"; fi
exec st-pin "$@"
"#,
        );
        fake_tool(
            &bin,
            "tmux",
            r#"
if [ "$1" = -V ]; then echo "tmux 3.4"; exit 0; fi
echo "$*" >> "$HOME/log"
test "$1 $2" = "-L demo-pool"
case "$3" in
  list-sessions) echo demo-pane ;;
  list-panes) echo '%1 demo-pane' ;;
  attach-session) test "$4 $5" = "-t demo-pane" ;;
  *) exit 1 ;;
esac
"#,
        );
        for tool in [
            "awk", "sed", "grep", "cat", "touch", "mkdir", "dirname", "head", "cut", "tr", "cp",
            "rm", "wc", "tail", "basename", "sort", "chmod", "date", "env", "sh", "sleep",
            "printf", "ln", "mv", "uname", "find", "xargs",
        ] {
            if !bin.join(tool).exists() {
                std::os::unix::fs::symlink(format!("/usr/bin/{tool}"), bin.join(tool)).unwrap();
            }
        }
        if scenario == "missing" {
            fs::remove_file(bin.join("sd")).unwrap();
        }
        let store = root.join("store");
        let config = store.join("shantytown.toml");
        if !settings.is_empty() {
            fs::create_dir(&store).unwrap();
            fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(&config, settings).unwrap();
            fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let run = || {
            let mut cmd = command(root, &bin);
            cmd.env("PATH", &bin);
            cmd
        };
        run()
            .args([
                "plan",
                "--profile",
                "crew",
                "--crew",
                "shantytown",
                "--shanty-root",
            ])
            .arg(&store)
            .args(["--tmux-socket", "demo-pool"])
            .assert()
            .success();
        let apply = || run().args(["apply", "--skip-install"]).output().unwrap();
        if scenario != "pin" {
            fs::write(root.join("mock-hooks"), "").unwrap();
        }
        let first = apply();
        eprintln!(
            "{scenario} apply {} {}",
            first.status,
            String::from_utf8_lossy(&first.stderr)
        );
        if scenario == "missing" {
            assert!(!first.status.success());
            assert!(String::from_utf8_lossy(&first.stderr).contains("seeds"));
            assert!(!store.exists());
            continue;
        }
        if !settings.is_empty() {
            assert!(!first.status.success());
            assert!(!store.join(".seeds").exists());
            assert_eq!(fs::read_to_string(&config).unwrap(), settings);
            continue;
        }
        if scenario == "pin" {
            assert!(!first.status.success());
            assert!(String::from_utf8_lossy(&first.stderr).contains("invalid choice: 'ops'"));
        } else {
            assert!(first.status.success());
        }
        let before = fs::read_to_string(&config).unwrap();
        let inode = config.metadata().unwrap().ino();
        assert_eq!(apply().status, first.status);
        assert_eq!(fs::read_to_string(&config).unwrap(), before);
        fs::create_dir_all(store.join("crew")).unwrap();
        fs::write(
            store.join("crew/demo.json"),
            r#"{"name":"demo","pane":"demo-pane","role":"worker"}"#,
        )
        .unwrap();
        let fresh = |exe: &Path| {
            let mut cmd = Command::new(exe);
            cmd.env_clear()
                .env("HOME", root)
                .env("PATH", &bin)
                .current_dir(root);
            cmd
        };
        for _ in 0..2 {
            fresh(assert_cmd::cargo::cargo_bin("tambo").as_path())
                .args(["crew-socket", "--shanty-root"])
                .arg(&store)
                .args(["--tmux-socket", "demo-pool"])
                .assert()
                .success();
            fresh(&st)
                .arg("--root")
                .arg(&store)
                .args(["attach", "--no-start", "demo"])
                .assert()
                .success();
        }
        assert_eq!(config.metadata().unwrap().ino(), inode);
        assert_eq!(fs::read_to_string(&config).unwrap(), before);
        let log = fs::read_to_string(root.join("log")).unwrap();
        assert_eq!(
            log.lines()
                .filter(|line| *line == "-L demo-pool attach-session -t demo-pane")
                .count(),
            2
        );
        fs::remove_file(bin.join("sd")).unwrap();
        // The reviewed release rejects Seeds altogether. Only a reader
        // reaching sd against this store proves the selected backend.
        for cli in [&st, &reader] {
            let task = fresh(cli)
                .arg("--root")
                .arg(&store)
                .args(["task", "probe"])
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&task.stderr);
            eprintln!("{scenario} task={} {error}", task.status);
            assert!(!task.status.success());
            assert!(!store.join("items").exists());
            if cli == &reader {
                assert!(error.contains("seeds backend") && error.contains("sd where"));
                assert!(error.contains(store.join(".seeds/seeds.db").to_str().unwrap()));
                assert!(error.contains("No such file or directory: 'sd'"));
            } else {
                assert!(error.contains("SHANTY_BACKEND='seeds' is not a backend"));
            }
        }
    }
}

#[test]
fn quipu_search_first_launch_and_reinstall_use_the_native_cache() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(home, &bin);
    for n in 1..=2 {
        command(home, &bin)
            .env_remove("QUIPU_SERVER")
            .args(["quickstart", "--no-agent-hooks"])
            .assert()
            .success()
            .stdout(predicate::str::contains("ready for hybrid search"));
        assert_eq!(
            fs::read_to_string(home.join("search.log")).unwrap(),
            "model install\ndoctor search\n".repeat(n)
        );
        assert_eq!(
            fs::read_to_string(home.join("model-cache")).unwrap(),
            "fetched\n"
        );
        // Mirror the companion server's project-first startup defaults. Explicit
        // paths would bypass the native cache, even if only one was supplied.
        let config = [".bobbin/config.toml", ".config/bobbin/config.toml"]
            .map(|file| home.join(file))
            .into_iter()
            .find(|path| path.exists())
            .unwrap();
        let config: toml::Value = toml::from_str(&fs::read_to_string(config).unwrap()).unwrap();
        let quipu = config.get("quipu").unwrap();
        let embedding = |key| quipu.get("embedding").and_then(|table| table.get(key));
        let search = |key| quipu.get("search").and_then(|table| table.get(key));
        assert!(embedding("model_path").is_none() && embedding("tokenizer_path").is_none());
        assert!(embedding("auto_embed").map_or(true, |v| v.as_bool() == Some(true)));
        assert!(search("mode").map_or(true, |v| v.as_str() == Some("auto")));
        assert!(search("hybrid").map_or(true, |v| v.as_bool() == Some(true)));
        assert!(search("keyword").is_none());
        assert!(!home.join(".caboodle/quipu.db").exists());
    }
    for (key, message) in [
        ("FAKE_PROVIDER", "semantic provider unavailable"),
        ("FAKE_KEYWORD", "keyword index unavailable"),
    ] {
        command(home, &bin)
            .env_remove("QUIPU_SERVER")
            .env(key, "false")
            .arg("apply")
            .assert()
            .failure()
            .stderr(predicate::str::contains(message));
    }
}

#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn quipu_search_runtime_repair_respects_overrides_and_checks_download() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let bin = home.join("cargo-home/bin");
    fs::create_dir_all(&bin).unwrap();
    install_fakes(home, &bin);
    fake_tool(
        &bin,
        "curl",
        r#"
echo "$*" >> "$HOME/runtime.log"
while [ "$#" -gt 0 ]; do
  if [ "$1" = "--output" ]; then echo invalid > "$2"; exit 0; fi
  shift
done
exit 1
"#,
    );
    let library = if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    let run = || {
        let mut cmd = command(home, &bin);
        cmd.env_remove("QUIPU_SERVER")
            .env_remove("ORT_DYLIB_PATH")
            .env(
                "FAKE_RUNTIME_ERROR",
                format!("Failed to load ONNX Runtime dylib: failed to load from `{library}`"),
            )
            .args(["quickstart", "--no-agent-hooks"]);
        cmd
    };
    run()
        .env("ORT_DYLIB_PATH", "/explicit")
        .assert()
        .failure()
        .stderr(predicate::str::contains("doctor search failed"));
    assert!(!home.join("runtime.log").exists());
    run().assert().failure().stderr(predicate::str::contains(
        "ONNX Runtime archive checksum mismatch",
    ));
    assert!(fs::read_to_string(home.join("runtime.log"))
        .unwrap()
        .contains("microsoft/onnxruntime/releases/download/v1.23.2/"));
    assert!(!bin.join(library).exists());
}

#[test]
fn quipu_search_respects_project_precedence_and_custom_paths() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(home, &bin);
    command(home, &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    let run = || {
        let mut c = command(home, &bin);
        c.env_remove("QUIPU_SERVER").arg("apply");
        c
    };
    let config = home.join(".bobbin/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    for body in [
        "[quipu.embedding]\nauto_embed = false",
        "[quipu.search]\nmode = 'keyword'",
    ] {
        fs::write(&config, body).unwrap();
        run().assert().success();
        assert_eq!(fs::read_to_string(&config).unwrap(), body);
        assert!(!home.join("search.log").exists());
    }
    fs::write(&config, "[quipu.embedding]\nmodel_path = 'one'").unwrap();
    run()
        .assert()
        .failure()
        .stderr(predicate::str::contains("set both"));
    let body = r#"[quipu.embedding]
model_path = "custom.onnx"
tokenizer_path = "custom.json"
[quipu.search]
hybrid = false
"#;
    fs::write(&config, body).unwrap();
    run()
        .assert()
        .failure()
        .stderr(predicate::str::contains("custom.onnx"));
    for file in ["custom.onnx", "custom.json"] {
        fs::write(home.join(file), "fixture").unwrap();
    }
    run()
        .assert()
        .success()
        .stdout(predicate::str::contains("preserving search overrides"));
    assert_eq!(
        fs::read_to_string(home.join("search.log")).unwrap(),
        "doctor search\n"
    );
    assert_eq!(fs::read_to_string(config).unwrap(), body);
}

#[test]
fn quipu_search_download_requires_a_local_plan_with_model_setup_enabled() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let bin = home.join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(home, &bin);
    command(home, &bin)
        .args(["plan", "--profile", "kg"])
        .assert()
        .success();
    let path = home.join("caboodle-plan.toml");
    let original = fs::read_to_string(&path).unwrap();
    let setting = "install_default_model = true";
    assert!(original.contains(setting));
    command(home, &bin).arg("apply").assert().success();
    command(home, &bin)
        .env_remove("QUIPU_SERVER")
        .args(["apply", "--skip-install"])
        .assert()
        .success();
    for replacement in ["install_default_model = false", ""] {
        fs::write(&path, original.replace(setting, replacement)).unwrap();
        command(home, &bin)
            .env_remove("QUIPU_SERVER")
            .arg("apply")
            .assert()
            .success()
            .stderr(predicate::str::contains("default model setup skipped"));
    }
    assert!(!home.join("search.log").exists());
}

/// `tambo verify` on a host where st manages the hooks and Claude is installed,
/// with a stub `yupana hooks status` that prints `lines` and exits with `code`.
fn verify_with_hook_status(codex: bool, lines: &str, code: i32) -> assert_cmd::assert::Assert {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    install_fakes(root.path(), &bin);
    fake_tool(&bin, "claude", "exit 0");
    if codex {
        fake_tool(&bin, "codex", "exit 0");
    }
    // One healthy Claude item per shipped bundle, so Yupana has exactly one.
    let items: Vec<_> = caboodle::hook_bundles::BUNDLES
        .iter()
        .map(|(_, raw)| {
            let bundle: serde_json::Value = serde_json::from_str(raw).unwrap();
            serde_json::json!({"bundle": bundle["name"], "version": bundle["version"],
                "harness": "claude", "configured": "ok", "live": "ok", "firing": "ok"})
        })
        .collect();
    let report = serde_json::json!({"schema": "st.hook-check/1", "store_error": null,
        "registry_errors": [], "items": items});
    fs::write(bin.join("st-report.json"), report.to_string()).unwrap();
    fake_tool(
        &bin,
        "st",
        r#"
if [ "${1:-}" = --version ]; then echo 'st 0.4.0 (test)'; exit 0; fi
if [ "$*" = 'ops hooks check --json' ]; then cat "$(dirname "$0")/st-report.json"; exit 0; fi
exit 2"#,
    );
    fs::write(bin.join("hook-status.txt"), lines).unwrap();
    fs::rename(bin.join("yupana"), bin.join("yupana-base")).unwrap();
    fake_tool(
        &bin,
        "yupana",
        &format!(
            r#"
case "$*" in
  *'hooks status') cat "$(dirname "$0")/hook-status.txt"; exit {code};;
esac
exec "$(dirname "$0")/yupana-base" "$@""#
        ),
    );
    // The harnesses of the machine that runs this test must stay invisible.
    let path = std::env::join_paths(
        std::iter::once(bin.clone()).chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|dir| !dir.join("claude").exists() && !dir.join("codex").exists()),
        ),
    )
    .unwrap();
    command(root.path(), &bin)
        .args(["plan", "--profile", "code-intel"])
        .assert()
        .success();
    command_named(root.path(), &bin, "tambo")
        .env("PATH", path)
        .arg("verify")
        .assert()
}

const CLAUDE_ONLY_HOOKS: &str =
    "claude: 1 hook item(s) via st; configured ok 1, live ok 1, firing ok 1, silent 0\n\
codex: 0 hook item(s) via st; configured ok 0, live ok 0, firing ok 0, silent 0\n";

#[test]
fn verify_skips_an_absent_harness_when_yupana_exits_1_for_its_zero_items() {
    verify_with_hook_status(false, CLAUDE_ONLY_HOOKS, 1)
        .success()
        .stdout(predicate::str::contains(
            "both rule-test directions verified",
        ));
}

#[test]
fn verify_names_the_zero_items_of_a_present_harness() {
    verify_with_hook_status(true, CLAUDE_ONLY_HOOKS, 1)
        .failure()
        .stderr(predicate::str::contains(
            "codex is present with 0 yupana hook items",
        ));
}

#[test]
fn verify_still_refuses_unreadable_hook_status_and_other_exit_codes() {
    for lines in ["", "yupana: cannot read the hook registry\n"] {
        verify_with_hook_status(false, lines, 1)
            .failure()
            .stderr(predicate::str::contains("Yupana hook status is UNKNOWN"));
    }
    for code in [2, 101] {
        verify_with_hook_status(false, CLAUDE_ONLY_HOOKS, code)
            .failure()
            .stderr(predicate::str::contains("Yupana hook read-back failed"));
    }
}
