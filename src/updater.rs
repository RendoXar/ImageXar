//! Shared Xar update mechanism. Only public, stable releases from the fixed repository.
use eframe::egui;
use serde::Deserialize;
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},process::Command,sync::{mpsc,Mutex,OnceLock},thread,time::{Duration,Instant}};

const PRODUCT:&str="ImageXar";
const EXE:&str="ImageXar.exe";
const PREFIX:&str=".imagexar-update-";
const REPO:&str="RendoXar/ImageXar";
const VERSION:&str=env!("CARGO_PKG_VERSION");
const MAX_EXE:u64=64*1024*1024;
type Result<T>=std::result::Result<T,Box<dyn std::error::Error+Send+Sync>>;
#[cfg(windows)]
static PARENT_LOCK:Mutex<Option<fs::File>>=Mutex::new(None);
fn t<'a>(en:bool,de:&'a str,english:&'a str)->&'a str{if en{english}else{de}}

#[derive(Deserialize)]
struct Release{tag_name:String,draft:bool,prerelease:bool,assets:Vec<Asset>}
#[derive(Deserialize)]
struct Asset{name:String,size:u64}
#[derive(Clone)]
struct Offer{tag:String,asset:String,size:u64}
struct Package{offer:Offer,bytes:Vec<u8>,hash:String}
fn version(s:&str)->Option<[u32;3]>{
    let s=s.strip_prefix('v').unwrap_or(s);
    let mut parts=s.split('.');
    let mut result=[0;3];
    for n in &mut result{
        let p=parts.next()?;
        if p.is_empty() || (p.len()>1&&p.starts_with('0')) || !p.bytes().all(|b|b.is_ascii_digit()){return None;}
        *n=p.parse().ok()?;
    }
    if parts.next().is_some(){None}else{Some(result)}
}
fn sha(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn checksum(text:&str,name:&str)->Result<String>{
    let mut found=None;
    for line in text.lines(){
        let mut fields=line.split_whitespace();
        let Some(hash)=fields.next() else{continue};
        if fields.next().map(|s|s.trim_start_matches('*'))==Some(name){
            if fields.next().is_some()||hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_hexdigit())||found.is_some(){return Err("Invalid or duplicate checksum".into());}
            found=Some(hash.to_ascii_lowercase());
        }
    }
    found.ok_or_else(||"Update checksum missing".into())
}
fn fetch(url:&str,max:u64)->Result<Vec<u8>>{
    let agent:ureq::Agent=ureq::Agent::config_builder()
        .https_only(true).timeout_global(Some(Duration::from_secs(60))).build().into();
    let response=agent.get(url).header("User-Agent",format!("{PRODUCT}/{VERSION}")).call()?;
    let mut data=Vec::new();
    response.into_parts().1.into_reader().take(max+1).read_to_end(&mut data)?;
    if data.len() as u64>max{return Err("Download exceeds permitted size".into());}
    Ok(data)
}
fn check()->Result<Option<Offer>>{
    let data=fetch(&format!("https://api.github.com/repos/{REPO}/releases/latest"),1024*1024)?;
    let release:Release=serde_json::from_slice(&data)?;
    let remote=version(&release.tag_name).ok_or("Unsupported release version")?;
    let local=version(VERSION).ok_or("Invalid local version")?;
    if release.draft||release.prerelease||remote<=local{return Ok(None);}
    if !release.tag_name.starts_with('v'){return Err("Unexpected release tag".into());}
    let asset=format!("{PRODUCT}-{}-Windows-x64.exe",release.tag_name);
    let size=release.assets.iter().find(|a|a.name==asset).ok_or("New release has no compatible automatic update; use GitHub Releases")?.size;
    if size==0||size>MAX_EXE||!release.assets.iter().any(|a|a.name=="SHA256SUMS.txt"){return Err("Invalid update assets".into());}
    Ok(Some(Offer{tag:release.tag_name,asset,size}))
}
fn download(offer:Offer)->Result<Package>{
    let base=format!("https://github.com/{REPO}/releases/download/{}",offer.tag);
    let manifest=fetch(&format!("{base}/SHA256SUMS.txt"),16*1024)?;
    let hash=checksum(std::str::from_utf8(&manifest)?,&offer.asset)?;
    let bytes=fetch(&format!("{base}/{}",offer.asset),MAX_EXE)?;
    if bytes.len() as u64!=offer.size||!bytes.starts_with(b"MZ")||sha(&bytes)!=hash{return Err("Update verification failed; original retained".into());}
    Ok(Package{offer,bytes,hash})
}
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
    pub fn install(&mut self)->Result<()>{
        let State::Ready(p)=&self.state else{return Err("No verified update".into());};
        stage(p)
    }
}

