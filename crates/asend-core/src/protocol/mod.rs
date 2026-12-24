use std::fmt;

pub const MAX_CONTROL_FRAME: u32 = 65_536;
pub const MAX_DATA_FRAME: u32 = 4 * 1024 * 1024 + 1024;
const MAX_FIELD_NUMBER: u32 = 536_870_911;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    MissingLengthPrefix,
    ZeroLength,
    FrameTooLarge(u32),
    Truncated {
        needed: usize,
        available: usize,
    },
    TrailingBytes(usize),
    InvalidFieldNumber(u32),
    ReservedField(u32),
    InvalidWireType(u8),
    MalformedVarint,
    VarintOverflow {
        field: u32,
    },
    DuplicateField {
        field: u32,
    },
    MissingRequiredField {
        field: u32,
    },
    IncorrectWireType {
        field: u32,
        expected: u8,
        actual: u8,
    },
    InvalidUtf8 {
        field: u32,
    },
    UnknownFrameType(u32),
    UnsupportedFrameType(u32),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLengthPrefix => f.write_str("missing 4-byte length prefix"),
            Self::ZeroLength => f.write_str("zero-length frame"),
            Self::FrameTooLarge(n) => write!(f, "frame length {n} exceeds control limit"),
            Self::Truncated { needed, available } => {
                write!(f, "truncated input: needed {needed}, available {available}")
            }
            Self::TrailingBytes(n) => write!(f, "trailing bytes after frame: {n}"),
            Self::InvalidFieldNumber(n) => write!(f, "invalid field number {n}"),
            Self::ReservedField(n) => write!(f, "reserved field number {n}"),
            Self::InvalidWireType(w) => write!(f, "invalid wire type {w}"),
            Self::MalformedVarint => f.write_str("malformed varint"),
            Self::VarintOverflow { field } => write!(f, "varint overflows field {field}"),
            Self::DuplicateField { field } => write!(f, "duplicate singular field {field}"),
            Self::MissingRequiredField { field } => write!(f, "missing required field {field}"),
            Self::IncorrectWireType {
                field,
                expected,
                actual,
            } => {
                write!(f, "field {field} wire type {actual}, expected {expected}")
            }
            Self::InvalidUtf8 { field } => write!(f, "field {field} is not valid UTF-8"),
            Self::UnknownFrameType(t) => write!(f, "unknown frame type {t}"),
            Self::UnsupportedFrameType(t) => write!(f, "frame type {t} not decoded by codec"),
        }
    }
}

