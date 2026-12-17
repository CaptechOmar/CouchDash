//! Background work: a small pool for API calls and another for image downloads, so posters
//! never hold up a button press. Results come back once per frame.
use crate::core::http::Transport;
use crate::domain::api::ApiResult;
#[cfg(not(target_os = "emscripten"))]
use std::sync::Mutex;
use std::{
    any::Any,
    collections::HashMap,
    marker::PhantomData,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

type Output = Box<dyn Any + Send>;
type Work = Box<dyn FnOnce(&dyn Transport) -> Output + Send>;

pub struct Ticket<T> {
    id: u64,
    _type: PhantomData<fn() -> T>,
}

impl<T> std::fmt::Debug for Ticket<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ticket({})", self.id)
    }
}

/// The browser demo has no threads (WebAssembly threads need extra server headers, and std
/// is built without them): queued work runs on the main thread inside `poll`, a slice per
/// frame, so screens still show their loading states.
#[cfg(target_os = "emscripten")]
struct Inline {
    work: Receiver<(u64, Work)>,
    transport: Arc<dyn Transport>,
    out: Sender<(u64, Output)>,
}

pub struct Jobs {
    #[cfg(target_os = "emscripten")]
    inline: Inline,
    api: Sender<(u64, Work)>,
    images: Sender<(u64, Work)>,
    results: Receiver<(u64, Output)>,
    next: u64,
    done: HashMap<u64, Output>,
    /// Fire-and-forget actions: the message to show when they succeed.
    actions: HashMap<u64, String>,
    /// Bumped whenever an action succeeds, so screens know to reload.
    pub epoch: u64,
    pub toasts: Vec<String>,
    outstanding: usize,
}

#[cfg(not(target_os = "emscripten"))]
fn pool(
    threads: usize,
    transport: Arc<dyn Transport>,
    out: Sender<(u64, Output)>,
) -> Sender<(u64, Work)> {
    let (tx, rx) = channel::<(u64, Work)>();
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..threads {
        let rx = rx.clone();
        let out = out.clone();
        let transport = transport.clone();
        std::thread::spawn(move || {
            loop {
                let job = rx.lock().map(|r| r.recv());
                let Ok(Ok((id, work))) = job else { return };
                let output = work(transport.as_ref());
                if out.send((id, output)).is_err() {
                    return;
                }
            }
        });
    }
    tx
}

impl Jobs {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        let (out, results) = channel();
        #[cfg(not(target_os = "emscripten"))]
        let (api, images) = (
            pool(4, transport.clone(), out.clone()),
            pool(4, transport, out),
        );
        #[cfg(target_os = "emscripten")]
        let (api, images, inline) = {
            let (tx, work) = channel();
            (
                tx.clone(),
                tx,
                Inline {
                    work,
                    transport,
                    out,
                },
            )
        };
        Self {
            #[cfg(target_os = "emscripten")]
            inline,
            api,
            images,
            results,
            next: 1,
            done: HashMap::new(),
            actions: HashMap::new(),
            epoch: 0,
            toasts: Vec::new(),
            outstanding: 0,
        }
    }

    fn submit<T: Send + 'static>(
        &mut self,
        image: bool,
        f: impl FnOnce(&dyn Transport) -> T + Send + 'static,
    ) -> Ticket<T> {
        let id = self.next;
        self.next += 1;
        self.outstanding += 1;
        let work: Work = Box::new(move |t| Box::new(f(t)) as Output);
        let queue = if image { &self.images } else { &self.api };
        let _ = queue.send((id, work));
        Ticket {
            id,
            _type: PhantomData,
        }
    }

    pub fn spawn<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&dyn Transport) -> T + Send + 'static,
    ) -> Ticket<T> {
        self.submit(false, f)
    }

    pub fn spawn_image<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&dyn Transport) -> T + Send + 'static,
    ) -> Ticket<T> {
        self.submit(true, f)
    }

    /// Runs a change on the server, then shows `done` (or the error) as a toast and bumps
    /// `epoch` so visible screens refresh.
    pub fn action(
        &mut self,
        done: impl Into<String>,
        f: impl FnOnce(&dyn Transport) -> ApiResult<()> + Send + 'static,
    ) {
        let ticket = self.submit(false, f);
        self.actions.insert(ticket.id, done.into());
    }

    /// Runs queued work for up to ~10 ms (at least one job), browser demo only.
    #[cfg(target_os = "emscripten")]
    fn run_inline(&mut self) {
        let start = std::time::Instant::now();
        while let Ok((id, work)) = self.inline.work.try_recv() {
            let output = work(self.inline.transport.as_ref());
            let _ = self.inline.out.send((id, output));
            if start.elapsed() > std::time::Duration::from_millis(10) {
                break;
            }
        }
    }

    pub fn poll(&mut self) {
        #[cfg(target_os = "emscripten")]
        self.run_inline();
        while let Ok((id, output)) = self.results.try_recv() {
            self.outstanding -= 1;
            if let Some(message) = self.actions.remove(&id) {
                match output.downcast::<ApiResult<()>>().map(|r| *r) {
                    Ok(Ok(())) => {
                        self.toasts.push(message);
                        self.epoch += 1;
                    }
                    Ok(Err(error)) => self.toasts.push(error),
                    Err(_) => {}
                }
            } else {
                self.done.insert(id, output);
            }
        }
    }

    pub fn take<T: 'static>(&mut self, ticket: &Ticket<T>) -> Option<T> {
        let output = self.done.remove(&ticket.id)?;
        output.downcast::<T>().ok().map(|b| *b)
    }

    /// Waits for every queued job (tests only).
    #[cfg(test)]
    pub fn wait_all(&mut self) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if let Ok((id, output)) = self
                .results
                .recv_timeout(std::time::Duration::from_millis(20))
            {
                self.outstanding -= 1;
                if let Some(message) = self.actions.remove(&id) {
                    match output.downcast::<ApiResult<()>>().map(|r| *r) {
                        Ok(Ok(())) => {
                            self.toasts.push(message);
                            self.epoch += 1;
                        }
                        Ok(Err(error)) => self.toasts.push(error),
                        Err(_) => {}
                    }
                } else {
                    self.done.insert(id, output);
                }
            } else if self.outstanding == 0 {
                return;
            }
        }
    }
}

