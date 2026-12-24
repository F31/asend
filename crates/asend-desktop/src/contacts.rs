use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::Path;

use asend_core::storage::Subject;

use super::{hex, io_failure, ApiFailure};

const CONTACTS_FILE: &str = "desktop-contacts.json";
const MAX_NAME_CHARS: usize = 64;

pub type Contacts = BTreeMap<String, String>;

fn key(domain_id: &[u8; 16], peer_id: &[u8; 16]) -> String {
    format!("{}:{}", hex(domain_id), hex(peer_id))
}

fn validate_name(name: &str) -> Result<String, ApiFailure> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err((
            400,
            "INVALID_CONTACT",
            format!("display_name must be 1..={MAX_NAME_CHARS} characters"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn load(data_dir: &Path) -> Result<Contacts, ApiFailure> {
    let path = data_dir.join(CONTACTS_FILE);
    if !path.exists() {
        return Ok(Contacts::new());
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| (500, "IO_ERROR", format!("read contacts: {error}")))?;
    let document: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| {
        (
            500,
            "CORRUPT_CONTACTS",
            "contacts file is not valid JSON".to_string(),
        )
    })?;
    let entries = document
        .get("contacts")
        .and_then(|value| value.as_object())
        .ok_or_else(|| {
            (
                500,
                "CORRUPT_CONTACTS",
                "contacts object missing".to_string(),
            )
        })?;
    let mut contacts = Contacts::new();
    for (entry_key, value) in entries {
        let valid_key = entry_key.split_once(':').is_some_and(|(domain, peer)| {
            domain.len() == 32
                && peer.len() == 32
                && domain.bytes().all(|byte| byte.is_ascii_hexdigit())
                && peer.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        let name = value.as_str().ok_or_else(|| {
            (
                500,
                "CORRUPT_CONTACTS",
                "contact display_name invalid".to_string(),
            )
        })?;
        if !valid_key || name.trim().is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err((500, "CORRUPT_CONTACTS", "contact entry invalid".to_string()));
        }
        contacts.insert(entry_key.clone(), name.to_string());
    }
    Ok(contacts)
}

pub fn save(data_dir: &Path, contacts: &Contacts) -> Result<(), ApiFailure> {
    let path = data_dir.join(CONTACTS_FILE);
    if let Ok(metadata) = std::fs::metadata(&path) {
        if metadata.permissions().readonly() {
            return Err((403, "DENIED", "contacts file is read-only".to_string()));
        }
    }
    let temp = data_dir.join(".desktop-contacts.tmp");
    let document = serde_json::json!({ "api_version": 1, "contacts": contacts });
    let bytes = serde_json::to_vec(&document)
        .map_err(|error| (500, "IO_ERROR", format!("encode contacts: {error}")))?;
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_failure("write contacts", error));
    }
    Ok(())
}

pub fn put(
    data_dir: &Path,
    contacts: &mut Contacts,
    domain_id: [u8; 16],
    peer_id: [u8; 16],
    display_name: Option<&str>,
) -> Result<Option<String>, ApiFailure> {
    let entry_key = key(&domain_id, &peer_id);
    let next = match display_name {
        Some(value) => Some(validate_name(value)?),
        None => None,
    };
    let previous = contacts.get(&entry_key).cloned();
    if next == previous {
        return Ok(next);
    }
    match &next {
        Some(name) => {
            contacts.insert(entry_key, name.clone());
        }
        None => {
            contacts.remove(&entry_key);
        }
    }
    if let Err(error) = save(data_dir, contacts) {
        match previous {
            Some(name) => {
                contacts.insert(key(&domain_id, &peer_id), name);
            }
            None => {
                contacts.remove(&key(&domain_id, &peer_id));
            }
        }
        return Err(error);
    }
    Ok(next)
}

pub fn profile(contacts: &Contacts, subject: &Subject) -> (Option<String>, String, String) {
    let display_name = contacts
        .get(&key(&subject.domain_id, &subject.peer_id))
        .cloned();
    let domain_hex = hex(&subject.domain_id);
    let initials = display_name
        .as_deref()
        .map(|name| name.chars().take(2).collect::<String>().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| domain_hex[..4].to_ascii_uppercase());
    (display_name, initials, hex(&subject.peer_id))
}
