//! Incremental multipart framing for the existing Upload and Form contracts.
//! Keep only the current frame, a possible delimiter prefix, bounded headers
//! and the part being materialized. File names remain metadata only.
use super::*;
use axum::{
    body::{BodyDataStream, Bytes},
    extract::Request,
};
use futures_util::StreamExt;
use tokio_util::bytes::{Buf, BytesMut};

const HEADER_LIMIT: usize = 8192;
const TEXT_LIMIT: usize = 1024 * 1024;
const FIELDS: usize = 64;
const FILES: usize = 16;

pub(super) struct Part {
    pub name: String,
    pub filename: Option<String>,
    pub content_type: String,
}

pub(super) struct Reader {
    input: BodyDataStream,
    pending: BytesMut,
    delimiter: Vec<u8>,
    first: bool,
    finished: bool,
    fields: usize,
    files: usize,
    text_bytes: usize,
    file: bool,
}

fn bad() -> Response {
    StatusCode::BAD_REQUEST.into_response()
}
fn large() -> Response {
    StatusCode::PAYLOAD_TOO_LARGE.into_response()
}

fn disposition(mut value: &str) -> Option<(String, Option<String>)> {
    let (kind, params) = value.split_once(';')?;
    if !kind.trim().eq_ignore_ascii_case("form-data") {
        return None;
    }
    value = params;
    let mut name = None;
    let mut filename = None;
    while !value.trim().is_empty() {
        let (key, rest) = value.split_once('=')?;
        let rest = rest.trim_start();
        let mut decoded = String::new();
        if let Some(quoted) = rest.strip_prefix('"') {
            let mut chars = quoted.chars();
            loop {
                match chars.next()? {
                    '"' => break,
                    '\\' => decoded.push(chars.next()?),
                    c => decoded.push(c),
                }
            }
            value = chars.as_str().trim_start();
        } else {
            let end = rest.find(';').unwrap_or(rest.len());
            decoded.push_str(rest[..end].trim());
            value = &rest[end..];
        }
        if decoded.chars().any(char::is_control) {
            return None;
        }
        if key.trim().eq_ignore_ascii_case("name") {
            if name.replace(decoded).is_some() {
                return None;
            }
        } else if key.trim().eq_ignore_ascii_case("filename") && filename.replace(decoded).is_some()
        {
            return None;
        }
        if value.is_empty() {
            break;
        }
        value = value.strip_prefix(';')?;
    }
    Some((name.filter(|n| !n.is_empty())?, filename))
}

impl Reader {
    pub fn new(req: Request) -> Result<Self, Response> {
        let mime = req
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(bad)?;
        let boundary = multer::parse_boundary(mime).map_err(|_| bad())?;
        if boundary.is_empty()
            || boundary.len() > 70
            || !boundary.is_ascii()
            || boundary.bytes().any(|b| b.is_ascii_control())
            || boundary.ends_with(' ')
        {
            return Err(bad());
        }
        Ok(Self {
            input: req.into_body().into_data_stream(),
            pending: BytesMut::new(),
            delimiter: format!("\r\n--{boundary}").into_bytes(),
            first: true,
            finished: false,
            fields: 0,
            files: 0,
            text_bytes: 0,
            file: false,
        })
    }

    async fn fill(&mut self) -> Result<bool, Response> {
        match self.input.next().await {
            Some(Ok(frame)) => {
                self.pending.extend_from_slice(&frame);
                Ok(true)
            }
            Some(Err(e)) if input::classify(&e) == "request stream size limit exceeded" => {
                Err(large())
            }
            Some(Err(_)) => Err(bad()),
            None => Ok(false),
        }
    }

    pub async fn next(&mut self) -> Result<Option<Part>, Response> {
        if self.first {
            self.first = false;
            // The opening delimiter has no leading CRLF. A preamble can
            // precede it, as long as the delimiter starts on a new line.
            self.pending.extend_from_slice(b"\r\n");
            self.scan(None, 0).await?;
        }
        if self.finished {
            while self.fill().await? {
                self.pending.clear();
            }
            return Ok(None);
        }
        let header_end = loop {
            if let Some(end) = memchr::memmem::find(&self.pending, b"\r\n\r\n") {
                if end + 4 > HEADER_LIMIT {
                    return Err(large());
                }
                break end + 4;
            }
            if self.pending.len() >= HEADER_LIMIT {
                return Err(large());
            }
            if !self.fill().await? {
                return Err(bad());
            }
        };
        let bytes = self.pending.split_to(header_end);
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let httparse::Status::Complete((_, fields)) =
            httparse::parse_headers(&bytes, &mut headers).map_err(|_| bad())?
        else {
            return Err(bad());
        };
        let mut meta = None;
        let mut content_type = None;
        for header in fields {
            let value = std::str::from_utf8(header.value).map_err(|_| bad())?;
            if header.name.eq_ignore_ascii_case("content-disposition") {
                if meta.is_some() {
                    return Err(bad());
                }
                meta = Some(disposition(value).ok_or_else(bad)?);
            } else if header.name.eq_ignore_ascii_case("content-type")
                && content_type.replace(value.to_owned()).is_some()
            {
                return Err(bad());
            }
        }
        let (name, filename) = meta.ok_or_else(bad)?;
        self.file = filename.is_some();
        if self.file {
            self.files += 1;
            if self.files > FILES {
                return Err(large());
            }
        } else {
            self.fields += 1;
            if self.fields > FIELDS {
                return Err(large());
            }
        }
        Ok(Some(Part {
            name,
            filename,
            content_type: content_type.unwrap_or_else(|| "application/octet-stream".into()),
        }))
    }

