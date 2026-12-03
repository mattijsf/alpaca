// SPDX-License-Identifier: GPL-3.0-or-later

//! Seekable HTTP media source for Symphonia: reads sequentially from one GET response and
//! reopens with an HTTP `Range` request when Symphonia seeks.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use symphonia::core::io::MediaSource;

use crate::decode::Stream;

/// Small forward skips read and discard from the current connection instead of opening a
/// new HTTP request.
const SKIP_WITHOUT_REOPEN: u64 = 64 * 1024;

struct State {
    agent: ureq::Agent,
    url: String,
    headers: Vec<(String, String)>,
    len: Option<u64>,
    seekable: bool,
    pos: u64,
    stream_pos: u64,
    reader: Option<Box<dyn Read + Send>>,
    stream: Arc<Stream>,
}

impl State {
    fn open_at(&mut self, offset: u64) -> io::Result<()> {
        // drop the old connection before opening a replacement
        self.reader = None;
        let mut request = self.agent.get(&self.url).header("User-Agent", "Alpaca");
        for (name, value) in &self.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        if offset > 0 {
            request = request.header("Range", &format!("bytes={offset}-"));
        }
        let response = request
            .call()
            .map_err(|e| io::Error::other(e.to_string()))?;
        let status = response.status().as_u16();
        if offset > 0 {
            match status {
                206 => {}
                200 => {
                    self.seekable = false;
                    return Err(io::Error::new(
                        ErrorKind::Unsupported,
                        "server does not support byte ranges",
                    ));
                }
                416 => {
                    self.stream_pos = offset;
                    return Ok(());
                }
                _ => return Err(io::Error::other(format!("HTTP {status}"))),
            }
        } else if !(200..300).contains(&status) {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        self.reader = Some(Box::new(response.into_body().into_reader()));
        self.stream_pos = offset;
        Ok(())
    }

    fn discard(&mut self, mut count: u64) -> io::Result<bool> {
        let Some(reader) = self.reader.as_mut() else {
            return Ok(false);
        };
        let mut scratch = [0u8; 8192];
        while count > 0 {
            if self.stream.cancel.load(Ordering::Acquire) {
                return Ok(true);
            }
            let want = (count as usize).min(scratch.len());
            let got = reader.read(&mut scratch[..want])?;
            if got == 0 {
                return Ok(false);
            }
            self.stream_pos += got as u64;
            count -= got as u64;
        }
        Ok(true)
    }

    fn read_bytes(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.stream.cancel.load(Ordering::Acquire) {
            return Ok(0);
        }
        if self.len.is_some_and(|n| self.pos >= n) {
            return Ok(0);
        }
        if self.reader.is_some()
            && self.pos > self.stream_pos
            && self.pos - self.stream_pos <= SKIP_WITHOUT_REOPEN
        {
            let ahead = self.pos - self.stream_pos;
            if !self.discard(ahead)? {
                return Ok(0);
            }
        }
        if self.reader.is_none() || self.pos != self.stream_pos {
            let target = self.pos;
            self.open_at(target)?;
        }
        let Some(reader) = self.reader.as_mut() else {
            return Ok(0);
        };
        let got = reader.read(buf)?;
        self.pos += got as u64;
        self.stream_pos += got as u64;
        Ok(got)
    }

    fn seek_to(&mut self, from: SeekFrom) -> io::Result<u64> {
        if !self.seekable {
            return Err(io::Error::new(
                ErrorKind::Unsupported,
                "stream is not seekable",
            ));
        }
        let target: i128 = match from {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(delta) => i128::from(self.pos) + i128::from(delta),
            SeekFrom::End(delta) => {
                let len = self.len.ok_or_else(|| {
                    io::Error::new(ErrorKind::Unsupported, "stream length is not known")
                })?;
                i128::from(len) + i128::from(delta)
            }
        };
        if target < 0 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "seek before start of stream",
            ));
        }
        let next = u64::try_from(target)
            .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "seek past stream"))?;
        self.pos = next;
        Ok(next)
    }
}

/// An HTTP audio stream implementing Symphonia's [`MediaSource`] with `Range` seeking.
pub(crate) struct HttpRangeSource {
    state: Mutex<State>,
}

impl HttpRangeSource {
    /// Opens `url` with `headers` and returns the source along with its `Content-Type` header
    /// (if any). When `sought` is true the server already jumped to the requested time, so
    /// the stream is treated as non-seekable and played straight through from byte 0.
    pub(crate) fn open(
        url: &str,
        headers: &[(String, String)],
        sought: bool,
        stream: Arc<Stream>,
    ) -> Result<(HttpRangeSource, Option<String>, Option<u64>), String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut request = agent.get(url).header("User-Agent", "Alpaca");
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let response = request.call().map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("the server answered with HTTP {status}"));
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let content_type = header("content-type");
        let len = header("content-length").and_then(|v| v.trim().parse::<u64>().ok());
        let accept_ranges = header("accept-ranges").unwrap_or_default();
        let seekable =
            !sought && len.is_some_and(|n| n > 0) && !accept_ranges.eq_ignore_ascii_case("none");
        let reader: Box<dyn Read + Send> = Box::new(response.into_body().into_reader());
        let source = HttpRangeSource {
            state: Mutex::new(State {
                agent,
                url: url.to_string(),
                headers: headers.to_vec(),
                len,
                seekable,
                pos: 0,
                stream_pos: 0,
                reader: Some(reader),
                stream,
            }),
        };
        Ok((source, content_type, len))
    }
}

impl Read for HttpRangeSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("stream state poisoned"))?;
        state.read_bytes(buf)
    }
}

impl Seek for HttpRangeSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("stream state poisoned"))?;
        state.seek_to(pos)
    }
}

impl MediaSource for HttpRangeSource {
    fn is_seekable(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.seekable)
    }

    fn byte_len(&self) -> Option<u64> {
        self.state.lock().ok().and_then(|s| s.len)
    }
}
