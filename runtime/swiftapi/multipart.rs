//! Shared incremental multipart framing for Upload, Form and MultipartStream.
//! Keep only the current frame, a possible delimiter prefix, bounded headers
//! and the part being materialized. File names remain metadata only.
use super::*;
use axum::{
    body::{BodyDataStream, Bytes},
    extract::Request,
};
use futures_util::StreamExt;
use std::{sync::Mutex, time::Duration};
use tokio::sync::{mpsc, watch};
use tokio_util::bytes::{Buf, BytesMut};

const HEADER_LIMIT: usize = 8192;
const TEXT_LIMIT: usize = 1024 * 1024;
const FIELDS: usize = 64;
const FILES: usize = 16;

#[derive(Debug)]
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
    stream_budget: Option<usize>,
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
            stream_budget: None,
        })
    }

    async fn fill(&mut self) -> Result<bool, Response> {
        let next = if self.stream_budget.is_some() {
            tokio::time::timeout(Duration::from_secs(15), self.input.next())
                .await
                .map_err(|_| StatusCode::REQUEST_TIMEOUT.into_response())?
        } else {
            self.input.next().await
        };
        match next {
            Some(Ok(frame)) => {
                if let Some(left) = &mut self.stream_budget {
                    *left = left.checked_sub(frame.len()).ok_or_else(large)?;
                }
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
            self.scan(None, 0, None).await?;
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
        self.scan(Some(&mut data), limit, None).await?;
        if !self.file {
            self.text_bytes += data.len();
        }
        Ok(data.freeze())
    }

    async fn scan(
        &mut self,
        mut data: Option<&mut BytesMut>,
        limit: usize,
        chunk: Option<usize>,
    ) -> Result<bool, Response> {
        let length = self.delimiter.len();
        loop {
            let candidate = memchr::memmem::find(&self.pending, &self.delimiter);
            let take = candidate.unwrap_or_else(|| {
                let keep = (1..=self.pending.len().min(length - 1))
                    .rev()
                    .find(|n| self.pending.ends_with(&self.delimiter[..*n]))
                    .unwrap_or(0);
                self.pending.len() - keep
            });
            let take = match (chunk, &data) {
                (Some(max), Some(out)) => take.min(max - out.len()),
                _ => take,
            };
            if let Some(out) = data.as_mut() {
                if out.len() + take > limit {
                    return Err(large());
                }
                out.extend_from_slice(&self.pending[..take]);
            }
            self.pending.advance(take);
            // A streaming read can return immediately once any safe bytes
            // are available. Never wait for the next frame to fill a chunk.
            if chunk.is_some() && data.as_ref().is_some_and(|out| !out.is_empty()) {
                return Ok(false);
            }
            if candidate.is_some() {
                while self.pending.len() < length + 2 {
                    if !self.fill().await? {
                        return Err(bad());
                    }
                }
                match &self.pending[length..length + 2] {
                    b"\r\n" => {
                        self.pending.advance(length + 2);
                        return Ok(true);
                    }
                    b"--" => {
                        while self.pending.len() < length + 4 && self.fill().await? {}
                        if self.pending.len() == length + 2
                            || self.pending[length + 2..].starts_with(b"\r\n")
                        {
                            self.finished = true;
                            self.pending.clear();
                            return Ok(true);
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

#[derive(Debug)]
enum Event {
    Header(Part),
    Chunk(Bytes),
    EndPart,
}

fn stream_error(response: Response) -> &'static str {
    match response.status() {
        StatusCode::PAYLOAD_TOO_LARGE => "multipart size limit exceeded",
        StatusCode::REQUEST_TIMEOUT => "request stream timed out",
        _ => "malformed or incomplete multipart body",
    }
}

async fn pump(
    mut reader: Reader,
    chunk: usize,
    part: usize,
    send: mpsc::Sender<Event>,
) -> input::End {
    loop {
        let permit = send.reserve().await.map_err(|_| "stream cancelled")?;
        let Some(header) = reader.next().await.map_err(stream_error)? else {
            return Ok(());
        };
        permit.send(Event::Header(header));
        let mut remaining = if reader.file {
            part
        } else {
            part.min(TEXT_LIMIT - reader.text_bytes)
        };
        loop {
            let permit = send.reserve().await.map_err(|_| "stream cancelled")?;
            let mut data = BytesMut::new();
            if reader
                .scan(Some(&mut data), remaining, Some(chunk))
                .await
                .map_err(stream_error)?
            {
                permit.send(Event::EndPart);
                break;
            }
            remaining -= data.len();
            if !reader.file {
                reader.text_bytes += data.len();
            }
            permit.send(Event::Chunk(data.freeze()));
        }
    }
}

#[derive(Debug)]
struct Cursor {
    channel: mpsc::Receiver<Event>,
    generation: usize,
    active: bool,
}

#[derive(Debug)]
struct Shared {
    pipe: input::Pipe,
    cursor: Mutex<Cursor>,
}

#[derive(Debug)]
pub(crate) struct Handle {
    shared: Arc<Shared>,
    // Only the parent can advance the parser. Exhausted generations have
    // permanent EOF even while another part is being consumed.
    part: Option<usize>,
}

impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared) && self.part == other.part
    }
}

pub(super) fn create(
    req: Request,
    limits: (usize, usize, usize),
    stop: watch::Receiver<bool>,
    blocking: Option<Arc<Semaphore>>,
) -> Result<Arc<Value>, Response> {
    let (chunk, total, part) = limits;
    let mut reader = Reader::new(req)?;
    reader.stream_budget = Some(total);
    let (pipe, channel) =
        input::Pipe::start(stop, blocking, move |send| pump(reader, chunk, part, send));
    let cursor = Mutex::new(Cursor {
        channel,
        generation: 0,
        active: false,
    });
    Ok(make(
        Data::Multipart(Handle {
            shared: Arc::new(Shared { pipe, cursor }),
            part: None,
        }),
        0,
    ))
}

impl Handle {
    pub fn interrupt(&self, reason: &'static str) {
        self.shared.pipe.interrupt(reason);
    }

    pub fn next_part(&self) -> Result<Arc<Value>, &'static str> {
        if self.part.is_some() {
            return Err("expected multipart parent");
        }
        let mut cursor = self
            .shared
            .cursor
            .lock()
            .map_err(|_| "stream unavailable")?;
        if cursor.active {
            self.shared.pipe.check_error()?;
            return Err("finish the current multipart part first");
        }
        match self.shared.pipe.recv(&mut cursor.channel)? {
            None => Ok(make(Data::Nothing, 0)),
            Some(Event::Header(part)) => {
                cursor.generation += 1;
                cursor.active = true;
                let handle = Handle {
                    shared: self.shared.clone(),
                    part: Some(cursor.generation),
                };
                Ok(make(
                    Data::Record(
                        "!swift:Part".into(),
                        vec![
                            ("name".into(), string(&part.name)),
                            (
                                "filename".into(),
                                part.filename
                                    .map_or_else(|| make(Data::Nothing, 0), |s| string(&s)),
                            ),
                            ("contentType".into(), string(&part.content_type)),
                            ("part".into(), make(Data::Multipart(handle), 0)),
                        ],
                    ),
                    0,
                ))
            }
            _ => Err("unexpected multipart event"),
        }
    }

    pub fn read(&self) -> Result<Option<Bytes>, &'static str> {
        let id = self.part.ok_or("expected multipart part")?;
        let mut cursor = self
            .shared
            .cursor
            .lock()
            .map_err(|_| "stream unavailable")?;
        if id != cursor.generation || !cursor.active {
            self.shared.pipe.check_error()?;
            return Ok(None);
        }
        // Drain an event queued before a producer failure. recv still
        // honors explicit cancellation before delivering any bytes.
        match self.shared.pipe.recv(&mut cursor.channel)? {
            Some(Event::Chunk(bytes)) => Ok(Some(bytes)),
            Some(Event::EndPart) => {
                cursor.active = false;
                Ok(None)
            }
            _ => Err("unexpected multipart event"),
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
            let form = reader(vec![message.slice(..split), message.slice(split..)]);
            let (send, mut rx) = mpsc::channel(1);
            let task = tokio::spawn(pump(form, 3, data.len(), send));
            assert!(matches!(rx.recv().await, Some(Event::Header(_))));
            let mut received = Vec::new();
            while let Some(Event::Chunk(chunk)) = rx.recv().await {
                assert!(!chunk.is_empty() && chunk.len() <= 3);
                received.extend_from_slice(&chunk);
            }
            assert_eq!(received, data);
            assert!(rx.recv().await.is_none());
            assert_eq!(task.await.unwrap(), Ok(()));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn pending_part_bytes_precede_the_delivery_deadline() {
        let (_stop, closing) = watch::channel(false);
        let req = Request::builder()
            .header("content-type", "multipart/form-data; boundary=abc")
            .body(Body::from(
                "--abc\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nfirst",
            ))
            .unwrap();
        let value = create(req, (5, 128, 16), closing, None).unwrap();
        let part = tokio::task::spawn_blocking(move || {
            let Data::Multipart(parent) = &value.data else {
                unreachable!()
            };
            parent.next_part().unwrap()
        })
        .await
        .unwrap();
        let Data::Record(_, fields) = &part.data else {
            unreachable!()
        };
        let Data::Multipart(handle) = &fields[3].1.data else {
            unreachable!()
        };
        tokio::time::timeout(Duration::from_secs(1), async {
            while handle.shared.cursor.lock().unwrap().channel.is_empty() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::task::yield_now().await;
        assert_eq!(
            handle.shared.pipe.check_error(),
            Err("request stream deadline exceeded")
        );
        tokio::task::spawn_blocking(move || {
            let Data::Record(_, fields) = &part.data else {
                unreachable!()
            };
            let Data::Multipart(handle) = &fields[3].1.data else {
                unreachable!()
            };
            assert_eq!(handle.read().unwrap().unwrap(), "first");
            assert_eq!(handle.read(), Err("request stream deadline exceeded"));
        })
        .await
        .unwrap();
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
