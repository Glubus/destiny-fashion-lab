//! A parsed container and its file lookups.

use super::{
    entry::{ENTRY_LEN, File},
    header::{HEADER_LEN, Header},
};
use crate::Error;

/// A parsed TGXM container, borrowing the bytes it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container<'a> {
    /// Format version from the header.
    pub version: u32,
    /// `XXXXXXXXXX-X`: the geometry hash gear files refer to.
    pub identifier: &'a str,
    files: Vec<File<'a>>,
}

impl<'a> Container<'a> {
    /// Splits a `.tgxm` file into its named files, without copying them.
    ///
    /// # Errors
    /// [`Error::Magic`] when the bytes are not a TGXM container,
    /// [`Error::Truncated`] when the header, the entry table or a file runs
    /// past the end, [`Error::Name`] when a name is not UTF-8.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let header = Header::parse(bytes)?;
        let files = (0..header.count)
            .map(|index| File::parse(bytes, header.table, index))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            version: header.version,
            identifier: header.identifier,
            files,
        })
    }

    /// A container of `files`, to write with [`Self::to_bytes`].
    #[must_use]
    pub fn new(version: u32, identifier: &'a str, files: Vec<File<'a>>) -> Self {
        Self {
            version,
            identifier,
            files,
        }
    }

    /// The `.tgxm` file of this container, laid out as Bungie's are: the
    /// header, the entry table, then the files back to back in table
    /// order. [`Self::parse`] reads it back.
    ///
    /// # Errors
    /// [`Error::Unwritable`] when a name or the identifier fills its
    /// 256-byte field, or the file would pass 4 GiB.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let table = HEADER_LEN;
        let data = table + self.files.len() * ENTRY_LEN;
        let len = data + self.files.iter().map(|f| f.data.len()).sum::<usize>();
        let mut out = Vec::with_capacity(len);
        Header {
            version: self.version,
            table,
            count: self.files.len(),
            identifier: self.identifier,
        }
        .write(&mut out)?;
        let mut offset = data;
        for file in &self.files {
            file.write_entry(&mut out, offset)?;
            offset += file.data.len();
        }
        for file in &self.files {
            out.extend_from_slice(file.data);
        }
        Ok(out)
    }

    /// Every file, in table order.
    #[must_use]
    pub fn files(&self) -> &[File<'a>] {
        &self.files
    }

    /// The file with this name, if any.
    #[must_use]
    pub fn file(&self, name: &str) -> Option<&'a [u8]> {
        self.files.iter().find(|f| f.name == name).map(|f| f.data)
    }

    /// The file with this name.
    ///
    /// # Errors
    /// [`Error::MissingFile`] when there is none.
    pub fn require(&self, name: &str) -> Result<&'a [u8], Error> {
        self.file(name)
            .ok_or_else(|| Error::MissingFile(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_containers_read_back() {
        let files = vec![
            File {
                name: "a.png",
                data: b"first",
            },
            File {
                name: "b.jpg",
                data: b"",
            },
            File {
                name: "c.bin",
                data: b"third file",
            },
        ];
        let container = Container::new(2, "1234567890-0", files);
        let bytes = container.to_bytes().expect("writable");
        assert_eq!(Container::parse(&bytes).expect("readable"), container);
        assert_eq!(bytes.len(), 272 + 3 * 272 + 15);

        let long = "x".repeat(256);
        let unwritable = Container::new(
            2,
            "id",
            vec![File {
                name: &long,
                data: b"",
            }],
        );
        assert!(matches!(
            unwritable.to_bytes(),
            Err(Error::Unwritable("file name"))
        ));
    }
}
