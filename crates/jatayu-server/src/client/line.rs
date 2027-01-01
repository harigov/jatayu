//! The HTTP client a connection sends on, replaced when what it is holding
//! open has died.
//!
//! A phone puts an app to sleep with its connection open, and by the time the
//! app is back the far end or a router between them has dropped it. The pool
//! inside `reqwest` cannot tell: it times idle connections on a clock that
//! stops with the device, and over HTTP/2 every request shares the one
//! connection. So the first request after waking fails at once, or, where
//! nothing says the connection is gone, every request waits out its whole
//! limit on it. A new client works straight away.
//!
//! Three things replace it:
//!
//! - **Silence**: nothing heard for longer than an event stream is ever quiet,
//!   by the wall clock ([`Line::http`]), or being told the app was asleep
//!   ([`Line::woke`]).
//! - **A request that broke before it was answered.**
//! - **A request still waiting while the same question, asked on a new
//!   connection, is answered** ([`Line::dead`]). Not a ping with a time limit:
//!   a slow network and a busy computer answer neither, and are left alone.
//!
//! A request that is safe to send twice is then sent once more, on the new
//! one; any other ends with [`dropped`], which asks for a look before trying
//! again. Replacing the client cuts nothing off: what is under way on the old
//! one goes on there.

use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use jatayu_service::error::{CommandError, CommandResult};

use super::{path, silent, transport};

/// How long a request waits before the connection it went out on is asked
/// whether it is there. Longer each time it is.
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 150 } else { 4000 });

/// How long that question is given.
const ANSWERS_WITHIN: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 4000 });

/// Woken again sooner than this, the client made for the last time will do.
const JUST_OPENED: Duration = Duration::from_secs(3);

/// A request with more than this in it may be slow for its own sake, and the
/// question about the connection would wait behind it.
const LIGHT_BYTES: usize = 256 * 1024;

type Make = Box<dyn Fn() -> CommandResult<reqwest::Client> + Send + Sync>;

pub(super) struct Line {
    base: String,
    /// A client like the first, with nothing open.
    make: Make,
    open: Mutex<Open>,
    /// One look for a better connection at a time.
    looking: tokio::sync::Mutex<()>,
}

/// The client in use.
#[derive(Clone)]
struct Open {
    http: reqwest::Client,
    /// Which one it is, counting from one: what a request that broke names to
    /// have it replaced, so that ten that broke together replace it once.
    turn: u64,
    opened: SystemTime,
    /// When anything last came back on it.
    heard: SystemTime,
}

impl Open {
    fn new(http: reqwest::Client, turn: u64) -> Self {
        let now = SystemTime::now();
        Self { http, turn, opened: now, heard: now }
    }
}

/// Which client an answer came on, kept in the answer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct On(u64);

/// Whether a request may reach the computer twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Twice {
    Yes,
    No,
}

