use crate::error::{Error, Result};
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::ops::{Deref, DerefMut};
use tonic::metadata::{Ascii, KeyRef, MetadataKey, MetadataMap, MetadataValue};

/// The headers or trailers of a `gRPC` request or response.
#[derive(Debug, Clone, Default)]
pub struct Metadata {
    pub(crate) inner: MetadataMap,
}

impl Metadata {
    /// Creates empty metadata.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a header with an ASCII key and value.
    ///
    /// # Errors
    ///
    /// Errors if the key or value is not valid ASCII.
    pub fn insert_ascii(&mut self, key: &str, value: &str) -> Result<()> {
        let invalid_header = || Error::InvalidHeader(key.to_string());
        let parsed_key: MetadataKey<Ascii> = key.parse().map_err(|_| invalid_header())?;
        let parsed_value: MetadataValue<Ascii> = value.parse().map_err(|_| invalid_header())?;
        self.insert(parsed_key, parsed_value);
        Ok(())
    }
}

impl From<MetadataMap> for Metadata {
    fn from(inner: MetadataMap) -> Self {
        Self { inner }
    }
}

impl Serialize for Metadata {
    fn serialize<S>(&self, serializer: S) -> core::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.inner.len()))?;
        for key in self.inner.keys() {
            let KeyRef::Ascii(key) = key else {
                continue;
            };
            let Some(value) = self.inner.get(key).and_then(|value| value.to_str().ok()) else {
                continue;
            };
            map.serialize_entry(key.as_str(), value)?;
        }
        map.end()
    }
}

impl Deref for Metadata {
    type Target = MetadataMap;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Metadata {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_serialize() {
        // given
        let mut metadata = Metadata::new();
        metadata.insert_ascii("auth", "bearer").unwrap();
        metadata.insert_ascii("alias", "xx").unwrap();

        // when
        let json = serde_json::to_string(&metadata).unwrap();

        // then
        let expected_json = "{\"auth\":\"bearer\",\"alias\":\"xx\"}";
        assert_eq!(json, expected_json);
    }
}
