//! Streaming host message codec (`codex-host-chunked-message-v1`).
//!
//! Direct Rust port of webpack modules `Awqt`, `bFN9`, and `oLkc` from
//! `348410.4edb6f9e22.js` and `357055.81e18e2f01.js`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

/// Protocol marker string carried by every chunked-message envelope.
pub const CHUNKED_MESSAGE_MARKER: &str = "codex-host-chunked-message-v1";

/// Maximum chunked transfer payload size in bytes (`2 MiB`), matching `Awqt.u`.
pub const MAX_CHUNKED_MESSAGE_BYTES: usize = 2_097_152;

/// Target position of a streamed string token sequence (`key` or `value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StringTarget {
    Key,
    Value,
}

/// One streaming token inside a `kind: "chunk"` envelope (`Awqt.c`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum StreamToken {
    ArrayStart,
    ObjectStart,
    ContainerEnd,
    Key {
        value: String,
    },
    Value {
        #[serde(default)]
        value: Value,
    },
    StringStart {
        target: StringTarget,
    },
    StringChunk {
        value: String,
    },
    StringEnd {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u64>,
    },
    StringRef {
        id: u64,
    },
}

/// Chunked-message envelope discriminator (`start`, `chunk`, or `end`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ChunkKind {
    Start,
    Chunk { tokens: Vec<StreamToken> },
    End,
}

/// One `codex-host-chunked-message-v1` wire envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkEnvelope {
    pub marker: String,
    #[serde(rename = "transferId")]
    pub transfer_id: String,
    pub sequence: u64,
    #[serde(flatten)]
    pub kind: ChunkKind,
}

impl ChunkEnvelope {
    /// Checks structural validity matching `Awqt.Z`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.marker == CHUNKED_MESSAGE_MARKER && self.sequence <= 9_007_199_254_740_991
    }
}

/// Acknowledgement returned to the host bridge for each accepted envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkAcknowledgement {
    #[serde(rename = "transferId")]
    pub transfer_id: String,
    pub sequence: u64,
}

/// Result of passing an incoming host payload through [`ChunkReceiver::receive`].
#[derive(Debug, Clone, PartialEq)]
pub enum ReceiveOutcome {
    /// Payload was not a chunked-message envelope and should be handled directly.
    Passthrough { message: Value },
    /// Envelope was consumed (or dropped on sequence mismatch); transfer is still open.
    Pending {
        acknowledgement: Option<ChunkAcknowledgement>,
    },
    /// Transfer finished and reconstructed the complete JSON value.
    Complete {
        message: Value,
        acknowledgement: ChunkAcknowledgement,
    },
}

/// Errors raised by [`ChunkAssembler`] — messages match `bFN9` verbatim.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ChunkError {
    #[error("Chunked message contained an unmatched container end")]
    UnmatchedContainerEnd,
    #[error("Chunked message contained nested string chunks")]
    NestedStringChunks,
    #[error("Chunked message string chunk had no start token")]
    StringChunkWithoutStart,
    #[error("Chunked message string end had no start token")]
    StringEndWithoutStart,
    #[error("Invalid chunked message string ID")]
    InvalidStringId,
    #[error("Invalid chunked message string reference")]
    InvalidStringReference,
    #[error("Chunked message ended before its value was complete")]
    IncompleteMessage,
    #[error("Chunked message key was outside an object")]
    KeyOutsideObject,
    #[error("Chunked message contained multiple root values")]
    MultipleRootValues,
    #[error("Chunked message object value had no key")]
    ObjectValueWithoutKey,
    #[error("Chunked message envelope failed validation")]
    InvalidEnvelope,
}

#[derive(Debug)]
enum Container {
    Array(Vec<Value>),
    Object {
        map: Map<String, Value>,
        key: Option<String>,
    },
}

#[derive(Debug)]
struct PendingString {
    target: StringTarget,
    value: String,
}

