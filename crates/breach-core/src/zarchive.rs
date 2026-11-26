//! Minimal read-only ZArchive (`.zar`) reader. Owner: sub-agent B.
//!
//! Only `library` (and `trophies`) use this module.
//!
//! Written from the public description of Exzap's ZArchive format (MIT-0).
//! Archives can be hundreds of gigabytes, so the reader never maps or reads
//! the whole file: it reads the 144-byte footer, then only the tree entries,
//! names, offset records and 64 KiB blocks a lookup actually touches.
//!
//! Layout (all integers big-endian), verified against real PS5 dumps:
//!
//! - **Footer** (last 144 bytes): six `(offset: u64, size: u64)` sections
//!   (compressed data, offset records, name table, file tree, meta directory,
//!   meta data), a 32-byte SHA-256 of the archive, `total_size: u64` (must equal
//!   the file length), `version: u32 = 0x61BF3A01`, `magic: u32 = 0x169F52D6`.
//! - **Compressed data:** the concatenated content of every file, cut into
//!   64 KiB blocks. Each block is one zstd frame, or stored raw when its stored
//!   size is exactly 64 KiB.
//! - **Offset records** (40 bytes each, one per 16 blocks): `base: u64`
//!   (offset of the first block inside the data section) and 16 × `u16`
//!   holding `stored_size - 1` of each block.
//! - **Name table:** a 1-byte length (`< 0x80`), or 2 bytes
//!   `(b0 & 0x7F) | b1 << 7` when `b0 & 0x80`, followed by the name bytes.
//! - **File tree** (16 bytes per node, node 0 is the root):
//!   `name_offset_and_type: u32` (bit 31 set = file; low 31 bits = offset into
//!   the name table, `0x7FFFFFFF` for the root), then for a file
//!   `offset_lo: u32, size_lo: u32, hi: u32` (offset bits 32..48 in the low half
//!   of `hi`, size bits 32..48 in the high half); for a directory
//!   `first_child: u32, child_count: u32, reserved: u32`.
//!
//! Path lookups are ASCII case-insensitive and accept `/` or `\` separators.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Uncompressed block size.
pub const BLOCK_SIZE: usize = 64 * 1024;
const BLOCKS_PER_RECORD: u64 = 16;
const OFFSET_RECORD_SIZE: u64 = 8 + 2 * BLOCKS_PER_RECORD;
const NODE_SIZE: u64 = 16;
const FOOTER_SIZE: u64 = 6 * 16 + 32 + 8 + 4 + 4;
pub const MAGIC: u32 = 0x169F_52D6;
pub const VERSION: u32 = 0x61BF_3A01;
const ROOT_NAME: u32 = 0x7FFF_FFFF;
const FILE_FLAG: u32 = 0x8000_0000;

/// Largest offset-record table accepted (enough for a ~6.8 TB archive).
const MAX_OFFSET_TABLE: u64 = 256 * 1024 * 1024;
/// Largest name table / file tree accepted.
const MAX_TREE_TABLE: u64 = 128 * 1024 * 1024;
/// Default cap for [`ZArchive::read_file`].
pub const DEFAULT_MAX_READ: u64 = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ZArchiveError {
    #[error("reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("not a ZArchive: {0}")]
    Format(String),
    #[error("not found in archive: {0}")]
    NotFound(String),
    #[error("{path} in archive is {size} bytes, more than the {limit}-byte limit")]
    TooLarge { path: String, size: u64, limit: u64 },
    #[error("{0} in archive is a directory")]
    IsDirectory(String),
    #[error("{0} in archive is not a directory")]
    NotADirectory(String),
}

fn fmt_err(msg: impl Into<String>) -> ZArchiveError {
    ZArchiveError::Format(msg.into())
}

