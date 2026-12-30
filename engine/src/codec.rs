//! Little-endian values used in bounded, length-delimited save fields.
use crate::save::Error;
use alloc::vec::Vec;
pub trait Value: Sized {
    fn put(&self, b: &mut Vec<u8>);
    fn read(r: &mut &[u8]) -> Result<Self, Error>;
}
macro_rules! numbers {
    ($($t:ty),*)=>{$(impl Value for $t {
    fn put(&self,b:&mut Vec<u8>){b.extend(self.to_le_bytes());}
    fn read(r:&mut &[u8])->Result<Self,Error>{
        let (v,tail)=r.split_at_checked(size_of::<Self>()).ok_or(Error::Invalid)?;
        *r=tail;
        Ok(Self::from_le_bytes(v.try_into().map_err(|_|Error::Invalid)?))
    }
    })*}
}
numbers!(u8, i8, u16, i16, u32, i32, u64, f32);
impl Value for bool {
    fn put(&self, b: &mut Vec<u8>) {
        (*self as u8).put(b)
    }
    fn read(r: &mut &[u8]) -> Result<Self, Error> {
        match u8::read(r)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Invalid),
        }
    }
}
impl<T: Value + Default + Copy, const N: usize> Value for [T; N] {
    fn put(&self, b: &mut Vec<u8>) {
        for item in self {
            item.put(b);
        }
    }
    fn read(r: &mut &[u8]) -> Result<Self, Error> {
        let mut result = [T::default(); N];
        for v in &mut result {
            *v = T::read(r)?;
        }
        Ok(result)
    }
}
macro_rules! record {
    ($t:ty, $($field:ident),+)=>{impl Value for $t {
        fn put(&self,b:&mut Vec<u8>){$(self.$field.put(b);)+}
        fn read(r:&mut &[u8])->Result<Self,Error>{
            Ok(Self{$($field:Value::read(r)?,)+})
        }
    }}
}
// Only the inventory arrays grew in v3. Keep the other fields in place
// and read exactly the width specified by the file header, never by guessing
// from the remaining bytes in a potentially truncated field.
macro_rules! stack_record {
    ($t:ty, [$($before:ident),+], $stacks:ident, [$($after:ident),+]) => {
        impl $t {
            pub(crate) fn put_stacks(&self, b: &mut Vec<u8>, key: u8, width: usize) {
                field_with(b, key, |b| {
                    $(self.$before.put(b);)+
                    for n in &self.$stacks[..width] {
                        n.put(b);
                    }
                    $(self.$after.put(b);)+
                });
            }
            pub(crate) fn read_stacks(r: &mut &[u8], width: usize) -> Result<Self, Error> {
                $(let $before = Value::read(r)?;)+
                let mut stacks = [0; crate::inventory::ITEMS];
                for n in &mut stacks[..width] {
                    *n = u16::read(r)?;
                }
                Ok(Self {
                    $($before,)+
                    $stacks: stacks,
                    $($after: Value::read(r)?,)+
                })
            }
        }
    };
}
stack_record!(
    crate::inventory::Bag,
    [bar],
    counts,
    [facing, invert, creative]
);

pub fn field(b: &mut Vec<u8>, key: u8, v: &impl Value) {
    field_with(b, key, |b| v.put(b));
}
fn field_with(b: &mut Vec<u8>, key: u8, write: impl FnOnce(&mut Vec<u8>)) {
    b.push(key);
    let at = b.len();
    0u32.put(b);
    write(b);
    let len = (b.len() - at - 4) as u32;
    b[at..at + 4].copy_from_slice(&len.to_le_bytes());
}
pub fn next<'a>(r: &mut &'a [u8]) -> Result<(u8, &'a [u8]), Error> {
    let k = u8::read(r)?;
    let len = u32::read(r)? as usize;
    let (v, tail) = r.split_at_checked(len).ok_or(Error::Invalid)?;
    *r = tail;
    Ok((k, v))
}

record!(
    crate::dynamics::Node,
    kind,
    face,
    due,
    order,
    level,
    signal,
    setting,
    memory,
    age,
    item,
    count,
    flags
);
record!(
    crate::dynamics::Body,
    id,
    cell,
    kind,
    item,
    fall,
    hp,
    face,
    wait,
    count,
    age,
    flags
);

stack_record!(
    crate::life::Life,
    [hp, breath, food, wear, armor, cooldown, home, grave],
    lost,
    [deaths]
);
