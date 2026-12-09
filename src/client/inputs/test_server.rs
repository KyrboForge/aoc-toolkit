use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::{AocHttpClient, InputStore};

pub(crate) struct InputServer {
    url: String,
    stopped: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<String>>>,
    worker: Option<JoinHandle<()>>,
}

impl InputServer {
    pub(crate) fn new(status: &'static str, headers: &'static str, body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stopped = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let worker = thread::spawn({
            let stopped = Arc::clone(&stopped);
            let requests = Arc::clone(&requests);
            move || {
                while !stopped.load(Ordering::Relaxed) {
                    let mut stream = match listener.accept() {
                        Ok((stream, _)) => stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::park_timeout(Duration::from_millis(2));
                            continue;
                        }
                        Err(error) => panic!("Cannot accept synthetic HTTP request: {error}"),
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut reader = BufReader::new(&mut stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    requests.lock().unwrap().push(line.trim_end().to_owned());
                    loop {
                        line.clear();
                        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                        if line == "\r\n" {
                            break;
                        }
                    }
                    write!(
                        stream,
                        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len(),
                    )
                    .unwrap();
                }
            }
        });
        Self {
            url,
            stopped,
            requests,
            worker: Some(worker),
        }
    }

    pub(crate) fn store(&self, root: &Path, account_id: u64) -> InputStore {
        let mut store = InputStore::new(root, account_id, "synthetic-session".to_owned());
        store.http = Some(AocHttpClient::for_test(&self.url).unwrap());
        store
    }

    pub(crate) fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for InputServer {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.stopped.store(true, Ordering::Relaxed);
            worker.thread().unpark();
            worker.join().unwrap();
        }
    }
}
