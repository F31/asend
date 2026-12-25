use crate::*;

pub(crate) fn put_preferences(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (base_revision, preferences) = parse_preferences_body(body)?;
    recheck_write_permission(state, token, origin)?;
    state
        .app
        .put_preferences(base_revision, &preferences)
        .map_err(api_failure)
}
