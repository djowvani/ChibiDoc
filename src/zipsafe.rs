//! Shared ZIP reader with hard limits against oversized archives and zip bombs.

use std::io::{Cursor, Read, Seek};

use zip::ZipArchive;

use crate::docx::DocError;

pub const MAX_ENTRIES: usize = 2048;
pub const MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 96 * 1024 * 1024;
pub const MAX_RATIO: u64 = 120;
const RATIO_FLOOR: u64 = 64 * 1024;

pub struct SafeZip<R: Read + Seek> {
    archive: ZipArchive<R>,
    total: u64,
}

impl SafeZip<Cursor<Vec<u8>>> {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DocError> {
        let archive = ZipArchive::new(Cursor::new(bytes.to_vec()))?;
        if archive.len() > MAX_ENTRIES {
            return Err(DocError::Message(
                "O arquivo compactado tem entradas demais.".into(),
            ));
        }
        Ok(Self { archive, total: 0 })
    }
}

impl<R: Read + Seek> SafeZip<R> {
    pub fn len(&self) -> usize {
        self.archive.len()
    }

    pub fn is_empty(&self) -> bool {
        self.archive.is_empty()
    }

    pub fn entry_name(&mut self, index: usize) -> Result<String, DocError> {
        let file = self.archive.by_index(index)?;
        Ok(file.name().replace('\\', "/"))
    }

    pub fn read_exact(&mut self, name: &str) -> Result<Option<Vec<u8>>, DocError> {
        let want = normalize(name);
        let mut found = None;
        for i in 0..self.archive.len() {
            let file = self.archive.by_index(i)?;
            if normalize(file.name()) == want {
                found = Some(i);
                break;
            }
        }
        match found {
            Some(i) => self.read_index(i).map(Some),
            None => Ok(None),
        }
    }

    pub fn read_suffix(&mut self, name: &str) -> Result<Option<Vec<u8>>, DocError> {
        let want = normalize(name);
        let mut found = None;
        for i in 0..self.archive.len() {
            let file = self.archive.by_index(i)?;
            let n = normalize(file.name());
            if n == want || n.ends_with(&want) {
                found = Some(i);
                break;
            }
        }
        match found {
            Some(i) => self.read_index(i).map(Some),
            None => Ok(None),
        }
    }

    pub fn read_text_exact(&mut self, name: &str) -> Result<Option<String>, DocError> {
        Ok(self.read_exact(name)?.map(|b| decode_xml_bytes(&b)))
    }

    pub fn read_text_suffix(&mut self, name: &str) -> Result<Option<String>, DocError> {
        Ok(self.read_suffix(name)?.map(|b| decode_xml_bytes(&b)))
    }

    fn read_index(&mut self, index: usize) -> Result<Vec<u8>, DocError> {
        let mut file = self.archive.by_index(index)?;
        let declared = file.size();
        let compressed = file.compressed_size();
        if declared > MAX_ENTRY_BYTES {
            return Err(DocError::Message(
                "Uma parte do documento é grande demais.".into(),
            ));
        }
        if compressed > 0 && declared > RATIO_FLOOR && declared / compressed.max(1) > MAX_RATIO {
            return Err(DocError::Message(
                "O arquivo compactado parece ser uma bomba ZIP.".into(),
            ));
        }

        let mut buf = Vec::new();
        let mut limited = (&mut file).take(MAX_ENTRY_BYTES + 1);
        limited.read_to_end(&mut buf)?;
        if buf.len() as u64 > MAX_ENTRY_BYTES {
            return Err(DocError::Message(
                "Uma parte do documento é grande demais.".into(),
            ));
        }
        if compressed > 0
            && buf.len() as u64 > RATIO_FLOOR
            && (buf.len() as u64) / compressed.max(1) > MAX_RATIO
        {
            return Err(DocError::Message(
                "O arquivo compactado parece ser uma bomba ZIP.".into(),
            ));
        }
        self.total = self.total.saturating_add(buf.len() as u64);
        if self.total > MAX_TOTAL_BYTES {
            return Err(DocError::Message(
                "O documento descompactado é grande demais.".into(),
            ));
        }
        Ok(buf)
    }
}

fn normalize(name: &str) -> String {
    name.replace('\\', "/").to_ascii_lowercase()
}

pub fn decode_xml_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}
