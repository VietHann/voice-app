#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]
mod cloud;
mod local;
mod engine;
mod library;
mod player;
mod media;
mod recording;
mod reference;
mod theme;
mod icon;

use anyhow::{Context, Result};
use cloud::Request;
use engine::{Engine,Mode};
use eframe::egui::{self, Color32, FontId, RichText, Vec2};
use fs2::FileExt;
use library::{History, Library, Voice};
use player::Player;
use std::{collections::VecDeque, fs, path::PathBuf, sync::mpsc, thread, time::{Duration,Instant}};

use theme::ACCENT;
const PRESETS: &[(&str,&str)] = &[("auto","Tự động"),("female-soft","Nữ • âm trung"),("female-bright","Nữ • âm cao"),("male-warm","Nam • âm trầm"),("male-clear","Nam • âm trung")];
#[derive(Clone, Copy, PartialEq)]
enum Page { Studio, Voices, History, Gpu }
enum Event { Started(String), Stopped(String), Info(String), Generated(PathBuf,String,String,String), Error(String) }

struct QueuedJob { request:Request, reference:Option<PathBuf>, label:String }
struct App {
    cloud: Engine, library: Library, voices: Vec<Voice>, history: Vec<History>,
    _lock: fs::File, ready: bool, page: Page, text: String, selected: String, speed: f32, steps: u32,
    player: Player, current: Option<PathBuf>, notice: String, log: String,
    rx: Option<mpsc::Receiver<Event>>, task: String,
    voice_name: String, transcript: String, reference: Option<PathBuf>, consent: bool,
    close_after_stop: bool, allow_close: bool,
    settings_path: PathBuf, volume:f32, voice_filter:String, history_filter:String, rename_id:Option<String>, rename_name:String,
    recording:Option<recording::Recording>, recorded:Option<tempfile::NamedTempFile>, segment_index:usize, segment_only:bool,
    preview:player::Preview,preset_slot:Option<u8>,provenance:String,permission:String,
    merge_ids:Vec<String>,gap_ms:u32,reduce_motion:bool,
    queue:VecDeque<QueuedJob>,queue_paused:bool,active_generation:bool,task_started:Option<Instant>,
}
impl App {
    fn new(ctx:&egui::Context, root:PathBuf, lock:fs::File)->Result<Self>{
        // System font fallback for Vietnamese glyphs on Ubuntu/Windows.
        for path in ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf","/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf","C:/Windows/Fonts/segoeui.ttf"] {
            if let Ok(bytes)=fs::read(path) {
                let mut fonts=egui::FontDefinitions::default();
                fonts.font_data.insert("system-vietnamese".into(),egui::FontData::from_owned(bytes).into());
                fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"system-vietnamese".into());
                ctx.set_fonts(fonts);break;
            }
        }
        let library=Library::open(&root)?;
        let voices=library.voices()?;
        let history=library.history()?;
        let settings_path=root.join("settings.json");
        let settings=media::Settings::load(&settings_path);
        theme::apply(ctx,settings.reduce_motion);
        let selected=if PRESETS.iter().any(|(id,_)|*id==settings.selected.as_str())||voices.iter().any(|v|v.id==settings.selected){settings.selected}else{"auto".into()};
        Ok(Self{cloud:Engine::new(root,settings.local_python.clone()),library,voices,history,_lock:lock,ready:false,page:Page::Studio,
            text:String::new(),selected,speed:settings.speed,steps:settings.steps,player:Player::new(),current:None,
            notice:"Bật T4 khi cần tạo âm thanh. Không tự khởi tạo GPU.".into(),log:String::new(),rx:None,task:String::new(),
            voice_name:String::new(),transcript:String::new(),reference:None,consent:false,close_after_stop:false,allow_close:false,settings_path,volume:settings.volume,voice_filter:String::new(),history_filter:String::new(),rename_id:None,rename_name:String::new(),recording:None,recorded:None,segment_index:0,segment_only:false,preview:player::Preview::new(),preset_slot:None,provenance:String::new(),permission:String::new(),merge_ids:Vec::new(),gap_ms:300,reduce_motion:settings.reduce_motion,queue:VecDeque::new(),queue_paused:false,active_generation:false,task_started:None})
    }
    fn busy(&self)->bool{self.rx.is_some()}
    fn owned(&self)->bool{self.cloud.owned()}
    fn launch(&mut self,ctx:&egui::Context,title:&str,work:impl FnOnce(Engine)->Result<Event>+Send+'static){
        if self.busy(){return}
        self.task=title.into();
        self.task_started=Some(Instant::now());
        self.notice=title.into();
        let (tx,rx)=mpsc::channel();
        self.rx=Some(rx);
        let c=self.cloud.clone();let ctx=ctx.clone();
        thread::spawn(move||{
            let event=match work(c){Ok(e)=>e,Err(e)=>Event::Error(format!("{e:#}"))};
            let _=tx.send(event);ctx.request_repaint();
        });
    }
    fn confirm(title:&str,message:&str)->bool{
        rfd::MessageDialog::new().set_title(title).set_description(message).set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes
    }
    fn start(&mut self,ctx:&egui::Context){
        let (title,message)=match self.cloud.mode{
            Mode::Colab=>("Bật GPU T4","Tạo một runtime Colab T4 có thể tiêu thụ Compute Units?"),
            Mode::Local=>("Bật Local GPU","Load OmniVoice vào NVIDIA GPU trên máy. Lần đầu có thể tải model và cần đủ VRAM. Tiếp tục?")
        };
        if !self.owned()&&!Self::confirm(title,message){return}
        self.ready=false;
        let task=format!("Chuẩn bị {} và OmniVoice…",self.cloud.mode.label());
        self.launch(ctx,&task,|c|Ok(Event::Started(c.start()?)));
    }
    fn stop(&mut self,ctx:&egui::Context){
        self.queue_paused=true;
        self.ready=false;
        self.launch(ctx,"Giải phóng GPU…",|c|Ok(Event::Stopped(c.stop()?)));
    }
    fn selected_name(&self)->String{
        PRESETS.iter().find(|(id,_)|*id==self.selected.as_str()).map(|(_,n)|n.to_string())
            .or_else(||self.voices.iter().find(|v|v.id==self.selected).map(|v|v.name.clone())).unwrap_or("Tự động".into())
    }
    fn enqueue(&mut self,ctx:&egui::Context){
        let parts=self.text.split("\n\n").map(str::trim).filter(|s|!s.is_empty()).collect::<Vec<_>>();
        let text=if self.segment_only{parts.get(self.segment_index).copied().unwrap_or("").to_owned()}else{self.text.trim().to_owned()};
        if !self.ready||text.is_empty()||text.chars().count()>12000{return}
        let label=self.selected_name();
        let v=self.voices.iter().find(|v|v.id==self.selected).cloned();
        let reference=v.as_ref().map(|v|v.path.clone());
        let request=Request{text:text.clone(),voice:if v.is_some(){"custom".into()}else{self.selected.clone()},steps:self.steps,speed:self.speed,
            consent:v.is_some(),ref_text:v.map(|v|v.transcript).unwrap_or_default(),reference_suffix:None};
        if self.queue.len()>=30{self.notice="Hàng đợi đã đủ 30 tác vụ.".into();return;}
        self.queue.push_back(QueuedJob{request,reference,label});
        self.notice=format!("Đã thêm tác vụ, {} đang chờ.",self.queue.len());
        self.dispatch_queue(ctx);
    }
    fn dispatch_queue(&mut self,ctx:&egui::Context){
        if self.busy()||!self.ready||self.queue_paused{return;}
        if let Some(job)=self.queue.pop_front(){
            self.cloud.prepare_generation();
            self.active_generation=true;
            self.launch(ctx,"Đang tổng hợp giọng nói…",move|c|{
                let text=job.request.text.clone();
                let (path,log)=c.generate(job.request,job.reference)?;
                Ok(Event::Generated(path,log,text,job.label))
            });
        }
    }
    fn queue_ui(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        ui.separator();
        ui.horizontal_wrapped(|ui|{
            ui.label(RichText::new(format!("Hàng đợi / {} đang chờ",self.queue.len())).strong());
            if ui.button(if self.queue_paused{"Tiếp tục"}else{"Tạm dừng hàng đợi"}).clicked(){self.queue_paused=!self.queue_paused;}
            if ui.add_enabled(!self.queue.is_empty(),egui::Button::new("Xóa tác vụ chờ")).clicked()&&Self::confirm("Xóa hàng đợi","Xóa các tác vụ chưa chạy? Audio đã tạo không bị ảnh hưởng."){self.queue.clear();}
        });
        if self.active_generation{
            ui.small("Một tác vụ đang chạy. Tạm dừng chỉ áp dụng cho các tác vụ chưa bắt đầu.");
            if self.cloud.mode==Mode::Local&&ui.button("Hủy inference local").clicked()&&Self::confirm("Hủy inference","Dừng tác vụ local và giải phóng model khỏi GPU? Tác vụ đang chờ được giữ lại."){
                self.queue_paused=true;
                self.cloud.cancel_local_generation();
                self.notice="Đang hủy inference local…".into();
            }
        }
        if self.queue_paused{ui.label(RichText::new("Hàng đợi đang tạm dừng.").color(theme::WARNING));}
        let mut remove=None;
        for (i,job) in self.queue.iter().enumerate(){
            ui.horizontal_wrapped(|ui|{
                ui.label(format!("{} / {} / {}",i+1,job.label,job.request.text.chars().take(52).collect::<String>()));
                if ui.button("Bỏ").clicked(){remove=Some(i);}
            });
        }
        if let Some(i)=remove{self.queue.remove(i);}
        self.dispatch_queue(ctx);
    }
    fn open_audio(&mut self,path:PathBuf){
        self.current=Some(path.clone());
        if let Err(e)=self.player.load(&path){self.notice=format!("Đã lưu WAV; không thể phát: {e:#}");}else{self.player.set_volume(self.volume);}
    }
    fn poll(&mut self,ctx:&egui::Context){
        let event=match self.rx.as_ref().map(|r|r.try_recv()){
            Some(Ok(e))=>e,
            Some(Err(mpsc::TryRecvError::Disconnected))=>Event::Error("Worker disconnected".into()),
            _=>return
        };
        self.rx=None;
        self.task_started=None;
        let was_generation=self.active_generation;
        self.active_generation=false;
        match event{
            Event::Started(log)=>{self.ready=true;self.log=log;self.notice=format!("{} / OmniVoice sẵn sàng",self.cloud.mode.label());}
            Event::Stopped(log)=>{self.ready=false;self.log=log;self.notice="GPU đã tắt.".into();
                if self.close_after_stop{self.allow_close=true;ctx.send_viewport_cmd(egui::ViewportCommand::Close);}}
            Event::Info(log)=>{self.log=log;self.notice="Đã cập nhật thông tin.".into();}
            Event::Generated(path,log,text,label)=>{
                self.log=log;self.notice="Đã tạo âm thanh tổng hợp.".into();
                if let Err(e)=self.library.add_history(&text,&label,&path){self.notice=format!("Audio đã lưu nhưng lịch sử lỗi: {e:#}");}
                if let Ok(h)=self.library.history(){self.history=h;}
                self.open_audio(path);
            }
            Event::Error(e)=>{if was_generation||self.task.starts_with("Chuẩn bị")||self.task.starts_with("Giải phóng")||!self.cloud.owned(){self.ready=false;}self.queue_paused=true;self.close_after_stop=false;self.notice=format!("Lỗi: {e}");self.log=e;}
        }
        self.dispatch_queue(ctx);
    }
    fn nav(&mut self,ui:&mut egui::Ui,page:Page,label:&str){
        if ui.add_sized([ui.available_width(),theme::CONTROL],egui::Button::new(RichText::new(label).size(15.0)).selected(self.page==page)).clicked(){self.page=page;}
    }
    fn studio(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        theme::heading(ui,"Studio","Soạn văn bản, chọn giọng và tạo audio tiếng Việt.");
        ui.horizontal(|ui|{
            if ui.button("Mở TXT / SRT").clicked(){
                if let Some(p)=rfd::FileDialog::new().add_filter("Text / Subtitle",&["txt","srt"]).pick_file(){
                    match media::import_text(&p){Ok(s)=>self.text=s,Err(e)=>self.notice=e.to_string()}
                }
            }
            ui.label(format!("{} / 12.000 ký tự",self.text.chars().count()));
        });
        egui::ScrollArea::vertical().id_salt("editor").max_height(300.0).show(ui,|ui|{
            ui.add(egui::TextEdit::multiline(&mut self.text).desired_width(f32::INFINITY).desired_rows(9).hint_text("Nhập nội dung tại đây…"));
        });
        ui.horizontal_wrapped(|ui|{
            egui::ComboBox::from_id_salt("voice").selected_text(self.selected_name()).show_ui(ui,|ui|{
                for &(id,name) in PRESETS{ui.selectable_value(&mut self.selected,id.to_owned(),name);}
                for v in &self.voices{ui.selectable_value(&mut self.selected,v.id.clone(),&v.name);}
            });
            egui::ComboBox::from_id_salt("quality").selected_text(match self.steps{16=>"Nhanh",48=>"48 bước (thử nghiệm)",_=>"Cân bằng • 32 bước"}).show_ui(ui,|ui|{
                ui.selectable_value(&mut self.steps,16,"Nhanh • 16 bước");
                ui.selectable_value(&mut self.steps,32,"Cân bằng • 32 bước");
                ui.selectable_value(&mut self.steps,48,"48 bước (thử nghiệm)");
            });
            ui.add(egui::Slider::new(&mut self.speed,0.5..=2.0).step_by(0.1).text("Tốc độ"));
        });
        let segments=self.text.split("\n\n").map(str::trim).filter(|s|!s.is_empty()).collect::<Vec<_>>();
        ui.horizontal_wrapped(|ui|{ui.checkbox(&mut self.segment_only,"Chỉ tạo đoạn đã chọn");
            if !segments.is_empty(){self.segment_index=self.segment_index.min(segments.len()-1);egui::ComboBox::from_id_salt("segment").selected_text(format!("Đoạn {} / {}",self.segment_index+1,segments.len())).show_ui(ui,|ui|{for (i,s) in segments.iter().enumerate(){ui.selectable_value(&mut self.segment_index,i,format!("{} · {}",i+1,s.chars().take(45).collect::<String>()));}});}});
        let valid=self.ready&&self.queue.len()<30&&!self.text.trim().is_empty()&&(if self.segment_only{segments.get(self.segment_index).is_some_and(|s|s.chars().count()<=12000)}else{self.text.chars().count()<=12000});
        if !self.ready{ui.label(RichText::new("Bật GPU đã chọn để bắt đầu tổng hợp.").color(theme::MUTED));}
        if ui.add_enabled(valid,theme::primary(if self.busy()||self.queue_paused{"Thêm vào hàng đợi"}else{"Tạo giọng nói"})).clicked(){self.enqueue(ctx);}
        self.queue_ui(ui,ctx);
        ui.separator();
        ui.label(RichText::new("Âm thanh đầu ra").strong());
        if ui.add(egui::Slider::new(&mut self.volume,0.0..=1.0).text("Âm lượng")).changed(){self.player.set_volume(self.volume);}
        if ui.add_enabled(self.current.is_some()&&!self.busy(),egui::Button::new("Xuất MP3")).clicked(){
            if let (Some(src),Some(dst))=(self.current.clone(),rfd::FileDialog::new().set_file_name("synthetic-voice.mp3").add_filter("MP3",&["mp3"]).save_file()){
                if dst.exists()&&!Self::confirm("Ghi đè","Thay thế file MP3 đã tồn tại?"){return;}
                self.launch(ctx,"Đang xuất MP3…",move|_|{media::export_mp3(&src,&dst)?;Ok(Event::Info(format!("Đã xuất MP3: {}",dst.display()))) });
            }
        }
        let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),75.0),egui::Sense::hover());
        let p=ui.painter_at(rect);
        p.rect_filled(rect,8.0,theme::SURFACE);
        if self.player.peaks.is_empty(){p.text(rect.center(),egui::Align2::CENTER_CENTER,"Audio sẽ xuất hiện ở đây",FontId::proportional(14.0),theme::MUTED);}
        let n=self.player.peaks.len();
        let played=if self.player.duration>0.0{self.player.position()/self.player.duration}else{0.0};
        for (i,&peak) in self.player.peaks.iter().enumerate(){
            let x=rect.left()+(i as f32+0.5)*rect.width()/n.max(1) as f32;
            let h=2.0+peak*rect.height()*0.45;
            p.line_segment([egui::pos2(x,rect.center().y-h),egui::pos2(x,rect.center().y+h)],egui::Stroke::new(2.0,if (i as f32/n.max(1) as f32)<played{ACCENT}else{Color32::from_gray(90)}));
        }
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(self.current.is_some(),egui::Button::new(if self.player.active(){"Tạm dừng"}else{"Phát"})).clicked(){
                if self.player.ended(){if let Some(path)=self.current.clone(){self.open_audio(path);}}
                self.player.toggle();
            }
            let mut pos=self.player.position();
            if ui.add(egui::Slider::new(&mut pos,0.0..=self.player.duration.max(0.01)).suffix(" s")).changed(){self.player.seek(pos);}
            ui.label(format!("{:.1} s",self.player.duration));
            if ui.add_enabled(self.current.is_some(),egui::Button::new("Xuất WAV")).clicked(){
                if let (Some(src),Some(dst))=(&self.current,rfd::FileDialog::new().set_file_name("synthetic-voice.wav").add_filter("WAV",&["wav"]).save_file()){
                    if let Err(e)=fs::copy(src,dst){self.notice=e.to_string();}else{self.notice="Đã xuất WAV.".into();}
                }
            }
        });
    }
    fn finish_recording(&mut self){
        if let Some(r)=self.recording.take(){
            let result=(||->Result<tempfile::NamedTempFile>{let tmp=tempfile::Builder::new().suffix(".wav").tempfile()?;r.finish(tmp.path())?;reference::validate_wav(tmp.path())?;Ok(tmp)})();
            match result{Ok(tmp)=>{self.reference=Some(tmp.path().into());self.recorded=Some(tmp);self.notice="Bản ghi đã sẵn sàng; kiểm tra quyền trước khi lưu.".into();},Err(e)=>self.notice=e.to_string()}
        }
    }
    fn voices_page(&mut self,ui:&mut egui::Ui){
        theme::heading(ui,"Giọng nói","Quản lý giọng tổng hợp và bản ghi được phép sử dụng.");
        ui.label("Giọng thiết kế tổng hợp (không cố định danh tính).");
        for &(_,name) in PRESETS{ui.label(format!("• {name}"));}
        ui.separator();
        ui.label(RichText::new("Bộ giọng cố định • 8 vị trí").strong());
        egui::Grid::new("numbered_presets").num_columns(4).show(ui,|ui|{
            for slot in 1..=8u8{
                let id=format!("voice_{slot}");
                let filled=self.voices.iter().any(|v|v.id==id);
                if ui.add_enabled(!self.busy()&&self.recording.is_none(),egui::Button::new(format!("{id} • {}",if filled{"Đã có"}else{"Trống"}))).clicked(){
                    if filled{self.selected=id;self.page=Page::Studio;}
                    else{self.preset_slot=Some(slot);self.reference=None;self.recorded=None;self.consent=false;self.provenance.clear();self.permission.clear();}
                }
                if slot%4==0{ui.end_row();}
            }
        });
        ui.separator();
        ui.horizontal(|ui|{
            ui.label(RichText::new(self.preset_slot.map(|s|format!("Thêm voice_{s}")).unwrap_or("Thêm giọng của bạn".into())).strong());
            if self.preset_slot.is_some()&&ui.button("Thêm giọng cá nhân thay thế").clicked(){self.preset_slot=None;self.consent=false;}
        });
        if self.preset_slot.is_none(){ui.label("Tên giọng");ui.text_edit_singleline(&mut self.voice_name);}
        else{
            ui.add(egui::TextEdit::singleline(&mut self.provenance).hint_text("Nguồn bản ghi / chủ sở hữu"));
            ui.add(egui::TextEdit::singleline(&mut self.permission).hint_text("Căn cứ cho phép sử dụng giọng"));
        }
        if ui.add_enabled(self.recording.is_none(),egui::Button::new("Chọn bản ghi")).clicked(){self.reference=rfd::FileDialog::new().add_filter("Audio",&["wav","mp3","flac","ogg"]).pick_file();self.recorded=None;self.consent=false;}
        if self.recording.is_some(){
            let r=self.recording.as_ref().unwrap();ui.colored_label(Color32::LIGHT_RED,format!("Đang thu âm • {:.1} / 30 s",r.seconds()));
            if ui.button("Dừng và giữ bản ghi").clicked()||r.full()||r.failed(){self.finish_recording();}
            else if ui.button("Hủy bản ghi").clicked(){self.recording=None;}
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }else if ui.add_enabled(!self.busy(),egui::Button::new("Thu âm giọng của tôi")).clicked()&&Self::confirm("Microphone","Bắt đầu thu âm giọng của chính bạn, tối đa 30 giây?"){
            match recording::Recording::start(){Ok(r)=>{self.recording=Some(r);self.reference=None;self.recorded=None;self.consent=false;},Err(e)=>self.notice=e.to_string()}
        }
        if let Some(p)=&self.reference{
            ui.label(p.file_name().unwrap_or_default().to_string_lossy());
            if ui.button("Nghe bản ghi mẫu").clicked(){
                self.player.pause();
                if let Err(e)=self.preview.play(p,self.volume){self.notice=e.to_string();}
            }
        }
        if ui.button("Dừng nghe mẫu").clicked(){self.preview.stop();}
        ui.add(egui::TextEdit::singleline(&mut self.transcript).hint_text("Transcript audio (không bắt buộc)"));
        ui.checkbox(&mut self.consent,"Tôi là chủ giọng hoặc được chủ giọng cho phép sử dụng.");
        let has_metadata=if self.preset_slot.is_some(){!self.provenance.trim().is_empty()&&!self.permission.trim().is_empty()}else{!self.voice_name.trim().is_empty()};
        if ui.add_enabled(!self.busy()&&self.consent&&self.reference.is_some()&&has_metadata,egui::Button::new("Lưu giọng")).clicked(){
            if let Some(p)=&self.reference{
                self.preview.stop();
                let result=if let Some(slot)=self.preset_slot{self.library.add_preset(slot,p,&self.transcript,&self.provenance,&self.permission,self.consent)}else{self.library.add_voice(&self.voice_name,p,&self.transcript,self.consent)};
                match result{
                    Ok(())=>{self.voices=self.library.voices().unwrap_or_default();self.voice_name.clear();self.transcript.clear();self.reference=None;self.recorded=None;self.consent=false;self.preset_slot=None;self.provenance.clear();self.permission.clear();self.notice="Đã lưu giọng cục bộ.".into();}
                    Err(e)=>self.notice=e.to_string()
                }
            }
        }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut self.voice_filter).hint_text("Tìm giọng…"));
        if let Some(id)=self.rename_id.clone(){
            ui.horizontal(|ui|{ui.text_edit_singleline(&mut self.rename_name);if ui.button("Lưu tên").clicked(){match self.library.rename_voice(&id,&self.rename_name){Ok(())=>{self.voices=self.library.voices().unwrap_or_default();self.rename_id=None;},Err(e)=>self.notice=e.to_string()}}if ui.button("Hủy").clicked(){self.rename_id=None;}});
        }
        for v in self.voices.clone(){
            if !v.name.to_lowercase().contains(&self.voice_filter.to_lowercase()){continue;}
            ui.horizontal(|ui|{
                ui.label(&v.name);
                if !v.id.starts_with("voice_")&&ui.button("Đổi tên").clicked(){self.rename_id=Some(v.id.clone());self.rename_name=v.name.clone();}
                if ui.button("Nghe thử").clicked(){self.player.pause();if let Err(e)=self.preview.play(&v.path,self.volume){self.notice=e.to_string();}}
                if let Ok(Some((source,permission)))=self.library.preset_rights(&v.id){ui.small("Có metadata quyền sử dụng").on_hover_text(format!("{source}\n{permission}"));}
                if ui.button("Dùng").clicked(){self.selected=v.id.clone();self.page=Page::Studio;}
                if ui.add_enabled(!self.busy()&&!self.queue.iter().any(|j|j.reference.as_ref()==Some(&v.path)),egui::Button::new("Xóa")).clicked()&&Self::confirm("Xóa giọng","Xóa bản ghi cục bộ? Cache GPU được giải phóng khi tắt runtime."){
                    self.preview.stop();
                    match self.library.delete_voice(&v.id){Ok(())=>{self.voices=self.library.voices().unwrap_or_default();if self.selected==v.id{self.selected="auto".into();}},Err(e)=>self.notice=e.to_string()}
                }
            });
        }
    }
    fn history_page(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        theme::heading(ui,"Lịch sử","Nghe lại, tìm kiếm và ghép audio đã tạo.");
        ui.group(|ui|{
            ui.label(RichText::new("Ghép các đoạn âm thanh").strong());
            ui.label("Chọn các bản ghi theo thứ tự muốn ghép. Không cần GPU.");
            ui.add(egui::Slider::new(&mut self.gap_ms,0..=2000).step_by(50.0).suffix(" ms").text("Khoảng nghỉ"));
            for (i,id) in self.merge_ids.clone().iter().enumerate(){
                if let Some(h)=self.history.iter().find(|h|&h.id==id){
                    let label=format!("{} · {}",i+1,h.text.chars().take(50).collect::<String>());
                    ui.horizontal(|ui|{ui.label(label);if i>0&&ui.button("Lên").clicked(){self.merge_ids.swap(i,i-1);}if i+1<self.merge_ids.len()&&ui.button("Xuống").clicked(){self.merge_ids.swap(i,i+1);}});
                }
            }
            ui.horizontal(|ui|{
                if ui.button("Bỏ chọn tất cả").clicked(){self.merge_ids.clear();}
                if ui.add_enabled(!self.busy()&&self.merge_ids.len()>=2,egui::Button::new("Ghép WAV")).clicked(){
                    let entries=self.merge_ids.iter().filter_map(|id|self.history.iter().find(|h|&h.id==id)).cloned().collect::<Vec<_>>();
                    let paths=entries.iter().map(|h|h.path.clone()).collect::<Vec<_>>();
                    let text=entries.iter().map(|h|h.text.as_str()).collect::<Vec<_>>().join("\n\n");
                    let gap=self.gap_ms;
                    if let Some(parent)=paths.first().and_then(|p|p.parent()){
                        let target=parent.join(format!("merged-{}.wav",uuid::Uuid::new_v4()));
                        self.launch(ctx,"Đang ghép WAV cục bộ…",move|_|{media::merge_wav(&paths,&target,gap)?;Ok(Event::Generated(target,"Ghép WAV cục bộ; không sử dụng GPU".into(),text,"Bản ghép".into()))});
                    }
                }
            });
        });
        ui.add(egui::TextEdit::singleline(&mut self.history_filter).hint_text("Tìm nội dung / giọng…"));
        for h in self.history.clone(){
            let filter=self.history_filter.to_lowercase();
            if !h.text.to_lowercase().contains(&filter)&&!h.voice.to_lowercase().contains(&filter){continue;}
            ui.group(|ui|{
                ui.label(RichText::new(&h.voice).strong());
                ui.label(h.text.chars().take(150).collect::<String>());
                ui.horizontal(|ui|{
                    let selected=self.merge_ids.contains(&h.id);
                    if ui.add_enabled(!self.busy(),egui::Button::new(if selected{"Bỏ chọn ghép"}else{"Chọn ghép"})).clicked(){if selected{self.merge_ids.retain(|id|id!=&h.id);}else if self.merge_ids.len()<100{self.merge_ids.push(h.id.clone());}}
                    if ui.button("Mở audio").clicked(){self.open_audio(h.path.clone());self.page=Page::Studio;}
                    if ui.button("Dùng lại văn bản").clicked(){self.text=h.text.clone();self.page=Page::Studio;}
                    if ui.add_enabled(!self.busy(),egui::Button::new("Xóa")).clicked()&&Self::confirm("Xóa audio","Xóa bản ghi và file WAV?"){
                        if self.current.as_ref()==Some(&h.path){self.player.stop();self.current=None;}
                        match self.library.delete_history(&h.id){Ok(())=>{self.history=self.library.history().unwrap_or_default();self.merge_ids.retain(|id|id!=&h.id);},Err(e)=>self.notice=e.to_string()}
                    }
                });
            });
        }
        if self.history.is_empty(){ui.label("Chưa có âm thanh nào.");}
    }
    fn gpu_page(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        theme::heading(ui,"GPU","Chọn máy xử lý, quản lý model và tài nguyên.");
        let can_switch=!self.busy()&&!self.ready&&self.cloud.can_switch()&&self.queue.is_empty();
        ui.add_enabled_ui(can_switch,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.selectable_value(&mut self.cloud.mode,Mode::Colab,"Colab T4 (mặc định)");
                ui.selectable_value(&mut self.cloud.mode,Mode::Local,"Local NVIDIA GPU");
            });
        });
        if !can_switch{ui.small("Tắt engine hiện tại và xóa tác vụ chờ trước khi chuyển máy xử lý.");}
        ui.separator();
        if self.cloud.mode==Mode::Local{
            ui.label("Không dùng CU. Model, dữ liệu giọng và kết quả xử lý trên máy.");
            ui.add_enabled_ui(!self.busy()&&!self.owned(),|ui|{
                ui.label("Python executable (môi trường có CUDA PyTorch + OmniVoice)");
                ui.text_edit_singleline(&mut self.cloud.python);
                if ui.button("Chọn Python").clicked(){
                    if let Some(path)=rfd::FileDialog::new().pick_file(){self.cloud.python=path.to_string_lossy().into_owned();}
                }
            });
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(!self.busy()&&!self.owned(),egui::Button::new("Kiểm tra GPU local")).clicked(){
                    self.launch(ctx,"Kiểm tra CUDA local…",|c|Ok(Event::Info(c.probe_local()?)));
                }
                if ui.add_enabled(!self.busy()&&self.ready,egui::Button::new("GPU / VRAM")).clicked(){
                    self.launch(ctx,"Đọc GPU metrics…",|c|Ok(Event::Info(c.metrics()?)));
                }
                if ui.add_enabled(!self.busy()&&self.ready,egui::Button::new("Xóa cache giọng")).clicked(){
                    self.launch(ctx,"Xóa cache…",|c|Ok(Event::Info(c.clear_cache()?)));
                }
            });
            ui.small("NVIDIA CUDA được hỗ trợ trong bản đầu. Không tự chuyển CPU, Intel iGPU, AMD hoặc Colab.");
        }else{
        if ui.checkbox(&mut self.reduce_motion,"Giảm chuyển động giao diện").changed(){theme::apply(ctx,self.reduce_motion);}
        ui.label("NVIDIA T4 • bật/tắt thủ công • không tự đổi GPU");
        match self.cloud.session(){Ok(Some(s))=>{ui.monospace(s.session);},Ok(None)=>{ui.label("Không có runtime của ứng dụng.");},Err(e)=>{ui.label(e.to_string());}}
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(!self.busy(),egui::Button::new("Kiểm tra session")).clicked(){self.launch(ctx,"Kiểm tra session…",|c|Ok(Event::Info(c.status()?)));}
            if ui.add_enabled(!self.busy()&&self.ready,egui::Button::new("GPU / VRAM")).clicked(){self.launch(ctx,"Đọc GPU metrics…",|c|Ok(Event::Info(c.metrics()?)));}
            if ui.add_enabled(!self.busy()&&self.ready,egui::Button::new("Xóa cache giọng")).clicked(){self.launch(ctx,"Xóa cache…",|c|Ok(Event::Info(c.clear_cache()?)));}
            if ui.add_enabled(!self.busy(),egui::Button::new("Kiểm tra CU")).clicked(){self.launch(ctx,"Kiểm tra CU…",|c|Ok(Event::Info(c.usage()?)));}
            if ui.add_enabled(!self.busy()&&self.owned(),egui::Button::new("Kết nối lại / load model")).clicked(){self.start(ctx);}
        });
        ui.label("Nếu runtime đã hết hạn, kiểm tra danh sách session. Không tự cấp phát lại.");
        if ui.add_enabled(!self.busy()&&self.owned(),egui::Button::new("Kiểm tra session hết hạn")).clicked(){
            self.launch(ctx,"Kiểm tra danh sách runtime…",|c|Ok(Event::Info(c.sessions()?)));
        }
        if ui.add_enabled(!self.busy()&&self.owned()&&!self.ready,egui::Button::new("Bỏ marker session đã hết hạn")).clicked()&&Self::confirm("Xác nhận session đã mất","Chỉ tiếp tục nếu đã xác nhận session của app không còn tồn tại trên Colab. Xóa marker không dừng GPU."){
            self.launch(ctx,"Đối chiếu runtime trước khi bỏ marker…",|c|Ok(Event::Info(c.forget_expired()?)));
        }
        }
        ui.separator();
        ui.add(egui::TextEdit::multiline(&mut self.log).desired_width(f32::INFINITY).desired_rows(12).interactive(false).font(FontId::monospace(12.0)));
    }
}
impl eframe::App for App{
    fn on_exit(&mut self,_gl:Option<&eframe::glow::Context>){
        let s=media::Settings{speed:self.speed,steps:self.steps,volume:self.volume,selected:self.selected.clone(),reduce_motion:self.reduce_motion,local_python:self.cloud.python.clone()};
        if let Err(e)=s.save(&self.settings_path){eprintln!("Settings save failed: {e:#}");}
    }
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.poll(ctx);
        for (key,page) in [(egui::Key::Num1,Page::Studio),(egui::Key::Num2,Page::Voices),(egui::Key::Num3,Page::History),(egui::Key::Num4,Page::Gpu)]{if ctx.input_mut(|i|i.consume_key(egui::Modifiers::ALT,key)){self.page=page;}}
        if self.page!=Page::Voices{self.preview.stop();}
        if self.page!=Page::Voices&&self.recording.is_some(){self.recording=None;self.notice="Đã hủy ghi âm khi rời thư viện.".into();}
        if ctx.input(|i|i.viewport().close_requested())&&!self.allow_close{
            if self.busy(){ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.notice="Tác vụ đang chạy; chưa thể đóng an toàn.".into();}
            else if !self.queue.is_empty()&&!Self::confirm("Đóng ứng dụng","Các tác vụ đang chờ sẽ không được lưu. Đóng ứng dụng?"){ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);}
            else if self.cloud.mode==Mode::Colab&&self.owned(){
                if Self::confirm("Runtime có thể đang hoạt động","Tắt GPU trước khi đóng? Chọn No để giữ session (có thể tiếp tục tiêu thụ CU)."){
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);self.close_after_stop=true;self.stop(ctx);
                }else{self.allow_close=true;}
            }
        }
        egui::TopBottomPanel::top("header").show(ctx,|ui|{
            ui.add_space(8.0);
            ui.horizontal(|ui|{
                ui.label(RichText::new("VOICE STUDIO").size(20.0).strong().color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    let owned=self.owned();
                    let toggle=if owned{"Tắt GPU"}else if self.cloud.mode==Mode::Local{"Bật Local GPU"}else{"Bật GPU T4"};
                    if ui.add_enabled(!self.busy(),egui::Button::new(toggle)).clicked(){
                        if owned{if Self::confirm("Tắt GPU","Giải phóng model và GPU của ứng dụng?"){self.stop(ctx);}}
                        else{self.start(ctx);}
                    }
                    theme::indicator(ui,self.ready,self.busy(),owned,self.reduce_motion,self.cloud.mode.label());
                });
            });
            ui.add_space(8.0);
        });
        egui::SidePanel::left("navigation").resizable(false).exact_width(176.0).show(ctx,|ui|{
            ui.add_space(16.0);ui.label(RichText::new("WORKSPACE").small().color(theme::MUTED));self.nav(ui,Page::Studio,"Studio");self.nav(ui,Page::Voices,"Giọng nói");self.nav(ui,Page::History,"Lịch sử");self.nav(ui,Page::Gpu,"GPU / Cài đặt");
            ui.add_space(16.0);ui.separator();ui.small("OmniVoice / FP16");ui.small(format!("{} / thủ công",self.cloud.mode.label()));
        });
        egui::TopBottomPanel::bottom("status").show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{if self.busy(){if self.reduce_motion{ui.small("Đang xử lý");}else{ui.spinner();}if let Some(t)=self.task_started{ui.small(format!("{} s",t.elapsed().as_secs()));}}ui.label(self.notice.chars().take(300).collect::<String>());});
        });
        egui::CentralPanel::default().show(ctx,|ui|{
            egui::ScrollArea::vertical().id_salt("main-page").show(ui,|ui|{
                theme::panel().show(ui,|ui|{ui.set_min_width(ui.available_width().max(0.0));match self.page{
                    Page::Studio=>self.studio(ui,ctx),Page::Voices=>self.voices_page(ui),Page::History=>self.history_page(ui,ctx),Page::Gpu=>self.gpu_page(ui,ctx)
                }});
            });
        });
        if self.player.active()||self.recording.is_some()||self.busy(){ctx.request_repaint_after(Duration::from_millis(if self.reduce_motion{250}else{33}));}
    }
}
fn run()->Result<()>{
    let root=dirs::data_local_dir().context("Cannot find local data directory")?.join("VoiceStudio");
    fs::create_dir_all(&root)?;
    #[cfg(unix)]{
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root,fs::Permissions::from_mode(0o700))?;
    }
    let lock=fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.join("rust-app.lock"))?;
    lock.try_lock_exclusive().context("Voice Studio is already running")?;
    let opts=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_icon(icon::app_icon()).with_inner_size([1080.0,760.0]).with_min_inner_size([760.0,560.0]),..Default::default()};
    eframe::run_native("Voice Studio",opts,Box::new(move|cc|{
        Ok(Box::new(App::new(&cc.egui_ctx,root,lock).map_err(|e|std::io::Error::other(e.to_string()))?))
    })).map_err(|e|anyhow::anyhow!("{e}"))
}
fn main(){if let Err(e)=run(){eprintln!("{e:#}");let _=rfd::MessageDialog::new().set_title("Voice Studio").set_description(format!("{e:#}")).show();}}