/// Stateful token-stream reassembler matching `bFN9`.
#[derive(Debug, Default)]
pub struct ChunkAssembler {
    stack: Vec<Container>,
    strings_by_id: HashMap<u64, String>,
    root: Option<Value>,
    pending_string: Option<PendingString>,
}

impl ChunkAssembler {
    /// Creates an empty assembler ready for a new transfer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Consumes a batch of streaming tokens into the in-progress value tree.
    ///
    /// # Errors
    /// Returns [`ChunkError`] if token nesting, keys, or string-table references are malformed.
    pub fn consume(&mut self, tokens: &[StreamToken]) -> Result<(), ChunkError> {
        for token in tokens {
            match token {
                StreamToken::ArrayStart => {
                    self.stack.push(Container::Array(Vec::new()));
                }
                StreamToken::ObjectStart => {
                    self.stack.push(Container::Object {
                        map: Map::new(),
                        key: None,
                    });
                }
                StreamToken::ContainerEnd => {
                    let container = self.stack.pop().ok_or(ChunkError::UnmatchedContainerEnd)?;
                    let value = match container {
                        Container::Array(items) => Value::Array(items),
                        Container::Object { map, .. } => Value::Object(map),
                    };
                    self.save_value(value)?;
                }
                StreamToken::Key { value } => {
                    self.set_key(value.clone())?;
                }
                StreamToken::Value { value } => {
                    self.save_value(value.clone())?;
                }
                StreamToken::StringStart { target } => {
                    if self.pending_string.is_some() {
                        return Err(ChunkError::NestedStringChunks);
                    }
                    self.pending_string = Some(PendingString {
                        target: *target,
                        value: String::new(),
                    });
                }
                StreamToken::StringChunk { value } => {
                    let pending = self
                        .pending_string
                        .as_mut()
                        .ok_or(ChunkError::StringChunkWithoutStart)?;
                    pending.value.push_str(value);
                }
                StreamToken::StringEnd { id } => {
                    let pending = self
                        .pending_string
                        .take()
                        .ok_or(ChunkError::StringEndWithoutStart)?;
                    if let Some(string_id) = id {
                        if pending.target != StringTarget::Value
                            || self.strings_by_id.contains_key(string_id)
                        {
                            return Err(ChunkError::InvalidStringId);
                        }
                        self.strings_by_id.insert(*string_id, pending.value.clone());
                    }
                    match pending.target {
                        StringTarget::Key => self.set_key(pending.value)?,
                        StringTarget::Value => self.save_value(Value::String(pending.value))?,
                    }
                }
                StreamToken::StringRef { id } => {
                    if self.pending_string.is_some() {
                        return Err(ChunkError::InvalidStringReference);
                    }
                    let interned = self
                        .strings_by_id
                        .get(id)
                        .ok_or(ChunkError::InvalidStringReference)?
                        .clone();
                    self.save_value(Value::String(interned))?;
                }
            }
        }
        Ok(())
    }

    /// Finalizes the transfer and returns the reconstructed root JSON value.
    ///
    /// # Errors
    /// Returns [`ChunkError::IncompleteMessage`] if containers or strings remain unclosed
    /// or no root value was emitted.
    pub fn finish(self) -> Result<Value, ChunkError> {
        if !self.stack.is_empty() || self.pending_string.is_some() {
            return Err(ChunkError::IncompleteMessage);
        }
        self.root.ok_or(ChunkError::IncompleteMessage)
    }

    fn set_key(&mut self, key: String) -> Result<(), ChunkError> {
        match self.stack.last_mut() {
            Some(Container::Object {
                key: slot @ None, ..
            }) => {
                *slot = Some(key);
                Ok(())
            }
            _ => Err(ChunkError::KeyOutsideObject),
        }
    }

