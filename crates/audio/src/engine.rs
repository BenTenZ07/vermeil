//! The playback engine. One thread decodes ahead into a ring buffer, follows
//! the queue, and joins compatible tracks without a gap.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::Mutex;
use rtrb::{Producer, RingBuffer};
use serde::Serialize;

use crate::output::{Backend, Stream, StreamSpec};
use crate::queue::Queue;
use crate::source::Source;
use crate::types::*;

/// Decoded audio kept ready ahead of the device.
const AHEAD_SECS: f64 = 3.0;
/// A paused exclusive stream is released after this, so other apps can play.
const RELEASE_AFTER: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Event {
    State(PlayerState),
    #[serde(rename_all = "camelCase")]
    Position { seconds: f64, duration: f64 },
    QueueChanged,
    /// A track was left after being heard for `seconds`.
    #[serde(rename_all = "camelCase")]
    Heard { track_id: i64, seconds: f64, duration: f64 },
    #[serde(rename_all = "camelCase")]
    Error { message: String, track_id: Option<i64> },
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub track_id: Option<i64>,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub path: Option<SignalPath>,
    pub underruns: u64,
}

enum Cmd {
    PlayCurrent { at: f64, paused: bool },
    Resume,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek(f64),
    QueueEdited,
    Gain,
    Output(OutputConfig),
    Stop,
}

struct Shared {
    queue: Mutex<Queue>,
    state: Mutex<PlayerState>,
    /// Linear gain, 1.0 = untouched.
    gain: Mutex<f32>,
}

type Resolve = Box<dyn Fn(i64) -> Option<PathBuf> + Send>;
type Emit = Box<dyn Fn(Event) + Send>;

