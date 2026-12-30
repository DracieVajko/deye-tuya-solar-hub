//! Regression tests for the settings save path: whatever is saved through the
//! API must keep the running configuration intact and leave no secret in
//! config.toml.

use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TestHub {
    dir: PathBuf,
    runtime: std::sync::Arc<HubRuntime>,
}

impl TestHub {
    async fn start(config: &str, env: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "solarhub-save-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, config).unwrap();
        std::fs::write(dir.join(".env"), env).unwrap();
        let loaded = Config::load_from_files(&path, Some(&dir.join(".env"))).unwrap();
        let runtime = HubRuntime::new(loaded, Some(path)).await.unwrap();
        Self { dir, runtime }
    }

    fn toml(&self) -> String {
        std::fs::read_to_string(self.dir.join("config.toml")).unwrap()
    }

    fn env(&self) -> String {
        std::fs::read_to_string(self.dir.join(".env")).unwrap()
    }

    /// The configuration a restarted hub would run with.
    fn reload(&self) -> Config {
        Config::load_from_files(&self.dir.join("config.toml"), Some(&self.dir.join(".env")))
            .unwrap()
    }

    /// Any settings save that has nothing to do with devices.
    async fn save_unrelated(&self) {
        update_hub(&self.runtime, &json!({ "poll_interval_secs": 20 }))
            .await
            .unwrap();
    }
}

