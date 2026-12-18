//! Minimal ZIP reader (stored + deflate), enough for EPUB containers.

use crate::inflate;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub struct Entry {
    pub name: String,
    pub method: u16,
    pub csize: u64,
    pub usize_: u64,
    pub lho: u64,
}

pub struct Zip {
    file: File,
    pub entries: Vec<Entry>,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

impl Zip {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Zip> {
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        if file_len < 22 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "文件太小，不是有效的 EPUB/ZIP",
            ));
        }
        let tail_len = std::cmp::min(file_len, 66_000) as usize;
        let mut tail = vec![0u8; tail_len];
        file.seek(SeekFrom::Start(file_len - tail_len as u64))?;
        file.read_exact(&mut tail)?;

        let mut eocd: Option<usize> = None;
        if tail_len >= 22 {
            let mut i = tail_len - 22;
            loop {
                if u32le(&tail, i) == 0x0605_4b50 {
                    eocd = Some(i);
                    break;
                }
                if i == 0 {
                    break;
                }
                i -= 1;
            }
        }
        let eocd = eocd.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "找不到 ZIP 中央目录 (EOCD)")
        })?;

        let count = u16le(&tail, eocd + 10) as u64;
        let cd_size = u32le(&tail, eocd + 12) as u64;
        let mut cd_off = u32le(&tail, eocd + 16) as u64;
        if count == 0xFFFF || cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "暂不支持 ZIP64 格式的 EPUB",
            ));
        }
        // Self-extracting / prepended data: shift offset if EOCD says so.
        let eocd_abs = file_len - tail_len as u64 + eocd as u64;
        if cd_off + cd_size > eocd_abs {
            cd_off = eocd_abs - cd_size;
        }

        let mut cd = vec![0u8; cd_size as usize];
        file.seek(SeekFrom::Start(cd_off))?;
        file.read_exact(&mut cd)?;

        let mut entries = Vec::with_capacity(count as usize);
        let mut p = 0usize;
        while p + 46 <= cd.len() {
            if u32le(&cd, p) != 0x0201_4b50 {
                break;
            }
            let method = u16le(&cd, p + 10);
            let csize = u32le(&cd, p + 20) as u64;
            let usize_ = u32le(&cd, p + 24) as u64;
            let nlen = u16le(&cd, p + 28) as usize;
            let elen = u16le(&cd, p + 30) as usize;
            let clen = u16le(&cd, p + 32) as usize;
            let lho = u32le(&cd, p + 42) as u64;
            if p + 46 + nlen > cd.len() {
                break;
            }
            let raw_name = &cd[p + 46..p + 46 + nlen];
            let name = String::from_utf8_lossy(raw_name).replace('\\', "/");
            entries.push(Entry {
                name,
                method,
                csize,
                usize_,
                lho,
            });
            p += 46 + nlen + elen + clen;
        }

        Ok(Zip { file, entries })
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn read(&self, entry: &Entry) -> io::Result<Vec<u8>> {
        let mut f = &self.file;
        let mut hdr = [0u8; 30];
        f.seek(SeekFrom::Start(entry.lho))?;
        f.read_exact(&mut hdr)?;
        if u32le(&hdr, 0) != 0x0403_4b50 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ZIP 本地文件头损坏",
            ));
        }
        let nlen = u16le(&hdr, 26) as u64;
        let elen = u16le(&hdr, 28) as u64;
        let data_off = entry.lho + 30 + nlen + elen;
        let mut raw = vec![0u8; entry.csize as usize];
        f.seek(SeekFrom::Start(data_off))?;
        f.read_exact(&mut raw)?;

        match entry.method {
            0 => Ok(raw),
            8 => inflate::inflate(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            m => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("不支持的压缩方式: {} (仅支持 store/deflate)", m),
            )),
        }
    }

    pub fn read_by_name(&self, name: &str) -> io::Result<Vec<u8>> {
        let e = self.find(name).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("缺失文件: {}", name))
        })?;
        self.read(e)
    }
}
