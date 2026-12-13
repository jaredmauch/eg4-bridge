// simple wrapper around a Timestamp so we can support converting to
// influxdb::Timestamp with a preset precision - to the second is more
// than good enough and should let Influx store it more efficiently.

use crate::utils::Utils;

use jiff::Timestamp;
use serde::{Serialize, Serializer};

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct UnixTime(pub Timestamp);

impl Default for UnixTime {
    fn default() -> Self {
        Self::now()
    }
}

impl UnixTime {
    pub fn now() -> Self {
        Self(Utils::utc())
    }
}

// Serialize as unix seconds rather than a full RFC3339 string.
impl Serialize for UnixTime {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_i64(self.0.as_second())
    }
}
