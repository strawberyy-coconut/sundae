use std::fmt;

use serde::de::{self, DeserializeOwned, Deserializer, EnumAccess, VariantAccess, Visitor};

#[derive(Debug)]
pub(crate) struct CaptureError {
    message: String,
}

impl CaptureError {
    fn invalid(raw: &str, expected: &str) -> Self {
        Self {
            message: format!("invalid path capture `{raw}`: expected {expected}"),
        }
    }
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CaptureError {}

impl de::Error for CaptureError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            message: message.to_string(),
        }
    }
}

/// Decode one raw path capture into its declared type through serde.
///
/// Returns `None` when the value cannot be represented as `T`. Generated
/// route glue maps that case to "no route matched" before any page or layout
/// is initialized.
pub fn parse_capture<T: DeserializeOwned>(raw: &str) -> Option<T> {
    T::deserialize(CaptureDeserializer { raw }).ok()
}

/// Decode a path's ordered capture values into one typed value.
///
/// A path with one capture decodes that capture directly as `T`. A path with
/// several captures decodes `T` from a sequence in path-declaration order, such
/// as a tuple of capture types or a struct that derives `Deserialize`.
pub(crate) fn decode_captures<T: DeserializeOwned>(values: &[String]) -> Result<T, CaptureError> {
    if values.len() == 1 {
        return T::deserialize(CaptureDeserializer { raw: &values[0] });
    }

    let deserializer = serde::de::value::SeqDeserializer::<_, CaptureError>::new(
        values.iter().map(|raw| CaptureDeserializer { raw }),
    );
    T::deserialize(deserializer)
}

impl<'de> de::IntoDeserializer<'de, CaptureError> for CaptureDeserializer<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

struct CaptureDeserializer<'a> {
    raw: &'a str,
}

macro_rules! deserialize_signed {
    ($method:ident, $visit:ident, $ty:ty, $expected:literal) => {
        fn $method<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            let value = self
                .raw
                .parse::<$ty>()
                .map_err(|_| CaptureError::invalid(self.raw, $expected))?;
            visitor.$visit(value)
        }
    };
}

macro_rules! deserialize_unsigned {
    ($method:ident, $visit:ident, $ty:ty, $expected:literal) => {
        fn $method<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            let value = self
                .raw
                .parse::<$ty>()
                .map_err(|_| CaptureError::invalid(self.raw, $expected))?;
            visitor.$visit(value)
        }
    };
}

macro_rules! deserialize_float {
    ($method:ident, $visit:ident, $ty:ty, $expected:literal) => {
        fn $method<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            let value = self
                .raw
                .parse::<$ty>()
                .map_err(|_| CaptureError::invalid(self.raw, $expected))?;
            visitor.$visit(value)
        }
    };
}

impl<'de> Deserializer<'de> for CaptureDeserializer<'de> {
    type Error = CaptureError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_str(self.raw)
    }

    fn deserialize_bool<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        match self.raw {
            "true" => visitor.visit_bool(true),
            "false" => visitor.visit_bool(false),
            other => Err(CaptureError::invalid(other, "a boolean")),
        }
    }

    deserialize_signed!(deserialize_i8, visit_i8, i8, "an i8");
    deserialize_signed!(deserialize_i16, visit_i16, i16, "an i16");
    deserialize_signed!(deserialize_i32, visit_i32, i32, "an i32");
    deserialize_signed!(deserialize_i64, visit_i64, i64, "an i64");
    deserialize_signed!(deserialize_i128, visit_i128, i128, "an i128");
    deserialize_unsigned!(deserialize_u8, visit_u8, u8, "a u8");
    deserialize_unsigned!(deserialize_u16, visit_u16, u16, "a u16");
    deserialize_unsigned!(deserialize_u32, visit_u32, u32, "a u32");
    deserialize_unsigned!(deserialize_u64, visit_u64, u64, "a u64");
    deserialize_unsigned!(deserialize_u128, visit_u128, u128, "a u128");
    deserialize_float!(deserialize_f32, visit_f32, f32, "an f32");
    deserialize_float!(deserialize_f64, visit_f64, f64, "an f64");

    fn deserialize_char<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let mut chars = self.raw.chars();
        match (chars.next(), chars.next()) {
            (Some(value), None) => visitor.visit_char(value),
            _ => Err(CaptureError::invalid(self.raw, "a single character")),
        }
    }

    fn deserialize_str<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_str(self.raw)
    }

    fn deserialize_string<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_string(self.raw.to_owned())
    }

    fn deserialize_bytes<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_borrowed_bytes(self.raw.as_bytes())
    }

    fn deserialize_byte_buf<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_byte_buf(self.raw.as_bytes().to_vec())
    }

    fn deserialize_option<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_some(self)
    }

    fn deserialize_unit<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_enum(UnitVariantAccess { variant: self.raw })
    }

    serde::forward_to_deserialize_any! {
        seq tuple tuple_struct map struct identifier ignored_any
    }
}

struct UnitVariantAccess<'a> {
    variant: &'a str,
}

struct UnitOnly;

impl<'de> EnumAccess<'de> for UnitVariantAccess<'de> {
    type Error = CaptureError;
    type Variant = UnitOnly;

    fn variant_seed<V>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error>
    where
        V: de::DeserializeSeed<'de>,
    {
        let value = seed.deserialize(CaptureDeserializer { raw: self.variant })?;
        Ok((value, UnitOnly))
    }
}

impl<'de> VariantAccess<'de> for UnitOnly {
    type Error = CaptureError;

    fn unit_variant(self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn newtype_variant_seed<T>(self, _seed: T) -> Result<T::Value, Self::Error>
    where
        T: de::DeserializeSeed<'de>,
    {
        Err(de::Error::custom(
            "newtype enum variants are not supported as path captures",
        ))
    }

    fn tuple_variant<V>(self, _len: usize, _visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        Err(de::Error::custom(
            "tuple enum variants are not supported as path captures",
        ))
    }

    fn struct_variant<V>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        Err(de::Error::custom(
            "struct enum variants are not supported as path captures",
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize, PartialEq, Eq)]
    struct UserId(u64);

    #[derive(Debug, Deserialize, PartialEq, Eq)]
    struct Slug(String);

    #[derive(Debug, Deserialize, PartialEq, Eq)]
    enum Color {
        Red,
        Blue,
    }

    #[test]
    fn decodes_primitives_and_newtypes_from_strings() {
        assert_eq!(parse_capture::<u64>("42"), Some(42));
        assert_eq!(parse_capture::<i32>("-7"), Some(-7));
        assert_eq!(parse_capture::<bool>("true"), Some(true));
        assert_eq!(parse_capture::<String>("ada"), Some("ada".to_owned()));
        assert_eq!(parse_capture::<char>("x"), Some('x'));
        assert_eq!(parse_capture::<UserId>("42"), Some(UserId(42)));
        assert_eq!(
            parse_capture::<Slug>("getting-started"),
            Some(Slug("getting-started".to_owned()))
        );
        assert_eq!(parse_capture::<Option<u32>>("5"), Some(Some(5)));
        assert_eq!(parse_capture::<Color>("Blue"), Some(Color::Blue));
    }

    #[test]
    fn rejects_values_that_do_not_match_the_declared_type() {
        assert_eq!(parse_capture::<u64>("abc"), None);
        assert_eq!(parse_capture::<u64>(""), None);
        assert_eq!(parse_capture::<bool>("yes"), None);
        assert_eq!(parse_capture::<char>("xy"), None);
        assert_eq!(parse_capture::<Color>("Green"), None);
    }
}
