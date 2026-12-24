use std::fmt;

pub const MAX_SELECTED_SOURCES: usize = 20;
pub const MAX_SOURCE_BYTES: usize = 8192;
pub const MAX_TOTAL_BYTES: usize = 32_768;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub id: [u8; 16],
    pub version: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    pub source_id: [u8; 16],
    pub version: u64,
    pub locator: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub text: String,
    pub citations: Vec<Citation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftKind {
    Summary,
    Announcement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistDraft {
    pub kind: DraftKind,
    pub audience: String,
    pub claims: Vec<Claim>,
    pub requires_confirmation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedDraft {
    pub kind: DraftKind,
    pub audience: String,
    pub claims: Vec<Claim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistError {
    EmptySelection,
    TooManySources,
    SourceTooLarge,
    TotalTooLarge,
    EmptyAudience,
    BadSource,
    SourceUnavailable,
    NotConfirmed,
}

impl fmt::Display for AssistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySelection => f.write_str("no selected material"),
            Self::TooManySources => f.write_str("too many selected sources"),
            Self::SourceTooLarge => f.write_str("source exceeds size limit"),
            Self::TotalTooLarge => f.write_str("selection exceeds total size limit"),
            Self::EmptyAudience => f.write_str("audience is required"),
            Self::BadSource => f.write_str("invalid source"),
            Self::SourceUnavailable => f.write_str("source is not currently available"),
            Self::NotConfirmed => f.write_str("explicit confirmation is required"),
        }
    }
}

impl std::error::Error for AssistError {}

pub trait SourceAccess {
    fn can_read(&self, source_id: [u8; 16], version: u64) -> bool;
}

pub fn generate_draft(
    kind: DraftKind,
    sources: &[Source],
    audience: &str,
    access: &dyn SourceAccess,
) -> Result<AssistDraft, AssistError> {
    if audience.trim().is_empty() {
        return Err(AssistError::EmptyAudience);
    }
    if sources.is_empty() {
        return Err(AssistError::EmptySelection);
    }
    if sources.len() > MAX_SELECTED_SOURCES {
        return Err(AssistError::TooManySources);
    }
    let mut total = 0usize;
    for source in sources {
        if source.id.iter().all(|b| *b == 0) || source.version == 0 {
            return Err(AssistError::BadSource);
        }
        if source.text.len() > MAX_SOURCE_BYTES {
            return Err(AssistError::SourceTooLarge);
        }
        total = total
            .checked_add(source.text.len())
            .ok_or(AssistError::TotalTooLarge)?;
        if total > MAX_TOTAL_BYTES {
            return Err(AssistError::TotalTooLarge);
        }
        if !access.can_read(source.id, source.version) {
            return Err(AssistError::SourceUnavailable);
        }
    }
    let mut claims = Vec::new();
    for source in sources {
        for unit in split_units(&source.text) {
            claims.push(Claim {
                text: unit.text.clone(),
                citations: vec![Citation {
                    source_id: source.id,
                    version: source.version,
                    locator: format!("chars:{}-{}", unit.start, unit.end),
                }],
            });
        }
    }
    Ok(AssistDraft {
        kind,
        audience: audience.to_string(),
        claims,
        requires_confirmation: true,
    })
}

struct Unit {
    text: String,
    start: usize,
    end: usize,
}

fn split_units(text: &str) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut start = 0usize;
    let mut chars = text.chars().enumerate().peekable();
    while let Some((index, ch)) = chars.next() {
        let boundary = matches!(ch, '\n' | '。' | '!' | '?' | '！' | '？');
        if boundary || chars.peek().is_none() {
            let end = index + 1;
            let piece = text
                .chars()
                .skip(start)
                .take(end - start)
                .collect::<String>();
            let trimmed = piece.trim();
            if !trimmed.is_empty() {
                units.push(Unit {
                    text: trimmed.to_string(),
                    start,
                    end,
                });
            }
            start = end;
        }
    }
    units
}

pub fn open_citation(
    citation: &Citation,
    source: &Source,
    access: &dyn SourceAccess,
) -> Result<(), AssistError> {
    if citation.source_id != source.id || citation.version != source.version {
        return Err(AssistError::SourceUnavailable);
    }
    if !access.can_read(source.id, source.version) {
        return Err(AssistError::SourceUnavailable);
    }
    if !citation.locator.starts_with("chars:") {
        return Err(AssistError::BadSource);
    }
    Ok(())
}

pub fn confirm_draft(
    draft: &AssistDraft,
    sources: &[Source],
    access: &dyn SourceAccess,
    confirmed: bool,
) -> Result<ConfirmedDraft, AssistError> {
    if !confirmed {
        return Err(AssistError::NotConfirmed);
    }
    for claim in &draft.claims {
        for citation in &claim.citations {
            let source = sources
                .iter()
                .find(|source| {
                    source.id == citation.source_id && source.version == citation.version
                })
                .ok_or(AssistError::SourceUnavailable)?;
            open_citation(citation, source, access)?;
        }
    }
    Ok(ConfirmedDraft {
        kind: draft.kind,
        audience: draft.audience.clone(),
        claims: draft.claims.clone(),
    })
}
