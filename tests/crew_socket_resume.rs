use std::fs;

use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn guided_setup_resumes_at_rejected_socket_without_losing_the_store() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let store = root.join("crew store/.shanty");
    let plan = root.join("review.toml");
    let session = root.join(".caboodle/interview.toml");
    let original = "# previously reviewed plan\n";
    fs::write(&plan, original).unwrap();

    let guided = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tambo"));
        cmd.env_clear().env("HOME", &root).current_dir(&root).args([
            "init",
            "--guided",
            "--output",
            "review.toml",
        ]);
        cmd
    };

    guided()
        .write_stdin(format!(
            "crew\nshantytown\n{}\nbad/socket\n",
            store.display()
        ))
        .assert()
        .failure()
        .stderr(contains("expected a named tmux socket"));
    assert_eq!(fs::read_to_string(&plan).unwrap(), original);
    let draft: toml::Value = toml::from_str(&fs::read_to_string(&session).unwrap()).unwrap();
    assert_eq!(draft["shanty_root"].as_str(), store.to_str());
    assert!(draft.get("tmux_socket").is_none());

    let resumed = guided()
        .write_stdin("blue-2\nbuild a service graph\n0\n\n")
        .assert()
        .success();
    let stdout = std::str::from_utf8(&resumed.get_output().stdout).unwrap();
    assert!(
        stdout.starts_with("resuming: profile already answered\nExact tmux -L socket name"),
        "{stdout}"
    );
    for prompt in ["profile [", "crew [", "Absolute Shantytown store"] {
        assert!(!stdout.contains(prompt), "{stdout}");
    }

    let saved: toml::Value = toml::from_str(&fs::read_to_string(plan).unwrap()).unwrap();
    let setup = &saved["crew"]["shantytown"];
    assert_eq!(setup["root"].as_str(), store.to_str());
    assert_eq!(setup["socket"].as_str(), Some("blue-2"));
    assert!(!session.exists());
}
