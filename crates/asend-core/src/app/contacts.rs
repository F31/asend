use std::collections::BTreeMap;

use super::{decode_hex_exact, hex, AppError, AppResult, AppService};
use crate::persist::PersistentJson;
use asend_kernel::Subject;

pub const CONTACTS_FILE: &str = "desktop-contacts.json";
pub const CONTACTS_FORMAT_VERSION: u32 = 1;
const MAX_NAME_CHARS: usize = 64;

pub type Contacts = BTreeMap<String, String>;

fn key(domain_id: &[u8; 16], peer_id: &[u8; 16]) -> String {
    format!("{}:{}", hex(domain_id), hex(peer_id))
}

fn validate_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::invalid(
            "INVALID_CONTACT",
            format!("display_name must be 1..={MAX_NAME_CHARS} characters"),
        ));
    }
    Ok(trimmed.to_string())
}

impl AppService {
    fn contacts_file(&self) -> PersistentJson {
        PersistentJson::new(&self.data_dir, CONTACTS_FILE, CONTACTS_FORMAT_VERSION)
    }

    fn load_contacts(&self) -> AppResult<Contacts> {
        let file = self.contacts_file();
        let Some(document) = super::load_doc(&file, "CORRUPT_CONTACTS", "contacts")? else {
            return Ok(Contacts::new());
        };
        let entries = document
            .get("contacts")
            .and_then(|value| value.as_object())
            .ok_or_else(|| AppError::internal("CORRUPT_CONTACTS", "contacts object missing"))?;
        let mut contacts = Contacts::new();
        for (entry_key, value) in entries {
            let valid_key = entry_key.split_once(':').is_some_and(|(domain, peer)| {
                decode_hex_exact(domain, 16).is_some() && decode_hex_exact(peer, 16).is_some()
            });
            let name = value.as_str().ok_or_else(|| {
                AppError::internal("CORRUPT_CONTACTS", "contact display_name invalid")
            })?;
            if !valid_key || name.trim().is_empty() || name.chars().count() > MAX_NAME_CHARS {
                return Err(AppError::internal(
                    "CORRUPT_CONTACTS",
                    "contact entry invalid",
                ));
            }
            contacts.insert(entry_key.clone(), name.to_string());
        }
        Ok(contacts)
    }

    fn save_contacts(&self, contacts: &Contacts) -> AppResult<()> {
        let document = serde_json::json!({ "api_version": 1, "contacts": contacts });
        super::save_doc(
            &self.contacts_file(),
            &document,
            "CORRUPT_CONTACTS",
            "contacts",
        )
    }

    pub fn contacts(&self) -> AppResult<Contacts> {
        let _guard = self
            .contacts_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.load_contacts()
    }

    pub fn put_contact(
        &self,
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        display_name: Option<&str>,
    ) -> AppResult<Option<String>> {
        let entry_key = key(&domain_id, &peer_id);
        let next = match display_name {
            Some(value) => Some(validate_name(value)?),
            None => None,
        };
        let _guard = self
            .contacts_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut contacts = self.load_contacts()?;
        let previous = contacts.get(&entry_key).cloned();
        if next == previous {
            return Ok(next);
        }
        match &next {
            Some(name) => {
                contacts.insert(entry_key.clone(), name.clone());
            }
            None => {
                contacts.remove(&entry_key);
            }
        }
        if let Err(error) = self.save_contacts(&contacts) {
            match previous {
                Some(name) => {
                    contacts.insert(entry_key, name);
                }
                None => {
                    contacts.remove(&entry_key);
                }
            }
            return Err(error);
        }
        Ok(next)
    }
}

pub fn contacts_profile(
    contacts: &Contacts,
    subject: &Subject,
) -> (Option<String>, String, String) {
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