impl std::error::Error for DecodeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    pub frame_type: u32,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ping {
    pub nonce: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credit {
    pub stream_id: Vec<u8>,
    pub limit: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairInfo {
    pub domain_id: Vec<u8>,
    pub peer_id: Vec<u8>,
    pub nonce: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairConfirm {
    pub local_nonce: Vec<u8>,
    pub remote_nonce: Vec<u8>,
    pub decision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub message_id: Vec<u8>,
    pub result: u32,
    pub endpoint_id: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub transfer_id: Vec<u8>,
    pub manifest_id: Vec<u8>,
    pub count: u32,
    pub total_bytes: u64,
    pub block_bytes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub file_id: u32,
    pub path: String,
    pub size: u64,
    pub kind: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub transfer_id: Vec<u8>,
    pub page: u32,
    pub entries: Vec<Entry>,
    pub last: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accept {
    pub transfer_id: Vec<u8>,
    pub manifest_id: Vec<u8>,
    pub route_epoch: u64,
    pub ticket: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reject {
    pub transfer_id: Vec<u8>,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub transfer_id: Vec<u8>,
    pub route_epoch: u64,
    pub ticket: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub file_id: u32,
    pub offset: u64,
    pub digest: Vec<u8>,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resume {
    pub transfer_id: Vec<u8>,
    pub manifest_id: Vec<u8>,
    pub last_epoch: u64,
    pub resume_id: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeState {
    pub transfer_id: Vec<u8>,
    pub new_epoch: u64,
    pub file_id: u32,
    pub start: u64,
    pub end: u64,
    pub last: u32,
    pub resume_id: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub transfer_id: Vec<u8>,
    pub manifest_id: Vec<u8>,
    pub final_digest: Vec<u8>,
    pub route_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancel {
    pub transfer_id: Vec<u8>,
    pub route_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub transfer_id: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataMark {
    pub transfer_id: Vec<u8>,
    pub route_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub transfer_id: Vec<u8>,
    pub state: String,
    pub route_epoch: u64,
    pub reason: Option<String>,
    pub failed_file_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    pub major: u32,
    pub minor: u32,
    pub domain_id: Vec<u8>,
    pub peer_id: Vec<u8>,
    pub endpoint_id: Vec<u8>,
    pub instance_id: Vec<u8>,
    pub offered: Vec<String>,
    pub required: Vec<String>,
    pub max_control: u32,
    pub session_nonce: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agree {
    pub major: u32,
    pub minor: u32,
    pub selected: Vec<String>,
    pub max_control: u32,
    pub initiator_nonce: Vec<u8>,
    pub responder_nonce: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub message_id: Vec<u8>,
    pub conversation_id: Vec<u8>,
    pub target: Vec<u8>,
    pub kind: u32,
    pub content_type: String,
    pub content: Vec<u8>,
    pub created_ms: u64,
    pub ttl_seconds: u32,
    pub delivery: u32,
    pub correlation_id: Option<Vec<u8>>,
    pub group_epoch: Option<u64>,
    pub required: Vec<String>,
    pub hops_left: Option<u32>,
    pub operation: Option<String>,
    pub reply_mode: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Ping(Ping),
    Pong(Ping),
    Credit(Credit),
    PairInfo(PairInfo),
    PairConfirm(PairConfirm),
    Receipt(Receipt),
    Offer(Offer),
    Manifest(Manifest),
    Accept(Accept),
    Reject(Reject),
    Open(Open),
    Block(Block),
    Resume(Resume),
    ResumeState(ResumeState),
    Commit(Commit),
    Saved(Commit),
    Cancel(Cancel),
    Status(Status),
    DataEnd(DataMark),
    DataReady(DataMark),
    State(State),
    Hello(Hello),
    Agree(Agree),
    Envelope(Envelope),
}

impl Message {
    pub fn is_data_channel(&self) -> bool {
        matches!(self, Self::Open(_) | Self::Block(_) | Self::DataEnd(_))
    }

    pub fn frame_type(&self) -> u32 {
        match self {
            Self::Ping(_) => 5,
            Self::Pong(_) => 6,
            Self::Credit(_) => 43,
            Self::PairInfo(_) => 50,
            Self::PairConfirm(_) => 51,
            Self::Receipt(_) => 11,
            Self::Offer(_) => 20,
            Self::Manifest(_) => 21,
            Self::Accept(_) => 22,
            Self::Reject(_) => 23,
            Self::Open(_) => 24,
            Self::Block(_) => 25,
            Self::Resume(_) => 26,
            Self::ResumeState(_) => 27,
            Self::Commit(_) => 28,
            Self::Saved(_) => 29,
            Self::Cancel(_) => 30,
            Self::Status(_) => 31,
            Self::DataEnd(_) => 32,
            Self::DataReady(_) => 33,
            Self::State(_) => 34,
            Self::Hello(_) => 1,
            Self::Agree(_) => 2,
            Self::Envelope(_) => 10,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WireType {
    Varint = 0,
    Fixed64 = 1,
    LengthDelimited = 2,
    Fixed32 = 5,
}

impl WireType {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Varint),
            1 => Some(Self::Fixed64),
            2 => Some(Self::LengthDelimited),
            5 => Some(Self::Fixed32),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldRule {
    Must,
    Conditional,
    List,
}

#[derive(Debug, Clone, Copy)]
struct FieldSpec {
    number: u32,
    wire: WireType,
    rule: FieldRule,
    u32_scalar: bool,
    utf8: bool,
}

const fn must(number: u32, wire: WireType, u32_scalar: bool, utf8: bool) -> FieldSpec {
    FieldSpec {
        number,
        wire,
        rule: FieldRule::Must,
        u32_scalar,
        utf8,
    }
}

const fn cond(number: u32, wire: WireType, u32_scalar: bool, utf8: bool) -> FieldSpec {
    FieldSpec {
        number,
        wire,
        rule: FieldRule::Conditional,
        u32_scalar,
        utf8,
    }
}

const fn list(number: u32, wire: WireType, u32_scalar: bool, utf8: bool) -> FieldSpec {
    FieldSpec {
        number,
        wire,
        rule: FieldRule::List,
        u32_scalar,
        utf8,
    }
}

const FRAME_FIELDS: &[FieldSpec] = &[
    must(1, WireType::Varint, true, false),
    must(2, WireType::LengthDelimited, false, false),
];

const PING_FIELDS: &[FieldSpec] = &[must(1, WireType::Varint, true, false)];

const CREDIT_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, false, false),
];

const PAIR_INFO_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::LengthDelimited, false, false),
];

const PAIR_CONFIRM_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::Varint, true, false),
];

const RECEIPT_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, true, false),
    must(3, WireType::LengthDelimited, false, false),
];

const ENTRY_FIELDS: &[FieldSpec] = &[
    must(1, WireType::Varint, true, false),
    must(2, WireType::LengthDelimited, false, true),
    must(3, WireType::Varint, false, false),
    must(4, WireType::Varint, true, false),
];

const OFFER_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::Varint, true, false),
    must(4, WireType::Varint, false, false),
    must(5, WireType::Varint, true, false),
];
const MANIFEST_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, true, false),
    list(3, WireType::LengthDelimited, false, false),
    must(4, WireType::Varint, true, false),
];
const ACCEPT_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::Varint, false, false),
    must(4, WireType::LengthDelimited, false, false),
];
const REJECT_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, true),
];
const OPEN_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, false, false),
    must(3, WireType::LengthDelimited, false, false),
];
const BLOCK_FIELDS: &[FieldSpec] = &[
    must(1, WireType::Varint, true, false),
    must(2, WireType::Varint, false, false),
    must(3, WireType::LengthDelimited, false, false),
    must(4, WireType::LengthDelimited, false, false),
];
const RESUME_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::Varint, false, false),
    must(4, WireType::LengthDelimited, false, false),
];
const RESUME_STATE_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, false, false),
    must(3, WireType::Varint, true, false),
    must(4, WireType::Varint, false, false),
    must(5, WireType::Varint, false, false),
    must(6, WireType::Varint, true, false),
    must(7, WireType::LengthDelimited, false, false),
];
const COMMIT_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::LengthDelimited, false, false),
    must(4, WireType::Varint, false, false),
];
const CANCEL_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, false, false),
];
const STATUS_FIELDS: &[FieldSpec] = &[must(1, WireType::LengthDelimited, false, false)];
const DATA_MARK_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::Varint, false, false),
];
const STATE_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, true),
    must(3, WireType::Varint, false, false),
    cond(4, WireType::LengthDelimited, false, true),
    cond(5, WireType::Varint, true, false),
];

