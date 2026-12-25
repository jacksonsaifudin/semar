//! AT-SPI Linux lewat soket D-Bus manual, nol dependensi.
//!
//! Kenapa manual: SEMAR nol dependensi crate, jadi tidak ada
//! zbus/dbus. Yang dibangun di sini adalah subset D-Bus
//! terkecil yang aman untuk AT-SPI: autentikasi EXTERNAL,
//! Hello, panggilan metode sinkron dengan balasan yang
//! dicocokkan serialnya, dan codec nilai untuk tanda tangan
//! yang benar-benar dipakai AT-SPI (`s o u i b au a(so)
//! a(sss) (iiii) v`). Setiap pesan berbatas ukuran, setiap
//! string/array berbatas panjang, perataan (alignment)
//! D-Bus ditegakkan, dan tanda tangan balasan wajib cocok
//! persis dengan yang diharapkan sebelum nilai dipakai.
//! Pesan dari bus adalah data tak tepercaya: parse gagal
//! adalah galat terstruktur, bukan panik dan bukan tebakan.
//!
//! Alur: alamat bus aksesibilitas dari `AT_SPI_BUS_ADDRESS`
//! atau `org.a11y.Bus.GetAddress` di bus sesi; akar pohon
//! `org.a11y.atspi.Registry` di `/org/a11y/atspi/accessible/root`;
//! anak akar = aplikasi; telusuri pohon tiap aplikasi
//! dengan batas node/kedalaman/waktu yang sama dengan
//! backend lain. Jendela aktif Linux tidak bisa dipastikan
//! dari AT-SPI saja (keadaan ACTIVE/FOCUSED pada frame
//! dipakai bila ada); enumerasi mencakup semua aplikasi
//! yang terdaftar di bus aksesibilitas, dan identitas
//! elemen mengikat nama bus + path objeknya.
//!
//! Bila bus tidak ada (headless, Wayland tanpa AT-SPI,
//! aksesibilitas mati), hasilnya galat terstruktur dengan
//! alasan persisnya — bukan daftar kosong karangan.

use crate::elements::ElementBackendError;

/// Batas satu pesan D-Bus yang diterima. Balasan AT-SPI
/// yang sah untuk panggilan kita jauh di bawah ini.
pub const MAX_DBUS_MESSAGE_BYTES: usize = 1024 * 1024;
pub const MAX_DBUS_STRING_BYTES: usize = 64 * 1024;
pub const MAX_DBUS_ARRAY_ITEMS: usize = 4096;

/// Nilai D-Bus subset yang dipakai AT-SPI/SEMAR.
#[derive(Debug, Clone, PartialEq)]
pub enum DbusValue {
    String(String),
    ObjectPath(String),
    Uint32(u32),
    Int32(i32),
    Bool(bool),
    Uint32Array(Vec<u32>),
    /// a(so): rujukan objek AT-SPI (nama bus, path).
    ObjectRefs(Vec<(String, String)>),
    /// a(sss): daftar aksi AT-SPI (nama, deskripsi, binding).
    StringTriples(Vec<(String, String, String)>),
    /// (iiii): extents komponen.
    IntQuad(i32, i32, i32, i32),
    /// v: varian berisi satu nilai subset ini.
    Variant(Box<DbusValue>),
}

