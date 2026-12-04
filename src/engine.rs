use anyhow::{bail,Result};
use std::path::PathBuf;
use crate::{cloud::{Cloud,Request,Session},local::Local};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode{Colab,Local}
impl Mode{pub fn label(self)->&'static str{match self{Self::Colab=>"Colab T4",Self::Local=>"Local GPU"}}}
#[derive(Clone)]
pub struct Engine{cloud:Cloud,local:Local,pub mode:Mode,pub python:String}
impl Engine{
    pub fn new(root:PathBuf,python:String)->Self{
        Self{cloud:Cloud::new(root.clone()),local:Local::new(root),mode:Mode::Colab,python}
    }
    pub fn session(&self)->Result<Option<Session>>{self.cloud.session()}
    pub fn owned(&self)->bool{match self.mode{Mode::Colab=>!matches!(self.cloud.session(),Ok(None)),Mode::Local=>self.local.is_running()}}
    pub fn can_switch(&self)->bool{matches!(self.cloud.session(),Ok(None))&&!self.local.is_running()}
    pub fn start(&self)->Result<String>{
        match self.mode{
            Mode::Colab=>{if self.local.is_running(){bail!("Stop local GPU first");}self.cloud.start()},
            Mode::Local=>{if !matches!(self.cloud.session(),Ok(None)){bail!("Stop or resolve the Colab session first");}self.local.start(&self.python)}
        }
    }
    pub fn stop(&self)->Result<String>{match self.mode{Mode::Colab=>self.cloud.stop(),Mode::Local=>self.local.stop()}}
    pub fn status(&self)->Result<String>{match self.mode{Mode::Colab=>self.cloud.status(),Mode::Local=>self.local.status()}}
    pub fn metrics(&self)->Result<String>{match self.mode{Mode::Colab=>self.cloud.metrics(),Mode::Local=>self.local.metrics()}}
    pub fn clear_cache(&self)->Result<String>{match self.mode{Mode::Colab=>self.cloud.clear_cache(),Mode::Local=>self.local.clear_cache()}}
    pub fn generate(&self,req:Request,reference:Option<PathBuf>)->Result<(PathBuf,String)>{
        match self.mode{Mode::Colab=>self.cloud.generate(req,reference),Mode::Local=>self.local.generate(req,reference)}
    }
    pub fn prepare_generation(&self){if self.mode==Mode::Local{self.local.prepare_generation();}}
    pub fn cancel_local_generation(&self){if self.mode==Mode::Local{self.local.cancel_generation();}}
    pub fn probe_local(&self)->Result<String>{self.local.probe(&self.python)}
    pub fn usage(&self)->Result<String>{if self.mode!=Mode::Colab{bail!("Local mode does not use Colab CU");}self.cloud.usage()}
    pub fn sessions(&self)->Result<String>{self.cloud.sessions()}
    pub fn forget_expired(&self)->Result<String>{self.cloud.forget_expired()}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn default_colab_without_allocation(){
        let t=tempfile::tempdir().unwrap();let e=Engine::new(t.path().into(),"python3".into());
        assert_eq!(e.mode,Mode::Colab);assert!(!e.owned());assert!(e.can_switch());
    }
}