const HELLO_FIELDS: &[FieldSpec] = &[
    must(1, WireType::Varint, true, false),
    must(2, WireType::Varint, true, false),
    must(3, WireType::LengthDelimited, false, false),
    must(4, WireType::LengthDelimited, false, false),
    must(5, WireType::LengthDelimited, false, false),
    must(6, WireType::LengthDelimited, false, false),
    list(7, WireType::LengthDelimited, false, true),
    list(8, WireType::LengthDelimited, false, true),
    must(9, WireType::Varint, true, false),
    must(10, WireType::LengthDelimited, false, false),
];

const AGREE_FIELDS: &[FieldSpec] = &[
    must(1, WireType::Varint, true, false),
    must(2, WireType::Varint, true, false),
    list(3, WireType::LengthDelimited, false, true),
    must(4, WireType::Varint, true, false),
    must(5, WireType::LengthDelimited, false, false),
    must(6, WireType::LengthDelimited, false, false),
];

const ENVELOPE_FIELDS: &[FieldSpec] = &[
    must(1, WireType::LengthDelimited, false, false),
    must(2, WireType::LengthDelimited, false, false),
    must(3, WireType::LengthDelimited, false, false),
    must(4, WireType::Varint, true, false),
    must(5, WireType::LengthDelimited, false, true),
    must(6, WireType::LengthDelimited, false, false),
    must(7, WireType::Varint, false, false),
    must(8, WireType::Varint, true, false),
    must(9, WireType::Varint, true, false),
    cond(10, WireType::LengthDelimited, false, false),
    cond(11, WireType::Varint, false, false),
    list(12, WireType::LengthDelimited, false, true),
    cond(13, WireType::Varint, true, false),
    cond(14, WireType::LengthDelimited, false, true),
    cond(15, WireType::Varint, true, false),
];

// Frame type registry from contracts/frames.yaml (1.1-r2).
const KNOWN_FRAME_TYPES: &[u32] = &[
    1, 2, 3, 4, 5, 6, 10, 11, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 40, 41,
    42, 43, 44, 45, 46, 50, 51,
];

#[derive(Debug)]
enum RawValue<'a> {
    Varint(u64),
    Fixed64,
    Bytes(&'a [u8]),
    Fixed32,
}

struct RawField<'a> {
    number: u32,
    wire: WireType,
    value: RawValue<'a>,
}

struct ParsedField<'a> {
    number: u32,
    value: RawValue<'a>,
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64, DecodeError> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for i in 0..10 {
        let available = buf.len().saturating_sub(*pos);
        if available == 0 {
            return Err(DecodeError::Truncated {
                needed: 1,
                available: 0,
            });
        }
        let b = buf[*pos];
        *pos += 1;
        if i == 9 && b > 1 {
            return Err(DecodeError::MalformedVarint);
        }
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
    Err(DecodeError::MalformedVarint)
}

fn read_raw_field<'a>(buf: &'a [u8], pos: &mut usize) -> Result<RawField<'a>, DecodeError> {
    let tag = read_varint(buf, pos)?;
    if tag > u64::from(u32::MAX) {
        return Err(DecodeError::InvalidFieldNumber(u32::MAX));
    }
    let tag = tag as u32;
    let number = tag >> 3;
    let wire_bits = (tag & 7) as u8;
    if number == 0 || number > MAX_FIELD_NUMBER {
        return Err(DecodeError::InvalidFieldNumber(number));
    }
    if (190..=199).contains(&number) || (19_000..=19_999).contains(&number) {
        return Err(DecodeError::ReservedField(number));
    }
    let wire = WireType::from_u8(wire_bits).ok_or(DecodeError::InvalidWireType(wire_bits))?;
    let value = match wire {
        WireType::Varint => RawValue::Varint(read_varint(buf, pos)?),
        WireType::Fixed64 => {
            let available = buf.len().saturating_sub(*pos);
            if available < 8 {
                return Err(DecodeError::Truncated {
                    needed: 8,
                    available,
                });
            }
            *pos += 8;
            RawValue::Fixed64
        }
        WireType::LengthDelimited => {
            let len = read_varint(buf, pos)?;
            let len = usize::try_from(len).map_err(|_| DecodeError::Truncated {
                needed: usize::MAX,
                available: buf.len().saturating_sub(*pos),
            })?;
            let available = buf.len().saturating_sub(*pos);
            if len > available {
                return Err(DecodeError::Truncated {
                    needed: len,
                    available,
                });
            }
            let bytes = &buf[*pos..*pos + len];
            *pos += len;
            RawValue::Bytes(bytes)
        }
        WireType::Fixed32 => {
            let available = buf.len().saturating_sub(*pos);
            if available < 4 {
                return Err(DecodeError::Truncated {
                    needed: 4,
                    available,
                });
            }
            *pos += 4;
            RawValue::Fixed32
        }
    };
    Ok(RawField {
        number,
        wire,
        value,
    })
}