impl DbusValue {
    pub fn signature(&self) -> &'static str {
        match self {
            DbusValue::String(_) => "s",
            DbusValue::ObjectPath(_) => "o",
            DbusValue::Uint32(_) => "u",
            DbusValue::Int32(_) => "i",
            DbusValue::Bool(_) => "b",
            DbusValue::Uint32Array(_) => "au",
            DbusValue::ObjectRefs(_) => "a(so)",
            DbusValue::StringTriples(_) => "a(sss)",
            DbusValue::IntQuad(..) => "(iiii)",
            DbusValue::Variant(_) => "v",
        }
    }

    /// String polos persis: object path bukan string dan
    /// tidak diterima sebagai nama/properti string.
    pub fn as_string(&self) -> Option<&str> {
        match self {
            DbusValue::String(value) => Some(value),
            DbusValue::Variant(inner) => inner.as_string(),
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match self {
            DbusValue::Uint32(value) => Some(*value),
            DbusValue::Variant(inner) => inner.as_u32(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            DbusValue::Bool(value) => Some(*value),
            DbusValue::Variant(inner) => inner.as_bool(),
            _ => None,
        }
    }
}

fn align(buffer: &mut Vec<u8>, boundary: usize) {
    while buffer.len() % boundary != 0 {
        buffer.push(0);
    }
}

fn write_u32(buffer: &mut Vec<u8>, value: u32) {
    align(buffer, 4);
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn write_i32(buffer: &mut Vec<u8>, value: i32) {
    write_u32(buffer, value as u32);
}

fn write_string(buffer: &mut Vec<u8>, value: &str) {
    write_u32(buffer, value.len() as u32);
    buffer.extend_from_slice(value.as_bytes());
    buffer.push(0);
}

fn write_value(buffer: &mut Vec<u8>, value: &DbusValue) {
    match value {
        DbusValue::String(text) | DbusValue::ObjectPath(text) => write_string(buffer, text),
        DbusValue::Uint32(number) => write_u32(buffer, *number),
        DbusValue::Int32(number) => write_i32(buffer, *number),
        DbusValue::Bool(flag) => write_u32(buffer, u32::from(*flag)),
        DbusValue::Uint32Array(items) => {
            // Panjang array dalam byte, lalu perataan elemen.
            align(buffer, 4);
            let length_pos = buffer.len();
            buffer.extend_from_slice(&0u32.to_le_bytes());
            align(buffer, 4);
            let start = buffer.len();
            for item in items {
                buffer.extend_from_slice(&item.to_le_bytes());
            }
            let byte_len = (buffer.len() - start) as u32;
            buffer[length_pos..length_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
        }
        DbusValue::ObjectRefs(items) => {
            align(buffer, 4);
            let length_pos = buffer.len();
            buffer.extend_from_slice(&0u32.to_le_bytes());
            align(buffer, 8);
            let start = buffer.len();
            for (name, path) in items {
                align(buffer, 8);
                write_string(buffer, name);
                write_string(buffer, path);
            }
            let byte_len = (buffer.len() - start) as u32;
            buffer[length_pos..length_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
        }
        DbusValue::StringTriples(items) => {
            align(buffer, 4);
            let length_pos = buffer.len();
            buffer.extend_from_slice(&0u32.to_le_bytes());
            align(buffer, 8);
            let start = buffer.len();
            for (a, b, c) in items {
                align(buffer, 8);
                write_string(buffer, a);
                write_string(buffer, b);
                write_string(buffer, c);
            }
            let byte_len = (buffer.len() - start) as u32;
            buffer[length_pos..length_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
        }
        DbusValue::IntQuad(a, b, c, d) => {
            align(buffer, 8);
            for value in [a, b, c, d] {
                buffer.extend_from_slice(&value.to_le_bytes());
            }
        }
        DbusValue::Variant(inner) => {
            // Tanda tangan varian: byte panjang + tanda tangan + NUL,
            // lalu nilai dengan perataannya sendiri.
            let signature = inner.signature();
            buffer.push(signature.len() as u8);
            buffer.extend_from_slice(signature.as_bytes());
            buffer.push(0);
            write_value(buffer, inner);
        }
    }
}

/// Satu pesan D-Bus terurai (header + nilai badan subset).
#[derive(Debug, Clone, PartialEq)]
pub struct DbusMessage {
    pub message_type: u8,
    pub serial: u32,
    pub reply_serial: Option<u32>,
    pub error_name: Option<String>,
    pub destination: Option<String>,
    pub sender: Option<String>,
    pub signature: String,
    pub body: Vec<DbusValue>,
}

const MSG_METHOD_CALL: u8 = 1;
const MSG_METHOD_RETURN: u8 = 2;
const MSG_ERROR: u8 = 3;

/// Bangun pesan panggilan metode D-Bus little-endian.
/// Header field: path(1,o), interface(2,s), member(3,s),
/// destination(6,s), signature(8,g) bila ada badan.
pub fn encode_method_call(
    serial: u32,
    destination: &str,
    path: &str,
    interface: &str,
    member: &str,
    args: &[DbusValue],
) -> Vec<u8> {
    let mut body = Vec::new();
    for arg in args {
        write_value(&mut body, arg);
    }
    let signature: String = args.iter().map(|arg| arg.signature()).collect();

    let mut fields = Vec::new();
    let write_field = |code: u8, value: &DbusValue, fields: &mut Vec<u8>| {
        align(fields, 8);
        fields.push(code);
        write_value(fields, &DbusValue::Variant(Box::new(value.clone())));
    };
    write_field(1, &DbusValue::ObjectPath(path.to_string()), &mut fields);
    write_field(2, &DbusValue::String(interface.to_string()), &mut fields);
    write_field(3, &DbusValue::String(member.to_string()), &mut fields);
    if !destination.is_empty() {
        write_field(6, &DbusValue::String(destination.to_string()), &mut fields);
    }
    if !args.is_empty() {
        // Field signature bertipe varian berisi 'g'; codec
        // subset memperlakukannya sebagai string bertanda
        // tangan satu huruf yang ditulis khusus di sini.
        align(&mut fields, 8);
        fields.push(8);
        fields.push(1);
        fields.push(b'g');
        fields.push(0);
        fields.push(signature.len() as u8);
        fields.extend_from_slice(signature.as_bytes());
        fields.push(0);
    }

    let mut message = vec![b'l', MSG_METHOD_CALL, 0, 1];
    message.extend_from_slice(&(body.len() as u32).to_le_bytes());
    message.extend_from_slice(&serial.to_le_bytes());
    // Array field header: panjang byte + perataan 8.
    align(&mut message, 4);
    message.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    align(&mut message, 8);
    message.extend_from_slice(&fields);
    align(&mut message, 8);
    message.extend_from_slice(&body);
    message
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn align(&mut self, boundary: usize) -> Result<(), ElementBackendError> {
        let padding = (boundary - (self.pos % boundary)) % boundary;
        // Byte perataan wajib nol menurut spesifikasi; yang
        // bukan nol adalah pesan rusak/musuh.
        for offset in 0..padding {
            if self.bytes.get(self.pos + offset) != Some(&0) {
                return Err(parse_error("byte perataan D-Bus bukan nol"));
            }
        }
        self.pos += padding;
        if self.pos > self.bytes.len() {
            return Err(parse_error("pesan D-Bus terpotong di perataan"));
        }
        Ok(())
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], ElementBackendError> {
        let end = self
            .pos
            .checked_add(count)
            .ok_or_else(|| parse_error("panjang D-Bus meluap"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| parse_error("pesan D-Bus terpotong"))?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, ElementBackendError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, ElementBackendError> {
        self.align(4)?;
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32, ElementBackendError> {
        Ok(self.u32()? as i32)
    }

    fn string(&mut self) -> Result<String, ElementBackendError> {
        let len = self.u32()? as usize;
        if len > MAX_DBUS_STRING_BYTES {
            return Err(parse_error("string D-Bus melewati batas"));
        }
        let bytes = self.take(len)?;
        if self.u8()? != 0 {
            return Err(parse_error("string D-Bus tanpa NUL penutup"));
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| parse_error("string D-Bus bukan UTF-8 sah"))
    }

    fn signature(&mut self) -> Result<String, ElementBackendError> {
        let len = self.u8()? as usize;
        if len > 255 {
            return Err(parse_error("tanda tangan D-Bus terlalu panjang"));
        }
        let bytes = self.take(len)?;
        if self.u8()? != 0 {
            return Err(parse_error("tanda tangan D-Bus tanpa NUL penutup"));
        }
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| parse_error("tanda tangan D-Bus bukan UTF-8 sah"))?;
        if !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'(' | b')' | b'{' | b'}'))
        {
            return Err(parse_error("tanda tangan D-Bus mengandung karakter asing"));
        }
        Ok(text)
    }

    fn value(&mut self, signature: &str) -> Result<DbusValue, ElementBackendError> {
        match signature {
            "s" => Ok(DbusValue::String(self.string()?)),
            "o" => {
                let path = self.string()?;
                if !is_valid_object_path(&path) {
                    return Err(parse_error("object path D-Bus tidak sah"));
                }
                Ok(DbusValue::ObjectPath(path))
            }
            "u" => Ok(DbusValue::Uint32(self.u32()?)),
            "i" => Ok(DbusValue::Int32(self.i32()?)),
            "b" => match self.u32()? {
                0 => Ok(DbusValue::Bool(false)),
                1 => Ok(DbusValue::Bool(true)),
                _ => Err(parse_error("boolean D-Bus bukan 0/1")),
            },
            "au" => {
                let byte_len = self.u32()? as usize;
                if byte_len % 4 != 0 || byte_len / 4 > MAX_DBUS_ARRAY_ITEMS {
                    return Err(parse_error("array au D-Bus melewati batas"));
                }
                self.align(4)?;
                let mut items = Vec::with_capacity(byte_len / 4);
                for _ in 0..byte_len / 4 {
                    let bytes = self.take(4)?;
                    items.push(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
                }
                Ok(DbusValue::Uint32Array(items))
            }
            "a(so)" | "a(sss)" => {
                let byte_len = self.u32()? as usize;
                if byte_len > MAX_DBUS_MESSAGE_BYTES {
                    return Err(parse_error("array D-Bus melewati batas"));
                }
                self.align(8)?;
                let end = self
                    .pos
                    .checked_add(byte_len)
                    .ok_or_else(|| parse_error("panjang array D-Bus meluap"))?;
                if end > self.bytes.len() {
                    return Err(parse_error("array D-Bus terpotong"));
                }
                let mut refs = Vec::new();
                let mut triples = Vec::new();
                while self.pos < end {
                    if refs.len() + triples.len() >= MAX_DBUS_ARRAY_ITEMS {
                        return Err(parse_error("array D-Bus terlalu banyak elemen"));
                    }
                    self.align(8)?;
                    if signature == "a(so)" {
                        let name = self.string()?;
                        let path = self.string()?;
                        if !is_valid_object_path(&path) {
                            return Err(parse_error("object path AT-SPI tidak sah"));
                        }
                        refs.push((name, path));
                    } else {
                        triples.push((self.string()?, self.string()?, self.string()?));
                    }
                }
                if self.pos != end {
                    return Err(parse_error("array D-Bus tidak berakhir di batasnya"));
                }
                if signature == "a(so)" {
                    Ok(DbusValue::ObjectRefs(refs))
                } else {
                    Ok(DbusValue::StringTriples(triples))
                }
            }
            "(so)" => {
                self.align(8)?;
                let name = self.string()?;
                let path = self.string()?;
                if !is_valid_object_path(&path) {
                    return Err(parse_error("object path AT-SPI tidak sah"));
                }
                Ok(DbusValue::ObjectRefs(vec![(name, path)]))
            }
            "(iiii)" => {
                self.align(8)?;
                let a = self.i32_raw()?;
                let b = self.i32_raw()?;
                let c = self.i32_raw()?;
                let d = self.i32_raw()?;
                Ok(DbusValue::IntQuad(a, b, c, d))
            }
            "v" => {
                let inner_signature = self.signature()?;
                // Varian hanya diterima untuk tipe subset;
                // varian bersarang/asing ditolak, bukan
                // ditebak isinya.
                if inner_signature == "v" {
                    return Err(parse_error("varian D-Bus bersarang tidak diterima"));
                }
                Ok(DbusValue::Variant(Box::new(self.value(&inner_signature)?)))
            }
            _ => Err(parse_error(&format!(
                "tanda tangan D-Bus di luar subset AT-SPI: {signature}"
            ))),
        }
    }

    fn i32_raw(&mut self) -> Result<i32, ElementBackendError> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

fn parse_error(reason: &str) -> ElementBackendError {
    ElementBackendError::new("dbus_parse", reason.to_string())
}

pub fn is_valid_object_path(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    path.len() <= 1024
        && path.starts_with('/')
        && !path.ends_with('/')
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_'))
        && !path.contains("//")
}

/// Pecah tanda tangan badan menjadi tanda tangan per nilai
/// tingkat atas untuk subset yang dikenal.
pub fn split_signature(signature: &str) -> Result<Vec<String>, ElementBackendError> {
    let bytes = signature.as_bytes();
    let mut parts = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        match bytes[index] {
            b's' | b'o' | b'u' | b'i' | b'b' | b'v' | b'g' => index += 1,
            b'a' => {
                // a(so) / a(sss) / au saja di subset ini.
                if signature[index..].starts_with("a(so)") {
                    index += 5;
                } else if signature[index..].starts_with("a(sss)") {
                    index += 6;
                } else if signature[index..].starts_with("au") {
                    index += 2;
                } else {
                    return Err(parse_error("tanda tangan array di luar subset"));
                }
            }
            b'(' => {
                if signature[index..].starts_with("(iiii)") {
                    index += 6;
                } else if signature[index..].starts_with("(so)") {
                    index += 4;
                } else {
                    return Err(parse_error("tanda tangan struct di luar subset"));
                }
            }
            _ => return Err(parse_error("tanda tangan D-Bus di luar subset")),
        }
        parts.push(signature[start..index].to_string());
        if parts.len() > 16 {
            return Err(parse_error("terlalu banyak nilai D-Bus"));
        }
    }
    Ok(parts)
}

/// Urai satu pesan D-Bus utuh dari byte. Hanya
/// little-endian (bus lokal Linux), versi 1, ukuran
/// berbatas. Nilai badan diurai hanya untuk tanda tangan
/// subset; tanda tangan lain adalah galat, dan pemanggil
/// wajib mencocokkan tanda tangan dengan yang diharapkan.
pub fn decode_message(bytes: &[u8]) -> Result<DbusMessage, ElementBackendError> {
    if bytes.len() > MAX_DBUS_MESSAGE_BYTES || bytes.len() < 16 {
        return Err(parse_error("ukuran pesan D-Bus di luar batas"));
    }
    if bytes[0] != b'l' {
        return Err(parse_error("pesan D-Bus bukan little-endian"));
    }
    let message_type = bytes[1];
    if !matches!(
        message_type,
        MSG_METHOD_CALL | MSG_METHOD_RETURN | MSG_ERROR | 4
    ) {
        return Err(parse_error("jenis pesan D-Bus tidak dikenal"));
    }
    if bytes[3] != 1 {
        return Err(parse_error("versi protokol D-Bus bukan 1"));
    }
    let body_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let serial = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if serial == 0 {
        return Err(parse_error("serial D-Bus nol tidak sah"));
    }
    let mut reader = Reader::new(bytes);
    reader.pos = 12;
    let fields_len = reader.u32()? as usize;
    if fields_len > MAX_DBUS_MESSAGE_BYTES {
        return Err(parse_error("header D-Bus melewati batas"));
    }
    reader.align(8)?;
    let fields_end = reader
        .pos
        .checked_add(fields_len)
        .ok_or_else(|| parse_error("panjang header D-Bus meluap"))?;
    if fields_end > bytes.len() {
        return Err(parse_error("header D-Bus terpotong"));
    }
    let mut reply_serial = None;
    let mut error_name = None;
    let mut destination = None;
    let mut sender = None;
    let mut signature = String::new();
    let mut seen_codes: Vec<u8> = Vec::new();
    while reader.pos < fields_end {
        reader.align(8)?;
        if reader.pos >= fields_end {
            break;
        }
        let code = reader.u8()?;
        // Field header yang sama dua kali adalah pesan rusak/
        // musuh: nilai terakhir tidak boleh menimpa diam-diam
        // serial balasan/pengirim yang sudah dibaca.
        if seen_codes.contains(&code) {
            return Err(parse_error("field header D-Bus ganda"));
        }
        seen_codes.push(code);
        // Nilai field adalah varian; tanda tangan 'g'
        // (field signature) dibaca sebagai signature.
        let variant_signature = reader.signature()?;
        match (code, variant_signature.as_str()) {
            (5, "u") => reply_serial = Some(reader.u32()?),
            (4, "s") => error_name = Some(reader.string()?),
            (6, "s") => destination = Some(reader.string()?),
            (7, "s") => sender = Some(reader.string()?),
            (8, "g") => signature = reader.signature()?,
            (_, "s") => {
                let _ = reader.string()?;
            }
            (_, "o") => {
                // Path header divalidasi formatnya, tidak
                // dibuang tanpa pemeriksaan.
                let path = reader.string()?;
                if !is_valid_object_path(&path) {
                    return Err(parse_error("object path header D-Bus tidak sah"));
                }
            }
            (_, "u") => {
                let _ = reader.u32()?;
            }
            (_, "b") => {
                // Boolean header wajib 0/1 persis seperti
                // boolean badan pesan.
                match reader.u32()? {
                    0 | 1 => {}
                    _ => return Err(parse_error("boolean header D-Bus bukan 0/1")),
                }
            }
            (_, "g") => {
                let _ = reader.signature()?;
            }
            _ => {
                return Err(parse_error(
                    "field header D-Bus di luar subset yang dikenal",
                ))
            }
        }
    }
    if reader.pos != fields_end {
        return Err(parse_error("header D-Bus tidak berakhir di batasnya"));
    }
    reader.align(8)?;
    let body_start = reader.pos;
    let body_end = body_start
        .checked_add(body_len)
        .ok_or_else(|| parse_error("panjang badan D-Bus meluap"))?;
    if body_end != bytes.len() {
        return Err(parse_error(
            "panjang badan D-Bus tidak cocok dengan ukuran pesan",
        ));
    }
    let mut body = Vec::new();
    if body_len > 0 {
        if signature.is_empty() {
            return Err(parse_error("badan D-Bus tanpa tanda tangan"));
        }
        for part in split_signature(&signature)? {
            if part == "(so)" {
                reader.align(8)?;
                let name = reader.string()?;
                let path = reader.string()?;
                if !is_valid_object_path(&path) {
                    return Err(parse_error("object path AT-SPI tidak sah"));
                }
                body.push(DbusValue::ObjectRefs(vec![(name, path)]));
            } else if part == "g" {
                body.push(DbusValue::String(reader.signature()?));
            } else {
                body.push(reader.value(&part)?);
            }
        }
        if reader.pos != body_end {
            return Err(parse_error("badan D-Bus menyisakan byte tak terurai"));
        }
    } else if !signature.is_empty() {
        return Err(parse_error("tanda tangan D-Bus tanpa badan"));
    }
    Ok(DbusMessage {
        message_type,
        serial,
        reply_serial,
        error_name,
        destination,
        sender,
        signature,
        body,
    })
}

/// Panjang total pesan dari 16 byte pertama header, untuk
/// membaca tepat satu pesan dari soket. `None` bila header
/// belum cukup/rusak; pemanggil membatasi ukurannya.
pub fn message_total_len(header: &[u8]) -> Option<usize> {
    if header.len() < 16 || header[0] != b'l' || header[3] != 1 {
        return None;
    }
    let body_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let fields_len = u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
    if body_len > MAX_DBUS_MESSAGE_BYTES || fields_len > MAX_DBUS_MESSAGE_BYTES {
        return None;
    }
    // Header tetap 12 + panjang field(4) terperata ke 8,
    // lalu field, lalu perataan badan ke 8.
    let fields_start = 16usize.div_ceil(8) * 8;
    let fields_end = fields_start.checked_add(fields_len)?;
    let body_start = fields_end.div_ceil(8) * 8;
    body_start.checked_add(body_len)
}

/// Urai alamat bus D-Bus bentuk `unix:path=/run/...` atau
/// `unix:abstract=...` (dengan parameter tambahan yang
/// diabaikan sesudah validasi). Transport lain ditolak
/// jujur: AT-SPI lokal selalu unix.
pub fn parse_unix_bus_address(address: &str) -> Result<UnixBusAddress, ElementBackendError> {
    // Alamat D-Bus bisa memuat beberapa entri dipisah ';':
    // entri unix pertama yang sah yang dipakai, transport
    // lain dilewati, bukan menggagalkan entri unix sesudahnya.
    let mut last_error = None;
    for entry in address.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        match parse_one_unix_bus_address(entry) {
            Ok(parsed) => return Ok(parsed),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error
        .unwrap_or_else(|| ElementBackendError::unavailable("AT-SPI Linux", "alamat bus kosong")))
}

fn parse_one_unix_bus_address(first: &str) -> Result<UnixBusAddress, ElementBackendError> {
    let Some(rest) = first.strip_prefix("unix:") else {
        return Err(ElementBackendError::unavailable(
            "AT-SPI Linux",
            format!("alamat bus bukan unix: {}", truncate_for_error(first)),
        ));
    };
    let mut path = None;
    let mut abstract_name = None;
    for pair in rest.split(',') {
        if let Some((key, value)) = pair.split_once('=') {
            let value = percent_decode(value)?;
            match key {
                "path" => path = Some(value),
                "abstract" => abstract_name = Some(value),
                _ => {}
            }
        }
    }
    match (path, abstract_name) {
        (Some(path), _) if path.starts_with('/') && path.len() <= 512 => {
            Ok(UnixBusAddress::Path(path))
        }
        (_, Some(name)) if !name.is_empty() && name.len() <= 512 => {
            Ok(UnixBusAddress::Abstract(name))
        }
        _ => Err(ElementBackendError::unavailable(
            "AT-SPI Linux",
            "alamat bus unix tanpa path/abstract yang sah",
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnixBusAddress {
    Path(String),
    Abstract(String),
}

fn percent_decode(value: &str) -> Result<String, ElementBackendError> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value
                .get(index + 1..index + 3)
                .ok_or_else(|| parse_error("escape persen alamat bus terpotong"))?;
            let byte = u8::from_str_radix(hex, 16)
                .map_err(|_| parse_error("escape persen alamat bus tidak sah"))?;
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| parse_error("alamat bus bukan UTF-8 sah"))
}

fn truncate_for_error(text: &str) -> String {
    text.chars().take(80).collect()
}

/// Apakah balasan D-Bus boleh diterima untuk panggilan ke
/// `destination`. Ketat dan gagal-tertutup: pengirim dan
/// tujuan balasan wajib ada; tujuan balasan wajib nama unik
/// kita (sebelum Hello selesai, wajib nama unik apa pun
/// yang ditetapkan daemon); pengirim wajib persis pemilik
/// tujuan — daemon bus hanya untuk tujuan daemon itu
/// sendiri, nama unik persis untuk tujuan unik, dan pemilik
/// teresolusi (GetNameOwner) untuk tujuan well-known. Nama
/// unik sembarang tidak pernah cukup, dan serial cocok saja
/// tidak cukup.
pub fn dbus_reply_sender_ok(
    destination: &str,
    sender: Option<&str>,
    own_unique_name: Option<&str>,
    reply_destination: Option<&str>,
    resolved_owner: Option<&str>,
) -> bool {
    let (Some(sender), Some(reply_destination)) = (sender, reply_destination) else {
        return false;
    };
    match own_unique_name {
        Some(own) => {
            if reply_destination != own {
                return false;
            }
        }
        None => {
            if !reply_destination.starts_with(':') {
                return false;
            }
        }
    }
    if destination == "org.freedesktop.DBus" {
        sender == "org.freedesktop.DBus"
    } else if destination.starts_with(':') {
        sender == destination
    } else {
        resolved_owner.is_some_and(|owner| owner.starts_with(':') && sender == owner)
    }
}

#[cfg(unix)]
pub use unix_client::{activate, elements, elements_with_truncation, type_in};

#[cfg(not(unix))]
pub fn elements() -> Result<Vec<crate::desktop_state::ElementSnapshot>, ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "AT-SPI",
        "AT-SPI hanya ada di Linux/Unix",
    ))
}

#[cfg(not(unix))]
pub fn elements_with_truncation(
) -> Result<(Vec<crate::desktop_state::ElementSnapshot>, bool), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "AT-SPI",
        "AT-SPI hanya ada di Linux/Unix",
    ))
}

#[cfg(not(unix))]
pub fn activate(
    _identity: &crate::desktop_state::ElementIdentity,
) -> Result<(), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "AT-SPI",
        "AT-SPI hanya ada di Linux/Unix",
    ))
}

