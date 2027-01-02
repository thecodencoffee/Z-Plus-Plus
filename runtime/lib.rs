//! Hydrogen native runtime ABI 3. No source text, AST, bytecode, or compiler execution.
//! Handles are owned Arc pointers. Operations borrow inputs and return one owned
//! reference. Null is the deliberately specified `nothing` value.
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::{
    cell::Cell,
    io::{self, BufRead, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicIsize, Ordering},
    },
};
pub mod abi;
mod future;
#[cfg(feature = "swiftapi")]
mod swiftapi;
use abi::Builtin;

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ITEMS: usize = 1_000_000;
static LIVE: AtomicIsize = AtomicIsize::new(0);
thread_local! {static DEPTH:Cell<u32>=const{Cell::new(0)};}
#[derive(Debug, PartialEq)]
enum Data {
    Number(BigRational),
    Text(String),
    #[cfg(feature = "swiftapi")]
    Bytes(Vec<u8>),
    Boolean(bool),
    List(Vec<Arc<Value>>),
    Record(String, Vec<(String, Arc<Value>)>),
    Outcome(bool, Arc<Value>),
    Error(String, String),
    Range(BigInt, BigInt),
    #[cfg(feature = "swiftapi")]
    Route(Box<swiftapi::Route>),
    #[cfg(feature = "swiftapi")]
    Callback(swiftapi::Callback),
    #[cfg(feature = "swiftapi")]
    Incoming(swiftapi::input::Incoming),
    #[cfg(feature = "swiftapi")]
    Multipart(swiftapi::multipart::Handle),
    #[cfg(feature = "sqlite")]
    Store(Box<swiftapi::store::Store>),
    Iterator(Cursor),
    Nothing,
}
struct Cursor(Mutex<Box<dyn Iterator<Item = Arc<Value>> + Send>>);
impl std::fmt::Debug for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("iterator")
    }
}
impl PartialEq for Cursor {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
struct NumericRange {
    next: BigInt,
    end: BigInt,
    line: u32,
}
impl Iterator for NumericRange {
    type Item = Arc<Value>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let n = self.next.clone();
        self.next += BigInt::one();
        Some(make(Data::Number(BigRational::from_integer(n)), self.line))
    }
}
struct TextIterator {
    text: String,
    offset: usize,
    line: u32,
}
impl Iterator for TextIterator {
    type Item = Arc<Value>;
    fn next(&mut self) -> Option<Self::Item> {
        let c = self.text[self.offset..].chars().next()?;
        self.offset += c.len_utf8();
        Some(make(Data::Text(c.to_string()), self.line))
    }
}
#[derive(Debug, PartialEq)]
pub struct Value {
    data: Data,
    depth: usize,
}
impl Drop for Value {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Relaxed);
    }
}
static NOTHING: Value = Value {
    data: Data::Nothing,
    depth: 0,
};
fn fail(line: u32, message: impl std::fmt::Display) -> ! {
    let _ = writeln!(
        io::stderr().lock(),
        "runtime error[Z4001] at line {line}: {message}"
    );
    std::process::exit(3)
}
fn make(data: Data, line: u32) -> Arc<Value> {
    let depth = match &data {
        Data::Outcome(_, value) => 1 + value.depth,
        Data::Record(_, fields) => 1 + fields.iter().map(|(_, v)| v.depth).max().unwrap_or(0),
        Data::List(v) => {
            if v.len() > MAX_ITEMS {
                fail(line, "collection size limit exceeded");
            }
            1 + v.iter().map(|x| x.depth).max().unwrap_or(0)
        }
        Data::Text(s) => {
            if s.len() > MAX_BYTES {
                fail(line, "text exceeds 16 MiB");
            }
            0
        }
        Data::Number(n) => {
            if n.numer().bits() > 1_000_000 || n.denom().bits() > 1_000_000 {
                fail(line, "number exceeds runtime precision limit");
            }
            0
        }
        _ => 0,
    };
    if depth > 128 {
        fail(line, "collection nesting exceeds 128");
    }
    LIVE.fetch_add(1, Ordering::Relaxed);
    Arc::new(Value { data, depth })
}
fn put(data: Data, line: u32) -> *const Value {
    Arc::into_raw(make(data, line))
}
fn value<'a>(p: *const Value) -> &'a Value {
    if p.is_null() {
        &NOTHING
    } else {
        unsafe { &*p }
    }
}
fn owned(p: *const Value) -> Arc<Value> {
    if p.is_null() {
        make(Data::Nothing, 0)
    } else {
        unsafe {
            Arc::increment_strong_count(p);
            Arc::from_raw(p)
        }
    }
}
fn number(v: &Value, line: u32) -> &BigRational {
    if let Data::Number(n) = &v.data {
        n
    } else {
        fail(line, "expected a number")
    }
}
fn text(v: &Value, line: u32) -> &str {
    if let Data::Text(s) = &v.data {
        s
    } else {
        fail(line, "expected text")
    }
}
fn integer(v: &Value, line: u32) -> BigInt {
    let n = number(v, line);
    if !n.is_integer() {
        fail(line, "expected an integer");
    }
    n.to_integer()
}
fn index(v: &Value, line: u32) -> usize {
    integer(v, line)
        .to_usize()
        .unwrap_or_else(|| fail(line, "index must be a nonnegative integer in range"))
}
fn decimal(s: &str) -> Option<BigRational> {
    if s.len() > 1024 {
        return None;
    }
    let s = s.strip_prefix('+').unwrap_or(s);
    let (negative, s) = if let Some(v) = s.strip_prefix('-') {
        (true, v)
    } else {
        (false, s)
    };
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    if a.is_empty()
        || !a.bytes().all(|b| b.is_ascii_digit())
        || !b.bytes().all(|b| b.is_ascii_digit())
        || s.ends_with('.')
    {
        return None;
    }
    let mut n = BigInt::parse_bytes(format!("{a}{b}").as_bytes(), 10)?;
    if negative {
        n = -n;
    }
    Some(BigRational::new(n, BigInt::from(10u8).pow(b.len() as u32)))
}
// Keep individual language file operations coherent across callback threads.
// This does not turn separate read/modify/write calls into a transaction.
static FILE_IO: Mutex<()> = Mutex::new(());

