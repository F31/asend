//! Atomic filesystem storage for minimal hosted content bytes.
//!
//! The application verifies object digests before writing and after reading.
//! References are generated internally as `objects/<32-hex>.bin` and validated
//! before resolving under the data directory.

use std::path::{Component, Path, PathBuf};

use asend_kernel::config::HOSTING_CONTENT_DIR;
use asend_kernel::{
    HostingContentStore, HostingContentStoreError, HostingStorageAccessControl,
    HostingStorageCapabilities, HostingStoragePlaintextVisibility,
    HostingStorageRevocationPropagation,
};

/// Immutable hosted content store rooted in the local data directory.
#[derive(Debug, Default, Clone, Copy)]
pub struct FileHostingContentStore;

impl HostingContentStore for FileHostingContentStore {
    fn capabilities(&self) -> HostingStorageCapabilities {
        // Reads are gated per request by AppService (active assignment/grants
        // and object state), cache TTL is zero because bytes are read directly
        // from this host's controlled directory, and cleanup explicitly erases
        // controlled hosted bytes while never claiming user local copies.
        HostingStorageCapabilities {
            external_object_storage: false,
            access_control: HostingStorageAccessControl::PerRequestAuthorization,
            revocation_propagation: HostingStorageRevocationPropagation::Immediate,
            max_cache_ttl_ms: 0,
            region: "local-controlled".into(),
            plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
        }
    }

    fn write_object(
        &self,
        data_dir: &Path,
        object_id: [u8; 16],
        bytes: &[u8],
    ) -> Result<String, HostingContentStoreError> {
        let objects = data_dir.join(HOSTING_CONTENT_DIR).join("objects");
        std::fs::create_dir_all(&objects).map_err(|_| HostingContentStoreError::Io)?;
        let name = format!("{}.bin", hex16(object_id));
        crate::persist::atomic_write(&objects, &name, bytes, None)
            .map_err(|_| HostingContentStoreError::Io)?;
        Ok(format!("objects/{name}"))
    }

    fn read_object(
        &self,
        data_dir: &Path,
        storage_ref: &str,
    ) -> Result<Vec<u8>, HostingContentStoreError> {
        let relative = validate_storage_ref(storage_ref)?;
        let path = data_dir.join(HOSTING_CONTENT_DIR).join(relative);
        std::fs::read(path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => HostingContentStoreError::NotFound,
            _ => HostingContentStoreError::Io,
        })
    }

    fn erase_object(
        &self,
        data_dir: &Path,
        storage_ref: &str,
    ) -> Result<bool, HostingContentStoreError> {
        let relative = validate_storage_ref(storage_ref)?;
        let path = data_dir.join(HOSTING_CONTENT_DIR).join(relative);
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(HostingContentStoreError::Io),
        }
    }
}

fn validate_storage_ref(storage_ref: &str) -> Result<PathBuf, HostingContentStoreError> {
    let components: Vec<_> = Path::new(storage_ref).components().collect();
    let [Component::Normal(objects), Component::Normal(name)] = components.as_slice() else {
        return Err(HostingContentStoreError::InvalidRef);
    };
    if *objects != "objects" {
        return Err(HostingContentStoreError::InvalidRef);
    }
    let name = name.to_str().ok_or(HostingContentStoreError::InvalidRef)?;
    let Some(hex) = name.strip_suffix(".bin") else {
        return Err(HostingContentStoreError::InvalidRef);
    };
    if hex.len() != 32 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(HostingContentStoreError::InvalidRef);
    }
    Ok(PathBuf::from("objects").join(name))
}

fn hex16(bytes: [u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}