#[derive(Debug, Clone, Copy)]
struct Section {
    offset: u64,
    size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeKind {
    File { offset: u64, size: u64 },
    Dir { first: u32, count: u32 },
}

#[derive(Debug, Clone, Copy)]
struct Node {
    name_offset: u32,
    kind: NodeKind,
}

impl Node {
    fn decode(b: &[u8; 16]) -> Self {
        let w = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (head, a, s, hi) = (w(0), w(4), w(8), w(12));
        let kind = if head & FILE_FLAG != 0 {
            NodeKind::File {
                offset: u64::from(a) | (u64::from(hi & 0xFFFF) << 32),
                size: u64::from(s) | (u64::from(hi >> 16) << 32),
            }
        } else {
            NodeKind::Dir { first: a, count: s }
        };
        Node {
            name_offset: head & !FILE_FLAG,
            kind,
        }
    }
}

/// One entry of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    /// File size in bytes, 0 for directories.
    pub size: u64,
}

/// An open `.zar` archive. Holds only the file handle and the footer.
pub struct ZArchive {
    path: PathBuf,
    file: File,
    data: Section,
    offsets: Section,
    names: Section,
    tree: Section,
    node_count: u64,
    record_count: u64,
    /// Last decompressed block, so small neighbouring files share a read.
    cache: Option<(u64, Vec<u8>)>,
}

impl std::fmt::Debug for ZArchive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZArchive")
            .field("path", &self.path)
            .field("nodes", &self.node_count)
            .finish_non_exhaustive()
    }
}

