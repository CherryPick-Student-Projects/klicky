//! Windows-only control messages. Decoding is not peer authentication or an
//! acknowledgment of process exit. The transport must verify the pipe's server
//! process and apply one deadline across connection, I/O and command completion.
use std::fmt;

use serde::{Deserialize, Serialize};

use super::paths::validate_pack_name;

pub const PROTOCOL_MAJOR: u32 = 1;
/// Payload limits exclude the single terminating newline.
pub const MAX_REQUEST_BYTES: usize = 4096;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024;
const MAX_ERROR_BYTES: usize = 512;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    // Empty struct variants enforce unknown-field rejection in Serde's tagged form.
    Stop {},
    Audio {
        command: crate::audio::AudioCommand,
    },
    /// Installer-only stop with an atomic account of the temporary user pause.
    PrepareUpdate {},
    Switch {
        pack: String,
    },
    Volume {
        level: f32,
    },
    Status {},
    Diagnostics {},
    Pause {
        paused: bool,
    },
    Quiet {
        command: crate::quiet::control::Command,
    },
    RetryAudio {},
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub protocol: u32,
    pub request_id: u64,
    pub command: Command,
}

impl Request {
    pub fn new(request_id: u64, command: Command) -> Self {
        Self {
            protocol: PROTOCOL_MAJOR,
            request_id,
            command,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        self.validate()?;
        encode(self, MAX_REQUEST_BYTES)
    }

    pub fn decode(frame: &[u8]) -> Result<Self, ProtocolError> {
        let payload = payload(frame, MAX_REQUEST_BYTES)?;
        check_header(payload)?;
        let request: Self = decode(payload)?;
        request.validate()?;
        Ok(request)
    }

    pub(super) fn validate(&self) -> Result<(), ProtocolError> {
        validate_header(self.protocol, self.request_id)?;
        match &self.command {
            Command::Quiet { command } => command
                .validate()
                .map_err(|_| ProtocolError::InvalidPayload("invalid quiet request")),
            Command::Audio { command } => command
                .validate()
                .map_err(|_| ProtocolError::InvalidPayload("invalid audio request")),
            Command::Switch { pack } => validate_pack(pack),
            Command::Volume { level } => validate_volume(*level),
            _ => Ok(()),
        }
    }
}

/// Bind this to the actual pipe-server process handle and creation time.
/// The per-start random nonce distinguishes instances; it is not a credential.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceIdentity {
    pub pid: u32,
    pub creation_time: u64,
    pub nonce: [u8; 16],
}

