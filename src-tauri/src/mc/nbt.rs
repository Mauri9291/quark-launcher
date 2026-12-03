//! NBT completo (leer y escribir), para `servers.dat`: hay que poder reescribirlo sin perder
//! campos que Quark no conoce. `worlds.rs` tiene un lector propio más chico para `level.dat`.

use anyhow::{Result, anyhow, bail};

#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    Str(String),
    /// Tipo de los elementos (para escribir una lista vacía igual que estaba) y elementos.
    List(u8, Vec<Nbt>),
    /// En orden: el juego no lo exige, pero así el archivo queda igual.
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Nbt {
    pub fn id(&self) -> u8 {
        match self {
            Nbt::Byte(_) => 1,
            Nbt::Short(_) => 2,
            Nbt::Int(_) => 3,
            Nbt::Long(_) => 4,
            Nbt::Float(_) => 5,
            Nbt::Double(_) => 6,
            Nbt::ByteArray(_) => 7,
            Nbt::Str(_) => 8,
            Nbt::List(..) => 9,
            Nbt::Compound(_) => 10,
            Nbt::IntArray(_) => 11,
            Nbt::LongArray(_) => 12,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Nbt::Str(s) = self { Some(s) } else { None }
    }
    /// Pone (o reemplaza) un campo de un compound.
    pub fn set(&mut self, key: &str, v: Nbt) {
        if let Nbt::Compound(m) = self {
            match m.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = v,
                None => m.push((key.to_string(), v)),
            }
        }
    }
}

const MAX_DEPTH: u32 = 256;

/// Archivo sin comprimir (como `servers.dat`) → (nombre de la raíz, raíz).
pub fn read(bytes: &[u8]) -> Result<(String, Nbt)> {
    let mut r = Reader { b: bytes, i: 0 };
    let t = r.u8()?;
    if t != 10 {
        bail!("NBT que no empieza con un compound");
    }
    let name = r.string()?;
    Ok((name, r.payload(10, 0)?))
}

pub fn write(name: &str, root: &Nbt) -> Vec<u8> {
    let mut out = vec![root.id()];
    put_str(&mut out, name);
    payload(&mut out, root);
    out
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.i.checked_add(n).filter(|e| *e <= self.b.len()).ok_or_else(|| anyhow!("NBT cortado"))?;
        let s = &self.b[self.i..end];
        self.i = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into()?)
    }
    fn len(&mut self) -> Result<usize> {
        let n = i32::from_be_bytes(self.arr()?);
        if n < 0 {
            bail!("NBT con un largo negativo");
        }
        // Cada elemento ocupa al menos un byte: un largo mayor a lo que queda es basura.
        if n as usize > self.b.len() - self.i {
            bail!("NBT cortado");
        }
        Ok(n as usize)
    }
    fn string(&mut self) -> Result<String> {
        let n = u16::from_be_bytes(self.arr()?) as usize;
        Ok(decode_mutf8(self.take(n)?))
    }
    fn payload(&mut self, tag: u8, depth: u32) -> Result<Nbt> {
        if depth > MAX_DEPTH {
            bail!("NBT demasiado anidado");
        }
        Ok(match tag {
            1 => Nbt::Byte(self.u8()? as i8),
            2 => Nbt::Short(i16::from_be_bytes(self.arr()?)),
            3 => Nbt::Int(i32::from_be_bytes(self.arr()?)),
            4 => Nbt::Long(i64::from_be_bytes(self.arr()?)),
            5 => Nbt::Float(f32::from_be_bytes(self.arr()?)),
            6 => Nbt::Double(f64::from_be_bytes(self.arr()?)),
            7 => {
                let n = self.len()?;
                Nbt::ByteArray(self.take(n)?.iter().map(|b| *b as i8).collect())
            }
            8 => Nbt::Str(self.string()?),
            9 => {
                let inner = self.u8()?;
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(4096));
                if inner != 0 {
                    for _ in 0..n {
                        v.push(self.payload(inner, depth + 1)?);
                    }
                }
                Nbt::List(inner, v)
            }
            10 => {
                let mut m = Vec::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let k = self.string()?;
                    let v = self.payload(t, depth + 1)?;
                    m.push((k, v));
                }
                Nbt::Compound(m)
            }
            11 => {
                let n = self.len()?;
                Nbt::IntArray((0..n).map(|_| self.arr().map(i32::from_be_bytes)).collect::<Result<_>>()?)
            }
            12 => {
                let n = self.len()?;
                Nbt::LongArray((0..n).map(|_| self.arr().map(i64::from_be_bytes)).collect::<Result<_>>()?)
            }
            other => bail!("NBT con un tipo desconocido ({other})"),
        })
    }
}

