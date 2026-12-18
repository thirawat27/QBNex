//! Bytecode as bytes: a program whose bytecode is stored with it starts without
//! parsing and lowering its QIR (`qb-exec bytecode`, used for the compiler itself).
//!
//! The bytes are only for the runner build that wrote them: they begin with
//! [`FINGERPRINT`], and [`read`] refuses any other. What comes out still goes through
//! `Module::validate`, so a damaged file cannot make the VM index out of bounds.

use crate::bytecode::Module;

include!(concat!(env!("OUT_DIR"), "/fingerprint.rs"));

/// `m` as bytes for this runner build.
pub fn write(m: &Module) -> Vec<u8> {
    let mut out = FINGERPRINT.to_le_bytes().to_vec();
    m.put(&mut out);
    out
}

/// The validated module [`write`] made `bytes` from.
pub fn read(bytes: &[u8]) -> Result<Module, String> {
    let r = &mut { bytes };
    if u64::get(r) != Some(FINGERPRINT) {
        return Err("the bytecode is from another build of the runner".into());
    }
    let m = Module::get(r).filter(|_| r.is_empty()).ok_or("the bytecode is damaged")?;
    m.validate()?;
    Ok(m)
}

pub(crate) trait Coded: Sized {
    fn put(&self, out: &mut Vec<u8>);
    /// Takes the value off the front of `r`; `None` when the bytes are not one.
    fn get(r: &mut &[u8]) -> Option<Self>;
}

impl Coded for u8 {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self);
    }
    #[inline]
    fn get(r: &mut &[u8]) -> Option<u8> {
        let (&b, rest) = r.split_first()?;
        *r = rest;
        Some(b)
    }
}

impl Coded for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
    #[inline]
    fn get(r: &mut &[u8]) -> Option<bool> {
        Some(u8::get(r)? != 0)
    }
}

/// Seven bits a byte, low ones first: most operands are small.
impl Coded for u32 {
    fn put(&self, out: &mut Vec<u8>) {
        let mut v = *self;
        while v >= 0x80 {
            out.push(v as u8 | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    #[inline]
    fn get(r: &mut &[u8]) -> Option<u32> {
        let mut v = 0u32;
        for shift in [0, 7, 14, 21, 28] {
            let b = u8::get(r)?;
            v |= u32::from(b & 0x7F) << shift;
            if b < 0x80 {
                return Some(v);
            }
        }
        None
    }
}

impl Coded for i32 {
    fn put(&self, out: &mut Vec<u8>) {
        (((self << 1) ^ (self >> 31)) as u32).put(out);
    }
    #[inline]
    fn get(r: &mut &[u8]) -> Option<i32> {
        let v = u32::get(r)?;
        Some((v >> 1) as i32 ^ -((v & 1) as i32))
    }
}

macro_rules! fixed {
    ($($t:ty)*) => {$(
        impl Coded for $t {
            fn put(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            #[inline]
            fn get(r: &mut &[u8]) -> Option<$t> {
                let (b, rest) = r.split_first_chunk()?;
                *r = rest;
                Some(<$t>::from_le_bytes(*b))
            }
        }
    )*};
}
fixed!(u16 i16 u64 i64 f64);

impl<T: Coded> Coded for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(v) = self {
            v.put(out);
        }
    }
    #[inline]
    fn get(r: &mut &[u8]) -> Option<Option<T>> {
        Some(if bool::get(r)? { Some(T::get(r)?) } else { None })
    }
}

impl<T: Coded> Coded for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        self.iter().for_each(|v| v.put(out));
    }
    fn get(r: &mut &[u8]) -> Option<Vec<T>> {
        let n = u32::get(r)? as usize;
        // every item takes a byte at least: a damaged length allocates no more than that
        let mut v = Vec::with_capacity(n.min(r.len()));
        for _ in 0..n {
            v.push(T::get(r)?);
        }
        Some(v)
    }
}

