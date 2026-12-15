use std::{
    io,
    sync::{Arc, Mutex, mpsc},
    thread,
};

use super::sink::Handler;

enum Message {
    Write(Arc<Handler>, jiff::Timestamp, String),
    Drain(mpsc::Sender<io::Result<()>>),
}

struct Worker {
    sender: mpsc::SyncSender<Message>,
    thread: thread::JoinHandle<()>,
}

#[derive(Default)]
pub(super) struct Writer(Mutex<Option<Worker>>);

fn stopped() -> io::Error {
    io::Error::other("后台日志线程已停止")
}

impl Writer {
    pub fn write(
        &self,
        handler: Arc<Handler>,
        at: jiff::Timestamp,
        line: String,
    ) -> io::Result<()> {
        let mut worker = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if worker.is_none() {
            let (sender, receiver) = mpsc::sync_channel(4096);
            let thread = thread::Builder::new()
                .name("log-writer".into())
                .spawn(move || {
                    let dispatch = tracing::Dispatch::none();
                    let _guard = tracing::dispatcher::set_default(&dispatch);
                    let mut result = Ok(());
                    for message in receiver {
                        match message {
                            Message::Write(handler, at, line) => {
                                result = result.and(handler.write_line(at, line.as_bytes()));
                            }
                            Message::Drain(reply) => {
                                let _ = reply.send(std::mem::replace(&mut result, Ok(())));
                            }
                        }
                    }
                })?;
            *worker = Some(Worker { sender, thread });
        }
        let sender = &worker.as_ref().ok_or_else(stopped)?.sender;
        sender
            .try_send(Message::Write(handler, at, line))
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::WouldBlock, "后台日志队列已满")
                }
                mpsc::TrySendError::Disconnected(_) => stopped(),
            })
    }

    pub fn drain(&self) -> io::Result<()> {
        let worker = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(active) = worker.as_ref() else {
            return Ok(());
        };
        let (reply, response) = mpsc::channel();
        active
            .sender
            .send(Message::Drain(reply))
            .map_err(|_| stopped())?;
        drop(worker);
        response.recv().map_err(|_| stopped())?
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if let Some(worker) = self
            .0
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            drop(worker.sender);
            let _ = worker.thread.join();
        }
    }
}