fn validate_message<'a>(
    body: &'a [u8],
    schema: &[FieldSpec],
) -> Result<Vec<ParsedField<'a>>, DecodeError> {
    let mut fields = Vec::new();
    let mut pos = 0usize;
    while pos < body.len() {
        let field = read_raw_field(body, &mut pos)?;
        if let Some(spec) = schema.iter().find(|s| s.number == field.number) {
            if spec.wire != field.wire {
                return Err(DecodeError::IncorrectWireType {
                    field: field.number,
                    expected: spec.wire as u8,
                    actual: field.wire as u8,
                });
            }
            if spec.rule != FieldRule::List
                && fields
                    .iter()
                    .any(|f: &ParsedField<'_>| f.number == field.number)
            {
                return Err(DecodeError::DuplicateField {
                    field: field.number,
                });
            }
            if spec.u32_scalar {
                if let RawValue::Varint(v) = field.value {
                    if v > u64::from(u32::MAX) {
                        return Err(DecodeError::VarintOverflow {
                            field: field.number,
                        });
                    }
                }
            }
            if spec.utf8 {
                if let RawValue::Bytes(bytes) = field.value {
                    if std::str::from_utf8(bytes).is_err() {
                        return Err(DecodeError::InvalidUtf8 {
                            field: field.number,
                        });
                    }
                }
            }
        }
        fields.push(ParsedField {
            number: field.number,
            value: field.value,
        });
    }
    for spec in schema {
        if spec.rule == FieldRule::Must && !fields.iter().any(|f| f.number == spec.number) {
            return Err(DecodeError::MissingRequiredField { field: spec.number });
        }
    }
    Ok(fields)
}

