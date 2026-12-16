//! egui view adapter for the shared update backend.
use eframe::egui;
use std::{sync::mpsc,thread,time::Duration};
use crate::updater_core::{check,download,stage,Offer,Package,Result,VERSION,t};
pub use crate::updater_core::{helper_mode,acknowledge_start};

enum State{Idle,Checking,Current,Available(Offer),Downloading,Ready(Package),Error(String)}
pub struct Updater{state:State,receiver:Option<mpsc::Receiver<State>>,started:bool}
impl Default for Updater{fn default()->Self{Self{state:State::Idle,receiver:None,started:false}}}
impl Updater{
    pub fn poll(&mut self,ctx:&egui::Context,automatic:bool){
        if !self.started{self.started=true;if automatic{self.start_check(ctx);}}
        if let Some(rx)=&self.receiver{
            match rx.try_recv(){
                Ok(state)=>{self.state=state;self.receiver=None;}
                Err(mpsc::TryRecvError::Disconnected)=>{self.state=State::Error("Update worker stopped".into());self.receiver=None;}
                Err(mpsc::TryRecvError::Empty)=>{ctx.request_repaint_after(Duration::from_millis(250));}
            }
        }
    }
    fn run(&mut self,ctx:&egui::Context,state:State,task:impl FnOnce()->State+Send+'static){
        if self.receiver.is_some(){return;}
        let (tx,rx)=mpsc::channel();
        self.receiver=Some(rx);self.state=state;
        let ctx=ctx.clone();
        thread::spawn(move||{let _=tx.send(task());ctx.request_repaint();});
    }
    fn start_check(&mut self,ctx:&egui::Context){
        self.run(ctx,State::Checking,||match check(){Ok(Some(o))=>State::Available(o),Ok(None)=>State::Current,Err(e)=>State::Error(e.to_string())});
    }
    pub fn available(&self)->bool{matches!(self.state,State::Available(_)|State::Ready(_))}
    pub fn error(&mut self,e:impl ToString){self.state=State::Error(e.to_string());}
    pub fn ui(&mut self,ui:&mut egui::Ui,en:bool,automatic:&mut bool,can_install:bool)->bool{
        ui.label(egui::RichText::new(t(en,"Softwareaktualisierung","Software update")).strong().color(crate::theme::CYAN));
        ui.label(format!("{} {VERSION}",t(en,"Installierte Version:","Installed version:")));
        ui.checkbox(automatic,t(en,"Beim Programmstart nach Updates suchen","Check for updates on launch"));
        ui.label(egui::RichText::new(t(en,"Nur öffentliche Releases · Installation nach Zustimmung","Published releases only · installation requires approval")).small().color(crate::theme::MUTED));
        let mut download_offer=None;
        let mut install=false;
        match &self.state{
            State::Idle=>(),
            State::Checking=>{ui.spinner();ui.label(t(en,"Suche läuft …","Checking …"));}
            State::Current=>{ui.label(egui::RichText::new(t(en,"Aktuell","Up to date")).color(crate::theme::SUCCESS));}
            State::Available(o)=>{
                ui.label(format!("{} {}",t(en,"Verfügbar:","Available:"),o.tag));
                if ui.button(t(en,"Update herunterladen","Download update")).clicked(){download_offer=Some(o.clone());}
            }
            State::Downloading=>{ui.spinner();ui.label(t(en,"Download und Prüfung …","Downloading and verifying …"));}
            State::Ready(p)=>{
                ui.label(egui::RichText::new(format!("{} {}",t(en,"Geprüft:","Verified:"),p.offer.tag)).color(crate::theme::SUCCESS));
                install=ui.add_enabled(can_install,crate::theme::primary(t(en,"Installieren & neu starten","Install & restart"))).clicked();
            }
            State::Error(e)=>{ui.label(egui::RichText::new(e).color(crate::theme::ERROR));}
        }
        if ui.add_enabled(self.receiver.is_none()&&!matches!(self.state,State::Ready(_)),egui::Button::new(t(en,"Nach Updates suchen","Check for updates"))).clicked(){self.start_check(ui.ctx());}
        if let Some(offer)=download_offer{self.run(ui.ctx(),State::Downloading,move||match download(offer){Ok(p)=>State::Ready(p),Err(e)=>State::Error(e.to_string())});}
        if matches!(self.state,State::Ready(_))&&ui.button(t(en,"Download verwerfen","Discard download")).clicked(){self.state=State::Idle;install=false;}
        install
    }
    pub fn install(&mut self,en:bool)->Result<()>{
        let State::Ready(p)=&self.state else{return Err("No verified update".into());};
        stage(p,en)
    }
}

/// Centered in-app settings dialog, with no second Windows viewport.
pub fn settings_window(ctx:&egui::Context,open:&mut bool,_title:&str,mut contents:impl FnMut(&mut egui::Ui)){
    if !*open{return;}
    let response=egui::Modal::new(egui::Id::new("xar-system-settings")).show(ctx,|ui|{
        ui.set_width((ctx.screen_rect().width()-60.0).min(520.0));
        egui::ScrollArea::vertical().max_height((ctx.screen_rect().height()-90.0).max(180.0))
            .show(ui,|ui|contents(ui));
    });
    if response.should_close(){*open=false;}
}

