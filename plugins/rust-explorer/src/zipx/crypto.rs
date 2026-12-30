//! Traditional PKWARE ZIP encryption.
use std::io::{self, Read};

pub(super) struct Decrypt<R> {
    inner: R,
    keys: [u32; 3],
}

impl<R: Read> Decrypt<R> {
    pub(super) fn new(inner: R, password: &str, check: u8) -> io::Result<Self> {
        let mut d = Self { inner, keys: [0x12345678, 0x23456789, 0x34567890] };
        for b in password.bytes() { d.update(b); }
        let mut header = [0; 12];
        d.read_exact(&mut header)?;
        if header[11] != check { return Err(io::Error::other("incorrect password")); }
        Ok(d)
    }

    fn update(&mut self, b: u8) {
        let crc = |c: u32, b: u8| (c >> 8) ^ super::TABLE[((c ^ u32::from(b)) & 255) as usize];
        self.keys[0] = crc(self.keys[0], b);
        self.keys[1] = self.keys[1].wrapping_add(self.keys[0] & 255).wrapping_mul(134775813).wrapping_add(1);
        self.keys[2] = crc(self.keys[2], (self.keys[1] >> 24) as u8);
    }
}

impl<R: Read> Read for Decrypt<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        for b in &mut buf[..n] {
            let t = (self.keys[2] | 2) & 0xffff;
            *b ^= (t.wrapping_mul(t ^ 1) >> 8) as u8;
            self.update(*b);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::{io::{Cursor, Write}, path::PathBuf};
    use zip::{ZipWriter, write::SimpleFileOptions, unstable::write::FileOptionsExt};

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn reads_zipcrypto_and_rejects_the_wrong_password() {
        let dir = Temp(std::env::temp_dir().join(format!("winrust-zipcrypto-{}", std::process::id())));
        std::fs::create_dir(&dir.0).unwrap();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
            .with_deprecated_encryption(b"correct password").unwrap();
        writer.start_file("hello.txt", options).unwrap();
        writer.write_all(b"hello from an encrypted archive").unwrap();
        let archive = dir.0.join("test.zip");
        std::fs::write(&archive, writer.finish().unwrap().into_inner()).unwrap();
        assert!(super::super::encrypted(&archive));
        let out = dir.0.join("out");
        assert!(super::super::extract_password(&archive, &out, None, Some("wrong"), |_| {}, |_| true).is_err());
        assert!(!out.exists());
        super::super::extract_password(&archive, &out, None, Some("correct password"), |_| {}, |_| true).unwrap();
        assert_eq!(std::fs::read(out.join("hello.txt")).unwrap(), b"hello from an encrypted archive");
    }
}