/// Handle used by the application. Cheap calls, all work happens elsewhere.
pub struct Player {
    tx: Sender<Cmd>,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Player {
    fn drop(&mut self) {
        // Closing the channel ends the engine; wait so the device is free.
        self.tx = unbounded().0;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Player {
    pub fn new(backend: Box<dyn Backend>, cfg: OutputConfig, resolve: Resolve, emit: Emit) -> Self {
        let (tx, rx) = unbounded();
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            state: Mutex::new(PlayerState::default()),
            gain: Mutex::new(1.0),
        });
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("vermeil-engine".into())
            .spawn(move || {
                Engine {
                    backend,
                    cfg,
                    resolve,
                    emit,
                    rx,
                    shared: sh,
                    active: None,
                    resume_at: 0.0,
                    want_play: false,
                    paused_since: None,
                    failures: 0,
                    last_tick: Instant::now(),
                    last_default_check: Instant::now(),
                }
                .run()
            })
            .expect("spawn engine");
        Self { tx, shared, thread: Some(thread) }
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn state(&self) -> PlayerState {
        self.shared.state.lock().clone()
    }

    pub fn queue<T>(&self, f: impl FnOnce(&Queue) -> T) -> T {
        f(&self.shared.queue.lock())
    }

    /// Edits the queue without interrupting what's playing.
    pub fn edit_queue<T>(&self, f: impl FnOnce(&mut Queue) -> T) -> T {
        let r = f(&mut self.shared.queue.lock());
        self.send(Cmd::QueueEdited);
        r
    }

    /// Changes the queue and starts whatever is current afterwards.
    pub fn play_with(&self, f: impl FnOnce(&mut Queue)) {
        f(&mut self.shared.queue.lock());
        self.send(Cmd::PlayCurrent { at: 0.0, paused: false });
    }

    /// Restores a saved session, paused.
    pub fn restore(&self, queue: Queue, at: f64) {
        *self.shared.queue.lock() = queue;
        self.send(Cmd::PlayCurrent { at, paused: true });
    }

    pub fn resume(&self) {
        self.send(Cmd::Resume)
    }
    pub fn pause(&self) {
        self.send(Cmd::Pause)
    }
    pub fn toggle(&self) {
        self.send(Cmd::Toggle)
    }
    pub fn next(&self) {
        self.send(Cmd::Next)
    }
    pub fn previous(&self) {
        self.send(Cmd::Previous)
    }
    pub fn stop(&self) {
        self.send(Cmd::Stop)
    }
    pub fn seek(&self, seconds: f64) {
        self.send(Cmd::Seek(seconds))
    }
    pub fn set_output(&self, cfg: OutputConfig) {
        self.send(Cmd::Output(cfg))
    }
    pub fn set_gain(&self, gain: f32) {
        *self.shared.gain.lock() = gain.clamp(0.0, 1.0);
        self.send(Cmd::Gain);
    }
}

/// Where a track begins on the stream's own frame counter.
struct Mark {
    start: u64,
    offset: u64,
    track: i64,
    info: SourceInfo,
}

struct Active {
    stream: Stream,
    tx: Producer<i32>,
    spec: StreamSpec,
    src: Source,
    eof: bool,
    /// The next track can't share this stream; switch once this one is heard.
    switch: bool,
    written: u64,
    carry: Vec<i32>,
    carry_at: usize,
    /// Front is audible now, a second entry is already decoded behind it.
    marks: VecDeque<Mark>,
    drained_at: Option<Instant>,
    /// Frames heard of the audible track, seeks excluded.
    heard: u64,
    heard_from: u64,
}

impl Active {
    fn consumed(&self) -> u64 {
        self.stream.shared.consumed.load(Ordering::Acquire)
    }
    fn position(&self) -> f64 {
        let m = &self.marks[0];
        (m.offset + self.consumed().saturating_sub(m.start)) as f64 / self.spec.rate as f64
    }
    fn bank_heard(&mut self) {
        let c = self.consumed();
        self.heard += c.saturating_sub(self.heard_from);
        self.heard_from = c;
    }
    /// Discards everything queued. Returns the first frame nobody heard.
    fn flush(&mut self) -> u64 {
        self.carry.clear();
        self.carry_at = 0;
        let sh = &self.stream.shared;
        sh.flush.store(true, Ordering::Release);
        let t = Instant::now();
        while sh.flush.load(Ordering::Acquire) && t.elapsed() < Duration::from_millis(1500) {
            if sh.error.lock().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        sh.flushed_at.load(Ordering::Acquire)
    }
    /// Moves decoded samples into the ring. True if it's full.
    fn push(&mut self) -> bool {
        let left = self.carry.len() - self.carry_at;
        let ch = self.spec.channels as usize;
        let n = left.min(self.tx.slots() / ch * ch);
        if n > 0 {
            if let Ok(chunk) = self.tx.write_chunk_uninit(n) {
                chunk.fill_from_iter(self.carry[self.carry_at..self.carry_at + n].iter().copied());
                self.carry_at += n;
                self.written += (n / ch) as u64;
            }
        }
        self.carry_at < self.carry.len()
    }
}

fn spec_of(i: &SourceInfo) -> StreamSpec {
    StreamSpec { rate: i.sample_rate, channels: i.channels, bits: i.needed_bits() }
}

struct Engine {
    backend: Box<dyn Backend>,
    cfg: OutputConfig,
    resolve: Resolve,
    emit: Emit,
    rx: Receiver<Cmd>,
    shared: Arc<Shared>,
    active: Option<Active>,
    /// Position to continue from while no stream is open.
    resume_at: f64,
    want_play: bool,
    paused_since: Option<Instant>,
    failures: u32,
    last_tick: Instant,
    last_default_check: Instant,
}

impl Engine {
    fn run(mut self) {
        loop {
            let busy = self.active.is_some() && self.want_play && self.pump();
            let cmd = if busy {
                match self.rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(crossbeam_channel::TryRecvError::Empty) => None,
                    Err(_) => return,
                }
            } else {
                let wait = if self.active.is_some() { 15 } else { 500 };
                match self.rx.recv_timeout(Duration::from_millis(wait)) {
                    Ok(c) => Some(c),
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                }
            };
            if let Some(mut c) = cmd {
                // Scrubbing sends seeks faster than they're worth doing.
                while let Cmd::Seek(_) = c {
                    match self.rx.try_recv() {
                        Ok(n @ Cmd::Seek(_)) => c = n,
                        Ok(n) => {
                            self.handle(c);
                            c = n;
                        }
                        Err(_) => break,
                    }
                }
                self.handle(c);
            }
            self.watch();
        }
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::PlayCurrent { at, paused } => {
                self.failures = 0;
                self.leave_track();
                self.want_play = !paused;
                self.resume_at = at;
                if paused {
                    self.active = None;
                    self.publish();
                } else {
                    self.start(at);
                }
                (self.emit)(Event::QueueChanged);
            }
            Cmd::Resume => self.resume(),
            Cmd::Pause => self.pause(),
            Cmd::Toggle => {
                if self.want_play {
                    self.pause()
                } else {
                    self.resume()
                }
            }
            Cmd::Next => {
                self.failures = 0;
                let moved = self.shared.queue.lock().advance().is_some();
                if moved {
                    self.jump();
                } else {
                    self.finish();
                }
            }
            Cmd::Previous => {
                self.failures = 0;
                if self.position() > 3.0 {
                    self.seek(0.0);
                } else {
                    self.shared.queue.lock().back();
                    self.jump();
                }
            }
            Cmd::Seek(s) => self.seek(s),
            Cmd::Gain => {
                let gain = *self.shared.gain.lock();
                if let Some(a) = &self.active {
                    a.stream.shared.set_gain(gain);
                }
                self.publish();
            }
            Cmd::QueueEdited => {
                if let Some(a) = &self.active {
                    // The follow-up was decoded early and is no longer right.
                    let next = self.shared.queue.lock().peek_auto();
                    if a.marks.get(1).is_some_and(|m| Some(m.track) != next) {
                        self.redecode();
                    }
                }
                self.publish();
                (self.emit)(Event::QueueChanged);
            }
            Cmd::Output(cfg) => {
                if cfg != self.cfg {
                    self.cfg = cfg;
                    self.reopen();
                }
            }
            Cmd::Stop => {
                self.leave_track();
                self.active = None;
                self.want_play = false;
                self.resume_at = 0.0;
                self.shared.queue.lock().set_context(String::new(), vec![], None);
                self.publish();
                (self.emit)(Event::QueueChanged);
            }
        }
    }

    fn position(&self) -> f64 {
        self.active.as_ref().map_or(self.resume_at, |a| a.position())
    }

    /// Starts the queue's current track after an explicit skip.
    fn jump(&mut self) {
        self.leave_track();
        self.resume_at = 0.0;
        if self.want_play {
            self.start(0.0);
        } else {
            self.active = None;
            self.publish();
        }
        (self.emit)(Event::QueueChanged);
    }

    /// Reopens the output where playback stands, e.g. after a device change.
    fn reopen(&mut self) {
        let Some(a) = &mut self.active else {
            self.publish();
            return;
        };
        a.bank_heard();
        let (heard, at) = (a.heard, a.position());
        self.active = None;
        self.resume_at = at;
        if self.want_play {
            self.start(at);
            if let Some(a) = &mut self.active {
                a.heard = heard;
            }
        } else {
            self.publish();
        }
    }

    fn resume(&mut self) {
        if self.want_play && self.active.is_some() {
            return;
        }
        self.failures = 0;
        self.want_play = true;
        self.paused_since = None;
        if let Some(a) = &self.active {
            a.stream.shared.playing.store(true, Ordering::Release);
            self.publish();
        } else {
            self.start(self.resume_at);
        }
    }

    fn pause(&mut self) {
        self.want_play = false;
        self.paused_since = Some(Instant::now());
        if let Some(a) = &self.active {
            a.stream.shared.playing.store(false, Ordering::Release);
        }
        self.publish();
    }

    fn open_source(&self, id: i64) -> Result<Source> {
        let path = (self.resolve)(id).ok_or_else(|| anyhow!("This track is no longer in the library."))?;
        if !path.exists() {
            return Err(anyhow!("The file is missing: {}", path.display()));
        }
        Source::open(&path)
    }

    fn start(&mut self, at: f64) {
        let Some(id) = self.shared.queue.lock().current() else {
            self.active = None;
            self.want_play = false;
            self.publish();
            return;
        };
        self.paused_since = None;
        let src = self.open_source(id).and_then(|mut src| {
            let offset = if at > 0.0 {
                src.seek((at * src.info.sample_rate as f64).round() as u64)?
            } else {
                0
            };
            Ok((src, offset))
        });
        let (src, offset) = match src {
            Ok(x) => x,
            Err(e) => return self.skip_broken(id, e),
        };
        let spec = spec_of(&src.info);
        // Reuse the running stream when it already has the right format.
        let same = |s: &StreamSpec| {
            s.rate == spec.rate && s.channels == spec.channels && s.bits == spec.bits
        };
        if let Some(a) = self.active.as_mut().filter(|a| same(&a.spec)) {
            a.flush();
            a.stream.shared.eos.store(false, Ordering::Release);
            a.marks.clear();
            a.marks.push_back(Mark { start: a.written, offset, track: id, info: src.info.clone() });
            a.src = src;
            a.eof = false;
            a.switch = false;
            a.drained_at = None;
            a.heard = 0;
            a.heard_from = a.written;
        } else {
            self.active = None;
            let cap = (spec.rate as f64 * AHEAD_SECS) as usize * spec.channels as usize;
            let (tx, rx) = RingBuffer::new(cap);
            let gain = *self.shared.gain.lock();
            match self.backend.open(&self.cfg, &spec, gain, rx) {
                Ok(stream) => {
                    log::info!("output: {:?}", stream.desc);
                    self.active = Some(Active {
                        stream,
                        tx,
                        spec,
                        eof: false,
                        switch: false,
                        written: 0,
                        carry: Vec::new(),
                        carry_at: 0,
                        marks: VecDeque::from([Mark { start: 0, offset, track: id, info: src.info.clone() }]),
                        src,
                        drained_at: None,
                        heard: 0,
                        heard_from: 0,
                    });
                }
                Err(e) => {
                    self.want_play = false;
                    self.resume_at = at;
                    (self.emit)(Event::Error { message: e.to_string(), track_id: None });
                    self.publish();
                    return;
                }
            }
        }
        // A short head start so the first buffers never run dry.
        let target = self.active.as_ref().map_or(0, |a| a.written + (a.spec.rate / 5) as u64);
        while self.active.as_ref().is_some_and(|a| a.written < target && !a.eof) {
            if !self.pump() {
                break;
            }
        }
        if let Some(a) = &self.active {
            a.stream.shared.playing.store(self.want_play, Ordering::Release);
        }
        self.publish();
    }

    fn skip_broken(&mut self, id: i64, e: anyhow::Error) {
        log::warn!("track {id}: {e:#}");
        (self.emit)(Event::Error { message: format!("{e:#}"), track_id: Some(id) });
        self.failures += 1;
        self.resume_at = 0.0;
        let next = {
            let mut q = self.shared.queue.lock();
            if self.failures < 10 && q.repeat != crate::queue::Repeat::One { q.advance() } else { None }
        };
        if next.is_some() && self.want_play {
            self.start(0.0);
            (self.emit)(Event::QueueChanged);
        } else {
            self.active = None;
            self.want_play = false;
            self.publish();
        }
    }

    fn seek(&mut self, seconds: f64) {
        let seconds = seconds.max(0.0);
        let Some(a) = &mut self.active else {
            self.resume_at = seconds;
            self.publish();
            return;
        };
        a.bank_heard();
        let frame = (seconds * a.spec.rate as f64).round() as u64;
        self.redirect(Some(frame));
    }

    /// Decodes the audible track again from exactly where the listener is,
    /// dropping a follow-up that was read ahead.
    fn redecode(&mut self) {
        self.redirect(None);
    }

    fn redirect(&mut self, to: Option<u64>) {
        let Some(a) = &self.active else { return };
        // If the decoder already moved on, go back to the audible track.
        // Opening comes first, while there's still audio queued to cover it.
        let id = a.marks[0].track;
        let reopened = if a.marks.len() > 1 { Some(self.open_source(id)) } else { None };
        let a = self.active.as_mut().unwrap();
        let mut moved = None;
        let done = match reopened {
            Some(Err(e)) => Err(e),
            other => {
                if let Some(Ok(s)) = other {
                    a.src = s;
                }
                a.stream.shared.eos.store(true, Ordering::Release);
                let stopped = a.flush();
                if to.is_none() {
                    a.heard += stopped.saturating_sub(a.heard_from);
                }
                let m = &a.marks[0];
                let frame = to.unwrap_or(m.offset + stopped.saturating_sub(m.start));
                moved = Some(frame);
                a.src.seek(frame)
            }
        };
        match done {
            Ok(offset) => {
                a.marks.truncate(1);
                a.marks[0].start = a.written;
                a.marks[0].offset = offset;
                a.heard_from = a.written;
                a.eof = false;
                a.switch = false;
                a.drained_at = None;
                self.pump();
                if let Some(a) = &self.active {
                    a.stream.shared.eos.store(false, Ordering::Release);
                }
                self.publish();
            }
            Err(e) => {
                (self.emit)(Event::Error { message: format!("{e:#}"), track_id: Some(id) });
                if let Some(frame) = moved {
                    // The queued audio is gone, so begin again cleanly.
                    let at = frame as f64 / self.active.as_ref().unwrap().spec.rate as f64;
                    self.active = None;
                    self.want_play = false;
                    self.resume_at = at;
                    self.publish();
                }
            }
        }
    }

    /// Does one unit of decoding. False when there's nothing to do right now.
    fn pump(&mut self) -> bool {
        let Some(a) = &mut self.active else { return false };
        if a.push() {
            return false;
        }
        a.carry_at = 0;
        if !a.eof {
            match a.src.next(&mut a.carry) {
                Ok(true) => {
                    a.push();
                    return true;
                }
                Ok(false) => a.eof = true,
                Err(e) => {
                    log::warn!("{e:#}");
                    let id = a.marks.back().map(|m| m.track);
                    a.carry.clear();
                    a.eof = true;
                    (self.emit)(Event::Error { message: format!("{e:#}"), track_id: id });
                }
            }
            return true;
        }
        // End of a file. Line up the next one, once: a second mark or a
        // pending switch means that's already done.
        if a.marks.len() > 1 || a.switch {
            return false;
        }
        let next = self.shared.queue.lock().peek_auto();
        let Some(id) = next else {
            a.stream.shared.eos.store(true, Ordering::Release);
            return false;
        };
        let opened = self.open_source(id);
        let a = self.active.as_mut().unwrap();
        match opened {
            Ok(src) if {
                let s = spec_of(&src.info);
                s.rate == a.spec.rate && s.channels == a.spec.channels && s.bits == a.spec.bits
            } =>
            {
                a.marks.push_back(Mark { start: a.written, offset: 0, track: id, info: src.info.clone() });
                a.src = src;
                a.eof = false;
                a.stream.shared.eos.store(false, Ordering::Release);
                true
            }
            // Different format or unreadable: deal with it at the boundary.
            _ => {
                a.switch = true;
                a.stream.shared.eos.store(true, Ordering::Release);
                false
            }
        }
    }

    /// Notices what happened on the output side since the last look.
    fn watch(&mut self) {
        let Some(a) = &mut self.active else { return };
        let failed = a.stream.shared.error.lock().take();
        if let Some(msg) = failed {
            let (at, follow_default) = (a.position(), self.cfg.device_id.is_none());
            self.active = None;
            self.resume_at = at;
            if self.want_play && follow_default && self.failures < 3 {
                // Unplugging headphones moves the default; carry on there.
                self.failures += 1;
                std::thread::sleep(Duration::from_millis(400));
                self.start(at);
            } else {
                self.want_play = false;
                (self.emit)(Event::Error { message: msg, track_id: None });
                self.publish();
            }
            return;
        }

        let consumed = a.consumed();
        if a.marks.len() > 1 && consumed >= a.marks[1].start {
            // The gapless join is now audible.
            let boundary = a.marks[1].start;
            a.heard += boundary.saturating_sub(a.heard_from);
            let old = a.marks.pop_front().unwrap();
            let heard = Event::Heard {
                track_id: old.track,
                seconds: a.heard as f64 / a.spec.rate as f64,
                duration: old.info.seconds(),
            };
            a.heard = 0;
            a.heard_from = boundary;
            // The new decoder may already have hit its own end.
            a.switch = false;
            self.failures = 0;
            self.shared.queue.lock().advance_auto();
            (self.emit)(heard);
            self.publish();
            (self.emit)(Event::QueueChanged);
            return;
        }

        if a.eof && a.marks.len() == 1 && a.carry_at >= a.carry.len() && consumed >= a.written {
            // Give the device time to play out what it has buffered.
            let since = *a.drained_at.get_or_insert_with(Instant::now);
            let tail = Duration::from_secs_f32(a.stream.desc.buffer_ms * 2.0 / 1000.0);
            if since.elapsed() >= tail && self.want_play {
                self.leave_track();
                if self.shared.queue.lock().advance_auto().is_some() {
                    self.start(0.0);
                    (self.emit)(Event::QueueChanged);
                } else {
                    self.finish();
                }
                return;
            }
        }

        if !self.want_play {
            let idle = self.paused_since.is_some_and(|t| t.elapsed() > RELEASE_AFTER);
            if idle && self.active.as_ref().is_some_and(|a| a.stream.desc.exclusive) {
                self.release();
            }
            return;
        }
        if self.last_tick.elapsed() >= Duration::from_millis(200) {
            self.last_tick = Instant::now();
            let a = self.active.as_ref().unwrap();
            let e = Event::Position { seconds: a.position(), duration: a.marks[0].info.seconds() };
            {
                let mut s = self.shared.state.lock();
                s.position = a.position();
                s.underruns = a.stream.shared.underruns.load(Ordering::Relaxed);
            }
            (self.emit)(e);
        }
        if self.cfg.device_id.is_none() && self.last_default_check.elapsed() > Duration::from_secs(2) {
            self.last_default_check = Instant::now();
            let now = self.backend.default_device_id();
            let using = self.active.as_ref().map(|a| a.stream.desc.device_id.clone());
            if now.is_some() && now != using {
                self.reopen();
            }
        }
    }

    /// Lets go of the device but remembers the place.
    fn release(&mut self) {
        let Some(a) = &mut self.active else { return };
        a.bank_heard();
        self.resume_at = a.position();
        self.leave_track();
        self.active = None;
        self.paused_since = None;
        self.publish();
    }

    /// The queue ran out: rewind and wait.
    fn finish(&mut self) {
        self.leave_track();
        self.active = None;
        self.want_play = false;
        self.resume_at = 0.0;
        self.shared.queue.lock().rewind();
        self.publish();
        (self.emit)(Event::QueueChanged);
    }

    /// Reports how long the audible track was heard.
    fn leave_track(&mut self) {
        let Some(a) = &mut self.active else { return };
        a.bank_heard();
        let Some(m) = a.marks.front() else { return };
        if a.heard > 0 {
            (self.emit)(Event::Heard {
                track_id: m.track,
                seconds: a.heard as f64 / a.spec.rate as f64,
                duration: m.info.seconds(),
            });
        }
        a.heard = 0;
    }

    fn publish(&mut self) {
        let gain = *self.shared.gain.lock();
        let track_id = self.shared.queue.lock().current();
        let mut s = self.shared.state.lock();
        let same = s.track_id == track_id;
        s.track_id = track_id;
        s.playing = self.want_play && self.active.is_some();
        if let Some(a) = &self.active {
            let m = &a.marks[0];
            s.position = a.position();
            s.duration = m.info.seconds();
            s.path = Some(SignalPath::evaluate(&m.info, &a.stream.desc, gain));
            s.underruns = a.stream.shared.underruns.load(Ordering::Relaxed);
        } else {
            s.position = self.resume_at;
            if !same {
                s.duration = 0.0;
                s.path = None;
            } else if let Some(p) = &s.path {
                s.path = Some(SignalPath::evaluate(&p.source, &p.output, gain));
            }
        }
        let snapshot = s.clone();
        drop(s);
        (self.emit)(Event::State(snapshot));
    }
}