macro_rules! tuple {
    ($($t:ident $i:tt)*) => {
        impl<$($t: Coded),*> Coded for ($($t,)*) {
            fn put(&self, out: &mut Vec<u8>) {
                $(self.$i.put(out);)*
            }
            #[inline]
            fn get(r: &mut &[u8]) -> Option<Self> {
                Some(($($t::get(r)?,)*))
            }
        }
    };
}
tuple!(A 0 B 1);
tuple!(A 0 B 1 C 2);

impl Coded for String {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        out.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut &[u8]) -> Option<String> {
        String::from_utf8(Vec::get(r)?).ok()
    }
}

/// Name of a builtin (`Module::rtfns`).
impl Coded for &'static str {
    fn put(&self, out: &mut Vec<u8>) {
        self.to_string().put(out);
    }
    fn get(r: &mut &[u8]) -> Option<&'static str> {
        Some(qb_ir::builtins::lookup(&String::get(r)?)?.name)
    }
}

/// Defines the type as written and how it is stored: the fields in order, after the
/// number of the variant.
macro_rules! coded {
    ($(#[$m:meta])* pub struct $n:ident { $($(#[$fm:meta])* pub $f:ident: $ft:ty,)* }) => {
        $(#[$m])* pub struct $n { $($(#[$fm])* pub $f: $ft,)* }
        impl $crate::codec::Coded for $n {
            fn put(&self, out: &mut Vec<u8>) {
                $(self.$f.put(out);)*
            }
            fn get(r: &mut &[u8]) -> Option<Self> {
                Some($n { $($f: $crate::codec::Coded::get(r)?,)* })
            }
        }
    };
    ($(#[$m:meta])* pub enum $n:ident { $($(#[$vm:meta])* $v:ident $(($a:ty $(, $b:ty)?))? $({ $($f:ident: $ft:ty),* })?,)* }) => {
        $(#[$m])* pub enum $n { $($(#[$vm])* $v $(($a $(, $b)?))? $({ $($f: $ft),* })?,)* }
        #[allow(non_upper_case_globals)] // the variants' numbers carry their names
        const _: () = {
            enum Tag { $($v,)* }
            impl $crate::codec::Coded for $n {
                fn put(&self, out: &mut Vec<u8>) {
                    match self {
                        $($n::$v $((coded!(@ $a, x) $(, coded!(@ $b, y))?))? $({ $($f),* })? => {
                            out.push(Tag::$v as u8);
                            $(coded!(@ $a, x).put(out); $(coded!(@ $b, y).put(out);)?)?
                            $($($f.put(out);)*)?
                        })*
                    }
                }
                #[inline]
                fn get(r: &mut &[u8]) -> Option<Self> {
                    $(const $v: u8 = Tag::$v as u8;)*
                    Some(match u8::get(r)? {
                        $($v => $n::$v $((<$a>::get(r)? $(, <$b>::get(r)?)?))? $({ $($f: $crate::codec::Coded::get(r)?),* })?,)*
                        _ => return None,
                    })
                }
            }
        };
    };
    (@ $t:ty, $x:ident) => { $x };
}
pub(crate) use coded;

#[cfg(test)]
mod tests {
    use super::*;

    fn compiler() -> Module {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../bootstrap/qbnex.qir");
        crate::compile(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn what_is_written_is_read_back() {
        let m = compiler();
        assert!(read(&write(&m)).unwrap() == m);
    }

    #[test]
    fn damaged_or_foreign_bytes_are_refused() {
        let good = write(&compiler());
        assert!(read(&good[..good.len() - 1]).is_err());
        assert!(read(&[]).is_err());
        let mut other = good.clone();
        other[0] ^= 1;
        assert!(read(&other).unwrap_err().contains("another build"));
        // any other change: refused, or a module that passed `validate`; never a panic
        for k in (8..good.len()).step_by(good.len() / 60) {
            let mut b = good.clone();
            b[k] ^= 0xFF;
            let _ = read(&b);
        }
    }
}
