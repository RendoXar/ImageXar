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
    pub fn install(&mut self,en:bool)->Result<()>{
        let State::Ready(p)=&self.state else{return Err("No verified update".into());};
        stage(p,en)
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
fn stage(p:&Package,en:bool)->Result<()>{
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
        Command::new(helper).arg("--xar-update-helper").arg(if en{"en"}else{"de"}).current_dir(root).spawn()?;
        *parent_lock=Some(lock);
        Ok(())
    })();
    if prepared.is_err(){clean(&dir);}
    prepared
}
#[cfg(not(windows))]
fn stage(_: &Package,_:bool)->Result<()>{Err("Windows required".into())}

// Do not overwrite any existing staging entry, including dangling links.
fn absent(path:&Path)->bool{
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn swap(target:&Path,new:&Path,backup:&Path)->Result<()>{
    if !regular(target)||!regular(new)||!absent(backup){return Err("Unsafe update paths".into());}
    fs::rename(target,backup)?;
    // If the second move fails, the caller restores from the still-intact backup.
    fs::rename(new,target)?;
    Ok(())
}
fn restore_previous(target:&Path,new:&Path,backup:&Path)->Result<()>{
    if !regular(backup){return Err("Recovery executable missing or unsafe".into());}
    let original=fs::read(backup)?;
    if !absent(target){
        if !regular(target)||!absent(new){return Err("Unsafe recovery paths; backup retained".into());}
        fs::rename(target,new)?;
    }
    // Keep an independent backup until the restored process confirms startup.
    write_new(target,&original)?;
    if fs::read(target)?!=original{return Err("Restored executable verification failed; backup retained".into());}
    Ok(())
}
#[derive(Debug,PartialEq,Eq)]
enum Startup{Ready,Exited,TimedOut}
fn wait_for_start(child:&mut std::process::Child,ready:&Path,timeout:Duration)->Result<Startup>{
    let deadline=Instant::now()+timeout;
    loop{
        if child.try_wait()?.is_some(){return Ok(Startup::Exited);}
        if regular(ready)&&fs::read(ready).is_ok_and(|bytes|bytes==b"ready"){return Ok(Startup::Ready);}
        if Instant::now()>=deadline{return Ok(Startup::TimedOut);}
        thread::sleep(Duration::from_millis(100));
    }
}
fn stop_child(child:&mut std::process::Child)->Result<()>{
    if child.try_wait()?.is_some(){return Ok(());}
    if let Err(e)=child.kill(){
        if child.try_wait()?.is_some(){return Ok(());}
        return Err(e.into());
    }
    let deadline=Instant::now()+Duration::from_secs(10);
    loop{
        if child.try_wait()?.is_some(){return Ok(());}
        if Instant::now()>=deadline{return Err("Child did not exit after termination; backup retained".into());}
        thread::sleep(Duration::from_millis(100));
    }
}
fn clear_ready(dir:&Path)->Result<()>{
    let ready=dir.join("ready");
    if !absent(&ready){
        if !regular(&ready){return Err("Unsafe startup marker".into());}
        fs::remove_file(ready)?;
    }
    Ok(())
}
fn finish(dir:&Path,outcome:&[u8])->Result<()>{
    let backup=dir.join("old.exe");
    if !absent(&backup)&&!regular(&backup){return Err("Unsafe recovery file".into());}
    // Cleanup in the acknowledged process requires done AND absence of the backup.
    // If the marker cannot be written, the backup remains intact.
    write_new(&dir.join("done"),outcome)?;
    if regular(&backup){fs::remove_file(backup)?;}
    Ok(())
}
#[cfg(windows)]
fn restart_original(dir:&Path,target:&Path,name:&str,en:bool,reason:&str)->Result<()>{
    let backup=dir.join("old.exe");
    if !absent(&backup){restore_previous(target,&dir.join("new.exe"),&backup)?;}
    if !regular(target){return Err("Original executable unavailable".into());}
    clear_ready(dir)?;
    let root=target.parent().ok_or("Missing program directory")?;
    let mut child=Command::new(target).arg("--xar-updated").arg(name)
        .arg("--xar-rollback").arg(if en{"en"}else{"de"}).arg(reason).current_dir(root).spawn()?;
    match wait_for_start(&mut child,&dir.join("ready"),Duration::from_secs(40))?{
        Startup::Ready=>finish(dir,b"rollback"),
        Startup::Exited=>Err(t(en,"Die wiederhergestellte Version wurde vor der Startbestätigung beendet.","The restored version exited before confirming startup.").into()),
        Startup::TimedOut=>{
            stop_child(&mut child)?;
            Err(t(en,"Die wiederhergestellte Version hat ihren Start nicht bestätigt.","The restored version did not confirm startup.").into())
        }
    }
}
#[cfg(windows)]
fn helper(en:bool)->Result<()>{
    use std::os::windows::fs::OpenOptionsExt;
    let exe=std::env::current_exe()?.canonicalize()?;
    let dir=exe.parent().ok_or("Missing helper directory")?;
    let name=dir.file_name().and_then(|n|n.to_str()).ok_or("Invalid helper directory")?;
    if exe.file_name().and_then(|n|n.to_str())!=Some("helper.exe")||!valid_stage(name){return Err("Invalid helper location".into());}
    let root=dir.parent().ok_or("Missing program directory")?;
    let target=root.join(EXE);let new=dir.join("new.exe");let backup=dir.join("old.exe");
    if !regular(&target)||!regular(&new)||!regular(&dir.join("expected.sha256"))
        ||!regular(&dir.join("wait.lock"))||!absent(&backup)||!absent(&dir.join("ready"))||!absent(&dir.join("done")){
        return Err("Incomplete or unsafe update".into());
    }
    let expected=fs::read_to_string(dir.join("expected.sha256"))?;
    let bytes=fs::read(&new)?;
    if bytes.len() as u64>MAX_EXE||!bytes.starts_with(b"MZ")||sha(&bytes)!=expected{
        return Err(t(en,"Die bereitgestellte EXE hat die Integritätsprüfung nicht bestanden.","Staged update failed verification.").into());
    }
    let deadline=Instant::now()+Duration::from_secs(60);
    loop{
        match fs::OpenOptions::new().read(true).write(true).share_mode(0).open(dir.join("wait.lock")){
            Ok(lock)=>{drop(lock);break;}
            Err(_) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(150)),
            Err(e)=>return Err(format!("{}: {e}",t(en,"Das ursprüngliche Programm wurde nicht beendet","Original program did not exit")).into()),
        }
    }
    if let Err(e)=swap(&target,&new,&backup){
        let reason=format!("{}: {e}",t(en,"Dateiaustausch fehlgeschlagen","Executable replacement failed"));
        return restart_original(dir,&target,name,en,&reason);
    }
    let mut child=match Command::new(&target).arg("--xar-updated").arg(name).current_dir(root).spawn(){
        Ok(child)=>child,
        Err(e)=>{
            let reason=format!("{}: {e}",t(en,"Die neue Version konnte nicht gestartet werden","The new version could not launch"));
            return restart_original(dir,&target,name,en,&reason);
        }
    };
    let reason=match wait_for_start(&mut child,&dir.join("ready"),Duration::from_secs(40)){
        Ok(Startup::Ready)=>return finish(dir,b"ok"),
        Ok(Startup::Exited)=>t(en,"Die neue Version wurde vor der Startbestätigung beendet.","The new version exited before confirming startup.").to_owned(),
        Ok(Startup::TimedOut)=>t(en,"Die neue Version hat den Start nicht innerhalb von 40 Sekunden bestätigt.","The new version did not confirm startup within 40 seconds.").to_owned(),
        Err(e)=>format!("{}: {e}",t(en,"Die Startüberwachung ist fehlgeschlagen","Startup monitoring failed")),
    };
    // Only the specific child we launched may be stopped. Never kill by name.
    // Do not touch the installed executable if its process cannot be stopped.
    stop_child(&mut child)?;
    restart_original(dir,&target,name,en,&reason)
}
/// Entry point before any window or single-instance guard is created.
pub fn helper_mode()->bool{
    let mut args=std::env::args_os().skip(1);
    if args.next().as_deref()!=Some(std::ffi::OsStr::new("--xar-update-helper")){return false;}
    #[cfg(windows)]{
        let en=args.next().as_deref()!=Some(std::ffi::OsStr::new("de"));
        if let Err(e)=helper(en){
            let path=std::env::current_exe().ok().and_then(|p|p.parent().map(Path::to_path_buf));
            let detail=match path{Some(p)=>format!("{}\n{}\n\n{e}\n\n{}",t(en,"Das Update konnte nicht sicher abgeschlossen werden.","The update could not be completed safely."),t(en,"Falls old.exe vorhanden ist, diese Sicherung nicht löschen. Vor einer manuellen Wiederherstellung alle betroffenen Prozesse schließen.","If old.exe exists, retain that recovery copy. Close all affected processes before manual recovery."),p.display()),None=>e.to_string()};
            rfd::MessageDialog::new().set_title(t(en,"Xar-Update fehlgeschlagen","Xar update failed")).set_description(detail).set_level(rfd::MessageLevel::Error).show();
        }
    }
    true
}
/// Called after the new or restored version has completed its first UI frame.
pub fn acknowledge_start(){
    static ONCE:OnceLock<()>=OnceLock::new();
    ONCE.get_or_init(||{
        let mut args=std::env::args_os().skip(1);
        if args.next().as_deref()!=Some(std::ffi::OsStr::new("--xar-updated")){return;}
        let Some(name)=args.next().and_then(|n|n.into_string().ok())else{return;};
        let Ok(dir)=stage_directory(&name)else{return;};
        let rollback=if args.next().as_deref()==Some(std::ffi::OsStr::new("--xar-rollback")){
            let en=args.next().as_deref()!=Some(std::ffi::OsStr::new("de"));
            Some((en,args.next().map(|s|s.to_string_lossy().into_owned()).unwrap_or_default()))
        }else{None};
        let ready=dir.join("ready");
        if !regular(&ready)&&write_new(&ready,b"ready").is_err(){return;}
        thread::spawn(move||{
            for _ in 0..300{
                if regular(&dir.join("done"))&&absent(&dir.join("old.exe")){
                    let confirmed_rollback=fs::read(dir.join("done")).is_ok_and(|b|b==b"rollback");
                    // The helper exits without showing a blocking rollback dialog.
                    // Retry while Windows still holds the helper executable open.
                    for _ in 0..40{clean(&dir);if !dir.exists(){break;}thread::sleep(Duration::from_millis(250));}
                    if let Some((en,reason))=rollback{
                        if confirmed_rollback{
                            let mut message=format!("{}\n\n{reason}",t(en,"Das Update ist fehlgeschlagen. Die vorherige Version wurde wiederhergestellt und gestartet.","The update failed. The previous version was restored and restarted."));
                            if dir.exists(){message.push_str(&format!("\n\n{}: {}",t(en,"Temporäre Dateien konnten nicht vollständig entfernt werden","Temporary files could not be fully removed"),dir.display()));}
                            rfd::MessageDialog::new().set_title(PRODUCT).set_description(message).set_level(rfd::MessageLevel::Warning).show();
                        }
                    }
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

    fn test_directory(label:&str)->PathBuf{
        let dir=std::env::temp_dir().join(format!("{PREFIX}{}-{}-{label}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();dir
    }
    #[test]fn restore_retains_backup_until_confirmed(){
        let dir=test_directory("restore");
        let target=dir.join("app.exe");let new=dir.join("new.exe");let backup=dir.join("old.exe");
        fs::write(&target,b"previous").unwrap();fs::write(&new,b"replacement").unwrap();
        swap(&target,&new,&backup).unwrap();
        restore_previous(&target,&new,&backup).unwrap();
        assert_eq!(fs::read(&target).unwrap(),b"previous");
        assert_eq!(fs::read(&backup).unwrap(),b"previous");
        assert_eq!(fs::read(&new).unwrap(),b"replacement");
        finish(&dir,b"rollback").unwrap();
        assert!(absent(&backup));assert_eq!(fs::read(dir.join("done")).unwrap(),b"rollback");
        clean(&dir);fs::remove_file(target).unwrap();fs::remove_dir(dir).unwrap();
    }
    #[test]fn restore_conflict_and_failed_commit_keep_backup(){
        let dir=test_directory("conflict");
        let target=dir.join("app.exe");let new=dir.join("new.exe");let backup=dir.join("old.exe");
        fs::write(&target,b"replacement").unwrap();fs::write(&new,b"unknown").unwrap();fs::write(&backup,b"previous").unwrap();
        assert!(restore_previous(&target,&new,&backup).is_err());
        assert_eq!(fs::read(&target).unwrap(),b"replacement");assert_eq!(fs::read(&backup).unwrap(),b"previous");
        fs::write(dir.join("done"),b"occupied").unwrap();
        assert!(finish(&dir,b"rollback").is_err());assert_eq!(fs::read(&backup).unwrap(),b"previous");
        fs::remove_dir_all(dir).unwrap(); // isolated test-owned directory only
    }
    #[test]fn restore_after_interrupted_swap(){
        let dir=test_directory("interrupted");
        let target=dir.join("app.exe");let new=dir.join("new.exe");let backup=dir.join("old.exe");
        fs::write(&backup,b"previous").unwrap();fs::write(&new,b"replacement").unwrap();
        restore_previous(&target,&new,&backup).unwrap();
        assert_eq!(fs::read(&target).unwrap(),b"previous");assert_eq!(fs::read(&backup).unwrap(),b"previous");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn cleanup_never_deletes_backup_or_unknown_files(){
        let dir=test_directory("clean");
        fs::write(dir.join("old.exe"),b"previous").unwrap();fs::write(dir.join("foreign.txt"),b"keep").unwrap();
        for name in ["helper.exe","new.exe","expected.sha256","wait.lock","ready","done"]{fs::write(dir.join(name),b"test").unwrap();}
        clean(&dir);
        assert_eq!(fs::read(dir.join("old.exe")).unwrap(),b"previous");
        assert_eq!(fs::read(dir.join("foreign.txt")).unwrap(),b"keep");
        assert_eq!(fs::read_dir(&dir).unwrap().count(),2);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn child_fixture(){
        let Ok(mode)=std::env::var("XAR_TEST_CHILD_MODE")else{return;};
        if mode=="ready"{
            let path=std::env::var_os("XAR_TEST_READY").unwrap();
            write_new(Path::new(&path),b"ready").unwrap();
        }
        if mode!="exit"{thread::sleep(Duration::from_secs(30));}
    }
    fn test_child(mode:&str,ready:&Path)->std::process::Child{
        Command::new(std::env::current_exe().unwrap()).args(["--exact","updater::tests::child_fixture","--nocapture"])
            .env("XAR_TEST_CHILD_MODE",mode).env("XAR_TEST_READY",ready)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap()
    }
    #[test]fn detects_early_exit(){
        let dir=test_directory("exit");let ready=dir.join("ready");
        let mut child=test_child("exit",&ready);
        let result=wait_for_start(&mut child,&ready,Duration::from_secs(10));
        stop_child(&mut child).unwrap();
        assert_eq!(result.unwrap(),Startup::Exited);
        fs::remove_dir(dir).unwrap();
    }
    #[test]fn detects_timeout_and_stops_only_launched_child(){
        let dir=test_directory("timeout");let ready=dir.join("ready");
        let mut child=test_child("hang",&ready);
        let result=wait_for_start(&mut child,&ready,Duration::from_millis(350));
        stop_child(&mut child).unwrap();
        assert_eq!(result.unwrap(),Startup::TimedOut);
        assert!(child.try_wait().unwrap().is_some());assert!(absent(&ready));
        fs::remove_dir(dir).unwrap();
    }
    #[test]fn accepts_real_startup_marker(){
        let dir=test_directory("ready");let ready=dir.join("ready");
        let mut child=test_child("ready",&ready);
        let result=wait_for_start(&mut child,&ready,Duration::from_secs(10));
        stop_child(&mut child).unwrap();
        assert_eq!(result.unwrap(),Startup::Ready);
        clear_ready(&dir).unwrap();assert!(absent(&ready));
        fs::remove_dir(dir).unwrap();
    }
}
