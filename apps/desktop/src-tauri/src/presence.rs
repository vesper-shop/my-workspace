use crate::CommandResponse;
use tokio::sync::watch;

#[derive(Default)]
pub(crate) struct Presence(watch::Sender<bool>);

impl Presence {
    pub(crate) fn subscribe(&self) -> watch::Receiver<bool> {
        self.0.subscribe()
    }
}

#[tauri::command]
pub(crate) fn set_presence(
    present: bool,
    window: tauri::WebviewWindow,
    presence: tauri::State<'_, Presence>,
) -> CommandResponse<()> {
    if window.label() != "main" {
        return CommandResponse::Failed {
            message: "Only the main window reports its presence.".into(),
        };
    }
    presence.0.send_replace(present);
    CommandResponse::Ready { data: () }
}
