//! A reader of values that counts how deep they go and how much is in their
//! lists. serde calls itself for everything that lies in something else, so a
//! message that is deep enough would end the plugin.

use std::cell::Cell;
use std::fmt;

use serde::de::{
    DeserializeSeed, Deserializer, EnumAccess, Error, MapAccess, SeqAccess, VariantAccess, Visitor,
};

use super::{Bounds, NotAMessage};

/// What a value may still have in it.
pub(super) struct Left {
    depth: Cell<usize>,
    things: Cell<usize>,
    /// What was used up.
    broken: Cell<Option<NotAMessage>>,
}

impl Left {
    pub(super) fn new(bounds: Bounds) -> Self {
        Self {
            depth: Cell::new(bounds.depth),
            things: Cell::new(bounds.things),
            broken: Cell::new(None),
        }
    }

    /// Why a value could not be read.
    pub(super) fn why(&self) -> NotAMessage {
        self.broken.get().unwrap_or(NotAMessage::Garbled)
    }

    fn take<E: Error>(&self, of: &Cell<usize>, or: NotAMessage) -> Result<(), E> {
        match of.get().checked_sub(1) {
            Some(left) => {
                of.set(left);
                Ok(())
            }
            None => {
                self.broken.set(Some(or));
                Err(E::custom(or))
            }
        }
    }

    /// Reads what lies one deeper.
    fn deeper<T, E: Error>(&self, read: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.take(&self.depth, NotAMessage::TooDeep)?;
        let value = read();
        self.depth.set(self.depth.get() + 1);
        value
    }
}

/// Anything of serde, with what is left beside it.
pub(super) struct Bounded<'a, T> {
    inner: T,
    left: &'a Left,
    /// It is a list or a map. How much is in anything else its type says, and
    /// not the message.
    is_list: bool,
}

impl<'a, T> Bounded<'a, T> {
    pub(super) fn new(inner: T, left: &'a Left) -> Self {
        Self {
            inner,
            left,
            is_list: false,
        }
    }

    fn of_list(self) -> Self {
        Self {
            is_list: true,
            ..self
        }
    }

    fn beside<U>(&self, inner: U) -> Bounded<'a, U> {
        Bounded::new(inner, self.left)
    }

    fn take_thing<E: Error>(&self) -> Result<(), E> {
        if self.is_list {
            self.left
                .take(&self.left.things, NotAMessage::TooManyThings)?;
        }
        Ok(())
    }
}