#[cfg(not(unix))]
pub fn type_in(
    _identity: &crate::desktop_state::ElementIdentity,
    _text: &str,
) -> Result<(), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "AT-SPI",
        "AT-SPI hanya ada di Linux/Unix",
    ))
}

#[cfg(unix)]
mod unix_client {
    use super::*;
    use crate::desktop_state::{Bounds, ElementIdentity, ElementRole, ElementSnapshot};
    use crate::elements::{
        adaptive_budget, atspi_states, bounds_from_xywh, choose_atspi_action, role_from_atspi_role,
        truncate_element_name, MAX_ELEMENTS_RETURNED, MAX_ELEMENT_CHILDREN,
        MAX_ELEMENT_NODES_VISITED,
    };
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    const CALL_TIMEOUT: Duration = Duration::from_millis(2_000);
    const TOTAL_TIMEOUT: Duration = Duration::from_millis(5_000);

    struct Connection {
        stream: UnixStream,
        next_serial: u32,
        deadline: Instant,
        unique_name: Option<String>,
        /// Pemilik teresolusi nama well-known (GetNameOwner),
        /// di-cache per koneksi: balasan hanya diterima dari
        /// pemilik persis itu.
        owners: std::collections::HashMap<String, String>,
    }

    /// Satu panggilan D-Bus beserta pemilik teresolusi
    /// tujuannya, untuk pemeriksaan pengirim balasan.
    struct DbusCall<'a> {
        destination: &'a str,
        path: &'a str,
        interface: &'a str,
        member: &'a str,
        args: &'a [DbusValue],
        expected_signature: &'a str,
        resolved_owner: Option<&'a str>,
    }

    impl Connection {
        fn connect(
            address: &UnixBusAddress,
            deadline: Instant,
        ) -> Result<Self, ElementBackendError> {
            let mut stream = match address {
                UnixBusAddress::Path(path) => UnixStream::connect(path),
                UnixBusAddress::Abstract(name) => {
                    // Soket abstrak Linux lewat std: alamat
                    // dengan NUL di depan tidak bisa dinyatakan
                    // UnixStream::connect path biasa di semua
                    // versi std; gagal jujur terstruktur.
                    return Err(ElementBackendError::unavailable(
                        "AT-SPI Linux",
                        format!(
                            "bus aksesibilitas di soket abstrak '{name}' belum didukung klien manual ini; \
                             atur AT_SPI_BUS_ADDRESS ke alamat unix:path= bila tersedia"
                        ),
                    ));
                }
            }
            .map_err(|error| {
                ElementBackendError::unavailable(
                    "AT-SPI Linux",
                    format!("tidak bisa menyambung ke bus aksesibilitas: {error}"),
                )
            })?;
            stream
                .set_read_timeout(Some(CALL_TIMEOUT))
                .map_err(io_error)?;
            stream
                .set_write_timeout(Some(CALL_TIMEOUT))
                .map_err(io_error)?;
            // Autentikasi EXTERNAL: uid proses ini sebagai
            // hex ASCII. Tanpa kredensial lain; bus lokal
            // memverifikasi uid dari soketnya sendiri.
            let uid = current_uid().ok_or_else(|| {
                ElementBackendError::unavailable(
                    "AT-SPI Linux",
                    "uid proses tidak terbaca untuk autentikasi bus; batal, tidak mengarang uid 0",
                )
            })?;
            let mut auth = vec![0u8];
            auth.extend_from_slice(
                format!("AUTH EXTERNAL {}\r\n", hex_ascii(&uid.to_string())).as_bytes(),
            );
            write_all_deadline(&mut stream, &auth, deadline)?;
            let reply = read_line(&mut stream, deadline)?;
            if !reply.starts_with("OK ") {
                return Err(ElementBackendError::unavailable(
                    "AT-SPI Linux",
                    format!(
                        "autentikasi bus aksesibilitas ditolak: {}",
                        truncate_for_error(reply.trim())
                    ),
                ));
            }
            write_all_deadline(&mut stream, b"BEGIN\r\n", deadline)?;
            let mut connection = Self {
                stream,
                next_serial: 1,
                deadline,
                unique_name: None,
                owners: std::collections::HashMap::new(),
            };
            // Hello wajib sebelum panggilan lain di bus pesan.
            let hello = connection.call(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "Hello",
                &[],
                "s",
            )?;
            let unique_name = hello
                .first()
                .and_then(DbusValue::as_string)
                .filter(|name| name.starts_with(':'))
                .ok_or_else(|| parse_error("balasan Hello D-Bus tanpa nama unik"))?;
            connection.unique_name = Some(unique_name.to_string());
            Ok(connection)
        }

        fn call(
            &mut self,
            destination: &str,
            path: &str,
            interface: &str,
            member: &str,
            args: &[DbusValue],
            expected_signature: &str,
        ) -> Result<Vec<DbusValue>, ElementBackendError> {
            // Tujuan well-known (selain daemon bus) wajib
            // teresolusi pemiliknya dulu lewat GetNameOwner;
            // balasan dari nama unik lain ditolak. Pemilik
            // yang berganti di tengah panggilan membuat
            // balasan tidak cocok dan panggilan gagal jujur
            // sebagai timeout, bukan diterima dari pemilik baru
            // yang tidak terverifikasi.
            let resolved_owner =
                if destination.starts_with(':') || destination == "org.freedesktop.DBus" {
                    None
                } else if let Some(owner) = self.owners.get(destination) {
                    Some(owner.clone())
                } else {
                    let owner_args = [DbusValue::String(destination.to_string())];
                    let reply = self.call_inner(&DbusCall {
                        destination: "org.freedesktop.DBus",
                        path: "/org/freedesktop/DBus",
                        interface: "org.freedesktop.DBus",
                        member: "GetNameOwner",
                        args: &owner_args,
                        expected_signature: "s",
                        resolved_owner: None,
                    })?;
                    let owner = reply
                        .first()
                        .and_then(DbusValue::as_string)
                        .filter(|name| name.starts_with(':'))
                        .ok_or_else(|| parse_error("GetNameOwner tanpa nama unik pemilik tujuan"))?
                        .to_string();
                    self.owners.insert(destination.to_string(), owner.clone());
                    Some(owner)
                };
            self.call_inner(&DbusCall {
                destination,
                path,
                interface,
                member,
                args,
                expected_signature,
                resolved_owner: resolved_owner.as_deref(),
            })
        }

        fn call_inner(
            &mut self,
            call: &DbusCall<'_>,
        ) -> Result<Vec<DbusValue>, ElementBackendError> {
            let DbusCall {
                destination,
                path,
                interface,
                member,
                args,
                expected_signature,
                resolved_owner,
            } = *call;
            if Instant::now() >= self.deadline {
                return Err(ElementBackendError::timeout("panggilan AT-SPI"));
            }
            let serial = self.next_serial;
            self.next_serial = self.next_serial.wrapping_add(1).max(1);
            let message = encode_method_call(serial, destination, path, interface, member, args);
            write_all_deadline(&mut self.stream, &message, self.deadline)?;
            // Baca pesan sampai balasan serial ini; sinyal
            // dan pesan lain dibuang berbatas jumlah.
            for _ in 0..64 {
                if Instant::now() >= self.deadline {
                    return Err(ElementBackendError::timeout("panggilan AT-SPI"));
                }
                let reply = self.read_message()?;
                if reply.reply_serial != Some(serial) {
                    continue;
                }
                if !dbus_reply_sender_ok(
                    destination,
                    reply.sender.as_deref(),
                    self.unique_name.as_deref(),
                    reply.destination.as_deref(),
                    resolved_owner,
                ) {
                    continue;
                }
                if reply.message_type == MSG_ERROR {
                    return Err(ElementBackendError::new(
                        "atspi_galat",
                        format!(
                            "{interface}.{member} gagal di provider: {}",
                            reply.error_name.as_deref().unwrap_or("galat tanpa nama")
                        ),
                    ));
                }
                if reply.message_type != MSG_METHOD_RETURN {
                    continue;
                }
                if reply.signature != expected_signature {
                    return Err(parse_error(&format!(
                        "tanda tangan balasan {interface}.{member} '{}' tidak cocok dengan yang diharapkan '{expected_signature}'",
                        reply.signature
                    )));
                }
                return Ok(reply.body);
            }
            Err(ElementBackendError::timeout("balasan AT-SPI"))
        }

        fn read_message(&mut self) -> Result<DbusMessage, ElementBackendError> {
            let mut header = [0u8; 16];
            read_exact_deadline(&mut self.stream, &mut header, self.deadline)?;
            let total = message_total_len(&header)
                .ok_or_else(|| parse_error("header pesan D-Bus tidak sah/terlalu besar"))?;
            if total > MAX_DBUS_MESSAGE_BYTES {
                return Err(parse_error("pesan D-Bus melewati batas ukuran"));
            }
            let mut bytes = header.to_vec();
            bytes.resize(total, 0);
            read_exact_deadline(&mut self.stream, &mut bytes[16..], self.deadline)?;
            decode_message(&bytes)
        }
    }

    fn io_error(error: std::io::Error) -> ElementBackendError {
        if matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ) {
            ElementBackendError::timeout("soket bus aksesibilitas")
        } else {
            ElementBackendError::unavailable(
                "AT-SPI Linux",
                format!("soket bus aksesibilitas gagal: {error}"),
            )
        }
    }

    /// Sisa waktu sampai deadline total, dibatasi timeout
    /// per panggilan. Timeout soket diatur ulang ke sisa ini
    /// sebelum tiap baca/tulis: pengirim yang meneteskan byte
    /// perlahan tidak bisa memperpanjang operasi melewati
    /// deadline total (timeout per-recv saja tidak cukup).
    fn remaining(deadline: Instant) -> Result<Duration, ElementBackendError> {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .map(|left| left.min(CALL_TIMEOUT))
            .ok_or_else(|| ElementBackendError::timeout("soket bus aksesibilitas"))
    }

    fn read_exact_deadline(
        stream: &mut UnixStream,
        buffer: &mut [u8],
        deadline: Instant,
    ) -> Result<(), ElementBackendError> {
        let mut filled = 0;
        while filled < buffer.len() {
            stream
                .set_read_timeout(Some(remaining(deadline)?))
                .map_err(io_error)?;
            match stream.read(&mut buffer[filled..]) {
                Ok(0) => {
                    return Err(ElementBackendError::unavailable(
                        "AT-SPI Linux",
                        "soket bus aksesibilitas tertutup di tengah pesan",
                    ))
                }
                Ok(count) => filled += count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(io_error(error)),
            }
        }
        Ok(())
    }

    fn write_all_deadline(
        stream: &mut UnixStream,
        bytes: &[u8],
        deadline: Instant,
    ) -> Result<(), ElementBackendError> {
        let mut written = 0;
        while written < bytes.len() {
            stream
                .set_write_timeout(Some(remaining(deadline)?))
                .map_err(io_error)?;
            match stream.write(&bytes[written..]) {
                Ok(0) => {
                    return Err(ElementBackendError::unavailable(
                        "AT-SPI Linux",
                        "soket bus aksesibilitas tertutup saat menulis",
                    ))
                }
                Ok(count) => written += count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(io_error(error)),
            }
        }
        Ok(())
    }

    fn read_line(
        stream: &mut UnixStream,
        deadline: Instant,
    ) -> Result<String, ElementBackendError> {
        let mut bytes = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            read_exact_deadline(stream, &mut byte, deadline)?;
            bytes.push(byte[0]);
            if bytes.len() > 4096 {
                return Err(parse_error("baris autentikasi D-Bus terlalu panjang"));
            }
            if bytes.ends_with(b"\r\n") {
                break;
            }
        }
        String::from_utf8(bytes).map_err(|_| parse_error("autentikasi D-Bus bukan UTF-8"))
    }

    fn hex_ascii(text: &str) -> String {
        text.bytes().map(|byte| format!("{byte:02x}")).collect()
    }

    fn current_uid() -> Option<u32> {
        // /proc/self/status baris Uid: tanpa FFI getuid.
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(first) = rest.split_whitespace().next() {
                    return first.parse().ok();
                }
            }
        }
        None
    }

    fn session_bus_address() -> Result<UnixBusAddress, ElementBackendError> {
        if let Ok(address) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
            if !address.trim().is_empty() {
                return parse_unix_bus_address(&address);
            }
        }
        // Konvensi systemd: $XDG_RUNTIME_DIR/bus.
        if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
            if runtime.starts_with('/') {
                let path = format!("{runtime}/bus");
                if std::path::Path::new(&path).exists() {
                    return Ok(UnixBusAddress::Path(path));
                }
            }
        }
        Err(ElementBackendError::unavailable(
            "AT-SPI Linux",
            "bus sesi D-Bus tidak ditemukan (DBUS_SESSION_BUS_ADDRESS kosong dan $XDG_RUNTIME_DIR/bus tidak ada); \
             sesi grafis dengan aksesibilitas mungkin tidak berjalan",
        ))
    }

    fn a11y_connection(deadline: Instant) -> Result<Connection, ElementBackendError> {
        if let Ok(address) = std::env::var("AT_SPI_BUS_ADDRESS") {
            if !address.trim().is_empty() {
                return Connection::connect(&parse_unix_bus_address(&address)?, deadline);
            }
        }
        let mut session = Connection::connect(&session_bus_address()?, deadline)?;
        let reply = session.call(
            "org.a11y.Bus",
            "/org/a11y/bus",
            "org.a11y.Bus",
            "GetAddress",
            &[],
            "s",
        )
        .map_err(|error| {
            ElementBackendError::unavailable(
                "AT-SPI Linux",
                format!(
                    "org.a11y.Bus.GetAddress gagal ({}) — aksesibilitas AT-SPI mungkin mati di sesi ini",
                    error.reason
                ),
            )
        })?;
        let address = reply
            .first()
            .and_then(DbusValue::as_string)
            .ok_or_else(|| parse_error("alamat bus aksesibilitas kosong"))?;
        Connection::connect(&parse_unix_bus_address(address)?, deadline)
    }

    struct Walker {
        connection: Connection,
        snapshot_id: String,
        elements: Vec<ElementSnapshot>,
        visited: usize,
        truncated: bool,
        /// Node (bus, path) yang sudah ditelusuri: graf
        /// aksesibilitas yang bersiklus/berbagi node tidak
        /// ditelusuri berulang sampai anggaran habis dan
        /// menekan aplikasi lain.
        seen: std::collections::HashSet<(String, String)>,
    }

    impl Walker {
        fn property_string(
            &mut self,
            destination: &str,
            path: &str,
            interface: &str,
            property: &str,
        ) -> Option<String> {
            let reply = self
                .connection
                .call(
                    destination,
                    path,
                    "org.freedesktop.DBus.Properties",
                    "Get",
                    &[
                        DbusValue::String(interface.to_string()),
                        DbusValue::String(property.to_string()),
                    ],
                    "v",
                )
                .ok()?;
            reply
                .first()
                .and_then(DbusValue::as_string)
                .map(str::to_string)
        }

        /// Properti rujukan objek (so), mis. Parent.
        fn property_ref(
            &mut self,
            destination: &str,
            path: &str,
            interface: &str,
            property: &str,
        ) -> Option<(String, String)> {
            let reply = self
                .connection
                .call(
                    destination,
                    path,
                    "org.freedesktop.DBus.Properties",
                    "Get",
                    &[
                        DbusValue::String(interface.to_string()),
                        DbusValue::String(property.to_string()),
                    ],
                    "v",
                )
                .ok()?;
            match reply.into_iter().next() {
                Some(DbusValue::Variant(inner)) => match *inner {
                    DbusValue::ObjectRefs(refs) => refs.into_iter().next(),
                    _ => None,
                },
                _ => None,
            }
        }

        fn children(
            &mut self,
            destination: &str,
            path: &str,
        ) -> Result<Vec<(String, String)>, ElementBackendError> {
            let reply = self.connection.call(
                destination,
                path,
                "org.a11y.atspi.Accessible",
                "GetChildren",
                &[],
                "a(so)",
            )?;
            match reply.into_iter().next() {
                Some(DbusValue::ObjectRefs(refs)) => Ok(refs
                    .into_iter()
                    .filter(|(name, path)| !name.is_empty() && path != "/org/a11y/atspi/null")
                    .collect()),
                _ => Err(parse_error("GetChildren AT-SPI tanpa daftar anak")),
            }
        }

        fn walk_app(&mut self, app_bus: &str, app_path: &str) -> Result<(), ElementBackendError> {
            let app_name = self
                .property_string(app_bus, app_path, "org.a11y.atspi.Accessible", "Name")
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| app_bus.to_string());
            // Jendela = anak aplikasi (frame/dialog); elemen
            // di bawahnya mewarisi rujukan objek jendela itu
            // (nama bus + path) sebagai window_id. Nama
            // jendela tidak unik dan tidak stabil, jadi tidak
            // pernah menjadi identitas.
            let windows = self.children(app_bus, app_path).unwrap_or_default();
            if windows.len() > MAX_ELEMENT_CHILDREN {
                self.truncated = true;
            }
            if windows.is_empty() {
                let window_id = format!("{app_bus}\n{app_path}");
                self.walk(app_bus, app_path, &app_name, &window_id, 0)?;
                return Ok(());
            }
            for (bus, path) in windows.into_iter().take(MAX_ELEMENT_CHILDREN) {
                let window_id = format!("{bus}\n{path}");
                self.walk(&bus, &path, &app_name, &window_id, 0)?;
                if self.visited >= MAX_ELEMENT_NODES_VISITED
                    || self.elements.len() >= MAX_ELEMENTS_RETURNED
                {
                    self.truncated = true;
                    break;
                }
            }
            Ok(())
        }

        fn walk(
            &mut self,
            bus: &str,
            path: &str,
            app: &str,
            window_id: &str,
            depth: usize,
        ) -> Result<(), ElementBackendError> {
            if self.visited >= MAX_ELEMENT_NODES_VISITED
                || depth > adaptive_budget(self.visited).max_depth
            {
                self.truncated = true;
                return Ok(());
            }
            if !self.seen.insert((bus.to_string(), path.to_string())) {
                // Siklus/rujukan berbagi: node yang sama tidak
                // dibaca dua kali dan tidak menghabiskan
                // anggaran enumerasi.
                return Ok(());
            }
            self.visited += 1;
            if let Some(element) = self.read_element(bus, path, app, window_id)? {
                if self.elements.len() >= adaptive_budget(self.visited).max_results {
                    self.truncated = true;
                    return Ok(());
                }
                self.elements.push(element);
                if self.elements.len() >= MAX_ELEMENTS_RETURNED {
                    // Daftar penuh: berhenti membaca provider,
                    // status terpotong dinyatakan jujur.
                    self.truncated = true;
                    return Ok(());
                }
            }
            let children = match self.children(bus, path) {
                Ok(children) => children,
                // Node yang menolak GetChildren (provider
                // setengah jadi) tidak menggagalkan seluruh
                // enumerasi; ia daun untuk kita.
                Err(_) => return Ok(()),
            };
            if children.len() > MAX_ELEMENT_CHILDREN {
                self.truncated = true;
            }
            for (child_bus, child_path) in children.into_iter().take(MAX_ELEMENT_CHILDREN) {
                self.walk(&child_bus, &child_path, app, window_id, depth + 1)?;
                if self.visited >= MAX_ELEMENT_NODES_VISITED {
                    self.truncated = true;
                    return Ok(());
                }
            }
            Ok(())
        }

        fn read_element(
            &mut self,
            bus: &str,
            path: &str,
            app: &str,
            window_id: &str,
        ) -> Result<Option<ElementSnapshot>, ElementBackendError> {
            let role_reply =
                self.connection
                    .call(bus, path, "org.a11y.atspi.Accessible", "GetRole", &[], "u");
            let Ok(role_reply) = role_reply else {
                return Ok(None);
            };
            let Some(role_number) = role_reply.first().and_then(DbusValue::as_u32) else {
                return Ok(None);
            };
            let Some(role) = role_from_atspi_role(role_number) else {
                return Ok(None);
            };
            let name = self
                .property_string(bus, path, "org.a11y.atspi.Accessible", "Name")
                .unwrap_or_default();
            let states = self
                .connection
                .call(
                    bus,
                    path,
                    "org.a11y.atspi.Accessible",
                    "GetState",
                    &[],
                    "au",
                )
                .ok()
                .and_then(|reply| match reply.into_iter().next() {
                    Some(DbusValue::Uint32Array(values)) => Some(atspi_states(&values)),
                    _ => None,
                })
                .unwrap_or_default();
            // Kolom teks yang tidak editable bukan kolom
            // yang bisa diketik; tetap didaftar sebagai
            // kolom nonaktif-aksi supaya daftar jujur, dan
            // resolver menolak maksud ketik atasnya.
            let bounds: Option<Bounds> = self
                .connection
                .call(
                    bus,
                    path,
                    "org.a11y.atspi.Component",
                    "GetExtents",
                    &[DbusValue::Uint32(0)],
                    "(iiii)",
                )
                .ok()
                .and_then(|reply| match reply.into_iter().next() {
                    Some(DbusValue::IntQuad(x, y, w, h)) => bounds_from_xywh(x, y, w, h),
                    _ => None,
                });
            let mut actions = Vec::new();
            if role == ElementRole::TextField {
                if states.editable {
                    actions.push("set_text".to_string());
                }
            } else if self.has_action(bus, path) {
                actions.push("activate".to_string());
            }
            Ok(Some(ElementSnapshot {
                snapshot_id: self.snapshot_id.clone(),
                // Identitas platform: nama bus + path objek.
                // Keduanya hanya hidup lokal di identitas,
                // tidak dikirim ke bridge.
                element_id: format!("{bus}\n{path}"),
                app: app.to_string(),
                window_id: window_id.to_string(),
                role,
                name: truncate_element_name(&name),
                enabled: states.enabled && states.sensitive,
                visible: states.showing && states.visible,
                focused: states.focused,
                bounds,
                actions,
                // Isi kolom tidak dibaca: daftar elemen tidak
                // membutuhkannya dan nilai sandi tidak boleh
                // ikut snapshot.
                value: None,
            }))
        }

        fn has_action(&mut self, bus: &str, path: &str) -> bool {
            self.connection
                .call(
                    bus,
                    path,
                    "org.a11y.atspi.Action",
                    "GetActions",
                    &[],
                    "a(sss)",
                )
                .is_ok_and(|reply| match reply.into_iter().next() {
                    Some(DbusValue::StringTriples(actions)) => !actions.is_empty(),
                    _ => false,
                })
        }
    }

    fn snapshot_id() -> String {
        crate::sha256::random_hex(8)
    }

    /// Enumerasi elemen semua aplikasi di bus aksesibilitas.
    pub fn elements() -> Result<Vec<ElementSnapshot>, ElementBackendError> {
        Ok(elements_with_truncation()?.0)
    }

    pub fn elements_with_truncation() -> Result<(Vec<ElementSnapshot>, bool), ElementBackendError> {
        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let connection = a11y_connection(deadline)?;
        let mut walker = Walker {
            connection,
            snapshot_id: snapshot_id(),
            elements: Vec::new(),
            visited: 0,
            truncated: false,
            seen: std::collections::HashSet::new(),
        };
        let apps = walker
            .children("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root")
            .map_err(|error| {
                ElementBackendError::unavailable(
                    "AT-SPI Linux",
                    format!(
                        "akar pohon aksesibilitas tidak terbaca ({}); tidak ada aplikasi terdaftar atau registry mati",
                        error.reason
                    ),
                )
            })?;
        if apps.len() > 64 {
            walker.truncated = true;
        }
        for (bus, path) in apps.into_iter().take(64) {
            // Satu aplikasi macet/rusak tidak menggagalkan
            // aplikasi lain; deadline total tetap ditegakkan.
            let _ = walker.walk_app(&bus, &path);
            if walker.visited >= MAX_ELEMENT_NODES_VISITED
                || walker.elements.len() >= MAX_ELEMENTS_RETURNED
            {
                walker.truncated = true;
                break;
            }
        }
        Ok((walker.elements, walker.truncated))
    }

    fn split_element_id(element_id: &str) -> Result<(&str, &str), ElementBackendError> {
        element_id
            .split_once('\n')
            .filter(|(bus, path)| !bus.is_empty() && is_valid_object_path(path))
            .ok_or_else(|| {
                ElementBackendError::new(
                    "identitas_tidak_sah",
                    "identitas elemen AT-SPI tidak memuat nama bus + path yang sah; batal",
                )
            })
    }

    /// Ikat elemen hidup ke aplikasi/jendela identitas lewat
    /// provider sendiri, gagal-tertutup: GetApplication yang
    /// gagal/kosong/null, nama aplikasi yang tidak terbaca
    /// atau berbeda, rantai Parent yang putus, berputar,
    /// berpindah bus, atau melewati 32 leluhur tanpa sampai
    /// ke aplikasi — semuanya membatalkan aksi. Jendela
    /// dicocokkan dari rujukan objeknya (nama bus + path)
    /// pada rantai leluhur, tidak pernah dari namanya.
    fn verify_app_and_window(
        walker: &mut Walker,
        bus: &str,
        path: &str,
        identity: &ElementIdentity,
    ) -> Result<(), ElementBackendError> {
        let changed = || ElementBackendError::changed("elemen AT-SPI");
        let reply = walker
            .connection
            .call(
                bus,
                path,
                "org.a11y.atspi.Accessible",
                "GetApplication",
                &[],
                "(so)",
            )
            .map_err(|_| changed())?;
        let Some(DbusValue::ObjectRefs(refs)) = reply.into_iter().next() else {
            return Err(changed());
        };
        let Some((app_bus, app_path)) = refs.into_iter().next() else {
            return Err(changed());
        };
        if app_bus != bus || !is_valid_object_path(&app_path) || app_path == "/org/a11y/atspi/null"
        {
            return Err(changed());
        }
        // Label aplikasi yang diharapkan sama persis dengan
        // aturan enumerasi: nama terbaca, atau nama bus bila
        // nama kosong. Nama yang tidak terbaca sekarang
        // padahal identitas memuat nama adalah perubahan.
        let app_label = walker
            .property_string(&app_bus, &app_path, "org.a11y.atspi.Accessible", "Name")
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| app_bus.clone());
        if identity.app != app_label {
            return Err(changed());
        }
        // Rantai leluhur sampai aplikasi wajib utuh dan wajib
        // memuat rujukan objek jendela identitas (elemen itu
        // sendiri atau aplikasi boleh menjadi jendelanya).
        let mut found = identity.window_id == format!("{bus}\n{path}")
            || identity.window_id == format!("{app_bus}\n{app_path}");
        let mut seen = std::collections::HashSet::new();
        let mut current = (bus.to_string(), path.to_string());
        for _ in 0..32 {
            if current.0 == app_bus && current.1 == app_path {
                return if found { Ok(()) } else { Err(changed()) };
            }
            if !seen.insert(current.clone()) {
                return Err(changed());
            }
            let Some((parent_bus, parent_path)) = walker.property_ref(
                &current.0,
                &current.1,
                "org.a11y.atspi.Accessible",
                "Parent",
            ) else {
                return Err(changed());
            };
            if parent_bus != bus
                || !is_valid_object_path(&parent_path)
                || parent_path == "/org/a11y/atspi/null"
            {
                return Err(changed());
            }
            if identity.window_id == format!("{parent_bus}\n{parent_path}") {
                found = true;
            }
            current = (parent_bus, parent_path);
        }
        // Rantai tidak sampai ke aplikasi dalam batas
        // leluhur: tidak terverifikasi, batal.
        if current.0 == app_bus && current.1 == app_path && found {
            Ok(())
        } else {
            Err(changed())
        }
    }

    /// Verifikasi ulang elemen persis di provider sebelum
    /// aksi: peran/nama/keadaan dibaca ulang dari path yang
    /// sama dan wajib cocok dengan identitas. Berubah/
    /// hilang = batal jujur, tidak ada elemen pengganti.
    fn verify_live(
        connection: &mut Connection,
        identity: &ElementIdentity,
    ) -> Result<(String, String), ElementBackendError> {
        let (bus, path) = split_element_id(&identity.element_id)?;
        let (bus, path) = (bus.to_string(), path.to_string());
        let mut walker = Walker {
            connection: Connection {
                stream: connection.stream.try_clone().map_err(io_error)?,
                next_serial: connection.next_serial,
                deadline: connection.deadline,
                unique_name: connection.unique_name.clone(),
                owners: connection.owners.clone(),
            },
            snapshot_id: String::new(),
            elements: Vec::new(),
            visited: 0,
            truncated: false,
            seen: std::collections::HashSet::new(),
        };
        // Aplikasi/jendela identitas tidak dipakai sebagai
        // nilai yang diverifikasi: keduanya dibaca dari
        // provider (GetApplication + rantai Parent) di bawah.
        let live = walker
            .read_element(&bus, &path, "", "")?
            .ok_or_else(|| ElementBackendError::gone("elemen AT-SPI"))?;
        verify_app_and_window(&mut walker, &bus, &path, identity)?;
        connection.next_serial = walker.connection.next_serial;
        connection.owners = walker.connection.owners;
        if live.role != identity.role
            || crate::desktop_state::normalize_element_name(&live.name)
                != crate::desktop_state::normalize_element_name(&identity.name)
            || live.bounds != identity.bounds
        {
            return Err(ElementBackendError::changed("elemen AT-SPI"));
        }
        if !live.visible {
            return Err(ElementBackendError::new(
                "elemen_tersembunyi",
                "elemen AT-SPI tersembunyi saat diverifikasi ulang; batal",
            ));
        }
        if !live.enabled {
            return Err(ElementBackendError::new(
                "elemen_nonaktif",
                "elemen AT-SPI nonaktif saat diverifikasi ulang; batal",
            ));
        }
        Ok((bus, path))
    }

    pub fn activate(identity: &ElementIdentity) -> Result<(), ElementBackendError> {
        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let mut connection = a11y_connection(deadline)?;
        let (bus, path) = verify_live(&mut connection, identity)?;
        // Pilih aksi bernama yang dikenal; aksi tunggal
        // provider boleh dipakai, beberapa aksi tak dikenal
        // tidak ditebak dari indeks 0.
        let reply = connection.call(
            &bus,
            &path,
            "org.a11y.atspi.Action",
            "GetActions",
            &[],
            "a(sss)",
        )?;
        let actions = match reply.into_iter().next() {
            Some(DbusValue::StringTriples(actions)) => actions,
            _ => Vec::new(),
        };
        if actions.is_empty() {
            return Err(ElementBackendError::new(
                "aksi_tidak_didukung",
                "elemen AT-SPI tidak menyediakan aksi apa pun; aktivasi gagal jujur",
            ));
        }
        let Some(index) = choose_atspi_action(&actions) else {
            let names: Vec<String> = actions
                .iter()
                .take(8)
                .map(|(name, _, _)| truncate_element_name(name))
                .collect();
            return Err(ElementBackendError::new(
                "aksi_tidak_didukung",
                format!(
                    "elemen AT-SPI menyediakan aksi tak dikenal ({}); aktivasi tidak ditebak",
                    names.join(", ")
                ),
            ));
        };
        let reply = connection.call(
            &bus,
            &path,
            "org.a11y.atspi.Action",
            "DoAction",
            &[DbusValue::Int32(index as i32)],
            "b",
        )?;
        if reply.first().and_then(DbusValue::as_bool) == Some(true) {
            Ok(())
        } else {
            Err(ElementBackendError::new(
                "aksi_ditolak_provider",
                "provider AT-SPI menolak DoAction (mengembalikan false)",
            ))
        }
    }

    pub fn type_in(identity: &ElementIdentity, text: &str) -> Result<(), ElementBackendError> {
        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let mut connection = a11y_connection(deadline)?;
        let (bus, path) = verify_live(&mut connection, identity)?;
        // Peran mentah dibaca eksplisit: hanya PASSWORD_TEXT
        // (40) yang boleh tidak mengembalikan isi aslinya.
        // Peran yang tidak terbaca membatalkan, bukan ditebak.
        const PASSWORD_TEXT: u32 = 40;
        let role_reply = connection.call(
            &bus,
            &path,
            "org.a11y.atspi.Accessible",
            "GetRole",
            &[],
            "u",
        )?;
        let role_number = role_reply
            .first()
            .and_then(DbusValue::as_u32)
            .ok_or_else(|| ElementBackendError::changed("elemen AT-SPI"))?;
        let is_password = role_number == PASSWORD_TEXT;
        // Semantik "ketik di kolom" = isi kolom menjadi teks
        // persis (sama dengan ValuePattern.SetValue Windows),
        // bukan menempel di posisi kursor yang tidak dikenal.
        let reply = connection.call(
            &bus,
            &path,
            "org.a11y.atspi.EditableText",
            "SetTextContents",
            &[DbusValue::String(text.to_string())],
            "b",
        )?;
        if reply.first().and_then(DbusValue::as_bool) != Some(true) {
            return Err(ElementBackendError::new(
                "aksi_ditolak_provider",
                "provider AT-SPI menolak SetTextContents (mengembalikan false); kolom mungkin hanya-baca",
            ));
        }
        // Baca ulang isi kolom: isi yang terbaca wajib sama
        // persis. GetText yang gagal/kosong bukan
        // keberhasilan; satu-satunya pengecualian adalah
        // kolom sandi, yang memang mengembalikan topeng atau
        // kosong — untuknya pengakuan SetTextContents yang
        // dipakai. Kolom lain yang mengembalikan topeng,
        // kosong, atau isi terpotong adalah kegagalan
        // verifikasi jujur.
        let unverified = || {
            ElementBackendError::new(
                "verifikasi_gagal",
                "isi kolom sesudah SetTextContents tidak terverifikasi sama dengan teks persis; hasil dinyatakan tidak terverifikasi",
            )
        };
        match connection.call(
            &bus,
            &path,
            "org.a11y.atspi.Text",
            "GetText",
            &[DbusValue::Int32(0), DbusValue::Int32(-1)],
            "s",
        ) {
            Ok(reply) => match reply.first().and_then(DbusValue::as_string) {
                Some(current) if current == text => Ok(()),
                Some(current) if is_password && password_mask_or_empty(current) => Ok(()),
                _ => Err(unverified()),
            },
            Err(_) if is_password => Ok(()),
            Err(_) => Err(unverified()),
        }
    }

    /// Bentuk yang sah dikembalikan kolom sandi untuk isinya:
    /// kosong atau seluruhnya karakter topeng.
    fn password_mask_or_empty(current: &str) -> bool {
        current.is_empty()
            || current
                .chars()
                .all(|c| matches!(c, '\u{2022}' | '\u{25cf}' | '*'))
    }
}