impl InstanceIdentity {
    pub(super) fn validate(&self) -> Result<(), ProtocolError> {
        if self.pid == 0 || self.creation_time == 0 || self.nonce == [0; 16] {
            return Err(ProtocolError::InvalidPayload("invalid instance identity"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    Starting,
    Ready,
    Paused,
    WaitingForAudio,
    Recovering,
    Failed,
    Stopping,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub state: EngineState,
    pub sound_pack: String,
    pub volume: f32,
}

/// Aggregate counters only; no key identities, text or per-event timestamps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputDiagnostics {
    pub sent: u64,
    pub repeats: u64,
    pub stale: u64,
    pub overflow: u64,
    pub overruns: u64,
    pub device_changes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticCounters {
    /// None when the input backend is not present, including late shutdown.
    pub input: Option<InputDiagnostics>,
    pub dispatched: u64,
    pub engine_stale: u64,
    pub obsolete_epoch: u64,
    pub voice_drops: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateState {
    /// False if shutdown was already requested before preparation was handled.
    pub restart: bool,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Busy,
    Timeout,
    ProtocolMismatch,
    InvalidRequest,
    InvalidPack,
    PersistenceFailure,
    Unavailable,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Quiet {
        quiet: crate::quiet::control::Status,
    },
    Outputs {
        outputs: crate::audio::OutputList,
    },
    Audio {
        audio: crate::audio::AudioStatus,
    },
    Success {
        snapshot: Snapshot,
    },
    Diagnostics {
        snapshot: Snapshot,
        counters: DiagnosticCounters,
    },
    UpdatePrepared {
        state: UpdateState,
    },
    Failure {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub protocol: u32,
    pub request_id: u64,
    pub instance: InstanceIdentity,
    pub outcome: Outcome,
}

impl Response {
    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        self.validate()?;
        encode(self, MAX_RESPONSE_BYTES)
    }

    pub fn decode(frame: &[u8]) -> Result<Self, ProtocolError> {
        let payload = payload(frame, MAX_RESPONSE_BYTES)?;
        check_header(payload)?;
        let response: Self = decode(payload)?;
        response.validate()?;
        Ok(response)
    }

    /// The expected identity must come from a verified server, not a PID file.
    /// A Stop success is acceptance only; wait on that server's process handle.
    pub fn validate_for(
        &self,
        request: &Request,
        expected: &InstanceIdentity,
    ) -> Result<(), ProtocolError> {
        request.validate()?;
        self.validate()?;
        if self.request_id != request.request_id {
            return Err(ProtocolError::RequestMismatch);
        }
        if &self.instance != expected {
            return Err(ProtocolError::InstanceMismatch);
        }
        match (&request.command, &self.outcome) {
            (Command::Quiet { .. }, Outcome::Quiet { .. } | Outcome::Failure { .. }) => {}
            (Command::Quiet { .. }, _) | (_, Outcome::Quiet { .. }) => {
                return Err(ProtocolError::InvalidPayload("unexpected quiet response"));
            }
            (
                Command::PrepareUpdate {},
                Outcome::UpdatePrepared { .. } | Outcome::Failure { .. },
            )
            | (Command::Diagnostics {}, Outcome::Diagnostics { .. } | Outcome::Failure { .. }) => {}
            (Command::PrepareUpdate {}, _) | (_, Outcome::UpdatePrepared { .. }) => {
                return Err(ProtocolError::InvalidPayload(
                    "unexpected update preparation response",
                ));
            }
            (Command::Diagnostics {}, _) | (_, Outcome::Diagnostics { .. }) => {
                return Err(ProtocolError::InvalidPayload(
                    "unexpected diagnostics response",
                ));
            }
            (
                Command::Audio {
                    command: crate::audio::AudioCommand::Outputs,
                },
                Outcome::Outputs { .. } | Outcome::Failure { .. },
            ) => {}
            (
                Command::Audio {
                    command: crate::audio::AudioCommand::Outputs,
                },
                _,
            )
            | (_, Outcome::Outputs { .. }) => {
                return Err(ProtocolError::InvalidPayload(
                    "unexpected output list response",
                ))
            }
            (Command::Audio { .. }, Outcome::Audio { .. } | Outcome::Failure { .. }) => {}
            (Command::Audio { .. }, _) | (_, Outcome::Audio { .. }) => {
                return Err(ProtocolError::InvalidPayload("unexpected audio response"))
            }
            _ => {}
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), ProtocolError> {
        validate_header(self.protocol, self.request_id)?;
        self.instance.validate()?;
        match &self.outcome {
            Outcome::Quiet { quiet } => quiet
                .validate()
                .map_err(|_| ProtocolError::InvalidPayload("invalid quiet state")),
            Outcome::Outputs { outputs } => outputs
                .validate()
                .map_err(|_| ProtocolError::InvalidPayload("invalid audio-output list")),
            Outcome::Audio { audio } => audio
                .validate()
                .map_err(|_| ProtocolError::InvalidPayload("invalid audio state")),
            Outcome::UpdatePrepared { .. } => Ok(()),
            Outcome::Success { snapshot } | Outcome::Diagnostics { snapshot, .. } => {
                validate_pack(&snapshot.sound_pack)?;
                validate_volume(snapshot.volume)
            }
            Outcome::Failure { message, .. } => {
                if message.is_empty() || message.len() > MAX_ERROR_BYTES {
                    return Err(ProtocolError::InvalidPayload("invalid error message size"));
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProtocolError {
    TooLarge { limit: usize },
    IncompleteFrame,
    TrailingData,
    RejectedFrame,
    InvalidMessage,
    InvalidPayload(&'static str),
    ProtocolMismatch { received: u32, request_id: u64 },
    RequestMismatch,
    InstanceMismatch,
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit } => write!(f, "control payload exceeds {limit} bytes"),
            Self::IncompleteFrame => f.write_str("incomplete control frame"),
            Self::TrailingData => f.write_str("only one control message is allowed per connection"),
            Self::RejectedFrame => f.write_str("control frame was already rejected"),
            Self::InvalidMessage => f.write_str("invalid control message"),
            Self::InvalidPayload(reason) => f.write_str(reason),
            Self::ProtocolMismatch { received, .. } => {
                write!(
                    f,
                    "unsupported control protocol {received}; expected {PROTOCOL_MAJOR}"
                )
            }
            Self::RequestMismatch => f.write_str("control response request ID does not match"),
            Self::InstanceMismatch => f.write_str("control response instance does not match"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Incremental one-message buffer. Oversize/trailing-data failures are terminal.
/// This only frames bytes; callers still decode/validate and enforce a deadline.
pub struct FrameBuffer {
    bytes: Vec<u8>,
    limit: usize,
    complete: bool,
    rejected: bool,
}

impl FrameBuffer {
    pub fn request() -> Self {
        Self::new(MAX_REQUEST_BYTES)
    }

    pub fn response() -> Self {
        Self::new(MAX_RESPONSE_BYTES)
    }

    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit + 1),
            limit,
            complete: false,
            rejected: false,
        }
    }

    /// True means a complete frame; close after its one request/response exchange.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<bool, ProtocolError> {
        if self.rejected {
            return Err(ProtocolError::RejectedFrame);
        }
        let result = self.append(chunk);
        if result.is_err() {
            self.rejected = true;
        }
        result
    }

    fn append(&mut self, chunk: &[u8]) -> Result<bool, ProtocolError> {
        if chunk.is_empty() {
            return Ok(self.complete);
        }
        if self.complete {
            return Err(ProtocolError::TrailingData);
        }
        let newline = chunk.iter().position(|byte| *byte == b'\n');
        if newline.is_some_and(|index| index + 1 != chunk.len()) {
            return Err(ProtocolError::TrailingData);
        }
        let payload_len = chunk.len() - usize::from(newline.is_some());
        if payload_len > self.limit - self.bytes.len() {
            return Err(ProtocolError::TooLarge { limit: self.limit });
        }
        self.bytes.extend_from_slice(chunk);
        self.complete = newline.is_some();
        Ok(self.complete)
    }

    pub fn finish(self) -> Result<Vec<u8>, ProtocolError> {
        if self.rejected {
            return Err(ProtocolError::RejectedFrame);
        }
        if !self.complete {
            return Err(ProtocolError::IncompleteFrame);
        }
        Ok(self.bytes)
    }
}

fn validate_header(protocol: u32, request_id: u64) -> Result<(), ProtocolError> {
    if request_id == 0 {
        return Err(ProtocolError::InvalidPayload("request ID must be nonzero"));
    }
    if protocol != PROTOCOL_MAJOR {
        return Err(ProtocolError::ProtocolMismatch {
            received: protocol,
            request_id,
        });
    }
    Ok(())
}

fn check_header(payload: &[u8]) -> Result<(), ProtocolError> {
    #[derive(Deserialize)]
    struct Header {
        protocol: u32,
        request_id: u64,
    }
    // Read the envelope before its body so a future command on another major
    // produces a protocol mismatch rather than an unknown-command diagnostic.
    let header: Header = decode(payload)?;
    validate_header(header.protocol, header.request_id)
}

fn validate_pack(pack: &str) -> Result<(), ProtocolError> {
    validate_pack_name(pack).map_err(|_| ProtocolError::InvalidPayload("invalid sound-pack name"))
}

fn validate_volume(volume: f32) -> Result<(), ProtocolError> {
    if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
        return Err(ProtocolError::InvalidPayload(
            "volume must be between 0.0 and 1.0",
        ));
    }
    Ok(())
}

fn payload(frame: &[u8], limit: usize) -> Result<&[u8], ProtocolError> {
    let Some(payload) = frame.strip_suffix(b"\n") else {
        return Err(ProtocolError::IncompleteFrame);
    };
    if payload.len() > limit {
        return Err(ProtocolError::TooLarge { limit });
    }
    if payload.contains(&b'\n') {
        return Err(ProtocolError::TrailingData);
    }
    Ok(payload)
}

fn decode<'a, T: Deserialize<'a>>(payload: &'a [u8]) -> Result<T, ProtocolError> {
    serde_json::from_slice(payload).map_err(|_| ProtocolError::InvalidMessage)
}

fn encode(value: &impl Serialize, limit: usize) -> Result<Vec<u8>, ProtocolError> {
    // Only validated, field-bounded Request/Response values reach this helper.
    let mut frame = serde_json::to_vec(value).map_err(|_| ProtocolError::InvalidMessage)?;
    if frame.len() > limit {
        return Err(ProtocolError::TooLarge { limit });
    }
    frame.push(b'\n');
    Ok(frame)
}

#[cfg(test)]
mod quiet_tests {
    use super::*;
    use crate::quiet::{control, QuietState};

    fn identity() -> InstanceIdentity {
        InstanceIdentity {
            pid: 42,
            creation_time: 1,
            nonce: [1; 16],
        }
    }

    #[test]
    fn quiet_responses_are_bound_to_new_commands_and_legacy_snapshot_is_unchanged() {
        let request = Request::new(
            1,
            Command::Quiet {
                command: control::Command::Status {},
            },
        );
        let quiet = QuietState::new(true).status(std::time::Duration::ZERO);
        let response = Response {
            protocol: 1,
            request_id: 1,
            instance: identity(),
            outcome: Outcome::Quiet { quiet },
        };
        let decoded = Response::decode(&response.encode().unwrap()).unwrap();
        decoded.validate_for(&request, &identity()).unwrap();
        let legacy = Request::new(1, Command::Status {});
        assert!(decoded.validate_for(&legacy, &identity()).is_err());
        let old = Response {
            protocol: 1,
            request_id: 1,
            instance: identity(),
            outcome: Outcome::Success {
                snapshot: Snapshot {
                    state: EngineState::Paused,
                    sound_pack: "eg-oreo".into(),
                    volume: 0.8,
                },
            },
        };
        old.validate_for(&legacy, &identity()).unwrap();
        assert!(old.validate_for(&request, &identity()).is_err());
        let value = serde_json::to_value(&old).unwrap();
        assert_eq!(value["outcome"]["snapshot"].as_object().unwrap().len(), 3);
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct LegacySnapshot {
            state: EngineState,
            sound_pack: String,
            volume: f32,
        }
        let snapshot: LegacySnapshot =
            serde_json::from_value(value["outcome"]["snapshot"].clone()).unwrap();
        assert_eq!(snapshot.state, EngineState::Paused);
        assert_eq!(snapshot.sound_pack, "eg-oreo");
        assert_eq!(snapshot.volume, 0.8);
    }

    #[test]
    fn request_bounds_and_old_decoder_rejection_are_explicit() {
        for minutes in [0, 1441, u64::MAX] {
            let request = Request::new(
                1,
                Command::Quiet {
                    command: control::Command::Snooze { minutes },
                },
            );
            assert!(request.encode().is_err());
            let mut raw = serde_json::to_vec(&request).unwrap();
            raw.push(b'\n');
            assert!(Request::decode(&raw).is_err());
        }
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum LegacyCommand {
            Status {},
        }
        let valid = Request::new(
            1,
            Command::Quiet {
                command: control::Command::Status {},
            },
        );
        let value = serde_json::to_value(&valid).unwrap();
        assert!(serde_json::from_value::<LegacyCommand>(value["command"].clone()).is_err());
        // New server still accepts the exact old request shape.
        assert!(matches!(
            Request::decode(
                br#"{"protocol":1,"request_id":1,"command":{"kind":"status"}}
"#
            )
            .unwrap()
            .command,
            Command::Status {}
        ));
        let mut status = QuietState::default().status(std::time::Duration::ZERO);
        status.snooze_remaining_ms = Some(1);
        let invalid = Response {
            protocol: 1,
            request_id: 1,
            instance: identity(),
            outcome: Outcome::Quiet { quiet: status },
        };
        assert!(invalid.encode().is_err());
    }
}
