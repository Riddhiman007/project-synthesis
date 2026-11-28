pub(crate) struct LcdLine {
    pub(crate) buf: [u8; 16],
    pub(crate) pos: usize,
}

impl LcdLine {
    pub(crate) fn new() -> Self {
        Self {
            buf: [b' '; 16], // Pre-fill with spaces to automatically clear old text
            pos: 0,
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf).unwrap_or("                ")
    }
}

impl ufmt::uWrite for LcdLine {
    type Error = ();
    fn write_str(&mut self, s: &str) -> Result<(), ()> {
        for &b in s.as_bytes() {
            if self.pos < 16 {
                self.buf[self.pos] = b;
                self.pos += 1;
            }
        }
        Ok(())
    }
}