impl Line {
    pub(super) fn new(
        http: reqwest::Client,
        base: String,
        make: impl Fn() -> CommandResult<reqwest::Client> + Send + Sync + 'static,
    ) -> Self {
        Self {
            base,
            make: Box::new(make),
            open: Mutex::new(Open::new(http, 1)),
            looking: tokio::sync::Mutex::default(),
        }
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The client to send on now.
    pub(super) fn http(&self) -> reqwest::Client {
        let mut open = self.open();
        if silent(open.heard, SystemTime::now()) {
            self.replace(&mut open, "nothing was heard on it for a while");
        }
        open.http.clone()
    }

    /// Something more came back on the client `on` names.
    pub(super) fn heard(&self, on: On) {
        let mut open = self.open();
        if open.turn == on.0 {
            open.heard = SystemTime::now();
        }
    }

    /// The app is in front again, after its connections may have died.
    pub(super) fn woke(&self) {
        let mut open = self.open();
        let age = SystemTime::now().duration_since(open.opened);
        if age.is_ok_and(|age| age < JUST_OPENED) {
            return;
        }
        self.replace(&mut open, "the app was asleep");
    }

    /// The client `on` names has stopped carrying anything.
    pub(super) fn lost(&self, on: On) {
        let mut open = self.open();
        if open.turn == on.0 {
            self.replace(&mut open, "it fell silent");
        }
    }

    fn replace(&self, open: &mut Open, why: &str) {
        match (self.make)() {
            Ok(http) => {
                tracing::debug!(why, "a new connection to the computer holding the vault");
                *open = Open::new(http, open.turn + 1);
            }
            Err(e) => tracing::warn!(error = %e, "no new connection could be made ready"),
        }
    }

    /// Send `request`, and once more on a new connection if the one it went
    /// out on turns out to be dead and it may be sent `twice`.
    pub(super) async fn send(
        &self,
        request: reqwest::RequestBuilder,
        twice: Twice,
    ) -> CommandResult<reqwest::Response> {
        let request = request.build().map_err(transport)?;
        let again = (twice == Twice::Yes).then(|| request.try_clone()).flatten();
        let light =
            request.body().is_none_or(|b| b.as_bytes().is_some_and(|b| b.len() <= LIGHT_BYTES));
        // The client in use, which may not be the one that built the request.
        let open = self.open().clone();
        let mut sending: Sending = Box::pin(open.http.execute(request));
        let sent = match light {
            true => self.answered(&open, &mut sending).await,
            false => Some(sending.as_mut().await),
        };
        match sent {
            Some(Err(e)) if broke(&e) => {
                tracing::info!(error = %e.without_url(), "the connection to the computer broke");
                self.lost(On(open.turn));
            }
            Some(sent) => return self.took(sent, open.turn),
            None if again.is_none() => {
                return self.took(self.last_word(&open, sending).await?, open.turn);
            }
            None => {}
        }
        let again = again.ok_or_else(dropped)?;
        let open = self.open().clone();
        self.took(open.http.execute(again).await, open.turn)
    }

    /// An answer, marked with the client it came on.
    fn took(
        &self,
        sent: reqwest::Result<reqwest::Response>,
        turn: u64,
    ) -> CommandResult<reqwest::Response> {
        let mut response = sent.map_err(transport)?;
        self.heard(On(turn));
        response.extensions_mut().insert(On(turn));
        Ok(response)
    }

    /// What came of a request that must not be sent twice, on a connection
    /// found dead once. It is given up only when the connection is found dead
    /// again: a crowded one looks the same for a moment.
    async fn last_word(
        &self,
        open: &Open,
        sending: Sending,
    ) -> CommandResult<reqwest::Result<reqwest::Response>> {
        let dead = async {
            loop {
                tokio::time::sleep(PATIENCE).await;
                if !self.answers(&open.http).await {
                    return;
                }
            }
        };
        tokio::select! {
            biased;
            sent = sending => Ok(sent),
            () = dead => Err(dropped()),
        }
    }

    /// What came of `sending`, or nothing once the connection it is on is
    /// known to be dead and another is in its place.
    async fn answered(
        &self,
        open: &Open,
        sending: &mut Sending,
    ) -> Option<reqwest::Result<reqwest::Response>> {
        let mut wait = PATIENCE;
        loop {
            let dead = async {
                tokio::time::sleep(wait).await;
                self.dead(open).await
            };
            tokio::select! {
                biased;
                sent = &mut *sending => return Some(sent),
                dead = dead => if dead { return None },
            }
            wait = wait.saturating_mul(2);
        }
    }

    /// Whether `open` is dead: it does not answer, and a new connection does,
    /// which is then the one in use.
    async fn dead(&self, open: &Open) -> bool {
        if self.answers(&open.http).await {
            return false;
        }
        let _one = self.looking.lock().await;
        if self.open().turn != open.turn {
            return true;
        }
        let Ok(http) = (self.make)() else { return false };
        if !self.answers(&http).await {
            return false;
        }
        let mut now = self.open();
        if now.turn == open.turn {
            tracing::info!("the connection to the computer was dead, and is open again");
            *now = Open::new(http, open.turn + 1);
        }
        true
    }

    /// Whether anything at all comes back on `http`.
    async fn answers(&self, http: &reqwest::Client) -> bool {
        let asked = http.get(format!("{}{}", self.base, path::HELLO)).send();
        tokio::time::timeout(ANSWERS_WITHIN, asked).await.is_ok_and(|answer| answer.is_ok())
    }
}

type Sending = Pin<Box<dyn Future<Output = reqwest::Result<reqwest::Response>> + Send>>;

/// Whether `error` is an open connection that gave way under a request, not
/// one that could not be opened or took too long.
pub(super) fn broke(error: &reqwest::Error) -> bool {
    error.is_request() && !error.is_connect() && !error.is_timeout()
}

/// Which client `response` came on, for what goes on arriving on it.
pub(super) fn on(response: &reqwest::Response) -> Option<On> {
    response.extensions().get().copied()
}

/// What is said of a request that may or may not have been done.
pub(super) fn dropped() -> CommandError {
    CommandError::new(
        "network",
        "The connection to the computer holding this vault dropped before it answered. Check \
         whether this went through, then try again.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::watch;

    /// How a connection ends.
    #[derive(Clone, Copy, PartialEq)]
    enum End {
        Open,
        /// Closed, as by the far end.
        Closed,
        /// Left open and carrying nothing, as by a router that forgot it.
        Silent,
    }

    /// A computer that answers over HTTP/2, and the network in front of it,
    /// which can end every connection open at the moment and take new ones.
    struct Computer {
        base: String,
        ends: watch::Sender<End>,
        /// How many questions arrived, other than who it is.
        asked: Arc<AtomicUsize>,
        /// How long it thinks about the first of those, and the others.
        thinks: watch::Sender<(Duration, Duration)>,
    }

    impl Computer {
        async fn new() -> Self {
            let asked = Arc::new(AtomicUsize::new(0));
            let (thinks, think) = watch::channel((Duration::ZERO, Duration::ZERO));
            let behind = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let there = behind.local_addr().unwrap();
            let counted = asked.clone();
            tokio::spawn(async move {
                loop {
                    let (stream, _) = behind.accept().await.unwrap();
                    let (asked, think) = (counted.clone(), think.clone());
                    let answer = move |request: hyper::Request<hyper::body::Incoming>| {
                        let (first, others) = *think.borrow();
                        let wait = match request.uri().path() {
                            path::HELLO => Duration::ZERO,
                            _ if asked.fetch_add(1, SeqCst) == 0 => first,
                            _ => others,
                        };
                        async move {
                            tokio::time::sleep(wait).await;
                            Ok::<_, Infallible>(hyper::Response::new(String::from("yes")))
                        }
                    };
                    tokio::spawn(async move {
                        let io = hyper_util::rt::TokioIo::new(stream);
                        let service = hyper::service::service_fn(answer);
                        let on = hyper_util::rt::TokioExecutor::new();
                        let server = hyper_util::server::conn::auto::Builder::new(on);
                        let _ = server.serve_connection(io, service).await;
                    });
                }
            });

            let road = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", road.local_addr().unwrap());
            let (ends, _) = watch::channel(End::Open);
            let ending = ends.clone();
            tokio::spawn(async move {
                loop {
                    let (mut near, _) = road.accept().await.unwrap();
                    let mut end = ending.subscribe();
                    tokio::spawn(async move {
                        let mut far = TcpStream::connect(there).await.unwrap();
                        tokio::select! {
                            _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
                            _ = end.changed() => {}
                        }
                        if *end.borrow() == End::Silent {
                            std::future::pending::<()>().await;
                        }
                    });
                }
            });
            Self { base, ends, asked, thinks }
        }

        fn line(&self) -> Line {
            let make = || Ok(reqwest::Client::builder().http2_prior_knowledge().build().unwrap());
            Line::new(make().unwrap(), self.base.clone(), make)
        }

        fn asks(&self, line: &Line) -> reqwest::RequestBuilder {
            line.http().post(format!("{}/ask", self.base)).body("?")
        }

        /// End every connection once `questions` have arrived.
        async fn end_after(&self, questions: usize, end: End) {
            while self.asked.load(SeqCst) < questions {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            self.ends.send(end).unwrap();
        }
    }

    const LONG: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn a_request_the_connection_broke_under_is_sent_again_only_when_it_may_be() {
        let computer = Computer::new().await;
        let line = computer.line();
        computer.thinks.send((LONG, Duration::ZERO)).unwrap();
        let (answer, ()) = tokio::join!(
            line.send(computer.asks(&line), Twice::Yes),
            computer.end_after(1, End::Closed),
        );
        assert_eq!(answer.unwrap().text().await.unwrap(), "yes");
        assert_eq!(computer.asked.load(SeqCst), 2);

        computer.thinks.send((LONG, LONG)).unwrap();
        let (answer, ()) = tokio::join!(
            line.send(computer.asks(&line), Twice::No),
            computer.end_after(3, End::Closed),
        );
        let refused = answer.unwrap_err();
        assert_eq!(refused.code, "network");
        assert!(refused.message.contains("Check whether this went through"), "{refused}");
        assert_eq!(computer.asked.load(SeqCst), 3);

        // And the next one finds a connection that works.
        computer.thinks.send((Duration::ZERO, Duration::ZERO)).unwrap();
        assert!(line.send(computer.asks(&line), Twice::No).await.is_ok());
    }

    #[tokio::test]
    async fn a_connection_that_went_silent_is_found_out_and_replaced() {
        let computer = Computer::new().await;
        let line = computer.line();
        assert!(line.send(computer.asks(&line), Twice::No).await.is_ok());

        computer.ends.send(End::Silent).unwrap();
        let answer = tokio::time::timeout(LONG / 6, line.send(computer.asks(&line), Twice::Yes));
        assert!(answer.await.expect("answered without waiting it out").is_ok());
        assert_eq!(line.open().turn, 2);

        computer.ends.send(End::Silent).unwrap();
        let answer = tokio::time::timeout(LONG / 6, line.send(computer.asks(&line), Twice::No));
        let refused = answer.await.expect("given up without waiting it out").unwrap_err();
        assert!(refused.message.contains("Check whether this went through"), "{refused}");
        assert!(line.send(computer.asks(&line), Twice::No).await.is_ok());
    }

    #[tokio::test]
    async fn a_computer_taking_its_time_is_waited_for() {
        let computer = Computer::new().await;
        let line = computer.line();
        let slow = PATIENCE * 6;
        computer.thinks.send((slow, slow)).unwrap();
        for (n, twice) in [Twice::Yes, Twice::No].into_iter().enumerate() {
            assert!(line.send(computer.asks(&line), twice).await.is_ok());
            assert_eq!(computer.asked.load(SeqCst), n + 1);
        }
        assert_eq!(line.open().turn, 1);
    }

    #[tokio::test]
    async fn waking_and_a_long_silence_each_open_a_new_connection() {
        let computer = Computer::new().await;
        let line = computer.line();
        line.woke();
        assert_eq!(line.open().turn, 1, "it was made a moment ago");
        line.open().opened -= JUST_OPENED * 2;
        line.woke();
        line.woke();
        assert_eq!(line.open().turn, 2);

        let answer = line.send(computer.asks(&line), Twice::No).await.unwrap();
        let on = on(&answer).unwrap();
        line.open().heard -= crate::wire::STREAM_SILENCE * 2;
        line.heard(on);
        line.http();
        assert_eq!(line.open().turn, 2, "something was still arriving on it");
        line.open().heard -= crate::wire::STREAM_SILENCE * 2;
        line.http();
        assert_eq!(line.open().turn, 3);
        line.lost(on);
        assert_eq!(line.open().turn, 3, "that one is gone already");
    }
}