fn field_bytes(fields: &[ParsedField<'_>], n: u32) -> Result<Vec<u8>, DecodeError> {
    fields
        .iter()
        .find(|f| f.number == n)
        .and_then(|f| match &f.value {
            RawValue::Bytes(b) => Some(b.to_vec()),
            _ => None,
        })
        .ok_or(DecodeError::MissingRequiredField { field: n })
}

fn field_opt_bytes(fields: &[ParsedField<'_>], n: u32) -> Option<Vec<u8>> {
    fields
        .iter()
        .find(|f| f.number == n)
        .and_then(|f| match &f.value {
            RawValue::Bytes(b) => Some(b.to_vec()),
            _ => None,
        })
}

fn field_string(fields: &[ParsedField<'_>], n: u32) -> Result<String, DecodeError> {
    let bytes = field_bytes(fields, n)?;
    String::from_utf8(bytes).map_err(|_| DecodeError::InvalidUtf8 { field: n })
}

fn field_opt_string(fields: &[ParsedField<'_>], n: u32) -> Result<Option<String>, DecodeError> {
    match field_opt_bytes(fields, n) {
        Some(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| DecodeError::InvalidUtf8 { field: n }),
        None => Ok(None),
    }
}

fn field_strings(fields: &[ParsedField<'_>], n: u32) -> Result<Vec<String>, DecodeError> {
    let mut out = Vec::new();
    for f in fields.iter().filter(|f| f.number == n) {
        match &f.value {
            RawValue::Bytes(bytes) => {
                let s = std::str::from_utf8(bytes)
                    .map_err(|_| DecodeError::InvalidUtf8 { field: n })?;
                out.push(s.to_string());
            }
            _ => return Err(DecodeError::MissingRequiredField { field: n }),
        }
    }
    Ok(out)
}

fn field_bytes_list(fields: &[ParsedField<'_>], n: u32) -> Result<Vec<Vec<u8>>, DecodeError> {
    let mut out = Vec::new();
    for f in fields.iter().filter(|f| f.number == n) {
        match &f.value {
            RawValue::Bytes(bytes) => out.push(bytes.to_vec()),
            _ => return Err(DecodeError::MissingRequiredField { field: n }),
        }
    }
    Ok(out)
}

fn decode_entry_bytes(bytes: &[u8]) -> Result<Entry, DecodeError> {
    let fields = validate_message(bytes, ENTRY_FIELDS)?;
    Ok(Entry {
        file_id: field_u32(&fields, 1)?,
        path: field_string(&fields, 2)?,
        size: field_varint(&fields, 3)?,
        kind: field_u32(&fields, 4)?,
    })
}

fn field_varint(fields: &[ParsedField<'_>], n: u32) -> Result<u64, DecodeError> {
    fields
        .iter()
        .find(|f| f.number == n)
        .and_then(|f| match f.value {
            RawValue::Varint(v) => Some(v),
            _ => None,
        })
        .ok_or(DecodeError::MissingRequiredField { field: n })
}

fn field_opt_varint(fields: &[ParsedField<'_>], n: u32) -> Option<u64> {
    fields
        .iter()
        .find(|f| f.number == n)
        .and_then(|f| match f.value {
            RawValue::Varint(v) => Some(v),
            _ => None,
        })
}

fn field_u32(fields: &[ParsedField<'_>], n: u32) -> Result<u32, DecodeError> {
    Ok(field_varint(fields, n)? as u32)
}

fn field_opt_u32(fields: &[ParsedField<'_>], n: u32) -> Option<u32> {
    field_opt_varint(fields, n).map(|v| v as u32)
}

pub fn decode_frame(bytes: &[u8]) -> Result<DecodedFrame, DecodeError> {
    decode_frame_with_limit(bytes, MAX_CONTROL_FRAME)
}

pub fn decode_frame_with_limit(bytes: &[u8], max_len: u32) -> Result<DecodedFrame, DecodeError> {
    if bytes.len() < 4 {
        return Err(DecodeError::MissingLengthPrefix);
    }
    let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if len == 0 {
        return Err(DecodeError::ZeroLength);
    }
    if len > max_len {
        return Err(DecodeError::FrameTooLarge(len));
    }
    let payload = &bytes[4..];
    if payload.len() < len as usize {
        return Err(DecodeError::Truncated {
            needed: len as usize,
            available: payload.len(),
        });
    }
    if payload.len() > len as usize {
        return Err(DecodeError::TrailingBytes(payload.len() - len as usize));
    }
    let fields = validate_message(payload, FRAME_FIELDS)?;
    let frame_type = field_u32(&fields, 1)?;
    let body = field_bytes(&fields, 2)?;
    if !KNOWN_FRAME_TYPES.contains(&frame_type) {
        return Err(DecodeError::UnknownFrameType(frame_type));
    }
    Ok(DecodedFrame { frame_type, body })
}

pub fn decode_message(frame: &DecodedFrame) -> Result<Message, DecodeError> {
    match frame.frame_type {
        5 => {
            let fields = validate_message(&frame.body, PING_FIELDS)?;
            Ok(Message::Ping(Ping {
                nonce: field_u32(&fields, 1)?,
            }))
        }
        6 => {
            let fields = validate_message(&frame.body, PING_FIELDS)?;
            Ok(Message::Pong(Ping {
                nonce: field_u32(&fields, 1)?,
            }))
        }
        43 => {
            let fields = validate_message(&frame.body, CREDIT_FIELDS)?;
            Ok(Message::Credit(Credit {
                stream_id: field_bytes(&fields, 1)?,
                limit: field_varint(&fields, 2)?,
            }))
        }
        50 => {
            let fields = validate_message(&frame.body, PAIR_INFO_FIELDS)?;
            Ok(Message::PairInfo(PairInfo {
                domain_id: field_bytes(&fields, 1)?,
                peer_id: field_bytes(&fields, 2)?,
                nonce: field_bytes(&fields, 3)?,
            }))
        }
        51 => {
            let fields = validate_message(&frame.body, PAIR_CONFIRM_FIELDS)?;
            Ok(Message::PairConfirm(PairConfirm {
                local_nonce: field_bytes(&fields, 1)?,
                remote_nonce: field_bytes(&fields, 2)?,
                decision: field_u32(&fields, 3)?,
            }))
        }
        11 => {
            let fields = validate_message(&frame.body, RECEIPT_FIELDS)?;
            Ok(Message::Receipt(Receipt {
                message_id: field_bytes(&fields, 1)?,
                result: field_u32(&fields, 2)?,
                endpoint_id: field_bytes(&fields, 3)?,
            }))
        }
        20 => {
            let f = validate_message(&frame.body, OFFER_FIELDS)?;
            Ok(Message::Offer(Offer {
                transfer_id: field_bytes(&f, 1)?,
                manifest_id: field_bytes(&f, 2)?,
                count: field_u32(&f, 3)?,
                total_bytes: field_varint(&f, 4)?,
                block_bytes: field_u32(&f, 5)?,
            }))
        }
        21 => {
            let f = validate_message(&frame.body, MANIFEST_FIELDS)?;
            let mut entries = Vec::new();
            for raw in field_bytes_list(&f, 3)? {
                entries.push(decode_entry_bytes(&raw)?);
            }
            Ok(Message::Manifest(Manifest {
                transfer_id: field_bytes(&f, 1)?,
                page: field_u32(&f, 2)?,
                entries,
                last: field_u32(&f, 4)?,
            }))
        }
        22 => {
            let f = validate_message(&frame.body, ACCEPT_FIELDS)?;
            Ok(Message::Accept(Accept {
                transfer_id: field_bytes(&f, 1)?,
                manifest_id: field_bytes(&f, 2)?,
                route_epoch: field_varint(&f, 3)?,
                ticket: field_bytes(&f, 4)?,
            }))
        }
        23 => {
            let f = validate_message(&frame.body, REJECT_FIELDS)?;
            Ok(Message::Reject(Reject {
                transfer_id: field_bytes(&f, 1)?,
                code: field_string(&f, 2)?,
            }))
        }
        24 => {
            let f = validate_message(&frame.body, OPEN_FIELDS)?;
            Ok(Message::Open(Open {
                transfer_id: field_bytes(&f, 1)?,
                route_epoch: field_varint(&f, 2)?,
                ticket: field_bytes(&f, 3)?,
            }))
        }
        25 => {
            let f = validate_message(&frame.body, BLOCK_FIELDS)?;
            Ok(Message::Block(Block {
                file_id: field_u32(&f, 1)?,
                offset: field_varint(&f, 2)?,
                digest: field_bytes(&f, 3)?,
                data: field_bytes(&f, 4)?,
            }))
        }
        26 => {
            let f = validate_message(&frame.body, RESUME_FIELDS)?;
            Ok(Message::Resume(Resume {
                transfer_id: field_bytes(&f, 1)?,
                manifest_id: field_bytes(&f, 2)?,
                last_epoch: field_varint(&f, 3)?,
                resume_id: field_bytes(&f, 4)?,
            }))
        }
        27 => {
            let f = validate_message(&frame.body, RESUME_STATE_FIELDS)?;
            Ok(Message::ResumeState(ResumeState {
                transfer_id: field_bytes(&f, 1)?,
                new_epoch: field_varint(&f, 2)?,
                file_id: field_u32(&f, 3)?,
                start: field_varint(&f, 4)?,
                end: field_varint(&f, 5)?,
                last: field_u32(&f, 6)?,
                resume_id: field_bytes(&f, 7)?,
            }))
        }
        28 => {
            let f = validate_message(&frame.body, COMMIT_FIELDS)?;
            Ok(Message::Commit(Commit {
                transfer_id: field_bytes(&f, 1)?,
                manifest_id: field_bytes(&f, 2)?,
                final_digest: field_bytes(&f, 3)?,
                route_epoch: field_varint(&f, 4)?,
            }))
        }
        29 => {
            let f = validate_message(&frame.body, COMMIT_FIELDS)?;
            Ok(Message::Saved(Commit {
                transfer_id: field_bytes(&f, 1)?,
                manifest_id: field_bytes(&f, 2)?,
                final_digest: field_bytes(&f, 3)?,
                route_epoch: field_varint(&f, 4)?,
            }))
        }
        30 => {
            let f = validate_message(&frame.body, CANCEL_FIELDS)?;
            Ok(Message::Cancel(Cancel {
                transfer_id: field_bytes(&f, 1)?,
                route_epoch: field_varint(&f, 2)?,
            }))
        }
        31 => {
            let f = validate_message(&frame.body, STATUS_FIELDS)?;
            Ok(Message::Status(Status {
                transfer_id: field_bytes(&f, 1)?,
            }))
        }
        32 => {
            let f = validate_message(&frame.body, DATA_MARK_FIELDS)?;
            Ok(Message::DataEnd(DataMark {
                transfer_id: field_bytes(&f, 1)?,
                route_epoch: field_varint(&f, 2)?,
            }))
        }
        33 => {
            let f = validate_message(&frame.body, DATA_MARK_FIELDS)?;
            Ok(Message::DataReady(DataMark {
                transfer_id: field_bytes(&f, 1)?,
                route_epoch: field_varint(&f, 2)?,
            }))
        }
        34 => {
            let f = validate_message(&frame.body, STATE_FIELDS)?;
            Ok(Message::State(State {
                transfer_id: field_bytes(&f, 1)?,
                state: field_string(&f, 2)?,
                route_epoch: field_varint(&f, 3)?,
                reason: field_opt_string(&f, 4)?,
                failed_file_id: field_opt_u32(&f, 5),
            }))
        }
        1 => {
            let fields = validate_message(&frame.body, HELLO_FIELDS)?;
            Ok(Message::Hello(Hello {
                major: field_u32(&fields, 1)?,
                minor: field_u32(&fields, 2)?,
                domain_id: field_bytes(&fields, 3)?,
                peer_id: field_bytes(&fields, 4)?,
                endpoint_id: field_bytes(&fields, 5)?,
                instance_id: field_bytes(&fields, 6)?,
                offered: field_strings(&fields, 7)?,
                required: field_strings(&fields, 8)?,
                max_control: field_u32(&fields, 9)?,
                session_nonce: field_bytes(&fields, 10)?,
            }))
        }
        2 => {
            let fields = validate_message(&frame.body, AGREE_FIELDS)?;
            Ok(Message::Agree(Agree {
                major: field_u32(&fields, 1)?,
                minor: field_u32(&fields, 2)?,
                selected: field_strings(&fields, 3)?,
                max_control: field_u32(&fields, 4)?,
                initiator_nonce: field_bytes(&fields, 5)?,
                responder_nonce: field_bytes(&fields, 6)?,
            }))
        }
        10 => {
            let fields = validate_message(&frame.body, ENVELOPE_FIELDS)?;
            Ok(Message::Envelope(Envelope {
                message_id: field_bytes(&fields, 1)?,
                conversation_id: field_bytes(&fields, 2)?,
                target: field_bytes(&fields, 3)?,
                kind: field_u32(&fields, 4)?,
                content_type: field_string(&fields, 5)?,
                content: field_bytes(&fields, 6)?,
                created_ms: field_varint(&fields, 7)?,
                ttl_seconds: field_u32(&fields, 8)?,
                delivery: field_u32(&fields, 9)?,
                correlation_id: field_opt_bytes(&fields, 10),
                group_epoch: field_opt_varint(&fields, 11),
                required: field_strings(&fields, 12)?,
                hops_left: field_opt_u32(&fields, 13),
                operation: field_opt_string(&fields, 14)?,
                reply_mode: field_opt_u32(&fields, 15),
            }))
        }
        other => Err(DecodeError::UnsupportedFrameType(other)),
    }
}

pub struct FrameStream {
    buf: Vec<u8>,
    max_frame: u32,
}

impl FrameStream {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            max_frame: MAX_CONTROL_FRAME,
        }
    }

    pub fn push(&mut self, input: &[u8]) -> Result<Vec<DecodedFrame>, DecodeError> {
        self.buf.extend_from_slice(input);
        let mut frames = Vec::new();
        loop {
            if self.buf.len() < 4 {
                break;
            }
            let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
            if len == 0 {
                self.buf.clear();
                return Err(DecodeError::ZeroLength);
            }
            if len > self.max_frame {
                self.buf.clear();
                return Err(DecodeError::FrameTooLarge(len));
            }
            let total = 4 + len as usize;
            if self.buf.len() < total {
                break;
            }
            let frame = match decode_frame(&self.buf[..total]) {
                Ok(frame) => frame,
                Err(err) => {
                    self.buf.clear();
                    return Err(err);
                }
            };
            frames.push(frame);
            self.buf.drain(..total);
        }
        Ok(frames)
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
}

impl Default for FrameStream {
    fn default() -> Self {
        Self::new()
    }
}

fn encode_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn encode_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3 | 2), out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn encode_varint_field(field: u32, value: u64, out: &mut Vec<u8>) {
    encode_varint(u64::from(field << 3), out);
    encode_varint(value, out);
}

pub fn encode_frame(frame_type: u32, body: &[u8]) -> Result<Vec<u8>, DecodeError> {
    encode_frame_with_limit(frame_type, body, MAX_CONTROL_FRAME)
}

pub fn encode_frame_with_limit(
    frame_type: u32,
    body: &[u8],
    max_len: u32,
) -> Result<Vec<u8>, DecodeError> {
    let mut payload = Vec::new();
    encode_varint_field(1, u64::from(frame_type), &mut payload);
    encode_bytes_field(2, body, &mut payload);
    let len = u32::try_from(payload.len()).map_err(|_| DecodeError::FrameTooLarge(u32::MAX))?;
    if len == 0 || len > max_len {
        return Err(DecodeError::FrameTooLarge(len));
    }
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn encode_pair_info_frame(
    domain_id: &[u8; 16],
    peer_id: &[u8; 16],
    nonce: &[u8; 16],
) -> Vec<u8> {
    let mut body = Vec::new();
    encode_bytes_field(1, domain_id, &mut body);
    encode_bytes_field(2, peer_id, &mut body);
    encode_bytes_field(3, nonce, &mut body);
    encode_frame(50, &body).expect("pair info frame is fixed size and within limit")
}

pub fn encode_pair_confirm_frame(
    local_nonce: [u8; 16],
    remote_nonce: [u8; 16],
    decision: u32,
) -> Vec<u8> {
    let mut body = Vec::new();
    encode_bytes_field(1, &local_nonce, &mut body);
    encode_bytes_field(2, &remote_nonce, &mut body);
    encode_varint_field(3, u64::from(decision), &mut body);
    encode_frame(51, &body).expect("pair confirm frame is fixed size and within limit")
}

pub fn encode_message(message: &Message) -> Result<Vec<u8>, DecodeError> {
    encode_message_with_limit(message, MAX_CONTROL_FRAME)
}

pub fn message_frame_len(message: &Message) -> Result<usize, DecodeError> {
    let limit = if message.is_data_channel() {
        MAX_DATA_FRAME
    } else {
        MAX_CONTROL_FRAME
    };
    encode_message_with_limit(message, limit).map(|frame| frame.len())
}

pub fn encode_message_with_limit(message: &Message, max_len: u32) -> Result<Vec<u8>, DecodeError> {
    let mut body = Vec::new();
    match message {
        Message::Ping(p) | Message::Pong(p) => {
            encode_varint_field(1, u64::from(p.nonce), &mut body)
        }
        Message::Credit(c) => {
            encode_bytes_field(1, &c.stream_id, &mut body);
            encode_varint_field(2, c.limit, &mut body);
        }
        Message::PairInfo(p) => {
            encode_bytes_field(1, &p.domain_id, &mut body);
            encode_bytes_field(2, &p.peer_id, &mut body);
            encode_bytes_field(3, &p.nonce, &mut body);
        }
        Message::PairConfirm(p) => {
            encode_bytes_field(1, &p.local_nonce, &mut body);
            encode_bytes_field(2, &p.remote_nonce, &mut body);
            encode_varint_field(3, u64::from(p.decision), &mut body);
        }
        Message::Receipt(r) => {
            encode_bytes_field(1, &r.message_id, &mut body);
            encode_varint_field(2, u64::from(r.result), &mut body);
            encode_bytes_field(3, &r.endpoint_id, &mut body);
        }
        Message::Offer(o) => {
            encode_bytes_field(1, &o.transfer_id, &mut body);
            encode_bytes_field(2, &o.manifest_id, &mut body);
            encode_varint_field(3, u64::from(o.count), &mut body);
            encode_varint_field(4, o.total_bytes, &mut body);
            encode_varint_field(5, u64::from(o.block_bytes), &mut body);
        }
        Message::Manifest(m) => {
            encode_bytes_field(1, &m.transfer_id, &mut body);
            encode_varint_field(2, u64::from(m.page), &mut body);
            for e in &m.entries {
                let mut eb = Vec::new();
                encode_varint_field(1, u64::from(e.file_id), &mut eb);
                encode_bytes_field(2, e.path.as_bytes(), &mut eb);
                encode_varint_field(3, e.size, &mut eb);
                encode_varint_field(4, u64::from(e.kind), &mut eb);
                encode_bytes_field(3, &eb, &mut body);
            }
            encode_varint_field(4, u64::from(m.last), &mut body);
        }
        Message::Accept(a) => {
            encode_bytes_field(1, &a.transfer_id, &mut body);
            encode_bytes_field(2, &a.manifest_id, &mut body);
            encode_varint_field(3, a.route_epoch, &mut body);
            encode_bytes_field(4, &a.ticket, &mut body);
        }
        Message::Reject(r) => {
            encode_bytes_field(1, &r.transfer_id, &mut body);
            encode_bytes_field(2, r.code.as_bytes(), &mut body);
        }
        Message::Open(o) => {
            encode_bytes_field(1, &o.transfer_id, &mut body);
            encode_varint_field(2, o.route_epoch, &mut body);
            encode_bytes_field(3, &o.ticket, &mut body);
        }
        Message::Block(b) => {
            encode_varint_field(1, u64::from(b.file_id), &mut body);
            encode_varint_field(2, b.offset, &mut body);
            encode_bytes_field(3, &b.digest, &mut body);
            encode_bytes_field(4, &b.data, &mut body);
        }
        Message::Resume(r) => {
            encode_bytes_field(1, &r.transfer_id, &mut body);
            encode_bytes_field(2, &r.manifest_id, &mut body);
            encode_varint_field(3, r.last_epoch, &mut body);
            encode_bytes_field(4, &r.resume_id, &mut body);
        }
        Message::ResumeState(r) => {
            encode_bytes_field(1, &r.transfer_id, &mut body);
            encode_varint_field(2, r.new_epoch, &mut body);
            encode_varint_field(3, u64::from(r.file_id), &mut body);
            encode_varint_field(4, r.start, &mut body);
            encode_varint_field(5, r.end, &mut body);
            encode_varint_field(6, u64::from(r.last), &mut body);
            encode_bytes_field(7, &r.resume_id, &mut body);
        }
        Message::Commit(c) | Message::Saved(c) => {
            encode_bytes_field(1, &c.transfer_id, &mut body);
            encode_bytes_field(2, &c.manifest_id, &mut body);
            encode_bytes_field(3, &c.final_digest, &mut body);
            encode_varint_field(4, c.route_epoch, &mut body);
        }
        Message::Cancel(c) => {
            encode_bytes_field(1, &c.transfer_id, &mut body);
            encode_varint_field(2, c.route_epoch, &mut body);
        }
        Message::Status(s) => {
            encode_bytes_field(1, &s.transfer_id, &mut body);
        }
        Message::DataEnd(m) | Message::DataReady(m) => {
            encode_bytes_field(1, &m.transfer_id, &mut body);
            encode_varint_field(2, m.route_epoch, &mut body);
        }
        Message::State(s) => {
            encode_bytes_field(1, &s.transfer_id, &mut body);
            encode_bytes_field(2, s.state.as_bytes(), &mut body);
            encode_varint_field(3, s.route_epoch, &mut body);
            if let Some(r) = &s.reason {
                encode_bytes_field(4, r.as_bytes(), &mut body);
            }
            if let Some(id) = s.failed_file_id {
                encode_varint_field(5, u64::from(id), &mut body);
            }
        }
        Message::Hello(h) => {
            encode_varint_field(1, u64::from(h.major), &mut body);
            encode_varint_field(2, u64::from(h.minor), &mut body);
            encode_bytes_field(3, &h.domain_id, &mut body);
            encode_bytes_field(4, &h.peer_id, &mut body);
            encode_bytes_field(5, &h.endpoint_id, &mut body);
            encode_bytes_field(6, &h.instance_id, &mut body);
            for item in &h.offered {
                encode_bytes_field(7, item.as_bytes(), &mut body);
            }
            for item in &h.required {
                encode_bytes_field(8, item.as_bytes(), &mut body);
            }
            encode_varint_field(9, u64::from(h.max_control), &mut body);
            encode_bytes_field(10, &h.session_nonce, &mut body);
        }
        Message::Agree(a) => {
            encode_varint_field(1, u64::from(a.major), &mut body);
            encode_varint_field(2, u64::from(a.minor), &mut body);
            for item in &a.selected {
                encode_bytes_field(3, item.as_bytes(), &mut body);
            }
            encode_varint_field(4, u64::from(a.max_control), &mut body);
            encode_bytes_field(5, &a.initiator_nonce, &mut body);
            encode_bytes_field(6, &a.responder_nonce, &mut body);
        }
        Message::Envelope(e) => {
            encode_bytes_field(1, &e.message_id, &mut body);
            encode_bytes_field(2, &e.conversation_id, &mut body);
            encode_bytes_field(3, &e.target, &mut body);
            encode_varint_field(4, u64::from(e.kind), &mut body);
            encode_bytes_field(5, e.content_type.as_bytes(), &mut body);
            encode_bytes_field(6, &e.content, &mut body);
            encode_varint_field(7, e.created_ms, &mut body);
            encode_varint_field(8, u64::from(e.ttl_seconds), &mut body);
            encode_varint_field(9, u64::from(e.delivery), &mut body);
            if let Some(v) = &e.correlation_id {
                encode_bytes_field(10, v, &mut body);
            }
            if let Some(v) = e.group_epoch {
                encode_varint_field(11, v, &mut body);
            }
            for item in &e.required {
                encode_bytes_field(12, item.as_bytes(), &mut body);
            }
            if let Some(v) = e.hops_left {
                encode_varint_field(13, u64::from(v), &mut body);
            }
            if let Some(v) = &e.operation {
                encode_bytes_field(14, v.as_bytes(), &mut body);
            }
            if let Some(v) = e.reply_mode {
                encode_varint_field(15, u64::from(v), &mut body);
            }
        }
    }
    encode_frame_with_limit(message.frame_type(), &body, max_len)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalChannel {
    C,
    M,
    D,
    Pair,
    Deny,
    Unknown,
}

pub fn channel_for_frame(frame_type: u32) -> LogicalChannel {
    match frame_type {
        50 | 51 => LogicalChannel::Pair,
        3 => LogicalChannel::Deny,
        1 | 2 | 4 | 5 | 6 | 11 | 20 | 21 | 22 | 23 | 26 | 27 | 28 | 29 | 30 | 31 | 33 | 34 | 40
        | 41 | 43 | 46 => LogicalChannel::C,
        10 | 42 | 44 | 45 => LogicalChannel::M,
        24 | 25 | 32 => LogicalChannel::D,
        _ => LogicalChannel::Unknown,
    }
}