/// Native child viewport, embedded fallback on platforms that do not support it.
pub fn settings_window(ctx:&egui::Context,open:&mut bool,title:&str,mut contents:impl FnMut(&mut egui::Ui)){
    if !*open{return;}
    let mut keep=true;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("xar-system-settings"),
        egui::ViewportBuilder::default().with_title(title).with_icon(crate::theme::window_icon())
            .with_inner_size([500.0,570.0]).with_min_inner_size([420.0,380.0]),
        |child,class|{
            if class==egui::ViewportClass::Embedded{
                egui::Window::new(title).open(&mut keep).default_width(470.0).show(child,|ui|{
                    egui::ScrollArea::vertical().show(ui,|ui|contents(ui));
                });
            }else{
                if child.input(|i|i.viewport().close_requested()){keep=false;}
                egui::CentralPanel::default().frame(egui::Frame::default().fill(crate::theme::WINDOW).inner_margin(18)).show(child,|ui|{
                    egui::ScrollArea::vertical().show(ui,|ui|contents(ui));
                });
            }
        });
    *open=keep;
}

fn write_new(path:&Path,bytes:&[u8])->Result<()>{
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;f.sync_all()?;Ok(())
}
fn regular(path:&Path)->bool{fs::symlink_metadata(path).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink())}
fn valid_stage(name:&str)->bool{
    name.strip_prefix(PREFIX).is_some_and(|s|{
        let Some((pid,stamp))=s.split_once('-')else{return false;};
        pid.parse::<u32>().is_ok()&&stamp.parse::<u128>().is_ok()
    })
}
fn stage_directory(name:&str)->Result<PathBuf>{
    if !valid_stage(name){return Err("Invalid update directory".into());}
    let exe=std::env::current_exe()?.canonicalize()?;
    if !exe.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(EXE)){return Err("Use the standard executable filename".into());}
    let dir=exe.parent().ok_or("Missing application directory")?.join(name);
    let m=fs::symlink_metadata(&dir)?;
    if !m.is_dir()||m.file_type().is_symlink()||dir.canonicalize()?.parent()!=exe.parent(){return Err("Invalid update directory".into());}
    Ok(dir)
}
fn clean(dir:&Path){
    // No recursive deletion, and never remove the recovery executable here.
    for name in ["helper.exe","new.exe","expected.sha256","wait.lock","ready","done"]{
        let path=dir.join(name);if regular(&path){let _=fs::remove_file(path);}
    }
    let _=fs::remove_dir(dir);
}
#[cfg(windows)]
fn stage(p:&Package)->Result<()>{
    use std::os::windows::fs::OpenOptionsExt;
    let exe=std::env::current_exe()?.canonicalize()?;
    if !exe.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(EXE)){return Err("Rename the portable executable to its standard filename before updating".into());}
    let root=exe.parent().ok_or("Missing program directory")?;
    let mut parent_lock=PARENT_LOCK.lock().map_err(|_|"Update lock unavailable")?;
    if parent_lock.is_some(){return Err("An update is already pending".into());}
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let dir=root.join(format!("{PREFIX}{}-{stamp}",std::process::id()));
    fs::create_dir(&dir)?;
    let prepared=(||->Result<()>{
        write_new(&dir.join("new.exe"),&p.bytes)?;
        write_new(&dir.join("expected.sha256"),p.hash.as_bytes())?;
        let helper=dir.join("helper.exe");
        write_new(&helper,&fs::read(&exe)?)?;
        let lock=fs::OpenOptions::new().read(true).write(true).create_new(true).share_mode(0).open(dir.join("wait.lock"))?;
        Command::new(helper).arg("--xar-update-helper").current_dir(root).spawn()?;
        *parent_lock=Some(lock);
        Ok(())
    })();
    if prepared.is_err(){clean(&dir);}
    prepared
}
#[cfg(not(windows))]
fn stage(_: &Package)->Result<()>{Err("Windows required".into())}