    fn save_value(&mut self, value: Value) -> Result<(), ChunkError> {
        match self.stack.last_mut() {
            None => {
                if self.root.is_some() {
                    return Err(ChunkError::MultipleRootValues);
                }
                self.root = Some(value);
                Ok(())
            }
            Some(Container::Array(items)) => {
                items.push(value);
                Ok(())
            }
            Some(Container::Object { map, key }) => {
                let name = key.take().ok_or(ChunkError::ObjectValueWithoutKey)?;
                map.insert(name, value);
                Ok(())
            }
        }
    }
}

#[derive(Debug)]
struct ActiveTransfer {
    assembler: ChunkAssembler,
    next_sequence: u64,
}

/// Multi-envelope chunked transfer receiver matching `bFN9.f`.
#[derive(Debug, Default)]
pub struct ChunkReceiver {
    transfers: HashMap<String, ActiveTransfer>,
}

impl ChunkReceiver {
    /// Creates a new receiver with no active transfers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Receives an arbitrary JSON payload, reconstructing chunked transfers transparently.
    ///
    /// # Errors
    /// Returns [`ChunkError`] if a valid chunk envelope contains malformed stream tokens.
    pub fn receive(&mut self, raw: Value) -> Result<ReceiveOutcome, ChunkError> {
        if !is_chunked_marker(&raw) {
            return Ok(ReceiveOutcome::Passthrough { message: raw });
        }
        let Ok(envelope) = serde_json::from_value::<ChunkEnvelope>(raw.clone()) else {
            return Ok(ReceiveOutcome::Passthrough { message: raw });
        };
        if !envelope.is_valid() {
            return Ok(ReceiveOutcome::Passthrough { message: raw });
        }
        let ack = ChunkAcknowledgement {
            transfer_id: envelope.transfer_id.clone(),
            sequence: envelope.sequence,
        };
        match envelope.kind {
            ChunkKind::Start => {
                // Matching bFN9: a new start clears prior incomplete transfers.
                self.transfers.clear();
                self.transfers.insert(
                    envelope.transfer_id,
                    ActiveTransfer {
                        assembler: ChunkAssembler::new(),
                        next_sequence: envelope.sequence.saturating_add(1),
                    },
                );
                Ok(ReceiveOutcome::Pending {
                    acknowledgement: Some(ack),
                })
            }
            ChunkKind::Chunk { tokens } => {
                let Some(transfer) = self.transfers.get_mut(&envelope.transfer_id) else {
                    return Ok(ReceiveOutcome::Pending {
                        acknowledgement: None,
                    });
                };
                if envelope.sequence != transfer.next_sequence {
                    self.transfers.remove(&envelope.transfer_id);
                    return Ok(ReceiveOutcome::Pending {
                        acknowledgement: None,
                    });
                }
                transfer.next_sequence = transfer.next_sequence.saturating_add(1);
                transfer.assembler.consume(&tokens)?;
                Ok(ReceiveOutcome::Pending {
                    acknowledgement: Some(ack),
                })
            }
            ChunkKind::End => {
                let Some(transfer) = self.transfers.remove(&envelope.transfer_id) else {
                    return Ok(ReceiveOutcome::Pending {
                        acknowledgement: None,
                    });
                };
                if envelope.sequence != transfer.next_sequence {
                    return Ok(ReceiveOutcome::Pending {
                        acknowledgement: None,
                    });
                }
                let message = transfer.assembler.finish()?;
                Ok(ReceiveOutcome::Complete {
                    message,
                    acknowledgement: ack,
                })
            }
        }
    }
}

