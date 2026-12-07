//! age 流式加解密，同時計算兩側的 SHA-256 與長度。
//!
//! 解密設有明文長度上限：超過即中止並回傳錯誤，避免以超大密文耗盡磁碟或記憶體。

use std::io::{self, Read, Write};

use sha2::{Digest, Sha256};

use crate::CryptoError;

/// 一側資料流的摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamDigest {
    pub sha256: String,
    pub len: u64,
}

/// 流式加解密的結果：明文與密文兩側的摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CipherStats {
    pub plaintext: StreamDigest,
    pub ciphertext: StreamDigest,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// 包住 Writer，邊寫邊算 SHA-256 與長度。
struct HashWriter<W> {
    inner: W,
    hasher: Sha256,
    len: u64,
}

impl<W: Write> HashWriter<W> {
    fn new(inner: W) -> Self {
        HashWriter {
            inner,
            hasher: Sha256::new(),
            len: 0,
        }
    }
    fn finish(self) -> (W, StreamDigest) {
        let d = StreamDigest {
            sha256: hex::encode(self.hasher.finalize()),
            len: self.len,
        };
        (self.inner, d)
    }
}

impl<W: Write> Write for HashWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.len += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// 包住 Reader，邊讀邊算 SHA-256 與長度。
struct HashReader<R> {
    inner: R,
    hasher: Sha256,
    len: u64,
}

impl<R: Read> HashReader<R> {
    fn new(inner: R) -> Self {
        HashReader {
            inner,
            hasher: Sha256::new(),
            len: 0,
        }
    }
    fn digest(self) -> StreamDigest {
        StreamDigest {
            sha256: hex::encode(self.hasher.finalize()),
            len: self.len,
        }
    }
}

impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hasher.update(&buf[..n]);
        self.len += n as u64;
        Ok(n)
    }
}

/// 把 `plain` 加密給所有 `recipients`，寫入 `out`。
pub fn encrypt_stream<R: Read, W: Write>(
    plain: R,
    out: W,
    recipients: &[age::x25519::Recipient],
) -> Result<CipherStats, CryptoError> {
    if recipients.is_empty() {
        return Err(CryptoError::NoRecipients);
    }
    let enc = age::Encryptor::with_recipients(recipients.iter().map(|r| r as &dyn age::Recipient))
        .map_err(|e| CryptoError::Encrypt(format!("{e:?}")))?;
    let mut plain = HashReader::new(plain);
    let cipher_w = HashWriter::new(out);
    let mut w = enc
        .wrap_output(cipher_w)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    io::copy(&mut plain, &mut w).map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    let cipher_w = w
        .finish()
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    let (_, ciphertext) = cipher_w.finish();
    Ok(CipherStats {
        plaintext: plain.digest(),
        ciphertext,
    })
}

/// 以 `identity` 解密 `cipher` 寫入 `out`；明文超過 `max_plain_len` 即中止。
///
/// 失敗時 `out` 可能已寫入部分明文：呼叫端必須把 `out` 視為不可信並丟棄
/// （例如寫入暫存檔，成功且摘要相符後才使用）。
pub fn decrypt_stream<R: Read, W: Write>(
    cipher: R,
    out: W,
    identity: &age::x25519::Identity,
    max_plain_len: u64,
) -> Result<CipherStats, CryptoError> {
    decrypt_stream_inner(cipher, out, identity, max_plain_len, false)
}

/// `distinguish_recipient`：收件者不含本機金鑰時回 [`CryptoError::NotARecipient`]（以 age 的錯誤型別判定），
/// 否則與其他解密失敗同為 [`CryptoError::Decrypt`]（既有行為）。
fn decrypt_stream_inner<R: Read, W: Write>(
    cipher: R,
    out: W,
    identity: &age::x25519::Identity,
    max_plain_len: u64,
    distinguish_recipient: bool,
) -> Result<CipherStats, CryptoError> {
    let mut cipher = HashReader::new(cipher);
    let dec =
        age::Decryptor::new(&mut cipher).map_err(|e| CryptoError::Header(format!("{e:?}")))?;
    let reader = dec
        .decrypt(std::iter::once(identity as &dyn age::Identity))
        .map_err(|e| match e {
            age::DecryptError::NoMatchingKeys if distinguish_recipient => {
                CryptoError::NotARecipient
            }
            other => CryptoError::Decrypt(format!("{other:?}")),
        })?;
    let mut plain_w = HashWriter::new(out);
    // 多讀一個位元組，用來判斷是否超過上限
    let mut limited = reader.take(max_plain_len.saturating_add(1));
    io::copy(&mut limited, &mut plain_w).map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    let (_, plaintext) = plain_w.finish();
    if plaintext.len > max_plain_len {
        return Err(CryptoError::TooLarge {
            limit: max_plain_len,
        });
    }
    // 讀完 age 尾端後，密文側不應有剩餘資料
    let mut rest = [0u8; 1];
    if limited
        .into_inner()
        .read(&mut rest)
        .map_err(|e| CryptoError::Decrypt(e.to_string()))?
        != 0
    {
        return Err(CryptoError::Decrypt("密文尾端有多餘資料".into()));
    }
    let mut tail = Vec::new();
    cipher
        .read_to_end(&mut tail)
        .map_err(|e| CryptoError::Decrypt(e.to_string()))?;
    if !tail.is_empty() {
        return Err(CryptoError::Decrypt("密文尾端有多餘資料".into()));
    }
    Ok(CipherStats {
        plaintext,
        ciphertext: cipher.digest(),
    })
}

/// 記憶體版加密（小物件，例如 manifest）。
pub fn encrypt_bytes(
    plain: &[u8],
    recipients: &[age::x25519::Recipient],
) -> Result<Vec<u8>, CryptoError> {
    let mut out = Vec::new();
    encrypt_stream(plain, &mut out, recipients)?;
    Ok(out)
}

/// 記憶體版解密；失敗時不回傳任何明文。
pub fn decrypt_bytes(
    cipher: &[u8],
    identity: &age::x25519::Identity,
    max_plain_len: u64,
) -> Result<Vec<u8>, CryptoError> {
    let mut out = Vec::new();
    decrypt_stream(cipher, &mut out, identity, max_plain_len)?;
    Ok(out)
}

/// 同 [`decrypt_bytes`]，但密文的收件者不含本機金鑰時回 [`CryptoError::NotARecipient`]，
/// 讓上層能以錯誤型別（而非訊息字串）判定「尚未加密給本機」（D20 決定 10）。
pub fn decrypt_bytes_checked(
    cipher: &[u8],
    identity: &age::x25519::Identity,
    max_plain_len: u64,
) -> Result<Vec<u8>, CryptoError> {
    let mut out = Vec::new();
    decrypt_stream_inner(cipher, &mut out, identity, max_plain_len, true)?;
    Ok(out)
}
