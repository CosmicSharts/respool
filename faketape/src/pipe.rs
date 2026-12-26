//! Reading and writing films through ffmpeg.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub fn ffmpeg() -> String {
    std::env::var("FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

pub struct Reader {
    child: Child,
    out: ChildStdout,
    size: usize,
}

impl Reader {
    /// `args` name the input and any filters; pictures arrive as raw bytes of `size` each.
    pub fn new(args: &[&str], pix: &str, size: usize) -> std::io::Result<Self> {
        let mut c = Command::new(ffmpeg());
        c.args(["-v", "error", "-nostdin"]).args(args).args(["-f", "rawvideo", "-pix_fmt", pix, "pipe:1"]);
        let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
        let out = child.stdout.take().unwrap();
        Ok(Self { child, out, size })
    }
    pub fn read(&mut self) -> Option<Vec<u8>> {
        let mut b = vec![0; self.size];
        self.out.read_exact(&mut b).ok()?;
        Some(b)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Writer {
    child: Child,
    inp: Option<ChildStdin>,
}

impl Writer {
    pub fn new(before: &[String], after: &[String]) -> std::io::Result<Self> {
        let mut c = Command::new(ffmpeg());
        c.args(["-v", "error", "-nostdin", "-y"]).args(before).args(["-i", "pipe:0"]).args(after);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).spawn()?;
        let inp = child.stdin.take();
        Ok(Self { child, inp })
    }
    pub fn write(&mut self, b: &[u8]) -> std::io::Result<()> {
        self.inp.as_mut().unwrap().write_all(b)
    }
    pub fn finish(mut self) -> std::io::Result<bool> {
        drop(self.inp.take());
        Ok(self.child.wait()?.success())
    }
}