/// Every kind a reader is asked for, with what it is given beside the visitor.
macro_rules! ask_for {
    ($($kind:ident($($name:ident: $type:ty),*))*) => {
        $(fn $kind<V: Visitor<'de>>(self, $($name: $type,)* visitor: V) -> Result<V::Value, D::Error> {
            let visitor = self.beside(visitor);
            self.inner.$kind($($name,)* visitor)
        })*
    };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Bounded<'_, D> {
    type Error = D::Error;

    ask_for! {
        deserialize_any() deserialize_bool()
        deserialize_i8() deserialize_i16() deserialize_i32() deserialize_i64() deserialize_i128()
        deserialize_u8() deserialize_u16() deserialize_u32() deserialize_u64() deserialize_u128()
        deserialize_f32() deserialize_f64() deserialize_char()
        deserialize_str() deserialize_string() deserialize_bytes() deserialize_byte_buf()
        deserialize_option() deserialize_unit()
        deserialize_identifier() deserialize_ignored_any()
        deserialize_unit_struct(name: &'static str)
        deserialize_newtype_struct(name: &'static str)
        deserialize_tuple(len: usize)
        deserialize_tuple_struct(name: &'static str, len: usize)
        deserialize_struct(name: &'static str, fields: &'static [&'static str])
        deserialize_enum(name: &'static str, variants: &'static [&'static str])
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        let visitor = self.beside(visitor).of_list();
        self.inner.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        let visitor = self.beside(visitor).of_list();
        self.inner.deserialize_map(visitor)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

/// What holds nothing else goes on as it is.
macro_rules! hand_on {
    ($($kind:ident($type:ty))*) => {
        $(fn $kind<E: Error>(self, value: $type) -> Result<V::Value, E> {
            self.inner.$kind(value)
        })*
    };
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Bounded<'_, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(formatter)
    }

    hand_on! {
        visit_bool(bool)
        visit_i8(i8) visit_i16(i16) visit_i32(i32) visit_i64(i64) visit_i128(i128)
        visit_u8(u8) visit_u16(u16) visit_u32(u32) visit_u64(u64) visit_u128(u128)
        visit_f32(f32) visit_f64(f64) visit_char(char)
        visit_str(&str) visit_borrowed_str(&'de str) visit_string(String)
        visit_bytes(&[u8]) visit_borrowed_bytes(&'de [u8]) visit_byte_buf(Vec<u8>)
    }

    fn visit_unit<E: Error>(self) -> Result<V::Value, E> {
        self.inner.visit_unit()
    }

    fn visit_none<E: Error>(self) -> Result<V::Value, E> {
        self.inner.visit_none()
    }

    fn visit_some<D: Deserializer<'de>>(self, inside: D) -> Result<V::Value, D::Error> {
        let inside = self.beside(inside);
        self.left.deeper(|| self.inner.visit_some(inside))
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, inside: D) -> Result<V::Value, D::Error> {
        let inside = self.beside(inside);
        self.left.deeper(|| self.inner.visit_newtype_struct(inside))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, things: A) -> Result<V::Value, A::Error> {
        let things = Bounded {
            inner: things,
            left: self.left,
            is_list: self.is_list,
        };
        self.left.deeper(|| self.inner.visit_seq(things))
    }

    fn visit_map<A: MapAccess<'de>>(self, things: A) -> Result<V::Value, A::Error> {
        let things = Bounded {
            inner: things,
            left: self.left,
            is_list: self.is_list,
        };
        self.left.deeper(|| self.inner.visit_map(things))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, choice: A) -> Result<V::Value, A::Error> {
        let choice = self.beside(choice);
        self.left.deeper(|| self.inner.visit_enum(choice))
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Bounded<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, inside: D) -> Result<S::Value, D::Error> {
        let inside = self.beside(inside);
        self.inner.deserialize(inside)
    }
}

/// Neither says how long it is: a length is a claim of whoever wrote the
/// message, and a list would set memory aside for it.
impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Bounded<'_, A> {
    type Error = A::Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, A::Error> {
        let seed = self.beside(seed);
        let next = self.inner.next_element_seed(seed)?;
        if next.is_some() {
            self.take_thing()?;
        }
        Ok(next)
    }
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Bounded<'_, A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        let seed = self.beside(seed);
        let next = self.inner.next_key_seed(seed)?;
        if next.is_some() {
            self.take_thing()?;
        }
        Ok(next)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, A::Error> {
        let seed = self.beside(seed);
        self.inner.next_value_seed(seed)
    }
}

impl<'a, 'de, A: EnumAccess<'de>> EnumAccess<'de> for Bounded<'a, A> {
    type Error = A::Error;
    type Variant = Bounded<'a, A::Variant>;

    fn variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<(T::Value, Self::Variant), A::Error> {
        let seed = self.beside(seed);
        let (value, inside) = self.inner.variant_seed(seed)?;
        Ok((value, Bounded::new(inside, self.left)))
    }
}

impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for Bounded<'_, A> {
    type Error = A::Error;

    fn unit_variant(self) -> Result<(), A::Error> {
        self.inner.unit_variant()
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, A::Error> {
        let seed = self.beside(seed);
        self.inner.newtype_variant_seed(seed)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, A::Error> {
        let visitor = self.beside(visitor);
        self.inner.tuple_variant(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, A::Error> {
        let visitor = self.beside(visitor);
        self.inner.struct_variant(fields, visitor)
    }
}
