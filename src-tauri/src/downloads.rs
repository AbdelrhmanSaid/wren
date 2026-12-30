//! Fetches a speech model: unpacked and checked as it arrives, and put in place only once it is whole.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use flate2::read::GzDecoder;
use sha1::{Digest, Sha1};

use crate::catalog::Pack;

pub fn path(dir: &Path, pack: &Pack) -> PathBuf {
    dir.join(format!("{}.tzf", pack.id))
}

/// Counts and hashes what passes through.
struct Checked<'a, R> {
    inner: R,
    hash: Sha1,
    received: u64,
    cancelled: &'a AtomicBool,
    progress: &'a dyn Fn(u64),
}

impl<R: Read> Read for Checked<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.inner.read(buf)?;
        self.hash.update(&buf[..n]);
        self.received += n as u64;
        (self.progress)(self.received);
        Ok(n)
    }
}

/// Downloads `pack` from `source` into `dir`. `progress` gets the bytes received so far.
pub fn fetch(
    source: &str,
    pack: &Pack,
    dir: &Path,
    cancelled: &AtomicBool,
    progress: &dyn Fn(u64),
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("The models folder could not be made: {e}"))?;
    // A name of its own: a cancelled download may still be winding down while the next one starts.
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let partial = dir.join(format!("{}.{unique}.part", pack.id));
    let done = save(source, pack, &partial, cancelled, progress)
        .and_then(|()| fs::rename(&partial, path(dir, pack)).map_err(|e| format!("The model could not be saved: {e}")));
    if done.is_err() {
        _ = fs::remove_file(&partial);
    }
    done
}

fn save(source: &str, pack: &Pack, to: &Path, cancelled: &AtomicBool, progress: &dyn Fn(u64)) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .build()
        .into();
    let response = agent.get(format!("{source}/{}.tzf.gz", pack.id)).call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => format!("The download server answered with an error ({code}). Try again later."),
        _ => "The download did not start. Check your internet connection and try again.".to_string(),
    })?;

    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", pack.bytes)); // how git hashes a file
    let mut body = Checked { inner: response.into_body().into_reader(), hash, received: 0, cancelled, progress };

    let mut file = BufWriter::new(File::create(to).map_err(|e| format!("The model could not be saved: {e}"))?);
    let copied = io::copy(&mut GzDecoder::new(&mut body), &mut file).and_then(|_| io::copy(&mut body, &mut io::sink()));
    if let Err(e) = copied {
        return Err(match e.kind() {
            io::ErrorKind::StorageFull => "There is not enough free space for this model.".into(),
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => {
                "The download arrived damaged. Try again.".into()
            }
            _ => "The download was interrupted. Check your internet connection and try again.".to_string(),
        });
    }
    if body.hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != pack.sha1 {
        return Err("The download arrived damaged. Try again.".into());
    }
    file.flush().and_then(|()| file.get_ref().sync_all()).map_err(|e| format!("The model could not be saved: {e}"))
}

/// Removes what interrupted downloads left behind.
pub fn clean(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "part") {
            _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Serves `body` once, and says where.
    fn serve(body: Vec<u8>) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut to, _) = server.accept().unwrap();
            _ = to.read(&mut [0; 4096]);
            _ = write!(to, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            _ = to.write_all(&body);
        });
        format!("http://{address}")
    }

    fn zipped(content: &[u8]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gz.write_all(content).unwrap();
        gz.finish().unwrap()
    }

    fn pack_of(file: &[u8]) -> Pack {
        let mut hash = Sha1::new();
        hash.update(format!("blob {}\0", file.len()));
        hash.update(file);
        let sha1: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Pack { id: "test", bytes: file.len() as u64, sha1: sha1.leak(), languages: &[] }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wren-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_whole_download_is_unpacked_and_kept() {
        let (dir, file) = (folder("whole"), zipped(b"a model"));
        let received = std::cell::Cell::new(0);
        fetch(&serve(file.clone()), &pack_of(&file), &dir, &AtomicBool::new(false), &|n| received.set(n)).unwrap();
        assert_eq!(fs::read(dir.join("test.tzf")).unwrap(), b"a model");
        assert_eq!(received.get(), file.len() as u64);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_damaged_or_cancelled_download_leaves_nothing() {
        let good = zipped(b"a model");
        let cases = [(zipped(b"other"), false), (good[..good.len() - 6].to_vec(), false), (good.clone(), true)];
        for (i, (sent, cancel)) in cases.into_iter().enumerate() {
            let dir = folder(&format!("bad{i}"));
            assert!(fetch(&serve(sent), &pack_of(&good), &dir, &AtomicBool::new(cancel), &|_| {}).is_err());
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "case {i}");
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