/// Encodes an arbitrary JSON value into `start`, `chunk`, and `end` envelopes for CLI transport.
#[must_use]
pub fn encode_chunked_message(
    transfer_id: &str,
    value: &Value,
    max_string_chunk_len: usize,
) -> Vec<ChunkEnvelope> {
    let chunk_cap = max_string_chunk_len.max(1);
    let mut tokens = Vec::new();
    let mut next_string_id = 0u64;
    let mut interned: HashMap<String, u64> = HashMap::new();
    encode_value(
        value,
        chunk_cap,
        &mut tokens,
        &mut next_string_id,
        &mut interned,
    );
    vec![
        ChunkEnvelope {
            marker: CHUNKED_MESSAGE_MARKER.to_owned(),
            transfer_id: transfer_id.to_owned(),
            sequence: 0,
            kind: ChunkKind::Start,
        },
        ChunkEnvelope {
            marker: CHUNKED_MESSAGE_MARKER.to_owned(),
            transfer_id: transfer_id.to_owned(),
            sequence: 1,
            kind: ChunkKind::Chunk { tokens },
        },
        ChunkEnvelope {
            marker: CHUNKED_MESSAGE_MARKER.to_owned(),
            transfer_id: transfer_id.to_owned(),
            sequence: 2,
            kind: ChunkKind::End,
        },
    ]
}

fn encode_value(
    value: &Value,
    chunk_cap: usize,
    tokens: &mut Vec<StreamToken>,
    next_id: &mut u64,
    interned: &mut HashMap<String, u64>,
) {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => tokens.push(StreamToken::Value {
            value: value.clone(),
        }),
        Value::String(s) => {
            if let Some(&id) = interned.get(s) {
                tokens.push(StreamToken::StringRef { id });
                return;
            }
            if s.len() <= chunk_cap {
                tokens.push(StreamToken::Value {
                    value: Value::String(s.clone()),
                });
                return;
            }
            let id = *next_id;
            *next_id += 1;
            interned.insert(s.clone(), id);
            tokens.push(StreamToken::StringStart {
                target: StringTarget::Value,
            });
            for piece in split_utf8_chunks(s, chunk_cap) {
                tokens.push(StreamToken::StringChunk {
                    value: piece.to_owned(),
                });
            }
            tokens.push(StreamToken::StringEnd { id: Some(id) });
        }
        Value::Array(items) => {
            tokens.push(StreamToken::ArrayStart);
            for item in items {
                encode_value(item, chunk_cap, tokens, next_id, interned);
            }
            tokens.push(StreamToken::ContainerEnd);
        }
        Value::Object(map) => {
            tokens.push(StreamToken::ObjectStart);
            for (k, v) in map {
                if k.len() <= chunk_cap {
                    tokens.push(StreamToken::Key { value: k.clone() });
                } else {
                    tokens.push(StreamToken::StringStart {
                        target: StringTarget::Key,
                    });
                    for piece in split_utf8_chunks(k, chunk_cap) {
                        tokens.push(StreamToken::StringChunk {
                            value: piece.to_owned(),
                        });
                    }
                    tokens.push(StreamToken::StringEnd { id: None });
                }
                encode_value(v, chunk_cap, tokens, next_id, interned);
            }
            tokens.push(StreamToken::ContainerEnd);
        }
    }
}

fn split_utf8_chunks(input: &str, max_bytes: usize) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < input.len() {
        let mut end = (start + max_bytes).min(input.len());
        while end > start && !input.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            end = input[start..]
                .chars()
                .next()
                .map_or(input.len(), |c| start + c.len_utf8());
        }
        chunks.push(&input[start..end]);
        start = end;
    }
    chunks
}

/// Validates message origin matching `oLkc`: accepts matching origin, empty origin, or `"null"`.
#[must_use]
pub fn is_trusted_message_origin(event_origin: &str, window_origin: &str) -> bool {
    event_origin == window_origin || window_origin.is_empty() || window_origin == "null"
}

/// Returns `true` when `value` carries the `codex-host-chunked-message-v1` marker (`oLkc.r`).
#[must_use]
pub fn is_chunked_marker(value: &Value) -> bool {
    value
        .get("marker")
        .and_then(Value::as_str)
        .is_some_and(|marker| marker == CHUNKED_MESSAGE_MARKER)
}