fn write_text(path: &str, data: &str) -> io::Result<()> {
    let _guard = FILE_IO.lock().unwrap();
    std::fs::write(path, data)
}

fn read_text(path: &str) -> Result<String, String> {
    let _guard = FILE_IO.lock().unwrap();
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("file exceeds 16 MiB".into());
    }
    String::from_utf8(bytes).map_err(|_| "file is not UTF-8".into())
}
fn render(v: &Value, nested: bool) -> String {
    fn append(out: &mut String, text: &str) {
        if out.len() + text.len() > MAX_BYTES {
            fail(0, "rendered value exceeds 16 MiB");
        }
        out.push_str(text);
    }
    fn visit(v: &Value, nested: bool, out: &mut String) {
        match &v.data {
            Data::List(values) => {
                append(out, "[");
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        append(out, ", ");
                    }
                    visit(v, true, out);
                }
                append(out, "]");
            }
            Data::Record(name, fields) => {
                append(out, name.rsplit(':').next().unwrap_or(name));
                append(out, "(");
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        append(out, ", ");
                    }
                    append(out, k);
                    append(out, ": ");
                    visit(v, true, out);
                }
                append(out, ")");
            }
            Data::Outcome(ok, value) => {
                append(out, if *ok { "success(" } else { "failure(" });
                visit(value, true, out);
                append(out, ")");
            }
            Data::Text(s) => {
                if nested {
                    append(out, &serde_json::to_string(s).unwrap())
                } else {
                    append(out, s)
                }
            }
            #[cfg(feature = "swiftapi")]
            Data::Bytes(bytes) => append(out, &format!("bytes({} bytes)", bytes.len())),
            #[cfg(feature = "swiftapi")]
            Data::Incoming(_) => append(out, "incoming stream"),
            #[cfg(feature = "swiftapi")]
            Data::Multipart(_) => append(out, "multipart stream"),
            Data::Number(n) => append(out, &n.to_string()),
            Data::Boolean(b) => append(out, if *b { "true" } else { "false" }),
            Data::Nothing => append(out, "nothing"),
            Data::Range(start, end) => append(out, &format!("range from {start} to {end}")),
            #[cfg(feature = "swiftapi")]
            Data::Callback(_) | Data::Route(_) => append(out, "route"),
            #[cfg(feature = "sqlite")]
            Data::Store(_) => append(out, "store"),
            Data::Iterator(_) => append(out, "iterator"),
            Data::Error(code, message) => {
                append(out, "error ");
                append(out, code);
                append(out, ": ");
                append(out, message);
            }
        }
    }
    let mut out = String::new();
    visit(v, nested, &mut out);
    out
}
/// # Safety
/// `p` is null or a live ABI 3 handle. The returned handle owns one reference.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_retain(p: *const Value) -> *const Value {
    if !p.is_null() {
        unsafe {
            Arc::increment_strong_count(p);
        }
    }
    p
}
/// # Safety
/// `p` is null or one owned ABI 3 reference; ownership is consumed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_drop(p: *const Value) {
    if !p.is_null() {
        unsafe {
            drop(Arc::from_raw(p));
        }
    }
}
/// # Safety
/// `data` points to `length` readable UTF-8 bytes, valid for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_number(data: *const u8, length: u64, line: u32) -> *const Value {
    let s = unsafe { std::slice::from_raw_parts(data, length as usize) };
    let s = std::str::from_utf8(s).unwrap_or_else(|_| fail(line, "number text is not UTF-8"));
    put(
        Data::Number(decimal(s).unwrap_or_else(|| fail(line, "invalid number"))),
        line,
    )
}
/// # Safety
/// `data` points to `length` readable UTF-8 bytes, valid for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_text(data: *const u8, length: u64, line: u32) -> *const Value {
    let s = unsafe { std::slice::from_raw_parts(data, length as usize) };
    put(
        Data::Text(
            std::str::from_utf8(s)
                .unwrap_or_else(|_| fail(line, "invalid UTF-8 text"))
                .into(),
        ),
        line,
    )
}
#[unsafe(no_mangle)]
pub extern "C" fn hydrogen_bool(b: u32) -> *const Value {
    put(Data::Boolean(b != 0), 0)
}
/// # Safety
/// `p` is a borrowed live ABI 3 value or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_truth(p: *const Value, line: u32) -> u32 {
    match value(p).data {
        Data::Boolean(b) => u32::from(b),
        _ => fail(
            line,
            "condition requires true or false; implicit truthiness is not supported",
        ),
    }
}
/// # Safety
/// `p` is a borrowed live ABI 3 value or null; op follows the versioned ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_unary(op: u32, p: *const Value, line: u32) -> *const Value {
    let v = value(p);
    match op {
        0 => put(Data::Number(-number(v, line)), line),
        1 => put(Data::Number(number(v, line).clone()), line),
        2 => hydrogen_bool(u32::from(unsafe { hydrogen_truth(p, line) } == 0)),
        _ => fail(line, "invalid unary ABI operation"),
    }
}
/// # Safety
/// `a` and `b` are borrowed live ABI 3 values or null; op follows ABI 3.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_binary(
    op: u32,
    a: *const Value,
    b: *const Value,
    line: u32,
) -> *const Value {
    let a = value(a);
    let b = value(b);
    if op == 5 || op == 6 {
        return hydrogen_bool(u32::from(if op == 5 { a == b } else { a != b }));
    }
    if op == 0
        && let (Data::Text(x), Data::Text(y)) = (&a.data, &b.data)
    {
        if x.len() + y.len() > MAX_BYTES {
            fail(line, "text exceeds 16 MiB");
        }
        return put(Data::Text(format!("{x}{y}")), line);
    }
    let x = number(a, line);
    let y = number(b, line);
    if op >= 7 {
        return hydrogen_bool(u32::from(match op {
            7 => x > y,
            8 => x >= y,
            9 => x < y,
            10 => x <= y,
            _ => fail(line, "invalid binary ABI operation"),
        }));
    }
    let result = match op {
        0 => x + y,
        1 => x - y,
        2 => x * y,
        3 => {
            if y.is_zero() {
                fail(line, "division by zero");
            }
            x / y
        }
        4 => {
            let x = integer(a, line);
            let y = integer(b, line);
            if y.is_zero() {
                fail(line, "remainder by zero");
            }
            BigRational::from_integer(x % y)
        }
        _ => fail(line, "invalid binary ABI operation"),
    };
    put(Data::Number(result), line)
}
/// # Safety
/// `items` contains `length` borrowed ABI handles, or is null when length is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_list(
    items: *const *const Value,
    length: u64,
    line: u32,
) -> *const Value {
    let items = if length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(items, length as usize) }
    };
    put(Data::List(items.iter().map(|p| owned(*p)).collect()), line)
}
/// # Safety
/// Arguments are borrowed ABI 3 values. Returned value is owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_item(
    collection: *const Value,
    i: *const Value,
    line: u32,
) -> *const Value {
    let i = index(value(i), line);
    match &value(collection).data {
        Data::List(v) => Arc::into_raw(
            v.get(i)
                .unwrap_or_else(|| fail(line, "list index out of bounds"))
                .clone(),
        ),
        Data::Text(s) => put(
            Data::Text(
                s.chars()
                    .nth(i)
                    .unwrap_or_else(|| fail(line, "text index out of bounds"))
                    .to_string(),
            ),
            line,
        ),
        _ => fail(line, "item requires a list or text"),
    }
}
/// # Safety
/// Arguments are borrowed ABI 3 values. Returned collection is an owned value copy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_set_item(
    collection: *const Value,
    i: *const Value,
    v: *const Value,
    line: u32,
) -> *const Value {
    let i = index(value(i), line);
    let Data::List(items) = &value(collection).data else {
        fail(line, "indexed assignment requires a list")
    };
    if i >= items.len() {
        fail(line, "list index out of bounds");
    }
    let mut copy = items.clone();
    copy[i] = owned(v);
    put(Data::List(copy), line)
}
/// # Safety
/// `p` is a borrowed ABI 3 value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_print(p: *const Value, line: u32) {
    let mut out = io::stdout().lock();
    if writeln!(out, "{}", render(value(p), false))
        .and_then(|_| out.flush())
        .is_err()
    {
        fail(line, "cannot write standard output");
    }
}
/// # Safety
/// `args` contains `count` borrowed handles, or is null when count is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_builtin(
    code: u32,
    args: *const *const Value,
    count: u64,
    line: u32,
) -> *const Value {
    let builtin = Builtin::from_code(code).unwrap_or_else(|| fail(line, "unknown runtime builtin"));
    if count as usize != builtin.arity() {
        fail(line, "builtin argument count mismatch");
    }
    let a = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(args, count as usize) }
    };
    let v = |i: usize| value(a[i]);
    let result = match builtin {
        Builtin::Success => Data::Outcome(true, owned(a[0])),
        Builtin::Failure => {
            if !matches!(v(0).data, Data::Error(..)) {
                fail(line, "failure requires an error value");
            }
            Data::Outcome(false, owned(a[0]))
        }
        Builtin::Succeeded | Builtin::Unwrap => {
            let Data::Outcome(ok, value) = &v(0).data else {
                fail(line, "expected a result value")
            };
            if builtin == Builtin::Unwrap {
                return Arc::into_raw(value.clone());
            }
            Data::Boolean(*ok)
        }
        Builtin::Error => Data::Error(text(v(0), line).into(), text(v(1), line).into()),
        Builtin::ErrorCode | Builtin::ErrorMessage => {
            let Data::Error(code, message) = &v(0).data else {
                fail(line, "expected an error value")
            };
            Data::Text(
                if builtin == Builtin::ErrorCode {
                    code
                } else {
                    message
                }
                .clone(),
            )
        }
        Builtin::ReadResult => match read_text(text(v(0), line)) {
            Ok(text) => Data::Outcome(true, make(Data::Text(text), line)),
            Err(error) => Data::Outcome(false, make(Data::Error("ReadError".into(), error), line)),
        },
        Builtin::WriteResult => match write_text(text(v(0), line), text(v(1), line)) {
            Ok(()) => Data::Outcome(true, make(Data::Nothing, line)),
            Err(error) => Data::Outcome(
                false,
                make(Data::Error("WriteError".into(), error.to_string()), line),
            ),
        },
        Builtin::NumberResult => {
            let number = match &v(0).data {
                Data::Number(n) => Some(n.clone()),
                Data::Text(s) => decimal(s.trim()),
                _ => None,
            };
            match number {
                Some(n) => Data::Outcome(true, make(Data::Number(n), line)),
                None => Data::Outcome(
                    false,
                    make(
                        Data::Error(
                            "NumberError".into(),
                            "expected numeric text or a number".into(),
                        ),
                        line,
                    ),
                ),
            }
        }
        Builtin::Record => {
            let name = text(v(0), line).to_owned();
            let (Data::List(names), Data::List(values)) = (&v(1).data, &v(2).data) else {
                fail(line, "invalid record layout")
            };
            if names.len() != values.len() {
                fail(line, "record layout count mismatch");
            }
            Data::Record(
                name,
                names
                    .iter()
                    .zip(values)
                    .map(|(n, v)| (text(n, line).to_owned(), v.clone()))
                    .collect(),
            )
        }
        Builtin::Field | Builtin::ReplaceField => {
            let Data::Record(name, fields) = &v(0).data else {
                fail(line, "field access requires a record")
            };
            let key = text(v(1), line);
            let position = fields
                .iter()
                .position(|(k, _)| k == key)
                .unwrap_or_else(|| fail(line, format!("record has no field '{key}'")));
            if builtin == Builtin::Field {
                return Arc::into_raw(fields[position].1.clone());
            }
            let mut copy = fields.clone();
            copy[position].1 = owned(a[2]);
            Data::Record(name.clone(), copy)
        }
        Builtin::Input => {
            let mut bytes = Vec::new();
            let n = io::stdin()
                .lock()
                .take((MAX_BYTES + 1) as u64)
                .read_until(b'\n', &mut bytes)
                .unwrap_or_else(|e| fail(line, e));
            if n == 0 {
                fail(line, "end of input");
            }
            if n > MAX_BYTES {
                fail(line, "input exceeds 16 MiB");
            }
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
                if bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
            }
            Data::Text(
                String::from_utf8(bytes).unwrap_or_else(|_| fail(line, "input is not UTF-8")),
            )
        }
        Builtin::Integer | Builtin::Number => {
            let n = match &v(0).data {
                Data::Number(n) => n.clone(),
                Data::Text(s) => decimal(s.trim())
                    .unwrap_or_else(|| fail(line, "cannot convert text to a number")),
                _ => fail(line, "numeric conversion requires text or a number"),
            };
            if builtin == Builtin::Integer && !n.is_integer() {
                fail(line, "integer conversion requires an exact integer");
            }
            Data::Number(n)
        }
        Builtin::Text => Data::Text(render(v(0), false)),
        Builtin::Length => {
            Data::Number(BigRational::from_integer(BigInt::from(match &v(0).data {
                Data::List(l) => l.len(),
                Data::Text(s) => s.chars().count(),
                _ => fail(line, "length requires text or a list"),
            })))
        }
        Builtin::Append => {
            let Data::List(items) = &v(0).data else {
                fail(line, "append requires a list")
            };
            if items.len() >= MAX_ITEMS {
                fail(line, "collection size limit exceeded");
            }
            let mut result = items.clone();
            result.push(owned(a[1]));
            Data::List(result)
        }
        Builtin::Read => {
            let path = text(v(0), line);
            Data::Text(
                read_text(path).unwrap_or_else(|e| fail(line, format!("cannot read {path}: {e}"))),
            )
        }
        Builtin::Write => {
            let path = text(v(0), line);
            write_text(path, text(v(1), line))
                .unwrap_or_else(|e| fail(line, format!("cannot write {path}: {e}")));
            Data::Nothing
        }
        Builtin::Split => {
            let s = text(v(0), line);
            let separator = text(v(1), line);
            if separator.is_empty() {
                fail(line, "split separator cannot be empty");
            }
            let mut parts = Vec::new();
            for part in s.split(separator) {
                if parts.len() >= MAX_ITEMS {
                    fail(line, "collection size limit exceeded");
                }
                parts.push(make(Data::Text(part.into()), line));
            }
            Data::List(parts)
        }
        Builtin::Join => {
            let Data::List(items) = &v(0).data else {
                fail(line, "join requires a list")
            };
            let sep = text(v(1), line);
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                let s = text(item, line);
                let extra = if i > 0 { sep.len() } else { 0 };
                if out.len() + extra + s.len() > MAX_BYTES {
                    fail(line, "joined text exceeds 16 MiB");
                }
                if i > 0 {
                    out.push_str(sep);
                }
                out.push_str(s);
            }
            Data::Text(out)
        }
        Builtin::Range => Data::Range(integer(v(0), line), integer(v(1), line)),
        Builtin::Absolute => Data::Number(number(v(0), line).abs()),
        Builtin::Floor => Data::Number(number(v(0), line).floor()),
        Builtin::Contains => Data::Boolean(match &v(0).data {
            Data::Text(s) => s.contains(text(v(1), line)),
            Data::List(items) => items.iter().any(|i| i.as_ref() == v(1)),
            _ => fail(line, "contains requires text or a list"),
        }),
    };
    put(result, line)
}
#[unsafe(no_mangle)]
pub extern "C" fn hydrogen_enter(line: u32) {
    DEPTH.with(|depth| {
        if depth.get() >= 256 {
            fail(line, "function call nesting exceeds 256");
        }
        depth.set(depth.get() + 1);
    });
}
/// # Safety
/// `p` borrows an ABI 3 iterable. The returned iterator handle is owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_iterator(p: *const Value, line: u32) -> *const Value {
    let iterator: Box<dyn Iterator<Item = Arc<Value>> + Send> = match &value(p).data {
        Data::List(items) => Box::new(items.clone().into_iter()),
        Data::Text(text) => Box::new(TextIterator {
            text: text.clone(),
            offset: 0,
            line,
        }),
        Data::Range(start, end) => Box::new(NumericRange {
            next: start.clone(),
            end: end.clone(),
            line,
        }),
        _ => fail(line, "value does not implement iteration"),
    };
    put(Data::Iterator(Cursor(Mutex::new(iterator))), line)
}
/// # Safety
/// `p` borrows an iterator; `out` is writable handle storage with no owned prior value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydrogen_next(p: *const Value, out: *mut *const Value, line: u32) -> u32 {
    let Data::Iterator(cursor) = &value(p).data else {
        fail(line, "expected an iterator")
    };
    let next = cursor
        .0
        .lock()
        .unwrap_or_else(|_| fail(line, "iterator is unavailable"))
        .next();
    let present = next.is_some();
    unsafe {
        *out = next.map(Arc::into_raw).unwrap_or(std::ptr::null());
    }
    u32::from(present)
}
#[unsafe(no_mangle)]
pub extern "C" fn hydrogen_leave() {
    DEPTH.with(|depth| depth.set(depth.get() - 1));
}
#[unsafe(no_mangle)]
pub extern "C" fn hydrogen_exit(code: u32) -> ! {
    if LIVE.load(Ordering::Relaxed) != 0 {
        let _ = writeln!(
            io::stderr(),
            "internal runtime error: unreleased values at program exit"
        );
        std::process::exit(70);
    }
    std::process::exit(code as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_runtime_values() {
        assert_eq!(decimal("0.125").unwrap().to_string(), "1/8");
        assert!(decimal("1.2.3").is_none());
        assert!(decimal("abc").is_none());
    }
    #[test]
    fn primitive_ownership_and_lists() {
        unsafe {
            let a = hydrogen_number(b"17".as_ptr(), 2, 1);
            let b = hydrogen_number(b"5".as_ptr(), 1, 1);
            let sum = hydrogen_binary(0, a, b, 1);
            assert_eq!(render(value(sum), false), "22");
            let list = hydrogen_list([a, b].as_ptr(), 2, 1);
            let zero = hydrogen_number(b"0".as_ptr(), 1, 1);
            let updated = hydrogen_set_item(list, zero, sum, 1);
            assert_eq!(render(value(list), false), "[17, 5]");
            assert_eq!(render(value(updated), false), "[22, 5]");
            for p in [updated, zero, list, sum, a, b] {
                hydrogen_drop(p);
            }
        }
    }
}
