//! Per-session presentation. Remote layouts stay in memory.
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
pub(super) struct BlueprintUi
{
    // Blueprint imports one screen per game. Cache even a failed load to avoid disk I/O every tick.
    incoming:      String,
    overlay:       Option<(String, Option<Screen>)>,
    /// Blueprint texts on `hud.yml` labels, re-applied after the game's own updates.
    hud:           BTreeMap<String, String>,
    /// Original text and visibility of those labels, restored when Blueprint releases them.
    saved:         BTreeMap<String, (String, bool)>,
    release:       Vec<String>,
    notices:       VecDeque<(Instant, String)>,
    notice_screen: Option<Screen>,
}

fn ui_path(root: &Path, file: &str) -> Option<PathBuf>
{
    // The editor exports File.name. A network message never supplies a directory or a URL.
    if file.contains(['/', '\\', ':'])
        || !matches!(Path::new(file).extension()?.to_str()?, "yml" | "yaml")
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(file).canonicalize().ok()?;
    (path.parent() == Some(root.as_path()) && path.is_file()).then_some(path)
}

fn load(root: &Path, file: &str) -> Result<Screen, String>
{
    let path = ui_path(root, file)
        .ok_or_else(|| format!("invalid or missing screen {file:?} in {}", root.display()))?;
    Screen::label_overlay(path.to_str().ok_or("invalid UI path")?)
}