/// Data loaded in the background that keeps showing the last good result while it refreshes.
pub struct Loader<T> {
    pub data: Option<T>,
    pub error: Option<String>,
    pending: Option<Ticket<ApiResult<T>>>,
    loaded_epoch: u64,
    last_request: f64,
}

impl<T> Default for Loader<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            pending: None,
            loaded_epoch: 0,
            last_request: f64::NEG_INFINITY,
        }
    }
}

impl<T: Send + 'static> Loader<T> {
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn request(
        &mut self,
        jobs: &mut Jobs,
        now: f64,
        f: impl FnOnce(&dyn Transport) -> ApiResult<T> + Send + 'static,
    ) {
        self.pending = Some(jobs.spawn(f));
        self.loaded_epoch = jobs.epoch;
        self.last_request = now;
    }

    /// True when nothing is in flight and the data is older than `every` seconds, or a
    /// change was made on the server since it was loaded.
    pub fn due(&self, jobs: &Jobs, now: f64, every: f64) -> bool {
        self.pending.is_none()
            && (now - self.last_request >= every || jobs.epoch != self.loaded_epoch)
    }

    /// Picks up a finished request. Returns true when new data arrived.
    pub fn poll(&mut self, jobs: &mut Jobs) -> bool {
        let Some(ticket) = &self.pending else {
            return false;
        };
        match jobs.take(ticket) {
            Some(Ok(data)) => {
                self.pending = None;
                self.data = Some(data);
                self.error = None;
                true
            }
            Some(Err(error)) => {
                self.pending = None;
                self.error = Some(error);
                false
            }
            None => false,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::Method;
    use crate::domain::api::fake::{Fake, config};
    use crate::domain::sabnzbd;

    #[test]
    fn jobs_run_on_the_pool_and_actions_bump_the_epoch() {
        let fake = Fake::new()
            .on(Method::Get, "/api?mode=pause", 200, r#"{"status":true}"#)
            .on(
                Method::Get,
                "/api?mode=queue",
                200,
                r#"{"queue":{"slots":[]}}"#,
            );
        let mut jobs = Jobs::new(Arc::new(fake));
        let mut loader = Loader::default();
        loader.request(&mut jobs, 0., |t| sabnzbd::queue(t, &config()));
        jobs.action("Paused", |t| {
            sabnzbd::run(t, &config(), &sabnzbd::Action::PauseAll)
        });
        jobs.wait_all();
        assert!(loader.poll(&mut jobs));
        assert!(loader.data.is_some());
        assert_eq!(jobs.toasts, ["Paused"]);
        assert_eq!(jobs.epoch, 1);
        assert!(loader.due(&jobs, 1., 60.), "a change reloads early");
    }
}