impl ZArchive {
    /// Open read-only and validate the footer. Reads 144 bytes plus the root node.
    pub fn open(path: &Path) -> Result<Self, ZArchiveError> {
        let io = |source| ZArchiveError::Io {
            path: path.to_path_buf(),
            source,
        };
        let mut file = File::open(path).map_err(io)?;
        let len = file.seek(SeekFrom::End(0)).map_err(io)?;
        if len < FOOTER_SIZE {
            return Err(fmt_err("file is smaller than a ZArchive footer"));
        }
        let footer_at = len - FOOTER_SIZE;
        let mut footer = [0u8; FOOTER_SIZE as usize];
        file.seek(SeekFrom::Start(footer_at)).map_err(io)?;
        file.read_exact(&mut footer).map_err(io)?;

        let u64_at = |i: usize| {
            let mut b = [0u8; 8];
            b.copy_from_slice(&footer[i..i + 8]);
            u64::from_be_bytes(b)
        };
        let u32_at = |i: usize| {
            let mut b = [0u8; 4];
            b.copy_from_slice(&footer[i..i + 4]);
            u32::from_be_bytes(b)
        };
        let magic = u32_at(140);
        let version = u32_at(136);
        let total = u64_at(128);
        if magic != MAGIC {
            return Err(fmt_err(format!("bad magic {magic:#010x}")));
        }
        if version != VERSION {
            return Err(fmt_err(format!("unsupported version {version:#010x}")));
        }
        if total != len {
            return Err(fmt_err(format!(
                "footer says {total} bytes but the file has {len} (truncated?)"
            )));
        }
        let mut sections = [Section { offset: 0, size: 0 }; 6];
        for (i, s) in sections.iter_mut().enumerate() {
            s.offset = u64_at(i * 16);
            s.size = u64_at(i * 16 + 8);
            let end = s.offset.checked_add(s.size);
            if end.is_none_or(|end| end > footer_at) {
                return Err(fmt_err(format!("section {i} lies outside the file")));
            }
        }
        let [data, offsets, names, tree, _, _] = sections;
        if offsets.size % OFFSET_RECORD_SIZE != 0 || offsets.size > MAX_OFFSET_TABLE {
            return Err(fmt_err("bad offset-record table size"));
        }
        if tree.size == 0 || tree.size % NODE_SIZE != 0 || tree.size > MAX_TREE_TABLE {
            return Err(fmt_err("bad file-tree size"));
        }
        if names.size > MAX_TREE_TABLE {
            return Err(fmt_err("bad name-table size"));
        }
        let zar = ZArchive {
            path: path.to_path_buf(),
            file,
            data,
            offsets,
            names,
            tree,
            node_count: tree.size / NODE_SIZE,
            record_count: offsets.size / OFFSET_RECORD_SIZE,
            cache: None,
        };
        let root = zar.node(0)?;
        if root.name_offset != ROOT_NAME || !matches!(root.kind, NodeKind::Dir { .. }) {
            return Err(fmt_err("first file-tree node is not the root directory"));
        }
        Ok(zar)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Names in a directory (`""` = root), in archive order.
    pub fn list_dir(&self, dir: &str) -> Result<Vec<String>, ZArchiveError> {
        Ok(self.read_dir(dir)?.into_iter().map(|e| e.name).collect())
    }

    /// Entries (name, kind, size) in a directory (`""` = root).
    pub fn read_dir(&self, dir: &str) -> Result<Vec<DirEntry>, ZArchiveError> {
        let node = self.lookup(dir)?;
        let NodeKind::Dir { first, count } = node.kind else {
            return Err(ZArchiveError::NotADirectory(dir.to_string()));
        };
        self.children(first, count)?
            .into_iter()
            .map(|child| {
                let name = self.name(child.name_offset)?;
                let (is_dir, size) = match child.kind {
                    NodeKind::File { size, .. } => (false, size),
                    NodeKind::Dir { .. } => (true, 0),
                };
                Ok(DirEntry {
                    name: String::from_utf8_lossy(&name).into_owned(),
                    is_dir,
                    size,
                })
            })
            .collect()
    }

    /// True if `path` exists and is a file.
    pub fn is_file(&self, path: &str) -> bool {
        matches!(self.lookup(path).map(|n| n.kind), Ok(NodeKind::File { .. }))
    }

    /// Size of the file at `path`.
    pub fn file_size(&self, path: &str) -> Result<u64, ZArchiveError> {
        match self.lookup(path)?.kind {
            NodeKind::File { size, .. } => Ok(size),
            NodeKind::Dir { .. } => Err(ZArchiveError::IsDirectory(path.to_string())),
        }
    }

    /// Whole contents of a small file, e.g. `sce_sys/param.json`.
    /// Files over [`DEFAULT_MAX_READ`] are refused with [`ZArchiveError::TooLarge`].
    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, ZArchiveError> {
        self.read_file_limited(path, DEFAULT_MAX_READ)
    }

    /// Like [`read_file`](Self::read_file), refusing files larger than `limit` bytes.
    pub fn read_file_limited(&mut self, path: &str, limit: u64) -> Result<Vec<u8>, ZArchiveError> {
        let (offset, size) = match self.lookup(path)?.kind {
            NodeKind::File { offset, size } => (offset, size),
            NodeKind::Dir { .. } => return Err(ZArchiveError::IsDirectory(path.to_string())),
        };
        if size > limit {
            return Err(ZArchiveError::TooLarge {
                path: path.to_string(),
                size,
                limit,
            });
        }
        let max_data = self
            .record_count
            .saturating_mul(BLOCKS_PER_RECORD)
            .saturating_mul(BLOCK_SIZE as u64);
        if offset.checked_add(size).is_none_or(|end| end > max_data) {
            return Err(fmt_err(format!(
                "{path}: data lies outside the block table"
            )));
        }
        let len = usize::try_from(size).map_err(|_| fmt_err("file too large for memory"))?;
        let mut out = Vec::with_capacity(len);
        let mut pos = offset;
        while out.len() < len {
            let block_index = pos / BLOCK_SIZE as u64;
            let within = (pos % BLOCK_SIZE as u64) as usize;
            let want = (len - out.len()).min(BLOCK_SIZE - within);
            let block = self.block(block_index)?;
            let chunk = block
                .get(within..within + want)
                .ok_or_else(|| fmt_err(format!("{path}: block {block_index} is short")))?;
            out.extend_from_slice(chunk);
            pos += want as u64;
        }
        Ok(out)
    }

    // ---- internals ----------------------------------------------------------

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), ZArchiveError> {
        let io = |source| ZArchiveError::Io {
            path: self.path.clone(),
            source,
        };
        let mut f = &self.file;
        f.seek(SeekFrom::Start(offset)).map_err(io)?;
        f.read_exact(buf).map_err(io)
    }

    fn node(&self, index: u32) -> Result<Node, ZArchiveError> {
        if u64::from(index) >= self.node_count {
            return Err(fmt_err(format!("node {index} is out of range")));
        }
        let mut b = [0u8; 16];
        self.read_at(self.tree.offset + u64::from(index) * NODE_SIZE, &mut b)?;
        Ok(Node::decode(&b))
    }

