use serde_json::Value;

use super::{bool_field, has_exact_keys, AppError, AppResult, AppService};
use crate::persist::PersistentJson;

pub const PREFERENCES_FILE: &str = "desktop-preferences.json";
pub const PREFERENCES_FORMAT_VERSION: u32 = 1;
const TONES: [&str; 7] = ["静音", "清泉", "轻叩", "双铃", "上扬", "星点", "回声"];
const TONE_EVENTS: [(&str, &str); 10] = [
    ("personal_message", "清泉"),
    ("group_message", "轻叩"),
    ("mention", "双铃"),
    ("announcement", "双铃"),
    ("file_request", "上扬"),
    ("device_relay", "星点"),
    ("file_saved", "静音"),
    ("task_complete", "回声"),
    ("task_error", "双铃"),
    ("pairing_request", "上扬"),
];

impl AppService {
    fn preferences_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, PREFERENCES_FILE, PREFERENCES_FORMAT_VERSION)
    }

    fn load_preferences(&self) -> AppResult<(u64, Value)> {
        let file = self.preferences_file();
        let Some(document) = super::load_doc(&file, "CORRUPT_PREFERENCES", "preferences")? else {
            return Ok((0, default_preferences()));
        };
        let revision = document
            .get("revision")
            .and_then(|value| value.as_u64())
            .ok_or_else(|| {
                AppError::internal("CORRUPT_PREFERENCES", "preferences revision missing")
            })?;
        let preferences = document
            .get("preferences")
            .cloned()
            .ok_or_else(|| AppError::internal("CORRUPT_PREFERENCES", "preferences missing"))?;
        validate_preferences(&preferences)
            .map_err(|error| AppError::internal("CORRUPT_PREFERENCES", error))?;
        Ok((revision, preferences))
    }

    pub fn preferences_json(&self) -> AppResult<Value> {
        let _guard = self
            .preferences_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (revision, preferences) = self.load_preferences()?;
        Ok(preferences_document(revision, &preferences))
    }

    pub fn put_preferences(&self, base_revision: u64, preferences: &Value) -> AppResult<Value> {
        let _guard = self
            .preferences_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        validate_preferences(preferences)
            .map_err(|error| AppError::invalid("INVALID_PREFERENCES", error))?;
        let (current_revision, current_preferences) = self.load_preferences()?;
        if base_revision > current_revision {
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "base_revision is newer than current revision",
            ));
        }
        if base_revision < current_revision {
            if preferences == &current_preferences {
                return Ok(preferences_document(current_revision, &current_preferences));
            }
            return Err(AppError::conflict(
                "VERSION_CONFLICT",
                "preferences changed; reload before saving",
            ));
        }
        if preferences == &current_preferences {
            return Ok(preferences_document(current_revision, &current_preferences));
        }
        let next_revision = current_revision + 1;
        let document = preferences_document(next_revision, preferences);
        super::save_doc(
            &self.preferences_file(),
            &document,
            "CORRUPT_PREFERENCES",
            "preferences",
        )?;
        Ok(document)
    }
}

fn default_preferences() -> Value {
    let tones: serde_json::Map<String, Value> = TONE_EVENTS
        .iter()
        .map(|(key, tone)| (key.to_string(), Value::String(tone.to_string())))
        .collect();
    serde_json::json!({
        "alerts": {
            "notifications_enabled": true,
            "sound_enabled": true,
            "show_preview": true,
            "suppress_multi_device": true,
            "do_not_disturb": false,
            "taskbar_flash": false,
            "badge_enabled": true,
        },
        "audio": {
            "volume": 32,
            "tones": tones,
        },
    })
}

fn preferences_document(revision: u64, preferences: &Value) -> Value {
    serde_json::json!({
        "api_version": 1,
        "revision": revision,
        "preferences": preferences,
    })
}

fn validate_preferences(value: &Value) -> Result<(), String> {
    let root = value.as_object().ok_or("preferences must be an object")?;
    if !has_exact_keys(root, &["alerts", "audio"]) {
        return Err("preferences must contain only alerts and audio".to_string());
    }
    let alerts = root["alerts"]
        .as_object()
        .ok_or("alerts must be an object")?;
    const ALERT_KEYS: [&str; 7] = [
        "notifications_enabled",
        "sound_enabled",
        "show_preview",
        "suppress_multi_device",
        "do_not_disturb",
        "taskbar_flash",
        "badge_enabled",
    ];
    if !has_exact_keys(alerts, &ALERT_KEYS) || !ALERT_KEYS.iter().all(|key| bool_field(alerts, key))
    {
        return Err("alerts must contain the 7 boolean settings".to_string());
    }
    let audio = root["audio"].as_object().ok_or("audio must be an object")?;
    if !has_exact_keys(audio, &["volume", "tones"]) {
        return Err("audio must contain only volume and tones".to_string());
    }
    if audio
        .get("volume")
        .and_then(|value| value.as_u64())
        .is_none_or(|volume| volume > 100)
    {
        return Err("audio.volume must be an integer 0..=100".to_string());
    }
    let tones = audio["tones"]
        .as_object()
        .ok_or("audio.tones must be an object")?;
    if !has_known_tones(tones) {
        return Err("audio.tones must map the 10 events to known tones".to_string());
    }
    Ok(())
}

fn has_known_tones(tones: &serde_json::Map<String, Value>) -> bool {
    tones.len() == TONE_EVENTS.len()
        && TONE_EVENTS.iter().all(|(key, _)| {
            tones
                .get(*key)
                .and_then(|tone| tone.as_str())
                .is_some_and(|tone| TONES.contains(&tone))
        })
}
