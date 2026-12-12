//! A Location's Properties dialog, on the [`App`]: loads the Sources behind the Location, keeps
//! "In search" changes until Apply or OK, and drops them on Cancel.

use slint::{ComponentHandle as _, ModelRc, VecModel};

use crate::api::Sources;
use crate::app::{App, Msg, post};
use crate::locations::location_tree;

impl App {
    /// "Properties" on a Location item: the Sources behind it.
    pub fn show_properties(&mut self, index: i32) {
        let Some(scope) = self.session.as_ref().and_then(|s| s.side.scope(index)) else {
            return;
        };
        self.scope = scope;
        self.pending.clear();
        self.sources = None;
        let w = &self.props_ui;
        w.set_heading(crate::sources::heading(&self.scope).into());
        w.set_devices(ModelRc::default());
        w.set_device_index(-1);
        w.set_tab(0);
        w.set_volume_index(-1);
        w.set_single(false);
        w.set_dirty(false);
        self.refresh_sources();
    }

    /// Loads the Sources again for the open Properties.
    pub fn refresh_sources(&mut self) {
        let Some(s) = &self.session else { return };
        self.props_ui.set_loading(true);
        self.props_ui.set_error("".into());
        let _ = self.props_ui.show();
        let api = s.api.clone();
        std::thread::spawn(move || post(Msg::Sources(api.sources().map_err(|e| format!("{e:#}")))));
    }

    /// The "In search" checkbox changed; it waits for Apply or OK.
    pub fn toggle_volume(&mut self, device: i32, volume: i32, on: bool) {
        let (Ok(d), Ok(v)) = (usize::try_from(device), usize::try_from(volume)) else {
            return;
        };
        let Some(vol) = self
            .sources
            .as_ref()
            .and_then(|s| s.devices.get(d))
            .and_then(|x| x.volumes.get(v))
        else {
            return;
        };
        if on == vol.hidden {
            self.pending.insert((d, v), on);
        } else {
            self.pending.remove(&(d, v));
        }
        self.show_cards();
    }

    /// Sends the pending changes, then reloads; `close` hides the dialog (OK).
    pub fn apply_properties(&mut self, close: bool) {
        if close {
            let _ = self.props_ui.hide();
        }
        let (Some(s), Some(data)) = (&self.session, &self.sources) else {
            return;
        };
        let changes: Vec<(i64, i64, bool)> = self
            .pending
            .iter()
            .filter_map(|(&(d, v), &on)| {
                let dev = data.devices.get(d)?;
                Some((dev.id, dev.volumes.get(v)?.volume_id, !on))
            })
            .collect();
        self.pending.clear();
        self.props_ui.set_dirty(false);
        if changes.is_empty() {
            return;
        }
        self.props_ui.set_loading(true);
        let api = s.api.clone();
        std::thread::spawn(move || {
            let r = changes
                .iter()
                .try_for_each(|&(d, v, hidden)| api.set_volume_hidden(d, v, hidden))
                .and_then(|()| api.sources())
                .map_err(|e| format!("{e:#}"));
            post(Msg::Sources(r));
        });
    }

    /// "Forget this Volume" (confirmed in the dialog): removes it from the Server, then reloads
    /// and goes back to the list.
    pub fn forget_volume(&mut self, device: i32, volume: i32) {
        let (Ok(d), Ok(v)) = (usize::try_from(device), usize::try_from(volume)) else {
            return;
        };
        let (Some(session), Some(data)) = (&self.session, &self.sources) else {
            return;
        };
        let Some((dev, vol)) = data
            .devices
            .get(d)
            .and_then(|dv| Some((dv.id, dv.volumes.get(v)?.volume_id)))
        else {
            return;
        };
        self.pending.remove(&(d, v));
        let w = &self.props_ui;
        w.set_device_index(-1);
        w.set_volume_index(-1);
        w.set_loading(true);
        let api = session.api.clone();
        std::thread::spawn(move || {
            let r = api
                .forget_volume(dev, vol)
                .and_then(|()| api.sources())
                .map_err(|e| format!("{e:#}"));
            post(Msg::Sources(r));
        });
    }

    /// Cancel: forget the pending changes and close.
    pub fn cancel_properties(&mut self) {
        self.pending.clear();
        self.props_ui.set_dirty(false);
        self.show_cards();
        let _ = self.props_ui.hide();
    }

    fn show_cards(&self) {
        if let Some(data) = &self.sources {
            let cards = crate::sources::cards(data, &self.pending);
            self.props_ui
                .set_devices(ModelRc::new(VecModel::from(cards)));
        }
        self.props_ui.set_dirty(!self.pending.is_empty());
    }

    pub fn sources_loaded(&mut self, r: Result<Sources, String>) {
        self.props_ui.set_loading(false);
        match r {
            Ok(data) => {
                let shown = crate::sources::filter(&data, &self.scope);
                // One Volume (an Index Root): straight to its page.
                let single = shown.devices.len() == 1 && shown.devices[0].volumes.len() == 1;
                let w = &self.props_ui;
                w.set_admin(data.admin);
                w.set_error("".into());
                w.set_single(single);
                if single {
                    w.set_device_index(0);
                    w.set_volume_index(0);
                } else if usize::try_from(w.get_device_index())
                    .ok()
                    .is_none_or(|d| d >= shown.devices.len())
                {
                    w.set_device_index(-1);
                    w.set_volume_index(-1);
                }
                if let Some(s) = &mut self.session {
                    s.side.tree = location_tree(&data.devices);
                }
                self.sources = Some(shown);
                self.show_cards();
                self.refresh_side();
            }
            Err(e) => self.props_ui.set_error(e.into()),
        }
    }
}
