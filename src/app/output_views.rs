//! Output configuration, preflight and result views. Job state remains owned by ImageXar.
use super::*;

impl ImageXar {
    pub(super) fn check_workspace(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let (ready, total) = self.prepared_count();
        theme::heading(ui, l.t("Auftragsprüfung", "Job check"));
        ui.label(
            RichText::new(format!(
                "{} {} · {ready}/{total} {}",
                self.files.len(),
                l.t("Originale", "originals"),
                l.t("Ausgaben vorbereitet", "outputs prepared")
            ))
            .color(theme::MUTED),
        );
        if self.busy() {
            ui.spinner();
            ui.label(if self.executing {
                l.t("Auftrag läuft …", "Job running …")
            } else {
                l.t("Prüfung läuft …", "Checking …")
            });
            return;
        }
        if self.findings.iter().any(|f| f.blocking) {
            ui.label(
                RichText::new(l.t(
                    "Dateisystemprüfung fehlgeschlagen – Konflikte beheben und erneut prüfen.",
                    "Filesystem check failed – resolve conflicts and check again.",
                ))
                .color(theme::ERROR),
            );
        }
        if total == 0 && self.checked.is_none() {
            ui.label(l.t(
                "Bilder importieren und Ausgabeprofile aktivieren.",
                "Import images and activate output profiles.",
            ));
        }
        if self.checked.is_some() {
            ui.label(RichText::new(l.t("Auftrag geprüft. Prüfe die folgende Zusammenfassung und konvertiere ausdrücklich.","Job checked. Review the summary below and explicitly convert.")).color(theme::SUCCESS));
        }
        let can_edit = self.editable();
        ui.add_enabled_ui(can_edit, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(l.t("Standard-Zielordner", "Default destination"));
                if ui
                    .button(
                        self.output
                            .as_deref()
                            .map(display_path)
                            .unwrap_or_else(|| l.t("Ordner wählen …", "Choose folder …").into()),
                    )
                    .clicked()
                {
                    self.choose_output();
                }
            });
            if ui
                .checkbox(
                    &mut self.move_original,
                    l.t(
                        "Originale erst nach allen erfolgreichen Ausgaben archivieren",
                        "Archive originals only after all outputs succeed",
                    ),
                )
                .changed()
            {
                self.findings.clear();
            }
            if self.move_original {
                ui.horizontal_wrapped(|ui| {
                    ui.label(l.t("Originalordner", "Originals folder"));
                    if ui
                        .button(
                            self.prefs
                                .archive
                                .as_deref()
                                .map(display_path)
                                .unwrap_or_else(|| {
                                    l.t("Ordner wählen …", "Choose folder …").into()
                                }),
                        )
                        .clicked()
                    {
                        self.choose_archive();
                    }
                });
            }
        });
        ui.label(
            RichText::new(if self.move_original {
                l.t(
                    "Archivierung erfordert eine zusätzliche Bestätigung.",
                    "Archiving requires additional consent.",
                )
            } else {
                l.t(
                    "Originale bleiben unverändert am bisherigen Ort.",
                    "Originals remain unchanged in their current location.",
                )
            })
            .small()
            .color(theme::MUTED),
        );
        ui.add_space(8.0);
        let mut jump = None;
        let mut source_jump = None;
        let mut folders = false;
        let mut profile_edit = None;
        egui::ScrollArea::vertical().id_salt("job-check-scroll").show(ui,|ui|{
            let collisions=self.findings.iter().filter(|f|f.code==Code::NameCollision&&matches!(f.scope,Scope::Output(_))).count();
            if collisions>0{
                ui.label(RichText::new(format!("{}: {collisions} · {}",l.t("Namenskonflikte","Name collisions"),l.t("Neue Dateien werden nummeriert.","New files will be numbered."))).color(theme::WARNING));
            }
            for finding in &self.findings{
                if finding.code==Code::NameCollision&&matches!(finding.scope,Scope::Output(_)){continue;}
                let target=match &finding.scope{
                    Scope::Output(key)=>format!("{} · {}",filename(&key.source),self.profile_key(key.profile).map(|k|self.profile_name(k)).unwrap_or_default()),
                    Scope::Source(path)|Scope::Directory(path)=>display_path(path),
                    Scope::Archive=>l.t("Originalordner","Originals folder").into(),
                    Scope::Job=>l.t("Auftrag","Job").into(),
                };
                let detail=match finding.code{
                    Code::Preparation(r)=>self.readiness_text(r),
                    Code::SourceChanged=>l.t("Original verändert – neu prüfen","Original changed – inspect again").into(),
                    Code::SourceUnreadable=>l.t("Original nicht lesbar","Source unreadable").into(),
                    Code::MissingDirectory|Code::ArchiveMissing=>l.t("Ordner nicht verfügbar","Folder unavailable").into(),
                    Code::ArchiveConflict=>l.t("Originalordner kollidiert mit Quelle oder Ausgabe","Archive conflicts with source or output").into(),
                    Code::NameCollision=>l.t("Namenskonflikt – sichere Nummerierung","Name collision – safe numbering").into(),
                    Code::SpaceUnknown=>l.t("Freier Speicherplatz unbekannt","Free space unknown").into(),
                    Code::SpaceEstimateLow=>l.t("Geschätzter Speicherbedarf möglicherweise zu hoch","Estimated storage may exceed available space").into(),
                    Code::InvalidFilename=>l.t("Ungültiger Dateiname","Invalid filename").into(),
                    Code::NotWritable=>l.t("Schreibprüfung fehlgeschlagen","Write check failed").into(),
                    Code::EmptyJob=>l.t("Keine aktiven Ausgaben","No active outputs").into(),
                };
                ui.label(RichText::new(format!("{target}: {detail}")).color(if finding.blocking{theme::ERROR}else{theme::WARNING}))
                    .on_hover_text(&finding.detail);
                if finding.blocking&&self.checked.is_none()&&ui.small_button(l.t("Problem beheben","Resolve")).clicked(){
                    match &finding.scope{
                        Scope::Output(key)=>{
                            if matches!(finding.code,Code::MissingDirectory|Code::InvalidFilename){
                                jump=Some(key.clone());profile_edit=self.profile_key(key.profile);
                            }else{jump=Some(key.clone());}
                        }
                        Scope::Source(path)=>source_jump=Some(path.clone()),
                        Scope::Archive|Scope::Directory(_)=>folders=true,
                        Scope::Job=>{}
                    }
                }
            }
            theme::heading(ui,l.t("Geplante Dateien","Planned files"));
            ui.label(RichText::new(l.t("Maße zeigen die tatsächliche Ausgabe. Einpassen nutzt Zielmaße als Obergrenze.","Dimensions show the actual output. Fit uses target dimensions as an upper limit.")).small().color(theme::MUTED));
            // Bounded paging lets the user inspect every planned output.
            const PAGE:usize=50;
            let keys:Vec<_>=self.job.active_keys().cloned().collect();
            let last=keys.len().saturating_sub(1)/PAGE;
            self.review_page=self.review_page.min(last);
            if last>0{
                ui.horizontal(|ui|{
                    if ui.add_enabled(self.review_page>0,egui::Button::new("‹")).clicked(){self.review_page-=1;}
                    ui.label(format!("{} / {}",self.review_page+1,last+1));
                    if ui.add_enabled(self.review_page<last,egui::Button::new("›")).clicked(){self.review_page+=1;}
                });
            }
            let mut last_source:Option<&Path>=None;
            for key in keys.iter().skip(self.review_page*PAGE).take(PAGE){
                let Some(p)=self.job.output(key)else{continue;};
                if last_source!=Some(key.source.as_path()){
                    ui.add_space(4.0);
                    ui.label(RichText::new(filename(&key.source)).strong()).on_hover_text(display_path(&key.source));
                    last_source=Some(key.source.as_path());
                }
                let Some(r)=self.job.readiness(key,self.output.as_deref())else{continue;};
                let name=self.profile_key(key.profile).map(|k|self.profile_name(k)).unwrap_or_default();
                let config=p.config();
                ui.push_id((&key.source,key.profile),|ui|{
                    ui.horizontal_wrapped(|ui|{
                        ui.label(RichText::new(name).strong());
                        match r{
                            Readiness::Ready(g)=>{
                                ui.label(RichText::new(format!("{} × {} px · {}",g.output.0,g.output.1,config.settings.format.label())).color(theme::SUCCESS));
                                if config.settings.resize==Resize::Fit&&g.output!=(config.settings.width,config.settings.height){
                                    ui.label(RichText::new(format!("{} {} × {}",l.t("max.","max."),config.settings.width,config.settings.height)).small().color(theme::MUTED));
                                }
                                if let Some(stamp)=self.job.source_stamp(&key.source){
                                    if geometry_upscaled(g,stamp.dimensions){
                                        ui.label(RichText::new(l.t("Wird hochskaliert","Will be upscaled")).small().color(theme::WARNING));
                                    }
                                }
                            }
                            _=>{
                                ui.label(RichText::new(self.readiness_text(r)).color(theme::WARNING));
                                if can_edit&&ui.small_button(l.t("Beheben","Resolve")).clicked(){
                                    if r==Readiness::MissingDestination{folders=true;}else{jump=Some(key.clone());}
                                }
                            }
                        }
                    });
                    let dest=config.output.as_deref().or(self.output.as_deref());
                    let planned=key.source.file_stem().map(|stem|format!("{}{}.{}",stem.to_string_lossy(),config.suffix,config.settings.format.extension())).unwrap_or_default();
                    ui.horizontal_wrapped(|ui|{
                        ui.label(RichText::new(format!("{planned} · {}",resize_label(l,config.settings.resize))).small().color(theme::TEXT));
                        let numbered=self.findings.iter().any(|f|f.code==Code::NameCollision&&matches!(&f.scope,Scope::Output(k) if k==key));
                        if numbered{
                            ui.label(RichText::new(l.t("wird nummeriert","will be numbered")).small().color(theme::WARNING));
                        }
                    });
                    if config.output.is_some(){
                        ui.label(RichText::new(dest.map(display_path).unwrap_or_else(||l.t("Zielordner fehlt","Missing destination").into())).small().color(theme::MUTED));
                    }else if dest.is_some(){
                        ui.label(RichText::new(l.t("Standardziel","Default destination")).small().color(theme::MUTED));
                    }
                    ui.add_space(2.0);
                });
            }
            if last>0&&can_edit{
                if let Some((index,_))=keys.iter().enumerate().find(|(_,key)|!matches!(self.job.readiness(key,self.output.as_deref()),Some(Readiness::Ready(_)))){
                    if ui.button(l.t("Zur ersten offenen Ausgabe","Show first unprepared output")).clicked(){self.review_page=index/PAGE;}
                }
            }
        });
        if self.editable() {
            if folders {
                self.open_management(Workspace::Folders);
            }
            if let Some(path) = source_jump {
                if let Some(i) = self.files.iter().position(|p| p == &path) {
                    self.selected = Some(i);
                    self.strip_start = i;
                    self.preview = None;
                    self.workspace = Workspace::Preview;
                    self.management_return = None;
                    self.queue_preview();
                }
            }
            if let Some(key) = jump {
                self.jump_to_output(&key);
            }
            if let Some(key) = profile_edit {
                self.open_temporary(key, true);
            }
        }
    }

    pub(super) fn results_workspace(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        theme::heading(ui, l.t("Ergebnisse", "Results"));
        if self.executing || self.worker_failed || self.report.is_none() {
            ui.label(RichText::new(&self.status).color(if self.status_error {
                theme::ERROR
            } else {
                theme::MUTED
            }));
        }
        if !self.busy()
            && !self.worker_failed
            && self.report.as_ref().is_some_and(|r| r.can_retry())
            && ui
                .button(l.t("Offene Ausgaben wiederholen", "Retry unfinished outputs"))
                .clicked()
        {
            self.request_retry(ctx);
        }
        egui::ScrollArea::vertical()
            .id_salt("results-workspace")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(920.0);
                if self.executing || self.worker_failed {
                    for (name, error) in &self.results {
                        ui.label(RichText::new(name).color(if *error {
                            theme::ERROR
                        } else {
                            theme::TEXT
                        }));
                    }
                } else if let Some(report) = &self.report {
                    let p = report.progress;
                    ui.horizontal_wrapped(|ui| {
                        for (n, label, color) in [
                            (
                                p.successful,
                                l.t("Erfolgreich", "Successful"),
                                theme::SUCCESS,
                            ),
                            (
                                p.failed,
                                l.t("Fehler", "Failed"),
                                if p.failed > 0 {
                                    theme::ERROR
                                } else {
                                    theme::MUTED
                                },
                            ),
                            (
                                p.not_run,
                                l.t("Offen", "Not run"),
                                if p.not_run > 0 {
                                    theme::WARNING
                                } else {
                                    theme::MUTED
                                },
                            ),
                        ] {
                            ui.vertical(|ui| {
                                ui.set_min_width(92.0);
                                ui.label(
                                    RichText::new(n.to_string())
                                        .font(theme::bold(25.0))
                                        .color(color),
                                );
                                ui.label(RichText::new(label).small().color(theme::MUTED));
                            });
                            ui.add_space(18.0);
                        }
                        if report.cancelled {
                            ui.label(
                                RichText::new(l.t("Abgebrochen", "Cancelled"))
                                    .color(theme::WARNING),
                            );
                        }
                    });
                    ui.add_space(14.0);
                    for source in &report.sources {
                        ui.push_id(&source.source, |ui| {
                            ui.label(RichText::new(filename(&source.source)).strong())
                                .on_hover_text(display_path(&source.source));
                            ui.add_space(3.0);
                            for output in &source.outputs {
                                ui.push_id(output.key.profile, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let (label, color) = match &output.state {
                                            OutputState::Succeeded(_) => {
                                                (l.t("Erfolgreich", "Successful"), theme::SUCCESS)
                                            }
                                            OutputState::Failed(_) => {
                                                (l.t("Fehler", "Failed"), theme::ERROR)
                                            }
                                            OutputState::Invalidated(_, _) => (
                                                l.t("Datei verändert", "File changed"),
                                                theme::ERROR,
                                            ),
                                            OutputState::NotRun => {
                                                (l.t("Nicht ausgeführt", "Not run"), theme::MUTED)
                                            }
                                            _ => (l.t("Ausstehend", "Pending"), theme::MUTED),
                                        };
                                        ui.label(RichText::new(label).small().color(color));
                                        ui.label(RichText::new(&output.config.name).strong());
                                        if let Ok(g) = processing::plan_geometry(
                                            source.stamp.dimensions.0,
                                            source.stamp.dimensions.1,
                                            &output.config.settings,
                                            output.config.crop,
                                        ) {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} × {} px · {}",
                                                    g.output.0,
                                                    g.output.1,
                                                    output.config.settings.format.label()
                                                ))
                                                .small()
                                                .color(theme::MUTED),
                                            );
                                        }
                                    });
                                    match &output.state {
                                        OutputState::Succeeded(r) => {
                                            ui.label(
                                                RichText::new(filename(&r.path))
                                                    .small()
                                                    .color(theme::TEXT),
                                            )
                                            .on_hover_text(display_path(&r.path));
                                        }
                                        OutputState::Failed(e) => {
                                            ui.label(
                                                RichText::new(self.preview_error(e))
                                                    .small()
                                                    .color(theme::ERROR),
                                            );
                                        }
                                        OutputState::Invalidated(r, e) => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}: {e}",
                                                    filename(&r.path)
                                                ))
                                                .small()
                                                .color(theme::ERROR),
                                            )
                                            .on_hover_text(display_path(&r.path));
                                        }
                                        _ => {}
                                    }
                                    ui.add_space(5.0);
                                });
                            }
                            let (archive, color) = match &source.archive {
                                ArchiveState::NotRequested => (
                                    l.t("Original nicht verschoben", "Original not moved")
                                        .into(),
                                    theme::MUTED,
                                ),
                                ArchiveState::Retained => (
                                    l.t("Original erhalten", "Original retained").into(),
                                    theme::MUTED,
                                ),
                                ArchiveState::Archived(p) => (
                                    format!("{}: {}", l.t("Archiviert", "Archived"), filename(p)),
                                    theme::SUCCESS,
                                ),
                                ArchiveState::Failed(e) => (
                                    format!(
                                        "{}: {e}",
                                        l.t(
                                            "Archivierungsfehler – Original erhalten",
                                            "Archive error – original retained"
                                        )
                                    ),
                                    theme::ERROR,
                                ),
                            };
                            let response = ui.label(RichText::new(archive).small().color(color));
                            if let ArchiveState::Archived(p) = &source.archive {
                                response.on_hover_text(display_path(p));
                            }
                            if let Some(error) = &source.retry_error {
                                ui.label(RichText::new(error).color(theme::ERROR));
                            }
                            ui.add_space(18.0);
                        });
                    }
                } else {
                    ui.label(l.t("Noch kein Ergebnis verfügbar.", "No result available."));
                }
            });
    }

    pub(super) fn export_header(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::heading(
            ui,
            l.t(
                "Welche Ausgaben möchtest du erstellen?",
                "What do you want to create?",
            ),
        );
        let mut multi = self.prefs.multi_mode.unwrap_or(false);
        let before = multi;
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut multi, false, l.t("Einzelausgabe", "Single output"));
            ui.radio_value(&mut multi, true, l.t("Mehrfachausgabe", "Multiple outputs"));
        });
        if before != multi {
            self.prefs.multi_mode = Some(multi);
            self.sync_preview_selection();
            self.save_preferences();
        }
        ui.label(
            RichText::new(l.t(
                "Wähle die Ausgabeprofile. Anpassungen ändern nur den aktuellen Auftrag.",
                "Select output profiles. Customizations only change this job.",
            ))
            .small()
            .color(theme::MUTED),
        );
    }
    pub(super) fn export_menu(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let multi = self.prefs.multi_mode.unwrap_or(false);
        let keys = std::iter::once(None)
            .chain((0..self.prefs.profiles.len()).map(Some))
            .collect::<Vec<_>>();
        let mut selection_change = None;
        let mut edit = None;
        let mut manual_profile = None;
        let mut apply_template = None;
        for key in keys {
            let Some(id) = self.profile_ids.get(&key).copied() else {
                continue;
            };
            let Some(template) = self.job.profile(id) else {
                continue;
            };
            let saved = self.saved_profile(key);
            let name = self.profile_name(key);
            let active = if multi {
                key.map_or(!self.prefs.quick_disabled, |i| {
                    self.prefs.profiles[i].enabled
                })
            } else {
                self.prefs.single_profile == key
            };
            let mut selected = active;
            // Each profile appears exactly once, with its actual settings and next action.
            let mut manual = 0;
            let mut pending = 0;
            let mut individual = 0;
            for source in &self.files {
                if let Some(p) = self.job.output(&OutputKey {
                    source: source.clone(),
                    profile: id,
                }) {
                    if p.config().settings.resize == Resize::Manual {
                        manual += 1;
                        if !p.confirmed() {
                            pending += 1;
                        }
                    }
                    if p.config().settings != template.settings
                        || p.config().output != template.output
                        || p.config().suffix != template.suffix
                    {
                        individual += 1;
                    }
                }
            }
            let changed = template.settings != saved.settings
                || template.output != saved.output
                || template.suffix != saved.suffix;
            ui.push_id(id,|ui|{
                egui::Frame::default().fill(if active{theme::PANEL}else{theme::WINDOW})
                    .stroke(egui::Stroke::new(1.0_f32,if active{theme::BORDER}else{egui::Color32::from_rgb(35,43,49)}))
                    .corner_radius(6).inner_margin(egui::Margin::same(8)).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y=4.0;
                    ui.horizontal_wrapped(|ui|{
                        if multi{
                            ui.checkbox(&mut selected,RichText::new(&name).strong());
                        }else if ui.radio(active,RichText::new(&name).strong()).clicked(){selected=true;}
                        if active{
                            if pending>0{
                                ui.label(RichText::new(format!("{pending} {}",l.t("Zuschnitte offen","crops pending"))).small().color(theme::WARNING));
                            }else if manual>0{
                                ui.label(RichText::new(l.t("Zuschnitte bestätigt","Crops confirmed")).small().color(theme::SUCCESS));
                            }else{
                                ui.label(RichText::new(l.t("Automatisch","Automatic")).small().color(theme::MUTED));
                            }
                        }
                        if active{
                            if ui.small_button(l.t("Anpassen","Customize")).clicked(){edit=Some(key);}
                            if manual<self.files.len()&&ui.small_button(l.t("Manuell zuschneiden","Crop manually")).on_hover_text(l.t("Für alle Bilder dieses Profils im Auftrag.","For every image in this job profile.")).clicked(){manual_profile=Some(id);}
                            if (changed||individual>0)&&ui.small_button(l.t("Vorlage übernehmen","Apply template")).on_hover_text(l.t("Ersetzt alle Arbeitskopien dieses Profils durch die gespeicherte Vorlage.","Replaces all working copies of this profile with the saved template.")).clicked(){apply_template=Some((id,saved));}
                        }
                    });
                    ui.horizontal_wrapped(|ui|{
                        ui.label(RichText::new(format!("{}  ·  {}  ·  {}",settings_summary(l,&template.settings),resize_label(l,template.settings.resize),upscale_permission(l,&template.settings))).small().color(theme::MUTED));
                        if individual>0{
                            ui.label(RichText::new(format!("{individual} {}",l.t("individuell angepasste Ausgaben","individually customized outputs"))).small().color(theme::MUTED));
                        }
                        if changed{ui.label(RichText::new(l.t("Temporär angepasst","Customized for job")).small().color(theme::WARNING));}
                    });
                });
            });
            if selected != active {
                selection_change = Some((key, selected));
            }
        }
        if let Some((key, enabled)) = selection_change {
            if multi {
                if let Some(i) = key {
                    self.prefs.profiles[i].enabled = enabled;
                } else {
                    self.prefs.quick_disabled = !enabled;
                }
            } else {
                self.prefs.single_profile = key;
            }
            self.sync_preview_selection();
            self.save_preferences();
        }
        if let Some(key) = edit {
            self.open_temporary(key, false);
        }
        if let Some((id, saved)) = apply_template {
            match self.job.override_profile(id, saved) {
                Ok(()) => {
                    self.findings.clear();
                    self.queue_preview();
                }
                Err(e) => self.set_status(e.to_string(), true),
            }
        }
        if let Some(id) = manual_profile {
            match self.make_profile_manual(id) {
                Ok(()) => self.set_status(
                    l.t(
                        "Manuelle Zuschnitte für dieses Profil vorgemerkt.",
                        "Manual crops scheduled for this profile.",
                    ),
                    false,
                ),
                Err(e) => self.set_status(e.to_string(), true),
            }
        }
    }
    pub(super) fn export_summary(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let total = self.job.active_keys().count();
        let pending = self
            .job
            .active_keys()
            .filter(|key| {
                self.job
                    .output(key)
                    .is_some_and(|p| p.config().settings.resize == Resize::Manual && !p.confirmed())
            })
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    total,
                    l.t("Ausgaben geplant", "planned outputs")
                ))
                .font(theme::bold(18.0))
                .color(theme::TITLE),
            );
            if pending > 0 {
                ui.label(
                    RichText::new(format!(
                        "{pending} {}",
                        l.t("Zuschnitte erforderlich", "crops required")
                    ))
                    .color(theme::WARNING),
                );
            }
        });
        if ui
            .add_enabled(
                self.editable() && total > 0,
                egui::Button::new(l.t(
                    "Ausgaben in der Vorschau ansehen",
                    "Review outputs in preview",
                ))
                .frame(false),
            )
            .clicked()
        {
            self.workspace = Workspace::Preview;
            self.queue_preview();
        }
    }

    pub(super) fn profiles_menu(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::heading(ui, l.t("Gespeicherte Profile", "Saved profiles"));
        ui.label(l.t("Änderungen gelten als Vorlage. Im Export kannst du sie bewusst in den aktuellen Auftrag übernehmen.","Changes update the template. Apply it explicitly to the current job in Export."));
        let height = 260.0;
        egui::ScrollArea::vertical()
            .id_salt("manage-profile-list")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let quick = l.t("Individuelle Ausgabe", "Quick output");
                if ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(quick)
                            .selected(self.manage_profile.is_none())
                            .truncate(),
                    )
                    .clicked()
                {
                    self.manage_profile = None;
                }
                ui.label(
                    RichText::new(settings_summary(l, &self.settings))
                        .small()
                        .color(theme::MUTED),
                );
                ui.add_space(6.0);
                for (i, p) in self.prefs.profiles.iter().enumerate() {
                    if ui
                        .add_sized(
                            [ui.available_width(), 26.0],
                            egui::Button::new(&p.name)
                                .selected(self.manage_profile == Some(i))
                                .truncate(),
                        )
                        .on_hover_text(&p.name)
                        .clicked()
                    {
                        self.manage_profile = Some(i);
                    }
                    ui.label(
                        RichText::new(settings_summary(l, &p.settings))
                            .small()
                            .color(theme::MUTED),
                    );
                    ui.add_space(6.0);
                }
            });
        if ui
            .add_sized(
                [ui.available_width(), 30.0],
                egui::Button::new(l.t("Auswahl bearbeiten", "Edit selection")),
            )
            .clicked()
        {
            self.open_profile(self.manage_profile, self.manage_profile.is_none());
        }
        if ui
            .add_enabled(
                self.prefs.profiles.len() < preferences::MAX_PROFILES,
                egui::Button::new(l.t("+ Neues Profil", "+ New profile"))
                    .min_size(egui::vec2(ui.available_width(), 30.0)),
            )
            .clicked()
        {
            self.open_profile(None, false);
        }
    }

    pub(super) fn folders_menu(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::heading(ui, l.t("Speicherorte", "Locations"));
        ui.label(RichText::new(l.t("Standard-Zielordner", "Default output folder")).strong());
        if folder_button(ui, self.output.as_deref(), l) {
            self.choose_output();
        }
        ui.add_space(6.0);
        ui.label(RichText::new(l.t("Originalordner", "Originals folder")).strong());
        if folder_button(ui, self.prefs.archive.as_deref(), l) {
            self.choose_archive();
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(l.t(
                "Individuelle Zielordner werden im jeweiligen Ausgabeprofil festgelegt.",
                "Individual destinations are set in each output profile.",
            ))
            .small()
            .color(theme::MUTED),
        );
    }
}
