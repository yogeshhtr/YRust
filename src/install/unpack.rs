//! The embedded exes: build.rs packs them together as one LZMA stream, this reads them back one by one.
use sha2::Digest;
use std::io::{Error, ErrorKind, Read, Result};

/// An embedded exe: its name, its SHA-256, and where it starts in the unpacked data and how long it is.
pub(crate) type Packed = (&'static str, &'static str, usize, usize);

/// In the order of the stream it is read once; going back starts over.
pub(crate) struct Unpacker<'a> {
    packed: &'a [u8],
    open: Option<(lzma_rust2::LzmaReader<&'a [u8]>, usize)>, // and how far it is read
}

impl<'a> Unpacker<'a> {
    pub(crate) fn new(packed: &'a [u8]) -> Self {
        Self { packed, open: None }
    }

    /// The original exe, checked against its SHA-256.
    pub(crate) fn exe(&mut self, (name, sha, start, len): &Packed) -> Result<Vec<u8>> {
        // taken out: after an error the next call starts over
        let (mut lzma, at) = match self.open.take() {
            Some((lzma, at)) if at <= *start => (lzma, at),
            _ => (lzma_rust2::LzmaReader::new_mem_limit(self.packed, u32::MAX, None)?, 0),
        };
        std::io::copy(&mut lzma.by_ref().take((start - at) as u64), &mut std::io::sink())?;
        let mut exe = vec![0; *len];
        lzma.read_exact(&mut exe)?;
        if sha2::Sha256::digest(&exe).iter().map(|b| format!("{b:02x}")).collect::<String>() != *sha {
            return Err(Error::new(ErrorKind::InvalidData, format!("{name}: damaged installer")));
        }
        self.open = Some((lzma, start + len));
        Ok(exe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn exes_come_back_in_any_order_and_damage_is_noticed() {
        // as build.rs packs them
        let exes: Vec<Vec<u8>> = (1..4u32).map(|n| (0..n * 50_000).map(|i| ((i % 1000) * (i / 7) * n / 8) as u8).collect()).collect();
        let all = exes.concat();
        let mut options = lzma_rust2::LzmaOptions::with_preset(9);
        options.dict_size = (all.len() as u32).next_multiple_of(1 << 20);
        options.nice_len = lzma_rust2::LzmaOptions::NICE_LEN_MAX;
        let mut w = lzma_rust2::LzmaWriter::new_use_header(Vec::new(), &options, Some(all.len() as u64)).unwrap();
        w.write_all(&all).unwrap();
        let mut packed = w.finish().unwrap();
        let mut at = 0;
        let list: Vec<Packed> = exes.iter().map(|e| {
            let sha: String = sha2::Sha256::digest(e).iter().map(|b| format!("{b:02x}")).collect();
            at += e.len();
            ("x.exe", &*sha.leak(), at - e.len(), e.len())
        }).collect();
        let mut u = Unpacker::new(&packed);
        for i in [0, 1, 2, 0, 2, 2, 1] {
            assert!(u.exe(&list[i]).unwrap() == exes[i], "exe {i}");
        }
        let middle = packed.len() / 2;
        packed[middle] ^= 0x55;
        assert!(Unpacker::new(&packed).exe(&list[2]).is_err());
    }
}
