//! Wire protocol spoken with the browser clients.
//!
//! Messages are plain JSON objects tagged with `type`. Parsing is deliberately
//! tolerant: a missing or wrong-typed field degrades to a default instead of
//! failing the whole message, because the current webapp has no schema
//! validation and a dropped message loses input.

use serde::Serialize;
use serde_json::{Map, Value};
use thiserror::Error;

/// Protocol revision carried in the `hello` message.
pub const PROTOCOL_VERSION: u32 = 1;

/// Reasons a client frame could not be understood at all.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    /// The frame was not valid JSON.
    #[error("el mensaje no es JSON válido")]
    InvalidJson,
    /// The frame was valid JSON but not an object.
    #[error("el mensaje debe ser un objeto JSON")]
    NotAnObject,
}

/// A message received from a client.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientMessage {
    /// A layout button or trigger went down.
    ButtonDown { button: Option<String> },
    /// A layout button or trigger went up.
    ButtonUp { button: Option<String> },
    /// A joystick axis moved.
    Axis { axis: Option<String>, value: f64 },
    /// The browser reported what device it is.
    DeviceInfo {
        user_agent: String,
        platform: String,
        max_touch_points: Option<u32>,
        is_ios: bool,
        layout: Option<String>,
    },
    /// A message with an unknown `type`; logged and otherwise ignored.
    Unknown { kind: String },
}

/// Parses one client frame.
///
/// # Errors
///
/// Returns [`ProtocolError`] when the frame is not JSON or not a JSON object.
pub fn parse_client_message(text: &str) -> Result<ClientMessage, ProtocolError> {
    let value: Value = serde_json::from_str(text).map_err(|_| ProtocolError::InvalidJson)?;
    let object = value.as_object().ok_or(ProtocolError::NotAnObject)?;
    let kind = string_field(object, "type").unwrap_or_default();

    Ok(match kind.as_str() {
        "button_down" => ClientMessage::ButtonDown {
            button: string_field(object, "button"),
        },
        "button_up" => ClientMessage::ButtonUp {
            button: string_field(object, "button"),
        },
        "axis" => ClientMessage::Axis {
            axis: string_field(object, "axis"),
            value: number_field(object, "value").unwrap_or(0.0),
        },
        "device_info" => ClientMessage::DeviceInfo {
            user_agent: string_field(object, "userAgent").unwrap_or_default(),
            platform: string_field(object, "platform").unwrap_or_default(),
            max_touch_points: u32_field(object, "maxTouchPoints"),
            is_ios: boolean_field(object, "isIOS").unwrap_or(false),
            layout: string_field(object, "layout"),
        },
        _ => ClientMessage::Unknown { kind },
    })
}

/// A message sent to a client.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ServerMessage {
    /// Sent right after the socket opens.
    Hello {
        player_id: u8,
        sound_enabled: bool,
        vibration_enabled: bool,
        layout: String,
        message: String,
    },
    /// Sent whenever the admin panel changes this client's settings.
    Settings {
        sound_enabled: bool,
        vibration_enabled: bool,
        layout: String,
    },
}

impl ServerMessage {
    /// Serializes to the exact wire form.
    ///
    /// # Panics
    ///
    /// Cannot panic: every field is a plain JSON-compatible scalar.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("ServerMessage is always serializable")
    }
}

fn string_field(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn number_field(map: &Map<String, Value>, key: &str) -> Option<f64> {
    map.get(key).and_then(Value::as_f64)
}

fn boolean_field(map: &Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key).and_then(Value::as_bool)
}

fn u32_field(map: &Map<String, Value>, key: &str) -> Option<u32> {
    map.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

/// Whether `kind` is one of the message types this server reacts to.
#[must_use]
pub fn is_known_kind(kind: &str) -> bool {
    matches!(kind, "button_down" | "button_up" | "axis" | "device_info")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_documented_button_down() {
        assert_eq!(
            parse_client_message(r#"{"type":"button_down","button":"A"}"#),
            Ok(ClientMessage::ButtonDown {
                button: Some("A".into())
            })
        );
    }

    #[test]
    fn parses_documented_button_up() {
        assert_eq!(
            parse_client_message(r#"{"type":"button_up","button":"A"}"#),
            Ok(ClientMessage::ButtonUp {
                button: Some("A".into())
            })
        );
    }

    #[test]
    fn parses_documented_axis() {
        assert_eq!(
            parse_client_message(r#"{"type":"axis","axis":"leftX","value":0.52}"#),
            Ok(ClientMessage::Axis {
                axis: Some("leftX".into()),
                value: 0.52
            })
        );
    }

    #[test]
    fn parses_documented_device_info() {
        assert_eq!(
            parse_client_message(
                r#"{"type":"device_info","userAgent":"Mozilla","platform":"iPhone","maxTouchPoints":5,"isIOS":true}"#
            ),
            Ok(ClientMessage::DeviceInfo {
                user_agent: "Mozilla".into(),
                platform: "iPhone".into(),
                max_touch_points: Some(5),
                is_ios: true,
                layout: None,
            })
        );
    }

    #[test]
    fn device_info_accepts_a_layout_override() {
        let parsed = parse_client_message(
            r#"{"type":"device_info","userAgent":"u","platform":"p","isIOS":false,"layout":"racing"}"#,
        );
        assert_eq!(
            parsed,
            Ok(ClientMessage::DeviceInfo {
                user_agent: "u".into(),
                platform: "p".into(),
                max_touch_points: None,
                is_ios: false,
                layout: Some("racing".into()),
            })
        );
    }

    #[test]
    fn missing_fields_degrade_instead_of_failing() {
        assert_eq!(
            parse_client_message(r#"{"type":"axis"}"#),
            Ok(ClientMessage::Axis {
                axis: None,
                value: 0.0
            })
        );
        assert_eq!(
            parse_client_message(r#"{"type":"button_down"}"#),
            Ok(ClientMessage::ButtonDown { button: None })
        );
    }

    #[test]
    fn unknown_type_is_reported_not_rejected() {
        assert_eq!(
            parse_client_message(r#"{"type":"rumble","value":1}"#),
            Ok(ClientMessage::Unknown {
                kind: "rumble".into()
            })
        );
        assert!(!is_known_kind("rumble"));
        assert!(is_known_kind("axis"));
    }

    #[test]
    fn malformed_frames_are_rejected() {
        assert_eq!(
            parse_client_message("not json"),
            Err(ProtocolError::InvalidJson)
        );
        assert_eq!(parse_client_message("[]"), Err(ProtocolError::NotAnObject));
        assert_eq!(parse_client_message("42"), Err(ProtocolError::NotAnObject));
    }

    #[test]
    fn hello_uses_camel_case_fields() {
        let json = ServerMessage::Hello {
            player_id: 1,
            sound_enabled: true,
            vibration_enabled: true,
            layout: "default".into(),
            message: "Conectado como Mando 1".into(),
        }
        .to_json();

        assert_eq!(
            json,
            r#"{"type":"hello","playerId":1,"soundEnabled":true,"vibrationEnabled":true,"layout":"default","message":"Conectado como Mando 1"}"#
        );
    }

    #[test]
    fn settings_uses_camel_case_fields() {
        let json = ServerMessage::Settings {
            sound_enabled: false,
            vibration_enabled: true,
            layout: "racing".into(),
        }
        .to_json();

        assert_eq!(
            json,
            r#"{"type":"settings","soundEnabled":false,"vibrationEnabled":true,"layout":"racing"}"#
        );
    }
}
