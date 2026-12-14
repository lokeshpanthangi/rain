//! Typed ids.
//!
//! Every id is a ULID: 26 characters of Crockford base32 that sort by creation
//! time, carry no secrets and are safe to put in a URL. Each kind of id gets
//! its own type so a `ConversationId` can never be passed where a `UserId` is
//! expected.

use std::{
    fmt,
    str::FromStr,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
use ulid::{Generator, Ulid};

/// One generator for the whole process, so ids made in the same millisecond
/// still come out in order. Rows can then be sorted by id alone.
static GENERATOR: Mutex<Generator> = Mutex::new(Generator::new());

fn next_ulid() -> Ulid {
    let mut generator = GENERATOR.lock().unwrap_or_else(PoisonError::into_inner);
    match generator.generate() {
        Ok(ulid) => ulid,
        // 80 random bits ran out within one millisecond: start a fresh
        // random tail. Order within that millisecond is then not kept.
        Err(overflow) => overflow.commit_overflow_random(),
    }
}

/// The text was not a valid id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdParseError {
    kind: &'static str,
    input: String,
}

impl fmt::Display for IdParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a valid {} id", self.input, self.kind)
    }
}

impl std::error::Error for IdParseError {}

macro_rules! ulid_id {
    ($(#[$doc:meta])* $name:ident, $kind:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Ulid);

        impl $name {
            /// A fresh id, stamped with the current time. Ids made later in
            /// this process always sort after earlier ones.
            #[must_use]
            pub fn new() -> Self {
                Self(next_ulid())
            }

            /// The underlying ULID.
            #[must_use]
            pub fn ulid(self) -> Ulid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl From<Ulid> for $name {
            fn from(ulid: Ulid) -> Self {
                Self(ulid)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl FromStr for $name {
            type Err = IdParseError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ulid::from_string(s).map(Self).map_err(|_| IdParseError {
                    kind: $kind,
                    input: s.to_owned(),
                })
            }
        }
    };
}

ulid_id!(
    /// One person who can sign in.
    UserId,
    "user"
);
ulid_id!(
    /// One chat thread.
    ConversationId,
    "conversation"
);
ulid_id!(
    /// One message in a conversation.
    MessageId,
    "message"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_text() {
        let id = ConversationId::new();
        let text = id.to_string();
        assert_eq!(text.len(), 26);
        assert_eq!(text.parse::<ConversationId>(), Ok(id));
    }

    #[test]
    fn bad_text_is_rejected_with_its_kind() {
        let err = "not-an-id".parse::<UserId>().expect_err("rejected");
        assert_eq!(err.to_string(), "\"not-an-id\" is not a valid user id");
    }

    #[test]
    fn later_ids_sort_after_earlier_ones_even_in_the_same_millisecond() {
        let ids: Vec<MessageId> = (0..1000).map(|_| MessageId::new()).collect();
        for pair in ids.windows(2) {
            assert!(pair[0] < pair[1]);
            assert!(pair[0].to_string() < pair[1].to_string());
        }
    }

    #[test]
    fn ids_serialise_as_plain_strings() {
        let id = UserId::new();
        let json = serde_json::to_string(&id).expect("serialise");
        assert_eq!(json, format!("\"{id}\""));
        let back: UserId = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, id);
    }
}