    fn children(&self, first: u32, count: u32) -> Result<Vec<Node>, ZArchiveError> {
        let end = u64::from(first) + u64::from(count);
        if end > self.node_count {
            return Err(fmt_err("directory range lies outside the file tree"));
        }
        // Bounded by the file-tree size, which is capped at open.
        let mut raw = vec![0u8; count as usize * NODE_SIZE as usize];
        self.read_at(self.tree.offset + u64::from(first) * NODE_SIZE, &mut raw)?;
        Ok(raw.as_chunks::<16>().0.iter().map(Node::decode).collect())
    }

    fn name(&self, offset: u32) -> Result<Vec<u8>, ZArchiveError> {
        if offset == ROOT_NAME {
            return Ok(Vec::new());
        }
        let off = u64::from(offset);
        let remaining = self
            .names
            .size
            .checked_sub(off)
            .filter(|r| *r > 0)
            .ok_or_else(|| fmt_err("name offset is out of range"))?;
        let mut head = [0u8; 2];
        let head_len = remaining.min(2) as usize;
        self.read_at(self.names.offset + off, &mut head[..head_len])?;
        let (len, skip) = if head[0] & 0x80 == 0 {
            (u64::from(head[0]), 1)
        } else {
            if head_len < 2 {
                return Err(fmt_err("name header is truncated"));
            }
            (u64::from(head[0] & 0x7F) | (u64::from(head[1]) << 7), 2)
        };
        if skip + len > remaining {
            return Err(fmt_err("name is truncated"));
        }
        // At most 32767 bytes.
        let mut name = vec![0u8; len as usize];
        self.read_at(self.names.offset + off + skip, &mut name)?;
        Ok(name)
    }

    fn lookup(&self, path: &str) -> Result<Node, ZArchiveError> {
        let mut node = self.node(0)?;
        for component in path.split(['/', '\\']).filter(|c| !c.is_empty()) {
            let NodeKind::Dir { first, count } = node.kind else {
                return Err(ZArchiveError::NotFound(path.to_string()));
            };
            let mut found = None;
            for child in self.children(first, count)? {
                if self
                    .name(child.name_offset)?
                    .eq_ignore_ascii_case(component.as_bytes())
                {
                    found = Some(child);
                    break;
                }
            }
            node = found.ok_or_else(|| ZArchiveError::NotFound(path.to_string()))?;
        }
        Ok(node)
    }

    fn block(&mut self, index: u64) -> Result<&[u8], ZArchiveError> {
        let cached = matches!(&self.cache, Some((i, _)) if *i == index);
        if !cached {
            let data = self.load_block(index)?;
            self.cache = Some((index, data));
        }
        match &self.cache {
            Some((_, data)) => Ok(data),
            None => Err(fmt_err("block cache is empty")),
        }
    }

    fn load_block(&self, index: u64) -> Result<Vec<u8>, ZArchiveError> {
        let record = index / BLOCKS_PER_RECORD;
        let sub = (index % BLOCKS_PER_RECORD) as usize;
        if record >= self.record_count {
            return Err(fmt_err(format!("block {index} has no offset record")));
        }
        let mut raw = [0u8; OFFSET_RECORD_SIZE as usize];
        self.read_at(self.offsets.offset + record * OFFSET_RECORD_SIZE, &mut raw)?;
        let mut base = [0u8; 8];
        base.copy_from_slice(&raw[..8]);
        let mut start = u64::from_be_bytes(base);
        let size_of =
            |i: usize| u64::from(u16::from_be_bytes([raw[8 + 2 * i], raw[9 + 2 * i]])) + 1;
        for i in 0..sub {
            start = start
                .checked_add(size_of(i))
                .ok_or_else(|| fmt_err("block offset overflows"))?;
        }
        let stored = size_of(sub);
        if start
            .checked_add(stored)
            .is_none_or(|end| end > self.data.size)
        {
            return Err(fmt_err(format!(
                "block {index} lies outside the data section"
            )));
        }
        // At most 64 KiB.
        let mut buf = vec![0u8; stored as usize];
        self.read_at(self.data.offset + start, &mut buf)?;
        if stored == BLOCK_SIZE as u64 {
            return Ok(buf);
        }
        zstd::bulk::decompress(&buf, BLOCK_SIZE)
            .map_err(|e| fmt_err(format!("block {index} does not decompress: {e}")))
    }
}