fn swap(target:&Path,new:&Path,backup:&Path)->Result<()>{
    if !regular(target)||!regular(new)||backup.exists(){return Err("Unsafe update paths".into());}
    fs::rename(target,backup)?;
    if let Err(e)=fs::rename(new,target){
        fs::rename(backup,target).map_err(|rollback|format!("Replace failed: {e}; recovery file retained: {rollback}"))?;
        return Err(e.into());
    }
    Ok(())
}
#[cfg(windows)]
fn helper()->Result<()>{
    use std::os::windows::fs::OpenOptionsExt;
    let exe=std::env::current_exe()?.canonicalize()?;
    let dir=exe.parent().ok_or("Missing helper directory")?;
    let name=dir.file_name().and_then(|n|n.to_str()).ok_or("Invalid helper directory")?;
    if exe.file_name().and_then(|n|n.to_str())!=Some("helper.exe")||!valid_stage(name){return Err("Invalid helper location".into());}
    let root=dir.parent().ok_or("Missing program directory")?;
    let target=root.join(EXE);let new=dir.join("new.exe");let backup=dir.join("old.exe");
    if !regular(&new)||!regular(&dir.join("expected.sha256")){return Err("Incomplete update".into());}
    let expected=fs::read_to_string(dir.join("expected.sha256"))?;
    let bytes=fs::read(&new)?;
    if bytes.len() as u64>MAX_EXE||!bytes.starts_with(b"MZ")||sha(&bytes)!=expected{return Err("Staged update failed verification".into());}
    let deadline=Instant::now()+Duration::from_secs(60);
    loop{
        match fs::OpenOptions::new().read(true).write(true).share_mode(0).open(dir.join("wait.lock")){
            Ok(lock)=>{drop(lock);break;}
            Err(_) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(150)),
            Err(e)=>return Err(format!("Original program did not exit: {e}").into()),
        }
    }
    if let Err(e)=swap(&target,&new,&backup){
        // The original was never replaced, or swap restored it.
        if regular(&target)&&!backup.exists(){
            let _=Command::new(&target).arg("--xar-updated").arg(name).current_dir(root).spawn();
            write_new(&dir.join("done"),b"rollback")?;
        }
        return Err(e);
    }
    let mut child=match Command::new(&target).arg("--xar-updated").arg(name).current_dir(root).spawn(){
        Ok(child)=>child,
        Err(e)=>{
            fs::rename(&target,&new)?;
            fs::rename(&backup,&target)?;
            let _=Command::new(&target).arg("--xar-updated").arg(name).current_dir(root).spawn();
            write_new(&dir.join("done"),b"rollback")?;
            return Err(format!("New version could not launch; original restored: {e}").into());
        }
    };
    let deadline=Instant::now()+Duration::from_secs(40);
    loop{
        if regular(&dir.join("ready")){
            fs::remove_file(&backup)?;
            write_new(&dir.join("done"),b"ok")?;
            return Ok(());
        }
        if child.try_wait()?.is_some(){
            fs::rename(&target,&new)?;
            fs::rename(&backup,&target)?;
            let _=Command::new(&target).arg("--xar-updated").arg(name).current_dir(root).spawn();
            write_new(&dir.join("done"),b"rollback")?;
            return Err("New version exited before its first frame; original restored".into());
        }
        if Instant::now()>=deadline{return Err(format!("New version did not confirm startup. Recovery copy retained in {}",dir.display()).into());}
        thread::sleep(Duration::from_millis(150));
    }
}
/// Entry point before any window or single-instance guard is created.
pub fn helper_mode()->bool{
    if std::env::args_os().nth(1).as_deref()!=Some(std::ffi::OsStr::new("--xar-update-helper")){return false;}
    #[cfg(windows)]
    if let Err(e)=helper(){
        rfd::MessageDialog::new().set_title(PRODUCT).set_description(e.to_string()).set_level(rfd::MessageLevel::Error).show();
    }
    true
}
/// Called after the new version has completed its first UI frame.
pub fn acknowledge_start(){
    static ONCE:OnceLock<()>=OnceLock::new();
    ONCE.get_or_init(||{
        let mut args=std::env::args_os().skip(1);
        if args.next().as_deref()!=Some(std::ffi::OsStr::new("--xar-updated")){return;}
        let Some(name)=args.next().and_then(|n|n.into_string().ok())else{return;};
        let Ok(dir)=stage_directory(&name)else{return;};
        if !regular(&dir.join("ready"))&&write_new(&dir.join("ready"),b"ready").is_err(){return;}
        thread::spawn(move||{
            for _ in 0..300{
                if regular(&dir.join("done"))&&!dir.join("old.exe").exists(){
                    // The helper may still hold its own executable for a short time.
                    for _ in 0..40{clean(&dir);if !dir.exists(){return;}thread::sleep(Duration::from_millis(250));}
                    return;
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
    });
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn stable_versions_are_numeric(){
        assert!(version("v0.10.0")>version("0.9.9"));
        assert_eq!(version("v1.2.3"),Some([1,2,3]));
        for invalid in ["v1.2.3-beta","v01.2.3","v1.2","../v1.2.3","v1.2.3.4"]{assert!(version(invalid).is_none());}
    }
    #[test]fn checksums_require_exact_unique_asset(){
        let h=sha(b"test");let text=format!("{h}  app.exe\n{h}  app.zip\n");
        assert_eq!(checksum(&text,"app.exe").unwrap(),h);
        assert!(checksum(&text,"other.exe").is_err());
        assert!(checksum(&format!("{text}{text}"),"app.exe").is_err());
        assert!(!valid_stage("../app"));assert!(valid_stage(&format!("{PREFIX}12-12345")));
    }
    #[test]fn swap_preserves_original_and_rejects_existing_backup(){
        let dir=std::env::temp_dir().join(format!("{PREFIX}{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let target=dir.join("app.exe");let new=dir.join("new.exe");let backup=dir.join("old.exe");
        fs::write(&target,b"old").unwrap();fs::write(&new,b"new").unwrap();
        swap(&target,&new,&backup).unwrap();
        assert_eq!(fs::read(&target).unwrap(),b"new");assert_eq!(fs::read(&backup).unwrap(),b"old");
        fs::write(&new,b"other").unwrap();assert!(swap(&target,&new,&backup).is_err());
        assert_eq!(fs::read(&target).unwrap(),b"new");
        for file in [target,new,backup]{fs::remove_file(file).unwrap();}fs::remove_dir(dir).unwrap();
    }
}
