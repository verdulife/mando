//! Domain types shared by every Mando crate.
//!
//! This crate holds no I/O and no platform code: only the wire protocol spoken
//! with the browser clients and the mapping from layout codes to pad inputs.

pub mod pad;
pub mod protocol;

pub use pad::{
    DPAD_HORIZONTAL, DPAD_VERTICAL, DpadEdges, PadAxis, PadButton, PadInput, axis_input,
    button_input, dpad_edges, is_dpad_axis,
};
pub use protocol::{
    ClientMessage, PROTOCOL_VERSION, ProtocolError, ServerMessage, parse_client_message,
};
