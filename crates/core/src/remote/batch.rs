//! Batch RPCs share the existing authenticated remote stream. Keep replies separate from
//! engine alerts so another window or a coalesced alert cannot consume a pending preview.
use super::{Request, SessionHandle, Wire, push_frame, wire};
use crate::DownloadPriority;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct BatchRequest {
    pub bytes: Vec<u8>,
    pub commit: bool,
    pub save: String,
    pub name: Option<String>,
    pub label: String,
    pub priorities: Vec<DownloadPriority>,
    pub start: bool,
    pub top: bool,
    pub skip: bool,
    pub sequential: bool,
    pub first_last: bool,
}

#[derive(Debug, Default)]
pub struct BatchReply {
    pub error: String,
    pub duplicate: bool,
    pub held: bool,
    pub priorities: Vec<DownloadPriority>,
}

pub(crate) type BatchCall = (BatchRequest, mpsc::Sender<BatchReply>);
impl SessionHandle {
    /// The receiver disconnects immediately for local or disconnected sessions.
    pub fn batch_request(&self, request: BatchRequest) -> mpsc::Receiver<BatchReply> {
        let (tx, rx) = mpsc::channel();
        if let Some(calls) = &self.batch {
            let _ = calls.send((request, tx));
        }
        rx
    }
}

pub(super) fn decode_request(frame: &[u8]) -> Option<Request> {
    wire::decode(frame, |name, f| {
        (name == "batch").then_some(())?;
        let id = f.next()?;
        let request = BatchRequest {
            bytes: f.bytes()?,
            commit: f.next()?,
            save: f.next()?,
            name: f.next()?,
            label: f.next()?,
            priorities: f.next()?,
            start: f.next()?,
            top: f.next()?,
            skip: f.next()?,
            sequential: f.next()?,
            first_last: f.next()?,
        };
        Some(Request::Batch(id, Box::new(request)))
    })
}

pub fn batch_reply_frame(id: u64, reply: &BatchReply, out: &mut Vec<u8>) {
    push_frame(out, |e| {
        e.list();
        e.bytes(b"batch-result");
        id.put(e);
        reply.error.put(e);
        reply.duplicate.put(e);
        reply.held.put(e);
        reply.priorities.put(e);
        e.end();
    });
}

#[derive(Default)]
pub(super) struct Pending {
    id: u64,
    replies: HashMap<u64, (Instant, mpsc::Sender<BatchReply>)>,
}
impl Pending {
    pub fn send(&mut self, calls: &mpsc::Receiver<BatchCall>, out: &mut Vec<u8>) {
        self.replies.retain(|_, (when, _)| when.elapsed() < Duration::from_secs(10));
        while out.len() < 1 << 20 {
            let Ok((r, tx)) = calls.try_recv() else { break };
            self.id = self.id.wrapping_add(1);
            self.replies.insert(self.id, (Instant::now(), tx));
            push_frame(out, |e| {
                e.list();
                e.bytes(b"batch");
                self.id.put(e);
                e.bytes(&r.bytes);
                r.commit.put(e);
                r.save.put(e);
                r.name.put(e);
                r.label.put(e);
                r.priorities.put(e);
                r.start.put(e);
                r.top.put(e);
                r.skip.put(e);
                r.sequential.put(e);
                r.first_last.put(e);
                e.end();
            })
        }
    }

    pub fn receive(&mut self, frame: &[u8]) -> bool {
        if !frame.starts_with(b"l12:batch-result") {
            return false;
        }
        let result = wire::decode(frame, |name, f| {
            (name == "batch-result").then_some(())?;
            Some((
                f.next::<u64>()?,
                BatchReply { error: f.next()?, duplicate: f.next()?, held: f.next()?, priorities: f.next()? },
            ))
        });
        if let Some((id, reply)) = result {
            if let Some((_, tx)) = self.replies.remove(&id) {
                let _ = tx.send(reply);
            }
        }
        true
    }
}
