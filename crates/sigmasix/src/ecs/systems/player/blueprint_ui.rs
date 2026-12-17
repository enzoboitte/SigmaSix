//! Per-session client presentation. Only local UI Editor files supply layout and styling.
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sigma_blueprint::DisplayMessage;
use sigma_ecs::Registry;
use sigma_ui::Screen;

use crate::net::BlueprintInbox;

const NOTICE_IDS: [&str; 3] = ["notice1", "notice2", "notice3"];
const NOTICE_LIFETIME: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct BlueprintUi {
    // Blueprint imports one screen per game. Cache even a failed load to avoid disk I/O every tick.
    overlay: Option<(String, Option<Screen>)>,
    hud: BTreeMap<String, Option<String>>,
    notices: VecDeque<(Instant, String)>,
    notice_screen: Option<Screen>,
}

fn ui_path(root: &Path, file: &str) -> Option<PathBuf> {
    // The editor exports File.name. A network message never supplies a directory or a URL.
    if file.contains(['/', '\\', ':']) || !matches!(Path::new(file).extension()?.to_str()?, "yml" | "yaml") {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(file).canonicalize().ok()?;
    (path.parent() == Some(root.as_path()) && path.is_file()).then_some(path)
}

fn load(root: &Path, file: &str) -> Result<Screen,String> {
    let path = ui_path(root,file).ok_or_else(||format!("invalid or missing screen {file:?} in {}",root.display()))?;
    Screen::label_overlay(path.to_str().ok_or("invalid UI path")?)
}

fn apply(screen: &mut Screen, id:&str, text:Option<&str>)->bool {
    let Some(label)=screen.find(id).filter(|e|e.r#type=="Label") else {return false};
    label.visible=text.is_some();
    if let Some(value)=text {
        if label.text!=value {label.text=value.to_owned();}
    }
    true
}

impl BlueprintUi {
    pub(super) fn receive(&mut self, r:&mut Registry,hud:&mut Screen) {
        let Some(id)=r.entities_with::<BlueprintInbox>().first().copied() else {return};
        let messages=&mut r.get_untracked_mut::<BlueprintInbox>(id).0;
        for message in messages.drain(..) {
            self.accept(Path::new("assets/ui"),message, Instant::now());
        }
        // Local health/ammo updates run every frame. Blueprint overrides are applied last.
        for (id,text) in &self.hud {apply(hud,id,text.as_deref());}
    }

    fn accept(&mut self,root:&Path,message:DisplayMessage,now:Instant) {
        let (file,id,text)=match message {
            DisplayMessage::Announcement(text)=>{
                self.notices.push_front((now+NOTICE_LIFETIME,text));
                self.notices.truncate(NOTICE_IDS.len());
                return;
            }
            DisplayMessage::Show{file,id,text}=>(file,id,Some(text)),
            DisplayMessage::Hide{file,id}=>(file,id,None),
        };
        if file=="hud.yml" {
            self.hud.insert(id,text);
            return;
        }
        if self.overlay.as_ref().is_none_or(|(name,_)|name!=&file){
            let screen=load(root,&file).map_err(|e|eprintln!("[blueprint] {e}")).ok();
            self.overlay=Some((file,screen));
        }
        if let Some((name,Some(screen)))=&mut self.overlay {
            if !apply(screen,&id,text.as_deref()) {
                eprintln!("[blueprint] Label {id:?} missing in {name}");
            }
        }
    }

    fn expire(&mut self,now:Instant){
        self.notices.retain(|(until,_)| *until>now);
    }

    pub(super) fn draw(&mut self){
        if let Some((_,Some(screen)))=&mut self.overlay {screen.draw();}
        self.expire(Instant::now());
        if self.notices.is_empty(){return}
        let screen=self.notice_screen.get_or_insert_with(||Screen::new("assets/ui/announcements.yml"));
        for (i,id) in NOTICE_IDS.iter().enumerate(){
            apply(screen,id,self.notices.get(i).map(|(_,text)|text.as_str()));
        }
        screen.draw();
    }
}
