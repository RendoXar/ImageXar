//! Execute one checked, immutable job snapshot. Call on a worker thread.
//! No GUI, permanent history or preference mutation.
use crate::{job::{OutputKey,SourceStamp},preflight::CheckedJob,
    processing::{self,ExportProgress,OutputJob,OutputReceipt}};
use std::{collections::BTreeMap,path::{Path,PathBuf}};

/// Confirmation is required separately for each checked job with archiving enabled.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ArchiveConsent { NotRequested, Confirmed }
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum OutputState { Pending, Running, Succeeded(OutputReceipt), Failed(String), NotRun }
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum ArchiveState { NotRequested, Retained, Archived(PathBuf), Failed(String) }
#[derive(Debug,Clone)]
pub struct OutputResult {
    pub key:OutputKey,
    pub config:OutputJob,
    pub state:OutputState,
}
#[derive(Debug,Clone)]
pub struct SourceResult {
    pub source:PathBuf,
    pub stamp:SourceStamp,
    pub outputs:Vec<OutputResult>,
    pub archive:ArchiveState,
}
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq)]
pub struct Progress {
    pub total:usize,
    pub successful:usize,
    pub failed:usize,
    pub not_run:usize,
    pub sources_total:usize,
    pub sources_finished:usize,
}
impl Progress {
    pub fn processed(&self)->usize{self.successful+self.failed}
}
#[derive(Debug,Clone)]
pub enum Event {
    Output{key:OutputKey,state:OutputState,progress:Progress},
    SourceFinished{source:PathBuf,archive:ArchiveState,progress:Progress},
}
#[derive(Debug)]
pub struct ExecutionReport {
    pub sources:Vec<SourceResult>,
    pub progress:Progress,
    pub cancelled:bool,
    pub archive_destination:Option<PathBuf>,
}
fn same_directory(a:&Path,b:&Path)->bool{
    #[cfg(windows)]
    {a.to_string_lossy().to_lowercase()==b.to_string_lossy().to_lowercase()}
    #[cfg(not(windows))]
    {a==b}
}
fn validate_archive(checked:&CheckedJob)->processing::Result<()>{
    let Some(archive)=checked.archive()else{return Ok(());};
    let actual=archive.canonicalize()?;
    if actual!=archive||!actual.is_dir(){return Err("Archive directory changed after preflight".into());}
    for (key,_,output) in checked.outputs(){
        let parent=key.source.parent().ok_or("Missing source directory")?.canonicalize()?;
        let target=output.output.canonicalize()?;
        if same_directory(&actual,&parent)||same_directory(&actual,&target){
            return Err("Archive conflicts with a source or output directory".into());
        }
    }
    Ok(())
}
fn transition(result:&mut OutputResult,state:OutputState,progress:&mut Progress,notify:&mut impl FnMut(Event)){
    match &state{
        OutputState::Succeeded(_)=>progress.successful+=1,
        OutputState::Failed(_)=>progress.failed+=1,
        OutputState::NotRun=>progress.not_run+=1,
        _=>{},
    }
    result.state=state;
    notify(Event::Output{key:result.key.clone(),state:result.state.clone(),progress:*progress});
}
/// Execute only a successful preflight snapshot; it cannot be altered by later UI edits.
/// Runtime errors are recorded per output, with original relocation reported separately.
pub fn execute(checked:CheckedJob,consent:ArchiveConsent,cancel:impl Fn()->bool,
    mut notify:impl FnMut(Event))->processing::Result<ExecutionReport>{
    if checked.archive().is_some()!=(consent==ArchiveConsent::Confirmed){
        return Err("Explicit archive consent must match the checked job".into());
    }
    validate_archive(&checked)?;
    let archive=checked.archive().map(Path::to_path_buf);
    let mut groups:BTreeMap<PathBuf,SourceResult>=BTreeMap::new();
    for (key,stamp,config) in checked.outputs(){
        let group=groups.entry(key.source.clone()).or_insert_with(||SourceResult{
            source:key.source.clone(),stamp:*stamp,outputs:Vec::new(),
            archive:if archive.is_some(){ArchiveState::Retained}else{ArchiveState::NotRequested},
        });
        if group.stamp!=*stamp{return Err("Conflicting source identities in checked job".into());}
        group.outputs.push(OutputResult{key:key.clone(),config:config.clone(),state:OutputState::Pending});
    }
    let mut progress=Progress{total:checked.outputs().len(),sources_total:groups.len(),..Default::default()};
    let mut stopped=false;
    let mut sources=Vec::with_capacity(groups.len());
    for (_,mut source) in groups{
        if stopped||cancel(){stopped=true;}
        if !stopped{
            let jobs:Vec<_>=source.outputs.iter().map(|o|o.config.clone()).collect();
            let result=processing::export_many_checked(&source.source,&jobs,archive.as_deref(),
                source.stamp.digest,&cancel,|event|{
                    let (i,state)=match event{
                        ExportProgress::Started(i)=>(i,OutputState::Running),
                        ExportProgress::Succeeded(i,receipt)=>(i,OutputState::Succeeded(receipt)),
                        ExportProgress::Failed(i,error)=>(i,OutputState::Failed(error)),
                    };
                    transition(&mut source.outputs[i],state,&mut progress,&mut notify);
                });
            match result{
                Ok(result)=>{
                    stopped|=result.cancelled;
                    if let Some(path)=result.original{source.archive=ArchiveState::Archived(path);}
                    else if let Some(error)=result.move_error{source.archive=ArchiveState::Failed(error);}
                }
                Err(error)=>{
                    // A source-level runtime failure means its pending outputs cannot run.
                    let detail=error.to_string();
                    for output in &mut source.outputs{
                        if matches!(output.state,OutputState::Pending|OutputState::Running){
                            transition(output,OutputState::Failed(detail.clone()),&mut progress,&mut notify);
                        }
                    }
                }
            }
        }
        for output in &mut source.outputs{
            if matches!(output.state,OutputState::Pending|OutputState::Running){
                transition(output,OutputState::NotRun,&mut progress,&mut notify);
            }
        }
        progress.sources_finished+=1;
        notify(Event::SourceFinished{source:source.source.clone(),archive:source.archive.clone(),progress});
        sources.push(source);
    }
    Ok(ExecutionReport{sources,progress,cancelled:stopped,archive_destination:archive})
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{job::Job,preferences::OutputProfile,preflight::{check,ArchiveRequest},
        processing::{Settings,Resize,Format}};
    use std::{cell::Cell,fs,sync::atomic::{AtomicU64,Ordering}};
    static NEXT:AtomicU64=AtomicU64::new(0);
    struct Fixture{root:PathBuf,source:PathBuf,a:PathBuf,b:PathBuf,archive:PathBuf}
    impl Fixture{
        fn new()->Self{
            let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let root=std::env::temp_dir().join(format!("imagexar-execution-{}-{nonce}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&root).unwrap();
            let a=root.join("a");let b=root.join("b");let archive=root.join("archive");
            for dir in [&a,&b,&archive]{fs::create_dir(dir).unwrap();}
            let source=root.join("original.png");
            image::DynamicImage::new_rgba8(40,20).save(&source).unwrap();
            Self{root,source,a,b,archive}
        }
        fn checked(&self,archive:bool)->CheckedJob{
            let mut j=Job::default();
            let mut ids=Vec::new();
            for (name,dir,w,h) in [("Card",&self.a,10,10),("Cover",&self.b,10,15)]{
                ids.push(j.add_profile(&OutputProfile{name:name.into(),output:Some(dir.clone()),
                    settings:Settings{width:w,height:h,resize:Resize::Crop,format:Format::Png,..Default::default()},
                    ..Default::default()}).unwrap());
            }
            j.set_source(self.source.clone(),Some(SourceStamp::inspect(&self.source).unwrap()));
            j.set_active(&ids).unwrap();
            check(&j,None,if archive{ArchiveRequest::Enabled(Some(&self.archive))}else{ArchiveRequest::Disabled}).into_checked().unwrap()
        }
    }
    impl Drop for Fixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.root);}}
    #[test]
    fn archive_requires_consent_before_any_write(){
        let f=Fixture::new();let c=f.checked(true);
        assert!(execute(c,ArchiveConsent::NotRequested,||false,|_|{}).is_err());
        assert!(f.source.exists()&&fs::read_dir(&f.a).unwrap().next().is_none());
    }
    #[test]
    fn changed_source_after_preflight_never_exports_or_archives(){
        let f=Fixture::new();let c=f.checked(true);
        image::DynamicImage::new_rgb8(40,20).save(&f.source).unwrap();
        let changed=fs::read(&f.source).unwrap();
        let report=execute(c,ArchiveConsent::Confirmed,||false,|_|{}).unwrap();
        assert_eq!(report.progress.failed,2);
        assert_eq!(report.sources[0].archive,ArchiveState::Retained);
        assert_eq!(fs::read(&f.source).unwrap(),changed);
        assert!(fs::read_dir(&f.a).unwrap().next().is_none()&&fs::read_dir(&f.archive).unwrap().next().is_none());
    }
    #[test]
    fn successful_outputs_have_receipts_progress_and_verified_archive(){
        let f=Fixture::new();let original=fs::read(&f.source).unwrap();let c=f.checked(true);
        let mut completed=Vec::new();
        let r=execute(c,ArchiveConsent::Confirmed,||false,|e|{
            if let Event::Output{state:OutputState::Succeeded(_),progress,..}=e{completed.push(progress.successful);}
        }).unwrap();
        assert_eq!(completed,vec![1,2]);assert_eq!(r.progress.processed(),2);
        assert_eq!(r.progress.failed,0);assert_eq!(r.progress.sources_finished,1);
        for (result,dimensions) in r.sources[0].outputs.iter().zip([(10,10),(10,15)]){
            let OutputState::Succeeded(receipt)=&result.state else{panic!("Export failed")};
            assert_eq!(processing::file_digest(&receipt.path).unwrap(),receipt.digest);
            let image=image::open(&receipt.path).unwrap();
            assert_eq!((image.width(),image.height()),dimensions);
        }
        let ArchiveState::Archived(path)=&r.sources[0].archive else{panic!("Archive failed")};
        assert_eq!(fs::read(path).unwrap(),original);assert!(!f.source.exists());
    }
    #[test]
    fn cancellation_after_first_output_retains_source(){
        let f=Fixture::new();let c=f.checked(true);let stop=Cell::new(false);
        let r=execute(c,ArchiveConsent::Confirmed,||stop.get(),|e|{
            if matches!(e,Event::Output{state:OutputState::Succeeded(_),..}){stop.set(true);}
        }).unwrap();
        assert!(r.cancelled);assert_eq!(r.progress.successful,1);assert_eq!(r.progress.not_run,1);
        assert_eq!(r.sources[0].archive,ArchiveState::Retained);assert!(f.source.exists());
        assert!(fs::read_dir(&f.b).unwrap().next().is_none());
    }
    #[test]
    fn runtime_destination_failure_retains_first_export_and_source(){
        let f=Fixture::new();let c=f.checked(true);
        let r=execute(c,ArchiveConsent::Confirmed,||false,|e|{
            if matches!(e,Event::Output{state:OutputState::Succeeded(_),..}){fs::remove_dir(&f.b).unwrap();}
        }).unwrap();
        assert_eq!(r.progress.successful,1);assert_eq!(r.progress.failed,1);
        assert_eq!(r.sources[0].archive,ArchiveState::Retained);
        assert!(f.source.exists()&&fs::read_dir(&f.a).unwrap().count()==1);
    }
    #[test]
    fn changed_export_prevents_archive(){
        let f=Fixture::new();let c=f.checked(true);
        let r=execute(c,ArchiveConsent::Confirmed,||false,|e|{
            if let Event::Output{state:OutputState::Succeeded(receipt),progress,..}=e{
                if progress.successful==2{fs::write(receipt.path,b"changed").unwrap();}
            }
        }).unwrap();
        assert_eq!(r.progress.successful,2);
        assert!(matches!(r.sources[0].archive,ArchiveState::Failed(_)));
        assert!(f.source.exists()&&fs::read_dir(&f.archive).unwrap().next().is_none());
    }
}
