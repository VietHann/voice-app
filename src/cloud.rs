use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, time::Duration};
use tempfile::{tempfile, NamedTempFile};
use uuid::Uuid;
use wait_timeout::ChildExt;

const REMOTE: &str = "/content/voice-studio";
const ENGINE: &str = include_str!("../backend/engine.py");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session { pub session: String, pub gpu: String }

#[derive(Clone, Debug, Serialize)]
pub struct Request {
    pub text: String, pub voice: String, pub steps: u32, pub speed: f32,
    pub consent: bool, pub ref_text: String, pub reference_suffix: Option<String>,
}

#[derive(Clone)]
pub struct Cloud { root: PathBuf }
impl Cloud {
    pub fn new(root: PathBuf) -> Self { Self { root } }
    fn marker(&self) -> PathBuf { self.root.join("session.json") }
    pub fn session(&self) -> Result<Option<Session>> {
        match fs::read(self.marker()) {
            Ok(b) => {
                let s: Session = serde_json::from_slice(&b)?;
                if s.gpu != "T4" || !s.session.starts_with("voice-studio-") ||
                    !s.session.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    bail!("Session marker invalid; inspect it before making changes");
                }
                Ok(Some(s))
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn run(&self, args: &[&str], seconds: u64) -> Result<String> {
        let mut stdout = tempfile()?;
        let mut stderr = tempfile()?;
        let mut child = Command::new("colab").args(args).stdin(Stdio::null())
            .stdout(stdout.try_clone()?).stderr(stderr.try_clone()?).spawn()
            .context("Cannot launch colab CLI; install it and authenticate in terminal")?;
        let status = match child.wait_timeout(Duration::from_secs(seconds))? {
            Some(s) => s,
            None => { let _ = child.kill(); let _ = child.wait(); bail!("Colab command timed out; remote state may be uncertain. Check session before retrying."); }
        };
        fn tail(f: &mut fs::File) -> Result<String> {
            let len = f.metadata()?.len();
            f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)))?;
            let mut b = Vec::new(); f.read_to_end(&mut b)?;
            Ok(String::from_utf8_lossy(&b).into_owned())
        }
        let out = tail(&mut stdout)?;
        let err = tail(&mut stderr)?;
        if !status.success() { bail!("Colab command failed: {}", if err.trim().is_empty() { out } else { err }); }
        Ok(out)
    }
    fn call(&self, s: &Session, cmd: &str, rest: &[&str], seconds: u64) -> Result<String> {
        let mut args = vec![cmd, "-s", s.session.as_str()];
        args.extend_from_slice(rest);
        self.run(&args, seconds)
    }
    fn exec(&self, s: &Session, code: &str, seconds: u64) -> Result<String> {
        let mut file = tempfile::Builder::new().suffix(".py").tempfile()?;
        file.write_all(code.as_bytes())?;
        file.flush()?;
        self.call(s, "exec", &["-f", path_str(file.path())?], seconds)
    }
    pub fn start(&self) -> Result<String> {
        let s = match self.session()? {
            Some(s) => { self.call(&s, "status", &[], 90)?; s },
            None => {
                let s = Session { session: format!("voice-studio-{}", Uuid::new_v4().simple()), gpu: "T4".into() };
                // Write ownership before allocation: a timeout may still have created a runtime.
                let mut f = NamedTempFile::new_in(&self.root)?;
                serde_json::to_writer(&mut f, &s)?;
                f.as_file().sync_all()?;
                f.persist(self.marker())?;
                self.call(&s, "new", &["--gpu", "T4"], 300)?;
                s
            }
        };
        // Check GPU before loading anything; never silently use another accelerator.
        let check = self.exec(&s, "import torch\nassert torch.cuda.is_available() and 'T4' in torch.cuda.get_device_name(0), 'Expected T4'\nprint('VOICE_T4_OK')\n", 120)?;
        if !check.contains("VOICE_T4_OK") { bail!("T4 was not confirmed; stop the runtime"); }
        let probe = self.exec(&s, "print('VOICE_ALREADY_READY' if globals().get('VOICE_ENGINE_VERSION') == '2' and globals().get('MODEL') is not None else 'VOICE_NEEDS_LOAD')\n", 90)?;
        if probe.lines().any(|l| l.trim() == "VOICE_ALREADY_READY") { return Ok("T4 • OmniVoice already loaded".into()); }
        self.call(&s, "install", &["omnivoice", "soundfile"], 1200)?;
        let result = self.exec(&s, ENGINE, 1200)?;
        if !result.lines().any(|l| l.trim().starts_with("VOICE_MODEL_READY ")) { bail!("Model readiness not confirmed"); }
        Ok(result)
    }
    pub fn stop(&self) -> Result<String> {
        if let Some(s) = self.session()? {
            let result = self.call(&s, "stop", &[], 180)?;
            fs::remove_file(self.marker())?;
            Ok(result)
        } else { Ok("No owned runtime".into()) }
    }
    pub fn status(&self) -> Result<String> {
        match self.session()? {
            Some(s) => self.call(&s, "status", &[], 90),
            None => Ok("GPU OFF".into()),
        }
    }
    pub fn metrics(&self) -> Result<String> {
        let s=self.session()?.ok_or_else(||anyhow!("GPU is off"))?;
        self.exec(&s, r#"import subprocess
print(subprocess.check_output(['nvidia-smi','--query-gpu=name,memory.used,memory.total,utilization.gpu,temperature.gpu','--format=csv'],text=True))
print('Engine ready:', globals().get('VOICE_ENGINE_VERSION') == '2' and globals().get('MODEL') is not None)
print('Cached voice prompts:', len(globals().get('PROMPTS', {})))
"#,90)
    }
    pub fn clear_cache(&self)->Result<String>{
        let s=self.session()?.ok_or_else(||anyhow!("GPU is off"))?;
        self.exec(&s,"globals().get('PROMPTS', {}).clear()\nimport torch\ntorch.cuda.empty_cache()\nprint('Voice prompt cache cleared')\n",90)
    }
    pub fn sessions(&self)->Result<String>{self.run(&["sessions"],90)}
    pub fn forget_expired(&self)->Result<String>{
        let s=self.session()?.ok_or_else(||anyhow!("No owned session"))?;
        let list=self.sessions()?;
        if list.trim().is_empty()||list.contains(&s.session){bail!("Session absence not confirmed; do not remove marker")}
        // Fail closed unless the CLI explicitly reports no active sessions.
        let lower=list.to_ascii_lowercase();
        if !lower.contains("no active sessions")&&!lower.contains("no sessions found"){bail!("Cannot reliably parse this CLI session list; inspect it manually")}
        fs::remove_file(self.marker())?;
        Ok("Expired session marker removed; GPU not allocated".into())
    }
    pub fn usage(&self) -> Result<String> { self.run(&["usage"], 90) }
    pub fn generate(&self, mut request: Request, reference: Option<PathBuf>) -> Result<(PathBuf, String)> {
        let s = self.session()?.ok_or_else(|| anyhow!("GPU is off"))?;
        if request.text.trim().is_empty() || request.text.chars().count() > 12000 ||
           ![16, 32, 48].contains(&request.steps) || !(0.5..=2.0).contains(&request.speed) { bail!("Invalid request"); }
        let out_dir = self.root.join("outputs");
        fs::create_dir_all(&out_dir)?;
        let target = out_dir.join(format!("synthetic-{}.wav", Uuid::new_v4()));
        let started=std::time::Instant::now();
        let result = (|| -> Result<(PathBuf, String)> {
            if request.voice == "custom" {
                if !request.consent { bail!("Voice permission required"); }
                let ref_path = reference.as_ref().ok_or_else(|| anyhow!("Missing reference"))?;
                let suffix = audio_suffix(ref_path)?;
                request.reference_suffix = Some(suffix.clone());
                self.call(&s, "upload", &[path_str(ref_path)?, &format!("{REMOTE}/reference{suffix}")], 180)?;
            }
            let mut file = NamedTempFile::new()?;
            serde_json::to_writer(&mut file, &request)?;
            file.flush()?;
            self.call(&s, "upload", &[path_str(file.path())?, &format!("{REMOTE}/request.json")], 120)?;
            let log = self.exec(&s, "synthesize_request()\n", 1200)?;
            if !log.lines().any(|l| l.trim().starts_with("VOICE_JOB_OK ")) { bail!("Generation not confirmed"); }
            self.call(&s, "download", &[&format!("{REMOTE}/output.wav"), path_str(&target)?], 300)?;
            let wav = hound::WavReader::open(&target)?;
            if wav.duration() == 0 { bail!("Empty WAV"); }
            Ok((target.clone(), format!("{log}\nEnd-to-end: {:.2} s (upload + generation + download)",started.elapsed().as_secs_f64())))
        })();
        // No untrusted text is interpolated into executable Python.
        let _ = self.exec(&s, "from pathlib import Path\nfor name in ('request.json','reference.wav','reference.mp3','reference.flac','reference.m4a','reference.ogg','output.wav'):\n    (Path('/content/voice-studio') / name).unlink(missing_ok=True)\n", 60);
        if result.is_err() { let _ = fs::remove_file(&target); }
        result
    }
}
pub fn path_str(p: &Path) -> Result<&str> { p.to_str().ok_or_else(|| anyhow!("Path is not valid UTF-8")) }
pub fn audio_suffix(p: &Path) -> Result<String> {
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
    if !["wav","mp3","flac","m4a","ogg"].contains(&ext.as_str()) || !p.is_file() { bail!("Unsupported audio file"); }
    let size = p.metadata()?.len();
    if size == 0 || size > 25 * 1024 * 1024 { bail!("Audio reference must be 1 byte–25 MB"); }
    Ok(format!(".{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn construction_does_not_allocate() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cloud::new(dir.path().into());
        assert!(c.session().unwrap().is_none());
        assert_eq!(c.status().unwrap(), "GPU OFF");
        assert_eq!(c.stop().unwrap(), "No owned runtime");
    }
    #[test] fn malformed_marker_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cloud::new(dir.path().into());
        fs::write(c.marker(), r#"{"session":"other-user-session","gpu":"T4"}"#).unwrap();
        assert!(c.session().is_err());
    }
}
