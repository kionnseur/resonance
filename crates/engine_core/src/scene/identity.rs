//! Persistent identities are not ECS handles or asset paths.
use std::{error::Error, fmt, num::NonZeroU128, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityError {
    InvalidFormat,
    Nil,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat => f.write_str("expected canonical lowercase UUID text"),
            Self::Nil => f.write_str("nil identity is forbidden"),
        }
    }
}

impl Error for IdentityError {}

fn parse_identity(text: &str) -> Result<NonZeroU128, IdentityError> {
    if text.len() != 36 {
        return Err(IdentityError::InvalidFormat);
    }
    let mut bits = 0u128;
    for (index, byte) in text.bytes().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return Err(IdentityError::InvalidFormat);
            }
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return Err(IdentityError::InvalidFormat),
        };
        bits = (bits << 4) | u128::from(digit);
    }
    NonZeroU128::new(bits).ok_or(IdentityError::Nil)
}

fn format_identity(bits: u128, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
        f,
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        bits >> 96,
        (bits >> 80) & 0xffff,
        (bits >> 64) & 0xffff,
        (bits >> 48) & 0xffff,
        bits & 0xffff_ffff_ffff,
    )
}

macro_rules! persistent_identity {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(NonZeroU128);

        impl $name {
            pub fn from_bits(bits: u128) -> Result<Self, IdentityError> {
                NonZeroU128::new(bits).map(Self).ok_or(IdentityError::Nil)
            }

            pub const fn bits(self) -> u128 {
                self.0.get()
            }
        }

        impl FromStr for $name {
            type Err = IdentityError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                parse_identity(text).map(Self)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                format_identity(self.bits(), f)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                text.parse().map_err(de::Error::custom)
            }
        }
    };
}

persistent_identity!(
    /// A persistent scene or object identity, scoped by its document when needed.
    StableId
);
persistent_identity!(
    /// A persistent asset identity, independent of file names and runtime handles.
    AssetId
);

/// The durable address of an object, not an ECS entity or a loaded scene instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectKey {
    pub scene_id: StableId,
    pub object_id: StableId,
}