fn payload(out: &mut Vec<u8>, v: &Nbt) {
    match v {
        Nbt::Byte(x) => out.push(*x as u8),
        Nbt::Short(x) => out.extend(x.to_be_bytes()),
        Nbt::Int(x) => out.extend(x.to_be_bytes()),
        Nbt::Long(x) => out.extend(x.to_be_bytes()),
        Nbt::Float(x) => out.extend(x.to_be_bytes()),
        Nbt::Double(x) => out.extend(x.to_be_bytes()),
        Nbt::ByteArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            out.extend(a.iter().map(|b| *b as u8));
        }
        Nbt::Str(s) => put_str(out, s),
        Nbt::List(inner, items) => {
            let inner = items.first().map(Nbt::id).unwrap_or(*inner);
            out.push(inner);
            out.extend((items.len() as i32).to_be_bytes());
            for it in items {
                payload(out, it);
            }
        }
        Nbt::Compound(m) => {
            for (k, v) in m {
                out.push(v.id());
                put_str(out, k);
                payload(out, v);
            }
            out.push(0);
        }
        Nbt::IntArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            for x in a {
                out.extend(x.to_be_bytes());
            }
        }
        Nbt::LongArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            for x in a {
                out.extend(x.to_be_bytes());
            }
        }
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let b = encode_mutf8(s);
    let b = &b[..b.len().min(u16::MAX as usize)];
    out.extend((b.len() as u16).to_be_bytes());
    out.extend(b);
}

/// "UTF-8 modificado" de Java: el carácter nulo va en dos bytes y lo que está fuera del plano
/// básico (emojis), como dos sustitutos de tres bytes cada uno.
fn encode_mutf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x0001..=0x007F => out.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                out.push(0xC0 | (u >> 6) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                out.push(0xE0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 0x3F) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    out
}

fn decode_mutf8(b: &[u8]) -> String {
    let mut units = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as u16;
        if c < 0x80 {
            units.push(c);
            i += 1;
        } else if c & 0xE0 == 0xC0 && i + 1 < b.len() {
            units.push(((c & 0x1F) << 6) | (b[i + 1] as u16 & 0x3F));
            i += 2;
        } else if c & 0xF0 == 0xE0 && i + 2 < b.len() {
            units.push(((c & 0x0F) << 12) | ((b[i + 1] as u16 & 0x3F) << 6) | (b[i + 2] as u16 & 0x3F));
            i += 3;
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta_sin_perder_nada() {
        let root = Nbt::Compound(vec![
            ("servers".into(), Nbt::List(10, vec![Nbt::Compound(vec![
                ("ip".into(), Nbt::Str("mc.ejemplo.com:25566".into())),
                ("name".into(), Nbt::Str("Ñandú 🎮 \0 nulo".into())),
                ("acceptTextures".into(), Nbt::Byte(1)),
                ("raro".into(), Nbt::LongArray(vec![1, -2])),
            ])])),
            ("vacia".into(), Nbt::List(8, vec![])),
            ("todo".into(), Nbt::Compound(vec![
                ("s".into(), Nbt::Short(-3)), ("i".into(), Nbt::Int(7)), ("l".into(), Nbt::Long(1 << 40)),
                ("f".into(), Nbt::Float(1.5)), ("d".into(), Nbt::Double(-2.25)), ("b".into(), Nbt::ByteArray(vec![1, -1])),
                ("ia".into(), Nbt::IntArray(vec![9, 8])),
            ])),
        ]);
        let bytes = write("", &root);
        let (name, back) = read(&bytes).unwrap();
        assert_eq!(name, "");
        assert_eq!(back, root);
        // El nulo va en dos bytes (no corta el string en Java).
        assert!(!encode_mutf8("a\0b").contains(&0));
    }

    #[test]
    fn basura_no_explota() {
        let ok = write("", &Nbt::Compound(vec![("x".into(), Nbt::List(3, vec![Nbt::Int(1), Nbt::Int(2)]))]));
        for cut in 1..ok.len() {
            assert!(read(&ok[..cut]).is_err(), "aceptó {cut} bytes");
        }
        // Lista con un largo enorme
        let mut bad = vec![10, 0, 0, 9, 0, 1, b'x', 3];
        bad.extend(i32::MAX.to_be_bytes());
        assert!(read(&bad).is_err());
    }
}
