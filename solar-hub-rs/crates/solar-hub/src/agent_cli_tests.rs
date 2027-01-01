use super::*;

pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "solarhub-agent-{tag}-{}-{}",
        std::process::id(),
        rand::random::<u32>()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const SECRET: &str = "sk-TESTSECRET-0123456789";

fn args() -> SetupArgs {
    SetupArgs {
        profile: "minimal".into(),
        ..Default::default()
    }
}

fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".env" || name.ends_with(".db") {
            continue;
        }
        out.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
    }
    out
}

#[tokio::test]
async fn setup_without_yes_writes_nothing() {
    let dir = temp_dir("plan");
    let config = dir.join("config.toml");
    let mut a = args();
    a.deye_host = Some("192.168.1.50".into());
    let report = setup(&config, &a).await.unwrap();
    assert_eq!(report["applied"], false);
    assert!(!config.exists());
    assert!(report["plan"].to_string().contains("192.168.1.50"));
}

#[tokio::test]
async fn setup_applies_answers_and_keys_from_file_without_leaking() {
    let dir = temp_dir("apply");
    let config = dir.join("config.toml");
    let key_file = dir.join("key.txt");
    std::fs::write(&key_file, format!("{SECRET}\n")).unwrap();
    let answers = dir.join("answers.toml");
    std::fs::write(
        &answers,
        format!(
            "[hub]\nport = 18999\n[ai]\nprovider = \"openai\"\nmodel = \"m1\"\napi_key_file = '{}'\n[deye]\nhost = \"10.0.0.5\"\ntransport = \"solarman\"\n",
            key_file.display()
        ),
    )
    .unwrap();
    let mut a = args();
    a.answers = Some(answers);
    a.yes = true;
    let report = setup(&config, &a).await.unwrap();
    assert_eq!(report["applied"], true, "{report}");
    let toml_text = std::fs::read_to_string(&config).unwrap();
    assert!(toml_text.contains("10.0.0.5"));
    assert!(toml_text.contains("${LLM_API_KEY}"));
    assert!(!toml_text.contains(SECRET));
    let env_text = std::fs::read_to_string(dir.join(".env")).unwrap();
    assert!(env_text.contains(SECRET));
    // Key never in the report, the audit log or any other file.
    assert!(!report.to_string().contains(SECRET));
    std::fs::remove_file(&key_file).unwrap();
    assert!(!all_text(&dir).contains(SECRET));
    assert!(dir.join("agent-audit.log").exists());
    // Doctor sees a configured device and hosted AI with a key.
    assert_eq!(report["doctor"]["checks"]["ai"]["api_key_set"], true);
    assert!(!report["doctor"].to_string().contains(SECRET));
}

#[test]
fn answers_file_rejects_secret_values() {
    let dir = temp_dir("reject");
    let answers = dir.join("a.toml");
    std::fs::write(&answers, "[ai]\napi_key = \"sk-x\"\n").unwrap();
    let error = parse_answers(&answers).unwrap_err().to_string();
    assert!(error.contains("secrets are not allowed"));
    let json_answers = dir.join("a.json");
    std::fs::write(&json_answers, r#"{"tuya": {"api_key": "x"}}"#).unwrap();
    assert!(parse_answers(&json_answers).is_err());
}

#[tokio::test]
async fn hosted_provider_without_key_is_refused() {
    let dir = temp_dir("nokey");
    let mut a = args();
    a.ai_provider = Some("openrouter".into());
    let error = setup(&dir.join("config.toml"), &a).await.unwrap_err();
    assert!(error.to_string().contains("--ai-key-env"));
}

#[tokio::test]
async fn non_loopback_hub_needs_token() {
    let dir = temp_dir("lan");
    let mut a = args();
    a.hub_host = Some("0.0.0.0".into());
    assert!(setup(&dir.join("config.toml"), &a).await.is_err());
}

#[test]
fn providers_set_and_list_hide_key() {
    let dir = temp_dir("prov");
    let config = dir.join("config.toml");
    let var = format!("SOLARHUB_TEST_KEY_{}", std::process::id());
    // SAFETY: unique variable name, only read by this test.
    unsafe { std::env::set_var(&var, SECRET) };
    let result = providers_set(
        &config,
        "openai",
        None,
        Some("gpt-test"),
        Some(SecretSource::Env(var.clone())),
    )
    .unwrap();
    unsafe { std::env::remove_var(&var) };
    assert!(!result.to_string().contains(SECRET));
    let list = providers_list(&config);
    assert_eq!(list["ai"]["provider"], "openai");
    assert_eq!(list["ai"]["api_key_set"], true);
    assert!(!list.to_string().contains(SECRET));
    assert!(!all_text(&dir).contains(SECRET));
    // Local provider without key works; unknown provider fails.
    providers_set(&config, "ollama", None, None, None).unwrap();
    assert!(providers_set(&config, "nope", None, None, None).is_err());
    assert!(providers_set(&config, "custom", None, None, None).is_err());
}

#[test]
fn missing_env_var_is_a_clear_error() {
    let source = SecretSource::Env("SOLARHUB_DEFINITELY_UNSET_VAR".into());
    let error = source.read("key").unwrap_err().to_string();
    assert!(error.contains("SOLARHUB_DEFINITELY_UNSET_VAR"));
}

#[tokio::test]
async fn doctor_reports_missing_config_with_fix() {
    let dir = temp_dir("doctor");
    let report = doctor(&dir.join("config.toml"), Some("http://127.0.0.1:9")).await;
    assert_eq!(report["ok"], false);
    assert_eq!(report["problems"][0]["id"], "config_missing");
    assert_eq!(report["problems"][0]["fix"], "solarhub agent setup --yes");
}

#[test]
fn discovery_file_round_trip_has_no_secret() {
    let dir = temp_dir("disc");
    let path = write_discovery(&dir, "0.0.0.0", 18123, true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("token_file"));
    assert_eq!(
        discovered_base(&dir).as_deref(),
        Some("http://127.0.0.1:18123")
    );
    remove_discovery(&dir);
    assert!(!path.exists());
}

#[test]
fn redact_hides_secret_fields_only() {
    let value = json!({"api_key": "x", "api_key_set": true, "nested": [{"password": "p", "port": 1}], "key_env": "VAR"});
    let out = redact(&value);
    assert_eq!(out["api_key"], "[redacted]");
    assert_eq!(out["api_key_set"], true);
    assert_eq!(out["nested"][0]["password"], "[redacted]");
    assert_eq!(out["nested"][0]["port"], 1);
    assert_eq!(out["key_env"], "VAR");
}

#[test]
fn ask_is_refused_without_a_terminal() {
    let error = prompt_secret_if(false, "AI key").unwrap_err().to_string();
    assert!(error.contains("not a terminal"));
    assert!(error.contains("--*-env"));
}