impl Drop for TestHub {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn transports(config: &Config) -> Value {
    serde_json::to_value(&config.devices).unwrap()
}

/// One device per transport that carries a secret, all typed as literals.
const LITERAL_SECRETS: &str = r#"
[hub]
api_token = "SECRET-token"
[ai]
api_key = "SECRET-llm"
[mqtt]
host = "10.0.0.9"
password = "SECRET-mqtt"
[[devices]]
id = "boiler"
name = "Boiler"
kind = "tuya_local"
host = "10.0.0.2"
device_id = "bf01"
local_key = "SECRET-#$'k"
[[devices]]
id = "shelly-1"
name = "Shelly"
kind = "shelly"
host = "10.0.0.3"
auth = "admin:SECRET-shelly \\ \"x\""
[[devices]]
id = "meter"
name = "Meter"
kind = "http_json"
url = "http://10.0.0.4/data"
[devices.headers]
Authorization = "Bearer SECRET-header"
Accept = "application/json"
[[devices]]
id = "deye"
name = "Deye"
kind = "deye_hybrid"
[devices.local]
kind = "deye_modbus"
host = "10.0.0.5"
[devices.cloud]
kind = "deye_cloud"
app_id = "SECRET-appid"
app_secret = "SECRET-appsecret"
email = "SECRET-me@example.com"
password = "SECRET-deyepass"
region = "us"
[[devices]]
id = "tuya"
name = "Tuya"
kind = "tuya_cloud"
access_id = "SECRET-accessid"
access_secret = "SECRET-accesssecret"
region = "us"
"#;

#[tokio::test]
async fn literal_secrets_move_to_env_and_keep_working() {
    let hub = TestHub::start(LITERAL_SECRETS, "").await;
    let before = hub.reload();
    hub.save_unrelated().await;

    let toml = hub.toml();
    assert!(
        !toml.contains("SECRET-"),
        "secret left in config.toml:\n{toml}"
    );
    assert!(
        toml.contains("application/json"),
        "harmless header must stay readable"
    );

    let after = hub.reload();
    assert_eq!(transports(&after), transports(&before));
    assert_eq!(after.hub.api_token, "SECRET-token");
    assert_eq!(after.ai.api_key, "SECRET-llm");
    assert_eq!(after.mqtt.unwrap().password, "SECRET-mqtt");
    assert_eq!(after.hub.poll_interval_secs, 20);
}

#[tokio::test]
async fn existing_references_stay_unchanged() {
    let hub = TestHub::start(
        r#"
[[devices]]
id = "boiler"
name = "Boiler"
kind = "tuya_local"
host = "${BOILER_HOST}"
device_id = "bf01"
local_key = "${BOILER_KEY}"
[[devices]]
id = "meter"
name = "Meter"
kind = "http_json"
url = "http://10.0.0.4/data?key=${METER_KEY}"
[devices.headers]
Authorization = "Bearer ${METER_TOKEN}"
[[devices]]
id = "tuya"
name = "Tuya"
kind = "tuya_cloud"
api_key = "${TUYA_API_KEY}"
"#,
        "BOILER_HOST=10.0.0.2\nBOILER_KEY=SECRET-a\nMETER_KEY=SECRET-b\nMETER_TOKEN=SECRET-c\n",
    )
    .await;
    let before = hub.reload();
    let env_before = hub.env();
    hub.save_unrelated().await;

    let toml = hub.toml();
    assert!(!toml.contains("SECRET-"), "{toml}");
    for reference in [
        "\"${BOILER_HOST}\"",
        "\"${BOILER_KEY}\"",
        "key=${METER_KEY}\"",
        "\"Bearer ${METER_TOKEN}\"",
        // Not filled in yet: the reference must survive, or a key entered
        // later in the UI would never reach the device.
        "\"${TUYA_API_KEY}\"",
    ] {
        assert!(toml.contains(reference), "lost {reference}:\n{toml}");
    }
    assert_eq!(hub.env(), env_before);
    assert_eq!(transports(&hub.reload()), transports(&before));
}

const TWO_INVERTERS: &str = r#"
[[devices]]
id = "inv-a"
name = "A"
kind = "deye_modbus"
host = "10.0.0.2"
[[devices]]
id = "inv-b"
name = "B"
kind = "deye_modbus"
host = "10.0.0.3"
port = 1502
"#;

fn modbus_hosts(config: &Config) -> Vec<(String, u16)> {
    config
        .devices
        .iter()
        .filter_map(|device| match &device.transport {
            TransportConfig::DeyeModbus { host, port, .. } => Some((host.clone(), *port)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn two_inverters_keep_their_own_hosts() {
    let expected = vec![
        ("10.0.0.2".to_string(), 502),
        ("10.0.0.3".to_string(), 1502),
    ];

    // Without and with DEYE_MODBUS_HOST in .env.
    for env in ["", "DEYE_MODBUS_HOST=10.0.0.2\n"] {
        let hub = TestHub::start(TWO_INVERTERS, env).await;
        hub.save_unrelated().await;
        assert_eq!(modbus_hosts(&hub.reload()), expected, "env: {env:?}");
    }
}

#[tokio::test]
async fn saving_credentials_edits_only_the_inverter_shown_in_the_form() {
    let hub = TestHub::start(TWO_INVERTERS, "").await;
    // Both UIs prefill host and port of the first inverter and send them back.
    update_credentials(
        &hub.runtime,
        &json!({ "deye_modbus_host": "10.0.0.20", "deye_modbus_port": "502" }),
    )
    .await
    .unwrap();
    assert_eq!(
        modbus_hosts(&hub.reload()),
        vec![
            ("10.0.0.20".to_string(), 502),
            ("10.0.0.3".to_string(), 1502)
        ]
    );
}

#[tokio::test]
async fn literal_region_survives_and_can_still_be_changed_in_the_ui() {
    let hub = TestHub::start(LITERAL_SECRETS, "").await;
    hub.save_unrelated().await;
    let region = |config: &Config| transports(config)[4]["region"].clone();
    assert_eq!(region(&hub.reload()), "us");

    update_credentials(&hub.runtime, &json!({ "tuya_region": "in" }))
        .await
        .unwrap();
    assert_eq!(region(&hub.reload()), "in");
}

#[tokio::test]
async fn credentials_entered_in_the_ui_reach_the_primary_account_only() {
    let hub = TestHub::start(
        r#"
[[devices]]
id = "tuya-a"
name = "A"
kind = "tuya_cloud"
api_key = "SECRET-a"
[[devices]]
id = "tuya-b"
name = "B"
kind = "tuya_cloud"
api_key = "SECRET-b"
"#,
        "",
    )
    .await;
    update_credentials(&hub.runtime, &json!({ "tuya_api_key": "SECRET-new" }))
        .await
        .unwrap();
    assert!(!hub.toml().contains("SECRET-"), "{}", hub.toml());
    let devices = transports(&hub.reload());
    assert_eq!(devices[0]["api_key"], "SECRET-new");
    assert_eq!(devices[1]["api_key"], "SECRET-b");
}

#[tokio::test]
async fn device_ids_with_the_same_env_name_do_not_share_a_secret() {
    let hub = TestHub::start(
        r#"
[[devices]]
id = "plug-1"
name = "A"
kind = "shelly"
host = "10.0.0.2"
auth = "admin:SECRET-a"
[[devices]]
id = "plug_1"
name = "B"
kind = "shelly"
host = "10.0.0.3"
auth = "admin:SECRET-b"
"#,
        "",
    )
    .await;
    let before = hub.reload();
    hub.save_unrelated().await;
    hub.save_unrelated().await;
    assert!(!hub.toml().contains("SECRET-"));
    assert_eq!(transports(&hub.reload()), transports(&before));
}

#[tokio::test]
async fn special_characters_in_a_ui_secret_do_not_break_the_config() {
    let hub = TestHub::start("[ai]\nenabled = true\n", "").await;
    let key = r#"a"b\c #d $e 'f"#;
    update_ai(&hub.runtime, &json!({ "api_key": key }))
        .await
        .unwrap();
    assert_eq!(hub.reload().ai.api_key, key);
}

#[tokio::test]
async fn line_breaks_cannot_inject_extra_env_variables() {
    let hub = TestHub::start("[ai]\nenabled = true\n", "KEEP=1\n").await;
    let (toml, env) = (hub.toml(), hub.env());
    let result = update_ai(
        &hub.runtime,
        &json!({ "api_key": "x\nSOLARHUB_API_TOKEN=injected" }),
    )
    .await;
    assert!(result.is_err());
    assert_eq!(
        (hub.toml(), hub.env()),
        (toml, env),
        "a rejected save must not touch files"
    );
}

#[tokio::test]
async fn every_transport_survives_a_save_without_leaking() {
    let hub = TestHub::start(
        r#"
[[devices]]
id = "hybrid"
name = "Hybrid without cloud"
kind = "deye_hybrid"
[devices.local]
kind = "deye_solarman"
host = "10.0.0.2"
logger_serial = 123
[[devices]]
id = "serial"
name = "Serial"
kind = "deye_serial"
port = "/dev/ttyUSB0"
[[devices]]
id = "sim"
name = "Simulated"
kind = "simulated"
online = true
[devices.metrics]
pv_power = 1200.5
[[rules]]
id = "r"
name = "R"
when = "pv_power > 1"
[rules.action]
type = "notify"
message = "hi"
"#,
        "",
    )
    .await;
    let before = hub.reload();
    hub.save_unrelated().await;
    let after = hub.reload();
    assert_eq!(transports(&after), transports(&before));
    assert_eq!(
        serde_json::to_value(&after.rules).unwrap(),
        serde_json::to_value(&before.rules).unwrap()
    );
    assert_eq!(hub.env(), "", "nothing secret, nothing to store");
}

#[tokio::test]
async fn existing_env_lines_are_preserved_and_values_are_not_overwritten() {
    let hub = TestHub::start(
        "[[devices]]\nid = \"tuya\"\nname = \"T\"\nkind = \"tuya_cloud\"\napi_key = \"SECRET-config\"\n",
        "# my note\nOTHER=1\nTUYA_API_KEY=SECRET-env\n",
    )
    .await;
    hub.save_unrelated().await;
    assert!(
        hub.env()
            .starts_with("# my note\nOTHER=1\nTUYA_API_KEY=SECRET-env\n")
    );
    // The key that was in use wins over the unrelated one in .env.
    assert_eq!(transports(&hub.reload())[0]["api_key"], "SECRET-config");
}

/// `.env` is read by `dotenvy` at startup and by our parser on hot reload.
#[test]
fn both_env_parsers_agree() {
    for value in [
        "plain",
        "a b",
        "a#b #c",
        "$HOME ${X}",
        "it's",
        r"C:\new\x",
        r#"\"'$ "#,
        "",
    ] {
        let line = format!("KEY={}\n", quote_env_value(value).unwrap());
        let (_, startup) = dotenvy::from_read_iter(line.as_bytes())
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(startup, value, "{line}");
        assert_eq!(parse_env_text(&line)["KEY"], value, "{line}");
    }
}

#[tokio::test]
async fn pv_system_is_checked_rounded_and_survives_a_restart() {
    let hub = TestHub::start("[hub]\nport = 8787\n", "").await;
    let body = json!({
        "latitude": 48.148_598, "longitude": 17.107_748, "optimizers": "yes",
        "shading": "light", "pvgis_enabled": true, "inverter_kw": null,
        "arrays": [{"name": " Roof\n", "peak_kwp": 5.2, "tilt": 35, "azimuth": -90, "mppt": 1}],
    });
    let settings = update_pv_system(&hub.runtime, &body).await.unwrap();
    assert_eq!(settings["pv_system"]["latitude"], 48.15);
    let saved = hub.reload().pv_system;
    assert_eq!(saved.optimizers, "yes");
    assert_eq!(saved.arrays[0].name, "Roof");
    assert_eq!(saved.arrays[0].azimuth, -90.0);
    assert!(!hub.toml().contains("48.148"));

    // Agents may run elsewhere, so the status keeps the position to itself.
    let status = crate::pv::status(&hub.runtime).await.to_string();
    assert!(!status.contains("48.15") && !status.contains("latitude"));
    assert!(
        crate::pv::context(&hub.runtime)
            .await
            .contains("optimizers: \"yes\"")
    );

    for (field, value) in [
        ("latitude", json!(120.0)),
        ("longitude", Value::Null),
        ("optimizers", json!("maybe")),
        ("loss_percent", json!(99)),
        ("arrays", json!([{"peak_kwp": -1.0}])),
        (
            "arrays",
            json!([{"peak_kwp": 5.0, "mounting": "free&lat=1"}]),
        ),
    ] {
        let mut bad = body.clone();
        bad[field] = value;
        assert!(
            update_pv_system(&hub.runtime, &bad).await.is_err(),
            "{field}"
        );
    }
    assert_eq!(hub.reload().pv_system, saved);
}

#[tokio::test]
async fn pvgis_is_not_asked_before_it_is_turned_on() {
    let hub = TestHub::start("[hub]\nport = 8787\n", "").await;
    assert_eq!(
        crate::pv::refresh(&hub.runtime).await.unwrap_err().code,
        "disabled"
    );
    update_pv_system(&hub.runtime, &json!({"pvgis_enabled": true}))
        .await
        .unwrap();
    assert_eq!(
        crate::pv::refresh(&hub.runtime).await.unwrap_err().code,
        "incomplete"
    );
}
