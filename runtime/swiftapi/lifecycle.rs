//! Immutable dependency graph with separate caches and reverse cleanup for each scope.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Callback {
    Sync(Handler),
    Async(AsyncHandler),
}
impl PartialEq for Callback {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Sync(a), Self::Sync(b)) => std::ptr::fn_addr_eq(a, b),
            (Self::Async(a), Self::Async(b)) => std::ptr::fn_addr_eq(a, b),
            _ => false,
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_callback_v1(f: Handler) -> *const Value {
    put(Data::Callback(Callback::Sync(f)), 0)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_swift_callback_async_v1(f: AsyncHandler) -> *const Value {
    put(Data::Callback(Callback::Async(f)), 0)
}
impl Callback {
    pub fn call(self, input: &Arc<Value>) -> Arc<Value> {
        // SAFETY: compiler checks unary arity and the input outlives this synchronous call.
        let Self::Sync(handler) = self else {
            return make(
                Data::Error("ASYNC".into(), "synchronous callback required".into()),
                0,
            );
        };
        let raw = unsafe { handler(Arc::as_ptr(input)) };
        if raw.is_null() {
            make(Data::Nothing, 0)
        } else {
            unsafe { Arc::from_raw(raw) }
        }
    }
    fn from(v: &Value) -> Result<Option<Self>, String> {
        match v.data {
            Data::Callback(f) => Ok(Some(f)),
            Data::Nothing => Ok(None),
            _ => Err("expected callback or nothing".into()),
        }
    }
}
pub(super) fn names(v: &Value) -> Result<Vec<String>, String> {
    let Data::List(values) = &v.data else {
        return Err("expected a list of service names".into());
    };
    values
        .iter()
        .map(|v| match &v.data {
            Data::Text(name) if !name.is_empty() => Ok(name.clone()),
            _ => Err("service names must be nonempty text".into()),
        })
        .collect()
}
pub(super) type Layer = (Option<Callback>, Option<Callback>);
pub(super) fn layer(v: &Value) -> Result<Layer, String> {
    if let Data::Record(n, f) = &v.data
        && n == "!swift:Middleware"
    {
        return Ok((Callback::from(&f[0].1)?, Callback::from(&f[1].1)?));
    }
    Err("Layer expects Middleware".into())
}
struct Service {
    scope: String,
    needs: Vec<String>,
    factory: Callback,
    release: Option<Callback>,
}
const MAX_RESOLUTIONS: usize = 1024;

pub(super) struct Cache {
    remaining: usize,
    values: HashMap<String, Arc<Value>>,
    cleanup: Vec<(Option<Callback>, Arc<Value>)>,
}
impl Default for Cache {
    fn default() -> Self {
        Self {
            remaining: MAX_RESOLUTIONS,
            values: HashMap::new(),
            cleanup: Vec::new(),
        }
    }
}

impl Cache {
    pub async fn clear(&mut self, exec: &scheduler::Execution) {
        self.values.clear();
        while let Some((release, v)) = self.cleanup.pop() {
            if let Some(f) = release {
                cleanup_callback(exec, f, v).await;
            }
        }
    }
}
async fn cleanup_callback(exec: &scheduler::Execution, callback: Callback, input: Arc<Value>) {
    let failure = match exec.invoke(callback, input).await {
        Ok(value) => Pipeline::failure(&value),
        Err(reason) => Some(reason),
    };
    if let Some(reason) = failure {
        eprintln!("SwiftAPI cleanup failed: {reason}");
    }
}

#[derive(Default)]
pub(super) struct Pipeline {
    services: std::collections::BTreeMap<String, Service>,
    application: Cache,
    hooks: Vec<(Option<Callback>, Option<Callback>)>,
    layers: Vec<Layer>,
}
impl Pipeline {
    fn failure(value: &Value) -> Option<String> {
        let Data::Record(kind, fields) = &value.data else {
            return None;
        };
        if kind == "!swift:Failure" {
            return Some(
                as_text(&fields[0].1)
                    .unwrap_or("failure message must be text")
                    .to_owned(),
            );
        }
        None
    }
    pub fn register(&mut self, item: &Value) -> Result<bool, String> {
        let Data::Record(kind, f) = &item.data else {
            return Ok(false);
        };
        match kind.as_str() {
            "!swift:Service" => {
                let key = as_text(&f[0].1)?;
                let scope = as_text(&f[1].1)?;
                if key.is_empty() || self.services.contains_key(key) {
                    return Err(format!("empty or duplicate service '{key}'"));
                }
                if !matches!(scope, "application" | "request" | "transient") {
                    return Err(format!("invalid scope '{scope}'"));
                }
                self.services.insert(
                    key.into(),
                    Service {
                        scope: scope.into(),
                        needs: names(&f[2].1)?,
                        factory: Callback::from(&f[3].1)?.ok_or("missing factory")?,
                        release: Callback::from(&f[4].1)?,
                    },
                );
            }
            "!swift:Override" => {
                let key = as_text(&f[0].1)?;
                let service = self
                    .services
                    .get_mut(key)
                    .ok_or_else(|| format!("declare service '{key}' before its override"))?;
                service.factory = Callback::from(&f[1].1)?.ok_or("override requires a callback")?;
                service.release = Callback::from(&f[2].1)?;
            }
            "!swift:Lifecycle" => self
                .hooks
                .push((Callback::from(&f[0].1)?, Callback::from(&f[1].1)?)),
            "!swift:Middleware" => self
                .layers
                .push((Callback::from(&f[0].1)?, Callback::from(&f[1].1)?)),
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn check<'a>(
        &'a self,
        key: &'a str,
        stack: &mut Vec<&'a str>,
        done: &mut HashMap<&'a str, usize>,
    ) -> Result<usize, String> {
        if stack.contains(&key) {
            return Err(format!("circular dependency through '{key}'"));
        }
        if stack.len() >= 32 {
            return Err("dependency depth exceeds 32".into());
        }
        if let Some(&depth) = done.get(key) {
            if depth + stack.len() > 32 {
                return Err("dependency depth exceeds 32".into());
            }
            return Ok(depth);
        }
        let service = self
            .services
            .get(key)
            .ok_or_else(|| format!("unknown service '{key}'"))?;
        stack.push(key);
        let mut depth = 1;
        for dep in &service.needs {
            depth = depth.max(1 + self.check(dep, stack, done)?);
            if service.scope == "application" && self.services[dep].scope != "application" {
                return Err(format!("application service '{key}' cannot retain '{dep}'"));
            }
        }
        stack.pop();
        done.insert(key, depth);
        Ok(depth)
    }
    async fn resolve(
        &self,
        key: &str,
        context: &Arc<Value>,
        cache: &mut Cache,
        exec: &scheduler::Execution,
    ) -> Result<Arc<Value>, String> {
        cache.remaining = cache
            .remaining
            .checked_sub(1)
            .ok_or("dependency resolution limit exceeded")?;
        if let Some(v) = self
            .application
            .values
            .get(key)
            .or_else(|| cache.values.get(key))
        {
            return Ok(v.clone());
        }
        let service = &self.services[key];
        let input = Box::pin(self.with_services(&service.needs, context, cache, exec)).await?;
        let result = exec.invoke(service.factory, input).await?;
        if let Some(reason) = Self::failure(&result) {
            return Err(format!("service '{key}' failed to initialize: {reason}"));
        }
        if service.scope != "transient" {
            cache.values.insert(key.to_owned(), result.clone());
        }
        cache.cleanup.push((service.release, result.clone()));
        Ok(result)
    }
    async fn with_services(
        &self,
        names: &[String],
        context: &Arc<Value>,
        cache: &mut Cache,
        exec: &scheduler::Execution,
    ) -> Result<Arc<Value>, String> {
        let mut deps = Vec::new();
        for key in names {
            deps.push((key.clone(), self.resolve(key, context, cache, exec).await?));
        }
        let Data::Record(name, fields) = &context.data else {
            unreachable!()
        };
        let mut fields = fields.clone();
        fields.push((
            "services".into(),
            make(Data::Record("Services".into(), deps), 0),
        ));
        Ok(make(Data::Record(name.clone(), fields), 0))
    }
    pub fn validate(&self, routes: &[Route]) -> Result<(), String> {
        let mut done = HashMap::new();
        for name in self
            .services
            .keys()
            .chain(routes.iter().flat_map(|r| &r.contract.needs))
        {
            self.check(name, &mut vec![], &mut done)?;
        }
        Ok(())
    }
    pub async fn start(
        &mut self,
        state: Arc<Value>,
        exec: &scheduler::Execution,
    ) -> Result<Arc<Value>, String> {
        let mut cache = Cache::default();
        let context = make(
            Data::Record("Application".into(), vec![("state".into(), state)]),
            0,
        );
        let names = self
            .services
            .iter()
            .filter(|(_, s)| s.scope == "application")
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        let input = match self.with_services(&names, &context, &mut cache, exec).await {
            Ok(input) => input,
            Err(reason) => {
                cache.clear(exec).await;
                return Err(reason);
            }
        };
        self.application = cache;
        for (index, (start, _)) in self.hooks.iter().enumerate() {
            if let Some(f) = start {
                let failure = match exec.invoke(*f, input.clone()).await {
                    Ok(result) => Self::failure(&result),
                    Err(reason) => Some(reason),
                };
                if let Some(reason) = failure {
                    for (_, stop) in self.hooks[..index].iter().rev() {
                        if let Some(stop) = stop {
                            cleanup_callback(exec, *stop, input.clone()).await;
                        }
                    }
                    self.application.clear(exec).await;
                    return Err(format!("startup handler failed: {reason}"));
                }
            }
        }
        Ok(input)
    }
    pub async fn stop(&mut self, context: Arc<Value>, exec: &scheduler::Execution) {
        for (_, stop) in self.hooks.iter().rev() {
            if let Some(f) = stop {
                cleanup_callback(exec, *f, context.clone()).await;
            }
        }
        drop(context);
        self.application.clear(exec).await
    }
    pub async fn dispatch(
        &self,
        handler: Callback,
        request: Arc<Value>,
        contract: Contract,
        exec: &scheduler::Execution,
        cache: &mut Cache,
    ) -> Result<Response, String> {
        let input = self
            .with_services(&contract.needs, &request, cache, exec)
            .await?;
        let mut entered = 0;
        let mut result = None;
        for (before, _) in self.layers.iter().chain(&contract.layers) {
            entered += 1;
            if let Some(f) = before {
                let value = exec.invoke(*f, input.clone()).await?;
                if !matches!(value.data, Data::Nothing) {
                    result = Some(value);
                    break;
                }
            }
        }
        let early = result.is_some();
        let mut output = match result {
            Some(value) => value,
            None => exec.invoke(handler, input).await?,
        };
        for (_, after) in contract
            .layers
            .iter()
            .rev()
            .chain(self.layers.iter().rev())
            .skip(self.layers.len() + contract.layers.len() - entered)
        {
            if let Some(f) = after {
                output = exec.invoke(*f, output).await?;
            }
        }
        exec.blocking(move || {
            if early {
                model::response(&output)
            } else {
                contract.respond(&output)
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    static CREATED: AtomicUsize = AtomicUsize::new(0);
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn unused(_: *const Value) -> *const Value {
        std::ptr::null()
    }
    unsafe extern "C" fn factory(_: *const Value) -> *const Value {
        CREATED.fetch_add(1, Ordering::Relaxed);
        put(Data::Boolean(true), 0)
    }
    unsafe extern "C" fn reject(_: *const Value) -> *const Value {
        put(
            Data::Record(
                "!swift:Failure".into(),
                vec![("message".into(), string("unavailable"))],
            ),
            0,
        )
    }
    unsafe extern "C" fn release(_: *const Value) -> *const Value {
        RELEASED.fetch_add(1, Ordering::Relaxed);
        std::ptr::null()
    }
    unsafe extern "C" fn rollback_factory(_: *const Value) -> *const Value {
        put(Data::Boolean(true), 0)
    }
    #[test]
    fn cached_dependencies_still_count_toward_depth_limit() {
        let mut pipeline = Pipeline::default();
        for index in 0..33 {
            pipeline.services.insert(
                format!("service{index:02}"),
                Service {
                    scope: "request".into(),
                    needs: if index == 0 {
                        vec![]
                    } else {
                        vec![format!("service{:02}", index - 1)]
                    },
                    factory: Callback::Sync(unused),
                    release: None,
                },
            );
        }
        assert!(pipeline.validate(&[]).unwrap_err().contains("depth"));
    }

    #[tokio::test]
    async fn transient_expansion_is_bounded_even_for_a_shallow_graph() {
        let exec = &scheduler::Execution::cleanup();
        let mut pipeline = Pipeline::default();
        for index in 0..12 {
            pipeline.services.insert(
                index.to_string(),
                Service {
                    scope: "transient".into(),
                    needs: if index == 0 {
                        vec![]
                    } else {
                        vec![(index - 1).to_string(); 2]
                    },
                    factory: Callback::Sync(unused),
                    release: None,
                },
            );
        }
        let mut cache = Cache::default();
        let request = make(Data::Record("Request".into(), vec![]), 0);
        assert!(
            pipeline
                .resolve("11", &request, &mut cache, exec)
                .await
                .unwrap_err()
                .contains("limit")
        );
        cache.clear(exec).await;
        assert!(cache.cleanup.is_empty());
    }

    #[tokio::test]
    async fn failed_start_releases_initialized_dependencies() {
        let exec = &scheduler::Execution::cleanup();
        RELEASED.store(0, Ordering::Relaxed);
        let mut pipeline = Pipeline::default();
        pipeline.services.insert(
            "first".into(),
            Service {
                scope: "application".into(),
                needs: vec![],
                factory: Callback::Sync(rollback_factory),
                release: Some(Callback::Sync(release)),
            },
        );
        pipeline.services.insert(
            "second".into(),
            Service {
                scope: "application".into(),
                needs: vec!["first".into()],
                factory: Callback::Sync(reject),
                release: None,
            },
        );
        let error = pipeline.start(string("state"), exec).await.unwrap_err();
        assert!(error.contains("second") && error.contains("unavailable"));
        assert_eq!(RELEASED.load(Ordering::Relaxed), 1);
        assert!(pipeline.application.values.is_empty());
    }
    #[tokio::test]
    async fn replacing_factory_preserves_transient_scope() {
        let exec = &scheduler::Execution::cleanup();
        let mut pipeline = Pipeline::default();
        pipeline.services.insert(
            "test".into(),
            Service {
                scope: "transient".into(),
                needs: vec![],
                factory: Callback::Sync(unused),
                release: None,
            },
        );
        let replace = make(
            Data::Record(
                "!swift:Override".into(),
                vec![
                    ("name".into(), string("test")),
                    (
                        "factory".into(),
                        make(Data::Callback(Callback::Sync(factory)), 0),
                    ),
                    ("release".into(), make(Data::Nothing, 0)),
                ],
            ),
            0,
        );
        assert!(pipeline.register(&replace).unwrap());
        let mut cache = Cache::default();
        let request = make(Data::Record("Request".into(), vec![]), 0);
        for _ in 0..2 {
            assert!(matches!(
                pipeline
                    .resolve("test", &request, &mut cache, exec)
                    .await
                    .unwrap()
                    .data,
                Data::Boolean(true)
            ))
        }
        assert_eq!(CREATED.load(Ordering::Relaxed), 2);
        cache.clear(exec).await;
    }
}
