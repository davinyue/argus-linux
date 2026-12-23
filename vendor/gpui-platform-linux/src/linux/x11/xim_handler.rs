use std::default::Default;

use x11rb::protocol::{Event, xproto};
use xim::{AHashMap, AttributeName, Client, ClientError, ClientHandler, InputStyle};

pub enum XimCallbackEvent {
    XimXEvent(x11rb::protocol::Event),
    XimPreeditEvent(xproto::Window, String),
    XimCommitEvent(xproto::Window, String),
}

pub struct XimHandler {
    pub im_id: u16,
    pub ic_id: u16,
    pub connected: bool,
    pub ready: bool,
    pub focused: bool,
    pub context_window: Option<xproto::Window>,
    pub creating_window: Option<xproto::Window>,
    pub spot: Option<(xproto::Window, xim::Point)>,
    pub window: xproto::Window,
    pub last_callback_event: Option<XimCallbackEvent>,
}

impl XimHandler {
    pub fn new() -> Self {
        Self {
            im_id: Default::default(),
            ic_id: Default::default(),
            connected: false,
            ready: false,
            focused: false,
            context_window: None,
            creating_window: None,
            spot: None,
            window: Default::default(),
            last_callback_event: None,
        }
    }

    pub fn ensure_context<C: Client<XEvent = xproto::KeyPressEvent>>(
        &mut self,
        client: &mut C,
    ) -> Result<(), ClientError> {
        if !self.ready || !self.focused || self.window == 0 || self.creating_window.is_some() {
            return Ok(());
        }
        if self.connected && self.context_window == Some(self.window) {
            return client.set_focus(self.im_id, self.ic_id);
        }
        if self.connected {
            client.destroy_ic(self.im_id, self.ic_id)?;
            self.connected = false;
            self.context_window = None;
        }
        let mut attributes = client
            .build_ic_attributes()
            .push(
                AttributeName::InputStyle,
                InputStyle::PREEDIT_CALLBACKS | InputStyle::STATUS_NOTHING,
            )
            .push(AttributeName::ClientWindow, self.window)
            .push(AttributeName::FocusWindow, self.window);
        if let Some((window, spot)) = &self.spot
            && *window == self.window
        {
            attributes = attributes.nested_list(AttributeName::PreeditAttributes, |b| {
                b.push(AttributeName::SpotLocation, spot.clone());
            });
        }
        client.create_ic(self.im_id, attributes.build())?;
        self.creating_window = Some(self.window);
        Ok(())
    }
}

impl<C: Client<XEvent = xproto::KeyPressEvent>> ClientHandler<C> for XimHandler {
    fn handle_connect(&mut self, client: &mut C) -> Result<(), ClientError> {
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| !value.is_empty() && value != "C" && value != "POSIX")
            .unwrap_or_else(|| "C.UTF-8".to_owned());
        client.open(&locale)
    }

    fn handle_open(&mut self, client: &mut C, input_method_id: u16) -> Result<(), ClientError> {
        self.im_id = input_method_id;

        client.get_im_values(input_method_id, &[AttributeName::QueryInputStyle])
    }

    fn handle_get_im_values(
        &mut self,
        client: &mut C,
        input_method_id: u16,
        _attributes: AHashMap<AttributeName, Vec<u8>>,
    ) -> Result<(), ClientError> {
        self.im_id = input_method_id;
        self.ready = true;
        self.ensure_context(client)
    }

    fn handle_create_ic(
        &mut self,
        client: &mut C,
        _input_method_id: u16,
        input_context_id: u16,
    ) -> Result<(), ClientError> {
        let created_for = self.creating_window.take();
        if self.focused && created_for == Some(self.window) {
            self.connected = true;
            self.context_window = created_for;
            self.ic_id = input_context_id;
            // The field may have moved while the create request was in flight.
            if let Some((window, spot)) = &self.spot
                && *window == self.window
            {
                let attributes = client
                    .build_ic_attributes()
                    .nested_list(AttributeName::PreeditAttributes, |b| {
                        b.push(AttributeName::SpotLocation, spot.clone());
                    })
                    .build();
                client.set_ic_values(self.im_id, self.ic_id, attributes)?;
            }
            client.set_focus(self.im_id, self.ic_id)
        } else {
            client.destroy_ic(self.im_id, input_context_id)?;
            self.ensure_context(client)
        }
    }

    fn handle_commit(
        &mut self,
        _client: &mut C,
        _input_method_id: u16,
        _input_context_id: u16,
        text: &str,
    ) -> Result<(), ClientError> {
        self.last_callback_event = Some(XimCallbackEvent::XimCommitEvent(
            self.window,
            String::from(text),
        ));
        Ok(())
    }

    fn handle_forward_event(
        &mut self,
        _client: &mut C,
        _input_method_id: u16,
        _input_context_id: u16,
        _flag: xim::ForwardEventFlag,
        xev: C::XEvent,
    ) -> Result<(), ClientError> {
        match xev.response_type {
            x11rb::protocol::xproto::KEY_PRESS_EVENT => {
                self.last_callback_event = Some(XimCallbackEvent::XimXEvent(Event::KeyPress(xev)));
            }
            x11rb::protocol::xproto::KEY_RELEASE_EVENT => {
                self.last_callback_event =
                    Some(XimCallbackEvent::XimXEvent(Event::KeyRelease(xev)));
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_close(&mut self, client: &mut C, _input_method_id: u16) -> Result<(), ClientError> {
        client.disconnect()
    }

    fn handle_preedit_draw(
        &mut self,
        _client: &mut C,
        _input_method_id: u16,
        _input_context_id: u16,
        _caret: i32,
        _chg_first: i32,
        _chg_len: i32,
        _status: xim::PreeditDrawStatus,
        preedit_string: &str,
        _feedbacks: Vec<xim::Feedback>,
    ) -> Result<(), ClientError> {
        // XIMReverse: 1, XIMPrimary: 8, XIMTertiary: 32: selected text
        // XIMUnderline: 2, XIMSecondary: 16: underlined text
        // XIMHighlight: 4: normal text
        // XIMVisibleToForward: 64, XIMVisibleToBackward: 128, XIMVisibleCenter: 256: text align position
        // XIMPrimary, XIMHighlight, XIMSecondary, XIMTertiary are not specified,
        // but interchangeable as above
        // Currently there's no way to support these.
        self.last_callback_event = Some(XimCallbackEvent::XimPreeditEvent(
            self.window,
            String::from(preedit_string),
        ));
        Ok(())
    }
}