    pub async fn read_part(&mut self, max: usize) -> Result<Bytes, Response> {
        let mut data = BytesMut::new();
        let limit = if self.file {
            max
        } else {
            max.min(TEXT_LIMIT - self.text_bytes)
        };
        self.scan(Some(&mut data), limit).await?;
        if !self.file {
            self.text_bytes += data.len();
        }
        Ok(data.freeze())
    }

    async fn scan(
        &mut self,
        mut data: Option<&mut BytesMut>,
        limit: usize,
    ) -> Result<(), Response> {
        let length = self.delimiter.len();
        loop {
            let candidate = memchr::memmem::find(&self.pending, &self.delimiter);
            let keep = length - 1;
            let take = candidate.unwrap_or_else(|| self.pending.len().saturating_sub(keep));
            if let Some(out) = data.as_mut() {
                if out.len() + take > limit {
                    return Err(large());
                }
                out.extend_from_slice(&self.pending[..take]);
            }
            self.pending.advance(take);
            if candidate.is_some() {
                while self.pending.len() < length + 2 {
                    if !self.fill().await? {
                        return Err(bad());
                    }
                }
                match &self.pending[length..length + 2] {
                    b"\r\n" => {
                        self.pending.advance(length + 2);
                        return Ok(());
                    }
                    b"--" => {
                        while self.pending.len() < length + 4 && self.fill().await? {}
                        if self.pending.len() == length + 2
                            || self.pending[length + 2..].starts_with(b"\r\n")
                        {
                            self.finished = true;
                            self.pending.clear();
                            return Ok(());
                        }
                    }
                    _ => {}
                }
                // An apparent boundary with an invalid suffix is payload.
                if let Some(out) = data.as_mut() {
                    if out.len() == limit {
                        return Err(large());
                    }
                    out.extend_from_slice(&self.pending[..1]);
                }
                self.pending.advance(1);
            } else if !self.fill().await? {
                return Err(bad());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn reader(frames: Vec<Bytes>) -> Reader {
        let stream = futures_util::stream::iter(frames.into_iter().map(Ok::<_, std::io::Error>));
        let req = Request::builder()
            .header("content-type", "multipart/form-data; boundary=abc")
            .body(Body::from_stream(stream))
            .unwrap();
        Reader::new(req).unwrap()
    }

    #[tokio::test]
    async fn every_fragmentation_point_preserves_payload() {
        let data = b"\x00\xff\r\n--abcX\r\n--abc--bad\r\n--ab";
        let mut message =
            b"--abc\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a;b\"\r\n\r\n"
                .to_vec();
        message.extend_from_slice(data);
        message.extend_from_slice(b"\r\n--abc--\r\n");
        let message = Bytes::from(message);
        for split in 0..=message.len() {
            let mut form = reader(vec![message.slice(..split), message.slice(split..)]);
            let part = form.next().await.unwrap().unwrap();
            assert_eq!(part.filename.as_deref(), Some("a;b"));
            assert_eq!(form.read_part(data.len()).await.unwrap().as_ref(), data);
            assert!(form.next().await.unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn independent_limits_and_truncation() {
        let mut headers = reader(vec![Bytes::from(format!(
            "--abc\r\nX: {}\r\n\r\n",
            "a".repeat(HEADER_LIMIT)
        ))]);
        assert_eq!(headers.next().await.err().unwrap().status(), 413);
        let mut invalid = reader(vec![Bytes::from_static(
            b"--abc\r\nContent-Disposition: form-data; name=\"a\"; name=\"b\"\r\n\r\n",
        )]);
        assert_eq!(invalid.next().await.err().unwrap().status(), 400);
        let mut truncated = reader(vec![Bytes::from_static(
            b"--abc\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nabc",
        )]);
        truncated.next().await.unwrap().unwrap();
        assert_eq!(truncated.read_part(4).await.unwrap_err().status(), 400);
        for (count, name) in [
            (FIELDS, "name=\"x\""),
            (FILES, "name=\"x\"; filename=\"a\""),
        ] {
            let part = format!("--abc\r\nContent-Disposition: form-data; {name}\r\n\r\n\r\n");
            let mut form = reader(vec![Bytes::from(part.repeat(count + 1))]);
            for _ in 0..count {
                form.next().await.unwrap().unwrap();
                assert!(form.read_part(1).await.unwrap().is_empty());
            }
            assert_eq!(form.next().await.err().unwrap().status(), 413);
        }
    }
}