fn apply(screen: &mut Screen, id: &str, text: Option<&str>) -> bool
{
    let Some(label) = screen.find(id).filter(|e| e.r#type == "Label")
    else
    {
        return false;
    };
    label.visible = text.is_some();
    if let Some(value) = text
    {
        if label.text != value
        {
            label.text = value.to_owned();
        }
    }
    true
}

impl BlueprintUi
{
    pub(super) fn receive(&mut self, r: &mut Registry, hud: &mut Screen)
    {
        let Some(id) = r.entities_with::<BlueprintInbox>().first().copied()
        else
        {
            return;
        };
        let messages = &mut r.get_untracked_mut::<BlueprintInbox>(id).0;
        for message in messages.drain(..)
        {
            self.accept(Path::new("assets/ui"), message, Instant::now());
        }
        self.apply_hud(hud);
    }

    /// Local health/ammo updates run every frame. Blueprint overrides are applied last.
    fn apply_hud(&mut self, hud: &mut Screen)
    {
        for id in self.release.drain(..)
        {
            if let (Some((text, visible)), Some(label)) = (self.saved.remove(&id), hud.find(&id))
            {
                label.text = text;
                label.visible = visible;
            }
        }
        for (id, text) in &self.hud
        {
            if let Some(label) = hud.find(id)
            {
                self.saved
                    .entry(id.clone())
                    .or_insert_with(|| (label.text.clone(), label.visible));
            }
            apply(hud, id, Some(text));
        }
    }

    fn accept(&mut self, root: &Path, message: DisplayMessage, now: Instant)
    {
        let (file, id, text) = match message
        {
            DisplayMessage::Layout { file, chunk, last } =>
            {
                if self.incoming.len() + chunk.len() > 262144
                {
                    self.incoming.clear();
                    return;
                }
                self.incoming.push_str(&chunk);
                if last
                {
                    let source = std::mem::take(&mut self.incoming);
                    let screen = Screen::remote_labels(&source)
                        .map_err(|e| eprintln!("[blueprint] {e}"))
                        .ok();
                    self.overlay = Some((file, screen));
                }
                return;
            }
            DisplayMessage::Announcement(text) =>
            {
                self.notices.push_front((now + NOTICE_LIFETIME, text));
                self.notices.truncate(NOTICE_IDS.len());
                return;
            }
            DisplayMessage::Show { file, id, text } => (file, id, Some(text)),
            DisplayMessage::Hide { file, id } => (file, id, None),
        };
        if file == "hud.yml"
        {
            // The HUD belongs to the game: hiding a Blueprint text gives the label back to it.
            match text
            {
                Some(text) =>
                {
                    self.hud.insert(id, text);
                }
                None =>
                {
                    if self.hud.remove(&id).is_some()
                    {
                        self.release.push(id);
                    }
                }
            }
            return;
        }
        if self.overlay.as_ref().is_none_or(|(name, _)| name != &file)
        {
            let screen = load(root, &file)
                .map_err(|e| eprintln!("[blueprint] {e}"))
                .ok();
            self.overlay = Some((file, screen));
        }
        if let Some((name, Some(screen))) = &mut self.overlay
        {
            if !apply(screen, &id, text.as_deref())
            {
                eprintln!("[blueprint] Label {id:?} missing in {name}");
            }
        }
    }

    fn expire(&mut self, now: Instant)
    {
        self.notices.retain(|(until, _)| *until > now);
    }

    pub(super) fn draw(&mut self)
    {
        if let Some((_, Some(screen))) = &mut self.overlay
        {
            screen.draw();
        }
        self.expire(Instant::now());
        if self.notices.is_empty()
        {
            return;
        }
        let screen = self
            .notice_screen
            .get_or_insert_with(|| Screen::new("assets/ui/announcements.yml"));
        for (i, id) in NOTICE_IDS.iter().enumerate()
        {
            apply(
                screen,
                id,
                self.notices.get(i).map(|(_, text)| text.as_str()),
            );
        }
        screen.draw();
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    #[test]
    fn streamed_screen_works_without_local_assets()
    {
        let root = Path::new("nonexistent/ui");
        let mut ui = BlueprintUi::default();
        let now = Instant::now();
        let file = "remote.yml".to_owned();
        for (chunk, last) in [
            ("Elements:\n  - Type: Label\n    Id: status\n", false),
            (
                "    Position: [11, 42]\n    Action: ignored\n    Image: ignored.png\n",
                true,
            ),
        ]
        {
            ui.accept(
                root,
                DisplayMessage::Layout {
                    file: file.clone(),
                    chunk: chunk.into(),
                    last,
                },
                now,
            );
        }
        ui.accept(
            root,
            DisplayMessage::Show {
                file,
                id: "status".into(),
                text: "Manche 2".into(),
            },
            now,
        );
        let screen = ui.overlay.as_mut().unwrap().1.as_mut().unwrap();
        let label = screen.find("status").unwrap();
        assert_eq!((label.pos.x, label.pos.y), (11., 42.));
        assert!(label.visible && label.action.is_empty() && label.image.is_empty());
        assert_eq!(label.text, "Manche 2");
    }

    #[test]
    fn nested_label_is_updated_hidden_and_shown_again()
    {
        let mut ui = BlueprintUi::default();
        let root = Path::new("../../assets/ui");
        let now = Instant::now();
        let show = |text: &str| DisplayMessage::Show {
            file: "match.yml".into(),
            id:   "status".into(),
            text: text.into(),
        };
        for text in ["J1 · 2", "J1 · 3"]
        {
            ui.accept(root, show(text), now);
            let screen = ui.overlay.as_mut().unwrap().1.as_mut().unwrap();
            let label = screen.find("status").unwrap();
            assert!(label.visible);
            assert_eq!(label.text, text);
            assert!(label.style.ends_with("::MatchStatus"));
        }
        ui.accept(
            root,
            DisplayMessage::Hide {
                file: "match.yml".into(),
                id:   "status".into(),
            },
            now,
        );
        assert!(
            !ui.overlay
                .as_mut()
                .unwrap()
                .1
                .as_mut()
                .unwrap()
                .find("status")
                .unwrap()
                .visible
        );
        ui.accept(root, show("Victoire"), now);
        let screen = ui.overlay.as_mut().unwrap().1.as_mut().unwrap();
        assert!(screen.find("status").unwrap().visible);
        assert_eq!(screen.text("status"), "Victoire");
        assert!(!apply(screen, "absent", Some("ignored")));
        assert!(ui_path(root, "../config.yml").is_none());
        assert!(ui_path(root, "/tmp/match.yml").is_none());
    }

    #[test]
    fn hiding_a_hud_text_gives_the_label_back_to_the_game()
    {
        let mut ui = BlueprintUi::default();
        let root = Path::new("../../assets/ui");
        let mut hud = load(root, "match.yml").unwrap();
        let label = hud.find("status").unwrap();
        label.visible = true;
        label.text = "local".into();
        let now = Instant::now();
        ui.accept(
            root,
            DisplayMessage::Show {
                file: "hud.yml".into(),
                id:   "status".into(),
                text: "Blueprint".into(),
            },
            now,
        );
        for _ in 0..2
        {
            // The game rewrites its label every frame; the Blueprint text wins.
            hud.find("status").unwrap().text = "local".into();
            ui.apply_hud(&mut hud);
            assert_eq!(hud.text("status"), "Blueprint");
        }
        ui.accept(
            root,
            DisplayMessage::Hide {
                file: "hud.yml".into(),
                id:   "status".into(),
            },
            now,
        );
        ui.apply_hud(&mut hud);
        assert!(hud.find("status").unwrap().visible);
        assert_eq!(hud.text("status"), "local");
        hud.find("status").unwrap().text = "game".into();
        ui.apply_hud(&mut hud);
        assert_eq!(hud.text("status"), "game");
    }

    #[test]
    fn notices_are_bounded_and_expire()
    {
        let mut ui = BlueprintUi::default();
        let now = Instant::now();
        for i in 0..5
        {
            ui.accept(
                Path::new("."),
                DisplayMessage::Announcement(i.to_string()),
                now,
            );
        }
        assert_eq!(ui.notices.len(), 3);
        assert_eq!(ui.notices[0].1, "4");
        ui.expire(now + NOTICE_LIFETIME);
        assert!(ui.notices.is_empty());
    }
}
