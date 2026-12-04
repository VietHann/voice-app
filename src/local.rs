use anyhow::{anyhow,bail,Context,Result};
use serde::Deserialize;
use serde_json::json;
use std::{fs,io::{BufRead,BufReader,Write},path::{Path,PathBuf},process::{Child,ChildStdin,Command,Stdio},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering},mpsc},thread,time::{Duration,Instant}};
use tempfile::TempDir;
use uuid::Uuid;
use crate::cloud::{audio_suffix,Request};

const ENGINE:&str=include_str!("../backend/engine.py");
const WORKER:&str=include_str!("../backend/local_worker.py");
const PREFIX:&str="VOICE_IPC ";

#[derive(Debug,Deserialize)]
struct Reply{ok:bool,log:Option<String>,error:Option<String>}
struct Worker{
    child:Child,input:ChildStdin,rx:mpsc::Receiver<String>,dir:TempDir,
}
impl Worker{
    fn spawn(root:&Path,python:&str,probe:bool)->Result<Self>{
        if python.trim().is_empty(){bail!("Choose a Python executable");}
        fs::create_dir_all(root)?;
        let dir=tempfile::Builder::new().prefix("local-engine-").tempdir_in(root)?;
        let engine=dir.path().join("engine.py");
        let script=dir.path().join("local_worker.py");
        fs::write(&engine,ENGINE)?;
        fs::write(&script,WORKER)?;
        let mut cmd=Command::new(python);
        cmd.arg("-u").arg(&script).arg(dir.path()).arg(&engine)
            .env("HF_HOME",root.join("model-cache"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if probe{cmd.arg("--probe");}
        #[cfg(windows)]{
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child=cmd.spawn().context("Cannot start configured Python. Install OmniVoice and CUDA PyTorch in its environment.")?;
        let input=child.stdin.take().context("Missing worker input")?;
        let stdout=child.stdout.take().context("Missing worker output")?;
        let (tx,rx)=mpsc::channel();
        thread::spawn(move||{
            for line in BufReader::new(stdout).lines(){
                let Ok(line)=line else{break};
                if let Some(value)=line.strip_prefix(PREFIX){if tx.send(value.to_owned()).is_err(){break;}}
            }
        });
        Ok(Self{child,input,rx,dir})
    }
    fn receive(&self,timeout:u64)->Result<String>{
        let line=self.rx.recv_timeout(Duration::from_secs(timeout)).context("Local worker timed out or exited")?;
        let r:Reply=serde_json::from_str(&line).context("Invalid worker reply")?;
        if !r.ok{bail!("{}",r.error.unwrap_or_else(||"Local worker error".into()));}
        Ok(r.log.unwrap_or_default())
    }
    fn send(&mut self,op:&str)->Result<()>{
        serde_json::to_writer(&mut self.input,&json!({"op":op}))?;
        self.input.write_all(b"\n")?;
        self.input.flush()?;
        Ok(())
    }
    fn call(&mut self,op:&str,timeout:u64)->Result<String>{
        self.send(op)?;
        self.receive(timeout)
    }
    fn generate_cancellable(&mut self,cancel:&AtomicBool)->Result<String>{
        if cancel.load(Ordering::Acquire){bail!("Local job cancelled before inference");}
        self.send("generate")?;
        let deadline=Instant::now()+Duration::from_secs(1200);
        loop{
            if cancel.load(Ordering::Acquire)||Instant::now()>=deadline{
                let _=self.child.kill();
                let _=self.child.wait();
                bail!(if cancel.load(Ordering::Acquire){"Local inference cancelled; restart the model to continue"}else{"Local inference timed out; model stopped"});
            }
            match self.rx.recv_timeout(Duration::from_millis(100)){
                Ok(line)=>{
                    let r:Reply=serde_json::from_str(&line).context("Invalid worker reply")?;
                    if !r.ok{bail!("{}",r.error.unwrap_or_else(||"Local worker error".into()));}
                    return Ok(r.log.unwrap_or_default());
                },
                Err(mpsc::RecvTimeoutError::Timeout)=>{},
                Err(mpsc::RecvTimeoutError::Disconnected)=>bail!("Local worker exited"),
            }
        }
    }
}
impl Drop for Worker{
    fn drop(&mut self){
        // Own only this child, never kill arbitrary Python processes.
        let _=self.child.kill();
        let _=self.child.wait();
    }
}

#[derive(Clone)]
pub struct Local{
    root:PathBuf,worker:Arc<Mutex<Option<Worker>>>,running:Arc<AtomicBool>,cancel:Arc<AtomicBool>,
}
impl Local{
    pub fn new(root:PathBuf)->Self{Self{root,worker:Arc::new(Mutex::new(None)),running:Arc::new(AtomicBool::new(false)),cancel:Arc::new(AtomicBool::new(false))}}
    pub fn prepare_generation(&self){self.cancel.store(false,Ordering::Release);}
    pub fn cancel_generation(&self){self.cancel.store(true,Ordering::Release);}
    pub fn is_running(&self)->bool{self.running.load(Ordering::Acquire)}
    pub fn probe(&self,python:&str)->Result<String>{
        let w=Worker::spawn(&self.root,python,true)?;
        w.receive(90)
    }
    pub fn start(&self,python:&str)->Result<String>{
        let mut slot=self.worker.lock().map_err(|_|anyhow!("Local worker lock poisoned"))?;
        if let Some(w)=slot.as_mut(){
            if let Ok(log)=w.call("status",10){return Ok(log);}
        }
        *slot=None;self.running.store(false,Ordering::Release);
        let w=Worker::spawn(&self.root,python,false)?;
        let log=w.receive(1200)?;
        *slot=Some(w);self.running.store(true,Ordering::Release);
        Ok(log)
    }
    pub fn stop(&self)->Result<String>{
        let mut slot=self.worker.lock().map_err(|_|anyhow!("Local worker lock poisoned"))?;
        if let Some(mut w)=slot.take(){let _=w.call("stop",10);}
        self.running.store(false,Ordering::Release);
        Ok("Local GPU released".into())
    }
    fn with_worker<T>(&self,op:impl FnOnce(&mut Worker)->Result<T>)->Result<T>{
        let mut slot=self.worker.lock().map_err(|_|anyhow!("Local worker lock poisoned"))?;
        let result=op(slot.as_mut().ok_or_else(||anyhow!("Local GPU is off"))?);
        if result.is_err(){*slot=None;self.running.store(false,Ordering::Release);}
        result
    }
    pub fn status(&self)->Result<String>{
        if !self.is_running(){return Ok("Local GPU OFF".into());}
        self.with_worker(|w|w.call("status",15))
    }
    pub fn metrics(&self)->Result<String>{self.with_worker(|w|w.call("metrics",30))}
    pub fn clear_cache(&self)->Result<String>{self.with_worker(|w|w.call("clear_cache",30))}
    pub fn generate(&self,mut req:Request,reference:Option<PathBuf>)->Result<(PathBuf,String)>{
        if req.text.trim().is_empty()||req.text.chars().count()>12000||![16,32,48].contains(&req.steps)||!(0.5..=2.0).contains(&req.speed){bail!("Invalid request");}
        let output_dir=self.root.join("outputs");
        fs::create_dir_all(&output_dir)?;
        let target=output_dir.join(format!("synthetic-{}.wav",Uuid::new_v4()));
        let started=Instant::now();
        self.with_worker(|w|{
            let root=w.dir.path().to_path_buf();
            let result=(||->Result<(PathBuf,String)>{
                if req.voice=="custom"{
                    if !req.consent{bail!("Voice permission required");}
                    let source=reference.as_ref().context("Missing reference")?;
                    let suffix=audio_suffix(source)?;
                    fs::copy(source,root.join(format!("reference{suffix}")))?;
                    req.reference_suffix=Some(suffix);
                }
                fs::write(root.join("request.json"),serde_json::to_vec(&req)?)?;
                let log=w.generate_cancellable(&self.cancel)?;
                let out=root.join("output.wav");
                let reader=hound::WavReader::open(&out)?;
                if reader.duration()==0{bail!("Empty WAV");}
                drop(reader);
                fs::rename(out,&target)?;
                Ok((target.clone(),format!("{log}\nLocal end-to-end: {:.2} s",started.elapsed().as_secs_f64())))
            })();
            for name in ["request.json","reference.wav","reference.mp3","reference.flac","reference.m4a","reference.ogg","output.wav"]{let _=fs::remove_file(root.join(name));}
            if result.is_err(){let _=fs::remove_file(&target);}
            result
        })
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn local_construction_is_inert(){
        let t=tempfile::tempdir().unwrap();let local=Local::new(t.path().into());
        assert!(!local.is_running());assert_eq!(local.status().unwrap(),"Local GPU OFF");
        local.cancel_generation();assert!(local.cancel.load(Ordering::Acquire));
        local.prepare_generation();assert!(!local.cancel.load(Ordering::Acquire));
        assert_eq!(local.stop().unwrap(),"Local GPU released");
        assert_eq!(fs::read_dir(t.path()).unwrap().count(),0);
    }
    #[test]fn missing_python_fails_without_allocating(){
        let t=tempfile::tempdir().unwrap();let local=Local::new(t.path().into());
        assert!(local.start(t.path().join("missing-python").to_str().unwrap()).is_err());
        assert!(!local.is_running());assert_eq!(fs::read_dir(t.path()).unwrap().count(),0);
    }
}
